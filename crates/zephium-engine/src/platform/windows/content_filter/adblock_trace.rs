//! In-memory QA blocker evidence for ordinary WebViews.
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use zephium_core::blocker::{
    NetworkDecision, NetworkDecisionTrace, NetworkRequest, NetworkResourceType,
};

use super::super::zeus_developer_telemetry::{
    classify_diagnostic_query, diagnostic_method, diagnostic_path, diagnostic_request_key, epoch_ms,
};

const CAPACITY: usize = 160;
const RECENT: Duration = Duration::from_secs(120);
static EVENTS: Mutex<(u64, VecDeque<AdblockDecisionEvent>)> = Mutex::new((0, VecDeque::new()));
static CLOCK_ORIGIN: LazyLock<u64> = LazyLock::new(epoch_ms);

pub(super) struct AdblockDecisionEvent {
    at: Instant,
    seq_id: u64,
    epoch_ms: u64,
    scope: AdblockViewScope,
    host: String,
    path: String,
    method: Option<&'static str>,
    query_class: Option<Value>,
    request_key: u64,
    resource_type: NetworkResourceType,
    decision: &'static str,
    trace: NetworkDecisionTrace,
    applied: bool,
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

    pub(in crate::platform::windows) fn matching_block(
        &self,
        request_key: u64,
        requested_epoch_ms: u64,
    ) -> Option<(u64, Option<String>, Option<String>)> {
        let state = EVENTS.lock().ok()?;
        let event = matching_block(&state.1, self, request_key, requested_epoch_ms)?;
        Some((
            event.seq_id,
            event.trace.filter_rule.clone(),
            event.trace.filter_source.clone(),
        ))
    }

    pub(in crate::platform::windows) fn recent(&self) -> Vec<Value> {
        if self.origin.is_none() {
            return Vec::new();
        }
        recent(40, |event| event.scope == *self)
    }
}

fn matching_block<'a>(
    events: &'a VecDeque<AdblockDecisionEvent>,
    scope: &AdblockViewScope,
    request_key: u64,
    requested_epoch_ms: u64,
) -> Option<&'a AdblockDecisionEvent> {
    // A redacted host/path alone is shared by concurrent audio, video, and ad
    // requests. Require the in-process request key as additional evidence.
    events
        .iter()
        .rev()
        .filter(|event| {
            event.scope == *scope
                && event.applied
                && event.decision == "blocked"
                && event.request_key == request_key
                && event.epoch_ms.abs_diff(requested_epoch_ms) <= 2000
        })
        .min_by_key(|event| event.epoch_ms.abs_diff(requested_epoch_ms))
}

fn http_url(raw: &str) -> Option<url::Url> {
    let url = url::Url::parse(raw).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

pub(super) fn prepare(
    view: &str,
    source: &str,
    request: &NetworkRequest<'_>,
    trace: NetworkDecisionTrace,
) -> Option<AdblockDecisionEvent> {
    let decision = match trace.decision {
        NetworkDecision::Block => "blocked",
        NetworkDecision::Allow if trace.matched_exception => "allowed_exception",
        NetworkDecision::Allow => return None,
    };
    let origin = http_url(source)?.origin();
    let url = http_url(request.url())?;
    let host = url.host_str()?.to_owned();
    let _ = *CLOCK_ORIGIN;
    Some(AdblockDecisionEvent {
        at: Instant::now(),
        seq_id: 0,
        epoch_ms: epoch_ms(),
        scope: AdblockViewScope {
            view: view.to_owned(),
            origin: Some(origin),
        },
        host,
        path: diagnostic_path(&url),
        method: diagnostic_method(request.method()),
        query_class: classify_diagnostic_query(&url),
        request_key: diagnostic_request_key(&url, request.method()),
        resource_type: request.resource_type(),
        decision,
        trace,
        applied: false,
    })
}

pub(super) fn record(mut event: AdblockDecisionEvent, applied: bool) {
    // WebResourceRequested must never wait on a diagnostic reader.
    let Ok(mut state) = EVENTS.try_lock() else {
        return;
    };
    let (seq, events) = &mut *state;
    if events.len() == CAPACITY {
        events.pop_front();
    }
    *seq += 1;
    event.seq_id = *seq;
    event.applied = applied;
    events.push_back(event);
}

pub(crate) fn clear_adblock_trace_for_view(view: &wry::WebView) {
    if let Ok(mut events) = EVENTS.lock() {
        events.1.retain(|event| event.scope.view != view.id());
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
    events.1
        .iter()
        .rev()
        .filter(|event| event.at.elapsed() <= RECENT && matches(event))
        .take(limit)
        .map(|event| {
            json!({
                "seq_id":event.seq_id,"epoch_ms":event.epoch_ms,
                "clock_origin_epoch_ms":*CLOCK_ORIGIN,
                "t_ms":event.epoch_ms.saturating_sub(*CLOCK_ORIGIN),
                "host":event.host,"path":event.path,"method":event.method,"decision":event.decision,
                "query_class":event.query_class,"media_role":event.query_class.as_ref()
                    .and_then(|query| query.get("media_role")).and_then(Value::as_str).unwrap_or("unknown"),
                "resource_type":format!("{:?}",event.resource_type),"filter_hint":event.trace.filter_rule,
                "filter_rule":event.trace.filter_rule,"exception_rule":event.trace.exception_rule,
                "filter_source":event.trace.filter_source,"filter_set_version":event.trace.filter_set_version,
                "important":event.trace.important,"applied":event.applied
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlation_requires_an_applied_block_in_the_same_scope_and_time_window() {
        use zephium_core::blocker::NetworkRequestSourceKind;
        let top = "https://example.test/";
        let blocked_url = "https://cdn.example.test/media?itag=140&sig=first";
        let request = NetworkRequest::source_independent(
            blocked_url,
            "GET",
            NetworkResourceType::Media,
            NetworkRequestSourceKind::Document,
        )
        .unwrap();
        let trace = || NetworkDecisionTrace {
            decision: NetworkDecision::Block,
            matched_exception: false,
            filter_rule: Some("||cdn.example.test^".to_owned()),
            exception_rule: None,
            filter_source: Some("runtime:0".to_owned()),
            filter_set_version: None,
            important: false,
        };
        let origin = http_url(top).map(|url| url.origin());
        let scope = AdblockViewScope {
            view: "adblock-trace-test".to_owned(),
            origin,
        };
        let key = diagnostic_request_key(&http_url(blocked_url).unwrap(), "GET");
        record(prepare(&scope.view, top, &request, trace()).unwrap(), false);
        assert!(scope.matching_block(key, epoch_ms()).is_none());
        record(prepare(&scope.view, top, &request, trace()).unwrap(), true);

        let row = &scope.recent()[0];
        let now = row["epoch_ms"].as_u64().unwrap();
        assert_eq!(row["filter_hint"], row["filter_rule"]);
        assert_eq!(row["applied"], true);
        assert_eq!(
            scope.matching_block(key, now).unwrap().0,
            row["seq_id"].as_u64().unwrap()
        );
        assert!(scope.matching_block(key, now + 2001).is_none());
        let other_url = http_url("https://cdn.example.test/media?itag=140&sig=second").unwrap();
        assert!(scope
            .matching_block(diagnostic_request_key(&other_url, "GET"), now)
            .is_none());
        let other_scope = AdblockViewScope {
            view: "other".to_owned(),
            origin: scope.origin.clone(),
        };
        assert!(other_scope.matching_block(key, now).is_none());
    }
}
