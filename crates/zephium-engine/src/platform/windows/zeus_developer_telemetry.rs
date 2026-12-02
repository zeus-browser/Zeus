//! Fixed main-document probe for the explicitly authorized Zeus QA full mode.

use std::time::Instant;

use serde_json::{json, Value};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows_core::HSTRING;
use wry::WebViewExtWindows;

const MAX_REPLY_BYTES: usize = 48 * 1024;
const MAX_PATH_LENGTH: usize = 512;
// Work chrome embeds pretty JSON in a Work objective (8 KiB), alongside
// the tab context, numeric summary, and the person's diagnostic request.
const MAX_PRETTY_TELEMETRY_BYTES: usize = 5 * 1024;

const EXPRESSION: &str = r#"(() => {
    const finite = n => Number.isFinite(n) ? n : null;
    const ms = n => Number.isFinite(n) && n > 0 ? Math.round(n) : null;
    const nav = performance.getEntriesByType("navigation")[0];
    const media = [];
    const videos = document.getElementsByTagName("video");
    for (let i = 0; i < Math.min(videos.length, 4); i++) {
        const v = videos[i];
        const buffered = v.buffered;
        media.push({
            ready_state: v.readyState,
            network_state: v.networkState,
            current_time: finite(v.currentTime),
            duration: finite(v.duration),
            paused: v.paused,
            ended: v.ended,
            playback_rate: finite(v.playbackRate),
            error_code: v.error?.code ?? null,
            buffered_end: buffered.length ? finite(buffered.end(buffered.length - 1)) : null
        });
    }
    let youtube = null;
    try {
        const p = document.getElementById("movie_player");
        if (p) {
            let player_state = null;
            try {
                player_state = typeof p.getPlayerState === "function" ? finite(p.getPlayerState()) : null;
            } catch {}
            youtube = {
                ad_showing: p.classList.contains("ad-showing"),
                ad_interrupting: p.classList.contains("ad-interrupting"),
                player_state,
                zephium_marker: typeof navigator.userAgent === "string" && navigator.userAgent.includes("lactmilli")
            };
        }
    } catch {}
    const slow_resources = performance.getEntriesByType("resource").flatMap(entry => {
        try {
            const url = new URL(entry.name);
            if (url.protocol !== "https:" && url.protocol !== "http:") return [];
            return [{
                path: (url.origin + url.pathname).slice(0, 512),
                initiator: entry.initiatorType.slice(0, 32),
                duration_ms: finite(entry.duration),
                transfer_size: finite(entry.transferSize),
                status: entry.responseStatus > 0 ? entry.responseStatus : null
            }];
        } catch {
            return [];
        }
    });
    const byDuration = (a, b) => b.duration_ms - a.duration_ms;
    const failed = entry => entry.status >= 400;
    return {
        origin_path: (location.origin + location.pathname).slice(0, 512),
        title: document.title.slice(0, 120),
        navigation: {
            ttfb_ms: ms(nav?.responseStart),
            dom_interactive_ms: ms(nav?.domInteractive),
            dom_content_loaded_ms: ms(nav?.domContentLoadedEventEnd),
            load_event_ms: ms(nav?.loadEventEnd)
        },
        media,
        youtube,
        slow_resources: slow_resources
            .sort((a, b) => Number(failed(b)) - Number(failed(a)) || byDuration(a, b))
            .slice(0, 20)
            .sort(byDuration)
    };
})()"#;

// Rebuild a fixed shape before egress. The renderer reply is untrusted.
fn opt_u64(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(Value::as_u64)
}

fn opt_f64(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn origin_path(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let path = format!("{}{}", url.origin().ascii_serialization(), url.path());
    Some(path.chars().take(MAX_PATH_LENGTH).collect())
}

fn read_reply(reply: &str) -> Option<Value> {
    if reply.len() > MAX_REPLY_BYTES {
        return None;
    }
    let reply: Value = serde_json::from_str(reply).ok()?;
    if reply.get("exceptionDetails").is_some() || reply.get("error").is_some() {
        return None;
    }
    let raw = reply.pointer("/result/value")?;
    let origin = origin_path(raw.get("origin_path")?.as_str()?)?;
    let title: String = raw.get("title")?.as_str()?.chars().take(120).collect();
    let nav = raw.get("navigation")?;
    let navigation = json!({
        "ttfb_ms": opt_u64(nav, "ttfb_ms"),
        "dom_interactive_ms": opt_u64(nav, "dom_interactive_ms"),
        "dom_content_loaded_ms": opt_u64(nav, "dom_content_loaded_ms"),
        "load_event_ms": opt_u64(nav, "load_event_ms"),
    });
    let mut media = Vec::new();
    for item in raw.get("media")?.as_array()?.iter().take(4) {
        let ready_state = u8::try_from(item.get("ready_state")?.as_u64()?).ok()?;
        let network_state = u8::try_from(item.get("network_state")?.as_u64()?).ok()?;
        let paused = item.get("paused")?.as_bool()?;
        let ended = item.get("ended")?.as_bool()?;
        let error_code = item
            .get("error_code")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok());
        media.push(json!({
            "ready_state": ready_state,
            "network_state": network_state,
            "current_time": opt_f64(item, "current_time"),
            "duration": opt_f64(item, "duration"),
            "paused": paused,
            "ended": ended,
            "playback_rate": opt_f64(item, "playback_rate"),
            "error_code": error_code,
            "buffered_end": opt_f64(item, "buffered_end"),
        }));
    }
    let youtube = match raw.get("youtube") {
        Some(Value::Null) | None => Value::Null,
        Some(yt) => json!({
            "ad_showing": yt.get("ad_showing")?.as_bool()?,
            "ad_interrupting": yt.get("ad_interrupting")?.as_bool()?,
            "player_state": yt.get("player_state").and_then(Value::as_i64).and_then(|n| i32::try_from(n).ok()),
            "zephium_marker": yt.get("zephium_marker")?.as_bool()?,
        }),
    };
    let mut slow_resources = Vec::new();
    for entry in raw.get("slow_resources")?.as_array()?.iter().take(20) {
        let Some(path) = entry
            .get("path")
            .and_then(Value::as_str)
            .and_then(origin_path)
        else {
            continue;
        };
        let initiator: String = entry
            .get("initiator")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(32)
            .collect();
        let status = entry
            .get("status")
            .and_then(Value::as_u64)
            .and_then(|n| u16::try_from(n).ok());
        slow_resources.push(json!({
            "path": path,
            "initiator": initiator,
            "duration_ms": opt_f64(entry, "duration_ms"),
            "transfer_size": opt_u64(entry, "transfer_size"),
            "status": status,
        }));
    }
    loop {
        let telemetry = json!({
            "origin_path": origin,
            "title": title,
            "navigation": navigation,
            "media": media,
            "youtube": youtube,
            "slow_resources": slow_resources,
        });
        if serde_json::to_vec_pretty(&telemetry).ok()?.len() <= MAX_PRETTY_TELEMETRY_BYTES {
            return Some(telemetry);
        }
        slow_resources.pop()?;
    }
}

pub(crate) fn sample(
    view: &wry::WebView,
    deadline: Instant,
    done: impl FnOnce(Option<Value>) + Send + 'static,
) {
    let timeout = deadline
        .saturating_duration_since(Instant::now())
        .as_millis();
    if timeout == 0 {
        done(None);
        return;
    }
    let parameters = HSTRING::from(
        json!({
            "expression": EXPRESSION,
            "returnByValue": true,
            "awaitPromise": false,
            "silent": true,
            "timeout": timeout as u64
        })
        .to_string(),
    );
    let mut done = Some(done);
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, reply| {
            if let Some(done) = done.take() {
                let telemetry = if status.is_ok() && Instant::now() < deadline {
                    read_reply(&reply)
                } else {
                    None
                };
                done(telemetry);
            }
            Ok(())
        }));
    // SAFETY: dispatch uses an existing STA-bound WebView2 on the host thread.
    // Failed dispatch drops the completion and closes the caller's channel.
    let _ = unsafe {
        view.webview().CallDevToolsProtocolMethod(
            &HSTRING::from("Runtime.evaluate"),
            &parameters,
            &handler,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_is_shape_checked_redacted_and_bounded() {
        assert!(read_reply(r#"{"exceptionDetails":{},"result":{"value":{}}}"#).is_none());
        assert!(read_reply(r#"{"result":{"value":{"title":"incomplete"}}}"#).is_none());

        let resources = vec![
            json!({
                "path": format!("https://user:secret@example.test/{}?secret#secret", "x".repeat(480)),
                "initiator": "fetch",
                "duration_ms": 123.4,
                "transfer_size": 456,
                "status": 503,
                "unexpected": "secret"
            });
            21
        ];
        let reply = json!({"result": {"value": {
            "origin_path": "https://example.test/page?secret#secret",
            "title": "t".repeat(130),
            "navigation": {"ttfb_ms": 20},
            "media": [],
            "youtube": null,
            "slow_resources": resources
        }}});
        let telemetry = read_reply(&reply.to_string()).unwrap();
        assert_eq!(telemetry["origin_path"], "https://example.test/page");
        assert_eq!(telemetry["title"].as_str().unwrap().len(), 120);
        assert_eq!(telemetry["navigation"]["ttfb_ms"], 20);
        assert_eq!(telemetry["slow_resources"][0]["status"], 503);
        assert!(telemetry["slow_resources"].as_array().unwrap().len() < 20);
        assert!(serde_json::to_vec_pretty(&telemetry).unwrap().len() <= MAX_PRETTY_TELEMETRY_BYTES);
        assert!(!telemetry.to_string().contains("secret"));
    }
}
