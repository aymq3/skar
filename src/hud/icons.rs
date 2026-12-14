use egui::{Color32, FontFamily, FontId, Painter, Pos2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Music,
    AudioWaveform,
    Folder,
    Clipboard,
    Timer,
    Grid,
    Dashboard,
    Rocket,
    AppWindow,
    Terminal,
    Bell,
    Sliders,
    Mic,
    MicOff,
    Pin,
    ChevronUp,
    Play,
    Pause,
    Prev,
    Next,
    Close,
    Plus,
    Copy,
    Qr,
    Refresh,
    Power,
    External,
    Minimize,
    #[allow(dead_code)]
    Notch,
    #[allow(dead_code)]
    Island,
    Download,
    Search,
    ScanSearch,
    #[allow(dead_code)]
    Palette,
    CheckCircle,
    AlertCircle,
    Trash,
    Pen,
    Arrow,
    Rectangle,
    Text,
    Undo,
    Save,
    Globe,
    TextScan,
    Monitor,
    MonitorOff,
    Volume,
    VolumeMuted,
    Sun,
    Wifi,
    WifiOff,
    Bluetooth,
    Moon,
    Coffee,
    Headphones,
    Battery(u8),
    Controls,
}

impl Icon {
    /// Professional Lucide Icons (ISC licensed) Unicode codepoints from bundled `lucide.ttf`
    fn glyph(self) -> &'static str {
        match self {
            Icon::Music => "\u{e122}",      // music
            Icon::AudioWaveform => "\u{e55b}", // audio-waveform
            Icon::Folder => "\u{e0d7}",     // folder
            Icon::Clipboard => "\u{e085}",  // clipboard
            Icon::Timer => "\u{e1e0}",      // timer
            Icon::Grid => "\u{e0ff}",       // layout-grid
            Icon::Dashboard => "\u{e1c1}",  // layout-dashboard
            Icon::Rocket => "\u{e286}",     // rocket
            Icon::AppWindow => "\u{e426}",  // app-window
            Icon::Terminal => "\u{e181}",   // terminal
            Icon::Bell => "\u{e059}",       // bell
            Icon::Sliders => "\u{e29a}",    // sliders-horizontal
            Icon::Mic => "\u{e118}",        // mic
            Icon::MicOff => "\u{e119}",     // mic-off
            Icon::Pin => "\u{e259}",        // pin
            Icon::ChevronUp => "\u{e070}",  // chevron-up
            Icon::Play => "\u{e13c}",       // play
            Icon::Pause => "\u{e12e}",      // pause
            Icon::Prev => "\u{e15f}",       // skip-back
            Icon::Next => "\u{e160}",       // skip-forward
            Icon::Close => "\u{e1b2}",      // x
            Icon::Plus => "\u{e13d}",       // plus
            Icon::Copy => "\u{e09e}",       // copy
            Icon::Qr => "\u{e1df}",         // qr-code
            Icon::Refresh => "\u{e149}",    // rotate-cw
            Icon::Power => "\u{e140}",      // power
            Icon::External => "\u{e0b9}",   // external-link
            Icon::Minimize => "\u{e11c}",   // minus
            Icon::Notch => "\u{e435}",      // panel-top
            Icon::Island => "\u{e17e}",     // tablet
            Icon::Download => "\u{e0b2}",   // download
            Icon::Search => "\u{e151}",     // search
            Icon::ScanSearch => "\u{e537}", // scan-search
            Icon::Palette => "\u{e1dd}",    // palette
            Icon::CheckCircle => "\u{e07c}", // check-circle
            Icon::AlertCircle => "\u{e077}", // alert-circle
            Icon::Trash => "\u{e18e}",      // trash-2
            Icon::Pen
            | Icon::Arrow
            | Icon::Rectangle
            | Icon::Text
            | Icon::Undo
            | Icon::Save
            | Icon::Globe
            | Icon::TextScan
            | Icon::Monitor
            | Icon::MonitorOff
            | Icon::Volume
            | Icon::VolumeMuted
            | Icon::Sun
            | Icon::Wifi
            | Icon::WifiOff
            | Icon::Bluetooth
            | Icon::Moon
            | Icon::Coffee
            | Icon::Headphones
            | Icon::Battery(_)
            | Icon::Controls => "",
        }
    }
}

/// Renders a crisp, anti-aliased icon optically centered at `center`
pub fn paint_icon(painter: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    if paint_vector_icon(painter, icon, center, size, color) {
        return;
    }
    let font = FontId::new(size * 1.12, FontFamily::Name("lucide".into()));
    let galley = painter.layout_no_wrap(icon.glyph().to_owned(), font, color);
    let bounds = galley.mesh_bounds;
    let mut pos = if bounds.is_finite() && bounds.width() > 0.0 && bounds.height() > 0.0 {
        center - bounds.center().to_vec2()
    } else {
        center - galley.size() * 0.5
    };
    // Right-pointing play triangle looks optically centered slightly to the right of its bbox center
    if icon == Icon::Play {
        pos.x += size * 0.06;
    }
    painter.galley(pos, galley, color);
}

fn paint_vector_icon(
    painter: &Painter,
    icon: Icon,
    center: Pos2,
    size: f32,
    color: Color32,
) -> bool {
    use egui::{Rect, Shape, Stroke, StrokeKind, Vec2};

    let r = size * 0.42;
    let pt = |x: f32, y: f32| Pos2::new(center.x + x * r, center.y + y * r);
    let w = (size * 0.1).clamp(1.3, 1.8);
    let stroke = Stroke::new(w, color);

    match icon {
        Icon::Pen => {
            let outline = vec![
                pt(-0.85, 0.85),
                pt(-0.66, 0.28),
                pt(0.42, -0.80),
                pt(0.80, -0.42),
                pt(-0.28, 0.66),
            ];
            painter.add(Shape::closed_line(outline, stroke));
            painter.line_segment([pt(0.24, -0.62), pt(0.62, -0.24)], stroke);
            true
        }
        Icon::Arrow => {
            let tip = pt(0.72, -0.72);
            painter.line_segment([pt(-0.72, 0.72), tip], stroke);
            painter.line_segment([tip, pt(0.05, -0.72)], stroke);
            painter.line_segment([tip, pt(0.72, -0.05)], stroke);
            true
        }
        Icon::Rectangle => {
            let rect = Rect::from_center_size(center, Vec2::splat(r * 1.6));
            painter.rect_stroke(rect, 1.5, stroke, StrokeKind::Middle);
            true
        }
        Icon::Text => {
            painter.line_segment([pt(-0.70, -0.72), pt(0.70, -0.72)], stroke);
            painter.line_segment([pt(-0.70, -0.72), pt(-0.70, -0.46)], stroke);
            painter.line_segment([pt(0.70, -0.72), pt(0.70, -0.46)], stroke);
            painter.line_segment([pt(0.0, -0.72), pt(0.0, 0.76)], stroke);
            painter.line_segment([pt(-0.30, 0.76), pt(0.30, 0.76)], stroke);
            true
        }
        Icon::Undo => {
            let tip = pt(-0.72, -0.30);
            painter.line_segment([tip, pt(-0.32, -0.70)], stroke);
            painter.line_segment([tip, pt(-0.32, 0.10)], stroke);
            let mut arc = vec![tip, pt(0.25, -0.30)];
            for i in 0..=6 {
                let angle = -std::f32::consts::FRAC_PI_2
                    + (i as f32 / 6.0) * std::f32::consts::PI;
                arc.push(pt(0.25 + angle.cos() * 0.45, 0.15 + angle.sin() * 0.45));
            }
            arc.push(pt(-0.15, 0.60));
            painter.add(Shape::line(arc, stroke));
            true
        }
        Icon::Save => {
            let body = vec![
                pt(-0.78, -0.78),
                pt(0.40, -0.78),
                pt(0.78, -0.40),
                pt(0.78, 0.78),
                pt(-0.78, 0.78),
            ];
            painter.add(Shape::closed_line(body, stroke));
            let shutter = Rect::from_min_max(pt(-0.42, -0.78), pt(0.24, -0.26));
            painter.rect_stroke(shutter, 0.0, stroke, StrokeKind::Middle);
            let label = Rect::from_min_max(pt(-0.46, 0.14), pt(0.46, 0.78));
            painter.rect_stroke(label, 0.0, stroke, StrokeKind::Middle);
            true
        }
        Icon::Globe => {
            let radius = r * 0.88;
            painter.circle_stroke(center, radius, stroke);
            painter.line_segment(
                [
                    Pos2::new(center.x - radius, center.y),
                    Pos2::new(center.x + radius, center.y),
                ],
                stroke,
            );
            for sign in [-1.0_f32, 1.0_f32] {
                let pts: Vec<Pos2> = (0..=8)
                    .map(|i| {
                        let t = -std::f32::consts::FRAC_PI_2
                            + (i as f32 / 8.0) * std::f32::consts::PI;
                        Pos2::new(
                            center.x + sign * t.cos() * radius * 0.46,
                            center.y + t.sin() * radius,
                        )
                    })
                    .collect();
                painter.add(Shape::line(pts, stroke));
            }
            true
        }
        Icon::TextScan => {
            // Corner brackets
            let b = 0.82;
            let l = 0.42;
            painter.add(Shape::line(vec![pt(-b, -l), pt(-b, -b), pt(-l, -b)], stroke));
            painter.add(Shape::line(vec![pt(l, -b), pt(b, -b), pt(b, -l)], stroke));
            painter.add(Shape::line(vec![pt(b, l), pt(b, b), pt(l, b)], stroke));
            painter.add(Shape::line(vec![pt(-l, b), pt(-b, b), pt(-b, l)], stroke));
            // Inner "T"
            painter.line_segment([pt(-0.38, -0.38), pt(0.38, -0.38)], stroke);
            painter.line_segment([pt(0.0, -0.38), pt(0.0, 0.44)], stroke);
            true
        }
        Icon::Monitor => {
            let screen = Rect::from_min_max(pt(-0.84, -0.68), pt(0.84, 0.36));
            painter.rect_stroke(screen, 1.5, stroke, StrokeKind::Middle);
            painter.line_segment([pt(0.0, 0.36), pt(0.0, 0.72)], stroke);
            painter.line_segment([pt(-0.44, 0.72), pt(0.44, 0.72)], stroke);
            true
        }
        Icon::Volume => {
            let body = vec![
                pt(-0.80, -0.28),
                pt(-0.42, -0.28),
                pt(0.04, -0.68),
                pt(0.04, 0.68),
                pt(-0.42, 0.28),
                pt(-0.80, 0.28),
            ];
            painter.add(Shape::closed_line(body, stroke));
            for radius in [0.36_f32, 0.66_f32] {
                let pts: Vec<Pos2> = (0..=6)
                    .map(|i| {
                        let a = -0.38 * std::f32::consts::PI
                            + (i as f32 / 6.0) * 0.76 * std::f32::consts::PI;
                        pt(0.08 + a.cos() * radius, a.sin() * radius)
                    })
                    .collect();
                painter.add(Shape::line(pts, stroke));
            }
            true
        }
        Icon::VolumeMuted => {
            let body = vec![
                pt(-0.84, -0.28),
                pt(-0.46, -0.28),
                pt(0.00, -0.68),
                pt(0.00, 0.68),
                pt(-0.46, 0.28),
                pt(-0.84, 0.28),
            ];
            painter.add(Shape::closed_line(body, stroke));
            painter.line_segment([pt(0.28, -0.28), pt(0.80, 0.28)], stroke);
            painter.line_segment([pt(0.28, 0.28), pt(0.80, -0.28)], stroke);
            true
        }
        Icon::Sun => {
            painter.circle_stroke(center, r * 0.38, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                painter.line_segment(
                    [
                        pt(a.cos() * 0.60, a.sin() * 0.60),
                        pt(a.cos() * 0.86, a.sin() * 0.86),
                    ],
                    stroke,
                );
            }
            true
        }
        Icon::MonitorOff => {
            let screen = Rect::from_min_max(pt(-0.84, -0.68), pt(0.84, 0.36));
            painter.rect_stroke(screen, 1.5, stroke, StrokeKind::Middle);
            painter.line_segment([pt(0.0, 0.36), pt(0.0, 0.72)], stroke);
            painter.line_segment([pt(-0.44, 0.72), pt(0.44, 0.72)], stroke);
            painter.line_segment([pt(-0.78, -0.78), pt(0.78, 0.78)], stroke);
            true
        }
        Icon::Wifi => {
            for radius in [0.44_f32, 0.78_f32, 1.12_f32] {
                let pts: Vec<Pos2> = (0..=8)
                    .map(|i| {
                        let a = -0.76 * std::f32::consts::PI
                            + (i as f32 / 8.0) * 0.52 * std::f32::consts::PI;
                        pt(a.cos() * radius, 0.56 + a.sin() * radius)
                    })
                    .collect();
                painter.add(Shape::line(pts, stroke));
            }
            painter.circle_filled(pt(0.0, 0.58), w * 0.72, color);
            true
        }
        Icon::WifiOff => {
            for radius in [0.44_f32, 0.82_f32] {
                let pts: Vec<Pos2> = (0..=8)
                    .map(|i| {
                        let a = -0.74 * std::f32::consts::PI
                            + (i as f32 / 8.0) * 0.48 * std::f32::consts::PI;
                        pt(a.cos() * radius, 0.56 + a.sin() * radius)
                    })
                    .collect();
                painter.add(Shape::line(pts, stroke));
            }
            painter.circle_filled(pt(0.0, 0.58), w * 0.72, color);
            painter.line_segment([pt(-0.76, -0.76), pt(0.76, 0.76)], stroke);
            true
        }
        Icon::Bluetooth => {
            let pts = vec![
                pt(-0.44, -0.38),
                pt(0.48, 0.38),
                pt(0.0, 0.82),
                pt(0.0, -0.82),
                pt(0.48, -0.38),
                pt(-0.44, 0.38),
            ];
            painter.add(Shape::line(pts, stroke));
            true
        }
        Icon::Moon => {
            let mut pts = Vec::with_capacity(20);
            for i in 0..=10 {
                let a = -std::f32::consts::FRAC_PI_2
                    - (i as f32 / 10.0) * 1.34 * std::f32::consts::PI;
                pts.push(pt(a.cos() * 0.78, a.sin() * 0.78));
            }
            for i in 0..=8 {
                let a = 1.08 + (i as f32 / 8.0) * 3.06;
                pts.push(pt(0.36 + a.cos() * 0.67, -0.22 + a.sin() * 0.67));
            }
            painter.add(Shape::closed_line(pts, stroke));
            true
        }
        Icon::Coffee => {
            let cup = vec![
                pt(-0.62, -0.18),
                pt(0.38, -0.18),
                pt(0.38, 0.42),
                pt(0.24, 0.62),
                pt(-0.48, 0.62),
                pt(-0.62, 0.42),
            ];
            painter.add(Shape::closed_line(cup, stroke));
            let handle = vec![
                pt(0.38, -0.06),
                pt(0.72, -0.06),
                pt(0.72, 0.32),
                pt(0.38, 0.32),
            ];
            painter.add(Shape::line(handle, stroke));
            painter.line_segment([pt(-0.72, 0.78), pt(0.48, 0.78)], stroke);
            painter.line_segment([pt(-0.32, -0.40), pt(-0.24, -0.72)], stroke);
            painter.line_segment([pt(0.06, -0.40), pt(0.14, -0.72)], stroke);
            true
        }
        Icon::Headphones => {
            let band: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let a = -std::f32::consts::PI + (i as f32 / 10.0) * std::f32::consts::PI;
                    pt(a.cos() * 0.72, 0.08 + a.sin() * 0.72)
                })
                .collect();
            painter.add(Shape::line(band, stroke));
            let left_cup = Rect::from_min_max(pt(-0.82, 0.08), pt(-0.44, 0.68));
            let right_cup = Rect::from_min_max(pt(0.44, 0.08), pt(0.82, 0.68));
            painter.rect_stroke(left_cup, 1.5, stroke, StrokeKind::Middle);
            painter.rect_stroke(right_cup, 1.5, stroke, StrokeKind::Middle);
            true
        }
        Icon::Battery(pct) => {
            let body = Rect::from_min_max(pt(-0.84, -0.42), pt(0.64, 0.42));
            painter.rect_stroke(body, 1.5, stroke, StrokeKind::Middle);
            let nub = Rect::from_min_max(pt(0.68, -0.18), pt(0.84, 0.18));
            painter.rect_filled(nub, 0.5, color);
            let frac = (pct.min(100) as f32) / 100.0;
            if frac > 0.02 {
                let fill = Rect::from_min_max(
                    pt(-0.68, -0.24),
                    pt(-0.68 + 1.16 * frac, 0.24),
                );
                painter.rect_filled(fill, 0.5, color);
            }
            true
        }
        Icon::Controls => {
            let knob_r = r * 0.22;
            // Top slider
            painter.line_segment([pt(-0.80, -0.38), pt(-0.44, -0.38)], stroke);
            painter.line_segment([pt(0.0, -0.38), pt(0.80, -0.38)], stroke);
            painter.circle_stroke(pt(-0.22, -0.38), knob_r, stroke);
            // Bottom slider
            painter.line_segment([pt(-0.80, 0.38), pt(0.04, 0.38)], stroke);
            painter.line_segment([pt(0.48, 0.38), pt(0.80, 0.38)], stroke);
            painter.circle_stroke(pt(0.26, 0.38), knob_r, stroke);
            true
        }
        _ => false,
    }
}

/// Procedurally generates a crisp 32x32 RGBA Skar app icon (dark rounded pill with glowing
/// blue Dynamic Island dot + silver bar) for the Windows/Linux taskbar, Alt+Tab, and system tray.
pub fn app_icon_rgba() -> (u32, u32, Vec<u8>) {
    let w = 32u32;
    let h = 32u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let cx = 15.5_f32;
    let cy = 15.5_f32;

    for y in 0..h {
        for x in 0..w {
            let fx = x as f32;
            let fy = y as f32;
            // Rounded pill SDF: 28x16 centered at (15.5, 15.5), radius 8
            let qx = (fx - cx).abs() - 6.0;
            let qy = (fy - cy).abs() - 0.0;
            let pill_d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 8.0;
            if pill_d > 1.0 {
                continue;
            }
            let alpha = (1.0 - pill_d).clamp(0.0, 1.0);
            let mut r = 12.0_f32;
            let mut g = 14.0_f32;
            let mut b = 20.0_f32;

            // Subtle crisp rim
            if pill_d > -1.35 {
                let rim = ((pill_d + 1.35) / 1.35).clamp(0.0, 1.0);
                r += (88.0 - r) * rim * 0.65;
                g += (168.0 - g) * rim * 0.65;
                b += (255.0 - b) * rim * 0.65;
            }

            // Left glowing blue Dynamic Island dot at (10.5, 15.5), r=2.8
            let dot_d = (fx - 10.5).hypot(fy - cy);
            if dot_d < 3.6 {
                let t = (1.0 - (dot_d - 2.3).max(0.0) / 1.3).clamp(0.0, 1.0);
                r = r + (24.0 - r) * t;
                g = g + (148.0 - g) * t;
                b = b + (255.0 - b) * t;
            }

            // Right silver pill bar: x in 16..24, y in 14..17
            let bqx = (fx - 20.0).abs() - 3.0;
            let bqy = (fy - cy).abs() - 0.5;
            let bar_d = bqx.max(0.0).hypot(bqy.max(0.0)) + bqx.max(bqy).min(0.0) - 1.2;
            if bar_d < 0.8 {
                let t = (1.0 - (bar_d + 0.2).max(0.0)).clamp(0.0, 1.0);
                r = r + (235.0 - r) * t;
                g = g + (238.0 - g) * t;
                b = b + (245.0 - b) * t;
            }

            let idx = ((y * w + x) * 4) as usize;
            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (alpha * 255.0).clamp(0.0, 255.0) as u8;
        }
    }
    (w, h, rgba)
}
