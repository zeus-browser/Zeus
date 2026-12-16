//! Unified LLM provider client for Zeus Work — model catalog synced directly from V1
//! (`crates/zephium-agentic/src/provider_transport/lead/models.rs`).
//! Keys cross this boundary only inbound and are never returned to the UI.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, Serialize)]
pub struct ProviderStatus {
    pub id: &'static str,
    pub label: &'static str,
    pub configured: bool,
    pub auth_kind: &'static str,
    pub models: &'static [&'static str],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatReply {
    pub provider: String,
    pub model: String,
    pub content: String,
}

pub fn chatgpt_oauth_token() -> Option<String> {
    let home = std::env::var_os("USERPROFILE")?;
    let path = PathBuf::from(home).join(".codex").join("auth.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let parsed: Value = serde_json::from_str(&raw).ok()?;
    parsed
        .pointer("/tokens/access_token")
        .or_else(|| parsed.get("OPENAI_API_KEY"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

pub fn provider_catalog(has_key: impl Fn(&str) -> bool) -> Vec<ProviderStatus> {
    vec![
        ProviderStatus {
            id: "chatgpt_oauth",
            label: "ChatGPT ログイン (Codex)",
            configured: chatgpt_oauth_token().is_some(),
            auth_kind: "oauth",
            models: &[
                "gpt-6.3-astra",
                "gpt-6.1-sol",
                "gpt-6-luna",
                "gpt-6-astra",
                "gpt-5.6-terra",
            ],
        },
        ProviderStatus {
            id: "openai",
            label: "OpenAI",
            configured: has_key("openai"),
            auth_kind: "api_key",
            models: &[
                "gpt-6.1-sol",
                "gpt-6-luna",
                "gpt-6-sol",
                "gpt-6-astra",
                "gpt-5.6-terra",
            ],
        },
        ProviderStatus {
            id: "anthropic",
            label: "Anthropic (Claude)",
            configured: has_key("anthropic"),
            auth_kind: "api_key",
            models: &[
                "claude-opus-5-5",
                "claude-sonnet-5-5",
                "claude-haiku-4-5-20251001",
                "claude-fable-5-1",
            ],
        },
        ProviderStatus {
            id: "gemini",
            label: "Google (Gemini)",
            configured: has_key("gemini"),
            auth_kind: "api_key",
            models: &[
                "gemini-3.1-pro-preview",
                "gemini-3.8-flash",
                "gemini-3.5-flash-lite",
            ],
        },
        ProviderStatus {
            id: "deepseek",
            label: "DeepSeek",
            configured: has_key("deepseek"),
            auth_kind: "api_key",
            models: &["deepseek-v4-pro", "deepseek-flash"],
        },
        ProviderStatus {
            id: "xai",
            label: "xAI (Grok)",
            configured: has_key("xai"),
            auth_kind: "api_key",
            models: &["grok-4.7", "grok-4.3"],
        },
        ProviderStatus {
            id: "mistral",
            label: "Mistral",
            configured: has_key("mistral"),
            auth_kind: "api_key",
            models: &[
                "mistral-medium-3-5",
                "mistral-large-4",
                "mistral-small-2603",
            ],
        },
        ProviderStatus {
            id: "groq",
            label: "Groq",
            configured: has_key("groq"),
            auth_kind: "api_key",
            models: &[
                "openai/gpt-oss-120b",
                "openai/gpt-oss-20b",
                "qwen/qwen3.8-27b",
            ],
        },
        ProviderStatus {
            id: "cerebras",
            label: "Cerebras",
            configured: has_key("cerebras"),
            auth_kind: "api_key",
            models: &["gpt-oss-120b"],
        },
        ProviderStatus {
            id: "openrouter",
            label: "OpenRouter",
            configured: has_key("openrouter"),
            auth_kind: "api_key",
            models: &[
                "openai/gpt-6.1-sol",
                "anthropic/claude-opus-5-5",
                "google/gemini-3.1-pro-preview",
            ],
        },
    ]
}

pub async fn complete(
    provider: &str,
    model: &str,
    api_key: Option<String>,
    system_prompt: &str,
    messages: Vec<ChatMessage>,
) -> Result<ChatReply, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    let token = match provider {
        "chatgpt_oauth" => chatgpt_oauth_token().ok_or(
            "ChatGPT OAuth トークンが見つかりません（Codex でログインするか API キーを設定してください）",
        )?,
        _ => api_key
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| format!("{provider} の API キーが未設定です"))?,
    };

    let content = match provider {
        "openai"
        | "chatgpt_oauth"
        | "deepseek"
        | "xai"
        | "mistral"
        | "groq"
        | "cerebras"
        | "openrouter" => {
            let endpoint = match provider {
                "deepseek" => "https://api.deepseek.com/v1/chat/completions",
                "xai" => "https://api.x.ai/v1/chat/completions",
                "mistral" => "https://api.mistral.ai/v1/chat/completions",
                "groq" => "https://api.groq.com/openai/v1/chat/completions",
                "cerebras" => "https://api.cerebras.ai/v1/chat/completions",
                "openrouter" => "https://openrouter.ai/api/v1/chat/completions",
                _ => "https://api.openai.com/v1/chat/completions",
            };
            let mut body_msgs = vec![json!({"role": "system", "content": system_prompt})];
            for m in messages {
                body_msgs.push(json!({"role": m.role, "content": m.content}));
            }
            let resp = client
                .post(endpoint)
                .bearer_auth(&token)
                .json(&json!({ "model": model, "messages": body_msgs }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            if !status.is_success() {
                return Err(format!(
                    "Provider error ({status}): {}",
                    val.pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or("request failed")
                ));
            }
            val.pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        }
        "anthropic" => {
            let body_msgs: Vec<Value> = messages
                .into_iter()
                .map(|m| {
                    json!({
                        "role": if m.role == "assistant" { "assistant" } else { "user" },
                        "content": m.content
                    })
                })
                .collect();
            let resp = client
                .post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", &token)
                .header("anthropic-version", "2023-06-01")
                .json(&json!({
                    "model": model,
                    "max_tokens": 2048,
                    "system": system_prompt,
                    "messages": body_msgs
                }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            if !status.is_success() {
                return Err(format!(
                    "Anthropic error ({status}): {}",
                    val.pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or("request failed")
                ));
            }
            val.pointer("/content/0/text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        }
        "gemini" => {
            let endpoint = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={token}"
            );
            let contents: Vec<Value> = messages
                .into_iter()
                .map(|m| {
                    json!({
                        "role": if m.role == "assistant" { "model" } else { "user" },
                        "parts": [{"text": m.content}]
                    })
                })
                .collect();
            let resp = client
                .post(endpoint)
                .json(&json!({
                    "systemInstruction": { "parts": [{"text": system_prompt}] },
                    "contents": contents
                }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            let val: Value = resp.json().await.map_err(|e| e.to_string())?;
            if !status.is_success() {
                return Err(format!(
                    "Gemini error ({status}): {}",
                    val.pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or("request failed")
                ));
            }
            val.pointer("/candidates/0/content/parts/0/text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        }
        other => return Err(format!("Unsupported provider: {other}")),
    };

    Ok(ChatReply {
        provider: provider.to_owned(),
        model: model.to_owned(),
        content,
    })
}
