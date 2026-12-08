//! Read-only traversal and comparison of retained research events.

use std::collections::{HashMap, HashSet, VecDeque};

use rusqlite::{
    params, params_from_iter, types::Value as SqlValue, Connection, OptionalExtension, Row,
};
use serde_json::{json, Map, Value};
use url::Url;
use zephium_core::time::json_u64_ms;

use super::{db_error, read_caller_stack, read_text_json, snapshot_diff, ZeusResearchDb};

const EVENT_COLUMNS: &str = "e.id,e.event_id,e.parent_event_id,e.run_id,e.layer,e.sub_kind,
    e.epoch_ms,e.nav_id,e.request_id,e.media_session_id,e.tab_id,e.context_id,e.payload_json,
    e.event_epoch_ms,e.collected_epoch_ms";
const MAX_NEIGHBORHOOD: usize = 4096;
const DEFAULT_SEMANTIC_EVENTS: usize = 256;
pub const MAX_SEMANTIC_EVENTS: usize = 2048;
pub const MAX_DIVERGENCE_SUB_KINDS: usize = 32;

#[derive(Clone, Debug, Default)]
pub struct DivergenceFilter {
    pub sub_kinds: Vec<String>,
    pub media_session_id: Option<String>,
    pub spa_nav_seq: Option<i64>,
    pub after_t_ms: Option<f64>,
    pub anchor_sub_kind: Option<String>,
    pub max_events: Option<usize>,
}
// Leave room for the owner bridge envelope and graph metadata.
const MAX_GRAPH_BYTES: usize = 384 * 1024;
const SIGNATURE_FIELDS: &[&str] = &[
    "status",
    "phase",
    "media_role",
    "failure_source",
    "ev",
    "op",
    "scriptlet",
    "navigation_kind",
    "method",
    "kind",
    "correlation_status",
    "close_reason",
    "causal_certainty",
    "causal_basis",
    "async_kind",
    "async_stack_source",
];

struct Event {
    row_id: i64,
    event_id: Option<String>,
    parent_event_id: Option<String>,
    run_id: Option<String>,
    layer: String,
    sub_kind: Option<String>,
    epoch_ms: i64,
    event_epoch_ms: Option<i64>,
    collected_epoch_ms: Option<i64>,
    nav_id: Option<String>,
    request_id: Option<String>,
    media_session_id: Option<String>,
    tab_id: Option<String>,
    context_id: Option<String>,
    payload: Value,
}

fn event_row(row: &Row<'_>) -> rusqlite::Result<Event> {
    let id = |index| -> rusqlite::Result<Option<String>> {
        Ok(row
            .get::<_, Option<String>>(index)?
            .filter(|id| !id.is_empty()))
    };
    Ok(Event {
        row_id: row.get(0)?,
        event_id: id(1)?,
        parent_event_id: id(2)?,
        run_id: id(3)?,
        layer: row.get(4)?,
        sub_kind: row.get(5)?,
        epoch_ms: row.get(6)?,
        nav_id: id(7)?,
        request_id: id(8)?,
        media_session_id: id(9)?,
        tab_id: id(10)?,
        context_id: id(11)?,
        payload: read_text_json(row, 12)?,
        event_epoch_ms: row.get(13)?,
        collected_epoch_ms: row.get(14)?,
    })
}

impl Event {
    fn node_id(&self) -> String {
        self.event_id
            .clone()
            .unwrap_or_else(|| format!("ev_{}", self.row_id))
    }

    fn kind(&self) -> &str {
        self.sub_kind.as_deref().unwrap_or_default()
    }

    fn media_session(&self) -> Option<&str> {
        self.media_session_id.as_deref().or_else(|| {
            let field = match self.kind() {
                "buffer_append" => "session_id",
                "media_pipeline" if self.payload["kind"] == "mse" => "session_id",
                "media_pipeline" => "playback_session_id",
                _ => return None,
            };
            self.payload[field].as_str().filter(|id| !id.is_empty())
        })
    }

    fn signature(&self, structural: bool) -> Value {
        let mut signature = json!({"layer":self.layer,"sub_kind":self.sub_kind});
        if structural {
            for &field in SIGNATURE_FIELDS {
                if let Some(value) = self
                    .payload
                    .get(field)
                    .filter(|value| !value.is_object() && !value.is_array())
                {
                    signature[field] = value.clone();
                }
            }
        }
        signature
    }

    fn semantic_anchor(&self) -> Value {
        let mut anchor = json!({"layer":self.layer,"sub_kind":self.kind()});
        for field in [
            "op",
            "ev",
            "media_role",
            "scriptlet",
            "status",
            "phase",
            "method",
            "kind",
            "failure_source",
        ] {
            match &self.payload[field] {
                Value::String(value) if !value.trim().is_empty() => {
                    anchor[field] = json!(value.trim())
                }
                Value::Number(value) if field == "status" => {
                    anchor[field] = json!(value.to_string())
                }
                Value::Bool(value) => anchor[field] = json!(value),
                _ => {}
            }
        }
        if let Some(path) = ["request_url_hint", "path", "url"]
            .iter()
            .find_map(|field| {
                let value = self.payload[field].as_str()?.trim();
                if value.starts_with('/') && !value.starts_with("//") {
                    return value.split(['?', '#']).next().map(str::to_owned);
                }
                let url = Url::parse(value).ok()?;
                matches!(url.scheme(), "http" | "https").then(|| url.path().to_owned())
            })
        {
            anchor["path"] = json!(path);
        }
        anchor
    }

    fn summary(&self) -> Value {
        let mut summary = self.signature(true);
        for (field, value) in [
            ("node_id", json!(self.node_id())),
            ("row_id", json!(self.row_id)),
            ("event_id", json!(self.event_id)),
            ("parent_event_id", json!(self.parent_event_id)),
            ("run_id", json!(self.run_id)),
            ("epoch_ms", json!(self.event_epoch_ms)),
            ("event_epoch_ms", json!(self.event_epoch_ms)),
            ("collected_epoch_ms", json!(self.collected_epoch_ms)),
            (
                "timestamp_source",
                json!(if self.event_epoch_ms.is_some() {
                    "event"
                } else {
                    "missing"
                }),
            ),
            ("nav_id", json!(self.nav_id)),
            ("request_id", json!(self.request_id)),
            ("media_session_id", json!(self.media_session())),
            ("tab_id", json!(self.tab_id)),
            ("context_id", json!(self.context_id)),
            ("async_id", self.payload["async_id"].clone()),
            ("async_context_id", self.payload["async_context_id"].clone()),
            (
                "registration_event_id",
                self.payload["registration_event_id"].clone(),
            ),
            (
                "registration_parent_event_id",
                self.payload["registration_parent_event_id"].clone(),
            ),
            (
                "dispatch_event_id",
                self.payload["dispatch_event_id"].clone(),
            ),
            (
                "dispatch_parent_event_id",
                self.payload["dispatch_parent_event_id"].clone(),
            ),
            ("delay_ms", self.payload["delay_ms"].clone()),
        ] {
            summary[field] = value;
        }
        summary
    }

    fn same_capture(&self, other: &Self) -> bool {
        // Native request identifiers can recur in separately recorded captures.
        if self
            .tab_id
            .as_ref()
            .zip(other.tab_id.as_ref())
            .is_some_and(|(a, b)| a != b)
            || self
                .context_id
                .as_ref()
                .zip(other.context_id.as_ref())
                .is_some_and(|(a, b)| a != b)
        {
            return false;
        }
        match (&self.run_id, &other.run_id) {
            (Some(left), Some(right)) if left == right => {
                self.nav_id.is_none() || other.nav_id.is_none() || self.nav_id == other.nav_id
            }
            (None, None) => self.nav_id.is_some() && self.nav_id == other.nav_id,
            _ => false,
        }
    }

    fn async_event(&self) -> bool {
        self.layer == "async_causality"
    }

    fn confirms_parent(&self) -> bool {
        matches!(
            self.payload["causal_certainty"].as_str(),
            Some("direct" | "confirmed")
        )
    }

    fn is_network_terminal(&self) -> bool {
        matches!(self.kind(), "network_response" | "network_failure")
    }

    fn observed_scriptlet_request(&self) -> bool {
        self.kind() == "scriptlet_trace"
            && matches!(
                self.payload["correlation_status"].as_str(),
                Some("explicit" | "matched_unique")
            )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Basis {
    Parent,
    AsyncRegistration,
    RegistrationEvent,
    Request,
    CorrelatedRequest,
    Timer,
    Media,
    Navigation,
    Candidates,
}

impl Basis {
    fn evidence(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Parent => ("direct", "high", "parent_event_id"),
            Self::AsyncRegistration => ("direct", "high", "async_id"),
            Self::RegistrationEvent => ("direct", "high", "registration_event_id"),
            Self::Request => ("direct", "high", "request_id"),
            Self::CorrelatedRequest => ("correlated", "medium", "unconfirmed_request_id"),
            Self::Timer => ("correlated", "medium", "timer_triggered_request"),
            Self::Media => ("correlated", "medium", "media_session_sequence"),
            Self::Navigation => ("correlated", "medium", "nav_transition_sequence"),
            Self::Candidates => ("ambiguous", "low", "ambiguous_request_candidates"),
        }
    }
}

fn request_basis(from: &Event, to: &Event, include_correlated: bool) -> Option<Basis> {
    if !from.same_capture(to) {
        return None;
    }
    let same_request = from.request_id.is_some() && from.request_id == to.request_id;
    if same_request && from.is_network_terminal() && to.observed_scriptlet_request() {
        return Some(Basis::Request);
    }
    if to.kind() == "data_consumption"
        && (from.kind() == "network_response" || from.observed_scriptlet_request())
    {
        let status = &to.payload["correlation_status"];
        if same_request && status == "confirmed" {
            return Some(Basis::Request);
        }
        if include_correlated {
            if lists_request(to, from) {
                return Some(Basis::Candidates);
            }
            if same_request {
                return Some(Basis::CorrelatedRequest);
            }
        }
    }
    if include_correlated
        && to.is_network_terminal()
        && from.kind() == "scriptlet_trace"
        && from.payload["correlation_status"] == "ambiguous"
        && lists_request(from, to)
    {
        return Some(Basis::Candidates);
    }
    None
}

fn lists_request(event: &Event, request: &Event) -> bool {
    request.request_id.as_deref().is_some_and(|id| {
        event.payload["candidate_request_ids"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|candidate| candidate.as_str() == Some(id)))
    })
}

fn request_route(payload: &Value) -> Option<(String, String)> {
    let method = payload["method"].as_str()?.trim();
    if method.is_empty() {
        return None;
    }
    let url = if let Some(url) = payload["url"].as_str() {
        Url::parse(url).ok()?
    } else {
        let path = payload["path"].as_str()?.strip_prefix('/')?;
        Url::parse(&format!("{}/{path}", payload["origin"].as_str()?)).ok()?
    };
    matches!(url.scheme(), "http" | "https").then(|| {
        (
            method.to_ascii_uppercase(),
            format!("{}{}", url.origin().ascii_serialization(), url.path()),
        )
    })
}

// Sparse relationships are computed once, including which response is uniquely
// supported by a timer's recorded fetch/XHR send.
fn observed_edges(
    events: &[Event],
    complete: bool,
    include_correlated: bool,
) -> Vec<Vec<(usize, Basis)>> {
    let mut edges = vec![Vec::new(); events.len()];
    let mut by_route = HashMap::<_, Vec<(u64, usize)>>::new();
    let mut registrations = HashMap::<&str, Vec<usize>>::new();
    for (index, event) in events.iter().enumerate() {
        if event.async_event() && event.payload["phase"] == "registered" && event.confirms_parent()
        {
            if let Some(id) = event.payload["async_id"]
                .as_str()
                .filter(|id| !id.is_empty())
            {
                registrations.entry(id).or_default().push(index);
            }
        }
        if include_correlated && complete && event.kind() == "network_response" {
            let started = json_u64_ms(&event.payload["started_epoch_ms"])
                .or_else(|| json_u64_ms(&event.payload["response_epoch_ms"]))
                .or_else(|| {
                    event
                        .event_epoch_ms
                        .and_then(|epoch| u64::try_from(epoch).ok())
                });
            if let Some((route, started)) = request_route(&event.payload).zip(started) {
                by_route.entry(route).or_default().push((started, index));
            }
        }
    }
    for rows in by_route.values_mut() {
        rows.sort_unstable();
    }
    for (index, event) in events.iter().enumerate() {
        if complete
            && event.parent_event_id.is_none()
            && event.async_event()
            && event.confirms_parent()
            && matches!(
                event.payload["phase"].as_str(),
                Some("executed" | "cancelled")
            )
        {
            let id = event.payload["async_id"].as_str().unwrap_or_default();
            let mut matches =
                registrations
                    .get(id)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&parent| {
                        events[parent].same_capture(event)
                            && events[parent].payload["async_kind"] == event.payload["async_kind"]
                            && event.payload["async_kind"].is_string()
                    });
            if let Some(parent) = matches.next().filter(|_| matches.next().is_none()) {
                edges[parent].push((index, Basis::AsyncRegistration));
            }
        }
        if !include_correlated || !complete || event.kind() != "long_timer" {
            continue;
        }
        let Some(fired) = json_u64_ms(&event.payload["fired_epoch_ms"]) else {
            continue;
        };
        for request in event.payload["triggered_requests"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(candidates) = request_route(request).and_then(|route| by_route.get(&route))
            else {
                continue;
            };
            let start = candidates.partition_point(|&(epoch, _)| epoch < fired.saturating_sub(50));
            let mut matches = candidates[start..]
                .iter()
                .take_while(|&&(epoch, _)| epoch <= fired.saturating_add(500))
                .filter(|&&(_, target)| event.same_capture(&events[target]));
            if let Some(&(_, target)) = matches.next() {
                if matches.next().is_none() && !edges[index].contains(&(target, Basis::Timer)) {
                    edges[index].push((target, Basis::Timer));
                }
            }
        }
    }
    if include_correlated {
        add_sequence_edges(events, &mut edges);
    }
    edges
}

fn add_sequence_edges(events: &[Event], edges: &mut [Vec<(usize, Basis)>]) {
    let mut media = HashMap::<_, [Option<usize>; 4]>::new();
    let mut navigation = HashMap::<_, (usize, [bool; 2])>::new();
    for (target, event) in events.iter().enumerate() {
        let Some((nav_id, _)) = event.nav_id.as_deref().zip(event.event_epoch_ms) else {
            continue;
        };
        let Some(run_id) = event.run_id.as_deref() else {
            continue;
        };
        let stage = match event.kind() {
            "network_response" => Some(0),
            "data_consumption" => Some(1),
            "buffer_append" => Some(2),
            "media_pipeline" => Some(3),
            _ => None,
        };
        if let Some((stage, session)) = stage.zip(event.media_session()) {
            let stages = media
                .entry((run_id, event.tab_id.as_deref(), nav_id, session))
                .or_default();
            if stage > 0 {
                if let Some(source) = stages[stage - 1] {
                    edges[source].push((target, Basis::Media));
                }
            }
            stages[stage] = Some(target);
        }
        let key = (run_id, nav_id);
        if event.kind() == "spa_transition" {
            navigation.insert(key, (target, [false; 2]));
        } else if let Some(slot) = match stage {
            Some(0) => Some(0),
            Some(3) => Some(1),
            _ => None,
        } {
            if let Some((source, seen)) = navigation.get_mut(&key) {
                if !seen[slot] {
                    edges[*source].push((target, Basis::Navigation));
                    seen[slot] = true;
                }
            }
        }
    }
}

fn is_direct_parent(parent: &Event, child: &Event) -> bool {
    // Across navigations require an explicit causal witness in the same run and tab.
    let cross_navigation = child.confirms_parent()
        && parent.run_id.is_some()
        && parent.run_id == child.run_id
        && parent.tab_id.is_some()
        && parent.tab_id == child.tab_id
        && parent.nav_id.is_some()
        && child.nav_id.is_some()
        && parent.nav_id != child.nav_id;
    parent.row_id != child.row_id
        && (parent.same_capture(child) || cross_navigation)
        && (!(parent.async_event() || child.async_event()) || child.confirms_parent())
}

fn direct_parent(conn: &Connection, scope: &str, child: &Event) -> Result<Option<Event>, String> {
    let Some(id) = child.parent_event_id.as_deref() else {
        return Ok(None);
    };
    indexed_parent(conn, scope, child, id, |candidate| {
        is_direct_parent(candidate, child)
    })
}

fn indexed_parent(
    conn: &Connection,
    scope: &str,
    child: &Event,
    id: &str,
    matches: impl Fn(&Event) -> bool,
) -> Result<Option<Event>, String> {
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events e
        WHERE e.scope_key=?1 AND e.run_id IS ?2 AND e.event_id=?3"
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(db_error)?;
    let mut rows = stmt
        .query(params![scope, child.run_id, id])
        .map_err(db_error)?;
    let mut parent = None;
    while let Some(row) = rows.next().map_err(db_error)? {
        let candidate = event_row(row).map_err(db_error)?;
        if matches(&candidate) {
            if parent.is_some() {
                return Ok(None);
            }
            parent = Some(candidate);
        }
    }
    Ok(parent)
}

fn direct_children(
    conn: &Connection,
    scope: &str,
    parent: &Event,
    limit: usize,
) -> Result<Vec<Event>, String> {
    let Some(id) = parent.event_id.as_deref() else {
        return Ok(Vec::new());
    };
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events e
        WHERE e.scope_key=?1 AND e.run_id IS ?2 AND e.parent_event_id=?3 ORDER BY e.id"
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(db_error)?;
    let mut rows = stmt
        .query(params![scope, parent.run_id, id])
        .map_err(db_error)?;
    let mut children = Vec::new();
    while children.len() < limit {
        let Some(row) = rows.next().map_err(db_error)? else {
            break;
        };
        let child = event_row(row).map_err(db_error)?;
        if is_direct_parent(parent, &child)
            && direct_parent(conn, scope, &child)?
                .is_some_and(|event| event.row_id == parent.row_id)
        {
            children.push(child);
        }
    }
    Ok(children)
}

fn directly_related(
    conn: &Connection,
    scope: &str,
    event: &Event,
    forward: bool,
    limit: usize,
) -> Result<Vec<(Event, Basis)>, String> {
    let mut links = Vec::new();
    if let Some(id) = event.request_id.as_deref() {
        let sql = format!(
            "SELECT {EVENT_COLUMNS} FROM events e
            WHERE e.scope_key=?1 AND e.run_id IS ?2 AND e.request_id=?3 ORDER BY e.epoch_ms,e.id"
        );
        let mut stmt = conn.prepare_cached(&sql).map_err(db_error)?;
        let mut rows = stmt
            .query(params![scope, event.run_id, id])
            .map_err(db_error)?;
        while links.len() < limit {
            let Some(row) = rows.next().map_err(db_error)? else {
                break;
            };
            let candidate = event_row(row).map_err(db_error)?;
            let (from, to) = if forward {
                (event, &candidate)
            } else {
                (&candidate, event)
            };
            if candidate.row_id != event.row_id && request_basis(from, to, false).is_some() {
                links.push((candidate, Basis::Request));
            }
        }
    }
    let phase = event.payload["phase"].as_str();
    let legacy = event.parent_event_id.is_none() && matches!(phase, Some("executed" | "cancelled"));
    if !event.async_event()
        || !event.confirms_parent()
        || !(if forward {
            phase == Some("registered")
        } else {
            legacy
        })
    {
        return Ok(links);
    }
    let Some(id) = event.payload["async_id"]
        .as_str()
        .filter(|id| !id.is_empty())
    else {
        return Ok(links);
    };
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events e WHERE e.scope_key=?1 AND e.run_id IS ?2
        AND e.layer='async_causality' AND
        CASE WHEN json_valid(e.payload_json) THEN json_extract(e.payload_json,'$.async_id') END=?3
        ORDER BY e.epoch_ms,e.id"
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(db_error)?;
    let mut rows = stmt
        .query(params![scope, event.run_id, id])
        .map_err(db_error)?;
    let mut registrations = Vec::new();
    let mut executions = Vec::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        let candidate = event_row(row).map_err(db_error)?;
        if !candidate.same_capture(event)
            || !candidate.confirms_parent()
            || !event.payload["async_kind"].is_string()
            || candidate.payload["async_kind"] != event.payload["async_kind"]
        {
            continue;
        }
        match candidate.payload["phase"].as_str() {
            Some("registered") => {
                if !registrations.is_empty() {
                    return Ok(links);
                }
                registrations.push(candidate);
            }
            Some("executed" | "cancelled")
                if forward && candidate.parent_event_id.is_none() && executions.len() < limit =>
            {
                executions.push(candidate)
            }
            _ => {}
        }
    }
    if registrations.len() == 1 {
        if forward {
            if registrations[0].row_id == event.row_id {
                links.extend(
                    executions
                        .into_iter()
                        .map(|event| (event, Basis::AsyncRegistration)),
                );
            }
        } else {
            links.extend(
                registrations
                    .into_iter()
                    .map(|event| (event, Basis::AsyncRegistration)),
            );
        }
    }
    Ok(links)
}

fn registration_event(
    conn: &Connection,
    scope: &str,
    event: &Event,
) -> Result<Option<Event>, String> {
    let Some(id) = event.payload["registration_event_id"].as_str().filter(|_| {
        event.async_event()
            && event.payload["phase"] == "executed"
            && event.payload["async_id"].is_string()
    }) else {
        return Ok(None);
    };
    indexed_parent(conn, scope, event, id, |candidate| {
        candidate.async_event()
            && candidate.payload["phase"] == "registered"
            && candidate.payload["async_id"] == event.payload["async_id"]
            && candidate.payload["async_kind"] == event.payload["async_kind"]
            && is_direct_parent(candidate, event)
    })
}

impl ZeusResearchDb {
    #[allow(clippy::too_many_arguments)]
    pub fn traverse_event_graph(
        &self,
        scope_key: &str,
        seed_run_id: Option<&str>,
        seed_event_id: Option<&str>,
        seed_request_id: Option<&str>,
        seed_nav_id: Option<&str>,
        direction: &str,
        max_depth: usize,
        max_nodes: usize,
        include_correlated: bool,
    ) -> Result<Value, String> {
        let direction = if direction.is_empty() {
            "both"
        } else {
            direction
        };
        if !matches!(direction, "forward" | "reverse" | "both") {
            return Err("Invalid event graph direction.".into());
        }
        let seeds = [seed_run_id, seed_event_id, seed_request_id, seed_nav_id];
        if seeds.iter().all(Option::is_none)
            || seeds.iter().flatten().any(|id| id.trim().is_empty())
        {
            return Err("event_graph requires at least one non-empty seed ID.".into());
        }
        let max_depth = max_depth.clamp(1, 20);
        let max_nodes = max_nodes.clamp(1, 200);
        let fallback = seed_event_id
            .and_then(|id| id.strip_prefix("ev_"))
            .and_then(|id| id.parse::<i64>().ok())
            .filter(|id| *id > 0 && seed_event_id == Some(format!("ev_{id}").as_str()));
        let conn = self.connection()?;
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        // An exact seed and confirmed edges can be resolved entirely by indexes.
        // Correlated edges still use the existing bounded chronological neighborhood.
        let exact = seed_event_id.is_some() && !include_correlated;
        let (mut events, seed_rows, total, exact_neighborhood_capped) = {
            // Seed filters intersect. The indexed union expands the matched seeds
            // into their run, navigation and request neighborhoods within scope.
            let seed_source = match (seed_event_id, seed_request_id, seed_nav_id) {
                (Some(_), _, _) => "SELECT * FROM events WHERE scope_key=?1 AND event_id=?3
                    UNION ALL SELECT * FROM events WHERE scope_key=?1 AND id=?6 AND coalesce(event_id,'')=''",
                (_, Some(_), _) => "SELECT * FROM events WHERE scope_key=?1 AND request_id=?4",
                (_, _, Some(_)) => "SELECT * FROM events WHERE scope_key=?1 AND nav_id=?5",
                _ => "SELECT * FROM events WHERE scope_key=?1 AND run_id=?2",
            };
            let seeds = format!(
                "WITH seeds AS MATERIALIZED (
                    SELECT id,run_id,nav_id,request_id FROM ({seed_source})
                    WHERE (?2 IS NULL OR run_id=?2) AND (?4 IS NULL OR request_id=?4)
                      AND (?5 IS NULL OR nav_id=?5)
                )"
            );
            let neighborhood = "
                    SELECT id FROM seeds
                    UNION ALL SELECT e.id FROM (SELECT DISTINCT run_id FROM seeds) s
                        JOIN events e ON e.scope_key=?1 AND e.run_id=s.run_id
                    UNION ALL SELECT e.id FROM (SELECT DISTINCT nav_id FROM seeds) s
                        JOIN events e ON e.scope_key=?1 AND e.nav_id=s.nav_id AND s.nav_id<>''
                    UNION ALL SELECT e.id FROM (SELECT DISTINCT request_id FROM seeds) s
                        JOIN events e ON e.scope_key=?1 AND e.request_id=s.request_id AND s.request_id<>''";
            let sql = if exact {
                // Check the cap using IDs only. Exact traversal still loads only seed rows.
                format!("{seeds} SELECT {EVENT_COLUMNS},1 AS is_seed,count(*) OVER () AS neighborhood_size,
                    (SELECT count(*) > ?7 FROM (
                        SELECT DISTINCT id FROM ({neighborhood}) LIMIT (?7 + 1)
                    )) AS neighborhood_capped
                    FROM seeds s JOIN events e ON e.id=s.id ORDER BY e.epoch_ms,e.id LIMIT ?7")
            } else {
                format!("{seeds}, neighborhood AS (SELECT DISTINCT id FROM ({neighborhood}))
                SELECT {EVENT_COLUMNS},s.id IS NOT NULL AS is_seed,count(*) OVER () AS neighborhood_size
                FROM neighborhood n JOIN events e ON e.id=n.id LEFT JOIN seeds s ON s.id=e.id
                ORDER BY is_seed DESC,e.epoch_ms,e.id LIMIT ?7")
            };
            let mut stmt = tx.prepare(&sql).map_err(db_error)?;
            let mut rows = stmt
                .query(params![
                    scope_key,
                    seed_run_id,
                    seed_event_id,
                    seed_request_id,
                    seed_nav_id,
                    fallback,
                    MAX_NEIGHBORHOOD
                ])
                .map_err(db_error)?;
            let mut events = Vec::new();
            let mut total = 0;
            let mut exact_neighborhood_capped = false;
            while let Some(row) = rows.next().map_err(db_error)? {
                total = row.get("neighborhood_size").map_err(db_error)?;
                if exact {
                    exact_neighborhood_capped = row.get("neighborhood_capped").map_err(db_error)?;
                }
                events.push((
                    event_row(row).map_err(db_error)?,
                    row.get::<_, bool>("is_seed").map_err(db_error)?,
                ));
            }
            events.sort_unstable_by_key(|(event, _)| (event.epoch_ms, event.row_id));
            let mut seed_rows = Vec::new();
            let events = events
                .into_iter()
                .enumerate()
                .map(|(index, (event, is_seed))| {
                    if is_seed {
                        seed_rows.push(index);
                    }
                    event
                })
                .collect::<Vec<_>>();
            (events, seed_rows, total, exact_neighborhood_capped)
        };
        let sparse = observed_edges(&events, total == events.len(), include_correlated);
        let mut reverse = vec![Vec::new(); events.len()];
        for (from, links) in sparse.iter().enumerate() {
            for &(to, basis) in links {
                reverse[to].push((from, basis));
            }
        }
        let mut queue = VecDeque::new();
        let neighborhood_len = events.len();
        let mut by_row: HashMap<_, _> = events
            .iter()
            .enumerate()
            .map(|(index, event)| (event.row_id, index))
            .collect();
        let mut visited = HashSet::new();
        let mut nodes = Vec::new();
        let mut seed_node_ids = Vec::new();
        let initial_rows_capped = total > neighborhood_len;
        let neighborhood_capped = initial_rows_capped || exact_neighborhood_capped;
        let mut node_limit_capped = false;
        let mut byte_budget_capped = false;
        let mut bytes = 0;
        let mut add_node = |event: &Event,
                            seed: bool,
                            has_parent: bool,
                            node_limit_capped: &mut bool|
         -> Result<bool, String> {
            let mut summary = event.summary();
            if let Some(stack) = event.payload.get("caller_stack") {
                summary["caller_stack"] = stack.clone();
            }
            if let Some(hash) = event.payload["caller_stack_hash"].as_str() {
                summary["caller_stack_hash"] = json!(hash);
                if summary["caller_stack"].is_null() {
                    if let Some(stack) =
                        read_caller_stack(&tx, scope_key, hash).map_err(db_error)?
                    {
                        summary["caller_stack"] = stack["frames"].clone();
                    }
                }
            }
            if event.parent_event_id.is_some() || event.async_event() {
                summary["parent_status"] = json!(if has_parent {
                    "confirmed"
                } else if event.parent_event_id.is_some() {
                    "unresolved"
                } else {
                    "unknown"
                });
            }
            let seed_id = seed.then(|| event.node_id());
            let size = summary.to_string().len()
                + seed_id.as_ref().map_or(0, |id| json!(id).to_string().len())
                + 2;
            let node_limit = nodes.len() >= max_nodes;
            let byte_budget = bytes + size > MAX_GRAPH_BYTES;
            *node_limit_capped |= node_limit;
            byte_budget_capped |= byte_budget;
            if node_limit || byte_budget {
                return Ok(false);
            }
            bytes += size;
            nodes.push(summary);
            seed_node_ids.extend(seed_id);
            Ok(true)
        };
        let has_legacy_parent = |index: usize| {
            reverse.get(index).is_some_and(|links| {
                links
                    .iter()
                    .any(|(_, basis)| *basis == Basis::AsyncRegistration)
            })
        };
        let parent_status = |index, event: &Event| -> Result<bool, String> {
            if has_legacy_parent(index) || direct_parent(&tx, scope_key, event)?.is_some() {
                return Ok(true);
            }
            Ok(exact
                && event.async_event()
                && event.parent_event_id.is_none()
                && directly_related(&tx, scope_key, event, false, 1)?
                    .iter()
                    .any(|(_, basis)| *basis == Basis::AsyncRegistration))
        };
        for index in seed_rows {
            let event = &events[index];
            if !add_node(
                event,
                true,
                parent_status(index, event)?,
                &mut node_limit_capped,
            )? {
                break;
            }
            visited.insert(index);
            queue.push_back((index, 0));
        }
        let mut depth_boundary = HashSet::new();
        let mut omitted = HashSet::new();
        let mut edge_set = HashSet::new();
        let mut traversed_edges = Vec::new();
        while let Some((index, depth)) = queue.pop_front() {
            for forward in [true, false] {
                if (forward && direction == "reverse") || (!forward && direction == "forward") {
                    continue;
                }
                let event = &events[index];
                let direct = if forward {
                    let children = direct_children(&tx, scope_key, event, max_nodes + 1)?;
                    if children.len() > max_nodes {
                        node_limit_capped = true;
                    }
                    children
                } else {
                    direct_parent(&tx, scope_key, event)?.into_iter().collect()
                };
                let mut indexed: Vec<_> = direct
                    .into_iter()
                    .map(|event| (event, Basis::Parent))
                    .collect();
                if !forward {
                    indexed.extend(
                        registration_event(&tx, scope_key, event)?
                            .map(|event| (event, Basis::RegistrationEvent)),
                    );
                }
                if exact {
                    let related = directly_related(&tx, scope_key, event, forward, max_nodes + 1)?;
                    node_limit_capped |= related.len() > max_nodes;
                    indexed.extend(related);
                }
                let mut links = Vec::new();
                for (event, basis) in indexed {
                    let other = *by_row.entry(event.row_id).or_insert_with(|| {
                        events.push(event);
                        events.len() - 1
                    });
                    links.push((other, basis));
                }
                links.extend(
                    if forward {
                        sparse.get(index)
                    } else {
                        reverse.get(index)
                    }
                    .into_iter()
                    .flatten()
                    .copied(),
                );
                let event = &events[index];
                if !exact
                    && (event.request_id.is_some()
                        || include_correlated
                            && matches!(event.kind(), "data_consumption" | "scriptlet_trace"))
                {
                    links.extend(events[..neighborhood_len].iter().enumerate().filter_map(
                        |(other, candidate)| {
                            if index == other {
                                return None;
                            }
                            let (from, to) = if forward {
                                (event, candidate)
                            } else {
                                (candidate, event)
                            };
                            request_basis(from, to, include_correlated).map(|basis| (other, basis))
                        },
                    ));
                }
                for (other, basis) in links {
                    if !visited.contains(&other) {
                        if depth == max_depth {
                            depth_boundary.insert(other);
                            continue;
                        }
                        if omitted.contains(&other) {
                            continue;
                        }
                        let event = &events[other];
                        let parent = (forward
                            && matches!(basis, Basis::Parent | Basis::AsyncRegistration))
                            || parent_status(other, event)?;
                        if !add_node(event, false, parent, &mut node_limit_capped)? {
                            omitted.insert(other);
                            continue;
                        }
                        visited.insert(other);
                        queue.push_back((other, depth + 1));
                    }
                    let (from, to) = if forward {
                        (index, other)
                    } else {
                        (other, index)
                    };
                    if edge_set.insert((from, to, basis)) {
                        traversed_edges.push((from, to, basis));
                    }
                }
            }
        }
        let depth_capped = depth_boundary
            .into_iter()
            .any(|index| !visited.contains(&index));
        let mut edges = Vec::new();
        for (from, to, basis) in traversed_edges {
            let (edge_kind, confidence, basis) = basis.evidence();
            let (from, to) = (&events[from], &events[to]);
            let edge = json!({
                "from":from.node_id(),"to":to.node_id(),"from_row_id":from.row_id,"to_row_id":to.row_id,
                "edge_kind":edge_kind,"confidence":confidence,"basis":basis,
                "causal_certainty":match edge_kind {
                    "direct" => "confirmed",
                    "correlated" => "inferred",
                    _ => "unknown",
                }
            });
            bytes += edge.to_string().len() + 1;
            if bytes > MAX_GRAPH_BYTES {
                byte_budget_capped = true;
                break;
            }
            edges.push(edge);
        }
        let traversal_capped = depth_capped || node_limit_capped || byte_budget_capped;
        let seed_ancestry_complete =
            !traversal_capped && (!neighborhood_capped || exact && direction != "forward");
        // Historically exact traversal reported only caps on the rows it used.
        let truncated = initial_rows_capped || traversal_capped;
        Ok(json!({
            "ok":true,"direction":direction,"max_depth":max_depth,"include_correlated":include_correlated,
            "seed_node_ids":seed_node_ids,"nodes":nodes,"edges":edges,"truncated":truncated,
            "completeness":{
                "total_nodes_in_scope":(!exact).then_some(total),
                "returned_nodes":nodes.len(),
                "returned_edges":edges.len(),
                "seed_ancestry_complete":seed_ancestry_complete,
                "neighborhood_capped":neighborhood_capped,
                "depth_capped":depth_capped,
                "node_limit_capped":node_limit_capped,
                "byte_budget_capped":byte_budget_capped
            }
        }))
    }

    pub fn find_first_divergence(
        &self,
        scope_key: &str,
        left_run_id: &str,
        right_run_id: &str,
        align_by: &str,
    ) -> Result<Option<Value>, String> {
        self.find_first_divergence_filtered(
            scope_key,
            left_run_id,
            right_run_id,
            align_by,
            &DivergenceFilter::default(),
        )
    }

    pub fn find_first_divergence_filtered(
        &self,
        scope_key: &str,
        left_run_id: &str,
        right_run_id: &str,
        align_by: &str,
        filter: &DivergenceFilter,
    ) -> Result<Option<Value>, String> {
        let align_by = if align_by.is_empty() {
            "signature"
        } else {
            align_by
        };
        if !matches!(align_by, "signature" | "sub_kind" | "semantic") {
            return Err("Invalid first divergence alignment.".into());
        }
        if filter.sub_kinds.len() > MAX_DIVERGENCE_SUB_KINDS {
            return Err("Invalid sub_kinds: expected at most 32 items.".into());
        }
        if filter.after_t_ms.is_some_and(|time| !time.is_finite()) {
            return Err("Invalid after_t_ms: expected a finite number.".into());
        }
        let max_events = filter
            .max_events
            .unwrap_or(DEFAULT_SEMANTIC_EVENTS)
            .clamp(1, MAX_SEMANTIC_EVENTS);
        let mut predicate = "e.scope_key=?1 AND e.run_id=?2".to_owned();
        let mut bindings = vec![SqlValue::Text(scope_key.into()), SqlValue::Null];
        if !filter.sub_kinds.is_empty() {
            let placeholders = vec!["?"; filter.sub_kinds.len()].join(",");
            predicate.push_str(&format!(" AND e.sub_kind IN ({placeholders})"));
            bindings.extend(filter.sub_kinds.iter().cloned().map(SqlValue::Text));
        }
        if let Some(session) = &filter.media_session_id {
            predicate.push_str(" AND e.media_session_id = ?");
            bindings.push(SqlValue::Text(session.clone()));
        }
        if let Some(sequence) = filter.spa_nav_seq {
            predicate.push_str(
                " AND CAST(json_extract(e.payload_json, '$.spa_nav_seq') AS INTEGER) = ?",
            );
            bindings.push(SqlValue::Integer(sequence));
        }
        if let Some(time) = filter.after_t_ms {
            predicate.push_str(
                " AND json_type(e.payload_json, '$.t_ms') IN ('integer','real')
                AND json_extract(e.payload_json, '$.t_ms') >= ?",
            );
            bindings.push(SqlValue::Real(time));
        }
        let run_bindings = |id: &str| {
            let mut values = bindings.clone();
            values[1] = SqlValue::Text(id.into());
            values
        };
        let left_bindings = run_bindings(left_run_id);
        let right_bindings = run_bindings(right_run_id);
        let conn = self.connection()?;
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        let metadata_sql = format!(
            "SELECT degraded,(SELECT count(*) FROM events e WHERE {predicate}),
                build_id,navigation_kind,initial_visibility,visibility_confounded
                FROM runs r WHERE scope_key=?1 AND run_id=?2"
        );
        let metadata = |values: &[SqlValue]| -> Result<Option<RunConditions>, String> {
            tx.query_row(&metadata_sql, params_from_iter(values), |r| {
                Ok(RunConditions {
                    degraded: r.get(0)?,
                    count: r.get(1)?,
                    build: r.get(2)?,
                    navigation: r.get(3)?,
                    initial_visibility: r.get(4)?,
                    visibility_confounded: r.get(5)?,
                })
            })
            .optional()
            .map_err(db_error)
        };
        let (Some(left_run), Some(right_run)) =
            (metadata(&left_bindings)?, metadata(&right_bindings)?)
        else {
            return Ok(None);
        };
        let sql = format!(
            "SELECT {EVENT_COLUMNS} FROM events e WHERE {predicate} ORDER BY e.epoch_ms,e.id"
        );
        let build = super::build_comparison(left_run.build.as_deref(), right_run.build.as_deref());
        let mut warnings = Vec::new();
        for (condition, warning) in [
            (build["build_mismatch"] == true, "build_id_mismatch"),
            (
                left_run
                    .navigation
                    .as_ref()
                    .zip(right_run.navigation.as_ref())
                    .is_some_and(|(left, right)| left != right),
                "navigation_kind_mismatch",
            ),
            (left_run.degraded, "left_run_degraded"),
            (right_run.degraded, "right_run_degraded"),
            (
                left_run
                    .initial_visibility
                    .as_ref()
                    .zip(right_run.initial_visibility.as_ref())
                    .is_some_and(|(left, right)| left != right),
                "visibility_state_mismatch",
            ),
            (left_run.visibility_confounded, "left_visibility_confounded"),
            (
                right_run.visibility_confounded,
                "right_visibility_confounded",
            ),
            (
                align_by == "semantic" && left_run.count > max_events,
                "left_sequence_truncated",
            ),
            (
                align_by == "semantic" && right_run.count > max_events,
                "right_sequence_truncated",
            ),
        ] {
            if condition {
                warnings.push(warning);
            }
        }
        let mut result = json!({
            "ok":true,"left_run_id":left_run_id,"right_run_id":right_run_id,"align_by":align_by,
            "left_total_events":left_run.count,"right_total_events":right_run.count,
            "build_comparison":build,"condition_warnings":warnings,
            "completeness":{"left_degraded":left_run.degraded,"right_degraded":right_run.degraded,
                "left_event_count":left_run.count,"right_event_count":right_run.count}
        });
        if align_by == "semantic" {
            let mut stmt = tx.prepare(&format!("{sql} LIMIT ?")).map_err(db_error)?;
            let mut read = |mut values: Vec<SqlValue>| {
                values.push(SqlValue::Integer(max_events as i64));
                stmt.query_map(params_from_iter(values), event_row)
                    .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
                    .map_err(db_error)
            };
            let left = read(left_bindings)?;
            let right = read(right_bindings)?;
            let anchor_offset = |events: &[Event]| {
                filter.anchor_sub_kind.as_ref().and_then(|anchor| {
                    events
                        .iter()
                        .position(|event| event.sub_kind.as_ref() == Some(anchor))
                })
            };
            let (left_offset, right_offset) = (anchor_offset(&left), anchor_offset(&right));
            if filter.anchor_sub_kind.is_some() {
                result["anchor_offset_left"] = json!(left_offset);
                result["anchor_offset_right"] = json!(right_offset);
            }
            semantic_comparison(
                &mut result,
                &left[left_offset.unwrap_or(0)..],
                &right[right_offset.unwrap_or(0)..],
            );
            return Ok(Some(result));
        }
        let mut left_bindings = left_bindings;
        let mut right_bindings = right_bindings;
        let sql = if let Some(anchor) = &filter.anchor_sub_kind {
            let mut anchor_stmt = tx
                .prepare(&format!(
                    "SELECT position FROM (
                    SELECT e.sub_kind, row_number() OVER (ORDER BY e.epoch_ms,e.id) - 1 AS position
                    FROM events e WHERE {predicate}
                ) WHERE sub_kind = ? ORDER BY position LIMIT 1"
                ))
                .map_err(db_error)?;
            for (values, key) in [
                (&mut left_bindings, "anchor_offset_left"),
                (&mut right_bindings, "anchor_offset_right"),
            ] {
                values.push(SqlValue::Text(anchor.clone()));
                let offset: Option<i64> = anchor_stmt
                    .query_row(params_from_iter(values.iter()), |row| row.get(0))
                    .optional()
                    .map_err(db_error)?;
                result[key] = json!(offset);
                if let Some(last) = values.last_mut() {
                    *last = SqlValue::Integer(offset.unwrap_or(0));
                }
            }
            format!("{sql} LIMIT -1 OFFSET ?")
        } else {
            sql
        };
        let mut left_stmt = tx.prepare(&sql).map_err(db_error)?;
        let mut right_stmt = tx.prepare(&sql).map_err(db_error)?;
        let mut left_rows = left_stmt
            .query(params_from_iter(left_bindings))
            .map_err(db_error)?;
        let mut right_rows = right_stmt
            .query(params_from_iter(right_bindings))
            .map_err(db_error)?;
        let mut prefix_tail = VecDeque::new();
        let mut index = 0;
        let first = loop {
            let left = left_rows
                .next()
                .map_err(db_error)?
                .map(event_row)
                .transpose()
                .map_err(db_error)?;
            let right = right_rows
                .next()
                .map_err(db_error)?
                .map(event_row)
                .transpose()
                .map_err(db_error)?;
            let structural = align_by == "signature";
            let left_signature = left.as_ref().map(|event| event.signature(structural));
            let right_signature = right.as_ref().map(|event| event.signature(structural));
            match (&left, &right) {
                (None, None) => break Value::Null,
                (Some(left), Some(right)) if left_signature == right_signature => {
                    if prefix_tail.len() == 5 {
                        prefix_tail.pop_front();
                    }
                    prefix_tail.push_back(json!({"index":index,"left_event":left.summary(),"right_event":right.summary()}));
                    index += 1;
                    continue;
                }
                _ => {}
            }
            let kind = match (&left, &right) {
                (_, None) => "missing_in_right",
                (None, _) => "extra_in_right",
                _ => "signature_mismatch",
            };
            let mut diffs = Vec::new();
            let empty = Value::Object(Map::new());
            snapshot_diff(
                "",
                Some(left_signature.as_ref().unwrap_or(&empty)),
                Some(right_signature.as_ref().unwrap_or(&empty)),
                &mut diffs,
            );
            break json!({
                "index":index,"kind":kind,
                "left_event":left.as_ref().map(Event::summary),"right_event":right.as_ref().map(Event::summary),
                "left_signature":left_signature,"right_signature":right_signature,"field_diffs":diffs
            });
        };
        result["diverged"] = json!(!first.is_null());
        result["matched_prefix_len"] = json!(index);
        result["shared_prefix_tail"] = json!(prefix_tail);
        result["first_divergence"] = first;
        Ok(Some(result))
    }
}

struct RunConditions {
    degraded: bool,
    count: usize,
    build: Option<String>,
    navigation: Option<String>,
    initial_visibility: Option<String>,
    visibility_confounded: bool,
}

fn anchor_weight(left: &Value, right: &Value) -> usize {
    if left == right {
        // Preserve the longest exact subsequence. Partial matches only break ties.
        MAX_SEMANTIC_EVENTS + 1
    } else if [
        "layer",
        "sub_kind",
        "path",
        "op",
        "ev",
        "media_role",
        "scriptlet",
        "method",
        "kind",
    ]
    .iter()
    .all(|field| left[*field] == right[*field])
    {
        1
    } else {
        0
    }
}

fn lcs_pairs(left: &[Value], right: &[Value]) -> Vec<(usize, usize)> {
    let stride = right.len() + 1;
    let mut scores = vec![0; (left.len() + 1) * stride];
    for i in (0..left.len()).rev() {
        for j in (0..right.len()).rev() {
            let pair = scores[(i + 1) * stride + j + 1] + anchor_weight(&left[i], &right[j]);
            scores[i * stride + j] = pair
                .max(scores[(i + 1) * stride + j])
                .max(scores[i * stride + j + 1]);
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut pairs = Vec::new();
    while i < left.len() && j < right.len() {
        let weight = anchor_weight(&left[i], &right[j]);
        if weight > 0 && scores[(i + 1) * stride + j + 1] + weight == scores[i * stride + j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if scores[(i + 1) * stride + j] >= scores[i * stride + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

fn semantic_comparison(result: &mut Value, left: &[Event], right: &[Event]) {
    let left_anchors: Vec<_> = left.iter().map(Event::semantic_anchor).collect();
    let right_anchors: Vec<_> = right.iter().map(Event::semantic_anchor).collect();
    let pairs = lcs_pairs(&left_anchors, &right_anchors);
    let prefix = pairs
        .iter()
        .enumerate()
        .take_while(|&(index, &(i, j))| {
            i == index && j == index && left_anchors[i] == right_anchors[j]
        })
        .count();
    let mut aligned_pairs_count = 0;
    let mut gaps = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (next_left, next_right) in pairs {
        if i < next_left || j < next_right {
            gaps.push((i..next_left, j..next_right));
        }
        i = next_left + 1;
        j = next_right + 1;
        if left_anchors[next_left] == right_anchors[next_right] {
            aligned_pairs_count += 1;
        } else {
            // A weaker anchor pairs a changed event without swallowing an
            // adjacent insertion or deletion in the same exact-match gap.
            gaps.push((next_left..i, next_right..j));
        }
    }
    if i < left.len() || j < right.len() {
        gaps.push((i..left.len(), j..right.len()));
    }
    let mut first = Value::Null;
    let mut first_replacement = Value::Null;
    let (mut left_only, mut right_only) = (Vec::new(), Vec::new());
    for (left_gap, right_gap) in gaps {
        let (i, j) = (left_gap.start, right_gap.start);
        let deleted = !left_gap.is_empty();
        let inserted = !right_gap.is_empty();
        if first.is_null() || (deleted && inserted && first_replacement.is_null()) {
            let left_anchor = deleted.then(|| &left_anchors[i]);
            let right_anchor = inserted.then(|| &right_anchors[j]);
            let mut diffs = Vec::new();
            snapshot_diff("", left_anchor, right_anchor, &mut diffs);
            let divergence = json!({
                "index":i, "left_index":i, "right_index":j,
                "kind":match (deleted, inserted) {
                    (true, true) => "replaced",
                    (true, false) => "deleted",
                    _ => "inserted",
                },
                "left_event":deleted.then(|| left[i].summary()),
                "right_event":inserted.then(|| right[j].summary()),
                "left_signature":left_anchor,"right_signature":right_anchor,"field_diffs":diffs,
            });
            if first.is_null() {
                first = divergence.clone();
            }
            if deleted && inserted {
                first_replacement = divergence;
            }
        }
        left_only.extend(left_gap.map(|index| unmatched_event(index, &left[index])));
        right_only.extend(right_gap.map(|index| unmatched_event(index, &right[index])));
    }
    result["diverged"] = json!(!first.is_null());
    result["matched_prefix_len"] = json!(prefix);
    result["shared_prefix_tail"] =
        json!((prefix.saturating_sub(5)..prefix).map(|index| json!({
        "index":index,"left_event":left[index].summary(),"right_event":right[index].summary()
    })).collect::<Vec<_>>());
    result["first_divergence"] = first;
    result["first_replacement"] = first_replacement;
    result["aligned_pairs_count"] = json!(aligned_pairs_count);
    result["left_only_events"] = json!(left_only);
    result["right_only_events"] = json!(right_only);
    result["completeness"]["left_compared_events"] = json!(left.len());
    result["completeness"]["right_compared_events"] = json!(right.len());
}

fn unmatched_event(index: usize, event: &Event) -> Value {
    json!({"index":index,"row_id":event.row_id,"node_id":event.node_id(),"layer":event.layer,"sub_kind":event.sub_kind})
}
