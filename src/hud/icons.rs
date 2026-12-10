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
        }
    }
}

/// Renders a crisp, anti-aliased Lucide icon glyph optically centered at `center`
pub fn paint_icon(painter: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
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
