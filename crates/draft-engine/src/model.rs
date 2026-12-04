//! The scoring core: champion statistics from game 1 of each valid training
//! series, and the value `v(c)` of a champion for one side of a draft.

use crate::state::{is_skipped_ban, DraftState};
use champions::Champions;
use core_model::split::is_test;
use core_model::{ActionKind, ChampionId, GameRecord, Role, Side};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

/// Smoothing for win rates: (wins + K·0.5) / (picks + K).
const WIN_PRIOR: f32 = 5.0;
/// Response pairs with fewer co-occurrences are ignored.
pub const MIN_RESPONSE_SAMPLE: u32 = 5;
/// A role counts towards `flex` at this share or above.
const FLEX_SHARE: f32 = 0.2;

pub(crate) fn role_index(r: Role) -> usize {
    match r {
        Role::Top => 0,
        Role::Jungle => 1,
        Role::Mid => 2,
        Role::Bot => 3,
        Role::Support => 4,
    }
}

/// What a number in a suggestion means.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum EvidenceKind {
    /// (picks + bans) / games. Sample = games.
    Presence,
    /// Smoothed win rate. Sample = picks.
    WinRate,
    /// Share of games in the role considered. Sample = games with a known role.
    RoleShare,
    /// Lift of this champion being taken after the opponent picked the given one.
    /// Sample = co-occurrences.
    ResponseTo(ChampionId),
    /// Number of roles with share ≥ 0.2. Sample = games with a known role.
    Flex,
    /// Probability the enemy takes it before our turn. Sample = enemy actions in between.
    Contested,
    /// It's in our own players' pools (ban penalty). Value = penalty, sample = players.
    OwnPool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Evidence {
    pub kind: EvidenceKind,
    pub value: f32,
    pub sample: u32,
}

impl Evidence {
    pub fn new(kind: EvidenceKind, value: f32, sample: u32) -> Self {
        Evidence {
            kind,
            value,
            sample,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub champion: ChampionId,
    pub score: f32,
    pub evidence: Vec<Evidence>,
}

/// `v(c) = presence·P + win·(W − 0.5) + response·R + role_fit·F`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Weights {
    pub presence: f32,
    pub win: f32,
    pub response: f32,
    pub role_fit: f32,
    /// Subtracted from a ban when the champion is in one of our pools.
    pub pool_penalty: f32,
    /// Pick order: bonus per extra role, per turn of delay, for flex champions.
    pub flex_delay: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            presence: 1.0,
            win: 0.5,
            response: 0.3,
            role_fit: 1.0,
            pool_penalty: 0.5,
            flex_delay: 0.02,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ChampStats {
    pub picks: u32,
    pub bans: u32,
    pub wins: u32,
    /// Picks with a known role, indexed Top, Jungle, Mid, Bot, Support.
    pub roles: [u32; 5],
}

impl ChampStats {
    fn role_games(&self) -> u32 {
        self.roles.iter().sum()
    }
}

/// Champions the opponent took after `x` was picked.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Responses {
    /// Number of times `x` was picked.
    n: u32,
    /// For each champion, how often the other side picked or banned it later in that draft.
    after: BTreeMap<ChampionId, u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DraftModel {
    pub weights: Weights,
    games: u32,
    stats: BTreeMap<ChampionId, ChampStats>,
    responses: BTreeMap<ChampionId, Responses>,
    /// Every champion that can be suggested (Data Dragon ∪ seen in data), sorted.
    candidates: Vec<ChampionId>,
}

/// `true` for games that draft statistics may use: valid, game 1 (Fearless-free),
/// and not in the held-out split.
pub fn is_training_draft(g: &GameRecord) -> bool {
    g.game.valid && g.game.game_number == 1 && !is_test(&g.game.series_id)
}

impl DraftModel {
    /// Counts statistics on game 1 of each valid training series.
    pub fn train(games: &[GameRecord], champions: &Champions) -> Self {
        let mut stats: BTreeMap<ChampionId, ChampStats> = BTreeMap::new();
        let mut responses: BTreeMap<ChampionId, Responses> = BTreeMap::new();
        let mut n = 0u32;
        for g in games.iter().filter(|g| is_training_draft(g)) {
            n += 1;
            let actions = &g.draft.actions;
            for (i, a) in actions.iter().enumerate() {
                if is_skipped_ban(a) {
                    continue;
                }
                let st = stats.entry(a.champion.clone()).or_default();
                match a.kind {
                    ActionKind::Ban => st.bans += 1,
                    ActionKind::Pick => {
                        st.picks += 1;
                        if g.winner == Some(a.side) {
                            st.wins += 1;
                        }
                        let later: BTreeSet<&ChampionId> = actions[i + 1..]
                            .iter()
                            .filter(|b| b.side != a.side && !is_skipped_ban(b))
                            .map(|b| &b.champion)
                            .collect();
                        let r = responses.entry(a.champion.clone()).or_default();
                        r.n += 1;
                        for c in later {
                            *r.after.entry(c.clone()).or_default() += 1;
                        }
                    }
                }
            }
            for p in &g.participants {
                if let Some(role) = p.role {
                    stats.entry(p.champion.clone()).or_default().roles[role_index(role)] += 1;
                }
            }
        }
        let mut candidates: BTreeSet<ChampionId> = champions.all().map(|c| c.id.clone()).collect();
        candidates.extend(stats.keys().cloned());
        DraftModel {
            weights: Weights::default(),
            games: n,
            stats,
            responses,
            candidates: candidates.into_iter().collect(),
        }
    }

    pub fn with_weights(mut self, weights: Weights) -> Self {
        self.weights = weights;
        self
    }

    /// Number of games the statistics come from.
    pub fn games(&self) -> u32 {
        self.games
    }

    pub fn stats(&self, c: &ChampionId) -> Option<&ChampStats> {
        self.stats.get(c)
    }

    pub fn candidates(&self) -> &[ChampionId] {
        &self.candidates
    }

    /// (picks + bans) / games.
    pub fn presence(&self, c: &ChampionId) -> f32 {
        match (self.stats.get(c), self.games) {
            (Some(s), n) if n > 0 => (s.picks + s.bans) as f32 / n as f32,
            _ => 0.0,
        }
    }

    /// (wins + 5·0.5) / (picks + 5).
    pub fn win(&self, c: &ChampionId) -> f32 {
        let (w, p) = self
            .stats
            .get(c)
            .map_or((0.0, 0.0), |s| (s.wins as f32, s.picks as f32));
        (w + WIN_PRIOR * 0.5) / (p + WIN_PRIOR)
    }

    pub fn role_share(&self, c: &ChampionId, r: Role) -> f32 {
        match self.stats.get(c) {
            Some(s) if s.role_games() > 0 => s.roles[role_index(r)] as f32 / s.role_games() as f32,
            _ => 0.0,
        }
    }

    fn role_games(&self, c: &ChampionId) -> u32 {
        self.stats.get(c).map_or(0, ChampStats::role_games)
    }

    /// Number of roles with share ≥ 0.2.
    pub fn flex(&self, c: &ChampionId) -> u32 {
        ROLES
            .iter()
            .filter(|&&r| self.role_share(c, r) >= FLEX_SHARE)
            .count() as u32
    }

    /// Lift of `c` being taken by the other side after `x` was picked, with its sample.
    /// `None` below the minimum sample.
    pub fn response(&self, c: &ChampionId, x: &ChampionId) -> Option<(f32, u32)> {
        let r = self.responses.get(x)?;
        let s = *r.after.get(c)?;
        if s < MIN_RESPONSE_SAMPLE || r.n == 0 || self.games == 0 {
            return None;
        }
        let base = self.presence(c) / 2.0;
        if base <= 0.0 {
            return None;
        }
        Some(((s as f32 / r.n as f32) / base, s))
    }

    /// Roles `side` still has to fill. Our side uses our players' slots when given;
    /// otherwise picked champions are assigned to their most likely roles.
    pub fn open_roles(&self, s: &DraftState, side: Side) -> Vec<Role> {
        let picks = s.picks(side);
        if side == s.our_side && !s.our_players.is_empty() {
            let filled = self.assign_roles(&picks);
            return s
                .our_players
                .iter()
                .map(|p| p.role)
                .filter(|r| !filled.contains(r))
                .collect();
        }
        let filled = self.assign_roles(&picks);
        ROLES.into_iter().filter(|r| !filled.contains(r)).collect()
    }

    /// Best role assignment of picked champions (max Σ role share), brute force.
    pub fn assign_roles(&self, picks: &[&ChampionId]) -> Vec<Role> {
        fn go(
            m: &DraftModel,
            picks: &[&ChampionId],
            used: &mut Vec<Role>,
            best: &mut (f32, Vec<Role>),
            acc: f32,
        ) {
            let Some((first, rest)) = picks.split_first() else {
                if acc > best.0 || best.1.is_empty() {
                    *best = (acc, used.clone());
                }
                return;
            };
            for r in ROLES {
                if used.contains(&r) {
                    continue;
                }
                used.push(r);
                go(m, rest, used, best, acc + m.role_share(first, r));
                used.pop();
            }
        }
        let picks = &picks[..picks.len().min(5)];
        if picks.is_empty() {
            return Vec::new();
        }
        let mut best = (f32::MIN, Vec::new());
        go(self, picks, &mut Vec::new(), &mut best, 0.0);
        best.1
    }

    /// `v(c)` for `side`, with the evidence behind it. `role` fixes the role fit;
    /// otherwise the best of the side's open roles is used.
    pub fn value(
        &self,
        c: &ChampionId,
        side: Side,
        s: &DraftState,
        role: Option<Role>,
    ) -> (f32, Vec<Evidence>) {
        let roles = match role {
            Some(r) => vec![r],
            None => self.open_roles(s, side),
        };
        self.value_in(c, side, s, &roles)
    }

    /// `v(c)` with the role fit taken as the best share among `roles`.
    pub(crate) fn value_in(
        &self,
        c: &ChampionId,
        side: Side,
        s: &DraftState,
        roles: &[Role],
    ) -> (f32, Vec<Evidence>) {
        let ctx = Ctx::new(s, side, roles.to_vec());
        (self.score(c, &ctx), self.evidence(c, &ctx))
    }

    fn fit(&self, c: &ChampionId, roles: &[Role]) -> f32 {
        roles
            .iter()
            .map(|&r| self.role_share(c, r))
            .fold(0.0, f32::max)
    }

    /// The number behind `value_in`, without building evidence.
    fn score(&self, c: &ChampionId, ctx: &Ctx) -> f32 {
        let w = &self.weights;
        let response: f32 = if w.response == 0.0 {
            0.0
        } else {
            ctx.enemy_picks
                .iter()
                .filter_map(|x| self.response(c, x))
                .map(|(lift, n)| (lift - 1.0).clamp(-1.0, 3.0) * n as f32 / (n as f32 + 10.0))
                .sum()
        };
        w.presence * self.presence(c)
            + w.win * (self.win(c) - 0.5)
            + w.response * response
            + w.role_fit * self.fit(c, &ctx.roles)
    }

    fn evidence(&self, c: &ChampionId, ctx: &Ctx) -> Vec<Evidence> {
        let picks = self.stats.get(c).map_or(0, |s| s.picks);
        let mut ev = vec![
            Evidence::new(EvidenceKind::Presence, self.presence(c), self.games),
            Evidence::new(EvidenceKind::WinRate, self.win(c), picks),
        ];
        for x in &ctx.enemy_picks {
            if let Some((lift, n)) = self.response(c, x) {
                ev.push(Evidence::new(EvidenceKind::ResponseTo(x.clone()), lift, n));
            }
        }
        let rg = self.role_games(c);
        if rg > 0 {
            ev.push(Evidence::new(
                EvidenceKind::RoleShare,
                self.fit(c, &ctx.roles),
                rg,
            ));
        }
        let flex = self.flex(c);
        if flex >= 2 {
            ev.push(Evidence::new(EvidenceKind::Flex, flex as f32, rg));
        }
        ev
    }

    fn available<'a>(&'a self, s: &'a DraftState) -> impl Iterator<Item = &'a ChampionId> + 'a {
        self.candidates.iter().filter(move |c| !s.is_unavailable(c))
    }

    /// Every available champion ranked by `side`'s value (open roles), best first.
    pub(crate) fn ranked<'a>(
        &'a self,
        s: &'a DraftState,
        side: Side,
    ) -> Vec<(&'a ChampionId, f32)> {
        let ctx = Ctx::new(s, side, self.open_roles(s, side));
        best_n(
            self.available(s).map(|c| (c, self.score(c, &ctx))),
            usize::MAX,
        )
    }

    fn own_pool_count(s: &DraftState, c: &ChampionId) -> u32 {
        s.our_players
            .iter()
            .filter(|p| p.pool.as_ref().is_some_and(|pool| pool.contains(c)))
            .count() as u32
    }

    /// Bans for our side: the champions the enemy values most, minus a penalty for
    /// champions in our own players' pools.
    pub fn suggest_bans(&self, s: &DraftState, n: usize) -> Vec<Suggestion> {
        let enemy = s.our_side.opponent();
        let ctx = Ctx::new(s, enemy, self.open_roles(s, enemy));
        let penalty = self.weights.pool_penalty;
        let scored = self.available(s).map(|c| {
            let mine = Self::own_pool_count(s, c);
            let score = self.score(c, &ctx) - if mine > 0 { penalty } else { 0.0 };
            (c, score)
        });
        best_n(scored, n)
            .into_iter()
            .map(|(c, score)| {
                let mut evidence = self.evidence(c, &ctx);
                let mine = Self::own_pool_count(s, c);
                if mine > 0 {
                    evidence.push(Evidence::new(EvidenceKind::OwnPool, penalty, mine));
                }
                Suggestion {
                    champion: c.clone(),
                    score,
                    evidence,
                }
            })
            .collect()
    }

    /// Picks for our side, filtered to `role` (champions played there) and to the
    /// pool of our player in that role, if given.
    pub fn suggest_picks(&self, s: &DraftState, role: Option<Role>, n: usize) -> Vec<Suggestion> {
        let side = s.our_side;
        let players: Vec<_> = match role {
            Some(r) => s.our_players.iter().filter(|p| p.role == r).collect(),
            None => Vec::new(),
        };
        let roles = match role {
            Some(r) => vec![r],
            None => self.open_roles(s, side),
        };
        let ctx = Ctx::new(s, side, roles);
        let scored = self
            .available(s)
            .filter(|c| role.is_none_or(|r| self.role_share(c, r) > 0.0))
            .filter(|c| players.is_empty() || players.iter().any(|p| p.plays(c)))
            .map(|c| (c, self.score(c, &ctx)));
        best_n(scored, n)
            .into_iter()
            .map(|(c, score)| Suggestion {
                champion: c.clone(),
                score,
                evidence: self.evidence(c, &ctx),
            })
            .collect()
    }
}

/// What `v` needs to know about the draft for one side.
struct Ctx {
    enemy_picks: Vec<ChampionId>,
    roles: Vec<Role>,
}

impl Ctx {
    fn new(s: &DraftState, side: Side, roles: Vec<Role>) -> Self {
        Ctx {
            enemy_picks: s.picks(side.opponent()).into_iter().cloned().collect(),
            roles,
        }
    }
}

/// Highest scores first, ties by champion id, at most `n`.
fn best_n<'a>(
    scored: impl Iterator<Item = (&'a ChampionId, f32)>,
    n: usize,
) -> Vec<(&'a ChampionId, f32)> {
    let mut v: Vec<_> = scored.collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    v.truncate(n);
    v
}
