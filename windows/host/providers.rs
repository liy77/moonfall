use mui_runtime::native::SignalBridge;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// --- Windows Credential Manager (advapi32.dll) ---

const CRED_TYPE_GENERIC: u32 = 1;
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

#[repr(C)]
struct CredentialW {
    flags: u32,
    cred_type: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: u64,
    credential_blob_size: u32,
    credential_blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[cfg(target_os = "windows")]
#[link(name = "advapi32")]
extern "system" {
    fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
    fn CredReadW(
        target_name: *const u16,
        cred_type: u32,
        flags: u32,
        credential: *mut *mut CredentialW,
    ) -> i32;
    fn CredFree(buffer: *mut c_void);
    fn CredDeleteW(target_name: *const u16, cred_type: u32, flags: u32) -> i32;
}

// --- CNG (bcrypt.dll) for the login verifier ---

const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
const BCRYPT_SHA256_ALG_HANDLE: usize = 0x41;

#[cfg(target_os = "windows")]
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(alg: *mut c_void, buf: *mut u8, len: u32, flags: u32) -> i32;
    fn BCryptHash(
        alg: usize,
        secret: *const u8,
        secret_len: u32,
        input: *const u8,
        input_len: u32,
        output: *mut u8,
        output_len: u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
fn random_bytes<const N: usize>() -> Option<[u8; N]> {
    let mut buf = [0u8; N];
    let status = unsafe {
        BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    (status == 0).then_some(buf)
}

#[cfg(not(target_os = "windows"))]
fn random_bytes<const N: usize>() -> Option<[u8; N]> {
    use std::io::Read;
    let mut buf = [0u8; N];
    std::fs::File::open("/dev/urandom").ok()?.read_exact(&mut buf).ok()?;
    Some(buf)
}

#[cfg(target_os = "windows")]
fn sha256(input: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    let status = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, input.as_ptr(), input.len() as u32, out.as_mut_ptr(), 32)
    };
    (status == 0).then_some(out)
}

#[cfg(not(target_os = "windows"))]
fn sha256(input: &[u8]) -> Option<[u8; 32]> {
    let mut child = Command::new(if cfg!(target_os = "macos") { "shasum" } else { "sha256sum" })
        .args(if cfg!(target_os = "macos") { &["-a", "256"][..] } else { &[][..] })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(input).ok()?;
    let out = child.wait_with_output().ok()?;
    let hex = String::from_utf8(out.stdout).ok()?;
    let hex = hex.split_whitespace().next()?;
    if hex.len() != 64 {
        return None;
    }
    let mut digest = [0u8; 32];
    for i in 0..32 {
        digest[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(digest)
}

fn base64url(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 2);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(T[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(T[n as usize & 63] as char);
        }
    }
    out
}

fn uuid_v4() -> Option<String> {
    let mut b = random_bytes::<16>()?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Some(format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]))
}

fn json_string(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let rest = &body[body.find(&needle)? + needle.len()..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_owned()).filter(|s| !s.is_empty())
}

// --- Grok Build account login (deep-link login with a PKCE verifier) ---

const GROK_HOST: &str = "api.cursor.sh";
const GROK_LOGIN_URL: &str = "https://cursor.com/loginDeepControl";
const GROK_POLL_URL: &str = "https://api2.cursor.sh/auth/poll";
const GROK_PROFILE_URL: &str = "https://api2.cursor.sh/auth/full_stripe_profile";

enum LoginOutcome {
    Connected,
    Failed(String),
}

struct GrokLogin {
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    result: Arc<Mutex<Option<LoginOutcome>>>,
}

impl GrokLogin {
    fn start() -> Result<Self, String> {
        let verifier = base64url(&random_bytes::<32>().ok_or("Não foi possível gerar o código de login.")?);
        let challenge = base64url(&sha256(verifier.as_bytes()).ok_or("Não foi possível gerar o código de login.")?);
        let uuid = uuid_v4().ok_or("Não foi possível gerar o código de login.")?;
        open_browser(&format!("{GROK_LOGIN_URL}?challenge={challenge}&uuid={uuid}&mode=login"));
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));
        let (c, r) = (cancelled.clone(), result.clone());
        thread::spawn(move || {
            let outcome = poll_grok_login(&uuid, &verifier, &c);
            if let (Some(outcome), Ok(mut slot)) = (outcome, r.lock()) {
                *slot = Some(outcome);
            }
        });
        Ok(Self { cancelled, result })
    }
}

impl Drop for GrokLogin {
    fn drop(&mut self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

fn poll_grok_login(
    uuid: &str,
    verifier: &str,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Option<LoginOutcome> {
    let url = format!("{GROK_POLL_URL}?uuid={uuid}&verifier={verifier}");
    // The browser page stays valid for a few minutes; poll every 2 s.
    for _ in 0..150 {
        for _ in 0..20 {
            if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                return None;
            }
            thread::sleep(std::time::Duration::from_millis(100));
        }
        let Ok(out) = Command::new("curl.exe")
            .args(["-s", "--max-time", "10", &url])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        else {
            return Some(LoginOutcome::Failed("curl.exe não encontrado neste PC.".into()));
        };
        let body = String::from_utf8_lossy(&out.stdout);
        if let Some(token) = json_string(&body, "accessToken") {
            if !cred_write(GROK_HOST, &token) {
                return Some(LoginOutcome::Failed(
                    "Login feito, mas não foi possível salvar no Gerenciador de Credenciais.".into(),
                ));
            }
            if let Some(refresh) = json_string(&body, "refreshToken") {
                cred_write("api.cursor.sh.refresh", &refresh);
            }
            return Some(LoginOutcome::Connected);
        }
    }
    Some(LoginOutcome::Failed("O login expirou. Clique em Entrar com Grok Build de novo.".into()))
}

// --- ChatGPT account login (OAuth 2.0 PKCE + loopback callback, matching ChatGPTSignIn.swift) ---

const CHATGPT_HOST: &str = "chatgpt.com";
const CHATGPT_AUTH_URL: &str = "https://auth.openai.com/api/accounts/authorize";
const CHATGPT_TOKEN_URL: &str = "https://auth.openai.com/api/accounts/oauth/token";
const CHATGPT_REVOKE_URL: &str = "https://auth.openai.com/api/accounts/oauth/revoke";
const CHATGPT_RESOURCE: &str = "https://api.openai.com/v1";
const CHATGPT_SCOPE: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const CHATGPT_REG_CLIENT_ID: &str = "dynamic_agent_client";
const CHATGPT_CALLBACK_PATH: &str = "/auth/callback";

enum ChatGPTOutcome {
    Connected(String),
    Failed(String),
}

struct ChatGPTLogin {
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    result: Arc<Mutex<Option<ChatGPTOutcome>>>,
}

fn form_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn form_encode(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", form_encode_component(k), form_encode_component(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = &s[i + 1..i + 3];
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(pair), String::new()),
        })
        .collect()
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    if ab.len() != bb.len() {
        return false;
    }
    ab.iter().zip(bb).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn base64url_decode(s: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = s.bytes().filter(|&b| b != b'=').collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() > 2 {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() > 3 {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

fn jwt_email(id_token: &str) -> Option<String> {
    let payload = id_token.split('.').nth(1)?;
    let bytes = base64url_decode(payload)?;
    let text = String::from_utf8(bytes).ok()?;
    json_string(&text, "email")
}

fn respond_http(stream: &mut TcpStream, status: u16, text: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let page = format!(
        "<!doctype html><html lang=\"pt-BR\"><meta charset=\"utf-8\"><title>Versailles</title>\
         <body style=\"font:17px -apple-system,Segoe UI,sans-serif;margin:20vh auto;max-width:28em;text-align:center\">\
         <p>{text}</p></body></html>"
    );
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\n\
         Connection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn post_form(url: &str, body: &str) -> Result<(u16, String), String> {
    let mut child = Command::new("curl.exe")
        .args([
            "-sS",
            "--max-time",
            "30",
            "-w",
            "\n%{http_code}",
            "-H",
            "Content-Type: application/x-www-form-urlencoded",
            "-H",
            "Accept: application/json",
            "--data-binary",
            "@-",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "curl.exe não encontrado neste PC.".to_owned())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|_| "O ChatGPT não concluiu o login. Confira sua internet e tente de novo.".to_owned())?;
    let raw = String::from_utf8_lossy(&out.stdout);
    let (resp_body, code_str) = raw.rsplit_once('\n').unwrap_or(("", raw.trim()));
    let code = code_str.trim().parse::<u16>().unwrap_or(0);
    Ok((code, resp_body.to_owned()))
}

impl ChatGPTLogin {
    fn start() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|_| "Não foi possível preparar o retorno do navegador. Tente de novo.".to_owned())?;
        let port = listener
            .local_addr()
            .map_err(|_| "Não foi possível preparar o retorno do navegador. Tente de novo.".to_owned())?
            .port();
        let _ = listener.set_nonblocking(true);
        let redirect_uri = format!("http://127.0.0.1:{port}{CHATGPT_CALLBACK_PATH}");

        let verifier = base64url(&random_bytes::<32>().ok_or("Não foi possível gerar o código de login.")?);
        let challenge = base64url(&sha256(verifier.as_bytes()).ok_or("Não foi possível gerar o código de login.")?);
        let state = base64url(&random_bytes::<32>().ok_or("Não foi possível gerar o código de login.")?);
        let nonce = base64url(&random_bytes::<32>().ok_or("Não foi possível gerar o código de login.")?);

        let host_id = cred_read("chatgpt.com.host_id").unwrap_or_else(|| {
            let id = format!("urn:uuid:{}", uuid_v4().unwrap_or_else(|| "00000000-0000-4000-8000-000000000000".into()));
            cred_write("chatgpt.com.host_id", &id);
            id
        });
        let saved_client_id = cred_read("chatgpt.com.client_id");
        let client_id_param = saved_client_id.as_deref().unwrap_or(CHATGPT_REG_CLIENT_ID);

        let mut fields: Vec<(&str, &str)> = vec![
            ("client_id", client_id_param),
            ("ext_agent_host_id", &host_id),
            ("response_type", "code"),
            ("redirect_uri", &redirect_uri),
            ("scope", CHATGPT_SCOPE),
            ("resource", CHATGPT_RESOURCE),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ];
        if saved_client_id.is_none() {
            fields.push(("agent_name_hint", "Versailles"));
        }
        let url = format!("{CHATGPT_AUTH_URL}?{}", form_encode(&fields));
        open_browser(&url);

        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));
        let (c, r) = (cancelled.clone(), result.clone());
        thread::spawn(move || {
            let outcome = run_chatgpt_callback(
                listener,
                &redirect_uri,
                &state,
                &verifier,
                saved_client_id,
                &c,
            );
            if let (Some(outcome), Ok(mut slot)) = (outcome, r.lock()) {
                *slot = Some(outcome);
            }
        });
        Ok(Self { cancelled, result })
    }
}

impl Drop for ChatGPTLogin {
    fn drop(&mut self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

fn run_chatgpt_callback(
    listener: TcpListener,
    redirect_uri: &str,
    expected_state: &str,
    verifier: &str,
    saved_client_id: Option<String>,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Option<ChatGPTOutcome> {
    let deadline = Instant::now() + Duration::from_secs(300);
    let params = loop {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            return None;
        }
        if Instant::now() >= deadline {
            return Some(ChatGPTOutcome::Failed(
                "O login passou de 5 minutos e foi encerrado. Tente de novo.".into(),
            ));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let first_line = head.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let target = parts.next().unwrap_or("");
                let (path, query) = target.split_once('?').unwrap_or((target, ""));
                if method != "GET" || path != CHATGPT_CALLBACK_PATH {
                    respond_http(&mut stream, 404, "Página não encontrada.");
                    continue;
                }
                let q = parse_query(query);
                let state_ok = q
                    .iter()
                    .find(|(k, _)| k == "state")
                    .is_some_and(|(_, v)| constant_time_eq(v, expected_state));
                if !state_ok {
                    respond_http(&mut stream, 400, "Este pedido de login não é válido.");
                    continue;
                }
                respond_http(
                    &mut stream,
                    200,
                    "Tudo certo. Pode fechar esta página e voltar ao Versailles.",
                );
                break q;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(100));
            }
            Err(_) => {
                return Some(ChatGPTOutcome::Failed(
                    "Não foi possível preparar o retorno do navegador. Tente de novo.".into(),
                ));
            }
        }
    };

    if let Some((_, err)) = params.iter().find(|(k, _)| k == "error") {
        let msg = if err == "access_denied" {
            "O acesso não foi autorizado no ChatGPT."
        } else {
            "O ChatGPT não concluiu o login. Confira sua internet e tente de novo."
        };
        return Some(ChatGPTOutcome::Failed(msg.into()));
    }
    let Some((_, code)) = params.iter().find(|(k, _)| k == "code").filter(|(_, v)| !v.is_empty()) else {
        return Some(ChatGPTOutcome::Failed(
            "A resposta do login não passou na verificação de segurança. Tente de novo.".into(),
        ));
    };
    let returned_client_id = params
        .iter()
        .find(|(k, _)| k == "client_id")
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_empty());
    let client_id = match (saved_client_id, returned_client_id) {
        (Some(saved), _) => saved,
        (None, Some(ret)) if ret != CHATGPT_REG_CLIENT_ID => {
            cred_write("chatgpt.com.client_id", &ret);
            ret
        }
        _ => {
            return Some(ChatGPTOutcome::Failed(
                "A resposta do login não passou na verificação de segurança. Tente de novo.".into(),
            ));
        }
    };

    let body = form_encode(&[
        ("grant_type", "authorization_code"),
        ("client_id", &client_id),
        ("code", code),
        ("code_verifier", verifier),
        ("redirect_uri", redirect_uri),
        ("resource", CHATGPT_RESOURCE),
    ]);
    let (status, resp) = match post_form(CHATGPT_TOKEN_URL, &body) {
        Ok(v) => v,
        Err(e) => return Some(ChatGPTOutcome::Failed(e)),
    };
    if status != 200 {
        return Some(ChatGPTOutcome::Failed(
            "O ChatGPT não concluiu o login. Confira sua internet e tente de novo.".into(),
        ));
    }
    let Some(access) = json_string(&resp, "access_token") else {
        return Some(ChatGPTOutcome::Failed(
            "A resposta do login não passou na verificação de segurança. Tente de novo.".into(),
        ));
    };
    if !cred_write(CHATGPT_HOST, &access) {
        return Some(ChatGPTOutcome::Failed(
            "Login feito, mas não foi possível salvar no Gerenciador de Credenciais.".into(),
        ));
    }
    if let Some(refresh) = json_string(&resp, "refresh_token") {
        cred_write("chatgpt.com.refresh", &refresh);
    }
    let email = json_string(&resp, "id_token")
        .and_then(|t| jwt_email(&t))
        .unwrap_or_default();
    if !email.is_empty() {
        cred_write("chatgpt.com.email", &email);
    }
    Some(ChatGPTOutcome::Connected(email))
}

/// Trades the saved refresh token for a new access token (the old one expired). A refusal that
/// ends the session clears the login, so the person is asked to sign in again.
pub(crate) fn chatgpt_refresh() -> Result<(), String> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _one_at_a_time = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let refresh = cred_read("chatgpt.com.refresh").ok_or("Entre de novo com o ChatGPT.")?;
    let client_id = cred_read("chatgpt.com.client_id").unwrap_or_else(|| CHATGPT_REG_CLIENT_ID.to_owned());
    let body = form_encode(&[
        ("grant_type", "refresh_token"),
        ("client_id", &client_id),
        ("refresh_token", &refresh),
        ("resource", CHATGPT_RESOURCE),
    ]);
    let (code, resp) = post_form(CHATGPT_TOKEN_URL, &body)?;
    if code == 200 {
        let access = json_string(&resp, "access_token").ok_or("Entre de novo com o ChatGPT.")?;
        if !cred_write(CHATGPT_HOST, &access) {
            return Err("Não foi possível salvar no Gerenciador de Credenciais.".into());
        }
        if let Some(new_refresh) = json_string(&resp, "refresh_token") {
            cred_write("chatgpt.com.refresh", &new_refresh);
        }
        return Ok(());
    }
    let ends = ["invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"];
    if ends.iter().any(|c| resp.contains(c)) {
        cred_delete(CHATGPT_HOST);
        cred_delete("chatgpt.com.refresh");
    }
    Err("Entre de novo com o ChatGPT.".into())
}

fn revoke_chatgpt_async(refresh: String, client_id: String) {
    thread::spawn(move || {
        let body = form_encode(&[
            ("token", &refresh),
            ("token_type_hint", "refresh_token"),
            ("client_id", &client_id),
        ]);
        let _ = post_form(CHATGPT_REVOKE_URL, &body);
    });
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn cred_target(host: &str) -> String {
    format!("Versailles:{host}")
}

#[cfg(target_os = "windows")]
pub(crate) fn cred_write(host: &str, secret: &str) -> bool {
    let mut target = wide(&cred_target(host));
    let mut user = wide("versailles");
    let mut blob = secret.as_bytes().to_vec();
    let cred = CredentialW {
        flags: 0,
        cred_type: CRED_TYPE_GENERIC,
        target_name: target.as_mut_ptr(),
        comment: std::ptr::null_mut(),
        last_written: 0,
        credential_blob_size: blob.len() as u32,
        credential_blob: blob.as_mut_ptr(),
        persist: CRED_PERSIST_LOCAL_MACHINE,
        attribute_count: 0,
        attributes: std::ptr::null_mut(),
        target_alias: std::ptr::null_mut(),
        user_name: user.as_mut_ptr(),
    };
    unsafe { CredWriteW(&cred, 0) != 0 }
}

#[cfg(target_os = "windows")]
pub(crate) fn cred_read(host: &str) -> Option<String> {
    let target = wide(&cred_target(host));
    let mut ptr: *mut CredentialW = std::ptr::null_mut();
    let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
    if ok == 0 || ptr.is_null() {
        return None;
    }
    let res = unsafe {
        let c = &*ptr;
        if c.credential_blob.is_null() || c.credential_blob_size == 0 {
            None
        } else {
            let slice = std::slice::from_raw_parts(c.credential_blob, c.credential_blob_size as usize);
            String::from_utf8(slice.to_vec()).ok()
        }
    };
    unsafe { CredFree(ptr.cast()) };
    res
}

#[cfg(target_os = "windows")]
pub(crate) fn cred_delete(host: &str) {
    let target = wide(&cred_target(host));
    unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
}

#[cfg(not(target_os = "windows"))]
fn cred_file(host: &str) -> std::path::PathBuf {
    let safe: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    crate::platform::data_dir().join("secrets").join(safe)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn cred_write(host: &str, secret: &str) -> bool {
    let p = cred_file(host);
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&p, secret.as_bytes()).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    true
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn cred_read(host: &str) -> Option<String> {
    std::fs::read_to_string(cred_file(host)).ok()
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn cred_delete(host: &str) {
    let _ = std::fs::remove_file(cred_file(host));
}

fn cred_exists(host: &str) -> bool {
    cred_read(host).is_some_and(|s| !s.trim().is_empty())
}

// --- Provider metadata & connection testing ---

const KNOWN_HOSTS: &[(&str, &str)] = &[
    ("api.cursor.sh", "stGrok"),
    ("chatgpt.com", "stChatGPT"),
    ("jev.dev", "stJev"),
    ("generativelanguage.googleapis.com", "stGemini"),
    ("opencode.ai", "stOpenCode"),
    ("api.quebragalho.dev", "stQuebraGalho"),
    ("api.openai.com", "stOpenAI"),
    (XAI_HOST, "stXai"),
];

/// The agent's planner calls Grok through the xAI API with a key the person pastes; the
/// Grok Build account token only identifies the account and cannot generate text.
const XAI_HOST: &str = "api.x.ai";

pub fn xai_key() -> Option<String> {
    cred_read(XAI_HOST).map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())
}

fn save_xai_key(b: &mut SignalBridge<'_>, key: &str) -> bool {
    if !key.starts_with("xai-") || key.len() < 20 || key.contains(char::is_whitespace) {
        b.set("providerNote", "Essa não parece uma chave da xAI (começa com xai-). Gere uma em console.x.ai.");
        return false;
    }
    if !cred_write(XAI_HOST, key) {
        b.set("providerNote", "Não foi possível salvar no Gerenciador de Credenciais.");
        return false;
    }
    b.set("apiKey", "");
    b.set("stXai", "Chave salva");
    true
}

fn signal_for_host(host: &str) -> Option<&'static str> {
    KNOWN_HOSTS.iter().find(|(h, _)| *h == host).map(|(_, s)| *s)
}

fn test_endpoint(host: &str, key: &str) -> (&'static str, String) {
    match host {
        "api.cursor.sh" => (
            GROK_PROFILE_URL,
            format!("header = \"Authorization: Bearer {key}\"\n"),
        ),
        XAI_HOST => ("https://api.x.ai/v1/models", format!("header = \"Authorization: Bearer {key}\"\n")),
        "api.openai.com" | "chatgpt.com" => (
            "https://api.openai.com/v1/models",
            format!("header = \"Authorization: Bearer {key}\"\n"),
        ),
        "generativelanguage.googleapis.com" => (
            "https://generativelanguage.googleapis.com/v1beta/models",
            format!("header = \"x-goog-api-key: {key}\"\n"),
        ),
        "opencode.ai" => (
            "https://opencode.ai/inference/openai/v1/models",
            format!("header = \"Authorization: Bearer {key}\"\n"),
        ),
        "api.quebragalho.dev" => (
            "https://api.quebragalho.dev/v1/models",
            format!("header = \"Authorization: Bearer {key}\"\n"),
        ),
        "api.anthropic.com" => (
            "https://api.anthropic.com/v1/models",
            format!("header = \"x-api-key: {key}\"\nheader = \"anthropic-version: 2023-06-01\"\n"),
        ),
        _ => (
            "https://api.typesafe.ai/v1/models",
            format!("header = \"Authorization: Bearer {key}\"\n"),
        ),
    }
}

/// One curl call with its headers (and body) in a config read from stdin, so the key never
/// reaches argv. The status code and the body, or None without curl.
fn curl_config(url: &str, cfg: &str, body: Option<&serde_json::Value>) -> Option<(String, String)> {
    let mut cfg = cfg.to_owned();
    if let Some(body) = body {
        let text = body.to_string().replace('\\', "\\\\").replace('"', "\\\"");
        cfg.push_str("header = \"Content-Type: application/json\"\n");
        cfg.push_str(&format!("data-binary = \"{text}\"\n"));
    }
    let mut child = Command::new("curl.exe")
        .args(["-sS", "--max-time", "15", "-w", "\n%{http_code}", "-K", "-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    Some((code.trim().to_owned(), body.to_owned()))
}

/// The message an API put in its error body, cut short.
fn server_message(body: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let m = json.pointer("/error/message").or_else(|| json.get("message")).or_else(|| json.get("error")).or_else(|| json.get("detail"))?;
    let text = m.as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(160).collect())
}

/// TypeSafe has no free endpoint, so Jev is tested with the call the app makes: one tiny
/// `systemone` question.
fn jev_test(key: &str) -> (bool, String) {
    let body = serde_json::json!({
        "model": "jev-1.16.0",
        "state": { "text": "ping" },
        "questions": { "ping": { "type": "noul", "instructions": "Is `text` the word ping? 1 means yes." } },
    });
    let cfg = format!("header = \"Authorization: Bearer {key}\"\n");
    let Some((code, reply)) = curl_config("https://api.typesafe.ai/v1/systemone", &cfg, Some(&body)) else {
        return (false, "curl.exe não encontrado neste PC.".into());
    };
    let said = server_message(&reply).map(|m| format!(" O servidor disse: \u{201c}{m}\u{201d}")).unwrap_or_default();
    match code.as_str() {
        "200" | "201" => (true, "Conectado com sucesso.".into()),
        "401" | "403" => (false, format!("A TypeSafe recusou esta chave (HTTP {code}).{said} Gere ou copie de novo em typesafe.ai e cole aqui.")),
        "000" | "" => (false, "Sem resposta do servidor. Verifique sua internet.".into()),
        _ => (false, format!("A TypeSafe respondeu HTTP {code}.{said}")),
    }
}

/// Whether a Gemini model thinks, from its model page. None when the page did not say.
pub fn gemini_thinks(model: &str) -> Option<bool> {
    let key = cred_read("generativelanguage.googleapis.com").map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())?;
    let id: String = model.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_')).collect();
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{id}");
    let (code, body) = curl_config(&url, &format!("header = \"x-goog-api-key: {key}\"\n"), None)?;
    if code != "200" {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    Some(json.get("thinking").and_then(|v| v.as_bool()).unwrap_or(false))
}

fn run_http_test(host: &str, key: &str) -> (bool, String) {
    if host == "jev.dev" {
        return jev_test(key);
    }
    let (url, cfg) = test_endpoint(host, key);
    let mut child = match Command::new("curl.exe")
        .args(["-sS", "-o", "NUL", "-w", "%{http_code}", "--max-time", "10", "-K", "-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return (false, "curl.exe não encontrado neste PC.".into()),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let Ok(out) = child.wait_with_output() else {
        return (false, "Não foi possível testar a conexão.".into());
    };
    let code = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    match code.as_str() {
        "200" | "201" | "204" => (true, "Conectado com sucesso.".into()),
        "401" | "403" => (false, format!("Chave recusada pelo servidor (HTTP {code}).")),
        "400" if host == XAI_HOST => (false, "A xAI recusou a chave (HTTP 400).".into()),
        "000" | "" => (false, "Sem resposta do servidor. Verifique sua internet.".into()),
        _ => (false, format!("Servidor respondeu HTTP {code}.")),
    }
}

/// The model ids a provider offers to the saved key (`GET /models`), like "Listar modelos" on
/// macOS. Grok Build acts through the xAI API, so its list is xAI's. Runs off the UI thread.
pub fn list_models(host: &str) -> Result<Vec<String>, String> {
    let host = if host == GROK_HOST { XAI_HOST } else { host };
    if host == "claude.ai" {
        // Claude Code takes these names; the larger ones by its own aliases.
        return Ok(vec!["claude-haiku-5-5".into(), "sonnet".into(), "opus".into()]);
    }
    if host == "chatgpt.com" {
        return Err("Esse plano não publica a lista de modelos.".into());
    }
    if host == "jev.dev" {
        return Ok(vec!["jev-1.16.0".into(), "jev-1.16".into(), "jev-1.14".into()]);
    }
    let key = cred_read(host).map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
    let Some(key) = key else {
        return Err("Salve a chave deste provedor para ver os modelos dele.".into());
    };
    let (url, cfg) = match host {
        "api.anthropic.com" => (
            "https://api.anthropic.com/v1/models?limit=1000",
            format!("header = \"x-api-key: {key}\"\nheader = \"anthropic-version: 2023-06-01\"\n"),
        ),
        "generativelanguage.googleapis.com" => (
            "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000",
            format!("header = \"x-goog-api-key: {key}\"\n"),
        ),
        _ => test_endpoint(host, &key),
    };
    let mut child = Command::new("curl.exe")
        .args(["-sS", "--max-time", "15", "-w", "\n%{http_code}", "-K", "-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "curl.exe não encontrado neste PC.".to_owned())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let out = child.wait_with_output().map_err(|_| "Não foi possível falar com o provedor.".to_owned())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_ref()));
    match code.trim() {
        "200" => {}
        "401" | "403" => return Err("O provedor recusou a chave salva.".into()),
        "400" if host == XAI_HOST => return Err("A xAI recusou a chave salva.".into()),
        "000" | "" => return Err("Sem resposta do provedor. Verifique sua internet.".into()),
        other => return Err(format!("O provedor respondeu HTTP {other}.")),
    }
    let json: serde_json::Value = serde_json::from_str(body).map_err(|_| "Resposta inesperada do provedor.".to_owned())?;
    let items = json.get("data").or_else(|| json.get("models")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let generates = |m: &serde_json::Value| match m.get("supportedGenerationMethods").and_then(|v| v.as_array()) {
        // Gemini lists embedding and other models too; only the ones that write text fit here.
        Some(methods) => methods.iter().any(|x| x.as_str() == Some("generateContent")),
        None => true,
    };
    let mut names: Vec<String> = items
        .iter()
        .filter(|m| generates(m))
        .filter_map(|m| m.get("id").or_else(|| m.get("name")).and_then(|v| v.as_str()))
        .map(|id| id.trim_start_matches("models/").to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Err("O provedor não listou nenhum modelo para esta chave.".into());
    }
    Ok(names)
}

fn open_browser(url: &str) {
    // `cmd /C start` would split the URL at `&`.
    let _ = Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

// --- Provider host bridge ---

struct TestResult {
    host: String,
    ok: bool,
    message: String,
}

#[derive(Default)]
pub struct ProviderHost {
    initialized: bool,
    pending: Option<Arc<Mutex<Option<TestResult>>>>,
    login: Option<GrokLogin>,
    chatgpt_login: Option<ChatGPTLogin>,
}

impl ProviderHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            for &(host, sig) in KNOWN_HOSTS {
                if cred_exists(host) {
                    b.set(
                        sig,
                        if host == GROK_HOST {
                            "Conta conectada"
                        } else if host == CHATGPT_HOST {
                            "Conectado ao ChatGPT"
                        } else {
                            "Chave salva"
                        },
                    );
                    if host == GROK_HOST {
                        b.set_i32("grokConnected", 1);
                    }
                    if host == CHATGPT_HOST {
                        b.set_i32("chatgptConnected", 1);
                        if let Some(email) = cred_read("chatgpt.com.email") {
                            b.set("chatgptEmail", email);
                        }
                    }
                } else if host == GROK_HOST {
                    b.set(sig, "Entrar com a conta");
                } else if host == CHATGPT_HOST {
                    b.set(sig, "Entre com o ChatGPT");
                } else if host == XAI_HOST {
                    b.set(sig, "Falta a chave da xAI");
                } else {
                    b.set(sig, "Falta a chave");
                }
            }
            return;
        }

        // Poll background connection test result.
        if let Some(slot) = &self.pending {
            let finished = slot.lock().ok().and_then(|mut g| g.take());
            if let Some(res) = finished {
                self.pending = None;
                b.set("providerNote", res.message);
                if let Some(sig) = signal_for_host(&res.host) {
                    b.set(sig, if res.ok { "Conectado" } else { "Chave recusada" });
                }
            } else {
                b.keep_animating();
            }
        }

        if let Some(login) = &self.login {
            let outcome = login.result.lock().ok().and_then(|mut g| g.take());
            match outcome {
                Some(LoginOutcome::Connected) => {
                    self.login = None;
                    b.set_i32("grokLogin", 0);
                    b.set_i32("grokConnected", 1);
                    b.set("stGrok", "Conta conectada");
                    b.set("providerNote", "Conta do Grok Build conectada. O acesso fica no Gerenciador de Credenciais do Windows.");
                }
                Some(LoginOutcome::Failed(message)) => {
                    self.login = None;
                    b.set_i32("grokLogin", 0);
                    b.set("providerNote", message);
                }
                None => b.keep_animating(),
            }
        }

        if let Some(login) = &self.chatgpt_login {
            let outcome = login.result.lock().ok().and_then(|mut g| g.take());
            match outcome {
                Some(ChatGPTOutcome::Connected(email)) => {
                    self.chatgpt_login = None;
                    b.set_i32("chatgptLogin", 0);
                    b.set_i32("chatgptConnected", 1);
                    b.set("chatgptEmail", email);
                    b.set("stChatGPT", "Conectado ao ChatGPT");
                    b.set("providerNote", "Conta do ChatGPT conectada. O acesso fica no Gerenciador de Credenciais do Windows.");
                }
                Some(ChatGPTOutcome::Failed(message)) => {
                    self.chatgpt_login = None;
                    b.set_i32("chatgptLogin", 0);
                    b.set("providerNote", message);
                }
                None => b.keep_animating(),
            }
        }

        let action = b.get_i32("providerAction");
        if action == 0 {
            return;
        }
        b.set_i32("providerAction", 0);
        if action == 3 {
            match GrokLogin::start() {
                Ok(login) => {
                    self.login = Some(login);
                    b.set_i32("grokLogin", 1);
                    b.set("providerNote", "Conclua o login no navegador. O Versailles conecta sozinho quando você terminar.");
                    b.keep_animating();
                }
                Err(message) => b.set("providerNote", message),
            }
            return;
        }
        if action == 5 {
            self.login = None;
            cred_delete(GROK_HOST);
            cred_delete("api.cursor.sh.refresh");
            b.set_i32("grokLogin", 0);
            b.set_i32("grokConnected", 0);
            b.set("stGrok", "Entrar com a conta");
            b.set("providerNote", "Conta do Grok Build desconectada. O acesso foi apagado deste PC.");
            return;
        }
        if action == 4 {
            self.login = None;
            b.set_i32("grokLogin", 0);
            b.set("providerNote", "Login cancelado.");
            return;
        }
        if action == 6 {
            match ChatGPTLogin::start() {
                Ok(login) => {
                    self.chatgpt_login = Some(login);
                    b.set_i32("chatgptLogin", 1);
                    b.set("providerNote", "Continue no navegador. O Versailles conecta sozinho quando você terminar.");
                    b.keep_animating();
                }
                Err(message) => b.set("providerNote", message),
            }
            return;
        }
        if action == 7 {
            self.chatgpt_login = None;
            b.set_i32("chatgptLogin", 0);
            b.set("providerNote", "Login cancelado.");
            return;
        }
        if action == 8 {
            self.chatgpt_login = None;
            let refresh = cred_read("chatgpt.com.refresh");
            let client_id = cred_read("chatgpt.com.client_id");
            cred_delete(CHATGPT_HOST);
            cred_delete("chatgpt.com.refresh");
            cred_delete("chatgpt.com.email");
            if let (Some(r), Some(c)) = (refresh, client_id) {
                revoke_chatgpt_async(r, c);
            }
            b.set_i32("chatgptLogin", 0);
            b.set_i32("chatgptConnected", 0);
            b.set("chatgptEmail", "");
            b.set("stChatGPT", "Entre com o ChatGPT");
            b.set("providerNote", "Conta do ChatGPT desconectada. O acesso foi apagado deste PC.");
            return;
        }

        let mut host = b.get("editHost").unwrap_or("").trim().to_owned();
        let key_input = b.get("apiKey").unwrap_or("").trim().to_owned();
        // 9 = save the xAI key for the agent and test it.
        if action == 9 {
            if key_input.is_empty() {
                b.set("providerNote", if xai_key().is_some() { "Chave da xAI atual mantida." } else { "Cole a chave da API da xAI (xai-…) antes de salvar." });
                return;
            }
            if save_xai_key(b, &key_input) {
                host = XAI_HOST.to_owned();
                self.test_async(b, host, key_input);
            }
            return;
        }
        if host.is_empty() {
            return;
        }
        // An xAI key pasted in the Grok Build editor is the agent's key, not an account token.
        if host == GROK_HOST && key_input.starts_with("xai-") && matches!(action, 1 | 2) {
            if save_xai_key(b, &key_input) {
                self.test_async(b, XAI_HOST.to_owned(), key_input);
            }
            return;
        }

        match action {
            // 1 = Save API key to Windows Credential Manager
            1 => {
                if !key_input.is_empty() {
                    if cred_write(&host, &key_input) {
                        b.set("apiKey", "");
                        b.set("providerNote", "Salvo no Gerenciador de Credenciais do Windows.");
                        if let Some(sig) = signal_for_host(&host) {
                            b.set(sig, if host == GROK_HOST { "Conta conectada" } else { "Chave salva" });
                        }
                        if host == GROK_HOST {
                            b.set_i32("grokConnected", 1);
                        }
                    } else {
                        b.set("providerNote", "Não foi possível salvar no Gerenciador de Credenciais.");
                    }
                } else if cred_exists(&host) {
                    b.set("providerNote", "Chave atual mantida no Gerenciador de Credenciais.");
                } else {
                    b.set("providerNote", "Cole uma chave de API antes de salvar.");
                }
            }
            // 2 = Test connection
            2 => {
                let effective_key = if !key_input.is_empty() {
                    if cred_write(&host, &key_input) {
                        b.set("apiKey", "");
                        if let Some(sig) = signal_for_host(&host) {
                            b.set(sig, "Chave salva");
                        }
                    }
                    Some(key_input)
                } else {
                    cred_read(&host)
                };
                let Some(key) = effective_key.filter(|k| !k.trim().is_empty()) else {
                    b.set("providerNote", "Falta a chave de API para testar.");
                    return;
                };
                self.test_async(b, host, key);
            }
            _ => {}
        }
    }

    fn test_async(&mut self, b: &mut SignalBridge<'_>, host: String, key: String) {
        b.set("providerNote", "Testando conexão…");
        let slot = Arc::new(Mutex::new(None));
        self.pending = Some(slot.clone());
        thread::spawn(move || {
            let (ok, message) = run_http_test(&host, &key);
            if let Ok(mut g) = slot.lock() {
                *g = Some(TestResult { host, ok, message });
            }
        });
        b.keep_animating();
    }
}
