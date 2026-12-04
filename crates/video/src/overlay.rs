//! Overlay layout: arrows and markers in map units → pixels inside one target
//! rectangle (our side minimap, or the user's rect over the video's own minimap).
//! The UI asks for a layout when the step, the frame or the element size changes,
//! not on every video frame.

use crate::geometry::{
    arrow, contain_viewport, place_card, Affine, ArrowPx, ArrowStyle, GeometryError, MapBounds,
    MapTransform, NormRect, Point, Rect, Size,
};
use core_model::Vec2;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum OverlayError {
    #[error("the video size isn't known yet")]
    NoVideoSize,
    #[error(transparent)]
    Geometry(#[from] GeometryError),
}

/// An arrow in map units.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MapArrow {
    pub from: Vec2,
    pub to: Vec2,
    pub style: ArrowStyle,
}

/// Something drawn at a map position (a portrait, an event marker), by key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MapMarker {
    pub key: String,
    pub at: Vec2,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlacedMarker {
    pub key: String,
    pub at: Point,
}

/// Pixel geometry for one target.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OverlayLayout {
    pub target: Rect,
    /// Map units → pixels, for anything the UI places itself.
    pub affine: Affine,
    pub arrows: Vec<ArrowPx>,
    pub markers: Vec<PlacedMarker>,
}

/// Which rectangle a layout is for.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind")]
pub enum OverlayTarget {
    /// Our own minimap, e.g. a 320×320 canvas next to the video.
    Side { rect: Rect },
    /// The video's own minimap: the saved rect inside the displayed frame
    /// (`element` = the `<video>` box, `video` = its intrinsic size).
    InVideo {
        element: Size,
        video: Size,
        minimap: NormRect,
    },
}

pub fn layout(
    bounds: MapBounds,
    target: &OverlayTarget,
    arrows: &[MapArrow],
    markers: &[MapMarker],
) -> Result<OverlayLayout, OverlayError> {
    let rect = match target {
        OverlayTarget::Side { rect } => *rect,
        OverlayTarget::InVideo {
            element,
            video,
            minimap,
        } => minimap.to_px(contain_viewport(*element, *video).ok_or(OverlayError::NoVideoSize)?),
    };
    let t = MapTransform::new(bounds, rect)?;
    // Heads scale with the target so they read on a small in-video minimap and on
    // the side minimap alike.
    let head = (rect.w.min(rect.h) * 0.05).max(6.0);
    Ok(OverlayLayout {
        target: rect,
        affine: t.affine(),
        arrows: arrows
            .iter()
            .map(|a| arrow(t.to_px(a.from), t.to_px(a.to), head, a.style))
            .collect(),
        markers: markers
            .iter()
            .map(|m| PlacedMarker {
                key: m.key.clone(),
                at: t.to_px(m.at),
            })
            .collect(),
    })
}

/// Top-left corner for a text card over the video, away from the video's minimap.
pub fn card_position(
    element: Size,
    video: Size,
    minimap: Option<NormRect>,
    card: Size,
) -> Result<Point, OverlayError> {
    let viewport = contain_viewport(element, video).ok_or(OverlayError::NoVideoSize)?;
    Ok(place_card(
        viewport,
        minimap.map(|m| m.to_px(viewport)),
        card,
        16.0,
    ))
}
