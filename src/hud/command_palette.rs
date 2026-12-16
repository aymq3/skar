use super::{
    icons::{paint_icon, Icon},
    widgets,
};
#[cfg(any(windows, target_os = "linux"))]
use crate::commands::desktop;
use crate::{
    commands::{self, Preferences, Source, Source::*, SOURCES},
    platform::{self, MediaCommand, MonitorGeometry, SystemAction},
    state::{AppStateHandle, SharedState},
    theme::{font_medium, font_semibold, lerp_c32, rich_medium, ThemePalette},
};
use egui::{epaint::RectShape, *};
use std::{path::PathBuf, sync::mpsc, time::Duration};

#[derive(Clone)]
enum Action {
    Browse(Source),
    Settings,
    Copy(String),
    Calculation(String),
    Clip(String),
    App(usize),
    Path(PathBuf),
    Link(String),
    Script(String),
    Volume(i32),
    Mic,
    Media(MediaCommand),
    System(SystemAction),
    CaptureScreen,
    ToggleWifi,
    ToggleBluetooth,
    KeepAwake,
    ScreenOff,
    Ask(String),
    #[cfg(any(windows, target_os = "linux"))]
    Window(desktop::Window),
    #[cfg(any(windows, target_os = "linux"))]
    Tab(usize),
    #[cfg(any(windows, target_os = "linux"))]
    Desktop(bool),
    #[cfg(any(windows, target_os = "linux"))]
    Voice,
    #[cfg(any(windows, target_os = "linux"))]
    Mute,
    #[cfg(any(windows, target_os = "linux"))]
    SetVolume(u8),
    #[cfg(any(windows, target_os = "linux"))]
    EmojiPanel,
}
struct Row {
    source: Source,
    title: String,
    detail: String,
    action: Action,
    /// Offered for any text, such as a web search, rather than found.
    fallback: bool,
}
impl Row {
    fn new(source: Source, title: &str, detail: &str, action: Action) -> Self {
        Self {
            source,
            title: title.to_owned(),
            detail: detail.to_owned(),
            action,
            fallback: false,
        }
    }
    // Preserve the stable English pin key and never translate user content.
    fn localized_title(&self) -> &str {
        match self.action {
            Action::Browse(_) | Action::Settings | Action::Volume(_) | Action::Mic
            | Action::Media(_) | Action::System(_) | Action::CaptureScreen
            | Action::ToggleWifi | Action::ToggleBluetooth | Action::KeepAwake
            | Action::ScreenOff => crate::i18n::translated(&self.title),
            #[cfg(any(windows, target_os = "linux"))]
            Action::Desktop(_) | Action::Voice | Action::Mute | Action::EmojiPanel => {
                crate::i18n::translated(&self.title)
            }
            _ => &self.title,
        }
    }
    fn icon(&self) -> Icon {
        match &self.action {
            Action::Path(path) if self.source == Files => match commands::file_type(path) {
                "Documents" => Icon::FileText,
                "Images" => Icon::Image,
                "Media" => Icon::Film,
                "Archives" => Icon::Archive,
                _ => Icon::File,
            },
            Action::Settings | Action::System(SystemAction::OpenSystemSettings) => Icon::Settings,
            Action::System(SystemAction::ShowDesktop) => Icon::Monitor,
            Action::System(SystemAction::OpenTaskManager) => Icon::Activity,
            Action::CaptureScreen => Icon::ScanSearch,
            Action::ToggleWifi => Icon::Wifi,
            Action::ToggleBluetooth => Icon::Bluetooth,
            Action::KeepAwake => Icon::Coffee,
            Action::ScreenOff => Icon::MonitorOff,
            Action::Mic => Icon::Mic,
            Action::Volume(_) => Icon::Volume,
            Action::Media(MediaCommand::PlayPause) => Icon::Play,
            Action::Media(MediaCommand::Previous) => Icon::Prev,
            Action::Media(MediaCommand::Next) => Icon::Next,
            #[cfg(any(windows, target_os = "linux"))]
            Action::Mute => Icon::VolumeMuted,
            #[cfg(any(windows, target_os = "linux"))]
            Action::Desktop(right) => {
                if *right {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronLeft
                }
            }
            _ => source_icon(self.source),
        }
    }
    /// The whole path or text behind the shortened line, for a tooltip.
    fn full_detail(&self) -> String {
        match &self.action {
            Action::Path(path) => path.display().to_string(),
            _ => self.detail.chars().take(600).collect(),
        }
    }
    fn key(&self) -> Option<String> {
        match &self.action {
            Action::Clip(id) => Some(format!("clip/{id}")),
            Action::Calculation(_) | Action::Ask(_) => None,
            #[cfg(any(windows, target_os = "linux"))]
            Action::Tab(_) => None,
            #[cfg(any(windows, target_os = "linux"))]
            Action::Window(_) => None,
            Action::Path(path) => Some(format!("{:?}/{}", self.source, path.display())),
            Action::Script(path) => Some(format!("Scripts/{path}")),
            _ => Some(format!("{:?}/{}", self.source, self.title)),
        }
    }
    fn verb(&self) -> &str {
        match self.action {
            Action::Copy(_) => "Copy",
            Action::Browse(_) => "Browse",
            Action::Settings => "Configure",
            Action::Media(_)
            | Action::System(_)
            | Action::CaptureScreen
            | Action::ToggleWifi
            | Action::ToggleBluetooth
            | Action::KeepAwake
            | Action::ScreenOff => "Run",
            #[cfg(any(windows, target_os = "linux"))]
            Action::EmojiPanel => "Open",
            _ => self.source.action(),
        }
    }
}

pub(super) fn source_icon(s: Source) -> Icon {
    match s {
        Apps => Icon::Grid,
        Files => Icon::Folder,
        Windows => Icon::AppWindow,
        Workspaces => Icon::Dashboard,
        Tabs => Icon::External,
        Links => Icon::Globe,
        Clipboard => Icon::Clipboard,
        Snippets => Icon::Code,
        Emoji => Icon::Smile,
        Calculator => Icon::Calculator,
        Fonts => Icon::Text,
        Audio => Icon::AudioWaveform,
        System => Icon::Sliders,
        Scripts => Icon::Terminal,
        Dictation => Icon::Mic,
        Chat => Icon::Message,
    }
}

/// Redraws from the main window, which is where finished work is picked up.
fn wake(ctx: &Context) {
    ctx.request_repaint_of(ViewportId::ROOT);
}

/// Height of the line, gaps and buttons under the results.
const FOOTER: f32 = 48.;
const PADDING: f32 = 12.;
const SCROLL_BAR: f32 = 9.;
const TITLE: &str = "Skar Commands";
const FILTERS: &[(usize, &str)] = &[
    (0, "All"),
    (1, "Documents"),
    (2, "Images"),
    (3, "Media"),
    (4, "Archives"),
    (5, "Other"),
];

/// The keyword editor for one result.
struct Keywords {
    id: String,
    value: String,
    title: String,
    icon: Icon,
    opened: bool,
}

/// A thin line between groups of footer buttons.
fn separator(ui: &mut Ui, t: &ThemePalette) {
    let (rect, _) = ui.allocate_exact_size(vec2(15., 14.), Sense::hover());
    let line = Rect::from_center_size(rect.center(), vec2(1., 14.));
    ui.painter().rect_filled(line, 0, t.hairline());
}

fn keycap(ui: &mut Ui, label: &str, t: &ThemePalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
    ui.painter().rect(
        rect,
        5,
        t.surface,
        Stroke::new(1.0_f32, t.hairline()),
        StrokeKind::Inside,
    );
    let font = font_medium(11.);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, t.text_secondary);
}

fn footer_icon(ui: &mut Ui, icon: Icon, on: bool, tip: &str, t: &ThemePalette) -> bool {
    let color = if on { t.accent } else { t.text_secondary };
    widgets::icon_btn(ui, icon, 26., Color32::TRANSPARENT, color, tip).clicked()
}

/// What Enter does, with the Enter key's symbol.
fn primary_button(ui: &mut Ui, label: &str, t: &ThemePalette) -> bool {
    let fill = if t.is_light { t.accent_soft } else { t.surface_hover };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_medium(11.5), t.text_primary);
    let (rect, response) = ui.allocate_exact_size(vec2(text.size().x + 38., 24.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let fill = if response.hovered() { lerp_c32(fill, t.text_primary, 0.1) } else { fill };
    ui.painter().rect_filled(rect, 8, fill);
    let at = rect.left_center() + vec2(10., -text.size().y * 0.5);
    ui.painter().galley(at, text, t.text_primary);
    let key = rect.right_center() - vec2(15., 0.);
    paint_icon(ui.painter(), Icon::Enter, key, 12., t.text_on_selection());
    response.on_hover_text(crate::i18n::ui("Enter")).clicked()
}

fn back_pill(ui: &mut Ui, label: &str, t: &ThemePalette) -> Response {
    let fill = if t.is_light { t.accent_soft } else { t.surface_hover };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_medium(12.), t.text_primary);
    let (rect, response) = ui.allocate_exact_size(vec2(text.size().x + 32., 24.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Back, {label}")));
    let fill = if response.hovered() { lerp_c32(fill, t.text_primary, 0.1) } else { fill };
    ui.painter().rect_filled(rect, 8, fill);
    let icon = rect.left_center() + vec2(12., 0.);
    paint_icon(ui.painter(), Icon::ChevronLeft, icon, 13., t.text_on_selection());
    let at = rect.left_center() + vec2(22., -text.size().y * 0.5);
    ui.painter().galley(at, text, t.text_primary);
    response
}

fn notice(ui: &mut Ui, icon: Icon, text: &str, color: Color32, t: &ThemePalette) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.), Sense::hover());
        paint_icon(ui.painter(), icon, rect.center(), 13., color);
        ui.label(rich_medium(text, 12., t.text_secondary));
    });
}

/// The line under a result's name, with the home folder as `~`.
fn short_path(row: &Row, home: &Option<PathBuf>) -> String {
    if !matches!(row.source, Files | Fonts | Scripts) {
        return row.detail.clone();
    }
    match home
        .as_ref()
        .and_then(|home| std::path::Path::new(&row.detail).strip_prefix(home).ok())
    {
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => row.detail.clone(),
    }
}

#[derive(Default)]
pub(super) struct Palette {
    open: bool,
    focused: bool,
    focus: bool,
    query: String,
    source: Option<Source>,
    selected: usize,
    error: String,
    items: Vec<commands::Item>,
    index: Option<mpsc::Receiver<Vec<commands::Item>>>,
    history: Vec<(String, String)>,
    pending: Option<mpsc::Receiver<Result<String, String>>>,
    /// The local model's reply. Kept when the palette closes, so it isn't lost.
    reply: Option<mpsc::Receiver<Result<String, String>>>,
    /// Short confirmation shown in the footer until the next key press.
    notice: &'static str,
    output: String,
    preview: Option<TextureHandle>,
    image_rx: Option<mpsc::Receiver<TextureHandle>>,
    settings: bool,
    editing: Option<Keywords>,
    /// The file being previewed.
    viewed: Option<PathBuf>,
    scroll: f32,
    /// The window area last made visible and clickable, in pixels.
    clip: Option<[i32; 4]>,
    clip_tries: u8,
    #[cfg(target_os = "linux")]
    size_tries: u8,
    filter: usize,
    #[cfg(any(windows, target_os = "linux"))]
    shortcut: Option<usize>,
    #[cfg(any(windows, target_os = "linux"))]
    windows: Vec<desktop::Window>,
    #[cfg(any(windows, target_os = "linux"))]
    session: Option<desktop::Tabs>,
    #[cfg(any(windows, target_os = "linux"))]
    tabs: Vec<(String, desktop::Window)>,
    #[cfg(any(windows, target_os = "linux"))]
    loading_tabs: bool,
    #[cfg(any(windows, target_os = "linux"))]
    volume: Option<(u8, bool)>,
    #[cfg(any(windows, target_os = "linux"))]
    previous: Option<desktop::Window>,
}

impl Palette {
    /// Drops the open preview or script output. A running script keeps running.
    fn close_view(&mut self) {
        self.pending = None;
        self.output.clear();
        self.preview = None;
        self.image_rx = None;
        self.viewed = None;
        self.error.clear();
        self.notice = "";
    }

    /// From a preview to its list, or from a category to all of them.
    fn step_back(&mut self, ctx: &Context) {
        if self.viewing() {
            self.close_view();
            self.focus = true;
            wake(ctx);
        } else if self.source.is_some() {
            self.browse(None, ctx);
        }
    }

    fn browse(&mut self, source: Option<Source>, ctx: &Context) {
        self.source = source;
        self.query.clear();
        self.error.clear();
        self.notice = "";
        self.close_view();
        self.selected = 0;
        self.filter = 0;
        self.editing = None;
        self.scroll = 0.;
        self.focus = true;
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.tabs.clear();
            self.session = None;
            self.loading_tabs = source == Some(Tabs);
            if self.loading_tabs {
                self.session = Some(desktop::tabs(ctx.clone()));
            }
        }
        wake(ctx);
    }

    pub(super) fn invalidate_clip(&mut self) {
        self.clip = None;
        self.clip_tries = 0;
        #[cfg(target_os = "linux")]
        {
            self.size_tries = 0;
        }
    }

    fn start(&mut self, ctx: &Context, prefs: &Preferences) {
        self.focused = false;
        self.browse(None, ctx);
        self.items.clear();
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.previous = if prefs.paste {
                desktop::previous_window()
            } else {
                None
            };
            self.windows = if prefs.enabled(Windows) {
                desktop::windows()
            } else {
                vec![]
            };
            self.volume = if prefs.enabled(Audio) {
                platform::speaker_volume(None, false)
            } else {
                None
            };
        }
        let p = prefs.clone();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.index = Some(rx);
        std::thread::spawn(move || {
            for source in [Apps, Scripts, Fonts, Files] {
                if p.enabled(source) {
                    if tx.send(commands::index(&p, source)).is_err() {
                        break;
                    }
                    wake(&ctx);
                }
            }
            // Once more when the list is complete, so "Indexing…" goes away.
            drop(tx);
            wake(&ctx);
        });
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.image_rx {
            if let Ok(tex) = rx.try_recv() {
                self.preview = Some(tex);
            }
        }
        if let Some(rx) = &self.index {
            loop {
                match rx.try_recv() {
                    Ok(mut items) => self.items.append(&mut items),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.index = None;
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(session) = &self.session {
            match session.names.try_recv() {
                Ok(names) => {
                    self.tabs = names;
                    self.loading_tabs = false;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.loading_tabs = false,
                Err(_) => {}
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(res) => {
                    self.pending = None;
                    match res {
                        Ok(text) => self.output = text,
                        Err(error) => self.error = error,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.error = "Worker stopped".into();
                }
                Err(_) => {}
            }
        }
        let reply = match self.reply.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(reply)) => reply,
            Some(Err(mpsc::TryRecvError::Disconnected)) => Err("Worker stopped".into()),
            _ => return,
        };
        self.reply = None;
        match reply {
            Ok(text) => self.history.push(("assistant".into(), text)),
            Err(error) => {
                // Put the unanswered question back so it can be sent again.
                let question = self.history.pop();
                if self.source == Some(Chat) {
                    self.error = error;
                    if self.query.is_empty() {
                        self.query = question.map(|q| q.1).unwrap_or_default();
                    }
                }
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ctx: &Context,
        state: &AppStateHandle,
        mon: MonitorGeometry,
    ) -> bool {
        let Ok(mut st) = state.lock() else {
            return false;
        };
        // The HUD window takes focus when it first appears. With `--commands`, wait for that
        // so the palette opens with the keyboard.
        let starting = Duration::from_secs(1).saturating_sub(Duration::from_secs_f64(
            ctx.input(|i| i.time).max(0.),
        ));
        if st.command_requested && !starting.is_zero() {
            ctx.request_repaint_after(starting);
        }
        let toggle = starting.is_zero() && std::mem::take(&mut st.command_requested);
        #[cfg(any(windows, target_os = "linux"))]
        let toggle = {
            let key = st.config.commands.shortcut;
            if self.shortcut != Some(key) {
                if let Some(ok) = desktop::bind(ctx, key) {
                    self.shortcut = Some(key);
                    st.command_shortcut_busy = !ok;
                }
            }
            let pressed = desktop::requested();
            if pressed {
                st.command_requested = false;
            }
            toggle | pressed
        };
        if toggle {
            self.open = !self.open;
        }
        if !self.open {
            if toggle {
                self.pending = None;
                self.index = None;
                self.items.clear();
                #[cfg(any(windows, target_os = "linux"))]
                {
                    self.session = None;
                    self.tabs.clear();
                }
                #[cfg(any(windows, target_os = "linux"))]
                self.windows.clear();
            }
            return false;
        }
        let p = st.config.commands.clone();
        let theme = ThemePalette::from_config(
            st.config.theme,
            st.config.pastel_palette,
            &st.config.custom_theme,
        )
        .standalone();
        drop(st);
        if toggle {
            self.invalidate_clip();
            self.start(ctx, &p);
        }
        if self.source.is_some_and(|s| !p.enabled(s)) {
            self.browse(None, ctx);
        }
        self.poll();
        let scale = ctx.pixels_per_point();
        let screen = vec2(mon.width as f32, mon.height as f32) / scale;
        // Small screens get the compact rows too.
        let step = if p.dense || screen.y < 600. { 38. } else { 50. };
        let rows = step * p.rows.clamp(4, 10) as f32;
        let size = vec2(612., 118. + rows)
            .min(screen - vec2(28., 60.))
            .max(vec2(360., 240.));
        // A little above the middle. The window keeps its size; the panel inside follows its
        // content, so the search box never moves.
        let space = (screen - size).max(Vec2::ZERO);
        let pos = pos2(mon.x as f32, mon.y as f32) / scale + space * vec2(0.5, 0.42);
        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_taskbar(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false)
            .with_inner_size(size)
            .with_position(pos);
        let id = ViewportId::from_hash_of("skar_commands");
        ctx.show_viewport_immediate(id, builder, |ctx, _| {
            // XWayland may initially map the palette at the wrong DPI. Retry
            // after mapping, with a limit for tiling window managers.
            #[cfg(target_os = "linux")]
            if self.size_tries < 4 && (ctx.screen_rect().size() - size).abs().max_elem() > 1.0 {
                self.size_tries += 1;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                ctx.request_repaint_after_for(Duration::from_millis(100), ViewportId::ROOT);
            }
            let active = ctx.input(|i| i.focused);
            if ctx.input(|i| i.viewport().close_requested())
                || (self.focused && !active && p.close_on_blur)
            {
                self.open = false;
                return;
            }
            if !self.focused {
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            self.focused |= active;
            let mut panel = Rect::NOTHING;
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                let space = Rect::from_min_size(Pos2::ZERO, size);
                let back = ui.painter().add(Shape::Noop);
                let builder = UiBuilder::new()
                    .max_rect(space.shrink(PADDING))
                    .layout(Layout::top_down(Align::Min));
                let mut inner = ui.new_child(builder);
                self.draw(&mut inner, &theme, &p, step, state);
                let bottom = inner.min_rect().bottom() + PADDING;
                panel = space.with_max_y(bottom.clamp(space.top() + 60., space.bottom()));
                let shape = RectShape::new(
                    panel,
                    18,
                    theme.bg,
                    Stroke::new(1.0_f32, theme.border),
                    StrokeKind::Inside,
                );
                ui.painter().set(back, shape);
            });
            widgets::paint_focus_ring(ctx, theme.accent);
            // Clicks beside the panel belong to whatever is behind it.
            let scale = ctx.pixels_per_point();
            let pixels = |r: Rect| {
                [r.min.x, r.min.y, r.max.x, r.max.y].map(|v| (v * scale).round() as i32)
            };
            let input = pixels(panel);
            if self.open && self.clip != Some(input) {
                if platform::set_palette_clip(TITLE, input, (18.0 * scale).round() as i32) {
                    self.clip = Some(input);
                } else if self.clip_tries < 20 {
                    // The window may not exist yet. Wayland never allows this.
                    self.clip_tries += 1;
                    ctx.request_repaint_after_for(Duration::from_millis(50), ViewportId::ROOT);
                }
            }
        });
        if !self.open {
            self.index = None;
            self.items.clear();
            self.pending = None;
            #[cfg(any(windows, target_os = "linux"))]
            {
                self.session = None;
                self.tabs.clear();
            }
            #[cfg(any(windows, target_os = "linux"))]
            self.windows.clear();
            wake(ctx);
        }
        std::mem::take(&mut self.settings)
    }

    fn rows(&self, st: &SharedState) -> Vec<Row> {
        let p = &st.config.commands;
        let q = self.query.trim();
        let lower = q.to_lowercase();
        let mut rows = Vec::new();
        let root = self.source.is_none();
        let enabled = |s| p.enabled(s) && (root || self.source == Some(s));
        let mut add = |src: Source, name: &str, detail: &str, action: Action, rank: usize| {
            if !enabled(src) {
                return;
            }
            let row = Row::new(src, name, detail, action);
            let key = if !p.pinned.is_empty() || !p.keywords.is_empty() {
                row.key()
            } else {
                None
            };
            let pinned = key.as_ref().is_some_and(|k| p.pinned.contains(k));
            let alias = key
                .as_ref()
                .and_then(|k| p.keywords.get(k))
                .and_then(|words| commands::score(words, &lower, p.fuzzy));
            let localized = row.localized_title();
            let translated_score = (localized != name)
                .then(|| commands::score(localized, &lower, p.fuzzy))
                .flatten();
            if let Some(cost) = commands::score(name, &lower, p.fuzzy)
                .into_iter()
                .chain(translated_score)
                .chain(alias)
                .min()
            {
                rows.push((cost, if pinned { 0 } else { rank }, row));
            } else if !q.is_empty()
                && matches!(src, Files | Clipboard | Fonts | Emoji)
                && detail.to_lowercase().contains(&lower)
            {
                rows.push((60, rank, row));
            }
        };
        if root {
            for &(s, name, _) in SOURCES {
                let detail = match s {
                    Apps => "Installed apps and ones you added",
                    Files => "Filter documents, images, media and archives",
                    Windows => "Switch to an open window",
                    Tabs => "Find a tab in a supported browser",
                    Workspaces => "Move between virtual desktops",
                    Clipboard => "Search copied text, images and files",
                    Calculator => "Calculate, convert units and reuse answers",
                    Snippets => "Expand reusable text and placeholders",
                    Audio => "Volume, microphone and playback",
                    Emoji => "Search by name or custom keyword",
                    Fonts => "Browse installed font files",
                    System => "Desktop and system actions",
                    Scripts => "Run a trusted local command",
                    Links => "Use a saved website or search template",
                    Dictation => "Capture text with voice typing",
                    Chat => "Ask a local model",
                };
                add(s, name, detail, Action::Browse(s), 2);
            }
        }
        if enabled(Apps) {
            for (i, app) in st.config.launchers.iter().enumerate() {
                add(Apps, &app.name, &app.command, Action::App(i), 3);
            }
        }
        if self.source == Some(Clipboard) {
            for clip in &st.clipboard {
                let date = clip.created_at.format("%d %b  %H:%M").to_string();
                let detail = if !q.is_empty()
                    && clip
                        .text
                        .as_ref()
                        .is_some_and(|s| s.to_lowercase().contains(&lower))
                {
                    clip.text.as_deref().unwrap_or(&date)
                } else {
                    &date
                };
                add(
                    Clipboard,
                    &clip.preview,
                    detail,
                    Action::Clip(clip.id.clone()),
                    if clip.pinned { 1 } else { 3 },
                );
            }
        }
        if enabled(Emoji) && (!q.is_empty() || !root || !p.pinned.is_empty()) {
            for (ch, name) in commands::emojis() {
                add(Emoji, name, ch, Action::Copy(ch.into()), 6);
            }
            #[cfg(any(windows, target_os = "linux"))]
            if !root {
                add(
                    Emoji,
                    "More emoji and symbols",
                    if cfg!(windows) { "Windows picker" } else { "System picker" },
                    Action::EmojiPanel,
                    7,
                );
                if q.chars().any(|c| c as u32 > 0x2000) {
                    add(Emoji, q, "", Action::Copy(q.into()), 0);
                }
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        if enabled(Windows) {
            for w in &self.windows {
                add(Windows, &w.title, "", Action::Window(w.clone()), 4);
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        if self.source == Some(Tabs) {
            for (i, (name, w)) in self.tabs.iter().enumerate() {
                add(Tabs, name, &w.title, Action::Tab(i), 3);
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        {
            add(
                Workspaces,
                "Previous desktop",
                "",
                Action::Desktop(false),
                5,
            );
            add(Workspaces, "Next desktop", "", Action::Desktop(true), 5);
        }
        #[cfg(any(windows, target_os = "linux"))]
        {
            add(
                Dictation,
                "Start voice typing",
                if cfg!(windows) {
                    "Windows voice typing in the search field"
                } else {
                    "nerd-dictation types into the search field"
                },
                Action::Voice,
                5,
            );
            if self.source == Some(Dictation) && !q.is_empty() {
                add(
                    Dictation,
                    q,
                    "Copy dictated text",
                    Action::Copy(q.into()),
                    0,
                );
            }
        }
        if enabled(Audio) {
            #[cfg(any(windows, target_os = "linux"))]
            if let Some((v, mute)) = self.volume {
                add(
                    Audio,
                    if mute {
                        "Unmute speakers"
                    } else {
                        "Mute speakers"
                    },
                    &format!("Current volume   {v}%"),
                    Action::Mute,
                    4,
                );
            }
            add(Audio, "Volume up", "", Action::Volume(1), 4);
            add(Audio, "Volume down", "", Action::Volume(-1), 4);
            add(Audio, "Toggle microphone", "", Action::Mic, 4);
            for (title, cmd) in [
                ("Play or pause", MediaCommand::PlayPause),
                ("Previous track", MediaCommand::Previous),
                ("Next track", MediaCommand::Next),
            ] {
                add(Audio, title, &st.media.title, Action::Media(cmd), 4);
            }
        }
        for (title, cmd) in [
            ("Show desktop", SystemAction::ShowDesktop),
            ("Open Task Manager", SystemAction::OpenTaskManager),
            ("System settings", SystemAction::OpenSystemSettings),
        ] {
            add(System, title, "", Action::System(cmd), 5);
        }
        add(System, "Capture screen", "", Action::CaptureScreen, 5);
        add(System, "Toggle Wi-Fi", "", Action::ToggleWifi, 5);
        add(System, "Toggle Bluetooth", "", Action::ToggleBluetooth, 5);
        add(System, "Keep awake", "", Action::KeepAwake, 5);
        add(System, "Screen off", "", Action::ScreenOff, 5);
        for item in &p.entries {
            if !enabled(item.kind) {
                continue;
            }
            let action = match item.kind {
                Snippets => Action::Copy(commands::expand(&item.value, q)),
                Links => Action::Link(item.value.clone()),
                Scripts => Action::Script(item.value.clone()),
                _ => continue,
            };
            add(
                item.kind,
                &item.name,
                if item.kind == Scripts {
                    &item.value
                } else {
                    ""
                },
                action,
                4,
            );
        }
        if self.source == Some(Calculator) {
            for (expr, res) in &st.config.calculations {
                add(Calculator, expr, res, Action::Copy(res.clone()), 4);
            }
        }
        for item in &self.items {
            if !enabled(item.source) {
                continue;
            }
            if item.source == Files
                && ((root && !p.files_in_root)
                    || (self.filter > 0 && commands::file_type(&item.path) != FILTERS[self.filter].1))
            {
                continue;
            }
            if root
                && q.is_empty()
                && (p.pinned.is_empty()
                    || !p
                        .pinned
                        .contains(&format!("{:?}/{}", item.source, item.path.display())))
            {
                continue;
            }
            if !q.is_empty()
                && commands::score(&item.name, &lower, p.fuzzy).is_none()
                && (p.keywords.is_empty()
                    || !p.keywords.contains_key(&format!(
                        "{:?}/{}",
                        item.source,
                        item.path.display()
                    )))
            {
                continue;
            }
            let path = item.path.to_string_lossy();
            let action = if item.source == Scripts {
                Action::Script(item.path.to_string_lossy().into_owned())
            } else {
                Action::Path(item.path.clone())
            };
            add(
                item.source,
                &item.name,
                if item.source == Apps {
                    &item.note
                } else {
                    &path
                },
                action,
                if item.source == Apps { 3 } else { 7 },
            );
        }
        #[cfg(any(windows, target_os = "linux"))]
        if enabled(Audio) {
            let volume = lower
                .strip_prefix("volume ")
                .or_else(|| (self.source == Some(Audio)).then_some(lower.as_str()));
            if let Some(value) = volume
                .and_then(|s| s.trim_end_matches('%').parse::<u8>().ok())
                .filter(|v| *v <= 100)
            {
                rows.push((
                    0,
                    0,
                    Row::new(
                        Audio,
                        &format!("Set volume to {value}%"),
                        "",
                        Action::SetVolume(value),
                    ),
                ));
            }
        }
        if root && !q.is_empty() {
            if let Some(score) = commands::score("command palette settings", &lower, p.fuzzy) {
                rows.push((
                    score,
                    8,
                    Row::new(
                        System,
                        "Command Palette settings",
                        "Shortcuts, sources and custom commands",
                        Action::Settings,
                    ),
                ));
            }
        }
        if enabled(Calculator) {
            if let Some(result) = commands::calculate(q, p.precision) {
                rows.push((
                    0,
                    0,
                    Row::new(Calculator, &result, q, Action::Calculation(result.clone())),
                ));
            }
        }
        if !q.is_empty() {
            for entry in &p.entries {
                if !enabled(entry.kind)
                    || !entry.value.contains("{query}")
                    || commands::score(&entry.name, &lower, p.fuzzy).is_some()
                {
                    continue;
                }
                let action = match entry.kind {
                    Links => Action::Link(entry.value.clone()),
                    Snippets => Action::Copy(commands::expand(&entry.value, q)),
                    _ => continue,
                };
                rows.push((
                    500,
                    5,
                    Row {
                        fallback: true,
                        ..Row::new(entry.kind, &entry.name, q, action)
                    },
                ));
            }
            if enabled(Chat) {
                rows.push((
                    600,
                    6,
                    Row {
                        fallback: true,
                        ..Row::new(Chat, "Ask local AI", q, Action::Ask(q.into()))
                    },
                ));
            }
        }
        rows.sort_by_key(|(cost, rank, _)| (*cost, *rank));
        rows.into_iter().map(|(_, _, r)| r).collect()
    }

    /// The text or file result being shown instead of the list.
    fn viewing(&self) -> bool {
        !self.output.is_empty() || self.pending.is_some()
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        t: &ThemePalette,
        p: &Preferences,
        step: f32,
        state: &AppStateHandle,
    ) {
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing = vec2(6., 4.);
        ui.visuals_mut().override_text_color = Some(t.text_primary);
        ui.visuals_mut().selection.bg_fill = t.accent_soft;
        let key = |k| ctx.input(|i| i.key_pressed(k));
        let ctrl = ctx.input(|i| i.modifiers.command);
        if self.editing.is_some() {
            self.draw_keywords(ui, t, state);
            return;
        }
        let escape = key(Key::Escape);
        if escape && self.source.is_none() && !self.viewing() {
            self.open = false;
            return;
        }
        if ctrl && key(Key::Comma) {
            self.settings = true;
            self.open = false;
            return;
        }
        // A fresh press only, so holding Backspace to clear the text doesn't also leave.
        let leave = self.query.is_empty()
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key { key: Key::Backspace, pressed: true, repeat: false, .. }
                    )
                })
            });
        if escape || leave {
            self.step_back(&ctx);
        }

        let filters = self.source == Some(Files) && !self.viewing();
        // Taken before the search box sees them, or they would also move its cursor.
        let take = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let (down, up) = (take(Key::ArrowDown), take(Key::ArrowUp));
        let (page_down, page_up) = (take(Key::PageDown), take(Key::PageUp));
        let mut changed = false;
        if filters {
            let back = ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
            let next = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab));
            if back || next {
                let n = FILTERS.len();
                self.filter = (self.filter + if back { n - 1 } else { 1 }) % n;
                changed = true;
            }
        }
        let mut back = false;
        let mut enter = false;
        let prompt = match self.source {
            Some(Calculator) => "Try 18 km/h to m/s or sqrt(81) + 2",
            Some(Chat) => "Ask your local model…",
            Some(Dictation) => "Start voice typing, then speak…",
            Some(Links) => "Enter search terms…",
            Some(Snippets) => "Find a snippet or type its argument…",
            Some(_) => "Filter results…",
            None => "Search apps, files and commands…",
        };
        Frame::NONE
            .fill(t.surface)
            .corner_radius(12)
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(28.);
                    if let Some(source) = self.source {
                        back = back_pill(ui, crate::i18n::ui(source.label()), t)
                            .on_hover_text(crate::i18n::ui("Back  ·  Esc"))
                            .clicked();
                    } else {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.), Sense::hover());
                        paint_icon(ui.painter(), Icon::Search, rect.center(), 16., t.text_secondary);
                    }
                    let id = Id::new("skar_query");
                    let focused = ctx.memory(|m| m.has_focus(id));
                    if !focused {
                        // Typing goes to the search box, whichever button has the focus.
                        let typed: String = ctx.input(|i| {
                            i.events
                                .iter()
                                .filter_map(|e| match e {
                                    Event::Text(s) if !s.trim().is_empty() => Some(s.as_str()),
                                    _ => None,
                                })
                                .collect()
                        });
                        if !typed.is_empty() {
                            self.query.push_str(&typed);
                            self.focus = true;
                            changed = true;
                            let mut edit = TextEdit::load_state(&ctx, id).unwrap_or_default();
                            let end = text::CCursor::new(self.query.chars().count());
                            edit.cursor
                                .set_char_range(Some(text::CCursorRange::one(end)));
                            edit.store(&ctx, id);
                        }
                    }
                    let width = (ui.available_width() - 26. - ui.spacing().item_spacing.x).max(40.);
                    let edit = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id(id)
                            .frame(false)
                            .lock_focus(filters)
                            .margin(Margin::ZERO)
                            .font(FontId::proportional(16.))
                            .hint_text(RichText::new(crate::i18n::ui(prompt)).color(t.text_secondary))
                            .text_color(t.text_primary)
                            .vertical_align(Align::Center)
                            .desired_width(width),
                    );
                    changed |= edit.changed();
                    enter = key(Key::Enter) && (edit.has_focus() || edit.lost_focus());
                    // Tab may move on to the buttons; nothing else takes the focus away.
                    if self.focus || (edit.lost_focus() && !key(Key::Tab)) {
                        edit.request_focus();
                        self.focus = false;
                    }
                    if footer_icon(ui, Icon::Settings, false, "Palette settings  ·  Ctrl+,", t) {
                        self.open = false;
                        self.settings = true;
                    }
                });
            });
        if back {
            self.step_back(&ctx);
        }
        let chat = self.source == Some(Chat);
        if changed {
            self.selected = 0;
            self.error.clear();
            self.close_view();
        }
        let typed = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::Key { pressed: true, .. }))
        });
        if typed || down || up || page_down || page_up {
            self.notice = "";
        }
        ui.add_space(4.);
        if chat || self.viewing() {
            if chat && enter && self.reply.is_none() && !self.query.trim().is_empty() {
                self.ask(self.query.trim().to_string(), p, &ctx);
            }
            let open = enter && !changed;
            self.draw_view(ui, t, p, chat, open, state);
            return;
        }
        if self.source == Some(Files) {
            if widgets::segmented_control(ui, "file_types", &mut self.filter, FILTERS, t) {
                changed = true;
                self.selected = 0;
            }
            ui.add_space(4.);
        }

        let Ok(st) = state.lock() else { return };
        let rows = self.rows(&st);
        drop(st);
        let n = rows.len();
        let found = rows.iter().filter(|r| !r.fallback).count();
        self.selected = self.selected.min(n.saturating_sub(1));
        let loading = self.index.is_some();
        #[cfg(any(windows, target_os = "linux"))]
        let loading = loading || self.loading_tabs;

        // Web search and chat are always offered, so say when nothing else matched.
        if n > 0 && found == 0 && !loading {
            ui.horizontal(|ui| {
                ui.set_height(22.);
                ui.add_space(8.);
                ui.label(rich_medium(crate::i18n::ui("Try instead"), 11.5, t.text_secondary));
            });
        }
        let room = (ui.available_height() - FOOTER).max(step);
        let mut run = None;
        let mut pin = None;
        if n == 0 {
            let (icon, msg) = if loading {
                (Icon::Timer, "Searching…")
            } else {
                match self.source {
                    Some(Calculator) => {
                        (Icon::Calculator, "Enter an expression. Copy a result to save it here.")
                    }
                    Some(Tabs) => (Icon::AppWindow, desktop_tabs_hint()),
                    Some(s @ (Scripts | Snippets | Links)) => (
                        source_icon(s),
                        "Add an entry in Settings › Command palette › Custom commands.",
                    ),
                    _ => (Icon::Search, "No results. Try a shorter query."),
                }
            };
            let (rect, _) = ui
                .allocate_exact_size(vec2(ui.available_width(), room.min(132.)), Sense::hover());
            let c = rect.center();
            paint_icon(ui.painter(), icon, c - vec2(0., 14.), 20., t.text_secondary);
            let mut job = epaint::text::LayoutJob::simple(
                msg.to_owned(),
                font_medium(12.5),
                t.text_secondary,
                rect.width() - 24.,
            );
            job.halign = Align::Center;
            let text = ui.painter().layout_job(job);
            ui.painter().galley(c + vec2(0., 6.), text, t.text_secondary);
        } else {
            let height = (n as f32 * step).min(room);
            let page = ((height / step) as usize).max(1);
            let last = n - 1;
            if up {
                self.selected = (self.selected + last) % n;
            }
            if down {
                self.selected = (self.selected + 1) % n;
            }
            if page_up {
                self.selected = self.selected.saturating_sub(page);
            }
            if page_down {
                self.selected = (self.selected + page).min(last);
            }
            let mut scroll = ScrollArea::vertical()
                .id_salt(("cmd_rows", self.source.map(|s| s as u8)))
                .auto_shrink([false, false])
                // Both would be Tab stops. The position is painted below instead.
                .drag_to_scroll(false)
                .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                .max_height(height);
            if changed {
                scroll = scroll.vertical_scroll_offset(0.);
            } else if up || down || page_up || page_down {
                // Move only as far as needed to show the selected row.
                let top = self.selected as f32 * step;
                let offset = self.scroll.min(top).max(top + step - height);
                scroll = scroll.vertical_scroll_offset(offset);
            }
            let home = dirs::home_dir();
            // Wider than the rest by the scroll bar, which sits in the panel's padding so rows
            // line up with the search box.
            let at = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
            let mut list = ui.new_child(
                UiBuilder::new().max_rect(at.with_max_x(at.max.x + SCROLL_BAR)),
            );
            ui.allocate_rect(at, Sense::hover());
            let out = scroll.show_rows(&mut list, step - 4., n, |ui, range| {
                for i in range {
                    let response =
                        self.draw_row(ui, t, p, &rows[i], i == self.selected, step, &home);
                    if response.clicked() {
                        run = Some(i);
                    }
                    if response.secondary_clicked() {
                        pin = Some(i);
                    }
                }
            });
            self.scroll = out.state.offset.y;
            let total = n as f32 * step;
            if total > height + 0.5 {
                let thumb = (height * height / total).max(24.);
                let travel = (self.scroll / (total - height)).clamp(0., 1.) * (height - 4. - thumb);
                let top = pos2(at.max.x + 4., at.min.y + travel);
                let thumb = Rect::from_min_size(top, vec2(3., thumb));
                ui.painter().rect_filled(thumb, 1.5, t.text_secondary.gamma_multiply(0.5));
            }
        }

        let selected = rows.get(self.selected);
        if enter && selected.is_some() {
            run = Some(self.selected);
        }
        let path = selected.and_then(|r| match &r.action {
            Action::Path(path) => Some(path.clone()),
            _ => None,
        });
        let pressed = |k| ctrl && key(k);
        let mut pin_key = pressed(Key::P);
        let mut edit_key = pressed(Key::E);
        let mut folder = pressed(Key::O);
        let mut preview = pressed(Key::Space);
        // egui reports Ctrl+C as a copy event, never as a key press.
        let mut copy = self.query.is_empty()
            && ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy)));
        let status = if !self.notice.is_empty() {
            self.notice.to_owned()
        } else {
            let count = match found {
                0 => "No matches".to_owned(),
                1 => "1 result".to_owned(),
                _ => format!("{found} results"),
            };
            if loading {
                count + "  ·  Indexing…"
            } else {
                count
            }
        };
        let current = self.selected;
        self.footer(ui, t, &status, n > 1, |ui| {
            let Some(row) = selected else { return };
            if primary_button(ui, crate::i18n::ui(row.verb()), t) {
                run = Some(current);
            }
            let app = row.source == Apps;
            if path.is_some() && !app {
                separator(ui, t);
                copy |= footer_icon(ui, Icon::Copy, false, "Copy path  ·  Ctrl+C", t);
                preview |= footer_icon(ui, Icon::ScanSearch, false, "Preview  ·  Ctrl+Space", t);
                folder |= footer_icon(ui, Icon::Folder, false, "Open folder  ·  Ctrl+O", t);
            }
            if let Some(id) = row.key() {
                separator(ui, t);
                let words = p.keywords.contains_key(&id);
                edit_key |= footer_icon(ui, Icon::Pen, words, "Keywords  ·  Ctrl+E", t);
                let pinned = p.pinned.contains(&id);
                let tip = if pinned { "Unpin  ·  Ctrl+P" } else { "Pin  ·  Ctrl+P" };
                pin_key |= footer_icon(ui, Icon::Pin, pinned, tip, t);
            }
        });

        if pin_key && selected.is_some() {
            pin = Some(self.selected);
        }
        if let Some(id) = pin.and_then(|i| rows[i].key()) {
            if let Ok(mut st) = state.lock() {
                let ids = &mut st.config.commands.pinned;
                if ids.contains(&id) {
                    ids.retain(|x| *x != id);
                } else {
                    ids.push(id);
                }
                st.config.save();
            }
            wake(&ctx);
        }
        if let Some(row) = selected.filter(|_| edit_key) {
            if let Some(id) = row.key() {
                self.editing = Some(Keywords {
                    value: p.keywords.get(&id).cloned().unwrap_or_default(),
                    id,
                    title: row.title.lines().next().unwrap_or("").to_owned(),
                    icon: row.icon(),
                    opened: false,
                });
                wake(&ctx);
            }
        }
        if let Some(path) = path {
            if let Some(parent) = path.parent().filter(|_| folder) {
                platform::open_path_or_url(&parent.to_string_lossy());
                self.open = false;
            }
            if copy {
                ctx.copy_text(path.to_string_lossy().into_owned());
                self.notice = "Path copied";
                wake(&ctx);
            }
            if preview {
                self.preview_file(path, &ctx);
            }
        }
        if let Some(i) = run {
            self.error.clear();
            let row = &rows[i];
            if let Err(e) = self.execute(&row.action, p, state, &ctx) {
                self.error = e;
                wake(&ctx);
            }
            #[cfg(any(windows, target_os = "linux"))]
            if !self.open
                && p.paste
                && matches!(row.source, Snippets | Emoji | Clipboard | Dictation)
                && matches!(row.action, Action::Copy(_) | Action::Clip(_))
            {
                if let Some(prev) = self.previous.take() {
                    prev.paste_if_focused();
                }
            }
        }
    }

    fn preview_file(&mut self, path: PathBuf, ctx: &Context) {
        self.close_view();
        self.viewed = Some(path.clone());
        let load_ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.image_rx = Some(rx);
        self.worker(ctx, move || {
            let small = |(w, h): (u32, u32)| w.saturating_mul(h) <= 24_000_000;
            if commands::file_type(&path) == "Images"
                && image::ImageReader::open(&path)
                    .ok()
                    .and_then(|r| r.into_dimensions().ok())
                    .is_some_and(small)
            {
                if let Ok(img) = image::open(&path) {
                    let img = img.thumbnail(800, 460).to_rgba8();
                    let tex = load_ctx.load_texture(
                        "file preview",
                        ColorImage::from_rgba_unmultiplied(
                            [img.width() as usize, img.height() as usize],
                            &img,
                        ),
                        TextureOptions::LINEAR,
                    );
                    let _ = tx.send(tex);
                }
            }
            commands::preview(&path)
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &self,
        ui: &mut Ui,
        t: &ThemePalette,
        p: &Preferences,
        row: &Row,
        active: bool,
        step: f32,
        home: &Option<PathBuf>,
    ) -> Response {
        let size = vec2(ui.available_width(), step - 4.);
        // Not focusable: the arrow keys move through rows, Tab through buttons.
        let (mut r, response) = ui.allocate_exact_size(size, Sense::CLICK);
        r.max.x -= SCROLL_BAR;
        let mut title = crate::i18n::display(row.localized_title()).lines().next().unwrap_or("").to_owned();
        if row.source == Emoji {
            // The list is all lower case.
            if let Some(first) = title.chars().next() {
                title = first.to_uppercase().to_string() + &title[first.len_utf8()..];
            }
        }
        response.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::SelectableLabel,
                true,
                active,
                format!("{title}, {}", row.source.label()),
            )
        });
        let painter = ui.painter();
        if active {
            let fill = if t.is_light { t.accent_soft } else { t.surface_hover };
            painter.rect_filled(r, 10, fill);
            let bar = Rect::from_center_size(r.left_center() + vec2(3.5, 0.), vec2(3., 18.));
            painter.rect_filled(bar, 1.5, t.accent);
        } else if response.hovered() {
            painter.rect_filled(r, 10, t.surface);
        }
        let quiet = if active { t.text_on_selection() } else { t.text_secondary };
        let c = r.left_center() + vec2(24., 0.);
        let emoji = row.source == Emoji && matches!(row.action, Action::Copy(_));
        if emoji {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                &row.detail,
                FontId::new(20., FontFamily::Name("emoji".into())),
                t.text_primary,
            );
        } else {
            let color = if active { t.accent } else { t.text_secondary };
            paint_icon(painter, row.icon(), c, 16., color);
        }

        // From the right edge inwards: what the row is, then its marks.
        let mut right = r.max.x - 12.;
        if matches!(row.action, Action::Browse(_)) {
            paint_icon(painter, Icon::ChevronRight, pos2(right - 5., c.y), 13., quiet);
            right -= 10.;
        } else {
            let label = match self.source {
                None => row.source.label(),
                Some(Files) if self.filter == 0 => match &row.action {
                    Action::Path(path) => commands::file_type(path),
                    _ => "",
                },
                Some(_) => "",
            };
            if !label.is_empty() {
                let at = pos2(right, c.y);
                right = painter
                    .text(at, Align2::RIGHT_CENTER, crate::i18n::ui(label), font_medium(11.), quiet)
                    .min
                    .x;
            }
        }
        let id = row.key();
        let words = id.as_ref().and_then(|k| p.keywords.get(k));
        let pinned = id.as_ref().is_some_and(|k| p.pinned.contains(k));
        for (show, icon, color) in [
            (pinned, Icon::Pin, t.accent),
            (words.is_some(), Icon::Pen, quiet),
        ] {
            if show {
                right -= 15.;
                paint_icon(painter, icon, pos2(right, c.y), 12., color);
                right -= 5.;
            }
        }

        let detail = if emoji { String::new() } else { short_path(row, home) };
        let left = r.min.x + 46.;
        let width = (right - 14. - left).max(20.);
        let line = |text: &str, font: FontId, color: Color32| {
            let mut job = epaint::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
            job.wrap = epaint::text::TextWrapping::truncate_at_width(width);
            painter.layout_job(job)
        };
        let name = line(&title, font_semibold(13.), t.text_primary);
        let sub = detail.lines().next().unwrap_or("");
        let sub = if matches!(row.action, Action::Browse(_)) {
            crate::i18n::ui(sub)
        } else {
            sub
        };
        if p.dense || sub.is_empty() || step < 45. {
            painter.galley(pos2(left, c.y - name.size().y * 0.5), name, t.text_primary);
        } else {
            let sub = line(sub, font_medium(11.5), quiet);
            let top = c.y - (name.size().y + 1. + sub.size().y) * 0.5;
            let below = top + name.size().y + 1.;
            painter.galley(pos2(left, top), name, t.text_primary);
            painter.galley(pos2(left, below), sub, quiet);
        }
        let mut tip = if emoji { String::new() } else { row.full_detail() };
        if let Some(words) = words {
            if !tip.is_empty() {
                tip.push('\n');
            }
            tip += &format!("Keywords: {words}");
        }
        if tip.is_empty() {
            response
        } else {
            response.on_hover_text(tip)
        }
    }

    /// A file preview, a script's output or the chat.
    fn draw_view(
        &mut self,
        ui: &mut Ui,
        t: &ThemePalette,
        p: &Preferences,
        chat: bool,
        mut open: bool,
        state: &AppStateHandle,
    ) {
        let ctx = ui.ctx().clone();
        let room = (ui.available_height() - FOOTER).max(80.);
        let image_height = (room * 0.6).clamp(110., 230.);
        let no_model = chat && p.model.trim().is_empty();
        let viewed = self.viewed.clone();
        let (meta, body) = match &viewed {
            Some(_) => self.output.split_once('\n').unwrap_or((&self.output, "")),
            None => ("", self.output.as_str()),
        };
        ScrollArea::vertical()
            .id_salt(("cmd_view", chat))
            .stick_to_bottom(chat)
            .drag_to_scroll(false)
            .max_height(room)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_min_height(84.);
                Frame::NONE.inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if chat && self.history.is_empty() && !no_model && self.error.is_empty() {
                        ui.label(rich_medium(
                            format!("{}  ·  Ollama", p.model),
                            12.,
                            t.text_secondary,
                        ));
                    }
                    if no_model {
                        notice(ui, Icon::AlertCircle, "Choose a model in Settings first", t.warning, t);
                    }
                    for (role, text) in self.history.iter().filter(|_| chat) {
                        let (name, color) = if role == "user" {
                            ("You", t.text_secondary)
                        } else {
                            (p.model.as_str(), t.accent)
                        };
                        ui.label(rich_medium(name, 11.5, color));
                        ui.label(RichText::new(text).size(13.5));
                        ui.add_space(10.);
                    }
                    if let Some(path) = &viewed {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        ui.add(
                            Label::new(RichText::new(name).font(font_semibold(13.5))).truncate(),
                        );
                        if !meta.is_empty() {
                            ui.label(rich_medium(meta, 11.5, t.text_secondary));
                        }
                        ui.add_space(8.);
                    }
                    if let Some(tex) = &self.preview {
                        ui.add(
                            egui::Image::new(tex)
                                .max_size(vec2(ui.available_width(), image_height))
                                .maintain_aspect_ratio(true)
                                .corner_radius(8),
                        );
                    }
                    if !body.is_empty() {
                        ui.add(Label::new(RichText::new(body).monospace().size(12.)).wrap());
                    }
                    // A still icon: an animated one would redraw the whole time.
                    let waiting = if chat && self.reply.is_some() {
                        "Thinking…"
                    } else if self.pending.is_none() {
                        ""
                    } else if viewed.is_some() {
                        "Opening…"
                    } else {
                        "Running…"
                    };
                    if !waiting.is_empty() {
                        notice(ui, Icon::Timer, waiting, t.text_secondary, t);
                    }
                });
            });
        let text = if chat {
            self.history
                .iter()
                .rev()
                .find(|(role, _)| role == "assistant")
                .map(|(_, text)| text.clone())
                .unwrap_or_default()
        } else {
            body.to_owned()
        };
        let (mut copy, mut clear, mut back, mut settings) = (false, false, false, false);
        let mut send = false;
        let mut folder = ui.input(|i| i.modifiers.command && i.key_pressed(Key::O));
        let can_clear = chat && self.reply.is_none() && !self.history.is_empty();
        let status = self.notice.to_owned();
        self.footer(ui, t, &status, false, |ui| {
            if no_model {
                settings = primary_button(ui, "Open settings", t);
                return;
            }
            if chat {
                send = primary_button(ui, "Send", t);
            } else if viewed.is_some() {
                open |= primary_button(ui, "Open", t);
            } else {
                back = footer_icon(ui, Icon::Undo, false, "Back  ·  Esc", t);
            }
            if !text.is_empty() || can_clear || viewed.is_some() {
                separator(ui, t);
            }
            if viewed.is_some() {
                folder = footer_icon(ui, Icon::Folder, false, "Open folder  ·  Ctrl+O", t);
            }
            if !text.is_empty() {
                let tip = if chat { "Copy last answer" } else { "Copy text" };
                copy = footer_icon(ui, Icon::Copy, false, tip, t);
            }
            if can_clear {
                clear = footer_icon(ui, Icon::Trash, false, "Clear chat", t);
            }
        });
        if send && self.reply.is_none() && !self.query.trim().is_empty() {
            self.ask(self.query.trim().to_string(), p, &ctx);
        }
        if copy {
            ctx.copy_text(text);
            self.notice = "Copied";
            wake(&ctx);
        }
        if clear {
            wake(&ctx);
            self.history.clear();
            self.error.clear();
            self.notice = "";
        }
        if back {
            self.step_back(&ctx);
        }
        if let Some(path) = viewed {
            if let Some(parent) = path.parent().filter(|_| folder) {
                platform::open_path_or_url(&parent.to_string_lossy());
                self.open = false;
            } else if open {
                if let Err(e) = self.execute(&Action::Path(path), p, state, &ctx) {
                    self.error = e;
                    wake(&ctx);
                }
            }
        }
        if settings {
            self.open = false;
            self.settings = true;
        }
    }

    fn draw_keywords(&mut self, ui: &mut Ui, t: &ThemePalette, state: &AppStateHandle) {
        let Some(mut edit) = self.editing.take() else { return };
        let ctx = ui.ctx().clone();
        let key = |k| ctx.input(|i| i.key_pressed(k));
        let mut cancel = key(Key::Escape);
        ui.horizontal(|ui| {
            ui.set_height(28.);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.), Sense::hover());
            paint_icon(ui.painter(), edit.icon, rect.center(), 16., t.accent);
            ui.add(Label::new(RichText::new(&edit.title).font(font_semibold(13.5))).truncate());
        });
        ui.add_space(4.);
        let width = ui.available_width();
        let hint = "Extra words that find this result";
        let input = widgets::sleek_input(ui, &mut edit.value, hint, width, t);
        let mut save = key(Key::Enter) && (input.has_focus() || input.lost_focus());
        if !edit.opened || (input.lost_focus() && !key(Key::Tab)) {
            input.request_focus();
            edit.opened = true;
        }
        ui.add_space(4.);
        self.footer(ui, t, "Keywords", false, |ui| {
            save |= primary_button(ui, "Save", t);
            ui.add_space(2.);
            cancel |= widgets::pill_button(ui, "Cancel", Color32::TRANSPARENT, t.text_secondary, t)
                .on_hover_text(crate::i18n::ui("Esc"))
                .clicked();
        });
        if save {
            if let Ok(mut st) = state.lock() {
                let words = &mut st.config.commands.keywords;
                if edit.value.trim().is_empty() {
                    words.remove(&edit.id);
                } else {
                    words.insert(edit.id, edit.value.trim().to_owned());
                }
                st.config.save();
            }
        } else if !cancel {
            self.editing = Some(edit);
            return;
        }
        self.focus = true;
        wake(ui.ctx());
    }

    /// Status on the left, actions on the right (added from the right edge inwards).
    fn footer(
        &mut self,
        ui: &mut Ui,
        t: &ThemePalette,
        status: &str,
        arrows: bool,
        actions: impl FnOnce(&mut Ui),
    ) {
        ui.add_space(4.);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
        ui.painter().rect_filled(line, 0, t.hairline());
        ui.add_space(3.);
        let size = vec2(ui.available_width(), 28.);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            actions(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(8.);
                if !self.error.is_empty() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.), Sense::hover());
                    paint_icon(ui.painter(), Icon::AlertCircle, rect.center(), 13., t.danger);
                    ui.add_space(4.);
                    let width = (ui.available_width() - 34.).max(20.);
                    let text = rich_medium(&self.error, 11.5, t.danger);
                    ui.scope(|ui| {
                        ui.set_max_width(width);
                        ui.add(Label::new(text).truncate()).on_hover_text(&self.error);
                    });
                    if footer_icon(ui, Icon::Close, false, "Dismiss", t) {
                        self.error.clear();
                    }
                    return;
                }
                if !status.is_empty() {
                    ui.add(Label::new(rich_medium(status, 11.5, t.text_secondary)).truncate());
                }
                if arrows && ui.available_width() > 70. {
                    separator(ui, t);
                    for symbol in ["↑", "↓"] {
                        keycap(ui, symbol, t);
                    }
                }
            });
        });
    }

    fn ask(&mut self, text: String, p: &Preferences, ctx: &Context) {
        self.source = Some(Chat);
        self.error.clear();
        self.history.push(("user".into(), text));
        self.query.clear();
        self.focus = true;
        let mut history = self.history.clone();
        if !p.instructions.trim().is_empty() {
            history.insert(0, ("system".into(), p.instructions.clone()));
        }
        let model = p.model.clone();
        self.reply = Some(Self::background(ctx, move || commands::chat(&model, &history)));
    }
    fn worker(
        &mut self,
        ctx: &Context,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        self.pending = Some(Self::background(ctx, job));
    }
    fn background(
        ctx: &Context,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) -> mpsc::Receiver<Result<String, String>> {
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            wake(&ctx);
        });
        rx
    }

    fn execute(
        &mut self,
        action: &Action,
        p: &Preferences,
        state: &AppStateHandle,
        ctx: &Context,
    ) -> Result<(), String> {
        let mut close = true;
        match action {
            Action::Browse(s) => {
                self.browse(Some(*s), ctx);
                close = false;
            }
            Action::Settings => self.settings = true,
            Action::Copy(value) | Action::Calculation(value) => {
                arboard::Clipboard::new()
                    .and_then(|mut cb| cb.set_text(value))
                    .map_err(|e| e.to_string())?;
                if matches!(action, Action::Calculation(_)) && p.remember_math {
                    if let Ok(mut st) = state.lock() {
                        let log = &mut st.config.calculations;
                        log.retain(|(q, _)| q != &self.query);
                        log.insert(0, (self.query.clone(), value.clone()));
                        log.truncate(50);
                        st.config.save();
                    }
                }
            }
            Action::Clip(id) => {
                let clip = state
                    .lock()
                    .ok()
                    .and_then(|st| st.clipboard.iter().find(|c| &c.id == id).cloned())
                    .ok_or("Clipboard item expired")?;
                crate::services::clipboard::copy_item_to_clipboard(&clip)?;
            }
            Action::App(i) => {
                let app = state
                    .lock()
                    .ok()
                    .and_then(|st| st.config.launchers.get(*i).cloned())
                    .ok_or("Application unavailable")?;
                platform::launch_app(&app.command, &app.args)?;
            }
            Action::Path(path) => {
                if !path.exists() {
                    return Err("This file has moved".into());
                }
                #[cfg(target_os = "linux")]
                if path.extension().is_some_and(|e| e == "desktop") {
                    platform::launch_app(
                        "gio",
                        &["launch".into(), path.to_string_lossy().into_owned()],
                    )?;
                    self.open = false;
                    return Ok(());
                }
                platform::open_path_or_url(&path.to_string_lossy());
            }
            Action::Link(template) => {
                let url = commands::link(template, &self.query).ok_or("Invalid web address")?;
                platform::open_path_or_url(&url);
            }
            Action::Script(path) => {
                let path = path.clone();
                self.close_view();
                self.worker(ctx, move || commands::script(&path));
                close = false;
            }
            Action::Volume(direction) => {
                platform::adjust_volume(*direction * p.volume_step.clamp(1, 5) as i32);
                #[cfg(any(windows, target_os = "linux"))]
                {
                    self.volume = platform::speaker_volume(None, false);
                }
                close = false;
            }
            #[cfg(any(windows, target_os = "linux"))]
            Action::SetVolume(value) => {
                self.volume = platform::speaker_volume(Some(*value), false);
                self.volume.ok_or("Audio device unavailable")?;
            }
            #[cfg(any(windows, target_os = "linux"))]
            Action::Mute => {
                self.volume = platform::speaker_volume(None, true);
                self.volume.ok_or("Audio device unavailable")?;
                close = false;
            }
            Action::Mic => {
                platform::toggle_mic_mute().ok_or("Microphone unavailable")?;
                close = false;
            }
            Action::Media(cmd) => {
                platform::send_media_command(*cmd);
                close = false;
            }
            Action::System(action) => {
                platform::perform_system_action(*action)?;
            }
            Action::CaptureScreen => {
                if let Ok(mut st) = state.lock() {
                    st.capture_requested = true;
                }
            }
            Action::ToggleWifi => {
                if let Ok(mut st) = state.lock() {
                    crate::services::system_controls::toggle_wifi(&mut st, state);
                }
            }
            Action::ToggleBluetooth => {
                if let Ok(mut st) = state.lock() {
                    crate::services::system_controls::toggle_bluetooth(&mut st, state);
                }
            }
            Action::KeepAwake => {
                if let Ok(mut st) = state.lock() {
                    crate::services::system_controls::toggle_keep_awake(&mut st);
                }
            }
            Action::ScreenOff => {
                crate::services::system_controls::turn_screen_off();
            }
            Action::Ask(_) if self.reply.is_some() => {
                return Err("The local model is still answering".into());
            }
            Action::Ask(text) => {
                self.ask(text.clone(), p, ctx);
                close = false;
            }
            #[cfg(any(windows, target_os = "linux"))]
            Action::Window(w) => {
                if !w.focus() {
                    return Err("Could not focus window".into());
                }
            }
            #[cfg(any(windows, target_os = "linux"))]
            Action::Tab(i) => {
                // Linux tab lists come from the extension, which raises its own window if
                // the X window could not be matched.
                let window = &self.tabs.get(*i).ok_or("Tab unavailable")?.1;
                if !window.focus() && cfg!(windows) {
                    return Err("Browser unavailable".into());
                }
                self.session
                    .as_ref()
                    .ok_or("Session closed")?
                    .select
                    .send(*i)
                    .map_err(|_| "Tab unavailable")?;
            }
            #[cfg(any(windows, target_os = "linux"))]
            Action::Desktop(right) => desktop::switch_desktop(*right),
            #[cfg(any(windows, target_os = "linux"))]
            Action::Voice => {
                self.browse(Some(Dictation), ctx);
                desktop::dictate()?;
                close = false;
            }
            #[cfg(any(windows, target_os = "linux"))]
            Action::EmojiPanel => {
                desktop::all_emoji()?;
                self.focus = true;
                close = false;
            }
        }
        self.open = !close;
        self.focus = true;
        wake(ctx);
        Ok(())
    }
}

fn desktop_tabs_hint() -> &'static str {
    #[cfg(target_os = "linux")]
    if !crate::services::browser_tabs::connected() {
        return "Add the Skar Tab Bridge extension to your browser to list tabs here.";
    }
    "No accessible browser tabs found."
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    #[test]
    fn calculation_precedes_fallback_and_disabled_sources_are_excluded() {
        let mut st = SharedState::new(AppConfig::default());
        let mut palette = Palette {
            query: "18 km/h to m/s".into(),
            ..Default::default()
        };
        let rows = palette.rows(&st);
        assert_eq!(rows[0].title, "5 m/s");
        assert_eq!(rows.last().unwrap().source, Links);
        assert!(st.config.calculations.is_empty());
        st.config.commands.disabled.extend([Calculator, Links]);
        assert!(palette.rows(&st).is_empty());
        palette.query.clear();
        assert!(palette
            .rows(&st)
            .iter()
            .all(|r| st.config.commands.enabled(r.source)));
    }
    #[test]
    fn chat_reply_survives_closing_and_failures_return_the_question() {
        let answer = |palette: &mut Palette, result| {
            let (tx, rx) = mpsc::channel();
            tx.send(result).unwrap();
            palette.history.push(("user".into(), "hello".into()));
            palette.reply = Some(rx);
        };
        let mut palette = Palette::default();
        answer(&mut palette, Ok("hi".to_string()));
        palette.browse(None, &Context::default());
        palette.poll();
        assert_eq!(palette.history.last().unwrap().1, "hi");
        palette.source = Some(Chat);
        answer(&mut palette, Err("offline".to_string()));
        palette.poll();
        assert_eq!(palette.history.len(), 2);
        assert_eq!((palette.query.as_str(), palette.error.as_str()), ("hello", "offline"));
        assert!(palette.reply.is_none());
    }
    #[test]
    fn file_filter_and_search_scope() {
        let mut st = SharedState::new(AppConfig::default());
        let mut palette = Palette {
            query: "report".into(),
            ..Default::default()
        };
        for name in ["report.pdf", "report.jpg"] {
            palette.items.push(commands::Item {
                source: Files,
                name: name.into(),
                path: name.into(),
                note: String::new(),
            });
        }
        st.config.commands.files_in_root = false;
        assert!(!palette.rows(&st).iter().any(|r| r.source == Files));
        palette.source = Some(Files);
        assert_eq!(palette.rows(&st).len(), 2);
        palette.filter = 2;
        assert_eq!(palette.rows(&st)[0].title, "report.jpg");
    }
    #[test]
    fn every_view_draws_and_stays_inside_its_space() {
        let state: AppStateHandle =
            std::sync::Arc::new(std::sync::Mutex::new(SharedState::new(AppConfig::default())));
        let prefs = Preferences::default();
        let config = AppConfig::default();
        let theme =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        for size in [vec2(360., 240.), vec2(612., 468.)] {
            for source in std::iter::once(None).chain(SOURCES.iter().map(|s| Some(s.0))) {
                for query in ["", "🚀", "zzqq"] {
                    let ctx = Context::default();
                    crate::install_modern_fonts(&ctx);
                    let mut palette = Palette {
                        source,
                        query: query.into(),
                        error: "Something went wrong with a long explanation".into(),
                        ..Default::default()
                    };
                    for _ in 0..2 {
                        let _ = ctx.run(RawInput::default(), |ctx| {
                            CentralPanel::default().show(ctx, |ui| {
                                let space = Rect::from_min_size(pos2(18., 18.), size);
                                let max = space.shrink(PADDING);
                                let builder = UiBuilder::new()
                                    .max_rect(max)
                                    .layout(Layout::top_down(Align::Min));
                                let mut inner = ui.new_child(builder);
                                palette.draw(&mut inner, &theme, &prefs, 50., &state);
                                let used = inner.min_rect();
                                assert!(
                                    used.right() <= max.right() + 1.
                                        && used.bottom() <= space.bottom() + 1.,
                                    "{source:?} {query} {size:?}: {used:?} in {max:?}"
                                );
                            });
                        });
                    }
                }
            }
        }
    }
    #[test]
    fn emoji_alias_and_pin() {
        let mut st = SharedState::new(AppConfig::default());
        let mut palette = Palette {
            source: Some(Emoji),
            ..Default::default()
        };
        let id = palette
            .rows(&st)
            .iter()
            .find(|r| r.detail == "🚀")
            .unwrap()
            .key()
            .unwrap();
        st.config.commands.pinned.push(id.clone());
        st.config.commands.keywords.insert(id, "liftoff".into());
        assert_eq!(palette.rows(&st)[0].detail, "🚀");
        palette.query = "liftoff".into();
        assert_eq!(palette.rows(&st)[0].detail, "🚀");
    }
}

