use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionTier {
    Ask,
    Always,
    Full,
}

#[derive(Clone, Default, Debug)]
pub struct StopSignal(Arc<AtomicBool>);

impl StopSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn trigger(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn reset(&self) {
        self.0.store(false, Ordering::Release);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

// Lexical preflight only. Dynamic JS must still run behind isolated host permissions.
pub fn check_eval_js_allowed(tier: PermissionTier, script: &str) -> Result<(), String> {
    if tier != PermissionTier::Full {
        return Err("Full permission required".into());
    }
    let normalized: String = script.chars().filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase()).collect();
    if ["cookie", "localstorage", "sessionstorage", "indexeddb", "password",
        "credentials", "authorization", "checkout", "payment"]
        .iter().any(|term| normalized.contains(term))
    {
        return Err("Sensitive script denied".into());
    }
    Ok(())
}

pub fn is_sensitive_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else { return true };
    let Some(host) = parsed.host_str() else { return true };
    if host.split('.').any(|label| matches!(label, "accounts" | "login" | "auth" | "checkout" | "payment")) {
        return true;
    }
    let path = format!("p={}", parsed.path().replace('&', "%26"));
    let Some((_, decoded)) = url::form_urlencoded::parse(path.as_bytes()).next() else { return true };
    let path = decoded.to_ascii_lowercase();
    ["/login", "/signin", "/checkout", "/payment", "/oauth", "/2fa"]
        .iter().any(|prefix| path.contains(prefix))
}

pub fn redact_headers(headers: &Value) -> Value {
    fn secret(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        if lower == "x-goog-authuser" {
            return false;
        }
        matches!(
            lower.as_str(),
            "authorization" | "cookie" | "set-cookie" | "x-api-key" | "proxy-authorization"
        ) || ["token", "secret", "session", "api-key", "apikey", "credential", "datasync", "auth"]
            .iter()
            .any(|needle| lower.contains(needle))
    }
    match headers {
        Value::Object(map) => Value::Object(map.iter().filter(|(k, _)| !secret(k))
            .map(|(k, v)| (k.clone(), v.clone())).collect()),
        Value::Array(entries) => Value::Array(entries.iter()
            .filter(|e| e["name"].as_str().is_some_and(|name| !secret(name)))
            .cloned().collect()),
        _ => Value::Null,
    }
}
