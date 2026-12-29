//! Multi-provider accounts — Cursor, OpenAI, Anthropic, OpenRouter, Demo.

use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Account {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub email: String,
    pub model: String,
}

pub struct AccountsState {
    pub active_id: String,
    pub accounts: Vec<Account>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn moonfall_dir() -> PathBuf {
    home().join(".moonfall")
}

fn accounts_path() -> PathBuf {
    moonfall_dir().join("accounts.json")
}

fn keys_path() -> PathBuf {
    moonfall_dir().join("keys.json")
}

pub fn default_model_for(provider: &str) -> &'static str {
    match provider {
        "cursor" => "default",
        "openai" => "gpt-4.1",
        "anthropic" => "claude-sonnet-4",
        "openrouter" => "openrouter/auto",
        _ => "demo",
    }
}

pub fn models_for(provider: &str) -> &'static [&'static str] {
    match provider {
        "cursor" => &["default", "composer-2.5"],
        "openai" => &["gpt-4.1", "gpt-4.1-mini", "o3", "o4-mini"],
        "anthropic" => &["claude-sonnet-4", "claude-opus-4", "claude-haiku-4"],
        "openrouter" => &["openrouter/auto", "anthropic/claude-sonnet-4", "openai/gpt-4.1"],
        _ => &["demo"],
    }
}

pub fn provider_label(provider: &str) -> String {
    match provider {
        "cursor" => "Cursor".into(),
        "openai" => "OpenAI".into(),
        "anthropic" => "Anthropic".into(),
        "openrouter" => "OpenRouter".into(),
        "demo" => "Demo".into(),
        _ => provider.to_string(),
    }
}

fn ensure_demo(state: &mut AccountsState) {
    if !state.accounts.iter().any(|a| a.provider == "demo") {
        state.accounts.push(Account {
            id: "demo".into(),
            provider: "demo".into(),
            label: "Demo (sem key)".into(),
            email: String::new(),
            model: "demo".into(),
        });
    }
}

pub fn load() -> AccountsState {
    let raw = fs::read_to_string(accounts_path()).unwrap_or_default();
    let mut state = parse_accounts(&raw);
    ensure_demo(&mut state);
    if state.active_id.is_empty() {
        state.active_id = state
            .accounts
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "demo".into());
    }
    state
}

fn parse_accounts(raw: &str) -> AccountsState {
    let mut state = AccountsState {
        active_id: String::new(),
        accounts: Vec::new(),
    };
    if raw.trim().is_empty() {
        return state;
    }
    if let Some(id) = json_str(raw, "active_id") {
        state.active_id = id;
    }
    for chunk in raw.split("{\"id\"").skip(1) {
        let obj = format!("{{\"id\"{chunk}");
        let id = json_str(&obj, "id").unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        let provider = json_str(&obj, "provider").unwrap_or_else(|| "demo".into());
        let label = json_str(&obj, "label").unwrap_or_else(|| provider_label(&provider));
        let email = json_str(&obj, "email").unwrap_or_default();
        let mut model = json_str(&obj, "model")
            .unwrap_or_else(|| default_model_for(&provider).to_string());
        if provider == "cursor" && matches!(model.as_str(), "auto-smart" | "auto" | "demo") {
            model = "default".into();
        }
        state.accounts.push(Account {
            id,
            provider,
            label,
            email,
            model,
        });
    }
    state
}

pub fn save(state: &AccountsState) {
    let _ = fs::create_dir_all(moonfall_dir());
    let mut body = String::from("{\n  \"active_id\": \"");
    body.push_str(&esc(&state.active_id));
    body.push_str("\",\n  \"accounts\": [\n");
    for (i, a) in state.accounts.iter().enumerate() {
        if i > 0 {
            body.push_str(",\n");
        }
        body.push_str(&format!(
            "    {{\"id\":\"{}\",\"provider\":\"{}\",\"label\":\"{}\",\"email\":\"{}\",\"model\":\"{}\"}}",
            esc(&a.id),
            esc(&a.provider),
            esc(&a.label),
            esc(&a.email),
            esc(&a.model)
        ));
    }
    body.push_str("\n  ]\n}\n");
    let _ = fs::write(accounts_path(), body);
}

pub fn active<'a>(state: &'a AccountsState) -> Option<&'a Account> {
    state
        .accounts
        .iter()
        .find(|a| a.id == state.active_id)
        .or_else(|| state.accounts.first())
}

pub fn set_active(state: &mut AccountsState, id: &str) {
    if state.accounts.iter().any(|a| a.id == id) {
        state.active_id = id.to_string();
        save(state);
    }
}

pub fn upsert_account(
    state: &mut AccountsState,
    provider: &str,
    email: &str,
    api_key: Option<&str>,
) -> String {
    if let Some(existing) = state
        .accounts
        .iter_mut()
        .find(|a| a.provider == provider && (email.is_empty() || a.email == email || a.email.is_empty()))
    {
        if !email.is_empty() {
            existing.email = email.to_string();
        }
        let id = existing.id.clone();
        if let Some(key) = api_key {
            let _ = save_key(&id, key);
        }
        if provider == "cursor" {
            if let Some(key) = api_key {
                let _ = mirror_cursor_auth(key, email);
            }
        }
        state.active_id = id.clone();
        save(state);
        return id;
    }

    let id = format!(
        "{}_{}",
        provider,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    state.accounts.push(Account {
        id: id.clone(),
        provider: provider.into(),
        label: provider_label(provider),
        email: email.into(),
        model: default_model_for(provider).into(),
    });
    state.active_id = id.clone();
    if let Some(key) = api_key {
        let _ = save_key(&id, key);
        if provider == "cursor" {
            let _ = mirror_cursor_auth(key, email);
        }
    }
    save(state);
    id
}

pub fn set_model(state: &mut AccountsState, model: &str) {
    if let Some(a) = state.accounts.iter_mut().find(|a| a.id == state.active_id) {
        a.model = model.to_string();
        save(state);
    }
}

pub fn save_key(account_id: &str, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.len() < 8 {
        return Err("key muito curta".into());
    }
    let _ = fs::create_dir_all(moonfall_dir());
    let path = keys_path();
    let raw = fs::read_to_string(&path).unwrap_or_else(|_| "{\n}\n".into());
    let body = upsert_json_string(&raw, account_id, key);
    fs::write(&path, body).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn get_key(account_id: &str) -> Option<String> {
    let raw = fs::read_to_string(keys_path()).ok()?;
    json_str(&raw, account_id)
}

pub fn accounts_summary(state: &AccountsState) -> String {
    let n = state
        .accounts
        .iter()
        .filter(|a| a.provider != "demo")
        .count();
    match active(state) {
        Some(a) if a.provider == "demo" => format!("Demo · {n} conta(s)"),
        Some(a) => {
            if a.email.is_empty() {
                format!("{} · {}", provider_label(&a.provider), a.model)
            } else {
                // Keep the card label short so it doesn't collide with refresh.
                format!("{} · {}", provider_label(&a.provider), a.email)
            }
        }
        None => "Nenhuma conta".into(),
    }
}

pub fn list_labels(state: &AccountsState) -> String {
    state
        .accounts
        .iter()
        .map(|a| {
            let mark = if a.id == state.active_id { "●" } else { "○" };
            format!(
                "{} {} {}",
                mark,
                provider_label(&a.provider),
                if a.email.is_empty() {
                    a.label.clone()
                } else {
                    a.email.clone()
                }
            )
        })
        .collect::<Vec<_>>()
        .join("  |  ")
}

fn mirror_cursor_auth(key: &str, email: &str) -> Result<(), String> {
    let path = home().join(".cursor").join("sdk").join("auth.json");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let email_json = if email.is_empty() {
        "null".into()
    } else {
        format!("\"{}\"", esc(email))
    };
    let body = format!(
        "{{\n  \"version\": 1,\n  \"backendUrl\": \"https://api2.cursor.sh\",\n  \"apiKey\": \"{}\",\n  \"email\": {email_json},\n  \"createdAtMs\": {now_ms}\n}}\n",
        esc(key)
    );
    fs::write(&path, body).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn json_str(raw: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let i = raw.find(&needle)?;
    let rest = raw[i + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if rest.starts_with("null") {
        return None;
    }
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
            continue;
        }
        if ch == '"' {
            break;
        }
        out.push(ch);
    }
    Some(out)
}

fn upsert_json_string(raw: &str, key: &str, value: &str) -> String {
    let mut out = String::from("{\n");
    let mut first = true;
    let mut replaced = false;
    let mut idx = 0usize;
    let bytes = raw.as_bytes();
    while idx < bytes.len() {
        if bytes[idx] != b'"' {
            idx += 1;
            continue;
        }
        let Some(end) = raw[idx + 1..].find('"') else {
            break;
        };
        let k = &raw[idx + 1..idx + 1 + end];
        let after_key = raw[idx + 1 + end + 1..].trim_start();
        let Some(after_colon) = after_key.strip_prefix(':') else {
            idx += 1;
            continue;
        };
        let after_colon = after_colon.trim_start();
        let Some(after_q) = after_colon.strip_prefix('"') else {
            idx += 1;
            continue;
        };
        let Some(vend) = after_q.find('"') else {
            idx += 1;
            continue;
        };
        let v = &after_q[..vend];
        if !first {
            out.push_str(",\n");
        }
        first = false;
        if k == key {
            out.push_str(&format!("  \"{}\": \"{}\"", esc(k), esc(value)));
            replaced = true;
        } else if k != "version" {
            out.push_str(&format!("  \"{}\": \"{}\"", esc(k), esc(v)));
        }
        idx = (after_q.as_ptr() as usize - raw.as_ptr() as usize) + vend + 1;
    }
    if !replaced {
        if !first {
            out.push_str(",\n");
        }
        out.push_str(&format!("  \"{}\": \"{}\"", esc(key), esc(value)));
    }
    out.push_str("\n}\n");
    out
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
