//! In-memory QA blocker evidence for ordinary WebViews.
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zephium_core::blocker::NetworkResourceType;

const CAPACITY: usize = 160;
const RECENT: Duration = Duration::from_secs(120);
static EVENTS: Mutex<VecDeque<AdblockDecisionEvent>> = Mutex::new(VecDeque::new());

struct AdblockDecisionEvent {
    at: Instant,
    t_ms: u64,
    scope: AdblockViewScope,
    host: String,
    path: String,
    resource_type: NetworkResourceType,
    decision: &'static str,
    filter_hint: Option<String>,
}

#[derive(PartialEq)]
pub(in crate::platform::windows) struct AdblockViewScope {
    view: String,
    origin: Option<url::Origin>,
}

impl AdblockViewScope {
    pub(in crate::platform::windows) fn new(view: &wry::WebView) -> Self {
        Self {
            view: view.id().to_owned(),
            origin: view
                .url()
                .ok()
                .and_then(|raw| http_url(&raw))
                .map(|url| url.origin()),
        }
    }

    pub(in crate::platform::windows) fn recent(&self) -> Vec<Value> {
        if self.origin.is_none() {
            return Vec::new();
        }
        recent(40, |event| event.scope == *self)
    }
}

fn http_url(raw: &str) -> Option<url::Url> {
    let url = url::Url::parse(raw).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

pub(super) fn record(
    view: &str,
    source: &str,
    request: &str,
    resource_type: NetworkResourceType,
    decision: &'static str,
) {
    let Some(origin) = http_url(source).map(|url| url.origin()) else {
        return;
    };
    let Some(url) = http_url(request) else { return };
    let Some(host) = url.host_str() else { return };
    let path = super::super::zeus_developer_telemetry::diagnostic_path(&url);
    // WebResourceRequested must never wait on a diagnostic reader.
    let Ok(mut events) = EVENTS.try_lock() else {
        return;
    };
    if events.len() == CAPACITY {
        events.pop_front();
    }
    events.push_back(AdblockDecisionEvent {
        at: Instant::now(),
        t_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_millis() as u64),
        scope: AdblockViewScope {
            view: view.to_owned(),
            origin: Some(origin),
        },
        host: host.to_owned(),
        path,
        resource_type,
        decision,
        filter_hint: None,
    });
}

pub(crate) fn clear_adblock_trace_for_view(view: &wry::WebView) {
    if let Ok(mut events) = EVENTS.lock() {
        events.retain(|event| event.scope.view != view.id());
    }
}

pub(in crate::platform::windows) fn adblock_decisions_for_view(view: &wry::WebView) -> Vec<Value> {
    AdblockViewScope::new(view).recent()
}

pub(crate) fn recent_adblock_decisions(limit: usize) -> Vec<Value> {
    recent(limit.min(CAPACITY), |_| true)
}

fn recent(limit: usize, matches: impl Fn(&AdblockDecisionEvent) -> bool) -> Vec<Value> {
    let Ok(events) = EVENTS.lock() else {
        return Vec::new();
    };
    events
        .iter()
        .rev()
        .filter(|event| event.at.elapsed() <= RECENT && matches(event))
        .take(limit)
        .map(|event| {
            json!({
                "t_ms":event.t_ms,"host":event.host,"path":event.path,"decision":event.decision,
                "resource_type":format!("{:?}",event.resource_type),"filter_hint":event.filter_hint
            })
        })
        .collect()
}
