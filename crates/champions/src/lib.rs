//! Base of all champions and items, from Riot's Data Dragon.
//!
//! A snapshot (`data/champion.json`, `data/item.json`) is bundled so tests and the
//! app work offline. The `refresh` binary (feature `refresh`) updates it and downloads
//! the icon sprite sheets into `.cache/ddragon/{version}/sprite/` (never committed).

use core_model::{ChampionId, ItemId};
use serde::Deserialize;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

const CDN: &str = "https://ddragon.leagueoflegends.com/cdn";
const BUNDLED_CHAMPIONS: &str = include_str!("../data/champion.json");
const BUNDLED_ITEMS: &str = include_str!("../data/item.json");

/// Names GRID (or players) use that don't normalise to the Data Dragon `id` or `name`.
const CHAMPION_ALIASES: &[(&str, &str)] = &[
    ("nunu", "Nunu"),
    ("renata", "Renata"),
    ("wukong", "MonkeyKing"),
];

/// Item names GRID reports that Data Dragon has since renamed: GRID name → current name.
const ITEM_ALIASES: &[(&str, &str)] = &[
    ("Luden's Companion", "Luden's Echo"),
    (
        "Unleashed Teleport",
        "Unleashed Teleport (Top Lane Quest Reward)",
    ),
];

#[derive(Debug, thiserror::Error)]
pub enum ChampionsError {
    #[error("could not parse Data Dragon {file}: {source}")]
    Parse {
        file: &'static str,
        #[source]
        source: serde_json::Error,
    },
    #[error("champion {id} has a non-numeric key {key:?}")]
    BadKey { id: String, key: String },
    #[error("item id {0:?} is not a number")]
    BadItemId(String),
}

/// Where an icon sits on a Data Dragon sprite sheet.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, Deserialize)]
pub struct SpriteRef {
    /// Sheet file name, e.g. `"champion2.png"`.
    #[serde(rename = "sprite")]
    pub sheet: String,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Champion {
    pub id: ChampionId,
    /// LCU / Data Dragon numeric key, e.g. 62 for Wukong.
    pub key: u32,
    pub name: String,
    pub tags: Vec<String>,
    pub icon: SpriteRef,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: ItemId,
    pub name: String,
    pub gold_total: u32,
    pub tags: Vec<String>,
    pub from: Vec<ItemId>,
    pub into: Vec<ItemId>,
    /// Legendary (depth 3) or upgraded boots (depth ≥ 2 with the `Boots` tag).
    pub is_completed: bool,
    /// Buyable in the Summoner's Rift shop (the library filter in the spec).
    pub on_rift: bool,
    /// Available on the Summoner's Rift map at all (true for 0-gold trinkets too).
    pub on_map: bool,
    pub icon: SpriteRef,
}

#[derive(Debug)]
pub struct Champions {
    version: String,
    champions: Vec<Champion>,
    by_id: HashMap<String, usize>,
    by_key: HashMap<u32, usize>,
    by_name: HashMap<String, usize>,
    items: Vec<Item>,
    item_by_id: HashMap<ItemId, usize>,
    item_by_name: HashMap<String, usize>,
    /// Indices of the canonical item for each name (mode/quest variants share names).
    canonical: Vec<bool>,
}

/// Lowercase, keep only letters and digits: "K'Sante" → "ksante", "Dr. Mundo" → "drmundo".
fn normalise(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[derive(Deserialize)]
struct RawFile<T> {
    version: String,
    data: HashMap<String, T>,
}

#[derive(Deserialize)]
struct RawChampion {
    id: String,
    key: String,
    name: String,
    #[serde(default)]
    tags: Vec<String>,
    image: SpriteRef,
}

#[derive(Deserialize)]
struct RawGold {
    total: u32,
    purchasable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawItem {
    name: String,
    gold: RawGold,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    from: Vec<String>,
    #[serde(default)]
    into: Vec<String>,
    depth: Option<u8>,
    #[serde(default)]
    maps: HashMap<String, bool>,
    in_store: Option<bool>,
    required_champion: Option<String>,
    #[serde(default)]
    hide_from_all: bool,
    image: SpriteRef,
}

fn ids(raw: &[String]) -> Vec<ItemId> {
    // `from`/`into` may name mode-specific items; skip anything that isn't numeric.
    raw.iter()
        .filter_map(|s| s.parse().ok())
        .map(ItemId)
        .collect()
}

impl Champions {
    /// The snapshot bundled with the crate.
    pub fn load_bundled() -> Result<Self, ChampionsError> {
        Self::from_json(BUNDLED_CHAMPIONS, BUNDLED_ITEMS)
    }

    /// Build from Data Dragon `champion.json` and `item.json` text.
    pub fn from_json(champion_json: &str, item_json: &str) -> Result<Self, ChampionsError> {
        let raw: RawFile<RawChampion> =
            serde_json::from_str(champion_json).map_err(|source| ChampionsError::Parse {
                file: "champion.json",
                source,
            })?;
        let mut champions = raw
            .data
            .into_values()
            .map(|c| {
                let key = c.key.parse().map_err(|_| ChampionsError::BadKey {
                    id: c.id.clone(),
                    key: c.key.clone(),
                })?;
                Ok(Champion {
                    id: ChampionId(c.id),
                    key,
                    name: c.name,
                    tags: c.tags,
                    icon: c.image,
                })
            })
            .collect::<Result<Vec<_>, ChampionsError>>()?;
        champions.sort_by(|a, b| a.name.cmp(&b.name));

        let mut by_id = HashMap::new();
        let mut by_key = HashMap::new();
        let mut by_name = HashMap::new();
        for (i, c) in champions.iter().enumerate() {
            by_id.insert(c.id.0.clone(), i);
            by_key.insert(c.key, i);
            by_name.insert(normalise(&c.name), i);
            by_name.insert(normalise(&c.id.0), i);
        }
        for (alias, id) in CHAMPION_ALIASES {
            if let Some(&i) = by_id.get(*id) {
                by_name.insert((*alias).to_string(), i);
            }
        }

        let raw_items: RawFile<RawItem> =
            serde_json::from_str(item_json).map_err(|source| ChampionsError::Parse {
                file: "item.json",
                source,
            })?;
        let mut items = raw_items
            .data
            .into_iter()
            .map(|(id, it)| {
                let id = ItemId(
                    id.parse()
                        .map_err(|_| ChampionsError::BadItemId(id.clone()))?,
                );
                let on_map =
                    it.maps.get("11").copied().unwrap_or(false) && it.in_store != Some(false);
                let on_rift = on_map
                    && it.gold.purchasable
                    && it.required_champion.is_none()
                    && it.in_store != Some(false)
                    && !it.hide_from_all
                    && it.gold.total > 0;
                let depth = it.depth.unwrap_or(1);
                let boots = it.tags.iter().any(|t| t == "Boots");
                Ok(Item {
                    id,
                    is_completed: depth >= 3 || (boots && depth >= 2),
                    on_rift,
                    on_map,
                    name: it.name,
                    gold_total: it.gold.total,
                    tags: it.tags,
                    from: ids(&it.from),
                    into: ids(&it.into),
                    icon: it.image,
                })
            })
            .collect::<Result<Vec<_>, ChampionsError>>()?;
        // Rift shop items first, then anything on the Rift map, then by id: the first item
        // under a name is the canonical Summoner's Rift one (base ids beat 32xxxx/66xxxx variants).
        items.sort_by_key(|i| (!i.on_rift, !i.on_map, i.id));

        let mut item_by_id = HashMap::new();
        let mut item_by_name = HashMap::new();
        let mut canonical = vec![false; items.len()];
        for (i, it) in items.iter().enumerate() {
            item_by_id.insert(it.id, i);
            if let std::collections::hash_map::Entry::Vacant(slot) =
                item_by_name.entry(normalise(&it.name))
            {
                slot.insert(i);
                canonical[i] = true;
            }
        }
        for (alias, name) in ITEM_ALIASES {
            if let Some(&i) = item_by_name.get(&normalise(name)) {
                item_by_name.entry(normalise(alias)).or_insert(i);
            }
        }

        Ok(Self {
            version: raw.version,
            champions,
            by_id,
            by_key,
            by_name,
            items,
            item_by_id,
            item_by_name,
            canonical,
        })
    }

    /// Data Dragon version of the snapshot, e.g. `"16.23.1"`.
    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn by_id(&self, id: &ChampionId) -> Option<&Champion> {
        self.by_id.get(&id.0).map(|&i| &self.champions[i])
    }

    /// LCU numeric champion id.
    pub fn by_key(&self, key: u32) -> Option<&Champion> {
        self.by_key.get(&key).map(|&i| &self.champions[i])
    }

    /// GRID or human spelling → champion ("K'Sante", "Wukong", "Nunu & Willump", …).
    pub fn resolve_name(&self, name: &str) -> Option<&Champion> {
        let key = normalise(name);
        if key.is_empty() {
            return None;
        }
        self.by_name.get(&key).map(|&i| &self.champions[i])
    }

    /// All champions, sorted by name.
    pub fn all(&self) -> impl Iterator<Item = &Champion> {
        self.champions.iter()
    }

    pub fn item(&self, id: &ItemId) -> Option<&Item> {
        self.item_by_id.get(id).map(|&i| &self.items[i])
    }

    /// GRID item name → item, preferring the Summoner's Rift version over mode variants.
    pub fn resolve_item_name(&self, name: &str) -> Option<&Item> {
        let key = normalise(name);
        if key.is_empty() {
            return None;
        }
        self.item_by_name.get(&key).map(|&i| &self.items[i])
    }

    /// Items buyable in the Summoner's Rift shop, one per name (the library list).
    pub fn rift_items(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .zip(&self.canonical)
            .filter(|(i, &canon)| canon && i.on_rift)
            .map(|(i, _)| i)
    }

    /// Completed Summoner's Rift items (legendaries and upgraded boots).
    pub fn completed_items(&self) -> impl Iterator<Item = &Item> {
        self.rift_items().filter(|i| i.is_completed)
    }

    /// Every sprite sheet the champions and Rift items use, with its cache path
    /// `{cache_root}/ddragon/{version}/sprite/{sheet}`, sorted by name.
    pub fn sprite_sheets(&self, cache_root: &Path) -> Vec<(String, PathBuf)> {
        let dir = self.patch_dir(cache_root).join("sprite");
        let mut names: Vec<String> = self
            .champions
            .iter()
            .map(|c| c.icon.sheet.clone())
            .chain(self.rift_items().map(|i| i.icon.sheet.clone()))
            .collect();
        names.sort();
        names.dedup();
        names
            .into_iter()
            .map(|n| (n.clone(), dir.join(n)))
            .collect()
    }

    /// `{cache_root}/ddragon/{version}`: every downloaded asset of this patch, so two
    /// patches can coexist.
    pub fn patch_dir(&self, cache_root: &Path) -> PathBuf {
        cache_root.join("ddragon").join(&self.version)
    }

    /// Where the Summoner's Rift minimap ([`Self::minimap_url`]) is cached.
    pub fn minimap_path(&self, cache_root: &Path) -> PathBuf {
        self.patch_dir(cache_root).join("map11.png")
    }

    /// Where a full champion square ([`Self::square_url`]) is cached once downloaded.
    pub fn square_path(&self, cache_root: &Path, id: &ChampionId) -> PathBuf {
        self.patch_dir(cache_root)
            .join("champion")
            .join(format!("{}.png", id.0))
    }

    /// Download URL of a sprite sheet for this version.
    pub fn sprite_url(&self, sheet: &str) -> String {
        format!("{CDN}/{}/img/sprite/{sheet}", self.version)
    }

    /// Full 120×120 champion square, for portraits of 64 px and up.
    pub fn square_url(&self, id: &ChampionId) -> String {
        format!("{CDN}/{}/img/champion/{}.png", self.version, id.0)
    }

    /// Summoner's Rift minimap image.
    pub fn minimap_url(&self) -> String {
        format!("{CDN}/{}/img/map/map11.png", self.version)
    }
}

/// Folder of the GRID data clone: `STL_DATA_DIR` (passed in as `env`) if set and not
/// empty, else `../stl-hackathon-2026-grid-starter`. Relative paths are taken from the
/// workspace root, not the current directory (`cargo test` runs from each crate's folder).
pub fn stl_data_dir(env: Option<&OsStr>, workspace_root: &Path) -> PathBuf {
    match env.filter(|v| !v.is_empty()).map(Path::new) {
        Some(dir) if dir.is_absolute() => dir.to_path_buf(),
        Some(dir) => workspace_root.join(dir),
        None => workspace_root
            .join("..")
            .join("stl-hackathon-2026-grid-starter"),
    }
}

/// Width and height from a PNG header, or `None` if it isn't a PNG.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < 24 || bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}
