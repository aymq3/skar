//! AI coding agent detector and status monitor.
//!
//! Three layers feed one list:
//! 1. **Processes**: every running agent gets a row, shown as "Open" when nothing more is known.
//! 2. **Session files** ([`sessions`] and the Codex/OpenCode readers below) say what it is doing.
//! 3. **Hooks** ([`hooks`]) report changes instantly through `POST 127.0.0.1:47630/agent-event`.
//!
//! Desktop notifications add to these for apps without either.

pub mod hooks;
mod sessions;

use crate::state::{AppStateHandle, SharedState};
use chrono::{DateTime, Local};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Scanning every process is the watcher's main cost, so it runs less often than the
/// session-file checks: hooks still arrive instantly.
const PROCESS_SCAN_INTERVAL: Duration = Duration::from_secs(4);
/// Hooks announce new sessions themselves, so the scan only has to notice ones that quit.
const CONNECTED_SCAN_INTERVAL: Duration = Duration::from_secs(8);
/// How long a hook may wait for the scan to find its process.
const HOOK_PROCESS_GRACE: Duration = Duration::from_secs(15);
/// A session that said goodbye may take a moment to quit.
const ENDED_GRACE: Duration = Duration::from_secs(12);
/// The tool's own status file can lag this far behind its hook.
const REGISTRY_LAG: Duration = Duration::from_secs(4);
const BRIDGE_PORT: u16 = 47630;
const FINISHED_RETENTION_SECS: i64 = 15 * 60;
const HOOK_TTL_SECS: u64 = 30 * 60;
const RUNNING_ACTIVITY_TIMEOUT_SECS: i64 = 3 * 60;
const CODEX_INITIAL_TAIL_BYTES: u64 = 2 * 1024 * 1024;

/// `SKAR_AGENT_PORT` lets a development build run next to an installed Skar.
fn bridge_addr() -> SocketAddr {
    let port = std::env::var("SKAR_AGENT_PORT")
        .ok()
        .and_then(|port| port.parse().ok())
        .unwrap_or(BRIDGE_PORT);
    SocketAddr::from(([127, 0, 0, 1], port))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HarnessKind {
    ClaudeCode,
    ClaudeDesktop,
    CodexCli,
    GeminiCli,
    OpenCode,
    Aider,
    /// The terminal app, `grok`. Cursor was renamed to Grok Build in November 2026.
    GrokBuild,
    GrokDesktop,
    Windsurf,
    CopilotCli,
    Cline,
    Goose,
    T3Code,
    Antigravity,
}

impl HarnessKind {
    pub fn display_name(self) -> &'static str {
        match self {
            HarnessKind::ClaudeCode => "Claude Code",
            HarnessKind::ClaudeDesktop => "Claude Desktop",
            HarnessKind::CodexCli => "Codex CLI",
            HarnessKind::GeminiCli => "Gemini CLI",
            HarnessKind::OpenCode => "OpenCode",
            HarnessKind::Aider => "Aider",
            HarnessKind::GrokBuild => "Grok Build",
            HarnessKind::GrokDesktop => "Grok Build Desktop",
            HarnessKind::Windsurf => "Windsurf",
            HarnessKind::CopilotCli => "Copilot CLI",
            HarnessKind::Cline => "Cline",
            HarnessKind::Goose => "Goose",
            HarnessKind::T3Code => "T3 Code",
            HarnessKind::Antigravity => "Antigravity",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            HarnessKind::ClaudeCode => "claude-code",
            HarnessKind::ClaudeDesktop => "claude-desktop",
            HarnessKind::CodexCli => "codex",
            HarnessKind::GeminiCli => "gemini-cli",
            HarnessKind::OpenCode => "opencode",
            HarnessKind::Aider => "aider",
            HarnessKind::GrokBuild => "grok-build",
            HarnessKind::GrokDesktop => "grok-desktop",
            HarnessKind::Windsurf => "windsurf",
            HarnessKind::CopilotCli => "copilot",
            HarnessKind::Cline => "cline",
            HarnessKind::Goose => "goose",
            HarnessKind::T3Code => "t3code",
            HarnessKind::Antigravity => "antigravity",
        }
    }

    pub fn accent_rgb(self) -> [u8; 3] {
        match self {
            HarnessKind::ClaudeCode | HarnessKind::ClaudeDesktop => [217, 119, 87], // warm terracotta
            HarnessKind::CodexCli => [16, 185, 129],    // emerald
            HarnessKind::GeminiCli => [96, 165, 250],   // sky blue
            HarnessKind::OpenCode => [168, 85, 247],    // violet
            HarnessKind::Aider => [52, 211, 153],       // mint
            HarnessKind::GrokBuild | HarnessKind::GrokDesktop => [148, 163, 184], // silver-slate
            HarnessKind::Windsurf => [45, 212, 191],    // teal
            HarnessKind::CopilotCli => [129, 140, 248], // indigo
            HarnessKind::Cline => [251, 146, 60],       // orange
            HarnessKind::Goose => [244, 114, 182],      // rose
            HarnessKind::T3Code => [232, 121, 249],     // fuchsia
            HarnessKind::Antigravity => [66, 133, 244], // electric blue
        }
    }

    pub fn from_hint(raw: &str) -> Option<Self> {
        let s = raw.trim().to_lowercase();
        if s.is_empty() {
            return None;
        }
        if s.contains("claude") && s.contains("desktop") {
            Some(HarnessKind::ClaudeDesktop)
        } else if s.contains("claude") {
            Some(HarnessKind::ClaudeCode)
        } else if s.contains("codex") {
            Some(HarnessKind::CodexCli)
        } else if s.contains("gemini") {
            Some(HarnessKind::GeminiCli)
        } else if s.contains("opencode") || s.contains("open-code") {
            Some(HarnessKind::OpenCode)
        } else if s.contains("aider") {
            Some(HarnessKind::Aider)
        } else if s.contains("grok-desktop") || (s.contains("cursor") && s != "cursor-agent") {
            Some(HarnessKind::GrokDesktop)
        } else if s.contains("grok") || s == "cursor-agent" {
            Some(HarnessKind::GrokBuild)
        } else if s.contains("windsurf") || s.contains("codeium") {
            Some(HarnessKind::Windsurf)
        } else if s.contains("copilot") {
            Some(HarnessKind::CopilotCli)
        } else if s.contains("cline") || s.contains("claude-dev") {
            Some(HarnessKind::Cline)
        } else if s.contains("goose") {
            Some(HarnessKind::Goose)
        } else if s.contains("t3code") || s.contains("t3-code") || s.contains("t3 code") || s == "t3"
        {
            Some(HarnessKind::T3Code)
        } else if s.contains("antigravity") || s == "agy" {
            Some(HarnessKind::Antigravity)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    NeedsAttention,
    Running,
    Finished,
    /// The program is running, but nothing says what it is doing.
    Open,
}

impl AgentStatus {
    pub fn sort_rank(self) -> u8 {
        match self {
            AgentStatus::NeedsAttention => 0,
            AgentStatus::Running => 1,
            AgentStatus::Finished => 2,
            AgentStatus::Open => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgentStatus::NeedsAttention => "Needs Attention",
            AgentStatus::Running => "Running",
            AgentStatus::Finished => "Finished",
            AgentStatus::Open => "Open",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectionSource {
    Process,
    SessionLog,
    Notification,
    Hook,
}

#[derive(Debug, Clone)]
pub struct AgentEntry {
    pub id: String,
    pub harness: HarnessKind,
    pub status: AgentStatus,
    pub workspace: String,
    pub title: Option<String>,
    pub detail: String,
    pub pid: Option<u32>,
    #[allow(dead_code)]
    pub cpu_pct: f32,
    pub started_at: DateTime<Local>,
    pub updated_at: DateTime<Local>,
    pub finished_at: Option<DateTime<Local>>,
    #[allow(dead_code)]
    pub source: DetectionSource,
}

#[derive(Debug, Clone, Deserialize)]
struct HookEventPayload {
    harness: String,
    session_id: Option<String>,
    cwd: Option<String>,
    status: String,
    detail: Option<String>,
    title: Option<String>,
    /// Sent by Skar's own hook command, so the row can follow its process.
    #[serde(default)]
    managed: bool,
    /// Sent by the tool's desktop app, which has a single row.
    #[serde(default)]
    desktop: bool,
}

#[derive(Debug, Clone)]
struct HookRecord {
    id: String,
    harness: HarnessKind,
    status: AgentStatus,
    workspace: String,
    detail: String,
    title: Option<String>,
    managed: bool,
    received_at: Instant,
    timestamp: DateTime<Local>,
}

struct BridgeStore {
    hooks: HashMap<String, HookRecord>,
    /// Maps agent ID -> timestamp when the user explicitly dismissed it.
    /// The entry stays hidden until a genuinely newer session/hook event occurs strictly after this time.
    dismissed: HashMap<String, SystemTime>,
    /// Sessions that reported their own end, while their process is still quitting.
    ended: HashMap<String, Instant>,
}

static BRIDGE: OnceLock<Mutex<BridgeStore>> = OnceLock::new();

fn bridge() -> &'static Mutex<BridgeStore> {
    BRIDGE.get_or_init(|| {
        Mutex::new(BridgeStore {
            hooks: HashMap::new(),
            dismissed: HashMap::new(),
            ended: HashMap::new(),
        })
    })
}

/// Ready-to-paste shell snippet for Claude Code / Codex / Gemini CLI hooks.
pub fn hook_setup_snippet() -> &'static str {
    r#"curl -sS -X POST http://127.0.0.1:47630/agent-event -H "Content-Type: application/json" -d '{"harness":"claude-code","status":"needs_attention","cwd":"'"$PWD"'","detail":"Waiting for input"}'"#
}

pub fn dismiss_agent(st: &mut SharedState, id: &str) {
    if let Ok(mut b) = bridge().lock() {
        b.hooks.remove(id);
        b.dismissed.insert(id.to_string(), SystemTime::now());
    }
    st.agents.retain(|a| a.id != id);
}

pub fn clear_finished_agents(st: &mut SharedState) {
    let now = SystemTime::now();
    if let Ok(mut b) = bridge().lock() {
        for a in st
            .agents
            .iter()
            .filter(|a| a.status == AgentStatus::Finished)
        {
            b.hooks.remove(&a.id);
            b.dismissed.insert(a.id.clone(), now);
        }
    }
    st.agents.retain(|a| a.status != AgentStatus::Finished);
}

/// Layer 2: Correlate incoming OS desktop notifications with tracked AI harnesses.
pub fn notify_from_os_notification(st: &mut SharedState, app: &str, title: &str, body: &str) {
    let combined = format!("{app} {title} {body}");
    let Some(mut harness) = HarnessKind::from_hint(app) else {
        return;
    };
    // These apps share a name with their terminal tool, which notifies through the terminal.
    let desktop = match harness {
        HarnessKind::ClaudeCode => HarnessKind::ClaudeDesktop,
        HarnessKind::GrokBuild => HarnessKind::GrokDesktop,
        other => other,
    };
    let desktop_id = app_entry_id(desktop);
    if st.agents.iter().any(|a| a.id == desktop_id) {
        harness = desktop;
    }

    let lower = combined.to_lowercase();
    let status = if lower.contains("permission")
        || lower.contains("approv")
        || lower.contains("waiting")
        || lower.contains("input")
        || lower.contains("question")
        || lower.contains("attention")
        || lower.contains("confirm")
        || lower.contains("failed")
        || lower.contains("error")
    {
        AgentStatus::NeedsAttention
    } else if lower.contains("finish")
        || lower.contains("complet")
        || lower.contains("done")
        || lower.contains("ready")
    {
        AgentStatus::Finished
    } else {
        return;
    };

    let detail_raw = if !body.trim().is_empty() {
        body.trim()
    } else if !title.trim().is_empty() {
        title.trim()
    } else {
        status.label()
    };
    let detail: String = detail_raw.chars().take(64).collect();
    let now = Local::now();

    // A desktop app has one row, so its notifications belong there.
    let app_id = app_entry_id(harness);
    if st.agents.iter().any(|a| a.id == app_id) {
        let record = HookRecord {
            id: app_id,
            harness,
            status,
            workspace: String::new(),
            detail,
            title: None,
            managed: true,
            received_at: Instant::now(),
            timestamp: now,
        };
        upsert_hook_into_state(&mut st.agents, &record);
        if let Ok(mut b) = bridge().lock() {
            b.dismissed.remove(&record.id);
            b.hooks.insert(record.id.clone(), record);
        }
        return;
    }

    // Notifications without a session ID may only update their own row.
    let id = format!("notif-{}", harness.slug());
    if let Some(existing) = st.agents.iter_mut().find(|a| a.id == id) {
        existing.status = status;
        existing.detail = detail.clone();
        existing.updated_at = now;
        existing.source = DetectionSource::Notification;
        if status == AgentStatus::Finished {
            existing.finished_at = Some(now);
        } else {
            existing.finished_at = None;
        }
    } else {
        st.agents.push(AgentEntry {
            id: id.clone(),
            harness,
            status,
            workspace: String::new(),
            title: None,
            detail: detail.clone(),
            pid: None,
            cpu_pct: 0.0,
            started_at: now,
            updated_at: now,
            finished_at: (status == AgentStatus::Finished).then_some(now),
            source: DetectionSource::Notification,
        });
    }

    sort_agents(&mut st.agents);
}

pub fn spawn_agents_service(state: AppStateHandle) {
    // Layer 3: Local HTTP hook bridge on 127.0.0.1:47630
    let bridge_state = state.clone();
    thread::Builder::new()
        .name("agents-bridge".into())
        .spawn(move || run_bridge_server(bridge_state))
        .ok();

    // Layer 1: Process + session-log watcher
    thread::Builder::new()
        .name("agents-watcher".into())
        .spawn(move || run_watcher(state))
        .ok();
}

fn run_bridge_server(state: AppStateHandle) {
    let Ok(listener) = TcpListener::bind(bridge_addr()) else {
        if let Ok(mut st) = state.lock() {
            st.push_notification(
                "Skar",
                "Agents Bridge unavailable",
                "Port 47630 is in use by another app.",
                false,
                false,
            );
        }
        return;
    };
    for stream in listener.incoming().flatten() {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
        handle_bridge_connection(stream, &state);
    }
}

fn handle_bridge_connection(mut stream: std::net::TcpStream, state: &AppStateHandle) {
    let Some((req, body)) = super::read_http_request(&mut stream, 16 * 1024) else {
        return;
    };
    let first_line = req.lines().next().unwrap_or("");

    let (status_line, resp_body) = if first_line.starts_with("OPTIONS ") {
        ("HTTP/1.1 204 No Content", String::new())
    } else if first_line.starts_with("GET /health") {
        ("HTTP/1.1 200 OK", r#"{"ok":true,"service":"skar-agents"}"#.into())
    } else if first_line.starts_with("POST /agent-event") {
        match parse_hook_payload(body.trim()) {
            Some(event) => {
                apply_hook_event(event, state);
                ("HTTP/1.1 200 OK", r#"{"ok":true}"#.into())
            }
            None => (
                "HTTP/1.1 400 Bad Request",
                r#"{"ok":false,"error":"invalid agent-event payload"}"#.into(),
            ),
        }
    } else {
        ("HTTP/1.1 404 Not Found", r#"{"ok":false}"#.into())
    };

    let response = format!(
        "{status_line}\r\n\
         Content-Type: application/json\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{}",
        resp_body.len(),
        resp_body
    );
    let _ = stream.write_all(response.as_bytes());
}

enum HookEvent {
    /// The session went quiet a while ago.
    Settled(String),
    Update(HookRecord),
    /// The session was closed, so its row goes away.
    Ended(String),
}

/// A turn can end without saying so. If it did say, its row already shows how it went.
fn settled(record: HookRecord) -> Option<HookRecord> {
    (record.status == AgentStatus::Running).then(|| HookRecord {
        status: AgentStatus::Finished,
        detail: AgentStatus::Finished.label().to_string(),
        received_at: Instant::now(),
        timestamp: Local::now(),
        ..record
    })
}

fn apply_hook_event(event: HookEvent, state: &AppStateHandle) {
    match event {
        HookEvent::Settled(id) => {
            let running = bridge().lock().ok().and_then(|b| b.hooks.get(&id).cloned());
            if let Some(record) = running.and_then(settled) {
                apply_hook_event(HookEvent::Update(record), state);
            }
        }
        HookEvent::Update(mut record) => {
            if let Ok(mut b) = bridge().lock() {
                // Only some events carry the title.
                if record.title.is_none() {
                    record.title = b.hooks.get(&record.id).and_then(|old| old.title.clone());
                }
                // A new session must not bring back a row the user dismissed.
                if record.status != AgentStatus::Open {
                    b.dismissed.remove(&record.id);
                }
                b.ended.remove(&record.id);
                b.hooks.insert(record.id.clone(), record.clone());
            }
            if let Ok(mut st) = state.lock() {
                // The first prompt gives an open window its session, so one row becomes the other.
                let prefix = format!("pid-{}-", record.harness.slug());
                let mut unnamed = st.agents.iter().filter(|a| a.id.starts_with(&prefix));
                let only = unnamed.next().map(|a| a.id.clone());
                if unnamed.next().is_none() && !st.agents.iter().any(|a| a.id == record.id) {
                    st.agents.retain(|a| Some(&a.id) != only.as_ref());
                }
                upsert_hook_into_state(&mut st.agents, &record);
            }
        }
        HookEvent::Ended(id) => {
            if let Ok(mut b) = bridge().lock() {
                b.hooks.remove(&id);
                b.ended.insert(id.clone(), Instant::now());
            }
            if let Ok(mut st) = state.lock() {
                st.agents.retain(|a| a.id != id);
            }
        }
    }
}

fn parse_hook_payload(body: &str) -> Option<HookEvent> {
    let payload: HookEventPayload = serde_json::from_str(body).ok()?;
    let harness = HarnessKind::from_hint(&payload.harness)?;
    let workspace = payload
        .cwd
        .as_deref()
        .map(workspace_name_from_path)
        .unwrap_or_default();
    let id = match payload.session_id.as_deref().map(str::trim) {
        _ if payload.desktop => app_entry_id(harness),
        Some(sid) if !sid.is_empty() => session_entry_id(harness, sid),
        _ if !workspace.is_empty() => format!("hook-{}-{workspace}", harness.slug()),
        _ => format!("hook-{}", harness.slug()),
    };
    if payload.status.trim().eq_ignore_ascii_case("ended") {
        return Some(HookEvent::Ended(id));
    }
    if payload.status.trim().eq_ignore_ascii_case("settled") {
        return Some(HookEvent::Settled(id));
    }
    let status = parse_status_str(&payload.status)?;
    let detail = payload
        .detail
        .map(|d| d.trim().chars().take(64).collect::<String>())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| status.label().to_string());
    Some(HookEvent::Update(HookRecord {
        id,
        harness,
        status,
        workspace,
        detail,
        title: payload.title.as_deref().and_then(agent_title),
        managed: payload.managed,
        received_at: Instant::now(),
        timestamp: Local::now(),
    }))
}

fn parse_status_str(raw: &str) -> Option<AgentStatus> {
    match raw.trim().to_lowercase().as_str() {
        "running" | "working" | "active" | "busy" | "in_progress" => Some(AgentStatus::Running),
        "needs_attention" | "attention" | "waiting" | "waiting_input" | "permission"
        | "approval" | "error" | "blocked" => Some(AgentStatus::NeedsAttention),
        "finished" | "done" | "completed" | "idle" | "stopped" | "stop" => {
            Some(AgentStatus::Finished)
        }
        "open" => Some(AgentStatus::Open),
        _ => None,
    }
}

fn upsert_hook_into_state(agents: &mut Vec<AgentEntry>, rec: &HookRecord) {
    if let Some(existing) = agents.iter_mut().find(|a| a.id == rec.id) {
        if existing.status == AgentStatus::Finished && rec.status != AgentStatus::Finished {
            existing.started_at = rec.timestamp;
        }
        existing.status = rec.status;
        existing.detail = rec.detail.clone();
        if rec.title.is_some() {
            existing.title.clone_from(&rec.title);
        }
        existing.updated_at = rec.timestamp;
        existing.source = DetectionSource::Hook;
        existing.finished_at = (rec.status == AgentStatus::Finished).then_some(rec.timestamp);
    } else {
        agents.push(AgentEntry {
            id: rec.id.clone(),
            harness: rec.harness,
            status: rec.status,
            workspace: rec.workspace.clone(),
            title: rec.title.clone(),
            detail: rec.detail.clone(),
            pid: None,
            cpu_pct: 0.0,
            started_at: rec.timestamp,
            updated_at: rec.timestamp,
            finished_at: (rec.status == AgentStatus::Finished).then_some(rec.timestamp),
            source: DetectionSource::Hook,
        });
    }
    sort_agents(agents);
}

#[derive(Debug, Clone)]
struct SessionSignal {
    status: AgentStatus,
    detail: String,
    modified_age_secs: u64,
    event_time: Option<SystemTime>,
    workspace_hint: Option<String>,
}

#[derive(Debug, Clone)]
struct AgentProcess {
    pid: u32,
    harness: HarnessKind,
    desktop: bool,
    cwd: Option<PathBuf>,
    /// Seconds since the Unix epoch.
    started: u64,
    cpu: f32,
    active_tool: Option<String>,
    has_children: bool,
}

impl AgentProcess {
    fn entry_id(&self) -> String {
        if self.desktop {
            app_entry_id(self.harness)
        } else {
            format!("pid-{}-{}", self.harness.slug(), self.pid)
        }
    }

    fn workspace(&self) -> String {
        // Apps start in whatever folder the launcher uses, which says nothing.
        self.cwd
            .as_ref()
            .filter(|cwd| !self.desktop && dirs::home_dir().as_ref() != Some(cwd))
            .map(|cwd| workspace_name_from_path(&cwd.to_string_lossy()))
            .unwrap_or_default()
    }
}

fn is_alive(process: &sysinfo::Process) -> bool {
    !matches!(
        process.status(),
        sysinfo::ProcessStatus::Zombie | sysinfo::ProcessStatus::Dead
    )
}

/// Looks only at the known agents, so closing one doesn't have to wait for the next full scan.
fn drop_exited(sys: &mut System, processes: &mut Vec<AgentProcess>) {
    let pids: Vec<Pid> = processes.iter().map(|p| Pid::from_u32(p.pid)).collect();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        true,
        ProcessRefreshKind::nothing(),
    );
    processes.retain(|process| {
        sys.process(Pid::from_u32(process.pid))
            .is_some_and(is_alive)
    });
}

fn scan_processes(sys: &mut System) -> Vec<AgentProcess> {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cwd(UpdateKind::OnlyIfNotSet)
            .with_cpu(),
    );
    let self_pid = std::process::id();
    let mut children: HashMap<u32, Vec<(u32, String, f32)>> = HashMap::new();
    let mut matched: HashMap<u32, (Option<u32>, AgentProcess)> = HashMap::new();
    for (pid, process) in sys.processes() {
        let pid = pid.as_u32();
        if pid == self_pid || process.thread_kind().is_some() || !is_alive(process) {
            continue;
        }
        let name = process.name().to_string_lossy().to_string();
        let cmd: Vec<String> = process
            .cmd()
            .iter()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        let exe = process
            .exe()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        let parent = process.parent().map(|parent| parent.as_u32());
        if let Some(parent) = parent {
            children
                .entry(parent)
                .or_default()
                .push((pid, name.clone(), process.cpu_usage()));
        }
        if let Some(harness) = detect_harness(&name, &cmd, &exe) {
            let found = AgentProcess {
                pid,
                harness,
                desktop: is_desktop_app(harness, &name, &cmd, &exe),
                cwd: process.cwd().map(Path::to_owned),
                started: process.start_time(),
                cpu: process.cpu_usage(),
                active_tool: None,
                has_children: false,
            };
            matched.insert(pid, (parent, found));
        }
    }

    let matched_pids: HashSet<u32> = matched.keys().copied().collect();
    let mut found: Vec<AgentProcess> = Vec::new();
    for (parent, process) in matched.values() {
        // A wrapper and the program it starts are one agent. An agent started by a different
        // one, such as Claude Code inside Claude Desktop, is its own.
        let nested = parent
            .and_then(|parent| matched.get(&parent))
            .is_some_and(|(_, parent)| parent.harness == process.harness);
        if nested {
            continue;
        }
        let mut process = process.clone();
        if process.desktop {
            if let Some(app) = found
                .iter_mut()
                .find(|app| app.desktop && app.harness == process.harness)
            {
                app.cpu += process.cpu;
                app.started = app.started.min(process.started);
                continue;
            }
        } else {
            process.active_tool = find_active_child_tool(process.pid, &children, &matched_pids);
            process.has_children = children.contains_key(&process.pid);
        }
        found.push(process);
    }
    found.sort_by_key(|process| (process.started, process.pid));
    found
}

/// What one agent is doing, before it is merged with the row already on screen.
struct Observation {
    id: String,
    workspace: String,
    title: Option<String>,
    status: AgentStatus,
    detail: String,
    /// When the agent last did something; `None` if that isn't known.
    event_time: Option<DateTime<Local>>,
    source: DetectionSource,
}

/// Picks between the session files and the last hook, and falls back to "Open".
fn observe(
    process: &AgentProcess,
    live: sessions::LiveSession,
    hook: Option<&HookRecord>,
    now: DateTime<Local>,
) -> Observation {
    let id = match (&live.id, hook) {
        (Some(session), _) => session_entry_id(process.harness, session),
        (None, Some(hook)) => hook.id.clone(),
        (None, None) => process.entry_id(),
    };
    let mut workspace = live
        .cwd
        .as_deref()
        .map(workspace_name_from_path)
        .unwrap_or_else(|| process.workspace());
    let mut title = live.title;
    if let Some(hook) = hook {
        if workspace.is_empty() {
            workspace.clone_from(&hook.workspace);
        }
        title = title.or_else(|| hook.title.clone());
    }

    // A quiet transcript doesn't prove anything is still happening, or that it stopped.
    let authoritative = live.authoritative;
    let busy = process.active_tool.is_some()
        || (process.harness == HarnessKind::Antigravity && process.has_children);
    let session = live.signal.filter(|signal| {
        authoritative
            || signal.status != AgentStatus::Running
            || signal.modified_age_secs < RUNNING_ACTIVITY_TIMEOUT_SECS as u64
            || busy
    });
    if let Some(hint) = session
        .as_ref()
        .and_then(|signal| signal.workspace_hint.as_ref())
        .filter(|_| workspace.is_empty())
    {
        workspace.clone_from(hint);
    }
    let session = session.map(|signal| {
        let at = signal.event_time.map(DateTime::<Local>::from);
        (signal.status, signal.detail, at, DetectionSource::SessionLog)
    });
    let hook = hook.filter(|hook| {
        if authoritative && hook.received_at.elapsed() > REGISTRY_LAG {
            return false;
        }
        let session_time = session.as_ref().and_then(|(_, _, at, _)| *at);
        session_time.is_none_or(|at| hook.timestamp >= at)
    });

    let latest = hook
        .map(|hook| {
            (
                hook.status,
                hook.detail.clone(),
                Some(hook.timestamp),
                DetectionSource::Hook,
            )
        })
        .or(session)
        // A turn that ended long ago is just an open session.
        .filter(|(status, _, at, _)| {
            *status != AgentStatus::Finished
                || at.is_none_or(|at| (now - at).num_seconds() < FINISHED_RETENTION_SECS)
        })
        .or_else(|| {
            let tool = process.active_tool.as_ref()?;
            Some((
                AgentStatus::Running,
                format!("Running: {tool}"),
                None,
                DetectionSource::Process,
            ))
        });
    let (status, detail, event_time, source) = latest.unwrap_or_else(|| {
        (
            AgentStatus::Open,
            AgentStatus::Open.label().into(),
            None,
            DetectionSource::Process,
        )
    });
    Observation {
        id,
        workspace,
        title,
        status,
        detail,
        event_time,
        source,
    }
}

fn entry_from(
    seen: Observation,
    process: &AgentProcess,
    previous: Option<&AgentEntry>,
    now: DateTime<Local>,
) -> AgentEntry {
    let in_turn =
        |status| matches!(status, AgentStatus::Running | AgentStatus::NeedsAttention);
    let opened_at = DateTime::from_timestamp(process.started as i64, 0)
        .map_or(now, |time| time.with_timezone(&Local));
    let unchanged = previous.filter(|entry| entry.status == seen.status);
    let updated_at = match (seen.event_time, unchanged) {
        (Some(at), _) => at,
        (None, Some(entry)) => entry.updated_at,
        (None, None) if seen.status == AgentStatus::Open => opened_at,
        (None, None) => now,
    };
    // The age on a working row counts from the start of the turn, through any approvals.
    let started_at = match previous {
        _ if seen.status == AgentStatus::Open => opened_at,
        Some(entry) if in_turn(entry.status) || entry.status == seen.status => entry.started_at,
        _ => updated_at,
    };
    AgentEntry {
        id: seen.id,
        harness: process.harness,
        status: seen.status,
        workspace: seen.workspace,
        title: seen
            .title
            .or_else(|| previous.and_then(|entry| entry.title.clone())),
        detail: seen.detail,
        pid: Some(process.pid),
        cpu_pct: process.cpu,
        started_at,
        updated_at,
        finished_at: (seen.status == AgentStatus::Finished).then_some(updated_at),
        source: seen.source,
    }
}

/// Finds the hook of a process whose session ID isn't known, by folder.
fn adopt_hook<'a>(
    process: &AgentProcess,
    only_one: bool,
    hooks: &'a HashMap<String, HookRecord>,
    claimed: &HashSet<String>,
) -> Option<&'a HookRecord> {
    if process.desktop {
        return hooks.get(&app_entry_id(process.harness));
    }
    let workspace = process
        .cwd
        .as_ref()
        .map(|cwd| workspace_name_from_path(&cwd.to_string_lossy()))
        .unwrap_or_default();
    hooks
        .values()
        .filter(|hook| hook.managed && hook.harness == process.harness)
        .filter(|hook| hook.id != app_entry_id(hook.harness) && !claimed.contains(&hook.id))
        .filter(|hook| only_one || hook.workspace == workspace)
        .max_by_key(|hook| hook.received_at)
}

fn live_session(
    process: &AgentProcess,
    processes: &[AgentProcess],
    scanned_at: SystemTime,
    cache: &mut sessions::SignalCache,
    dismissed: &HashMap<String, SystemTime>,
) -> sessions::LiveSession {
    let same_tool = || {
        processes
            .iter()
            .filter(|other| other.harness == process.harness)
    };
    let only_one = same_tool().count() == 1;
    match process.harness {
        HarnessKind::ClaudeCode => sessions::claude_session(
            process.pid,
            process.started,
            process.cwd.as_deref(),
            same_tool().filter(|other| other.cwd == process.cwd).count() == 1,
            cache,
        ),
        HarnessKind::Antigravity if !process.desktop => sessions::agy_session(
            process.pid,
            process.started,
            only_one,
            process.has_children,
            scanned_at,
            cache,
        ),
        // These readers can't tell sessions apart, so they only speak for a single one.
        harness if only_one => sessions::LiveSession {
            signal: inspect_harness_session(
                harness,
                cache,
                dismissed.get(&process.entry_id()).copied(),
            ),
            ..Default::default()
        },
        _ => sessions::LiveSession::default(),
    }
}

/// Codex and OpenCode list their sessions without saying which window each one is in.
fn lists_own_sessions(harness: HarnessKind) -> bool {
    matches!(harness, HarnessKind::CodexCli | HarnessKind::OpenCode)
}

/// The windows of such a tool that none of its sessions accounts for.
fn windows_without_session(
    processes: &[AgentProcess],
    session_folders: &[(HarnessKind, String)],
) -> HashSet<u32> {
    let mut covered: HashMap<&(HarnessKind, String), usize> = HashMap::new();
    for session in session_folders {
        *covered.entry(session).or_default() += 1;
    }
    processes
        .iter()
        .filter(|process| lists_own_sessions(process.harness))
        .filter(|process| {
            if process.desktop {
                // The app's own sessions already show that it is open.
                return !session_folders
                    .iter()
                    .any(|(harness, _)| *harness == process.harness);
            }
            let folder = process
                .cwd
                .as_ref()
                .map(|cwd| workspace_name_from_path(&cwd.to_string_lossy()))
                .unwrap_or_default();
            match covered.get_mut(&(process.harness, folder)) {
                Some(left) if *left > 0 => {
                    *left -= 1;
                    false
                }
                _ => true,
            }
        })
        .map(|process| process.pid)
        .collect()
}

/// Whether a session known only from its hook still belongs in the list.
fn keep_standalone_hook(hook: &HookRecord, processes: &[AgentProcess], now: DateTime<Local>) -> bool {
    if hook.status == AgentStatus::Finished
        && (now - hook.timestamp).num_seconds() >= FINISHED_RETENTION_SECS
    {
        return false;
    }
    if !hook.managed || hook.received_at.elapsed() <= HOOK_PROCESS_GRACE {
        return true;
    }
    // Other tools' sessions are matched to a process, so one left over here has quit.
    let in_turn = matches!(
        hook.status,
        AgentStatus::Running | AgentStatus::NeedsAttention
    );
    lists_own_sessions(hook.harness)
        && (processes.iter().any(|process| process.harness == hook.harness)
            // OpenCode keeps working in the background after its windows close.
            || (hook.harness == HarnessKind::OpenCode && in_turn))
}

#[derive(Default)]
struct Watcher {
    processes: Vec<AgentProcess>,
    scanned_at: Option<(Instant, SystemTime)>,
    /// Rows of live processes as of the last round.
    live: HashMap<String, AgentEntry>,
    /// Agents that quit in the middle of their work.
    exited: HashMap<String, AgentEntry>,
    cache: sessions::SignalCache,
    codex: CodexWatcher,
}

impl Watcher {
    fn poll(&mut self, sys: &mut System) -> Vec<AgentEntry> {
        let interval = if self.only_connected_tools() {
            CONNECTED_SCAN_INTERVAL
        } else {
            PROCESS_SCAN_INTERVAL
        };
        if self
            .scanned_at
            .is_none_or(|(at, _)| at.elapsed() >= interval)
        {
            self.processes = scan_processes(sys);
            self.scanned_at = Some((Instant::now(), SystemTime::now()));
        } else {
            drop_exited(sys, &mut self.processes);
        }
        let scanned_at = self.scanned_at.map_or_else(SystemTime::now, |(_, at)| at);
        let now = Local::now();

        let (hooks, dismissed, ended) = match bridge().lock() {
            Ok(mut b) => {
                b.hooks
                    .retain(|_, hook| hook.received_at.elapsed() < Duration::from_secs(HOOK_TTL_SECS));
                b.ended.retain(|_, at| at.elapsed() < ENDED_GRACE);
                (b.hooks.clone(), b.dismissed.clone(), b.ended.clone())
            }
            Err(_) => Default::default(),
        };

        let codex: Vec<AgentEntry> = self.codex.poll(Instant::now(), now).collect();
        let session_folders: Vec<_> = codex
            .iter()
            .map(|entry| (entry.harness, entry.workspace.clone()))
            .chain(
                hooks
                    .values()
                    .filter(|hook| hook.harness == HarnessKind::OpenCode)
                    .filter(|hook| !dismissed.contains_key(&hook.id))
                    .filter(|hook| keep_standalone_hook(hook, &self.processes, now))
                    .map(|hook| (hook.harness, hook.workspace.clone())),
            )
            .collect();
        let without_session = windows_without_session(&self.processes, &session_folders);

        // Sessions with a known ID claim their hooks first.
        let mut sessions: Vec<_> = self
            .processes
            .iter()
            .filter(|process| {
                !lists_own_sessions(process.harness) || without_session.contains(&process.pid)
            })
            .map(|process| {
                let live = live_session(
                    process,
                    &self.processes,
                    scanned_at,
                    &mut self.cache,
                    &dismissed,
                );
                (process, live)
            })
            .collect();
        sessions.sort_by_key(|(_, live)| live.id.is_none());
        let mut claimed: HashSet<String> = codex.iter().map(|entry| entry.id.clone()).collect();
        let mut live = HashMap::new();
        for (process, session) in sessions {
            let only_one = self
                .processes
                .iter()
                .filter(|other| other.harness == process.harness)
                .count()
                == 1;
            let hook = match &session.id {
                Some(id) => hooks.get(&session_entry_id(process.harness, id)),
                None if lists_own_sessions(process.harness) => None,
                None => adopt_hook(process, only_one, &hooks, &claimed),
            };
            let seen = observe(process, session, hook, now);
            claimed.insert(seen.id.clone());
            if ended.contains_key(&seen.id) {
                continue;
            }
            let previous = self.live.get(&seen.id);
            live.insert(seen.id.clone(), entry_from(seen, process, previous, now));
        }

        // An agent that quit while working is worth a mention; a closed one just goes away.
        let pids: HashSet<u32> = self.processes.iter().map(|process| process.pid).collect();
        for (id, entry) in std::mem::replace(&mut self.live, live) {
            let was_working = matches!(
                entry.status,
                AgentStatus::Running | AgentStatus::NeedsAttention
            );
            let quit = entry.pid.is_some_and(|pid| !pids.contains(&pid));
            if was_working && quit && !ended.contains_key(&id) && !self.live.contains_key(&id) {
                let exited = AgentEntry {
                    status: AgentStatus::Finished,
                    detail: "Session exited".into(),
                    pid: None,
                    cpu_pct: 0.0,
                    updated_at: now,
                    finished_at: Some(now),
                    ..entry
                };
                self.exited.insert(id, exited);
            }
        }
        let live = &self.live;
        self.exited.retain(|id, entry| {
            !live.contains_key(id)
                && !dismissed.contains_key(id)
                && (now - entry.updated_at).num_seconds() < FINISHED_RETENTION_SECS
        });

        let mut out: Vec<AgentEntry> = live
            .values()
            .chain(self.exited.values())
            .cloned()
            .chain(codex)
            .filter(|entry| {
                // A dismissed row stays hidden until the agent does something new. The margin
                // skips writes that were already on their way.
                dismissed.get(&entry.id).is_none_or(|at| {
                    entry.status != AgentStatus::Open
                        && SystemTime::from(entry.updated_at)
                            .duration_since(*at)
                            .is_ok_and(|later| later >= Duration::from_secs(2))
                })
            })
            .collect();

        for hook in hooks.values() {
            if dismissed.contains_key(&hook.id)
                || live.contains_key(&hook.id)
                || self.exited.contains_key(&hook.id)
            {
                continue;
            }
            if !keep_standalone_hook(hook, &self.processes, now) {
                continue;
            }
            let covered = out.iter().find(|entry| entry.id == hook.id);
            if covered.is_none_or(|entry| hook.timestamp >= entry.updated_at) {
                upsert_hook_into_state(&mut out, hook);
            }
        }
        out
    }

    /// Every agent in sight reports its own changes.
    fn only_connected_tools(&self) -> bool {
        !self.processes.is_empty()
            && self.processes.iter().all(|process| {
                hooks::CONNECTABLE.contains(&process.harness)
                    && !process.desktop
                    && hooks::is_connected(process.harness)
            })
    }
}

fn run_watcher(state: AppStateHandle) {
    let mut sys = System::new();
    let mut watcher = Watcher::default();
    loop {
        let tab_enabled = state
            .lock()
            .map(|st| st.config.enabled_tabs.agents)
            .unwrap_or(true);
        if !tab_enabled {
            // Nothing shows agents while their tab is off, so skip the process scan.
            thread::sleep(Duration::from_secs(5));
            continue;
        }
        let mut out = watcher.poll(&mut sys);
        let now = Local::now();
        if let Ok(mut st) = state.lock() {
            out.extend(
                st.agents
                    .iter()
                    .filter(|entry| {
                        entry.source == DetectionSource::Notification
                            && (now - entry.updated_at).num_seconds() < FINISHED_RETENTION_SECS
                    })
                    .cloned(),
            );
            sort_agents(&mut out);
            st.agents = out;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn sort_agents(agents: &mut [AgentEntry]) {
    agents.sort_by(|a, b| {
        a.status
            .sort_rank()
            .cmp(&b.status.sort_rank())
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn find_active_child_tool(
    pid: u32,
    children_map: &HashMap<u32, Vec<(u32, String, f32)>>,
    matched_pids: &HashSet<u32>,
) -> Option<String> {
    let kids = children_map.get(&pid)?;
    for (cpid, cname, ccpu) in kids {
        if matched_pids.contains(cpid) {
            continue;
        }
        let lower = cname.to_lowercase();
        let clean = lower.strip_suffix(".exe").unwrap_or(&lower);
        // Ignore idle shells unless they themselves have a running grandchild.
        if matches!(
            clean,
            "sh" | "bash" | "zsh" | "fish" | "cmd" | "powershell" | "pwsh"
        ) {
            if let Some(grand) = find_active_child_tool(*cpid, children_map, matched_pids) {
                return Some(grand);
            }
            continue;
        }
        if *ccpu >= 0.3
            && matches!(
                clean,
                "cargo"
                    | "rustc"
                    | "npm"
                    | "pnpm"
                    | "yarn"
                    | "bun"
                    | "pytest"
                    | "python"
                    | "python3"
                    | "go"
                    | "git"
                    | "rg"
                    | "make"
                    | "cmake"
                    | "docker"
            )
        {
            return Some(cname.clone());
        }
    }
    None
}

/// Pure, cross-platform harness classifier tested against both Linux and Windows process formats.
pub fn detect_harness(name: &str, cmd: &[String], exe: &str) -> Option<HarnessKind> {
    let name_l = name.trim().to_lowercase();
    let bin = name_l.strip_suffix(".exe").unwrap_or(&name_l);
    let exe_l = exe.to_lowercase().replace('\\', "/");
    let cmd_joined = cmd.join(" ").to_lowercase().replace('\\', "/");

    // Never match Skar itself or search utilities grepping for harness names.
    if bin == "skar"
        || matches!(
            bin,
            "grep" | "rg" | "ripgrep" | "ag" | "ack" | "fd" | "find" | "cat" | "less" | "tail"
                | "head" | "ps" | "top" | "htop" | "btop"
        )
    {
        return None;
    }

    // Ignore Electron renderer/GPU/utility/crashpad helper subprocesses.
    if cmd_joined.contains("--type=renderer")
        || cmd_joined.contains("--type=gpu-process")
        || cmd_joined.contains("--type=utility")
        || cmd_joined.contains("--type=zygote")
        || cmd_joined.contains("--type=crashpad")
        || bin.contains("crashpad")
        || bin.contains("helper")
    {
        return None;
    }

    // Background services and one-off subcommands aren't sessions.
    if matches!(bin, "claude" | "codex" | "agy")
        && cmd.get(1).is_some_and(|arg| {
            matches!(
                arg.as_str(),
                "daemon" | "mcp" | "mcp-server" | "update" | "install" | "login"
            )
        })
    {
        return None;
    }

    // OpenCode's server stays running after its windows close, so it isn't a sign of one.
    if matches!(bin, "opencode" | "opencode-cli" | "opencode-pty")
        && (bin == "opencode-pty" || cmd.iter().skip(1).any(|arg| arg == "serve"))
    {
        return None;
    }

    // 0. Claude Desktop
    if bin == "claude-desktop"
        || exe_l.contains("/claude-desktop/")
        || (bin == "claude" && exe_l.contains("/windowsapps/claude_"))
        || (bin == "claude" && exe_l.contains("/anthropicclaude/"))
    {
        return Some(HarnessKind::ClaudeDesktop);
    }

    // 1. Claude Code
    if bin == "claude"
        || cmd_has_package(&cmd_joined, "@anthropic-ai/claude-code")
        || cmd_is_runtime_script(bin, cmd, "claude")
    {
        return Some(HarnessKind::ClaudeCode);
    }

    // 2. Codex CLI
    if bin == "codex"
        || cmd_has_package(&cmd_joined, "@openai/codex")
        || cmd_is_runtime_script(bin, cmd, "codex")
    {
        return Some(HarnessKind::CodexCli);
    }

    // 3. Gemini CLI
    if bin == "gemini"
        || cmd_has_package(&cmd_joined, "@google/gemini-cli")
        || cmd_is_runtime_script(bin, cmd, "gemini")
    {
        return Some(HarnessKind::GeminiCli);
    }

    // 4. OpenCode (CLI `opencode` / `opencode-cli` and Desktop `/opt/OpenCode/ai.opencode`)
    if bin == "opencode"
        || bin == "opencode-cli"
        || bin == "ai.opencode"
        || bin == "opencode-desktop"
        || (exe_l.contains("/opencode/") && !bin.contains("sandbox"))
        || cmd_has_package(&cmd_joined, "opencode-ai")
        || cmd_is_runtime_script(bin, cmd, "opencode")
    {
        return Some(HarnessKind::OpenCode);
    }

    // 5. Aider
    if bin == "aider"
        || (is_python_bin(bin)
            && (cmd_joined.contains(" -m aider") || cmd_is_runtime_script(bin, cmd, "aider")))
    {
        return Some(HarnessKind::Aider);
    }

    // 6. Grok Build: the terminal app, formerly `cursor-agent`
    if bin == "grok" || bin == "cursor-agent" || cmd_is_runtime_script(bin, cmd, "cursor-agent") {
        return Some(HarnessKind::GrokBuild);
    }
    // The desktop app, formerly Cursor, whose program name it kept.
    if bin == "cursor"
        || (exe_l.contains("/cursor/") && bin.starts_with("cursor"))
    {
        return Some(HarnessKind::GrokDesktop);
    }

    // 7. Windsurf
    if bin == "windsurf"
        || (exe_l.contains("windsurf") && (bin.starts_with("windsurf") || bin.contains("language_server")))
    {
        return Some(HarnessKind::Windsurf);
    }

    // 8. GitHub Copilot CLI
    if bin == "copilot"
        || cmd_has_package(&cmd_joined, "@github/copilot")
        || (bin == "gh" && cmd.iter().any(|a| a.eq_ignore_ascii_case("copilot")))
        || cmd_is_runtime_script(bin, cmd, "copilot")
    {
        return Some(HarnessKind::CopilotCli);
    }

    // 9. Cline (CLI or VS Code extension host)
    if bin == "cline"
        || cmd_has_package(&cmd_joined, "saoudrizwan.claude-dev")
        || cmd_is_runtime_script(bin, cmd, "cline")
    {
        return Some(HarnessKind::Cline);
    }

    // 10. Goose
    if bin == "goose" || bin == "goosed" {
        return Some(HarnessKind::Goose);
    }

    // 11. T3 Code (CLI `t3`, desktop `t3-code` / `T3 Code`, background service `t3code`)
    if bin == "t3"
        || bin == "t3code"
        || bin == "t3-code"
        || bin == "t3 code"
        || exe_l.contains("t3code")
        || exe_l.contains("t3-code")
        || cmd_has_package(&cmd_joined, "t3code")
        || cmd_has_package(&cmd_joined, "t3-code")
        || (is_js_runtime(bin)
            && cmd
                .iter()
                .any(|a| {
                    let al = a.to_lowercase();
                    al.ends_with("/t3") || al.ends_with("\\t3") || al.contains("t3code")
                }))
    {
        return Some(HarnessKind::T3Code);
    }

    // 12. Antigravity (IDE `antigravity` / `Antigravity.exe` or CLI `agy`)
    if (bin == "antigravity" || bin == "agy")
        && !cmd_joined.contains("sidecar_sdk")
    {
        return Some(HarnessKind::Antigravity);
    }

    None
}

/// Desktop apps run many processes but get a single row.
fn is_desktop_app(harness: HarnessKind, name: &str, cmd: &[String], exe: &str) -> bool {
    let name = name.trim().to_lowercase();
    let bin = name.strip_suffix(".exe").unwrap_or(&name);
    let exe = exe.to_lowercase().replace('\\', "/");
    match harness {
        HarnessKind::ClaudeDesktop
        | HarnessKind::GrokDesktop
        | HarnessKind::Windsurf
        | HarnessKind::T3Code => true,
        HarnessKind::Antigravity => bin == "antigravity",
        HarnessKind::OpenCode => {
            matches!(bin, "ai.opencode" | "opencode-desktop")
                || exe.contains("ai.opencode.desktop")
                || exe.contains("/opencode/")
        }
        // The Codex app and editor extensions talk to it through this subcommand.
        HarnessKind::CodexCli => cmd.iter().skip(1).any(|arg| arg == "app-server"),
        _ => false,
    }
}

fn is_js_runtime(bin: &str) -> bool {
    matches!(bin, "node" | "nodejs" | "bun" | "deno" | "npx" | "tsx")
}

fn is_python_bin(bin: &str) -> bool {
    bin == "python" || bin == "python3" || bin.starts_with("python3.")
}

fn cmd_has_package(cmd_joined: &str, needle: &str) -> bool {
    cmd_joined.contains(needle)
}

/// Checks if a JS/Python runtime is invoking a specific CLI entrypoint (e.g. `node .../bin/claude`).
fn cmd_is_runtime_script(bin: &str, cmd: &[String], target: &str) -> bool {
    if !is_js_runtime(bin) && !is_python_bin(bin) {
        return false;
    }
    cmd.iter().skip(1).take(3).any(|arg| {
        let lower = arg.to_lowercase();
        let file_part = lower
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&lower);
        let stem = file_part
            .strip_suffix(".js")
            .or_else(|| file_part.strip_suffix(".mjs"))
            .or_else(|| file_part.strip_suffix(".cjs"))
            .or_else(|| file_part.strip_suffix(".py"))
            .or_else(|| file_part.strip_suffix(".cmd"))
            .unwrap_or(file_part);
        stem == target
    })
}

fn workspace_name_from_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .chars()
        .take(24)
        .collect()
}

/// The same session gets the same ID from its hook, its files and its process.
fn session_entry_id(harness: HarnessKind, session_id: &str) -> String {
    format!("{}-session-{session_id}", harness.slug())
}

fn app_entry_id(harness: HarnessKind) -> String {
    format!("app-{}", harness.slug())
}

fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
}

fn agent_title(text: &str) -> Option<String> {
    let title: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(100)
        .collect();
    (!title.is_empty()).then_some(title)
}

#[derive(Default)]
struct CodexWatcher {
    sessions: HashMap<PathBuf, CodexSession>,
    last_discovery: Option<Instant>,
}

impl CodexWatcher {
    fn poll(
        &mut self,
        now: Instant,
        wall_now: DateTime<Local>,
    ) -> impl Iterator<Item = AgentEntry> + '_ {
        if self
            .last_discovery
            .is_none_or(|last| now.duration_since(last) >= POLL_INTERVAL * 2)
        {
            self.last_discovery = Some(now);
            if let Some(home) = codex_home() {
                let cutoff = SystemTime::from(wall_now)
                    .checked_sub(Duration::from_secs(FINISHED_RETENTION_SECS as u64))
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                self.discover(&home.join("sessions"), 4, cutoff);
                self.sessions.retain(|path, _| {
                    fs::metadata(path)
                        .and_then(|meta| meta.modified())
                        .is_ok_and(|mtime| mtime >= cutoff)
                });
            }
        }
        self.sessions.iter_mut().filter_map(move |(path, session)| {
            session.read_updates(path).ok()?;
            session
                .entry
                .clone()
                .filter(|entry| codex_entry_is_fresh(entry, wall_now))
        })
    }

    fn discover(&mut self, directory: &Path, depth: u8, cutoff: SystemTime) {
        let Ok(entries) = fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth > 0 {
                self.discover(&path, depth - 1, cutoff);
            } else if kind.is_file()
                && path.extension().is_some_and(|ext| ext == "jsonl")
                && entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|mtime| mtime >= cutoff)
            {
                self.sessions.entry(path).or_default();
            }
        }
    }
}

fn codex_entry_is_fresh(entry: &AgentEntry, now: DateTime<Local>) -> bool {
    let age = (now - entry.updated_at).num_seconds();
    let limit = match entry.status {
        AgentStatus::Running => RUNNING_ACTIVITY_TIMEOUT_SECS,
        AgentStatus::Finished | AgentStatus::NeedsAttention | AgentStatus::Open => FINISHED_RETENTION_SECS,
    };
    (0..limit).contains(&age)
}

#[derive(Default)]
struct CodexSession {
    cursor: u64,
    mtime: Option<SystemTime>,
    observed_len: u64,
    session_id: String,
    workspace: String,
    subagent: bool,
    turn_id: Option<String>,
    entry: Option<AgentEntry>,
}

impl CodexSession {
    fn read_updates(&mut self, path: &Path) -> std::io::Result<()> {
        let metadata = fs::metadata(path)?;
        let len = metadata.len();
        let mtime = metadata.modified()?;
        if self.mtime == Some(mtime) && self.observed_len == len {
            return Ok(());
        }
        let mut reader = BufReader::new(File::open(path)?);
        let mut line = Vec::new();
        if self.cursor == 0 || self.observed_len > len {
            *self = Self::default();
            let tail_start = len.saturating_sub(CODEX_INITIAL_TAIL_BYTES);
            if tail_start > 0 {
                reader.read_until(b'\n', &mut line)?;
                self.consume_line(&line);
                if reader.stream_position()? < tail_start {
                    reader.seek(SeekFrom::Start(tail_start))?;
                    line.clear();
                    reader.read_until(b'\n', &mut line)?;
                }
            }
        } else {
            reader.seek(SeekFrom::Start(self.cursor))?;
        }

        self.cursor = reader.stream_position()?;
        while !self.subagent {
            line.clear();
            if reader.read_until(b'\n', &mut line)? == 0 || !line.ends_with(b"\n") {
                break;
            }
            self.cursor += line.len() as u64;
            self.consume_line(&line);
        }
        self.mtime = Some(mtime);
        self.observed_len = len;
        Ok(())
    }

    fn consume_line(&mut self, line: &[u8]) {
        use serde_json::Value;

        let Ok(record) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let data = &record["payload"];
        match record["type"].as_str() {
            Some("session_meta") => {
                self.subagent =
                    data["parent_thread_id"].is_string() || data["source"]["subagent"].is_object();
                if let Some(id) = data["id"].as_str() {
                    self.session_id = id.to_owned();
                }
                if let Some(cwd) = data["cwd"].as_str() {
                    self.workspace = workspace_name_from_path(cwd);
                }
            }
            Some("turn_context") => {
                if let Some(cwd) = data["cwd"].as_str() {
                    self.workspace = workspace_name_from_path(cwd);
                    if let Some(entry) = self
                        .entry
                        .as_mut()
                        .filter(|entry| entry.status == AgentStatus::Running)
                    {
                        entry.workspace.clone_from(&self.workspace);
                    }
                }
            }
            Some("event_msg") if !self.subagent && !self.session_id.is_empty() => {
                let Some(timestamp) = record["timestamp"]
                    .as_str()
                    .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
                    .map(|date| date.with_timezone(&Local))
                else {
                    return;
                };
                let turn_id = data["turn_id"].as_str();
                let kind = data["type"].as_str();
                if kind == Some("task_started") {
                    self.turn_id = turn_id.map(str::to_owned);
                    self.entry = Some(self.new_entry(timestamp, AgentStatus::Running, "Working…"));
                    return;
                }
                if self
                    .turn_id
                    .as_deref()
                    .zip(turn_id)
                    .is_some_and(|(current, event)| current != event)
                {
                    return;
                }
                if matches!(kind, Some("task_complete" | "turn_aborted")) {
                    let (status, detail) = match kind {
                        Some("turn_aborted") => (AgentStatus::Finished, "Stopped"),
                        _ if !data["error"].is_null() => {
                            (AgentStatus::NeedsAttention, "Task failed")
                        }
                        _ => (AgentStatus::Finished, "Finished"),
                    };
                    let started_at = data["started_at"]
                        .as_i64()
                        .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
                        .map(|time| time.with_timezone(&Local))
                        .unwrap_or(timestamp);
                    let mut entry = self
                        .entry
                        .take()
                        .unwrap_or_else(|| self.new_entry(started_at, status, detail));
                    entry.status = status;
                    entry.detail = detail.into();
                    entry.finished_at = (status == AgentStatus::Finished).then_some(timestamp);
                    entry.updated_at = timestamp;
                    self.turn_id = turn_id.map(str::to_owned);
                    self.entry = Some(entry);
                    return;
                }
                let Some(entry) = self
                    .entry
                    .as_mut()
                    .filter(|entry| entry.finished_at.is_none() && timestamp >= entry.updated_at)
                else {
                    return;
                };
                match kind {
                    Some("user_message") if entry.title.is_none() => {
                        entry.title = data["message"].as_str().and_then(agent_title);
                    }
                    Some(
                        "approval_request"
                        | "exec_approval_request"
                        | "apply_patch_approval_request"
                        | "permission_request"
                        | "request_user_input"
                        | "waiting_for_input",
                    ) => {
                        entry.status = AgentStatus::NeedsAttention;
                        entry.detail = "Waiting for your input".into();
                        entry.updated_at = timestamp;
                    }
                    Some("item_started" | "item_completed") => {
                        let item = &data["item"];
                        let detail = match item["type"].as_str() {
                            Some("UserMessage") if entry.title.is_none() => {
                                entry.title = item["content"].as_array().and_then(|parts| {
                                    parts
                                        .iter()
                                        .filter_map(|part| part["text"].as_str())
                                        .find_map(agent_title)
                                });
                                return;
                            }
                            Some("FileChange") => "Updating files",
                            Some("CommandExecution") => "Running commands",
                            Some("McpToolCall" | "Extension") => "Using tools",
                            Some("AgentMessage" | "Reasoning" | "SubAgentActivity") => "Working…",
                            _ => return,
                        };
                        if entry.status == AgentStatus::Running {
                            entry.detail = detail.into();
                            entry.updated_at = timestamp;
                        }
                    }
                    Some("approval_response" | "user_input_response")
                        if entry.status == AgentStatus::NeedsAttention =>
                    {
                        entry.status = AgentStatus::Running;
                        entry.detail = "Working…".into();
                        entry.updated_at = timestamp;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn new_entry(
        &self,
        timestamp: DateTime<Local>,
        status: AgentStatus,
        detail: &str,
    ) -> AgentEntry {
        AgentEntry {
            id: session_entry_id(HarnessKind::CodexCli, &self.session_id),
            harness: HarnessKind::CodexCli,
            status,
            workspace: self.workspace.clone(),
            title: None,
            detail: detail.into(),
            pid: None,
            cpu_pct: 0.0,
            started_at: timestamp,
            updated_at: timestamp,
            finished_at: (status == AgentStatus::Finished).then_some(timestamp),
            source: DetectionSource::SessionLog,
        }
    }
}

/// Inspects the most recently modified session file for harnesses with structured local logs.
fn inspect_harness_session(
    harness: HarnessKind,
    cache: &mut HashMap<PathBuf, (SystemTime, Option<SessionSignal>)>,
    dismissed_at: Option<SystemTime>,
) -> Option<SessionSignal> {
    let home = dirs::home_dir()?;

    if harness == HarnessKind::OpenCode {
        return inspect_opencode_session(&home, cache, dismissed_at);
    }

    let candidate = match harness {
        HarnessKind::GeminiCli => {
            newest_file_matching(&home.join(".gemini").join("tmp"), "jsonl", 3)
        }
        HarnessKind::Cline => newest_file_named(&home.join(".cline"), "ui_messages.json", 3),
        _ => None,
    }?;

    let meta = fs::metadata(&candidate).ok()?;
    let mtime = meta.modified().ok()?;
    let age_secs = SystemTime::now()
        .duration_since(mtime)
        .map(|d| d.as_secs())
        .unwrap_or(999);

    // Ignore stale transcripts older than 30 minutes.
    if age_secs > 1800 {
        return None;
    }

    if let Some((cached_mtime, cached_sig)) = cache.get(&candidate) {
        if *cached_mtime == mtime {
            return cached_sig.clone().map(|mut s| {
                s.modified_age_secs = age_secs;
                s
            });
        }
    }

    let tail = read_file_tail(&candidate, 8192).ok()?;
    let parsed = parse_session_tail(&tail, age_secs).map(|mut s| {
        s.event_time = Some(mtime);
        s
    });
    cache.insert(candidate, (mtime, parsed.clone()));
    parsed
}

fn newest_file_matching(root: &Path, ext: &str, max_depth: usize) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    walk_newest(root, max_depth, &|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    }, &mut best);
    best.map(|(_, p)| p)
}

fn newest_file_named(root: &Path, filename: &str, max_depth: usize) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    walk_newest(root, max_depth, &|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(filename))
    }, &mut best);
    best.map(|(_, p)| p)
}

fn walk_newest(
    dir: &Path,
    depth: usize,
    predicate: &dyn Fn(&Path) -> bool,
    best: &mut Option<(SystemTime, PathBuf)>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if depth > 0 {
                walk_newest(&path, depth - 1, predicate, best);
            }
        } else if ft.is_file() && predicate(&path) {
            if let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) {
                let is_newer = best.as_ref().is_none_or(|(b, _)| mtime > *b);
                if is_newer {
                    *best = Some((mtime, path));
                }
            }
        }
    }
}

fn read_file_tail(path: &Path, max_bytes: u64) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    if len > max_bytes {
        f.seek(SeekFrom::End(-(max_bytes as i64)))?;
    }
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Parses the tail of a JSONL/JSON session transcript structurally to infer
/// `Running` / `NeedsAttention` / `Finished` without false-matching prose in `"content"`.
fn parse_session_tail(tail: &str, age_secs: u64) -> Option<SessionSignal> {
    let last_line = tail
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && l.starts_with('{'))?;

    let val: serde_json::Value = serde_json::from_str(last_line).ok()?;
    let obj = val.as_object()?;

    let ev_type = obj
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let status = obj
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let stop_reason = obj
        .get("stop_reason")
        .and_then(|v| v.as_str())
        .or_else(|| val["message"]["stop_reason"].as_str())
        .unwrap_or("")
        .to_lowercase();
    let tool_name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();

    // 1. Explicit error status on the last step
    if status == "error" || ev_type == "error" {
        return Some(SessionSignal {
            status: AgentStatus::NeedsAttention,
            detail: "Error encountered".into(),
            modified_age_secs: age_secs,
            event_time: None,
            workspace_hint: None,
        });
    }

    // 2. Explicit permission/question event or interactive tool call
    let is_attention_event = matches!(
        ev_type.as_str(),
        "permission_request" | "needs_approval" | "waiting_for_input" | "ask"
    ) || matches!(
        tool_name.as_str(),
        "askuserquestion" | "ask_followup_question" | "ask_question" | "permission_request"
    );

    if is_attention_event {
        return Some(SessionSignal {
            status: AgentStatus::NeedsAttention,
            detail: "Waiting for approval".into(),
            modified_age_secs: age_secs,
            event_time: None,
            workspace_hint: None,
        });
    }

    // 3. Clean turn completion
    if stop_reason == "end_turn"
        || matches!(ev_type.as_str(), "turn_complete" | "task_complete")
        || status == "completed"
    {
        return Some(SessionSignal {
            status: AgentStatus::Finished,
            detail: "Turn completed".into(),
            modified_age_secs: age_secs,
            event_time: None,
            workspace_hint: None,
        });
    }

    // 4. A file write alone may be an idle heartbeat or session bookkeeping.
    if matches!(status.as_str(), "running" | "in_progress") {
        return Some(SessionSignal {
            status: AgentStatus::Running,
            detail: "Working…".into(),
            modified_age_secs: age_secs,
            event_time: None,
            workspace_hint: None,
        });
    }

    None
}

/// Inspects OpenCode's real SQLite WAL mtime + `~/.local/share/opencode/log/opencode.log`.
fn inspect_opencode_session(
    home: &Path,
    cache: &mut HashMap<PathBuf, (SystemTime, Option<SessionSignal>)>,
    dismissed_at: Option<SystemTime>,
) -> Option<SessionSignal> {
    let data_dir = dirs::data_local_dir()
        .map(|d| d.join("opencode"))
        .unwrap_or_else(|| home.join(".local").join("share").join("opencode"));

    let wal_path = data_dir.join("opencode.db-wal");
    let shm_path = data_dir.join("opencode.db-shm");
    let db_path = data_dir.join("opencode.db");
    let wal_mtime = [wal_path, shm_path, db_path]
        .into_iter()
        .filter_map(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
        .max();
    let log_path = data_dir.join("log").join("opencode.log");
    let mtime = fs::metadata(&log_path).ok()?.modified().ok()?;
    let now = SystemTime::now();
    let log_age = now.duration_since(mtime).ok()?.as_secs();
    if log_age > 300 {
        return None;
    }

    let sig = if let Some((_, cached)) = cache.get(&log_path).filter(|(time, _)| *time == mtime) {
        cached.clone()
    } else {
        let parsed = parse_opencode_log_tail(&read_file_tail(&log_path, 16384).ok()?, log_age);
        cache.insert(log_path, (mtime, parsed.clone()));
        parsed
    }?;
    let event = sig.event_time.unwrap_or(mtime);
    // Recent database writes can invalidate an old error, but cannot prove a turn started.
    let fresh = dismissed_at.is_none_or(|dismissed| event > dismissed)
        && now
            .duration_since(event)
            .is_ok_and(|age| age <= Duration::from_secs(300))
        && !wal_mtime.is_some_and(|wal_time| {
            wal_time
                .duration_since(event)
                .is_ok_and(|gap| gap > Duration::from_secs(3))
        });
    fresh.then_some(sig)
}

fn parse_opencode_log_tail(tail: &str, age_secs: u64) -> Option<SessionSignal> {
    let mut workspace_hint: Option<String> = None;
    let mut latest_error: Option<(String, Option<SystemTime>)> = None;

    for line in tail.lines().rev() {
        if workspace_hint.is_none() {
            if let Some(dir) = extract_log_kv(line, "event.location.directory=")
                .or_else(|| extract_log_kv(line, "directory="))
            {
                let ws = workspace_name_from_path(&dir);
                if !ws.is_empty() {
                    workspace_hint = Some(ws);
                }
            }
        }
        if latest_error.is_none()
            && line.contains("level=ERROR")
            && (line.contains("Failed to drain Session") || line.contains("cli process failed"))
        {
            let err_time = extract_log_kv(line, "timestamp=")
                .and_then(|ts| chrono::DateTime::parse_from_rfc3339(&ts).ok())
                .map(SystemTime::from);
            let msg = extract_log_kv(line, "cause=")
                .map(|c| {
                    c.split("\\n")
                        .next()
                        .unwrap_or(&c)
                        .trim_start_matches("AI.Error:")
                        .trim()
                        .chars()
                        .take(56)
                        .collect::<String>()
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Session error".into());
            latest_error = Some((msg, err_time));
        }
        if workspace_hint.is_some() && latest_error.is_some() {
            break;
        }
    }

    if let Some((err, err_time)) = latest_error {
        return Some(SessionSignal {
            status: AgentStatus::NeedsAttention,
            detail: err,
            modified_age_secs: age_secs,
            event_time: err_time,
            workspace_hint,
        });
    }

    None
}

fn extract_log_kv(line: &str, key: &str) -> Option<String> {
    let start = line.find(key)? + key.len();
    let rest = &line[start..];
    if let Some(quoted) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = quoted.chars();
        while let Some(c) = chars.next() {
            if c == '"' {
                break;
            }
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push('\\');
                    out.push(next);
                }
            } else {
                out.push(c);
            }
        }
        Some(out)
    } else {
        Some(rest.split_whitespace().next().unwrap_or("").to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_11_harnesses_cross_platform() {
        assert_eq!(
            detect_harness("claude", &["claude".into()], "/usr/local/bin/claude"),
            Some(HarnessKind::ClaudeCode)
        );
        assert_eq!(
            detect_harness(
                "node.exe",
                &[
                    "node.exe".into(),
                    r"C:\Users\dev\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js".into()
                ],
                r"C:\Program Files\nodejs\node.exe"
            ),
            Some(HarnessKind::ClaudeCode)
        );
        assert_eq!(
            detect_harness("codex", &["codex".into()], "/usr/bin/codex"),
            Some(HarnessKind::CodexCli)
        );
        assert_eq!(
            detect_harness(
                "node",
                &["node".into(), "/usr/lib/node_modules/@google/gemini-cli/dist/index.js".into()],
                "/usr/bin/node"
            ),
            Some(HarnessKind::GeminiCli)
        );
        assert_eq!(
            detect_harness("opencode", &["opencode".into()], "/home/dev/.opencode/bin/opencode"),
            Some(HarnessKind::OpenCode)
        );
        assert_eq!(
            detect_harness(
                "opencode-cli",
                &[
                    "/home/u/.config/ai.opencode.desktop/cli/2.2.5-x64/opencode-cli".into(),
                    "serve".into(),
                    "--service".into()
                ],
                "/home/u/.config/ai.opencode.desktop/cli/2.2.5-x64/opencode-cli"
            ),
            None
        );
        assert_eq!(
            detect_harness(
                "ai.opencode",
                &["/opt/OpenCode/ai.opencode".into()],
                "/opt/OpenCode/ai.opencode"
            ),
            Some(HarnessKind::OpenCode)
        );
        assert_eq!(
            detect_harness(
                "python3",
                &["python3".into(), "-m".into(), "aider".into()],
                "/usr/bin/python3"
            ),
            Some(HarnessKind::Aider)
        );
        assert_eq!(
            detect_harness("Cursor.exe", &["Cursor.exe".into()], r"C:\Users\dev\Cursor\Cursor.exe"),
            Some(HarnessKind::GrokDesktop)
        );
        assert_eq!(
            detect_harness("windsurf", &["/usr/share/windsurf/windsurf".into()], "/usr/share/windsurf/windsurf"),
            Some(HarnessKind::Windsurf)
        );
        assert_eq!(
            detect_harness("gh", &["gh".into(), "copilot".into(), "suggest".into()], "/usr/bin/gh"),
            Some(HarnessKind::CopilotCli)
        );
        assert_eq!(
            detect_harness("cline", &["cline".into()], "/usr/local/bin/cline"),
            Some(HarnessKind::Cline)
        );
        assert_eq!(
            detect_harness("goose", &["goose".into(), "session".into()], "/usr/local/bin/goose"),
            Some(HarnessKind::Goose)
        );
        assert_eq!(
            detect_harness("t3", &["t3".into()], "/usr/local/bin/t3"),
            Some(HarnessKind::T3Code)
        );
        assert_eq!(
            detect_harness("T3 Code.exe", &["T3 Code.exe".into()], r"C:\Program Files\T3Code\T3 Code.exe"),
            Some(HarnessKind::T3Code)
        );
        assert_eq!(
            detect_harness(
                "antigravity",
                &["/opt/Antigravity/antigravity".into(), "--remote-debugging-port=0".into()],
                "/opt/Antigravity/antigravity"
            ),
            Some(HarnessKind::Antigravity)
        );
        assert_eq!(
            detect_harness("agy", &["agy".into()], "/usr/local/bin/agy"),
            Some(HarnessKind::Antigravity)
        );
    }

    #[test]
    fn rejects_false_positives_and_electron_helpers() {
        assert_eq!(
            detect_harness("skar", &["skar".into()], "/usr/bin/skar"),
            None
        );
        assert_eq!(
            detect_harness("rg", &["rg".into(), "claude".into()], "/usr/bin/rg"),
            None
        );
        assert_eq!(
            detect_harness(
                "cursor",
                &["cursor".into(), "--type=renderer".into()],
                "/usr/share/cursor/cursor"
            ),
            None
        );
        assert_eq!(
            detect_harness(
                "T3 Code",
                &["T3 Code".into(), "--type=gpu-process".into()],
                "/opt/t3code/t3-code"
            ),
            None
        );
        assert_eq!(
            detect_harness(
                "antigravity",
                &[
                    "/opt/antigravity".into(),
                    "--import=file:///home/u/.gemini/antigravity/lib/node_modules/sidecar_sdk/register_loader.js".into(),
                    "main.mjs".into()
                ],
                "/opt/antigravity"
            ),
            None
        );
    }

    #[test]
    fn parses_session_tail_states() {
        let ask = r#"{"type":"tool_use","name":"AskUserQuestion","input":{}}"#;
        let sig = parse_session_tail(ask, 20).expect("should detect attention");
        assert_eq!(sig.status, AgentStatus::NeedsAttention);

        let idle_write = r#"{"type":"assistant","content":"working"}"#;
        assert!(parse_session_tail(idle_write, 0).is_none());

        let streaming = r#"{"type":"assistant","status":"in_progress"}"#;
        let sig2 = parse_session_tail(streaming, 2).expect("should detect running");
        assert_eq!(sig2.status, AgentStatus::Running);

        let done = r#"{"type":"assistant","stop_reason":"end_turn"}"#;
        let sig3 = parse_session_tail(done, 0).expect("should detect finished immediately");
        assert_eq!(sig3.status, AgentStatus::Finished);

        let oc_log = concat!(
            "timestamp=2026-12-07T17:11:14Z level=INFO message=event event.location.directory=\"/home/u/Documents/Default Project\"\n",
            "timestamp=2026-12-07T17:11:21Z level=ERROR message=\"Failed to drain Session\" cause=\"AI.Error: Free usage limit reached.\\n    at Rae\"\n"
        );
        let sig_oc = parse_opencode_log_tail(oc_log, 30).expect("should parse opencode error");
        assert_eq!(sig_oc.status, AgentStatus::NeedsAttention);
        assert_eq!(sig_oc.workspace_hint.as_deref(), Some("Default Project"));
        assert!(sig_oc.detail.contains("Free usage limit reached"));
    }

    #[test]
    fn codex_uses_turn_events_and_ignores_idle_writes() {
        let mut session = CodexSession::default();
        session.consume_line(
            br#"{"type":"session_meta","payload":{"id":"session-a","cwd":"C:/work/project"}}"#,
        );
        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:00:00Z","payload":{"type":"token_count"}}"#);
        assert!(session.entry.is_none());

        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:00:02Z","payload":{"type":"task_started","turn_id":"turn-a"}}"#);
        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:00:02Z","payload":{"type":"item_completed","turn_id":"turn-a","item":{"type":"UserMessage","content":[{"type":"text","text":"Repair checkout totals"}]}}}"#);
        let entry = session.entry.as_ref().unwrap();
        assert_eq!(entry.status, AgentStatus::Running);
        assert_eq!(entry.title.as_deref(), Some("Repair checkout totals"));
        assert_eq!(entry.workspace, "project");
        assert!(!codex_entry_is_fresh(
            entry,
            entry.updated_at + chrono::Duration::minutes(4)
        ));

        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:00:03Z","payload":{"type":"task_complete","turn_id":"old-turn"}}"#);
        assert_eq!(session.entry.as_ref().unwrap().status, AgentStatus::Running);
        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:00:04Z","payload":{"type":"exec_approval_request","turn_id":"turn-a"}}"#);
        assert_eq!(
            session.entry.as_ref().unwrap().status,
            AgentStatus::NeedsAttention
        );
        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:00:05Z","payload":{"type":"task_complete","turn_id":"turn-a"}}"#);
        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:01:00Z","payload":{"type":"token_count"}}"#);
        let entry = session.entry.as_ref().unwrap();
        assert_eq!(entry.status, AgentStatus::Finished);
        assert_eq!(
            entry.updated_at.timestamp() - entry.started_at.timestamp(),
            3
        );

        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:01:01Z","payload":{"type":"task_started","turn_id":"turn-b"}}"#);
        let next = session.entry.as_ref().unwrap();
        assert_eq!(next.status, AgentStatus::Running);
        assert!(next.title.is_none());
    }

    #[test]
    fn codex_internal_rollouts_never_create_dashboard_entries() {
        let mut session = CodexSession::default();
        session.consume_line(
            br#"{"type":"session_meta","payload":{"id":"thread-b","parent_thread_id":"thread-a"}}"#,
        );
        session.consume_line(br#"{"type":"event_msg","timestamp":"2026-12-10T12:00:02Z","payload":{"type":"task_started","turn_id":"turn-a"}}"#);
        assert!(session.entry.is_none());
    }

    #[test]
    fn parses_hook_payload_and_merges_state() {
        let json = r#"{"harness":"t3code","session_id":"s1","cwd":"/home/dev/skar","status":"needs_attention","detail":"Approve git push"}"#;
        let update = |json| match parse_hook_payload(json) {
            Some(HookEvent::Update(record)) => record,
            _ => panic!("expected an update"),
        };
        let rec = update(json);
        assert_eq!(rec.harness, HarnessKind::T3Code);
        assert_eq!(rec.status, AgentStatus::NeedsAttention);
        assert_eq!(rec.workspace, "skar");

        let mut list = Vec::new();
        upsert_hook_into_state(&mut list, &rec);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].detail, "Approve git push");

        let done_json = r#"{"harness":"t3code","session_id":"s1","cwd":"/home/dev/skar","status":"finished","detail":"All tests passed"}"#;
        let done_rec = update(done_json);
        upsert_hook_into_state(&mut list, &done_rec);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, AgentStatus::Finished);
        assert!(list[0].finished_at.is_some());

        let ended = r#"{"harness":"t3code","session_id":"s1","status":"ended"}"#;
        assert!(matches!(parse_hook_payload(ended), Some(HookEvent::Ended(id)) if id == rec.id));
    }

    fn process(harness: HarnessKind, pid: u32) -> AgentProcess {
        AgentProcess {
            pid,
            harness,
            desktop: false,
            cwd: Some(PathBuf::from("/work/shop")),
            started: 1_000,
            cpu: 0.0,
            active_tool: None,
            has_children: false,
        }
    }

    fn found(status: AgentStatus, at: DateTime<Local>, age: u64) -> sessions::LiveSession {
        sessions::LiveSession {
            id: Some("s1".into()),
            signal: Some(SessionSignal {
                status,
                detail: String::new(),
                modified_age_secs: age,
                event_time: Some(at.into()),
                workspace_hint: None,
            }),
            ..Default::default()
        }
    }

    fn hook(status: AgentStatus, at: DateTime<Local>) -> HookRecord {
        HookRecord {
            id: session_entry_id(HarnessKind::ClaudeCode, "s1"),
            harness: HarnessKind::ClaudeCode,
            status,
            workspace: "shop".into(),
            detail: String::new(),
            title: None,
            managed: true,
            received_at: Instant::now(),
            timestamp: at,
        }
    }

    #[test]
    fn a_running_agent_is_never_hidden() {
        let now = Local::now();
        let aider = process(HarnessKind::Aider, 7);
        let seen = observe(&aider, sessions::LiveSession::default(), None, now);
        assert_eq!(seen.status, AgentStatus::Open);
        let entry = entry_from(seen, &aider, None, now);
        assert_eq!(entry.workspace, "shop");
        assert_eq!(entry.started_at.timestamp(), 1_000);

        let building = AgentProcess {
            active_tool: Some("cargo".into()),
            ..aider
        };
        let seen = observe(&building, sessions::LiveSession::default(), None, now);
        assert_eq!(seen.status, AgentStatus::Running);
    }

    #[test]
    fn quiet_or_old_sessions_fall_back_to_open() {
        let now = Local::now();
        let claude = process(HarnessKind::ClaudeCode, 7);
        let status = |live| observe(&claude, live, None, now).status;
        assert_eq!(status(found(AgentStatus::Running, now, 5)), AgentStatus::Running);
        assert_eq!(status(found(AgentStatus::Running, now, 600)), AgentStatus::Open);
        assert_eq!(status(found(AgentStatus::Finished, now, 5)), AgentStatus::Finished);
        let long_ago = now - chrono::Duration::minutes(20);
        assert_eq!(status(found(AgentStatus::Finished, long_ago, 5)), AgentStatus::Open);
    }

    #[test]
    fn the_newest_report_wins() {
        let now = Local::now();
        let earlier = now - chrono::Duration::seconds(30);
        let claude = process(HarnessKind::ClaudeCode, 7);
        let status = |live, hook: HookRecord| observe(&claude, live, Some(&hook), now).status;
        assert_eq!(
            status(
                found(AgentStatus::Running, earlier, 30),
                hook(AgentStatus::NeedsAttention, now)
            ),
            AgentStatus::NeedsAttention
        );
        // Approved: the tool carried on after asking.
        assert_eq!(
            status(
                found(AgentStatus::Running, now, 0),
                hook(AgentStatus::NeedsAttention, earlier)
            ),
            AgentStatus::Running
        );
        // `/model` fires the prompt hook but never starts a turn; the registry knows better.
        let idle = sessions::LiveSession {
            authoritative: true,
            ..found(AgentStatus::Finished, earlier, 30)
        };
        let mut stale = hook(AgentStatus::Running, now);
        stale.received_at = Instant::now() - Duration::from_secs(10);
        assert_eq!(status(idle, stale), AgentStatus::Finished);
    }

    #[test]
    fn turn_age_survives_an_approval() {
        let now = Local::now();
        let claude = process(HarnessKind::ClaudeCode, 7);
        let start = now - chrono::Duration::seconds(60);
        let seen = observe(&claude, found(AgentStatus::Running, start, 0), None, now);
        let running = entry_from(seen, &claude, None, now);
        let seen = observe(&claude, found(AgentStatus::NeedsAttention, now, 0), None, now);
        let asking = entry_from(seen, &claude, Some(&running), now);
        assert_eq!(asking.started_at, start);
        assert_eq!(asking.updated_at, now);
    }

    #[test]
    fn windows_stay_visible_until_a_session_accounts_for_them() {
        let codex = HarnessKind::CodexCli;
        let processes = [process(codex, 1), process(codex, 2)];
        let shop = |harness| (harness, "shop".to_string());
        assert_eq!(windows_without_session(&processes, &[]).len(), 2);
        assert_eq!(windows_without_session(&processes, &[shop(codex)]).len(), 1);
        let other = shop(HarnessKind::OpenCode);
        assert_eq!(windows_without_session(&processes, &[other]).len(), 2);
    }

    #[test]
    fn an_idle_ping_only_settles_a_running_session() {
        let now = Local::now();
        let after = |status| settled(hook(status, now)).map(|record| record.status);
        assert_eq!(after(AgentStatus::Running), Some(AgentStatus::Finished));
        assert_eq!(after(AgentStatus::NeedsAttention), None);
        assert_eq!(after(AgentStatus::Finished), None);
        let ping = r#"{"harness":"grok-build","session_id":"g","status":"settled"}"#;
        assert!(matches!(parse_hook_payload(ping), Some(HookEvent::Settled(_))));
    }

    #[test]
    fn leftover_hooks_go_away_once_their_agent_is_gone() {
        let now = Local::now();
        let keep = |harness, status, processes: &[AgentProcess]| {
            let mut left = hook(status, now);
            left.harness = harness;
            left.received_at = Instant::now() - Duration::from_secs(60);
            keep_standalone_hook(&left, processes, now)
        };
        let opencode = HarnessKind::OpenCode;
        assert!(!keep(HarnessKind::ClaudeCode, AgentStatus::Running, &[]));
        assert!(keep(opencode, AgentStatus::Running, &[]));
        assert!(!keep(opencode, AgentStatus::Finished, &[]));
        assert!(keep(opencode, AgentStatus::Finished, &[process(opencode, 1)]));
        assert!(keep_standalone_hook(&hook(AgentStatus::Finished, now), &[], now));
        let old = now - chrono::Duration::minutes(20);
        assert!(!keep_standalone_hook(&hook(AgentStatus::Finished, old), &[], now));
    }

    #[test]
    fn desktop_apps_are_told_apart_from_their_command_line_tools() {
        let check = |name: &str, cmd: &[&str], exe: &str| {
            let cmd: Vec<String> = cmd.iter().map(|arg| arg.to_string()).collect();
            detect_harness(name, &cmd, exe)
                .map(|harness| (harness, is_desktop_app(harness, name, &cmd, exe)))
        };
        let app = "/usr/lib/claude-desktop/claude-desktop";
        assert_eq!(check("claude-desktop", &[app], app), Some((HarnessKind::ClaudeDesktop, true)));
        assert_eq!(check("claude-desktop", &[app, "--type=renderer"], app), None);
        assert_eq!(
            check("claude", &["claude"], "/home/dev/.local/share/claude/versions/2.1.347"),
            Some((HarnessKind::ClaudeCode, false))
        );
        assert_eq!(check("claude", &["claude", "mcp", "serve"], "/usr/bin/claude"), None);
        assert_eq!(check("agy", &["agy"], "/usr/bin/agy"), Some((HarnessKind::Antigravity, false)));
        assert_eq!(
            check("antigravity", &["antigravity"], "/opt/Antigravity/antigravity"),
            Some((HarnessKind::Antigravity, true))
        );
        assert_eq!(
            check("opencode", &["opencode"], "/home/dev/.opencode/bin/opencode"),
            Some((HarnessKind::OpenCode, false))
        );
        assert_eq!(
            check("cursor-agent", &["cursor-agent"], "/home/dev/.local/bin/cursor-agent"),
            Some((HarnessKind::GrokBuild, false))
        );
        assert_eq!(
            check("grok", &["grok"], "/home/dev/.grok/bin/grok"),
            Some((HarnessKind::GrokBuild, false))
        );
        assert_eq!(
            check("cursor", &["cursor"], "/usr/share/cursor/cursor"),
            Some((HarnessKind::GrokDesktop, true))
        );
    }

    /// Prints rows as real agents change. Run with
    /// `SKAR_AGENT_PORT=47699 SKAR_WATCH_SECS=60 cargo test watch_real_agents -- --ignored --nocapture`.
    #[test]
    #[ignore = "watches the agents running on this computer"]
    fn watch_real_agents() {
        let state = std::sync::Arc::new(Mutex::new(SharedState::new(Default::default())));
        spawn_agents_service(state.clone());
        let secs = std::env::var("SKAR_WATCH_SECS")
            .ok()
            .and_then(|secs| secs.parse().ok())
            .unwrap_or(30);
        let start = Instant::now();
        let mut last = String::new();
        while start.elapsed() < Duration::from_secs(secs) {
            let rows: Vec<String> = state
                .lock()
                .unwrap()
                .agents
                .iter()
                .map(|a| {
                    format!(
                        "  {:?} [{}] {} | {} | {:?} | {:?}",
                        a.status, a.detail, a.id, a.workspace, a.title, a.source
                    )
                })
                .collect();
            let rows = rows.join("\n");
            if rows != last {
                println!("{:.1}s\n{rows}", start.elapsed().as_secs_f32());
                last = rows;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}
