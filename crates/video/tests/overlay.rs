//! Overlay layout for both targets.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use core_model::Vec2;
use video::geometry::{ArrowStyle, MapBounds, NormRect, Point, Rect, Size};
use video::overlay::{card_position, layout, MapArrow, MapMarker, OverlayError, OverlayTarget};

fn v(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

#[test]
fn in_video_layout_lands_inside_the_saved_rect() {
    let target = OverlayTarget::InVideo {
        element: Size::new(800.0, 600.0),
        video: Size::new(1920.0, 1080.0),
        minimap: NormRect {
            x: 0.75,
            y: 0.5,
            w: 0.25,
            h: 0.5,
        },
    };
    let markers = [MapMarker {
        key: "centre".into(),
        at: v(7500.0, 7200.0),
    }];
    let out = layout(MapBounds::grid_seen(), &target, &[], &markers).unwrap();
    // Frame at (0, 75, 800, 450) → rect (600, 300, 200, 225).
    assert_eq!(out.target, Rect::new(600.0, 300.0, 200.0, 225.0));
    let p = out.markers[0].at;
    assert!(
        (p.x - 700.0).abs() < 1e-9 && (p.y - 412.5).abs() < 1e-9,
        "{p:?}"
    );
}

#[test]
fn side_layout_keeps_both_arrow_styles_in_order() {
    let arrows = [
        MapArrow {
            from: v(1000.0, 1000.0),
            to: v(9800.0, 4400.0),
            style: ArrowStyle::Dashed,
        },
        MapArrow {
            from: v(1000.0, 1000.0),
            to: v(4000.0, 11000.0),
            style: ArrowStyle::Solid,
        },
    ];
    let target = OverlayTarget::Side {
        rect: Rect::new(0.0, 0.0, 320.0, 320.0),
    };
    let out = layout(MapBounds::grid_seen(), &target, &arrows, &[]).unwrap();
    assert_eq!(out.arrows.len(), 2);
    assert_eq!(out.arrows[0].style, ArrowStyle::Dashed);
    assert_eq!(out.arrows[1].style, ArrowStyle::Solid);
    // Tip of the solid arrow is the target point on the minimap.
    let tip = out.arrows[1].head[1];
    assert!((tip.x - 4000.0 / 15000.0 * 320.0).abs() < 1e-6);
    assert!((tip.y - (14700.0 - 11000.0) / 15000.0 * 320.0).abs() < 1e-6);
}

#[test]
fn unknown_video_size_is_an_error_not_nan() {
    let target = OverlayTarget::InVideo {
        element: Size::new(800.0, 600.0),
        video: Size::new(0.0, 0.0),
        minimap: NormRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        },
    };
    assert_eq!(
        layout(MapBounds::grid_seen(), &target, &[], &[]),
        Err(OverlayError::NoVideoSize)
    );
}

#[test]
fn target_json_is_tagged_by_kind() {
    let t: OverlayTarget =
        serde_json::from_str(r#"{"kind":"Side","rect":{"x":0,"y":0,"w":320,"h":320}}"#).unwrap();
    assert_eq!(
        t,
        OverlayTarget::Side {
            rect: Rect::new(0.0, 0.0, 320.0, 320.0)
        }
    );
}

#[test]
fn cards_go_opposite_the_broadcast_minimap() {
    let p = card_position(
        Size::new(1920.0, 1080.0),
        Size::new(1920.0, 1080.0),
        Some(NormRect {
            x: 0.86,
            y: 0.74,
            w: 0.14,
            h: 0.26,
        }),
        Size::new(400.0, 160.0),
    )
    .unwrap();
    assert_eq!(p, Point::new(16.0, 16.0));
}
