mod access;
pub mod agents_tab;
mod backdrop;
pub mod clipboard_tab;
pub mod compact;
mod compact_vertical;
pub mod controls_tab;
mod dashboard;
pub mod downloads_tab;
pub mod icons;
mod command_palette;
pub mod media_tab;
mod mirrors;
pub mod notifications_tab;
pub mod placement;
pub mod recording_tab;
#[allow(dead_code)]
pub mod settings_tab;
pub mod settings_window;
mod screen_search;
#[cfg(any(windows, target_os = "linux"))]
mod switcher;
pub mod shelf_tab;
pub mod widgets;

#[cfg(target_os = "linux")]
pub use mirrors::bar_titles;

use crate::config::{AppConfig, DisplayMode, HudPlacement, HudShape, ThemeKind};
use crate::platform::{self, MonitorGeometry, MonitorInfo, PlaybackStatus};
use crate::state::{AppStateHandle, HudTab};
use crate::theme::ThemePalette;
use egui::{Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2, ViewportCommand};
use crate::i18n::t;
use std::time::{Duration, Instant};

pub const WINDOW_TITLE: &str = "Skar";
const EXPANDED_WIDTH: f32 = 432.0;
const MAX_EXPANDED_HEIGHT: f32 = dashboard::PANEL_HEIGHT;
/// The window keeps this size while the HUD opens and closes; everything around the shell is
/// transparent and click-through. It has room for the notch's ears, the island's margin and
/// the spring's overshoot.
pub const WINDOW_CANVAS_SIZE: Vec2 = Vec2::new(EXPANDED_WIDTH + 64.0, MAX_EXPANDED_HEIGHT + 64.0);

/// Where the window opens, before its scale is known: size in points and position in pixels.
pub fn initial_window(config: &AppConfig) -> (Vec2, Pos2) {
    if platform::is_wayland_session() {
        return (Vec2::new(232.0, 44.0), Pos2::ZERO);
    }
    let monitor = platform::pick_monitor(
        &config.display_mode,
        &platform::list_monitors(),
        platform::get_cursor_pos(),
    );
    let area = hud_area(monitor, config.placement);
    let (x, y) = placement::window_origin(area, config.placement, mirrors::canvas_pixels(1.0));
    (WINDOW_CANVAS_SIZE, Pos2::new(x as f32, y as f32))
}

fn hud_area(monitor: MonitorGeometry, placement: HudPlacement) -> MonitorGeometry {
    if placement == HudPlacement::Top {
        monitor
    } else {
        placement::area(monitor, platform::work_area(monitor))
    }
}

/// Whether another program owns Alt+Tab, so Skar's switcher cannot take it.
#[cfg(target_os = "linux")]
pub fn switcher_busy_shortcut() -> Option<&'static str> {
    switcher::busy_shortcut()
}

pub struct SkarApp {
    state: AppStateHandle,
    active_tab: HudTab,
    monitor: MonitorGeometry,
    monitors: Vec<MonitorInfo>,
    /// Where the HUD may go on its monitor, for the monitor and placement it was measured for.
    area: (MonitorGeometry, MonitorGeometry, HudPlacement),
    mirrors: mirrors::Mirrors,
    /// Where the HUD may go on the other monitors, for the placement it was measured with.
    other_areas: (HudPlacement, Vec<(platform::MonitorGeometry, platform::MonitorGeometry)>),
    /// Wayland can't place, clip or anchor windows, so there the window resizes instead.
    wayland: bool,
    last_monitor_refresh_at: Instant,
    last_follow_cursor_poll_at: Instant,
    follow_cursor_candidate: Option<(MonitorGeometry, Instant)>,
    pending_click_open: Option<Instant>,
    access: access::Watcher,
    passthrough: bool,
    expanded: bool,
    spring_pos: f32,
    spring_vel: f32,
    panel_h_pos: f32,
    panel_h_vel: f32,
    compact_size: Vec2,
    compact_vel: Vec2,
    last_applied_palette: Option<ThemePalette>,
    ambient_primary: [f32; 3],
    ambient_secondary: [f32; 3],
    ambient_strength: f32,
    album_tex: Option<TextureHandle>,
    album_blur_tex: Option<TextureHandle>,
    album_tex_rev: u64,
    glass_backdrop: backdrop::Backdrop,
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
    last_wall_time: std::time::SystemTime,
    restore_after: Option<Instant>,
    fps_smooth: f32,
    last_window_rect: Option<(f32, f32, f32, f32, f32)>,
    /// Last visibility sent to the window. Every viewport command forces an immediate
    /// repaint in egui, so it is only sent on change; sending it each frame kept the HUD
    /// redrawing ~40 times a second while idle.
    last_visible: Option<bool>,
    last_window_clip: Option<([i32; 4], [i32; 4])>,
    last_shell_rect: Option<Rect>,
    window_configured_once: bool,
    startup_frames: u32,
    clipboard_ui: clipboard_tab::ClipboardUiState,
    controls_ui: controls_tab::ControlsUiState,
    dashboard_ui: dashboard::DashboardUi,
    commands: command_palette::Palette,
    settings_win: settings_window::SettingsWindowState,
    search_screen: screen_search::SearchScreen,
    capture_key: ShortcutBinding,
    mic_key: ShortcutBinding,
    last_capture_options: Option<(bool, String, bool)>,
    #[cfg(any(windows, target_os = "linux"))]
    switcher: Option<switcher::Switcher>,
    body_tab: HudTab,
    tab_changed_at: Instant,
    last_drop_rects: Option<(Rect, Rect)>,
    last_drop_target: Option<shelf_tab::DropTarget>,
}

/// Extra notch height while the volume/brightness pop-up is showing.
const OSD_DROP: f32 = 16.0;

/// Keeps a recorded global shortcut registered.
#[derive(Default)]
struct ShortcutBinding {
    bound: Option<crate::commands::hotkey::Hotkey>,
    tried: Option<(crate::commands::hotkey::Hotkey, Instant)>,
}

#[cfg(any(windows, target_os = "linux"))]
impl ShortcutBinding {
    /// Registers `key` if it changed. Returns whether another app owns it, once that's known.
    fn update(
        &mut self,
        (key, busy): (crate::commands::hotkey::Hotkey, bool),
        bind: impl FnOnce(crate::commands::hotkey::Hotkey) -> Option<bool>,
    ) -> Option<bool> {
        let wait = if self.bound != Some(key) {
            // Not possible yet, for example because the tray window isn't open.
            Duration::from_millis(250)
        } else if busy {
            // Freeing it in the desktop's settings is enough.
            Duration::from_secs(5)
        } else {
            return None;
        };
        if self.tried.is_some_and(|(last, at)| last == key && at.elapsed() < wait) {
            return None;
        }
        self.tried = Some((key, Instant::now()));
        let ok = bind(key)?;
        self.bound = Some(key);
        Some(!ok)
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn notify_taken(
    st: &mut crate::state::SharedState,
    title: &str,
    key: crate::commands::hotkey::Hotkey,
    page: &str,
) {
    st.push_notification(
        title,
        format!("{} is taken", key.label()),
        format!("Another app or your desktop uses this key. Remove it there, or pick another shortcut in Settings → {page}."),
        false,
        false,
    );
}

impl SkarApp {
    pub fn new(state: AppStateHandle, ctx: &egui::Context) -> Self {
        crate::services::set_ui_context(ctx.clone());
        let monitors = platform::list_monitors();
        let (display_mode, placement) = state
            .lock()
            .map(|s| (s.config.display_mode.clone(), s.config.placement))
            .unwrap_or_default();
        let settings_win = state
            .lock()
            .map(|s| settings_window::SettingsWindowState::new(&s.config))
            .unwrap_or_default();
        let monitor = platform::pick_monitor(&display_mode, &monitors, platform::get_cursor_pos());
        let now = Instant::now();
        Self {
            state,
            active_tab: HudTab::Media,
            monitor,
            monitors,
            area: (monitor, hud_area(monitor, placement), placement),
            mirrors: Default::default(),
            other_areas: Default::default(),
            wayland: platform::is_wayland_session(),
            last_monitor_refresh_at: now,
            last_follow_cursor_poll_at: now,
            follow_cursor_candidate: None,
            pending_click_open: None,
            access: access::Watcher::new(ctx.clone()),
            passthrough: false,
            expanded: false,
            spring_pos: 0.0,
            spring_vel: 0.0,
            panel_h_pos: 174.0,
            panel_h_vel: 0.0,
            compact_size: Vec2::new(200.0, 28.0),
            compact_vel: Vec2::ZERO,
            last_applied_palette: None,
            ambient_primary: [10.0, 132.0, 255.0],
            ambient_secondary: [94.0, 92.0, 230.0],
            ambient_strength: 0.0,
            album_tex: None,
            album_blur_tex: None,
            album_tex_rev: 0,
            glass_backdrop: backdrop::Backdrop::new(ctx.clone()),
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
            last_wall_time: std::time::SystemTime::now(),
            restore_after: None,
            fps_smooth: 60.0,
            last_window_rect: None,
            last_visible: None,
            last_window_clip: None,
            last_shell_rect: None,
            window_configured_once: false,
            startup_frames: 0,
            clipboard_ui: clipboard_tab::ClipboardUiState::default(),
            controls_ui: controls_tab::ControlsUiState::default(),
            dashboard_ui: dashboard::DashboardUi::default(),
            commands: Default::default(),
            settings_win,
            search_screen: screen_search::SearchScreen::default(),
            capture_key: Default::default(),
            mic_key: Default::default(),
            last_capture_options: None,
            #[cfg(any(windows, target_os = "linux"))]
            switcher: None,
            body_tab: HudTab::Media,
            tab_changed_at: Instant::now(),
            last_drop_rects: None,
            last_drop_target: None,
        }
    }
}

impl eframe::App for SkarApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::services::recorder::finish_before_exit();
        crate::services::system_controls::stop_keep_awake();
        crate::services::system_controls::release_system_osd(&self.state);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparent outer frame so the Notch / Floating Island pill floats seamlessly
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        {
            let (capture_key, mic_key, save_without_asking, folder, light, mut requested) = {
                let mut st = self
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                (
                    (st.config.capture_shortcut, st.capture_shortcut_busy),
                    (st.config.mic_shortcut, st.mic_shortcut_busy),
                    st.config.capture_save_without_asking,
                    st.config.capture_folder.clone(),
                    st.config.settings_light_mode,
                    std::mem::take(&mut st.capture_requested),
                )
            };
            let opts_key = (save_without_asking, folder.clone(), light);
            if self.last_capture_options.as_ref() != Some(&opts_key) {
                self.search_screen.set_options(screen_search::CaptureOptions {
                    save_without_asking,
                    folder: (!folder.is_empty()).then(|| std::path::PathBuf::from(&folder)),
                    light,
                });
                self.last_capture_options = Some(opts_key);
            }
            #[cfg(any(windows, target_os = "linux"))]
            {
                use crate::commands::desktop;
                let capture = self
                    .capture_key
                    .update(capture_key, |key| desktop::bind_capture(ctx, key));
                let mic = self.mic_key.update(mic_key, |key| desktop::bind_mic(ctx, key));
                if capture.is_some() || mic.is_some() {
                    if let Ok(mut st) = self.state.lock() {
                        if let Some(busy) = capture {
                            st.capture_shortcut_busy = busy;
                            if busy && !capture_key.1 {
                                notify_taken(&mut st, "Screen Capture", capture_key.0, "Capture & recording");
                            }
                        }
                        if let Some(busy) = mic {
                            st.mic_shortcut_busy = busy;
                            if busy && !mic_key.1 {
                                notify_taken(&mut st, "Microphone", mic_key.0, "Controls");
                            }
                        }
                    }
                }
                requested |= crate::commands::desktop::capture_requested();
            }
            if requested {
                if let Err(error) = self.search_screen.start(ctx) {
                    if let Ok(mut st) = self.state.lock() {
                        st.set_status(error);
                    }
                }
            }
        }
        self.search_screen.show(ctx);
        if let Some(msg) = self.search_screen.take_last_message() {
            if let Ok(mut st) = self.state.lock() {
                st.set_status(msg);
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        {
            let (style, reduced) = {
                let st = self.state.lock().unwrap_or_else(|p| p.into_inner());
                (st.config.alt_tab, st.config.reduce_motion)
            };
            // Leave the keyboard hook and preview workers uninitialized until opt-in.
            if style != crate::config::SwitchStyle::Windows || self.switcher.is_some() {
                self.switcher
                    .get_or_insert_with(|| switcher::Switcher::new(ctx))
                    .update(ctx, style, reduced);
            }
        }
        let now = Instant::now();
        // Linux monotonic time can stop during suspend. Use wall time too, and
        // reapply once more after the compositor has had time to come back.
        let wall = std::time::SystemTime::now();
        let gap = wall.duration_since(self.last_wall_time).unwrap_or_default();
        self.last_wall_time = wall;
        if gap >= Duration::from_secs(3) || self.restore_after.is_some_and(|at| now >= at) {
            self.restore_after = (gap >= Duration::from_secs(3)).then(|| now + Duration::from_secs(1));
            self.window_configured_once = false;
            self.last_window_clip = None;
            self.last_window_rect = None;
            self.commands.invalidate_clip();
            self.mirrors.invalidate_windows();
            ctx.request_repaint();
        }
        let dt = now.duration_since(self.last_frame_at).as_secs_f32().clamp(0.001, 0.25);
        self.last_frame_at = now;
        let inst_fps = (1.0 / dt).clamp(1.0, 240.0);
        self.fps_smooth = self.fps_smooth * 0.88 + inst_fps * 0.12;
        self.startup_frames = self.startup_frames.saturating_add(1);

        let layout_refreshed =
            now.duration_since(self.last_monitor_refresh_at) >= Duration::from_secs(2);
        if layout_refreshed {
            self.last_monitor_refresh_at = now;
            self.monitors = platform::list_monitors();
        }
        let audit_position = now.duration_since(self.last_center_check_at) >= Duration::from_millis(400);
        if audit_position {
            self.last_center_check_at = now;
        }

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
        let mut pointer_in_shell = if self.expanded {
            hover_pos.is_some()
        } else {
            match (hover_pos, self.last_shell_rect) {
                (Some(pos), Some(rect)) => rect.expand(8.0).contains(pos),
                (Some(_), None) => true,
                _ => false,
            }
        };
        let (clicked, double_clicked) = ctx.input(|i| {
            (
                i.pointer.any_click(),
                i.pointer.button_double_clicked(egui::PointerButton::Primary),
            )
        });

        let mut should_close = false;
        let mut is_animating = false;
        let mut need_media_repaint = false;
        let mut compact_h = 28.0f32;
        // The notch grows a little while the volume/brightness pop-up is showing.
        let mut osd_drop = 0.0f32;
        let expanded_w = EXPANDED_WIDTH;
        let target_panel_h = match self.active_tab {
            HudTab::Media => 200.0f32,
            HudTab::Controls => 206.0f32,
            HudTab::Shelf => 196.0f32,
            HudTab::Clipboard => 212.0f32,
            HudTab::Widgets => dashboard::PANEL_HEIGHT,
            HudTab::Downloads => 208.0f32,
            HudTab::Recording => recording_tab::PANEL_HEIGHT,
            HudTab::Agents => 242.0f32,
            HudTab::Notifications => 212.0f32,
            HudTab::Settings => 196.0f32,
        };
        let max_expanded_h = MAX_EXPANDED_HEIGHT;
        let mut shape = HudShape::Notch;
        let mut placement = HudPlacement::Top;
        let mut gap = 0.0f32;
        let mut upright = false;
        let mut target_size = self.compact_size;
        let mut mirror_targets = Vec::new();
        let mut visible = true;
        let mut mode = access::Mode::Normal;
        let mut bar_length = 200.0f32;
        let mut configure_args = None;
        let mut always_on_top_pref = true;
        #[cfg(not(target_os = "windows"))]
        let mut current_theme = ThemeKind::Black;

        if let Ok(mut st) = self.state.lock() {
            self.dashboard_ui.poll(ctx, &mut st.config);
            if std::mem::take(&mut st.calendar_requested) {
                self.active_tab = HudTab::Widgets;
                self.dashboard_ui.open_month();
            } else if !self.expanded
                && self.pending_click_open.is_none()
                && self.spring_pos < 0.05
            {
                self.dashboard_ui.close_month();
            }
            always_on_top_pref = st.config.fullscreen_overlay_mode;
            #[cfg(not(target_os = "windows"))]
            {
                current_theme = st.config.theme;
            }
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

            let display_mode = st.config.display_mode.clone();
            match &display_mode {
                DisplayMode::Primary | DisplayMode::Named(_) => {
                    self.follow_cursor_candidate = None;
                    let target = platform::pick_monitor(&display_mode, &self.monitors, None);
                    if target != self.monitor {
                        self.monitor = target;
                    }
                }
                DisplayMode::All => {
                    self.follow_cursor_candidate = None;
                    if let Some(monitor) = self.mirrors.pointed_at() {
                        // Hand the HUD over closed; it opens under the pointer as usual.
                        self.monitor = monitor;
                        self.expanded = false;
                        self.spring_pos = 0.0;
                        self.spring_vel = 0.0;
                        self.hover_entered_at = None;
                        self.pending_click_open = None;
                        self.collapse_wait_pointer_leave = false;
                    }
                    if !self.monitors.iter().any(|m| m.geometry == self.monitor) {
                        self.monitor =
                            platform::pick_monitor(&DisplayMode::Primary, &self.monitors, None);
                    }
                }
                DisplayMode::FollowCursor => {
                    let current_still_present =
                        self.monitors.iter().any(|m| m.geometry == self.monitor);
                    if !current_still_present {
                        self.monitor = platform::pick_monitor(
                            &display_mode,
                            &self.monitors,
                            platform::get_cursor_pos(),
                        );
                        self.follow_cursor_candidate = None;
                    } else if !self.expanded && !st.config.pin_open {
                        if now.duration_since(self.last_follow_cursor_poll_at)
                            >= Duration::from_millis(100)
                        {
                            self.last_follow_cursor_poll_at = now;
                            let target = platform::pick_monitor(
                                &display_mode,
                                &self.monitors,
                                platform::get_cursor_pos(),
                            );
                            if target == self.monitor {
                                self.follow_cursor_candidate = None;
                            } else {
                                match self.follow_cursor_candidate {
                                    Some((cand, since)) if cand == target => {
                                        if now.duration_since(since) >= Duration::from_millis(400) {
                                            self.monitor = target;
                                            self.follow_cursor_candidate = None;
                                        }
                                    }
                                    _ => {
                                        self.follow_cursor_candidate = Some((target, now));
                                    }
                                }
                            }
                        }
                    } else {
                        self.follow_cursor_candidate = None;
                    }
                }
            }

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
                let target = if st.config.enabled_tabs.shelf {
                    let pointer = shelf_tab::cursor_pos_in_window(ctx);
                    match (self.last_drop_rects, pointer) {
                        (Some((shelf_rect, phone_rect)), Some(pos)) => {
                            shelf_tab::pick_drop_target(shelf_rect, phone_rect, Some(pos))
                        }
                        _ => self.last_drop_target.unwrap_or(shelf_tab::DropTarget::Shelf),
                    }
                } else {
                    shelf_tab::DropTarget::Shelf
                };
                shelf_tab::add_paths_to_shelf(&mut st, dropped_paths);
                if target == shelf_tab::DropTarget::Phone && !st.wifi_share.running {
                    let sh = self.state.clone();
                    std::thread::spawn(move || crate::services::wifi_share::start_wifi_server(sh));
                }
                if st.config.enabled_tabs.shelf {
                    self.active_tab = HudTab::Shelf;
                }
                self.expanded = true;
                self.last_hovered_at = Some(now);
                st.set_status(if target == shelf_tab::DropTarget::Phone {
                    "Sharing file(s) with phone"
                } else {
                    "Added file(s) to shelf"
                });
                self.last_drop_rects = None;
                self.last_drop_target = None;
            }
            if !hovered_files {
                self.last_drop_rects = None;
                self.last_drop_target = None;
            }

            let scale = ctx.pixels_per_point().max(0.5);
            shape = st.config.shape;
            placement = if self.wayland { HudPlacement::Top } else { st.config.placement };
            gap = placement::edge_gap(shape, st.config.top_offset_px);
            if layout_refreshed || (self.monitor, placement) != (self.area.0, self.area.2) {
                self.area = (self.monitor, hud_area(self.monitor, placement), placement);
            }
            let area = self.area.1;
            bar_length = st
                .config
                .browser_bar_length
                .clamp(*access::LENGTH.start(), *access::LENGTH.end());
            if placement.is_vertical() {
                bar_length = bar_length.min(WINDOW_CANVAS_SIZE.y - 24.0);
            }
            let zone = access::bar_zone(area, placement, bar_length, scale);
            let mut zones = vec![zone];
            let mut screens = vec![(self.monitor.x, self.monitor.y)];
            if layout_refreshed || self.other_areas.0 != placement {
                self.other_areas = (placement, Vec::new());
            }
            if display_mode == DisplayMode::All && !self.wayland {
                for other in self.monitors.iter().filter(|m| m.geometry != self.monitor) {
                    // Cloned displays share one place and need one bar.
                    if mirror_targets.iter().any(|t: &mirrors::Target| t.monitor == other.geometry) {
                        continue;
                    }
                    let known = self.other_areas.1.iter().find(|(m, _)| *m == other.geometry);
                    let area = known.map(|(_, area)| *area).unwrap_or_else(|| {
                        let area = hud_area(other.geometry, placement);
                        self.other_areas.1.push((other.geometry, area));
                        area
                    });
                    let scale = self.mirrors.scale(mirror_targets.len()).unwrap_or(scale);
                    zones.push(access::bar_zone(area, placement, bar_length, scale));
                    screens.push((other.geometry.x, other.geometry.y));
                    mirror_targets.push(mirrors::Target {
                        monitor: other.geometry,
                        area,
                        mode: access::Mode::Normal,
                    });
                }
            }
            let seconds = st.config.browser_hover_seconds.clamp(*access::DELAY.start(), *access::DELAY.end());
            let dwell = Duration::from_millis((seconds * 1000.0).round() as u64);
            let browser = st.config.browser_auto_hide && !st.config.pin_open;
            let key = st.config.hide_function_key;
            let modes = self.access.modes((visible && always_on_top_pref && (browser || key != 0))
                .then_some(access::Options { key, browser, zones, screens, dwell }));
            let mut modes = modes.into_iter();
            mode = modes.next().unwrap_or_default();
            for (target, mode) in mirror_targets.iter_mut().zip(modes) {
                target.mode = mode;
            }

            // Global cursor screen-edge hover detection when Always on Top is disabled:
            // hovering over the notch's usual place temporarily raises & opens it!
            // Restoring hit testing need not generate a pointer event until the mouse moves.
            pointer_in_shell |= mode == access::Mode::Reveal
                && platform::get_cursor_pos()
                    .is_some_and(|(x, y)| zone.contains(Pos2::new(x as f32, y as f32)));
            if !st.config.fullscreen_overlay_mode
                && !self.expanded
                && now.duration_since(self.last_global_cursor_at) >= Duration::from_millis(90)
            {
                self.last_global_cursor_at = now;
                if let Some((cx, cy)) = platform::get_cursor_pos() {
                    let canvas = Rect::from_min_size(Pos2::ZERO, WINDOW_CANVAS_SIZE);
                    let bar = placement::shell_rect(canvas, placement, self.compact_size, gap);
                    let (x, y) = placement::window_origin(
                        area,
                        placement,
                        mirrors::canvas_pixels(scale),
                    );
                    let pointer = Pos2::new((cx - x) as f32 / scale, (cy - y) as f32 / scale);
                    if bar.expand(8.0).contains(pointer)
                    {
                        pointer_in_shell = true;
                        if !self.temp_raised_for_hover {
                            self.temp_raised_for_hover = true;
                            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(
                                egui::WindowLevel::AlwaysOnTop,
                            ));
                            #[cfg(not(target_os = "windows"))]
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
            let allow_hover_expand = st.config.hover_expand && !st.config.open_on_click_only;
            let hover_dwell = Duration::from_millis(st.config.hover_delay_ms.min(1000) as u64);
            if !pointer_in_shell && !hovered_files {
                self.collapse_wait_pointer_leave = false;
                self.hover_entered_at = None;
                self.pending_click_open = None;
            }
            if matches!(mode, access::Mode::Hidden | access::Mode::Strip) {
                self.expanded = false;
                self.hover_entered_at = None;
                self.last_hovered_at = None;
                self.collapse_wait_pointer_leave = false;
                self.pending_click_open = None;
            } else if mode == access::Mode::Reveal && !self.expanded {
                self.expanded = true;
                self.last_hovered_at = Some(now);
                self.last_state_flip_at = now;
                self.pending_click_open = None;
            } else if pin_just_disabled {
                // Immediately collapse when the user turns off Pin Expanded (from Settings or top bar)
                self.expanded = false;
                self.collapse_wait_pointer_leave = true;
                self.last_state_flip_at = now;
                self.pending_click_open = None;
                ctx.memory_mut(|m| {
                    if let Some(fid) = m.focused() {
                        m.surrender_focus(fid);
                    }
                });
            } else if pointer_in_shell || hovered_files {
                self.last_hovered_at = Some(now);
                let entered = *self.hover_entered_at.get_or_insert(now);
                if hovered_files {
                    self.collapse_wait_pointer_leave = false;
                    self.pending_click_open = None;
                    if !self.expanded {
                        self.expanded = true;
                        self.last_state_flip_at = now;
                    }
                } else if double_clicked
                    && st.config.double_click_hides
                    && !self.expanded
                    && self.spring_pos < 0.22
                {
                    self.pending_click_open = None;
                    self.expanded = false;
                    self.spring_pos = 0.0;
                    self.spring_vel = 0.0;
                    self.hover_entered_at = None;
                    self.last_hovered_at = None;
                    self.collapse_wait_pointer_leave = true;
                    st.hud_visible = false;
                    visible = false;
                } else if clicked && !self.expanded {
                    if st.config.double_click_hides {
                        self.pending_click_open.get_or_insert(now);
                    } else {
                        self.collapse_wait_pointer_leave = false;
                        self.expanded = true;
                        self.last_state_flip_at = now;
                    }
                } else if self
                    .pending_click_open
                    .is_some_and(|t| now.duration_since(t) >= Duration::from_millis(240))
                {
                    self.pending_click_open = None;
                    self.collapse_wait_pointer_leave = false;
                    if !self.expanded {
                        self.expanded = true;
                        self.last_state_flip_at = now;
                    }
                } else if can_flip
                    && allow_hover_expand
                    && !self.collapse_wait_pointer_leave
                    && !self.expanded
                    && now.duration_since(entered) >= hover_dwell
                {
                    self.pending_click_open = None;
                    self.expanded = true;
                    self.last_state_flip_at = now;
                }
                if hovered_files && st.config.enabled_tabs.shelf {
                    self.active_tab = HudTab::Shelf;
                }
                if !self.expanded
                    && ((allow_hover_expand && !self.collapse_wait_pointer_leave)
                        || self.pending_click_open.is_some())
                {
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

            if mode == access::Mode::Reveal && !self.expanded {
                self.access.collapse();
                mode = access::Mode::Strip;
            }
            if matches!(mode, access::Mode::Hidden | access::Mode::Strip) {
                self.spring_pos = 0.0;
                self.spring_vel = 0.0;
            }

            // Exact NotchPixel damped springs (substepped <= 8ms so dropped frames never stretch morph!)
            let target_anim = if self.expanded { 1.0f32 } else { 0.0f32 };
            let (stiffness, damping) = if self.expanded {
                (223.8f32, 23.94f32)
            } else {
                (195.0f32, 27.93f32)
            };
            let mut rem_dt = dt.min(0.05);
            if st.config.reduce_motion {
                self.spring_pos = target_anim;
                self.spring_vel = 0.0;
                self.panel_h_pos = target_panel_h;
                self.panel_h_vel = 0.0;
                rem_dt = 0.0;
            }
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

            if !st.config.osd_enabled {
                st.controls.osd = None;
            } else if let Some(osd) = st.controls.osd {
                let left = crate::state::ControlsOsd::VISIBLE_SECS - osd.age(now);
                if left <= 0.0 {
                    st.controls.osd = None;
                } else {
                    if st.config.reduce_motion {
                        osd_drop = OSD_DROP;
                        ctx.request_repaint_after(Duration::from_secs_f32(left.max(0.01)));
                    } else {
                        osd_drop = OSD_DROP * osd.eased(now);
                        if osd.is_animating(now) {
                            is_animating = true;
                        } else {
                            ctx.request_repaint_after(Duration::from_secs_f32(osd.closes_in(now)));
                        }
                    }
                }
            }

            let compact_w = if st.controls.osd.is_some() {
                st.config.compact_width_px.clamp(150.0, 360.0).max(260.0)
            } else if st.active_toast.is_some() {
                316.0
            } else {
                let playing_now =
                    st.media.has_track() && st.media.status == PlaybackStatus::Playing;
                let base_idle = st.config.compact_width_px.clamp(150.0, 360.0);
                let mut w: f32 = if playing_now {
                    // Lyrics need room for a few words.
                    let lyrics = st.config.compact_media_text == crate::config::MediaText::Lyrics;
                    base_idle.max(if lyrics { 260.0 } else { 216.0 })
                } else {
                    base_idle
                };
                if st.config.show_perf_strip_in_compact {
                    w += 224.0;
                }
                if st.focus.running {
                    w += 54.0;
                }
                if st.countdown.running() {
                    w += 54.0;
                }
                if st.recording.active() {
                    w += 62.0;
                }
                if st.mic_call.call_active {
                    w += 62.0;
                } else if st.mic_call.mic_muted {
                    w += 18.0;
                }
                if compact::has_unread_notifications(&st) {
                    w += 12.0;
                }
                // Always stay narrower than expanded_w (432) so expanding NEVER shrinks the pill!
                w.min(expanded_w - 24.0)
            };
            upright = placement.is_vertical()
                && (st.controls.osd.is_some() || st.active_toast.is_none());
            target_size = if upright {
                Vec2::new(compact_h.max(compact_vertical::MIN_WIDTH), compact_vertical::length(&st))
            } else {
                Vec2::new(compact_w, compact_h)
            };
            if upright {
                osd_drop = 0.0;
            }

            // Spring the size smoothly so toasts / live activities morph instead of snapping!
            let cw_dt = dt.min(0.033);
            if !st.config.reduce_motion {
                let accel = (target_size - self.compact_size) * 280.0 - self.compact_vel * 34.0;
                self.compact_vel += accel * cw_dt;
                self.compact_size += self.compact_vel * cw_dt;
            }
            let left = (target_size - self.compact_size).abs().max_elem();
            if st.config.reduce_motion || (left < 0.4 && self.compact_vel.abs().max_elem() < 0.8) {
                self.compact_size = target_size;
                self.compact_vel = Vec2::ZERO;
            } else if !self.expanded || !mirror_targets.is_empty() {
                is_animating = true;
            }

            let window_ready = cfg!(target_os = "windows") || self.startup_frames >= 6;
            if st.style_dirty || (!self.window_configured_once && window_ready) {
                st.style_dirty = false;
                self.window_configured_once = true;
                configure_args = Some((
                    st.config.theme,
                    st.config.shape,
                    st.config.fullscreen_overlay_mode,
                ));
            }

            if st.media.status == PlaybackStatus::Playing
                || st.focus.running
                || st.countdown.running()
                || st.recording.active()
                || st.mic_call.call_active
            {
                need_media_repaint = true;
            }
        }

        if should_close {
            crate::services::wifi_share::stop_wifi_server(&self.state);
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        if self.commands.show(ctx, &self.state, self.monitor) {
            self.settings_win.open_commands();
            if let Ok(mut st) = self.state.lock() { st.hud_visible = true; }
        }
        if self.last_visible != Some(visible) {
            self.last_visible = Some(visible);
            ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
        }
        if !visible {
            // Settings lives in its own viewport and must stay usable while the HUD is hidden.
            self.mirrors.clear();
            self.settings_win.show(ctx, &self.state, self.monitor);
        if self.settings_win.open {
            // Settings sets its own colors, and all windows share them.
            self.last_applied_palette = None;
        }
            ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }

        let passthrough = matches!(mode, access::Mode::Hidden | access::Mode::Strip);
        if self.passthrough != passthrough {
            #[cfg(target_os = "windows")]
            if platform::windows::set_click_through(WINDOW_TITLE, passthrough) {
                self.passthrough = passthrough;
            } else {
                ctx.request_repaint();
            }
            #[cfg(not(target_os = "windows"))]
            {
                self.passthrough = passthrough;
                // On X11 the window's input shape already covers this.
                if self.wayland {
                    ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(passthrough));
                }
            }
        }

        let ear_pad = if shape == HudShape::Notch { 14.0 } else { 8.0 };
        let fully_collapsed = !self.expanded && self.spring_pos <= 0.002;
        // When Always on Top is disabled and we temporarily raised the HUD on hover,
        // tuck it cleanly back behind normal windows once collapsed!
        if fully_collapsed && self.temp_raised_for_hover && !always_on_top_pref && !pointer_in_shell
        {
            self.temp_raised_for_hover = false;
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            #[cfg(not(target_os = "windows"))]
            platform::configure_hud_window(WINDOW_TITLE, current_theme, shape, false);
        }
        let (win_w, win_h) = if !self.wayland {
            (WINDOW_CANVAS_SIZE.x, WINDOW_CANVAS_SIZE.y)
        } else {
            let settled = if fully_collapsed {
                now.duration_since(*self.collapse_settled_at.get_or_insert(now))
                    >= Duration::from_millis(160)
            } else {
                self.collapse_settled_at = None;
                false
            };
            if fully_collapsed && !settled {
                is_animating = true;
            }
            if settled {
                (
                    if mode == access::Mode::Strip {
                        target_size.x.max(bar_length) + ear_pad * 2.0
                    } else {
                        target_size.x + ear_pad * 2.0
                    }
                    .round(),
                    (compact_h + osd_drop + gap + 10.0).round(),
                )
            } else {
                (
                    (expanded_w + ear_pad * 2.0 + 12.0).round(),
                    (max_expanded_h + gap + 18.0).round(),
                )
            }
        };

        let ppp = ctx.pixels_per_point().max(0.5);
        let phys_size = ((win_w * ppp).round() as i32, (win_h * ppp).round() as i32);
        let (phys_x, phys_y) = placement::window_origin(self.area.1, placement, phys_size);
        let new_rect = (phys_x as f32, phys_y as f32, win_w, win_h, ppp);
        let resized = self.last_window_rect != Some(new_rect);
        if resized {
            #[cfg(not(target_os = "windows"))]
            if self.last_window_rect.is_none_or(|last| (last.2, last.3) != (win_w, win_h)) {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(win_w, win_h)));
            }
            self.last_window_rect = Some(new_rect);
        }
        let drifted = audit_position
            && !self.wayland
            && platform::get_window_outer_pos(WINDOW_TITLE)
                .is_some_and(|(x, y)| (phys_x - x).abs() > 2 || (phys_y - y).abs() > 2);
        if drifted || (resized && !self.wayland) {
            platform::set_window_bounds_atomic(
                WINDOW_TITLE,
                phys_x,
                phys_y,
                phys_size.0 as u32,
                phys_size.1 as u32,
            );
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
        let collapsed_size = self.compact_size + Vec2::new(0.0, osd_drop);
        let open_size = Vec2::new(expanded_w, self.panel_h_pos);
        let shell_size = collapsed_size + (open_size - collapsed_size) * eased;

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
        let edges = placement::Edges::of(placement, shape);
        let mut mirror_look = None;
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
                    let shell_rect = placement::shell_rect(avail, placement, shell_size, gap);
                    let strip_size = access::strip_size(placement, bar_length);
                    let strip = placement::shell_rect(avail, placement, strip_size, 0.0);
                    let strip_color = st.config.browser_bar_color
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or(pal.accent);
                    if !self.wayland {
                        // Follow the painted shell throughout the spring, so the empty part of
                        // the canvas never covers other windows. The clip applies before this
                        // frame is shown, so it also keeps the last frame's shell whole.
                        let shown = self.last_shell_rect.map_or(shell_rect, |r| r.union(shell_rect));
                        if shown != shell_rect {
                            // Tighten it again, even when nothing else needs a frame.
                            ctx.request_repaint();
                        }
                        let clip = mirrors::window_clip(mode, shown, strip, ppp, phys_size);
                        if self.last_window_clip != Some(clip) {
                            if platform::set_window_clip(WINDOW_TITLE, clip.0, clip.1) {
                                self.last_window_clip = Some(clip);
                            } else {
                                ctx.request_repaint_after(Duration::from_millis(50));
                            }
                        }
                    }
                    if !mirror_targets.is_empty() {
                        mirror_look = Some(mirrors::Look {
                            palette: pal,
                            theme: st.config.theme,
                            shape,
                            placement,
                            gap,
                            size: collapsed_size,
                            upright,
                            strip,
                            strip_color,
                            album: self.album_tex.clone(),
                            album_blur: album_blur_tex.clone().map(|tex| (tex, blur_strength)),
                            always_on_top: always_on_top_pref,
                        });
                    }
                    if passthrough {
                        self.last_shell_rect = None;
                        if mode == access::Mode::Strip {
                            access::paint_strip(ui.painter(), strip, strip_color);
                        }
                        return;
                    }
                    self.last_shell_rect = Some(shell_rect);

                    let glass_uv = if st.config.theme == ThemeKind::LiquidGlass {
                        // Keep the capture stationary through the HUD morph and
                        // sample it in the same physical coordinates as the window.
                        let origin = cfg!(windows)
                            .then(|| platform::get_window_outer_pos(WINDOW_TITLE))
                            .flatten()
                            .unwrap_or((phys_x, phys_y));
                        let origin = Pos2::new(origin.0 as f32, origin.1 as f32);
                        let on_screen = |rect: Rect| {
                            Rect::from_min_max(
                                origin + rect.min.to_vec2() * ppp,
                                origin + rect.max.to_vec2() * ppp,
                            )
                        };
                        let largest = Vec2::new(expanded_w, max_expanded_h);
                        let region = backdrop::CaptureRegion::around_hud(
                            self.monitor,
                            on_screen(placement::shell_rect(avail, placement, largest, gap)),
                            (32.0 * ppp).ceil() as i32,
                        );
                        let shell_pixels = on_screen(shell_rect);
                        let style = (st.config.glass_frost_pct, st.config.glass_opacity_pct);
                        region.and_then(|region| {
                            self.glass_backdrop.sample(
                                ctx, region, shell_pixels, style, self.expanded, now,
                            )
                        })
                    } else {
                        self.glass_backdrop.clear();
                        None
                    };

                    pal.paint_shell(
                        ui.painter(),
                        shell_rect,
                        st.config.shape,
                        edges,
                        st.config.theme,
                        eased,
                        album_blur_tex.as_ref().map(|t| (t, blur_strength)),
                        glass_uv,
                    );

                    // Overlapping cross-fade (0.0..0.38 compact, 0.22..1.0 expanded -> ZERO blank frame!)
                    // Expanded body is laid out at final `expanded_w` and clipped to `shell_rect` so
                    // columns never reflow or jitter while the shell is growing.
                    let clip = shell_rect.shrink(1.0);
                    if eased < 0.38 {
                        let alpha = ((0.38 - eased) / 0.38).clamp(0.0, 1.0);
                        ui.scope(|ui| {
                            ui.set_opacity(alpha);
                            let consumed = mirrors::draw_collapsed(
                                ui,
                                &mut st,
                                &self.state,
                                &pal,
                                self.album_tex.as_ref(),
                                shell_rect,
                                upright,
                            );
                            if consumed {
                                // Toast Dismiss / Snooze button consumed the click — don't expand!
                                self.expanded = false;
                                self.pending_click_open = None;
                                self.collapse_wait_pointer_leave = true;
                            }
                        });
                    }
                    if eased > 0.22 {
                        let open_rect = placement::shell_rect(avail, placement, open_size, gap);
                        let final_rect = Rect::from_min_max(
                            open_rect.min + Vec2::new(14.0, 10.0),
                            open_rect.max - Vec2::splat(14.0),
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
                        if let Some((msg, created_at)) = &st.status_message {
                            let age = created_at.elapsed().as_secs_f32();
                            let (opacity, lift) = if st.config.reduce_motion {
                                (1.0, 0.0)
                            } else {
                                let enter = (age / 0.16).clamp(0.0, 1.0);
                                let exit = ((4.0 - age) / 0.3).clamp(0.0, 1.0);
                                if enter < 1.0 || exit < 1.0 {
                                    ctx.request_repaint();
                                } else {
                                    ctx.request_repaint_after(Duration::from_secs_f32((3.7 - age).max(0.0)));
                                }
                                let fade = enter.min(exit);
                                let hidden = (1.0 - fade).powi(3);
                                (1.0 - hidden, 4.0 * hidden)
                            };
                            let short: String = msg.chars().take(36).collect();
                            let font = egui::FontId::proportional(10.0);
                            let galley = ui.painter().layout_no_wrap(short.clone(), font.clone(), pal.text_primary);
                            let pill_size = galley.size() + Vec2::new(16.0, 6.0);
                            let pill_rect = Rect::from_center_size(
                                Pos2::new(shell_rect.center().x, shell_rect.max.y - 16.0 + lift),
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
                                pill_bg.gamma_multiply(opacity),
                            );
                            ui.painter().text(
                                pill_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                short,
                                font,
                                pal.accent.gamma_multiply(opacity),
                            );
                        }
                    }
                });
        }

        if let Some(pal) = self.last_applied_palette.as_ref().filter(|_| self.expanded) {
            widgets::paint_focus_ring(ctx, pal.accent);
        }

        match mirror_look {
            Some(look) => self.mirrors.show(ctx, &self.state, &look, &mirror_targets),
            // A passing lock failure keeps the bars; leaving the mode closes them.
            None if mirror_targets.is_empty() => self.mirrors.clear(),
            None => {}
        }

        // Render the dedicated native Settings window when open
        self.settings_win.show(ctx, &self.state, self.monitor);

        if is_animating {
            // Full native VSync / GPU frame pacing during morph animation
            ctx.request_repaint();
        } else if hovered_files {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.pending_click_open.is_some() {
            // Wake up when the double-click window ends so a single click opens promptly.
            ctx.request_repaint_after(Duration::from_millis(60));
        } else if self.follow_cursor_candidate.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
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
        let tab_count = st.config.enabled_tabs.enabled_count();
        let show_tab_icons = tab_count > 1;
        let tab_spacing = 1.0;
        // The rest is for the temperature and the five buttons on the right.
        let tab_width = ((ui.available_width() - 158.0) / tab_count.max(1) as f32 - tab_spacing)
            .clamp(22.0, 26.0);
        let agent_attention = st
            .agents
            .iter()
            .any(|a| a.status == crate::services::agents::AgentStatus::NeedsAttention);
        let agent_running = st
            .agents
            .iter()
            .any(|a| a.status == crate::services::agents::AgentStatus::Running);
        let mut confirm = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tab_spacing;
            if show_tab_icons {
                for (tab, icon) in [
                    (HudTab::Media, icons::Icon::Music),
                    (HudTab::Controls, icons::Icon::Controls),
                    (HudTab::Shelf, icons::Icon::Folder),
                    (HudTab::Clipboard, icons::Icon::Clipboard),
                    (HudTab::Widgets, icons::Icon::Dashboard),
                    (HudTab::Downloads, icons::Icon::Download),
                    (HudTab::Recording, icons::Icon::Video),
                    (HudTab::Agents, icons::Icon::Terminal),
                    (HudTab::Notifications, icons::Icon::Bell),
                ] {
                    if !st.config.enabled_tabs.is_enabled(tab) {
                        continue;
                    }
                    let active = self.active_tab == tab;
                    let badge = match tab {
                        HudTab::Notifications if compact::has_unread_notifications(st) => Some(pal.danger),
                        // Waiting for you, or just working.
                        HudTab::Agents if agent_attention => Some(pal.warning),
                        HudTab::Agents if agent_running => Some(pal.accent),
                        _ => None,
                    };
                    let tooltip = tab.label();
                    if widgets::icon_tab(ui, icon, active, badge, &tooltip, pal, tab_width)
                        .clicked() && !active
                    {
                        self.active_tab = tab;
                        confirm = true;
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if widgets::icon_btn(
                    ui,
                    // Points to the edge it folds into.
                    match self.area.2 {
                        HudPlacement::Left => icons::Icon::ChevronLeft,
                        HudPlacement::Right => icons::Icon::ChevronRight,
                        p if p.align().1 > 0.5 => icons::Icon::ChevronDown,
                        _ => icons::Icon::ChevronUp,
                    },
                    22.0,
                    pal.surface,
                    pal.text_secondary,
                    &t!("hud.collapse"),
                )
                .clicked()
                {
                    st.config.pin_open = false;
                    self.access.collapse();
                    self.expanded = false;
                    self.collapse_wait_pointer_leave = true;
                    confirm = true;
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
                    &t!("hud.settings"),
                )
                .clicked()
                {
                    self.settings_win.toggle(&mut st.config);
                    confirm = true;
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
                let pin_tooltip = if st.config.pin_open {
                    t!("hud.unpin")
                } else {
                    t!("hud.pin")
                };
                if widgets::icon_btn(
                    ui,
                    icons::Icon::Pin,
                    22.0,
                    pin_bg,
                    pin_fg,
                    &pin_tooltip,
                )
                .clicked()
                {
                    st.config.pin_open = !st.config.pin_open;
                    st.config.save();
                    confirm = true;
                }

                let mut mic_tip = t!("hud.toggle_mic_mute").into_owned();
                if !st.config.mic_shortcut.is_off() && !st.mic_shortcut_busy {
                    mic_tip = format!("{mic_tip} ({})", st.config.mic_shortcut.label());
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
                    &mic_tip,
                )
                .clicked()
                {
                    match platform::toggle_mic_mute() {
                        Some(muted) => {
                            st.mic_call.mic_muted = muted;
                            confirm = true;
                        }
                        None => st.push_notification(
                            "Microphone",
                            "No microphone found",
                            "Connect a microphone, then try again.",
                            false,
                            false,
                        ),
                    }
                }

                if widgets::icon_btn(
                    ui,
                    icons::Icon::ScanSearch,
                    22.0,
                    pal.surface,
                    pal.text_secondary,
                    &t!("hud.search_screen"),
                )
                .clicked()
                {
                    match self.search_screen.start(ui.ctx()) {
                        Ok(()) => confirm = true,
                        Err(error) => st.set_status(error),
                    }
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
        if confirm {
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            platform::feedback::play(st.config.interface_sounds, st.config.controller_haptics);
        }

        ui.add_space(6.0);

        // Active Tab Body
        if !has_any_tab {
            ui.add_space(34.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(&*t!("hud.all_tabs_hidden"))
                        .size(12.5)
                        .strong()
                        .color(pal.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&*t!("hud.no_tabs_hint"))
                        .size(10.5)
                        .color(pal.text_secondary),
                );
                ui.add_space(8.0);
                if widgets::pill_button(ui, &t!("hud.open_settings"), pal.surface_hover, pal.text_primary, pal)
                    .clicked()
                {
                    self.settings_win.open = true;
                }
            });
            return;
        }
        if self.body_tab != self.active_tab {
            self.body_tab = self.active_tab;
            self.tab_changed_at = Instant::now();
            ui.ctx().request_repaint();
        }
        let progress = (self.tab_changed_at.elapsed().as_secs_f32() / 0.16).min(1.0);
        if !st.config.reduce_motion && progress < 1.0 {
            ui.multiply_opacity(1.0 - 0.45 * (1.0 - progress).powi(3));
            ui.ctx().request_repaint();
        }
        match self.active_tab {
            HudTab::Media => {
                media_tab::draw_media_tab(ui, st, &self.state, pal, self.album_tex.as_ref())
            }
            HudTab::Controls => controls_tab::draw_controls_tab(
                ui,
                st,
                &self.state,
                &mut self.controls_ui,
                pal,
            ),
            HudTab::Shelf => {
                if let Some((shelf_rect, phone_rect)) =
                    shelf_tab::draw_shelf_tab(ui, st, &self.state, pal, hovered_files)
                {
                    let pointer = shelf_tab::cursor_pos_in_window(ui.ctx());
                    self.last_drop_rects = Some((shelf_rect, phone_rect));
                    self.last_drop_target =
                        Some(shelf_tab::pick_drop_target(shelf_rect, phone_rect, pointer));
                }
            }
            HudTab::Clipboard => {
                clipboard_tab::draw_clipboard_tab(ui, st, &mut self.clipboard_ui, pal)
            }
            HudTab::Widgets => {
                if self.dashboard_ui.draw(ui, st, &self.state, pal, self.expanded) {
                    self.settings_win.open_widgets();
                }
            }
            HudTab::Downloads => downloads_tab::draw_downloads_tab(ui, st, pal),
            HudTab::Recording => {
                recording_tab::draw_recording_tab(ui, st, &self.state, self.monitor, pal)
            }
            HudTab::Agents => agents_tab::draw_agents_tab(ui, st, pal),
            HudTab::Notifications => notifications_tab::draw_notifications_tab(ui, st, pal),
            HudTab::Settings => settings_tab::draw_settings_tab(ui, st, pal),
        }
    }
}
