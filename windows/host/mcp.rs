//! Ajustes › MCP: Model Context Protocol servers that give the planner tools. A local server is
//! a program speaking JSON-RPC over its stdin and stdout; a remote one answers Streamable HTTP,
//! reached through curl.exe with its token in the config on stdin. Nothing runs until a server
//! is tested or a request uses one of its tools, and a server left unused for two minutes is
//! stopped. The token and the environment variables live in the Windows Credential Manager;
//! `mcp.json` keeps the rest and the tool list of the last test, which the planner reads.

use crate::llm::config_string;
use crate::providers::{cred_delete, cred_read, cred_write};
use mui_runtime::native::SignalBridge;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROTOCOL: &str = "2025-06-18";
const CALL_SECONDS: u64 = 60;
const IDLE_SECONDS: u64 = 120;
/// Rows in the list on the MCP tab.
pub const SLOTS: usize = 6;
/// Tools the planner is told about, all servers together.
const PROMPT_TOOLS: usize = 40;
/// Characters of a tool result handed back to the planner.
pub const RESULT_MAX: usize = 3_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    /// The argument names and types, short: "path: string, recursive?: boolean".
    pub args: String,
    /// The server says it only reads (annotations.readOnlyHint).
    pub read_only: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    /// Lowercase letters, digits and hyphens: what the planner writes before the dot.
    pub id: String,
    pub name: String,
    /// A command line for a local server; empty for a remote one.
    pub command: String,
    /// The address of a remote server; empty for a local one.
    pub url: String,
    pub on: bool,
    /// Ask before every tool, not only the ones that change something.
    pub confirm: bool,
    pub tools: Vec<Tool>,
    /// The last test's result for the list ("12 ferramentas" or why it failed).
    pub checked: String,
}

impl Server {
    fn remote(&self) -> bool {
        !self.url.is_empty()
    }
    fn token_key(&self) -> String {
        format!("mcp-token:{}", self.id)
    }
    fn env_key(&self) -> String {
        format!("mcp-env:{}", self.id)
    }
}

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("mcp.json")
}

pub fn load() -> Vec<Server> {
    let v: Value = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let text = |o: &Value, k: &str| o[k].as_str().unwrap_or("").to_owned();
    v["servers"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| Server {
                    id: text(s, "id"),
                    name: text(s, "name"),
                    command: text(s, "command"),
                    url: text(s, "url"),
                    on: s["on"].as_bool().unwrap_or(true),
                    confirm: s["confirm"].as_bool().unwrap_or(true),
                    checked: text(s, "checked"),
                    tools: s["tools"]
                        .as_array()
                        .map(|t| {
                            t.iter()
                                .map(|t| Tool {
                                    name: text(t, "name"),
                                    description: text(t, "description"),
                                    args: text(t, "args"),
                                    read_only: t["readOnly"].as_bool().unwrap_or(false),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .filter(|s| !s.id.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn save(servers: &[Server]) {
    let list: Vec<Value> = servers
        .iter()
        .map(|s| {
            json!({
                "id": s.id, "name": s.name, "command": s.command, "url": s.url, "on": s.on, "confirm": s.confirm,
                "checked": s.checked,
                "tools": s.tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "args": t.args, "readOnly": t.read_only })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let _ = std::fs::create_dir_all(crate::tray::data_dir());
    if let Ok(text) = serde_json::to_string_pretty(&json!({ "servers": list })) {
        let _ = std::fs::write(path(), text + "\n");
    }
}

/// "Meu GitHub!" -> "meu-github"; unique among `taken`.
fn slug(name: &str, taken: &[String]) -> String {
    let mut base = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.ends_with('-') && !base.is_empty() {
            base.push('-');
        }
    }
    let base = base.trim_end_matches('-').chars().take(24).collect::<String>();
    let base = if base.is_empty() { "mcp".to_owned() } else { base };
    let mut id = base.clone();
    let mut n = 2;
    while taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Splits a command line the way a shell would: spaces apart, double quotes kept together.
fn split_command(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

/// "KEY=value" per line or separated by ";".
fn parse_env(text: &str) -> Vec<(String, String)> {
    text.split(['\n', ';'])
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .filter(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect()
}

// --- Sessions ---

enum Session {
    Local { child: Child, stdin: ChildStdin, lines: Receiver<String>, next: u64 },
    Remote { url: String, token: Option<String>, session: Option<String>, next: u64 },
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Session::Local { child, .. } = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn start(server: &Server) -> Result<Session, String> {
    if server.remote() {
        let token = cred_read(&server.token_key()).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        return Ok(Session::Remote { url: server.url.clone(), token, session: None, next: 1 });
    }
    let parts = split_command(&server.command);
    let Some(program) = parts.first() else { return Err("Falta o comando do servidor.".into()) };
    // npx, uvx and other scripts are .cmd files that only cmd.exe runs.
    let direct = program.to_ascii_lowercase().ends_with(".exe") || std::path::Path::new(program).is_file();
    let mut command = if direct {
        let mut c = Command::new(program);
        c.args(&parts[1..]);
        c
    } else {
        let mut c = Command::new("cmd.exe");
        c.arg("/d").arg("/c").args(&parts);
        c
    };
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(env) = cred_read(&server.env_key()) {
        for (k, v) in parse_env(&env) {
            command.env(k, v);
        }
    }
    crate::platform::no_window(&mut command);
    let mut child = command.spawn().map_err(|_| format!("Não consegui iniciar “{program}”. Confira se ele está instalado."))?;
    let stdin = child.stdin.take().ok_or("Sem entrada para o servidor.")?;
    let stdout = child.stdout.take().ok_or("Sem saída do servidor.")?;
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    Ok(Session::Local { child, stdin, lines, next: 1 })
}

impl Session {
    fn request(&mut self, method: &str, params: Value, seconds: u64) -> Result<Value, String> {
        let message = match self {
            Session::Local { next, .. } | Session::Remote { next, .. } => {
                let id = *next;
                *next += 1;
                (id, json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            }
        };
        let (id, body) = message;
        let reply = match self {
            Session::Local { stdin, lines, .. } => {
                writeln!(stdin, "{body}").and_then(|_| stdin.flush()).map_err(|_| "O servidor fechou.".to_owned())?;
                let deadline = Instant::now() + Duration::from_secs(seconds);
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    let line = lines.recv_timeout(left).map_err(|e| match e {
                        mpsc::RecvTimeoutError::Timeout => "O servidor demorou demais para responder.".to_owned(),
                        mpsc::RecvTimeoutError::Disconnected => "O servidor fechou antes de responder.".to_owned(),
                    })?;
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    if v["id"].as_u64() == Some(id) && v.get("method").is_none() {
                        break v;
                    }
                    // A request from the server (ping, sampling, roots): answered empty.
                    if v.get("method").is_some() && v.get("id").is_some() {
                        let answer = if v["method"] == "ping" {
                            json!({ "jsonrpc": "2.0", "id": v["id"], "result": {} })
                        } else {
                            json!({ "jsonrpc": "2.0", "id": v["id"], "error": { "code": -32601, "message": "not supported" } })
                        };
                        let _ = writeln!(stdin, "{answer}");
                        let _ = stdin.flush();
                    }
                }
            }
            Session::Remote { url, token, session, .. } => {
                let (text, new_session) = http_post(url, token.as_deref(), session.as_deref(), &body, seconds)?;
                if new_session.is_some() {
                    *session = new_session;
                }
                find_reply(&text, id).ok_or("Resposta inesperada do servidor.")?
            }
        };
        if let Some(e) = reply.get("error") {
            let m = e["message"].as_str().unwrap_or("erro");
            return Err(format!("O servidor respondeu: {}", m.chars().take(160).collect::<String>()));
        }
        Ok(reply["result"].clone())
    }

    fn notify(&mut self, method: &str) {
        let body = json!({ "jsonrpc": "2.0", "method": method });
        match self {
            Session::Local { stdin, .. } => {
                let _ = writeln!(stdin, "{body}");
                let _ = stdin.flush();
            }
            Session::Remote { url, token, session, .. } => {
                let _ = http_post(url, token.as_deref(), session.as_deref(), &body, 10);
            }
        }
    }

    fn initialize(&mut self) -> Result<(), String> {
        let params = json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": { "name": "Versailles", "version": env!("CARGO_PKG_VERSION") },
        });
        self.request("initialize", params, 30)?;
        self.notify("notifications/initialized");
        Ok(())
    }
}

/// The reply with `id` in a JSON body or an event stream.
fn find_reply(text: &str, id: u64) -> Option<Value> {
    let matches = |v: &Value| v["id"].as_u64() == Some(id);
    if let Ok(v) = serde_json::from_str::<Value>(text.trim()) {
        return match v {
            Value::Array(items) => items.into_iter().find(matches),
            v if matches(&v) => Some(v),
            _ => None,
        };
    }
    let mut data = String::new();
    for line in text.lines().chain(std::iter::once("")) {
        if let Some(d) = line.strip_prefix("data:") {
            data.push_str(d.trim_start());
        } else if line.trim().is_empty() && !data.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(&data) {
                if matches(&v) {
                    return Some(v);
                }
            }
            data.clear();
        }
    }
    None
}

/// One Streamable HTTP POST. The body and the session id come back; the token and the body go
/// to curl through its config on stdin.
fn http_post(url: &str, token: Option<&str>, session: Option<&str>, body: &Value, seconds: u64) -> Result<(String, Option<String>), String> {
    let mut config = format!(
        "url = {}\nheader = \"Content-Type: application/json\"\nheader = \"Accept: application/json, text/event-stream\"\nheader = \"MCP-Protocol-Version: {PROTOCOL}\"\n",
        config_string(url)
    );
    if let Some(t) = token {
        config += &format!("header = {}\n", config_string(&format!("Authorization: Bearer {t}")));
    }
    if let Some(s) = session {
        config += &format!("header = {}\n", config_string(&format!("Mcp-Session-Id: {s}")));
    }
    config += &format!("data-binary = {}\n", config_string(&body.to_string()));
    let mut command = Command::new("curl.exe");
    command
        .args(["-sS", "-N", "-D", "-", "--max-time", &seconds.to_string(), "--connect-timeout", "10", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::platform::no_window(&mut command);
    let mut child = command.spawn().map_err(|_| "curl.exe não encontrado neste PC.".to_owned())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child.wait_with_output().map_err(|_| "Não consegui falar com o servidor.".to_owned())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    // Headers first (maybe after a 100 Continue), then the body.
    let mut rest = text.as_str();
    let mut status = 0u16;
    let mut new_session = None;
    while rest.starts_with("HTTP/") {
        let end = rest.find("\r\n\r\n").map(|i| (i, 4)).or_else(|| rest.find("\n\n").map(|i| (i, 2)));
        let Some((i, skip)) = end else { break };
        let head = &rest[..i];
        status = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        for line in head.lines() {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("mcp-session-id") {
                    new_session = Some(v.trim().to_owned());
                }
            }
        }
        rest = &rest[i + skip..];
    }
    match status {
        200..=299 => Ok((rest.to_owned(), new_session)),
        0 => Err("Sem resposta do servidor. Verifique o endereço e a internet.".into()),
        401 | 403 => Err(format!("O servidor recusou o acesso (HTTP {status}). Confira o token.")),
        404 => Err("Esse endereço não tem um servidor MCP (HTTP 404).".into()),
        s => Err(format!("O servidor respondeu HTTP {s}.")),
    }
}

// --- Running servers ---

static POOL: Mutex<Option<HashMap<String, (Session, Instant)>>> = Mutex::new(None);

/// Runs `f` on the server's session, starting it when needed; it stops after a while unused.
fn with_session<T>(server: &Server, f: impl FnOnce(&mut Session) -> Result<T, String>) -> Result<T, String> {
    let taken = POOL.lock().ok().and_then(|mut p| p.get_or_insert_with(HashMap::new).remove(&server.id)).map(|(s, _)| s);
    let mut session = match taken {
        Some(s) => s,
        None => {
            let mut s = start(server)?;
            s.initialize()?;
            s
        }
    };
    let result = f(&mut session);
    if result.is_ok() {
        if let Ok(mut pool) = POOL.lock() {
            pool.get_or_insert_with(HashMap::new).insert(server.id.clone(), (session, Instant::now()));
        }
        let id = server.id.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(IDLE_SECONDS));
            if let Ok(mut pool) = POOL.lock() {
                let map = pool.get_or_insert_with(HashMap::new);
                if map.get(&id).is_some_and(|(_, used)| used.elapsed() >= Duration::from_secs(IDLE_SECONDS)) {
                    map.remove(&id);
                }
            }
        });
    }
    result
}

fn stop(id: &str) {
    if let Ok(mut pool) = POOL.lock() {
        pool.get_or_insert_with(HashMap::new).remove(id);
    }
}

/// "path: string, recursive?: boolean" from a JSON schema.
fn describe_args(schema: &Value) -> String {
    let required: Vec<&str> = schema["required"].as_array().map(|r| r.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
    let Some(props) = schema["properties"].as_object() else { return String::new() };
    props
        .iter()
        .take(12)
        .map(|(k, v)| {
            let kind = v["type"].as_str().map(str::to_owned).or_else(|| v["type"].as_array().and_then(|a| a.first()).and_then(|x| x.as_str()).map(str::to_owned)).unwrap_or_else(|| "any".into());
            format!("{k}{}: {kind}", if required.contains(&k.as_str()) { "" } else { "?" })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn list_tools(session: &mut Session) -> Result<Vec<Tool>, String> {
    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..20 {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let result = session.request("tools/list", params, 30)?;
        for t in result["tools"].as_array().cloned().unwrap_or_default() {
            let name = t["name"].as_str().unwrap_or("").to_owned();
            if name.is_empty() {
                continue;
            }
            let description: String = t["description"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
            tools.push(Tool { name, description, args: describe_args(&t["inputSchema"]), read_only: t["annotations"]["readOnlyHint"].as_bool().unwrap_or(false) });
        }
        cursor = result["nextCursor"].as_str().map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    Ok(tools)
}

/// Connects to the server, keeps its tool list and returns how many tools it has.
fn refresh(id: &str) -> Result<usize, String> {
    let mut servers = load();
    let server = servers.iter().find(|s| s.id == id).cloned().ok_or("Servidor não encontrado.")?;
    stop(id);
    let result = with_session(&server, list_tools);
    if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
        match &result {
            Ok(tools) => {
                s.tools = tools.clone();
                s.checked = format!("{} ferramenta{}", tools.len(), if tools.len() == 1 { "" } else { "s" });
            }
            Err(e) => s.checked = e.clone(),
        }
    }
    save(&servers);
    result.map(|t| t.len())
}

/// The tools the planner may use: on servers, as listed at their last test.
pub fn available() -> Vec<(Server, Tool)> {
    load().into_iter().filter(|s| s.on).flat_map(|s| s.tools.clone().into_iter().map(move |t| (s.clone(), t))).take(PROMPT_TOOLS).collect()
}

/// The planner's list: "- github.create_issue: Create an issue (args: repo: string, title: string)".
pub fn prompt_list() -> String {
    available()
        .iter()
        .map(|(s, t)| {
            let mut line = format!("- {}.{}", s.id, t.name);
            if !t.description.is_empty() {
                line += &format!(": {}", t.description.chars().take(160).collect::<String>());
            }
            if !t.args.is_empty() {
                line += &format!(" (args: {})", t.args);
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Runs one tool and returns its text result, cut short.
pub fn call(server: &Server, tool: &str, args: Value) -> Result<String, String> {
    let result = with_session(server, |s| s.request("tools/call", json!({ "name": tool, "arguments": args }), CALL_SECONDS))?;
    let mut text = String::new();
    for part in result["content"].as_array().cloned().unwrap_or_default() {
        match part["type"].as_str() {
            Some("text") => text += part["text"].as_str().unwrap_or(""),
            Some("resource") => text += part["resource"]["text"].as_str().unwrap_or(""),
            Some(other) => text += &format!("[{other}]"),
            None => {}
        }
        text.push('\n');
    }
    if text.trim().is_empty() {
        if let Some(s) = result.get("structuredContent") {
            text = s.to_string();
        }
    }
    let text: String = text.trim().chars().take(RESULT_MAX).collect();
    if result["isError"].as_bool() == Some(true) {
        return Err(format!("A ferramenta falhou: {}", text.chars().take(200).collect::<String>()));
    }
    Ok(if text.is_empty() { "(sem texto)".into() } else { text })
}

/// The servers in Claude Desktop's and Cursor's settings that are not here yet.
fn import() -> (usize, usize) {
    let mut files = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        files.push(std::path::PathBuf::from(appdata).join("Claude").join("claude_desktop_config.json"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        files.push(std::path::PathBuf::from(home).join(".cursor").join("mcp.json"));
    }
    let mut servers = load();
    let mut added = 0;
    let mut found = 0;
    for file in files {
        let Some(v) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
        let Some(map) = v["mcpServers"].as_object() else { continue };
        for (name, cfg) in map {
            found += 1;
            let url = cfg["url"].as_str().or_else(|| cfg["serverUrl"].as_str()).unwrap_or("").to_owned();
            let command = match cfg["command"].as_str() {
                Some(c) => {
                    let quote = |s: &str| if s.contains(' ') { format!("\"{s}\"") } else { s.to_owned() };
                    let args: Vec<String> = cfg["args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(quote).collect()).unwrap_or_default();
                    std::iter::once(quote(c)).chain(args).collect::<Vec<_>>().join(" ")
                }
                None => String::new(),
            };
            if (command.is_empty() && url.is_empty()) || servers.iter().any(|s| s.name == *name || (!command.is_empty() && s.command == command) || (!url.is_empty() && s.url == url)) {
                continue;
            }
            let taken: Vec<String> = servers.iter().map(|s| s.id.clone()).collect();
            let server = Server { id: slug(name, &taken), name: name.clone(), command, url, on: true, confirm: true, tools: Vec::new(), checked: "Não testado".into() };
            if let Some(env) = cfg["env"].as_object() {
                let text: Vec<String> = env.iter().filter_map(|(k, v)| v.as_str().map(|v| format!("{k}={v}"))).collect();
                if !text.is_empty() {
                    cred_write(&server.env_key(), &text.join("\n"));
                }
            }
            if let Some(headers) = cfg["headers"].as_object() {
                if let Some(t) = headers.get("Authorization").and_then(|v| v.as_str()) {
                    cred_write(&server.token_key(), t.trim_start_matches("Bearer ").trim());
                }
            }
            servers.push(server);
            added += 1;
        }
    }
    save(&servers);
    (added, found)
}

// --- The MCP tab ---

type Slot = Arc<Mutex<Option<(String, Result<usize, String>)>>>;

#[derive(Default)]
pub struct McpHost {
    shown: bool,
    /// The server open in the editor; empty for a new one.
    editing: Option<String>,
    test: Option<Slot>,
    ons: Vec<i32>,
    confirm: i32,
}

impl McpHost {
    fn fill(&mut self, b: &mut SignalBridge<'_>) {
        let servers = load();
        self.ons.clear();
        for k in 0..SLOTS {
            let n = k + 1;
            let s = servers.get(k);
            b.set(&format!("mcpN{n}"), s.map(|s| s.name.clone()).unwrap_or_default());
            b.set(&format!("mcpK{n}"), s.map(|s| if s.remote() { "Remoto (URL)" } else { "Comando local" }).unwrap_or(""));
            let status = match s {
                Some(s) if !s.on => "Desligado".to_owned(),
                Some(s) if s.checked.is_empty() => "Não testado".to_owned(),
                Some(s) => s.checked.clone(),
                None => String::new(),
            };
            b.set_i32(&format!("mcpG{n}"), i32::from(s.is_some_and(|s| s.on && !s.tools.is_empty())));
            b.set_i32(&format!("mcpR{n}"), i32::from(s.is_some_and(|s| s.remote())));
            b.set(&format!("mcpS{n}"), crate::i18n::tr(&status));
            let on = i32::from(s.is_some_and(|s| s.on));
            b.set_i32(&format!("mcpOn{n}"), on);
            self.ons.push(on);
        }
        b.set_i32("mcpCount", servers.len().min(SLOTS) as i32);
        let total: usize = servers.iter().filter(|s| s.on).map(|s| s.tools.len()).sum();
        b.set("mcpSummary", if servers.is_empty() { String::new() } else { format!("{total} ferramentas disponíveis para o Versailles.") });
    }

    fn open(&mut self, b: &mut SignalBridge<'_>, server: Option<&Server>) {
        self.editing = Some(server.map(|s| s.id.clone()).unwrap_or_default());
        let s = server.cloned().unwrap_or(Server { confirm: true, on: true, ..Default::default() });
        b.set("mcpName", s.name.clone());
        b.set_i32("mcpKind", i32::from(s.remote()));
        b.set("mcpCommand", s.command.clone());
        b.set("mcpUrl", s.url.clone());
        b.set("mcpEnv", "");
        b.set("mcpToken", "");
        let secrets = |key: String| cred_read(&key).map(|v| format!("{} caracteres salvos", v.len()));
        b.set("mcpSecret", if server.is_some() { secrets(s.env_key()).or_else(|| secrets(s.token_key())).unwrap_or_default() } else { String::new() });
        self.confirm = i32::from(s.confirm);
        b.set_i32("mcpConfirm", self.confirm);
        b.set("mcpNote", "");
        b.set("mcpTools", tool_names(&s));
        b.set_i32("mcpExisting", i32::from(server.is_some()));
        b.set_i32("mcpEditing", 1);
    }

    /// Saves the editor into `mcp.json`; the id of the saved server.
    fn store(&mut self, b: &mut SignalBridge<'_>) -> Result<String, String> {
        let name = b.get("mcpName").unwrap_or_default().trim().to_owned();
        let remote = b.get_i32("mcpKind") == 1;
        let command = b.get("mcpCommand").unwrap_or_default().trim().to_owned();
        let url = b.get("mcpUrl").unwrap_or_default().trim().to_owned();
        if name.is_empty() {
            return Err("Dê um nome ao servidor.".into());
        }
        if remote && !(url.starts_with("https://") || url.starts_with("http://localhost") || url.starts_with("http://127.0.0.1")) {
            return Err("O endereço precisa começar com https:// (ou http://localhost).".into());
        }
        if !remote && command.is_empty() {
            return Err("Escreva o comando que inicia o servidor.".into());
        }
        let mut servers = load();
        let id = match self.editing.as_deref() {
            Some(id) if !id.is_empty() => id.to_owned(),
            _ => slug(&name, &servers.iter().map(|s| s.id.clone()).collect::<Vec<_>>()),
        };
        let index = match servers.iter().position(|s| s.id == id) {
            Some(i) => i,
            None => {
                if servers.len() >= SLOTS {
                    return Err(format!("Cabem {SLOTS} servidores. Remova um para adicionar outro."));
                }
                servers.push(Server { id: id.clone(), on: true, ..Default::default() });
                servers.len() - 1
            }
        };
        let s = &mut servers[index];
        let changed = s.command != if remote { "" } else { command.as_str() } || s.url != if remote { url.as_str() } else { "" };
        s.name = name;
        s.command = if remote { String::new() } else { command };
        s.url = if remote { url } else { String::new() };
        s.confirm = b.get_i32("mcpConfirm") == 1;
        if changed {
            s.tools.clear();
            s.checked = "Não testado".into();
        }
        let env = b.get("mcpEnv").unwrap_or_default().trim().to_owned();
        let token = b.get("mcpToken").unwrap_or_default().trim().to_owned();
        if !env.is_empty() && !cred_write(&s.env_key(), &env) {
            return Err("Não foi possível salvar as variáveis no Gerenciador de Credenciais.".into());
        }
        if !token.is_empty() && !cred_write(&s.token_key(), &token) {
            return Err("Não foi possível salvar o token no Gerenciador de Credenciais.".into());
        }
        b.set("mcpEnv", "");
        b.set("mcpToken", "");
        save(&servers);
        stop(&id);
        self.editing = Some(id.clone());
        b.set_i32("mcpExisting", 1);
        Ok(id)
    }

    fn start_test(&mut self, b: &mut SignalBridge<'_>, id: String) {
        if self.test.is_some() {
            return;
        }
        b.set("mcpNote", "Conectando ao servidor…");
        let slot: Slot = Arc::new(Mutex::new(None));
        let out = slot.clone();
        std::thread::spawn(move || {
            let result = refresh(&id);
            if let Ok(mut g) = out.lock() {
                *g = Some((id, result));
            }
        });
        self.test = Some(slot);
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let visible = b.get_i32("screen") == 1 && b.get_i32("tab") == 12;
        if !visible {
            self.shown = false;
            return;
        }
        if !self.shown {
            self.shown = true;
            self.fill(b);
            if b.get_i32("mcpEditing") == 1 && self.editing.is_none() {
                b.set_i32("mcpEditing", 0);
            }
        }

        for k in 0..SLOTS.min(self.ons.len()) {
            let on = b.get_i32(&format!("mcpOn{}", k + 1));
            if on != self.ons[k] {
                let mut servers = load();
                if let Some(s) = servers.get_mut(k) {
                    s.on = on == 1;
                    if !s.on {
                        stop(&s.id);
                    }
                    save(&servers);
                }
                self.fill(b);
                break;
            }
        }

        let open = b.get_i32("mcpOpen");
        if open != 0 {
            b.set_i32("mcpOpen", 0);
            if open == 9 {
                self.open(b, None);
            } else {
                let servers = load();
                if let Some(s) = servers.get(open as usize - 1) {
                    self.open(b, Some(s));
                }
            }
        }

        if b.get_i32("mcpImport") == 1 {
            b.set_i32("mcpImport", 0);
            let (added, found) = import();
            b.set(
                "mcpListNote",
                match (added, found) {
                    (_, 0) => "Não achei servidores MCP no Claude Desktop nem no Cursor deste PC.".to_owned(),
                    (0, _) => "Os servidores do Claude Desktop e do Cursor já estão aqui.".to_owned(),
                    (n, _) => format!("Importei {n} servidor(es). Abra cada um e clique em Testar."),
                },
            );
            self.fill(b);
        }

        let action = b.get_i32("mcpAction");
        if action != 0 {
            b.set_i32("mcpAction", 0);
            match action {
                // Salvar
                1 => match self.store(b) {
                    Ok(_) => {
                        b.set("mcpNote", "Salvo. Clique em Testar para ver as ferramentas.");
                        self.fill(b);
                    }
                    Err(e) => b.set("mcpNote", e),
                },
                // Testar (salva antes)
                2 => match self.store(b) {
                    Ok(id) => self.start_test(b, id),
                    Err(e) => b.set("mcpNote", e),
                },
                // Remover
                3 => {
                    if let Some(id) = self.editing.take().filter(|id| !id.is_empty()) {
                        stop(&id);
                        let mut servers = load();
                        if let Some(s) = servers.iter().find(|s| s.id == id) {
                            cred_delete(&s.env_key());
                            cred_delete(&s.token_key());
                        }
                        servers.retain(|s| s.id != id);
                        save(&servers);
                    }
                    b.set_i32("mcpEditing", 0);
                    self.fill(b);
                }
                // Voltar
                _ => {
                    self.editing = None;
                    b.set_i32("mcpEditing", 0);
                    self.fill(b);
                }
            }
        }

        let finished = self.test.as_ref().and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
        if let Some((id, result)) = finished {
            self.test = None;
            let server = load().into_iter().find(|s| s.id == id);
            match result {
                Ok(n) => b.set("mcpNote", format!("Conectado: {n} ferramenta{}.", if n == 1 { "" } else { "s" })),
                Err(e) => b.set("mcpNote", e),
            }
            if let Some(s) = server {
                b.set("mcpTools", tool_names(&s));
            }
            self.fill(b);
        } else if self.test.is_some() {
            b.keep_animating();
        }
    }
}

fn tool_names(s: &Server) -> String {
    if s.tools.is_empty() {
        return String::new();
    }
    let names: Vec<&str> = s.tools.iter().take(14).map(|t| t.name.as_str()).collect();
    let more = s.tools.len().saturating_sub(names.len());
    format!("Ferramentas: {}{}", names.join(", "), if more > 0 { format!(" e mais {more}") } else { String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_ids_and_replies() {
        assert_eq!(split_command(r#"npx -y "@scope/server" "C:\My Docs""#), ["npx", "-y", "@scope/server", r"C:\My Docs"]);
        assert_eq!(slug("Meu GitHub!", &[]), "meu-github");
        assert_eq!(slug("Meu GitHub!", &["meu-github".into()]), "meu-github-2");
        assert_eq!(parse_env("A=1; B_2 = dois\nbad key=x"), [("A".into(), "1".into()), ("B_2".into(), "dois".into())]);
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"ok\":true}}\n\n";
        assert_eq!(find_reply(sse, 3).unwrap()["result"]["ok"], true);
        assert!(find_reply("{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}", 3).is_none());
        let schema = json!({ "properties": { "path": { "type": "string" }, "deep": { "type": "boolean" } }, "required": ["path"] });
        let args = describe_args(&schema);
        assert!(args.contains("path: string") && args.contains("deep?: boolean"), "{args}");
    }
}
