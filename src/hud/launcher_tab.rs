use crate::config::AppLauncherItem;
use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::platform::{self, SystemAction};
use crate::state::SharedState;
use crate::theme::ThemePalette;
use chrono::Local;
use egui::{Color32, RichText, ScrollArea, Ui, Vec2};

#[derive(Default)]
pub struct LauncherUiState {
    pub new_name: String,
    pub new_cmd: String,
    pub new_icon: String,
}

pub fn draw_launcher_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    ui_state: &mut LauncherUiState,
    pal: &ThemePalette,
) {
    // Compact System / Taskbar / Start Menu actions bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if widgets::icon_btn(ui, Icon::Search, 23.0, pal.accent_soft, pal.accent, "Open command palette").clicked() {
            st.command_requested = true;
        }
        for (label, action) in [
            ("Start", SystemAction::OpenStartMenu),
            ("Desktop", SystemAction::ShowDesktop),
            ("Tasks", SystemAction::OpenTaskManager),
            ("Prefs", SystemAction::OpenSystemSettings),
            ("Lock", SystemAction::LockScreen),
        ] {
            if widgets::pill_button(ui, label, pal.surface_hover, pal.text_primary, pal).clicked() {
                match platform::perform_system_action(action) {
                    Ok(msg) => st.set_status(msg),
                    Err(err) => st.set_status(err),
                }
            }
        }
    });

    ui.add_space(6.0);

    // Quick App Launchers 3-column grid
    let mut delete_idx = None;
    let mut launch_status: Option<String> = None;

    let col_w = ((ui.available_width() - 12.0) / 3.0).floor().max(90.0);

    ScrollArea::vertical()
        .max_height(82.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("launcher_grid")
                .num_columns(3)
                .spacing(Vec2::new(6.0, 6.0))
                .show(ui, |ui| {
                    for (idx, item) in st.config.launchers.iter().enumerate() {
                        widgets::glass_card(ui, pal, 6.0, |ui| {
                            ui.set_width((col_w - 12.0).max(70.0));
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&item.icon)
                                        .size(10.0)
                                        .monospace()
                                        .strong()
                                        .color(pal.accent),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&item.name)
                                                .size(11.0)
                                                .color(pal.text_primary),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    match platform::launch_app(&item.command, &item.args) {
                                        Ok(()) => {
                                            launch_status = Some(format!("Launched {}", item.name));
                                        }
                                        Err(e) => launch_status = Some(e),
                                    }
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if widgets::icon_btn(
                                            ui,
                                            Icon::Close,
                                            16.0,
                                            Color32::TRANSPARENT,
                                            pal.text_secondary,
                                            "Remove",
                                        )
                                        .clicked()
                                        {
                                            delete_idx = Some(idx);
                                        }
                                    },
                                );
                            });
                        });
                        if (idx + 1) % 3 == 0 {
                            ui.end_row();
                        }
                    }
                });
        });

    if let Some(i) = delete_idx {
        st.config.launchers.remove(i);
        st.config.save();
    }
    if let Some(msg) = launch_status {
        st.set_status(msg);
    }

    ui.add_space(5.0);

    // Inline add app row (explicit 24px row height so inputs & + button share exact vertical center)
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 24.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            widgets::sleek_input(ui, &mut ui_state.new_icon, "Tag", 42.0, pal);
            widgets::sleek_input(ui, &mut ui_state.new_name, "Name", 94.0, pal);
            let cmd_resp =
                widgets::sleek_input(ui, &mut ui_state.new_cmd, "Command (code, spotify)", 206.0, pal);
            let add_clicked =
                widgets::icon_btn(ui, Icon::Plus, 22.0, pal.accent_soft, pal.accent, "Add app")
                    .clicked();
            let enter_pressed =
                cmd_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (add_clicked || enter_pressed)
                && !ui_state.new_name.trim().is_empty()
                && !ui_state.new_cmd.trim().is_empty()
            {
                let icon = if ui_state.new_icon.trim().is_empty() {
                    "APP".into()
                } else {
                    ui_state.new_icon.trim().chars().take(4).collect()
                };
                st.config.launchers.push(AppLauncherItem {
                    id: format!("app-{}", Local::now().timestamp_millis()),
                    name: ui_state.new_name.trim().to_string(),
                    icon,
                    command: ui_state.new_cmd.trim().to_string(),
                    args: Vec::new(),
                });
                ui_state.new_icon.clear();
                ui_state.new_name.clear();
                ui_state.new_cmd.clear();
                st.config.save();
            }
        },
    );
}
