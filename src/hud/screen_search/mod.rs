pub(super) mod actions;
mod annotate;
mod desktop;
mod toolbar;

use crate::services::clipboard::copy_sensitive_text;
use arboard::Clipboard;
use egui::{
    Color32, ColorImage, Context, CursorIcon, Frame, Key, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel,
};
use image::{imageops, DynamicImage, RgbaImage};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};

const UNIT_RECT: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

#[allow(dead_code)]
#[derive(Default, Clone, Debug)]
pub struct CaptureOptions {
    pub save_without_asking: bool,
    pub folder: Option<PathBuf>,
    /// Light toolbars (Settings → Appearance light mode); dark otherwise.
    pub light: bool,
}

#[derive(Default)]
pub struct SearchScreen {
    session: Option<Session>,
    clipboard: Option<Clipboard>,
    options: CaptureOptions,
    last_message: Option<String>,
}

struct Session {
    displays: Vec<desktop::Snapshot>,
    display: usize,
    preview: Option<TextureHandle>,
    drag: Option<DragMode>,
    area: Option<Rect>,
    selection: Option<Selection>,
    annotations: annotate::AnnotationState,
    options: CaptureOptions,
    status: String,
    toast_until: Option<f64>,
    last_message: Option<String>,
    job: Option<(Job, mpsc::Receiver<WorkResult>)>,
    lens_fallback: bool,
    translation_copied: bool,
}

enum DragMode {
    New(Pos2),
    Move { start_pos: Pos2, start_area: Rect },
    Resize { handle: Handle, start_area: Rect },
    Annotate,
}

#[derive(Clone, Copy)]
enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

struct Selection {
    image: Arc<RgbaImage>,
    codes: Vec<actions::QrAction>,
    pending_codes: Option<mpsc::Receiver<Vec<actions::QrAction>>>,
    text: Option<String>,
}

#[derive(Clone, Copy)]
enum Job {
    ReadText { translate: bool, close: bool },
    Save,
    Search,
}

type WorkResult = Result<Option<String>, String>;

impl SearchScreen {
    #[allow(dead_code)]
    pub fn set_options(&mut self, options: CaptureOptions) {
        toolbar::set_light(options.light);
        self.options = options;
    }

    #[allow(dead_code)]
    pub fn take_last_message(&mut self) -> Option<String> {
        self.last_message.take()
    }

    pub fn start(&mut self, ctx: &Context) -> Result<(), String> {
        self.last_message = None;
        if self.session.is_none() {
            self.session = Some(Session {
                displays: desktop::capture().map_err(|error| {
                    crate::services::log::error(format!("capture: {error}"));
                    error
                })?,
                display: 0,
                preview: None,
                drag: None,
                area: None,
                selection: None,
                annotations: annotate::AnnotationState::default(),
                options: self.options.clone(),
                status: String::new(),
                toast_until: None,
                last_message: None,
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
        let typing = session.annotations.is_typing();
        ctx.show_viewport_immediate(viewport, builder, |screen, class| {
            if screen.input(|input| {
                input.viewport().close_requested()
                    || (!typing && input.key_pressed(Key::Escape))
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
            if let Some(msg) = session.last_message.take() {
                self.last_message = Some(msg);
            }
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

        let mut close = false;
        let now = ctx.input(|i| i.time);
        if let Some(until) = self.toast_until {
            if now >= until && self.job.is_none() {
                self.status.clear();
                self.toast_until = None;
            }
        }

        if self.annotations.is_typing() {
            self.annotations.handle_text_input(ctx);
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        } else if self.job.is_none() {
            close |= self.handle_keyboard(ctx, clipboard);
        }

        let dims = self.displays[self.display].pixels.dimensions();

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let canvas = ui.max_rect();
                let input = ui.allocate_rect(canvas, Sense::click_and_drag());
                if let Some(preview) = &self.preview {
                    ui.painter()
                        .image(preview.id(), canvas, UNIT_RECT, Color32::WHITE);
                }

                let mut drag_pos = None;
                if self.job.is_none() {
                    if self.annotations.tool != annotate::Tool::None {
                        let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                        if scroll_y != 0.0 {
                            let prev = self.annotations.thickness;
                            self.annotations.adjust_thickness(scroll_y);
                            if (self.annotations.thickness - prev).abs() > f32::EPSILON {
                                self.status =
                                    format!("Thickness {}", self.annotations.thickness.round() as u32);
                                self.toast_until = Some(now + 1.5);
                                ctx.request_repaint_after(std::time::Duration::from_millis(1600));
                            }
                        }
                    }

                    if self.annotations.tool == annotate::Tool::Text && input.clicked() {
                        if let (Some(pos), Some(area)) = (input.interact_pointer_pos(), self.area) {
                            if canvas_rect(area, canvas).contains(pos) {
                                self.annotations
                                    .begin_at(canvas_to_display_px(pos, canvas, dims));
                            }
                        }
                    }

                    if input.drag_started() {
                        if let Some(origin) = ctx.input(|state| state.pointer.press_origin()) {
                            self.annotations.commit_text();
                            if let Some(area) = self.area {
                                if let Some(handle) = hit_handle(origin, canvas, area) {
                                    self.drag = Some(DragMode::Resize {
                                        handle,
                                        start_area: area,
                                    });
                                } else if canvas_rect(area, canvas).contains(origin) {
                                    if self.annotations.tool == annotate::Tool::None {
                                        self.drag = Some(DragMode::Move {
                                            start_pos: unit_pos(origin, canvas),
                                            start_area: area,
                                        });
                                    } else if self.annotations.tool != annotate::Tool::Text {
                                        self.drag = Some(DragMode::Annotate);
                                        let px = clamp_px_to_area(
                                            canvas_to_display_px(origin, canvas, dims),
                                            area,
                                            dims,
                                        );
                                        self.annotations.begin_at(px);
                                    }
                                } else {
                                    self.clear_selection();
                                    self.drag = Some(DragMode::New(unit_pos(origin, canvas)));
                                }
                            } else {
                                self.clear_selection();
                                self.drag = Some(DragMode::New(unit_pos(origin, canvas)));
                            }
                        }
                    }

                    if let Some(drag) = &self.drag {
                        if let Some(pos) = input
                            .interact_pointer_pos()
                            .or_else(|| ctx.input(|state| state.pointer.latest_pos()))
                        {
                            drag_pos = Some(pos);
                            match *drag {
                                DragMode::New(origin) => {
                                    self.area =
                                        Some(Rect::from_two_pos(origin, unit_pos(pos, canvas)));
                                    ctx.set_cursor_icon(CursorIcon::Crosshair);
                                }
                                DragMode::Move {
                                    start_pos,
                                    start_area,
                                } => {
                                    let raw = unit_pos(pos, canvas) - start_pos;
                                    let dx =
                                        raw.x.clamp(-start_area.min.x, 1.0 - start_area.max.x);
                                    let dy =
                                        raw.y.clamp(-start_area.min.y, 1.0 - start_area.max.y);
                                    self.area = Some(start_area.translate(egui::vec2(dx, dy)));
                                    ctx.set_cursor_icon(CursorIcon::Grabbing);
                                }
                                DragMode::Resize { handle, start_area } => {
                                    let u = unit_pos(pos, canvas);
                                    let min_w = 3.0 / dims.0.max(1) as f32;
                                    let min_h = 3.0 / dims.1.max(1) as f32;
                                    self.area =
                                        Some(resize_area(start_area, handle, u, min_w, min_h));
                                    ctx.set_cursor_icon(handle.cursor());
                                }
                                DragMode::Annotate => {
                                    if let Some(area) = self.area {
                                        let px = clamp_px_to_area(
                                            canvas_to_display_px(pos, canvas, dims),
                                            area,
                                            dims,
                                        );
                                        self.annotations.update_drag(px);
                                    }
                                    ctx.set_cursor_icon(CursorIcon::Crosshair);
                                }
                            }
                        }
                        if input.drag_stopped() {
                            if let Some(finished) = self.drag.take() {
                                match finished {
                                    DragMode::New(_)
                                    | DragMode::Move { .. }
                                    | DragMode::Resize { .. } => {
                                        if let Some(area) = self.area {
                                            self.finish_selection(ctx, area);
                                        }
                                    }
                                    DragMode::Annotate => {
                                        self.annotations.end_drag();
                                    }
                                }
                            }
                        }
                    } else if input.hovered() {
                        if let Some(hover) = input.hover_pos() {
                            if let Some(area) = self.area {
                                if let Some(handle) = hit_handle(hover, canvas, area) {
                                    ctx.set_cursor_icon(handle.cursor());
                                } else if canvas_rect(area, canvas).contains(hover) {
                                    let icon = match self.annotations.tool {
                                        annotate::Tool::None => CursorIcon::Grab,
                                        annotate::Tool::Text => CursorIcon::Text,
                                        _ => CursorIcon::Crosshair,
                                    };
                                    ctx.set_cursor_icon(icon);
                                } else {
                                    ctx.set_cursor_icon(CursorIcon::Crosshair);
                                }
                            } else {
                                ctx.set_cursor_icon(CursorIcon::Crosshair);
                            }
                        }
                    }

                    paint_selection(ui, canvas, self.area);
                    self.annotations.paint_live(ui.painter(), canvas, dims, now);

                    if matches!(self.drag, Some(DragMode::New(_))) {
                        if let (Some(area), Some(pos)) = (self.area, drag_pos) {
                            if let Some((_, _, w, h)) = crop_bounds(area, dims) {
                                toolbar::paint_size_label(
                                    ui.painter(),
                                    canvas,
                                    None,
                                    Some(pos),
                                    w,
                                    h,
                                );
                            }
                        }
                    } else if let Some(area) = self.area {
                        if let Some((_, _, w, h)) = crop_bounds(area, dims) {
                            toolbar::paint_size_label(
                                ui.painter(),
                                canvas,
                                Some(canvas_rect(area, canvas)),
                                None,
                                w,
                                h,
                            );
                        }
                    }
                } else {
                    paint_selection(ui, canvas, self.area);
                    self.annotations.paint_live(ui.painter(), canvas, dims, now);
                    if let Some(area) = self.area {
                        if let Some((_, _, w, h)) = crop_bounds(area, dims) {
                            toolbar::paint_size_label(
                                ui.painter(),
                                canvas,
                                Some(canvas_rect(area, canvas)),
                                None,
                                w,
                                h,
                            );
                        }
                    }
                }
            });

        let previous_display = self.display;
        if self.selection.is_none() {
            toolbar::draw_display_picker(
                ctx,
                &self.displays,
                &mut self.display,
                self.job.is_none(),
            );
        }

        if previous_display != self.display {
            self.preview = None;
            self.clear_selection();
        }

        let screen = ctx.screen_rect();
        if let (Some(selection), Some(area)) = (&self.selection, self.area) {
            let sel_rect = canvas_rect(area, screen);
            let action = toolbar::draw_selection_toolbars(
                ctx,
                sel_rect,
                screen,
                &mut self.annotations,
                &selection.codes,
                self.lens_fallback,
                self.translation_copied,
                &self.status,
                self.job.is_some(),
            );
            if let Some(action) = action {
                close |= self.handle_toolbar_action(ctx, clipboard, action);
            }
        } else {
            toolbar::draw_standalone_toast(ctx, &self.status, self.job.is_some());
        }
        close
    }

    fn handle_keyboard(&mut self, ctx: &Context, clipboard: &mut Option<Clipboard>) -> bool {
        let (
            has_copy_event,
            ctrl,
            shift,
            key_c,
            key_s,
            key_z,
            key_enter,
            left,
            right,
            up,
            down,
        ) = ctx.input(|input| {
            let has_copy = input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Copy));
            let ctrl = input.modifiers.ctrl || input.modifiers.command;
            let shift = input.modifiers.shift;
            (
                has_copy,
                ctrl,
                shift,
                input.key_pressed(Key::C),
                input.key_pressed(Key::S),
                input.key_pressed(Key::Z),
                input.key_pressed(Key::Enter),
                input.key_pressed(Key::ArrowLeft),
                input.key_pressed(Key::ArrowRight),
                input.key_pressed(Key::ArrowUp),
                input.key_pressed(Key::ArrowDown),
            )
        });

        if ctrl && key_z {
            self.annotations.undo();
            return false;
        }

        if ctrl && shift && key_c && self.selection.is_some() {
            return self.text_action(ctx, clipboard, false, true);
        }

        if (has_copy_event || (ctrl && !shift && key_c) || key_enter) && self.selection.is_some() {
            return self.copy_image(clipboard);
        }

        if ctrl && key_s && self.selection.is_some() {
            self.start_save(ctx);
            return false;
        }

        let dx = if right { 1 } else if left { -1 } else { 0 };
        let dy = if down { 1 } else if up { -1 } else { 0 };
        if (dx != 0 || dy != 0) && self.area.is_some() {
            let dims = self.displays[self.display].pixels.dimensions();
            let step_x = dx as f32 / dims.0.max(1) as f32;
            let step_y = dy as f32 / dims.1.max(1) as f32;
            let min_w = 3.0 / dims.0.max(1) as f32;
            let min_h = 3.0 / dims.1.max(1) as f32;
            if let Some(area) = self.area {
                let updated = if shift {
                    let max_x = (area.max.x + step_x).clamp((area.min.x + min_w).min(1.0), 1.0);
                    let max_y = (area.max.y + step_y).clamp((area.min.y + min_h).min(1.0), 1.0);
                    Rect::from_min_max(area.min, Pos2::new(max_x, max_y))
                } else {
                    let clamped_x = step_x.clamp(-area.min.x, 1.0 - area.max.x);
                    let clamped_y = step_y.clamp(-area.min.y, 1.0 - area.max.y);
                    area.translate(egui::vec2(clamped_x, clamped_y))
                };
                self.area = Some(updated);
                self.finish_selection(ctx, updated);
            }
        }

        false
    }

    fn clear_selection(&mut self) {
        self.drag = None;
        self.area = None;
        self.selection = None;
        self.annotations.clear_shapes();
        self.status.clear();
        self.toast_until = None;
        self.lens_fallback = false;
        self.translation_copied = false;
    }

    fn finish_selection(&mut self, ctx: &Context, area: Rect) {
        let pixels = &self.displays[self.display].pixels;
        let Some((x, y, width, height)) = crop_bounds(area, pixels.dimensions()) else {
            self.area = None;
            self.selection = None;
            return;
        };
        let image = Arc::new(imageops::crop_imm(pixels, x, y, width, height).to_image());
        let qr_image = Arc::clone(&image);
        let pending_codes = run_worker(ctx, move || actions::detect_qr(&qr_image));
        self.lens_fallback = false;
        self.translation_copied = false;
        self.selection = Some(Selection {
            image,
            codes: Vec::new(),
            pending_codes: Some(pending_codes),
            text: None,
        });
    }

    fn annotated_image(&mut self) -> Option<RgbaImage> {
        self.annotations.commit_text();
        let selection = self.selection.as_ref()?;
        if self.annotations.shapes.is_empty() {
            return Some((*selection.image).clone());
        }
        let area = self.area?;
        let pixels = &self.displays[self.display].pixels;
        let crop = crop_bounds(area, pixels.dimensions())?;
        Some(annotate::render(pixels, crop, &self.annotations.shapes))
    }

    fn handle_toolbar_action(
        &mut self,
        ctx: &Context,
        clipboard: &mut Option<Clipboard>,
        action: toolbar::ToolbarAction,
    ) -> bool {
        match action {
            toolbar::ToolbarAction::Search => {
                if self.lens_fallback {
                    let close = self.copy_image(clipboard);
                    if close {
                        open_tab(ctx, actions::LENS_PAGE);
                    }
                    close
                } else {
                    self.start_job(ctx, Job::Search);
                    false
                }
            }
            toolbar::ToolbarAction::CopyText => self.text_action(ctx, clipboard, false, false),
            toolbar::ToolbarAction::Translate => {
                if self.translation_copied {
                    open_tab(ctx, "https://translate.google.com/");
                    true
                } else {
                    self.text_action(ctx, clipboard, true, false)
                }
            }
            toolbar::ToolbarAction::OpenQrLink(url) => {
                open_tab(ctx, url);
                true
            }
            toolbar::ToolbarAction::CopyQrWifi(password) => {
                self.toast_until = None;
                self.status = report(
                    clipboard_handle(clipboard).and_then(|cb| copy_sensitive_text(cb, &password)),
                    "Wi-Fi password copied.",
                );
                false
            }
            toolbar::ToolbarAction::CopyQrText(text) => {
                self.toast_until = None;
                self.status = report(
                    clipboard_handle(clipboard).and_then(|cb| {
                        cb.set_text(text.as_str())
                            .map_err(|error| error.to_string())
                    }),
                    "QR text copied.",
                );
                false
            }
            toolbar::ToolbarAction::CopyImage => self.copy_image(clipboard),
            toolbar::ToolbarAction::Save => {
                self.start_save(ctx);
                false
            }
            toolbar::ToolbarAction::Close => true,
        }
    }

    fn copy_image(&mut self, clipboard: &mut Option<Clipboard>) -> bool {
        let Some(image) = self.annotated_image() else {
            return false;
        };
        let result = clipboard_handle(clipboard)
            .and_then(|clipboard| actions::copy_image(clipboard, &image));
        let copied = result.is_ok();
        self.toast_until = None;
        self.status = report(result, "Image copied.");
        if copied {
            self.last_message = Some("Image copied.".into());
        }
        copied
    }

    fn start_save(&mut self, ctx: &Context) {
        if !self.options.save_without_asking {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        }
        self.start_job(ctx, Job::Save);
    }

    fn text_action(
        &mut self,
        ctx: &Context,
        clipboard: &mut Option<Clipboard>,
        translate: bool,
        close_on_copy: bool,
    ) -> bool {
        let Some(text) = self
            .selection
            .as_ref()
            .and_then(|selection| selection.text.as_deref())
        else {
            self.start_job(
                ctx,
                Job::ReadText {
                    translate,
                    close: close_on_copy,
                },
            );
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
        let copied = result.is_ok();
        if translate && copied {
            self.translation_copied = true;
            self.toast_until = None;
            self.status = "Text copied. Open Google Translate and paste the selection.".into();
            return false;
        }
        self.toast_until = None;
        self.status = report(result, "Text copied.");
        if copied && close_on_copy {
            self.last_message = Some("Text copied.".into());
            return true;
        }
        false
    }

    fn start_job(&mut self, ctx: &Context, job: Job) {
        let Some(selection) = &self.selection else {
            return;
        };
        let plain_image = Arc::clone(&selection.image);
        let export_image = match job {
            Job::ReadText { .. } => None,
            Job::Save | Job::Search => self.annotated_image().map(Arc::new),
        };
        self.toast_until = None;
        self.status = match job {
            Job::ReadText { .. } => "Reading text…",
            Job::Save if self.options.save_without_asking => "Saving PNG…",
            Job::Save => "Choose where to save the PNG…",
            Job::Search => "Searching Google Lens…",
        }
        .into();
        let save_dir = self
            .options
            .folder
            .clone()
            .unwrap_or_else(|| screenshot_folder(""));
        let save_file_name = default_file_name();
        let save_without_asking = self.options.save_without_asking;
        let receiver = run_worker(ctx, move || match job {
            Job::ReadText { .. } => actions::read_text(&plain_image).map(Some),
            Job::Save => actions::save_image(
                export_image.as_deref().unwrap_or(&plain_image),
                &save_dir,
                &save_file_name,
                save_without_asking,
            ),
            Job::Search => {
                actions::search_image(export_image.as_deref().unwrap_or(&plain_image)).map(Some)
            }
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
        self.toast_until = None;
        self.status.clear();
        match (job, result) {
            (Job::ReadText { translate, close }, Ok(Some(text))) => {
                if let Some(selection) = &mut self.selection {
                    selection.text = Some(text);
                    return self.text_action(ctx, clipboard, translate, close);
                }
            }
            (Job::Save, result) => {
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
                match result {
                    Ok(Some(message)) => {
                        self.status = message.clone();
                        self.last_message = Some(message);
                        return true;
                    }
                    Ok(None) => {}
                    Err(error) => self.status = error,
                }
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

impl Handle {
    fn cursor(self) -> CursorIcon {
        match self {
            Handle::TopLeft | Handle::BottomRight => CursorIcon::ResizeNwSe,
            Handle::TopRight | Handle::BottomLeft => CursorIcon::ResizeNeSw,
            Handle::Top | Handle::Bottom => CursorIcon::ResizeVertical,
            Handle::Left | Handle::Right => CursorIcon::ResizeHorizontal,
        }
    }
}

/// Where screenshots are saved. `chosen` is the setting, empty when unset.
pub fn screenshot_folder(chosen: &str) -> PathBuf {
    match chosen.trim() {
        "" => default_screenshots_dir(),
        folder => PathBuf::from(folder),
    }
}

fn default_screenshots_dir() -> PathBuf {
    dirs::picture_dir()
        .map(|pictures| pictures.join("Screenshots"))
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn default_file_name() -> String {
    format!(
        "Skar_{}.png",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
    )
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

fn canvas_rect(area: Rect, canvas: Rect) -> Rect {
    let point = |p: Pos2| {
        egui::pos2(
            canvas.left() + p.x * canvas.width(),
            canvas.top() + p.y * canvas.height(),
        )
    };
    Rect::from_min_max(point(area.min), point(area.max))
}

fn canvas_to_display_px(pos: Pos2, canvas: Rect, dims: (u32, u32)) -> [f32; 2] {
    let u = unit_pos(pos, canvas);
    [u.x * dims.0 as f32, u.y * dims.1 as f32]
}

fn clamp_px_to_area(px: [f32; 2], area: Rect, dims: (u32, u32)) -> [f32; 2] {
    let w = dims.0 as f32;
    let h = dims.1 as f32;
    [
        px[0].clamp(area.min.x * w, area.max.x * w),
        px[1].clamp(area.min.y * h, area.max.y * h),
    ]
}

fn handle_points(rect: Rect) -> [(Handle, Pos2); 8] {
    let center = rect.center();
    [
        (Handle::TopLeft, rect.left_top()),
        (Handle::Top, Pos2::new(center.x, rect.top())),
        (Handle::TopRight, rect.right_top()),
        (Handle::Right, Pos2::new(rect.right(), center.y)),
        (Handle::BottomRight, rect.right_bottom()),
        (Handle::Bottom, Pos2::new(center.x, rect.bottom())),
        (Handle::BottomLeft, rect.left_bottom()),
        (Handle::Left, Pos2::new(rect.left(), center.y)),
    ]
}

fn hit_handle(pos: Pos2, canvas: Rect, area: Rect) -> Option<Handle> {
    let rect = canvas_rect(area, canvas);
    handle_points(rect)
        .into_iter()
        .find(|(_, pt)| Rect::from_center_size(*pt, egui::vec2(14.0, 14.0)).contains(pos))
        .map(|(handle, _)| handle)
}

fn resize_area(start: Rect, handle: Handle, u: Pos2, min_w: f32, min_h: f32) -> Rect {
    let mut left = start.min.x;
    let mut top = start.min.y;
    let mut right = start.max.x;
    let mut bottom = start.max.y;

    match handle {
        Handle::TopLeft => {
            left = u.x.min(right - min_w);
            top = u.y.min(bottom - min_h);
        }
        Handle::Top => {
            top = u.y.min(bottom - min_h);
        }
        Handle::TopRight => {
            right = u.x.max(left + min_w);
            top = u.y.min(bottom - min_h);
        }
        Handle::Right => {
            right = u.x.max(left + min_w);
        }
        Handle::BottomRight => {
            right = u.x.max(left + min_w);
            bottom = u.y.max(top + min_h);
        }
        Handle::Bottom => {
            bottom = u.y.max(top + min_h);
        }
        Handle::BottomLeft => {
            left = u.x.min(right - min_w);
            bottom = u.y.max(top + min_h);
        }
        Handle::Left => {
            left = u.x.min(right - min_w);
        }
    }

    Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom))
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
    let area = canvas_rect(area, canvas);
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
    toolbar::paint_dashed_rect(painter, area, Color32::from_rgba_unmultiplied(245, 245, 245, 235));
    for (_, point) in handle_points(area) {
        let handle_rect = Rect::from_center_size(point, egui::vec2(6.0, 6.0));
        painter.rect_filled(handle_rect, 0.0, Color32::WHITE);
        painter.rect_stroke(
            handle_rect,
            0.0,
            Stroke::new(1.0_f32, Color32::from_rgb(40, 40, 40)),
            StrokeKind::Inside,
        );
    }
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
