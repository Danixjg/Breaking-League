//! Cloud9's `meta/games.csv` and `meta/rosters.csv` (LoL rows only), and a
//! cross-check of our records against them.

use crate::error::GridError;
use crate::record::SeriesData;
use champions::Champions;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
pub struct MetaGame {
    pub title: String,
    pub series_id: String,
    pub game_id: String,
    pub game_number: u8,
    pub patch: String,
    pub winner_team_id: String,
    pub session: u8,
    /// `"True"` / `"False"`.
    pub session_valid: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MetaRoster {
    pub title: String,
    pub series_id: String,
    pub game_id: String,
    pub team_id: String,
    pub side: String,
    pub player_id: String,
    pub character_name: String,
    pub session: u8,
}

/// `meta/games.csv` and `meta/rosters.csv`, grouped by series id.
#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub games: BTreeMap<String, Vec<MetaGame>>,
    pub rosters: BTreeMap<String, Vec<MetaRoster>>,
}

fn load_lol<T: DeserializeOwned>(
    path: &Path,
    title: impl Fn(&T) -> &str,
) -> Result<Vec<T>, GridError> {
    let csv_err = |source| GridError::Csv {
        path: path.to_path_buf(),
        source,
    };
    let mut out = Vec::new();
    for row in csv::Reader::from_path(path).map_err(csv_err)?.deserialize() {
        let row: T = row.map_err(csv_err)?;
        if title(&row) == "lol" {
            out.push(row);
        }
    }
    Ok(out)
}

impl Meta {
    pub fn load(data_dir: &Path) -> Result<Self, GridError> {
        let meta = data_dir.join("meta");
        let mut out = Meta::default();
        for g in load_lol(&meta.join("games.csv"), |g: &MetaGame| &g.title)? {
            out.games.entry(g.series_id.clone()).or_default().push(g);
        }
        for r in load_lol(&meta.join("rosters.csv"), |r: &MetaRoster| &r.title)? {
            out.rosters.entry(r.series_id.clone()).or_default().push(r);
        }
        Ok(out)
    }

    /// Every disagreement between `series` and the meta tables, in words.
    /// Empty means they agree.
    pub fn cross_check(&self, series: &SeriesData, champions: &Champions) -> Vec<String> {
        let sid = &series.series_id.0;
        let mut problems = Vec::new();
        let meta_games: BTreeMap<(u8, &str), &MetaGame> = self
            .games
            .get(sid)
            .into_iter()
            .flatten()
            .map(|g| ((g.session, g.game_id.as_str()), g))
            .collect();
        let ours: BTreeMap<(u8, &str), _> = series
            .games()
            .map(|g| ((g.game.session, g.game.game_id.0.as_str()), g))
            .collect();
        let a: BTreeSet<_> = meta_games.keys().collect();
        let b: BTreeSet<_> = ours.keys().collect();
        if a != b {
            problems.push(format!("{sid}: games differ, meta {a:?} vs ours {b:?}"));
        }
        for (key, g) in &ours {
            let Some(m) = meta_games.get(key) else {
                continue;
            };
            if m.game_number != g.game.game_number {
                problems.push(format!(
                    "{sid} {key:?}: game_number meta {} vs ours {}",
                    m.game_number, g.game.game_number
                ));
            }
            if (m.session_valid == "True") != g.game.valid {
                problems.push(format!("{sid} {key:?}: valid flag differs"));
            }
            let winner = g
                .winner
                .and_then(|s| g.teams.iter().find(|t| t.2 == s))
                .map(|t| t.0 .0.as_str())
                .unwrap_or("");
            if m.winner_team_id != winner {
                problems.push(format!(
                    "{sid} {key:?}: winner meta {:?} vs ours {winner:?}",
                    m.winner_team_id
                ));
            }
            let roster: BTreeSet<(String, String)> = self
                .rosters
                .get(sid)
                .into_iter()
                .flatten()
                .filter(|r| (r.session, r.game_id.as_str()) == *key && !r.character_name.is_empty())
                .map(|r| {
                    let champ = champions
                        .resolve_name(&r.character_name)
                        .map(|c| c.id.0.clone())
                        .unwrap_or_else(|| format!("?{}", r.character_name));
                    (r.player_id.clone(), champ)
                })
                .collect();
            let picks: BTreeSet<(String, String)> = g
                .participants
                .iter()
                .map(|p| (p.player.0.clone(), p.champion.0.clone()))
                .collect();
            if roster != picks {
                problems.push(format!(
                    "{sid} {key:?}: participants meta {roster:?} vs ours {picks:?}"
                ));
            }
        }
        problems
    }
}
