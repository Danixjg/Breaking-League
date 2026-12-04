//! Downloads Riot's Data Dragon images into the cache (sprite sheets, minimap,
//! large champion squares). Riot assets: they live in the cache, never in git.
//!
//! Network access goes through a `fetch` function so everything here is tested
//! offline; [`http_get`] is the real one.

use champions::{png_size, Champions};
use core_model::ChampionId;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum DdragonError {
    #[error("download of {url} failed: {message}")]
    Http { url: String, message: String },
    #[error("{url} did not return a complete PNG image")]
    NotPng { url: String },
    #[error("could not write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// One file to fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub url: String,
    pub path: PathBuf,
}

/// `{cache}/ddragon/{version}`: everything for one patch, so patches can coexist.
pub fn patch_dir(base: &Champions, cache_dir: &Path) -> PathBuf {
    cache_dir.join("ddragon").join(base.version())
}

pub fn minimap_path(base: &Champions, cache_dir: &Path) -> PathBuf {
    patch_dir(base, cache_dir).join("map11.png")
}

pub fn square_path(base: &Champions, cache_dir: &Path, id: &ChampionId) -> PathBuf {
    patch_dir(base, cache_dir)
        .join("champion")
        .join(format!("{}.png", id.0))
}

/// The chunk every PNG ends with; a truncated file doesn't have it.
const IEND: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];

/// A whole PNG: a valid header and the closing IEND chunk.
pub fn is_complete_png(bytes: &[u8]) -> bool {
    png_size(bytes).is_some() && bytes.ends_with(&IEND)
}

/// Whether a cached file is a whole PNG, reading only its header and its last
/// 12 bytes. A missing, corrupt or truncated file is not.
pub fn cached_png_ok(path: &Path) -> bool {
    let check = || -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let mut header = [0u8; 24];
        file.read_exact(&mut header)?;
        if png_size(&header).is_none() {
            return Ok(false);
        }
        let mut tail = [0u8; 12];
        file.seek(SeekFrom::End(-12))?;
        file.read_exact(&mut tail)?;
        Ok(tail == IEND)
    };
    check().unwrap_or(false)
}

/// Sprite sheets and the minimap that aren't cached yet, or whose cached file is
/// corrupt or truncated (14 sheets + 1 map, ~5 MB).
pub fn missing_assets(base: &Champions, cache_dir: &Path) -> Vec<Download> {
    base.sprite_sheets(cache_dir)
        .into_iter()
        .map(|(sheet, path)| Download {
            url: base.sprite_url(&sheet),
            path,
        })
        .chain(std::iter::once(Download {
            url: base.minimap_url(),
            path: minimap_path(base, cache_dir),
        }))
        .filter(|d| !cached_png_ok(&d.path))
        .collect()
}

/// Fetch one PNG and write it atomically (temp file, then rename), so a half-written
/// sheet is never picked up by `icon_sheets`.
pub fn fetch_png(
    d: &Download,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, DdragonError>,
) -> Result<(), DdragonError> {
    let bytes = fetch(&d.url)?;
    if !is_complete_png(&bytes) {
        return Err(DdragonError::NotPng { url: d.url.clone() });
    }
    let write_err = |source| DdragonError::Write {
        path: d.path.clone(),
        source,
    };
    if let Some(dir) = d.path.parent() {
        std::fs::create_dir_all(dir).map_err(write_err)?;
    }
    let tmp = d.path.with_extension("png.part");
    std::fs::write(&tmp, &bytes).map_err(write_err)?;
    std::fs::rename(&tmp, &d.path).map_err(write_err)
}

/// Fetch every download; keep going after a failure and return the failures.
pub fn fetch_all(
    downloads: &[Download],
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, DdragonError>,
) -> Vec<DdragonError> {
    downloads
        .iter()
        .filter_map(|d| fetch_png(d, fetch).err())
        .collect()
}

/// The large champion square (120×120) for portraits of 64 px and up, downloaded on
/// first use. Returns its path.
pub fn ensure_square(
    base: &Champions,
    cache_dir: &Path,
    id: &ChampionId,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, DdragonError>,
) -> Result<PathBuf, DdragonError> {
    let path = square_path(base, cache_dir, id);
    if !cached_png_ok(&path) {
        fetch_png(
            &Download {
                url: base.square_url(id),
                path: path.clone(),
            },
            fetch,
        )?;
    }
    Ok(path)
}

/// HTTPS GET with rustls (only ever called for `ddragon.leagueoflegends.com`).
pub fn http_get(url: &str) -> Result<Vec<u8>, DdragonError> {
    let http = |e: &dyn std::fmt::Display| DdragonError::Http {
        url: url.to_string(),
        message: e.to_string(),
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut body = Vec::new();
    agent
        .get(url)
        .call()
        .map_err(|e| http(&e))?
        .into_body()
        .into_reader()
        .read_to_end(&mut body)
        .map_err(|e| http(&e))?;
    Ok(body)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::test_support::{fake_png, temp_dir};
    use std::cell::RefCell;

    fn base() -> Champions {
        Champions::load_bundled().unwrap()
    }

    #[test]
    fn plans_fourteen_sheets_and_the_minimap_on_an_empty_cache() {
        let b = base();
        let cache = temp_dir("plan");
        let plan = missing_assets(&b, &cache);
        assert_eq!(plan.len(), 15);
        assert!(plan.iter().all(|d| d
            .url
            .starts_with("https://ddragon.leagueoflegends.com/cdn/16.23.1/")));
        assert!(plan
            .iter()
            .all(|d| d.path.starts_with(cache.join("ddragon").join("16.23.1"))));
        assert!(plan.iter().any(|d| d.url.ends_with("/img/map/map11.png")));
    }

    #[test]
    fn fetching_fills_the_cache_and_the_plan_empties() {
        let b = base();
        let cache = temp_dir("fetch");
        let calls = RefCell::new(0);
        let fetch = |_: &str| {
            *calls.borrow_mut() += 1;
            Ok(fake_png(480, 480))
        };
        let errors = fetch_all(&missing_assets(&b, &cache), &fetch);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(*calls.borrow(), 15);
        assert!(missing_assets(&b, &cache).is_empty());
        assert!(crate::icons::icon_sheets(&b, &cache).missing.is_empty());
    }

    #[test]
    fn a_non_png_response_is_rejected_and_nothing_is_written() {
        let b = base();
        let cache = temp_dir("notpng");
        let plan = missing_assets(&b, &cache);
        let fetch = |_: &str| Ok(b"<html>error</html>".to_vec());
        let errors = fetch_all(&plan[..1], &fetch);
        assert!(matches!(errors[0], DdragonError::NotPng { .. }));
        assert!(!plan[0].path.exists());
    }

    #[test]
    fn failures_do_not_stop_the_other_downloads() {
        let b = base();
        let cache = temp_dir("partial");
        let plan = missing_assets(&b, &cache);
        let fetch = |url: &str| {
            if url.ends_with("champion0.png") {
                Err(DdragonError::Http {
                    url: url.into(),
                    message: "offline".into(),
                })
            } else {
                Ok(fake_png(480, 144))
            }
        };
        assert_eq!(fetch_all(&plan, &fetch).len(), 1);
        assert_eq!(missing_assets(&b, &cache).len(), 1);
    }

    #[test]
    fn corrupt_or_truncated_cached_sheets_are_downloaded_again() {
        let b = base();
        let cache = temp_dir("corrupt");
        let fetch = |_: &str| Ok(fake_png(480, 144));
        assert!(fetch_all(&missing_assets(&b, &cache), &fetch).is_empty());
        let plan_all: Vec<_> = b.sprite_sheets(&cache).into_iter().collect();
        let (_, truncated) = &plan_all[0];
        let (_, garbage) = &plan_all[1];
        let full = std::fs::read(truncated).unwrap();
        std::fs::write(truncated, &full[..full.len() - 5]).unwrap();
        std::fs::write(garbage, b"<html>error</html>").unwrap();

        let plan = missing_assets(&b, &cache);
        let paths: Vec<_> = plan.iter().map(|d| &d.path).collect();
        assert_eq!(paths, vec![truncated, garbage]);
        let sheets = crate::icons::icon_sheets(&b, &cache);
        assert_eq!(sheets.missing.len(), 2, "{:?}", sheets.missing);

        assert!(fetch_all(&plan, &fetch).is_empty());
        assert!(missing_assets(&b, &cache).is_empty());
    }

    #[test]
    fn a_truncated_download_is_rejected() {
        let b = base();
        let cache = temp_dir("truncated-download");
        let plan = missing_assets(&b, &cache);
        let fetch = |_: &str| {
            let png = fake_png(480, 144);
            Ok(png[..png.len() - 5].to_vec())
        };
        assert!(matches!(
            fetch_all(&plan[..1], &fetch)[0],
            DdragonError::NotPng { .. }
        ));
        assert!(!plan[0].path.exists());
    }

    #[test]
    fn squares_are_downloaded_once_into_the_patch_folder() {
        let b = base();
        let cache = temp_dir("square");
        let ahri = ChampionId("Ahri".into());
        let calls = RefCell::new(Vec::new());
        let fetch = |url: &str| {
            calls.borrow_mut().push(url.to_string());
            Ok(fake_png(120, 120))
        };
        let p = ensure_square(&b, &cache, &ahri, &fetch).unwrap();
        let again = ensure_square(&b, &cache, &ahri, &fetch).unwrap();
        assert_eq!(p, again);
        assert_eq!(
            calls.borrow().as_slice(),
            ["https://ddragon.leagueoflegends.com/cdn/16.23.1/img/champion/Ahri.png"]
        );
        assert!(p.ends_with(Path::new("16.23.1").join("champion").join("Ahri.png")));
    }
}
