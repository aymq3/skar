use crate::config::{CustomThemeColors, HudShape, PastelPalette, ThemeKind};
use crate::hud::placement::Edges;
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, RichText, Shape, Stroke,
    StrokeKind, Vec2, Visuals,
};

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

#[allow(dead_code)]
pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn rich_medium(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font_medium(size)).color(color)
}

pub fn rich_semibold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font_semibold(size)).color(color)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub tab_active_bg: Color32,
    pub input_bg: Color32,
    pub toggle_off: Color32,
    pub border: Color32,
    pub card_border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub is_light: bool,
}

impl ThemePalette {
    pub fn from_config(
        theme: ThemeKind,
        pastel: PastelPalette,
        custom: &CustomThemeColors,
    ) -> Self {
        match theme {
            // 1. Pure Apple Dynamic Island OLED Black (#000000 merges seamlessly with bezel)
            ThemeKind::Black => Self {
                bg: Color32::from_rgb(0, 0, 0),
                surface: Color32::from_rgb(20, 20, 22),
                surface_hover: Color32::from_rgb(34, 34, 38),
                tab_active_bg: Color32::from_rgb(36, 36, 40),
                input_bg: Color32::from_rgb(26, 26, 30),
                toggle_off: Color32::from_rgb(48, 48, 52),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                card_border: Color32::TRANSPARENT,
                text_primary: Color32::from_rgb(245, 245, 247),
                text_secondary: Color32::from_rgb(142, 142, 147),
                accent: Color32::from_rgb(10, 132, 255),
                accent_soft: Color32::from_rgba_unmultiplied(10, 132, 255, 52),
                danger: Color32::from_rgb(255, 69, 58),
                success: Color32::from_rgb(48, 209, 88),
                warning: Color32::from_rgb(255, 159, 10),
                is_light: false,
            },
            // 2. Optical Liquid Glass: distinct accent & secondary hierarchy, zero blue cast
            ThemeKind::LiquidGlass => Self {
                bg: Color32::from_rgba_unmultiplied(18, 18, 20, 46),
                surface: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                surface_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                tab_active_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 48),
                input_bg: Color32::from_rgba_unmultiplied(12, 12, 14, 125),
                toggle_off: Color32::from_rgba_unmultiplied(255, 255, 255, 58),
                border: Color32::TRANSPARENT,
                card_border: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                text_primary: Color32::from_rgb(252, 252, 254),
                text_secondary: Color32::from_rgb(196, 202, 214),
                accent: Color32::from_rgb(96, 206, 255),
                accent_soft: Color32::from_rgba_unmultiplied(14, 132, 240, 115),
                danger: Color32::from_rgb(255, 84, 98),
                success: Color32::from_rgb(52, 211, 112),
                warning: Color32::from_rgb(255, 184, 56),
                is_light: false,
            },
            // 3. Midnight: Deep obsidian-indigo with electric periwinkle accent
            ThemeKind::Midnight => Self {
                bg: Color32::from_rgb(9, 11, 20),
                surface: Color32::from_rgb(20, 24, 40),
                surface_hover: Color32::from_rgb(32, 38, 62),
                tab_active_bg: Color32::from_rgb(38, 46, 76),
                input_bg: Color32::from_rgb(16, 20, 34),
                toggle_off: Color32::from_rgb(48, 56, 84),
                border: Color32::from_rgba_unmultiplied(130, 150, 255, 36),
                card_border: Color32::from_rgba_unmultiplied(130, 150, 255, 22),
                text_primary: Color32::from_rgb(242, 245, 255),
                text_secondary: Color32::from_rgb(146, 156, 192),
                accent: Color32::from_rgb(120, 140, 255),
                accent_soft: Color32::from_rgba_unmultiplied(120, 140, 255, 58),
                danger: Color32::from_rgb(255, 86, 108),
                success: Color32::from_rgb(52, 214, 138),
                warning: Color32::from_rgb(255, 180, 58),
                is_light: false,
            },
            // 4. Nord: Arctic slate with crisp frost cyan
            ThemeKind::Nord => Self {
                bg: Color32::from_rgb(36, 41, 51),
                surface: Color32::from_rgb(46, 52, 64),
                surface_hover: Color32::from_rgb(59, 66, 82),
                tab_active_bg: Color32::from_rgb(67, 76, 94),
                input_bg: Color32::from_rgb(41, 46, 57),
                toggle_off: Color32::from_rgb(76, 86, 106),
                border: Color32::from_rgba_unmultiplied(136, 192, 208, 42),
                card_border: Color32::from_rgba_unmultiplied(216, 222, 233, 24),
                text_primary: Color32::from_rgb(236, 239, 244),
                text_secondary: Color32::from_rgb(168, 178, 196),
                accent: Color32::from_rgb(136, 192, 208),
                accent_soft: Color32::from_rgba_unmultiplied(136, 192, 208, 56),
                danger: Color32::from_rgb(230, 118, 128),
                success: Color32::from_rgb(163, 190, 140),
                warning: Color32::from_rgb(235, 203, 139),
                is_light: false,
            },
            // 5. Sakura: Velvet plum-night with cherry-blossom rose
            ThemeKind::Sakura => Self {
                bg: Color32::from_rgb(22, 13, 20),
                surface: Color32::from_rgb(38, 22, 34),
                surface_hover: Color32::from_rgb(56, 32, 50),
                tab_active_bg: Color32::from_rgb(66, 36, 58),
                input_bg: Color32::from_rgb(32, 18, 28),
                toggle_off: Color32::from_rgb(80, 48, 70),
                border: Color32::from_rgba_unmultiplied(255, 138, 190, 42),
                card_border: Color32::from_rgba_unmultiplied(255, 138, 190, 24),
                text_primary: Color32::from_rgb(255, 242, 248),
                text_secondary: Color32::from_rgb(196, 152, 176),
                accent: Color32::from_rgb(255, 126, 182),
                accent_soft: Color32::from_rgba_unmultiplied(255, 126, 182, 58),
                danger: Color32::from_rgb(255, 92, 114),
                success: Color32::from_rgb(104, 218, 160),
                warning: Color32::from_rgb(255, 188, 92),
                is_light: false,
            },
            // 3. Soft Pastel (low-saturation neutral/tinted hairlines, crisp white cards)
            ThemeKind::Pastel => match pastel {
                PastelPalette::Lavender => Self {
                    bg: Color32::from_rgba_unmultiplied(240, 234, 254, 248),
                    surface: Color32::from_rgba_unmultiplied(255, 255, 255, 240),
                    surface_hover: Color32::from_rgb(255, 255, 255),
                    tab_active_bg: Color32::from_rgb(255, 255, 255),
                    input_bg: Color32::from_rgb(255, 255, 255),
                    toggle_off: Color32::from_rgb(206, 194, 236),
                    border: Color32::from_rgba_unmultiplied(130, 110, 185, 48),
                    card_border: Color32::from_rgba_unmultiplied(150, 130, 205, 48),
                    text_primary: Color32::from_rgb(32, 24, 58),
                    text_secondary: Color32::from_rgb(104, 92, 138),
                    accent: Color32::from_rgb(124, 58, 237),
                    accent_soft: Color32::from_rgb(233, 221, 255),
                    danger: Color32::from_rgb(185, 28, 58),
                    success: Color32::from_rgb(22, 156, 82),
                    warning: Color32::from_rgb(212, 114, 10),
                    is_light: true,
                },
                PastelPalette::Peach => Self {
                    bg: Color32::from_rgba_unmultiplied(255, 239, 230, 248),
                    surface: Color32::from_rgba_unmultiplied(255, 255, 255, 240),
                    surface_hover: Color32::from_rgb(255, 255, 255),
                    tab_active_bg: Color32::from_rgb(255, 255, 255),
                    input_bg: Color32::from_rgb(255, 255, 255),
                    toggle_off: Color32::from_rgb(236, 202, 186),
                    border: Color32::from_rgba_unmultiplied(195, 130, 105, 48),
                    card_border: Color32::from_rgba_unmultiplied(210, 150, 125, 48),
                    text_primary: Color32::from_rgb(58, 30, 22),
                    text_secondary: Color32::from_rgb(138, 92, 76),
                    accent: Color32::from_rgb(228, 86, 20),
                    accent_soft: Color32::from_rgb(255, 224, 208),
                    danger: Color32::from_rgb(180, 28, 34),
                    success: Color32::from_rgb(22, 156, 82),
                    warning: Color32::from_rgb(192, 92, 12),
                    is_light: true,
                },
                PastelPalette::Mint => Self {
                    bg: Color32::from_rgba_unmultiplied(230, 249, 241, 248),
                    surface: Color32::from_rgba_unmultiplied(255, 255, 255, 240),
                    surface_hover: Color32::from_rgb(255, 255, 255),
                    tab_active_bg: Color32::from_rgb(255, 255, 255),
                    input_bg: Color32::from_rgb(255, 255, 255),
                    toggle_off: Color32::from_rgb(176, 224, 204),
                    border: Color32::from_rgba_unmultiplied(68, 165, 128, 48),
                    card_border: Color32::from_rgba_unmultiplied(92, 185, 148, 48),
                    text_primary: Color32::from_rgb(16, 52, 40),
                    text_secondary: Color32::from_rgb(66, 114, 96),
                    accent: Color32::from_rgb(5, 148, 102),
                    accent_soft: Color32::from_rgb(206, 245, 228),
                    danger: Color32::from_rgb(185, 28, 58),
                    success: Color32::from_rgb(22, 156, 82),
                    warning: Color32::from_rgb(198, 132, 8),
                    is_light: true,
                },
                PastelPalette::Sky => Self {
                    bg: Color32::from_rgba_unmultiplied(230, 243, 255, 248),
                    surface: Color32::from_rgba_unmultiplied(255, 255, 255, 240),
                    surface_hover: Color32::from_rgb(255, 255, 255),
                    tab_active_bg: Color32::from_rgb(255, 255, 255),
                    input_bg: Color32::from_rgb(255, 255, 255),
                    toggle_off: Color32::from_rgb(180, 210, 240),
                    border: Color32::from_rgba_unmultiplied(88, 142, 205, 48),
                    card_border: Color32::from_rgba_unmultiplied(112, 162, 220, 48),
                    text_primary: Color32::from_rgb(20, 40, 72),
                    text_secondary: Color32::from_rgb(76, 106, 142),
                    accent: Color32::from_rgb(37, 99, 235),
                    accent_soft: Color32::from_rgb(212, 232, 255),
                    danger: Color32::from_rgb(185, 28, 58),
                    success: Color32::from_rgb(22, 156, 82),
                    warning: Color32::from_rgb(212, 114, 10),
                    is_light: true,
                },
            },
            // 7. User-picked Custom colors
            ThemeKind::Custom => {
                let bg = Color32::from_rgb(custom.bg[0], custom.bg[1], custom.bg[2]);
                let surface = Color32::from_rgb(custom.surface[0], custom.surface[1], custom.surface[2]);
                let accent = Color32::from_rgb(custom.accent[0], custom.accent[1], custom.accent[2]);
                let text_primary = Color32::from_rgb(
                    custom.text_primary[0],
                    custom.text_primary[1],
                    custom.text_primary[2],
                );
                let text_secondary = Color32::from_rgb(
                    custom.text_secondary[0],
                    custom.text_secondary[1],
                    custom.text_secondary[2],
                );
                let surface_hover = lerp_c32(surface, text_primary, 0.12);
                let tab_active_bg = lerp_c32(surface, text_primary, 0.18);
                let input_bg = lerp_c32(bg, surface, 0.75);
                let toggle_off = lerp_c32(surface, text_secondary, 0.35);
                let border = Color32::from_rgba_unmultiplied(
                    text_primary.r(),
                    text_primary.g(),
                    text_primary.b(),
                    if custom.is_light { 36 } else { 28 },
                );
                let card_border = Color32::from_rgba_unmultiplied(
                    text_primary.r(),
                    text_primary.g(),
                    text_primary.b(),
                    20,
                );
                let accent_soft =
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 56);
                Self {
                    bg,
                    surface,
                    surface_hover,
                    tab_active_bg,
                    input_bg,
                    toggle_off,
                    border,
                    card_border,
                    text_primary,
                    text_secondary,
                    accent,
                    accent_soft,
                    danger: Color32::from_rgb(235, 68, 72),
                    success: Color32::from_rgb(42, 196, 100),
                    warning: Color32::from_rgb(240, 160, 24),
                    is_light: custom.is_light,
                }
            }
        }
    }

    /// The same colours for a window with no blurred desktop behind it, where Liquid Glass
    /// would otherwise be see-through and unreadable.
    pub fn standalone(mut self) -> Self {
        if self.bg.a() < 128 {
            self.bg = Color32::from_rgba_unmultiplied(21, 22, 25, 236);
            self.border = Color32::from_rgb(88, 90, 98);
            // See-through whites turn pale grey without the glass below them.
            self.surface = Color32::from_rgb(38, 39, 45);
            self.surface_hover = Color32::from_rgb(54, 56, 64);
            self.tab_active_bg = Color32::from_rgb(62, 64, 73);
            self.input_bg = Color32::from_rgb(29, 30, 35);
            self.accent_soft = Color32::from_rgb(28, 74, 112);
        }
        self
    }

    /// Thin separator lines.
    pub fn hairline(&self) -> Color32 {
        if self.is_light {
            Color32::from_black_alpha(26)
        } else {
            // Premultiplied: `from_white_alpha` comes out as mid grey.
            Color32::from_rgba_premultiplied(38, 38, 40, 38)
        }
    }

    /// Secondary text on a selected row, where the normal grey is too faint.
    pub fn text_on_selection(&self) -> Color32 {
        lerp_c32(self.text_secondary, self.text_primary, 0.55)
    }

    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        visuals.panel_fill = Color32::TRANSPARENT;
        // Match hover tooltip / popup backgrounds to the active theme
        visuals.window_fill = if self.is_light {
            Color32::from_rgb(self.surface.r(), self.surface.g(), self.surface.b())
        } else {
            Color32::from_rgba_unmultiplied(16, 16, 20, 242)
        };
        visuals.window_stroke = if self.is_light {
            Stroke::new(1.0_f32, self.border)
        } else {
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 36))
        };
        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.popup_shadow = egui::epaint::Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, if self.is_light { 32 } else { 90 }),
        };
        visuals.extreme_bg_color = self.input_bg;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = self.accent_soft;
        visuals.selection.stroke = Stroke::NONE;

        let cr = CornerRadius::same(8);
        visuals.widgets.inactive.corner_radius = cr;
        visuals.widgets.hovered.corner_radius = cr;
        visuals.widgets.active.corner_radius = cr;
        visuals.widgets.open.corner_radius = cr;

        visuals.widgets.inactive.bg_fill = self.surface;
        visuals.widgets.inactive.weak_bg_fill = self.surface;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);

        visuals.widgets.hovered.bg_fill = self.surface_hover;
        visuals.widgets.hovered.weak_bg_fill = self.surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_primary);

        visuals.widgets.active.bg_fill = self.accent_soft;
        visuals.widgets.active.weak_bg_fill = self.accent_soft;
        visuals.widgets.active.bg_stroke = Stroke::NONE;

        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style.spacing.item_spacing = Vec2::new(5.0, 4.0);
            style.spacing.button_padding = Vec2::new(7.0, 2.5);
            style.spacing.scroll.bar_width = 2.5;
        });
    }

    /// Corners that touch an edge of the screen stay square.
    pub fn corner_radius_eased(edges: Edges, eased: f32) -> CornerRadius {
        let r = (14.0 + (22.0 - 14.0) * eased.clamp(0.0, 1.0)).round() as u8;
        let corner = |touches: bool| if touches { 0 } else { r };
        CornerRadius {
            nw: corner(edges.left || edges.top),
            ne: corner(edges.right || edges.top),
            sw: corner(edges.left || edges.bottom),
            se: corner(edges.right || edges.bottom),
        }
    }

    pub fn with_album_tint(
        mut self,
        primary: Color32,
        _secondary: Color32,
        strength: f32,
    ) -> Self {
        let s = strength.clamp(0.0, 1.0);
        if s > 0.01 {
            if self.is_light {
                let pastel_bg = Color32::from_rgba_unmultiplied(
                    ((primary.r() as u16 + 255 * 4) / 5) as u8,
                    ((primary.g() as u16 + 255 * 4) / 5) as u8,
                    ((primary.b() as u16 + 255 * 4) / 5) as u8,
                    self.bg.a(),
                );
                self.bg = lerp_c32(self.bg, pastel_bg, s * 0.55);
            } else {
                // Enforce minimum luminance so dark navy/maroon album covers stay legible on black!
                let lifted = ensure_min_luminance(primary, 0.58);
                self.accent = lerp_c32(self.accent, lifted, s);
                self.accent_soft = Color32::from_rgba_unmultiplied(
                    self.accent.r(),
                    self.accent.g(),
                    self.accent.b(),
                    58,
                );
            }
        }
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_shell(
        &self,
        painter: &Painter,
        rect: Rect,
        shape: HudShape,
        edges: Edges,
        theme: ThemeKind,
        eased: f32,
        album_blur: Option<(&egui::TextureHandle, f32)>,
        glass_backdrop: Option<(&egui::TextureHandle, Rect)>,
    ) {
        // egui snaps filled boxes to whole pixels. Snap first, or a gap opens beside the ears.
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, painter.pixels_per_point());
        let cr = Self::corner_radius_eased(edges, eased);
        let ear_r = 8.0 + 3.0 * eased.clamp(0.0, 1.0);
        let ears = ears(rect, edges);
        let paint_ears = |fill: Color32, textured: Option<(egui::TextureId, Rect, Rect)>| {
            for &ear in &ears {
                paint_concave_ear(painter, ear, ear_r, fill, textured);
            }
        };

        if shape == HudShape::FloatingIsland {
            // Real GPU-blurred ambient drop shadow so the Floating Island truly floats
            let shadow = egui::epaint::Shadow {
                offset: [0, 5],
                blur: 16,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(
                    0,
                    0,
                    0,
                    if self.is_light { 42 } else { 96 },
                ),
            };
            painter.add(shadow.as_shape(rect, cr));
        }

        // Keep the glass rim and tinted surface when desktop capture fails.
        if theme == ThemeKind::LiquidGlass {
            let fallback_tint = Color32::from_rgba_unmultiplied(21, 22, 25, 224);
            if let Some((tex, uv)) = glass_backdrop {
                painter.add(Shape::Rect(
                    egui::epaint::RectShape::filled(rect, cr, Color32::WHITE)
                        .with_texture(tex.id(), uv),
                ));
            } else {
                painter.rect_filled(rect, cr, fallback_tint);
            }
            let rim = Stroke::new(1.0_f32, Color32::from_white_alpha(52));
            match shape {
                HudShape::FloatingIsland => {
                    painter.rect_stroke(rect.shrink(0.5), cr, rim, StrokeKind::Inside);
                }
                HudShape::Notch => {
                    let ear_texture = glass_backdrop.map(|(tex, uv)| (tex.id(), rect, uv));
                    let ear_color = if ear_texture.is_some() {
                        Color32::WHITE
                    } else {
                        fallback_tint
                    };
                    paint_ears(ear_color, ear_texture);
                    paint_notch_silhouette_stroke(painter, rect, edges, ear_r, eased, rim);
                }
            }
        } else {
            painter.rect_filled(rect, cr, self.bg);
            paint_ears(self.bg, None);
        }

        // 3. Real 80%-blurred album art GPU texture backdrop (dark themes only)
        if !self.is_light {
            if let Some((tex, strength)) = album_blur {
                if strength > 0.01 {
                    let base_a = if theme == ThemeKind::LiquidGlass {
                        115.0
                    } else {
                        215.0
                    };
                    let alpha = (base_a * strength).clamp(0.0, 255.0) as u8;
                    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
                    let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
                    painter.add(Shape::Rect(
                        egui::epaint::RectShape::filled(rect, cr, tint)
                            .with_texture(tex.id(), uv),
                    ));
                    let scrim = Color32::from_rgba_unmultiplied(
                        8,
                        8,
                        10,
                        ((if theme == ThemeKind::LiquidGlass { 48.0 } else { 90.0 }) * strength)
                            as u8,
                    );
                    painter.rect_filled(rect, cr, scrim);

                    paint_ears(tint, Some((tex.id(), rect, uv)));
                    paint_ears(scrim, None);
                }
            }
        }

        // 4. Crisp 1.0px outer silhouette rim for Pastel & Black Floating Island ONLY
        if theme != ThemeKind::LiquidGlass && (self.is_light || shape == HudShape::FloatingIsland) {
            let stroke_w = 1.0_f32;
            match shape {
                HudShape::FloatingIsland => {
                    painter.rect_stroke(
                        rect.shrink(0.5),
                        cr,
                        Stroke::new(stroke_w, self.border),
                        StrokeKind::Inside,
                    );
                }
                HudShape::Notch => {
                    paint_notch_silhouette_stroke(
                        painter,
                        rect,
                        edges,
                        ear_r,
                        eased,
                        Stroke::new(stroke_w, self.border),
                    );
                }
            }
        }
    }
}

/// Where a notch flares out into the screen edge: the shell's corner, the direction along
/// the edge away from the shell, and the direction into the screen.
#[derive(Clone, Copy)]
struct Ear {
    corner: Pos2,
    along: Vec2,
    inward: Vec2,
}

impl Ear {
    /// The arc from the tip on the screen edge (`t` = 0) to the side of the shell (`t` = 1).
    fn point(&self, size: f32, radius: f32, t: f32) -> Pos2 {
        let (sin, cos) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
        let center = self.corner + (self.along + self.inward) * size;
        center - self.inward * (cos * radius) - self.along * (sin * radius)
    }
}

/// The shell's corners clockwise from the top left, each with the side before and after it.
fn corners(rect: Rect, edges: Edges) -> [(Pos2, Vec2, Vec2, bool, bool); 4] {
    let (up, down, left, right) = (Vec2::UP, Vec2::DOWN, Vec2::LEFT, Vec2::RIGHT);
    // (corner, outward normal of the side before, of the side after, and whether they touch)
    [
        (rect.left_top(), left, up, edges.left, edges.top),
        (rect.right_top(), up, right, edges.top, edges.right),
        (rect.right_bottom(), right, down, edges.right, edges.bottom),
        (rect.left_bottom(), down, left, edges.bottom, edges.left),
    ]
}

/// One ear at each corner where a touching side meets a free one.
fn ears(rect: Rect, edges: Edges) -> Vec<Ear> {
    corners(rect, edges)
        .into_iter()
        .filter_map(|(corner, before, after, before_touches, after_touches)| {
            match (before_touches, after_touches) {
                (true, false) => Some(Ear { corner, along: after, inward: -before }),
                (false, true) => Some(Ear { corner, along: before, inward: -after }),
                _ => None,
            }
        })
        .collect()
}

/// Strokes the free outline of a notch, ears included, without a line along the screen edge.
fn paint_notch_silhouette_stroke(
    painter: &Painter,
    rect: Rect,
    edges: Edges,
    ear_r: f32,
    eased: f32,
    stroke: Stroke,
) {
    const STEPS: usize = 20;
    let round = ThemePalette::corner_radius_eased(Edges::default(), eased).nw as f32;
    let r = round.min(rect.height() * 0.48).min(rect.width() * 0.45);
    let corners = corners(rect, edges);
    // Start right after a touching side, so the line never has to cross one.
    let Some(start) = corners.iter().position(|c| c.3 && !c.4) else {
        return;
    };
    let mut points = Vec::with_capacity((STEPS + 1) * 4);
    for i in 0..4 {
        let (corner, before, after, before_touches, after_touches) = corners[(start + i) % 4];
        let steps = (0..=STEPS).map(|i| i as f32 / STEPS as f32);
        match (before_touches, after_touches) {
            (true, false) => {
                let ear = Ear { corner, along: after, inward: -before };
                points.extend(steps.map(|t| ear.point(ear_r, ear_r, t)));
            }
            (false, true) => {
                let ear = Ear { corner, along: before, inward: -after };
                points.extend(steps.map(|t| ear.point(ear_r, ear_r, 1.0 - t)));
                break;
            }
            (false, false) => {
                let center = corner - (before + after) * r;
                points.extend(steps.map(|t| {
                    let (sin, cos) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
                    center + before * (cos * r) + after * (sin * r)
                }));
            }
            (true, true) => break,
        }
    }
    painter.add(Shape::line(points, stroke));
}

pub(crate) fn lerp_c32(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8,
    )
}

fn ensure_min_luminance(c: Color32, min_lum: f32) -> Color32 {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if lum >= min_lum {
        return c;
    }
    let lift = ((min_lum - lum) / (1.0 - lum).max(0.05)).clamp(0.0, 0.75);
    Color32::from_rgb(
        ((r + (1.0 - r) * lift) * 255.0).clamp(0.0, 255.0) as u8,
        ((g + (1.0 - g) * lift) * 255.0).clamp(0.0, 255.0) as u8,
        ((b + (1.0 - b) * lift) * 255.0).clamp(0.0, 255.0) as u8,
    )
}

/// Paints a smooth concave quarter-circle fillet at the top-left or top-right of the Notch,
/// computing per-vertex UVs relative to `shell_rect` so Liquid Glass and album blur never show a flat patch.
fn paint_concave_ear(
    painter: &Painter,
    ear: Ear,
    r: f32,
    fill: Color32,
    textured: Option<(egui::TextureId, Rect, Rect)>,
) {
    let steps = 24usize;
    let mut mesh = match textured {
        Some((tex_id, _, _)) => egui::Mesh::with_texture(tex_id),
        None => egui::Mesh::default(),
    };
    let push_v = |m: &mut egui::Mesh, pos: Pos2, col: Color32| {
        let uv = match textured {
            Some((_, shell, uv_rect)) => {
                let fx = ((pos.x - shell.min.x) / shell.width().max(1.0)).clamp(0.0, 1.0);
                let fy = ((pos.y - shell.min.y) / shell.height().max(1.0)).clamp(0.0, 1.0);
                Pos2::new(
                    uv_rect.min.x + fx * uv_rect.width(),
                    uv_rect.min.y + fy * uv_rect.height(),
                )
            }
            None => Pos2::ZERO,
        };
        m.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: col,
        });
    };

    let origin_idx = mesh.vertices.len() as u32;
    push_v(&mut mesh, ear.corner, fill);

    // Solid up to half a pixel before the curve, then a one-pixel fade across it. The arc's
    // center is in the free space, so the fade ends at the *smaller* radius.
    let half = 0.5 / painter.pixels_per_point();
    let r_solid = r + half;
    let r_clear = r - half;
    let transparent = Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 0);
    let mut solid_pts = Vec::with_capacity(steps + 1);
    let mut clear_pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        solid_pts.push(ear.point(r, r_solid, t));
        clear_pts.push(ear.point(r, r_clear, t));
    }

    for &p in &solid_pts {
        push_v(&mut mesh, p, fill);
    }
    let outer_start = mesh.vertices.len() as u32;
    for &p in &clear_pts {
        push_v(&mut mesh, p, transparent);
    }

    for i in 0..steps as u32 {
        mesh.add_triangle(origin_idx, origin_idx + 1 + i, origin_idx + 2 + i);
        // AA fringe quad between the solid and clear arcs
        let i0 = origin_idx + 1 + i;
        let i1 = origin_idx + 2 + i;
        let o0 = outer_start + i;
        let o1 = outer_start + 1 + i;
        mesh.add_triangle(i0, i1, o1);
        mesh.add_triangle(i0, o1, o0);
    }
    painter.add(Shape::mesh(mesh));
}

/// Downsample, frost and tint a captured desktop region before uploading it.
pub fn build_liquid_glass_texture(
    src_w: u32,
    src_h: u32,
    src_rgba: &[u8],
    frost_pct: f32,
    opacity_pct: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    if src_w == 0
        || src_h == 0
        || src_rgba.len() < (src_w as usize).saturating_mul(src_h as usize).saturating_mul(4)
    {
        return None;
    }
    let img = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(src_w, src_h, src_rgba)?;
    let scale = (240.0 / src_w as f32).min(144.0 / src_h as f32).min(1.0);
    let out_w = (src_w as f32 * scale).round().max(1.0) as u32;
    let out_h = (src_h as f32 * scale).round().max(1.0) as u32;
    let mut small =
        image::imageops::resize(&img, out_w, out_h, image::imageops::FilterType::Triangle);

    let sigma = (frost_pct.clamp(0.0, 100.0) / 100.0) * 12.0;
    if sigma >= 0.25 {
        small = image::imageops::blur(&small, sigma);
    }

    let op = opacity_pct.clamp(0.0, 100.0) / 100.0;
    let mut out = small.into_raw();
    for (index, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let r = px[0] as f32;
        let g = px[1] as f32;
        let b = px[2] as f32;
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let scrim = (0.15 + op * 0.38 + lum / 255.0 * 0.48).min(0.92);
        // Stable, low-contrast grain gives the blur a matte finish.
        let seed = index as u32;
        let grain = (((seed ^ (seed >> 7)).wrapping_mul(0x9e37_79b9) >> 29) as f32 - 3.5) * 0.5;
        for (channel, tint) in px[..3].iter_mut().zip([16.0, 17.0, 20.0]) {
            let source = lum + (*channel as f32 - lum) * 0.90;
            *channel = (source * (1.0 - scrim) + tint * scrim + grain)
                .clamp(0.0, 255.0) as u8;
        }
        px[3] = 255;
    }

    Some((out_w, out_h, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fade must end in the free space. On the shell's side the solid fill hides it and
    /// the curve turns into stairs.
    #[test]
    fn notch_ears_fade_outwards_and_meet_the_snapped_shell() {
        let pal = ThemePalette::from_config(
            ThemeKind::Black,
            PastelPalette::Lavender,
            &CustomThemeColors::default(),
        );
        let edges = Edges { top: true, ..Default::default() };
        let rect = Rect::from_min_max(Pos2::new(50.3, 0.0), Pos2::new(250.7, 34.0));
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            pal.paint_shell(
                &painter, rect, HudShape::Notch, edges, ThemeKind::Black, 0.0, None, None,
            );
        });
        let meshes: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .collect();
        assert_eq!(meshes.len(), 2);
        for mesh in meshes {
            let corner = mesh.vertices[0].pos;
            assert!(corner.x == 50.0 || corner.x == 251.0, "{corner:?}");
            let side = if corner.x < 100.0 { -8.0 } else { 8.0 };
            let free_center = corner + Vec2::new(side, 8.0);
            let arc = |transparent: bool| -> Vec<f32> {
                let arc = mesh.vertices[1..].iter();
                arc.filter(|v| (v.color.a() == 0) == transparent)
                    .map(|v| v.pos.distance(free_center))
                    .collect()
            };
            let (clear, solid) = (arc(true), arc(false));
            assert_eq!(clear.len(), solid.len());
            assert!(clear.iter().zip(&solid).all(|(clear, solid)| clear < solid));
        }
    }
}
