//! Downloads Riot's Data Dragon images into the cache (sprite sheets, minimap,
//! large champion squares). Riot assets: they live in the cache, never in git.
//!
//! Network access goes through a `fetch` function so everything here is tested
//! offline; [`http_get`] is the real one.

use champions::{png_size, Champions};
use core_model::ChampionId;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum DdragonError {
    #[error("download of {url} failed: {message}")]
    Http { url: String, message: String },
    #[error("{url} did not return a PNG image")]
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

/// Sprite sheets and the minimap that aren't cached yet (14 sheets + 1 map, ~5 MB).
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
        .filter(|d| !d.path.exists())
        .collect()
}

/// Fetch one PNG and write it atomically (temp file, then rename), so a half-written
/// sheet is never picked up by `icon_sheets`.
pub fn fetch_png(
    d: &Download,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, DdragonError>,
) -> Result<(), DdragonError> {
    let bytes = fetch(&d.url)?;
    if png_size(&bytes).is_none() {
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
    if !path.exists() {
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
