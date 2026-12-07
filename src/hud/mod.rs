pub mod agents_tab;
pub mod clipboard_tab;
pub mod compact;
pub mod downloads_tab;
pub mod focus_tab;
pub mod icons;
pub mod launcher_tab;
pub mod media_tab;
pub mod notifications_tab;
pub mod perf_tab;
#[allow(dead_code)]
pub mod settings_tab;
pub mod settings_window;
pub mod shelf_tab;
pub mod widgets;

use crate::config::{HudShape, ThemeKind};
use crate::platform::{self, MonitorGeometry, PlaybackStatus};
use crate::state::{AppStateHandle, HudTab};
use crate::theme::ThemePalette;
use egui::{Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2, ViewportCommand};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

pub const WINDOW_TITLE: &str = "Skar";

struct GlassJob {
    cap_x: i32,
    cap_y: i32,
    cap_w: u32,
    cap_h: u32,
    frost_pct: f32,
    opacity_pct: f32,
}

type GlassResult = (i32, i32, u32, u32, u32, u32, Vec<u8>);

pub struct SkarApp {
    state: AppStateHandle,
    active_tab: HudTab,
    monitor: MonitorGeometry,
    expanded: bool,
    spring_pos: f32,
    spring_vel: f32,
    panel_h_pos: f32,
    panel_h_vel: f32,
    compact_w_pos: f32,
    compact_w_vel: f32,
    last_applied_palette: Option<ThemePalette>,
    ambient_primary: [f32; 3],
    ambient_secondary: [f32; 3],
    ambient_strength: f32,
    album_tex: Option<TextureHandle>,
    album_blur_tex: Option<TextureHandle>,
    album_tex_rev: u64,
    glass_backdrop_tex: Option<TextureHandle>,
    glass_backdrop_rect: Option<(i32, i32, u32, u32)>,
    glass_backdrop_params: (f32, f32),
    glass_backdrop_at: Instant,
    glass_req_tx: SyncSender<GlassJob>,
    glass_res_rx: Receiver<GlassResult>,
    collapse_wait_pointer_leave: bool,
    last_pin_open: bool,
    temp_raised_for_hover: bool,
    last_global_cursor_at: Instant,
    hover_entered_at: Option<Instant>,
    last_hovered_at: Option<Instant>,
    last_state_flip_at: Instant,
    collapse_settled_at: Option<Instant>,
    last_center_check_at: Instant,
    last_frame_at: Instant,
    fps_smooth: f32,
    last_window_rect: Option<(f32, f32, f32, f32)>,
    #[cfg(target_os = "linux")]
    last_linux_pos: Option<(i32, i32)>,
    last_shell_rect: Option<Rect>,
    window_configured_once: bool,
    startup_frames: u32,
    clipboard_ui: clipboard_tab::ClipboardUiState,
    perf_ui: perf_tab::PerfUiState,
    launcher_ui: launcher_tab::LauncherUiState,
    settings_win: settings_window::SettingsWindowState,
}

impl SkarApp {
    pub fn new(state: AppStateHandle) -> Self {
        let monitor = platform::get_primary_monitor();
        let (glass_req_tx, glass_req_rx) = mpsc::sync_channel::<GlassJob>(1);
        let (glass_res_tx, glass_res_rx) = mpsc::channel::<GlassResult>();
        std::thread::Builder::new()
            .name("liquid-glass-worker".into())
            .spawn(move || {
                while let Ok(job) = glass_req_rx.recv() {
                    if let Some((bw, bh, brgba)) = platform::capture_desktop_backdrop(
                        WINDOW_TITLE,
                        job.cap_x,
                        job.cap_y,
                        job.cap_w,
                        job.cap_h,
                    ) {
                        if let Some((tw, th, trgba)) = crate::theme::build_liquid_glass_texture(
                            bw,
                            bh,
                            &brgba,
                            job.frost_pct,
                            job.opacity_pct,
                        ) {
                            let _ = glass_res_tx.send((
                                job.cap_x, job.cap_y, job.cap_w, job.cap_h, tw, th, trgba,
                            ));
                        }
                    }
                }
            })
            .ok();
        Self {
            state,
            active_tab: HudTab::Media,
            monitor,
            expanded: false,
            spring_pos: 0.0,
            spring_vel: 0.0,
            panel_h_pos: 174.0,
            panel_h_vel: 0.0,
            compact_w_pos: 200.0,
            compact_w_vel: 0.0,
            last_applied_palette: None,
            ambient_primary: [10.0, 132.0, 255.0],
            ambient_secondary: [94.0, 92.0, 230.0],
            ambient_strength: 0.0,
            album_tex: None,
            album_blur_tex: None,
            album_tex_rev: 0,
            glass_backdrop_tex: None,
            glass_backdrop_rect: None,
            glass_backdrop_params: (-1.0, -1.0),
            glass_backdrop_at: Instant::now()
                .checked_sub(Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            glass_req_tx,
            glass_res_rx,
            collapse_wait_pointer_leave: false,
            last_pin_open: false,
            temp_raised_for_hover: false,
            last_global_cursor_at: Instant::now(),
            hover_entered_at: None,
            last_hovered_at: None,
            last_state_flip_at: Instant::now(),
            collapse_settled_at: Instant::now().checked_sub(Duration::from_secs(1)),
            last_center_check_at: Instant::now(),
            last_frame_at: Instant::now(),
            fps_smooth: 60.0,
            last_window_rect: None,
            #[cfg(target_os = "linux")]
            last_linux_pos: None,
            last_shell_rect: None,
            window_configured_once: false,
            startup_frames: 0,
            clipboard_ui: clipboard_tab::ClipboardUiState::default(),
            perf_ui: perf_tab::PerfUiState::default(),
            launcher_ui: launcher_tab::LauncherUiState::default(),
            settings_win: settings_window::SettingsWindowState::default(),
        }
    }
}

impl eframe::App for SkarApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparent outer frame so the Notch / Floating Island pill floats seamlessly
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame_at).as_secs_f32().clamp(0.001, 0.25);
        self.last_frame_at = now;
        let inst_fps = (1.0 / dt).clamp(1.0, 240.0);
        self.fps_smooth = self.fps_smooth * 0.88 + inst_fps * 0.12;
        self.startup_frames = self.startup_frames.saturating_add(1);

        // Detect drag-and-drop files
        let (hovered_files, dropped_paths) = ctx.input(|i| {
            let hov = !i.raw.hovered_files.is_empty();
            let dropped: Vec<_> = i
                .raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect();
            (hov, dropped)
        });

        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
        // Anti-flicker hit test: while expanded, accept anywhere inside the expanded window bounds
        // so WM ConfigureNotify glitches during resize never cause an open<->close flicker loop!
        let pointer_in_shell = if self.expanded {
            hover_pos.is_some()
        } else {
            match (hover_pos, self.last_shell_rect) {
                (Some(pos), Some(rect)) => rect.expand(8.0).contains(pos),
                (Some(_), None) => true,
                _ => false,
            }
        };
        let clicked = ctx.input(|i| i.pointer.any_click());

        let mut should_close = false;
        let mut is_animating = false;
        let mut need_media_repaint = false;
        let mut compact_w = 200.0f32;
        let mut compact_h = 28.0f32;
        let expanded_w = 432.0f32;
        let target_panel_h = match self.active_tab {
            HudTab::Media => 200.0f32,
            HudTab::Shelf => 196.0f32,
            HudTab::Clipboard => 212.0f32,
            HudTab::Perf => 210.0f32,
            HudTab::Focus => 196.0f32,
            HudTab::Launcher => 206.0f32,
            HudTab::Downloads => 208.0f32,
            HudTab::Agents => 212.0f32,
            HudTab::Notifications => 212.0f32,
            HudTab::Settings => 196.0f32,
        };
        let max_expanded_h = 216.0f32;
        let mut shape = HudShape::Notch;
        let mut top_offset = 0.0f32;
        let mut visible = true;
        let mut configure_args = None;
        let mut always_on_top_pref = true;
        let mut current_theme = ThemeKind::Black;

        if let Ok(mut st) = self.state.lock() {
            always_on_top_pref = st.config.fullscreen_overlay_mode;
            current_theme = st.config.theme;
            compact_h = st.config.compact_height_px.clamp(22.0, 44.0);
            if st.quit_requested {
                should_close = true;
            }
            if st.settings_open_requested {
                st.settings_open_requested = false;
                self.settings_win.open = true;
            }
            visible = st.hud_visible;
            st.perf.fps = self.fps_smooth;

            if let Some(toast) = &st.active_toast {
                if toast.created_at.elapsed().as_secs_f32() >= toast.duration_secs {
                    st.active_toast = None;
                }
            }

            if let Some((_, ts)) = &st.status_message {
                if ts.elapsed() > Duration::from_secs(4) {
                    st.status_message = None;
                }
            }

            if !dropped_paths.is_empty() {
                shelf_tab::add_paths_to_shelf(&mut st, dropped_paths);
                if st.config.enabled_tabs.shelf {
                    self.active_tab = HudTab::Shelf;
                }
                self.expanded = true;
                self.last_hovered_at = Some(now);
                st.set_status("Added file(s) to shelf");
            }

            if st.media.status == PlaybackStatus::Playing && st.media.duration_secs > 0.5 {
                st.media.position_secs =
                    (st.media.position_secs + dt as f64).min(st.media.duration_secs);
            }

            // Global cursor screen-edge hover detection when Always on Top is disabled:
            // hovering over the notch's usual top-center location temporarily raises & opens it!
            let mut pointer_in_shell = pointer_in_shell;
            if !st.config.fullscreen_overlay_mode
                && !self.expanded
                && now.duration_since(self.last_global_cursor_at) >= Duration::from_millis(90)
            {
                self.last_global_cursor_at = now;
                if let Some((cx, cy)) = platform::get_cursor_pos() {
                    let ppp_est = ctx.pixels_per_point().max(0.5);
                    let zone_w = (st.config.compact_width_px.clamp(150.0, 360.0) * ppp_est) as i32;
                    let zone_h = ((compact_h + 8.0) * ppp_est) as i32;
                    let zone_x0 = self.monitor.x + (self.monitor.width - zone_w) / 2;
                    let zone_y0 = self.monitor.y
                        + if st.config.shape == HudShape::FloatingIsland {
                            (st.config.top_offset_px * ppp_est) as i32
                        } else {
                            0
                        };
                    if cx >= zone_x0
                        && cx <= zone_x0 + zone_w
                        && cy >= zone_y0
                        && cy <= zone_y0 + zone_h
                    {
                        pointer_in_shell = true;
                        if !self.temp_raised_for_hover {
                            self.temp_raised_for_hover = true;
                            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(
                                egui::WindowLevel::AlwaysOnTop,
                            ));
                            platform::configure_hud_window(
                                WINDOW_TITLE,
                                st.config.theme,
                                st.config.shape,
                                true,
                            );
                        }
                    }
                }
            }

            // Hover-activated expand / collapse with 150ms dwell, 380ms leave grace, and 260ms
            // flip lock so WM resize events can NEVER trigger rapid open/close flicker.
            let hud_focused = ctx.input(|i| i.focused);
            let pin_just_disabled = self.last_pin_open && !st.config.pin_open;
            self.last_pin_open = st.config.pin_open;

            let can_flip = now.duration_since(self.last_state_flip_at) > Duration::from_millis(260);
            if !pointer_in_shell && !hovered_files {
                self.collapse_wait_pointer_leave = false;
                self.hover_entered_at = None;
            }
            if pin_just_disabled {
                // Immediately collapse when the user turns off Pin Expanded (from Settings or top bar)
                self.expanded = false;
                self.collapse_wait_pointer_leave = true;
                self.last_state_flip_at = now;
                ctx.memory_mut(|m| {
                    if let Some(fid) = m.focused() {
                        m.surrender_focus(fid);
                    }
                });
            } else if pointer_in_shell || hovered_files {
                self.last_hovered_at = Some(now);
                let entered = *self.hover_entered_at.get_or_insert(now);
                if hovered_files || clicked {
                    self.collapse_wait_pointer_leave = false;
                    if !self.expanded {
                        self.expanded = true;
                        self.last_state_flip_at = now;
                    }
                } else if can_flip
                    && st.config.hover_expand
                    && !self.collapse_wait_pointer_leave
                    && !self.expanded
                    && now.duration_since(entered) >= Duration::from_millis(150)
                {
                    self.expanded = true;
                    self.last_state_flip_at = now;
                }
                if hovered_files && st.config.enabled_tabs.shelf {
                    self.active_tab = HudTab::Shelf;
                }
                if !self.expanded && st.config.hover_expand && !self.collapse_wait_pointer_leave {
                    is_animating = true;
                }
            } else if !st.config.pin_open {
                let grace_elapsed = self
                    .last_hovered_at
                    .map(|t| now.duration_since(t) > Duration::from_millis(380))
                    .unwrap_or(true);
                // Only hold open for keyboard input while the HUD window itself has OS focus;
                // never let a stale TextEdit caret block collapsing after clicking away!
                let typing_in_hud = hud_focused && ctx.wants_keyboard_input();
                if can_flip && self.expanded && grace_elapsed && !typing_in_hud {
                    self.expanded = false;
                    self.last_state_flip_at = now;
                    ctx.memory_mut(|m| {
                        if let Some(fid) = m.focused() {
                            m.surrender_focus(fid);
                        }
                    });
                }
            } else {
                self.expanded = true;
            }

            // Exact NotchPixel damped springs (substepped <= 8ms so dropped frames never stretch morph!)
            let target_anim = if self.expanded { 1.0f32 } else { 0.0f32 };
            let (stiffness, damping) = if self.expanded {
                (223.8f32, 23.94f32)
            } else {
                (195.0f32, 27.93f32)
            };
            let mut rem_dt = dt.min(0.05);
            while rem_dt > 0.0001 {
                let step = rem_dt.min(0.008);
                rem_dt -= step;
                let accel = (target_anim - self.spring_pos) * stiffness - self.spring_vel * damping;
                self.spring_vel += accel * step;
                self.spring_pos += self.spring_vel * step;
                let h_accel =
                    (target_panel_h - self.panel_h_pos) * 380.0 - self.panel_h_vel * 39.0;
                self.panel_h_vel += h_accel * step;
                self.panel_h_pos += self.panel_h_vel * step;
            }
            if !self.expanded && self.spring_pos < 0.0 {
                self.spring_pos = 0.0;
                self.spring_vel = 0.0;
            }
            if (target_anim - self.spring_pos).abs() < 0.002 && self.spring_vel.abs() < 0.005 {
                self.spring_pos = target_anim;
                self.spring_vel = 0.0;
            }
            if (self.spring_pos - target_anim).abs() > 0.002 || self.spring_vel.abs() > 0.005 {
                is_animating = true;
            }
            if (target_panel_h - self.panel_h_pos).abs() < 0.25 && self.panel_h_vel.abs() < 0.5 {
                self.panel_h_pos = target_panel_h;
                self.panel_h_vel = 0.0;
            } else {
                is_animating = true;
            }

            // Only tint the HUD when real music/media is actively PLAYING (keep pure black otherwise!)
            let (target_p, target_s, target_str) =
                match (st.album_art.primary_rgb, st.album_art.secondary_rgb) {
                    (Some(p), Some(s))
                        if st.config.media_ambient_color
                            && st.media.has_track()
                            && st.media.status == PlaybackStatus::Playing =>
                    {
                        (
                            [p[0] as f32, p[1] as f32, p[2] as f32],
                            [s[0] as f32, s[1] as f32, s[2] as f32],
                            1.0f32,
                        )
                    }
                    _ => ([10.0, 132.0, 255.0], [94.0, 92.0, 230.0], 0.0f32),
                };
            let color_lerp = (dt * 4.0).min(1.0);
            for i in 0..3 {
                self.ambient_primary[i] += (target_p[i] - self.ambient_primary[i]) * color_lerp;
                self.ambient_secondary[i] +=
                    (target_s[i] - self.ambient_secondary[i]) * color_lerp;
            }
            let prev_str = self.ambient_strength;
            self.ambient_strength += (target_str - self.ambient_strength) * color_lerp;
            if (self.ambient_strength - prev_str).abs() > 0.002 {
                is_animating = true;
            }

            // Recompute Gaussian blur live if the user dragged the Color blur slider
            let want_blur = st.config.media_blur_pct;
            if (st.album_art.blur_pct_applied - want_blur).abs() >= 1.0 {
                if let Some((sw, sh, ref sbytes)) = st.album_art.backdrop_src_rgba {
                    st.album_art.blurred_rgba = Some(crate::services::art::blur_backdrop_rgba(
                        sw, sh, sbytes, want_blur,
                    ));
                    st.album_art.blur_pct_applied = want_blur;
                    st.album_art.revision = st.album_art.revision.wrapping_add(1);
                }
            }

            // Reuse GPU TextureHandles via `.set(...)` instead of leaking new allocations on every track change!
            if st.album_art.revision != self.album_tex_rev {
                self.album_tex_rev = st.album_art.revision;
                match &st.album_art.rgba {
                    Some((w, h, bytes)) => {
                        let ci = ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], bytes);
                        if let Some(tex) = &mut self.album_tex {
                            tex.set(ci, TextureOptions::LINEAR);
                        } else {
                            self.album_tex = Some(ctx.load_texture("album-art", ci, TextureOptions::LINEAR));
                        }
                    }
                    None => self.album_tex = None,
                }
                match &st.album_art.blurred_rgba {
                    Some((w, h, bytes)) => {
                        let ci = ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], bytes);
                        if let Some(tex) = &mut self.album_blur_tex {
                            tex.set(ci, TextureOptions::LINEAR);
                        } else {
                            self.album_blur_tex = Some(ctx.load_texture("album-blur", ci, TextureOptions::LINEAR));
                        }
                    }
                    None => self.album_blur_tex = None,
                }
            }

            compact_w = if st.active_toast.is_some() {
                316.0
            } else {
                let playing_now =
                    st.media.has_track() && st.media.status == PlaybackStatus::Playing;
                let base_idle = st.config.compact_width_px.clamp(150.0, 360.0);
                let mut w: f32 = if playing_now {
                    base_idle.max(216.0)
                } else {
                    base_idle
                };
                if st.config.show_perf_strip_in_compact {
                    w += 224.0;
                }
                if st.focus.running {
                    w += 54.0;
                }
                if st.mic_call.call_active {
                    w += 62.0;
                } else if st.mic_call.mic_muted {
                    w += 18.0;
                }
                if st.config.enabled_tabs.notifications && st.unread_notifications > 0 {
                    w += 12.0;
                }
                // Always stay narrower than expanded_w (432) so expanding NEVER shrinks the pill!
                w.min(expanded_w - 24.0)
            };

            // Spring compact_w smoothly so toasts / live activities morph instead of snapping!
            let cw_dt = dt.min(0.033);
            let cw_accel = (compact_w - self.compact_w_pos) * 280.0 - self.compact_w_vel * 34.0;
            self.compact_w_vel += cw_accel * cw_dt;
            self.compact_w_pos += self.compact_w_vel * cw_dt;
            if (compact_w - self.compact_w_pos).abs() < 0.4 && self.compact_w_vel.abs() < 0.8 {
                self.compact_w_pos = compact_w;
                self.compact_w_vel = 0.0;
            } else if !self.expanded {
                is_animating = true;
            }

            shape = st.config.shape;
            top_offset = match shape {
                HudShape::Notch => 0.0,
                HudShape::FloatingIsland => st.config.top_offset_px,
            };

            if st.style_dirty || (!self.window_configured_once && self.startup_frames >= 6) {
                st.style_dirty = false;
                self.window_configured_once = true;
                configure_args = Some((
                    st.config.theme,
                    st.config.shape,
                    st.config.fullscreen_overlay_mode,
                ));
            }

            if st.media.status == PlaybackStatus::Playing || st.focus.running || st.mic_call.call_active {
                need_media_repaint = true;
            }
        }

        if should_close {
            crate::services::wifi_share::stop_wifi_server(&self.state);
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
        if !visible {
            ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }

        // CRITICAL ANTI-SEIZURE RULE:
        // `use_compact_window` MUST ONLY depend on `self.expanded` and `self.spring_pos` (plus a
        // 160ms settle debounce). NEVER tie OS window resizing to `is_animating` (which is true
        // during album-art color fades and 150ms hover dwell) — otherwise song changes & hovers
        // cause the OS window to jump between compact and expanded!
        let ear_pad = if shape == HudShape::Notch { 14.0 } else { 8.0 };
        let bot_pad = 10.0;
        let fully_collapsed = !self.expanded && self.spring_pos <= 0.002;
        if fully_collapsed {
            self.collapse_settled_at.get_or_insert(now);
        } else {
            self.collapse_settled_at = None;
        }
        let use_compact_window = self
            .collapse_settled_at
            .map(|t| now.duration_since(t) >= Duration::from_millis(160))
            .unwrap_or(false);
        if fully_collapsed && !use_compact_window {
            is_animating = true;
        }
        // When Always on Top is disabled and we temporarily raised the HUD on hover,
        // tuck it cleanly back behind normal windows once collapsed!
        if fully_collapsed && self.temp_raised_for_hover && !always_on_top_pref && !pointer_in_shell
        {
            self.temp_raised_for_hover = false;
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            platform::configure_hud_window(WINDOW_TITLE, current_theme, shape, false);
        }
        let win_w = if use_compact_window {
            (compact_w + ear_pad * 2.0).round()
        } else {
            (expanded_w + ear_pad * 2.0 + 12.0).round()
        };
        let win_h = if use_compact_window {
            (compact_h + bot_pad).round()
        } else {
            (max_expanded_h + bot_pad + 8.0).round()
        };

        let ppp = ctx.pixels_per_point().max(0.5);
        let mon_x = self.monitor.x as f32 / ppp;
        let mon_y = self.monitor.y as f32 / ppp;
        let mon_w = self.monitor.width as f32 / ppp;
        let win_x = (mon_x + (mon_w - win_w) * 0.5).round();
        let win_y = (mon_y + top_offset).round();

        let new_rect = (win_x, win_y, win_w, win_h);
        if self.last_window_rect != Some(new_rect) {
            self.last_window_rect = Some(new_rect);
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(win_w, win_h)));
            #[cfg(not(target_os = "linux"))]
            {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(win_x, win_y)));
            }
        }
        // Self-healing dead-center alignment: even if the WM drops a ConfigureWindow during a
        // rapid expand/collapse/toast resize, we verify the ACTUAL OS window position every 180ms
        // and immediately re-center if drifted by >2px!
        #[cfg(target_os = "linux")]
        {
            let actual_w = ctx.screen_rect().width().max(1.0);
            let actual_phys_w = (actual_w * ppp).round() as i32;
            let centered_x = self.monitor.x + (self.monitor.width - actual_phys_w) / 2;
            let phys_y = (win_y * ppp).round() as i32;
            if (actual_w - win_w).abs() < 2.0 && self.startup_frames >= 2 {
                let target_changed = self.last_linux_pos != Some((centered_x, phys_y));
                let periodic_audit =
                    now.duration_since(self.last_center_check_at) >= Duration::from_millis(400);
                if target_changed {
                    self.last_linux_pos = Some((centered_x, phys_y));
                    self.last_center_check_at = now;
                    platform::set_window_bounds_atomic(WINDOW_TITLE, centered_x, phys_y, 0, 0);
                } else if periodic_audit {
                    self.last_center_check_at = now;
                    if let Some((cur_x, cur_y)) = platform::get_window_outer_pos(WINDOW_TITLE) {
                        if (cur_x - centered_x).abs() > 2 || (cur_y - phys_y).abs() > 2 {
                            platform::set_window_bounds_atomic(
                                WINDOW_TITLE,
                                centered_x,
                                phys_y,
                                0,
                                0,
                            );
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            if self.startup_frames >= 2
                && now.duration_since(self.last_center_check_at) >= Duration::from_millis(200)
            {
                self.last_center_check_at = now;
                if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                    if (outer.min.x - win_x).abs() > 2.5 || (outer.min.y - win_y).abs() > 2.5 {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(
                            win_x, win_y,
                        )));
                    }
                }
            }
        }

        if let Some((theme, shp, fs_overlay)) = configure_args {
            #[cfg(not(target_os = "linux"))]
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if fs_overlay {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
            platform::configure_hud_window(WINDOW_TITLE, theme, shp, fs_overlay);
        }

        // Spring-driven morph dimensions (allows subtle Apple/NotchPixel overshoot + per-tab height!)
        let eased = self.spring_pos.clamp(0.0, 1.035);
        let cur_w = self.compact_w_pos + (expanded_w - self.compact_w_pos) * eased;
        let cur_h = compact_h + (self.panel_h_pos - compact_h) * eased;

        let amb_c1 = Color32::from_rgb(
            self.ambient_primary[0].clamp(0.0, 255.0) as u8,
            self.ambient_primary[1].clamp(0.0, 255.0) as u8,
            self.ambient_primary[2].clamp(0.0, 255.0) as u8,
        );
        let amb_c2 = Color32::from_rgb(
            self.ambient_secondary[0].clamp(0.0, 255.0) as u8,
            self.ambient_secondary[1].clamp(0.0, 255.0) as u8,
            self.ambient_secondary[2].clamp(0.0, 255.0) as u8,
        );
        let album_blur_tex = if self.ambient_strength > 0.01 {
            self.album_blur_tex.clone()
        } else {
            None
        };
        let blur_strength = self.ambient_strength;

        // Render HUD UI centered inside the transparent canvas
        let time_secs = ctx.input(|i| i.time);
        let state_arc = self.state.clone();
        if let Ok(mut st) = state_arc.lock() {
            let pal = ThemePalette::from_config(
                st.config.theme,
                st.config.pastel_palette,
                &st.config.custom_theme,
            )
            .with_album_tint(amb_c1, amb_c2, self.ambient_strength);
            if self.last_applied_palette != Some(pal) {
                self.last_applied_palette = Some(pal);
                pal.apply_to_egui(ctx);
            }

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
                .show(ctx, |ui| {
                    let avail = ui.available_rect_before_wrap();
                    let top_inset = if shape == HudShape::Notch { 0.0 } else { 2.0 };
                    let cx = avail.center().x;
                    let shell_rect = Rect::from_min_max(
                        Pos2::new(cx - cur_w * 0.5, avail.min.y + top_inset),
                        Pos2::new(cx + cur_w * 0.5, avail.min.y + top_inset + cur_h),
                    );
                    self.last_shell_rect = Some(shell_rect);

                    // Real-time 1:1 UV Liquid Glass: captures the FULL max-expanded desktop region
                    // once (refreshed every ~1.2s when stationary or when frost/opacity changes),
                    // and the GPU slices the exact 1:1 screen-aligned sub-UV for `shell_rect`!
                    // ZERO stretching/shrinking during open/close animations & 10x lower CPU!
                    let mut glass_uv_arg: Option<(&egui::TextureHandle, Rect)> = None;
                    if st.config.theme == ThemeKind::LiquidGlass {
                        while let Ok((cx, cy, cw, ch, gw, gh, grgba)) = self.glass_res_rx.try_recv()
                        {
                            let ci = ColorImage::from_rgba_unmultiplied(
                                [gw as usize, gh as usize],
                                &grgba,
                            );
                            if let Some(tex) = &mut self.glass_backdrop_tex {
                                tex.set(ci, TextureOptions::LINEAR);
                            } else {
                                self.glass_backdrop_tex = Some(ctx.load_texture(
                                    "liquid-glass-backdrop",
                                    ci,
                                    TextureOptions::LINEAR,
                                ));
                            }
                            self.glass_backdrop_rect = Some((cx, cy, cw, ch));
                        }

                        // Fixed max-expanded capture box centered at top of monitor
                        let cap_w = ((expanded_w + ear_pad * 2.0) * ppp).round().max(64.0) as u32;
                        let cap_h = ((max_expanded_h + 8.0) * ppp).round().max(48.0) as u32;
                        let cap_x = (self.monitor.x + (self.monitor.width - cap_w as i32) / 2).max(0);
                        let cap_y = ((win_y + top_inset) * ppp).round().max(0.0) as i32;
                        let params = (st.config.glass_frost_pct, st.config.glass_opacity_pct);
                        let params_changed = (params.0 - self.glass_backdrop_params.0).abs() >= 1.0
                            || (params.1 - self.glass_backdrop_params.1).abs() >= 1.0;
                        let morphing = self.spring_pos > 0.01 && self.spring_pos < 0.99;
                        let elapsed = now.duration_since(self.glass_backdrop_at);
                        if self.glass_backdrop_tex.is_none()
                            || (params_changed && elapsed >= Duration::from_millis(80))
                            || (!morphing && elapsed >= Duration::from_millis(1200))
                        {
                            self.glass_backdrop_at = now;
                            self.glass_backdrop_params = params;
                            let _ = self.glass_req_tx.try_send(GlassJob {
                                cap_x,
                                cap_y,
                                cap_w,
                                cap_h,
                                frost_pct: params.0,
                                opacity_pct: params.1,
                            });
                        }

                        if let (Some(tex), Some((bx, by, bw, bh))) =
                            (&self.glass_backdrop_tex, self.glass_backdrop_rect)
                        {
                            let phys_w = (cur_w * ppp).max(1.0);
                            let phys_h = (cur_h * ppp).max(1.0);
                            let phys_x = self.monitor.x as f32
                                + (self.monitor.width as f32 - phys_w) * 0.5;
                            let phys_y = (win_y + top_inset) * ppp;
                            let bw_f = (bw as f32).max(1.0);
                            let bh_f = (bh as f32).max(1.0);
                            let u0 = ((phys_x - bx as f32) / bw_f).clamp(0.0, 1.0);
                            let v0 = ((phys_y - by as f32) / bh_f).clamp(0.0, 1.0);
                            let u1 = ((phys_x + phys_w - bx as f32) / bw_f).clamp(0.0, 1.0);
                            let v1 = ((phys_y + phys_h - by as f32) / bh_f).clamp(0.0, 1.0);
                            glass_uv_arg = Some((
                                tex,
                                Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u1, v1)),
                            ));
                        }
                    } else if self.glass_backdrop_tex.is_some() || self.glass_backdrop_rect.is_some()
                    {
                        self.glass_backdrop_tex = None;
                        self.glass_backdrop_rect = None;
                        while self.glass_res_rx.try_recv().is_ok() {}
                    }

                    pal.paint_shell(
                        ui.painter(),
                        shell_rect,
                        st.config.shape,
                        st.config.theme,
                        eased,
                        album_blur_tex.as_ref().map(|t| (t, blur_strength)),
                        glass_uv_arg,
                    );

                    // Overlapping cross-fade (0.0..0.38 compact, 0.22..1.0 expanded -> ZERO blank frame!)
                    // Expanded body is laid out at final `expanded_w` and clipped to `shell_rect` so
                    // columns never reflow or jitter while the shell is growing.
                    let clip = shell_rect.shrink(1.0);
                    if eased < 0.38 {
                        let compact_rect = shell_rect.shrink2(Vec2::new(9.0, 2.0));
                        let alpha = ((0.38 - eased) / 0.38).clamp(0.0, 1.0);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(compact_rect), |ui| {
                            ui.set_clip_rect(clip);
                            ui.set_opacity(alpha);
                            let consumed = compact::draw_compact_bar(
                                ui,
                                &mut st,
                                &pal,
                                self.album_tex.as_ref(),
                                time_secs,
                            );
                            if consumed {
                                // Toast Dismiss / Snooze button consumed the click — don't expand!
                                self.expanded = false;
                                self.collapse_wait_pointer_leave = true;
                            }
                        });
                    }
                    if eased > 0.22 {
                        let final_rect = Rect::from_min_max(
                            Pos2::new(cx - expanded_w * 0.5 + 14.0, shell_rect.min.y + 10.0),
                            Pos2::new(
                                cx + expanded_w * 0.5 - 14.0,
                                shell_rect.min.y + self.panel_h_pos - 14.0,
                            ),
                        );
                        let alpha = ((eased - 0.22) / 0.78).clamp(0.0, 1.0);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(final_rect), |ui| {
                            ui.set_clip_rect(clip);
                            ui.set_opacity(alpha);
                            self.draw_expanded_body(ui, &mut st, &pal, hovered_files);
                        });
                    }

                    // Floating status pill cleanly overlaid inside bottom of shell (never leaks!)
                    if eased > 0.85 {
                        if let Some((msg, _)) = &st.status_message {
                            let short: String = msg.chars().take(36).collect();
                            let font = egui::FontId::proportional(10.0);
                            let galley = ui.painter().layout_no_wrap(short.clone(), font.clone(), pal.text_primary);
                            let pill_size = galley.size() + Vec2::new(16.0, 6.0);
                            let pill_rect = Rect::from_center_size(
                                Pos2::new(shell_rect.center().x, shell_rect.max.y - 16.0),
                                pill_size,
                            );
                            let pill_bg = if pal.is_light {
                                pal.surface
                            } else {
                                Color32::from_rgba_unmultiplied(18, 18, 22, 238)
                            };
                            ui.painter().rect_filled(
                                pill_rect,
                                egui::CornerRadius::same(9),
                                pill_bg,
                            );
                            ui.painter().text(
                                pill_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                short,
                                font,
                                pal.accent,
                            );
                        }
                    }
                });
        }

        // Render the dedicated native Settings window when open
        self.settings_win.show(ctx, &self.state, self.monitor);

        if is_animating {
            // Full native VSync / GPU frame pacing during morph animation
            ctx.request_repaint();
        } else if need_media_repaint {
            ctx.request_repaint_after(Duration::from_millis(66));
        } else {
            ctx.request_repaint_after(Duration::from_millis(800));
        }
    }
}

impl SkarApp {
    fn draw_expanded_body(
        &mut self,
        ui: &mut egui::Ui,
        st: &mut crate::state::SharedState,
        pal: &ThemePalette,
        hovered_files: bool,
    ) {
        // Keep active_tab on an enabled tab if the user disabled the current one in Settings
        let has_any_tab = if st.config.enabled_tabs.is_enabled(self.active_tab) {
            true
        } else if let Some(first) = st.config.enabled_tabs.first_enabled() {
            self.active_tab = first;
            true
        } else {
            false
        };

        // Top Icon-Only Segmented Bar (hide tab switcher icons when only 1 tab is enabled!)
        let show_tab_icons = st.config.enabled_tabs.enabled_count() > 1;
        let tab_spacing = if st.config.enabled_tabs.enabled_count() >= 9 {
            2.0
        } else {
            3.0
        };
        let agent_attention = st
            .agents
            .iter()
            .filter(|a| a.status == crate::services::agents::AgentStatus::NeedsAttention)
            .count();
        let agent_running = st
            .agents
            .iter()
            .filter(|a| a.status == crate::services::agents::AgentStatus::Running)
            .count();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tab_spacing;
            if show_tab_icons {
                for (tab, icon) in [
                    (HudTab::Media, icons::Icon::Music),
                    (HudTab::Shelf, icons::Icon::Folder),
                    (HudTab::Clipboard, icons::Icon::Clipboard),
                    (HudTab::Perf, icons::Icon::Activity),
                    (HudTab::Focus, icons::Icon::Timer),
                    (HudTab::Launcher, icons::Icon::Grid),
                    (HudTab::Downloads, icons::Icon::Download),
                    (HudTab::Agents, icons::Icon::Bot),
                    (HudTab::Notifications, icons::Icon::Bell),
                ] {
                    if !st.config.enabled_tabs.is_enabled(tab) {
                        continue;
                    }
                    let active = self.active_tab == tab;
                    let badge = match tab {
                        HudTab::Notifications => st.unread_notifications,
                        HudTab::Agents => {
                            if agent_attention > 0 {
                                agent_attention
                            } else {
                                agent_running
                            }
                        }
                        _ => 0,
                    };
                    if widgets::icon_tab(ui, icon, active, badge, tab.label(), pal).clicked() {
                        self.active_tab = tab;
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if widgets::icon_btn(
                    ui,
                    icons::Icon::ChevronUp,
                    22.0,
                    pal.surface,
                    pal.text_secondary,
                    "Collapse",
                )
                .clicked()
                {
                    st.config.pin_open = false;
                    self.expanded = false;
                    self.collapse_wait_pointer_leave = true;
                }

                let set_bg = if self.settings_win.open {
                    pal.accent_soft
                } else {
                    pal.surface
                };
                let set_fg = if self.settings_win.open {
                    if pal.is_light {
                        pal.accent
                    } else {
                        Color32::WHITE
                    }
                } else {
                    pal.text_secondary
                };
                if widgets::icon_btn(
                    ui,
                    icons::Icon::Sliders,
                    22.0,
                    set_bg,
                    set_fg,
                    "Settings",
                )
                .clicked()
                {
                    self.settings_win.open = !self.settings_win.open;
                }

                let pin_bg = if st.config.pin_open {
                    pal.accent_soft
                } else {
                    pal.surface
                };
                let pin_fg = if st.config.pin_open {
                    if pal.is_light {
                        pal.accent
                    } else {
                        Color32::WHITE
                    }
                } else {
                    pal.text_secondary
                };
                if widgets::icon_btn(
                    ui,
                    icons::Icon::Pin,
                    22.0,
                    pin_bg,
                    pin_fg,
                    if st.config.pin_open { "Unpin" } else { "Pin Open" },
                )
                .clicked()
                {
                    st.config.pin_open = !st.config.pin_open;
                    st.config.save();
                }

                let (mic_icon, mic_col) = if st.mic_call.mic_muted {
                    (icons::Icon::MicOff, pal.danger)
                } else {
                    (icons::Icon::Mic, pal.success)
                };
                if widgets::icon_btn(
                    ui,
                    mic_icon,
                    22.0,
                    Color32::from_rgba_unmultiplied(mic_col.r(), mic_col.g(), mic_col.b(), 30),
                    mic_col,
                    "Toggle Mic Mute (Ctrl+Alt+M)",
                )
                .clicked()
                {
                    let res = platform::toggle_mic_mute();
                    st.mic_call.mic_muted = res.unwrap_or(!st.mic_call.mic_muted);
                }

                if let Some(t_c) = st.weather.temp_c {
                    let temp_txt = if st.config.weather_fahrenheit {
                        format!("{:.0}°F", t_c * 9.0 / 5.0 + 32.0)
                    } else {
                        format!("{:.0}°C", t_c)
                    };
                    let tip = format!(
                        "{} · {}{}",
                        st.weather.city,
                        st.weather.condition,
                        st.weather
                            .humidity_pct
                            .map(|h| format!(" · {h}% humidity"))
                            .unwrap_or_default()
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(temp_txt)
                            .size(11.0)
                            .strong()
                            .color(pal.text_secondary),
                    )
                    .on_hover_text(tip);
                }
            });
        });

        ui.add_space(6.0);

        // Active Tab Body
        if !has_any_tab {
            ui.add_space(34.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("All tabs are hidden")
                        .size(12.5)
                        .strong()
                        .color(pal.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Re-enable tabs anytime in Settings → Tabs")
                        .size(10.5)
                        .color(pal.text_secondary),
                );
                ui.add_space(8.0);
                if widgets::pill_button(ui, "Open Settings", pal.surface_hover, pal.text_primary, pal)
                    .clicked()
                {
                    self.settings_win.open = true;
                }
            });
            return;
        }
        match self.active_tab {
            HudTab::Media => {
                media_tab::draw_media_tab(ui, st, &self.state, pal, self.album_tex.as_ref())
            }
            HudTab::Shelf => shelf_tab::draw_shelf_tab(ui, st, &self.state, pal, hovered_files),
            HudTab::Clipboard => {
                clipboard_tab::draw_clipboard_tab(ui, st, &mut self.clipboard_ui, pal)
            }
            HudTab::Perf => perf_tab::draw_perf_tab(ui, st, &mut self.perf_ui, pal),
            HudTab::Focus => focus_tab::draw_focus_tab(ui, st, &self.state, pal),
            HudTab::Launcher => {
                launcher_tab::draw_launcher_tab(ui, st, &mut self.launcher_ui, pal)
            }
            HudTab::Downloads => downloads_tab::draw_downloads_tab(ui, st, pal),
            HudTab::Agents => agents_tab::draw_agents_tab(ui, st, pal),
            HudTab::Notifications => notifications_tab::draw_notifications_tab(ui, st, pal),
            HudTab::Settings => settings_tab::draw_settings_tab(ui, st, pal),
        }
    }
}
