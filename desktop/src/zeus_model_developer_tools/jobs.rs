//! Owned, bounded observation jobs. Only sanitized engine output is retained.
use super::{live_tools_allowed, parse_capture_patterns, witness, BrowseTarget, WorkProductState};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;
use zephium_app::{work_runtime::WorkAttemptProbe, Handle, ZeusSelectedBrowseScope};
use zephium_core::{ids::ProfileId, work::WorkId};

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

pub(super) enum Request {
    Start {
        duration_ms: u64,
        patterns: Vec<String>,
    },
    Status {
        id: String,
        filter: Filter,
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
        "start" if keys(&["duration_ms", "capture_body_patterns"]) => Some(Request::Start {
            duration_ms: number("duration_ms", 30_000, 5_000, 120_000)?,
            patterns: parse_capture_patterns(args.get("capture_body_patterns"))?,
        }),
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
        "stop" if keys(&["job_id"]) => Some(Request::Stop { id: id()? }),
        _ => None,
    }
}

pub(super) fn schema() -> Value {
    json!({
        "type":"object", "properties":{
            "op":{"enum":["start","status","stop"]},
            "duration_ms":{"type":"integer","minimum":5000,"maximum":120000,"default":30000},
            "tab_id":{"type":"string","maxLength":26,"description":super::TAB_ID_DESCRIPTION},
            "capture_body_patterns":{"type":"array","maxItems":12,"items":{"type":"string","minLength":1,"maxLength":256}},
            "job_id":{"type":"string","minLength":32,"maxLength":32},
            "kind":{"enum":std::iter::once("all").chain(KINDS).collect::<Vec<_>>()},
            "query":{"type":"string","maxLength":256},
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
}

#[derive(Default)]
struct Store {
    rows: VecDeque<Row>,
    bytes: usize,
    counts: [usize; KINDS.len()],
}

struct Row {
    kind: usize,
    data: Value,
    searchable: String,
}

pub(super) struct Filter {
    kind: Option<usize>,
    query: String,
    offset: u64,
    limit: usize,
}

impl Store {
    fn append(&mut self, payload: &Value) {
        for (index, kind) in KINDS.iter().enumerate() {
            let Some(values) = payload[*kind].as_array() else {
                continue;
            };
            for data in values {
                let searchable = data.to_string();
                if (*kind == "youtube_timeline" || *kind == "adblock_decisions")
                    && self
                        .rows
                        .iter()
                        .any(|row| row.kind == index && row.searchable == searchable)
                {
                    continue;
                }
                if searchable.len() > MAX_PAGE_BYTES {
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
                self.rows.push_back(Row {
                    kind: index,
                    data: data.clone(),
                    searchable,
                });
            }
        }
    }

    fn counts(&self) -> Value {
        Value::Object(
            KINDS
                .into_iter()
                .zip(self.counts)
                .map(|(kind, count)| (kind.to_owned(), json!(count)))
                .collect(),
        )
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

impl Job {
    fn finish(&self, status: Status) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.status == Status::Running {
            self.revoked.store(true, Ordering::Release);
            state.status = status;
            state.elapsed = Some(self.started.elapsed());
            self.wake.notify_one();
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
                // A permission or native Stop revocation also clears saved data.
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
                revoked: Arc::new(AtomicBool::new(false)),
                wake: Notify::new(),
                state: Mutex::new(State {
                    status: Status::Running,
                    elapsed: None,
                    store: Store::default(),
                }),
            });
            work.developer_jobs.insert(job.clone(), || {
                live_tools_allowed(work, target.explicit_tab())
            })?;
            tauri::async_runtime::spawn(run(app.clone(), job, duration_ms, patterns, probe));
            Some(json!({"ok":true,"job_id":id,"status":"running","duration_ms":duration_ms}))
        }
        Request::Status { id, filter } => {
            let job = work.developer_jobs.get(&id, owner)?;
            let state = job.state.lock().ok()?;
            if !live_tools_allowed(work, job.target.explicit_tab()) {
                return None;
            }
            let (total, items) = state.store.page(&filter);
            Some(json!({
                "ok":true,"job_id":id,"status":state.status.name(),
                "elapsed_ms":state.elapsed.unwrap_or_else(|| job.started.elapsed()).as_millis(),
                "counts":state.store.counts(),"total_matched":total,"offset":filter.offset,"items":items
            }))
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
    let status = tokio::select! {
        biased;
        _ = stopped => Status::Stopped,
        _ = work_stopped => Status::Stopped,
        status = collect(&job, &work, &shell, Duration::from_millis(duration_ms), patterns) => status,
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
        let scope_ok = job.target.query(shell).await == Some(job.scope);
        let current_doc = if scope_ok {
            witness(work.developer_engine(), job.scope).await
        } else {
            None
        };
        let Some(doc) = current_doc else {
            // Tolerate brief reload / navigation transitions before giving up.
            consecutive_misses = consecutive_misses.saturating_add(1);
            if consecutive_misses > 15 {
                return Status::Stopped;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        consecutive_misses = 0;
        let slice = remaining.as_millis().min(10_000) as u64;
        let deadline = Instant::now() + Duration::from_millis(slice + 5000);
        let (send, receive) = tokio::sync::oneshot::channel();
        work.developer_engine().zeus_developer_cdp_observe(
            doc,
            slice,
            (patterns.clone(), job.owner.work, Default::default()),
            job.revoked.clone(),
            deadline,
            move |sample| {
                let _ = send.send(sample);
            },
        );
        let sample = tokio::time::timeout_at(deadline.into(), receive)
            .await
            .ok()
            .and_then(Result::ok)
            .flatten();
        let Some(sample) = sample else {
            // A reload or navigation can interrupt an in-flight slice; retry on the new document.
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        if job.revoked.load(Ordering::Acquire)
            || !live_tools_allowed(work, job.target.explicit_tab())
        {
            return Status::Stopped;
        }
        let Ok(mut state) = job.state.lock() else {
            return Status::Failed;
        };
        if state.status != Status::Running {
            return state.status;
        }
        state.store.append(&sample);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
