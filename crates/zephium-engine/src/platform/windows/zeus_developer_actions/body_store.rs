//! Bounded, redacted response evidence. IDs are shared; reads are scope checked.
use super::{redact_sensitive_json, TrackedResponse};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex, OnceLock};
use zephium_core::ids::{ProfileId, WorkId};

mod binary_parsers;
pub(super) use binary_parsers::summary_only_text;

const MAX_STORED_BODIES: usize = 32;
#[cfg(debug_assertions)]
pub(super) const MAX_SINGLE_BODY_BYTES: usize = crate::ZeusBodyCaptureLimits::PROPERTIES[2].2;
const MAX_TOTAL_STORE_BYTES: usize = crate::ZeusBodyCaptureLimits::TOTAL_STORE_BYTES;
const MAX_PAGE_BYTES: usize = 64 * 1024;
const MAX_DIFF_FIELDS: usize = 64;

pub(crate) type Scope = (ProfileId, Option<WorkId>);

type Archive = fn(Scope, &str, &Value, &[u8]) -> Result<(), String>;
static ARCHIVE: OnceLock<Archive> = OnceLock::new();

pub(crate) fn install_archive(archive: Archive) {
    let _ = ARCHIVE.set(archive);
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::default()));

struct CaptureNavigation {
    scope: Scope,
    nav_id: String,
    page_session_id: Option<String>,
    spa_nav_seq: Option<u64>,
}

thread_local! {
    static CAPTURE_NAVIGATION: RefCell<Option<CaptureNavigation>> = const { RefCell::new(None) };
}

// Experiment captures are stored synchronously. Supply their navigation before the
// first archive write because the durable archive ignores duplicate body IDs.
pub(super) fn with_capture_navigation<T>(
    scope: Scope,
    nav_id: &str,
    page_session_id: Option<&str>,
    spa_nav_seq: Option<u64>,
    capture: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<CaptureNavigation>);

    impl Drop for Restore {
        fn drop(&mut self) {
            CAPTURE_NAVIGATION.replace(self.0.take());
        }
    }

    let _restore = Restore(CAPTURE_NAVIGATION.replace(Some(CaptureNavigation {
        scope,
        nav_id: nav_id.to_owned(),
        page_session_id: page_session_id.map(str::to_owned),
        spa_nav_seq,
    })));
    capture()
}

#[derive(Default)]
struct Store {
    bytes: usize,
    bodies: VecDeque<StoredBody>,
    evicted: VecDeque<(Scope, String)>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct BodyEvidence {
    pub encoded_data_length: Option<u64>,
    pub decoded_body_bytes: Option<usize>,
    pub request_sent_epoch_ms: Option<u64>,
    pub response_received_epoch_ms: Option<u64>,
    pub loading_finished_epoch_ms: Option<u64>,
    pub body_fetch_started_epoch_ms: Option<u64>,
    pub body_fetch_finished_epoch_ms: Option<u64>,
}

impl BodyEvidence {
    pub fn write(self, metadata: &mut Value) {
        metadata["encoded_data_length"] = json!(self.encoded_data_length);
        metadata["decoded_body_bytes"] = json!(self.decoded_body_bytes);
        metadata["resource_lifecycle"] = json!({
            "request_sent_epoch_ms":self.request_sent_epoch_ms,
            "response_received_epoch_ms":self.response_received_epoch_ms,
            "loading_finished_epoch_ms":self.loading_finished_epoch_ms,
            "body_fetch_started_epoch_ms":self.body_fetch_started_epoch_ms,
            "body_fetch_finished_epoch_ms":self.body_fetch_finished_epoch_ms,
        });
    }
}

fn fill_navigation(
    body: &mut StoredBody,
    page_session_id: Option<&str>,
    spa_nav_seq: Option<u64>,
) -> bool {
    let updated = (body.page_session_id.is_none() && page_session_id.is_some())
        || (body.spa_nav_seq.is_none() && spa_nav_seq.is_some());
    if body.page_session_id.is_none() {
        body.page_session_id = page_session_id.map(str::to_owned);
    }
    body.spa_nav_seq = body.spa_nav_seq.or(spa_nav_seq);
    updated
}

pub(super) fn backfill_navigation(
    scope: Scope,
    nav_id: &str,
    page_session_id: Option<&str>,
    spa_nav_seq: Option<u64>,
) -> usize {
    let Ok(mut store) = STORE.lock() else {
        return 0;
    };
    let mut updated = 0;
    for body in &mut store.bodies {
        if body.scope == scope
            && body.nav_id.as_deref() == Some(nav_id)
            && fill_navigation(body, page_session_id, spa_nav_seq)
        {
            updated += 1;
        }
    }
    updated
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
    raw_binary: Option<Box<[u8]>>,
    detected_format: &'static str,
    binary_summary: Option<Value>,
    response_summary: Option<Value>,
    transition_phase: Option<&'static str>,
    page_session_id: Option<String>,
    spa_nav_seq: Option<u64>,
    charge: usize,
    evidence: BodyEvidence,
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
        let mut metadata = json!({
            "body_id":self.body_id, "nav_id":self.nav_id, "epoch_ms":self.epoch_ms, "url":self.response.url,
            "status":self.response.status, "mime_type":self.response.mime_type,
            "request_id":self.request_id,
            "total_bytes":self.raw_binary.as_deref().map_or(self.raw_text.len(), <[u8]>::len),
            "is_json":self.is_json, "stored_full":self.stored_full,
            "is_binary":self.raw_binary.is_some(), "detected_format":self.detected_format,
            "source":"server_raw", "transition_phase":self.transition_phase,
            "page_session_id":self.page_session_id, "spa_nav_seq":self.spa_nav_seq
        });
        self.evidence.write(&mut metadata);
        if let Some(summary) = &self.response_summary {
            metadata["response_summary"] = summary.clone();
        }
        if let Some(summary) = &self.binary_summary {
            metadata["binary_summary"] = summary.clone();
        }
        metadata
    }

    fn inline(&self, limit: usize) -> Value {
        let mut item = self.metadata();
        if self.raw_binary.is_some() {
            return item;
        }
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
        body.body_id = format!(
            "b{}",
            u128::from_be_bytes(zephium_core::ids::ItemId::generate().bytes())
        );
        while self.bodies.len() >= MAX_STORED_BODIES
            || self.bytes + body.charge > MAX_TOTAL_STORE_BYTES
        {
            let evicted = self.bodies.pop_front()?;
            self.bytes -= evicted.charge;
            if self.evicted.len() == 1024 {
                self.evicted.pop_front();
            }
            self.evicted.push_back((evicted.scope, evicted.body_id));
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

#[cfg(debug_assertions)]
fn capture(
    scope: Scope,
    epoch_ms: u64,
    nav_id: Option<&str>,
    response: TrackedResponse,
    request_id: String,
    text: &str,
    preview_limit: usize,
) -> Option<Value> {
    let mut body = prepare(
        scope,
        epoch_ms,
        nav_id,
        response,
        request_id,
        text,
        MAX_SINGLE_BODY_BYTES,
    )?;
    body.evidence.decoded_body_bytes = Some(text.len());
    save(body, (None, None), preview_limit)
}

fn save(
    mut body: StoredBody,
    (phase, seq): (Option<&'static str>, Option<u64>),
    limit: usize,
) -> Option<Value> {
    body.transition_phase = phase;
    body.spa_nav_seq = seq;
    CAPTURE_NAVIGATION.with_borrow(|navigation| {
        if let Some(navigation) = navigation.as_ref().filter(|navigation| {
            body.scope == navigation.scope
                && body.nav_id.as_deref() == Some(navigation.nav_id.as_str())
        }) {
            fill_navigation(
                &mut body,
                navigation.page_session_id.as_deref(),
                navigation.spa_nav_seq,
            );
        }
    });
    // Only the existing redacted text or binary metadata may cross the archive boundary.
    let scope = body.scope;
    let content = ARCHIVE.get().map(|_| body.raw_text.as_bytes().to_vec());
    let mut store = STORE.lock().ok()?;
    let mut preview = store.insert(body, limit)?;
    let archived = store.bodies.back().map(StoredBody::metadata)?;
    drop(store);
    if let Some((archive, content)) = ARCHIVE.get().zip(content) {
        let id = archived["body_id"].as_str()?;
        match archive(scope, id, &archived, &content) {
            Ok(()) => preview["storage_status"] = json!("persisted_in_db"),
            Err(error) => {
                preview["storage_status"] = json!("in_memory");
                preview["storage_error"] = json!(error);
            }
        }
    }
    Some(preview)
}

#[cfg(debug_assertions)]
pub(crate) fn capture_timeline_fixture(scope: Scope) -> Vec<Value> {
    let response = TrackedResponse {
        url: "https://example.test/data.json".into(),
        status: 200,
        mime_type: "application/json".into(),
        ump_query: false,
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
    max_body_bytes: usize,
) -> Option<StoredBody> {
    let mut parsed_json = serde_json::from_str::<Value>(text).ok();
    let binary_summary = parsed_json
        .as_ref()
        .map(|value| binary_parsers::json_summary(value, text.len()));
    let mut raw_text = if let Some(value) = &mut parsed_json {
        redact_sensitive_json(value);
        serde_json::to_string(value).ok()?
    } else if text_has_credentials(text) {
        "[redacted]".into()
    } else {
        prefix(text, max_body_bytes).into()
    };
    let stored_full = if parsed_json.is_some() {
        raw_text.len() <= max_body_bytes
    } else {
        raw_text.len() == text.len() || raw_text == "[redacted]"
    };
    if !stored_full {
        raw_text = prefix(&raw_text, max_body_bytes).into();
        parsed_json = None;
    }
    let is_json = parsed_json.is_some();
    let response_summary = parsed_json.as_ref().and_then(response_summary);
    raw_text.shrink_to_fit();
    let nav_id = nav_id.map(str::to_owned);
    let mut charge = size_of::<StoredBody>()
        + raw_text.capacity()
        + response.url.capacity()
        + response.mime_type.capacity()
        + request_id.capacity()
        + nav_id.as_ref().map_or(0, String::capacity)
        + response_summary.as_ref().map_or(0, json_heap_bytes)
        + binary_summary.as_ref().map_or(0, json_heap_bytes)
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
        raw_binary: None,
        detected_format: if binary_summary.is_some() {
            "json"
        } else {
            "text"
        },
        binary_summary,
        response_summary,
        transition_phase: None,
        page_session_id: None,
        spa_nav_seq: None,
        charge,
        evidence: BodyEvidence::default(),
    })
}

fn response_summary(value: &Value) -> Option<Value> {
    let fields = value.as_object()?;
    let mut summary = serde_json::Map::new();
    if let Some(status) = value
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
    {
        if status.len() <= 64 && status.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') {
            summary.insert("playability_status".into(), json!(status));
        }
    }
    for (key, count) in [
        ("adPlacements", "ad_placements_count"),
        ("adSlots", "ad_slots_count"),
        ("playerAds", "player_ads_count"),
    ] {
        if let Some(items) = value[key].as_array() {
            summary.insert(count.into(), json!(items.len()));
        }
    }
    if !summary.is_empty()
        || fields.contains_key("playabilityStatus")
        || fields.contains_key("streamingData")
    {
        summary.insert(
            "has_streaming_data".into(),
            json!(value["streamingData"].is_object()),
        );
    }
    (!summary.is_empty()).then_some(Value::Object(summary))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BodyFailure {
    Webview2InternalError,
    CdpError,
    CaptureDeadlineExceeded,
    EvictedFromBuffer,
    ParseFailed,
    SizeOrCountLimitExceeded,
    TargetLostOnNavigation,
    CredentialRedacted,
    Unknown,
}

impl BodyFailure {
    pub(super) const fn code(self) -> &'static str {
        match self {
            Self::Webview2InternalError => "webview2_internal_error",
            Self::CdpError => "cdp_error",
            Self::CaptureDeadlineExceeded => "capture_deadline_exceeded",
            Self::EvictedFromBuffer => "evicted_from_buffer",
            Self::ParseFailed => "parse_failed",
            Self::SizeOrCountLimitExceeded => "size_or_count_limit_exceeded",
            Self::TargetLostOnNavigation => "target_lost_on_navigation",
            Self::CredentialRedacted => "credential_redacted",
            Self::Unknown => "unknown",
        }
    }
}

pub(super) enum ResponseBody {
    Text(String),
    Binary(Vec<u8>),
}

pub(super) fn capture_response(
    (scope, epoch_ms, nav_id): (Scope, u64, &str),
    response: TrackedResponse,
    request_id: String,
    data: ResponseBody,
    transition: (Option<&'static str>, Option<u64>),
    (limit, max_body_bytes, evidence): (usize, usize, BodyEvidence),
) -> Result<Value, BodyFailure> {
    let mut body = match data {
        ResponseBody::Text(text) => {
            if response.mime_type.to_ascii_lowercase().contains("json")
                && serde_json::from_str::<Value>(&text).is_err()
            {
                return Err(BodyFailure::ParseFailed);
            }
            prepare(
                scope,
                epoch_ms,
                Some(nav_id),
                response,
                request_id,
                &text,
                max_body_bytes,
            )
        }
        ResponseBody::Binary(bytes) => capture_binary(
            scope,
            epoch_ms,
            nav_id,
            response,
            request_id,
            bytes,
            max_body_bytes,
        ),
    }
    .ok_or(BodyFailure::Unknown)?;
    if body.detected_format == "ump"
        && body.binary_summary.as_ref().is_some_and(|summary| {
            summary["parse_ok"] == false
                || summary["invalid_next_request_policies"]
                    .as_u64()
                    .is_some_and(|count| count > 0)
        })
    {
        return Err(BodyFailure::ParseFailed);
    }
    body.evidence = evidence;
    save(body, transition, limit).ok_or(BodyFailure::Unknown)
}

fn capture_binary(
    scope: Scope,
    epoch_ms: u64,
    nav_id: &str,
    response: TrackedResponse,
    request_id: String,
    bytes: Vec<u8>,
    max_body_bytes: usize,
) -> Option<StoredBody> {
    if bytes.len() > max_body_bytes {
        return None;
    }
    let (detected_format, summary) =
        binary_parsers::analyze(&bytes, &response.mime_type, response.ump_query);
    // Keep binary bytes private and charge them to the same ring budget.
    // The public read paths only project metadata and scalar framing evidence.
    let mut body = prepare(
        scope,
        epoch_ms,
        Some(nav_id),
        response,
        request_id,
        "",
        max_body_bytes,
    )?;
    body.charge += bytes.len() + json_heap_bytes(&summary);
    body.raw_binary = Some(bytes.into_boxed_slice());
    body.detected_format = detected_format;
    body.binary_summary = Some(summary);
    Some(body)
}

fn ump_varint(input: &mut &[u8]) -> Option<u32> {
    let first = *input.first()?;
    let (count, first_bits) = match first {
        0..=0x7f => (1, 7),
        0x80..=0xbf => (2, 6),
        0xc0..=0xdf => (3, 5),
        0xe0..=0xef => (4, 4),
        _ => (5, 0),
    };
    let (head, rest) = input.split_at_checked(count)?;
    let mut value = u32::from(first) & ((1 << first_bits) - 1);
    for (index, byte) in head[1..].iter().enumerate() {
        value |= u32::from(*byte) << (first_bits + 8 * index);
    }
    *input = rest;
    Some(value)
}

fn protobuf_varint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        if shift == 63 && byte > 1 {
            return None;
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn next_request_policy(mut input: &[u8]) -> Option<Value> {
    let names = [
        "target_audio_readahead_ms",
        "target_video_readahead_ms",
        "max_time_since_last_request_ms",
        "backoff_time_ms",
        "min_audio_readahead_ms",
        "min_video_readahead_ms",
    ];
    let mut timings = serde_json::Map::new();
    while !input.is_empty() {
        let tag = protobuf_varint(&mut input)?;
        let field = tag >> 3;
        if !(1..=0x1fff_ffff).contains(&field) {
            return None;
        }
        let skip = match tag & 7 {
            0 => {
                let value = protobuf_varint(&mut input)?;
                if field <= names.len() as u64 {
                    timings.insert(names[field as usize - 1].into(), json!(value));
                }
                continue;
            }
            1 => 8,
            2 => usize::try_from(protobuf_varint(&mut input)?).ok()?,
            5 => 4,
            _ => return None,
        };
        input = input.get(skip..)?;
    }
    Some(Value::Object(timings))
}

fn parse_ump_summary(bytes: &[u8]) -> Value {
    let mut input = bytes;
    let mut media_count = 0;
    let mut media_bytes = 0;
    let mut control_bytes = 0;
    let mut controls = std::collections::BTreeMap::new();
    let mut unknown = std::collections::BTreeSet::new();
    let mut unknown_truncated = false;
    let mut unknown_count = 0;
    let mut policy = None;
    let mut invalid_policies = 0;
    let mut offset = 0;
    let mut error = bytes.is_empty().then_some("empty_stream");
    while !input.is_empty() {
        let Some(part_type) = ump_varint(&mut input) else {
            error = Some("truncated_part_type");
            break;
        };
        let Some(length) = ump_varint(&mut input) else {
            error = Some("truncated_part_length");
            break;
        };
        let Some((part, rest)) = input.split_at_checked(length as usize) else {
            error = Some("truncated_part_payload");
            break;
        };
        input = rest;
        offset = bytes.len() - input.len();
        let control = match part_type {
            20 => "MEDIA_HEADER",
            21 => {
                media_count += 1;
                media_bytes += part.len();
                continue;
            }
            22 => "MEDIA_END",
            35 => {
                if let Some(timings) = next_request_policy(part) {
                    policy = Some(timings);
                } else {
                    invalid_policies += 1;
                }
                "NEXT_REQUEST_POLICY"
            }
            43 => "SABR_REDIRECT",
            44 => "SABR_ERROR",
            57 => "SABR_CONTEXT_UPDATE",
            58 => "STREAM_PROTECTION_STATUS",
            59 => "SABR_CONTEXT_SENDING_POLICY",
            _ => {
                unknown_count += 1;
                if unknown.len() < 64 {
                    unknown.insert(part_type);
                } else if !unknown.contains(&part_type) {
                    unknown_truncated = true;
                }
                continue;
            }
        };
        control_bytes += part.len();
        *controls.entry(control).or_insert(0) += 1;
    }
    let legacy = json!({
        "byte_length":bytes.len(), "parse_ok":error.is_none(), "parse_error":error,
        "parsed_bytes":offset, "media_part_count":media_count, "media_bytes":media_bytes,
        "control_parts":controls, "unknown_part_types":unknown,
        "unknown_part_types_truncated":unknown_truncated,
        "next_request_policy":policy, "invalid_next_request_policies":invalid_policies
    });
    binary_parsers::ump_envelope(legacy, bytes.len(), control_bytes, unknown_count)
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
    let text = if body.raw_binary.is_some() {
        let metadata = body.metadata();
        projected = project(&metadata, path)?.to_string();
        projected.as_str()
    } else if let Some(path) = path {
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
        "page_session_id":body.page_session_id, "spa_nav_seq":body.spa_nav_seq,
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

pub(crate) fn was_evicted(scope: Scope, id: &str) -> bool {
    STORE.lock().is_ok_and(|store| {
        store
            .evicted
            .iter()
            .any(|(owner, key)| *owner == scope && key == id)
    })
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

    #[test]
    fn backfills_only_matching_scope_and_navigation() {
        let scope = (ProfileId::from(116), None);
        let other_scope = (ProfileId::from(117), None);
        let save_body = |scope, nav_id: &str| {
            let mut body = binary("application/octet-stream", false, b"body");
            body.scope = scope;
            body.nav_id = Some(nav_id.into());
            save(body, (None, None), 0).unwrap()["body_id"].clone()
        };
        let matching = save_body(scope, "nav1");
        let other_nav = save_body(scope, "nav2");
        let other_owner = save_body(other_scope, "nav1");

        assert_eq!(backfill_navigation(scope, "nav1", None, None), 0);
        assert_eq!(
            backfill_navigation(scope, "nav1", Some("ps_123"), Some(0)),
            1
        );
        assert_eq!(backfill_navigation(scope, "nav1", Some("new"), Some(9)), 0);

        for (owner, id, page_id, seq) in [
            (scope, matching, json!("ps_123"), json!(0)),
            (scope, other_nav, Value::Null, Value::Null),
            (other_scope, other_owner, Value::Null, Value::Null),
        ] {
            let metadata = list(owner)
                .into_iter()
                .find(|metadata| metadata["body_id"] == id)
                .unwrap();
            assert_eq!(metadata["page_session_id"], page_id);
            assert_eq!(metadata["spa_nav_seq"], seq);
        }
    }

    #[test]
    fn body_metadata_exposes_navigation_join_keys() {
        let scope = (ProfileId::from(109), None);
        let mut body = binary("application/octet-stream", false, b"body");
        body.scope = scope;
        let missing = body.metadata();
        assert_eq!(missing.get("page_session_id"), Some(&Value::Null));
        assert_eq!(missing.get("spa_nav_seq"), Some(&Value::Null));

        body.page_session_id = Some("session109".into());
        let preview = save(body, (None, Some(7)), 0).unwrap();
        let id = preview["body_id"].as_str().unwrap();
        let listed = list(scope)
            .into_iter()
            .find(|metadata| metadata["body_id"] == id)
            .unwrap();
        let read = get(scope, id, None, None, 0, 4096).unwrap();
        for metadata in [preview, listed, read] {
            assert_eq!(metadata["page_session_id"], "session109");
            assert_eq!(metadata["spa_nav_seq"], 7);
        }
    }

    fn store_body(store: &mut Store, text: &str) -> Value {
        let body = prepare(
            (ProfileId::from(1), None),
            1,
            Some("nav1"),
            TrackedResponse {
                url: "https://example.test/player".into(),
                status: 200,
                mime_type: "application/json".into(),
                ump_query: false,
            },
            "1".into(),
            text,
            MAX_SINGLE_BODY_BYTES,
        )
        .unwrap();
        store.insert(body, 20 * 1024).unwrap()
    }

    fn binary(mime: &str, ump_query: bool, bytes: &[u8]) -> StoredBody {
        capture_binary(
            (ProfileId::from(1), None),
            1,
            "nav1",
            TrackedResponse {
                url: "https://example.test/media".into(),
                status: 200,
                mime_type: mime.into(),
                ump_query,
            },
            "1".into(),
            bytes.to_vec(),
            MAX_SINGLE_BODY_BYTES,
        )
        .unwrap()
    }

    #[test]
    fn capture_response_reports_malformed_declared_json_and_ump() {
        let scope = (ProfileId::from(929), None);
        for (mime_type, data) in [
            ("application/json", ResponseBody::Text("{".into())),
            (
                "application/vnd.yt-ump",
                ResponseBody::Binary(vec![21, 8, 1]),
            ),
        ] {
            let result = capture_response(
                (scope, 1, "nav929"),
                TrackedResponse {
                    url: "https://example.test/body".into(),
                    status: 200,
                    mime_type: mime_type.into(),
                    ump_query: false,
                },
                "1".into(),
                data,
                (None, None),
                (0, MAX_SINGLE_BODY_BYTES, BodyEvidence::default()),
            );
            assert_eq!(result.unwrap_err(), BodyFailure::ParseFailed);
        }
        assert!(list(scope).is_empty());
    }

    #[test]
    fn ump_binary_captures_counts_and_policy_and_pages_summary() {
        let bytes = [
            20, 1, 0, 21, 3, 0xff, 0, 0xfe, 35, 8, 0x20, 0xe8, 0x20, 0x3a, 3, b'S', b'I', b'D', 99,
            0,
        ];
        for (mime, hint) in [
            ("application/vnd.yt-ump", false),
            ("application/octet-stream", true),
        ] {
            let body = binary(mime, hint, &bytes);
            let metadata = body.metadata();
            assert_eq!(metadata["total_bytes"], bytes.len());
            assert_eq!(metadata["is_binary"], true);
            assert_eq!(metadata["is_json"], false);
            assert_eq!(metadata["detected_format"], "ump");
            let summary = &metadata["binary_summary"];
            assert_eq!(summary["parse_ok"], true);
            assert_eq!(summary["parser_version"], 1);
            assert_eq!(
                summary["summary"]["next_request_policy"]["backoff_time_ms"],
                4200
            );
            assert_eq!(summary["media_part_count"], 1);
            assert_eq!(summary["media_bytes"], 3);
            assert_eq!(
                summary["control_parts"],
                json!({"MEDIA_HEADER":1,"NEXT_REQUEST_POLICY":1})
            );
            assert_eq!(summary["unknown_part_types"], json!([99]));
            assert_eq!(
                summary["next_request_policy"],
                json!({"backoff_time_ms":4200})
            );
            assert!(!metadata.to_string().contains("SID"));
            assert_eq!(
                page(
                    &body,
                    Some("binary_summary.next_request_policy.backoff_time_ms"),
                    None,
                    0,
                    4
                )
                .unwrap()["text"],
                "4200"
            );
            let one = page(&body, None, None, 0, 12).unwrap();
            let offset = one["next_offset"].as_u64().unwrap() as usize;
            let two = page(&body, None, None, offset, MAX_PAGE_BYTES).unwrap();
            let full = format!(
                "{}{}",
                one["text"].as_str().unwrap(),
                two["text"].as_str().unwrap()
            );
            assert_eq!(serde_json::from_str::<Value>(&full).unwrap(), metadata);
        }
    }

    #[test]
    fn ump_truncation_keeps_partial_counts_and_opaque_binary_exposes_only_length() {
        for (suffix, error) in [
            (&[0x80][..], "truncated_part_type"),
            (&[20, 0xc0, 0][..], "truncated_part_length"),
            (&[20, 3, 1, 2][..], "truncated_part_payload"),
        ] {
            let bytes = [&[21, 1, 0][..], suffix].concat();
            let metadata = binary("application/vnd.yt-ump", false, &bytes).metadata();
            assert_eq!(metadata["detected_format"], "ump");
            let summary = &metadata["binary_summary"];
            assert_eq!(summary["parse_ok"], false);
            assert_eq!(summary["parse_error"], error);
            assert_eq!(summary["parsed_bytes"], 3);
            assert_eq!(summary["media_bytes"], 1);
            assert_eq!(summary["truncated"], true);
            assert_eq!(summary["unparsed_bytes"], suffix.len());
            assert_eq!(
                summary["unparsed_ranges"],
                json!([{"start":3,"end":bytes.len(),"reason":error}])
            );
            let unknown = binary("application/octet-stream", true, &bytes).metadata();
            assert_ne!(unknown["detected_format"], "ump");
        }
        let unknown = binary("application/octet-stream", false, &[0xff]).metadata();
        assert_eq!(unknown["detected_format"], "opaque_binary");
        assert_eq!(unknown["binary_summary"]["parse_ok"], false);
        assert_eq!(unknown["binary_summary"]["unparsed_bytes"], 1);
        assert_eq!(unknown["binary_summary"]["malformed"], false);
        let invalid_policy = parse_ump_summary(&[35, 2, 0x20, 0x80, 22, 0]);
        assert_eq!(invalid_policy["parse_ok"], true);
        assert_eq!(invalid_policy["invalid_next_request_policies"], 1);
        assert_eq!(invalid_policy["control_parts"]["MEDIA_END"], 1);
        assert_eq!(invalid_policy["malformed"], true);
    }

    #[test]
    fn streaming_registry_walks_bmff_and_preserves_incomplete_ranges() {
        let mut bytes = Vec::new();
        for (name, payload) in [
            (b"styp", &[1, 2][..]),
            (b"moof", &[3][..]),
            (b"sidx", &[4][..]),
            (b"emsg", &[5][..]),
            (b"mdat", &[6, 7, 8][..]),
        ] {
            bytes.extend(((8 + payload.len()) as u32).to_be_bytes());
            bytes.extend(name);
            bytes.extend(payload);
        }
        let summary = binary("application/octet-stream", false, &bytes)
            .binary_summary
            .unwrap();
        assert_eq!(summary["format"], "mp4_bmff");
        assert_eq!(summary["summary"]["box_count"], 5);
        assert_eq!(summary["media_bytes"], 3);
        assert_eq!(summary["control_bytes"], 3);
        assert_eq!(summary["metadata_bytes"], 2);
        assert_eq!(summary["unparsed_bytes"], 0);
        let valid_len = bytes.len();
        for (suffix, malformed) in [
            (&b"\0\0\0\x04mdat"[..], true),
            (&b"\0\0\0\x0amdat\0"[..], false),
            (&b"\0\0\0\x01mdat\0"[..], false),
        ] {
            let bytes = [&bytes, suffix].concat();
            let summary = binary("video/mp4", false, &bytes).binary_summary.unwrap();
            assert_eq!(summary["parsed_bytes"], valid_len);
            assert_eq!(summary["unparsed_bytes"], suffix.len());
            assert_eq!(summary["malformed"], malformed);
            assert_eq!(summary["truncated"], !malformed);
        }
        let extended = b"\0\0\0\x01mdat\0\0\0\0\0\0\0\x11X\0\0\0\0mdatYZ";
        let (_, summary) = binary_parsers::analyze(extended, "", false);
        assert_eq!(summary["media_bytes"], 3);
        assert_eq!(summary["parsed_bytes"], extended.len());
    }

    #[test]
    fn streaming_registry_summarizes_ebml_and_manifests_without_content() {
        let webm = b"\x1a\x45\xdf\xa3\x80\x18\x53\x80\x67\x82ab";
        let (_, summary) = binary_parsers::analyze(webm, "", false);
        assert_eq!(summary["format"], "webm_ebml");
        assert_eq!(summary["summary"]["top_level_element_count"], 2);
        assert_eq!(summary["unparsed_bytes"], 0);
        let (_, summary) = binary_parsers::analyze(&webm[..webm.len() - 1], "", false);
        assert_eq!(summary["unparsed_bytes"], 6);
        assert_eq!(summary["truncated"], true);
        let (_, summary) =
            binary_parsers::analyze(b"\x1a\x45\xdf\xa3\x80\x18\x53\x80\x67\xffxy", "", false);
        assert_eq!(summary["summary"]["unknown_size_element_count"], 1);
        assert_eq!(summary["unparsed_bytes"], 2);

        let hls = b"#EXTM3U\r\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:URI=\"key?opaque=PRIVATE\"\n#EXT-X-MAP:URI=\"init\"\n#EXT-X-DISCONTINUITY\n#EXTINF:6,\nhttps://example.test/segment?opaque=PRIVATE\n";
        let dash = br#"<?xml version="1.0"?><m:MPD xmlns:m="urn:mpeg:dash:schema:mpd:2011">
            <!-- <Representation/> --><m:AdaptationSet label="a > b"><m:Representation/>
            <SegmentTemplate media="s?opaque=PRIVATE"/><SegmentList> <![CDATA[<Representation/>]]>
            </SegmentList></m:AdaptationSet></m:MPD>"#;
        for (bytes, format, expected) in [
            (
                &hls[..],
                "hls_m3u8",
                json!({
                    "segment_count":1,"variant_stream_count":0,"target_duration_seconds":6,
                    "discontinuity_count":1,"key_tag_count":1,"map_tag_count":1,
                }),
            ),
            (
                &dash[..],
                "dash_mpd",
                json!({
                    "adaptation_set_count":1,"representation_count":1,
                    "segment_template_count":1,"segment_list_count":1,
                }),
            ),
        ] {
            assert!(summary_only_text(bytes, "text/plain"));
            let body = binary("text/plain", false, bytes);
            assert_eq!(body.detected_format, format);
            let metadata = body.inline(MAX_PAGE_BYTES);
            assert_eq!(metadata["binary_summary"]["summary"], expected);
            assert_eq!(metadata["binary_summary"]["unparsed_bytes"], 0);
            assert!(metadata.get("body").is_none());
            assert!(!metadata.to_string().contains("PRIVATE"));
            assert!(body.raw_text.is_empty());
        }
        let (_, master) = binary_parsers::analyze(
            b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nchild.m3u8\n#EXT-X-I-FRAME-STREAM-INF:URI=\"x\"\n",
            "", false,
        );
        assert_eq!(master["summary"]["variant_stream_count"], 2);
        assert_eq!(master["summary"]["segment_count"], 0);
        let (_, malformed) = binary_parsers::analyze(b"<MPD><Period></MPD>", "", false);
        assert_eq!(malformed["malformed"], true);
        assert_eq!(malformed["unparsed_bytes"], 6);
    }

    #[test]
    fn streaming_registry_decodes_cdp_text_and_base64_manifests_as_summary_only() {
        use base64::Engine as _;
        let scope = (ProfileId::from(931), None);
        for (manifest, mime, format) in [
            (
                "#EXTM3U\n#EXTINF:1,\nseg?access_token=PRIVATE\n",
                "text/plain",
                "hls_m3u8",
            ),
            (
                "<MPD><SegmentTemplate media=\"seg?access_token=PRIVATE\"/></MPD>",
                "application/dash+xml",
                "dash_mpd",
            ),
        ] {
            for encoded in [false, true] {
                let mut evidence = BodyEvidence::default();
                let response = TrackedResponse {
                    url: "https://example.test/resource".into(),
                    status: 200,
                    mime_type: mime.into(),
                    ump_query: false,
                };
                let body = if encoded {
                    base64::engine::general_purpose::STANDARD.encode(manifest)
                } else {
                    manifest.to_owned()
                };
                let data = super::super::decode_response_body(
                    json!({"body":body,"base64Encoded":encoded}),
                    &response,
                    &mut evidence,
                    MAX_SINGLE_BODY_BYTES,
                )
                .unwrap();
                let outcome = capture_response(
                    (scope, 1, "nav931"),
                    response,
                    "1".into(),
                    data,
                    (None, None),
                    (MAX_PAGE_BYTES, MAX_SINGLE_BODY_BYTES, evidence),
                )
                .unwrap();
                assert_eq!(outcome["detected_format"], format);
                assert_eq!(outcome["decoded_body_bytes"], manifest.len());
                assert_eq!(outcome["binary_summary"]["unparsed_bytes"], 0);
                assert!(outcome.get("body").is_none());
                assert!(!outcome.to_string().contains("PRIVATE"));
            }
        }
    }

    #[test]
    fn streaming_registry_summarizes_json_and_protobuf_shapes() {
        let normal_json = store_body(&mut Store::default(), r#"{"private":"value","items":[1]}"#);
        let binary_json = binary(
            "application/octet-stream",
            false,
            br#"{"private":"value","items":[1]}"#,
        )
        .metadata();
        assert_eq!(normal_json["binary_summary"], binary_json["binary_summary"]);
        assert_eq!(
            binary_json["binary_summary"]["summary"]["top_level_key_count"],
            2
        );
        assert_eq!(
            binary_json["binary_summary"]["summary"]["root_kind"],
            "object"
        );
        let (_, array) = binary_parsers::analyze(b"[1,2]", "", false);
        assert_eq!(array["summary"]["array_length"], 2);
        let (_, proto) = binary_parsers::analyze(b"\x08\x01\x12\x03xyz\x1b\x20\x05\x1c", "", false);
        assert_eq!(proto["format"], "protobuf_wire");
        assert_eq!(proto["unknown_fields_count"], 4);
        assert_eq!(proto["summary"]["field_number_wire_type_counts"]["2"][2], 1);
        assert!(!proto.to_string().contains("xyz"));
        for (bytes, malformed) in [
            (&b"\x08\x01\x12\x04x"[..], false),
            (&b"\x08\x01\x00"[..], true),
        ] {
            let (_, proto) = binary_parsers::analyze(bytes, "application/x-protobuf", false);
            assert_eq!(proto["unparsed_bytes"], bytes.len() - 2);
            assert_eq!(proto["malformed"], malformed);
            assert_eq!(proto["truncated"], !malformed);
        }
    }

    #[test]
    fn streaming_registry_random_bytes_preserve_byte_accounting() {
        let mut state = 0x7835_017au32;
        for len in 0..256 {
            let bytes: Vec<_> = (0..len)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    state as u8
                })
                .collect();
            for mime in [
                "",
                "application/vnd.yt-ump",
                "video/mp4",
                "video/webm",
                "application/x-mpegurl",
                "application/dash+xml",
                "application/json",
                "application/protobuf",
            ] {
                let (format, summary) = binary_parsers::analyze(&bytes, mime, false);
                assert_eq!(summary["total_bytes"], len, "{format}");
                let parsed = summary["parsed_bytes"].as_u64().unwrap();
                let unparsed = summary["unparsed_bytes"].as_u64().unwrap();
                assert_eq!(parsed + unparsed, len, "{format}");
                let ranges = summary["unparsed_ranges"].as_array().unwrap();
                assert_eq!(ranges.len(), usize::from(unparsed != 0));
                if let Some(range) = ranges.first() {
                    assert_eq!(range["start"], parsed);
                    assert_eq!(range["end"], len);
                }
            }
        }
    }

    #[test]
    fn ump_varint_decodes_all_widths() {
        for (encoded, expected) in [
            (&[0x7f][..], 127),
            (&[0x81, 2], 1 + (2 << 6)),
            (&[0xc1, 2, 3], 1 + (2 << 5) + (3 << 13)),
            (&[0xe1, 2, 3, 4], 1 + (2 << 4) + (3 << 12) + (4 << 20)),
            (&[0xff, 1, 2, 3, 4], u32::from_le_bytes([1, 2, 3, 4])),
        ] {
            let mut input = encoded;
            assert_eq!(ump_varint(&mut input), Some(expected));
            assert!(input.is_empty());
        }
    }

    #[test]
    fn player_summary_does_not_change_json_or_generic_text() {
        let mut store = Store::default();
        let player = json!({
            "playabilityStatus":{"status":"OK"},"streamingData":{},
            "adPlacements":[{}, {}],"adSlots":[],"playerAds":[{}],"other":23
        });
        let preview = store_body(&mut store, &player.to_string());
        assert_eq!(preview["body"], player);
        assert_eq!(preview["is_json"], true);
        assert_eq!(preview["is_binary"], false);
        assert_eq!(preview["detected_format"], "json");
        assert_eq!(
            preview["response_summary"],
            json!({
                "playability_status":"OK","has_streaming_data":true,"ad_placements_count":2,
                "ad_slots_count":0,"player_ads_count":1
            })
        );
        let generic = store_body(&mut store, r#"{"id":1}"#);
        assert!(generic.get("response_summary").is_none());
        let text = store_body(&mut store, "plain text");
        assert_eq!(text["body"], "plain text");
        assert_eq!(text["detected_format"], "text");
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
        let body = store
            .find(
                (ProfileId::from(1), None),
                preview["body_id"].as_str().unwrap(),
            )
            .unwrap();
        assert_eq!(body.parsed_json.as_ref().unwrap()["bulk"], large);
        assert!(!body.raw_text.contains("private"));
        assert!(store
            .find((ProfileId::from(2), None), &body.body_id)
            .is_none());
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
        let body = store
            .find(
                (ProfileId::from(1), None),
                preview["body_id"].as_str().unwrap(),
            )
            .unwrap();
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
        let first = store_body(&mut store, "{}");
        for _ in 0..MAX_STORED_BODIES {
            store_body(&mut store, "{}");
        }
        assert_eq!(store.bodies.len(), MAX_STORED_BODIES);
        assert_eq!(
            store.evicted.front().unwrap().1,
            first["body_id"].as_str().unwrap()
        );
    }
}
