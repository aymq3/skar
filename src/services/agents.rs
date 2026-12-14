//! AI coding agent harness detector and status monitor.
//!
//! Supports 11 harnesses out of the box across Linux and Windows:
//! Claude Code, Codex CLI, Gemini CLI, OpenCode, Aider, Cursor, Windsurf,
//! GitHub Copilot CLI, Cline, Goose, and T3 Code.
//!
//! Uses a 3-layer hybrid detection strategy:
//! 1. **Zero-config process & session watcher** (`sysinfo` every 2s + JSONL/JSON session tail checks).
//! 2. **OS notification correlation** (maps desktop notifications from harnesses to status transitions).
//! 3. **Optional local hook bridge** (`127.0.0.1:47630` `POST /agent-event`) for deterministic
//!    hook-driven updates from Claude Code, Codex CLI, Gemini CLI, OpenCode, etc.

use crate::state::{AppStateHandle, SharedState};
use chrono::{DateTime, Local};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Scanning every process is the watcher's main cost, so it runs less often than the
/// session-file checks: hooks from the browser/CLI bridge still arrive instantly.
const PROCESS_SCAN_INTERVAL: Duration = Duration::from_secs(4);
const BRIDGE_ADDR: &str = "127.0.0.1:47630";
const FINISHED_RETENTION_SECS: i64 = 15 * 60;
const HOOK_TTL_SECS: u64 = 30 * 60;
const RUNNING_ACTIVITY_TIMEOUT_SECS: i64 = 3 * 60;
const CODEX_INITIAL_TAIL_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HarnessKind {
    ClaudeCode,
    CodexCli,
    GeminiCli,
    OpenCode,
    Aider,
    Cursor,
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
            HarnessKind::CodexCli => "Codex CLI",
            HarnessKind::GeminiCli => "Gemini CLI",
            HarnessKind::OpenCode => "OpenCode",
            HarnessKind::Aider => "Aider",
            HarnessKind::Cursor => "Cursor",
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
            HarnessKind::CodexCli => "codex",
            HarnessKind::GeminiCli => "gemini-cli",
            HarnessKind::OpenCode => "opencode",
            HarnessKind::Aider => "aider",
            HarnessKind::Cursor => "cursor",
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
            HarnessKind::ClaudeCode => [217, 119, 87],  // warm terracotta
            HarnessKind::CodexCli => [16, 185, 129],    // emerald
            HarnessKind::GeminiCli => [96, 165, 250],   // sky blue
            HarnessKind::OpenCode => [168, 85, 247],    // violet
            HarnessKind::Aider => [52, 211, 153],       // mint
            HarnessKind::Cursor => [148, 163, 184],     // silver-slate
            HarnessKind::Windsurf => [45, 212, 191],    // teal
            HarnessKind::CopilotCli => [129, 140, 248], // indigo
            HarnessKind::Cline => [251, 146, 60],       // orange
            HarnessKind::Goose => [244, 114, 182],      // rose
            HarnessKind::T3Code => [232, 121, 249],     // fuchsia
            HarnessKind::Antigravity => [66, 133, 244], // electric blue
        }
    }

    pub fn is_desktop_ide(self) -> bool {
        matches!(
            self,
            HarnessKind::OpenCode
                | HarnessKind::Cursor
                | HarnessKind::Windsurf
                | HarnessKind::T3Code
                | HarnessKind::Antigravity
        )
    }

    pub fn from_hint(raw: &str) -> Option<Self> {
        let s = raw.trim().to_lowercase();
        if s.is_empty() {
            return None;
        }
        if s.contains("claude") {
            Some(HarnessKind::ClaudeCode)
        } else if s.contains("codex") {
            Some(HarnessKind::CodexCli)
        } else if s.contains("gemini") {
            Some(HarnessKind::GeminiCli)
        } else if s.contains("opencode") || s.contains("open-code") {
            Some(HarnessKind::OpenCode)
        } else if s.contains("aider") {
            Some(HarnessKind::Aider)
        } else if s.contains("cursor") {
            Some(HarnessKind::Cursor)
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
}

impl AgentStatus {
    pub fn sort_rank(self) -> u8 {
        match self {
            AgentStatus::NeedsAttention => 0,
            AgentStatus::Running => 1,
            AgentStatus::Finished => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgentStatus::NeedsAttention => "Needs Attention",
            AgentStatus::Running => "Running",
            AgentStatus::Finished => "Finished",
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
}

#[derive(Debug, Clone)]
struct HookRecord {
    id: String,
    harness: HarnessKind,
    status: AgentStatus,
    workspace: String,
    detail: String,
    title: Option<String>,
    received_at: Instant,
    timestamp: DateTime<Local>,
}

struct BridgeStore {
    hooks: HashMap<String, HookRecord>,
    /// Maps agent ID -> timestamp when the user explicitly dismissed it.
    /// The entry stays hidden until a genuinely newer session/hook event occurs strictly after this time.
    dismissed: HashMap<String, SystemTime>,
}

static BRIDGE: OnceLock<Mutex<BridgeStore>> = OnceLock::new();

fn bridge() -> &'static Mutex<BridgeStore> {
    BRIDGE.get_or_init(|| {
        Mutex::new(BridgeStore {
            hooks: HashMap::new(),
            dismissed: HashMap::new(),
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
    let Some(harness) = HarnessKind::from_hint(app) else {
        return;
    };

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
    let Ok(listener) = TcpListener::bind(BRIDGE_ADDR) else {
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
            Some(rec) => {
                if let Ok(mut b) = bridge().lock() {
                    b.dismissed.remove(&rec.id);
                    b.hooks.insert(rec.id.clone(), rec.clone());
                }
                if let Ok(mut st) = state.lock() {
                    upsert_hook_into_state(&mut st.agents, &rec);
                }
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

fn parse_hook_payload(body: &str) -> Option<HookRecord> {
    let payload: HookEventPayload = serde_json::from_str(body).ok()?;
    let harness = HarnessKind::from_hint(&payload.harness)?;
    let status = parse_status_str(&payload.status)?;
    let workspace = payload
        .cwd
        .as_deref()
        .map(workspace_name_from_path)
        .unwrap_or_default();
    let id = match payload.session_id.as_deref().map(str::trim) {
        Some(sid) if harness == HarnessKind::CodexCli && !sid.is_empty() => codex_entry_id(sid),
        Some(sid) if !sid.is_empty() => format!("hook-{}-{sid}", harness.slug()),
        _ if !workspace.is_empty() => format!("hook-{}-{workspace}", harness.slug()),
        _ => format!("hook-{}", harness.slug()),
    };
    let detail = payload
        .detail
        .map(|d| d.trim().chars().take(64).collect::<String>())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| status.label().to_string());
    Some(HookRecord {
        id,
        harness,
        status,
        workspace,
        detail,
        title: payload.title.as_deref().and_then(agent_title),
        received_at: Instant::now(),
        timestamp: Local::now(),
    })
}

fn parse_status_str(raw: &str) -> Option<AgentStatus> {
    match raw.trim().to_lowercase().as_str() {
        "running" | "working" | "active" | "busy" | "in_progress" => Some(AgentStatus::Running),
        "needs_attention" | "attention" | "waiting" | "waiting_input" | "permission"
        | "approval" | "error" | "blocked" => Some(AgentStatus::NeedsAttention),
        "finished" | "done" | "completed" | "idle" | "stopped" | "stop" => {
            Some(AgentStatus::Finished)
        }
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

fn run_watcher(state: AppStateHandle) {
    let mut sys = System::new();
    let mut tracked: HashMap<String, AgentEntry> = HashMap::new();
    let mut session_cache: HashMap<PathBuf, (SystemTime, Option<SessionSignal>)> = HashMap::new();
    let mut codex = CodexWatcher::default();
    let self_pid = std::process::id();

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
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cwd(UpdateKind::OnlyIfNotSet)
                .with_cpu(),
        );

        // Snapshot process info for matching and parent->children lookups.
        let mut proc_children: HashMap<u32, Vec<(u32, String, f32)>> = HashMap::new();
        let mut matched_procs: Vec<(u32, Option<u32>, HarnessKind, String, f32)> = Vec::new();
        let mut matched_pids: HashSet<u32> = HashSet::new();

        for (pid, proc_) in sys.processes() {
            let pid_u32 = pid.as_u32();
            if pid_u32 == self_pid {
                continue;
            }
            let name = proc_.name().to_string_lossy().to_string();
            let cmd_vec: Vec<String> = proc_
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy().to_string())
                .collect();
            let exe_str = proc_
                .exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let parent_u32 = proc_.parent().map(|p| p.as_u32());
            let cpu = proc_.cpu_usage();

            if let Some(ppid) = parent_u32 {
                proc_children
                    .entry(ppid)
                    .or_default()
                    .push((pid_u32, name.clone(), cpu));
            }

            if let Some(harness) = detect_harness(&name, &cmd_vec, &exe_str) {
                let workspace = proc_
                    .cwd()
                    .map(|p| workspace_name_from_path(&p.to_string_lossy()))
                    .unwrap_or_default();
                matched_pids.insert(pid_u32);
                matched_procs.push((pid_u32, parent_u32, harness, workspace, cpu));
            }
        }

        // Collapse nested matches (e.g. wrapper shell -> node -> claude, or Electron main -> helper).
        let mut active_by_key: HashMap<String, (u32, HarnessKind, String, f32, Option<String>)> =
            HashMap::new();
        for (pid, ppid, harness, workspace, cpu) in matched_procs {
            if harness == HarnessKind::CodexCli {
                continue;
            }
            if let Some(parent) = ppid {
                if matched_pids.contains(&parent) {
                    continue;
                }
            }

            let key = if harness.is_desktop_ide() {
                format!("ide-{}", harness.slug())
            } else {
                format!("pid-{}-{pid}", harness.slug())
            };

            let active_child = (!harness.is_desktop_ide())
                .then(|| find_active_child_tool(pid, &proc_children, &matched_pids))
                .flatten();

            active_by_key
                .entry(key)
                .and_modify(|e| {
                    e.3 += cpu;
                    if e.2.is_empty() && !workspace.is_empty() {
                        e.2 = workspace.clone();
                    }
                    if e.4.is_none() && active_child.is_some() {
                        e.4 = active_child.clone();
                    }
                })
                .or_insert((pid, harness, workspace, cpu, active_child));
        }

        let now_local = Local::now();
        let now_inst = Instant::now();

        // Check dismissed signatures and active hook overrides.
        let (hooks_snapshot, dismissed_snapshot) = if let Ok(mut b) = bridge().lock() {
            b.hooks
                .retain(|_, h| h.received_at.elapsed() < Duration::from_secs(HOOK_TTL_SECS));
            (b.hooks.clone(), b.dismissed.clone())
        } else {
            (HashMap::new(), HashMap::new())
        };

        // Mark previously tracked processes that exited as Finished.
        for (id, entry) in tracked.iter_mut() {
            if !active_by_key.contains_key(id) && entry.status != AgentStatus::Finished {
                entry.status = AgentStatus::Finished;
                entry.finished_at = Some(now_local);
                entry.updated_at = now_local;
                entry.detail = "Session exited".into();
                entry.pid = None;
                entry.cpu_pct = 0.0;
            }
        }

        // Update or insert currently running processes.
        let mut process_counts = HashMap::<HarnessKind, usize>::new();
        for (_, harness, _, _, _) in active_by_key.values() {
            *process_counts.entry(*harness).or_default() += 1;
        }
        let mut undismiss_ids: Vec<String> = Vec::new();
        for (id, (pid, harness, mut workspace, cpu, active_child)) in active_by_key {
            let dismissed_at = dismissed_snapshot.get(&id).copied();
            let session_sig = inspect_harness_session(harness, &mut session_cache, dismissed_at)
                .filter(|sig| {
                    let has_matching_workspace = sig.workspace_hint.as_ref().is_some_and(|hint| {
                        !workspace.is_empty() && hint.eq_ignore_ascii_case(&workspace)
                    });
                    (process_counts[&harness] == 1 || has_matching_workspace)
                        && (sig.status != AgentStatus::Running
                            || sig.modified_age_secs < RUNNING_ACTIVITY_TIMEOUT_SECS as u64)
                });
            if let Some(d_at) = dismissed_at {
                // Keep dismissed entries hidden unless a genuinely newer session event occurred
                // strictly after `dismissed_at` (with a small 2s buffer against daemon heartbeats).
                let has_fresh_event =
                    session_sig
                        .as_ref()
                        .and_then(|s| s.event_time)
                        .is_some_and(|et| {
                            et.duration_since(d_at)
                                .is_ok_and(|delta| delta >= Duration::from_secs(2))
                        });
                if !has_fresh_event {
                    continue;
                }
                undismiss_ids.push(id.clone());
            }
            if let Some(ws) = session_sig
                .as_ref()
                .and_then(|s| s.workspace_hint.as_ref())
                .filter(|w| !w.is_empty())
            {
                if workspace.is_empty()
                    || dirs::home_dir()
                        .and_then(|h| h.file_name().map(|n| n.to_string_lossy().to_string()))
                        .is_some_and(|home_name| workspace.eq_ignore_ascii_case(&home_name))
                {
                    workspace = ws.clone();
                }
            }
            let (status, detail, source, timestamp) = if let Some(sig) = session_sig {
                (
                    sig.status,
                    sig.detail,
                    DetectionSource::SessionLog,
                    sig.event_time
                        .map(DateTime::<Local>::from)
                        .unwrap_or(now_local),
                )
            } else if let Some(child) = &active_child {
                (
                    AgentStatus::Running,
                    format!("Running: {child}"),
                    DetectionSource::Process,
                    now_local,
                )
            } else {
                if tracked
                    .get(&id)
                    .is_some_and(|entry| entry.status == AgentStatus::Running)
                {
                    tracked.remove(&id);
                }
                continue;
            };

            tracked
                .entry(id.clone())
                .and_modify(|entry| {
                    if entry.status == AgentStatus::Finished && status == AgentStatus::Running {
                        entry.started_at = timestamp;
                    }
                    entry.status = status;
                    if !workspace.is_empty() {
                        entry.workspace.clone_from(&workspace);
                    }
                    entry.detail.clone_from(&detail);
                    entry.pid = Some(pid);
                    entry.cpu_pct = cpu;
                    entry.updated_at = timestamp;
                    entry.source = source;
                    entry.finished_at = (status == AgentStatus::Finished).then_some(timestamp);
                })
                .or_insert_with(|| AgentEntry {
                    id,
                    harness,
                    status,
                    workspace,
                    title: None,
                    detail,
                    pid: Some(pid),
                    cpu_pct: cpu,
                    started_at: timestamp,
                    updated_at: timestamp,
                    finished_at: (status == AgentStatus::Finished).then_some(timestamp),
                    source,
                });
        }

        // Prune aged-out finished entries and respect explicit user dismissals.
        tracked.retain(|id, entry| {
            if dismissed_snapshot.contains_key(id) && !undismiss_ids.contains(id) {
                return false;
            }
            if entry.status == AgentStatus::Finished {
                if let Some(fin) = entry.finished_at {
                    return (now_local - fin).num_seconds() < FINISHED_RETENTION_SECS;
                }
            }
            true
        });

        if !undismiss_ids.is_empty() {
            if let Ok(mut b) = bridge().lock() {
                for id in &undismiss_ids {
                    b.dismissed.remove(id);
                }
            }
        }

        // Assemble final list: process-tracked entries + standalone hook/notification entries.
        let mut out: Vec<AgentEntry> = tracked.values().cloned().collect();
        out.extend(codex.poll(now_inst, now_local).filter(|entry| {
            dismissed_snapshot
                .get(&entry.id)
                .is_none_or(|dismissed| SystemTime::from(entry.started_at) > *dismissed)
        }));
        for hook in hooks_snapshot.values() {
            if dismissed_snapshot.contains_key(&hook.id) {
                continue;
            }
            let covered = out.iter().find(|a| a.id == hook.id);
            if covered.is_none_or(|entry| hook.timestamp >= entry.updated_at) {
                upsert_hook_into_state(&mut out, hook);
            }
        }

        if let Ok(mut st) = state.lock() {
            out.extend(
                st.agents
                    .iter()
                    .filter(|entry| {
                        entry.source == DetectionSource::Notification
                            && (now_local - entry.updated_at).num_seconds()
                                < FINISHED_RETENTION_SECS
                    })
                    .cloned(),
            );
            sort_agents(&mut out);
            st.agents = out;
        }

        thread::sleep(PROCESS_SCAN_INTERVAL);
    }
}

fn sort_agents(agents: &mut [AgentEntry]) {
    agents.sort_by(|a, b| {
        a.status
            .sort_rank()
            .cmp(&b.status.sort_rank())
            .then_with(|| b.updated_at.cmp(&a.updated_at))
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

    // 6. Cursor (IDE & Cursor CLI)
    if bin == "cursor"
        || bin == "cursor-agent"
        || cmd_is_runtime_script(bin, cmd, "cursor-agent")
        || (exe_l.contains("/cursor/") && bin.starts_with("cursor"))
        || (exe_l.contains("\\cursor\\") && bin.starts_with("cursor"))
    {
        return Some(HarnessKind::Cursor);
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

fn codex_entry_id(session_id: &str) -> String {
    format!("codex-session-{session_id}")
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
            if let Some(home) = std::env::var_os("CODEX_HOME")
                .filter(|x| !x.is_empty())
                .map(PathBuf::from)
                .or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
            {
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
        AgentStatus::Finished | AgentStatus::NeedsAttention => FINISHED_RETENTION_SECS,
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
            id: codex_entry_id(&self.session_id),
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
        HarnessKind::ClaudeCode => {
            newest_file_matching(&home.join(".claude").join("projects"), "jsonl", 2).or_else(|| {
                newest_file_matching(&home.join(".claude").join("sessions"), "jsonl", 2)
            })
        }
        HarnessKind::GeminiCli => {
            newest_file_matching(&home.join(".gemini").join("tmp"), "jsonl", 3)
        }
        HarnessKind::Cline => newest_file_named(&home.join(".cline"), "ui_messages.json", 3),
        HarnessKind::Antigravity => newest_file_named(
            &home.join(".gemini").join("antigravity").join("brain"),
            "transcript.jsonl",
            4,
        ),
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

    let tool_calls = obj.get("tool_calls").and_then(|v| v.as_array());
    let has_tool_calls = tool_calls.is_some_and(|a| !a.is_empty());
    let tool_call_needs_attention = tool_calls.is_some_and(|calls| {
        calls.iter().any(|tc| {
            let name = tc
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let req_feedback = tc
                .get("arguments")
                .and_then(|a| a.get("ArtifactMetadata"))
                .and_then(|m| m.get("RequestFeedback"))
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            req_feedback
                || matches!(
                    name.as_str(),
                    "ask_question" | "askuserquestion" | "ask_followup_question"
                )
        })
    });

    if is_attention_event || tool_call_needs_attention {
        return Some(SessionSignal {
            status: AgentStatus::NeedsAttention,
            detail: "Waiting for approval".into(),
            modified_age_secs: age_secs,
            event_time: None,
            workspace_hint: None,
        });
    }

    // 3. Clean turn completion (only when there are no pending tool calls)
    if stop_reason == "end_turn"
        || matches!(ev_type.as_str(), "turn_complete" | "task_complete")
        || status == "completed"
        || (ev_type == "planner_response" && status == "done" && !has_tool_calls)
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
            Some(HarnessKind::OpenCode)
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
            Some(HarnessKind::Cursor)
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

        let agy_review = r#"{"step_index":12,"type":"PLANNER_RESPONSE","status":"DONE","tool_calls":[{"name":"write_file","arguments":{"ArtifactMetadata":{"RequestFeedback":true}}}]}"#;
        let sig_agy_review = parse_session_tail(agy_review, 20).expect("should detect review");
        assert_eq!(sig_agy_review.status, AgentStatus::NeedsAttention);

        let agy_done = r#"{"step_index":14,"type":"PLANNER_RESPONSE","status":"DONE","content":"All done! Mentions ask_question and permission_request in prose."}"#;
        let sig_agy_done = parse_session_tail(agy_done, 25).expect("should detect done");
        assert_eq!(sig_agy_done.status, AgentStatus::Finished);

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
        let rec = parse_hook_payload(json).expect("valid hook payload");
        assert_eq!(rec.harness, HarnessKind::T3Code);
        assert_eq!(rec.status, AgentStatus::NeedsAttention);
        assert_eq!(rec.workspace, "skar");

        let mut list = Vec::new();
        upsert_hook_into_state(&mut list, &rec);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].detail, "Approve git push");

        let done_json = r#"{"harness":"t3code","session_id":"s1","cwd":"/home/dev/skar","status":"finished","detail":"All tests passed"}"#;
        let done_rec = parse_hook_payload(done_json).expect("valid done payload");
        upsert_hook_into_state(&mut list, &done_rec);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, AgentStatus::Finished);
        assert!(list[0].finished_at.is_some());
    }
}
