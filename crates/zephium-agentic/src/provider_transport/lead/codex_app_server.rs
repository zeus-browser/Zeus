//! Local Codex CLI v2 stdio transport. Each call owns one ephemeral thread
//! and one process. Work retains tool execution and conversation history.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio::time::timeout;
use zephium_core::work::model::{
    WorkModelClient, WorkModelError, WorkModelEvent, WorkModelFuture, WorkModelMessage,
    WorkModelOutcome, WorkModelPart, WorkModelRequest, WorkModelStop, WorkModelToolCall,
    WorkModelToolChoice, WorkModelUsage,
};

use super::{MAX_TEXT_BYTES, MAX_TOOL_ARGUMENT_BYTES};

const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_SESSION_BYTES: usize = 16 * 1024 * 1024;
const MAX_MODELS: usize = 512;
const MAX_EARLY_FRAMES: usize = 64;
const CALL_TIMEOUT: Duration = Duration::from_secs(180);
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(5);
type ChildTransport =
    CodexAppServerTransport<tokio::process::ChildStdout, tokio::process::ChildStdin>;

/// A local app-server client using the CLI's managed ChatGPT sign-in.
#[derive(Default)]
pub struct CodexAppServerClient {
    binary: Option<PathBuf>,
}

impl CodexAppServerClient {
    /// Resolve the installed Codex executable from absolute PATH entries.
    pub fn new() -> Self {
        Self::default()
    }

    /// Use an explicitly trusted absolute executable path or npm shim path.
    pub fn with_binary(binary: PathBuf) -> Self {
        Self {
            binary: Some(binary),
        }
    }

    /// Check account state without refreshing credentials or listing models.
    /// None means the CLI could not be started.
    pub async fn chatgpt_account_status(&self) -> Result<Option<bool>, WorkModelError> {
        let Ok((_child, mut transport)) = self.connect() else {
            return Ok(None);
        };
        timeout(PROBE_TIMEOUT, async {
            transport.initialize().await?;
            Ok(Some(transport.account().await? == AccountState::ChatGpt))
        })
        .await
        .map_err(|_| WorkModelError::Network)?
    }

    /// Start the CLI-managed browser flow, unless ChatGPT is already signed in.
    pub async fn start_chatgpt_login(
        &self,
    ) -> Result<Option<(String, CodexChatGptLogin)>, WorkModelError> {
        let (child, mut transport) = self.connect()?;
        let login = timeout(PROBE_TIMEOUT, transport.start_chatgpt_login())
            .await
            .map_err(|_| WorkModelError::Network)??;
        Ok(login.map(|(auth_url, login_id)| {
            (
                auth_url,
                CodexChatGptLogin {
                    _child: child,
                    transport,
                    login_id,
                },
            )
        }))
    }

    fn connect(&self) -> Result<(Child, ChildTransport), WorkModelError> {
        let binary = resolve_binary(self.binary.as_deref()).ok_or(WorkModelError::Network)?;
        let mut command = Command::new(binary);
        command
            .args([
                "app-server",
                "--listen",
                "stdio://",
                "-c",
                "forced_login_method=chatgpt",
                "-c",
                "model_provider=openai",
                "-c",
                "web_search=disabled",
                "-c",
                "features.apps=false",
                "-c",
                "features.apply_patch_freeform=false",
                "-c",
                "features.view_image=false",
                "--disable",
                "shell_tool",
                "--disable",
                "shell_snapshot",
                "--disable",
                "hooks",
                "--disable",
                "plugins",
                "--disable",
                "remote_plugin",
                "--disable",
                "multi_agent_v2",
            ])
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .env_remove("OPENAI_BASE_URL")
            .current_dir(std::env::temp_dir())
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command.spawn().map_err(|_| WorkModelError::Network)?;
        let reader = child.stdout.take().ok_or(WorkModelError::Network)?;
        let writer = child.stdin.take().ok_or(WorkModelError::Network)?;
        Ok((child, CodexAppServerTransport::new(reader, writer)))
    }
}

/// Owns the child serving the loopback OAuth callback for a single attempt.
pub struct CodexChatGptLogin {
    _child: Child,
    transport: ChildTransport,
    login_id: String,
}

impl CodexChatGptLogin {
    /// Wait for completion or cancel this attempt in the same app-server.
    pub async fn finish(mut self, cancel: oneshot::Receiver<()>) -> Result<bool, WorkModelError> {
        self.transport.finish_login(&self.login_id, cancel).await
    }
}

impl WorkModelClient for CodexAppServerClient {
    fn call<'a>(
        &'a self,
        request: WorkModelRequest,
        events: &'a (dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> WorkModelFuture<'a> {
        Box::pin(async move {
            let prepared = PreparedTurn::new(&request)?;
            let (_child, mut transport) = self.connect()?;
            timeout(CALL_TIMEOUT, transport.call(&request, prepared, events))
                .await
                .map_err(|_| WorkModelError::Network)?
        })
    }
}

/// Local app-server readiness. `signed_in` requires a ChatGPT account.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct CodexAppServerStatus {
    /// The local app-server answered the readiness probe.
    pub available: bool,
    /// The CLI is using a ChatGPT account.
    pub signed_in: bool,
    /// Model names accepted by `thread/start`, in catalog order.
    pub models: Vec<String>,
}

/// Probe the local CLI without starting a thread or proactively refreshing
/// auth. The CLI may fetch its model catalog using the existing session.
pub async fn probe_codex_app_server_status(
    client: &CodexAppServerClient,
) -> Result<CodexAppServerStatus, WorkModelError> {
    let Ok((_child, mut transport)) = client.connect() else {
        return Ok(CodexAppServerStatus::default());
    };
    timeout(PROBE_TIMEOUT, transport.probe())
        .await
        .map_err(|_| WorkModelError::Network)?
}

fn resolve_binary(override_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = override_path {
        return native_binary(path);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| {
            #[cfg(windows)]
            {
                native_binary(&dir.join("codex.exe"))
                    .or_else(|| native_binary(&dir.join("codex.cmd")))
            }
            #[cfg(not(windows))]
            native_binary(&dir.join("codex"))
        })
}

fn native_binary(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    #[cfg(windows)]
    {
        // Resolve the npm shim to the actual child. A cmd/node wrapper could
        // outlive kill_on_drop and leaves an extra command interpreter in play.
        let extension = path.extension()?.to_str()?;
        if extension.eq_ignore_ascii_case("cmd") {
            let modules = path.parent()?.join("node_modules");
            let arch = if cfg!(target_arch = "aarch64") {
                "arm64"
            } else {
                "x64"
            };
            let vendor = PathBuf::from("vendor")
                .join(format!("{}-pc-windows-msvc", std::env::consts::ARCH))
                .join("bin/codex.exe");
            let platform = format!("@openai/codex-win32-{arch}");
            let package = modules.join("@openai/codex");
            return [
                package.join("node_modules").join(&platform).join(&vendor),
                modules.join(platform).join(&vendor),
                package.join(vendor),
            ]
            .into_iter()
            .find(|candidate| candidate.is_file());
        }
        if !extension.eq_ignore_ascii_case("exe") {
            return None;
        }
    }
    #[cfg(target_os = "macos")]
    {
        // npm links bin/codex.js into PATH. Bypass Node for the same reason
        // as on Windows. Homebrew's native symlink resolves directly.
        let real = path.canonicalize().ok()?;
        if real.extension().is_some_and(|ext| ext == "js") {
            let package = real.parent()?.parent()?;
            let arch = if cfg!(target_arch = "aarch64") {
                "arm64"
            } else {
                "x64"
            };
            let vendor = PathBuf::from("vendor")
                .join(format!("{}-apple-darwin", std::env::consts::ARCH))
                .join("bin/codex");
            let platform = format!("codex-darwin-{arch}");
            return [
                package
                    .join("node_modules/@openai")
                    .join(&platform)
                    .join(&vendor),
                package.parent()?.join(platform).join(&vendor),
                package.join(vendor),
            ]
            .into_iter()
            .find(|candidate| candidate.is_file());
        }
    }
    Some(path.to_owned())
}

struct PreparedTurn {
    instructions: String,
    history: String,
    tools: Vec<Value>,
}

impl PreparedTurn {
    fn new(request: &WorkModelRequest) -> Result<Self, WorkModelError> {
        if request.model.model.is_empty()
            || request.native_search
            || request.tool_choice != WorkModelToolChoice::Auto
        {
            return Err(WorkModelError::BadRequest);
        }
        let instructions = request
            .system
            .iter()
            .map(|block| block.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut history = Vec::new();
        for message in &request.messages {
            let (role, parts) = match message {
                WorkModelMessage::User(parts) => ("user", parts),
                WorkModelMessage::Assistant(parts) => ("assistant", parts),
                WorkModelMessage::ToolResults(results) => {
                    history.push(
                        json!({"role":"tool","results":results.iter().map(|result| json!({
                        "call":result.call, "content":result.content, "isError":result.is_error
                    })).collect::<Vec<_>>()}),
                    );
                    continue;
                }
            };
            let mut content = Vec::new();
            for part in parts {
                content.push(match part {
                    WorkModelPart::Text(text) => json!({"type":"text","text":text}),
                    WorkModelPart::ToolCall(call) if role == "assistant" =>
                        json!({"type":"toolCall","id":call.id,"name":call.name,"arguments":call.arguments}),
                    _ => return Err(WorkModelError::BadRequest),
                });
            }
            history.push(json!({"role":role,"content":content}));
        }
        let history = serde_json::to_string(&history).map_err(|_| WorkModelError::BadRequest)?;
        let tools = request.tools.iter().map(|tool| json!({
            "type":"function", "name":tool.name, "description":tool.description, "inputSchema":tool.schema
        })).collect();
        Ok(Self {
            instructions,
            history,
            tools,
        })
    }
}

struct CodexAppServerTransport<R, W> {
    reader: BufReader<R>,
    writer: W,
    partial_line: Vec<u8>,
    bytes_left: usize,
    next_id: u64,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> CodexAppServerTransport<R, W> {
    fn new(reader: R, writer: W) -> Self {
        Self {
            reader: BufReader::new(reader),
            writer,
            partial_line: Vec::new(),
            bytes_left: MAX_SESSION_BYTES,
            next_id: 0,
        }
    }

    async fn send(&mut self, message: Value) -> Result<(), WorkModelError> {
        let mut line = serde_json::to_vec(&message).map_err(|_| WorkModelError::BadRequest)?;
        if line.len() >= MAX_LINE_BYTES {
            return Err(WorkModelError::BadRequest);
        }
        line.push(b'\n');
        self.writer
            .write_all(&line)
            .await
            .map_err(|_| WorkModelError::Network)?;
        self.writer
            .flush()
            .await
            .map_err(|_| WorkModelError::Network)
    }

    async fn read(&mut self) -> Result<Value, WorkModelError> {
        // Keep partial input if cancellation interrupts an in-flight read.
        loop {
            let buffer = self
                .reader
                .fill_buf()
                .await
                .map_err(|_| WorkModelError::Network)?;
            let end = buffer.iter().position(|&byte| byte == b'\n');
            let count = end.map_or(buffer.len(), |index| index + 1);
            if count == 0
                || count > self.bytes_left
                || self.partial_line.len() + count > MAX_LINE_BYTES
            {
                return Err(WorkModelError::Protocol);
            }
            self.partial_line.extend_from_slice(&buffer[..count]);
            self.bytes_left -= count;
            self.reader.consume(count);
            if end.is_some() {
                break;
            }
        }
        let frame = serde_json::from_slice::<Value>(&self.partial_line);
        self.partial_line.clear();
        let frame = frame.map_err(|_| WorkModelError::Protocol)?;
        if !frame.is_object() || frame.get("jsonrpc").is_some_and(|version| version != "2.0") {
            return Err(WorkModelError::Protocol);
        }
        if let Some(id) = frame.get("id") {
            if !id.is_string() && id.as_i64().is_none() {
                return Err(WorkModelError::Protocol);
            }
        }
        if frame.get("method").is_some() {
            required_str(&frame["method"])?;
            if frame.get("result").is_some() || frame.get("error").is_some() {
                return Err(WorkModelError::Protocol);
            }
        } else if frame.get("id").is_none()
            || frame.get("result").is_some() == frame.get("error").is_some()
        {
            return Err(WorkModelError::Protocol);
        }
        Ok(frame)
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<u64, WorkModelError> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"id":id,"method":method,"params":params}))
            .await?;
        Ok(id)
    }

    async fn rpc(&mut self, method: &str, params: Value) -> Result<Value, WorkModelError> {
        let id = self.request(method, params).await?;
        self.wait_response(id, None).await
    }

    async fn wait_response(
        &mut self,
        id: u64,
        mut early: Option<(&str, &mut Vec<Value>)>,
    ) -> Result<Value, WorkModelError> {
        loop {
            let frame = self.read().await?;
            let Some(method) = frame["method"].as_str() else {
                return response(frame, id);
            };
            // Core starts the turn before the RPC handler sends its response.
            // Retain early frames, then match them against the returned turn ID.
            if let Some((thread_id, frames)) = early.as_mut() {
                if frame["params"]["threadId"] == *thread_id
                    && (frame.get("id").is_none() || method == "item/tool/call")
                {
                    if frames.len() == MAX_EARLY_FRAMES {
                        return Err(WorkModelError::Protocol);
                    }
                    frames.push(frame);
                    continue;
                }
            }
            if let Some(id) = frame.get("id") {
                self.decline(method, id).await?;
            }
        }
    }

    async fn decline(&mut self, method: &str, id: &Value) -> Result<(), WorkModelError> {
        let result = match method {
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                json!({"decision":"decline"})
            }
            "applyPatchApproval" | "execCommandApproval" => {
                json!({"decision":{"denied":{"rejection":"Zeus Work does not grant local tool permissions."}}})
            }
            "item/permissions/requestApproval" => json!({"permissions":{},"scope":"turn"}),
            "item/tool/requestUserInput" => json!({"answers":{}}),
            "mcpServer/elicitation/request" => json!({"action":"decline"}),
            "item/tool/call" => json!({"success":false,"contentItems":[]}),
            _ => {
                return self
                    .send(json!({
                        "id":id, "error":{"code":-32601,"message":"Unsupported server request"}
                    }))
                    .await
            }
        };
        self.send(json!({"id":id,"result":result})).await
    }

    async fn initialize(&mut self) -> Result<(), WorkModelError> {
        let result = self
            .rpc(
                "initialize",
                json!({
                    "clientInfo":{"name":"zeus_work","version":env!("CARGO_PKG_VERSION")},
                    "capabilities":{"experimentalApi":true,"explicitGatewayOauth":true}
                }),
            )
            .await?;
        if !result.is_object() {
            return Err(WorkModelError::Protocol);
        }
        self.send(json!({"method":"initialized"})).await
    }

    async fn account(&mut self) -> Result<AccountState, WorkModelError> {
        let result = self
            .rpc("account/read", json!({"refreshToken":false}))
            .await?;
        match result.get("account") {
            Some(Value::Null) => Ok(AccountState::SignedOut),
            Some(account) if account["type"] == "chatgpt" => Ok(AccountState::ChatGpt),
            Some(account) if account["type"].is_string() => Ok(AccountState::Other),
            _ => Err(WorkModelError::Protocol),
        }
    }

    async fn start_chatgpt_login(&mut self) -> Result<Option<(String, String)>, WorkModelError> {
        self.initialize().await?;
        if self.account().await? == AccountState::ChatGpt {
            return Ok(None);
        }
        let result = self
            .rpc("account/login/start", json!({"type":"chatgpt"}))
            .await?;
        let login_id = required_str(&result["loginId"])?;
        let auth_url = required_str(&result["authUrl"])?;
        if result["type"] != "chatgpt" || login_id.len() > 128 || auth_url.len() > 8192 {
            return Err(WorkModelError::Protocol);
        }
        let url = reqwest::Url::parse(auth_url).map_err(|_| WorkModelError::Protocol)?;
        if url.scheme() != "https"
            || !matches!(url.host_str(), Some("auth.openai.com" | "chatgpt.com"))
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(WorkModelError::Protocol);
        }
        Ok(Some((url.into(), login_id.to_owned())))
    }

    async fn finish_login(
        &mut self,
        login_id: &str,
        cancel: oneshot::Receiver<()>,
    ) -> Result<bool, WorkModelError> {
        tokio::select! {
            result = timeout(LOGIN_TIMEOUT, self.login_completed(login_id)) => {
                result.map_err(|_| WorkModelError::Network)?
            }
            _ = cancel => timeout(INTERRUPT_TIMEOUT, async {
                let result = self.rpc("account/login/cancel", json!({"loginId":login_id})).await?;
                match result["status"].as_str() {
                    Some("canceled") => Ok(false),
                    Some("notFound") => Ok(self.account().await? == AccountState::ChatGpt),
                    _ => Err(WorkModelError::Protocol),
                }
            }).await.map_err(|_| WorkModelError::Network)?,
        }
    }

    async fn login_completed(&mut self, login_id: &str) -> Result<bool, WorkModelError> {
        loop {
            let frame = self.read().await?;
            let method = required_str(&frame["method"])?;
            if frame.get("id").is_some() {
                return Err(WorkModelError::Protocol);
            }
            if method == "account/login/completed" && frame["params"]["loginId"] == login_id {
                return match frame["params"]["success"].as_bool() {
                    Some(true) => Ok(true),
                    Some(false) => Err(WorkModelError::Unauthorized),
                    None => Err(WorkModelError::Protocol),
                };
            }
        }
    }

    async fn probe(&mut self) -> Result<CodexAppServerStatus, WorkModelError> {
        self.initialize().await?;
        let signed_in = self.account().await? == AccountState::ChatGpt;
        let mut models = Vec::new();
        let mut cursor = Value::Null;
        for _ in 0..16 {
            let result = self
                .rpc(
                    "model/list",
                    json!({
                        "cursor":cursor, "limit":64, "modelProvider":"openai"
                    }),
                )
                .await;
            let result = match result {
                Err(WorkModelError::Unauthorized) if !signed_in => {
                    return Ok(CodexAppServerStatus {
                        available: true,
                        signed_in,
                        models,
                    });
                }
                result => result?,
            };
            for item in result["data"].as_array().ok_or(WorkModelError::Protocol)? {
                let model = required_str(&item["model"])?;
                if models.len() == MAX_MODELS || model.len() > 256 {
                    return Err(WorkModelError::Protocol);
                }
                models.push(model.to_owned());
            }
            match result.get("nextCursor") {
                None | Some(Value::Null) => {
                    return Ok(CodexAppServerStatus {
                        available: true,
                        signed_in,
                        models,
                    })
                }
                Some(next) if next.is_string() && *next != cursor => cursor = next.clone(),
                _ => return Err(WorkModelError::Protocol),
            }
        }
        Err(WorkModelError::Protocol)
    }

    async fn call(
        &mut self,
        request: &WorkModelRequest,
        prepared: PreparedTurn,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> Result<WorkModelOutcome, WorkModelError> {
        self.initialize().await?;
        match self.account().await? {
            AccountState::SignedOut => return Err(WorkModelError::MissingKey),
            AccountState::Other => return Err(WorkModelError::Unauthorized),
            AccountState::ChatGpt => {}
        }
        let thread = self.rpc("thread/start", json!({
            "model":request.model.model, "modelProvider":"openai", "allowProviderModelFallback":false,
            "developerInstructions":format!("{}\n\nThe input is a JSON transcript. Continue it as the assistant. Only the tools exposed by Zeus Work are available.", prepared.instructions),
            "dynamicTools":prepared.tools, "ephemeral":true, "sandbox":"read-only",
            "approvalPolicy":"never", "environments":[],
        })).await?;
        if thread["thread"]["ephemeral"] != true
            || thread["thread"]["environments"]
                .as_array()
                .is_none_or(|envs| !envs.is_empty())
            || thread["approvalPolicy"] != "never"
            || thread["sandbox"]["type"] != "readOnly"
            || thread["sandbox"]
                .get("networkAccess")
                .is_some_and(|access| access != false)
            || thread["modelProvider"] != "openai"
        {
            return Err(WorkModelError::Protocol);
        }
        let thread_id = required_str(&thread["thread"]["id"])?;
        let rpc_id = self
            .request(
                "turn/start",
                json!({
                    "threadId":thread_id, "environments":[],
                    "effort":request.reasoning,
                    "input":[{"type":"text","text":prepared.history}]
                }),
            )
            .await?;
        let mut early = Vec::new();
        let turn = self
            .wait_response(rpc_id, Some((thread_id, &mut early)))
            .await?;
        let turn_id = required_str(&turn["turn"]["id"])?;
        let mut early = early.into_iter();
        let mut output = TurnOutput::default();
        loop {
            let frame = match early.next() {
                Some(frame) => frame,
                None => self.read().await?,
            };
            let method = required_str(&frame["method"])?;
            let params = &frame["params"];
            if let Some(id) = frame.get("id") {
                if method == "item/tool/call" && in_turn(params, thread_id, turn_id) {
                    if let Some(call) = parse_tool_call(request, params)? {
                        timeout(INTERRUPT_TIMEOUT, self.interrupt(thread_id, turn_id, id))
                            .await
                            .map_err(|_| WorkModelError::Network)??;
                        output.finish_item();
                        events(WorkModelEvent::ToolCall(call.clone()));
                        output.assistant.push(WorkModelPart::ToolCall(call));
                        return Ok(output.outcome(WorkModelStop::ToolUse));
                    }
                }
                self.decline(method, id).await?;
                continue;
            }
            if params["threadId"] != thread_id {
                continue;
            }
            if method == "turn/completed" && params["turn"]["id"] == turn_id {
                let turn = &params["turn"];
                let stop = match turn["status"].as_str() {
                    Some("completed") => WorkModelStop::EndTurn,
                    Some("interrupted") => return Err(WorkModelError::Cancelled),
                    Some("failed") if policy_refused(&turn["error"]) => WorkModelStop::Refused,
                    Some("failed") => return Err(classify_error(&turn["error"])),
                    _ => return Err(WorkModelError::Protocol),
                };
                return Ok(output.outcome(stop));
            }
            if in_turn(params, thread_id, turn_id) {
                output.notification(method, params, events)?;
            }
        }
    }

    async fn interrupt(
        &mut self,
        thread: &str,
        turn: &str,
        tool_id: &Value,
    ) -> Result<(), WorkModelError> {
        let id = self
            .request("turn/interrupt", json!({"threadId":thread,"turnId":turn}))
            .await?;
        self.decline("item/tool/call", tool_id).await?;
        self.wait_response(id, None).await.map(|_| ())
    }
}

#[derive(PartialEq)]
enum AccountState {
    ChatGpt,
    SignedOut,
    Other,
}

fn required_str(value: &Value) -> Result<&str, WorkModelError> {
    value
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or(WorkModelError::Protocol)
}

fn in_turn(params: &Value, thread: &str, turn: &str) -> bool {
    params["threadId"] == thread && params["turnId"] == turn
}

fn response(mut frame: Value, id: u64) -> Result<Value, WorkModelError> {
    if frame["id"].as_u64() != Some(id) {
        return Err(WorkModelError::Protocol);
    }
    if let Some(error) = frame.get("error") {
        if error["code"].as_i64().is_none() || !error["message"].is_string() {
            return Err(WorkModelError::Protocol);
        }
        return Err(classify_error(error));
    }
    Ok(frame["result"].take())
}

fn policy_refused(error: &Value) -> bool {
    matches!(
        error["codexErrorInfo"].as_str(),
        Some("cyberPolicy" | "bioPolicy" | "misalignmentPolicyViolation" | "inferenceHookDenied")
    )
}

fn classify_error(error: &Value) -> WorkModelError {
    let info = error
        .get("codexErrorInfo")
        .or_else(|| error["data"].get("codexErrorInfo"));
    match info.and_then(Value::as_str) {
        Some("unauthorized") => return WorkModelError::Unauthorized,
        Some(
            "usageLimitExceeded"
            | "rateLimitExceeded"
            | "sessionBudgetExceeded"
            | "apiKeySpendLimitExceeded"
            | "projectSpendLimitExceeded"
            | "organizationSpendLimitExceeded",
        ) => return rate_limited(),
        Some("contextWindowExceeded") => return WorkModelError::ContextTooLong,
        Some("serverOverloaded") => return WorkModelError::Overloaded,
        Some("badRequest" | "modelNotFound") => return WorkModelError::BadRequest,
        _ => {}
    }
    let status = info
        .and_then(Value::as_object)
        .and_then(|info| {
            info.values()
                .find_map(|entry| entry["httpStatusCode"].as_i64())
        })
        .or_else(|| error["code"].as_i64());
    match status {
        Some(401 | 403) => return WorkModelError::Unauthorized,
        Some(429) => return rate_limited(),
        Some(-32602) => return WorkModelError::BadRequest,
        _ => {}
    }
    // Some CLI failures carry only a generic RPC code and a message.
    let message = error["message"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if [
        "unauthenticated",
        "unauthorized",
        "not logged in",
        "login required",
        "sign in required",
    ]
    .iter()
    .any(|phrase| message.contains(phrase))
    {
        WorkModelError::Unauthorized
    } else if ["rate limit", "usage limit", "quota"]
        .iter()
        .any(|phrase| message.contains(phrase))
    {
        rate_limited()
    } else {
        WorkModelError::Protocol
    }
}

fn rate_limited() -> WorkModelError {
    WorkModelError::RateLimited {
        retry_after_ms: None,
    }
}

fn parse_tool_call(
    request: &WorkModelRequest,
    params: &Value,
) -> Result<Option<WorkModelToolCall>, WorkModelError> {
    let name = required_str(&params["tool"])?;
    if !params["namespace"].is_null() || !request.tools.iter().any(|tool| tool.name == name) {
        return Ok(None);
    }
    let call_id = required_str(&params["callId"])?;
    let arguments = &params["arguments"];
    if !arguments.is_object()
        || call_id.len() > 256
        || arguments.to_string().len() > MAX_TOOL_ARGUMENT_BYTES
    {
        return Ok(None);
    }
    Ok(Some(WorkModelToolCall {
        id: call_id.to_owned(),
        name: name.to_owned(),
        arguments: arguments.clone(),
    }))
}

#[derive(Default)]
struct TurnOutput {
    text: String,
    item: Option<String>,
    completed_item: Option<String>,
    bytes: usize,
    assistant: Vec<WorkModelPart>,
    usage: WorkModelUsage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TokenUsage {
    input_tokens: u64,
    cached_input_tokens: u64,
    #[serde(default)]
    cache_write_input_tokens: u64,
    output_tokens: u64,
    reasoning_output_tokens: u64,
}

impl TurnOutput {
    fn notification(
        &mut self,
        method: &str,
        params: &Value,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> Result<(), WorkModelError> {
        match method {
            "item/agentMessage/delta" => {
                let id = required_str(&params["itemId"])?;
                self.select_item(id)?;
                let delta = params["delta"].as_str().ok_or(WorkModelError::Protocol)?;
                self.append(delta, events)?;
            }
            "item/started" | "item/completed" => {
                let item = &params["item"];
                match item["type"].as_str() {
                    Some(
                        "commandExecution"
                        | "fileChange"
                        | "mcpToolCall"
                        | "collabAgentToolCall"
                        | "webSearch"
                        | "imageView"
                        | "imageGeneration",
                    ) => return Err(WorkModelError::Protocol),
                    Some("agentMessage") if method == "item/completed" => {
                        let id = required_str(&item["id"])?;
                        if self.completed_item.as_deref() != Some(id) {
                            self.select_item(id)?;
                            let remaining = item["text"]
                                .as_str()
                                .and_then(|text| text.strip_prefix(&self.text))
                                .ok_or(WorkModelError::Protocol)?;
                            self.append(remaining, events)?;
                            self.finish_item();
                            self.completed_item = Some(id.to_owned());
                        }
                    }
                    _ => {}
                }
            }
            "thread/tokenUsage/updated" => {
                let usage: TokenUsage =
                    serde_json::from_value(params["tokenUsage"]["total"].clone())
                        .map_err(|_| WorkModelError::Protocol)?;
                self.usage = WorkModelUsage {
                    input_tokens: usage.input_tokens,
                    cached_input_tokens: usage.cached_input_tokens,
                    cache_write_input_tokens: usage.cache_write_input_tokens,
                    output_tokens: usage.output_tokens,
                    reasoning_tokens: usage.reasoning_output_tokens,
                    ..WorkModelUsage::default()
                };
            }
            "error" if params["willRetry"] == false && !policy_refused(&params["error"]) => {
                return Err(classify_error(&params["error"]))
            }
            _ => {}
        }
        Ok(())
    }

    fn select_item(&mut self, id: &str) -> Result<(), WorkModelError> {
        match self.item.as_deref() {
            Some(current) if current == id => Ok(()),
            None if self.completed_item.as_deref() != Some(id) => {
                self.item = Some(id.to_owned());
                Ok(())
            }
            _ => Err(WorkModelError::Protocol),
        }
    }

    fn append(
        &mut self,
        text: &str,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> Result<(), WorkModelError> {
        if self.bytes + text.len() > MAX_TEXT_BYTES {
            return Err(WorkModelError::Protocol);
        }
        if !text.is_empty() {
            self.bytes += text.len();
            self.text.push_str(text);
            events(WorkModelEvent::Text(text.to_owned()));
        }
        Ok(())
    }

    fn finish_item(&mut self) {
        self.item = None;
        if !self.text.is_empty() {
            self.assistant
                .push(WorkModelPart::Text(std::mem::take(&mut self.text)));
        }
    }

    fn outcome(mut self, stop: WorkModelStop) -> WorkModelOutcome {
        self.finish_item();
        WorkModelOutcome {
            stop,
            usage: self.usage,
            assistant: self.assistant,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tokio::io::{duplex, split, DuplexStream, ReadHalf, WriteHalf};
    use zephium_core::work::model::{
        WorkModelProvider, WorkModelReasoning, WorkModelRef, WorkModelSystemBlock, WorkModelTool,
        WorkModelToolResult, WorkModelWire,
    };

    use super::*;

    type Pipe = CodexAppServerTransport<ReadHalf<DuplexStream>, WriteHalf<DuplexStream>>;
    const TEST_TIMEOUT: Duration = Duration::from_secs(5);

    fn pipes() -> (Pipe, Pipe) {
        let transport = |stream| {
            let (reader, writer) = split(stream);
            CodexAppServerTransport::new(reader, writer)
        };
        let (client, server) = duplex(4096);
        (transport(client), transport(server))
    }

    impl Pipe {
        async fn expect(&mut self, method: &str) -> Value {
            let frame = self.read().await.unwrap();
            assert_eq!(frame["method"], method);
            assert!(frame.get("jsonrpc").is_none());
            frame
        }

        async fn result(&mut self, request: &Value, result: Value) {
            self.send(json!({"id":request["id"],"result":result}))
                .await
                .unwrap();
        }

        async fn notice(&mut self, method: &str, mut params: Value) {
            params["threadId"] = json!("thread");
            if method != "turn/completed" {
                params["turnId"] = json!("turn");
            }
            self.send(json!({"method":method,"params":params}))
                .await
                .unwrap();
        }

        async fn handshake(&mut self, account: Value) {
            let initialize = self.expect("initialize").await;
            assert_eq!(
                initialize["params"]["capabilities"]["experimentalApi"],
                true
            );
            assert_eq!(initialize["params"]["clientInfo"]["name"], "zeus_work");
            self.result(&initialize, json!({"userAgent":"codex/0.172.0","platformFamily":"windows","platformOs":"windows"})).await;
            let initialized = self.expect("initialized").await;
            assert!(initialized.get("id").is_none());
            let read = self.expect("account/read").await;
            assert_eq!(read["params"]["refreshToken"], false);
            self.result(&read, json!({"account":account,"requiresOpenaiAuth":true}))
                .await;
        }

        async fn start_login(&mut self, url: &str) {
            self.handshake(Value::Null).await;
            let start = self.expect("account/login/start").await;
            assert_eq!(start["params"], json!({"type":"chatgpt"}));
            self.result(
                &start,
                json!({"type":"chatgpt","loginId":"login-fixture","authUrl":url}),
            )
            .await;
        }

        async fn start_turn(&mut self) {
            self.start_turn_with_delta(None).await;
        }

        async fn start_turn_with_delta(&mut self, delta: Option<&str>) {
            self.handshake(chatgpt_account()).await;
            let thread = self.expect("thread/start").await;
            let params = &thread["params"];
            assert_eq!(params["model"], "test-model");
            assert_eq!(params["approvalPolicy"], "never");
            assert_eq!(params["sandbox"], "read-only");
            assert_eq!(params["environments"], json!([]));
            assert_eq!(params["ephemeral"], true);
            assert!(params["developerInstructions"]
                .as_str()
                .unwrap()
                .starts_with("System rules."));
            assert_eq!(
                params["dynamicTools"],
                json!([{
                    "type":"function","name":"inspect_page","description":"Inspect the active page.",
                    "inputSchema":{"type":"object"}
                }])
            );
            self.result(&thread, thread_settings()).await;
            let turn = self.expect("turn/start").await;
            assert_eq!(turn["params"]["threadId"], "thread");
            assert_eq!(turn["params"]["environments"], json!([]));
            assert_eq!(turn["params"]["effort"], "high");
            assert_eq!(turn["params"]["input"][0]["type"], "text");
            let history: Value =
                serde_json::from_str(turn["params"]["input"][0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(history[0]["content"][0]["text"], "Check the page.");
            assert_eq!(history[1]["content"][0]["id"], "previous-call");
            assert_eq!(history[2]["results"][0]["call"], "previous-call");
            assert_eq!(history[2]["results"][0]["content"], "previous result");
            if let Some(delta) = delta {
                self.notice(
                    "item/agentMessage/delta",
                    json!({"itemId":"one","delta":delta}),
                )
                .await;
            }
            self.result(
                &turn,
                json!({"turn":{"id":"turn","status":"inProgress","items":[],"error":null}}),
            )
            .await;
        }
    }

    fn chatgpt_account() -> Value {
        json!({"type":"chatgpt","email":null,"planType":"plus"})
    }

    fn thread_settings() -> Value {
        json!({
            "thread":{"id":"thread","ephemeral":true,"environments":[]},
            "modelProvider":"openai","approvalPolicy":"never","sandbox":{"type":"readOnly"}
        })
    }

    fn request() -> WorkModelRequest {
        WorkModelRequest {
            image_fence: None,
            model: WorkModelRef {
                provider: WorkModelProvider::OpenAi,
                wire: WorkModelWire::OpenAiResponses,
                model: "test-model".into(),
            },
            system: vec![WorkModelSystemBlock {
                text: "System rules.".into(),
                cache: false,
            }],
            tools: vec![WorkModelTool {
                name: "inspect_page".into(),
                description: "Inspect the active page.".into(),
                schema: json!({"type":"object"}),
                strict: false,
            }],
            messages: vec![
                WorkModelMessage::User(vec![WorkModelPart::Text("Check the page.".into())]),
                WorkModelMessage::Assistant(vec![WorkModelPart::ToolCall(WorkModelToolCall {
                    id: "previous-call".into(),
                    name: "inspect_page".into(),
                    arguments: json!({}),
                })]),
                WorkModelMessage::ToolResults(vec![WorkModelToolResult {
                    call: "previous-call".into(),
                    content: "previous result".into(),
                    is_error: false,
                }]),
            ],
            max_output_tokens: 1024,
            reasoning: Some(WorkModelReasoning::High),
            native_search: false,
            parallel_tools: false,
            tool_choice: WorkModelToolChoice::Auto,
            volatile_tail: 0,
            cache_key: None,
        }
    }

    async fn call(
        client: &mut Pipe,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> Result<WorkModelOutcome, WorkModelError> {
        let request = request();
        let prepared = PreparedTurn::new(&request).unwrap();
        timeout(TEST_TIMEOUT, client.call(&request, prepared, events))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn streams_text_and_counts_cumulative_usage_once() {
        let (mut client, mut server) = pipes();
        let events = Mutex::new(Vec::new());
        let mock = async move {
            server.start_turn_with_delta(Some("Hello")).await;
            server
                .notice(
                    "item/agentMessage/delta",
                    json!({"itemId":"one","delta":" world"}),
                )
                .await;
            server
                .notice(
                    "item/completed",
                    json!({"item":{"id":"one","type":"agentMessage","text":"Hello world"}}),
                )
                .await;
            server
                .notice(
                    "item/completed",
                    json!({"item":{"id":"two","type":"agentMessage","text":"Done."}}),
                )
                .await;
            let usage = json!({"inputTokens":14,"cachedInputTokens":3,"cacheWriteInputTokens":2,
                "outputTokens":6,"reasoningOutputTokens":1,"totalTokens":20});
            for _ in 0..2 {
                server
                    .notice(
                        "thread/tokenUsage/updated",
                        json!({"tokenUsage":{"total":usage,"last":usage}}),
                    )
                    .await;
            }
            server
                .notice(
                    "turn/completed",
                    json!({"turn":{"id":"turn","status":"completed","items":[],"error":null}}),
                )
                .await;
        };
        let collect = |event| events.lock().unwrap().push(event);
        let (outcome, ()) = tokio::join!(call(&mut client, &collect), mock);
        let outcome = outcome.unwrap();
        assert_eq!(outcome.stop, WorkModelStop::EndTurn);
        assert_eq!(
            outcome.usage,
            WorkModelUsage {
                input_tokens: 14,
                cached_input_tokens: 3,
                cache_write_input_tokens: 2,
                output_tokens: 6,
                reasoning_tokens: 1,
                ..Default::default()
            }
        );
        assert!(
            matches!(&outcome.assistant[..], [WorkModelPart::Text(a), WorkModelPart::Text(b)] if a == "Hello world" && b == "Done.")
        );
        assert!(matches!(&events.into_inner().unwrap()[..],
            [WorkModelEvent::Text(a), WorkModelEvent::Text(b), WorkModelEvent::Text(c)]
            if a == "Hello" && b == " world" && c == "Done."));
    }

    #[tokio::test]
    async fn only_declared_scoped_tool_is_returned_after_interrupt() {
        let (mut client, mut server) = pipes();
        let events = Mutex::new(Vec::new());
        let mock = async move {
            server.start_turn().await;
            for (id, thread, tool) in [
                (91, "other", "inspect_page"),
                (92, "thread", "unknown"),
                (93, "thread", "inspect_page"),
            ] {
                server
                    .send(json!({"id":id,"method":"item/tool/call","params":{
                        "threadId":thread,"turnId":"turn","callId":"native-call",
                        "namespace":null,"tool":tool,"arguments":{"depth":2}
                    }}))
                    .await
                    .unwrap();
                if id != 93 {
                    assert_eq!(
                        server.read().await.unwrap(),
                        json!({"id":id,"result":{"success":false,"contentItems":[]}})
                    );
                }
            }
            let interrupt = server.expect("turn/interrupt").await;
            assert_eq!(
                interrupt["params"],
                json!({"threadId":"thread","turnId":"turn"})
            );
            assert_eq!(
                server.read().await.unwrap(),
                json!({"id":93,"result":{"success":false,"contentItems":[]}})
            );
            server
                .notice(
                    "turn/completed",
                    json!({"turn":{"id":"turn","status":"interrupted"}}),
                )
                .await;
            server.result(&interrupt, json!({})).await;
        };
        let collect = |event| events.lock().unwrap().push(event);
        let (outcome, ()) = tokio::join!(call(&mut client, &collect), mock);
        let outcome = outcome.unwrap();
        assert_eq!(outcome.stop, WorkModelStop::ToolUse);
        let [WorkModelPart::ToolCall(tool)] = outcome.assistant.as_slice() else {
            panic!("missing tool")
        };
        assert_eq!(tool.id, "native-call");
        assert_eq!(tool.name, "inspect_page");
        assert_eq!(tool.arguments, json!({"depth":2}));
        assert!(
            matches!(&events.into_inner().unwrap()[..], [WorkModelEvent::ToolCall(event)] if event.id == tool.id && event.arguments == tool.arguments)
        );
    }

    #[tokio::test]
    async fn declines_all_server_approval_and_credential_requests() {
        let (mut client, mut server) = pipes();
        let mock = async move {
            server.start_turn().await;
            let legacy = json!({"decision":{"denied":{"rejection":"Zeus Work does not grant local tool permissions."}}});
            for (method, result) in [
                (
                    "item/commandExecution/requestApproval",
                    json!({"decision":"decline"}),
                ),
                (
                    "item/fileChange/requestApproval",
                    json!({"decision":"decline"}),
                ),
                ("applyPatchApproval", legacy.clone()),
                ("execCommandApproval", legacy),
                (
                    "item/permissions/requestApproval",
                    json!({"permissions":{},"scope":"turn"}),
                ),
                ("item/tool/requestUserInput", json!({"answers":{}})),
                ("mcpServer/elicitation/request", json!({"action":"decline"})),
            ] {
                server
                    .send(json!({"id":"server","method":method,"params":{}}))
                    .await
                    .unwrap();
                assert_eq!(
                    server.read().await.unwrap(),
                    json!({"id":"server","result":result})
                );
            }
            for method in [
                "account/chatgptAuthTokens/refresh",
                "attestation/generate",
                "unknown",
            ] {
                server
                    .send(json!({"id":8,"method":method,"params":{}}))
                    .await
                    .unwrap();
                let refusal = server.read().await.unwrap();
                assert_eq!(refusal["id"], 8);
                assert_eq!(refusal["error"]["code"], -32601);
            }
            server
                .notice(
                    "turn/completed",
                    json!({"turn":{"id":"turn","status":"completed"}}),
                )
                .await;
        };
        let (outcome, ()) = tokio::join!(call(&mut client, &|_| panic!("unexpected event")), mock);
        assert_eq!(outcome.unwrap().stop, WorkModelStop::EndTurn);
    }

    #[tokio::test]
    async fn rejects_unsafe_thread_before_sending_prompt() {
        let (mut client, mut server) = pipes();
        let mock = async move {
            server.handshake(chatgpt_account()).await;
            let request = server.expect("thread/start").await;
            let mut settings = thread_settings();
            settings["thread"]["environments"] = json!([{"environmentId":"local"}]);
            server.result(&request, settings).await;
        };
        let (result, ()) = tokio::join!(call(&mut client, &|_| panic!("unexpected event")), mock);
        assert_eq!(result.unwrap_err(), WorkModelError::Protocol);
    }

    #[tokio::test]
    async fn classifies_auth_quota_and_stream_errors_without_provider_text() {
        for (input, expected) in [
            ("{\"id\":0,\"error\":{\"code\":-32600,\"message\":\"Login required: private\"}}\n", WorkModelError::Unauthorized),
            ("{\"id\":0,\"error\":{\"code\":-32603,\"message\":\"private\",\"data\":{\"codexErrorInfo\":\"usageLimitExceeded\"}}}\n", rate_limited()),
            ("{\"id\":0,\"result\":{}}", WorkModelError::Protocol),
            ("garbled\n", WorkModelError::Protocol),
            ("{\"id\":99,\"result\":{}}\n", WorkModelError::Protocol),
        ] {
            let (mut client, mut server) = pipes();
            let mock = async move {
                server.expect("initialize").await;
                server.writer.write_all(input.as_bytes()).await.unwrap();
            };
            let (result, ()) = tokio::join!(call(&mut client, &|_| panic!("unexpected event")), mock);
            assert_eq!(result.unwrap_err(), expected);
        }
        let (mut client, mut server) = pipes();
        let mock = async move {
            server.start_turn().await;
            server.notice("turn/completed", json!({"turn":{"id":"turn","status":"failed","error":{
                "message":"private","codexErrorInfo":{"responseStreamConnectionFailed":{"httpStatusCode":429}}
            }}})).await;
        };
        let (result, ()) = tokio::join!(call(&mut client, &|_| panic!("unexpected event")), mock);
        assert_eq!(result.unwrap_err(), rate_limited());
    }

    #[tokio::test]
    async fn codex_login_uses_the_same_server_until_matching_completion_or_cancel() {
        for cancel_requested in [false, true] {
            let (mut client, mut server) = pipes();
            let url = "https://auth.openai.com/oauth/authorize?state=fixture";
            let (cancel, receiver) = oneshot::channel();
            timeout(TEST_TIMEOUT, async {
                tokio::join!(
                    async {
                        let (auth_url, id) = client.start_chatgpt_login().await.unwrap().unwrap();
                        assert_eq!(auth_url, url);
                        assert_eq!(
                            client.finish_login(&id, receiver).await,
                            Ok(!cancel_requested)
                        );
                    },
                    async {
                        server.start_login(url).await;
                        if cancel_requested {
                            cancel.send(()).unwrap();
                            let cancel = server.expect("account/login/cancel").await;
                            assert_eq!(cancel["params"], json!({"loginId":"login-fixture"}));
                            server.result(&cancel, json!({"status":"canceled"})).await;
                        } else {
                            for (id, success) in [("another-login", false), ("login-fixture", true)]
                            {
                                server
                                    .send(json!({
                                        "method":"account/login/completed",
                                        "params":{"loginId":id,"success":success,"error":null}
                                    }))
                                    .await
                                    .unwrap();
                            }
                        }
                    },
                );
            })
            .await
            .unwrap();
        }
    }

    #[tokio::test]
    async fn codex_login_rejects_non_official_redirect_and_reuses_signed_in_account() {
        let (mut client, mut server) = pipes();
        timeout(TEST_TIMEOUT, async {
            tokio::join!(
                async {
                    assert_eq!(
                        client.start_chatgpt_login().await,
                        Err(WorkModelError::Protocol)
                    );
                },
                server.start_login("https://auth.openai.com.example.invalid/"),
            );
        })
        .await
        .unwrap();

        let (mut client, mut server) = pipes();
        timeout(TEST_TIMEOUT, async {
            tokio::join!(
                async {
                    assert_eq!(client.start_chatgpt_login().await, Ok(None));
                },
                server.handshake(chatgpt_account()),
            );
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn probes_chatgpt_signed_out_and_api_key_accounts_with_pagination() {
        for (account, signed_in) in [
            (chatgpt_account(), true),
            (Value::Null, false),
            (json!({"type":"apiKey"}), false),
        ] {
            let (mut client, mut server) = pipes();
            let mock = async move {
                server.handshake(account).await;
                let page = server.expect("model/list").await;
                assert_eq!(page["params"]["modelProvider"], "openai");
                assert!(page["params"]["cursor"].is_null());
                server
                    .result(
                        &page,
                        json!({"data":[{"id":"row-a","model":"model-a"}],"nextCursor":"second"}),
                    )
                    .await;
                let page = server.expect("model/list").await;
                assert_eq!(page["params"]["cursor"], "second");
                server
                    .result(
                        &page,
                        json!({"data":[{"id":"row-b","model":"model-b"}],"nextCursor":null}),
                    )
                    .await;
            };
            let (result, ()) = tokio::join!(timeout(TEST_TIMEOUT, client.probe()), mock);
            assert_eq!(
                result.unwrap().unwrap(),
                CodexAppServerStatus {
                    available: true,
                    signed_in,
                    models: vec!["model-a".into(), "model-b".into()]
                }
            );
        }
    }

    #[tokio::test]
    async fn rejects_an_oversized_line_before_its_terminator() {
        let (mut client, mut server) = pipes();
        let mock = async move {
            server.expect("initialize").await;
            let _ = server
                .writer
                .write_all(&vec![b'x'; MAX_LINE_BYTES + 1])
                .await;
        };
        let read = async move { call(&mut client, &|_| panic!("unexpected event")).await };
        let (result, ()) = tokio::join!(read, mock);
        assert_eq!(result.unwrap_err(), WorkModelError::Protocol);
    }
}
