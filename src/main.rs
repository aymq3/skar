#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod hud;
mod platform;
mod services;
mod state;
mod theme;

use crate::config::{AppConfig, HudShape};
use crate::hud::{SkarApp, WINDOW_TITLE};
use crate::state::SharedState;
use egui::{Pos2, Vec2, ViewportBuilder, WindowLevel};
use std::sync::{Arc, Mutex};

fn main() -> eframe::Result<()> {
    let config = AppConfig::load();
    let monitor = platform::get_primary_monitor();

    let init_w = 232.0f32;
    let init_h = 44.0f32;
    let init_x = monitor.x as f32 + (monitor.width as f32 - init_w) * 0.5;
    let init_y = monitor.y as f32
        + match config.shape {
            HudShape::Notch => 0.0,
            HudShape::FloatingIsland => config.top_offset_px,
        };

    let state = Arc::new(Mutex::new(SharedState::new(config)));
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
        .with_inner_size(Vec2::new(init_w, init_h))
        .with_position(Pos2::new(init_x, init_y));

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
            Ok(Box::new(SkarApp::new(state)))
        }),
    )
}

fn install_modern_fonts(ctx: &egui::Context) {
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
