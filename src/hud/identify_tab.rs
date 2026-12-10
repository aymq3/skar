use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::platform;
use crate::services::song_identification::{
    self, IdentifiedSong, RecognitionOutcome, LISTEN_SECONDS,
};
use crate::theme::ThemePalette;
use egui::{ColorImage, Context, RichText, ScrollArea, Sense, TextureHandle, Ui, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

enum RecognitionEvent {
    Uploading,
    Complete(Result<RecognitionOutcome, String>),
}

struct ListenJob {
    answers: Receiver<RecognitionEvent>,
    started: Instant,
    cancelled: Arc<AtomicBool>,
    capturing: bool,
}

pub struct IdentifyUi {
    token: String,
    show_token: bool,
    history: Vec<IdentifiedSong>,
    selected_index: Option<usize>,
    job: Option<ListenJob>,
    feedback: Option<(String, bool)>,
    cover_job: Option<Receiver<Option<ColorImage>>>,
    cover_url: Option<String>,
    cover: Option<TextureHandle>,
}

impl Default for IdentifyUi {
    fn default() -> Self {
        let token = std::env::var("AUDD_API_TOKEN").unwrap_or_default();
        Self {
            show_token: false,
            token,
            history: song_identification::load_history(),
            selected_index: None,
            job: None,
            feedback: None,
            cover_job: None,
            cover_url: None,
            cover: None,
        }
    }
}

impl IdentifyUi {
    pub fn is_listening(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.capturing)
    }

    pub fn poll(&mut self, ctx: &Context) {
        while let Some(job) = self.job.as_mut() {
            match job.answers.try_recv() {
                Ok(RecognitionEvent::Uploading) => job.capturing = false,
                Ok(RecognitionEvent::Complete(result)) => {
                    self.job = None;
                    match result {
                        Ok(RecognitionOutcome::Match(song)) => {
                            self.selected_index = Some(0);
                            self.feedback = song_identification::remember(&mut self.history, *song)
                                .err()
                                .map(|message| (message, true));
                        }
                        Ok(RecognitionOutcome::NoMatch) => {
                            self.feedback =
                                Some(("No match. Try a clearer part of the song.".into(), false));
                        }
                        Ok(RecognitionOutcome::Cancelled) => {
                            self.feedback = Some(("Listening cancelled.".into(), false));
                        }
                        Err(error) => self.feedback = Some((error, true)),
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.job = None;
                    self.feedback = Some(("Listening ended unexpectedly. Try again.".into(), true));
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        if let Some(job) = self.cover_job.as_ref() {
            match job.try_recv() {
                Ok(image) => {
                    self.cover_job = None;
                    self.cover = image.map(|image| {
                        ctx.load_texture(
                            "identified-song-cover",
                            image,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                }
                Err(TryRecvError::Disconnected) => self.cover_job = None,
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    fn start(&mut self, ctx: &Context) {
        if self.job.is_some() || self.token.trim().is_empty() {
            return;
        }
        let (send, answers) = mpsc::channel();
        let repaint = ctx.clone();
        let token = self.token.trim().to_owned();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let worker = std::thread::Builder::new()
            .name("identify-song".into())
            .spawn(move || {
                let result = song_identification::recognize(&token, &worker_cancelled, || {
                    let _ = send.send(RecognitionEvent::Uploading);
                    repaint.request_repaint();
                });
                let _ = send.send(RecognitionEvent::Complete(result));
                repaint.request_repaint();
            });
        match worker {
            Ok(_) => {
                self.job = Some(ListenJob {
                    answers,
                    started: Instant::now(),
                    cancelled,
                    capturing: true,
                });
                self.show_token = false;
                self.selected_index = None;
                self.feedback = None;
            }
            Err(error) => {
                self.feedback = Some((format!("Could not start listening ({error})"), true))
            }
        }
    }

    fn request_cover(&mut self, ctx: &Context) {
        if self.cover_job.is_some() {
            return;
        }
        let url = self
            .selected_song()
            .and_then(|song| song.cover_url.as_ref());
        if url == self.cover_url.as_ref() {
            return;
        }
        self.cover_url = url.cloned();
        self.cover = None;
        if let Some(url) = self.cover_url.clone() {
            let (send, receive) = mpsc::channel();
            let repaint = ctx.clone();
            if std::thread::Builder::new()
                .name("identified-song-cover".into())
                .spawn(move || {
                    let _ = send.send(song_identification::cover_image(&url));
                    repaint.request_repaint();
                })
                .is_ok()
            {
                self.cover_job = Some(receive);
            }
        }
    }

    fn selected_song(&self) -> Option<&IdentifiedSong> {
        self.selected_index
            .and_then(|index| self.history.get(index))
    }
}

pub fn draw_identify_tab(
    ui: &mut Ui,
    state: &mut IdentifyUi,
    pal: &ThemePalette,
    reduce_motion: bool,
    media: &platform::MediaInfo,
    player_cover: Option<&TextureHandle>,
) {
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(Vec2::splat(27.0), Sense::hover());
        ui.painter().rect_filled(icon, 8.0, pal.surface_hover);
        paint_icon(
            ui.painter(),
            Icon::AudioWaveform,
            icon.center(),
            16.0,
            pal.accent,
        );
        ui.label(
            RichText::new("Identify song")
                .size(14.0)
                .strong()
                .color(pal.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(job) = &state.job {
                let stoppable = job.capturing && !job.cancelled.load(Ordering::Acquire);
                if ui
                    .add_enabled_ui(stoppable, |ui| {
                        widgets::pill_button(ui, "Cancel", pal.surface_hover, pal.text_primary, pal)
                    })
                    .inner
                    .clicked()
                    && stoppable
                {
                    job.cancelled.store(true, Ordering::Release);
                }
                return;
            }
            if widgets::icon_btn(
                ui,
                Icon::Sliders,
                25.0,
                pal.surface_hover,
                pal.text_secondary,
                "Optional audio recognition with AudD",
            )
            .clicked()
            {
                state.show_token = !state.show_token;
            }
            if widgets::pill_button(ui, "Use Now Playing", pal.surface_hover, pal.accent, pal)
                .clicked()
            {
                if let Some(song) = IdentifiedSong::from_player(media) {
                    state.selected_index = Some(0);
                    state.feedback = song_identification::remember(&mut state.history, song)
                        .err()
                        .map(|message| (message, true));
                } else {
                    state.feedback =
                        Some(("The player hasn't shared a song and artist.".into(), false));
                }
            }
        });
    });
    ui.add_space(5.0);

    ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if !cfg!(target_os = "windows") {
                ui.label(
                    RichText::new("Playback capture is available on Windows.")
                        .size(11.0)
                        .color(pal.text_secondary),
                );
                return;
            }
            if state.show_token {
                draw_token(ui, &mut state.token, pal);
                if state.job.is_none() {
                    let can_listen = !state.token.trim().is_empty();
                    if ui
                        .add_enabled_ui(can_listen, |ui| {
                            widgets::pill_button(
                                ui,
                                "Listen with AudD",
                                pal.surface_hover,
                                pal.accent,
                                pal,
                            )
                        })
                        .inner
                        .clicked()
                    {
                        state.start(ui.ctx());
                    }
                }
                ui.add_space(4.0);
            } else if state.job.is_none() {
                ui.label(
                    RichText::new("Use the song and artist shared by your player.")
                        .size(10.0)
                        .color(pal.text_secondary),
                );
            }

            state.request_cover(ui.ctx());
            if let Some(job) = &state.job {
                draw_listening(ui, job, pal, reduce_motion);
            } else if let Some(song) = state.selected_song() {
                let cover = if song.cover_url.is_none()
                    && song.title == media.title
                    && song.artist == media.artist
                {
                    player_cover
                } else if song.cover_url == state.cover_url {
                    state.cover.as_ref()
                } else {
                    None
                };
                draw_song(ui, song, cover, pal);
            }

            if let Some((feedback, warning)) = &state.feedback {
                let color = if *warning {
                    pal.warning
                } else {
                    pal.text_secondary
                };
                ui.label(RichText::new(feedback).size(10.5).color(color));
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new("Recently identified")
                    .size(10.5)
                    .strong()
                    .color(pal.text_secondary),
            );
            if state.history.is_empty() {
                ui.label(
                    RichText::new("Identified songs will appear here.")
                        .size(10.5)
                        .color(pal.text_secondary),
                );
            }
            for (index, song) in state.history.iter().enumerate() {
                let label = format!("{} · {}", song.title, song.artist);
                let response = ui
                    .add_enabled_ui(state.job.is_none(), |ui| {
                        ui.add(
                            egui::Button::new(
                                RichText::new(label).size(10.5).color(pal.text_primary),
                            )
                            .selected(state.selected_index == Some(index))
                            .truncate(),
                        )
                    })
                    .inner
                    .on_hover_text(song.identified_at.format("%e %B %Y · %H:%M").to_string());
                if response.clicked() && state.job.is_none() {
                    state.selected_index = Some(index);
                    state.feedback = None;
                }
            }
        });
}

fn draw_token(ui: &mut Ui, token: &mut String, pal: &ThemePalette) {
    widgets::glass_card(ui, pal, 8.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("AudD API token")
                    .size(11.0)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.add(
                egui::TextEdit::singleline(token)
                    .password(true)
                    .char_limit(512)
                    .desired_width(ui.available_width())
                    .hint_text("Paste token"),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(
                    "Token stays in this session. Listen sends up to 10 seconds of PC playback to AudD.",
                )
                .size(10.0)
                .color(pal.text_secondary),
            );
            ui.hyperlink_to(
                RichText::new("Get token").size(10.0),
                "https://dashboard.audd.io/",
            );
        });
    });
}

fn draw_listening(ui: &mut Ui, job: &ListenJob, pal: &ThemePalette, reduce_motion: bool) {
    let elapsed = job.started.elapsed().as_secs_f32();
    let cancelling = job.cancelled.load(Ordering::Acquire);
    let label = if cancelling {
        "Stopping…"
    } else if job.capturing {
        "Listening to playback…"
    } else {
        "Finding a match…"
    };
    widgets::glass_card(ui, pal, 8.0, |ui| {
        ui.horizontal(|ui| {
            let (wave, _) = ui.allocate_exact_size(Vec2::new(35.0, 27.0), Sense::hover());
            for bar in 0..7 {
                let phase = if reduce_motion { 0.0 } else { elapsed * 8.0 } - bar as f32 * 0.6;
                let height = 4.0 + 14.0 * phase.sin().abs();
                let position = wave.center() + Vec2::new((bar as f32 - 3.0) * 4.0, 0.0);
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(position, Vec2::new(2.4, height)),
                    1.0,
                    pal.accent,
                );
            }
            ui.label(
                RichText::new(label)
                    .size(12.0)
                    .strong()
                    .color(pal.text_primary),
            );
        });
        let fraction = (elapsed / LISTEN_SECONDS as f32).min(1.0);
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_width(ui.available_width())
                .desired_height(3.0)
                .fill(pal.accent),
        );
    });
    ui.ctx()
        .request_repaint_after(Duration::from_millis(if reduce_motion { 250 } else { 32 }));
}

fn draw_song(
    ui: &mut Ui,
    song: &IdentifiedSong,
    cover: Option<&TextureHandle>,
    pal: &ThemePalette,
) {
    widgets::glass_card(ui, pal, 8.0, |ui| {
        ui.horizontal(|ui| {
            let size = Vec2::splat(46.0);
            if let Some(cover) = cover {
                ui.add(
                    egui::Image::new(cover)
                        .fit_to_exact_size(size)
                        .corner_radius(8),
                );
            } else {
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                ui.painter().rect_filled(rect, 8.0, pal.surface_hover);
                paint_icon(ui.painter(), Icon::Music, rect.center(), 21.0, pal.accent);
            }
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&song.title)
                            .size(13.5)
                            .strong()
                            .color(pal.text_primary),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&song.artist)
                            .size(11.0)
                            .color(pal.text_secondary),
                    )
                    .truncate(),
                );
                if !song.album.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&song.album)
                                .size(10.0)
                                .color(pal.text_secondary),
                        )
                        .truncate(),
                    );
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (name, url) in [
                ("Spotify", song.spotify_url()),
                ("YouTube", song.youtube_url()),
                ("Apple Music", song.apple_url()),
            ] {
                if widgets::pill_button(ui, name, pal.surface_hover, pal.text_primary, pal)
                    .clicked()
                {
                    platform::open_path_or_url(&url);
                }
            }
        });
    });
}
