use super::{Session, SwitchStyle};
use egui::{epaint::Vertex, *};
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
struct Pose {
    x: f32,
    y: f32,
    scale: f32,
    tilt: f32,
    yaw: f32,
    depth: f32,
    opacity: f32,
}

// Interpolate in window space. A new step retargets the current fractional slot.
fn pose(style: SwitchStyle, slot: f32, n: usize) -> Pose {
    let count = n as f32;
    let d = (slot + count * 0.5).rem_euclid(count) - count * 0.5;
    match style {
        SwitchStyle::Ring => {
            let angle = TAU * d / count;
            let depth = (angle.cos() + 1.) * 0.5;
            Pose {
                x: 0.31 * angle.sin(),
                y: -0.18 + 0.21 * depth,
                scale: 0.56 + 0.44 * depth,
                tilt: 0.,
                yaw: -0.075 * angle.sin(),
                depth,
                opacity: 1.,
            }
        }
        SwitchStyle::Fan => {
            // Place the wrap seam halfway between two resting cards.
            let seam = count.div_euclid(2.) + 0.5;
            let d = (slot + seam).rem_euclid(count) - seam;
            let spacing = (0.75 / count).clamp(0.058, 0.15);
            let x = d * spacing;
            Pose {
                x,
                y: 0.85 * x * x - 0.03,
                scale: 1. - (d.abs() * 0.13).min(0.4),
                tilt: x * 1.08,
                yaw: 0.,
                depth: 1. / (1. + d.abs()),
                opacity: ((d + seam).min(count - seam - d).min(6. - d.abs()) * 2.).clamp(0., 1.),
            }
        }
        _ => {
            let t = (slot + 0.75).rem_euclid(count) - 0.75;
            let back = t.max(0.);
            let out = (-t).max(0.);
            let depth = 0.78f32.powf(back);
            Pose {
                x: 0.048 - 0.30 * (1. - depth) + 0.34 * out,
                y: 0.05 - 0.16 * (1. - depth) + 0.13 * out,
                scale: 1.24 * depth + out * 0.45,
                tilt: 0.,
                yaw: 0.08 + out * 0.25,
                depth: depth + out,
                opacity: ((0.75 - out) * 2.).clamp(0., 1.)
                    * ((count - 0.75 - t) * 4.).clamp(0., 1.),
            }
        }
    }
}

fn project(p: Pose, center: Pos2, half: Vec2, x: f32, y: f32) -> Pos2 {
    let (sin, cos) = p.tilt.sin_cos();
    let local = half * vec2(x, y) / (1. - x * p.yaw);
    center + vec2(cos * local.x - sin * local.y, sin * local.x + cos * local.y)
}

fn inside(quad: &[Pos2; 4], point: Pos2) -> bool {
    (0..4).all(|i| {
        let edge = quad[(i + 1) % 4] - quad[i];
        let v = point - quad[i];
        edge.x * v.y >= edge.y * v.x
    })
}

pub(super) fn draw(
    ctx: &Context,
    s: &Session,
    style: SwitchStyle,
    reduced: bool,
) -> Option<Option<usize>> {
    let rect = ctx.screen_rect();
    let size = rect.size();
    let painter = ctx.layer_painter(LayerId::background());
    let now = std::time::Instant::now();
    let position = if reduced {
        s.selected as f32
    } else {
        s.position(now)
    };
    let open = if reduced {
        1.
    } else {
        1. - 0.65
            * (1. - (now - s.opened).as_secs_f32() / 0.095)
                .max(0.)
                .powi(3)
    };
    painter.rect_filled(rect, 0., Color32::from_black_alpha((68. * open) as u8));
    let click = ctx.input(|i| {
        i.pointer
            .primary_clicked()
            .then(|| i.pointer.interact_pos())
            .flatten()
    });
    let mut hit = None;
    let n = s.windows.len();
    let mut stack: Vec<_> = (0..n)
        .map(|i| (i, pose(style, i as f32 - position, n)))
        .collect();
    stack.sort_by(|a, b| a.1.depth.total_cmp(&b.1.depth));
    for (i, p) in stack {
        let alpha = open * p.opacity;
        if alpha < 0.01 {
            continue;
        }
        let center = rect.center() + size * vec2(p.x, p.y);
        let texture = s.cards[i].texture.as_ref();
        let source = texture.map_or(vec2(16., 10.), |t| t.size_vec2());
        let fit = (size.x * 0.36 / source.x).min(size.y * 0.44 / source.y);
        let half = source * fit * 0.5 * p.scale * (0.93 + 0.07 * open);
        let point = |x, y| project(p, center, half, x, y);
        let quad = [
            point(-1., -1.),
            point(1., -1.),
            point(1., 1.),
            point(-1., 1.),
        ];
        if click.is_some_and(|c| inside(&quad, c)) {
            hit = Some(i)
        }
        let tint = |c: Color32| c.gamma_multiply(alpha);
        for spread in [12., 6., 2.] {
            let shadow = quad.map(|v| v + (v - center).normalized() * spread + vec2(0., 4.));
            painter.add(Shape::convex_polygon(
                shadow.to_vec(),
                tint(Color32::from_black_alpha(36)),
                Stroke::NONE,
            ));
        }
        painter.add(Shape::convex_polygon(
            quad.to_vec(),
            tint(Color32::from_rgb(26, 27, 34)),
            Stroke::NONE,
        ));
        if let Some(texture) = texture {
            // Subdivide along the perspective axis to avoid affine diagonal distortion.
            let mut mesh = Mesh::with_texture(texture.id());
            let color = tint(Color32::from_gray((116. + 139. * p.depth.min(1.)) as u8));
            for col in 0..=16 {
                let u = col as f32 / 16.;
                for v in [0., 1.] {
                    mesh.vertices.push(Vertex {
                        pos: point(2. * u - 1., 2. * v - 1.),
                        uv: pos2(u, v),
                        color,
                    });
                }
                let k = col * 2;
                if col > 0 {
                    mesh.indices.extend([k - 2, k, k - 1, k - 1, k, k + 1]);
                }
            }
            painter.add(mesh);
        } else {
            let label = shorten(&s.windows[i].title, (half.x / 4.5) as usize);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(15. * p.scale),
                tint(Color32::LIGHT_GRAY),
            );
        }
        let strength = if i == s.index() { 210 } else { 36 };
        painter.add(Shape::closed_line(
            quad.to_vec(),
            Stroke::new(1.25_f32, tint(Color32::from_white_alpha(strength))),
        ));
    }
    let font = (size.y * 0.021).clamp(15., 26.);
    let label = shorten(&s.windows[s.index()].title, (size.x * 0.88 / font) as usize);
    let at = rect.center() + vec2(0., 0.39 * size.y);
    for (dy, color) in [(1.5, Color32::BLACK), (0., Color32::WHITE)] {
        painter.text(
            at + vec2(0., dy),
            Align2::CENTER_CENTER,
            &label,
            FontId::proportional(font),
            color.gamma_multiply(open),
        );
    }
    if ctx.input(|i| i.viewport().close_requested() || i.pointer.secondary_clicked()) {
        Some(None)
    } else {
        click.map(|_| hit)
    }
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    format!(
        "{}…",
        text.chars().take(max.saturating_sub(1)).collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layouts_wrap_and_keep_selection_in_front() {
        for style in [SwitchStyle::Ring, SwitchStyle::Fan, SwitchStyle::Flip3D] {
            for n in 2..40 {
                let front = pose(style, 0., n);
                assert_eq!(front.depth, pose(style, -(n as f32), n).depth);
                assert_eq!(front.opacity, 1.);
                for i in 1..n {
                    assert!(pose(style, i as f32, n).depth < front.depth);
                }
            }
        }
    }
    #[test]
    fn two_windows_keep_both_cards_visible() {
        for style in [SwitchStyle::Ring, SwitchStyle::Fan, SwitchStyle::Flip3D] {
            assert_eq!(pose(style, 1., 2).opacity, 1.);
            assert_eq!(pose(style, -1., 2).opacity, 1.);
        }
    }

    #[test]
    fn custom_switcher_is_opt_in_and_choices_persist() {
        use crate::config::AppConfig;
        assert_eq!(AppConfig::default().alt_tab, SwitchStyle::Windows);
        let mut config: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.alt_tab, SwitchStyle::Windows);
        for style in [
            SwitchStyle::Ring,
            SwitchStyle::Fan,
            SwitchStyle::Flip3D,
            SwitchStyle::Windows,
        ] {
            config.alt_tab = style;
            let saved = serde_json::to_string(&config).unwrap();
            assert_eq!(
                serde_json::from_str::<AppConfig>(&saved).unwrap().alt_tab,
                style
            );
        }
    }

    #[test]
    fn projected_hit_regions_follow_card_tilt() {
        let center = pos2(400., 300.);
        let p = pose(SwitchStyle::Fan, 1., 3);
        let q = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(x, y)| project(p, center, vec2(150., 100.), x, y));
        assert!(inside(&q, center));
        assert!(!inside(&q, Pos2::ZERO));
    }
}
