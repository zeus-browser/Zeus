use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use zeus_core::{DownloadItem, TabInfo, WorkMode};

pub mod telemetry;

#[cfg(windows)]
mod windows_wv2;
#[cfg(windows)]
pub use windows_wv2::EngineHost;

pub const MAX_CONSOLE_ENTRIES: usize = 200;
pub const MAX_NETWORK_ENTRIES: usize = 200;
pub const MAX_TRACE_EVENTS: usize = 5000;
pub const MAX_RESPONSE_BODY_BYTES: usize = 96 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchRule {
    pub url_pattern: String,
    pub block: bool,
    pub delay_ms: u64,
    pub override_status: Option<u16>,
    pub override_body_base64: Option<String>,
}

impl FetchRule {
    pub fn matches_url(&self, url: &str) -> bool {
        wildcard_match(&self.url_pattern, url)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsoleEntry {
    pub epoch_ms: u64,
    pub level: String,
    pub text: String,
    pub url: Option<String>,
    pub line: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkEntry {
    pub epoch_ms: u64,
    pub request_id: String,
    pub url: String,
    pub method: String,
    pub resource_type: String,
    pub status: Option<u16>,
    pub mime_type: Option<String>,
    pub failed: bool,
    pub error_text: Option<String>,
    pub request_headers: Value,
    pub response_headers: Value,
    pub response_body: Option<String>,
    pub body_truncated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TraceDrain {
    pub events: Vec<Value>,
    pub complete: bool,
    pub dropped: usize,
}

#[derive(Debug, Default)]
pub struct CdpTabBuffers {
    console: VecDeque<ConsoleEntry>,
    network: VecDeque<NetworkEntry>,
    trace_events: Vec<Value>,
    trace_dropped: usize,
    trace_complete: bool,
    fetch_rule: Option<FetchRule>,
    fetch_hits: u64,
}

impl CdpTabBuffers {
    pub fn push_console(&mut self, entry: ConsoleEntry) {
        if self.console.len() >= MAX_CONSOLE_ENTRIES {
            self.console.pop_front();
        }
        self.console.push_back(entry);
    }

    pub fn console_snapshot(&mut self, clear: bool) -> Vec<ConsoleEntry> {
        if clear {
            self.console.drain(..).collect()
        } else {
            self.console.iter().cloned().collect()
        }
    }

    pub fn on_network_request(
        &mut self,
        epoch_ms: u64,
        request_id: String,
        url: String,
        method: String,
        resource_type: String,
        request_headers: Value,
    ) {
        if self.network.len() >= MAX_NETWORK_ENTRIES {
            self.network.pop_front();
        }
        let url = bound_network_url(&url);
        self.network.push_back(NetworkEntry {
            epoch_ms,
            request_id,
            url,
            method,
            resource_type,
            status: None,
            mime_type: None,
            failed: false,
            error_text: None,
            request_headers: redact_headers_json(&request_headers),
            response_headers: Value::Null,
            response_body: None,
            body_truncated: false,
        });
    }

    pub fn on_network_response(
        &mut self,
        request_id: &str,
        status: u16,
        mime_type: Option<String>,
        response_headers: Value,
    ) {
        if let Some(entry) = self
            .network
            .iter_mut()
            .rev()
            .find(|e| e.request_id == request_id)
        {
            entry.status = Some(status);
            entry.mime_type = mime_type;
            entry.response_headers = redact_headers_json(&response_headers);
        }
    }

    pub fn on_network_failed(&mut self, request_id: &str, error_text: String) {
        if let Some(entry) = self
            .network
            .iter_mut()
            .rev()
            .find(|e| e.request_id == request_id)
        {
            entry.failed = true;
            entry.error_text = Some(error_text);
        }
    }

    pub fn should_fetch_body(&self, request_id: &str) -> bool {
        let Some(entry) = self.network.iter().rev().find(|e| e.request_id == request_id) else {
            return false;
        };
        if entry.failed || is_sensitive_network_url(&entry.url) {
            return false;
        }
        let mime = entry.mime_type.as_deref().unwrap_or("").to_ascii_lowercase();
        mime.contains("json")
            || mime.contains("javascript")
            || mime.contains("ecmascript")
            || mime.starts_with("text/")
            || mime.contains("xml")
    }

    pub fn set_network_body(&mut self, request_id: &str, body: String) {
        if let Some(entry) = self
            .network
            .iter_mut()
            .rev()
            .find(|e| e.request_id == request_id)
        {
            if is_sensitive_network_url(&entry.url) {
                return;
            }
            let (bounded, truncated) = truncate_utf8(&body, MAX_RESPONSE_BODY_BYTES);
            entry.response_body = Some(bounded);
            entry.body_truncated = truncated;
        }
    }

    pub fn network_snapshot(&mut self, clear: bool) -> Vec<NetworkEntry> {
        if clear {
            self.network.drain(..).collect()
        } else {
            self.network.iter().cloned().collect()
        }
    }

    pub fn reset_trace(&mut self) {
        self.trace_events.clear();
        self.trace_dropped = 0;
        self.trace_complete = false;
    }

    pub fn on_trace_data(&mut self, events: Vec<Value>) {
        for ev in events {
            if self.trace_events.len() < MAX_TRACE_EVENTS {
                self.trace_events.push(ev);
            } else {
                self.trace_dropped += 1;
            }
        }
    }

    pub fn on_trace_complete(&mut self) {
        self.trace_complete = true;
    }

    pub fn is_trace_complete(&self) -> bool {
        self.trace_complete
    }

    pub fn drain_trace(&mut self) -> TraceDrain {
        TraceDrain {
            events: std::mem::take(&mut self.trace_events),
            complete: self.trace_complete,
            dropped: std::mem::take(&mut self.trace_dropped),
        }
    }

    pub fn set_fetch_rule(&mut self, rule: FetchRule) {
        self.fetch_rule = Some(rule);
        self.fetch_hits = 0;
    }

    pub fn clear_fetch_rule(&mut self) -> u64 {
        self.fetch_rule = None;
        std::mem::take(&mut self.fetch_hits)
    }

    pub fn match_fetch_rule(&mut self, url: &str) -> Option<FetchRule> {
        let rule = self.fetch_rule.as_ref()?;
        if rule.matches_url(url) {
            self.fetch_hits += 1;
            Some(rule.clone())
        } else {
            None
        }
    }
}

pub fn bound_network_url(url: &str) -> String {
    let limit = if url.len() >= 5 && url[..5].eq_ignore_ascii_case("data:") {
        256
    } else {
        2048
    };
    let (bounded, truncated) = truncate_utf8(url, limit);
    if truncated {
        format!("{bounded}...[truncated]")
    } else {
        bounded
    }
}

pub fn redact_headers_json(headers: &Value) -> Value {
    fn is_secret(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        if lower == "x-goog-authuser" {
            return false;
        }
        matches!(
            lower.as_str(),
            "authorization"
                | "cookie"
                | "set-cookie"
                | "x-api-key"
                | "proxy-authorization"
                | "x-csrf-token"
        ) || ["token", "secret", "session", "api-key", "apikey", "credential", "datasync", "auth"]
            .iter()
            .any(|needle| lower.contains(needle))
    }
    match headers {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(k, _)| !is_secret(k))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .filter(|e| e["name"].as_str().is_some_and(|n| !is_secret(n)))
                .cloned()
                .collect(),
        ),
        _ => json!({}),
    }
}

pub fn is_sensitive_network_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["/login", "/signin", "/oauth", "/auth", "/checkout", "/payment", "/2fa", "accounts."]
        .iter()
        .any(|needle| lower.contains(needle))
}

fn truncate_utf8(s: &str, max_bytes: usize) -> (String, bool) {
    if s.len() <= max_bytes {
        return (s.to_owned(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (s[..end].to_owned(), true)
}

pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    if pattern == "*" || pattern.is_empty() {
        return true;
    }
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_idx, mut match_idx) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TabBounds {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl TabBounds {
    /// The window size is in physical pixels. Chrome and Work are sized in DIPs.
    pub fn calculate(
        width: u32,
        height: u32,
        scale: f64,
        work: WorkMode,
        fullscreen: bool,
    ) -> Self {
        let px = |dip: f64| (dip * scale).round() as u32;
        if fullscreen {
            return Self {
                width,
                height,
                ..Self::default()
            };
        }
        let y = px(76.0).min(height);
        let width = match work {
            WorkMode::Closed => width,
            WorkMode::SidePanel => width.saturating_sub(px(400.0)),
            WorkMode::Fullscreen => return Self::default(),
        };
        Self {
            x: 0,
            y,
            width,
            height: height - y,
        }
    }
}

pub enum EngineEvent {
    /// Only a successfully completed navigation records a visit.
    Tab(TabInfo, bool),
    Fullscreen(String, bool),
    Download(DownloadItem),
    NewTab(String),
}

pub type CdpReply = Box<dyn FnOnce(Result<serde_json::Value, String>)>;

/// Native transport only. Callers must authorize access before dispatch.
pub trait CdpTransport {
    fn call(
        &self,
        tab_id: &str,
        method: &str,
        params: &serde_json::Value,
        reply: CdpReply,
    ) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserves_chrome_and_work_in_physical_pixels() {
        let bounds = |mode| TabBounds::calculate(1500, 900, 1.5, mode, false);
        assert_eq!(
            bounds(WorkMode::Closed),
            TabBounds {
                x: 0,
                y: 114,
                width: 1500,
                height: 786
            }
        );
        assert_eq!(bounds(WorkMode::SidePanel).width, 900);
        assert_eq!(bounds(WorkMode::Fullscreen), TabBounds::default());
    }

    #[test]
    fn video_fullscreen_has_no_insets_and_small_windows_do_not_wrap() {
        assert_eq!(
            TabBounds::calculate(1920, 1080, 2., WorkMode::SidePanel, true),
            TabBounds {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080
            }
        );
        let tiny = TabBounds::calculate(100, 42, 1., WorkMode::SidePanel, false);
        assert_eq!((tiny.width, tiny.height), (0, 0));
    }

    #[test]
    fn cdp_buffers_enforce_bounds_redaction_and_wildcard_matching() {
        let mut buf = CdpTabBuffers::default();
        for i in 0..(MAX_CONSOLE_ENTRIES + 25) {
            buf.push_console(ConsoleEntry {
                epoch_ms: i as u64,
                level: "log".into(),
                text: format!("msg-{i}"),
                url: None,
                line: None,
            });
        }
        let logs = buf.console_snapshot(false);
        assert_eq!(logs.len(), MAX_CONSOLE_ENTRIES);
        assert_eq!(logs[0].text, "msg-25");

        buf.on_network_request(
            100,
            "req-1".into(),
            "https://example.com/api/data".into(),
            "GET".into(),
            "Fetch".into(),
            json!({
                "Authorization": "Bearer secret",
                "X-Youtube-Identity-Token": "tok-123",
                "X-YouTube-DataSync-Id": "ds-456",
                "X-Goog-AuthUser": "0",
                "Accept": "application/json"
            }),
        );
        buf.on_network_response(
            "req-1",
            200,
            Some("application/json".into()),
            json!({"Set-Cookie": "sid=123", "Content-Type": "application/json"}),
        );
        assert!(buf.should_fetch_body("req-1"));
        buf.set_network_body("req-1", r#"{"ok":true}"#.into());
        let net = buf.network_snapshot(false);
        assert_eq!(net.len(), 1);
        assert!(net[0].request_headers.get("Authorization").is_none());
        assert!(net[0].request_headers.get("X-Youtube-Identity-Token").is_none());
        assert!(net[0].request_headers.get("X-YouTube-DataSync-Id").is_none());
        assert_eq!(net[0].request_headers["X-Goog-AuthUser"], "0");
        assert_eq!(net[0].request_headers["Accept"], "application/json");
        assert!(net[0].response_headers.get("Set-Cookie").is_none());
        assert_eq!(net[0].response_body.as_deref(), Some(r#"{"ok":true}"#));

        let long_data = format!("data:image/svg+xml;base64,{}", "A".repeat(400));
        assert!(bound_network_url(&long_data).len() < 280);
        assert!(bound_network_url(&long_data).ends_with("...[truncated]"));

        buf.on_network_request(
            101,
            "req-auth".into(),
            "https://accounts.example.com/oauth/token".into(),
            "POST".into(),
            "Fetch".into(),
            json!({}),
        );
        buf.on_network_response("req-auth", 200, Some("application/json".into()), json!({}));
        assert!(!buf.should_fetch_body("req-auth"));

        buf.set_fetch_rule(FetchRule {
            url_pattern: "*://*.example.com/api/*".into(),
            block: true,
            delay_ms: 0,
            override_status: None,
            override_body_base64: None,
        });
        assert!(buf.match_fetch_rule("https://sub.example.com/api/v1").is_some());
        assert!(buf.match_fetch_rule("https://other.org/api/v1").is_none());
        assert_eq!(buf.clear_fetch_rule(), 1);
    }
}
