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
    theme::{font_medium, font_semibold, rich_medium, ThemePalette},
};
use egui::*;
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
}
impl Row {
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

fn icon(s: Source) -> Icon {
    match s {
        Apps => Icon::Grid,
        Files => Icon::Folder,
        Windows => Icon::AppWindow,
        Workspaces => Icon::Dashboard,
        Tabs | Links => Icon::External,
        Clipboard => Icon::Clipboard,
        Snippets => Icon::Copy,
        Emoji => Icon::Palette,
        Calculator => Icon::Plus,
        Fonts => Icon::ScanSearch,
        Audio => Icon::AudioWaveform,
        System => Icon::Sliders,
        Scripts => Icon::Terminal,
        Dictation => Icon::Mic,
        Chat => Icon::Notch,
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
    output: String,
    preview: Option<TextureHandle>,
    image_rx: Option<mpsc::Receiver<TextureHandle>>,
    settings: bool,
    editing: Option<(String, String)>,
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
    #[cfg(windows)]
    emoji_loaded: bool,
    #[cfg(any(windows, target_os = "linux"))]
    previous: Option<desktop::Window>,
}

impl Palette {
    fn browse(&mut self, source: Option<Source>, ctx: &Context) {
        self.source = source;
        self.query.clear();
        self.error.clear();
        self.output.clear();
        self.preview = None;
        self.image_rx = None;
        self.selected = 0;
        self.filter = 0;
        self.editing = None;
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
        ctx.request_repaint();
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
                    ctx.request_repaint();
                }
            }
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
                        Ok(text) if self.source == Some(Chat) => {
                            self.history.push(("assistant".into(), text))
                        }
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
        let toggle = std::mem::take(&mut st.command_requested);
        #[cfg(any(windows, target_os = "linux"))]
        let toggle = {
            let key = st.config.commands.shortcut;
            if self.shortcut != Some(key) {
                if let Some(ok) = desktop::bind(ctx, key) {
                    self.shortcut = Some(key);
                    st.command_shortcut_busy = !ok;
                }
            }
            toggle | desktop::requested()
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
        );
        drop(st);
        if toggle {
            self.start(ctx, &p);
        }
        if self.source.is_some_and(|s| !p.enabled(s)) {
            self.browse(None, ctx);
        }
        self.poll();
        let scale = ctx.pixels_per_point();
        let screen = vec2(mon.width as f32, mon.height as f32) / scale;
        let step = if p.dense { 38. } else { 50. };
        let size =
            vec2(612., 128. + step * p.rows.clamp(4, 10) as f32).min(screen - vec2(28., 90.));
        let pos = pos2(mon.x as f32, mon.y as f32) / scale + (screen - size) * 0.5;
        let builder = ViewportBuilder::default()
            .with_title("Skar Commands")
            .with_decorations(false)
            .with_taskbar(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false)
            .with_inner_size(size)
            .with_position(pos);
        let id = ViewportId::from_hash_of("skar_commands");
        ctx.show_viewport_immediate(id, builder, |ctx, _| {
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
            CentralPanel::default()
                .frame(
                    Frame::NONE
                        .fill(theme.bg)
                        .inner_margin(12)
                        .corner_radius(22)
                        .stroke(Stroke::new(1.0_f32, theme.border)),
                )
                .show(ctx, |ui| {
                    self.draw(ui, &theme, &p, step, state);
                });
            if self.index.is_some() || self.pending.is_some() {
                ctx.request_repaint_after(Duration::from_millis(160));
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
            ctx.request_repaint();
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
            let row = Row {
                source: src,
                title: name.to_owned(),
                detail: detail.to_owned(),
                action,
            };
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
            if let Some(cost) = commands::score(name, &lower, p.fuzzy)
                .into_iter()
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
                    Apps => "Installed shortcuts and your Launcher entries",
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
        const FILTERS: &[&str] = &["All", "Documents", "Images", "Media", "Archives", "Other"];
        for item in &self.items {
            if !enabled(item.source) {
                continue;
            }
            if item.source == Files
                && ((root && !p.files_in_root)
                    || (self.filter > 0 && commands::file_type(&item.path) != FILTERS[self.filter]))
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
            let action = if item.source == Scripts {
                Action::Script(item.path.to_string_lossy().into_owned())
            } else {
                Action::Path(item.path.clone())
            };
            add(
                item.source,
                &item.name,
                &item.path.to_string_lossy(),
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
                    Row {
                        source: Audio,
                        title: format!("Set volume to {value}%"),
                        detail: String::new(),
                        action: Action::SetVolume(value),
                    },
                ));
            }
        }
        if root && !q.is_empty() {
            if let Some(score) = commands::score("command palette settings", &lower, p.fuzzy) {
                rows.push((
                    score,
                    8,
                    Row {
                        source: System,
                        title: "Command Palette settings".into(),
                        detail: "Shortcuts, sources and custom commands".into(),
                        action: Action::Settings,
                    },
                ));
            }
        }
        if enabled(Calculator) {
            if let Some(result) = commands::calculate(q, p.precision) {
                rows.push((
                    0,
                    0,
                    Row {
                        source: Calculator,
                        title: result.clone(),
                        detail: q.into(),
                        action: Action::Calculation(result),
                    },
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
                        source: entry.kind,
                        title: entry.name.clone(),
                        detail: q.into(),
                        action,
                    },
                ));
            }
            if enabled(Chat) {
                rows.push((
                    600,
                    6,
                    Row {
                        source: Chat,
                        title: "Ask local AI".into(),
                        detail: q.into(),
                        action: Action::Ask(q.into()),
                    },
                ));
            }
        }
        rows.sort_by_key(|(cost, rank, _)| (*cost, *rank));
        rows.into_iter().map(|(_, _, r)| r).collect()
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
        if let Some((id, mut value)) = self.editing.take() {
            ui.add_space(12.);
            ui.label(rich_medium("Search keywords", 16., t.text_primary));
            ui.add_space(6.);
            let response = ui.add(
                TextEdit::singleline(&mut value)
                    .desired_width(f32::INFINITY)
                    .hint_text("Add a name or keywords to find this result"),
            );
            response.request_focus();
            let mut save = key(Key::Enter);
            let mut cancel = key(Key::Escape);
            ui.horizontal(|ui| {
                save |= ui.button("Save").clicked();
                cancel |= ui.button("Cancel").clicked();
            });
            if save {
                if let Ok(mut st) = state.lock() {
                    let words = &mut st.config.commands.keywords;
                    if value.trim().is_empty() {
                        words.remove(&id);
                    } else {
                        words.insert(id, value.trim().to_owned());
                    }
                    st.config.save();
                }
            } else if !cancel {
                self.editing = Some((id, value));
            }
            self.focus = true;
            return;
        }
        if key(Key::Escape) {
            if !self.output.is_empty() {
                self.output.clear();
                self.preview = None;
                self.image_rx = None;
                self.focus = true;
                return;
            }
            if self.source.is_some() || !self.output.is_empty() {
                self.pending = None;
                self.browse(None, &ctx);
            } else {
                self.open = false;
            }
            return;
        }
        if ctrl && key(Key::Comma) {
            self.settings = true;
            self.open = false;
            return;
        }
        let mut back = false;
        let mut enter = false;
        let chat = self.source == Some(Chat);
        let prompt = match self.source {
            Some(Calculator) => "Try 18 km/h to m/s or sqrt(81) + 2",
            Some(Chat) => "Ask your local model…",
            Some(Dictation) => "Start voice typing, then speak…",
            Some(Links) => "Enter search terms…",
            Some(Snippets) => "Find a snippet or type its argument…",
            Some(_) => "Filter results…",
            None => "Search apps, files and commands…",
        };
        let mut changed = false;
        Frame::NONE
            .fill(t.surface)
            .corner_radius(14)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(source) = self.source {
                        back = widgets::pill_button(
                            ui,
                            &format!("‹  {}", source.label()),
                            t.accent_soft,
                            t.accent,
                            t,
                        )
                        .clicked();
                    } else {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.), Sense::hover());
                        paint_icon(ui.painter(), Icon::Search, rect.center(), 18., t.accent);
                    }
                    let edit = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id_salt("skar_query")
                            .frame(false)
                            .font(FontId::proportional(16.))
                            .hint_text(RichText::new(prompt).color(t.text_secondary))
                            .text_color(t.text_primary)
                            .desired_width((ui.available_width() - 40.).max(20.)),
                    );
                    changed = edit.changed();
                    if self.focus || edit.lost_focus() {
                        edit.request_focus();
                        self.focus = false;
                    }
                    enter = key(Key::Enter);
                    if widgets::icon_btn(
                        ui,
                        Icon::Sliders,
                        26.,
                        t.surface_hover,
                        t.text_secondary,
                        "Command Palette settings",
                    )
                    .clicked()
                    {
                        self.open = false;
                        self.settings = true;
                    }
                });
            });
        if back {
            self.pending = None;
            self.browse(None, &ctx);
            return;
        }
        if changed {
            self.selected = 0;
            self.error.clear();
        }
        if self.source == Some(Files) {
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["All", "Documents", "Images", "Media", "Archives", "Other"]
                    .iter()
                    .enumerate()
                {
                    if ui.selectable_value(&mut self.filter, i, *label).changed() {
                        changed = true;
                        self.selected = 0;
                    }
                }
            });
        }
        ui.add_space(4.);
        if chat || !self.output.is_empty() || self.pending.is_some() {
            if chat && enter && self.pending.is_none() && !self.query.trim().is_empty() {
                self.ask(self.query.trim().to_string(), p, &ctx);
            }
            ScrollArea::vertical()
                .stick_to_bottom(true)
                .max_height(ui.available_height() - 38.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if chat && self.history.is_empty() {
                        ui.label(rich_medium(
                            format!("Ollama  /  {}", p.model),
                            13.,
                            t.text_secondary,
                        ));
                    }
                    for (role, text) in &self.history {
                        ui.label(
                            RichText::new(if role == "user" { "You" } else { &p.model })
                                .color(t.accent)
                                .strong(),
                        );
                        ui.label(text);
                        ui.add_space(6.);
                    }
                    if let Some(tex) = &self.preview {
                        ui.add(
                            egui::Image::new(tex)
                                .max_size(vec2(ui.available_width(), 230.))
                                .maintain_aspect_ratio(true),
                        );
                    }
                    if !self.output.is_empty() {
                        ui.monospace(&self.output);
                    }
                    if self.pending.is_some() {
                        ui.spinner();
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(t.danger, &self.error);
                    }
                });
            ui.horizontal(|ui| {
                if chat && self.pending.is_none() && ui.button("Clear chat").clicked() {
                    self.history.clear();
                    self.error.clear();
                }
                if ui.button("Copy output").clicked() {
                    let text = if chat {
                        self.history.last().map(|e| e.1.clone()).unwrap_or_default()
                    } else {
                        self.output.clone()
                    };
                    if !text.is_empty() {
                        ctx.copy_text(text);
                    }
                }
            });
            return;
        }
        let Ok(st) = state.lock() else { return };
        let rows = self.rows(&st);
        drop(st);
        #[cfg(windows)]
        if !self.emoji_loaded
            && rows
                .iter()
                .any(|r| r.source == Emoji && matches!(r.action, Action::Copy(_)))
        {
            self.emoji_loaded = true;
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
                if let Some(bytes) = std::env::var_os("WINDIR").and_then(|root| {
                    std::fs::read(std::path::Path::new(&root).join("Fonts/seguiemj.ttf")).ok()
                }) {
                    ctx.add_font(FontInsert {
                        name: "system_emoji".into(),
                        data: FontData::from_owned(bytes),
                        families: vec![InsertFontFamily {
                            family: FontFamily::Proportional,
                            priority: FontPriority::Lowest,
                        }],
                    });
                    ctx.request_repaint();
                }
            });
        }
        let n = rows.len();
        let down = key(Key::ArrowDown);
        let up = key(Key::ArrowUp);
        self.selected = self.selected.min(n.saturating_sub(1));
        if n > 0 {
            if up {
                self.selected = (self.selected + n - 1) % n;
            }
            if down {
                self.selected = (self.selected + 1) % n;
            }
        }
        let mut run = None;
        let mut pin = None;
        let mut scroll = ScrollArea::vertical()
            .id_salt(("cmd_rows", self.source.map(|s| s as u8)))
            .auto_shrink([false, false])
            .max_height(ui.available_height() - 53.);
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        if up || down {
            let offset = self.selected.saturating_sub(
                ((ui.available_height() - 53.) / step).floor().max(1.) as usize - 1,
            );
            scroll = scroll.vertical_scroll_offset(offset as f32 * step);
        }
        if n == 0 {
            let loading = self.index.is_some();
            #[cfg(any(windows, target_os = "linux"))]
            let loading = loading || self.loading_tabs;
            let msg = if loading {
                "Searching…"
            } else {
                match self.source {
                    Some(Calculator) => "Enter an expression. Copy a result to save it here.",
                    Some(Tabs) => desktop_tabs_hint(),
                    Some(Scripts) | Some(Snippets) | Some(Links) => {
                        "Add an entry in Settings › Command Palette › Custom commands."
                    }
                    _ => "No results. Try a shorter query.",
                }
            };
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), ui.available_height() - 53.),
                Layout::centered_and_justified(Direction::TopDown),
                |ui| {
                    ui.label(rich_medium(msg, 13., t.text_secondary));
                },
            );
        } else {
            scroll.show_rows(ui, step - 4., n, |ui, range| {
                for i in range {
                    let row = &rows[i];
                    let (r, response) = ui
                        .allocate_exact_size(vec2(ui.available_width(), step - 4.), Sense::click());
                    let active = i == self.selected;
                    if response.clicked() {
                        run = Some(i);
                    }
                    if response.secondary_clicked() {
                        pin = Some(i);
                    }
                    if active || response.hovered() {
                        ui.painter().rect_filled(
                            r,
                            11,
                            if active { t.accent_soft } else { t.surface },
                        );
                    }
                    let c = r.left_center() + vec2(21., 0.);
                    if row.source == Emoji && matches!(row.action, Action::Copy(_)) {
                        ui.painter().text(
                            c,
                            Align2::CENTER_CENTER,
                            &row.detail,
                            FontId::proportional(19.),
                            t.text_primary,
                        );
                    } else {
                        ui.painter().circle_filled(
                            c,
                            14.,
                            if active { t.accent } else { t.surface },
                        );
                        paint_icon(
                            ui.painter(),
                            icon(row.source),
                            c,
                            15.,
                            if active { t.bg } else { t.text_secondary },
                        );
                    }
                    let sub = !p.dense && !row.detail.is_empty() && row.source != Emoji;
                    let text_rect =
                        Rect::from_min_max(r.min + vec2(45., 0.), r.max - vec2(137., 0.));
                    let paint = ui.painter().with_clip_rect(text_rect);
                    let title = row.title.lines().next().unwrap_or("");
                    paint.text(
                        text_rect.left_center() - vec2(0., if sub { 8. } else { 0. }),
                        Align2::LEFT_CENTER,
                        title,
                        font_semibold(13.),
                        t.text_primary,
                    );
                    if sub {
                        paint.text(
                            text_rect.left_center() + vec2(0., 9.),
                            Align2::LEFT_CENTER,
                            row.detail.lines().next().unwrap_or(""),
                            font_medium(11.),
                            t.text_secondary,
                        );
                    }
                    let pinned = row.key().is_some_and(|k| p.pinned.contains(&k));
                    if pinned {
                        paint_icon(
                            ui.painter(),
                            Icon::Pin,
                            r.right_center() - vec2(122., 0.),
                            13.,
                            t.accent,
                        );
                    }
                    ui.painter().text(
                        r.right_center() - vec2(12., 0.),
                        Align2::RIGHT_CENTER,
                        if matches!(row.action, Action::Browse(_)) {
                            "Browse ›"
                        } else {
                            row.source.label()
                        },
                        font_medium(11.),
                        if active {
                            t.text_primary
                        } else {
                            t.text_secondary
                        },
                    );
                    if !row.detail.is_empty() {
                        response.on_hover_text(&row.detail);
                    }
                }
            });
        }
        ui.add_space(2.);
        widgets::row_divider(ui, t);
        if let Some(row) = rows.get(self.selected) {
            if enter {
                run = Some(self.selected);
            }
            if ctrl && key(Key::P) {
                pin = Some(self.selected);
            }
            if ctrl && key(Key::E) {
                if let Some(id) = row.key() {
                    let label = p.keywords.get(&id).cloned().unwrap_or_default();
                    self.editing = Some((id, label));
                }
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
            }
            if ctrl && key(Key::O) {
                if let Action::Path(path) = &row.action {
                    if let Some(parent) = path.parent() {
                        platform::open_path_or_url(&parent.to_string_lossy());
                        self.open = false;
                    }
                }
            }
            if ctrl && key(Key::C) && self.query.is_empty() {
                if let Action::Path(path) = &row.action {
                    ctx.copy_text(path.to_string_lossy().into_owned());
                }
            }
            if ctrl && key(Key::Space) {
                if let Action::Path(path) = &row.action {
                    let path = path.clone();
                    self.preview = None;
                    let load_ctx = ctx.clone();
                    let (tx, rx) = mpsc::channel();
                    self.image_rx = Some(rx);
                    self.worker(&ctx, move || {
                        if commands::file_type(&path) == "Images" {
                            if let Ok(reader) = image::ImageReader::open(&path) {
                                if let Ok((w, h)) = reader.into_dimensions() {
                                    if w.saturating_mul(h) <= 24_000_000 {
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
                                }
                            }
                        }
                        commands::preview(&path)
                    });
                }
            }
        }
        ui.horizontal(|ui| {
            ui.add_space(5.);
            if !self.error.is_empty() {
                ui.add(Label::new(RichText::new(&self.error).color(t.danger)).truncate())
                    .on_hover_text(&self.error);
                return;
            }
            let selected = rows.get(self.selected);
            ui.label(rich_medium(format!("{} results", n), 11., t.text_secondary));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(row) = selected {
                    if widgets::pill_button(
                        ui,
                        &format!("Enter  ·  {}", row.verb()),
                        t.accent_soft,
                        t.text_primary,
                        t,
                    )
                    .clicked()
                    {
                        run = Some(self.selected);
                    }
                    if row.key().is_some() {
                        ui.label(rich_medium(
                            "Ctrl P   Pin     Ctrl E   Keywords",
                            11.,
                            t.text_secondary,
                        ));
                    }
                    if matches!(row.action, Action::Path(_)) {
                        ui.label(rich_medium(
                            "Ctrl O   Folder     Ctrl Space   Preview",
                            11.,
                            t.text_secondary,
                        ));
                    }
                }
                if !selected.is_some_and(|r| matches!(r.action, Action::Path(_))) {
                    ui.label(rich_medium("↑ ↓   Navigate", 11., t.text_secondary));
                }
            });
        });
        if let Some(i) = run {
            self.error.clear();
            let row = &rows[i];
            if let Err(e) = self.execute(&row.action, p, state, &ctx) {
                self.error = e;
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

    fn ask(&mut self, text: String, p: &Preferences, ctx: &Context) {
        self.source = Some(Chat);
        self.history.push(("user".into(), text));
        self.query.clear();
        self.focus = true;
        let mut history = self.history.clone();
        if !p.instructions.trim().is_empty() {
            history.insert(0, ("system".into(), p.instructions.clone()));
        }
        let model = p.model.clone();
        self.worker(ctx, move || commands::chat(&model, &history));
    }
    fn worker(
        &mut self,
        ctx: &Context,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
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
                let enabled = state.lock().map(|st| st.controls.wifi_enabled).unwrap_or(false);
                crate::services::system_controls::set_wifi(state, !enabled);
            }
            Action::ToggleBluetooth => {
                let powered = state
                    .lock()
                    .map(|st| st.controls.bluetooth_powered)
                    .unwrap_or(false);
                crate::services::system_controls::set_bluetooth(state, !powered);
            }
            Action::KeepAwake => {
                crate::services::system_controls::toggle_keep_awake(state);
            }
            Action::ScreenOff => {
                crate::services::system_controls::turn_screen_off();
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
        ctx.request_repaint();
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

