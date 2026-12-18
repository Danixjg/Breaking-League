//! A best-of series of drafts, with Fearless rules (specs/03-draft.md, "Series and
//! Fearless"). Plain data like [`DraftState`]: the App keeps one in the sandbox and
//! asks it for each next game's starting state.

use crate::state::DraftState;
use core_model::{ActionKind, ChampionId, DraftAction, DraftFormat, Side};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Which champions carry over from earlier games of a series.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fearless {
    /// Every game is a fresh draft.
    Off,
    /// Champions picked in an earlier game can't be picked again by either team
    /// (the 2025–26 pro rule). Bans don't carry over.
    Hard,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SeriesError {
    #[error("a series is best of 1, 3 or 5, not {0}")]
    BestOf(u8),
    #[error("the draft isn't complete yet")]
    DraftIncomplete,
    #[error("the draft's format doesn't match the series")]
    WrongFormat,
    #[error("the series is over")]
    Over,
}

/// One finished game of the series.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SeriesGame {
    pub our_side: Side,
    pub actions: Vec<DraftAction>,
    /// `Some(true)` if we won; `None` when the result wasn't entered.
    pub we_won: Option<bool>,
}

/// A champion played earlier in the series.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UsedChampion {
    pub champion: ChampionId,
    /// 1-based game number.
    pub game: u8,
    /// Picked by our team (else by the opponent).
    pub ours: bool,
}

/// Fields are private so every `Series`, built or deserialised, has a valid
/// `best_of` ([`Series::new`]) and no game stored after it was decided. Stored
/// drafts themselves (format, completeness) aren't re-checked.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(try_from = "SeriesData")]
pub struct Series {
    format: DraftFormat,
    best_of: u8,
    fearless: Fearless,
    games: Vec<SeriesGame>,
}

/// `Series` as stored, before validation.
#[derive(Deserialize)]
struct SeriesData {
    format: DraftFormat,
    best_of: u8,
    fearless: Fearless,
    games: Vec<SeriesGame>,
}

impl TryFrom<SeriesData> for Series {
    type Error = SeriesError;

    fn try_from(d: SeriesData) -> Result<Self, SeriesError> {
        let mut s = Series::new(d.format, d.best_of, d.fearless)?;
        for game in d.games {
            if s.is_over() {
                return Err(SeriesError::Over);
            }
            s.games.push(game);
        }
        Ok(s)
    }
}

impl Series {
    pub fn new(format: DraftFormat, best_of: u8, fearless: Fearless) -> Result<Self, SeriesError> {
        if !matches!(best_of, 1 | 3 | 5) {
            return Err(SeriesError::BestOf(best_of));
        }
        Ok(Self {
            format,
            best_of,
            fearless,
            games: Vec::new(),
        })
    }

    pub fn format(&self) -> DraftFormat {
        self.format
    }

    /// 1, 3 or 5.
    pub fn best_of(&self) -> u8 {
        self.best_of
    }

    pub fn fearless(&self) -> Fearless {
        self.fearless
    }

    /// The finished games, in order.
    pub fn games(&self) -> &[SeriesGame] {
        &self.games
    }

    /// 1-based number of the game being drafted next.
    pub fn game_number(&self) -> u8 {
        u8::try_from(self.games.len() + 1).unwrap_or(u8::MAX)
    }

    /// `(our wins, their wins)` over the games with a result.
    pub fn score(&self) -> (u8, u8) {
        let count = |won: bool| {
            let n = self.games.iter().filter(|g| g.we_won == Some(won)).count();
            u8::try_from(n).unwrap_or(u8::MAX)
        };
        (count(true), count(false))
    }

    /// A team has won the majority, or every game has been played.
    pub fn is_over(&self) -> bool {
        let needed = self.best_of / 2 + 1;
        let (us, them) = self.score();
        us >= needed || them >= needed || self.games.len() >= usize::from(self.best_of)
    }

    /// Every champion picked in an earlier game, in game and draft order.
    pub fn used(&self) -> Vec<UsedChampion> {
        self.games
            .iter()
            .zip(1u8..)
            .flat_map(|(g, game)| {
                g.actions
                    .iter()
                    .filter(|a| a.kind == ActionKind::Pick)
                    .map(move |a| UsedChampion {
                        champion: a.champion.clone(),
                        game,
                        ours: a.side == g.our_side,
                    })
            })
            .collect()
    }

    /// Champions nobody may pick in the next game.
    pub fn locked(&self) -> HashSet<ChampionId> {
        match self.fearless {
            Fearless::Off => HashSet::new(),
            Fearless::Hard => self.used().into_iter().map(|u| u.champion).collect(),
        }
    }

    /// The empty draft of the next game, with `locked` filled in.
    pub fn next_game(&self, our_side: Side) -> DraftState {
        let mut s = DraftState::new(self.format, our_side);
        s.locked = self.locked();
        s
    }

    /// Record a finished draft as the next game of the series.
    pub fn finish_game(
        &mut self,
        draft: &DraftState,
        we_won: Option<bool>,
    ) -> Result<(), SeriesError> {
        if self.is_over() {
            return Err(SeriesError::Over);
        }
        if draft.format != self.format {
            return Err(SeriesError::WrongFormat);
        }
        if draft.next_turn().is_some() {
            return Err(SeriesError::DraftIncomplete);
        }
        self.games.push(SeriesGame {
            our_side: draft.our_side,
            actions: draft.actions.clone(),
            we_won,
        });
        Ok(())
    }

    /// Take back the last finished game: its draft, as it was (with the locks it
    /// was drafted under), or `None` if no game has been finished.
    pub fn reopen_last_game(&mut self) -> Option<DraftState> {
        let last = self.games.pop()?;
        let mut s = self.next_game(last.our_side);
        s.actions = last.actions;
        Some(s)
    }
}
