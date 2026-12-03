//! Synthetic games with invented values (safe to commit).
#![allow(dead_code)]

use core_model::split::is_test;
use core_model::{
    ActionKind, ChampionId, Draft, DraftAction, DraftFormat, GameId, GameRecord, GameRef,
    Participant, PlayerId, Role, SeriesId, Side, TeamId,
};

pub const ROLES: [Role; 5] = [Role::Top, Role::Jungle, Role::Mid, Role::Bot, Role::Support];

/// A champion that may be drafted in `role` with relative `pick` weight,
/// banned with relative `ban` weight, and wins with probability `win`.
#[derive(Clone)]
pub struct Spec {
    pub champ: &'static str,
    pub role: Role,
    pub pick: u32,
    pub ban: u32,
    pub win: f32,
}

pub fn spec(champ: &'static str, role: Role, pick: u32, ban: u32) -> Spec {
    Spec {
        champ,
        role,
        pick,
        ban,
        win: 0.5,
    }
}

pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407))
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    pub fn f(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
    /// Index into `weights` sampled proportionally; None if all zero.
    pub fn weighted(&mut self, weights: &[u32]) -> Option<usize> {
        let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
        if total == 0 {
            return None;
        }
        let mut r = self.next() % total;
        for (i, &w) in weights.iter().enumerate() {
            if r < u64::from(w) {
                return Some(i);
            }
            r -= u64::from(w);
        }
        None
    }
}

pub fn c(id: &str) -> ChampionId {
    ChampionId(id.into())
}

/// Series ids that are in the training split.
pub fn train_series(n: usize) -> Vec<String> {
    (0..)
        .map(|i| format!("synth-{i}"))
        .filter(|s| !is_test(&SeriesId(s.clone())))
        .take(n)
        .collect()
}

/// Series ids that are in the held-out split.
pub fn test_series(n: usize) -> Vec<String> {
    (0..)
        .map(|i| format!("synth-{i}"))
        .filter(|s| is_test(&SeriesId(s.clone())))
        .take(n)
        .collect()
}

const ORDER: [(Side, ActionKind); 20] = {
    use ActionKind::{Ban, Pick};
    use Side::{Blue, Red};
    [
        (Blue, Ban),
        (Red, Ban),
        (Blue, Ban),
        (Red, Ban),
        (Blue, Ban),
        (Red, Ban),
        (Blue, Pick),
        (Red, Pick),
        (Red, Pick),
        (Blue, Pick),
        (Blue, Pick),
        (Red, Pick),
        (Red, Ban),
        (Blue, Ban),
        (Red, Ban),
        (Blue, Ban),
        (Red, Pick),
        (Blue, Pick),
        (Blue, Pick),
        (Red, Pick),
    ]
};

/// One tournament-format game drawn from `specs`.
pub fn game(
    series: &str,
    game_number: u8,
    valid: bool,
    specs: &[Spec],
    rng: &mut Rng,
) -> GameRecord {
    let mut taken: Vec<&'static str> = Vec::new();
    let mut bans = Vec::new();
    for _ in 0..10 {
        let w: Vec<u32> = specs
            .iter()
            .map(|s| if taken.contains(&s.champ) { 0 } else { s.ban })
            .collect();
        if let Some(i) = rng.weighted(&w) {
            taken.push(specs[i].champ);
            bans.push(specs[i].champ);
        }
    }
    let mut team_picks: [Vec<(&'static str, Role)>; 2] = [Vec::new(), Vec::new()];
    for picks in team_picks.iter_mut() {
        let mut roles = ROLES.to_vec();
        let k = (rng.next() % 5) as usize;
        roles.rotate_left(k);
        for role in roles {
            let w: Vec<u32> = specs
                .iter()
                .map(|s| {
                    if s.role != role || taken.contains(&s.champ) {
                        0
                    } else {
                        s.pick
                    }
                })
                .collect();
            if let Some(i) = rng.weighted(&w) {
                taken.push(specs[i].champ);
                picks.push((specs[i].champ, role));
            }
        }
    }
    let mut actions = Vec::new();
    let (mut bi, mut pi) = (0usize, [0usize, 0usize]);
    for (side, kind) in ORDER {
        let champ = match kind {
            ActionKind::Ban => {
                bi += 1;
                bans.get(bi - 1).copied()
            }
            ActionKind::Pick => {
                let t = side_index(side);
                pi[t] += 1;
                team_picks[t].get(pi[t] - 1).map(|p| p.0)
            }
        };
        if let Some(champ) = champ {
            actions.push(DraftAction {
                seq: actions.len() as u8,
                side,
                kind,
                champion: c(champ),
                team: Some(team(side)),
            });
        }
    }
    let mut participants = Vec::new();
    let mut strength = [0.0f32; 2];
    for side in [Side::Blue, Side::Red] {
        let t = side_index(side);
        for (champ, role) in &team_picks[t] {
            let win = specs
                .iter()
                .find(|s| s.champ == *champ && s.role == *role)
                .map_or(0.5, |s| s.win);
            strength[t] += win - 0.5;
            participants.push(Participant {
                player: PlayerId(format!("{series}-{side:?}-{role:?}")),
                name: format!("{side:?}{role:?}"),
                team: team(side),
                side,
                champion: c(champ),
                role: Some(*role),
            });
        }
    }
    let p_blue = (0.5 + strength[0] - strength[1]).clamp(0.05, 0.95);
    let winner = if rng.f() < p_blue {
        Side::Blue
    } else {
        Side::Red
    };
    GameRecord {
        game: GameRef {
            series_id: SeriesId(series.into()),
            game_id: GameId(format!("{series}-g{game_number}")),
            game_number,
            session: 1,
            valid,
        },
        patch: Some("99.1".into()),
        teams: [
            (team(Side::Blue), "Blue Team".into(), Side::Blue),
            (team(Side::Red), "Red Team".into(), Side::Red),
        ],
        draft: Draft {
            format: DraftFormat::Tournament,
            actions,
        },
        participants,
        winner: Some(winner),
        final_items: Vec::new(),
        duration_s: Some(1800),
    }
}

pub fn side_index(s: Side) -> usize {
    match s {
        Side::Blue => 0,
        Side::Red => 1,
    }
}

pub fn team(s: Side) -> TeamId {
    TeamId(format!("team-{s:?}"))
}

/// `n` valid game-1 training games.
pub fn games(n: usize, seed: u64, specs: &[Spec]) -> Vec<GameRecord> {
    let mut rng = Rng::new(seed);
    train_series(n)
        .iter()
        .map(|s| game(s, 1, true, specs, &mut rng))
        .collect()
}

/// A broad invented meta: 4–6 champions per role, a few flex picks.
pub fn meta() -> Vec<Spec> {
    use Role::*;
    vec![
        spec("Aatrox", Top, 30, 10),
        spec("Renekton", Top, 25, 6),
        spec("Gnar", Top, 20, 4),
        spec("Jax", Top, 15, 8),
        spec("KSante", Top, 10, 12),
        spec("Vi", Jungle, 30, 6),
        spec("Sejuani", Jungle, 25, 8),
        spec("Viego", Jungle, 20, 5),
        spec("XinZhao", Jungle, 15, 3),
        spec("Taliyah", Jungle, 10, 2),
        spec("Taliyah", Mid, 10, 0),
        spec("Azir", Mid, 30, 15),
        spec("Orianna", Mid, 25, 10),
        spec("Syndra", Mid, 20, 6),
        spec("Ahri", Mid, 15, 4),
        spec("Jinx", Bot, 25, 8),
        spec("Varus", Bot, 30, 12),
        spec("Kaisa", Bot, 20, 5),
        spec("Ezreal", Bot, 15, 4),
        spec("Nautilus", Support, 30, 10),
        spec("Rell", Support, 25, 6),
        spec("Rakan", Support, 20, 4),
        spec("Alistar", Support, 15, 3),
        spec("Poppy", Support, 8, 2),
        spec("Poppy", Jungle, 8, 0),
        spec("Poppy", Top, 8, 0),
    ]
}
