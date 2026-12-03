//! Map coordinates → minimap pixels, and → a rectangle drawn over the video's minimap.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use core_model::Vec2;
use video::geometry::{
    arrow, contain_viewport, place_card, ArrowStyle, MapBounds, MapTransform, NormRect, Point,
    Rect, Size,
};

fn v(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

/// The bounds seen in GRID data: min (0, −300), max (15000, 14700).
fn grid() -> MapBounds {
    MapBounds::new(v(0.0, -300.0), v(15000.0, 14700.0)).unwrap()
}

#[test]
fn bounds_must_have_area() {
    assert!(MapBounds::new(v(0.0, 0.0), v(0.0, 100.0)).is_err());
    assert!(MapBounds::new(v(10.0, 10.0), v(0.0, 100.0)).is_err());
}

#[test]
fn target_rect_must_have_area() {
    assert!(MapTransform::new(grid(), Rect::new(0.0, 0.0, 0.0, 10.0)).is_err());
    assert!(MapTransform::new(grid(), Rect::new(0.0, 0.0, f64::NAN, 10.0)).is_err());
}

#[test]
fn side_minimap_corners_and_centre() {
    // 512 px square minimap at the origin. Screen y grows down, map y grows up:
    // Blue's fountain (bottom-left of the map) is at the bottom-left of the image.
    let t = MapTransform::new(grid(), Rect::new(0.0, 0.0, 512.0, 512.0)).unwrap();
    assert!(near(t.to_px(v(0.0, -300.0)), Point::new(0.0, 512.0)));
    assert!(near(t.to_px(v(15000.0, 14700.0)), Point::new(512.0, 0.0)));
    assert!(near(t.to_px(v(0.0, 14700.0)), Point::new(0.0, 0.0)));
    assert!(near(t.to_px(v(15000.0, -300.0)), Point::new(512.0, 512.0)));
    assert!(near(t.to_px(v(7500.0, 7200.0)), Point::new(256.0, 256.0)));
}

#[test]
fn arbitrary_user_rectangle_corners_and_centre() {
    // A non-square rectangle the user dragged over the broadcast's minimap.
    let r = Rect::new(1650.5, 790.25, 255.0, 262.0);
    let t = MapTransform::new(grid(), r).unwrap();
    assert!(near(t.to_px(v(0.0, -300.0)), Point::new(r.x, r.y + r.h)));
    assert!(near(
        t.to_px(v(15000.0, 14700.0)),
        Point::new(r.x + r.w, r.y)
    ));
    assert!(near(t.to_px(v(0.0, 14700.0)), Point::new(r.x, r.y)));
    assert!(near(
        t.to_px(v(15000.0, -300.0)),
        Point::new(r.x + r.w, r.y + r.h)
    ));
    assert!(near(
        t.to_px(v(7500.0, 7200.0)),
        Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
    ));
}

#[test]
fn pixels_round_trip_to_map_coordinates() {
    let t = MapTransform::new(grid(), Rect::new(10.0, 20.0, 300.0, 280.0)).unwrap();
    for p in [
        v(0.0, -300.0),
        v(1234.5, 9876.0),
        v(15000.0, 14700.0),
        v(7500.0, 7200.0),
    ] {
        let back = t.to_map(t.to_px(p));
        assert!(
            (back.x - p.x).abs() < 0.01 && (back.y - p.y).abs() < 0.01,
            "{p:?} → {back:?}"
        );
    }
}

#[test]
fn affine_matches_to_px() {
    // The UI applies the affine itself per point; it must agree with to_px.
    let t = MapTransform::new(grid(), Rect::new(7.0, 9.0, 333.0, 222.0)).unwrap();
    let a = t.affine();
    let p = v(4321.0, 8765.0);
    let px = t.to_px(p);
    assert!((a.sx * f64::from(p.x) + a.tx - px.x).abs() < 1e-9);
    assert!((a.sy * f64::from(p.y) + a.ty - px.y).abs() < 1e-9);
}

#[test]
fn contain_viewport_letterboxes_and_pillarboxes() {
    // 16:9 video in a 4:3 element → bars top and bottom.
    let r = contain_viewport(Size::new(800.0, 600.0), Size::new(1920.0, 1080.0)).unwrap();
    assert_eq!(r, Rect::new(0.0, 75.0, 800.0, 450.0));
    // 4:3 video in a 16:9 element → bars left and right.
    let r = contain_viewport(Size::new(1600.0, 900.0), Size::new(1440.0, 1080.0)).unwrap();
    assert_eq!(r, Rect::new(200.0, 0.0, 1200.0, 900.0));
    // No size yet (metadata not loaded).
    assert!(contain_viewport(Size::new(800.0, 600.0), Size::new(0.0, 0.0)).is_none());
}

#[test]
fn user_rect_is_stored_relative_to_the_video_frame() {
    // The user drags over the displayed video; the rect is saved as fractions of the
    // frame so it survives window resizes.
    let viewport = Rect::new(0.0, 75.0, 800.0, 450.0);
    let dragged = Rect::from_corners(Point::new(780.0, 515.0), Point::new(660.0, 395.0));
    assert_eq!(dragged, Rect::new(660.0, 395.0, 120.0, 120.0));
    let norm = NormRect::from_px(dragged, viewport).unwrap();
    assert!((norm.x - 0.825).abs() < 1e-9 && (norm.y - 320.0 / 450.0).abs() < 1e-9);
    // Same video displayed twice as large.
    let big = Rect::new(0.0, 150.0, 1600.0, 900.0);
    let px = norm.to_px(big);
    assert!((px.x - 1320.0).abs() < 1e-9 && (px.y - 790.0).abs() < 1e-9);
    assert!((px.w - 240.0).abs() < 1e-9 && (px.h - 240.0).abs() < 1e-9);
}

#[test]
fn user_rect_is_clipped_to_the_frame() {
    let viewport = Rect::new(0.0, 0.0, 100.0, 100.0);
    let norm = NormRect::from_px(Rect::new(90.0, 90.0, 50.0, 50.0), viewport).unwrap();
    assert_eq!(
        norm,
        NormRect {
            x: 0.9,
            y: 0.9,
            w: 0.1,
            h: 0.1
        }
    );
    // Entirely outside: nothing to keep.
    assert!(NormRect::from_px(Rect::new(200.0, 200.0, 10.0, 10.0), viewport).is_none());
}

#[test]
fn arrows_point_from_start_to_end_with_a_head_at_the_end() {
    let a = arrow(
        Point::new(0.0, 0.0),
        Point::new(100.0, 0.0),
        10.0,
        ArrowStyle::Dashed,
    );
    assert_eq!(a.style, ArrowStyle::Dashed);
    assert!(
        near(a.head[1], Point::new(100.0, 0.0)),
        "tip is the end point"
    );
    // Wings sit 10 px back, symmetric about the shaft.
    assert!((a.head[0].x - a.head[2].x).abs() < 1e-9);
    assert!(a.head[0].x < 100.0 && (a.head[0].y + a.head[2].y).abs() < 1e-9);
    let wing_len = ((a.head[0].x - 100.0).powi(2) + a.head[0].y.powi(2)).sqrt();
    assert!((wing_len - 10.0).abs() < 1e-9);
    // Shaft stops at the head's base so a dashed line doesn't poke through the tip.
    assert!(a.to.x < 100.0 && a.to.x > 85.0);
}

#[test]
fn zero_length_arrow_has_no_nan() {
    let a = arrow(
        Point::new(5.0, 5.0),
        Point::new(5.0, 5.0),
        10.0,
        ArrowStyle::Solid,
    );
    for p in a.head.iter().chain([&a.from, &a.to]) {
        assert!(p.x.is_finite() && p.y.is_finite());
    }
}

#[test]
fn cards_avoid_the_minimap_rectangle() {
    let viewport = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    let card = Size::new(400.0, 160.0);
    // Broadcast minimap bottom-right → card goes top-left.
    let p = place_card(
        viewport,
        Some(Rect::new(1650.0, 800.0, 260.0, 270.0)),
        card,
        16.0,
    );
    assert_eq!(p, Point::new(16.0, 16.0));
    // Minimap bottom-left (some casters' layout) → top-right.
    let p = place_card(
        viewport,
        Some(Rect::new(10.0, 800.0, 260.0, 270.0)),
        card,
        16.0,
    );
    assert_eq!(p, Point::new(1920.0 - 16.0 - 400.0, 16.0));
    // No minimap → top-left.
    assert_eq!(
        place_card(viewport, None, card, 16.0),
        Point::new(16.0, 16.0)
    );
}

#[test]
fn geometry_types_serialize_with_plain_field_names() {
    let json = serde_json::to_string(&Rect::new(1.0, 2.0, 3.0, 4.0)).unwrap();
    assert_eq!(json, r#"{"x":1.0,"y":2.0,"w":3.0,"h":4.0}"#);
    let json = serde_json::to_string(&ArrowStyle::Dashed).unwrap();
    assert_eq!(json, r#""Dashed""#);
}
