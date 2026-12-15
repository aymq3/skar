use super::*;

/// The system folder dialog, open on another thread.
type FolderPicker = Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>;

/// Work the screen-capture settings have running in the background.
#[derive(Default)]
pub(super) struct CaptureUi {
    screenshot_folder: FolderPicker,
    recording_folder: FolderPicker,
    #[cfg(any(windows, target_os = "linux"))]
    recorder: Option<crate::commands::hotkey::Recorder>,
}

impl CaptureUi {
    pub(super) fn is_recording(&self) -> bool {
        #[cfg(any(windows, target_os = "linux"))]
        return self.recorder.is_some();
        #[cfg(not(any(windows, target_os = "linux")))]
        false
    }

    /// Frees the keyboard when the page is left mid-recording.
    pub(super) fn stop_recording(&mut self) {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.recorder = None;
        }
    }
}

struct FolderSetting {
    id: &'static str,
    title: &'static str,
    default_name: &'static str,
    chosen: fn(&mut AppConfig) -> &mut String,
    resolve: fn(&str) -> std::path::PathBuf,
}

/// Shows where files are saved, with buttons to open, reset and choose the folder.
fn folder_row(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    picker: &mut FolderPicker,
    setting: FolderSetting,
) {
    if let Some(rx) = picker.as_ref() {
        match rx.try_recv() {
            Ok(Some(path)) => {
                *(setting.chosen)(&mut st.config) = path.to_string_lossy().into_owned();
                st.config.save();
                *picker = None;
            }
            Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => *picker = None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }
    let chosen = (setting.chosen)(&mut st.config).clone();
    let shown = if chosen.is_empty() { setting.default_name } else { &chosen };
    setting_row(ui, pal, highlight, setting.id, setting.title, Some(shown), |ui| {
        let picking = picker.is_some();
        let open = widgets::icon_btn(
            ui,
            Icon::Folder,
            20.0,
            Color32::TRANSPARENT,
            pal.text_secondary,
            "Open folder",
        );
        if open.clicked() {
            let folder = (setting.resolve)(&chosen);
            // It may not exist before the first file is saved.
            match std::fs::create_dir_all(&folder) {
                Ok(()) => platform::open_path_or_url(&folder.to_string_lossy()),
                Err(err) => st.set_status(format!("Couldn't open the folder: {err}")),
            }
        }
        if !picking && reset_button(ui, pal, (setting.chosen)(&mut st.config), String::new()) {
            st.config.save();
        }
        if ui
            .add_enabled(!picking, egui::Button::new("Choose…"))
            .clicked()
        {
            let (tx, rx) = std::sync::mpsc::channel();
            *picker = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let picked = rfd::FileDialog::new().pick_folder();
                let _ = tx.send(picked);
                ctx.request_repaint();
            });
        }
    });
}

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    capture: &mut CaptureUi,
    slider_dirty: &mut bool,
    wayland_banner_dismissed: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(
        ui,
        pal,
        "Behavior",
        "Control how the HUD responds and starts with your system.",
    );
    if platform::is_wayland_session() && !*wayland_banner_dismissed {
        draw_wayland_banner(ui, pal, wayland_banner_dismissed);
        ui.add_space(12.0);
    }
    subsection_header(ui, pal, "Screen capture");
    #[cfg(any(windows, target_os = "linux"))]
    {
        use crate::commands::hotkey::{Hotkey, Recorder};
        if let Some(result) = capture.recorder.as_ref().and_then(Recorder::poll) {
            capture.recorder = None;
            if let Some(hotkey) = result {
                st.config.capture_shortcut = hotkey;
                st.config.save();
            }
        }
        let current = st.config.capture_shortcut;
        let recording = capture.recorder.is_some();
        setting_row(
            ui,
            pal,
            highlight,
            "capture_shortcut",
            "Screen capture shortcut",
            Some(if recording {
                "Press any key or combination. Esc cancels."
            } else {
                "Click to record any key or combination"
            }),
            |ui| {
                if !current.is_off()
                    && !recording
                    && widgets::icon_btn(
                        ui,
                        Icon::Close,
                        20.0,
                        Color32::TRANSPARENT,
                        pal.theme_palette().text_secondary,
                        "Turn off",
                    )
                    .clicked()
                {
                    st.config.capture_shortcut = Hotkey::OFF;
                    st.config.save();
                }
                let text = if recording { "Press keys…".to_owned() } else { current.label() };
                if ui
                    .add(egui::Button::new(text).min_size(Vec2::new(150.0, 0.0)))
                    .clicked()
                {
                    capture.recorder = (!recording).then(|| Recorder::start(ui.ctx()));
                }
            },
        );
        if st.config.capture_shortcut.blocks_typing() {
            ui.colored_label(
                pal.theme_palette().warning,
                "This key won't type anything while Skar is running.",
            );
        }
        if st.capture_shortcut_busy {
            ui.colored_label(
                pal.theme_palette().warning,
                "Shortcut unavailable. Choose another combination.",
            );
        }
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "capture_save_without_asking",
        &mut st.config.capture_save_without_asking,
        "Save screenshots without asking",
        None,
    ) {
        st.config.save();
    }
    folder_row(
        ui,
        st,
        pal,
        highlight,
        &mut capture.screenshot_folder,
        FolderSetting {
            id: "capture_folder",
            title: "Screenshot folder",
            default_name: "Pictures/Screenshots",
            chosen: |config| &mut config.capture_folder,
            resolve: crate::hud::screen_search::screenshot_folder,
        },
    );
    folder_row(
        ui,
        st,
        pal,
        highlight,
        &mut capture.recording_folder,
        FolderSetting {
            id: "recording_folder",
            title: "Recordings folder",
            default_name: "Videos/Recordings",
            chosen: |config| &mut config.recording_folder,
            resolve: crate::services::recorder::folder,
        },
    );
    subsection_header(ui, pal, "Interaction");

    ui.add_enabled_ui(!st.config.open_on_click_only, |ui| {
        if toggle_row(
            ui,
            pal,
            highlight,
            "hover_expand",
            &mut st.config.hover_expand,
            "Hover to expand",
            Some("Expand after hovering briefly"),
        ) {
            st.config.save();
        }
    });
    if toggle_row(
        ui,
        pal,
        highlight,
        "open_on_click_only",
        &mut st.config.open_on_click_only,
        "Open on click only",
        Some("Click the collapsed bar to expand instead of hovering"),
    ) {
        st.config.save();
    }
    let opens_on_hover = st.config.hover_expand && !st.config.open_on_click_only;
    ui.add_enabled_ui(opens_on_hover, |ui| {
        let mut delay_ms = st.config.hover_delay_ms as f32;
        let (changed_d, commit_d) = slider_row(
            ui,
            pal,
            highlight,
            "hover_delay_ms",
            "Hover delay",
            Some("How long to hover before expanding"),
            &mut delay_ms,
            defaults().hover_delay_ms as f32,
            0.0,
            1000.0,
            " ms",
            slider_dirty,
        );
        if changed_d {
            st.config.hover_delay_ms = delay_ms.round().clamp(0.0, 1000.0) as u32;
        }
        if commit_d {
            st.config.save();
        }
    });
    if toggle_row(
        ui,
        pal,
        highlight,
        "double_click_hides",
        &mut st.config.double_click_hides,
        "Double-click to hide",
        Some("Double-click an empty area of the collapsed bar to hide the HUD"),
    ) {
        st.config.save();
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "pin_open",
        &mut st.config.pin_open,
        "Pin expanded",
        None,
    ) {
        st.config.save();
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "fullscreen_overlay",
        &mut st.config.fullscreen_overlay_mode,
        "Always on top",
        Some("Float above fullscreen windows"),
    ) {
        st.style_dirty = true;
        st.config.save();
    }
    ui.add_enabled_ui(st.config.fullscreen_overlay_mode, |ui| {
        let key = &mut st.config.hide_function_key;
        let old = *key;
        setting_row(
            ui,
            pal,
            highlight,
            "hide_function_key",
            "Hold to hide",
            Some("Release to bring Skar back"),
            |ui| {
                let label = |n| {
                    if (1..=12).contains(&n) {
                        format!("F{n}")
                    } else {
                        "Off".to_owned()
                    }
                };
                egui::ComboBox::from_id_salt("hide_key")
                    .selected_text(label(*key))
                    .width(76.0)
                    .show_ui(ui, |ui| {
                        for n in 0..=12 {
                            ui.selectable_value(key, n, label(n));
                        }
                    });
            },
        );
        if old != *key {
            st.config.save();
        }
        if toggle_row(
            ui,
            pal,
            highlight,
            "browser_auto_hide",
            &mut st.config.browser_auto_hide,
            "Hide over maximized browsers",
            Some("Hover directly over the slim bar to open"),
        ) {
            st.config.save();
        }
        if st.config.browser_auto_hide {
            let cfg = &mut st.config;
            let mut changed = false;
            slider_row(
                ui,
                pal,
                highlight,
                "browser_bar_length",
                "Bar length",
                None,
                &mut cfg.browser_bar_length,
                defaults().browser_bar_length,
                *access::LENGTH.start(),
                *access::LENGTH.end(),
                " px",
                slider_dirty,
            );
            let accent =
                ThemePalette::from_config(cfg.theme, cfg.pastel_palette, &cfg.custom_theme).accent;
            let mut rgb = cfg
                .browser_bar_color
                .unwrap_or([accent.r(), accent.g(), accent.b()]);
            setting_row(
                ui,
                pal,
                highlight,
                "browser_bar_color",
                "Bar color",
                None,
                |ui| {
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        cfg.browser_bar_color = Some(rgb);
                        changed = true;
                    }
                    if ui
                        .selectable_label(cfg.browser_bar_color.is_none(), "Theme accent")
                        .clicked()
                    {
                        cfg.browser_bar_color = None;
                        changed = true;
                    }
                },
            );
            setting_row(
                ui,
                pal,
                highlight,
                "browser_hover_seconds",
                "Reveal delay",
                None,
                |ui| {
                    ui.spacing_mut().slider_width = 140.0;
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut cfg.browser_hover_seconds, access::DELAY)
                                .step_by(0.05)
                                .fixed_decimals(2)
                                .suffix(" s"),
                        )
                        .changed();
                    changed |= reset_button(
                        ui,
                        pal,
                        &mut cfg.browser_hover_seconds,
                        defaults().browser_hover_seconds,
                    );
                },
            );
            let (preview, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
            let color = cfg
                .browser_bar_color
                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                .unwrap_or(accent);
            access::paint_bar(
                ui.painter(),
                preview.center(),
                cfg.browser_bar_length.min(preview.width()),
                color,
            );
            *slider_dirty |= changed;
        }
    });
    if toggle_row(
        ui,
        pal,
        highlight,
        "reduce_motion",
        &mut st.config.reduce_motion,
        "Reduce motion",
        Some("Skip HUD expand, tab, and status transitions"),
    ) {
        st.config.save();
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "osd_enabled",
        &mut st.config.osd_enabled,
        "Volume & brightness OSD",
        Some("Show a brief indicator in the notch when volume or brightness changes"),
    ) {
        st.config.save();
    }
    let can_hide = platform::can_hide_system_osd();
    ui.add_enabled_ui(st.config.osd_enabled && can_hide, |ui| {
        if toggle_row(
            ui,
            pal,
            highlight,
            "hide_system_osd",
            &mut st.config.hide_system_osd,
            "Hide system pop-up",
            Some(if can_hide {
                "Turn off the system's own volume and brightness pop-up while Skar runs"
            } else {
                "Your desktop has no setting for this"
            }),
        ) {
            st.config.save();
        }
    });

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        ui.add_space(6.0);
        subsection_header(ui, pal, "Feedback");
        let sound_changed = toggle_row(
            ui,
            pal,
            highlight,
            "interface_sounds",
            &mut st.config.interface_sounds,
            "Interface sounds",
            Some("Play a short sound for toolbar actions"),
        );
        let haptics_changed = toggle_row(
            ui,
            pal,
            highlight,
            "controller_haptics",
            &mut st.config.controller_haptics,
            "Controller vibration",
            Some("Pulse the first connected game controller on toolbar actions"),
        );
        if sound_changed || haptics_changed {
            st.config.save();
        }
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "System Integration");

    let mut desired_autostart = st.config.autostart_enabled;
    let mut autostart_toggled = false;
    setting_row(
        ui,
        pal,
        highlight,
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
    setting_row(
        ui,
        pal,
        highlight,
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

    #[cfg(any(windows, target_os = "linux"))]
    {
        use crate::config::SwitchStyle::*;
        ui.add_space(6.0);
        subsection_header(ui, pal, "Experimental");
        let style = &mut st.config.alt_tab;
        let old = *style;
        setting_row_tagged(
            ui,
            pal,
            highlight,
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
                    .selected_text(label(*style))
                    .width(140.0)
                    .show_ui(ui, |ui| {
                        for s in [Windows, Ring, Fan, Flip3D] {
                            ui.selectable_value(style, s, label(s));
                        }
                    });
            },
        );
        if old != *style {
            st.config.save();
        }
        #[cfg(target_os = "linux")]
        if st.config.alt_tab != Windows && crate::hud::switcher_shortcut_busy() {
            ui.colored_label(
                pal.theme_palette().warning,
                "Alt+Tab is used by your window manager. Remove its Alt+Tab shortcut in your desktop's keyboard settings and Skar takes over automatically.",
            );
        }
    }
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
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(10, 8))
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
                        .on_hover_text("Dismiss")
                        .clicked()
                    {
                        *dismissed = true;
                    }
                });
            });
        });
}
