//! Tests for the champion and item base (bundled Data Dragon 16.23.1 snapshot).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use champions::{Champions, SpriteRef};
use core_model::{ChampionId, ItemId};
use std::path::Path;

fn base() -> Champions {
    Champions::load_bundled().expect("bundled snapshot parses")
}

#[test]
fn bundled_snapshot_loads() {
    let c = base();
    assert_eq!(c.version(), "16.23.1");
    assert_eq!(c.all().count(), 173);
}

#[test]
fn lookup_by_id_and_lcu_key() {
    let c = base();
    let wukong = c.by_id(&ChampionId("MonkeyKing".into())).expect("Wukong");
    assert_eq!(wukong.name, "Wukong");
    assert_eq!(wukong.key, 62);
    assert_eq!(c.by_key(62).map(|x| x.id.0.as_str()), Some("MonkeyKing"));
    assert_eq!(c.by_key(897).map(|x| x.id.0.as_str()), Some("KSante"));
    assert!(c.by_key(0).is_none());
    assert!(wukong.tags.iter().any(|t| t == "Fighter"));
}

#[test]
fn resolve_name_handles_grid_spellings() {
    let c = base();
    let cases = [
        ("Wukong", "MonkeyKing"),
        ("wukong", "MonkeyKing"),
        ("MonkeyKing", "MonkeyKing"),
        ("K'Sante", "KSante"),
        ("ksante", "KSante"),
        ("Kai'Sa", "Kaisa"),
        ("Nunu & Willump", "Nunu"),
        ("Nunu", "Nunu"),
        ("Renata Glasc", "Renata"),
        ("Renata", "Renata"),
        ("Dr. Mundo", "DrMundo"),
        ("Xin Zhao", "XinZhao"),
        ("Bel'Veth", "Belveth"),
        ("LeBlanc", "Leblanc"),
        ("  Lee Sin ", "LeeSin"),
    ];
    for (name, id) in cases {
        let found = c.resolve_name(name).map(|x| x.id.0.clone());
        assert_eq!(found.as_deref(), Some(id), "{name:?}");
    }
    assert!(c.resolve_name("Not A Champion").is_none());
    assert!(c.resolve_name("").is_none());
}

#[test]
fn champion_icons_point_into_sprite_sheets() {
    let c = base();
    for champ in c.all() {
        let SpriteRef { sheet, x, y, w, h } = &champ.icon;
        assert!(
            sheet.starts_with("champion") && sheet.ends_with(".png"),
            "{sheet}"
        );
        assert_eq!((*w, *h), (48, 48), "{}", champ.name);
        assert!(x + w <= 480 && y + h <= 480, "{} at {x},{y}", champ.name);
    }
}

#[test]
fn items_resolve_by_grid_name() {
    let c = base();
    let cases = [
        ("Kaenic Rookern", 2504),
        ("Jak'Sho, The Protean", 6665),
        ("Mercury's Treads", 3111),
        ("Plated Steelcaps", 3047),
        ("kaenic rookern", 2504),
        ("Stealth Ward", 3340),
        // Renamed items: GRID still reports the old names (alias table).
        ("Luden's Companion", 6655),
        ("Unleashed Teleport", 1220),
    ];
    for (name, id) in cases {
        assert_eq!(
            c.resolve_item_name(name).map(|i| i.id),
            Some(ItemId(id)),
            "{name:?}"
        );
    }
    // Role-quest rewards show up in GRID inventories; they resolve but aren't shop items.
    let quest = c
        .resolve_item_name("Top Lane Quest Reward")
        .expect("quest reward");
    assert_eq!(quest.id, ItemId(1221));
    assert!(!quest.on_rift && !quest.is_completed);
    assert!(c.resolve_item_name("Not An Item").is_none());
    let rookern = c.item(&ItemId(2504)).expect("Kaenic Rookern by id");
    assert_eq!(rookern.gold_total, 2900);
    assert!(rookern.into.is_empty());
}

#[test]
fn completed_items_are_legendaries_and_upgraded_boots() {
    let c = base();
    let completed = |name: &str| c.resolve_item_name(name).map(|i| i.is_completed);
    assert_eq!(completed("Kaenic Rookern"), Some(true));
    assert_eq!(completed("Iceborn Gauntlet"), Some(true));
    assert_eq!(completed("Plated Steelcaps"), Some(true));
    assert_eq!(completed("Mercury's Treads"), Some(true));
    assert_eq!(completed("Boots"), Some(false));
    assert_eq!(completed("Long Sword"), Some(false));
    assert_eq!(completed("Doran's Blade"), Some(false));
    assert_eq!(completed("Stealth Ward"), Some(false));
    assert!(c.completed_items().all(|i| i.is_completed && i.on_rift));
}

#[test]
fn rift_items_match_the_library_filter() {
    let c = base();
    let rift: Vec<_> = c.rift_items().collect();
    assert_eq!(rift.len(), 221, "Summoner's Rift shop items on 16.23.1");
    assert!(rift.iter().all(|i| i.gold_total > 0 && i.on_rift));
    for item in &rift {
        let SpriteRef { sheet, x, y, w, h } = &item.icon;
        assert!(sheet.starts_with("item"), "{sheet}");
        assert!(x + w <= 480 && y + h <= 480, "{} at {x},{y}", item.name);
    }
}

#[test]
fn sprite_sheets_are_listed_per_patch() {
    let c = base();
    let sheets = c.sprite_sheets(Path::new("cache"));
    let names: Vec<_> = sheets.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(sheets.len(), 14, "{names:?}");
    assert!(names.contains(&"champion0.png") && names.contains(&"item8.png"));
    for (name, path) in &sheets {
        assert_eq!(
            path,
            &Path::new("cache")
                .join("ddragon")
                .join("16.23.1")
                .join("sprite")
                .join(name)
        );
    }
    assert_eq!(
        c.sprite_url("item3.png"),
        "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/sprite/item3.png"
    );
    assert_eq!(
        c.square_url(&ChampionId("KSante".into())),
        "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/champion/KSante.png"
    );
}

#[test]
fn cache_layout_keeps_each_patch_in_its_own_folder() {
    let c = base();
    let cache = Path::new("cache");
    let patch = cache.join("ddragon").join("16.23.1");
    assert_eq!(c.patch_dir(cache), patch);
    assert_eq!(c.minimap_path(cache), patch.join("map11.png"));
    assert_eq!(
        c.square_path(cache, &ChampionId("KSante".into())),
        patch.join("champion").join("KSante.png")
    );
    // Sheets sit under the same patch folder.
    let (_, sheet) = &c.sprite_sheets(cache)[0];
    assert!(sheet.starts_with(&patch));
}

#[test]
fn data_dir_defaults_to_the_sibling_clone_and_resolves_against_the_workspace() {
    use champions::stl_data_dir;
    let root = Path::new("ws").join("Breaking-League");
    assert_eq!(
        stl_data_dir(None, &root),
        root.join("..").join("stl-hackathon-2026-grid-starter")
    );
    assert_eq!(
        stl_data_dir(Some("../grid".as_ref()), &root),
        root.join("../grid")
    );
    assert_eq!(
        stl_data_dir(Some("".as_ref()), &root),
        stl_data_dir(None, &root)
    );
    let abs = std::env::temp_dir().join("grid");
    assert_eq!(stl_data_dir(Some(abs.as_os_str()), &root), abs);
}

/// Every LoL champion GRID has seen resolves. `STL_DATA_DIR=... cargo test -- --ignored`
#[test]
#[ignore = "needs STL_DATA_DIR"]
fn every_grid_champion_resolves() {
    let dir = champions::stl_data_dir(
        std::env::var_os("STL_DATA_DIR").as_deref(),
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    );
    let mut reader = csv::Reader::from_path(dir.join("meta").join("characters.csv"))
        .expect("characters.csv (clone the data repo or set STL_DATA_DIR)");
    let c = base();
    let mut seen = 0;
    let mut missing = Vec::new();
    for row in reader.deserialize::<std::collections::HashMap<String, String>>() {
        let row = row.expect("row");
        if row["title"] != "lol" {
            continue;
        }
        seen += 1;
        if c.resolve_name(&row["name"]).is_none() {
            missing.push(row["name"].clone());
        }
    }
    assert_eq!(seen, 155);
    assert!(missing.is_empty(), "unresolved: {missing:?}");
}

/// After `cargo run -p champions --bin refresh`, every icon lies inside its downloaded sheet.
#[test]
#[ignore = "needs sheets downloaded by the refresh binary"]
fn icons_fit_downloaded_sheets() {
    // Tests run from the crate folder; the cache lives at the workspace root.
    let cache = std::env::var("BL_CACHE_DIR")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../.cache").into());
    let c = base();
    let sizes: std::collections::HashMap<String, (u32, u32)> = c
        .sprite_sheets(Path::new(&cache))
        .into_iter()
        .map(|(name, path)| {
            let size =
                champions::png_size(&std::fs::read(&path).expect("sheet downloaded")).expect("png");
            (name, size)
        })
        .collect();
    let icons = c
        .all()
        .map(|x| (&x.name, &x.icon))
        .chain(c.rift_items().map(|x| (&x.name, &x.icon)));
    for (name, icon) in icons {
        let (w, h) = sizes[&icon.sheet];
        assert!(
            u32::from(icon.x + icon.w) <= w && u32::from(icon.y + icon.h) <= h,
            "{name}"
        );
    }
}

#[test]
fn png_size_reads_the_header() {
    let mut png = vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R',
    ];
    png.extend_from_slice(&480u32.to_be_bytes());
    png.extend_from_slice(&144u32.to_be_bytes());
    assert_eq!(champions::png_size(&png), Some((480, 144)));
    assert_eq!(champions::png_size(b"not a png"), None);
}
