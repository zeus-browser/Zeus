use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub type Command = (&'static str, Value);

pub fn ooipf_auto_attach_command() -> Command {
    ("Target.setAutoAttach", json!({
        "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true
    }))
}

pub fn tracing_start_command(categories: Option<&str>) -> Command {
    ("Tracing.start", json!({
        "categories": categories.unwrap_or("devtools.timeline,blink,v8,cc")
    }))
}

pub fn tracing_end_command() -> Command {
    ("Tracing.end", json!({}))
}

pub fn summarize_trace_events(events: &[Value]) -> Value {
    let mut groups = BTreeMap::<&str, (usize, usize, f64)>::new();
    for event in events {
        let cat = event["cat"].as_str().unwrap_or("unobserved");
        let group = groups.entry(cat).or_default();
        group.0 += 1;
        if let Some(us) = event["dur"].as_f64().filter(|d| *d >= 0.0) {
            group.1 += 1;
            group.2 += us;
        }
    }
    let categories: BTreeMap<_, _> = groups.into_iter().map(|(name, (count, observed, us))| {
        (name, json!({
            "count": count, "duration_count": observed,
            "total_duration_us": (observed > 0).then_some(us),
        }))
    }).collect();
    json!({"event_count": events.len(), "categories": categories})
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FetchIntervention {
    pub url_pattern: String,
    pub block: bool,
    pub delay_ms: u64,
    pub override_status: Option<u16>,
    pub override_body: Option<String>,
}

impl FetchIntervention {
    pub fn fetch_enable_command(&self) -> Command {
        ("Fetch.enable", json!({"patterns": [{"urlPattern": self.url_pattern}]}))
    }

    pub fn fetch_disable_command() -> Command {
        ("Fetch.disable", json!({}))
    }

    /// The transport waits delay_ms before dispatching this command for a paused request.
    pub fn fetch_fulfill_command(&self, request_id: &str) -> Command {
        if self.block {
            return ("Fetch.failRequest", json!({"requestId": request_id, "errorReason": "BlockedByClient"}));
        }
        if self.override_status.is_none() && self.override_body.is_none() {
            return ("Fetch.continueRequest", json!({"requestId": request_id}));
        }
        let mut params = json!({"requestId": request_id, "responseCode": self.override_status.unwrap_or(200)});
        if let Some(body) = &self.override_body {
            params["body"] = base64(body.as_bytes()).into();
        }
        ("Fetch.fulfillRequest", params)
    }
}

// CDP binary fields use padded standard Base64.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut buf = [0; 4];
        buf[1..=chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes(buf);
        for i in 0..4 {
            result.push(if i <= chunk.len() {
                ALPHABET[((bits >> (18 - 6 * i)) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    result
}

pub fn performance_get_metrics_command() -> Command {
    ("Performance.getMetrics", json!({}))
}

pub fn collect_garbage_command() -> Command {
    ("HeapProfiler.collectGarbage", json!({}))
}

pub fn get_heap_usage_command() -> Command {
    ("Runtime.getHeapUsage", json!({}))
}

pub fn get_dom_counters_command() -> Command {
    ("Memory.getDOMCounters", json!({}))
}

/// Post minus pre for merged heap and DOM command results. Missing observations stay null.
pub fn gc_delta(pre: &Value, post: &Value) -> Value {
    let mut delta = json!({});
    for key in ["usedSize", "totalSize", "embedderHeapUsedSize", "backingStorageSize",
                "documents", "nodes", "jsEventListeners"] {
        delta[key] = json!(post[key].as_f64().zip(pre[key].as_f64()).map(|(a, b)| a - b));
    }
    delta
}
