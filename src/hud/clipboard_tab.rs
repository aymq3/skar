use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::platform;
use crate::services::clipboard::{copy_item_to_clipboard, save_clipboard_history};
use crate::state::{ClipboardKind, SharedState};
use crate::theme::ThemePalette;
use egui::{Color32, ColorImage, RichText, ScrollArea, TextureHandle, TextureOptions, Ui, Vec2};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipFilter {
    All,
    Pinned,
    Text,
    Link,
    Image,
    Files,
}

impl ClipFilter {
    pub const ALL: [ClipFilter; 6] = [
        ClipFilter::All,
        ClipFilter::Pinned,
        ClipFilter::Text,
        ClipFilter::Link,
        ClipFilter::Image,
        ClipFilter::Files,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ClipFilter::All => "All",
            ClipFilter::Pinned => "Pin",
            ClipFilter::Text => "Txt",
            ClipFilter::Link => "Url",
            ClipFilter::Image => "Img",
            ClipFilter::Files => "File",
        }
    }
}

pub struct ClipboardUiState {
    pub filter: ClipFilter,
    pub query: String,
    pub thumb_cache: HashMap<String, TextureHandle>,
}

impl Default for ClipboardUiState {
    fn default() -> Self {
        Self {
            filter: ClipFilter::All,
            query: String::new(),
            thumb_cache: HashMap::new(),
        }
    }
}

pub fn draw_clipboard_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    ui_state: &mut ClipboardUiState,
    pal: &ThemePalette,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 24.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for f in ClipFilter::ALL {
                let selected = ui_state.filter == f;
                if widgets::pill_button(
                    ui,
                    f.label(),
                    if selected { pal.tab_active_bg } else { Color32::TRANSPARENT },
                    if selected { pal.text_primary } else { pal.text_secondary },
                    pal,
                )
                .clicked()
                {
                    ui_state.filter = f;
                }
            }
            ui.add_space(4.0);
            widgets::sleek_input(ui, &mut ui_state.query, "Search...", 112.0, pal);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_btn(
                    ui,
                    Icon::Close,
                    20.0,
                    pal.surface_hover,
                    pal.text_secondary,
                    "Clear unpinned",
                )
                .clicked()
                {
                    st.clipboard.retain(|c| c.pinned);
                    save_clipboard_history(&st.clipboard);
                }
            });
        },
    );

    ui.add_space(5.0);

    ui_state
        .thumb_cache
        .retain(|id, _| st.clipboard.iter().any(|c| c.id == *id));

    let q_lower = ui_state.query.to_lowercase();
    let mut indices: Vec<usize> = st
        .clipboard
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let filter_ok = match ui_state.filter {
                ClipFilter::All => true,
                ClipFilter::Pinned => c.pinned,
                ClipFilter::Text => c.kind == ClipboardKind::Text,
                ClipFilter::Link => c.kind == ClipboardKind::Link,
                ClipFilter::Image => c.kind == ClipboardKind::Image,
                ClipFilter::Files => c.kind == ClipboardKind::Files,
            };
            let query_ok = q_lower.is_empty()
                || c.preview.to_lowercase().contains(&q_lower)
                || c.text
                    .as_ref()
                    .map(|t| t.to_lowercase().contains(&q_lower))
                    .unwrap_or(false);
            filter_ok && query_ok
        })
        .map(|(i, _)| i)
        .collect();

    indices.sort_by_key(|&i| !st.clipboard[i].pinned);

    if indices.is_empty() {
        ui.add_space(34.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("No clips yet")
                    .size(12.0)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.label(
                RichText::new("Copy text, links, images, or files")
                    .size(10.5)
                    .color(pal.text_secondary),
            );
        });
        return;
    }

    let mut toggle_pin_idx: Option<usize> = None;
    let mut delete_idx: Option<usize> = None;
    let mut copied_msg: Option<String> = None;

    ScrollArea::vertical()
        .max_height(126.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    right: 8,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    for idx in indices {
                        let item = st.clipboard[idx].clone();
                        widgets::glass_card(ui, pal, 6.0, |ui| {
                            ui.horizontal(|ui| {
                                // Color-coded category pill (light & dark mode aware!)
                                let (tag, tag_bg, tag_fg) = match (item.kind.clone(), pal.is_light) {
                                    (ClipboardKind::Files, false) => (
                                        "FILE",
                                        Color32::from_rgb(67, 45, 18),
                                        Color32::from_rgb(245, 158, 11),
                                    ),
                                    (ClipboardKind::Files, true) => (
                                        "FILE",
                                        Color32::from_rgb(254, 243, 199),
                                        Color32::from_rgb(180, 83, 9),
                                    ),
                                    (ClipboardKind::Image, false) => (
                                        "IMG",
                                        Color32::from_rgb(20, 58, 32),
                                        Color32::from_rgb(34, 197, 94),
                                    ),
                                    (ClipboardKind::Image, true) => (
                                        "IMG",
                                        Color32::from_rgb(220, 252, 231),
                                        Color32::from_rgb(21, 128, 61),
                                    ),
                                    (ClipboardKind::Link, false) => (
                                        "URL",
                                        Color32::from_rgb(20, 41, 66),
                                        Color32::from_rgb(56, 189, 248),
                                    ),
                                    (ClipboardKind::Link, true) => (
                                        "URL",
                                        Color32::from_rgb(224, 242, 254),
                                        Color32::from_rgb(3, 105, 161),
                                    ),
                                    (ClipboardKind::Text, _) => (
                                        "TXT",
                                        pal.surface_hover,
                                        pal.text_secondary,
                                    ),
                                };
                                egui::Frame::new()
                                    .fill(tag_bg)
                                    .corner_radius(egui::CornerRadius::same(5))
                                    .inner_margin(egui::Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(tag).size(8.5).strong().color(tag_fg));
                                    });

                                if item.kind == ClipboardKind::Image {
                            if let Some(img_path) = &item.image_path {
                                if !ui_state.thumb_cache.contains_key(&item.id) {
                                    if let Ok(dyn_img) = image::open(img_path) {
                                        let thumb = dyn_img.thumbnail(40, 26).to_rgba8();
                                        let (w, h) = thumb.dimensions();
                                        let ci = ColorImage::from_rgba_unmultiplied(
                                            [w as usize, h as usize],
                                            thumb.as_raw(),
                                        );
                                        let handle = ui.ctx().load_texture(
                                            format!("clip-{}", item.id),
                                            ci,
                                            TextureOptions::LINEAR,
                                        );
                                        ui_state.thumb_cache.insert(item.id.clone(), handle);
                                    }
                                }
                                if let Some(tex) = ui_state.thumb_cache.get(&item.id) {
                                    ui.add(
                                        egui::Image::from_texture(tex)
                                            .max_size(Vec2::new(34.0, 20.0))
                                            .corner_radius(4.0),
                                    );
                                }
                            }
                        }

                        ui.label(
                            RichText::new(truncate(&item.preview, 40))
                                .size(11.0)
                                .color(pal.text_primary),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            if widgets::icon_btn(
                                ui,
                                Icon::Close,
                                18.0,
                                Color32::TRANSPARENT,
                                pal.text_secondary,
                                "Delete",
                            )
                            .clicked()
                            {
                                delete_idx = Some(idx);
                            }
                            if widgets::icon_btn(
                                ui,
                                Icon::Pin,
                                18.0,
                                if item.pinned {
                                    pal.accent_soft
                                } else {
                                    Color32::TRANSPARENT
                                },
                                if item.pinned {
                                    pal.accent
                                } else {
                                    pal.text_secondary
                                },
                                if item.pinned { "Unpin" } else { "Pin" },
                            )
                            .clicked()
                            {
                                toggle_pin_idx = Some(idx);
                            }
                            if item.kind == ClipboardKind::Link {
                                if let Some(url) = &item.text {
                                    if widgets::icon_btn(
                                        ui,
                                        Icon::External,
                                        18.0,
                                        Color32::TRANSPARENT,
                                        pal.text_secondary,
                                        "Open link",
                                    )
                                    .clicked()
                                    {
                                        platform::open_path_or_url(url);
                                    }
                                }
                            }
                            if widgets::icon_btn(
                                ui,
                                Icon::Copy,
                                18.0,
                                pal.surface_hover,
                                pal.text_primary,
                                "Copy",
                            )
                            .clicked()
                            {
                                match copy_item_to_clipboard(&item) {
                                    Ok(()) => copied_msg = Some("Copied".into()),
                                    Err(e) => copied_msg = Some(e),
                                }
                            }
                        });
                    });
                });
                ui.add_space(3.0);
            }
                });
        });

    if let Some(i) = toggle_pin_idx {
        st.clipboard[i].pinned = !st.clipboard[i].pinned;
        save_clipboard_history(&st.clipboard);
    }
    if let Some(i) = delete_idx {
        st.clipboard.remove(i);
        save_clipboard_history(&st.clipboard);
    }
    if let Some(m) = copied_msg {
        st.set_status(m);
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
