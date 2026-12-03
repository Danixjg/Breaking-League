//! Download Data Dragon assets.
//!
//! ```text
//! cargo run -p champions --features refresh --bin refresh                 # sheets + minimap for the bundled patch
//! cargo run -p champions --features refresh --bin refresh -- --snapshot   # also update data/*.json to the latest patch
//! cargo run -p champions --features refresh --bin refresh -- --cache D:\bl-cache
//! ```
//!
//! Sheets go to `{cache}/ddragon/{version}/sprite/` (default cache `.cache`, or `BL_CACHE_DIR`).
//! They are Riot assets: never commit them.

use champions::{png_size, Champions};
use std::error::Error;
use std::io::Read;
use std::path::{Path, PathBuf};

type Res<T> = Result<T, Box<dyn Error>>;

fn get(agent: &ureq::Agent, url: &str) -> Res<Vec<u8>> {
    let mut body = Vec::new();
    agent
        .get(url)
        .call()?
        .into_body()
        .into_reader()
        .read_to_end(&mut body)?;
    Ok(body)
}

fn main() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let mut snapshot = false;
    let mut cache = std::env::var("BL_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(".cache"));
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--snapshot" => snapshot = true,
            "--cache" => cache = PathBuf::from(args.next().ok_or("--cache needs a directory")?),
            other => return Err(format!("unknown argument {other:?}").into()),
        }
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().build().into();

    let base = if snapshot {
        let versions: Vec<String> = serde_json::from_slice(&get(
            &agent,
            "https://ddragon.leagueoflegends.com/api/versions.json",
        )?)?;
        let latest = versions.first().ok_or("versions.json is empty")?;
        let cdn = format!("https://ddragon.leagueoflegends.com/cdn/{latest}/data/en_US");
        let champion_json = String::from_utf8(get(&agent, &format!("{cdn}/champion.json"))?)?;
        let item_json = String::from_utf8(get(&agent, &format!("{cdn}/item.json"))?)?;
        let parsed = Champions::from_json(&champion_json, &item_json)?;
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
        std::fs::write(data.join("champion.json"), champion_json)?;
        std::fs::write(data.join("item.json"), item_json)?;
        println!("snapshot updated to {latest} (rebuild to bundle it)");
        parsed
    } else {
        Champions::load_bundled()?
    };

    let mut downloads: Vec<(String, PathBuf)> = base
        .sprite_sheets(&cache)
        .into_iter()
        .map(|(name, path)| (base.sprite_url(&name), path))
        .collect();
    downloads.push((
        base.minimap_url(),
        cache.join("ddragon").join(base.version()).join("map11.png"),
    ));
    for (url, path) in downloads {
        if path.exists() {
            continue;
        }
        let bytes = get(&agent, &url)?;
        let (w, h) = png_size(&bytes).ok_or_else(|| format!("{url} is not a PNG"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, &bytes)?;
        println!("{} ({w}×{h})", path.display());
    }
    println!(
        "Data Dragon {} ready in {}",
        base.version(),
        cache.display()
    );
    Ok(())
}
