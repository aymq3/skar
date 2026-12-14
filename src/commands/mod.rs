//! Data and providers for Skar's on-demand command palette.
mod calc;
#[cfg(windows)]
pub mod desktop;
#[cfg(target_os = "linux")]
#[path = "desktop_linux.rs"]
pub mod desktop;
pub mod menu;

use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Apps,
    Files,
    Windows,
    Tabs,
    Workspaces,
    Clipboard,
    Snippets,
    Emoji,
    Calculator,
    Fonts,
    Audio,
    System,
    Links,
    Scripts,
    Dictation,
    Chat,
}
use Source::*;

pub const SOURCES: &[(Source, &str, &str)] = &[
    (Apps, "Applications", "Launch"),
    (Files, "Files", "Open"),
    #[cfg(any(windows, target_os = "linux"))]
    (Windows, "Windows", "Switch"),
    #[cfg(any(windows, target_os = "linux"))]
    (Tabs, "Browser tabs", "Switch"),
    #[cfg(any(windows, target_os = "linux"))]
    (Workspaces, "Virtual desktops", "Switch"),
    (Clipboard, "Clipboard", "Copy"),
    (Snippets, "Snippets", "Copy"),
    (Emoji, "Emoji", "Copy"),
    (Calculator, "Calculator", "Copy"),
    (Fonts, "Fonts", "Preview"),
    (Audio, "Audio", "Adjust"),
    (System, "System", "Open"),
    (Links, "Quicklinks", "Open"),
    (Scripts, "Script commands", "Run"),
    #[cfg(any(windows, target_os = "linux"))]
    (Dictation, "Dictation", "Start"),
    (Chat, "Local AI chat", "Ask"),
];

impl Source {
    pub fn label(self) -> &'static str {
        SOURCES.iter().find(|s| s.0 == self).map_or("", |s| s.1)
    }
    pub fn action(self) -> &'static str {
        SOURCES.iter().find(|s| s.0 == self).map_or("", |s| s.2)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub value: String,
    pub kind: Source,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub shortcut: usize,
    pub disabled: Vec<Source>,
    pub folder: String,
    pub depth: u8,
    pub rows: u8,
    pub dense: bool,
    pub close_on_blur: bool,
    pub volume_step: u8,
    pub precision: u8,
    pub entries: Vec<Entry>,
    pub pinned: Vec<String>,
    pub model: String,
    pub fuzzy: bool,
    pub remember_math: bool,
    pub files_in_root: bool,
    pub clipboard_paused: bool,
    pub clipboard_limit: u8,
    pub keywords: std::collections::BTreeMap<String, String>,
    pub instructions: String,
    pub script_dir: String,
    pub paste: bool,
}
#[cfg(any(windows, target_os = "linux"))]
pub const SHORTCUTS: &[&str] = &[
    "Off",
    "Ctrl + Alt + Space",
    "Alt + Space",
    "Ctrl + Shift + Space",
    "Ctrl + Alt + K",
];
#[cfg(any(windows, target_os = "linux"))]
pub const CAPTURE_SHORTCUTS: &[&str] = &[
    "Off",
    "Print Screen",
    "Shift + Print Screen",
    "Ctrl + Alt + S",
    "Super + Shift + S",
];
impl Default for Preferences {
    fn default() -> Self {
        Self {
            shortcut: 1,
            disabled: vec![Chat, Tabs, Scripts],
            folder: String::new(),
            depth: 4,
            rows: 7,
            dense: false,
            close_on_blur: true,
            remember_math: true,
            volume_step: 2,
            precision: 8,
            model: "llama3.2".into(),
            pinned: vec![],
            fuzzy: true,
            files_in_root: true,
            clipboard_paused: false,
            clipboard_limit: 35,
            keywords: Default::default(),
            instructions: String::new(),
            script_dir: String::new(),
            paste: false,
            entries: vec![
                Entry {
                    name: "Today's date".into(),
                    value: "{date}".into(),
                    kind: Snippets,
                },
                Entry {
                    name: "Current time".into(),
                    value: "{time}".into(),
                    kind: Snippets,
                },
                Entry {
                    name: "Search the web".into(),
                    value: "https://www.google.com/search?q={query}".into(),
                    kind: Links,
                },
            ],
        }
    }
}
impl Preferences {
    pub fn enabled(&self, src: Source) -> bool {
        !self.disabled.contains(&src)
    }
}

pub fn expand(template: &str, query: &str) -> String {
    let now = Local::now();
    template
        .replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{time}", &now.format("%H:%M").to_string())
        .replace("{query}", query)
}

pub fn link(template: &str, query: &str) -> Option<String> {
    let value = template.replace("{query}", &urlencoding::encode(query));
    let url = url::Url::parse(&value).ok()?;
    matches!(url.scheme(), "https" | "http").then(|| url.to_string())
}

pub fn score(name: &str, query: &str, fuzzy: bool) -> Option<usize> {
    if query.is_empty() {
        return Some(0);
    }
    let name = name.to_lowercase();
    if name == query {
        return Some(0);
    }
    if name.starts_with(query) {
        return Some(1);
    }
    if let Some(i) = name.find(query) {
        return Some(2 + i.min(50));
    }
    if !fuzzy || query.len() < 2 {
        return None;
    }
    let mut chars = name.chars();
    let mut cost = 100;
    for c in query.chars() {
        cost += chars.position(|v| v == c)?;
    }
    Some(cost)
}

pub fn calculate(q: &str, precision: u8) -> Option<String> {
    calc::evaluate(q, precision)
}

pub fn emojis() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("emoji.txt")
        .lines()
        .filter_map(|s| s.split_once(' '))
}

#[derive(Debug, Clone)]
pub struct Item {
    pub source: Source,
    pub name: String,
    pub path: PathBuf,
}

fn visit(dir: &Path, source: Source, depth: u8, items: &mut Vec<Item>) {
    let Ok(entries) = dir.read_dir() else { return };
    for e in entries.flatten() {
        if items.len() >= 25000 {
            return;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target" | "AppData") {
            continue;
        }
        let Ok(ty) = e.file_type() else { continue };
        let path = e.path();
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            if depth > 0 {
                visit(&path, source, depth - 1, items);
            }
            continue;
        }
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if !ty.is_file()
            || (source == Apps && !matches!(ext.as_str(), "lnk" | "desktop"))
            || (source == Fonts && !matches!(ext.as_str(), "otf" | "ttf" | "ttc"))
        {
            continue;
        }
        let name = if source == Scripts {
            if !matches!(ext.as_str(), "py" | "ps1" | "js" | "sh") {
                continue;
            }
            use std::io::Read;
            let Ok(file) = std::fs::File::open(&path) else {
                continue;
            };
            let mut header = Vec::new();
            if file.take(8192).read_to_end(&mut header).is_err() {
                continue;
            }
            let Some(title) = script_title(&String::from_utf8_lossy(&header)) else {
                continue;
            };
            title
        } else if source == Files {
            name
        } else if source == Apps && ext == "desktop" {
            match desktop_entry_name(&path) {
                Some(title) => title,
                None => continue,
            }
        } else {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        };
        items.push(Item { source, name, path });
    }
}

/// Display name of a launchable freedesktop entry, or `None` for hidden entries.
fn desktop_entry_name(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_desktop_entry(&text)
}

fn parse_desktop_entry(text: &str) -> Option<String> {
    let mut in_entry = false;
    let mut name = None;
    let mut kind_ok = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match (key.trim(), value.trim()) {
            ("NoDisplay" | "Hidden", "true") => return None,
            ("Type", kind) => kind_ok = kind == "Application",
            ("Name", v) if !v.is_empty() => name = Some(v.to_string()),
            _ => {}
        }
    }
    name.filter(|_| kind_ok)
}

fn script_title(header: &str) -> Option<String> {
    let field = |key: &str| {
        header.lines().take(50).find_map(|line| {
            let line = line.trim_start_matches([' ', '#', '/', ';', '\t']);
            let line = line
                .strip_prefix("@vicinae.")
                .or_else(|| line.strip_prefix("@raycast."))?;
            let (k, value) = line.split_once(char::is_whitespace)?;
            (k == key && !value.trim().is_empty()).then(|| value.trim().to_string())
        })
    };
    if field("schemaVersion")? != "1" {
        return None;
    }
    field("title")
}

pub fn file_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "txt" | "pdf" | "md" | "doc" | "docx" | "xlsx" | "xls" | "pptx" | "csv" | "odt" | "tex" => {
            "Documents"
        }
        "jpg" | "jpeg" | "bmp" | "png" | "webp" | "svg" | "gif" | "heic" | "avif" => "Images",
        "mp3" | "wav" | "m4a" | "aac" | "mp4" | "webm" | "mkv" | "mov" | "avi" | "flac" => "Media",
        "zip" | "rar" | "gz" | "7z" | "tar" => "Archives",
        _ => "Other",
    }
}

pub fn preview(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    let mut text = format!("{}\n{} bytes\n", path.display(), meta.len());
    if let Ok(date) = meta.modified() {
        text.push_str(&format!(
            "Modified {}\n",
            chrono::DateTime::<Local>::from(date).format("%Y-%m-%d %H:%M")
        ));
    }
    let mut buf = Vec::new();
    file.take(16384)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if !buf.contains(&0) {
        text.push('\n');
        text.push_str(&String::from_utf8_lossy(&buf));
    }
    Ok(text)
}

pub fn index(p: &Preferences, source: Source) -> Vec<Item> {
    let mut roots = Vec::new();
    match source {
        Scripts if Path::new(&p.script_dir).is_absolute() => {
            roots.push(PathBuf::from(&p.script_dir))
        }
        Files if !p.folder.trim().is_empty() => roots.push(PathBuf::from(p.folder.trim())),
        Files => roots.extend(
            [
                dirs::desktop_dir(),
                dirs::document_dir(),
                dirs::download_dir(),
            ]
            .into_iter()
            .flatten(),
        ),
        #[cfg(windows)]
        Apps => {
            for k in ["APPDATA", "ProgramData"] {
                if let Some(dir) = std::env::var_os(k) {
                    roots.push(Path::new(&dir).join(r"Microsoft\Windows\Start Menu\Programs"));
                }
            }
        }
        #[cfg(windows)]
        Fonts => {
            if let Some(dir) = std::env::var_os("WINDIR") {
                roots.push(Path::new(&dir).join("Fonts"));
            }
            if let Some(dir) = dirs::data_local_dir() {
                roots.push(dir.join(r"Microsoft\Windows\Fonts"));
            }
        }
        #[cfg(not(windows))]
        Apps | Fonts => {
            let subdir = if source == Apps {
                "applications"
            } else {
                "fonts"
            };
            // User entries first so they win over same-named system entries.
            if let Some(dir) = dirs::data_local_dir() {
                roots.push(dir.join(subdir));
                if source == Apps {
                    roots.push(dir.join("flatpak/exports/share/applications"));
                }
            }
            roots.push(Path::new("/usr/local/share").join(subdir));
            roots.push(Path::new("/usr/share").join(subdir));
            if source == Apps {
                roots.push("/var/lib/flatpak/exports/share/applications".into());
                roots.push("/var/lib/snapd/desktop/applications".into());
            }
        }
        _ => {}
    }
    let mut items = vec![];
    for root in roots {
        visit(
            &root,
            source,
            match source {
                Files => p.depth.min(10),
                Scripts => 5,
                _ => 8,
            },
            &mut items,
        );
    }
    // A user .desktop file overrides the system one with the same file name.
    if source == Apps {
        let mut seen = std::collections::HashSet::new();
        items.retain(|i| seen.insert(i.path.file_name().map(|f| f.to_os_string())));
    }
    items.sort_by_cached_key(|v| v.name.to_lowercase());
    items.dedup_by(|a, b| a.path == b.path);
    items
}

pub fn script(value: &str) -> Result<String, String> {
    use std::process::Command;
    let path = Path::new(value);
    if !path.is_absolute() || !path.is_file() {
        return Err("Choose an existing script in Settings".into());
    }
    let mut cmd = match path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "py" => {
            let mut c = Command::new(if cfg!(windows) { "python" } else { "python3" });
            c.arg(path);
            c
        }
        "js" => {
            let mut c = Command::new("node");
            c.arg(path);
            c
        }
        #[cfg(windows)]
        "ps1" => {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-File"]).arg(path);
            c
        }
        _ => Command::new(path),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let result = cmd.output().map_err(|e| e.to_string())?;
    let bytes = if result.status.success() {
        result.stdout
    } else {
        result.stderr
    };
    let text = String::from_utf8_lossy(&bytes)
        .chars()
        .take(32768)
        .collect::<String>();
    Ok(if text.trim().is_empty() {
        result.status.to_string()
    } else {
        text
    })
}

pub fn chat(model: &str, history: &[(String, String)]) -> Result<String, String> {
    let messages: Vec<_> = history
        .iter()
        .map(|(role, content)| serde_json::json!({"role":role,"content":content}))
        .collect();
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(120))
        .build();
    let response = agent
        .post("http://127.0.0.1:11434/api/chat")
        .send_json(serde_json::json!({"model":model,"messages":messages,"stream":false}))
        .map_err(|e| format!("Check Ollama and model {model}. {e}"))?;
    let body: serde_json::Value = response.into_json().map_err(|e| e.to_string())?;
    body["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "No reply from the local model".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_desktop_entries() {
        let entry = "[Desktop Entry]\nType=Application\nName=Firefox Web Browser\nName[de]=Firefox\n[Desktop Action new]\nName=New Window\n";
        assert_eq!(parse_desktop_entry(entry).as_deref(), Some("Firefox Web Browser"));
        assert_eq!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=X\nNoDisplay=true"), None);
        assert_eq!(parse_desktop_entry("[Desktop Entry]\nType=Link\nName=X"), None);
    }

    #[test]
    fn matching_and_templates() {
        assert!(score("Visual Studio Code", "vsc", true).is_some());
        assert_eq!(score("Visual Studio Code", "vsc", false), None);
        assert!(score("Code", "code", true) < score("My code", "code", true));
        assert_eq!(expand("Hi {query}", "Skar"), "Hi Skar");
        assert_eq!(link("file:///x", ""), None);
        assert_eq!(
            link("https://example.org/?q={query}", "a&b").unwrap(),
            "https://example.org/?q=a%26b"
        );
    }
    #[test]
    fn finds_only_versioned_script_commands() {
        assert_eq!(
            script_title("# @vicinae.schemaVersion 1\n# @vicinae.title Build docs").as_deref(),
            Some("Build docs")
        );
        assert_eq!(
            script_title("// @raycast.schemaVersion 1\n// @raycast.title Check").as_deref(),
            Some("Check")
        );
        assert_eq!(script_title("# @vicinae.title Missing version"), None);
        assert_eq!(
            script_title("# @vicinae.schemaVersion 2\n# @vicinae.title Test"),
            None
        );
    }
    #[test]
    fn preview_and_filters() {
        assert_eq!(file_type(Path::new("report.PDF")), "Documents");
        assert_eq!(file_type(Path::new("photo.JPEG")), "Images");
        assert!(preview(Path::new("Cargo.toml"))
            .unwrap()
            .contains("[dependencies]"));
    }
    #[test]
    fn defaults_and_saved_options() {
        let mut p: Preferences = serde_json::from_str("{}").unwrap();
        assert!(!p.enabled(Chat) && !p.enabled(Tabs));
        p.disabled.push(Files);
        p.entries.push(Entry {
            name: "test".into(),
            value: "123".into(),
            kind: Snippets,
        });
        assert_eq!(
            serde_json::from_str::<Preferences>(&serde_json::to_string(&p).unwrap()).unwrap(),
            p
        );
    }
}
