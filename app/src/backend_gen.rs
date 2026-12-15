// Generated from backend.mika — keep in sync when editing backend.mika.

pub fn app_version() -> String {
    "0.1.0".to_string()
}

pub fn default_model() -> String {
    "auto-smart".to_string()
}

pub fn default_mode() -> String {
    "dry-run".to_string()
}

pub fn welcome_status() -> String {
    "Abrir login Cursor — browser sobe sem travar a janela.".to_string()
}

pub fn brain_url() -> String {
    "ws://127.0.0.1:8766/v1/session".to_string()
}

pub fn vendor_rel() -> String {
    "../vendor".to_string()
}

pub fn format_auth_status(logged_in: bool, email: &str) -> String {
    if logged_in {
        if email.is_empty() {
            return "Conectado ao Cursor".to_string();
        }
        return format!("Conectado · {email}");
    }
    "Não conectado".to_string()
}

pub fn format_plan_log(mode: &str, text: &str) -> String {
    format!("[{mode}] {text}")
}
