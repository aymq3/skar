#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod commands;
mod hud;
mod platform;
mod services;
mod state;
mod theme;

use crate::config::AppConfig;
use crate::hud::{SkarApp, WINDOW_TITLE};
use crate::state::SharedState;
use egui::{Pos2, ViewportBuilder, WindowLevel};
use std::sync::{Arc, Mutex};

fn main() -> eframe::Result<()> {
    if services::agents::hooks::run_from_args() {
        return Ok(());
    }
    let config = AppConfig::load();
    if std::env::args().nth(1).as_deref() == Some("dmenu") {
        return commands::menu::run(config);
    }
    #[cfg(target_os = "windows")]
    let initial_size = crate::hud::WINDOW_CANVAS_SIZE;
    #[cfg(not(target_os = "windows"))]
    let initial_size = egui::Vec2::new(232.0, 44.0);
    // eframe creates the Windows HWND hidden. Start on the primary display so
    // its DPI is known when the first update positions the measured window.
    #[cfg(target_os = "windows")]
    let init_position = Pos2::ZERO;
    #[cfg(not(target_os = "windows"))]
    let init_position = {
        let monitor = platform::pick_monitor(
            &config.display_mode,
            &platform::list_monitors(),
            platform::get_cursor_pos(),
        );
        let x = monitor.x as f32 + (monitor.width as f32 - initial_size.x) * 0.5;
        let y = monitor.y as f32 + match config.shape {
            crate::config::HudShape::Notch => 0.0,
            crate::config::HudShape::FloatingIsland => config.top_offset_px,
        };
        Pos2::new(x, y)
    };

    let state = Arc::new(Mutex::new(SharedState::new(config)));
    if std::env::args().nth(1).as_deref() == Some("--commands") {
        state.lock().unwrap().command_requested = true;
    }
    services::start_all(state.clone());

    let (iw, ih, irgba) = crate::hud::icons::app_icon_rgba();
    let app_icon = std::sync::Arc::new(egui::IconData {
        rgba: irgba,
        width: iw,
        height: ih,
    });
    let viewport = ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_icon(app_icon)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_taskbar(false)
        .with_resizable(false)
        .with_inner_size(initial_size)
        .with_position(init_position);

    let options = eframe::NativeOptions {
        viewport,
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        multisampling: 0,
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            install_modern_fonts(&cc.egui_ctx);
            Ok(Box::new(SkarApp::new(state, &cc.egui_ctx)))
        }),
    )
}

pub(crate) fn install_modern_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "inter_regular".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter_medium".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter_semibold".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "lucide".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/lucide.ttf"
        ))),
    );

    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "inter_regular".to_owned());

    fonts.families.insert(
        egui::FontFamily::Name("medium".into()),
        vec!["inter_medium".to_owned(), "inter_regular".to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Name("semibold".into()),
        vec!["inter_semibold".to_owned(), "inter_medium".to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Name("lucide".into()),
        vec!["lucide".to_owned()],
    );
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains_mono".to_owned());

    ctx.set_fonts(fonts);
}
