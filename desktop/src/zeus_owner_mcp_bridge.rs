//! Owner-only, localhost-only internal bridge for local MCP forwarding.
//! Compiled strictly behind `zeus-native-qa` + `work-product` on Windows so
//! public Release builds never include it, while future owner-only builds can
//! enable the same module cleanly.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::work_product::WorkProductState;
use super::zeus_model_developer_tools::{execute_owner_bridge_tool, owner_bridge_tool_catalog};

const BRIDGE_VERSION: u32 = 2;
const MAX_REQUEST_HEADERS_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 512 * 1024;
const DISCOVERY_FILE_NAME: &str = "owner-mcp-bridge.json";

pub(crate) struct OwnerMcpBridgeHandle {
    state: Mutex<Option<RunningBridge>>,
}

struct RunningBridge {
    task: tauri::async_runtime::JoinHandle<()>,
    discovery_path: PathBuf,
    pid: u32,
}

impl OwnerMcpBridgeHandle {
    fn shutdown(&self) {
        let running = self.state.lock().ok().and_then(|mut slot| slot.take());
        if let Some(running) = running {
            running.task.abort();
            cleanup_discovery_file(&running.discovery_path, running.pid);
        }
    }
}

pub(crate) fn start(app: AppHandle) -> OwnerMcpBridgeHandle {
    let handle = OwnerMcpBridgeHandle {
        state: Mutex::new(None),
    };
    let Some(discovery_path) = default_discovery_path() else {
        return handle;
    };
    let Ok(token) = generate_bearer_token() else {
        return handle;
    };
    let pid = std::process::id();
    let app_for_task = app.clone();
    let path_for_task = discovery_path.clone();
    let token_arc = Arc::new(token);
    let task = tauri::async_runtime::spawn(async move {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)).await else {
            return;
        };
        let Ok(local_addr) = listener.local_addr() else {
            return;
        };
        if write_discovery_file(&path_for_task, local_addr.port(), &token_arc, pid).is_err() {
            return;
        }
        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                break;
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let app = app_for_task.clone();
            let token = token_arc.clone();
            tauri::async_runtime::spawn(async move {
                handle_connection(stream, app, token).await;
            });
        }
    });
    if let Ok(mut slot) = handle.state.lock() {
        *slot = Some(RunningBridge {
            task,
            discovery_path,
            pid,
        });
    }
    handle
}

pub(crate) fn shutdown(app: &AppHandle) {
    if let Some(bridge) = app.try_state::<OwnerMcpBridgeHandle>() {
        bridge.shutdown();
    }
}

fn default_discovery_path() -> Option<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local_app_data)
            .join("Zeus")
            .join(DISCOVERY_FILE_NAME),
    )
}

fn generate_bearer_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn authorize_bearer(header_value: Option<&str>, expected_token: &str) -> bool {
    let Some(raw) = header_value else {
        return false;
    };
    let Some(provided) = raw.strip_prefix("Bearer ") else {
        return false;
    };
    constant_time_eq(provided.as_bytes(), expected_token.as_bytes())
}

fn write_discovery_file(path: &Path, port: u16, token: &str, pid: u32) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let payload = json!({
        "port": port,
        "token": token,
        "pid": pid,
        "version": BRIDGE_VERSION,
    });
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, payload.to_string())?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn cleanup_discovery_file(path: &Path, expected_pid: u32) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    if parsed.get("pid").and_then(Value::as_u64) == Some(u64::from(expected_pid)) {
        let _ = std::fs::remove_file(path);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ParsedRequest {
    Health,
    Tools,
    Tool { name: String, arguments: Value },
}

#[derive(Debug, PartialEq, Eq)]
struct HttpRejection {
    status: u16,
    reason: &'static str,
    message: &'static str,
}

fn parse_http_request(raw: &[u8], expected_token: &str) -> Result<ParsedRequest, HttpRejection> {
    let Some(header_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(HttpRejection {
            status: 400,
            reason: "Bad Request",
            message: "Malformed HTTP headers",
        });
    };
    let header_str = std::str::from_utf8(&raw[..header_end]).map_err(|_| HttpRejection {
        status: 400,
        reason: "Bad Request",
        message: "Non-UTF8 HTTP headers",
    })?;
    let mut lines = header_str.split("\r\n");
    let request_line = lines.next().ok_or(HttpRejection {
        status: 400,
        reason: "Bad Request",
        message: "Missing request line",
    })?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut auth_header: Option<&str> = None;
    let mut content_length: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("authorization") {
                auth_header = Some(val);
            } else if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse::<usize>().map_err(|_| HttpRejection {
                    status: 400,
                    reason: "Bad Request",
                    message: "Invalid Content-Length",
                })?;
                if content_length > MAX_BODY_BYTES {
                    return Err(HttpRejection {
                        status: 413,
                        reason: "Payload Too Large",
                        message: "Request body exceeds 512 KiB limit",
                    });
                }
            }
        }
    }

    if !authorize_bearer(auth_header, expected_token) {
        return Err(HttpRejection {
            status: 401,
            reason: "Unauthorized",
            message: "Missing or invalid Bearer token",
        });
    }

    match (method, path) {
        ("GET", "/health") => Ok(ParsedRequest::Health),
        ("GET", "/tools") => Ok(ParsedRequest::Tools),
        ("POST", "/tool") => {
            let body = &raw[header_end + 4..];
            if body.len() > MAX_BODY_BYTES {
                return Err(HttpRejection {
                    status: 413,
                    reason: "Payload Too Large",
                    message: "Request body exceeds 512 KiB limit",
                });
            }
            let slice = if content_length > 0 && content_length <= body.len() {
                &body[..content_length]
            } else {
                body
            };
            let parsed: Value = serde_json::from_slice(slice).map_err(|_| HttpRejection {
                status: 400,
                reason: "Bad Request",
                message: "Invalid JSON body",
            })?;
            let name = parsed
                .get("name")
                .and_then(Value::as_str)
                .ok_or(HttpRejection {
                    status: 400,
                    reason: "Bad Request",
                    message: "Missing tool name",
                })?
                .to_owned();
            let arguments = parsed
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if !arguments.is_object() {
                return Err(HttpRejection {
                    status: 400,
                    reason: "Bad Request",
                    message: "Tool arguments must be an object",
                });
            }
            Ok(ParsedRequest::Tool { name, arguments })
        }
        (_, "/health" | "/tool" | "/tools") => Err(HttpRejection {
            status: 405,
            reason: "Method Not Allowed",
            message: "Unsupported HTTP method",
        }),
        _ => Err(HttpRejection {
            status: 404,
            reason: "Not Found",
            message: "Unknown bridge endpoint",
        }),
    }
}

async fn write_json_response(stream: &mut TcpStream, status: u16, reason: &str, body: &Value) {
    let payload = body.to_string();
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        payload.len(),
        payload
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn read_http_message(stream: &mut TcpStream) -> Result<Vec<u8>, HttpRejection> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut expected_total: Option<usize> = None;

    loop {
        let read = stream.read(&mut chunk).await.map_err(|_| HttpRejection {
            status: 400,
            reason: "Bad Request",
            message: "Failed reading request",
        })?;
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..read]);
        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos);
                let header_str = std::str::from_utf8(&buf[..pos]).unwrap_or("");
                let mut content_len = 0usize;
                for line in header_str.split("\r\n").skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            if let Ok(len) = v.trim().parse::<usize>() {
                                if len > MAX_BODY_BYTES {
                                    return Err(HttpRejection {
                                        status: 413,
                                        reason: "Payload Too Large",
                                        message: "Request body exceeds 512 KiB limit",
                                    });
                                }
                                content_len = len;
                            }
                        }
                    }
                }
                expected_total = Some(pos + 4 + content_len);
            } else if buf.len() > MAX_REQUEST_HEADERS_BYTES {
                return Err(HttpRejection {
                    status: 431,
                    reason: "Request Header Fields Too Large",
                    message: "HTTP headers too large",
                });
            }
        }
        if let Some(total) = expected_total {
            if buf.len() >= total {
                break;
            }
        }
        if buf.len() > MAX_REQUEST_HEADERS_BYTES + MAX_BODY_BYTES {
            return Err(HttpRejection {
                status: 413,
                reason: "Payload Too Large",
                message: "Request body exceeds 512 KiB limit",
            });
        }
    }
    Ok(buf)
}

pub(super) fn catalog_hash(tools: &[Value]) -> String {
    let encoded = serde_json::to_vec(tools).expect("JSON values are serializable");
    let hash = encoded
        .into_iter()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    format!("{hash:016x}")
}

async fn handle_connection(mut stream: TcpStream, app: AppHandle, expected_token: Arc<String>) {
    let raw = match tokio::time::timeout(
        std::time::Duration::from_secs(10),
        read_http_message(&mut stream),
    )
    .await
    {
        Ok(Ok(data)) => data,
        Ok(Err(rej)) => {
            write_json_response(
                &mut stream,
                rej.status,
                rej.reason,
                &json!({"ok": false, "error": rej.message}),
            )
            .await;
            return;
        }
        Err(_) => {
            write_json_response(
                &mut stream,
                408,
                "Request Timeout",
                &json!({"ok": false, "error": "Request timed out"}),
            )
            .await;
            return;
        }
    };
    let parsed = match parse_http_request(&raw, &expected_token) {
        Ok(req) => req,
        Err(rej) => {
            write_json_response(
                &mut stream,
                rej.status,
                rej.reason,
                &json!({"ok": false, "error": rej.message}),
            )
            .await;
            return;
        }
    };
    match parsed {
        ParsedRequest::Health | ParsedRequest::Tools => {
            let (diag, control, ops, tools) = app
                .try_state::<WorkProductState>()
                .map(|work| {
                    (
                        work.native_diagnostic_preference(),
                        work.developer_control.enabled(),
                        work.operations.native_developer_operations_available(),
                        owner_bridge_tool_catalog(&work),
                    )
                })
                .unwrap_or_else(|| ("unavailable", false, false, Vec::new()));
            let hash = catalog_hash(&tools);
            let payload = if parsed == ParsedRequest::Tools {
                json!({
                    "ok": true, "api_version": BRIDGE_VERSION, "catalog_hash": hash,
                    "permissions": {
                        "native_diagnostics": diag, "native_control": control,
                        "operations_available": ops
                    },
                    "tools": tools
                })
            } else {
                json!({
                    "ok": true, "api_version": BRIDGE_VERSION, "catalog_hash": hash,
                    "pid": std::process::id(), "version": BRIDGE_VERSION,
                    "native_diagnostics": diag, "native_control": control, "operations_available": ops
                })
            };
            write_json_response(&mut stream, 200, "OK", &payload).await;
        }
        ParsedRequest::Tool { name, arguments } => {
            let result = execute_owner_bridge_tool(&app, &name, arguments).await;
            match result {
                Ok(output) => {
                    write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        &json!({"ok": true, "output": output}),
                    )
                    .await;
                }
                Err(error) => {
                    write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        &json!({"ok": false, "output": error}),
                    )
                    .await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_token_validation_is_strict() {
        let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert!(authorize_bearer(Some(&format!("Bearer {token}")), token));
        assert!(!authorize_bearer(None, token));
        assert!(!authorize_bearer(Some(token), token));
        assert!(!authorize_bearer(Some("Bearer short"), token));
        assert!(!authorize_bearer(
            Some("Bearer 1123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"),
            token
        ));
    }

    #[test]
    fn http_parser_enforces_auth_paths_methods_and_size_limit() {
        let token = "abcdef0123456789abcdef0123456789";
        let health = format!(
            "GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\n\r\n"
        );
        assert_eq!(
            parse_http_request(health.as_bytes(), token),
            Ok(ParsedRequest::Health)
        );

        let unauth = b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        assert_eq!(parse_http_request(unauth, token).unwrap_err().status, 401);

        let unknown = format!("GET /unknown HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n");
        assert_eq!(
            parse_http_request(unknown.as_bytes(), token)
                .unwrap_err()
                .status,
            404
        );

        let wrong_method = format!("GET /tool HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n");
        assert_eq!(
            parse_http_request(wrong_method.as_bytes(), token)
                .unwrap_err()
                .status,
            405
        );

        let oversized = format!(
            "POST /tool HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{{}}",
            MAX_BODY_BYTES + 1
        );
        assert_eq!(
            parse_http_request(oversized.as_bytes(), token)
                .unwrap_err()
                .status,
            413
        );

        let bad_json = format!("POST /tool HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 4\r\n\r\n{{bad");
        assert_eq!(
            parse_http_request(bad_json.as_bytes(), token)
                .unwrap_err()
                .status,
            400
        );

        let valid_tool = format!(
            "POST /tool HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 48\r\n\r\n{{\"name\":\"zeus_page_action\",\"arguments\":{{\"a\":1}}}}"
        );
        assert_eq!(
            parse_http_request(valid_tool.as_bytes(), token),
            Ok(ParsedRequest::Tool {
                name: "zeus_page_action".into(),
                arguments: json!({"a": 1})
            })
        );
    }

    #[test]
    fn tools_route_requires_bearer_and_get() {
        let parse = |method, auth| {
            let raw = format!("{method} /tools HTTP/1.1\r\nAuthorization: Bearer {auth}\r\n\r\n");
            parse_http_request(raw.as_bytes(), "owner")
        };
        assert_eq!(parse("GET", "owner"), Ok(ParsedRequest::Tools));
        assert_eq!(parse("GET", "other").unwrap_err().status, 401);
        assert_eq!(parse("POST", "owner").unwrap_err().status, 405);
    }

    #[test]
    fn catalog_hash_is_deterministic_and_tracks_schema_changes() {
        assert_eq!(catalog_hash(&[]), "09612b07b5ecb5a5");
        let first = vec![json!({"name":"demo","inputSchema":{"type":"object","properties":{}}})];
        let same = vec![json!({"inputSchema":{"properties":{},"type":"object"},"name":"demo"})];
        assert_eq!(catalog_hash(&first), catalog_hash(&same));
        assert_ne!(
            catalog_hash(&first),
            catalog_hash(&[json!({"name":"other"})])
        );
    }

    #[test]
    fn discovery_file_cleanup_is_pid_guarded() {
        let dir = std::env::temp_dir().join(format!("zeus-mcp-bridge-test-{}", std::process::id()));
        let path = dir.join(DISCOVERY_FILE_NAME);
        write_discovery_file(&path, 54321, "token123", 4242).unwrap();
        assert!(path.exists());

        cleanup_discovery_file(&path, 9999);
        assert!(path.exists());

        cleanup_discovery_file(&path, 4242);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
