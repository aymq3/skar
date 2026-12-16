use crate::config::WidgetConfig;
use crate::hud::{icons::Icon, widgets};
use crate::platform::BatteryInfo;
use crate::state::{AppStateHandle, WeatherState};
use crate::theme::{rich_medium, rich_semibold, ThemePalette};
use egui::{vec2, Align, ColorImage, Context, Label, Layout, Pos2, Rect, Sense, TextureHandle, Ui};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

pub(super) fn weather(
    ui: &mut Ui,
    pal: &ThemePalette,
    forecast: &WeatherState,
    fahrenheit: bool,
    state_handle: &AppStateHandle,
) {
    let location = if forecast.city.is_empty() {
        "Weather"
    } else {
        &forecast.city
    };
    heading(ui, pal, location, |ui| {
        let tooltip = if forecast.loading {
            "Refreshing weather…"
        } else {
            forecast.last_error.as_deref().unwrap_or("Refresh weather")
        };
        let color = if forecast.last_error.is_some() && !forecast.loading {
            pal.warning
        } else {
            pal.text_secondary
        };
        if widgets::icon_btn(ui, Icon::Refresh, 18.0, pal.surface_hover, color, tooltip).clicked()
            && !forecast.loading
        {
            crate::services::weather::refresh_weather_now(state_handle.clone());
        }
    });

    if let Some(temp_c) = forecast.temp_c {
        ui.horizontal(|ui| {
            ui.label(rich_semibold(
                temperature(temp_c, fahrenheit),
                28.0,
                pal.text_primary,
            ));
            ui.add(
                Label::new(rich_medium(&forecast.condition, 11.0, pal.text_secondary)).truncate(),
            );
        });
        let detail = match (forecast.feels_like_c, forecast.humidity_pct) {
            (Some(feels), Some(humidity)) => {
                format!(
                    "Feels {} · {humidity}% humidity",
                    temperature(feels, fahrenheit)
                )
            }
            (Some(feels), None) => format!("Feels like {}", temperature(feels, fahrenheit)),
            (None, Some(humidity)) => format!("{humidity}% humidity"),
            (None, None) => String::new(),
        };
        if !detail.is_empty() {
            ui.add(Label::new(rich_medium(detail, 11.0, pal.text_secondary)).truncate());
        }
    } else {
        ui.add_space(8.0);
        let status = if forecast.loading || forecast.last_error.is_none() {
            "Fetching weather…"
        } else {
            "Weather unavailable"
        };
        ui.label(rich_medium(status, 14.0, pal.text_primary));
        if let Some(error) = &forecast.last_error {
            ui.label(rich_medium(error, 11.0, pal.text_secondary));
        }
    }
}

fn temperature(celsius: f32, fahrenheit: bool) -> String {
    if fahrenheit {
        format!("{:.0}°F", celsius * 1.8 + 32.0)
    } else {
        format!("{celsius:.0}°C")
    }
}

pub(super) fn batteries(ui: &mut Ui, pal: &ThemePalette, battery: BatteryInfo) {
    ui.label(rich_medium(crate::i18n::ui("System battery"), 12.0, pal.text_secondary));
    let Some(percent) = battery.percent.map(|percent| percent.min(100)) else {
        ui.add_space(8.0);
        ui.label(rich_medium(crate::i18n::ui("No battery detected"), 14.0, pal.text_primary));
        return;
    };

    let color = if battery.charging {
        pal.success
    } else if percent <= 20 {
        pal.warning
    } else {
        pal.text_primary
    };
    ui.horizontal(|ui| {
        ui.label(rich_semibold(format!("{percent}%"), 28.0, pal.text_primary));
        ui.add_space(6.0);
        let (rect, _) = ui.allocate_exact_size(vec2(45.0, 17.0), Sense::hover());
        let body = Rect::from_min_max(rect.min, rect.max - vec2(4.0, 0.0));
        ui.painter().rect_filled(body, 4, pal.toggle_off);
        ui.painter().rect_filled(
            Rect::from_center_size(rect.right_center() - vec2(1.0, 0.0), vec2(2.0, 6.0)),
            1,
            pal.text_secondary,
        );
        let inner = body.shrink(2.0);
        ui.painter().rect_filled(
            Rect::from_min_size(
                inner.min,
                vec2(inner.width() * f32::from(percent) / 100.0, inner.height()),
            ),
            3,
            color,
        );
    });
    let power = if battery.charging {
        "Plugged in"
    } else {
        "On battery"
    };
    ui.label(rich_medium(power, 11.0, pal.text_secondary));
}

type PhotoResult = Result<Option<(String, ColorImage)>, &'static str>;

#[derive(Default)]
pub(super) struct Photos {
    requested_path: String,
    preview: Option<TextureHandle>,
    pending: Option<Receiver<PhotoResult>>,
    error: Option<&'static str>,
}

impl Photos {
    fn start(&mut self, ctx: &Context, worker: impl FnOnce() -> PhotoResult + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.error = None;
        match thread::Builder::new()
            .name("widget-photo".into())
            .spawn(move || {
                let _ = tx.send(worker());
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(_) => self.error = Some("Photo task could not start"),
        }
    }

    pub(super) fn poll(&mut self, ctx: &Context, config: &mut WidgetConfig) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err("Photo task did not finish"),
            Err(TryRecvError::Empty) => return false,
        };
        self.pending = None;
        match result {
            Ok(Some((selected, preview))) => {
                self.requested_path.clone_from(&selected);
                let changed = config.photo_path != selected;
                config.photo_path = selected;
                self.preview =
                    Some(ctx.load_texture("widget-photo", preview, egui::TextureOptions::LINEAR));
                changed
            }
            Ok(None) => false,
            Err(message) => {
                self.error = Some(message);
                false
            }
        }
    }

    fn sync_path(&mut self, ctx: &Context, path: &str) {
        if self.pending.is_none() && self.requested_path != path {
            self.requested_path.clear();
            self.requested_path.push_str(path);
            self.preview = None;
            self.error = None;
            if !path.is_empty() {
                let path = path.to_owned();
                self.start(ctx, move || load_photo(path).map(Some));
            }
        }
    }
}

pub(super) fn photos(
    ui: &mut Ui,
    pal: &ThemePalette,
    config: &mut WidgetConfig,
    photos: &mut Photos,
) -> bool {
    let mut changed = photos.poll(ui.ctx(), config);
    photos.sync_path(ui.ctx(), &config.photo_path);
    heading(ui, pal, "Photos", |ui| {
        if config.photo_path.is_empty() {
            return;
        }
        ui.add_enabled_ui(photos.pending.is_none(), |ui| {
            if widgets::icon_btn(
                ui,
                Icon::Folder,
                18.0,
                pal.surface_hover,
                pal.text_secondary,
                "Choose photo",
            )
            .clicked()
            {
                photos.start(ui.ctx(), pick_photo);
            }
            if widgets::icon_btn(
                ui,
                Icon::Close,
                18.0,
                pal.surface_hover,
                pal.text_secondary,
                "Remove photo",
            )
            .clicked()
            {
                config.photo_path.clear();
                photos.sync_path(ui.ctx(), &config.photo_path);
                changed = true;
            }
        });
    });

    if let Some(preview) = &photos.preview {
        let height = if photos.error.is_some() { 42.0 } else { 58.0 };
        let size = vec2(ui.available_width(), height);
        let file_name = Path::new(&config.photo_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&config.photo_path);
        ui.add(
            egui::Image::new(preview)
                .fit_to_exact_size(size)
                .uv(cover_uv(preview.size_vec2(), size))
                .corner_radius(8),
        )
        .on_hover_text(file_name);
    } else if photos.pending.is_some() || config.photo_path.is_empty() {
        ui.add_space(8.0);
        if photos.pending.is_some() {
            ui.label(rich_medium(crate::i18n::ui("Waiting for photo…"), 12.0, pal.text_secondary));
        } else if widgets::pill_button(ui, "Choose photo", pal.accent_soft, pal.text_primary, pal)
            .clicked()
        {
            photos.start(ui.ctx(), pick_photo);
        }
    }

    if let Some(error) = photos.error {
        ui.label(rich_medium(error, 11.0, pal.warning));
    }
    changed
}

fn pick_photo() -> PhotoResult {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
        .pick_file()
    else {
        return Ok(None);
    };
    let path = path
        .into_os_string()
        .into_string()
        .map_err(|_| "Photo path is not valid Unicode")?;
    load_photo(path).map(Some)
}

fn load_photo(path: String) -> Result<(String, ColorImage), &'static str> {
    let reader = image::ImageReader::open(&path)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|_| "Could not open photo")?;
    let preview = reader
        .decode()
        .map_err(|_| "Could not read photo")?
        .thumbnail(640, 480)
        .into_rgba8();
    let size = [preview.width() as usize, preview.height() as usize];
    Ok((
        path,
        ColorImage::from_rgba_unmultiplied(size, preview.as_raw()),
    ))
}

fn cover_uv(image: egui::Vec2, target: egui::Vec2) -> Rect {
    let image_aspect = image.x / image.y;
    let target_aspect = target.x / target.y;
    let coverage = vec2(
        (target_aspect / image_aspect).min(1.0),
        (image_aspect / target_aspect).min(1.0),
    );
    Rect::from_center_size(Pos2::new(0.5, 0.5), coverage)
}

fn heading(ui: &mut Ui, pal: &ThemePalette, title: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(rich_medium(title, 12.0, pal.text_secondary)).truncate());
            });
        });
    });
}
