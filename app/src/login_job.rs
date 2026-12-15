//! Async Cursor login — never blocks the UI tick.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone)]
pub enum LoginPhase {
    Idle,
    Running,
    NeedBrowser(String),
    DoneOk { email: String },
    DoneErr { message: String },
}

pub type SharedLogin = Arc<Mutex<LoginPhase>>;

pub fn shared() -> SharedLogin {
    Arc::new(Mutex::new(LoginPhase::Idle))
}

pub fn is_busy(state: &SharedLogin) -> bool {
    matches!(
        *state.lock().unwrap_or_else(|e| e.into_inner()),
        LoginPhase::Running | LoginPhase::NeedBrowser(_)
    )
}

pub fn take_browser_url(state: &SharedLogin) -> Option<String> {
    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
    match &*g {
        LoginPhase::NeedBrowser(url) => {
            let u = url.clone();
            *g = LoginPhase::Running;
            Some(u)
        }
        _ => None,
    }
}

pub fn start(state: SharedLogin, vendor_dir: PathBuf) {
    {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*g, LoginPhase::Running | LoginPhase::NeedBrowser(_)) {
            return;
        }
        *g = LoginPhase::Running;
    }

    thread::spawn(move || {
        let _ = Command::new("npm")
            .args(["install", "--silent"])
            .current_dir(&vendor_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        let script = vendor_dir.join("login.mjs");
        let mut child = match Command::new("node")
            .arg(&script)
            .current_dir(&vendor_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                *state.lock().unwrap_or_else(|e| e.into_inner()) = LoginPhase::DoneErr {
                    message: format!("node: {e}"),
                };
                return;
            }
        };

        let stdout = child.stdout.take();
        let state_out = Arc::clone(&state);
        let reader_thread = thread::spawn(move || {
            let mut last_json = String::new();
            if let Some(out) = stdout {
                let reader = BufReader::new(out);
                for line in reader.lines().flatten() {
                    let t = line.trim();
                    if let Some(url) = t.strip_prefix("OPEN_LOGIN_URL ") {
                        *state_out.lock().unwrap_or_else(|e| e.into_inner()) =
                            LoginPhase::NeedBrowser(url.trim().to_string());
                    } else if t.starts_with('{') {
                        last_json = t.to_string();
                    }
                }
            }
            last_json
        });

        let status = child.wait();
        let last_json = reader_thread.join().unwrap_or_default();

        let ok_exit = status.map(|s| s.success()).unwrap_or(false);
        let email = extract_email(&last_json);
        let err = extract_error(&last_json);

        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        if ok_exit || last_json.contains("\"ok\":true") {
            *g = LoginPhase::DoneOk {
                email: email.unwrap_or_default(),
            };
        } else {
            *g = LoginPhase::DoneErr {
                message: err
                    .unwrap_or_else(|| {
                        if last_json.is_empty() {
                            "login falhou — veja o terminal / tente colar a API key".into()
                        } else {
                            last_json
                        }
                    }),
            };
        }
    });
}

fn extract_email(json: &str) -> Option<String> {
    json.split("\"email\"")
        .nth(1)
        .and_then(|s| {
            let rest = s.trim_start_matches(|c: char| c == ':' || c.is_whitespace());
            if rest.starts_with("null") {
                return None;
            }
            rest.split('"').nth(1).map(|s| s.to_string())
        })
        .filter(|s| !s.is_empty())
}

fn extract_error(json: &str) -> Option<String> {
    json.split("\"error\"")
        .nth(1)
        .and_then(|s| s.split('"').nth(1).map(|s| s.to_string()))
        .filter(|s| !s.is_empty())
}
