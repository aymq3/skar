//! A standalone stdin picker. It does not start Skar's background services.
use super::{score, Preferences};
use crate::{
    config::AppConfig,
    theme::{rich_medium, ThemePalette},
};
use egui::*;
use std::io::{self, BufRead, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub fn run(config: AppConfig) -> eframe::Result<()> {
    let mut args = std::env::args().skip(2);
    let mut prompt = "Select an item…".to_owned();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--placeholder" | "-p" => match args.next() {
                Some(v) => prompt = v,
                None => {
                    eprintln!("Missing value for {arg}");
                    std::process::exit(2);
                }
            },
            "--help" | "-h" => {
                println!("skar dmenu [-p prompt]  (reads lines from stdin, writes one selection)");
                return Ok(());
            }
            _ => {
                eprintln!("Unknown option {arg}");
                std::process::exit(2);
            }
        }
    }
    let items: Vec<_> = io::stdin()
        .lock()
        .lines()
        .map_while(Result::ok)
        .filter(|s| !s.is_empty())
        .collect();
    if items.is_empty() {
        std::process::exit(1);
    }
    let theme =
        ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme)
            .standalone();
    let prefs = config.commands;
    let height = 86. + prefs.rows.clamp(4, 10) as f32 * if prefs.dense { 30. } else { 40. };
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Skar Picker")
            .with_inner_size([560., height])
            .with_transparent(true)
            .with_always_on_top()
            .with_decorations(false),
        centered: true,
        ..Default::default()
    };
    let picked = Arc::new(AtomicBool::new(false));
    let picked_flag = picked.clone();
    eframe::run_native(
        "Skar Picker",
        opts,
        Box::new(move |cc| {
            crate::install_modern_fonts(&cc.egui_ctx);
            theme.apply_to_egui(&cc.egui_ctx);
            Ok(Box::new(Picker {
                theme,
                prefs,
                items,
                prompt,
                query: String::new(),
                selected: 0,
                done: false,
                picked: picked_flag,
            }))
        }),
    )?;
    if !picked.load(Ordering::Relaxed) {
        std::process::exit(1);
    }
    Ok(())
}
struct Picker {
    theme: ThemePalette,
    prefs: Preferences,
    items: Vec<String>,
    prompt: String,
    query: String,
    selected: usize,
    done: bool,
    picked: Arc<AtomicBool>,
}
impl eframe::App for Picker {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.done {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.done = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let t = self.theme;
        CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(t.bg)
                    .corner_radius(18)
                    .inner_margin(15)
                    .stroke(Stroke::new(1.0_f32, t.border)),
            )
            .show(ctx, |ui| {
                let search = ui.add_sized(
                    [ui.available_width(), 32.],
                    TextEdit::singleline(&mut self.query).hint_text(&self.prompt),
                );
                search.request_focus();
                ui.add_space(6.);
                let query = self.query.trim().to_lowercase();
                let mut rows: Vec<_> = self
                    .items
                    .iter()
                    .filter_map(|s| score(s, &query, self.prefs.fuzzy).map(|rank| (rank, s)))
                    .collect();
                rows.sort_by_key(|r| r.0);
                if search.changed() {
                    self.selected = 0;
                }
                if rows.is_empty() {
                    ui.label("No results");
                    return;
                }
                if self.selected >= rows.len() {
                    self.selected = rows.len() - 1;
                }
                let down = ctx.input(|i| i.key_pressed(Key::ArrowDown));
                let up = ctx.input(|i| i.key_pressed(Key::ArrowUp));
                if down {
                    self.selected = (self.selected + 1) % rows.len();
                }
                if up {
                    self.selected = (self.selected + rows.len() - 1) % rows.len();
                }
                let mut pick = ctx
                    .input(|i| i.key_pressed(Key::Enter))
                    .then_some(self.selected);
                let height = if self.prefs.dense { 30. } else { 40. };
                let mut scroll = ScrollArea::vertical();
                if up || down || search.changed() {
                    scroll = scroll.vertical_scroll_offset(
                        self.selected
                            .saturating_sub(self.prefs.rows.clamp(4, 10) as usize - 1)
                            as f32
                            * height,
                    );
                }
                scroll.show_rows(
                    ui,
                    height - ui.spacing().item_spacing.y,
                    rows.len(),
                    |ui, range| {
                        for i in range {
                            let b = Button::new(rich_medium(rows[i].1, 13., t.text_primary))
                                .truncate()
                                .fill(if self.selected == i {
                                    t.accent_soft
                                } else {
                                    t.surface
                                })
                                .corner_radius(9);
                            if ui
                                .add_sized(
                                    [ui.available_width(), height - ui.spacing().item_spacing.y],
                                    b,
                                )
                                .clicked()
                            {
                                pick = Some(i);
                            }
                        }
                    },
                );
                if let Some(i) = pick {
                    let _ = writeln!(io::stdout().lock(), "{}", rows[i].1);
                    self.picked.store(true, Ordering::Relaxed);
                    self.done = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            });
    }
}
