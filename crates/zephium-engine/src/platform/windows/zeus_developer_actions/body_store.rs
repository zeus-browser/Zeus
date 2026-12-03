//! Bounded, redacted response evidence. IDs are shared; reads are scope checked.
use super::{redact_sensitive_json, TrackedResponse};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};
use zephium_core::ids::{ProfileId, WorkId};

const MAX_STORED_BODIES: usize = 32;
pub(super) const MAX_SINGLE_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_TOTAL_STORE_BYTES: usize = 16 * 1024 * 1024;
const MAX_PAGE_BYTES: usize = 64 * 1024;
const MAX_DIFF_FIELDS: usize = 64;

pub(crate) type Scope = (ProfileId, Option<WorkId>);

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::default()));

#[derive(Default)]
struct Store {
    next_id: u64,
    bytes: usize,
    bodies: VecDeque<StoredBody>,
}

struct StoredBody {
    body_id: String,
    nav_id: Option<String>,
    scope: Scope,
    epoch_ms: u64,
    response: TrackedResponse,
    request_id: Option<String>,
    raw_text: String,
    parsed_json: Option<Value>,
    stored_full: bool,
    is_json: bool,
    charge: usize,
}

pub(super) fn text_has_credentials(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "bearer ",
        "bearer\t",
        "sapisid=",
        "sapisidhash ",
        "cookie:",
        "cookie=",
        "cookie\"",
        "cookie'",
        "authorization:",
        "authorization\"",
        "authorization'",
        "authorization=",
        "password=",
        "access_token=",
        "refresh_token=",
        "id_token=",
        "sessionid=",
        "ssid=",
        "hsid=",
    ]
    .iter()
    .any(|pattern| lower.contains(pattern))
}

pub(super) fn prefix(text: &str, bytes: usize) -> &str {
    &text[..text.floor_char_boundary(bytes.min(text.len()))]
}

// Count heap storage for parsed values too. Large, densely structured values
// may consume more as a tree than the entire ring permits.
fn json_heap_bytes(value: &Value) -> usize {
    match value {
        Value::String(text) => text.capacity(),
        Value::Array(items) => {
            items.capacity() * size_of::<Value>() + items.iter().map(json_heap_bytes).sum::<usize>()
        }
        Value::Object(items) => items
            .iter()
            .map(|(key, value)| {
                2 * size_of::<(String, Value)>() + key.capacity() + json_heap_bytes(value)
            })
            .sum(),
        _ => 0,
    }
}

impl StoredBody {
    fn json(&self) -> Option<Cow<'_, Value>> {
        if let Some(parsed) = &self.parsed_json {
            Some(Cow::Borrowed(parsed))
        } else if self.is_json {
            serde_json::from_str(&self.raw_text).ok().map(Cow::Owned)
        } else {
            None
        }
    }

    fn metadata(&self) -> Value {
        json!({
            "body_id":self.body_id, "nav_id":self.nav_id, "epoch_ms":self.epoch_ms, "url":self.response.url,
            "status":self.response.status, "mime_type":self.response.mime_type,
            "request_id":self.request_id, "total_bytes":self.raw_text.len(),
            "is_json":self.is_json, "stored_full":self.stored_full
        })
    }

    fn inline(&self, limit: usize) -> Value {
        let mut item = self.metadata();
        let truncated = self.raw_text.len() > limit || !self.stored_full;
        item["truncated"] = json!(truncated);
        item["body"] = if !truncated {
            self.json()
                .map(Cow::into_owned)
                .unwrap_or_else(|| json!(self.raw_text))
        } else {
            json!(prefix(&self.raw_text, limit))
        };
        item
    }
}

impl Store {
    fn insert(&mut self, mut body: StoredBody, preview_limit: usize) -> Option<Value> {
        self.next_id = self.next_id.checked_add(1)?;
        body.body_id = format!("b{}", self.next_id);
        while self.bodies.len() >= MAX_STORED_BODIES
            || self.bytes + body.charge > MAX_TOTAL_STORE_BYTES
        {
            self.bytes -= self.bodies.pop_front()?.charge;
        }
        let preview = body.inline(preview_limit);
        self.bytes += body.charge;
        self.bodies.push_back(body);
        Some(preview)
    }

    fn find(&self, scope: Scope, id: &str) -> Option<&StoredBody> {
        self.bodies
            .iter()
            .find(|body| body.scope == scope && body.body_id == id)
    }
}

pub(super) fn capture(
    scope: Scope,
    epoch_ms: u64,
    nav_id: Option<&str>,
    response: TrackedResponse,
    request_id: String,
    text: &str,
    preview_limit: usize,
) -> Option<Value> {
    let body = prepare(scope, epoch_ms, nav_id, response, request_id, text)?;
    STORE.lock().ok()?.insert(body, preview_limit)
}

#[cfg(debug_assertions)]
pub(crate) fn capture_timeline_fixture(scope: Scope) -> Vec<Value> {
    let response = TrackedResponse {
        url: "https://example.test/data.json".into(),
        status: 200,
        mime_type: "application/json".into(),
    };
    capture(
        scope,
        30,
        Some("nav12"),
        response,
        "99.1".into(),
        r#"{"fixture":true}"#,
        0,
    )
    .expect("capture timeline fixture body");
    list(scope)
}

fn prepare(
    scope: Scope,
    epoch_ms: u64,
    nav_id: Option<&str>,
    response: TrackedResponse,
    request_id: String,
    text: &str,
) -> Option<StoredBody> {
    let mut parsed_json = serde_json::from_str::<Value>(text).ok();
    let mut raw_text = if let Some(value) = &mut parsed_json {
        redact_sensitive_json(value);
        serde_json::to_string(value).ok()?
    } else if text_has_credentials(text) {
        "[redacted]".into()
    } else {
        prefix(text, MAX_SINGLE_BODY_BYTES).into()
    };
    let stored_full = if parsed_json.is_some() {
        raw_text.len() <= MAX_SINGLE_BODY_BYTES
    } else {
        raw_text.len() == text.len() || raw_text == "[redacted]"
    };
    if !stored_full {
        raw_text = prefix(&raw_text, MAX_SINGLE_BODY_BYTES).into();
        parsed_json = None;
    }
    let is_json = parsed_json.is_some();
    raw_text.shrink_to_fit();
    let nav_id = nav_id.map(str::to_owned);
    let mut charge = size_of::<StoredBody>()
        + raw_text.capacity()
        + response.url.capacity()
        + response.mime_type.capacity()
        + request_id.capacity()
        + nav_id.as_ref().map_or(0, String::capacity)
        + 24;
    let cache_charge = parsed_json.as_ref().map_or(0, json_heap_bytes);
    if charge + cache_charge <= MAX_TOTAL_STORE_BYTES {
        charge += cache_charge;
    } else {
        // Retain the full redacted text even when a densely packed JSON
        // document would cost more than the whole ring as a parsed tree.
        parsed_json = None;
    }
    if charge > MAX_TOTAL_STORE_BYTES {
        return None;
    }
    Some(StoredBody {
        body_id: String::new(),
        nav_id,
        scope,
        epoch_ms,
        response,
        request_id: Some(request_id),
        raw_text,
        parsed_json,
        stored_full,
        is_json,
        charge,
    })
}

fn project<'a>(mut value: &'a Value, path: Option<&str>) -> Option<&'a Value> {
    if let Some(path) = path.filter(|p| !p.is_empty()) {
        for component in path.split('.') {
            value = match value {
                Value::Object(map) => map.get(component)?,
                Value::Array(values) => values.get(component.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
    }
    Some(value)
}

fn page(
    body: &StoredBody,
    path: Option<&str>,
    query: Option<&str>,
    offset: usize,
    limit: usize,
) -> Option<Value> {
    let projected;
    let text = if let Some(path) = path {
        projected = project(body.json()?.as_ref(), Some(path))?.to_string();
        projected.as_str()
    } else {
        &body.raw_text
    };
    let start = text.ceil_char_boundary(offset.min(text.len()));
    let start = match query.filter(|q| !q.is_empty()) {
        Some(query) => start + text[start..].find(query)?,
        None => start,
    };
    let page = prefix(&text[start..], limit.clamp(4, MAX_PAGE_BYTES));
    let end = start + page.len();
    Some(json!({
        "body_id":body.body_id, "nav_id":body.nav_id, "offset":start, "total_bytes":text.len(),
        "next_offset":(end < text.len()).then_some(end), "text":page
    }))
}

fn value_preview(value: &Value) -> Value {
    let text = value.to_string();
    if text.len() <= 256 {
        value.clone()
    } else {
        json!(prefix(&text, 256))
    }
}

fn diff_values(left: &Value, right: &Value) -> Value {
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    let mut total = 0;
    if let (Some(left), Some(right)) = (left.as_object(), right.as_object()) {
        for (key, before) in left {
            let after = right.get(key);
            if after == Some(before) {
                continue;
            }
            if total < MAX_DIFF_FIELDS {
                let key = prefix(key, 256);
                match after {
                    Some(after) => changed.push(json!({"key":key,"before":value_preview(before),"after":value_preview(after)})),
                    None => removed.push(json!({"key":key,"before":value_preview(before)})),
                }
            }
            total += 1;
        }
        for (key, after) in right.iter().filter(|(key, _)| !left.contains_key(*key)) {
            if total < MAX_DIFF_FIELDS {
                added.push(json!({"key":prefix(key, 256),"after":value_preview(after)}));
            }
            total += 1;
        }
    } else if left != right {
        changed.push(json!({"before":value_preview(left),"after":value_preview(right)}));
        total = 1;
    }
    json!({"added":added,"removed":removed,"changed":changed,"total_fields":total,"truncated":total > MAX_DIFF_FIELDS})
}

pub(crate) fn list(scope: Scope) -> Vec<Value> {
    STORE
        .lock()
        .map(|store| {
            store
                .bodies
                .iter()
                .rev()
                .filter(|body| body.scope == scope)
                .map(StoredBody::metadata)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn get(
    scope: Scope,
    id: &str,
    path: Option<&str>,
    query: Option<&str>,
    offset: usize,
    limit: usize,
) -> Option<Value> {
    page(
        STORE.lock().ok()?.find(scope, id)?,
        path,
        query,
        offset,
        limit,
    )
}

pub(crate) fn diff(scope: Scope, left: &str, right: &str, path: Option<&str>) -> Option<Value> {
    let store = STORE.lock().ok()?;
    let left_value = store.find(scope, left)?.json()?;
    let right_value = store.find(scope, right)?.json()?;
    let mut result = diff_values(project(&left_value, path)?, project(&right_value, path)?);
    result["left_id"] = json!(left);
    result["right_id"] = json!(right);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_body(store: &mut Store, text: &str) -> Value {
        let body = prepare(
            (ProfileId::from(1), None),
            1,
            Some("nav1"),
            TrackedResponse {
                url: "https://example.test/player".into(),
                status: 200,
                mime_type: "application/json".into(),
            },
            "1".into(),
            text,
        )
        .unwrap();
        store.insert(body, 20 * 1024).unwrap()
    }

    #[test]
    fn preserves_large_json_and_projects_and_pages_redacted_data() {
        let mut store = Store::default();
        let large = "x".repeat(30_000);
        let text = json!({"streamingData":{"formats":[{"id":1}]},"bulk":large,"zz_end":"tail","cookie":"private"}).to_string();
        let preview = store_body(&mut store, &text);
        assert_eq!(preview["stored_full"], true);
        assert_eq!(preview["nav_id"], "nav1");
        assert_eq!(preview["truncated"], true);
        assert_eq!(preview["body"].as_str().unwrap().len(), 20 * 1024);
        let body = store.find((ProfileId::from(1), None), "b1").unwrap();
        assert_eq!(body.parsed_json.as_ref().unwrap()["bulk"], large);
        assert!(!body.raw_text.contains("private"));
        assert!(store.find((ProfileId::from(2), None), "b1").is_none());
        let projected = page(body, Some("streamingData.formats.0"), None, 0, 1024).unwrap();
        assert_eq!(projected["nav_id"], "nav1");
        assert_eq!(projected["text"], "{\"id\":1}");
        let first = page(body, None, None, 0, 20_000).unwrap();
        let next = page(
            body,
            None,
            None,
            first["next_offset"].as_u64().unwrap() as usize,
            20_000,
        )
        .unwrap();
        assert_eq!(
            format!(
                "{}{}",
                first["text"].as_str().unwrap(),
                next["text"].as_str().unwrap()
            ),
            body.raw_text
        );
        assert_eq!(
            page(body, None, Some("tail"), 0, 64).unwrap()["text"],
            "tail\"}"
        );
    }

    #[test]
    fn full_size_bodies_keep_their_tail_and_redact_text_credentials() {
        let mut store = Store::default();
        let text = json!({"blob":"x".repeat(MAX_SINGLE_BODY_BYTES - 32), "tail":42}).to_string();
        let preview = store_body(&mut store, &text);
        assert_eq!(preview["total_bytes"], text.len());
        let body = store.find((ProfileId::from(1), None), "b1").unwrap();
        assert_eq!(
            project(&body.json().unwrap(), Some("tail")),
            Some(&json!(42))
        );
        let preview = store_body(
            &mut store,
            &format!("{}\nCookie: SID=private", "x".repeat(25_000)),
        );
        assert_eq!(preview["body"], "[redacted]");
    }

    #[test]
    fn diff_reports_changes_and_ring_evicts_old_ids() {
        let result = diff_values(
            &json!({"old":1,"state":"OK"}),
            &json!({"new":2,"state":"UNPLAYABLE"}),
        );
        assert_eq!(result["removed"][0]["key"], "old");
        assert_eq!(result["added"][0]["key"], "new");
        assert_eq!(result["changed"][0]["after"], "UNPLAYABLE");
        let mut store = Store::default();
        for _ in 0..=MAX_STORED_BODIES {
            store_body(&mut store, "{}");
        }
        assert_eq!(store.bodies.len(), MAX_STORED_BODIES);
        assert_eq!(store.bodies.front().unwrap().body_id, "b2");
    }
}
