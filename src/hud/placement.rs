//! Where the HUD window sits on a monitor and where the shell sits inside that window.
//!
//! The window is a fixed-size transparent canvas pressed against the chosen edge, and the
//! shell grows away from that edge inside it. Nothing is resized or moved while the HUD
//! opens, so it can't flicker.

use crate::config::{HudPlacement, HudShape};
use crate::platform::MonitorGeometry;
use egui::{Pos2, Rect, Vec2};

/// The sides of the shell that touch the edge of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

impl Edges {
    pub fn of(placement: HudPlacement, shape: HudShape) -> Self {
        if shape == HudShape::FloatingIsland {
            return Self::default();
        }
        let (x, y) = placement.align();
        Self {
            left: x == 0.0,
            top: y == 0.0,
            right: x == 1.0,
            bottom: y == 1.0,
        }
    }
}

/// Gap between the screen edge and the shell. The notch touches the edge.
pub fn edge_gap(shape: HudShape, margin: f32) -> f32 {
    match shape {
        HudShape::Notch => 0.0,
        HudShape::FloatingIsland => margin.clamp(0.0, 40.0) + 2.0,
    }
}

/// The part of the monitor the HUD attaches to. The top bar has always covered panels at
/// the top; on the other sides it stays clear of the taskbar.
pub fn area(monitor: MonitorGeometry, work: MonitorGeometry) -> MonitorGeometry {
    let right = (work.x + work.width).min(monitor.x + monitor.width);
    let bottom = (work.y + work.height).min(monitor.y + monitor.height);
    let x = work.x.max(monitor.x);
    MonitorGeometry {
        x,
        y: monitor.y,
        width: (right - x).max(1),
        height: (bottom - monitor.y).max(1),
    }
}

/// Top-left corner, in screen pixels, of a window of `size` pixels.
pub fn window_origin(
    area: MonitorGeometry,
    placement: HudPlacement,
    size: (i32, i32),
) -> (i32, i32) {
    let (x, y) = placement.align();
    (
        area.x + ((area.width - size.0) as f32 * x).floor() as i32,
        area.y + ((area.height - size.1) as f32 * y).floor() as i32,
    )
}

/// The shell of `size` inside the window.
pub fn shell_rect(canvas: Rect, placement: HudPlacement, size: Vec2, gap: f32) -> Rect {
    let (x, y) = placement.align();
    let along = |min: f32, max: f32, size: f32, align: f32| {
        // A centered axis has no edge to keep away from.
        let gap = if align == 0.5 { 0.0 } else { gap };
        min + gap + (max - min - size - gap * 2.0) * align
    };
    Rect::from_min_size(
        Pos2::new(
            along(canvas.min.x, canvas.max.x, size.x, x),
            along(canvas.min.y, canvas.max.y, size.y, y),
        ),
        size,
    )
}

/// Pixel bounds `[left, top, right, bottom]` of `rect` inside a window of `size` pixels.
pub fn pixel_bounds(rect: Rect, scale: f32, size: (i32, i32)) -> [i32; 4] {
    [
        (rect.min.x * scale).floor().max(0.0) as i32,
        (rect.min.y * scale).floor().max(0.0) as i32,
        ((rect.max.x * scale).ceil() as i32).min(size.0),
        ((rect.max.y * scale).ceil() as i32).min(size.1),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: MonitorGeometry = MonitorGeometry {
        x: 1920,
        y: -200,
        width: 1000,
        height: 800,
    };

    #[test]
    fn window_stays_on_its_monitor_at_every_placement() {
        for placement in HudPlacement::ALL {
            let (x, y) = window_origin(MONITOR, placement, (400, 300));
            assert!((1920..=2520).contains(&x), "{placement:?}");
            assert!((-200..=300).contains(&y), "{placement:?}");
        }
        assert_eq!(window_origin(MONITOR, HudPlacement::Top, (400, 300)), (2220, -200));
        assert_eq!(window_origin(MONITOR, HudPlacement::BottomRight, (400, 300)), (2520, 300));
        assert_eq!(window_origin(MONITOR, HudPlacement::Left, (400, 300)), (1920, 50));
    }

    #[test]
    fn shell_grows_away_from_its_edge() {
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 320.0));
        for shape in [HudShape::Notch, HudShape::FloatingIsland] {
            let gap = edge_gap(shape, 10.0);
            for placement in HudPlacement::ALL {
                let small = shell_rect(canvas, placement, Vec2::new(40.0, 28.0), gap);
                let large = shell_rect(canvas, placement, Vec2::new(432.0, 262.0), gap);
                assert!(canvas.contains_rect(small) && canvas.contains_rect(large));
                assert!(large.contains_rect(small), "{placement:?}");
                let (x, y) = placement.align();
                if y == 0.0 {
                    assert_eq!((small.min.y, large.min.y), (gap, gap));
                }
                if x == 1.0 {
                    assert_eq!((small.max.x, large.max.x), (500.0 - gap, 500.0 - gap));
                }
                if y == 1.0 {
                    assert_eq!((small.max.y, large.max.y), (320.0 - gap, 320.0 - gap));
                }
            }
        }
    }

    #[test]
    fn keeps_clear_of_panels_except_at_the_top() {
        let work = MonitorGeometry { x: 1960, y: -170, width: 960, height: 726 };
        let area = area(MONITOR, work);
        assert_eq!((area.x, area.y), (1960, -200));
        assert_eq!((area.width, area.height), (960, 756));
    }

    #[test]
    fn only_a_notch_touches_the_edge() {
        let corner = Edges::of(HudPlacement::BottomRight, HudShape::Notch);
        assert_eq!(corner, Edges { right: true, bottom: true, ..Default::default() });
        let island = Edges::of(HudPlacement::BottomRight, HudShape::FloatingIsland);
        assert_eq!(island, Edges::default());
    }
}
