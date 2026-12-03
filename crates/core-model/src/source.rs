//! The swap point between data sources: GRID during the hackathon,
//! the Riot API afterwards. Engines only ever see this trait.

use crate::game::{GameRecord, GameRef};
use crate::timeline::Timeline;

pub trait MatchSource {
    type Error: std::error::Error;

    /// Every game the source knows, in a stable order.
    fn games(&self) -> Box<dyn Iterator<Item = Result<GameRecord, Self::Error>> + '_>;

    /// The per-minute timeline and events for one game.
    fn timeline(&self, game: &GameRef) -> Result<Timeline, Self::Error>;
}
