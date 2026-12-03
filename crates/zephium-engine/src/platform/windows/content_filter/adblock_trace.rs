//! In-memory QA blocker evidence for ordinary WebViews.
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use zephium_core::blocker::{
    NetworkDecision, NetworkDecisionTrace, NetworkRequest, NetworkResourceType,
};
use zephium_core::ids::ProfileId;

use super::super::zeus_developer_telemetry::{
    classification_field, classify_diagnostic_query, diagnostic_method, diagnostic_path,
    diagnostic_request_key, epoch_ms, next_event_id,
};

const CAPACITY: usize = 1024;
const RECENT: Duration = Duration::from_secs(120);
static EVENTS: Mutex<(u64, VecDeque<AdblockDecisionEvent>)> = Mutex::new((0, VecDeque::new()));
static DROPPED_EVENTS: AtomicU64 = AtomicU64::new(0);
static CLOCK_ORIGIN: LazyLock<u64> = LazyLock::new(epoch_ms);
static BLOCKER_OVERRIDE: Mutex<Option<BlockerOverride>> = Mutex::new(None);

#[derive(Default)]
pub struct ZeusBlockerOverride {
    pub raw_mode: bool,
    pub disable_network_blocking: bool,
    pub disable_scriptlets: bool,
    pub disabled_scriptlets: Vec<String>,
    pub disable_cosmetics: bool,
    pub bypass_hosts: Vec<String>,
}

struct BlockerOverride {
    profile: ProfileId,
    options: ZeusBlockerOverride,
    bypass_hosts: Vec<url::Host<String>>,
    expires_at: Instant,
}

fn active_override(state: &mut Option<BlockerOverride>, now: Instant) -> Option<&BlockerOverride> {
    if state
        .as_ref()
        .is_some_and(|active| now >= active.expires_at)
    {
        *state = None;
    }
    state.as_ref()
}

fn normalized_override_host(host: &str) -> Option<url::Host<String>> {
    if host.len() > 253
        || host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "/\\@?#%".contains(c))
    {
        return None;
    }
    let host = url::Host::parse(host.strip_suffix('.').unwrap_or(host)).ok()?;
    let url::Host::Domain(domain) = &host else {
        return Some(host);
    };
    let valid = domain.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    });
    valid.then_some(host)
}

impl BlockerOverride {
    fn bypasses(&self, profile: ProfileId, request_url: &str) -> bool {
        self.profile == profile
            && (self.options.disable_network_blocking
                || http_url(request_url)
                    .and_then(|url| url.host().map(|host| host.to_owned()))
                    .is_some_and(|host| {
                        self.bypass_hosts
                            .iter()
                            .any(|allowed| match (&host, allowed) {
                                (url::Host::Domain(host), url::Host::Domain(allowed)) => {
                                    let host = host.trim_end_matches('.');
                                    host == allowed
                                        || host
                                            .strip_suffix(allowed)
                                            .is_some_and(|prefix| prefix.ends_with('.'))
                                }
                                _ => &host == allowed,
                            })
                    }))
    }

    fn status(&self, now: Instant) -> Value {
        let hosts: Vec<_> = self.bypass_hosts.iter().map(ToString::to_string).collect();
        json!({
            "active": true, "disable_network_blocking":self.options.disable_network_blocking,
            "raw_mode": self.options.raw_mode,
            "disable_scriptlets": self.options.disable_scriptlets,
            "disabled_scriptlets": self.options.disabled_scriptlets,
            "disable_cosmetics": self.options.disable_cosmetics,
            "bypass_hosts":hosts, "expires_in_ms":self.expires_at.saturating_duration_since(now).as_millis()
        })
    }
}

pub(crate) fn set_blocker_override(
    profile: ProfileId,
    mut options: ZeusBlockerOverride,
    ttl_ms: u64,
) -> Option<Value> {
    if !(1000..=120_000).contains(&ttl_ms)
        || options.bypass_hosts.len() > 16
        || options.disabled_scriptlets.len() > 16
        || options.disabled_scriptlets.iter().any(|name| {
            name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
    {
        return None;
    }
    if options.raw_mode {
        options.disable_network_blocking = true;
        options.disable_scriptlets = true;
        options.disable_cosmetics = true;
    }
    options.disabled_scriptlets.sort_unstable();
    options.disabled_scriptlets.dedup();
    let mut bypass_hosts = std::mem::take(&mut options.bypass_hosts)
        .iter()
        .map(|host| normalized_override_host(host))
        .collect::<Option<Vec<_>>>()?;
    bypass_hosts.sort_by_cached_key(ToString::to_string);
    bypass_hosts.dedup();
    let mut state = BLOCKER_OVERRIDE.lock().ok()?;
    let now = Instant::now();
    if active_override(&mut state, now).is_some_and(|active| active.profile != profile) {
        return None;
    }
    let active = BlockerOverride {
        profile,
        options,
        bypass_hosts,
        expires_at: now + Duration::from_millis(ttl_ms),
    };
    let status = active.status(now);
    *state = Some(active);
    Some(status)
}

pub(crate) fn reset_blocker_override(profile: Option<ProfileId>) -> Option<ProfileId> {
    let mut state = BLOCKER_OVERRIDE.lock().ok()?;
    let active = state.as_ref()?;
    if profile.is_some_and(|profile| profile != active.profile) {
        return None;
    }
    state.take().map(|active| active.profile)
}

fn for_profile<T>(profile: ProfileId, read: impl FnOnce(&BlockerOverride) -> T) -> Option<T> {
    let mut state = BLOCKER_OVERRIDE.lock().ok()?;
    active_override(&mut state, Instant::now())
        .filter(|active| active.profile == profile)
        .map(read)
}

pub(crate) fn scriptlet_override_for(profile: ProfileId) -> (bool, Vec<String>) {
    for_profile(profile, |active| {
        (
            active.options.disable_scriptlets,
            active.options.disabled_scriptlets.clone(),
        )
    })
    .unwrap_or_default()
}

pub(crate) fn cosmetics_disabled_for(profile: ProfileId) -> bool {
    for_profile(profile, |active| active.options.disable_cosmetics).unwrap_or_default()
}

pub(crate) fn blocker_override_expiry(profile: ProfileId) -> Option<Instant> {
    for_profile(profile, |active| active.expires_at)
}

pub(crate) fn blocker_override_status(profile: ProfileId) -> Value {
    for_profile(profile, |active| active.status(Instant::now())).unwrap_or_else(|| {
        json!({
            "active":false, "raw_mode":false, "disable_network_blocking":false,
            "disable_scriptlets":false, "disabled_scriptlets":[], "disable_cosmetics":false,
            "bypass_hosts":[], "expires_in_ms":0
        })
    })
}

pub(super) fn bypasses_block(profile: ProfileId, request_url: &str) -> bool {
    // The native request callback never waits for a QA control operation.
    BLOCKER_OVERRIDE.try_lock().ok().is_some_and(|mut state| {
        active_override(&mut state, Instant::now())
            .is_some_and(|active| active.bypasses(profile, request_url))
    })
}

pub(super) struct AdblockDecisionEvent {
    at: Instant,
    seq_id: u64,
    event_id: String,
    epoch_ms: u64,
    scope: AdblockViewScope,
    profile: ProfileId,
    host: String,
    path: String,
    method: Option<&'static str>,
    query_class: Value,
    request_key: u64,
    resource_type: NetworkResourceType,
    decision: &'static str,
    trace: NetworkDecisionTrace,
    applied: bool,
}

#[derive(Clone, PartialEq)]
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
    (profile, view): (ProfileId, &str),
    source: Option<&str>,
    request: &NetworkRequest<'_>,
    trace: NetworkDecisionTrace,
    bypassed: bool,
) -> Option<AdblockDecisionEvent> {
    let decision = match trace.decision {
        NetworkDecision::Block if bypassed => "bypassed_qa_override",
        NetworkDecision::Block => "blocked",
        NetworkDecision::Allow if trace.matched_exception => "allowed_exception",
        NetworkDecision::Allow => return None,
    };
    let origin = source.and_then(http_url).map(|url| url.origin());
    if origin.is_none() && !bypassed {
        return None;
    }
    let url = http_url(request.url())?;
    let host = url.host_str()?.to_owned();
    let _ = *CLOCK_ORIGIN;
    Some(AdblockDecisionEvent {
        at: Instant::now(),
        seq_id: 0,
        event_id: String::new(),
        epoch_ms: epoch_ms(),
        scope: AdblockViewScope {
            view: view.to_owned(),
            origin,
        },
        profile,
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
        DROPPED_EVENTS.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let (seq, events) = &mut *state;
    if events.len() == CAPACITY {
        events.pop_front();
        DROPPED_EVENTS.fetch_add(1, Ordering::Relaxed);
    }
    *seq += 1;
    event.seq_id = *seq;
    event.event_id = next_event_id();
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

pub(crate) fn recent_adblock_decisions(profile: ProfileId, limit: usize) -> Vec<Value> {
    recent(limit.min(CAPACITY), |event| event.profile == profile)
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
            let query = Some(&event.query_class);
            json!({
                "event_id":event.event_id,"seq_id":event.seq_id,"epoch_ms":event.epoch_ms,
                "clock_origin_epoch_ms":*CLOCK_ORIGIN,
                "t_ms":event.epoch_ms.saturating_sub(*CLOCK_ORIGIN),
                "host":event.host,"path":event.path,"method":event.method,"decision":event.decision,
                "query_class":query,"media_role":classification_field(query, "media_role", "unknown"),
                "classification_status":classification_field(query, "classification_status", "undetermined"),
                "confidence":classification_field(query, "confidence", "low"),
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
    fn blocker_override_is_profile_scoped_and_supports_expiry_and_reset() {
        let options = |disable_network_blocking, bypass_hosts| ZeusBlockerOverride {
            disable_network_blocking,
            bypass_hosts,
            ..Default::default()
        };
        let profile = ProfileId::from(1);
        let other_profile = ProfileId::from(2);
        assert_eq!(blocker_override_status(profile)["active"], false);
        assert!(set_blocker_override(profile, options(true, vec![]), 120_001).is_none());
        assert!(set_blocker_override(
            profile,
            options(false, vec!["https://example.test".into()]),
            1000
        )
        .is_none());
        let status = set_blocker_override(
            profile,
            options(false, vec!["GOOGLEVIDEO.COM.".into()]),
            30_000,
        )
        .unwrap();
        assert_eq!(status["bypass_hosts"], json!(["googlevideo.com"]));
        assert_eq!(status["expires_in_ms"], 30_000);
        assert!(bypasses_block(profile, "https://googlevideo.com/"));
        assert!(bypasses_block(
            profile,
            "https://sub.googlevideo.com./media"
        ));
        assert!(!bypasses_block(profile, "https://notgooglevideo.com/"));
        assert!(!bypasses_block(
            profile,
            "https://googlevideo.com.example.test/"
        ));
        assert!(!bypasses_block(other_profile, "https://googlevideo.com/"));
        assert!(set_blocker_override(other_profile, options(true, vec![]), 1000).is_none());
        assert_eq!(reset_blocker_override(Some(other_profile)), None);
        assert_eq!(blocker_override_status(profile)["active"], true);
        reset_blocker_override(Some(profile)).unwrap();
        assert!(!bypasses_block(profile, "https://googlevideo.com/"));
        assert_eq!(scriptlet_override_for(profile), (false, vec![]));
        assert!(!cosmetics_disabled_for(profile));
        set_blocker_override(
            profile,
            ZeusBlockerOverride {
                disable_scriptlets: true,
                disabled_scriptlets: vec!["prime".into()],
                disable_cosmetics: true,
                ..Default::default()
            },
            1000,
        )
        .unwrap();
        assert_eq!(
            scriptlet_override_for(profile),
            (true, vec!["prime".into()])
        );
        assert!(cosmetics_disabled_for(profile));
        assert!(!bypasses_block(profile, "https://unrelated.example/"));
        assert_eq!(scriptlet_override_for(other_profile), (false, vec![]));
        assert!(!cosmetics_disabled_for(other_profile));
        set_blocker_override(
            profile,
            ZeusBlockerOverride {
                raw_mode: true,
                ..Default::default()
            },
            1000,
        )
        .unwrap();
        assert_eq!(scriptlet_override_for(profile), (true, vec![]));
        assert!(cosmetics_disabled_for(profile));
        assert!(bypasses_block(profile, "https://unrelated.example/"));
        {
            let mut state = BLOCKER_OVERRIDE.lock().unwrap();
            let expiry = state.as_ref().unwrap().expires_at;
            assert!(
                active_override(&mut state, expiry - Duration::from_millis(1))
                    .is_some_and(|active| active.options.disable_scriptlets
                        && active.options.disable_cosmetics)
            );
            assert!(active_override(&mut state, expiry).is_none());
        }
        assert_eq!(scriptlet_override_for(profile), (false, vec![]));
        assert!(!cosmetics_disabled_for(profile));
        assert!(!bypasses_block(profile, "https://unrelated.example/"));
        set_blocker_override(profile, options(true, vec![]), 1000).unwrap();
        assert_eq!(reset_blocker_override(Some(profile)), Some(profile));
        assert_eq!(scriptlet_override_for(profile), (false, vec![]));
        assert!(!cosmetics_disabled_for(profile));
        assert!(!bypasses_block(profile, "https://unrelated.example/"));
        assert_eq!(blocker_override_status(profile)["expires_in_ms"], 0);
    }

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
        let profile = ProfileId::from(1);
        let source = (profile, scope.view.as_str());
        record(
            prepare(source, Some(top), &request, trace(), false).unwrap(),
            false,
        );
        assert!(scope.matching_block(key, epoch_ms()).is_none());
        record(
            prepare(source, Some(top), &request, trace(), false).unwrap(),
            true,
        );

        let row = &scope.recent()[0];
        let now = row["epoch_ms"].as_u64().unwrap();
        assert!(row["event_id"].as_str().unwrap().starts_with("ev"));
        assert_eq!(row["classification_status"], "undetermined");
        assert_eq!(row["confidence"], "low");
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
        record(
            prepare(source, Some(top), &request, trace(), true).unwrap(),
            false,
        );
        let bypass = &scope.recent()[0];
        assert_eq!(bypass["decision"], "bypassed_qa_override");
        assert_eq!(bypass["applied"], false);
        assert_eq!(recent_adblock_decisions(profile, 3).len(), 3);
        assert!(recent_adblock_decisions(ProfileId::from(2), 3).is_empty());
    }
}
