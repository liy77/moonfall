//! Cursor / Grok Build auth helpers.

use std::path::PathBuf;
use std::process::Command;

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn auth_path() -> PathBuf {
    home_dir().join(".cursor").join("sdk").join("auth.json")
}

pub fn moonfall_config_dir() -> PathBuf {
    home_dir().join(".moonfall")
}

pub fn read_api_key() -> String {
    if let Ok(k) = std::env::var("CURSOR_API_KEY") {
        if !k.is_empty() {
            return k;
        }
    }
    let path = auth_path();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return String::new();
    };
    for key in ["\"apiKey\"", "\"api_key\""] {
        if let Some(i) = raw.find(key) {
            let rest = &raw[i + key.len()..];
            if let Some(q1) = rest.find('"') {
                let rest = &rest[q1 + 1..];
                if let Some(q2) = rest.find('"') {
                    return rest[..q2].to_string();
                }
            }
        }
    }
    String::new()
}

pub fn is_logged_in() -> bool {
    !read_api_key().is_empty()
}

pub fn rpc(vendor_dir: &str, args: &str) -> String {
    let script = PathBuf::from(vendor_dir).join("cursor_rpc.mjs");
    let output = if cfg!(windows) {
        Command::new("cmd")
            .args([
                "/C",
                &format!(
                    "cd /d \"{}\" && node \"{}\" {}",
                    vendor_dir,
                    script.display(),
                    args
                ),
            ])
            .output()
    } else {
        Command::new("sh")
            .args([
                "-c",
                &format!(
                    "cd \"{}\" && node \"{}\" {}",
                    vendor_dir,
                    script.display(),
                    args
                ),
            ])
            .output()
    };
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

pub fn load_prefs() -> String {
    let path = moonfall_config_dir().join("prefs.json");
    std::fs::read_to_string(path)
        .unwrap_or_else(|_| "{\"model\":\"auto-smart\",\"mode\":\"dry-run\"}".into())
}

pub fn save_local_prefs(model: &str, mode: &str) -> bool {
    let dir = moonfall_config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("prefs.json");
    let body = format!("{{\"model\":\"{model}\",\"mode\":\"{mode}\"}}");
    std::fs::write(path, body).is_ok()
}
