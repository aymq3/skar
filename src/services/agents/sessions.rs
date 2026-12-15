//! Finds which session a running Claude Code or `agy` process belongs to, and what it is doing.

use super::{AgentStatus, SessionSignal};
use chrono::DateTime;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub(super) type SignalCache = HashMap<PathBuf, (SystemTime, Option<SessionSignal>)>;
type Classifier = fn(&Value) -> Option<SessionSignal>;

const FIRST_TAIL_BYTES: u64 = 64 * 1024;
/// One pasted image can make a single transcript line several megabytes long.
const MAX_TAIL_BYTES: u64 = 32 * 1024 * 1024;
const AGY_COMMAND: &str = "Running a command";
/// How long an approved command may take to show up as a child process.
const AGY_COMMAND_START: Duration = Duration::from_secs(3);

#[derive(Debug, Default)]
pub(super) struct LiveSession {
    pub id: Option<String>,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub signal: Option<SessionSignal>,
    /// The tool itself reports this status, so it outranks an older hook.
    pub authoritative: bool,
}

fn signal(status: AgentStatus, detail: &str, event_time: Option<SystemTime>) -> SessionSignal {
    SessionSignal {
        status,
        detail: detail.into(),
        modified_age_secs: 0,
        event_time,
        workspace_hint: None,
    }
}

pub(super) fn claude_home() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".claude")))
}

/// Claude Code writes `sessions/<pid>.json` for each running session. `only_in_folder` allows
/// guessing from the project folder for versions that don't.
pub(super) fn claude_session(
    pid: u32,
    process_start: u64,
    cwd: Option<&Path>,
    only_in_folder: bool,
    cache: &mut SignalCache,
) -> LiveSession {
    let Some(home) = claude_home() else {
        return LiveSession::default();
    };
    let projects = home.join("projects");
    let record = fs::read(home.join("sessions").join(format!("{pid}.json")))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(|record| registry_matches_process(record, process_start));
    let Some(record) = record else {
        let path = cwd
            .filter(|_| only_in_folder)
            .map(|cwd| projects.join(claude_project_folder(&cwd.to_string_lossy())))
            .and_then(|folder| super::newest_file_matching(&folder, "jsonl", 0))
            .filter(|path| modified_secs(path).is_some_and(|at| at >= process_start));
        return LiveSession {
            id: path
                .as_ref()
                .and_then(|path| path.file_stem())
                .map(|stem| stem.to_string_lossy().into_owned()),
            signal: path.and_then(|path| latest_signal(&path, cache, classify_claude)),
            ..Default::default()
        };
    };

    let id = record["sessionId"].as_str().map(str::to_owned);
    let folder = record["cwd"].as_str().map(claude_project_folder);
    let transcript = id
        .as_ref()
        .and_then(|id| find_claude_transcript(&projects, folder.as_deref(), id))
        .and_then(|path| latest_signal(&path, cache, classify_claude));
    let (signal, authoritative) = match claude_registry_signal(&record, transcript.as_ref()) {
        Some(known) => (known, true),
        None => (transcript, false),
    };
    LiveSession {
        id,
        title: record["name"].as_str().and_then(super::agent_title),
        cwd: record["cwd"].as_str().map(str::to_owned),
        signal,
        authoritative,
    }
}

/// A crash leaves the file behind, and the system may then reuse its process ID.
fn registry_matches_process(record: &Value, process_start: u64) -> bool {
    record["startedAt"]
        .as_u64()
        .is_none_or(|started_ms| started_ms / 1000 + 5 >= process_start)
}

/// Outer `None`: this version doesn't report a status we know. Inner `None`: nothing has run yet.
fn claude_registry_signal(
    record: &Value,
    transcript: Option<&SessionSignal>,
) -> Option<Option<SessionSignal>> {
    let changed_at = record["statusUpdatedAt"]
        .as_u64()
        .map(|ms| SystemTime::UNIX_EPOCH + Duration::from_millis(ms));
    match record["status"].as_str()? {
        "busy" => Some(Some(signal(AgentStatus::Running, "Working…", changed_at))),
        "waiting" => {
            let detail = match record["waitingFor"].as_str() {
                Some(reason) if reason.contains("permission") => "Waiting for approval",
                _ => "Waiting for your input",
            };
            Some(Some(signal(AgentStatus::NeedsAttention, detail, changed_at)))
        }
        "idle" => Some(transcript.map(|last| match last.status {
            // The transcript was cut off mid-turn, but the tool says it has stopped.
            AgentStatus::Running => signal(AgentStatus::Finished, "Stopped", changed_at),
            _ => last.clone(),
        })),
        _ => None,
    }
}

fn claude_project_folder(cwd: &str) -> String {
    cwd.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

fn find_claude_transcript(projects: &Path, folder: Option<&str>, id: &str) -> Option<PathBuf> {
    let name = format!("{id}.jsonl");
    if let Some(path) = folder
        .map(|folder| projects.join(folder).join(&name))
        .filter(|path| path.is_file())
    {
        return Some(path);
    }
    // The session may have started in another folder than the one it is in now.
    fs::read_dir(projects)
        .ok()?
        .flatten()
        .map(|entry| entry.path().join(&name))
        .find(|path| path.is_file())
}

/// `scanned_at` is when `has_children` was read.
pub(super) fn agy_session(
    pid: u32,
    process_start: u64,
    only_one: bool,
    has_children: bool,
    scanned_at: SystemTime,
    cache: &mut SignalCache,
) -> LiveSession {
    let Some(root) = dirs::home_dir().map(|home| home.join(".gemini").join("antigravity-cli"))
    else {
        return LiveSession::default();
    };
    let id = agy_conversation_id(pid).or_else(|| {
        // Some builds do not expose a conversation lock.
        (only_one && !cfg!(target_os = "linux"))
            .then(|| newest_agy_conversation(&root.join("brain"), process_start))
            .flatten()
    });
    let signal = id.as_ref().and_then(|id| {
        let path = agy_transcript(&root.join("brain").join(id));
        latest_signal(&path, cache, classify_agy).map(|mut last| {
            last.event_time = fs::metadata(&path).and_then(|meta| meta.modified()).ok();
            mark_unapproved_command(&mut last, has_children, scanned_at);
            last
        })
    });
    LiveSession {
        id,
        signal,
        ..Default::default()
    }
}

/// `agy` doesn't record that it is asking for approval. But an approved command runs as its child
/// process, so a command that is due and has no process is still waiting for the user.
fn mark_unapproved_command(last: &mut SessionSignal, has_children: bool, scanned_at: SystemTime) {
    let due = last
        .event_time
        .and_then(|at| scanned_at.duration_since(at).ok())
        .is_some_and(|waited| waited >= AGY_COMMAND_START);
    if last.detail == AGY_COMMAND && !has_children && due {
        last.status = AgentStatus::NeedsAttention;
        last.detail = "Waiting for approval".into();
    }
}

fn agy_transcript(conversation: &Path) -> PathBuf {
    conversation
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")
}

/// A running `agy` keeps `presence/<conversation>.lock` open. Its subagents' locks are newer.
#[cfg(target_os = "linux")]
fn agy_conversation_id(pid: u32) -> Option<String> {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .ok()?
        .flatten()
        .filter_map(|entry| fs::read_link(entry.path()).ok())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "lock")
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|dir| dir == "presence")
        })
        .filter_map(|path| Some((fs::metadata(&path).ok()?.modified().ok()?, path)))
        .min()
        .and_then(|(_, path)| Some(path.file_stem()?.to_string_lossy().into_owned()))
}

#[cfg(not(target_os = "linux"))]
fn agy_conversation_id(pid: u32) -> Option<String> {
    let dir = dirs::home_dir()?.join(".gemini/antigravity-cli/presence");
    let mut locks: Vec<_> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "lock" {
                return None;
            }
            Some((e.metadata().ok()?.modified().ok()?, path))
        })
        .collect();
    locks.sort();
    locks
        .into_iter()
        .find(|(_, p)| lock_owner(p, pid))
        .and_then(|(_, p)| Some(p.file_stem()?.to_string_lossy().into_owned()))
}

// Restart Manager can identify the owner without opening the process.
#[cfg(windows)]
fn lock_owner(path: &Path, pid: u32) -> bool {
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::System::RestartManager::*;
    let file = HSTRING::from(path.as_os_str());
    let mut session = 0;
    let mut key = [0u16; 33];
    unsafe {
        if RmStartSession(&mut session, 0, PWSTR(key.as_mut_ptr())).is_err() {
            return false;
        }
        let mut apps = [RM_PROCESS_INFO::default(); 16];
        let mut count = apps.len() as u32;
        let found = RmRegisterResources(session, Some(&[PCWSTR(file.as_ptr())]), None, None)
            .is_ok()
            && RmGetList(session, &mut 0, &mut count, Some(apps.as_mut_ptr()), &mut 0).is_ok()
            && apps
                .iter()
                .take(count as usize)
                .any(|app| app.Process.dwProcessId == pid);
        let _ = RmEndSession(session);
        found
    }
}

fn newest_agy_conversation(brain: &Path, process_start: u64) -> Option<String> {
    fs::read_dir(brain)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let modified = modified_secs(&agy_transcript(&entry.path()))?;
            (modified >= process_start)
                .then(|| (modified, entry.file_name().to_string_lossy().into_owned()))
        })
        .max()
        .map(|(_, id)| id)
}

fn modified_secs(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let since_epoch = modified.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    Some(since_epoch.as_secs())
}

/// The newest transcript entry that says something about the agent's state.
fn latest_signal(
    path: &Path,
    cache: &mut SignalCache,
    classify: Classifier,
) -> Option<SessionSignal> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let found = match cache.get(path) {
        Some((cached_at, cached)) if *cached_at == modified => cached.clone(),
        _ => {
            let found = scan_backwards(path, classify);
            cache.insert(path.to_owned(), (modified, found.clone()));
            found
        }
    };
    found.map(|mut last| {
        last.modified_age_secs = modified.elapsed().map_or(0, |age| age.as_secs());
        last
    })
}

fn scan_backwards(path: &Path, classify: Classifier) -> Option<SessionSignal> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut size = FIRST_TAIL_BYTES;
    loop {
        let start = len.saturating_sub(size);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut tail = Vec::new();
        (&mut file).take(len - start).read_to_end(&mut tail).ok()?;
        // Cut-off first lines and half-written last lines aren't valid JSON, so they drop out.
        let found = tail
            .rsplit(|byte| *byte == b'\n')
            .filter(|line| line.starts_with(b"{"))
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .find_map(|entry| classify(&entry));
        if found.is_some() || start == 0 || size >= MAX_TAIL_BYTES {
            return found;
        }
        size *= 8;
    }
}

fn entry_time(value: &Value) -> Option<SystemTime> {
    DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(SystemTime::from)
}

fn classify_claude(entry: &Value) -> Option<SessionSignal> {
    if entry["isSidechain"] == true || entry["isMeta"] == true {
        return None;
    }
    let at = entry_time(&entry["timestamp"]);
    let message = &entry["message"];
    let parts = message["content"].as_array();
    match entry["type"].as_str()? {
        "assistant" if entry["isApiErrorMessage"] == true => {
            Some(signal(AgentStatus::NeedsAttention, "API error", at))
        }
        "assistant" => match message["stop_reason"].as_str() {
            Some("tool_use") | None => {
                let asks_user = parts.is_some_and(|parts| {
                    parts.iter().any(|part| {
                        matches!(
                            part["name"].as_str(),
                            Some("AskUserQuestion" | "ExitPlanMode")
                        )
                    })
                });
                Some(if asks_user {
                    signal(AgentStatus::NeedsAttention, "Waiting for your input", at)
                } else {
                    signal(AgentStatus::Running, "Working…", at)
                })
            }
            Some(_) => Some(signal(AgentStatus::Finished, "Finished", at)),
        },
        "user" => {
            let text = message["content"].as_str().or_else(|| {
                parts.and_then(|parts| parts.iter().find_map(|part| part["text"].as_str()))
            });
            match text {
                Some(text) if text.starts_with("[Request interrupted") => {
                    Some(signal(AgentStatus::Finished, "Stopped", at))
                }
                // Commands such as /model run locally and don't start a turn.
                Some(text)
                    if text.starts_with("<command-") || text.starts_with("<local-command-") =>
                {
                    None
                }
                _ => Some(signal(AgentStatus::Running, "Working…", at)),
            }
        }
        _ => None,
    }
}

fn classify_agy(entry: &Value) -> Option<SessionSignal> {
    let at = entry_time(&entry["created_at"]);
    let working = || Some(signal(AgentStatus::Running, "Working…", at));
    match entry["type"].as_str()? {
        "SYSTEM_MESSAGE" => None,
        "PLANNER_RESPONSE" if entry["status"] == "DONE" => {
            let calls = entry["tool_calls"].as_array().filter(|c| !c.is_empty());
            let Some(calls) = calls else {
                return Some(signal(AgentStatus::Finished, "Finished", at));
            };
            let has = |names: &[&str]| {
                calls
                    .iter()
                    .filter_map(|call| call["name"].as_str())
                    .any(|name| names.contains(&name))
            };
            let wants_review = calls.iter().any(|call| {
                ["arguments", "args"]
                    .iter()
                    .any(|key| call[*key]["ArtifactMetadata"]["RequestFeedback"] == true)
            });
            if wants_review || has(&["ask_question"]) {
                Some(signal(AgentStatus::NeedsAttention, "Waiting for your input", at))
            } else if has(&["run_command"]) {
                Some(signal(AgentStatus::Running, AGY_COMMAND, at))
            } else {
                working()
            }
        }
        _ => working(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Runs a saved, invented transcript through the same backwards read as a real one.
    fn read(name: &str, lines: &[&str], classify: Classifier) -> Option<SessionSignal> {
        let path = std::env::temp_dir().join(format!("skar-{}-{name}.jsonl", std::process::id()));
        let mut file = File::create(&path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        let found = latest_signal(&path, &mut SignalCache::new(), classify);
        fs::remove_file(path).unwrap();
        found
    }

    const PROMPT: &str = r#"{"type":"user","isSidechain":false,"timestamp":"2026-12-15T07:00:00Z","message":{"role":"user","content":"Fix the totals"}}"#;
    const TOOL: &str = r#"{"type":"assistant","isSidechain":false,"timestamp":"2026-12-15T07:00:05Z","message":{"stop_reason":"tool_use","content":[{"type":"tool_use","name":"Bash","input":{}}]}}"#;
    const RESULT: &str = r#"{"type":"user","isSidechain":false,"timestamp":"2026-12-15T07:00:09Z","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#;
    const DONE: &str = r#"{"type":"assistant","isSidechain":false,"timestamp":"2026-12-15T07:00:12Z","message":{"stop_reason":"end_turn","content":[{"type":"text","text":"Done"}]}}"#;
    const BOOKKEEPING: [&str; 4] = [
        r#"{"type":"last-prompt","lastPrompt":"Fix the totals"}"#,
        r#"{"type":"mode","mode":"normal"}"#,
        r#"{"type":"ai-title","aiTitle":"Fix totals"}"#,
        r#"{"type":"system","subtype":"turn_duration","timestamp":"2026-12-15T07:00:13Z"}"#,
    ];

    #[test]
    fn claude_state_is_read_past_bookkeeping_lines() {
        for (name, turn, expected) in [
            ("prompt", &[PROMPT][..], AgentStatus::Running),
            ("tool", &[PROMPT, TOOL], AgentStatus::Running),
            ("result", &[PROMPT, TOOL, RESULT], AgentStatus::Running),
            ("done", &[PROMPT, TOOL, RESULT, DONE], AgentStatus::Finished),
        ] {
            let lines: Vec<_> = turn.iter().chain(&BOOKKEEPING).copied().collect();
            assert_eq!(read(name, &lines, classify_claude).unwrap().status, expected, "{name}");
        }
        assert!(read("new", &BOOKKEEPING, classify_claude).is_none());
    }

    #[test]
    fn claude_lines_longer_than_the_buffer_are_still_read() {
        let long = DONE.replace("Done", &"x".repeat(3 * FIRST_TAIL_BYTES as usize));
        let found = read("long", &[PROMPT, &long, BOOKKEEPING[0]], classify_claude).unwrap();
        assert_eq!(found.status, AgentStatus::Finished);
    }

    #[test]
    fn claude_ignores_subagents_and_local_commands() {
        let subagent = TOOL.replace(r#""isSidechain":false"#, r#""isSidechain":true"#);
        let command = PROMPT.replace("Fix the totals", "<command-name>/model</command-name>");
        let found = read("side", &[DONE, &subagent, &command], classify_claude).unwrap();
        assert_eq!(found.status, AgentStatus::Finished);

        let stopped = PROMPT.replace("Fix the totals", "[Request interrupted by user]");
        let found = read("stopped", &[PROMPT, &stopped], classify_claude).unwrap();
        assert_eq!((found.status, found.detail.as_str()), (AgentStatus::Finished, "Stopped"));

        let question = TOOL.replace("Bash", "AskUserQuestion");
        let found = read("question", &[PROMPT, &question], classify_claude).unwrap();
        assert_eq!(found.status, AgentStatus::NeedsAttention);
    }

    #[test]
    fn claude_registry_reports_its_own_status() {
        let record = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let done = classify_claude(&record(DONE));
        let status = |json: &str, transcript| {
            claude_registry_signal(&record(json), transcript)
                .unwrap()
                .map(|found| found.status)
        };
        assert_eq!(status(r#"{"status":"busy"}"#, done.as_ref()), Some(AgentStatus::Running));
        assert_eq!(
            status(r#"{"status":"waiting","waitingFor":"permission prompt"}"#, None),
            Some(AgentStatus::NeedsAttention)
        );
        assert_eq!(status(r#"{"status":"idle"}"#, done.as_ref()), Some(AgentStatus::Finished));
        assert_eq!(status(r#"{"status":"idle"}"#, None), None);
        assert!(claude_registry_signal(&record(r#"{"pid":1}"#), None).is_none());
        assert!(claude_registry_signal(&record(r#"{"status":"new"}"#), None).is_none());

        let started = record(r#"{"startedAt":1000000}"#);
        assert!(registry_matches_process(&started, 1000));
        assert!(!registry_matches_process(&started, 5000));
    }

    #[test]
    fn claude_project_folder_replaces_every_separator() {
        assert_eq!(claude_project_folder("/home/dev/my.app_2"), "-home-dev-my-app-2");
        assert_eq!(claude_project_folder(r"C:\work\app"), "C--work-app");
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "requires Windows Restart Manager"]
    fn windows_live_lock_owner() {
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("skar-{pid}.lock"));
        let file = fs::File::create_new(&path).unwrap();
        let found = lock_owner(&path, pid);
        drop(file);
        fs::remove_file(path).unwrap();
        assert!(found);
    }

    #[test]
    fn agy_states_follow_the_last_step() {
        let user = r#"{"type":"USER_INPUT","status":"DONE"}"#;
        let call = r#"{"type":"PLANNER_RESPONSE","status":"DONE","tool_calls":[{"name":"run_command","args":{}}]}"#;
        let result = r#"{"type":"GENERIC","status":"DONE","content":"ok"}"#;
        let done = r#"{"type":"PLANNER_RESPONSE","status":"DONE","content":"Mentions ask_question in prose."}"#;
        let note = r#"{"type":"SYSTEM_MESSAGE","status":"DONE"}"#;
        let review = r#"{"type":"PLANNER_RESPONSE","status":"DONE","tool_calls":[{"name":"write_file","arguments":{"ArtifactMetadata":{"RequestFeedback":true}}}]}"#;
        for (name, lines, expected) in [
            ("agy-user", &[user, note][..], AgentStatus::Running),
            ("agy-call", &[user, call], AgentStatus::Running),
            ("agy-result", &[user, call, result], AgentStatus::Running),
            ("agy-done", &[user, call, result, done, note], AgentStatus::Finished),
            ("agy-review", &[user, review], AgentStatus::NeedsAttention),
        ] {
            assert_eq!(read(name, lines, classify_agy).unwrap().status, expected, "{name}");
        }
    }

    #[test]
    fn agy_command_without_a_process_is_waiting_for_approval() {
        let asked_at = SystemTime::now();
        let pending = signal(AgentStatus::Running, AGY_COMMAND, Some(asked_at));
        let after = |children, secs| {
            let mut last = pending.clone();
            mark_unapproved_command(&mut last, children, asked_at + Duration::from_secs(secs));
            last.status
        };
        assert_eq!(after(false, 5), AgentStatus::NeedsAttention);
        assert_eq!(after(true, 5), AgentStatus::Running);
        assert_eq!(after(false, 1), AgentStatus::Running);
    }
}
