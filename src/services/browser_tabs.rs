//! Local bridge for the Skar Tab Bridge browser extension (Linux tab switching).
//!
//! The extension posts its tab list to `POST /tabs` and waits on `GET /tabs/next` for a
//! command (refresh the list or select a tab). Both carry `X-Skar-Tabs: 1`, a custom
//! header that web pages cannot send to localhost without a CORS preflight, which this
//! server never approves.
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    io::Write,
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Condvar, Mutex,
    },
    time::{Duration, Instant},
};

pub const PORT: u16 = 47632;
const POLL_WAIT: Duration = Duration::from_secs(20);
/// A browser counts as connected while it has polled within this window.
const ALIVE: Duration = Duration::from_secs(45);
const MAX_BODY: usize = 1 << 20;
const MAX_CONNECTIONS: usize = 16;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: i64,
    pub window_id: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub active: bool,
    /// Which browser profile sent this tab; filled in by the bridge.
    #[serde(skip)]
    pub browser: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Command {
    Refresh,
    #[serde(rename_all = "camelCase")]
    Select { tab_id: i64, window_id: i64 },
}

#[derive(Default)]
struct Browser {
    tabs: Vec<Tab>,
    updated: Option<Instant>,
    polled: Option<Instant>,
    queue: VecDeque<Command>,
}

static BROWSERS: Mutex<Option<HashMap<String, Browser>>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();
static OPEN: AtomicUsize = AtomicUsize::new(0);

fn with<R>(f: impl FnOnce(&mut HashMap<String, Browser>) -> R) -> R {
    let mut guard = BROWSERS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// Whether any browser with the extension has checked in recently.
pub fn connected() -> bool {
    with(|b| b.values().any(|b| b.polled.is_some_and(|t| t.elapsed() < ALIVE)))
}

/// Asks every connected browser for a fresh list and waits up to `wait` for replies,
/// then returns every known tab.
pub fn list(wait: Duration) -> Vec<Tab> {
    let asked = Instant::now();
    let live: Vec<String> = with(|b| {
        b.retain(|_, b| b.polled.is_some_and(|t| t.elapsed() < ALIVE));
        for b in b.values_mut() {
            if !b.queue.contains(&Command::Refresh) {
                b.queue.push_back(Command::Refresh);
            }
        }
        b.keys().cloned().collect()
    });
    CHANGED.notify_all();
    let mut guard = BROWSERS.lock().unwrap_or_else(|e| e.into_inner());
    let deadline = asked + wait;
    loop {
        let map = guard.get_or_insert_with(HashMap::new);
        let fresh = live
            .iter()
            .all(|k| map.get(k).and_then(|b| b.updated).is_some_and(|t| t >= asked));
        let now = Instant::now();
        if fresh || now >= deadline {
            return map.values().flat_map(|b| b.tabs.iter().cloned()).collect();
        }
        guard = CHANGED
            .wait_timeout(guard, deadline - now)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}

/// Queues a tab switch for the browser that owns `tab`. Returns false if that browser
/// is no longer connected.
pub fn select(tab: &Tab) -> bool {
    let sent = with(|b| match b.get_mut(&tab.browser) {
        Some(b) if b.polled.is_some_and(|t| t.elapsed() < ALIVE) => {
            b.queue.push_back(Command::Select {
                tab_id: tab.id,
                window_id: tab.window_id,
            });
            true
        }
        _ => false,
    });
    CHANGED.notify_all();
    sent
}

pub fn start() {
    let _ = std::thread::Builder::new()
        .name("browser-tabs".into())
        .spawn(|| {
            let Ok(listener) = TcpListener::bind(("127.0.0.1", PORT)) else {
                super::queue_notice(
                    "Browser Tabs Bridge unavailable",
                    format!("Port {} is in use by another app.", PORT),
                );
                return;
            };
            for stream in listener.incoming().flatten() {
                if OPEN.load(Ordering::Acquire) >= MAX_CONNECTIONS {
                    continue;
                }
                OPEN.fetch_add(1, Ordering::AcqRel);
                let spawned = std::thread::Builder::new()
                    .name("browser-tabs-conn".into())
                    .spawn(move || {
                        handle(stream);
                        OPEN.fetch_sub(1, Ordering::AcqRel);
                    });
                if spawned.is_err() {
                    OPEN.fetch_sub(1, Ordering::AcqRel);
                }
            }
        });
}

fn handle(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let Some((head, body)) = super::read_http_request(&mut stream, MAX_BODY) else {
        return;
    };
    let reply = respond(&head, &body, POLL_WAIT);
    let _ = stream.write_all(reply.as_bytes());
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}

fn status(code: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Only extension pages may talk to the bridge; requests without an Origin come from
/// local tools such as curl, which already run as the user.
fn trusted(head: &str) -> bool {
    // A Host check defeats DNS rebinding, where a page reaches 127.0.0.1 under its own name.
    let host_ok = header(head, "Host").is_some_and(|h| {
        let name = h.rsplit_once(':').map_or(h, |(name, _)| name);
        name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost")
    });
    host_ok
        && header(head, "X-Skar-Tabs") == Some("1")
        && header(head, "Origin").is_none_or(|o| {
            o.starts_with("chrome-extension://") || o.starts_with("moz-extension://")
        })
}

fn browser_id(path: &str) -> Option<String> {
    let id = path.split_once("?browser=")?.1;
    (!id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    .then(|| id.to_string())
}

fn respond(head: &str, body: &str, wait: Duration) -> String {
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    if !trusted(head) {
        return status("403 Forbidden", "");
    }
    let Some(browser) = browser_id(path) else {
        return status("400 Bad Request", "");
    };
    let route = path.split('?').next().unwrap_or("");
    match (method, route) {
        ("POST", "/tabs") => {
            let Ok(mut tabs) = serde_json::from_str::<Vec<Tab>>(body) else {
                return status("400 Bad Request", "");
            };
            tabs.truncate(2000);
            for t in &mut tabs {
                t.browser = browser.clone();
                t.title = t.title.chars().filter(|c| !c.is_control()).take(300).collect();
            }
            with(|b| {
                let b = b.entry(browser).or_default();
                b.tabs = tabs;
                b.updated = Some(Instant::now());
                b.polled = Some(Instant::now());
            });
            CHANGED.notify_all();
            status("204 No Content", "")
        }
        ("GET", "/tabs/next") => {
            let deadline = Instant::now() + wait;
            let mut guard = BROWSERS.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let b = guard
                    .get_or_insert_with(HashMap::new)
                    .entry(browser.clone())
                    .or_default();
                b.polled = Some(Instant::now());
                if let Some(cmd) = b.queue.pop_front() {
                    return status("200 OK", &serde_json::to_string(&cmd).unwrap_or_default());
                }
                let now = Instant::now();
                if now >= deadline {
                    return status("204 No Content", "");
                }
                guard = CHANGED
                    .wait_timeout(guard, deadline - now)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        }
        _ => status("404 Not Found", ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(method: &str, path: &str, extra: &str) -> String {
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{extra}")
    }

    #[test]
    fn rejects_web_pages_and_bad_ids() {
        let ok = "X-Skar-Tabs: 1\r\nOrigin: chrome-extension://abc";
        assert!(respond(&req("POST", "/tabs?browser=a1", "Origin: https://evil.test\r\nX-Skar-Tabs: 1"), "[]", Duration::ZERO).starts_with("HTTP/1.1 403"));
        assert!(respond(&req("POST", "/tabs?browser=a1", ""), "[]", Duration::ZERO).starts_with("HTTP/1.1 403"));
        assert!(respond(&req("POST", "/tabs?browser=a/b", ok), "[]", Duration::ZERO).starts_with("HTTP/1.1 400"));
        assert!(respond(&req("POST", "/tabs?browser=a1", ok), "not json", Duration::ZERO).starts_with("HTTP/1.1 400"));
        let rebound = "POST /tabs?browser=a1 HTTP/1.1\r\nHost: evil.test:47632\r\nX-Skar-Tabs: 1";
        assert!(respond(rebound, "[]", Duration::ZERO).starts_with("HTTP/1.1 403"));
    }

    #[test]
    fn lists_and_selects_tabs() {
        let ok = "X-Skar-Tabs: 1\r\nOrigin: moz-extension://abc";
        let tabs = r#"[{"id":7,"windowId":2,"title":"Docs\u0007","url":"https://a","active":true}]"#;
        assert!(respond(&req("POST", "/tabs?browser=test-b", ok), tabs, Duration::ZERO).starts_with("HTTP/1.1 204"));
        let got = list(Duration::ZERO);
        let tab = got.iter().find(|t| t.browser == "test-b").unwrap();
        assert_eq!(tab.title, "Docs");
        // The refresh queued by list() is delivered first, then the selection.
        assert!(respond(&req("GET", "/tabs/next?browser=test-b", ok), "", Duration::ZERO).contains(r#"{"type":"refresh"}"#));
        assert!(select(tab));
        assert!(respond(&req("GET", "/tabs/next?browser=test-b", ok), "", Duration::ZERO)
            .contains(r#"{"type":"select","tabId":7,"windowId":2}"#));
        assert!(respond(&req("GET", "/tabs/next?browser=test-b", ok), "", Duration::ZERO).starts_with("HTTP/1.1 204"));
    }
}
