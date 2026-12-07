//! Owned, bounded observation jobs. Only sanitized engine output is retained.
use super::{live_tools_allowed, parse_capture_patterns, witness, BrowseTarget, WorkProductState};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;
use zephium_app::{work_runtime::WorkAttemptProbe, Handle, ZeusSelectedBrowseScope};
use zephium_core::{ids::ProfileId, work::WorkId};
use zephium_engine::ZeusAsyncCapture;

pub(super) const NAME: &str = "zeus_observe_job";
const KINDS: [&str; 8] = [
    "resources",
    "network_events",
    "network_failures",
    "console",
    "long_tasks",
    "captured_bodies",
    "youtube_timeline",
    "adblock_decisions",
];
const MAX_JOBS: usize = 8;
const MAX_BYTES: usize = 1536 * 1024;
const MAX_ITEMS: usize = 4096;
const MAX_PAGE_BYTES: usize = 384 * 1024;
const MAX_EVENT_BYTES: usize = MAX_PAGE_BYTES - 2048;
const MAX_GAPS: usize = 32;

pub(super) enum Request {
    Start {
        duration_ms: u64,
        patterns: Vec<String>,
        async_capture: ZeusAsyncCapture,
    },
    Status {
        id: String,
        filter: Filter,
    },
    Events {
        id: String,
        cursor: Option<i64>,
        limit: usize,
    },
    List {
        offset: usize,
        limit: usize,
    },
    Stop {
        id: String,
    },
}

pub(super) fn parse(args: &Value) -> Option<Request> {
    let fields = args.as_object()?;
    let keys = |allowed: &[&str]| {
        fields
            .keys()
            .all(|key| key == "op" || allowed.contains(&key.as_str()))
    };
    let id = || {
        args["job_id"]
            .as_str()
            .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_owned)
    };
    let number = |key: &str, default, min, max| match args.get(key) {
        Some(value) => value.as_u64().filter(|n| (min..=max).contains(n)),
        None => Some(default),
    };
    match args["op"].as_str()? {
        "start"
            if keys(&[
                "duration_ms",
                "capture_body_patterns",
                "capture_async_causality",
                "min_timer_ms",
            ]) =>
        {
            Some(Request::Start {
                duration_ms: number("duration_ms", 30_000, 5_000, 120_000)?,
                patterns: parse_capture_patterns(args.get("capture_body_patterns"))?,
                async_capture: ZeusAsyncCapture::parse(args)?,
            })
        }
        "status" if keys(&["job_id", "kind", "query", "offset", "limit"]) => {
            let kind = match args.get("kind") {
                None => "all",
                Some(value) => value.as_str()?,
            };
            let kind = if kind == "all" {
                None
            } else {
                Some(KINDS.iter().position(|name| *name == kind)?)
            };
            let query = match args.get("query") {
                None => String::new(),
                Some(value) => value
                    .as_str()
                    .filter(|s| s.len() <= 256 && !s.chars().any(char::is_control))?
                    .to_owned(),
            };
            Some(Request::Status {
                id: id()?,
                filter: Filter {
                    kind,
                    query,
                    offset: number("offset", 0, 0, u64::MAX)?,
                    limit: number("limit", 30, 1, 100)? as usize,
                },
            })
        }
        "events" if keys(&["job_id", "cursor", "limit"]) => Some(Request::Events {
            id: id()?,
            cursor: match args.get("cursor") {
                Some(v) if !v.is_null() => Some(i64::try_from(v.as_u64()?).ok()?),
                _ => None,
            },
            limit: number("limit", 30, 1, 100)? as usize,
        }),
        "list" if keys(&["offset", "limit"]) => Some(Request::List {
            offset: usize::try_from(number("offset", 0, 0, u64::MAX)?).ok()?,
            limit: number("limit", 30, 1, 100)? as usize,
        }),
        "stop" if keys(&["job_id"]) => Some(Request::Stop { id: id()? }),
        _ => None,
    }
}

pub(super) fn schema() -> Value {
    json!({
        "type":"object", "properties":{
            "op":{"enum":["start","status","stop","events","list"]},
            "duration_ms":{"type":"integer","minimum":5000,"maximum":120000,"default":30000},
            "tab_id":{"type":"string","maxLength":26,"description":super::TAB_ID_DESCRIPTION},
            "capture_body_patterns":{"type":"array","maxItems":12,"items":{"type":"string","minLength":1,"maxLength":256}},
            "capture_async_causality":{"type":"boolean","default":false},
            "min_timer_ms":{"type":"integer","minimum":0,"maximum":60000,"default":250},
            "job_id":{"type":"string","minLength":32,"maxLength":32},
            "kind":{"enum":std::iter::once("all").chain(KINDS).collect::<Vec<_>>()},
            "query":{"type":"string","maxLength":256},
            "cursor":{"type":"integer","minimum":0},
            "offset":{"type":"integer","minimum":0,"default":0},
            "limit":{"type":"integer","minimum":1,"maximum":100,"default":30}
        }, "required":["op"], "additionalProperties":false
    })
}

#[derive(Default)]
pub(crate) struct Jobs(Mutex<VecDeque<Arc<Job>>>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Owner {
    pub profile: ProfileId,
    pub work: Option<WorkId>,
}

struct Job {
    id: String,
    owner: Owner,
    target: BrowseTarget,
    scope: ZeusSelectedBrowseScope,
    started: Instant,
    started_epoch_ms: u64,
    duration_ms: u64,
    async_capture: ZeusAsyncCapture,
    revoked: Arc<AtomicBool>,
    wake: Notify,
    state: Mutex<State>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Running,
    Completed,
    Stopped,
    Failed,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }
}

struct State {
    status: Status,
    elapsed: Option<Duration>,
    store: Store,
    continuity: Continuity,
    async_totals: AsyncTotals,
    storage_error: Option<String>,
}

#[derive(Default)]
struct AsyncTotals {
    total: Option<u64>,
    acquired: usize,
    dropped: Option<u64>,
    dropped_range: Option<(u64, u64)>,
    unknown_range: bool,
    incomplete: bool,
    lossy: bool,
    cdp_retained: u64,
    cdp_deduplicated: u64,
    cdp_dropped: u64,
    cdp_truncated: bool,
    native_cap_dropped: bool,
}

impl AsyncTotals {
    fn record(&mut self, report: &Value, cdp: &Value, count: usize) {
        self.acquired += count;
        self.incomplete |= report["capture_completed"] != true;
        self.lossy |= report["lossless"] != true;
        self.cdp_retained += cdp["cdp_segments_retained"].as_u64().unwrap_or(0);
        self.cdp_deduplicated += cdp["cdp_segments_deduplicated"].as_u64().unwrap_or(0);
        self.cdp_dropped += cdp["cdp_segments_dropped"].as_u64().unwrap_or(0);
        self.cdp_truncated |= cdp["cdp_segments_truncated"] == true;
        self.native_cap_dropped |= report["native_cap_dropped"] == true;
        if let Some(count) = report["total_events"].as_u64() {
            *self.total.get_or_insert(0) += count;
        }
        if let Some(count) = report["dropped_count"].as_u64() {
            *self.dropped.get_or_insert(0) += count;
            if count > 0 {
                let range = &report["dropped_range"];
                if let Some((from, to)) = range["from_epoch_ms"]
                    .as_u64()
                    .zip(range["to_epoch_ms"].as_u64())
                {
                    let bounds = self.dropped_range.get_or_insert((from, to));
                    *bounds = (bounds.0.min(from), bounds.1.max(to));
                } else {
                    self.unknown_range = true;
                }
            }
        }
    }

    fn report(&self, id: &str, completed: bool) -> Value {
        json!({
            "total_events":self.total,"acquired_count":self.acquired,
            "persisted_count":null,"persisted_event_count":null,"unpersisted_event_count":null,
            "dropped_count":self.dropped,
            "dropped_range":self.dropped_range.filter(|_| !self.unknown_range)
                .map(|(from,to)| json!({"from_epoch_ms":from,"to_epoch_ms":to})),
            "capture_completed":completed && !self.incomplete && self.total.is_some(),
            "lossless":self.dropped == Some(0) && !self.lossy,
            "truncated":self.lossy,
            "cdp_segments_retained":self.cdp_retained,
            "cdp_segments_deduplicated":self.cdp_deduplicated,
            "cdp_segments_dropped":self.cdp_dropped,
            "cdp_segments_truncated":self.cdp_truncated,
            "native_cap_dropped":self.native_cap_dropped,
            "cursor_hint":{"op":"cursor_events","run_id":id,"layer":"async_causality"}
        })
    }
}

#[derive(Default)]
struct Store {
    rows: VecDeque<Row>,
    bytes: usize,
    counts: [usize; KINDS.len()],
    received: u64,
    deduplicated: u64,
    oversized: u64,
    dropped_range: Option<[u64; 2]>,
}

struct Row {
    kind: usize,
    data: Value,
    searchable: String,
    nav_id: Option<String>,
}

fn inherit_navigation(data: &mut Value, navigation: &Value) {
    if let Some(fields) = data.as_object_mut() {
        for key in ["page_session_id", "spa_nav_seq"] {
            if fields.get(key).is_none_or(Value::is_null) {
                if let Some(value) = navigation.get(key).filter(|value| !value.is_null()) {
                    fields.insert(key.into(), value.clone());
                }
            }
        }
    }
}

pub(super) struct Filter {
    kind: Option<usize>,
    query: String,
    offset: u64,
    limit: usize,
}

impl Store {
    fn append(&mut self, payload: &Value) -> Vec<Value> {
        let mut events = Vec::new();
        let nav_id = payload["nav_id"].as_str();

        for (index, kind) in KINDS.iter().enumerate() {
            let Some(values) = payload[*kind].as_array() else {
                continue;
            };
            for data in values {
                self.received += 1;
                let mut data = data.clone();
                inherit_navigation(&mut data, &payload["navigation"]);
                let searchable = data.to_string();
                if (*kind == "youtube_timeline" || *kind == "adblock_decisions")
                    && self.rows.iter().any(|row| {
                        row.kind == index
                            && row.nav_id.as_deref() == nav_id
                            && row.searchable == searchable
                    })
                {
                    self.deduplicated += 1;
                    continue;
                }
                if searchable.len() > MAX_EVENT_BYTES {
                    self.oversized += 1;
                    if let Some(epoch) = data["epoch_ms"].as_u64() {
                        let range = self.dropped_range.get_or_insert([epoch, epoch]);
                        range[0] = range[0].min(epoch);
                        range[1] = range[1].max(epoch);
                    }
                    continue;
                }
                while self.rows.len() >= MAX_ITEMS || self.bytes + searchable.len() > MAX_BYTES {
                    let Some(oldest) = self.rows.pop_front() else {
                        break;
                    };
                    self.bytes -= oldest.searchable.len();
                    self.counts[oldest.kind] -= 1;
                }
                self.bytes += searchable.len();
                self.counts[index] += 1;
                events.push(json!({"kind":kind,"data":data}));
                self.rows.push_back(Row {
                    kind: index,
                    data,
                    searchable,
                    nav_id: nav_id.map(str::to_owned),
                });
            }
        }
        events
    }

    fn counts(&self) -> Value {
        let mut counts = Value::Object(
            KINDS
                .into_iter()
                .zip(self.counts)
                .map(|(kind, count)| (kind.to_owned(), json!(count)))
                .collect(),
        );
        counts["received_events"] = json!(self.received);
        counts["stored_events"] = json!(self.rows.len());
        counts["synthetic_or_meta_rows"] = json!(0);
        counts
    }

    fn page(&self, filter: &Filter) -> (u64, Vec<Value>) {
        let mut total = 0;
        let mut bytes = 0;
        let mut items = Vec::new();
        let mut capped = false;
        for row in self.rows.iter().filter(|row| {
            filter.kind.is_none_or(|kind| kind == row.kind)
                && row.searchable.contains(&filter.query)
        }) {
            if !capped && total >= filter.offset && items.len() < filter.limit {
                let size = row.searchable.len() + 64;
                if bytes + size <= MAX_PAGE_BYTES || items.is_empty() {
                    bytes += size;
                    items.push(json!({"kind":KINDS[row.kind],"data":row.data}));
                } else {
                    capped = true;
                }
            }
            total += 1;
        }
        (total, items)
    }
}

#[derive(Default)]
struct Continuity {
    first: Option<u64>,
    last: Option<u64>,
    nav_id: Option<String>,
    reconnect_count: u64,
    gaps: Vec<Value>,
    omitted_gaps: u64,
    source_dropped: u64,
    dropped_range: Option<[u64; 2]>,
    source_truncated: bool,
    last_failed: bool,
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Continuity {
    fn gap(&mut self, from: u64, to: u64, reason: &str) {
        if to <= from {
            return;
        }
        if let Some(last) = self.gaps.last_mut() {
            if last["reason"] == reason
                && last["end_epoch_ms"].as_u64().is_some_and(|end| end >= from)
            {
                last["end_epoch_ms"] = json!(to.max(last["end_epoch_ms"].as_u64().unwrap_or(to)));
                return;
            }
        }
        if self.gaps.len() < MAX_GAPS {
            self.gaps
                .push(json!({"start_epoch_ms":from,"end_epoch_ms":to,"reason":reason}));
        } else {
            self.omitted_gaps += 1;
        }
    }

    fn segment(&mut self, sample: &Value, job_start: u64, attempted: u64, ended: u64) {
        let completeness = &sample["completeness"];
        let nav = sample["nav_id"].as_str();
        let reason = sample["failure_reason"]
            .as_str()
            .unwrap_or("observer_unavailable");
        if let Some(start) = completeness["started_epoch_ms"].as_u64() {
            let previous = self.last.unwrap_or(job_start);
            self.gap(previous, attempted, "between_segments");
            self.gap(previous.max(attempted), start, "observer_setup");
            if self.first.is_some()
                && (self.last_failed
                    || self
                        .nav_id
                        .as_deref()
                        .is_some_and(|previous| nav != Some(previous)))
            {
                self.reconnect_count += 1;
            }
            self.first.get_or_insert(start);
            self.last = Some(completeness["ended_epoch_ms"].as_u64().unwrap_or(ended));
            self.nav_id = nav.map(str::to_owned);
        } else {
            self.gap(attempted, ended, reason);
        }
        self.last_failed = sample["ok"] != true;
        if self.last_failed && completeness["started_epoch_ms"].is_number() {
            self.gap(self.last.unwrap_or(ended), ended, reason);
        }
        let network_dropped = ["dropped_responses", "dropped_failures"]
            .iter()
            .filter_map(|key| completeness["network"][key].as_u64())
            .sum::<u64>();
        let output_dropped = KINDS
            .iter()
            .filter_map(|key| completeness["output_dropped_counts"][key].as_u64())
            .sum::<u64>();
        self.source_dropped += network_dropped + output_dropped;
        let dropped = &completeness["network"]["dropped_responses_range"];
        if let (Some(from), Some(to)) = (
            dropped["from_epoch_ms"].as_u64(),
            dropped["to_epoch_ms"].as_u64(),
        ) {
            let range = self.dropped_range.get_or_insert([from, to]);
            range[0] = range[0].min(from);
            range[1] = range[1].max(to);
        }
        self.source_truncated |=
            completeness["truncated"] == true || completeness["network"]["truncated"] == true;
    }

    fn report(&self, store: &Store, started: u64, duration: u64, finished: bool) -> Value {
        let drops = self.source_dropped + store.oversized;
        let reasons: Vec<_> = [
            (
                (self.source_truncated || self.source_dropped > 0),
                "source_capture_limits",
            ),
            (store.oversized > 0, "event_byte_limit"),
        ]
        .into_iter()
        .filter_map(|(condition, reason)| condition.then_some(reason))
        .collect();
        let range = match (self.dropped_range, store.dropped_range) {
            (Some([a, b]), Some([c, d])) => Some([a.min(c), b.max(d)]),
            (left, right) => left.or(right),
        };
        json!({
            "generated_events":null,"received_events":store.received,"stored_events":null,
            "dropped_events":drops,"deduplicated_events":store.deduplicated,
            "dropped_reason":reasons,"dropped_range":range,
            "unobserved_before_ms":self.first.map(|first| first.saturating_sub(started)),
            "unobserved_after_ms":finished.then(|| started.saturating_add(duration).saturating_sub(self.last.unwrap_or(started))),
            "reconnect_count":self.reconnect_count,"gaps":self.gaps,"omitted_gaps":self.omitted_gaps
        })
    }
}

impl Job {
    fn key(&self) -> String {
        super::runs_store::research_scope_key((self.owner.profile, self.owner.work))
    }

    fn archive(&self, state: &mut State, events: Vec<Value>, async_events: Vec<Value>) {
        let job = zephium_store::zeus_research_db::ObserveJob {
            job_id: self.id.clone(),
            state: state.status.name().into(),
            started_epoch_ms: self.started_epoch_ms as i64,
            updated_epoch_ms: epoch_ms() as i64,
            tab_id: Some(self.scope.tab.to_string()),
            nav_id: state.continuity.nav_id.clone(),
            completeness: self.completeness(state),
            meta: json!({"duration_ms":self.duration_ms,"explicit_tab":self.target.explicit_tab(),
                "elapsed_ms":state.elapsed.unwrap_or_else(|| self.started.elapsed()).as_millis(),
                "counts":state.store.counts()}),
        };
        state.storage_error = super::research_db()
            .and_then(|db| db.upsert_job_with_async(&self.key(), job, events, async_events))
            .err();
    }

    fn completeness(&self, state: &State) -> Value {
        let finished = state.status != Status::Running;
        let mut completeness = state.continuity.report(
            &state.store,
            self.started_epoch_ms,
            self.duration_ms,
            finished,
        );
        if self.async_capture.enabled {
            completeness["async_lifecycle"] = state
                .async_totals
                .report(&self.id, state.status == Status::Completed);
        }
        completeness
    }

    fn finish(&self, status: Status) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.status == Status::Running {
            self.revoked.store(true, Ordering::Release);
            state.status = status;
            state.elapsed = Some(self.started.elapsed());
            self.wake.notify_one();
            self.archive(&mut state, Vec::new(), Vec::new());
        }
    }
}

impl Jobs {
    pub(super) fn timeline_events(&self, owner: Owner) -> Vec<Value> {
        let Ok(jobs) = self.0.lock() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for job in jobs.iter().filter(|job| job.owner == owner) {
            let Ok(state) = job.state.lock() else {
                continue;
            };
            events.extend(state.store.rows.iter().filter_map(|row| {
                let epoch_ms = row.data["epoch_ms"].as_u64()?;
                Some(json!({
                    "epoch_ms":epoch_ms,"job_id":job.id,"kind":KINDS[row.kind],"event":row.data
                }))
            }));
        }
        events
    }

    pub(crate) fn revoke(&self, explicit_only: bool) {
        if let Ok(mut jobs) = self.0.lock() {
            jobs.retain(|job| {
                if explicit_only && !job.target.explicit_tab() {
                    return true;
                }
                job.finish(Status::Stopped);
                // Clear the live handles. Scoped evidence remains subject to read admission.
                false
            });
        }
    }

    fn insert(&self, job: Arc<Job>, permitted: impl FnOnce() -> bool) -> Option<()> {
        let mut jobs = self.0.lock().ok()?;
        if !permitted() {
            return None;
        }
        if jobs.len() == MAX_JOBS {
            let index = jobs.iter().position(|job| {
                job.state
                    .lock()
                    .is_ok_and(|state| state.status != Status::Running)
            })?;
            jobs.remove(index);
        }
        jobs.push_back(job);
        Some(())
    }

    fn get(&self, id: &str, owner: Owner) -> Option<Arc<Job>> {
        self.0
            .lock()
            .ok()?
            .iter()
            .find(|job| job.id == id && job.owner == owner)
            .cloned()
    }
}

pub(super) async fn execute(
    app: &AppHandle,
    work: &WorkProductState,
    shell: &Handle,
    owner: Owner,
    target: BrowseTarget,
    request: Request,
    probe: Option<WorkAttemptProbe>,
) -> Option<Value> {
    match request {
        Request::Start {
            duration_ms,
            patterns,
            async_capture,
        } => {
            let scope = target
                .query(shell)
                .await
                .filter(|scope| scope.profile == owner.profile)?;
            witness(work.developer_engine(), scope).await?;
            if !live_tools_allowed(work, target.explicit_tab())
                || target.query(shell).await != Some(scope)
            {
                return None;
            }
            let mut random = [0u8; 16];
            getrandom::fill(&mut random).ok()?;
            use std::fmt::Write as _;
            let mut id = String::with_capacity(32);
            for b in random {
                write!(&mut id, "{b:02x}").ok()?;
            }
            let job = Arc::new(Job {
                id: id.clone(),
                owner,
                target,
                scope,
                started: Instant::now(),
                started_epoch_ms: epoch_ms(),
                duration_ms,
                async_capture,
                revoked: Arc::new(AtomicBool::new(false)),
                wake: Notify::new(),
                state: Mutex::new(State {
                    status: Status::Running,
                    elapsed: None,
                    store: Store::default(),
                    continuity: Continuity::default(),
                    async_totals: AsyncTotals::default(),
                    storage_error: None,
                }),
            });
            work.developer_jobs.insert(job.clone(), || {
                live_tools_allowed(work, target.explicit_tab())
            })?;
            let (storage_error, async_report) = {
                let mut state = job.state.lock().ok()?;
                job.archive(&mut state, Vec::new(), Vec::new());
                let report = job
                    .async_capture
                    .enabled
                    .then(|| state.async_totals.report(&id, false));
                (state.storage_error.clone(), report)
            };
            tauri::async_runtime::spawn(run(app.clone(), job, duration_ms, patterns, probe));
            let mut reply = json!({"ok":true,"job_id":id,"status":"running","duration_ms":duration_ms,"storage_error":storage_error});
            if let Some(report) = async_report {
                reply["async_lifecycle"] = report;
            }
            Some(reply)
        }
        Request::Status { id, filter } => {
            let active = work.developer_jobs.get(&id, owner);
            // Keep the archived metadata and page on the same job revision.
            let state = match &active {
                Some(job) => Some(job.state.lock().ok()?),
                None => None,
            };
            let db = super::research_db();
            let key = super::runs_store::research_scope_key((owner.profile, owner.work));
            if let Some(mut row) = db
                .as_ref()
                .ok()
                .and_then(|db| db.get_job(&key, &id).ok().flatten())
            {
                if !live_tools_allowed(work, row["meta"]["explicit_tab"] == true) {
                    return None;
                }
                let page = archived_status(db.ok()?, &key, &id, &filter, &row).ok()?;
                row.as_object_mut()?.extend(page.as_object()?.clone());
                row["elapsed_ms"] = row["meta"]["elapsed_ms"].clone();
                row["ok"] = json!(true);
                if let Some((job, state)) = active.as_ref().zip(state.as_deref()) {
                    row["storage_error"] = json!(state.storage_error);
                    row["status"] = json!(state.status.name());
                    if state.storage_error.is_some() && job.async_capture.enabled {
                        let mut report = job.completeness(state)["async_lifecycle"].take();
                        report["lossless"] = json!(false);
                        row["completeness"]["async_lifecycle"] = report;
                    }
                } else {
                    mark_interrupted(&mut row);
                }
                return Some(row);
            }
            let job = active.as_ref()?;
            let state = state.as_deref()?;
            if !live_tools_allowed(work, job.target.explicit_tab()) {
                return None;
            }
            let (total, items) = state.store.page(&filter);
            let mut completeness = job.completeness(state);
            if state.storage_error.is_some() && job.async_capture.enabled {
                completeness["async_lifecycle"]["lossless"] = json!(false);
            }
            Some(json!({
                "ok":true,"job_id":id,"status":state.status.name(),
                "elapsed_ms":state.elapsed.unwrap_or_else(|| job.started.elapsed()).as_millis(),
                "counts":state.store.counts(),"total_matched":total,"offset":filter.offset,"items":items,
                "storage_error":state.storage_error,
                "completeness":completeness
            }))
        }
        Request::Events { id, cursor, limit } => {
            let db = super::research_db().ok()?;
            let key = super::runs_store::research_scope_key((owner.profile, owner.work));
            let mut job = db.get_job(&key, &id).ok()??;
            if !live_tools_allowed(work, job["meta"]["explicit_tab"] == true) {
                return None;
            }
            if work.developer_jobs.get(&id, owner).is_none() {
                mark_interrupted(&mut job);
            }
            let mut page = db
                .query_events_cursor(&key, Some("jobs"), Some(&id), cursor, limit)
                .unwrap_or_else(|error| json!({"ok":false,"error":error}));
            page["job_id"] = json!(id);
            page["completeness"] = job["completeness"].clone();
            Some(page)
        }
        Request::List { offset, limit } => {
            if !live_tools_allowed(work, false) {
                return None;
            }
            let key = super::runs_store::research_scope_key((owner.profile, owner.work));
            let mut result = super::research_db()
                .and_then(|db| db.list_jobs(&key, limit, offset))
                .unwrap_or_else(|error| json!({"ok":false,"error":error}));
            if let Some(rows) = result["jobs"].as_array_mut() {
                rows.retain_mut(|row| {
                    if !live_tools_allowed(work, row["meta"]["explicit_tab"] == true) {
                        return false;
                    }
                    if row["job_id"]
                        .as_str()
                        .is_some_and(|id| work.developer_jobs.get(id, owner).is_none())
                    {
                        mark_interrupted(row);
                    }
                    true
                });
            }
            Some(result)
        }
        Request::Stop { id } => {
            let job = work.developer_jobs.get(&id, owner)?;
            job.finish(Status::Stopped);
            let state = job.state.lock().ok()?;
            Some(
                json!({"ok":true,"job_id":id,"status":state.status.name(),"counts":state.store.counts()}),
            )
        }
    }
}

fn archived_status(
    db: &zephium_store::zeus_research_db::ZeusResearchDb,
    key: &str,
    id: &str,
    filter: &Filter,
    job: &Value,
) -> Result<Value, String> {
    let mut page = db.job_events_page(
        key,
        id,
        filter.kind.map(|kind| KINDS[kind]),
        &filter.query,
        usize::try_from(filter.offset).unwrap_or(usize::MAX),
        filter.limit,
    )?;
    let unfiltered_total = if filter.kind.is_none() && filter.query.is_empty() {
        page["total_matched"].as_u64().unwrap_or(0)
    } else {
        db.job_events_page(key, id, None, "", 0, 1)?["total_matched"]
            .as_u64()
            .unwrap_or(0)
    };
    let mut counts = job["meta"]["counts"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let received = job["completeness"]["received_events"].as_u64().unwrap_or(0);
    // The archive keeps regular events after they roll out of the in-memory ring.
    let stored = job["completeness"]["stored_events"].as_u64().unwrap_or(0);
    counts.insert("received_events".into(), json!(received));
    counts.insert("stored_events".into(), json!(stored));
    counts.insert(
        "synthetic_or_meta_rows".into(),
        json!(unfiltered_total.saturating_sub(stored)),
    );
    page["counts"] = Value::Object(counts);
    Ok(page)
}

fn mark_interrupted(job: &mut Value) {
    if job["status"] == "running" {
        job["status"] = json!("interrupted");
        let from = job["updated_epoch_ms"].clone();
        if let Some(gaps) = job["completeness"]["gaps"].as_array_mut() {
            gaps.push(json!({"start_epoch_ms":from,"end_epoch_ms":null,"reason":"no_live_job"}));
        }
    }
}

async fn run(
    app: AppHandle,
    job: Arc<Job>,
    duration_ms: u64,
    patterns: Vec<String>,
    probe: Option<WorkAttemptProbe>,
) {
    let Some(work) = app.try_state::<WorkProductState>() else {
        job.finish(Status::Failed);
        return;
    };
    let Some(shell) = app.try_state::<Handle>() else {
        job.finish(Status::Failed);
        return;
    };
    let stopped = async {
        loop {
            if job.revoked.load(Ordering::Acquire)
                || !live_tools_allowed(&work, job.target.explicit_tab())
                || super::super::shutdown_started(&app)
            {
                return;
            }
            tokio::select! {
                _ = job.wake.notified() => return,
                _ = tokio::time::sleep(Duration::from_millis(50)) => {}
            }
        }
    };
    let work_stopped = async {
        if let Some(probe) = probe {
            probe.wait_cancelled().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    let capture = collect(
        &job,
        &work,
        &shell,
        Duration::from_millis(duration_ms),
        patterns,
    );
    tokio::pin!(capture);
    let status = tokio::select! {
        status = &mut capture => status,
        _ = stopped => {
            job.revoked.store(true, Ordering::Release);
            capture.await;
            Status::Stopped
        },
        _ = work_stopped => {
            job.revoked.store(true, Ordering::Release);
            capture.await;
            Status::Stopped
        },
    };
    job.finish(status);
}

async fn collect(
    job: &Job,
    work: &WorkProductState,
    shell: &Handle,
    duration: Duration,
    patterns: Vec<String>,
) -> Status {
    let mut consecutive_misses = 0u8;
    let mut missed_since = None;
    loop {
        let remaining = duration.saturating_sub(job.started.elapsed());
        if remaining < Duration::from_millis(500) {
            return Status::Completed;
        }
        if job.revoked.load(Ordering::Acquire)
            || !live_tools_allowed(work, job.target.explicit_tab())
        {
            return Status::Stopped;
        }

        let attempted = epoch_ms();
        let scope_ok = job.target.query(shell).await == Some(job.scope);
        let current_doc = if scope_ok {
            witness(work.developer_engine(), job.scope).await
        } else {
            None
        };
        let Some(doc) = current_doc else {
            // Tolerate brief reload / navigation transitions before giving up.
            let began = *missed_since.get_or_insert(attempted);
            if let Ok(mut state) = job.state.lock() {
                state
                    .continuity
                    .gap(began, epoch_ms().max(attempted + 1), "document_unavailable");
                state.continuity.last_failed = true;
                if consecutive_misses == 0 {
                    job.archive(&mut state, Vec::new(), Vec::new());
                }
            }
            consecutive_misses = consecutive_misses.saturating_add(1);
            if consecutive_misses > 15 {
                return Status::Stopped;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        if let Some(start) = missed_since.take() {
            if let Ok(mut state) = job.state.lock() {
                state
                    .continuity
                    .gap(start, attempted, "document_unavailable");
            }
        }
        consecutive_misses = 0;
        let slice = remaining.as_millis().min(10_000) as u64;
        let deadline = Instant::now() + Duration::from_millis(slice + 5000);
        let (send, receive) = tokio::sync::oneshot::channel();
        work.developer_engine().zeus_developer_cdp_observe(
            doc,
            slice,
            (
                patterns.clone(),
                job.owner.work,
                Default::default(),
                true,
                job.async_capture,
            ),
            job.revoked.clone(),
            deadline,
            move |sample| {
                let _ = send.send(sample);
            },
        );
        let sample =
            tokio::time::timeout_at((deadline + Duration::from_millis(250)).into(), receive)
                .await
                .ok()
                .and_then(Result::ok)
                .flatten();
        let mut sample = sample.unwrap_or_else(
            || json!({"ok":false,"failure_reason":"observer_callback_unavailable"}),
        );
        {
            let Ok(mut state) = job.state.lock() else {
                return Status::Failed;
            };
            state
                .continuity
                .segment(&sample, job.started_epoch_ms, attempted, epoch_ms());
            let mut events = state.store.append(&sample);
            let mut segment = json!({"epoch_ms":epoch_ms(),"nav_id":sample["nav_id"],
                "completeness":sample["completeness"],"failure_reason":sample["failure_reason"]});
            inherit_navigation(&mut segment, &sample["navigation"]);
            let mut async_events = Vec::new();
            if job.async_capture.enabled {
                if let Value::Array(rows) = sample["_async_lifecycle_events"].take() {
                    async_events = rows;
                }
                let lifecycle = sample["runtime_diagnostics"]["async_lifecycle"].take();
                state.async_totals.record(
                    &lifecycle,
                    &sample["async_causality"],
                    async_events.len(),
                );
                for row in &mut async_events {
                    row["layer"] = json!("async_causality");
                    row["sub_kind"] = json!(super::runs_store::async_sub_kind(row));
                }
                if let Value::Array(native) = sample["_async_cdp_segments"].take() {
                    for mut row in native {
                        row["layer"] = json!("async_causality");
                        async_events.push(row);
                    }
                }
                segment["async_lifecycle"] = lifecycle;
                segment["native_async_setup"] =
                    sample["async_causality"]["initialization_diagnostics"].take();
            }
            events.push(json!({"kind":"segment","data":segment}));
            job.archive(&mut state, events, async_events);
        }
        if sample["ok"] != true && !job.revoked.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_counts_and_navigation_match_live_and_archived_rows() {
        use zephium_store::zeus_research_db::{ObserveJob, ZeusResearchDb};

        let mut store = Store::default();
        let mut events = store.append(&json!({
            "navigation":{"page_session_id":"sample-session","spa_nav_seq":7},
            "console":[{"message":"inherited"}, {"message":"own","page_session_id":"own-session","spa_nav_seq":0}]
        }));
        let mut filter = Filter {
            kind: None,
            query: String::new(),
            offset: 0,
            limit: 10,
        };
        let (total, live) = store.page(&filter);
        assert_eq!(live, events);
        assert_eq!(live[0]["data"]["page_session_id"], "sample-session");
        assert_eq!(live[0]["data"]["spa_nav_seq"], 7);
        assert_eq!(live[1]["data"]["page_session_id"], "own-session");
        assert_eq!(live[1]["data"]["spa_nav_seq"], 0);
        let counts = store.counts();
        assert_eq!(counts["received_events"], 2);
        assert_eq!(counts["stored_events"], 2);
        assert_eq!(counts["synthetic_or_meta_rows"], 0);
        assert_eq!(total, 2);

        let db = ZeusResearchDb::open_in_memory().unwrap();
        events.push(json!({"kind":"segment","data":{"epoch_ms":3}}));
        db.upsert_job(
            "owner",
            ObserveJob {
                job_id: "job".into(),
                state: "completed".into(),
                started_epoch_ms: 1,
                updated_epoch_ms: 3,
                tab_id: None,
                nav_id: None,
                completeness: json!({"received_events":3}),
                // Older archives only stored per-kind ring counts here.
                meta: json!({"counts":{"console":1}}),
            },
            events,
        )
        .unwrap();
        let job = db.get_job("owner", "job").unwrap().unwrap();
        let page = archived_status(&db, "owner", "job", &filter, &job).unwrap();
        assert_eq!(page["items"][0], live[0]);
        assert_eq!(
            page["counts"],
            json!({
                "console":1,"received_events":3,"stored_events":2,"synthetic_or_meta_rows":1
            })
        );
        assert_eq!(
            page["total_matched"].as_u64().unwrap(),
            page["counts"]["stored_events"].as_u64().unwrap()
                + page["counts"]["synthetic_or_meta_rows"].as_u64().unwrap()
        );
        filter.query = "inherited".into();
        let filtered = archived_status(&db, "owner", "job", &filter, &job).unwrap();
        assert_eq!(filtered["total_matched"], 1);
        assert_eq!(filtered["counts"], page["counts"]);
    }

    #[test]
    fn zeus_model_observe_job_reports_partial_segments_and_known_counts() {
        let mut store = Store::default();
        let mut continuity = Continuity::default();
        let partial = json!({"ok":false,"nav_id":"nav1","failure_reason":"document_or_permission_changed",
            "console":[{"epoch_ms":110}],"completeness":{"started_epoch_ms":105,"ended_epoch_ms":115,
                "network":{"dropped_failures":2}}});
        let complete = json!({"ok":true,"nav_id":"nav2","resources":[{"epoch_ms":135}],
            "completeness":{"started_epoch_ms":130,"ended_epoch_ms":140}});
        for (sample, start, end) in [(&partial, 100, 120), (&complete, 125, 140)] {
            continuity.segment(sample, 100, start, end);
            assert_eq!(store.append(sample).len(), 1);
        }
        let report = continuity.report(&store, 100, 50, true);
        assert!(report["generated_events"].is_null());
        assert_eq!(report["received_events"], 2);
        assert_eq!(report["dropped_events"], 2);
        assert_eq!(report["deduplicated_events"], 0);
        assert_eq!(report["unobserved_before_ms"], 5);
        assert_eq!(report["unobserved_after_ms"], 10);
        assert_eq!(report["reconnect_count"], 1);
        assert!(!report["gaps"].as_array().unwrap().is_empty());
        let mut job = json!({"status":"running","updated_epoch_ms":140,"completeness":report});
        mark_interrupted(&mut job);
        assert_eq!(job["status"], "interrupted");
        assert_eq!(
            job["completeness"]["gaps"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["reason"],
            "no_live_job"
        );
    }

    #[test]
    fn zeus_model_observe_job_parses_bounds_and_operation_fields() {
        assert!(matches!(
            parse(&json!({"op":"start"})),
            Some(Request::Start {
                duration_ms: 30000,
                ..
            })
        ));
        assert!(parse(&json!({"op":"start","duration_ms":120001})).is_none());
        assert!(parse(&json!({"op":"start","capture_body_patterns":[""]})).is_none());
        assert!(matches!(
            parse(&json!({"op":"start","capture_async_causality":true,"min_timer_ms":0})),
            Some(Request::Start {
                async_capture: ZeusAsyncCapture {
                    enabled: true,
                    min_timer_ms: 0,
                    ..
                },
                ..
            })
        ));
        assert!(parse(&json!({"op":"start","capture_async_causality":"true"})).is_none());
        let id = "abcdef0123456789abcdef0123456789";
        assert!(parse(&json!({"op":"stop","job_id":id,"limit":5})).is_none());
        assert!(parse(&json!({"op":"status","job_id":id,"kind":"invalid"})).is_none());
        assert!(parse(&json!({"op":"status","job_id":id,"limit":0})).is_none());
        assert!(matches!(
            parse(&json!({"op":"status","job_id":id})),
            Some(Request::Status {
                filter: Filter {
                    limit: 30,
                    offset: 0,
                    ..
                },
                ..
            })
        ));
    }

    #[test]
    fn zeus_model_observe_job_filters_and_paginates_local_rows() {
        let mut store = Store::default();
        store.append(&json!({
            "network_failures":[{"url":"/api/one"},{"url":"/other"},{"url":"/api/two"}],
            "network_events":[{"url":"/api/three"}],
        }));
        let filter = Filter {
            kind: Some(2),
            query: "/api".into(),
            offset: 1,
            limit: 1,
        };
        let (matched, items) = store.page(&filter);
        assert_eq!(matched, 2);
        assert_eq!(
            items,
            vec![json!({"kind":"network_failures","data":{"url":"/api/two"}})]
        );
        assert_eq!(store.counts()["network_failures"], 3);
    }
}
