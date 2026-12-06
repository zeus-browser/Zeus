//! Structural summaries only. Payloads, identifiers, and manifest values stay private.
use super::{parse_ump_summary, protobuf_varint};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const PARSER_VERSION: u8 = 1;
const MAX_HISTOGRAM_FIELDS: usize = 64;
const EBML_MAGIC: &[u8] = b"\x1a\x45\xdf\xa3";

type Parser = fn(&[u8]) -> Analysis;

struct Format {
    name: &'static str,
    mime_types: &'static [&'static str],
    sniff: fn(&[u8]) -> bool,
    parse: Parser,
}

const FORMATS: &[Format] = &[
    Format {
        name: "mp4_bmff",
        mime_types: &[
            "video/mp4",
            "audio/mp4",
            "application/mp4",
            "video/iso.segment",
            "audio/iso.segment",
        ],
        sniff: |b| {
            b.get(4..8).is_some_and(|kind| {
                box_class(kind).is_some()
                    || matches!(
                        kind,
                        b"free" | b"skip" | b"uuid" | b"wide" | b"mfra" | b"prft"
                    )
            })
        },
        parse: mp4,
    },
    Format {
        name: "webm_ebml",
        mime_types: &[
            "video/webm",
            "audio/webm",
            "application/webm",
            "video/x-matroska",
            "audio/x-matroska",
        ],
        sniff: |b| b.starts_with(EBML_MAGIC),
        parse: ebml,
    },
    Format {
        name: "hls_m3u8",
        mime_types: &[
            "application/vnd.apple.mpegurl",
            "application/x-mpegurl",
            "application/mpegurl",
            "audio/mpegurl",
            "audio/x-mpegurl",
        ],
        sniff: |b| {
            text_prefix(b)
                .split(|&byte| byte == b'\n')
                .next()
                .is_some_and(|line| line.trim_ascii_end() == b"#EXTM3U")
        },
        parse: hls,
    },
    Format {
        name: "dash_mpd",
        mime_types: &["application/dash+xml"],
        sniff: is_mpd,
        parse: dash,
    },
    Format {
        name: "json",
        mime_types: &["application/json", "text/json"],
        sniff: |b| {
            matches!(
                text_prefix(b).first(),
                Some(b'{' | b'[' | b'"' | b't' | b'f' | b'n' | b'-' | b'0'..=b'9')
            )
        },
        parse: parse_json,
    },
    Format {
        name: "protobuf_wire",
        mime_types: &[
            "application/protobuf",
            "application/x-protobuf",
            "application/vnd.google.protobuf",
        ],
        sniff: |_| false, // Heuristic detection requires a complete, nonempty parse.
        parse: protobuf,
    },
];

fn text_prefix(bytes: &[u8]) -> &[u8] {
    bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .trim_ascii_start()
}

fn mime_type(mime: &str) -> String {
    mime.split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

fn declared(format: &Format, mime: &str) -> bool {
    format.mime_types.contains(&mime) || (format.name == "json" && mime.ends_with("+json"))
}

pub(in super::super) fn summary_only_text(bytes: &[u8], mime: &str) -> bool {
    let mime = mime_type(mime);
    if FORMATS
        .iter()
        .any(|format| format.name == "json" && declared(format, &mime))
    {
        return false;
    }
    FORMATS
        .iter()
        .filter(|format| format.name != "json")
        .any(|format| declared(format, &mime) || (format.sniff)(bytes))
}

#[derive(Clone, Copy)]
enum Issue {
    Malformed(&'static str),
    Truncated(&'static str),
    Unparsed(&'static str),
}

impl Issue {
    fn reason(self) -> &'static str {
        match self {
            Self::Malformed(reason) | Self::Truncated(reason) | Self::Unparsed(reason) => reason,
        }
    }
}

#[derive(Default)]
struct Analysis {
    parsed: usize,
    issue: Option<Issue>,
    /// Payload bytes in the media, control, and metadata classes, respectively.
    payload_bytes: Option<[usize; 3]>,
    unknown: Option<usize>,
    details: Value,
}

impl Analysis {
    fn finish(self, format: &str, total: usize) -> Value {
        let reason = self.issue.map(Issue::reason);
        let unparsed = total - self.parsed;
        let ranges = if unparsed == 0 {
            json!([])
        } else {
            json!([{"start":self.parsed, "end":total, "reason":reason}])
        };
        json!({
            "format":format, "parser_version":PARSER_VERSION, "total_bytes":total,
            "parsed_bytes":self.parsed, "unparsed_bytes":unparsed, "unparsed_ranges":ranges,
            "media_bytes":self.payload_bytes.map(|classes| classes[0]),
            "control_bytes":self.payload_bytes.map(|classes| classes[1]),
            "metadata_bytes":self.payload_bytes.map(|classes| classes[2]),
            "unknown_fields_count":self.unknown,
            "malformed":matches!(self.issue, Some(Issue::Malformed(_))),
            "truncated":matches!(self.issue, Some(Issue::Truncated(_))),
            "parse_error":match self.issue {
                Some(Issue::Malformed(_) | Issue::Truncated(_)) => reason,
                _ => None,
            },
            "summary":self.details,
        })
    }
}

pub(super) fn analyze(bytes: &[u8], mime: &str, ump_hint: bool) -> (&'static str, Value) {
    let declared_ump = mime.to_ascii_lowercase().contains("ump");
    if declared_ump || ump_hint {
        let ump = parse_ump_summary(bytes);
        if declared_ump || ump["parse_ok"] == true {
            return ("ump", ump);
        }
    }
    let mime = mime_type(mime);
    for format in FORMATS {
        let declared = declared(format, &mime);
        if declared || (format.sniff)(bytes) {
            let analysis = (format.parse)(bytes);
            if format.name != "json" || declared || analysis.issue.is_none() {
                return (format.name, analysis.finish(format.name, bytes.len()));
            }
        }
    }
    if !bytes.is_empty() {
        let analysis = protobuf(bytes);
        if analysis.issue.is_none() {
            return (
                "protobuf_wire",
                analysis.finish("protobuf_wire", bytes.len()),
            );
        }
    }
    let mut opaque = Analysis {
        issue: Some(Issue::Unparsed("unknown_binary_format")),
        details: json!({"byte_length":bytes.len()}),
        ..Analysis::default()
    }
    .finish("opaque_binary", bytes.len());
    opaque["byte_length"] = json!(bytes.len());
    opaque["parse_ok"] = json!(false);
    opaque["reason"] = json!("unknown_binary_format");
    ("opaque_binary", opaque)
}

pub(super) fn ump_envelope(legacy: Value, total: usize, control: usize, unknown: usize) -> Value {
    let parsed = legacy["parsed_bytes"].as_u64().unwrap_or_default() as usize;
    let media = legacy["media_bytes"].as_u64().unwrap_or_default() as usize;
    let issue = match legacy["parse_error"].as_str() {
        Some("truncated_part_type") => Some(Issue::Truncated("truncated_part_type")),
        Some("truncated_part_length") => Some(Issue::Truncated("truncated_part_length")),
        Some("truncated_part_payload") => Some(Issue::Truncated("truncated_part_payload")),
        Some("empty_stream") => Some(Issue::Malformed("empty_stream")),
        _ if legacy["invalid_next_request_policies"]
            .as_u64()
            .unwrap_or_default()
            != 0 =>
        {
            Some(Issue::Malformed("invalid_next_request_policy"))
        }
        _ => None,
    };
    let mut result = Analysis {
        parsed,
        issue,
        payload_bytes: Some([media, control, 0]),
        unknown: Some(unknown),
        details: legacy.clone(),
    }
    .finish("ump", total);
    for (key, value) in legacy.as_object().into_iter().flatten() {
        result[key] = value.clone();
    }
    result["metadata_bytes"] = Value::Null;
    result
}

fn box_class(kind: &[u8]) -> Option<usize> {
    match kind {
        b"mdat" => Some(0),
        b"moof" | b"sidx" | b"emsg" | b"mfra" | b"prft" => Some(1),
        b"ftyp" | b"moov" | b"styp" | b"meta" => Some(2),
        _ => None,
    }
}

fn mp4_box(input: &[u8]) -> Result<(&[u8], usize, usize), Issue> {
    let Some(header) = input.get(..8) else {
        return Err(Issue::Truncated("incomplete_box_header"));
    };
    let mut header_len = 8;
    let mut size = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
    if size == 1 {
        let extended = input
            .get(8..16)
            .ok_or(Issue::Truncated("incomplete_extended_box_size"))?;
        size = u64::from_be_bytes(extended.try_into().unwrap());
        header_len += 8;
    } else if size == 0 {
        size = input.len() as u64;
    }
    let kind = &header[4..8];
    if kind == b"uuid" {
        header_len += 16;
    }
    if size < header_len as u64 {
        return Err(Issue::Malformed("box_smaller_than_header"));
    }
    if size > input.len() as u64 {
        return Err(Issue::Truncated("incomplete_box_payload"));
    }
    Ok((kind, size as usize, header_len))
}

fn mp4(bytes: &[u8]) -> Analysis {
    let mut result = Analysis::default();
    let mut payload = [0; 3];
    let mut known_boxes = BTreeMap::<&str, usize>::new();
    let (mut count, mut unknown) = (0, 0);
    while result.parsed < bytes.len() {
        match mp4_box(&bytes[result.parsed..]) {
            Ok((kind, size, header_len)) => {
                count += 1;
                if let Some(class) = box_class(kind) {
                    payload[class] += size - header_len;
                    // Only fixed allowlisted FourCCs reach the report.
                    let kind = std::str::from_utf8(kind).unwrap_or_default();
                    *known_boxes.entry(kind).or_default() += 1;
                } else {
                    unknown += 1;
                }
                result.parsed += size;
            }
            Err(issue) => {
                result.issue = Some(issue);
                break;
            }
        }
    }
    if bytes.is_empty() {
        result.issue = Some(Issue::Truncated("incomplete_box_header"));
    }
    result.payload_bytes = Some(payload);
    result.unknown = Some(unknown);
    result.details = json!({"box_count":count, "box_counts":known_boxes});
    result
}

fn vint(input: &mut &[u8], max_width: usize) -> Result<(u64, bool), Issue> {
    let first = *input
        .first()
        .ok_or(Issue::Truncated("incomplete_ebml_vint"))?;
    let width = first.leading_zeros() as usize + 1;
    if width > max_width {
        return Err(Issue::Malformed("invalid_ebml_vint_width"));
    }
    let (encoded, rest) = input
        .split_at_checked(width)
        .ok_or(Issue::Truncated("incomplete_ebml_vint"))?;
    let mut value = u64::from(first & ((1 << (8 - width)) - 1));
    for &byte in &encoded[1..] {
        value = (value << 8) | u64::from(byte);
    }
    *input = rest;
    Ok((value, value == (1 << (width * 7)) - 1))
}

fn ebml(bytes: &[u8]) -> Analysis {
    const SEGMENT: u64 = 0x0853_8067; // Marker bit removed by vint.
    let mut result = Analysis::default();
    let mut count = 0;
    let mut unknown_size = 0;
    if !bytes.starts_with(EBML_MAGIC) {
        result.issue = Some(if EBML_MAGIC.starts_with(bytes) {
            Issue::Truncated("incomplete_ebml_header")
        } else {
            Issue::Malformed("missing_ebml_header")
        });
    } else {
        while result.parsed < bytes.len() {
            let mut remaining = &bytes[result.parsed..];
            let element = vint(&mut remaining, 4).and_then(|(id, reserved)| {
                if reserved {
                    return Err(Issue::Malformed("reserved_ebml_element_id"));
                }
                let (size, unknown) = vint(&mut remaining, 8)?;
                if unknown && id != SEGMENT {
                    return Err(Issue::Malformed("invalid_unknown_ebml_size"));
                }
                Ok((size, unknown))
            });
            let (size, unknown) = match element {
                Ok(element) => element,
                Err(issue) => {
                    result.issue = Some(issue);
                    break;
                }
            };
            if unknown {
                count += 1;
                unknown_size += 1;
                result.parsed = bytes.len() - remaining.len();
                if !remaining.is_empty() {
                    result.issue = Some(Issue::Unparsed("unknown_ebml_segment_boundary"));
                }
                break;
            }
            if size > remaining.len() as u64 {
                result.issue = Some(Issue::Truncated("incomplete_ebml_payload"));
                break;
            }
            count += 1;
            result.parsed = bytes.len() - remaining.len() + size as usize;
        }
    }
    result.details =
        json!({"top_level_element_count":count, "unknown_size_element_count":unknown_size});
    result
}

fn hls(bytes: &[u8]) -> Analysis {
    let mut result = Analysis::default();
    let mut header = false;
    let mut variant_uri = false;
    let (mut segments, mut variants, mut discontinuities, mut keys, mut maps) = (0, 0, 0, 0, 0);
    let mut target_duration = None;
    for bytes in bytes.split_inclusive(|&byte| byte == b'\n') {
        let line = match std::str::from_utf8(bytes) {
            Ok(line) => line,
            Err(error) => {
                result.issue = Some(if error.error_len().is_none() {
                    Issue::Truncated("incomplete_playlist_utf8")
                } else {
                    Issue::Malformed("invalid_playlist_utf8")
                });
                break;
            }
        };
        let line = line.trim().trim_start_matches('\u{feff}');
        let (tag, arg) = line.split_once(':').unwrap_or((line, ""));
        match tag {
            "" => (),
            "#EXTM3U" if line == "#EXTM3U" && !header => header = true,
            _ if !header => {
                result.issue = Some(Issue::Malformed("missing_playlist_header"));
                break;
            }
            "#EXT-X-TARGETDURATION" => {
                let Ok(seconds @ 1..) = arg.parse::<u64>() else {
                    result.issue = Some(Issue::Malformed("invalid_target_duration"));
                    break;
                };
                target_duration = Some(seconds);
            }
            "#EXT-X-DISCONTINUITY" => discontinuities += 1,
            "#EXT-X-KEY" => keys += 1,
            "#EXT-X-MAP" => maps += 1,
            "#EXT-X-I-FRAME-STREAM-INF" => variants += 1,
            "#EXT-X-STREAM-INF" => {
                if variant_uri {
                    result.issue = Some(Issue::Malformed("missing_variant_uri"));
                    break;
                }
                variant_uri = true;
            }
            _ if !tag.starts_with('#') => {
                if variant_uri {
                    variants += 1;
                    variant_uri = false;
                } else {
                    segments += 1;
                }
            }
            _ => (),
        }
        result.parsed += bytes.len();
    }
    if result.issue.is_none() && (!header || variant_uri) {
        result.issue = Some(Issue::Truncated("incomplete_playlist"));
    }
    result.details = json!({
        "segment_count":segments, "variant_stream_count":variants, "target_duration_seconds":target_duration,
        "discontinuity_count":discontinuities, "key_tag_count":keys, "map_tag_count":maps,
    });
    result
}

fn is_mpd(bytes: &[u8]) -> bool {
    let mut input = text_prefix(bytes);
    while input.starts_with(b"<?") || input.starts_with(b"<!--") {
        let delimiter: &[u8] = if input.starts_with(b"<?") {
            b"?>"
        } else {
            b"-->"
        };
        let Some(end) = input
            .windows(delimiter.len())
            .position(|part| part == delimiter)
        else {
            return false;
        };
        input = input[end + delimiter.len()..].trim_ascii_start();
    }
    let Some(tag) = input.strip_prefix(b"<") else {
        return false;
    };
    let end = tag
        .iter()
        .position(|&byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
        .unwrap_or(tag.len());
    tag[..end].rsplit(|&byte| byte == b':').next() == Some(b"MPD")
}

// This walks XML markup for structural evidence. No DTD, entity expansion,
// resolution, or interpretation of attribute values is needed for tag counts.
fn xml_tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (index, byte) in tag.bytes().enumerate() {
        match (quote, byte) {
            (Some(open), close) if open == close => quote = None,
            (None, b'\'' | b'"') => quote = Some(byte),
            (None, b'>') => return Some(index),
            _ => (),
        }
    }
    None
}

fn xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|ch| ch.is_alphabetic() || matches!(ch, '_' | ':'))
        && chars.all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | ':' | '.' | '-'))
}

fn xml_attributes(mut input: &str) -> bool {
    while !input.is_empty() {
        if !input.starts_with(char::is_whitespace) {
            return false;
        }
        input = input.trim_start();
        if input.is_empty() {
            return true;
        }
        let Some((name, rest)) = input.split_once('=') else {
            return false;
        };
        let rest = rest.trim_start();
        let Some(quote @ ('\'' | '"')) = rest.chars().next() else {
            return false;
        };
        let Some((_, next)) = rest[1..].split_once(quote) else {
            return false;
        };
        if !xml_name(name.trim_end()) {
            return false;
        }
        input = next;
    }
    true
}

fn dash(bytes: &[u8]) -> Analysis {
    let mut result = Analysis::default();
    let (mut adaptations, mut representations, mut templates, mut lists) = (0, 0, 0, 0);
    let mut stack = Vec::new();
    let mut saw_root = false;
    let mut parse = || {
        let text = std::str::from_utf8(bytes).map_err(|error| {
            if error.error_len().is_none() {
                Issue::Truncated("incomplete_xml_utf8")
            } else {
                Issue::Malformed("invalid_xml_utf8")
            }
        })?;
        let mut input = text.trim_start_matches('\u{feff}');
        loop {
            let (characters, rest) = input.find('<').map_or((input, ""), |at| input.split_at(at));
            if stack.is_empty() && !characters.trim().is_empty() {
                return Err(Issue::Malformed("text_outside_xml_root"));
            }
            input = rest;
            result.parsed = bytes.len() - input.len();
            if input.is_empty() {
                return if saw_root && stack.is_empty() {
                    Ok(())
                } else {
                    Err(Issue::Truncated("incomplete_xml_document"))
                };
            }
            let special = if input.starts_with("<!--") {
                Some("-->")
            } else if input.starts_with("<?") {
                Some("?>")
            } else if !stack.is_empty() && input.starts_with("<![CDATA[") {
                Some("]]>")
            } else {
                None
            };
            if let Some(delimiter) = special {
                let start = if delimiter == "-->" {
                    4
                } else if delimiter == "?>" {
                    2
                } else {
                    9
                };
                let end = input[start..]
                    .find(delimiter)
                    .ok_or(Issue::Truncated("incomplete_xml_markup"))?;
                input = &input[start + end + delimiter.len()..];
                continue;
            }
            if input.starts_with("<!") {
                return Err(Issue::Unparsed("unsupported_xml_declaration"));
            }
            let end = xml_tag_end(input).ok_or(Issue::Truncated("incomplete_xml_tag"))?;
            let tag = input[1..end].trim_end();
            if tag.contains('<') {
                return Err(Issue::Malformed("invalid_xml_tag"));
            }
            if let Some(close) = tag.strip_prefix('/') {
                if stack.pop() != Some(close) {
                    return Err(Issue::Malformed("mismatched_xml_tag"));
                }
            } else {
                let empty = tag.ends_with('/');
                let tag = tag.strip_suffix('/').unwrap_or(tag);
                let (name, attributes) =
                    tag.split_at(tag.find(char::is_whitespace).unwrap_or(tag.len()));
                if !xml_name(name) || !xml_attributes(attributes) {
                    return Err(Issue::Malformed("invalid_xml_tag"));
                }
                let local = name.rsplit(':').next().unwrap_or_default();
                if stack.is_empty() {
                    if saw_root || local != "MPD" {
                        return Err(Issue::Malformed("invalid_mpd_root"));
                    }
                    saw_root = true;
                }
                if !empty {
                    if stack.len() == 128 {
                        return Err(Issue::Unparsed("xml_depth_limit"));
                    }
                    stack.push(name);
                }
                match local {
                    "AdaptationSet" => adaptations += 1,
                    "Representation" => representations += 1,
                    "SegmentTemplate" => templates += 1,
                    "SegmentList" => lists += 1,
                    _ => (),
                }
            }
            input = &input[end + 1..];
        }
    };
    result.issue = parse().err();
    result.details = json!({
        "adaptation_set_count":adaptations, "representation_count":representations,
        "segment_template_count":templates, "segment_list_count":lists,
    });
    result
}

pub(super) fn json_summary(value: &Value, bytes: usize) -> Value {
    json_structure(value, bytes).finish("json", bytes)
}

fn json_structure(value: &Value, bytes: usize) -> Analysis {
    let kind = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    Analysis {
        parsed: bytes,
        details: json!({
            "root_kind":kind, "top_level_key_count":value.as_object().map(serde_json::Map::len),
            "array_length":value.as_array().map(Vec::len),
        }),
        ..Analysis::default()
    }
}

fn parse_json(bytes: &[u8]) -> Analysis {
    match serde_json::from_slice(text_prefix(bytes)) {
        Ok(value) => json_structure(&value, bytes.len()),
        Err(error) => Analysis {
            issue: Some(if error.is_eof() {
                Issue::Truncated("incomplete_json")
            } else {
                Issue::Malformed("invalid_json")
            }),
            ..Analysis::default()
        },
    }
}

fn wire_varint(input: &mut &[u8]) -> Result<u64, Issue> {
    // Reuse the UMP policy varint decoder. A tenth byte with bits other
    // than bit zero is overflow, even when it is the last byte available.
    let before = input.len();
    protobuf_varint(input).ok_or_else(|| {
        if before - input.len() == 10 {
            Issue::Malformed("protobuf_varint_overflow")
        } else {
            Issue::Truncated("incomplete_protobuf_varint")
        }
    })
}

fn wire_field(input: &mut &[u8], groups: &mut Vec<u64>) -> Result<(u64, usize), Issue> {
    let tag = wire_varint(input)?;
    let field = tag >> 3;
    let wire = (tag & 7) as usize;
    if !(1..=0x1fff_ffff).contains(&field) {
        return Err(Issue::Malformed("invalid_protobuf_field"));
    }
    let skip = match wire {
        0 => {
            wire_varint(input)?;
            0
        }
        1 => 8,
        2 => wire_varint(input)?,
        3 => {
            if groups.len() == 64 {
                return Err(Issue::Unparsed("protobuf_group_depth_limit"));
            }
            groups.push(field);
            0
        }
        4 if groups.pop() == Some(field) => 0,
        5 => 4,
        _ => return Err(Issue::Malformed("invalid_protobuf_wire_type_or_group")),
    };
    if skip > input.len() as u64 {
        return Err(Issue::Truncated("incomplete_protobuf_field"));
    }
    *input = &input[skip as usize..];
    Ok((field, wire))
}

fn protobuf(bytes: &[u8]) -> Analysis {
    let mut result = Analysis::default();
    let mut input = bytes;
    let mut groups = Vec::new();
    let mut field_counts = BTreeMap::<u64, [usize; 6]>::new();
    let mut wire_counts = [0; 6];
    let (mut count, mut omitted) = (0, 0);
    while !input.is_empty() {
        match wire_field(&mut input, &mut groups) {
            Ok((field, wire)) => {
                result.parsed = bytes.len() - input.len();
                wire_counts[wire] += 1;
                count += usize::from(wire != 4);
                if field_counts.len() < MAX_HISTOGRAM_FIELDS || field_counts.contains_key(&field) {
                    field_counts.entry(field).or_default()[wire] += 1;
                } else {
                    omitted += 1;
                }
            }
            Err(issue) => {
                result.issue = Some(issue);
                break;
            }
        }
    }
    if result.issue.is_none() && !groups.is_empty() {
        result.issue = Some(Issue::Truncated("unterminated_protobuf_group"));
    }
    result.unknown = Some(count);
    result.details = json!({
        "field_count":count, "wire_type_counts":wire_counts, "field_number_wire_type_counts":field_counts,
        "histogram_omitted_tags":omitted,
    });
    result
}
