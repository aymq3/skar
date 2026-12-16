use super::help::HelpUi;
use super::layout::*;
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::platform;
use crate::state::SharedState;
use egui::{Align, Color32, CornerRadius, Frame, Layout, RichText, Sense, Stroke, Ui, Vec2};
use crate::i18n::t;
use std::time::Instant;

#[cfg(target_os = "windows")]
const SHORTCUT_LABEL: &str = "Start menu shortcut";
#[cfg(not(target_os = "windows"))]
const SHORTCUT_LABEL: &str = "Application menu shortcut";

/// True when the user asks to run setup again.
pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    wayland_banner_dismissed: &mut bool,
    help: &mut HelpUi,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) -> bool {
    page_header(ui, pal, "System");

    group(ui, pal, highlight, None, |g, ui| {
        let language = &mut st.config.language;
        let before = language.clone();
        g.row(ui, "language", "App language", None, |ui| {
            egui::ComboBox::from_id_salt("app_language")
                .selected_text(crate::i18n::language_name(language))
                .width(160.0)
                .show_ui(ui, |ui| {
                    for &(code, _) in crate::i18n::LANGUAGES {
                        ui.selectable_value(language, code.to_owned(), crate::i18n::language_name(code));
                    }
                });
        });
        if *language != before {
            crate::i18n::init(language);
            st.config.save();
            ui.ctx().request_repaint();
        }
    });

    if platform::is_wayland_session() && !*wayland_banner_dismissed {
        draw_wayland_banner(ui, pal, wayland_banner_dismissed);
        ui.add_space(14.0);
    }

    group(ui, pal, highlight, Some("Startup"), |g, ui| {
        let mut desired_autostart = st.config.autostart_enabled;
        let mut autostart_toggled = false;
        g.row(
            ui,
            "autostart",
            "Launch on login",
            Some("Start with your system"),
            |ui| {
                autostart_toggled =
                    widgets::ios_switch(ui, &mut desired_autostart, &pal.theme_palette()).changed();
            },
        );
        if autostart_toggled {
            match platform::set_autostart(desired_autostart) {
                Ok(msg) => {
                    st.config.autostart_enabled = desired_autostart;
                    st.config.save();
                    st.set_status(msg);
                }
                Err(err) => st.set_status(err),
            }
        }

        let mut install_shortcut = false;
        g.row(
            ui,
            "shortcut_install",
            SHORTCUT_LABEL,
            Some("Add a launcher entry"),
            |ui| {
                install_shortcut = widgets::pill_button(
                    ui,
                    "Install",
                    pal.text_primary,
                    pal.canvas_bg,
                    &pal.theme_palette(),
                )
                .clicked();
            },
        );
        if install_shortcut {
            match platform::install_app_menu_shortcut() {
                Ok(msg) => st.set_status(msg),
                Err(err) => st.set_status(err),
            }
        }
    });

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    group(ui, pal, highlight, Some("Feedback"), |g, ui| {
        let sound_changed = g.toggle(
            ui,
            "interface_sounds",
            &mut st.config.interface_sounds,
            "Interface sounds",
            Some("Play a short sound for toolbar actions"),
        );
        let haptics_changed = g.toggle(
            ui,
            "controller_haptics",
            &mut st.config.controller_haptics,
            "Controller vibration",
            Some("Pulse the first connected game controller on toolbar actions"),
        );
        if sound_changed || haptics_changed {
            st.config.save();
        }
    });

    #[cfg(any(windows, target_os = "linux"))]
    group(ui, pal, highlight, Some("Experimental"), |g, ui| {
        use crate::config::SwitchStyle::*;
        let style = &mut st.config.alt_tab;
        let old = *style;
        g.row_tagged(
            ui,
            "alt_tab",
            "Alt+Tab switcher",
            Some("(WIP)"),
            Some("Choose a style to enable Skar’s switcher."),
            |ui| {
                let label = |s| match s {
                    Windows if cfg!(windows) => "Windows default",
                    Windows => "System default",
                    Ring => "Ring",
                    Fan => "Fan",
                    Flip3D => "Flip 3D",
                };
                egui::ComboBox::from_id_salt("alt_tab_style")
                    .selected_text(crate::i18n::ui(label(*style)))
                    .width(140.0)
                    .show_ui(ui, |ui| {
                        for s in [Windows, Ring, Fan, Flip3D] {
                            ui.selectable_value(style, s, crate::i18n::ui(label(s)));
                        }
                    });
            },
        );
        if old != *style {
            st.config.save();
        }
        #[cfg(target_os = "linux")]
        if let Some(name) =
            crate::hud::switcher_busy_shortcut().filter(|_| st.config.alt_tab != Windows)
        {
            g.note(ui, |ui| {
                ui.colored_label(
                    pal.theme_palette().warning,
                    format!("{name} is still used by your desktop. Remove it in your desktop's window manager keyboard settings and Skar takes over in a few seconds."),
                );
            });
        }
    });

    let mut run_setup = false;
    group(ui, pal, highlight, Some(&t!("help.title")), |g, ui| {
        help.draw_report(ui, g, st, pal);
        g.row(ui, "run_setup", &t!("help.setup"), None, |ui| {
            run_setup = widgets::pill_button(
                ui,
                &t!("help.setup_start"),
                pal.hover,
                pal.text_primary,
                &pal.theme_palette(),
            )
            .clicked();
        });
    });

    #[cfg(target_os = "linux")]
    {
        record_id("linux_tools");
        let top = ui.next_widget_position();
        group(ui, pal, highlight, Some(&t!("help.tools")), |g, ui| {
            help.draw_tools(ui, g, st, pal);
        });
        let end = ui.next_widget_position();
        let rect = egui::Rect::from_min_max(top, egui::pos2(ui.max_rect().max.x, end.y - 10.0));
        check_highlight(ui, pal, rect, highlight, "linux_tools");
    }
    run_setup
}

fn draw_wayland_banner(ui: &mut Ui, pal: &SettingsPalette, dismissed: &mut bool) {
    let warn = pal.theme_palette().warning;
    Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(
            warn.r(),
            warn.g(),
            warn.b(),
            20,
        ))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(warn.r(), warn.g(), warn.b(), 72),
        ))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_icon(ui.painter(), Icon::AlertCircle, icon_rect.center(), 14.0, warn);

                let text_w = (ui.available_width() - 24.0).max(120.0);
                ui.allocate_ui(Vec2::new(text_w, 0.0), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Wayland session: global shortcuts, window switching, screen search and Always-on-top need an X11 session. Choose an X11/Xorg session at login for full support.",
                            )
                            .size(11.5)
                            .color(pal.text_primary),
                        )
                        .wrap(),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if mini_icon_button(ui, Icon::Close, 16.0, pal.text_secondary)
                        .on_hover_text(crate::i18n::ui("Dismiss"))
                        .clicked()
                    {
                        *dismissed = true;
                    }
                });
            });
        });
}
