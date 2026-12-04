//! Builds screen view model: an `itemization::BuildPlan` → what the screen shows
//! (damage-profile bar, recommended path with rates and lifts, situational items
//! with when to buy them, the comp-type comparison and a pro example).

use crate::scout::ScoutGame;
use crate::vm::Role;
use champions::Champions;
use core_model::{ChampionId, GameRef, ItemId, PlayerId};
use itemization::{damage_profile, Bucket, BuildPlan, ItemModel, ItemPick, ItemReason, PlanNote};
use serde::Serialize;

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ChampionChip {
    pub champion: String,
    pub name: String,
}

/// The enemy team's damage mix: one bar split magic / physical / utility.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ProfileBar {
    pub magic: u8,
    pub physical: u8,
    pub utility: u8,
    /// Champions the damage table knows (a partial team during champ select).
    pub known: u8,
    /// "Magic-heavy", "Physical-heavy" or "Mixed".
    pub bucket: String,
    /// Extra traits: "Healing-heavy", "Crit carry", "2 tanks".
    pub traits: Vec<String>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ItemRow {
    pub item: u32,
    pub name: String,
    /// Rate in this situation, in percent.
    pub rate: i32,
    /// Rate over all games, in percent.
    pub overall: i32,
    /// `rate / overall` when it's a situational lift ("×1.8 vs this comp").
    pub lift: Option<String>,
    pub sample: u32,
    /// Median first purchase, "14:30".
    pub when: Option<String>,
    /// Why it's here: "Core", "vs magic-heavy comps", "vs Ahri".
    pub reason: String,
}

/// Recommended items for one comp type (the comparison table's column).
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct CompColumn {
    pub bucket: String,
    pub current: bool,
    pub items: Vec<ItemRow>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct TimedItem {
    pub at: String,
    pub item: u32,
    pub name: String,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct ProExampleView {
    /// "Series 2754338 · game 2".
    pub game: String,
    pub player: String,
    pub items: Vec<TimedItem>,
}

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct BuildsView {
    pub champion: ChampionChip,
    pub role: Role,
    pub enemies: Vec<ChampionChip>,
    pub profile: ProfileBar,
    pub boots: Option<ItemRow>,
    pub core: Vec<ItemRow>,
    pub situational: Vec<ItemRow>,
    pub comparison: Vec<CompColumn>,
    pub pro_example: Option<ProExampleView>,
    pub notes: Vec<String>,
    /// No trained item model: everything above is empty.
    pub model_missing: bool,
}

fn champ(champions: &Champions, id: &ChampionId) -> ChampionChip {
    ChampionChip {
        champion: id.0.clone(),
        name: champions
            .by_id(id)
            .map_or_else(|| id.0.clone(), |c| c.name.clone()),
    }
}

fn item_name(champions: &Champions, id: ItemId) -> String {
    champions
        .item(&id)
        .map_or_else(|| format!("Item {}", id.0), |i| i.name.clone())
}

/// `mm:ss` of a game time in seconds.
pub fn clock(t: u32) -> String {
    format!("{}:{:02}", t / 60, t % 60)
}

fn pct(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

pub fn bucket_label(b: Bucket) -> &'static str {
    match b {
        Bucket::MagicHeavy => "Magic-heavy",
        Bucket::PhysicalHeavy => "Physical-heavy",
        Bucket::Mixed => "Mixed",
    }
}

fn reason(r: &ItemReason, champions: &Champions) -> String {
    match r {
        ItemReason::Core => "Core".into(),
        ItemReason::VsMagicHeavy => "vs magic-heavy comps".into(),
        ItemReason::VsPhysicalHeavy => "vs physical-heavy comps".into(),
        ItemReason::VsHealing => "vs healing".into(),
        ItemReason::VsCrit => "vs crit carries".into(),
        ItemReason::VsLaneOpponent(c) => format!("vs {}", champ(champions, c).name),
        ItemReason::VsLaneDamage(d) => format!("vs {d:?} lane opponents").to_lowercase(),
    }
}

pub fn item_row(p: &ItemPick, champions: &Champions) -> ItemRow {
    let lift = (p.reason != ItemReason::Core && p.overall_rate > 0.0)
        .then(|| format!("×{:.1} vs this comp", p.rate / p.overall_rate));
    ItemRow {
        item: p.item.0,
        name: item_name(champions, p.item),
        rate: pct(p.rate),
        overall: pct(p.overall_rate),
        lift,
        sample: p.sample,
        when: p.median_t.map(clock),
        reason: reason(&p.reason, champions),
    }
}

fn note(n: &PlanNote) -> String {
    match n {
        PlanNote::NoData => "No pro games with this champion yet.".into(),
        PlanNote::RoleFallback { role_sample } => {
            format!("Only {role_sample} games in this role: rates use every role.")
        }
        PlanNote::BucketFallback { bucket, sample } => format!(
            "Only {sample} games into {} comps: rates use every game.",
            bucket_label(*bucket).to_lowercase()
        ),
    }
}

pub fn profile_bar(enemy: &[ChampionId]) -> ProfileBar {
    let p = damage_profile(enemy);
    let mut traits = Vec::new();
    if p.healing_heavy {
        traits.push("Healing-heavy".to_string());
    }
    if p.crit_carry {
        traits.push("Crit carry".to_string());
    }
    if p.tank_count > 0 {
        traits.push(format!(
            "{} tank{}",
            p.tank_count,
            if p.tank_count == 1 { "" } else { "s" }
        ));
    }
    ProfileBar {
        magic: p.magic_threats,
        physical: p.physical_threats,
        utility: p.utility,
        known: p.known,
        bucket: bucket_label(p.bucket()).into(),
        traits,
    }
}

/// A typical enemy team for each comp type, for the comparison table (checked
/// against the damage table by a test).
pub fn typical_comps() -> [(Bucket, [&'static str; 5]); 3] {
    [
        (
            Bucket::MagicHeavy,
            ["Gragas", "Lillia", "Syndra", "Ezreal", "Karma"],
        ),
        (
            Bucket::PhysicalHeavy,
            ["Jayce", "LeeSin", "Zed", "Jinx", "Pyke"],
        ),
        (
            Bucket::Mixed,
            ["Ornn", "Sejuani", "Ahri", "Jinx", "Nautilus"],
        ),
    ]
}

/// The whole Builds screen for `me` in `role` against `enemy`.
pub fn build_view(
    model: Option<&ItemModel>,
    champions: &Champions,
    me: &ChampionId,
    role: core_model::Role,
    enemy: &[ChampionId],
    lane_opponent: Option<&ChampionId>,
    games: &[ScoutGame],
) -> BuildsView {
    let profile = profile_bar(enemy);
    let mut view = BuildsView {
        champion: champ(champions, me),
        role,
        enemies: enemy.iter().map(|c| champ(champions, c)).collect(),
        profile,
        boots: None,
        core: Vec::new(),
        situational: Vec::new(),
        comparison: Vec::new(),
        pro_example: None,
        notes: Vec::new(),
        model_missing: model.is_none(),
    };
    let Some(model) = model else {
        view.notes
            .push("The item model isn't built yet (see Settings).".into());
        return view;
    };
    let plan = model.plan(me, role, enemy, lane_opponent);
    fill(&mut view, &plan, champions, games);
    let current = damage_profile(enemy).bucket();
    view.comparison = typical_comps()
        .iter()
        .map(|(bucket, comp)| {
            let comp: Vec<ChampionId> = comp.iter().map(|c| ChampionId((*c).into())).collect();
            let p = model.plan(me, role, &comp, None);
            CompColumn {
                bucket: bucket_label(*bucket).into(),
                current: *bucket == current,
                items: p
                    .boots
                    .iter()
                    .chain(&p.core)
                    .chain(&p.situational)
                    .map(|i| item_row(i, champions))
                    .collect(),
            }
        })
        .collect();
    view
}

/// Copies a plan's items, pro example and notes into the view. `games` names
/// the pro example's player and match when its game is among them.
pub fn fill(view: &mut BuildsView, plan: &BuildPlan, champions: &Champions, games: &[ScoutGame]) {
    view.boots = plan.boots.as_ref().map(|b| item_row(b, champions));
    view.core = plan.core.iter().map(|i| item_row(i, champions)).collect();
    view.situational = plan
        .situational
        .iter()
        .map(|i| item_row(i, champions))
        .collect();
    view.pro_example = plan
        .pro_example
        .as_ref()
        .map(|(game, player, items)| ProExampleView {
            game: pro_game_label(games, game),
            player: pro_player_name(games, game, player),
            items: items
                .iter()
                .map(|(t, i)| TimedItem {
                    at: clock(*t),
                    item: i.0,
                    name: item_name(champions, *i),
                })
                .collect(),
        });
    view.notes = plan.notes.iter().map(note).collect();
}

fn find_game<'a>(games: &'a [ScoutGame], game: &GameRef) -> Option<&'a ScoutGame> {
    games.iter().find(|g| &g.record.game == game)
}

/// "Cloud9 Kia vs LYON · Game 2 · LCS - Split 1 2026, 2026-01-31", or the
/// series id when the game isn't loaded.
fn pro_game_label(games: &[ScoutGame], game: &GameRef) -> String {
    match find_game(games, game) {
        Some(g) => format!(
            "{} vs {} · Game {} · {}, {}",
            g.record.teams[0].1, g.record.teams[1].1, game.game_number, g.event, g.date
        ),
        None => format!("Series {} · game {}", game.series_id, game.game_number),
    }
}

/// The player's in-game name, or their id when the game isn't loaded.
fn pro_player_name(games: &[ScoutGame], game: &GameRef, player: &PlayerId) -> String {
    find_game(games, game)
        .and_then(|g| g.record.participants.iter().find(|p| &p.player == player))
        .map_or_else(|| player.0.clone(), |p| p.name.clone())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_model::{GameId, GameRef, PlayerId, SeriesId};

    fn champs() -> Champions {
        Champions::load_bundled().unwrap()
    }

    fn ids(names: &[&str]) -> Vec<ChampionId> {
        names.iter().map(|n| ChampionId((*n).into())).collect()
    }

    fn some_item(c: &Champions) -> ItemId {
        c.completed_items().next().unwrap().id
    }

    #[test]
    fn typical_comps_land_in_their_bucket() {
        let c = champs();
        for (bucket, comp) in typical_comps() {
            for n in comp {
                assert!(c.by_id(&ChampionId(n.into())).is_some(), "{n}");
            }
            assert_eq!(damage_profile(&ids(&comp)).bucket(), bucket, "{comp:?}");
        }
    }

    #[test]
    fn clock_is_minutes_and_seconds() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(870), "14:30");
        assert_eq!(clock(3605), "60:05");
    }

    #[test]
    fn item_rows_show_rates_lift_and_timing() {
        let c = champs();
        let id = some_item(&c);
        let core = ItemPick {
            item: id,
            rate: 0.62,
            overall_rate: 0.62,
            sample: 120,
            median_t: Some(870),
            reason: ItemReason::Core,
        };
        let r = item_row(&core, &c);
        assert_eq!((r.rate, r.overall, r.sample), (62, 62, 120));
        assert_eq!(r.when.as_deref(), Some("14:30"));
        assert_eq!(r.reason, "Core");
        assert_eq!(r.lift, None);
        assert_eq!(r.name, c.item(&id).unwrap().name);

        let vs = ItemPick {
            rate: 0.36,
            overall_rate: 0.2,
            reason: ItemReason::VsLaneOpponent(ChampionId("KSante".into())),
            ..core
        };
        let r = item_row(&vs, &c);
        assert_eq!(r.lift.as_deref(), Some("×1.8 vs this comp"));
        assert_eq!(r.reason, "vs K'Sante");
    }

    #[test]
    fn profile_bar_counts_threats_and_traits() {
        let p = profile_bar(&ids(&["Gragas", "Lillia", "Syndra", "Ezreal", "Karma"]));
        assert_eq!(p.bucket, "Magic-heavy");
        assert!(p.magic >= 2);
        assert_eq!(p.known, 5);
        let empty = profile_bar(&[]);
        assert_eq!((empty.known, empty.bucket.as_str()), (0, "Mixed"));
    }

    #[test]
    fn without_a_model_the_view_says_so() {
        let c = champs();
        let v = build_view(
            None,
            &c,
            &ChampionId("KSante".into()),
            core_model::Role::Top,
            &ids(&["Ahri"]),
            None,
            &[],
        );
        assert!(v.model_missing);
        assert!(v.core.is_empty() && v.comparison.is_empty());
        assert_eq!(v.champion.name, "K'Sante");
        assert_eq!(v.enemies[0].name, "Ahri");
        assert_eq!(
            v.notes,
            vec!["The item model isn't built yet (see Settings)."]
        );
    }

    #[test]
    fn an_untrained_model_gives_a_no_data_note_and_three_comp_columns() {
        let c = champs();
        let model = ItemModel::train(&[], &|_| None, &c);
        let v = build_view(
            Some(&model),
            &c,
            &ChampionId("KSante".into()),
            core_model::Role::Top,
            &ids(&["Gragas", "Lillia", "Syndra"]),
            None,
            &[],
        );
        assert!(!v.model_missing);
        assert_eq!(v.notes, vec!["No pro games with this champion yet."]);
        assert_eq!(
            v.comparison
                .iter()
                .map(|c| (c.bucket.as_str(), c.current))
                .collect::<Vec<_>>(),
            vec![
                ("Magic-heavy", true),
                ("Physical-heavy", false),
                ("Mixed", false)
            ]
        );
    }

    #[test]
    fn pro_example_lists_timed_items() {
        let c = champs();
        let id = some_item(&c);
        let plan = BuildPlan {
            champion: ChampionId("KSante".into()),
            role: core_model::Role::Top,
            profile: damage_profile(&[]),
            boots: None,
            core: vec![],
            situational: vec![],
            pro_example: Some((
                GameRef {
                    series_id: SeriesId("2754338".into()),
                    game_id: GameId("g".into()),
                    game_number: 2,
                    session: 1,
                    valid: true,
                },
                PlayerId("p1".into()),
                vec![(905, id)],
            )),
            notes: vec![PlanNote::RoleFallback { role_sample: 4 }],
        };
        let mut v = build_view(None, &c, &plan.champion, plan.role, &[], None, &[]);
        fill(&mut v, &plan, &c, &[]);
        let ex = v.pro_example.clone().unwrap();
        assert_eq!(ex.game, "Series 2754338 · game 2");
        assert_eq!(ex.player, "p1");

        // With the game loaded: team names, event, date and the player's name.
        let mut g =
            crate::scout::tests::game(1, "LCS", "2026-01-31", "C9", "LYON", core_model::Side::Blue);
        let mut plan = plan;
        if let Some((game, player, _)) = plan.pro_example.as_mut() {
            *game = g.record.game.clone();
            *player = PlayerId("b1".into());
        }
        g.record.participants[0].name = "Thanatos".into();
        g.record.participants[0].player = PlayerId("b1".into());
        fill(&mut v, &plan, &c, &[g]);
        let ex = v.pro_example.unwrap();
        assert_eq!(ex.game, "Team C9 vs Team LYON · Game 1 · LCS, 2026-01-31");
        assert_eq!(ex.player, "Thanatos");
        assert_eq!(ex.items[0].at, "15:05");
        assert_eq!(
            v.notes,
            vec!["Only 4 games in this role: rates use every role."]
        );
    }
}
