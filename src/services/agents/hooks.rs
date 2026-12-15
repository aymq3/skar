//! Connects Skar to each tool's own hooks, and runs as the hook command itself
//! (`skar --agent-hook <tool>`).

use super::{bridge_addr, HarnessKind};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

const HOOK_ARG: &str = "--agent-hook";
/// `agy` names each group of hooks; this one is ours.
const AGY_GROUP: &str = "skar";
/// Hooks run inside the agent's loop, so give up almost immediately.
const SEND_TIMEOUT: Duration = Duration::from_millis(200);
const HOOK_TIMEOUT_SECS: u64 = 2;

pub const CONNECTABLE: [HarnessKind; 8] = [
    HarnessKind::ClaudeCode,
    HarnessKind::CodexCli,
    HarnessKind::GrokBuild,
    HarnessKind::GrokDesktop,
    HarnessKind::OpenCode,
    HarnessKind::CopilotCli,
    HarnessKind::GeminiCli,
    HarnessKind::Antigravity,
];

/// OpenCode has no hooks, but loads plugins from its config folder.
const OPENCODE_PLUGIN: &str = include_str!("opencode_plugin.js");

/// Event name and optional matcher.
fn events(tool: HarnessKind) -> &'static [(&'static str, Option<&'static str>)] {
    match tool {
        HarnessKind::ClaudeCode => &[
            ("SessionStart", None),
            ("UserPromptSubmit", None),
            ("PermissionRequest", None),
            (
                "Notification",
                Some("permission_prompt|elicitation_dialog|elicitation_url_dialog"),
            ),
            ("Stop", None),
            ("SessionEnd", None),
        ],
        HarnessKind::CodexCli => &[
            ("SessionStart", None),
            ("UserPromptSubmit", None),
            ("PermissionRequest", None),
            ("Stop", None),
            ("SessionEnd", None),
        ],
        // These don't report an approval, so the tool finishing shows that work went on.
        HarnessKind::GrokBuild => &[
            ("SessionStart", None),
            ("UserPromptSubmit", None),
            ("PostToolUse", None),
            ("Notification", Some("permission_prompt|idle_prompt")),
            ("Stop", None),
            ("StopFailure", None),
            ("StopCancelled", None),
            ("SessionEnd", None),
        ],
        HarnessKind::CopilotCli => &[
            ("SessionStart", None),
            ("UserPromptSubmit", None),
            ("PostToolUse", None),
            ("Notification", Some("permission_prompt|elicitation_dialog")),
            ("Stop", None),
            ("SessionEnd", None),
        ],
        HarnessKind::GeminiCli => &[
            ("SessionStart", None),
            ("BeforeAgent", None),
            ("AfterTool", None),
            ("Notification", None),
            ("AfterAgent", None),
            ("SessionEnd", None),
        ],
        HarnessKind::GrokDesktop => &[
            ("beforeSubmitPrompt", None),
            ("stop", None),
            ("sessionEnd", None),
        ],
        HarnessKind::Antigravity => &[("PreInvocation", None), ("Stop", None)],
        _ => &[],
    }
}

/// The tool's own folder, and the file its hooks go in.
fn config_location(tool: HarnessKind) -> Option<(PathBuf, &'static str)> {
    let home = dirs::home_dir()?;
    Some(match tool {
        HarnessKind::ClaudeCode => (super::sessions::claude_home()?, "settings.json"),
        HarnessKind::CodexCli => (super::codex_home()?, "hooks.json"),
        HarnessKind::GeminiCli => (home.join(".gemini"), "settings.json"),
        HarnessKind::Antigravity => (home.join(".gemini").join("config"), "hooks.json"),
        // Both surfaces of Grok Build, which was Cursor until November 2026. The desktop app
        // kept Cursor's folder.
        HarnessKind::GrokBuild => {
            let folder = std::env::var_os("GROK_HOME")
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".grok"));
            (folder, "hooks/skar.json")
        }
        HarnessKind::GrokDesktop => (home.join(".cursor"), "hooks.json"),
        // The same folder on every system, Windows included.
        HarnessKind::OpenCode => {
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            (config.join("opencode"), "plugins/skar.js")
        }
        HarnessKind::CopilotCli => {
            let folder = std::env::var_os("COPILOT_HOME")
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".copilot"));
            (folder, "hooks/skar.json")
        }
        _ => return None,
    })
}

fn config_path(tool: HarnessKind) -> Option<PathBuf> {
    config_location(tool).map(|(folder, file)| folder.join(file))
}

/// These list handlers directly under each event, in a versioned file.
fn is_flat(tool: HarnessKind) -> bool {
    matches!(tool, HarnessKind::CopilotCli | HarnessKind::GrokDesktop)
}

/// The tool has been used on this computer, so there is something to connect.
pub fn is_installed(tool: HarnessKind) -> bool {
    config_location(tool).is_some_and(|(folder, file)| match tool {
        // Antigravity creates `~/.gemini` as well.
        HarnessKind::GeminiCli => folder.join(file).is_file() || folder.join("tmp").is_dir(),
        _ => folder.is_dir(),
    })
}

pub fn is_connected(tool: HarnessKind) -> bool {
    if tool == HarnessKind::OpenCode {
        return config_path(tool).is_some_and(|path| path.is_file());
    }
    config_path(tool)
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| parse_config(&text).ok())
        .is_some_and(|config| has_our_hooks(tool, &config))
}

/// An edit to one tool's config file, shown to the user before it is written.
#[derive(Debug, Clone)]
pub struct HookChange {
    pub tool: HarnessKind,
    pub path: PathBuf,
    pub connect: bool,
    /// Exactly the entries that are added or removed.
    pub preview: String,
    before: Option<String>,
    /// `None` deletes a file that has nothing left in it.
    after: Option<String>,
}

pub fn plan(tool: HarnessKind, connect: bool) -> Result<HookChange, String> {
    let path = config_path(tool).ok_or("Couldn't find the config folder")?;
    let before = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(format!("Couldn't read {}: {err}", path.display())),
    };
    if tool == HarnessKind::OpenCode {
        return Ok(HookChange {
            tool,
            path,
            connect,
            preview: before.clone().unwrap_or_else(|| OPENCODE_PLUGIN.into()),
            before,
            after: connect.then(|| OPENCODE_PLUGIN.into()),
        });
    }
    let mut config = parse_config(before.as_deref().unwrap_or(""))
        .map_err(|err| format!("Couldn't read {}: {err}", path.display()))?;
    let removed = remove_hooks(tool, &mut config)?;
    let shown = if connect {
        let ours = our_hooks(tool, &current_handler(tool)?);
        add_hooks(tool, &mut config, &ours)?;
        ours
    } else {
        removed
    };
    let holds_settings = matches!(tool, HarnessKind::ClaudeCode | HarnessKind::GeminiCli);
    let is_empty = !holds_settings && config.keys().all(|key| key == "version");
    Ok(HookChange {
        tool,
        path,
        connect,
        preview: pretty(&shown),
        before,
        after: (!is_empty).then(|| pretty(&Value::Object(config)) + "\n"),
    })
}

/// Backs up the file, then replaces it. Refuses if it changed since the preview was made.
pub fn apply(change: &HookChange) -> Result<(), String> {
    write_change(change).map_err(|err| format!("Couldn't update {}: {err}", change.path.display()))
}

fn write_change(change: &HookChange) -> std::io::Result<()> {
    let current = match fs::read_to_string(&change.path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    if current != change.before {
        return Err(std::io::Error::other("the file changed, please try again"));
    }
    // Dotfile managers often link the config from elsewhere; keep that link.
    let target = fs::canonicalize(&change.path).unwrap_or_else(|_| change.path.clone());
    let name = target
        .file_name()
        .ok_or_else(|| std::io::Error::other("not a file"))?
        .to_string_lossy()
        .into_owned();
    let temp = target.with_file_name(format!("{name}.skar-tmp"));
    if current.is_some() {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        fs::copy(&target, target.with_file_name(format!("{name}.skar-backup-{stamp}")))?;
        // Copying first carries the file's permissions over to its replacement.
        if change.after.is_some() {
            fs::copy(&target, &temp)?;
        }
    } else if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let Some(after) = &change.after else {
        return if current.is_some() { fs::remove_file(&target) } else { Ok(()) };
    };
    fs::write(&temp, after)?;
    fs::rename(&temp, &target).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn parse_config(text: &str) -> Result<Map<String, Value>, String> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(config)) => Ok(config),
        Ok(_) => Err("it isn't a JSON object".into()),
        Err(err) => Err(err.to_string()),
    }
}

fn current_handler(tool: HarnessKind) -> Result<Value, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let exe = exe.to_string_lossy();
    // Linux adds this when the program was updated while it was running.
    let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe);
    Ok(handler(exe, tool, cfg!(windows)))
}

fn handler(exe: &str, tool: HarnessKind, windows: bool) -> Value {
    let slug = tool.slug();
    let mut handler = if !windows {
        // Stays silent if Skar has been uninstalled.
        let exe = exe.replace('\'', r"'\''");
        json!({"command": format!("'{exe}' {HOOK_ARG} {slug} 2>/dev/null || true")})
    } else if tool == HarnessKind::ClaudeCode {
        // Claude Code may use Git Bash or PowerShell, which quote differently; this skips both.
        json!({"command": exe, "args": [HOOK_ARG, slug]})
    } else if tool == HarnessKind::CopilotCli {
        json!({"exec": exe, "args": [HOOK_ARG, slug]})
    } else if matches!(tool, HarnessKind::GeminiCli | HarnessKind::GrokBuild | HarnessKind::GrokDesktop) {
        // PowerShell only runs a quoted path with `&`, which cmd doesn't accept.
        json!({"command": format!("cmd /d /c \"\"{exe}\" {HOOK_ARG} {slug}\"")})
    } else {
        json!({"command": format!("\"{exe}\" {HOOK_ARG} {slug}")})
    };
    handler["type"] = "command".into();
    handler["timeout"] = match tool {
        // The only one that counts in milliseconds.
        HarnessKind::GeminiCli => HOOK_TIMEOUT_SECS * 1000,
        _ => HOOK_TIMEOUT_SECS,
    }
    .into();
    handler
}

fn is_ours(handler: &Value) -> bool {
    handler["command"]
        .as_str()
        .is_some_and(|command| command.contains(HOOK_ARG))
        || handler["args"][0] == HOOK_ARG
}

/// The entries to add: what goes under `hooks`, or the whole named group for `agy`.
fn our_hooks(tool: HarnessKind, handler: &Value) -> Value {
    let mut by_event = Map::new();
    for (event, matcher) in events(tool) {
        let entry = if tool == HarnessKind::Antigravity || is_flat(tool) {
            let mut entry = handler.clone();
            if let Some(matcher) = matcher {
                entry["matcher"] = (*matcher).into();
            }
            entry
        } else if let Some(matcher) = matcher {
            json!({"matcher": matcher, "hooks": [handler]})
        } else {
            json!({"hooks": [handler]})
        };
        by_event.insert((*event).into(), json!([entry]));
    }
    let key = if tool == HarnessKind::Antigravity { AGY_GROUP } else { "hooks" };
    json!({ key: by_event })
}

fn add_hooks(tool: HarnessKind, config: &mut Map<String, Value>, ours: &Value) -> Result<(), String> {
    if tool == HarnessKind::Antigravity {
        config.insert(AGY_GROUP.into(), ours[AGY_GROUP].clone());
        return Ok(());
    }
    if is_flat(tool) && !config.contains_key("version") {
        config.insert("version".into(), 1.into());
    }
    let hooks = config
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("\"hooks\" has an unexpected format")?;
    for (event, entries) in ours["hooks"].as_object().into_iter().flatten() {
        hooks
            .entry(event.as_str())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| format!("\"{event}\" hooks have an unexpected format"))?
            .extend(entries.as_array().into_iter().flatten().cloned());
    }
    Ok(())
}

/// Takes out only Skar's handlers and returns them in the file's own layout.
fn remove_hooks(tool: HarnessKind, config: &mut Map<String, Value>) -> Result<Value, String> {
    if tool == HarnessKind::Antigravity {
        // `shift_remove` keeps the other entries in their order.
        return Ok(match config.shift_remove(AGY_GROUP) {
            Some(group) => json!({ AGY_GROUP: group }),
            None => json!({}),
        });
    }
    let Some(hooks) = config.get_mut("hooks") else {
        return Ok(json!({}));
    };
    let hooks = hooks
        .as_object_mut()
        .ok_or("\"hooks\" has an unexpected format")?;
    let mut removed = Map::new();
    for (event, groups) in hooks.iter_mut() {
        let Some(groups) = groups.as_array_mut() else {
            continue;
        };
        let mut taken_groups = Vec::new();
        groups.retain_mut(|group| {
            if is_ours(group) {
                taken_groups.push(group.clone());
                return false;
            }
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let (taken, kept): (Vec<_>, Vec<_>) =
                std::mem::take(handlers).into_iter().partition(is_ours);
            let now_empty = kept.is_empty();
            *handlers = kept;
            if taken.is_empty() {
                return true;
            }
            let mut shown = group.clone();
            shown["hooks"] = Value::Array(taken);
            taken_groups.push(shown);
            !now_empty
        });
        if !taken_groups.is_empty() {
            removed.insert(event.clone(), Value::Array(taken_groups));
        }
    }
    hooks.retain(|event, groups| {
        !(removed.contains_key(event) && groups.as_array().is_some_and(Vec::is_empty))
    });
    if hooks.is_empty() && !removed.is_empty() {
        config.shift_remove("hooks");
    }
    Ok(json!({ "hooks": removed }))
}

fn has_our_hooks(tool: HarnessKind, config: &Map<String, Value>) -> bool {
    if tool == HarnessKind::Antigravity {
        return config.contains_key(AGY_GROUP);
    }
    config
        .get("hooks")
        .and_then(Value::as_object)
        .is_some_and(|hooks| {
            hooks
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .any(|group| {
                    is_ours(group)
                        || group["hooks"]
                            .as_array()
                            .is_some_and(|handlers| handlers.iter().any(is_ours))
                })
        })
}

/// Entry point for `skar --agent-hook <tool>` and the uninstaller. Returns false for any other command line.
/// Never reports a problem: a hook must not get in the agent's way.
pub fn run_from_args() -> bool {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some(HOOK_ARG) => {}
        Some("--disconnect-agents") => {
            disconnect_all();
            return true;
        }
        _ => return false,
    }
    let tool = args.next().and_then(|slug| HarnessKind::from_hint(&slug));
    let mut input = Vec::new();
    let _ = std::io::stdin()
        .take(8 * 1024 * 1024)
        .read_to_end(&mut input);
    let input: Value = serde_json::from_slice(&input).unwrap_or_default();
    let from_grok = std::env::var_os("GROK_HOOK_EVENT").is_some();
    let tool = tool.map(|tool| actual_tool(tool, &input, from_grok));
    if let Some(reply) = tool.and_then(|tool| reply(tool, &input)) {
        let _ = writeln!(std::io::stdout(), "{reply}");
    }
    let event = tool.and_then(|tool| translate(tool, &input));
    if let Some(event) = event {
        let _ = send(&event.to_string());
    }
    true
}

fn disconnect_all() {
    for tool in CONNECTABLE.into_iter().filter(|tool| is_connected(*tool)) {
        if let Err(err) = plan(tool, false).and_then(|change| apply(&change)) {
            eprintln!("{}: {err}", tool.display_name());
        }
    }
}

fn send(body: &str) -> std::io::Result<()> {
    let mut stream = TcpStream::connect_timeout(&bridge_addr(), SEND_TIMEOUT)?;
    stream.set_write_timeout(Some(SEND_TIMEOUT))?;
    stream.write_all(
        format!(
            "POST /agent-event HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    )
}

/// Grok Build also runs the hooks it finds in Claude Code's settings, and its terminal app runs
/// the desktop app's. Without this it would show up under their names.
fn actual_tool(configured: HarnessKind, input: &Value, from_grok: bool) -> HarnessKind {
    if from_grok {
        HarnessKind::GrokBuild
    } else if input["cursor_version"].is_string() {
        HarnessKind::GrokDesktop
    } else {
        configured
    }
}

/// An answer that changes nothing, for tools that expect one.
fn reply(tool: HarnessKind, input: &Value) -> Option<&'static str> {
    match tool {
        HarnessKind::ClaudeCode | HarnessKind::CodexCli => None,
        HarnessKind::GrokDesktop if input["hook_event_name"] == "beforeSubmitPrompt" => {
            Some(r#"{"continue":true}"#)
        }
        _ => Some("{}"),
    }
}

/// Turns a tool's own hook input into Skar's `/agent-event` format.
fn translate(tool: HarnessKind, input: &Value) -> Option<Value> {
    let first = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| input[*key].as_str())
            .unwrap_or("")
    };
    let text = |key: &str| first(&[key]);
    // Grok Build reports its subagents' turns through the same events.
    let in_subagent = !first(&["subagentType", "subagent_type"]).is_empty();
    let event = first(&["hook_event_name", "hookEventName"]);
    if tool == HarnessKind::Antigravity {
        let (status, detail) = match event {
            "PreInvocation" => ("running", "Working…"),
            "Stop" => match text("terminationReason") {
                "ERROR" => ("needs_attention", "Stopped by an error"),
                "USER_CANCELED" => ("finished", "Stopped"),
                _ => ("finished", "Finished"),
            },
            _ => return None,
        };
        let transcript = text("transcriptPath").replace('\\', "/");
        return Some(json!({
            "harness": tool.slug(),
            "session_id": text("conversationId"),
            "cwd": text("cwd"),
            "status": status,
            "detail": detail,
            "title": short(text("lastUserInput")),
            "managed": true,
            "desktop": !transcript.is_empty() && !transcript.contains("/antigravity-cli/"),
        }));
    }
    // The same events, spelled each tool's way: `UserPromptSubmit`, `user_prompt_submit`, …
    let (status, detail) = match event.replace('_', "").to_lowercase().as_str() {
        "stop" | "stopfailure" | "stopcancelled" | "sessionend" if in_subagent => return None,
        // Compacting happens in the middle of a turn.
        "sessionstart" if text("source") == "compact" => return None,
        "sessionstart" => ("open", String::new()),
        "userpromptsubmit" | "beforeagent" | "beforesubmitprompt" | "posttooluse" | "aftertool" => {
            ("running", "Working…".into())
        }
        "permissionrequest" => ("needs_attention", format!("Approve {}", text("tool_name"))),
        "notification"
            if tool == HarnessKind::GrokBuild
                && notification_type(input) == Some("permission_prompt") =>
        {
            ("needs_attention", "Waiting for approval".into())
        }
        "notification" if asks_for_user(input) => {
            ("needs_attention", text("message").to_owned())
        }
        // Grok Build's way of saying a session closed, which can come after its `SessionEnd`.
        "stop" if text("reason") == "shutdown" => ("ended", String::new()),
        "stopfailure" => ("needs_attention", "Stopped by an error".into()),
        "stopcancelled" => ("finished", "Stopped".into()),
        "notification" if notification_type(input) == Some("idle_prompt") => {
            ("settled", String::new())
        }
        "stop" | "afteragent" => match text("status") {
            "error" => ("needs_attention", "Stopped by an error".into()),
            "aborted" => ("finished", "Stopped".into()),
            _ => ("finished", "Finished".into()),
        },
        // Closing one chat leaves the app open.
        "sessionend" if tool == HarnessKind::GrokDesktop => ("open", String::new()),
        "sessionend" => ("ended", String::new()),
        _ => return None,
    };
    let folder = match first(&["cwd", "workspaceRoot"]) {
        "" => input["workspace_roots"][0].as_str().unwrap_or(""),
        folder => folder,
    };
    Some(json!({
        "harness": tool.slug(),
        "session_id": first(&["session_id", "sessionId", "conversation_id"]),
        "cwd": folder,
        "status": status,
        "detail": short(&detail),
        "title": short(text("prompt")),
        "managed": true,
        "desktop": tool == HarnessKind::GrokDesktop,
    }))
}

fn notification_type(input: &Value) -> Option<&str> {
    input["notification_type"]
        .as_str()
        .or_else(|| input["notificationType"].as_str())
}

/// Tools also send notifications for things that don't need an answer.
fn asks_for_user(input: &Value) -> bool {
    let (text, words): (&str, &[&str]) = match notification_type(input) {
        Some(kind) => (kind, &["permission", "elicitation_dialog", "elicitation_url"]),
        None => (
            input["message"].as_str().unwrap_or(""),
            &["permission", "approv", "waiting", "input", "question"],
        ),
    };
    let text = text.to_lowercase();
    words.iter().any(|word| text.contains(word))
}

fn short(text: &str) -> String {
    text.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: &str = "'/opt/skar' --agent-hook claude-code 2>/dev/null || true";

    fn parse(text: &str) -> Map<String, Value> {
        parse_config(text).unwrap()
    }

    #[test]
    fn connecting_keeps_existing_settings_and_disconnecting_restores_them() {
        let original = r#"{
  "theme": "dark",
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "notify-send done"
          }
        ]
      }
    ]
  },
  "permissions": {}
}"#;
        for tool in CONNECTABLE {
            if matches!(tool, HarnessKind::Antigravity | HarnessKind::OpenCode) || is_flat(tool) {
                continue;
            }
            let mut config = parse(original);
            assert!(!has_our_hooks(tool, &config));
            let ours = our_hooks(tool, &json!({"command": COMMAND}));
            add_hooks(tool, &mut config, &ours).unwrap();
            assert!(has_our_hooks(tool, &config));
            assert_eq!(config["hooks"]["Stop"][0]["hooks"][0]["command"], "notify-send done");

            let removed = remove_hooks(tool, &mut config).unwrap();
            assert_eq!(removed, ours);
            assert_eq!(pretty(&Value::Object(config)), original);
        }
    }

    #[test]
    fn only_our_handler_is_removed_from_a_shared_group() {
        let mut config = parse(&format!(
            r#"{{"hooks":{{"Stop":[{{"hooks":[{{"command":"mine"}},{{"command":"{COMMAND}"}}]}}]}}}}"#
        ));
        remove_hooks(HarnessKind::ClaudeCode, &mut config).unwrap();
        assert_eq!(
            Value::Object(config),
            json!({"hooks":{"Stop":[{"hooks":[{"command":"mine"}]}]}})
        );
    }

    #[test]
    fn agy_hooks_live_in_their_own_group() {
        let tool = HarnessKind::Antigravity;
        let mut config = parse(r#"{"lint":{"Stop":[{"command":"lint"}]}}"#);
        add_hooks(tool, &mut config, &our_hooks(tool, &json!({"command": COMMAND}))).unwrap();
        assert_eq!(config["skar"]["Stop"][0]["command"], COMMAND);
        remove_hooks(tool, &mut config).unwrap();
        assert_eq!(Value::Object(config), json!({"lint":{"Stop":[{"command":"lint"}]}}));
    }

    #[test]
    fn unreadable_configs_are_refused() {
        assert!(parse_config("{ // comment\n}").is_err());
        assert!(parse_config("[]").is_err());
        assert!(parse_config("  ").unwrap().is_empty());
        let mut odd = parse(r#"{"hooks":[]}"#);
        assert!(remove_hooks(HarnessKind::ClaudeCode, &mut odd).is_err());
    }

    #[test]
    fn writing_backs_up_the_file_and_refuses_stale_previews() {
        let dir = std::env::temp_dir().join(format!("skar-hooks-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, "{}").unwrap();
        let change = HookChange {
            tool: HarnessKind::ClaudeCode,
            path: path.clone(),
            connect: true,
            preview: String::new(),
            before: Some("{}".into()),
            after: Some("{\"a\":1}".into()),
        };
        apply(&change).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":1}");
        let backup = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().contains("skar-backup"))
            .unwrap();
        assert_eq!(fs::read_to_string(backup.path()).unwrap(), "{}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert!(apply(&change).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn handlers_fit_each_system() {
        let tool = HarnessKind::ClaudeCode;
        assert_eq!(
            handler("/opt/it's/skar", tool, false)["command"],
            r"'/opt/it'\''s/skar' --agent-hook claude-code 2>/dev/null || true"
        );
        let exe = r"C:\Program Files\skar.exe";
        let claude = handler(exe, tool, true);
        assert_eq!(claude["command"], exe);
        assert_eq!(claude["args"], json!(["--agent-hook", "claude-code"]));
        assert_eq!(
            handler(exe, HarnessKind::CodexCli, true)["command"],
            r#""C:\Program Files\skar.exe" --agent-hook codex"#
        );
        for tool in CONNECTABLE.into_iter().filter(|tool| *tool != HarnessKind::OpenCode) {
            assert!(is_ours(&handler(exe, tool, true)) && is_ours(&handler("/skar", tool, false)));
        }
    }

    #[test]
    fn translates_each_tools_events() {
        let status = |tool, input: Value| translate(tool, &input).map(|e| e["status"].clone());
        let claude = |event: &str| {
            status(
                HarnessKind::ClaudeCode,
                json!({"session_id": "s", "cwd": "/w", "hook_event_name": event}),
            )
        };
        assert_eq!(claude("SessionStart"), Some(json!("open")));
        assert_eq!(claude("UserPromptSubmit"), Some(json!("running")));
        assert_eq!(claude("PermissionRequest"), Some(json!("needs_attention")));
        assert_eq!(claude("Stop"), Some(json!("finished")));
        assert_eq!(claude("SessionEnd"), Some(json!("ended")));
        assert_eq!(claude("PreToolUse"), None);
        assert_eq!(
            status(
                HarnessKind::ClaudeCode,
                json!({"hook_event_name": "SessionStart", "source": "compact"})
            ),
            None
        );

        let agy = |path: &str| {
            translate(
                HarnessKind::Antigravity,
                &json!({"hookEventName": "Stop", "conversationId": "c", "terminationReason": "ERROR", "transcriptPath": path}),
            )
            .unwrap()
        };
        assert_eq!(agy("/h/.gemini/antigravity-cli/t.jsonl")["desktop"], false);
        assert_eq!(agy("/h/.gemini/antigravity/t.jsonl")["desktop"], true);
        assert_eq!(agy("")["status"], "needs_attention");
    }

    #[test]
    fn flat_hook_files_get_a_version_and_keep_other_handlers() {
        let tool = HarnessKind::GrokDesktop;
        let mut config = parse(r#"{"version":1,"hooks":{"stop":[{"command":"./audit.sh"}]}}"#);
        let before = config.clone();
        add_hooks(tool, &mut config, &our_hooks(tool, &handler("/skar", tool, false))).unwrap();
        assert!(has_our_hooks(tool, &config));
        assert_eq!(config["hooks"]["stop"].as_array().unwrap().len(), 2);
        remove_hooks(tool, &mut config).unwrap();
        assert_eq!(config, before);

        let tool = HarnessKind::CopilotCli;
        let mut config = Map::new();
        add_hooks(tool, &mut config, &our_hooks(tool, &handler("/skar", tool, false))).unwrap();
        assert_eq!(config["version"], 1);
        assert_eq!(
            config["hooks"]["Notification"][0]["matcher"],
            "permission_prompt|elicitation_dialog"
        );
    }

    #[test]
    fn grok_build_is_recognised_behind_other_tools_hooks() {
        let claude = HarnessKind::ClaudeCode;
        let desktop = json!({"cursor_version": "4.0", "hook_event_name": "stop"});
        assert_eq!(actual_tool(claude, &desktop, false), HarnessKind::GrokDesktop);
        assert_eq!(actual_tool(claude, &json!({}), true), HarnessKind::GrokBuild);
        assert_eq!(actual_tool(claude, &json!({}), false), claude);
    }

    #[test]
    fn translates_the_other_tools_documented_input() {
        let grok = translate(
            HarnessKind::GrokBuild,
            &json!({"hookEventName": "user_prompt_submit", "hook_event_name": "UserPromptSubmit", "sessionId": "g", "cwd": "/w", "prompt": "Hi"}),
        )
        .unwrap();
        let grok_status = |input: Value| {
            translate(HarnessKind::GrokBuild, &input).map(|event| event["status"].clone())
        };
        let stopped = json!({"hook_event_name": "StopCancelled", "sessionId": "g"});
        assert_eq!(grok_status(stopped), Some(json!("finished")));
        let quit = json!({"hook_event_name": "Stop", "sessionId": "g", "reason": "shutdown"});
        assert_eq!(grok_status(quit), Some(json!("ended")));
        let nested = json!({"hook_event_name": "Stop", "sessionId": "g", "subagentType": "explore"});
        assert_eq!(grok_status(nested), None);
        let idle = json!({"hook_event_name": "Notification", "sessionId": "g", "notificationType": "idle_prompt"});
        assert_eq!(grok_status(idle), Some(json!("settled")));
        assert_eq!((&grok["session_id"], &grok["status"]), (&json!("g"), &json!("running")));

        let desktop = translate(
            HarnessKind::GrokDesktop,
            &json!({"hook_event_name": "stop", "conversation_id": "c", "workspace_roots": ["/work/shop"], "status": "error"}),
        )
        .unwrap();
        assert_eq!(desktop["status"], "needs_attention");
        assert_eq!((&desktop["cwd"], &desktop["desktop"]), (&json!("/work/shop"), &json!(true)));

        let notice = |kind: &str| {
            translate(
                HarnessKind::CopilotCli,
                &json!({"hook_event_name": "Notification", "sessionId": "p", "notification_type": kind, "message": "m"}),
            )
        };
        assert_eq!(notice("permission_prompt").unwrap()["status"], "needs_attention");
        assert!(notice("shell_completed").is_none());
        let gemini = |event: &str| {
            translate(
                HarnessKind::GeminiCli,
                &json!({"hook_event_name": event, "session_id": "s", "notification_type": "ToolPermission"}),
            )
            .unwrap()["status"]
                .clone()
        };
        assert_eq!(gemini("BeforeAgent"), "running");
        assert_eq!(gemini("Notification"), "needs_attention");
        assert_eq!(gemini("AfterTool"), "running");
        assert_eq!(gemini("AfterAgent"), "finished");
    }
}
