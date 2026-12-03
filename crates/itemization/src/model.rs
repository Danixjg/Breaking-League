//! Item statistics per champion and role, split by enemy composition, and the
//! build plan built from them. Every pick carries its rate, the overall rate
//! and the sample it came from.

use crate::profile::{damage_class, damage_profile, Bucket, DamageClass, DamageProfile};
use champions::Champions;
use core_model::split::is_test;
use core_model::{ChampionId, GameEvent, GameRecord, GameRef, ItemId, PlayerId, Role, Timeline};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Below this many games a bucket or flag falls back to the overall rates.
pub const MIN_BUCKET_SAMPLE: u32 = 20;
/// Below this many games vs one lane opponent, use the opponent's damage class.
pub const MIN_LANE_SAMPLE: u32 = 10;
/// A situational item needs at least this lift over the overall rate …
pub const MIN_LIFT: f32 = 1.2;
/// … and at least this rate in the situation.
pub const MIN_SITUATIONAL_RATE: f32 = 0.15;
pub const CORE_SIZE: usize = 3;
pub const SITUATIONAL_MAX: usize = 3;

/// Tunable knobs of `plan`. Defaults are the spec's v1 values plus the
/// shrinkage fitted on a validation split of training series (the held-out
/// metric was tuned with `situational_max = 1`; the UI shows up to 3).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct ItemParams {
    /// Pseudo-count pulling situational rates towards the overall rate.
    pub shrink: f32,
    pub core_size: usize,
    pub situational_max: usize,
    pub min_lift: f32,
    pub min_rate: f32,
}

impl Default for ItemParams {
    fn default() -> Self {
        ItemParams {
            shrink: 100.0,
            core_size: CORE_SIZE,
            situational_max: SITUATIONAL_MAX,
            min_lift: MIN_LIFT,
            min_rate: MIN_SITUATIONAL_RATE,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ItemReason {
    Core,
    VsMagicHeavy,
    VsPhysicalHeavy,
    VsHealing,
    VsCrit,
    VsLaneOpponent(ChampionId),
    /// Too few games vs this lane opponent; rates vs its damage class instead.
    VsLaneDamage(DamageClass),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ItemPick {
    pub item: ItemId,
    /// Share of games in the situation (or overall for core) that ended with it.
    pub rate: f32,
    pub overall_rate: f32,
    /// Games behind `rate`.
    pub sample: u32,
    /// Median game time of the first purchase, in seconds.
    pub median_t: Option<u32>,
    pub reason: ItemReason,
}

/// Caveats the UI shows next to the plan.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum PlanNote {
    /// No games for this champion at all.
    NoData,
    /// Too few games in this role; all roles used.
    RoleFallback { role_sample: u32 },
    /// Too few games in the bucket; overall rates used.
    BucketFallback { bucket: Bucket, sample: u32 },
}

/// `(game, player, [(purchase time, completed item)])` of a real pro build.
pub type ProExample = (GameRef, PlayerId, Vec<(u32, ItemId)>);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BuildPlan {
    pub champion: ChampionId,
    pub role: Role,
    pub profile: DamageProfile,
    pub boots: Option<ItemPick>,
    /// In build order (median purchase time).
    pub core: Vec<ItemPick>,
    pub situational: Vec<ItemPick>,
    /// A training game where a pro played this champion into the most similar comp,
    /// with their completed items and purchase times.
    pub pro_example: Option<ProExample>,
    pub notes: Vec<PlanNote>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Counts {
    games: u32,
    items: BTreeMap<ItemId, u32>,
}

impl Counts {
    fn add(&mut self, items: &BTreeSet<ItemId>) {
        self.games += 1;
        for i in items {
            *self.items.entry(*i).or_default() += 1;
        }
    }

    fn rate(&self, i: &ItemId) -> f32 {
        if self.games == 0 {
            return 0.0;
        }
        self.items.get(i).copied().unwrap_or(0) as f32 / self.games as f32
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Stats {
    overall: Counts,
    buckets: BTreeMap<Bucket, Counts>,
    healing: Counts,
    crit: Counts,
    vs_champion: BTreeMap<ChampionId, Counts>,
    vs_class: BTreeMap<DamageClass, Counts>,
    /// First-purchase times per item, reduced to the median after training.
    #[serde(skip)]
    times: BTreeMap<ItemId, Vec<u32>>,
    median_t: BTreeMap<ItemId, u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Example {
    game: GameRef,
    player: PlayerId,
    role: Option<Role>,
    enemies: Vec<ChampionId>,
    profile: DamageProfile,
    items: Vec<(u32, ItemId)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct ChampionStats {
    all: Stats,
    /// Indexed Top, Jungle, Mid, Bot, Support.
    roles: [Stats; 5],
    examples: Vec<Example>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ItemModel {
    champions: BTreeMap<ChampionId, ChampionStats>,
    /// Completed boots (tier 2) seen in training.
    boots: BTreeSet<ItemId>,
    /// Completed items in the Data Dragon snapshot used for training.
    completed: BTreeSet<ItemId>,
    #[serde(default)]
    pub params: ItemParams,
}

fn role_index(r: Role) -> usize {
    match r {
        Role::Top => 0,
        Role::Jungle => 1,
        Role::Mid => 2,
        Role::Bot => 3,
        Role::Support => 4,
    }
}

/// `true` for games item statistics may use: valid and not held out.
/// (Fearless doesn't affect items, so every game number counts.)
pub fn is_training_game(g: &GameRecord) -> bool {
    g.game.valid && !is_test(&g.game.series_id)
}

/// Completed-item purchases of one player, in time order, with undone ones removed.
fn purchases(tl: &Timeline, player: &PlayerId, completed: &BTreeSet<ItemId>) -> Vec<(u32, ItemId)> {
    let mut out: Vec<(u32, ItemId)> = Vec::new();
    for e in &tl.events {
        match e {
            GameEvent::ItemPurchased { t, player: p, item } if p == player => {
                if completed.contains(item) {
                    out.push((*t, *item));
                }
            }
            GameEvent::ItemUndone {
                player: p, item, ..
            } if p == player => {
                if let Some(i) = out.iter().rposition(|(_, x)| x == item) {
                    out.remove(i);
                }
            }
            _ => {}
        }
    }
    out.sort_by_key(|x| x.0);
    out
}

fn median(v: &mut [u32]) -> Option<u32> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(v[v.len() / 2])
}

impl Stats {
    fn add(
        &mut self,
        items: &BTreeSet<ItemId>,
        profile: &DamageProfile,
        opponent: Option<&ChampionId>,
        first_buy: &BTreeMap<ItemId, u32>,
    ) {
        self.overall.add(items);
        self.buckets.entry(profile.bucket()).or_default().add(items);
        if profile.healing_heavy {
            self.healing.add(items);
        }
        if profile.crit_carry {
            self.crit.add(items);
        }
        if let Some(o) = opponent {
            self.vs_champion.entry(o.clone()).or_default().add(items);
            if let Some(class) = damage_class(o) {
                self.vs_class.entry(class).or_default().add(items);
            }
        }
        for (i, t) in first_buy {
            if items.contains(i) {
                self.times.entry(*i).or_default().push(*t);
            }
        }
    }

    fn finish(&mut self) {
        let times = std::mem::take(&mut self.times);
        for (i, mut v) in times {
            if let Some(m) = median(&mut v) {
                self.median_t.insert(i, m);
            }
        }
    }
}

/// One situation that can lift an item: its counts and the reason to show.
struct Situation<'a> {
    counts: &'a Counts,
    reason: ItemReason,
}

impl ItemModel {
    /// Counts completed items on every valid training game.
    pub fn train(
        games: &[GameRecord],
        timelines: &dyn Fn(&GameRef) -> Option<Timeline>,
        champions: &Champions,
    ) -> Self {
        let completed: BTreeSet<ItemId> = champions.completed_items().map(|i| i.id).collect();
        let boots_all: BTreeSet<ItemId> = champions
            .completed_items()
            .filter(|i| i.tags.iter().any(|t| t == "Boots"))
            .map(|i| i.id)
            .collect();
        let mut model = ItemModel {
            completed: completed.clone(),
            ..ItemModel::default()
        };
        for g in games.iter().filter(|g| is_training_game(g)) {
            let tl = timelines(&g.game);
            for p in &g.participants {
                let Some((_, final_items)) = g.final_items.iter().find(|(id, _)| id == &p.player)
                else {
                    continue;
                };
                let items: BTreeSet<ItemId> = final_items
                    .iter()
                    .filter(|i| completed.contains(i))
                    .copied()
                    .collect();
                let enemies: Vec<ChampionId> = g
                    .participants
                    .iter()
                    .filter(|e| e.side != p.side)
                    .map(|e| e.champion.clone())
                    .collect();
                let profile = damage_profile(&enemies);
                let opponent = p.role.and_then(|r| {
                    g.participants
                        .iter()
                        .find(|e| e.side != p.side && e.role == Some(r))
                        .map(|e| &e.champion)
                });
                let bought = tl
                    .as_ref()
                    .map(|tl| purchases(tl, &p.player, &completed))
                    .unwrap_or_default();
                let mut first_buy: BTreeMap<ItemId, u32> = BTreeMap::new();
                for (t, i) in &bought {
                    first_buy.entry(*i).or_insert(*t);
                }
                model
                    .boots
                    .extend(items.iter().filter(|i| boots_all.contains(i)));
                let cs = model.champions.entry(p.champion.clone()).or_default();
                cs.all.add(&items, &profile, opponent, &first_buy);
                if let Some(r) = p.role {
                    cs.roles[role_index(r)].add(&items, &profile, opponent, &first_buy);
                }
                if !bought.is_empty() {
                    cs.examples.push(Example {
                        game: g.game.clone(),
                        player: p.player.clone(),
                        role: p.role,
                        enemies,
                        profile,
                        items: bought,
                    });
                }
            }
        }
        for cs in model.champions.values_mut() {
            cs.all.finish();
            for r in cs.roles.iter_mut() {
                r.finish();
            }
        }
        model
    }

    pub fn with_params(mut self, params: ItemParams) -> Self {
        self.params = params;
        self
    }

    pub(crate) fn is_boots(&self, i: &ItemId) -> bool {
        self.boots.contains(i)
    }

    /// Seen as a completed item in training (components were filtered out there).
    pub(crate) fn is_completed_seen(&self, i: &ItemId) -> bool {
        self.completed.contains(i)
    }

    /// Games recorded for a champion in a role (all roles if `None`).
    pub fn games(&self, me: &ChampionId, role: Option<Role>) -> u32 {
        self.champions.get(me).map_or(0, |cs| match role {
            Some(r) => cs.roles[role_index(r)].overall.games,
            None => cs.all.overall.games,
        })
    }

    /// The champion's overall top completed non-boots items (composition ignored).
    /// The baseline for the item metric.
    pub fn overall_top(&self, me: &ChampionId, role: Role, n: usize) -> Vec<ItemId> {
        let Some((stats, _)) = self.stats_for(me, role) else {
            return Vec::new();
        };
        let mut items: Vec<(&ItemId, &u32)> = stats
            .overall
            .items
            .iter()
            .filter(|(i, _)| !self.is_boots(i))
            .collect();
        items.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        items.into_iter().take(n).map(|x| *x.0).collect()
    }

    /// Role stats if the role has enough games, else all roles (with a note).
    fn stats_for(&self, me: &ChampionId, role: Role) -> Option<(&Stats, Option<PlanNote>)> {
        let cs = self.champions.get(me)?;
        let rs = &cs.roles[role_index(role)];
        if rs.overall.games >= MIN_BUCKET_SAMPLE {
            Some((rs, None))
        } else if cs.all.overall.games > 0 {
            Some((
                &cs.all,
                Some(PlanNote::RoleFallback {
                    role_sample: rs.overall.games,
                }),
            ))
        } else {
            None
        }
    }

    /// Build for `me` in `role` against a (possibly partial) enemy team.
    pub fn plan(
        &self,
        me: &ChampionId,
        role: Role,
        enemy: &[ChampionId],
        lane_opponent: Option<&ChampionId>,
    ) -> BuildPlan {
        let profile = damage_profile(enemy);
        let mut plan = BuildPlan {
            champion: me.clone(),
            role,
            profile: profile.clone(),
            boots: None,
            core: Vec::new(),
            situational: Vec::new(),
            pro_example: None,
            notes: Vec::new(),
        };
        let Some((stats, note)) = self.stats_for(me, role) else {
            plan.notes.push(PlanNote::NoData);
            return plan;
        };
        plan.notes.extend(note);
        let bucket = profile.bucket();
        let in_bucket = stats.buckets.get(&bucket);
        let bucket_n = in_bucket.map_or(0, |c| c.games);
        let base: &Counts = match in_bucket {
            Some(c) if c.games >= MIN_BUCKET_SAMPLE => c,
            _ => {
                plan.notes.push(PlanNote::BucketFallback {
                    bucket,
                    sample: bucket_n,
                });
                &stats.overall
            }
        };
        let bucket_reason = match bucket {
            Bucket::MagicHeavy => Some(ItemReason::VsMagicHeavy),
            Bucket::PhysicalHeavy => Some(ItemReason::VsPhysicalHeavy),
            Bucket::Mixed => None,
        };
        let pick = |i: ItemId, counts: &Counts, reason: ItemReason| ItemPick {
            item: i,
            rate: counts.rate(&i),
            overall_rate: stats.overall.rate(&i),
            sample: counts.games,
            median_t: stats.median_t.get(&i).copied(),
            reason,
        };
        // Situations in priority order: lane opponent, bucket, healing, crit.
        let mut situations: Vec<Situation> = Vec::new();
        if let Some(o) = lane_opponent {
            match stats.vs_champion.get(o) {
                Some(c) if c.games >= MIN_LANE_SAMPLE => situations.push(Situation {
                    counts: c,
                    reason: ItemReason::VsLaneOpponent(o.clone()),
                }),
                _ => {
                    if let Some(class) = damage_class(o) {
                        if let Some(c) = stats.vs_class.get(&class) {
                            if c.games >= MIN_BUCKET_SAMPLE {
                                situations.push(Situation {
                                    counts: c,
                                    reason: ItemReason::VsLaneDamage(class),
                                });
                            }
                        }
                    }
                }
            }
        }
        if let Some(r) = bucket_reason.clone() {
            if !std::ptr::eq(base, &stats.overall) {
                situations.push(Situation {
                    counts: base,
                    reason: r,
                });
            }
        }
        if profile.healing_heavy && stats.healing.games >= MIN_BUCKET_SAMPLE {
            situations.push(Situation {
                counts: &stats.healing,
                reason: ItemReason::VsHealing,
            });
        }
        if profile.crit_carry && stats.crit.games >= MIN_BUCKET_SAMPLE {
            situations.push(Situation {
                counts: &stats.crit,
                reason: ItemReason::VsCrit,
            });
        }
        // Each situation's rate is shrunk towards the overall rate (pseudo-count
        // `shrink`), and the lifts multiply: one estimate per item, then ranked.
        let k = self.params.shrink;
        let lift = |s: &Situation, i: &ItemId| -> f32 {
            let overall = stats.overall.rate(i);
            if overall <= 0.0 {
                return 1.0;
            }
            let n = s.counts.items.get(i).copied().unwrap_or(0) as f32;
            ((n + k * overall) / (s.counts.games as f32 + k)) / overall
        };
        let estimate = |i: &ItemId| -> f32 {
            let l: f32 = situations.iter().map(|s| lift(s, i)).product();
            (stats.overall.rate(i) * l).min(1.0)
        };
        // The situation that lifts an item most (first in priority order on ties).
        let strongest = |i: &ItemId| -> Option<&Situation> {
            let mut best: Option<(&Situation, f32)> = None;
            for s in &situations {
                let l = lift(s, i);
                if best.is_none_or(|(_, b)| l > b) {
                    best = Some((s, l));
                }
            }
            best.map(|(s, _)| s)
        };
        let mut ranked: Vec<(ItemId, f32)> = stats
            .overall
            .items
            .keys()
            .map(|i| (*i, estimate(i)))
            .collect();
        ranked.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| {
                    stats
                        .overall
                        .rate(&b.0)
                        .total_cmp(&stats.overall.rate(&a.0))
                })
                .then_with(|| a.0.cmp(&b.0))
        });
        let boots_reason = |i: &ItemId| match &bucket_reason {
            Some(r)
                if !std::ptr::eq(base, &stats.overall)
                    && base.rate(i) >= self.params.min_lift * stats.overall.rate(i) =>
            {
                r.clone()
            }
            _ => ItemReason::Core,
        };
        plan.boots = ranked
            .iter()
            .find(|(i, _)| self.is_boots(i))
            .map(|(i, _)| pick(*i, base, boots_reason(i)));
        let mut rest = ranked.iter().filter(|(i, _)| !self.is_boots(i));
        let mut core: Vec<ItemPick> = rest
            .by_ref()
            .take(self.params.core_size)
            .map(|(i, _)| pick(*i, base, ItemReason::Core))
            .collect();
        core.sort_by_key(|p| (p.median_t.unwrap_or(u32::MAX), p.item));
        plan.core = core;
        plan.situational = rest
            .filter(|(i, est)| {
                *est >= self.params.min_rate && *est >= self.params.min_lift * stats.overall.rate(i)
            })
            .filter_map(|(i, _)| strongest(i).map(|s| pick(*i, s.counts, s.reason.clone())))
            .take(self.params.situational_max)
            .collect();
        plan.pro_example = self.example(me, role, enemy, &profile);
        plan
    }

    /// Most similar training game: Jaccard on enemy champions, then damage profile,
    /// preferring the same role.
    fn example(
        &self,
        me: &ChampionId,
        role: Role,
        enemy: &[ChampionId],
        profile: &DamageProfile,
    ) -> Option<ProExample> {
        let cs = self.champions.get(me)?;
        let query: BTreeSet<&ChampionId> = enemy.iter().collect();
        let key = |e: &Example| {
            let theirs: BTreeSet<&ChampionId> = e.enemies.iter().collect();
            let inter = query.intersection(&theirs).count() as f32;
            let union = query.union(&theirs).count().max(1) as f32;
            (
                e.role == Some(role),
                inter / union,
                -(profile.distance(&e.profile) as f32),
            )
        };
        let mut best: Option<(&Example, (bool, f32, f32))> = None;
        for e in &cs.examples {
            let k = key(e);
            let better = match &best {
                None => true,
                Some((_, b)) => {
                    (k.0, k.1, k.2).partial_cmp(&(b.0, b.1, b.2))
                        == Some(std::cmp::Ordering::Greater)
                }
            };
            if better {
                best = Some((e, k));
            }
        }
        best.map(|(e, _)| (e.game.clone(), e.player.clone(), e.items.clone()))
    }
}
