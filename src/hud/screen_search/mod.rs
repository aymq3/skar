mod actions;
mod desktop;

use crate::services::clipboard::copy_sensitive_text;
use arboard::Clipboard;
use egui::{
    Align2, Area, Color32, ColorImage, Context, Frame, Id, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, ViewportBuilder, ViewportCommand, ViewportId,
    WindowLevel,
};
use image::{imageops, DynamicImage, RgbaImage};
use std::sync::{mpsc, Arc};

const BACKGROUND: Color32 = Color32::from_rgb(24, 29, 34);
const OUTLINE: Color32 = Color32::from_rgb(68, 81, 92);
const ACCENT: Color32 = Color32::from_rgb(107, 230, 195);
const INK: Color32 = Color32::from_rgb(232, 241, 238);
const MUTED: Color32 = Color32::from_rgb(172, 190, 188);
const UNIT_RECT: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

#[derive(Default)]
pub struct SearchScreen {
    session: Option<Session>,
    clipboard: Option<Clipboard>,
}

struct Session {
    displays: Vec<desktop::Snapshot>,
    display: usize,
    preview: Option<TextureHandle>,
    origin: Option<Pos2>,
    area: Option<Rect>,
    selection: Option<Selection>,
    status: String,
    job: Option<(Job, mpsc::Receiver<WorkResult>)>,
    lens_fallback: bool,
    translation_copied: bool,
}

struct Selection {
    image: Arc<RgbaImage>,
    codes: Vec<actions::QrAction>,
    pending_codes: Option<mpsc::Receiver<Vec<actions::QrAction>>>,
    text: Option<String>,
}

#[derive(Clone, Copy)]
enum Job {
    ReadText { translate: bool },
    Save,
    Search,
}

type WorkResult = Result<Option<String>, String>;

impl SearchScreen {
    pub fn start(&mut self, ctx: &Context) -> Result<(), String> {
        if self.session.is_none() {
            self.session = Some(Session {
                displays: desktop::capture()?,
                display: 0,
                preview: None,
                origin: None,
                area: None,
                selection: None,
                status: String::new(),
                job: None,
                lens_fallback: false,
                translation_copied: false,
            });
        }
        ctx.request_repaint();
        Ok(())
    }

    pub fn show(&mut self, ctx: &Context) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let display = session.display;
        let bounds = session.displays[display].bounds;
        let ppp = ctx.pixels_per_point().max(0.5);
        let viewport = ViewportId::from_hash_of(("skar_screen_search", display));
        // The previous display's viewport can still exist while the new one opens.
        let title = format!("{} · Display {}", desktop::OVERLAY_TITLE, display + 1);
        let builder = ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([bounds.width as f32 / ppp, bounds.height as f32 / ppp])
            .with_position([bounds.x as f32 / ppp, bounds.y as f32 / ppp])
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_fullscreen(cfg!(target_os = "linux"));

        let mut close = false;
        ctx.show_viewport_immediate(viewport, builder, |screen, class| {
            if screen.input(|input| {
                input.viewport().close_requested() || input.key_pressed(egui::Key::Escape)
            }) {
                close = true;
                return;
            }
            if class == egui::ViewportClass::Embedded {
                close = true;
                return;
            }
            if session.preview.is_none() {
                desktop::place_overlay(&title, bounds);
                screen.send_viewport_cmd(ViewportCommand::Focus);
                session.load_preview(screen);
            }
            close = session.draw(screen, &mut self.clipboard);
        });
        if close {
            ctx.send_viewport_cmd_to(viewport, ViewportCommand::Close);
            self.session = None;
        } else if display != session.display {
            ctx.request_repaint();
        }
    }
}

impl Session {
    fn load_preview(&mut self, ctx: &Context) {
        let img = &self.displays[self.display].pixels;
        let max_side = ctx.input(|input| input.max_texture_side) as u32;
        self.preview = Some(
            if img.width().max(img.height()) > max_side && max_side > 0 {
                let image = DynamicImage::ImageRgba8(img.clone())
                    .resize(max_side, max_side, imageops::FilterType::Triangle)
                    .into_rgba8();
                screen_texture(ctx, &image)
            } else {
                screen_texture(ctx, img)
            },
        );
    }

    fn draw(&mut self, ctx: &Context, clipboard: &mut Option<Clipboard>) -> bool {
        if self.update_worker(ctx, clipboard) {
            return true;
        }
        if let Some(selection) = &mut self.selection {
            if let Some(codes) = poll(&mut selection.pending_codes) {
                selection.codes = codes.unwrap_or_default();
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let canvas = ui.max_rect();
                let input = ui.allocate_rect(canvas, Sense::click_and_drag());
                if let Some(preview) = &self.preview {
                    ui.painter()
                        .image(preview.id(), canvas, UNIT_RECT, Color32::WHITE);
                }

                if self.job.is_none() {
                    if input.drag_started() {
                        if let Some(origin) = ctx.input(|state| state.pointer.press_origin()) {
                            self.clear_selection();
                            self.origin = Some(unit_pos(origin, canvas));
                        }
                    }
                    if let Some(origin) = self.origin {
                        if let Some(pos) = input
                            .interact_pointer_pos()
                            .or_else(|| ctx.input(|state| state.pointer.latest_pos()))
                        {
                            self.area = Some(Rect::from_two_pos(origin, unit_pos(pos, canvas)));
                        }
                        if input.drag_stopped() {
                            self.origin = None;
                            if let Some(area) = self.area {
                                self.finish_selection(ctx, area);
                            }
                        }
                    }
                    if input.hovered() || self.origin.is_some() {
                        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                    }
                }
                paint_selection(ui, canvas, self.area);
            });

        let mut close = false;
        let previous_display = self.display;
        Area::new(Id::new("screen-search-header"))
            .anchor(Align2::LEFT_TOP, [20.0, 20.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Screen search").color(INK).strong());
                        if self.displays.len() > 1 {
                            ui.add_enabled_ui(self.job.is_none(), |ui| {
                                egui::ComboBox::from_id_salt("screen-search-display")
                                    .selected_text(format!("Display {}", self.display + 1))
                                    .show_ui(ui, |ui| {
                                        for (index, display) in self.displays.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.display,
                                                index,
                                                format!(
                                                    "Display {} · {} × {}",
                                                    index + 1,
                                                    display.bounds.width,
                                                    display.bounds.height,
                                                ),
                                            );
                                        }
                                    });
                            });
                        }
                        close = action_button(ui, "Close · Esc", false).clicked();
                    });
                });
            });

        if previous_display != self.display {
            self.preview = None;
            self.clear_selection();
        }

        Area::new(Id::new("screen-search-actions"))
            .anchor(Align2::LEFT_BOTTOM, [20.0, -20.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width((ctx.screen_rect().width() - 40.0).clamp(240.0, 580.0));
                card().show(ui, |ui| {
                    if let Some(selection) = &self.selection {
                        ui.label(
                            RichText::new(format!(
                                "{} × {} px",
                                selection.image.width(),
                                selection.image.height()
                            ))
                            .small()
                            .color(ACCENT),
                        );
                        close |= self.action_rows(ctx, ui, clipboard);
                    } else {
                        ui.label(RichText::new("Drag to select part of this display").color(INK));
                    }
                    if !self.status.is_empty() {
                        ui.label(RichText::new(self.status.as_str()).color(MUTED));
                    }
                });
            });
        close
    }

    fn clear_selection(&mut self) {
        self.origin = None;
        self.area = None;
        self.selection = None;
        self.status.clear();
        self.lens_fallback = false;
        self.translation_copied = false;
    }

    fn finish_selection(&mut self, ctx: &Context, area: Rect) {
        let pixels = &self.displays[self.display].pixels;
        let Some((x, y, width, height)) = crop_bounds(area, pixels.dimensions()) else {
            self.area = None;
            return;
        };
        let image = Arc::new(imageops::crop_imm(pixels, x, y, width, height).to_image());
        let qr_image = Arc::clone(&image);
        let pending_codes = run_worker(ctx, move || actions::detect_qr(&qr_image));
        self.selection = Some(Selection {
            image,
            codes: Vec::new(),
            pending_codes: Some(pending_codes),
            text: None,
        });
    }

    fn action_rows(
        &mut self,
        ctx: &Context,
        ui: &mut Ui,
        clipboard: &mut Option<Clipboard>,
    ) -> bool {
        let mut close = false;
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                let search_label = if self.lens_fallback {
                    "Copy & open Google Images"
                } else {
                    "Search with Google"
                };
                let search_hint = if self.lens_fallback {
                    "Paste the copied image into Search by image"
                } else {
                    "Send the selected image to Google Lens"
                };
                if action_button(ui, search_label, true)
                    .on_hover_text(search_hint)
                    .clicked()
                {
                    if self.lens_fallback {
                        close = self.copy_image(clipboard);
                        if close {
                            open_tab(ctx, actions::LENS_PAGE);
                        }
                    } else {
                        self.start_job(ctx, Job::Search);
                    }
                }

                if action_button(ui, "Copy text", false).clicked() {
                    close |= self.text_action(ctx, clipboard, false);
                }
                let translate_label = if self.translation_copied {
                    "Open Google Translate"
                } else {
                    "Translate"
                };
                if action_button(ui, translate_label, false)
                    .on_hover_text("Open recognized text in Google Translate")
                    .clicked()
                {
                    if self.translation_copied {
                        open_tab(ctx, "https://translate.google.com/");
                        close = true;
                    } else {
                        close |= self.text_action(ctx, clipboard, true);
                    }
                }
                if action_button(ui, "Copy image", false).clicked() {
                    self.copy_image(clipboard);
                }
                if action_button(ui, "Save PNG", false).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
                    self.start_job(ctx, Job::Save);
                }
            });
            if let Some(selection) = &self.selection {
                if !selection.codes.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for code in &selection.codes {
                            match code {
                                actions::QrAction::OpenLink(url) => {
                                    if action_button(ui, "Open QR link", false)
                                        .on_hover_text(url)
                                        .clicked()
                                    {
                                        open_tab(ctx, url);
                                        close = true;
                                    }
                                }
                                actions::QrAction::CopyWifiPassword { network, password } => {
                                    if action_button(ui, "Copy Wi-Fi password", false)
                                        .on_hover_text(network)
                                        .clicked()
                                    {
                                        self.status = report(
                                            clipboard_handle(clipboard)
                                                .and_then(|cb| copy_sensitive_text(cb, password)),
                                            "Wi-Fi password copied.",
                                        );
                                    }
                                }
                                actions::QrAction::CopyText(text) => {
                                    if action_button(ui, "Copy QR text", false).clicked() {
                                        self.status = report(
                                            clipboard_handle(clipboard).and_then(|cb| {
                                                cb.set_text(text.as_str())
                                                    .map_err(|error| error.to_string())
                                            }),
                                            "QR text copied.",
                                        );
                                    }
                                }
                            }
                        }
                    });
                }
            }
        });
        close
    }

    fn copy_image(&mut self, clipboard: &mut Option<Clipboard>) -> bool {
        let Some(selection) = &self.selection else {
            return false;
        };
        let result = clipboard_handle(clipboard)
            .and_then(|clipboard| actions::copy_image(clipboard, &selection.image));
        let copied = result.is_ok();
        self.status = report(result, "Image copied.");
        copied
    }

    fn text_action(
        &mut self,
        ctx: &Context,
        clipboard: &mut Option<Clipboard>,
        translate: bool,
    ) -> bool {
        let Some(text) = self
            .selection
            .as_ref()
            .and_then(|selection| selection.text.as_deref())
        else {
            self.start_job(ctx, Job::ReadText { translate });
            return false;
        };
        if translate {
            let url = actions::translate_url(text);
            if url.len() <= 1800 {
                open_tab(ctx, url);
                return true;
            }
        }
        let result = clipboard_handle(clipboard)
            .and_then(|clipboard| clipboard.set_text(text).map_err(|error| error.to_string()));
        if translate && result.is_ok() {
            self.translation_copied = true;
            self.status = "Text copied. Open Google Translate and paste the selection.".into();
        } else {
            self.status = report(result, "Text copied.");
        }
        false
    }

    fn start_job(&mut self, ctx: &Context, job: Job) {
        let Some(selection) = &self.selection else {
            return;
        };
        self.status = match job {
            Job::ReadText { .. } => "Reading text…",
            Job::Save => "Choose where to save the PNG…",
            Job::Search => "Searching Google Lens…",
        }
        .into();
        let image = Arc::clone(&selection.image);
        let receiver = run_worker(ctx, move || match job {
            Job::ReadText { .. } => actions::read_text(&image).map(Some),
            Job::Save => actions::save_image(&image),
            Job::Search => actions::search_image(&image).map(Some),
        });
        self.job = Some((job, receiver));
    }

    fn update_worker(&mut self, ctx: &Context, clipboard: &mut Option<Clipboard>) -> bool {
        let Some((job, receiver)) = &self.job else {
            return false;
        };
        let job = *job;
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("The operation ended unexpectedly.".into())
            }
        };
        self.job = None;
        self.status.clear();
        match (job, result) {
            (Job::ReadText { translate }, Ok(Some(text))) => {
                if let Some(selection) = &mut self.selection {
                    selection.text = Some(text);
                    return self.text_action(ctx, clipboard, translate);
                }
            }
            (Job::Save, result) => {
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
                self.status = result.unwrap_or_else(Some).unwrap_or_default();
            }
            (Job::Search, Ok(Some(url))) => {
                open_tab(ctx, url);
                return true;
            }
            (Job::Search, _) => {
                self.lens_fallback = true;
                self.status = "Direct upload unavailable. Open Google Images, then paste into Search by image.".into();
            }
            (_, Err(error)) => self.status = error,
            _ => {}
        }
        false
    }
}

fn poll<T>(receiver: &mut Option<mpsc::Receiver<T>>) -> Option<Option<T>> {
    let result = match receiver.as_ref()?.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(mpsc::TryRecvError::Disconnected) => None,
    };
    *receiver = None;
    Some(result)
}

fn run_worker<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> mpsc::Receiver<T> {
    let (sender, receiver) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = sender.send(work());
        ctx.request_repaint_of(ViewportId::ROOT);
    });
    receiver
}

fn screen_texture(ctx: &Context, image: &RgbaImage) -> TextureHandle {
    ctx.load_texture(
        "frozen-desktop",
        ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        ),
        TextureOptions::LINEAR,
    )
}

fn unit_pos(position: Pos2, canvas: Rect) -> Pos2 {
    Pos2::new(
        ((position.x - canvas.min.x) / canvas.width()).clamp(0.0, 1.0),
        ((position.y - canvas.min.y) / canvas.height()).clamp(0.0, 1.0),
    )
}

fn crop_bounds(area: Rect, (width, height): (u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let x = (area.min.x * width as f32).floor() as u32;
    let y = (area.min.y * height as f32).floor() as u32;
    let right = ((area.max.x * width as f32).ceil() as u32).min(width);
    let bottom = ((area.max.y * height as f32).ceil() as u32).min(height);
    let crop_width = right.saturating_sub(x);
    let crop_height = bottom.saturating_sub(y);
    (crop_width >= 3 && crop_height >= 3).then_some((x, y, crop_width, crop_height))
}

fn paint_selection(ui: &Ui, canvas: Rect, area: Option<Rect>) {
    let dim = Color32::from_black_alpha(112);
    let painter = ui.painter();
    let Some(area) = area else {
        painter.rect_filled(canvas, 0, dim);
        return;
    };
    let point = |p: Pos2| {
        egui::pos2(
            canvas.left() + p.x * canvas.width(),
            canvas.top() + p.y * canvas.height(),
        )
    };
    let area = Rect::from_min_max(point(area.min), point(area.max));
    for (min, max) in [
        (canvas.min, egui::pos2(canvas.right(), area.top())),
        (egui::pos2(canvas.left(), area.bottom()), canvas.max),
        (
            egui::pos2(canvas.left(), area.top()),
            egui::pos2(area.left(), area.bottom()),
        ),
        (
            egui::pos2(area.right(), area.top()),
            egui::pos2(canvas.right(), area.bottom()),
        ),
    ] {
        painter.rect_filled(Rect::from_min_max(min, max), 0, dim);
    }
    painter.rect_stroke(area, 1, Stroke::new(2.0_f32, ACCENT), StrokeKind::Inside);
    for point in [
        area.left_top(),
        area.right_top(),
        area.left_bottom(),
        area.right_bottom(),
    ] {
        painter.rect_filled(
            Rect::from_center_size(point, egui::vec2(6.0, 6.0)),
            1,
            ACCENT,
        );
    }
}

fn card() -> Frame {
    Frame::NONE
        .fill(BACKGROUND)
        .stroke(Stroke::new(1.0_f32, OUTLINE))
        .inner_margin(10)
        .corner_radius(10)
}

fn action_button(ui: &mut Ui, label: &str, primary: bool) -> egui::Response {
    let fill = if primary { ACCENT } else { BACKGROUND };
    let stroke = if primary { ACCENT } else { OUTLINE };
    let text = if primary { BACKGROUND } else { INK };
    ui.add(
        egui::Button::new(RichText::new(label).color(text))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .corner_radius(5)
            .min_size(egui::vec2(0.0, 28.0)),
    )
}

fn open_tab(ctx: &Context, url: impl Into<String>) {
    ctx.open_url(egui::OpenUrl::new_tab(url.into()));
}

fn clipboard_handle(clipboard: &mut Option<Clipboard>) -> Result<&mut Clipboard, String> {
    if clipboard.is_none() {
        *clipboard = Some(Clipboard::new().map_err(|error| error.to_string())?);
    }
    Ok(clipboard.as_mut().unwrap())
}

fn report(result: Result<(), String>, success: &str) -> String {
    match result {
        Ok(()) => success.into(),
        Err(error) => format!("Couldn't copy to the clipboard. {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_uses_original_pixels_and_rounds_outward() {
        let area = Rect::from_min_max(Pos2::new(0.214, 0.102), Pos2::new(0.75, 1.0));
        assert_eq!(crop_bounds(area, (640, 480)), Some((136, 48, 344, 432)));
    }

    #[test]
    fn crop_ignores_zero_area_or_sub_pixel_drags() {
        let area = Rect::from_min_max(Pos2::ZERO, Pos2::new(0.002, 0.004));
        assert_eq!(crop_bounds(area, (640, 480)), None);
    }
}
