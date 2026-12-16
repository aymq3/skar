#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod commands;
mod hud;
mod i18n;
mod platform;
mod services;
mod state;
mod theme;

use crate::config::AppConfig;
use crate::hud::{SkarApp, WINDOW_TITLE};
use crate::state::SharedState;
use egui::{ViewportBuilder, WindowLevel};
use std::sync::{Arc, Mutex};

rust_i18n::i18n!("locales", fallback = "en");

fn main() -> eframe::Result<()> {
    if services::agents::hooks::run_from_args() {
        return Ok(());
    }
    let config = AppConfig::load();
    i18n::init(&config.language);
    if std::env::args().nth(1).as_deref() == Some("dmenu") {
        return commands::menu::run(config);
    }
    services::log::init();
    // eframe creates the Windows HWND hidden. Start on the primary display there so its DPI
    // is known when the first update positions the window.
    let (initial_size, init_position) = hud::initial_window(&config);
    let init_position = if cfg!(windows) {
        egui::Pos2::ZERO
    } else {
        init_position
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

    // Outline emoji: egui can't draw the colour bitmaps most systems ship.
    fonts.font_data.insert(
        "noto_emoji".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/NotoEmoji.ttf"
        ))),
    );

    let text = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    text.insert(0, "inter_regular".to_owned());
    text.push("noto_emoji".to_owned());
    fonts.families.insert(
        egui::FontFamily::Name("emoji".into()),
        vec!["noto_emoji".to_owned(), "inter_regular".to_owned()],
    );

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

    // Include the menu's native names even when English is active.
    for (name, data) in [
        ("cjk", include_bytes!("../assets/fonts/SkarCJK.ttf").as_slice()),
        ("complex", include_bytes!("../assets/fonts/SkarComplex.ttf").as_slice()),
    ] {
        fonts.font_data.insert(name.to_owned(), Arc::new(egui::FontData::from_static(data)));
        for (family, names) in &mut fonts.families {
            if !matches!(family, egui::FontFamily::Name(n) if **n == *"lucide" || **n == *"emoji") {
                names.push(name.to_owned());
            }
        }
    }
    ctx.set_fonts(fonts);
}
