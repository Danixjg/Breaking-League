//! Overlay geometry: Summoner's Rift units → pixels.
//!
//! One transform serves both minimaps: our own side minimap (Data Dragon
//! `map11.png`) and the rectangle the user drags over the video's own minimap. The
//! App's Review minimap uses the same [`MapTransform`] so the two never disagree.
//!
//! Screen pixels grow right and **down**; map units grow right and **up** (Blue's
//! fountain is bottom-left), so `y` is flipped.

use core_model::Vec2;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum GeometryError {
    #[error("map bounds need max > min on both axes")]
    EmptyBounds,
    #[error("target rectangle needs a finite, positive width and height")]
    EmptyRect,
}

/// `game.map.bounds` in map units.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MapBounds {
    pub min: Vec2,
    pub max: Vec2,
}

impl MapBounds {
    pub fn new(min: Vec2, max: Vec2) -> Result<Self, GeometryError> {
        let ok = max.x > min.x && max.y > min.y && min.x.is_finite() && max.y.is_finite();
        if ok {
            Ok(MapBounds { min, max })
        } else {
            Err(GeometryError::EmptyBounds)
        }
    }

    /// The bounds every GRID game has reported so far: min (0, −300), max (15000, 14700).
    /// Only a fallback for when the game's own bounds aren't at hand.
    pub fn grid_seen() -> Self {
        MapBounds {
            min: Vec2 { x: 0.0, y: -300.0 },
            max: Vec2 {
                x: 15000.0,
                y: 14700.0,
            },
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Size {
    pub w: f64,
    pub h: f64,
}

impl Size {
    pub fn new(w: f64, h: f64) -> Self {
        Size { w, h }
    }
}

/// Axis-aligned rectangle in CSS pixels, `(x, y)` = top-left.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Rect { x, y, w, h }
    }

    /// The rectangle spanned by two drag points, in any order.
    pub fn from_corners(a: Point, b: Point) -> Self {
        Rect {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: (a.x - b.x).abs(),
            h: (a.y - b.y).abs(),
        }
    }

    fn has_area(&self) -> bool {
        [self.x, self.y, self.w, self.h]
            .iter()
            .all(|v| v.is_finite())
            && self.w > 0.0
            && self.h > 0.0
    }

    fn centre(&self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

/// A rectangle as fractions (0–1) of the video frame, so a minimap rect drawn once
/// stays put when the window is resized. Saved with the sync.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NormRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl NormRect {
    /// `px` (e.g. a drag) relative to `viewport` (where the frame is displayed),
    /// clipped to the frame. `None` if nothing of it is on the frame.
    pub fn from_px(px: Rect, viewport: Rect) -> Option<Self> {
        if !viewport.has_area() {
            return None;
        }
        let clipped = px.intersection(&viewport)?;
        Some(NormRect {
            x: (clipped.x - viewport.x) / viewport.w,
            y: (clipped.y - viewport.y) / viewport.h,
            w: clipped.w / viewport.w,
            h: clipped.h / viewport.h,
        })
    }

    pub fn to_px(&self, viewport: Rect) -> Rect {
        Rect {
            x: viewport.x + self.x * viewport.w,
            y: viewport.y + self.y * viewport.h,
            w: self.w * viewport.w,
            h: self.h * viewport.h,
        }
    }
}

/// Where a `video_w × video_h` frame is drawn inside an element with
/// `object-fit: contain`. `None` until the video's size is known.
pub fn contain_viewport(element: Size, video: Size) -> Option<Rect> {
    if !(video.w > 0.0 && video.h > 0.0 && element.w > 0.0 && element.h > 0.0) {
        return None;
    }
    let scale = (element.w / video.w).min(element.h / video.h);
    let (w, h) = (video.w * scale, video.h * scale);
    Some(Rect::new(
        (element.w - w) / 2.0,
        (element.h - h) / 2.0,
        w,
        h,
    ))
}

/// `px = (sx·x + tx, sy·y + ty)`. Handed to the UI so it can place many points
/// (e.g. while scrubbing) without a round trip per point.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Affine {
    pub sx: f64,
    pub tx: f64,
    pub sy: f64,
    pub ty: f64,
}

/// Map units → pixels inside `target`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MapTransform {
    pub bounds: MapBounds,
    pub target: Rect,
}

impl MapTransform {
    pub fn new(bounds: MapBounds, target: Rect) -> Result<Self, GeometryError> {
        if !target.has_area() {
            return Err(GeometryError::EmptyRect);
        }
        Ok(MapTransform { bounds, target })
    }

    pub fn affine(&self) -> Affine {
        let (min, max) = (self.bounds.min, self.bounds.max);
        let sx = self.target.w / (f64::from(max.x) - f64::from(min.x));
        let sy = -self.target.h / (f64::from(max.y) - f64::from(min.y));
        Affine {
            sx,
            tx: self.target.x - sx * f64::from(min.x),
            sy,
            ty: self.target.y - sy * f64::from(max.y),
        }
    }

    pub fn to_px(&self, p: Vec2) -> Point {
        let a = self.affine();
        Point::new(a.sx * f64::from(p.x) + a.tx, a.sy * f64::from(p.y) + a.ty)
    }

    pub fn to_map(&self, p: Point) -> Vec2 {
        let a = self.affine();
        // Map units are f32 in core-model; the precision loss is far below a pixel.
        Vec2 {
            x: ((p.x - a.tx) / a.sx) as f32,
            y: ((p.y - a.ty) / a.sy) as f32,
        }
    }
}

/// Predicted moves are dashed ("what pros did here"), what actually happened is solid.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ArrowStyle {
    Dashed,
    Solid,
}

/// An arrow ready to stroke: shaft `from → to`, then the head as a filled
/// triangle `[wing, tip, wing]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ArrowPx {
    pub from: Point,
    pub to: Point,
    pub head: [Point; 3],
    pub style: ArrowStyle,
}

/// Half-angle of the arrow head.
const HEAD_HALF_ANGLE: f64 = 0.45; // ≈ 26°

pub fn arrow(from: Point, tip: Point, head_len: f64, style: ArrowStyle) -> ArrowPx {
    let (dx, dy) = (tip.x - from.x, tip.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    // A zero-length arrow points right, so nothing is NaN.
    let (ux, uy) = if len > 1e-9 {
        (dx / len, dy / len)
    } else {
        (1.0, 0.0)
    };
    let wing = |sign: f64| {
        let (c, s) = (HEAD_HALF_ANGLE.cos(), sign * HEAD_HALF_ANGLE.sin());
        // Rotate the backwards unit vector by ±angle.
        let (bx, by) = (-ux, -uy);
        Point::new(
            tip.x + head_len * (bx * c - by * s),
            tip.y + head_len * (bx * s + by * c),
        )
    };
    let back = (head_len * HEAD_HALF_ANGLE.cos()).min(len);
    ArrowPx {
        from,
        to: Point::new(tip.x - ux * back, tip.y - uy * back),
        head: [wing(1.0), tip, wing(-1.0)],
        style,
    }
}

/// Top-left corner for a text card inside `viewport`: the corner farthest from
/// `avoid` (the video's minimap), top-left when there's nothing to avoid.
pub fn place_card(viewport: Rect, avoid: Option<Rect>, card: Size, margin: f64) -> Point {
    let left = viewport.x + margin;
    let right = viewport.x + viewport.w - margin - card.w;
    let top = viewport.y + margin;
    let bottom = viewport.y + viewport.h - margin - card.h;
    let corners = [
        Point::new(left, top),
        Point::new(right, top),
        Point::new(left, bottom),
        Point::new(right, bottom),
    ];
    let Some(avoid) = avoid else {
        return corners[0];
    };
    let c = avoid.centre();
    let dist = |p: &Point| {
        let r = Rect::new(p.x, p.y, card.w, card.h).centre();
        (r.x - c.x).powi(2) + (r.y - c.y).powi(2)
    };
    corners
        .into_iter()
        .fold((corners[0], f64::MIN), |best, p| {
            let d = dist(&p);
            if d > best.1 + 1e-9 {
                (p, d)
            } else {
                best
            }
        })
        .0
}
