//! Streaming text generation for every Texto provider: xAI (Grok) and OpenAI-compatible chat
//! completions, the ChatGPT plan through the Responses API, Anthropic messages, Gemini, and the
//! person's own Claude Code. HTTP goes through curl.exe with its whole config on stdin, so no key
//! or token ever appears in a process list; Claude Code gets the prompt on stdin too. Nothing is
//! logged. Each call may carry one screen picture.

use crate::capture::Picture;
use crate::providers;
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HTTP_MARK: &str = "__VERSAILLES_HTTP__";
const MAX_TOKENS: u32 = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Grok,
    ChatGPT,
    Claude,
    Gemini,
    Anthropic,
    OpenAI,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Grok => "Grok (xAI)",
            Kind::ChatGPT => "ChatGPT",
            Kind::Claude => "Claude Code",
            Kind::Gemini => "Gemini",
            Kind::Anthropic => "Anthropic",
            Kind::OpenAI => "OpenAI",
        }
    }
}

/// Why a provider could not answer. Any failure before the first piece of text lets the next
/// provider in the person's list take the request.
#[derive(Debug)]
pub struct Failure {
    pub message: String,
    retry: Retry,
}

#[derive(Debug, PartialEq)]
enum Retry {
    No,
    WithoutImage,
    WithoutEffort,
    NewToken,
}

impl Failure {
    fn plain(message: impl Into<String>) -> Self {
        Self { message: message.into(), retry: Retry::No }
    }

    /// The model refused the picture; it is now remembered as text-only, so the same provider
    /// can be asked again with a prompt that says no image is attached.
    pub fn image_refused(&self) -> bool {
        self.retry == Retry::WithoutImage
    }
}

pub(crate) fn config_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Models that answered an image with a refusal while the app runs: they get text only.
static TEXT_ONLY: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn text_only(kind: Kind, model: &str) -> bool {
    TEXT_ONLY.lock().ok().and_then(|g| g.as_ref().map(|s| s.contains(&format!("{kind:?}/{model}")))).unwrap_or(false)
}

fn mark_text_only(kind: Kind, model: &str) {
    if let Ok(mut g) = TEXT_ONLY.lock() {
        g.get_or_insert_with(HashSet::new).insert(format!("{kind:?}/{model}"));
    }
}

/// Whether a picture can go to this provider and model now.
pub fn sees_images(kind: Kind, model: &str) -> bool {
    !text_only(kind, model)
}

/// Streams the reply; `on_text` gets each piece and returns false to stop early.
pub fn stream(
    kind: Kind,
    model: &str,
    effort: &str,
    system: &str,
    user: &str,
    picture: Option<&Picture>,
    cancel: &Arc<AtomicBool>,
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<(), Failure> {
    let picture = picture.filter(|_| !text_only(kind, model));
    // The ChatGPT plan steps its effort down on a refusal: the chosen one, then low, then none.
    let mut efforts: Vec<String> = vec![effort.to_owned()];
    if !effort.is_empty() {
        if kind == Kind::ChatGPT && effort != "low" {
            efforts.push("low".into());
        }
        efforts.push(String::new());
    }
    let mut effort_index = 0;
    let mut refreshed = false;
    loop {
        let effort = efforts[effort_index].as_str();
        let result = match kind {
            Kind::Claude => claude_code(model, system, user, picture, cancel, on_text),
            _ => http(kind, model, effort, system, user, picture, None, cancel, on_text),
        };
        match result {
            Ok(()) => return Ok(()),
            Err(f) if cancel.load(Ordering::SeqCst) => return Err(f),
            Err(f) if f.retry == Retry::WithoutImage => {
                mark_text_only(kind, model);
                return Err(f);
            }
            Err(f) if f.retry == Retry::WithoutEffort && effort_index + 1 < efforts.len() => effort_index += 1,
            Err(f) if f.retry == Retry::NewToken && !refreshed => {
                refreshed = true;
                if providers::chatgpt_refresh().is_err() {
                    return Err(Failure::plain("Entre de novo com o ChatGPT em Ajustes › Provedores."));
                }
            }
            Err(f) => return Err(f),
        }
    }
}

/// Asks the provider once, with a few output tokens, whether `model` takes `effort`.
/// Some(false) when it refuses that effort; None when the answer says nothing about it (no key,
/// no network, a refused key). Only for the chat wires that report a refused effort as such.
pub fn accepts_effort(kind: Kind, model: &str, effort: &str) -> Option<bool> {
    if !matches!(kind, Kind::Grok | Kind::OpenAI | Kind::Anthropic) || effort.is_empty() {
        return None;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    match http(kind, model, effort, "Reply with: ok", "ok", None, Some(16), &cancel, &mut |_| false) {
        Ok(()) => Some(true),
        Err(f) if f.retry == Retry::WithoutEffort => Some(false),
        Err(_) => None,
    }
}

// --- HTTP wires ---

struct Request {
    url: String,
    headers: Vec<String>,
    body: serde_json::Value,
}

fn data_url(p: &Picture) -> String {
    format!("data:image/jpeg;base64,{}", p.base64)
}

/// The OpenAI-compatible base for the saved key: an OpenRouter key goes to OpenRouter.
fn openai_base(key: &str) -> &'static str {
    if key.starts_with("sk-or-") { "https://openrouter.ai/api/v1" } else { "https://api.openai.com/v1" }
}

fn build(kind: Kind, key: &str, model: &str, effort: &str, system: &str, user: &str, picture: Option<&Picture>) -> Request {
    use serde_json::json;
    match kind {
        Kind::Grok | Kind::OpenAI => {
            let content = match picture {
                Some(p) => json!([{ "type": "text", "text": user }, { "type": "image_url", "image_url": { "url": data_url(p), "detail": "high" } }]),
                None => json!(user),
            };
            let mut body = json!({
                "model": model,
                "stream": true,
                "messages": [{ "role": "system", "content": system }, { "role": "user", "content": content }],
            });
            let base = if kind == Kind::Grok { "https://api.x.ai/v1" } else { openai_base(key) };
            if kind == Kind::Grok {
                // Reasoning tokens count against max_tokens.
                body["temperature"] = json!(0);
                body["max_tokens"] = json!(MAX_TOKENS);
            } else if base.contains("api.openai.com") {
                // OpenAI's reasoning models refuse a temperature and the old max_tokens.
                body["max_completion_tokens"] = json!(MAX_TOKENS);
            } else {
                body["max_tokens"] = json!(MAX_TOKENS);
            }
            if !effort.is_empty() {
                body["reasoning_effort"] = json!(effort);
            }
            Request { url: format!("{base}/chat/completions"), headers: vec![format!("Authorization: Bearer {key}")], body }
        }
        Kind::ChatGPT => {
            let mut content = vec![json!({ "type": "input_text", "text": user })];
            if let Some(p) = picture {
                content.push(json!({ "type": "input_image", "image_url": data_url(p) }));
            }
            let mut body = json!({
                "model": model,
                "input": [{ "role": "user", "content": content }],
                "instructions": system,
                "store": false,
                "stream": true,
            });
            if !effort.is_empty() {
                body["reasoning"] = json!({ "effort": effort });
            }
            Request { url: "https://api.openai.com/v1/responses".into(), headers: vec![format!("Authorization: Bearer {key}")], body }
        }
        Kind::Anthropic => {
            let mut blocks = Vec::new();
            if let Some(p) = picture {
                blocks.push(json!({ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": p.base64 } }));
            }
            blocks.push(json!({ "type": "text", "text": user }));
            let mut body = json!({
                "model": model,
                "stream": true,
                "max_tokens": MAX_TOKENS,
                // The system prompt is the same bytes on every call, so it is cached.
                "system": [{ "type": "text", "text": system, "cache_control": { "type": "ephemeral" } }],
                "messages": [{ "role": "user", "content": blocks }],
            });
            if !effort.is_empty() {
                body["output_config"] = json!({ "effort": effort });
            }
            if model.trim().to_ascii_lowercase().starts_with("claude-haiku-5") {
                body["thinking"] = json!({ "type": "disabled" });
            }
            Request {
                url: "https://api.anthropic.com/v1/messages".into(),
                headers: vec![format!("x-api-key: {key}"), "anthropic-version: 2023-06-01".into()],
                body,
            }
        }
        Kind::Gemini => {
            let mut parts = vec![json!({ "text": user })];
            if let Some(p) = picture {
                parts.push(json!({ "inlineData": { "mimeType": "image/jpeg", "data": p.base64 } }));
            }
            let mut config = json!({ "temperature": 0, "maxOutputTokens": MAX_TOKENS });
            if !effort.is_empty() {
                config["thinkingConfig"] = json!({ "thinkingLevel": effort });
            }
            let body = json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": [{ "role": "user", "parts": parts }],
                "generationConfig": config,
            });
            let model = model.trim_start_matches("models/");
            Request {
                url: format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse"),
                headers: vec![format!("x-goog-api-key: {key}")],
                body,
            }
        }
        Kind::Claude => unreachable!("Claude Code is a local program"),
    }
}

fn credential(kind: Kind) -> Option<String> {
    let host = match kind {
        Kind::Grok => "api.x.ai",
        Kind::ChatGPT => "chatgpt.com",
        Kind::Gemini => "generativelanguage.googleapis.com",
        Kind::Anthropic => "api.anthropic.com",
        Kind::OpenAI => "api.openai.com",
        Kind::Claude => return None,
    };
    providers::cred_read(host).map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())
}

/// One piece of a stream event, by wire.
enum Piece {
    Text(String),
    Nothing,
    Finished,
    Failed(String),
}

fn piece(kind: Kind, v: &serde_json::Value) -> Piece {
    let text = |t: Option<&str>| t.filter(|t| !t.is_empty()).map_or(Piece::Nothing, |t| Piece::Text(t.to_owned()));
    match kind {
        Kind::Grok | Kind::OpenAI => {
            if let Some(e) = v.get("error") {
                return Piece::Failed(error_text(e));
            }
            text(v["choices"][0]["delta"]["content"].as_str())
        }
        Kind::ChatGPT => match v["type"].as_str().unwrap_or("") {
            "response.output_text.delta" => text(v["delta"].as_str()),
            "response.completed" => Piece::Finished,
            "response.failed" => Piece::Failed(error_text(&v["response"]["error"])),
            "error" => Piece::Failed(error_text(v)),
            _ => Piece::Nothing,
        },
        Kind::Anthropic => match v["type"].as_str().unwrap_or("") {
            "content_block_delta" if v["delta"]["type"] == "text_delta" => text(v["delta"]["text"].as_str()),
            "message_stop" => Piece::Finished,
            "error" => Piece::Failed(error_text(&v["error"])),
            _ => Piece::Nothing,
        },
        Kind::Gemini => {
            if let Some(e) = v.get("error") {
                return Piece::Failed(error_text(e));
            }
            let parts = v["candidates"][0]["content"]["parts"].as_array().cloned().unwrap_or_default();
            let joined: String = parts
                .iter()
                .filter(|p| p["thought"].as_bool() != Some(true))
                .filter_map(|p| p["text"].as_str())
                .collect();
            text(Some(joined.as_str()))
        }
        Kind::Claude => Piece::Nothing,
    }
}

fn error_text(e: &serde_json::Value) -> String {
    let raw = e
        .as_str()
        .map(str::to_owned)
        .or_else(|| e.get("message").and_then(|m| m.as_str()).map(str::to_owned))
        .or_else(|| e.get("code").and_then(|m| m.as_str()).map(str::to_owned))
        .unwrap_or_default();
    crate::safety::redact(&raw).chars().take(120).collect()
}

fn spawn_hidden(command: &mut Command) -> std::io::Result<std::process::Child> {
    crate::platform::no_window(command);
    command.spawn()
}

/// Ends a child process on cancel, on a stopped consumer or after the time limit.
struct Watch {
    finished: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    timed_out: Arc<AtomicBool>,
}

impl Watch {
    fn start(child: Arc<Mutex<std::process::Child>>, cancel: &Arc<AtomicBool>, limit: Duration) -> Self {
        let finished = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let timed_out = Arc::new(AtomicBool::new(false));
        let (f, s, t, cancel) = (finished.clone(), stop.clone(), timed_out.clone(), cancel.clone());
        std::thread::spawn(move || {
            let end = Instant::now() + limit;
            while !f.load(Ordering::SeqCst) {
                let late = Instant::now() >= end;
                if cancel.load(Ordering::SeqCst) || s.load(Ordering::SeqCst) || late {
                    t.store(late, Ordering::SeqCst);
                    if let Ok(mut c) = child.lock() {
                        let _ = c.kill();
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            f.store(true, Ordering::SeqCst);
        });
        Self { finished, stop, timed_out }
    }

    fn end(&self, child: &Arc<Mutex<std::process::Child>>) {
        self.stop.store(true, Ordering::SeqCst);
        while !self.finished.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Ok(mut c) = child.lock() {
            let _ = c.wait();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn http(
    kind: Kind,
    model: &str,
    effort: &str,
    system: &str,
    user: &str,
    picture: Option<&Picture>,
    tokens: Option<u32>,
    cancel: &Arc<AtomicBool>,
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<(), Failure> {
    let Some(key) = credential(kind) else {
        return Err(Failure::plain(format!("Falta a chave de {}. Salve em Ajustes › Provedores.", kind.label())));
    };
    let mut request = build(kind, &key, model, effort, system, user, picture);
    if let Some(n) = tokens {
        for field in ["max_tokens", "max_completion_tokens"] {
            if request.body.get(field).is_some() {
                request.body[field] = serde_json::json!(n);
            }
        }
    }
    let mut config = format!("url = {}\n", config_string(&request.url));
    for h in &request.headers {
        config += &format!("header = {}\n", config_string(h));
    }
    config += "header = \"Content-Type: application/json\"\nheader = \"Accept: text/event-stream\"\n";
    config += &format!("data-binary = {}\n", config_string(&request.body.to_string()));
    let mut command = Command::new("curl.exe");
    command
        .args(["-sS", "-N", "--max-time", "75", "--connect-timeout", "10", "-w", &format!("\n{HTTP_MARK}%{{http_code}}\n"), "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = spawn_hidden(&mut command).map_err(|_| Failure::plain("curl.exe não encontrado neste PC."))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    drop(config);
    let Some(stdout) = child.stdout.take() else { return Err(Failure::plain("Não foi possível falar com o provedor.")) };
    let child = Arc::new(Mutex::new(child));
    let watch = Watch::start(child.clone(), cancel, Duration::from_secs(80));
    let mut status = 0u16;
    let mut raw = String::new();
    let mut streamed = false;
    let mut finished = false;
    let mut stopped = false;
    let mut stream_error: Option<String> = None;
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        if let Some(code) = line.strip_prefix(HTTP_MARK) {
            status = code.trim().parse().unwrap_or(0);
            continue;
        }
        let Some(data) = line.strip_prefix("data:") else {
            if raw.len() < 4000 {
                raw.push_str(&line);
            }
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            finished = true;
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(data) else { continue };
        match piece(kind, &v) {
            Piece::Text(t) => {
                streamed = true;
                if !on_text(&t) {
                    stopped = true;
                    break;
                }
            }
            Piece::Finished => finished = true,
            Piece::Failed(e) => {
                stream_error = Some(e);
                break;
            }
            Piece::Nothing => {}
        }
    }
    watch.end(&child);
    if cancel.load(Ordering::SeqCst) || stopped {
        return Ok(());
    }
    if let Some(e) = stream_error {
        let label = kind.label();
        return Err(Failure::plain(if e.is_empty() { format!("{label} interrompeu a resposta. Tente de novo.") } else { format!("{label} recusou: {e}") }));
    }
    if status == 200 && (streamed || finished) {
        return Ok(());
    }
    if status == 200 || (status == 0 && streamed) {
        // A cut stream after some text: what arrived was already acted on.
        return if streamed { Ok(()) } else { Err(Failure::plain(format!("{} não mandou resposta. Tente de novo.", kind.label()))) };
    }
    if watch.timed_out.load(Ordering::SeqCst) {
        return Err(Failure::plain(format!("{} demorou demais para responder.", kind.label())));
    }
    Err(http_failure(kind, status, &raw, model, picture.is_some(), !effort.is_empty()))
}

fn http_failure(kind: Kind, status: u16, body: &str, model: &str, had_image: bool, had_effort: bool) -> Failure {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .map(|v| match v.get("error") {
            Some(e) => error_text(e),
            None => error_text(&v),
        })
        .or_else(|| serde_json::from_str::<serde_json::Value>(body.trim_start_matches('[').trim_end_matches(']')).ok().map(|v| error_text(&v["error"])))
        .unwrap_or_default();
    let lower = format!("{} {}", detail.to_lowercase(), body.chars().take(600).collect::<String>().to_lowercase());
    let label = kind.label();
    if status == 400 || status == 422 {
        if had_image && (lower.contains("image") || lower.contains("vision") || lower.contains("multimodal") || lower.contains("unsupported_capability")) {
            return Failure { message: format!("{label} não aceita imagem com {model}."), retry: Retry::WithoutImage };
        }
        if had_effort && (lower.contains("reasoning") || lower.contains("effort") || lower.contains("thinking")) {
            return Failure { message: format!("O modelo {model} não aceita esse esforço."), retry: Retry::WithoutEffort };
        }
        if kind == Kind::ChatGPT && had_effort {
            return Failure { message: format!("O ChatGPT recusou o pedido ({status})."), retry: Retry::WithoutEffort };
        }
    }
    if kind == Kind::ChatGPT {
        if status == 401 || lower.contains("subscription_sharing_invalid_user") {
            return Failure { message: "Entre de novo com o ChatGPT em Ajustes › Provedores.".into(), retry: Retry::NewToken };
        }
        if lower.contains("subscription_sharing_usage_limit_exceeded") || status == 429 {
            return Failure::plain("Você chegou ao limite de uso do ChatGPT. Confira o limite do plano nos ajustes de uso do ChatGPT.");
        }
        if lower.contains("subscription_sharing_user_not_eligible") || status == 403 {
            return Failure::plain("O ChatGPT não liberou o uso do plano para esta conta. Confira seu plano, o workspace e a região, ou use uma chave de API.");
        }
    }
    let bad_key = lower.contains("api key") || lower.contains("api_key") || lower.contains("invalid x-api-key");
    Failure::plain(match status {
        401 | 403 => format!("{label} recusou a chave. Confira em Ajustes › Provedores."),
        400 if bad_key => format!("{label} recusou a chave. Confira em Ajustes › Provedores."),
        402 => format!("{label} está sem créditos nesta conta."),
        404 => format!("{label} não encontrou o modelo {model}. Escolha outro em Ajustes › Provedores."),
        429 => format!("Limite de {label} atingido agora. Tente de novo em instantes."),
        0 => format!("Sem resposta de {label}. Verifique sua internet."),
        s if s >= 500 => format!("{label} está instável agora. Tente de novo em instantes."),
        s => {
            if detail.is_empty() { format!("{label} respondeu HTTP {s}.") } else { format!("{label} respondeu HTTP {s}: {detail}") }
        }
    })
}

// --- Claude Code (the person's own Claude plan) ---

/// Where the `claude` program is and how to start it: the native installer's exe, or the npm
/// package's script run by node directly (never through cmd.exe, which would re-read arguments).
#[derive(Clone, Debug)]
pub struct ClaudeProgram {
    pub program: std::path::PathBuf,
    pub prefix: Vec<String>,
}

fn env_path(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from)
}

fn on_path(file: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(file)).find(|p| p.is_file())
}

pub fn find_claude() -> Option<ClaudeProgram> {
    let exe = |p: std::path::PathBuf| p.is_file().then(|| ClaudeProgram { program: p, prefix: Vec::new() });
    if let Some(home) = env_path("USERPROFILE") {
        for candidate in [home.join(".local").join("bin").join("claude.exe"), home.join(".claude").join("local").join("claude.exe")] {
            if let Some(found) = exe(candidate) {
                return Some(found);
            }
        }
    }
    if let Some(found) = on_path("claude.exe") {
        return Some(ClaudeProgram { program: found, prefix: Vec::new() });
    }
    let script = env_path("APPDATA")
        .map(|a| a.join("npm").join("node_modules").join("@anthropic-ai").join("claude-code").join("cli.js"))
        .filter(|p| p.is_file())?;
    let node = on_path("node.exe")
        .or_else(|| env_path("ProgramFiles").map(|p| p.join("nodejs").join("node.exe")).filter(|p| p.is_file()))?;
    Some(ClaudeProgram { program: node, prefix: vec![script.to_string_lossy().into_owned()] })
}

/// The child sees only what it needs to run and find its own login; never an Anthropic key,
/// token or base URL from this PC's environment, so it can only use the person's plan.
fn claude_command(program: &ClaudeProgram) -> Command {
    let mut command = Command::new(&program.program);
    command.args(&program.prefix);
    command.env_clear();
    const KEEP: &[&str] = &[
        "PATH", "PATHEXT", "SystemRoot", "SystemDrive", "windir", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA",
        "TEMP", "TMP", "USERNAME", "USERDOMAIN", "COMPUTERNAME", "ProgramData", "ProgramFiles", "ProgramFiles(x86)", "CLAUDE_CONFIG_DIR",
        "HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY",
    ];
    for name in KEEP {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let dir = std::env::temp_dir().join("versailles-claude-code");
    let _ = std::fs::create_dir_all(&dir);
    command.current_dir(dir);
    command
}

/// A model name is a short token ("claude-haiku-5-5", "sonnet", "opus[1m]"), never a flag.
pub fn valid_claude_model(model: &str) -> bool {
    model.len() <= 64
        && model.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && model.chars().all(|c| c.is_ascii_alphanumeric() || ".-_[]:@".contains(c))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaudeState {
    NotInstalled,
    SignedOut,
    Ready,
}

/// Asks `claude auth status --json` (a second or so); never reads the login itself.
pub fn claude_state() -> ClaudeState {
    let Some(program) = find_claude() else { return ClaudeState::NotInstalled };
    let mut command = claude_command(&program);
    command.args(["auth", "status", "--json"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(child) = spawn_hidden(&mut command) else { return ClaudeState::NotInstalled };
    let Ok(out) = child.wait_with_output() else { return ClaudeState::SignedOut };
    let text = String::from_utf8_lossy(&out.stdout);
    let signed_in = serde_json::from_str::<serde_json::Value>(text.trim()).ok().and_then(|v| v["loggedIn"].as_bool()).unwrap_or(false);
    if signed_in { ClaudeState::Ready } else { ClaudeState::SignedOut }
}

fn claude_message(user: &str, picture: Option<&Picture>) -> String {
    use serde_json::json;
    let mut blocks = Vec::new();
    if let Some(p) = picture {
        blocks.push(json!({ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": p.base64 } }));
    }
    blocks.push(json!({ "type": "text", "text": user }));
    json!({ "type": "user", "message": { "role": "user", "content": blocks } }).to_string()
}

fn claude_error(code: Option<&str>, status: Option<i64>, limit_rejected: bool) -> &'static str {
    const SIGN_IN: &str = "O Claude Code não está conectado. Abra o Terminal, rode claude uma vez e entre na sua conta.";
    const LIMIT: &str = "Você chegou ao limite de uso do seu plano do Claude. Espere o limite renovar ou use outro provedor.";
    const REJECTED: &str = "O Claude Code recusou o pedido. Confira o modelo escolhido em Ajustes › Provedores.";
    const DOWN: &str = "O Claude está indisponível agora. Tente de novo em instantes.";
    match code {
        Some("authentication_failed" | "oauth_org_not_allowed") => return SIGN_IN,
        Some("rate_limit" | "billing_error") => return LIMIT,
        Some("invalid_request" | "model_not_found") => return REJECTED,
        Some("server_error" | "overloaded" | "api_error") => return DOWN,
        _ => {}
    }
    if limit_rejected {
        return LIMIT;
    }
    match status {
        Some(401 | 403) => SIGN_IN,
        Some(429) => LIMIT,
        Some(s) if (400..500).contains(&s) => REJECTED,
        _ => DOWN,
    }
}

fn claude_code(
    model: &str,
    system: &str,
    user: &str,
    picture: Option<&Picture>,
    cancel: &Arc<AtomicBool>,
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<(), Failure> {
    if !crate::roster::claude_consent() {
        return Err(Failure::plain("Para usar a sua assinatura do Claude, aceite antes o aviso em Ajustes › Provedores."));
    }
    if !valid_claude_model(model) {
        return Err(Failure::plain("O Claude Code recusou o pedido. Confira o modelo escolhido em Ajustes › Provedores."));
    }
    let Some(program) = find_claude() else {
        return Err(Failure::plain("O Claude Code não está instalado. Instale com o comando que está em claude.com/claude-code e tente de novo."));
    };
    let mut command = claude_command(&program);
    command
        .args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--safe-mode",
            "--disable-slash-commands",
            "--no-session-persistence",
            "--permission-prompts",
            "none",
            "--model",
            model,
            "--system-prompt",
            system,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = spawn_hidden(&mut command)
        .map_err(|_| Failure::plain("O Claude Code não está instalado. Instale com o comando que está em claude.com/claude-code e tente de novo."))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(claude_message(user, picture).as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let Some(stdout) = child.stdout.take() else { return Err(Failure::plain("O Claude Code fechou antes de terminar a resposta. Tente de novo.")) };
    let child = Arc::new(Mutex::new(child));
    let watch = Watch::start(child.clone(), cancel, Duration::from_secs(90));
    let mut error_code: Option<String> = None;
    let mut limit_rejected = false;
    let mut outcome: Option<Result<(), Failure>> = None;
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        match v["type"].as_str().unwrap_or("") {
            "stream_event" => {
                let event = &v["event"];
                if event["type"] == "content_block_delta" && event["delta"]["type"] == "text_delta" {
                    if let Some(t) = event["delta"]["text"].as_str().filter(|t| !t.is_empty()) {
                        if !on_text(t) {
                            outcome = Some(Ok(()));
                            break;
                        }
                    }
                }
            }
            "assistant" => {
                if let Some(code) = v["error"].as_str().filter(|c| !c.is_empty()) {
                    error_code = Some(code.to_owned());
                }
            }
            "rate_limit_event" => {
                if v["rate_limit_info"]["status"] == "rejected" {
                    limit_rejected = true;
                }
            }
            "result" => {
                outcome = Some(if v["is_error"].as_bool() == Some(true) {
                    Err(Failure::plain(claude_error(error_code.as_deref(), v["api_error_status"].as_i64(), limit_rejected)))
                } else {
                    Ok(())
                });
                break;
            }
            _ => {}
        }
    }
    let timed_out = watch.timed_out.load(Ordering::SeqCst);
    watch.end(&child);
    if cancel.load(Ordering::SeqCst) {
        return Ok(());
    }
    match outcome {
        Some(result) => result,
        None if timed_out => Err(Failure::plain("O Claude demorou demais para responder.")),
        None => Err(Failure::plain("O Claude Code fechou antes de terminar a resposta. Tente de novo.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Picture {
        Picture { base64: "QUJD".into(), width: 10, height: 10, origin: (0, 0), scale: 1.0 }
    }

    #[test]
    fn wires_carry_the_picture_their_way() {
        let p = picture();
        let grok = build(Kind::Grok, "xai-k", "grok-4.7", "low", "S", "U", Some(&p));
        assert_eq!(grok.url, "https://api.x.ai/v1/chat/completions");
        assert_eq!(grok.body["messages"][1]["content"][1]["image_url"]["url"], "data:image/jpeg;base64,QUJD");
        assert_eq!(grok.body["reasoning_effort"], "low");
        let openai = build(Kind::OpenAI, "sk-1", "gpt-6-luna", "", "S", "U", None);
        assert!(openai.body.get("temperature").is_none() && openai.body["max_completion_tokens"] == 4000);
        assert_eq!(build(Kind::OpenAI, "sk-or-1", "m", "", "S", "U", None).url, "https://openrouter.ai/api/v1/chat/completions");
        let chatgpt = build(Kind::ChatGPT, "tok", "gpt-6.2-sol", "none", "S", "U", Some(&p));
        assert_eq!(chatgpt.body["input"][0]["content"][1]["type"], "input_image");
        assert_eq!(chatgpt.body["instructions"], "S");
        assert_eq!(chatgpt.body["store"], false);
        let claude = build(Kind::Anthropic, "k", "claude-haiku-5-5", "", "S", "U", Some(&p));
        assert_eq!(claude.body["messages"][0]["content"][0]["source"]["data"], "QUJD");
        assert_eq!(claude.body["thinking"]["type"], "disabled");
        assert!(claude.headers.iter().any(|h| h == "anthropic-version: 2023-06-01"));
        let gemini = build(Kind::Gemini, "k", "gemini-3.5-flash-lite", "low", "S", "U", Some(&p));
        assert!(gemini.url.ends_with("models/gemini-3.5-flash-lite:streamGenerateContent?alt=sse"));
        assert_eq!(gemini.body["contents"][0]["parts"][1]["inlineData"]["mimeType"], "image/jpeg");
        assert_eq!(gemini.body["generationConfig"]["thinkingConfig"]["thinkingLevel"], "low");
    }

    #[test]
    fn stream_events_are_read_per_wire() {
        let v = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        assert!(matches!(piece(Kind::Grok, &v(r#"{"choices":[{"delta":{"content":"oi"}}]}"#)), Piece::Text(t) if t == "oi"));
        assert!(matches!(piece(Kind::ChatGPT, &v(r#"{"type":"response.output_text.delta","delta":"a"}"#)), Piece::Text(t) if t == "a"));
        assert!(matches!(piece(Kind::ChatGPT, &v(r#"{"type":"response.completed"}"#)), Piece::Finished));
        assert!(matches!(piece(Kind::Anthropic, &v(r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"b"}}"#)), Piece::Text(t) if t == "b"));
        assert!(matches!(piece(Kind::Anthropic, &v(r#"{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"x"}}"#)), Piece::Nothing));
        assert!(matches!(piece(Kind::Gemini, &v(r#"{"candidates":[{"content":{"parts":[{"text":"hm","thought":true},{"text":"c"}]}}]}"#)), Piece::Text(t) if t == "c"));
    }

    #[test]
    fn refusals_choose_the_retry() {
        let f = http_failure(Kind::OpenAI, 400, r#"{"error":{"message":"This model does not support image input"}}"#, "m", true, false);
        assert_eq!(f.retry, Retry::WithoutImage);
        let f = http_failure(Kind::Grok, 400, r#"{"error":"Model grok-x does not support parameter reasoning_effort"}"#, "grok-x", false, true);
        assert_eq!(f.retry, Retry::WithoutEffort);
        assert_eq!(http_failure(Kind::ChatGPT, 401, "", "m", false, false).retry, Retry::NewToken);
        assert!(http_failure(Kind::Anthropic, 404, "", "claude-x", false, false).message.contains("claude-x"));
    }

    #[test]
    fn claude_models_and_errors() {
        assert!(valid_claude_model("claude-haiku-5-5") && valid_claude_model("opus[1m]"));
        assert!(!valid_claude_model("--dangerously") && !valid_claude_model("a b"));
        assert!(claude_error(Some("authentication_failed"), None, false).contains("não está conectado"));
        assert!(claude_error(None, Some(429), false).contains("limite"));
        let line = claude_message("oi", Some(&picture()));
        assert!(line.contains("\"type\":\"user\"") && line.contains("\"media_type\":\"image/jpeg\""));
    }
}
