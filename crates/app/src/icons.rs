//! Icon view models: where every champion and item icon sits on the Data Dragon
//! sprite sheets, and where the cached sheets are on disk.
//!
//! The frontend loads both once per session (`icon_index`, `icon_sheets`) and the
//! `<Icon>` component turns them into CSS (`ui/src/lib/icon.ts`).

use champions::{png_size, Champions, SpriteRef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// A 48×48 icon's place on a sprite sheet (mirror of `champions::SpriteRef`).
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub sheet: String,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl From<&SpriteRef> for Sprite {
    fn from(s: &SpriteRef) -> Self {
        Self {
            sheet: s.sheet.clone(),
            x: s.x,
            y: s.y,
            w: s.w,
            h: s.h,
        }
    }
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct IconEntry {
    /// Display name, used for `aria-label` and the initials fallback.
    pub name: String,
    pub sprite: Sprite,
}

/// Every icon the UI can draw. Champions are keyed by Data Dragon id ("MonkeyKing"),
/// items by their numeric id as a string ("3078").
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct IconIndex {
    pub version: String,
    pub champions: BTreeMap<String, IconEntry>,
    pub items: BTreeMap<String, IconEntry>,
}

pub fn icon_index(base: &Champions) -> IconIndex {
    IconIndex {
        version: base.version().to_string(),
        champions: base
            .all()
            .map(|c| {
                (
                    c.id.0.clone(),
                    IconEntry {
                        name: c.name.clone(),
                        sprite: (&c.icon).into(),
                    },
                )
            })
            .collect(),
        items: base
            .rift_items()
            .map(|i| {
                (
                    i.id.0.to_string(),
                    IconEntry {
                        name: i.name.clone(),
                        sprite: (&i.icon).into(),
                    },
                )
            })
            .collect(),
    }
}

/// A cached sprite sheet. `path` is an absolute file path; the frontend turns it into
/// an asset-protocol URL with `convertFileSrc`.
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SheetInfo {
    pub sheet: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct IconSheets {
    pub version: String,
    /// Sheets present in the cache, with their real pixel size.
    pub sheets: Vec<SheetInfo>,
    /// Sheets not downloaded yet: icons on them render as initials.
    pub missing: Vec<String>,
}

/// Size of a cached sheet from its PNG header; `None` if it's missing, corrupt
/// or truncated (then it's downloaded again).
fn cached_png_size(path: &Path) -> Option<(u32, u32)> {
    if !crate::ddragon::cached_png_ok(path) {
        return None;
    }
    let mut header = [0u8; 24];
    let mut file = std::fs::File::open(path).ok()?;
    file.read_exact(&mut header).ok()?;
    png_size(&header)
}

pub fn icon_sheets(base: &Champions, cache_dir: &Path) -> IconSheets {
    let mut sheets = Vec::new();
    let mut missing = Vec::new();
    for (sheet, path) in base.sprite_sheets(cache_dir) {
        match cached_png_size(&path) {
            Some((width, height)) => sheets.push(SheetInfo {
                sheet,
                path: path.to_string_lossy().into_owned(),
                width,
                height,
            }),
            None => missing.push(sheet),
        }
    }
    IconSheets {
        version: base.version().to_string(),
        sheets,
        missing,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::test_support::{fake_png, temp_dir as temp_cache};

    fn base() -> Champions {
        Champions::load_bundled().unwrap()
    }

    #[test]
    fn index_has_every_champion_and_rift_item_with_names() {
        let idx = icon_index(&base());
        assert_eq!(idx.version, "16.23.1");
        assert_eq!(idx.champions.len(), 173);
        assert_eq!(idx.items.len(), 221);
        let wukong = &idx.champions["MonkeyKing"];
        assert_eq!(wukong.name, "Wukong");
        assert_eq!(wukong.sprite.w, 48);
        assert!(wukong.sprite.sheet.starts_with("champion"));
        let thornmail = &idx.items["3075"];
        assert_eq!(thornmail.name, "Thornmail");
        assert!(thornmail.sprite.sheet.starts_with("item"));
        // Mode variants of the same item are not in the index.
        assert!(!idx.items.contains_key("323075"));
    }

    #[test]
    fn sheets_report_cached_sizes_and_missing_files() {
        let b = base();
        let cache = temp_cache("sheets");
        let all = b.sprite_sheets(&cache);
        assert_eq!(all.len(), 14);
        // Cache only the first sheet.
        let (first, path) = &all[0];
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, fake_png(480, 144)).unwrap();

        let s = icon_sheets(&b, &cache);
        assert_eq!(s.sheets.len(), 1);
        assert_eq!(&s.sheets[0].sheet, first);
        assert_eq!((s.sheets[0].width, s.sheets[0].height), (480, 144));
        assert!(Path::new(&s.sheets[0].path).is_absolute());
        assert_eq!(s.missing.len(), 13);
        assert!(!s.missing.contains(first));
    }

    #[test]
    fn a_truncated_sheet_counts_as_missing() {
        let b = base();
        let cache = temp_cache("truncated");
        let (_, path) = &b.sprite_sheets(&cache)[0];
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"\x89PNG").unwrap();
        assert_eq!(icon_sheets(&b, &cache).missing.len(), 14);
    }
}
