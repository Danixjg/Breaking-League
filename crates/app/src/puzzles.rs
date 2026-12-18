//! The Puzzles screen's board (ui/src/lib/puzzle/): the minimap image and the map
//! area it covers, so the UI keeps no copy of the map bounds.

use serde::Serialize;
use video::geometry::MapBounds;

#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct PuzzleBoard {
    /// The downloaded minimap (Data Dragon map11.png), once it's in the cache.
    pub minimap: Option<String>,
    /// Map units the minimap covers: the bounds the Review overlays use.
    pub bounds: MapBounds,
}

/// The board for the minimap file at `minimap`, if downloaded.
pub fn board(minimap: Option<String>) -> PuzzleBoard {
    PuzzleBoard {
        minimap,
        bounds: MapBounds::grid_seen(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use video::geometry::MapBounds;

    #[test]
    fn the_board_covers_the_same_map_as_the_review_overlays() {
        let b = board(Some("/cache/map11.png".into()));
        assert_eq!(b.minimap.as_deref(), Some("/cache/map11.png"));
        assert_eq!(b.bounds, MapBounds::grid_seen());
        assert_eq!(board(None).minimap, None);
    }
}
