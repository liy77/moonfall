//! MoonFall host — tray companion + brain supervisor + Freefall-style setup.

mod voice;
mod tts;
mod voice_gate;
mod screen_border;
mod accounts;
mod brain_proc;
mod login_job;
mod perm_guide;
mod perms_status;
mod hotkey;
mod soft_cursor;
mod tray_host;
#[cfg(windows)]
mod tray_windows;
mod ui_sound;

#[path = "backend_gen.rs"]
mod backend;

use accounts::AccountsState;
use brain_proc::{mark_setup_done, setup_done, SharedBrain};
use login_job::LoginPhase;
use std::sync::Mutex;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const MUI_BAKED: &str = include_str!("../MoonFall.mui");

fn bundle_resources_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos = exe.parent()?;
    if !macos.ends_with("MacOS") {
        return None;
    }
    let resources = macos.parent()?.join("Resources");
    if resources.is_dir() {
        Some(resources)
    } else {
        None
    }
}

fn manifest_dir() -> PathBuf {
    // Prefer .app/Contents/Resources when packaged.
    if let Some(res) = bundle_resources_dir() {
        if res.join("MoonFall.mui").is_file() {
            return res;
        }
        if res.join("app").join("MoonFall.mui").is_file() {
            return res.join("app");
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo_root() -> PathBuf {
    if let Some(res) = bundle_resources_dir() {
        return res;
    }
    manifest_dir().join("..")
}

fn mui_path() -> PathBuf {
    manifest_dir().join("MoonFall.mui")
}

fn vendor_dir() -> PathBuf {
    let bundled = repo_root().join("vendor");
    if bundled.is_dir() {
        return bundled;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("vendor")
}

fn register_assets() {
    let assets = manifest_dir().join("assets");
    let map = [
        ("mocida://icon.png", assets.join("icon.png")),
        ("mocida://icon", assets.join("icon.png")),
        ("mocida://tray.png", assets.join("brand").join("tray.png")),
        ("mocida://hero.png", assets.join("brand").join("moonfall-hero.png")),
        ("mocida://logo.png", assets.join("icon.png")),
        (
            "mocida://provider-cursor.png",
            assets.join("providers").join("cursor.png"),
        ),
        (
            "mocida://provider-openai.png",
            assets.join("providers").join("openai.png"),
        ),
        (
            "mocida://provider-anthropic.png",
            assets.join("providers").join("anthropic.png"),
        ),
        (
            "mocida://provider-openrouter.png",
            assets.join("providers").join("openrouter.png"),
        ),
        ("mocida://bg-night.jpg", assets.join("bg").join("night-sky.jpg")),
        (
            "mocida://cursor-moon.png",
            assets.join("brand").join("cursor-moon-32.png"),
        ),
        (
            "mocida://perm-a11y.png",
            assets.join("perms").join("accessibility.png"),
        ),
        (
            "mocida://perm-screen.png",
            assets.join("perms").join("screen.png"),
        ),
        ("mocida://ui-gear.png", assets.join("ui").join("gear.png")),
        ("mocida://ui-send.png", assets.join("ui").join("send.png")),
        ("mocida://ui-send-dark.png", assets.join("ui").join("send-dark.png")),
        ("mocida://ui-tray.png", assets.join("ui").join("tray.png")),
        ("mocida://ui-refresh.png", assets.join("ui").join("refresh.png")),
        ("mocida://ui-mode-dry.png", assets.join("ui").join("mode-dry.png")),
        (
            "mocida://ui-mode-dry-dark.png",
            assets.join("ui").join("mode-dry-dark.png"),
        ),
        (
            "mocida://ui-mode-guide.png",
            assets.join("ui").join("mode-guide.png"),
        ),
        (
            "mocida://ui-mode-guide-dark.png",
            assets.join("ui").join("mode-guide-dark.png"),
        ),
        (
            "mocida://ui-mode-drive.png",
            assets.join("ui").join("mode-drive.png"),
        ),
        (
            "mocida://ui-mode-drive-dark.png",
            assets.join("ui").join("mode-drive-dark.png"),
        ),
        ("mocida://ui-back.png", assets.join("ui").join("back.png")),
        ("mocida://ui-set-person.png", assets.join("ui").join("set-person.png")),
        ("mocida://ui-set-person-dark.png", assets.join("ui").join("set-person-dark.png")),
        ("mocida://ui-set-key.png", assets.join("ui").join("set-key.png")),
        ("mocida://ui-set-key-dark.png", assets.join("ui").join("set-key-dark.png")),
        ("mocida://ui-set-login.png", assets.join("ui").join("set-login.png")),
        ("mocida://ui-set-login-dark.png", assets.join("ui").join("set-login-dark.png")),
        ("mocida://ui-set-spark.png", assets.join("ui").join("set-spark.png")),
        ("mocida://ui-set-spark-dark.png", assets.join("ui").join("set-spark-dark.png")),
        ("mocida://ui-set-refresh.png", assets.join("ui").join("set-refresh.png")),
        ("mocida://ui-set-refresh-dark.png", assets.join("ui").join("set-refresh-dark.png")),
        ("mocida://ui-set-swap.png", assets.join("ui").join("set-swap.png")),
        ("mocida://ui-set-swap-dark.png", assets.join("ui").join("set-swap-dark.png")),
        ("mocida://ui-mic.png", assets.join("ui").join("mic.png")),
        ("mocida://ui-mic-dark.png", assets.join("ui").join("mic-dark.png")),
        ("mocida://ui-mic-on.png", assets.join("ui").join("mic-on.png")),
    ];
    for (uri, path) in map {
        if path.is_file() {
            mocida::bundle::set(uri, &path.to_string_lossy());
        }
    }
}

fn sync_account_ui(r: &mui_runtime::Reactive, state: &AccountsState) {
    r.set_str("account_label", &accounts::accounts_summary(state));
    r.set_str("accounts_line", &accounts::list_labels(state));
    if let Some(a) = accounts::active(state) {
        r.set_str("provider", &a.provider);
        r.set_str("model", &a.model);
        r.set_str("models_label", &a.model);
        r.set_str("email", &a.email);
        let logged = a.provider != "demo"
            && (accounts::get_key(&a.id).is_some() || !a.email.is_empty());
        r.set_int("logged_in", if logged { 1 } else { 0 });
    }
}

fn register_local_fonts() {
    let fonts = manifest_dir().join("assets").join("fonts");
    let pairs = [
        ("Literata", fonts.join("Literata-SemiBold.ttf")),
        ("Source Sans 3", fonts.join("SourceSans3-Regular.ttf")),
        ("Source Sans 3 Semibold", fonts.join("SourceSans3-Semibold.ttf")),
    ];
    for (fam, path) in pairs {
        if path.is_file() {
            let ok = mocida::text::register_font(fam, &path.to_string_lossy());
            if !ok {
                eprintln!("moonfall: failed to register font {fam} from {}", path.display());
            }
        }
    }
}

fn read_mui() -> String {
    let path = std::env::var_os("MOONFALL_MUI_PATH").map(PathBuf::from).unwrap_or_else(mui_path);
    let source = std::fs::read_to_string(path).unwrap_or_else(|_| MUI_BAKED.to_string());
    #[cfg(windows)]
    let source = source
        .replace("Companion na tray · dry-run por padrão", "Dry-run por padrão")
        .replace("O MoonFall detecta o que o macOS já liberou.", "Verifique o acesso aos recursos do sistema.")
        .replace("Em Pendente: toque Permitir e arraste MoonFall na lista.", "Confira as permissões do sistema quando necessário.")
        .replace("Na barra de menu", "Tudo pronto")
        .replace("Ícone da lua: Abrir, Esconder,\\nReiniciar brain, Sair.", "Abra o MoonFall para começar.")
        .replace("Esconder na tray", "Esconder na bandeja")
        .replace("Text(\"Segure\"", "Text(\"Clique no\"")
        .replace("⌃Space", "microfone")
        .replace("para falar de qualquer app", "para gravar uma frase")
        .replace("Text(\"Tray\"", "Text(\"Bandeja\"");
    source
}

fn auth_json_path() -> PathBuf {
    dirs_home()
        .join(".cursor")
        .join("sdk")
        .join("auth.json")
}

fn dirs_home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn load_auth() -> (bool, String) {
    let path = auth_json_path();
    if !path.is_file() {
        // Also honor env for one-shot testing
        if let Ok(k) = std::env::var("CURSOR_API_KEY") {
            if !k.is_empty() {
                return (true, "(CURSOR_API_KEY)".into());
            }
        }
        return (false, String::new());
    }
    let raw = std::fs::read_to_string(path).unwrap_or_default();
    let email = raw
        .split("\"email\"")
        .nth(1)
        .and_then(|s| {
            let rest = s.trim_start_matches(|c: char| c == ':' || c.is_whitespace());
            if rest.starts_with("null") {
                return None;
            }
            rest.split('"').nth(1).map(|s| s.to_string())
        })
        .unwrap_or_default();
    let has_key = raw.contains("\"apiKey\"")
        || raw.contains("\"api_key\"")
        || raw.contains("apiKey");
    (has_key, email)
}

/// True when a real provider session is already on disk (skip welcome/login).
fn has_cached_login(state: &AccountsState) -> bool {
    let (sdk_ok, _) = load_auth();
    if sdk_ok {
        return true;
    }
    if let Some(a) = accounts::active(state) {
        if a.provider != "demo" {
            if accounts::get_key(&a.id).is_some() {
                return true;
            }
            // Cursor browser login may leave email before key is mirrored.
            if a.provider == "cursor" && !a.email.is_empty() {
                return true;
            }
        }
    }
    state.accounts.iter().any(|a| {
        a.provider != "demo"
            && (accounts::get_key(&a.id).is_some()
                || (a.provider == "cursor" && !a.email.is_empty()))
    })
}

fn save_key_for_provider(
    state: &mut AccountsState,
    provider: &str,
    key: &str,
    email: &str,
) -> Result<(), String> {
    if !matches!(provider, "cursor" | "demo") {
        return Err("Este provedor ainda não está conectado ao planejador".into());
    }
    let key = key.trim();
    if key.len() < 8 && provider != "demo" {
        return Err("key muito curta".into());
    }
    let id = accounts::upsert_account(
        state,
        provider,
        email,
        if key.is_empty() { None } else { Some(key) },
    );
    if provider == "cursor" && !key.is_empty() {
        // also keep SDK path in sync for planner
        let _ = id;
    }
    Ok(())
}

fn open_privacy_pane(pane: &str) {
    #[cfg(target_os = "macos")]
    {
        let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
        mocida::app::open_url(&url);
        let url2 = format!(
            "x-apple.systempreferences:com.apple.Settings.PrivacySecurity.extension?{pane}"
        );
        mocida::app::open_url(&url2);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pane;
        mocida::app::open_url("ms-settings:privacy");
    }
}

fn show_perm_guide(kind: perm_guide::Kind) {
    let path = perm_guide::host_app_path();
    perm_guide::show(kind, &path, "MoonFall");
}

fn window_hide_g() {
    extern "C" {
        fn UIApp_HideWindowG();
    }
    unsafe { UIApp_HideWindowG() };
}

fn moon_cursor_path() -> Option<PathBuf> {
    // Real arrow pointer (transparent), never the app logo tile.
    let candidates = [
        manifest_dir()
            .join("assets")
            .join("brand")
            .join("cursor-pointer-32.png"),
        manifest_dir()
            .join("assets")
            .join("brand")
            .join("cursor-pointer.png"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("brand")
            .join("cursor-pointer-32.png"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn install_moon_cursor() {
    #[cfg(windows)]
    soft_cursor::start(Path::new(""), 0, 0);
    #[cfg(not(windows))]
    {
        let Some(path) = moon_cursor_path() else { return; };
        let p = path.to_string_lossy();
        let (hx, hy) = (2, 2);
        let _ = mocida::Cursor::Default.set_image(&p, hx, hy);
        let _ = mocida::Cursor::Pointer.set_image(&p, hx, hy);
        let _ = mocida::Cursor::Crosshair.set_image(&p, hx, hy);
        mocida::Cursor::Default.apply();
        soft_cursor::start(&path, hx, hy);
    }
}

fn brain_send(brain: &SharedBrain, mode: &str, model: &str, text: &str) -> String {
    if let Ok(mut b) = brain.lock() {
        b.ensure();
    }
    let port = brain.lock().map(|b| b.port()).unwrap_or(8766);
    let addr = format!("127.0.0.1:{port}");
    let Ok(mut stream) = TcpStream::connect_timeout(
        &addr.parse().unwrap(),
        Duration::from_millis(800),
    ) else {
        return "brain offline — use Reiniciar brain no tray ou na janela".into();
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(90)));
    let session = serde_json::json!({"type":"session.create","data":{"mode":mode,"model":model}});
    let input = serde_json::json!({"type":"input.text.append","data":{"text":text}});
    if stream.write_all(b"MOONFALL\n").is_err()
        || writeln!(stream,"{session}").is_err()
        || writeln!(stream,"{input}").is_err()
        || stream.flush().is_err()
    {
        return serde_json::json!({"type":"error","data":{"message":"Falha ao enviar pedido ao brain"}}).to_string();
    }
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) {
                    match message.get("type").and_then(|v| v.as_str()) {
                        Some("computer.commands") | Some("error") => return message.to_string(),
                        _ => {}
                    }
                }
            }
        }
    }
    serde_json::json!({"type":"error","data":{"message":"Brain não respondeu ao pedido"}}).to_string()

}

/// Present the planner's result as user-facing text, rather than raw protocol JSON.
fn summarize_reply(reply: &str) -> String {
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(reply) else { return reply.chars().take(200).collect(); };
    let data = &doc["data"];
    if doc["type"] == "error" {
        return data["message"].as_str().unwrap_or("Falha no planejamento").chars().take(200).collect();
    }
    let entries = data["preview"].as_array().filter(|a| !a.is_empty()).or_else(|| data["results"].as_array());
    let Some(entries) = entries else { return "Nenhuma ação retornada".into(); };
    let mut messages = Vec::new();
    let mut actions = Vec::new();
    for item in entries {
        let command = item.get("command").unwrap_or(item);
        let verb = command["verb"].as_str().unwrap_or("");
        if matches!(verb, "say" | "done" | "note") {
            if let Some(text) = command["args"]["text"].as_str().filter(|s| !s.is_empty()) {
                if !messages.iter().any(|m: &String| m == text) { messages.push(text.to_string()); }
            }
        } else if !verb.is_empty() {
            actions.push(verb);
        }
    }
    let text = if !messages.is_empty() { messages.join(" · ") }
        else if !actions.is_empty() { format!("Ações: {}", actions.join(", ")) }
        else { "Nenhuma ação retornada".into() };
    text.chars().take(200).collect()
}

fn parse_ink(reply: &str) -> Option<(i32, i32, String)> {
    if !reply.contains("ink.draw") {
        return None;
    }
    let x = reply
        .split("\"x\"")
        .nth(1)
        .and_then(|s| {
            s.chars()
                .skip_while(|c| !c.is_ascii_digit() && *c != '-')
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect::<String>()
                .parse::<f64>()
                .ok()
        })
        .unwrap_or(200.0) as i32;
    let y = reply
        .split("\"y\"")
        .nth(1)
        .and_then(|s| {
            s.chars()
                .skip_while(|c| !c.is_ascii_digit() && *c != '-')
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect::<String>()
                .parse::<f64>()
                .ok()
        })
        .unwrap_or(300.0) as i32;
    Some((x.clamp(20, 900), y.clamp(40, 700), "aqui".into()))
}

fn install_panic_log() {
    let prev = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let msg = format!("moonfall panic: {info}");
        eprintln!("{msg}");
        let log_dir = {
            #[cfg(target_os = "macos")]
            {
                dirs_home()
                    .join("Library")
                    .join("Logs")
                    .join("MoonFall")
            }
            #[cfg(not(target_os = "macos"))]
            {
                dirs_home().join(".moonfall").join("logs")
            }
        };
        let _ = std::fs::create_dir_all(&log_dir);
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join("ui.log"))
            .and_then(|mut f| {
                use std::io::Write;
                writeln!(f, "{msg}")
            });
        prev(info);
    }));
}

fn main() {
    #[cfg(windows)]
    {
        let mut args = std::env::args().skip(1);
        if args.next().as_deref() == Some("--moonfall-cursor-guardian") {
            if let Some(pid) = args.next().and_then(|s| s.parse().ok()) { soft_cursor::guardian(pid); }
            return;
        }
    }
    install_panic_log();
    if let Err(e) = run_gui() {
        eprintln!("moonfall: {e}");
        std::process::exit(1);
    }
}

fn run_gui() -> Result<(), Box<dyn std::error::Error>> {
    register_assets();

    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    use mocida::{App, Color};
    use mui_runtime::Reactive;

    let brain = brain_proc::shared(&repo_root());
    {
        let mut b = brain.lock().map_err(|e| e.to_string())?;
        b.ensure();
    }

    let login = login_job::shared();
    let accounts_shared: Arc<Mutex<AccountsState>> = Arc::new(Mutex::new(accounts::load()));

    let mui_src = read_mui();
    let doc = mui_syntax::parse(&mui_src);
    let view = mui_runtime::entry_view(&doc).ok_or("no view in MoonFall.mui")?;
    let view_name = view.name.clone();
    let cfg = mui_runtime::window_config(&doc, &view_name);

    mui_runtime::prefer_custom_titlebar(&cfg);
    mui_runtime::prefer_renderer(&cfg);

    let bundle = manifest_dir().join("app.bundle");
    if bundle.is_file() {
        mocida::bundle::load_manifest(&bundle.to_string_lossy());
    }
    register_assets();

    let (br, bg, bb, ba) = cfg.background;
    let mut app = App::new(&cfg.title, cfg.width, cfg.height)?;
    register_assets();
    app.set_background_color(Color::rgba(br as i32, bg as i32, bb as i32, ba as f32 / 255.0));
    if let Some(name) = &cfg.name {
        mocida::bundle::set_name(name);
        let _ = app.set_name(name);
    }
    if let Some(id) = &cfg.id {
        let _ = app.set_app_id(id);
    }
    if cfg.min_width > 0 || cfg.min_height > 0 {
        app.set_min_size(cfg.min_width, cfg.min_height);
    }
    mui_runtime::apply_render_config(&mut app, &cfg);
    mui_runtime::apply_backdrop(&cfg);
    let _ = app.set_window_icon("mocida://icon.png");
    install_moon_cursor();
    // Never call AppKit panel/NSWorkspace before the SDL/Cocoa run loop is up —
    // that aborts in RegisterApplication. Defer via tick flag instead.
    let test_perm_guide = std::env::var_os("MOONFALL_TEST_PERM_GUIDE").is_some();

    mocida::text::search_fonts();
    mui_runtime::apply_app_fonts(&doc, Some(&manifest_dir()));
    register_local_fonts();
    for fam in ["Literata", "Source Sans 3", "SF Pro Text", "Helvetica Neue"] {
        let _ = mocida::text::get_font(fam);
    }

    app.set_run_in_background(true);
    let sounds = ui_sound::UiSounds::load(&ui_sound::audio_dir_from(&manifest_dir()));
    let tray_icon = {
        let menu = manifest_dir().join("assets/brand/tray-menu.png");
        let p = if menu.is_file() {
            menu
        } else {
            manifest_dir().join("assets/brand/tray.png")
        };
        if p.is_file() {
            p
        } else {
            manifest_dir().join("assets/icon.png")
        }
    };
    let tray_wav = ui_sound::audio_dir_from(&manifest_dir()).join("tray.wav");
    tray_host::start(&tray_icon, &tray_wav);
    hotkey::start();

    let quit_flag = Arc::new(AtomicBool::new(false));
    let restart_flag = Arc::new(AtomicBool::new(false));
    let show_flag = Arc::new(AtomicBool::new(false));
    let hide_flag = Arc::new(AtomicBool::new(false));

    let (logged, email) = load_auth();
    // Import Cursor auth into accounts if present.
    if logged {
        if let Ok(mut st) = accounts_shared.lock() {
            let key = std::fs::read_to_string(auth_json_path())
                .ok()
                .and_then(|raw| {
                    raw.split("\"apiKey\"")
                        .nth(1)
                        .and_then(|s| s.split('"').nth(1).map(|x| x.to_string()))
                })
                .unwrap_or_default();
            if !key.is_empty() {
                let _ = save_key_for_provider(&mut st, "cursor", &key, &email);
            }
        }
    }

    let cached_login = accounts_shared
        .lock()
        .map(|st| has_cached_login(&st))
        .unwrap_or(false);
    // Once a session exists, never bounce back into the welcome/login wizard.
    if cached_login && !setup_done() {
        mark_setup_done();
    }

    let start_page = match std::env::var("MOONFALL_PAGE") {
        Ok(p) if !p.is_empty() => {
            // Test / debug override (e.g. MOONFALL_PAGE=perms).
            Box::leak(p.into_boxed_str()) as &str
        }
        _ if setup_done() || cached_login => "main",
        _ => "welcome",
    };

    let mut initial = HashMap::new();
    initial.insert(
        "status".into(),
        "".into(),
    );
    initial.insert("model".into(), backend::default_model());
    initial.insert("mode".into(), backend::default_mode());
    initial.insert("email".into(), email.clone());
    initial.insert("page".into(), start_page.to_string());
    initial.insert(
        "log_line".into(),
        "Dry-run aponta. Drive só quando você pedir.".into(),
    );
    initial.insert("models_label".into(), "default".into());
    initial.insert(
        "brain_status".into(),
        brain
            .lock()
            .map(|b| b.status_label())
            .unwrap_or_else(|_| "brain ?".into()),
    );
    initial.insert("setup_step".into(), "1".into());
    initial.insert("api_key".into(), String::new());
    initial.insert("provider".into(), "cursor".into());
    if let Ok(st) = accounts_shared.lock() {
        initial.insert("account_label".into(), accounts::accounts_summary(&st));
        initial.insert("accounts_line".into(), accounts::list_labels(&st));
        if let Some(a) = accounts::active(&st) {
            initial.insert("provider".into(), a.provider.clone());
            initial.insert("model".into(), a.model.clone());
            initial.insert("models_label".into(), a.model.clone());
        }
    }

    let source_cell = Rc::new(RefCell::new(mui_src.clone()));
    let loaded = mui_syntax::loader::load_from(&mui_src, Path::new("MoonFall.mui"));
    let components = loaded.registry();
    let (children, reactive) = mui_runtime::build_view_seeded(view, &components, &initial)?;
    reactive.set_str("page", start_page);
    reactive.set_str("email", &email);
    reactive.set_int("logged_in", if logged { 1 } else { 0 });
    reactive.set_int(
        "perm_a11y",
        if perms_status::accessibility_ok() { 1 } else { 0 },
    );
    reactive.set_int(
        "perm_screen",
        if perms_status::screen_ok() { 1 } else { 0 },
    );
    if let Ok(st) = accounts_shared.lock() {
        sync_account_ui(&reactive, &st);
    }
    reactive.set_str(
        "brain_status",
        &brain
            .lock()
            .map(|b| b.status_label())
            .unwrap_or_else(|_| "brain ?".into()),
    );

    let slot: Rc<RefCell<Option<Reactive>>> = Rc::new(RefCell::new(Some(reactive)));
    app.set_children(children);

    let app_ptr = app.as_ptr();
    let last_login = Rc::new(RefCell::new(0i32));
    let last_send = Rc::new(RefCell::new(0i32));
    let last_refresh = Rc::new(RefCell::new(0i32));
    let last_restart = Rc::new(RefCell::new(0i32));
    let last_a11y = Rc::new(RefCell::new(0i32));
    let last_screen = Rc::new(RefCell::new(0i32));
    let last_try = Rc::new(RefCell::new(0i32));
    let last_finish = Rc::new(RefCell::new(0i32));
    let last_hide = Rc::new(RefCell::new(0i32));
    let last_talk = Rc::new(RefCell::new(0i32));
    let last_mic = Rc::new(RefCell::new(0i32));
    let mic_path = repo_root().join(".local").join("voice").join("microphone.txt");
    let mut mic_selected = std::fs::read_to_string(&mic_path).ok().map(|v|v.trim().to_string()).filter(|v|!v.is_empty());
    let mut mic_devices: Vec<String> = Vec::new();
    let (mic_tx,mic_rx)=std::sync::mpsc::channel();
    std::thread::spawn(move || { let _=mic_tx.send(voice::microphones()); });
    let mut voice_result: Option<voice::Session> = None;
    let mut voice_gate = voice_gate::VoiceGate::default();
    let mut voice_stopping = false;
    let mut voice_plans = std::collections::VecDeque::<(String, String, String, bool)>::new();
    let mut voice_plan: Option<std::sync::mpsc::Receiver<(String, String, bool)>> = None;
    let last_quit_ui = Rc::new(RefCell::new(0i32));
    let last_save_key = Rc::new(RefCell::new(0i32));
    let last_pick = Rc::new(RefCell::new(0i32));
    let last_switch = Rc::new(RefCell::new(0i32));
    let last_cycle = Rc::new(RefCell::new(0i32));
    let last_mode = Rc::new(RefCell::new(String::new()));
    let last_size = Rc::new(Cell::new((0i32, 0i32)));
    let last_mtime: Rc<RefCell<Option<std::time::SystemTime>>> = Rc::new(RefCell::new(None));
    let status_tick = Rc::new(Cell::new(0u32));
    let pending_test_guide = Rc::new(Cell::new(test_perm_guide));
    // Tray-first: after setup, start hidden — open via tray popover / Abrir janela.
    let pending_tray_hide = Rc::new(Cell::new(cfg!(target_os = "macos") && start_page == "main"));
    let tick_slot = Rc::clone(&slot);
    let brain_tick = Arc::clone(&brain);
    let login_tick = Arc::clone(&login);
    let accounts_tick = Arc::clone(&accounts_shared);
    let sounds_tick = sounds.clone();

    let rebuild_pending = Rc::new(Cell::new(false));
    let rebuild = {
        let rebuild_pending = Rc::clone(&rebuild_pending);
        let tick_slot = Rc::clone(&tick_slot);
        let source_cell = Rc::clone(&source_cell);
        move || {
            let Ok(mut slot) = tick_slot.try_borrow_mut() else {
                rebuild_pending.set(true);
                return;
            };
            let seed = slot.as_ref().map(|r| r.values()).unwrap_or_default();
            rebuild_pending.set(false);
            let src = source_cell.borrow().clone();
            let loaded = mui_syntax::loader::load_from(&src, Path::new("MoonFall.mui"));
            let comps = loaded.registry();
            if let Some(v) = mui_runtime::entry_view(&loaded.entry) {
                if let Ok((c, r)) = mui_runtime::build_view_seeded(v, &comps, &seed) {
                    let raw = c.into_raw();
                    unsafe {
                        mocida::sys::UIApp_SetChildren(app_ptr, raw);
                    }
                    *slot = Some(r);
                }
            }
        }
    };

    app.on_tick(move || {
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            if rebuild_pending.get() { rebuild(); }
            if quit_flag.load(Ordering::SeqCst) || tray_host::take_quit() {
                if let Ok(mut b) = brain_tick.lock() {
                    b.stop();
                }
                mocida::app::window_close();
                return;
            }

            // Tray popover open/close — do NOT open the main window.
            if let Some(shown) = tray_host::take_toggle() {
                sounds_tick.tray();
                #[cfg(windows)]
                if shown { mocida::app::window_show(); }
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_str(
                        "status",
                        if shown {
                            if cfg!(windows) { "MoonFall aberto" } else { "Menu da tray aberto" }
                        } else {
                            "Menu da tray fechado"
                        },
                    );
                }
            }

            if let Some(mode) = tray_host::take_mode() {
                sounds_tick.click();
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_str("mode", &mode);
                    r.set_str("status", &format!("Modo · {mode}"));
                    tray_host::set_status(&format!("Modo · {mode}"));
                    if mode == "drive" && !perms_status::accessibility_ok() {
                        show_perm_guide(perm_guide::Kind::Accessibility);
                        r.set_str(
                            "status",
                            "Drive precisa de Acessibilidade — arraste, ligue e reinicie",
                        );
                    }
                }
            }

            if let Some(prompt) = tray_host::take_send() {
                sounds_tick.click();
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_str("prompt", &prompt);
                    let mode = r.get_str("mode").unwrap_or_else(|| "dry-run".into());
                    let model = r.get_str("model").unwrap_or_else(|| "default".into());
                    r.set_str("status", "Planejando…");
                    tray_host::set_status("Planejando…");
                    let reply = brain_send(&brain_tick, &mode, &model, &prompt);
                    r.set_str(
                        "log_line",
                        &backend::format_plan_log(
                            &mode,
                            &summarize_reply(&reply),
                        ),
                    );
                    if let Some((x, y, label)) = parse_ink(&reply) {
                        r.set_int("ink_x", x);
                        r.set_int("ink_y", y);
                        r.set_str("ink_label", &label);
                        r.set_int("ink_visible", 1);
                    }
                    r.set_str("status", "Pronto");
                    tray_host::set_status("Pronto");
                }
            }

            if tray_host::take_settings() {
                sounds_tick.click();
                mocida::app::window_show();
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_str("page", "settings");
                    rebuild();
                }
            }

            if tray_host::take_talk() {
                sounds_tick.click();
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_int("talking", 1);
                    r.set_str("status", "Ouvindo… (^Space)");
                    tray_host::set_status("Ouvindo… (^Space)");
                }
            }
            if show_flag.swap(false, Ordering::SeqCst) {
                sounds_tick.tray();
                tray_host::set_visible(true);
                mocida::app::window_show();
            }
            if hide_flag.swap(false, Ordering::SeqCst) {
                sounds_tick.tray();
                tray_host::set_visible(false);
            }
            if tray_host::take_hide() {
                if tray_host::available() { window_hide_g(); }
            }
            if tray_host::take_restart() {
                restart_flag.store(true, Ordering::SeqCst);
            }
            if hide_flag.swap(false, Ordering::SeqCst) {
                window_hide_g();
            }
            if restart_flag.swap(false, Ordering::SeqCst) {
                if let Ok(mut b) = brain_tick.lock() {
                    let _ = b.restart();
                    if let Some(r) = tick_slot.borrow().as_ref() {
                        r.set_str("brain_status", &b.status_label());
                        r.set_str("status", "Brain reiniciado");
                    }
                }
            }

            // Login job: open browser URL from host (reliable), then apply result.
            if let Some(url) = login_job::take_browser_url(&login_tick) {
                mocida::app::open_url(&url);
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_str(
                        "status",
                        "Browser aberto — confirme o login e volte aqui",
                    );
                }
            }
            {
                let mut phase = login_tick.lock().unwrap_or_else(|e| e.into_inner());
                match &*phase {
                    LoginPhase::DoneOk { email } => {
                        let email = email.clone();
                        *phase = LoginPhase::Idle;
                        drop(phase);
                        let (ok, em) = load_auth();
                        let email = if email.is_empty() { em } else { email };
                        if ok {
                            if let Ok(mut st) = accounts_tick.lock() {
                                let key = std::fs::read_to_string(auth_json_path())
                                    .ok()
                                    .and_then(|raw| {
                                        raw.split("\"apiKey\"")
                                            .nth(1)
                                            .and_then(|s| s.split('"').nth(1).map(|x| x.to_string()))
                                    })
                                    .unwrap_or_default();
                                let _ = save_key_for_provider(&mut st, "cursor", &key, &email);
                                if let Some(r) = tick_slot.borrow().as_ref() {
                                    sync_account_ui(r, &st);
                                }
                            }
                        }
                        if let Some(r) = tick_slot.borrow().as_ref() {
                            r.set_int("logged_in", if ok { 1 } else { 0 });
                            r.set_str("email", &email);
                            r.set_str("status", &backend::format_auth_status(ok, &email));
                            if ok {
                                // Persist so relaunch skips welcome/login.
                                mark_setup_done();
                                r.set_str("page", "perms");
                                r.set_str("setup_step", "3");
                            }
                        }
                    }
                    LoginPhase::DoneErr { message } => {
                        let message = message.clone();
                        *phase = LoginPhase::Idle;
                        drop(phase);
                        if let Some(r) = tick_slot.borrow().as_ref() {
                            r.set_str("status", &format!("Login falhou: {message}"));
                        }
                    }
                    _ => {}
                }
            }

            if let Ok(md) = std::fs::metadata(mui_path()) {
                if let Ok(m) = md.modified() {
                    let prev = *last_mtime.borrow();
                    if prev != Some(m) {
                        *last_mtime.borrow_mut() = Some(m);
                        if prev.is_some() {
                            *source_cell.borrow_mut() = read_mui();
                            rebuild();
                        }
                    }
                }
            }

            let w = unsafe { mocida::sys::UIApp_GetWidthG() };
            let h = unsafe { mocida::sys::UIApp_GetHeightG() };
            if w > 0 && h > 0 && (w, h) != last_size.get() {
                last_size.set((w, h));
                rebuild();
            }

            // Structural if/page changes — without this, "Começar" crashes / blanks.
            if let Some(r) = tick_slot.borrow().as_ref() {
                if let Ok(result)=mic_rx.try_recv() {
                    match result {
                        Ok(devices) => {
                            mic_devices=devices;
                            if !mic_selected.as_ref().is_some_and(|name|mic_devices.contains(name)) {
                                mic_selected=mic_devices.first().cloned();
                            }
                            r.set_str("mic_label",mic_selected.as_deref().unwrap_or("Nenhum microfone"));
                        }
                        Err(error) => r.set_str("mic_label",&error),
                    }
                }
                let mic_n=r.get("cycle_mic_trigger").unwrap_or(0);
                if mic_n != *last_mic.borrow() {
                    *last_mic.borrow_mut()=mic_n;
                    if !mic_devices.is_empty() {
                        let current=mic_selected.as_ref().and_then(|name|mic_devices.iter().position(|d|d==name)).unwrap_or(0);
                        mic_selected=Some(mic_devices[(current+1)%mic_devices.len()].clone());
                        if let Some(name)=mic_selected.as_ref() {
                            if let Some(parent)=mic_path.parent() { let _=std::fs::create_dir_all(parent); }
                            if std::fs::write(&mic_path,name).is_err() { r.set_str("status","Não foi possível salvar o microfone"); }
                            else { r.set_str("status",if voice_result.is_some() { "Microfone muda na próxima escuta" } else { "Microfone selecionado" }); }
                            r.set_str("mic_label",name);
                        }
                    } else {
                        r.set_str("status","Nenhum microfone encontrado");
                    }
                }
                r.poll_timers();
            }
            let dirty = tick_slot
                .borrow()
                .as_ref()
                .map(|r| r.take_dirty())
                .unwrap_or(false);
            if dirty {
                rebuild();
            }

            // Soft moon pointer (system-wide overlay) + in-window SDL backup.
            soft_cursor::tick();
            perm_guide::tick();
            let n = status_tick.get();
            #[cfg(not(windows))]
            if n % 30 == 0 {
                mocida::Cursor::Default.apply();
            }
            // Live TCC status for SetupPerms — rebuild when the OS grant flips.
            if n % 15 == 0 {
                if let Some(r) = tick_slot.borrow().as_ref() {
                    let a11y = if perms_status::accessibility_ok() { 1 } else { 0 };
                    let screen = if perms_status::screen_ok() { 1 } else { 0 };
                    let prev_a = r.get("perm_a11y").unwrap_or(-1);
                    let prev_s = r.get("perm_screen").unwrap_or(-1);
                    if a11y != prev_a || screen != prev_s {
                        r.set_int("perm_a11y", a11y);
                        r.set_int("perm_screen", screen);
                        if a11y == 1 {
                            perm_guide::hide();
                            let st = r.get_str("status").unwrap_or_default();
                            if st.contains("Arraste") || st.contains("Acessibilidade") {
                                r.set_str("status", "Acessibilidade ativa");
                            }
                        }
                        if screen == 1 {
                            let st = r.get_str("status").unwrap_or_default();
                            if st.contains("Gravação") {
                                r.set_str("status", "Gravação da Tela ativa");
                            }
                        }
                        rebuild();
                    }
                }
            }
            // Deferred env test: MOONFALL_TEST_PERM_GUIDE (after Cocoa is ready).
            if pending_test_guide.get() && n >= 20 {
                pending_test_guide.set(false);
                show_perm_guide(perm_guide::Kind::Accessibility);
                open_privacy_pane("Privacy_Accessibility");
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_str(
                        "status",
                        "Arraste MoonFall para a lista de Acessibilidade",
                    );
                }
            }
            if pending_tray_hide.get() && n >= 25 {
                pending_tray_hide.set(false);
                window_hide_g();
                tray_host::set_status("Clique a lua na tray");
            }

            if mocida::input::key_down("Escape") {
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_int("ink_visible", 0);
                    r.set_str("status", "Pausado (Esc)");
                }
            }

            if let Ok(mut b) = brain_tick.lock() {
                b.reaper();
                let n = status_tick.get().wrapping_add(1);
                status_tick.set(n);
                if n % 45 == 0 {
                    let label = b.status_label();
                    if let Some(r) = tick_slot.borrow().as_ref() {
                        r.set_str("brain_status", &label);
                    }
                    tray_host::set_brain(&label);
                }
            }

            if let Some(r) = tick_slot.borrow().as_ref() {
                let login_n = r.get("login_trigger").unwrap_or(0);
                if login_n != *last_login.borrow() {
                    *last_login.borrow_mut() = login_n;
                    if login_job::is_busy(&login_tick) {
                        r.set_str("status", "Login já em andamento…");
                    } else {
                        r.set_str("status", "Abrindo login Cursor…");
                        login_job::start(Arc::clone(&login_tick), vendor_dir());
                    }
                }

                let save_n = r.get("save_key_trigger").unwrap_or(0);
                if save_n != *last_save_key.borrow() {
                    *last_save_key.borrow_mut() = save_n;
                    let key = r.get_str("api_key").unwrap_or_default();
                    let provider = r.get_str("provider").unwrap_or_else(|| "cursor".into());
                    if let Ok(mut st) = accounts_tick.lock() {
                        match save_key_for_provider(&mut st, &provider, &key, "") {
                            Ok(()) => {
                                r.set_str("api_key", "");
                                r.set_str("status", "Conta salva");
                                sync_account_ui(r, &st);
                                if provider != "demo" {
                                    r.set_str("page", "perms");
                                    r.set_str("setup_step", "3");
                                }
                            }
                            Err(e) => r.set_str("status", &format!("Key: {e}")),
                        }
                    }
                }

                let pick_n = r.get("pick_provider_trigger").unwrap_or(0);
                if pick_n != *last_pick.borrow() {
                    *last_pick.borrow_mut() = pick_n;
                    let provider = r.get_str("provider").unwrap_or_else(|| "cursor".into());
                    r.set_str("accounts_line", &provider);
                    if let Ok(mut st) = accounts_tick.lock() {
                        if !matches!(provider.as_str(), "cursor" | "demo") {
                            r.set_str("provider", "cursor");
                            r.set_str("status", "Este provedor ainda não está disponível; use Cursor");
                        } else if provider == "demo" {
                            accounts::set_active(&mut st, "demo");
                            r.set_str("status", "Demo ativo — sem key");
                            sync_account_ui(r, &st);
                        } else {
                            r.set_str(
                                "status",
                                &format!("Selecionado · {}", provider),
                            );
                            // Don't overwrite accounts_line with active account yet —
                            // user is picking for the login step.
                            r.set_str("account_label", &format!("{} · nova", provider));
                        }
                    }
                }

                let switch_n = r.get("switch_account_trigger").unwrap_or(0);
                if switch_n != *last_switch.borrow() {
                    *last_switch.borrow_mut() = switch_n;
                    if let Ok(mut st) = accounts_tick.lock() {
                        if st.accounts.is_empty() {
                            r.set_str("status", "Nenhuma conta ainda");
                        } else {
                            let idx = st
                                .accounts
                                .iter()
                                .position(|a| a.id == st.active_id)
                                .unwrap_or(0);
                            let next = (idx + 1) % st.accounts.len();
                            let id = st.accounts[next].id.clone();
                            accounts::set_active(&mut st, &id);
                            r.set_str("status", "Conta trocada");
                            sync_account_ui(r, &st);
                        }
                    }
                }

                let cycle_n = r.get("cycle_model_trigger").unwrap_or(0);
                if cycle_n != *last_cycle.borrow() {
                    *last_cycle.borrow_mut() = cycle_n;
                    if let Ok(mut st) = accounts_tick.lock() {
                        let provider = accounts::active(&st)
                            .map(|a| a.provider.clone())
                            .unwrap_or_else(|| "demo".into());
                        let models = accounts::models_for(&provider);
                        let cur = accounts::active(&st)
                            .map(|a| a.model.clone())
                            .unwrap_or_default();
                        let idx = models.iter().position(|m| *m == cur).unwrap_or(0);
                        let next = models[(idx + 1) % models.len()];
                        accounts::set_model(&mut st, next);
                        r.set_str("model", next);
                        r.set_str("models_label", next);
                        r.set_str("status", &format!("Modelo · {next}"));
                        sync_account_ui(r, &st);
                    }
                }

                let refresh_n = r.get("refresh_trigger").unwrap_or(0);
                if refresh_n != *last_refresh.borrow() {
                    *last_refresh.borrow_mut() = refresh_n;
                    let (ok, email) = load_auth();
                    r.set_int("logged_in", if ok { 1 } else { 0 });
                    r.set_str("email", &email);
                    r.set_str("status", &backend::format_auth_status(ok, &email));
                }

                let a11y_n = r.get("open_a11y_trigger").unwrap_or(0);
                if a11y_n != *last_a11y.borrow() {
                    *last_a11y.borrow_mut() = a11y_n;
                    sounds_tick.ok();
                    if perms_status::accessibility_ok() {
                        r.set_int("perm_a11y", 1);
                        perm_guide::hide();
                        r.set_str("status", "Acessibilidade já está ativa");
                        // Don't reopen Settings / guide when already granted.
                    } else {
                        // Own guide only — no macOS TCC prompt dialog.
                        show_perm_guide(perm_guide::Kind::Accessibility);
                        r.set_str(
                            "status",
                            "Arraste MoonFall, ligue o switch e reinicie o app",
                        );
                    }
                }

                let screen_n = r.get("open_screen_trigger").unwrap_or(0);
                if screen_n != *last_screen.borrow() {
                    *last_screen.borrow_mut() = screen_n;
                    sounds_tick.ok();
                    if perms_status::screen_ok() {
                        r.set_int("perm_screen", 1);
                        r.set_str("status", "Gravação da Tela já está ativa");
                        // Don't reopen Settings / system prompt when already granted.
                    } else {
                        // Own guide only — never CGRequestScreenCaptureAccess.
                        show_perm_guide(perm_guide::Kind::ScreenRecording);
                        r.set_str(
                            "status",
                            "Arraste MoonFall, ligue o switch e reinicie o app",
                        );
                    }
                }

                // Drive without Accessibility → same Grok drag guide, not system dialog.
                let mode_now = r.get_str("mode").unwrap_or_else(|| "dry-run".into());
                if mode_now != *last_mode.borrow() {
                    let prev = last_mode.borrow().clone();
                    *last_mode.borrow_mut() = mode_now.clone();
                    if !prev.is_empty() {
                        sounds_tick.click();
                    }
                    if mode_now == "drive" && !perms_status::accessibility_ok() {
                        show_perm_guide(perm_guide::Kind::Accessibility);
                        r.set_str(
                            "status",
                            "Drive precisa de Acessibilidade — arraste, ligue e reinicie",
                        );
                    } else if mode_now == "drive" && perms_status::accessibility_ok() {
                        perm_guide::hide();
                    }
                }

                let restart_n = r.get("restart_brain_trigger").unwrap_or(0);
                if restart_n != *last_restart.borrow() {
                    *last_restart.borrow_mut() = restart_n;
                    if let Ok(mut b) = brain_tick.lock() {
                        match b.restart() {
                            Ok(()) => {
                                r.set_str("status", "Brain reiniciado");
                                r.set_str("brain_status", &b.status_label());
                            }
                            Err(e) => {
                                r.set_str("status", &format!("Falha ao reiniciar: {e}"));
                                r.set_str("brain_status", &b.status_label());
                            }
                        }
                    }
                }

                let hide_n = r.get("hide_trigger").unwrap_or(0);
                if hide_n != *last_hide.borrow() {
                    *last_hide.borrow_mut() = hide_n;
                    sounds_tick.tray();
                    if tray_host::available() {
                        tray_host::set_visible(false);
                        window_hide_g();
                        r.set_str("status", "Na tray — clique o ícone para voltar");
                    } else {
                        r.set_str("status", "Use minimizar para manter a janela acessível");
                    }
                }

                // Capture continuously; each pause produces an independent request.
                let talk_n = r.get("talk_trigger").unwrap_or(0);
                if talk_n != *last_talk.borrow() {
                    *last_talk.borrow_mut() = talk_n;
                    if voice_result.is_none() {
                        voice_gate = voice_gate::VoiceGate::default();
                        voice_result = Some(voice::start(repo_root(),mic_selected.clone()));
                        voice_stopping = false;
                        r.set_int("talking", 1);
                        r.set_str("status", "Preparando reconhecimento de voz…");
                    } else if !voice_stopping {
                        if let Some(session) = &voice_result { session.stop(); }
                        voice_stopping = true;
                        r.set_int("talking", 0);
                        r.set_str("status", "Finalizando reconhecimento…");
                    }
                }
                if let Some(session) = &voice_result {
                    match session.events.try_recv() {
                        Ok(Ok(voice::Text::Listening)) => {
                            if !voice_stopping { r.set_str("status", "Ouvindo em português — clique para parar"); }
                        }
                        Ok(Ok(voice::Text::Interrupted)) => {
                            voice_gate = voice_gate::VoiceGate::default();
                            if !voice_stopping { r.set_str("status", "Ouvindo em português — clique para parar"); }
                        }
                        Ok(Ok(voice::Text::Partial(text))) => {
                            r.set_str("prompt", &text);
                            match voice_gate.consume(&text, false) {
                                Ok(commands) => {
                                    for command in commands {
                                        let mode=r.get_str("mode").unwrap_or_else(|| "dry-run".into());
                                        let model=r.get_str("model").unwrap_or_else(|| "default".into());
                                        voice_plans.push_back((mode,model,command,true));
                                    }
                                    r.set_str("status", "Ouvindo…");
                                }
                                Err(()) => r.set_str("status", "Transcrição mudou; revise e envie o restante"),
                            }
                        }
                        Ok(Ok(voice::Text::Final(text))) => {
                            r.set_str("prompt", &text);
                            match voice_gate.consume(&text, true) {
                                Ok(commands) => {
                                    for command in commands {
                                        let mode=r.get_str("mode").unwrap_or_else(|| "dry-run".into());
                                        let model=r.get_str("model").unwrap_or_else(|| "default".into());
                                        voice_plans.push_back((mode,model,command,true));
                                    }
                                    r.set_str("status", "Fala reconhecida — processando…");
                                }
                                Err(()) => r.set_str("status", "Transcrição mudou; revise e envie o restante"),
                            }
                        }
                        Ok(Err(error)) => { r.set_str("status", &format!("Voz: {error}")); r.set_int("talking", 0); voice_result = None; }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => { r.set_str("status", if voice_stopping { "Microfone desligado" } else { "Microfone desconectado" }); r.set_int("talking", 0); voice_result = None; }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                }
                if let Some(rx) = &voice_plan {
                    match rx.try_recv() {
                        Ok((mode, reply, speak)) => {
                            let spoken = summarize_reply(&reply);
                            r.set_str("log_line", &backend::format_plan_log(&mode, &spoken));
                            if speak { tts::speak(&spoken); }
                            if let Some((x,y,label)) = parse_ink(&reply) { r.set_int("ink_x",x); r.set_int("ink_y",y); r.set_str("ink_label",&label); r.set_int("ink_visible",1); }
                            r.set_str("status", if reply.contains("\"type\":\"error\"") { "Falha no planejamento" } else if voice_result.is_some() && !voice_stopping { "Ouvindo em português — clique para parar" } else { "Pronto" });
                            voice_plan = None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => { r.set_str("status", "Falha no planejamento de voz"); voice_plan = None; }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                }
                if voice_plan.is_none() {
                    if let Some((mode,model,prompt,speak)) = voice_plans.pop_front() {
                        let brain = Arc::clone(&brain_tick);
                        let (tx,rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || { let reply=brain_send(&brain,&mode,&model,&prompt); let _=tx.send((mode,reply,speak)); });
                        voice_plan = Some(rx);
                    }
                }

                let quit_ui_n = r.get("quit_trigger").unwrap_or(0);
                if quit_ui_n != *last_quit_ui.borrow() {
                    *last_quit_ui.borrow_mut() = quit_ui_n;
                    quit_flag.store(true, Ordering::SeqCst);
                }

                let try_n = r.get("try_demo_trigger").unwrap_or(0);
                if try_n != *last_try.borrow() {
                    *last_try.borrow_mut() = try_n;
                    r.set_str("status", "Dry-run de teste…");
                    r.set_str("mode", "dry-run");
                    let reply = brain_send(&brain_tick, "dry-run", "default", "scroll down");
                    r.set_str(
                        "log_line",
                        &backend::format_plan_log(
                            "dry-run",
                            &summarize_reply(&reply),
                        ),
                    );
                    if let Some((x, y, label)) = parse_ink(&reply) {
                        r.set_int("ink_x", x);
                        r.set_int("ink_y", y);
                        r.set_str("ink_label", &label);
                        r.set_int("ink_visible", 1);
                    }
                    r.set_str("status", if reply.contains("computer.commands") { "Dry-run ok — nada foi clicado" } else { "Falha no teste; verifique o brain" });
                    r.set_str("page", "ready");
                    r.set_str("setup_step", "4");
                }

                let finish_n = r.get("finish_setup_trigger").unwrap_or(0);
                if finish_n != *last_finish.borrow() {
                    *last_finish.borrow_mut() = finish_n;
                    mark_setup_done();
                    // Ensure whatever is in Cursor SDK auth is mirrored for next launches.
                    let (ok, em) = load_auth();
                    if ok {
                        if let Ok(mut st) = accounts_shared.lock() {
                            let key = std::fs::read_to_string(auth_json_path())
                                .ok()
                                .and_then(|raw| {
                                    raw.split("\"apiKey\"")
                                        .nth(1)
                                        .and_then(|s| s.split('"').nth(1).map(|x| x.to_string()))
                                })
                                .unwrap_or_default();
                            if !key.is_empty() {
                                let _ = save_key_for_provider(&mut st, "cursor", &key, &em);
                            }
                            sync_account_ui(r, &st);
                        }
                    }
                    r.set_str("page", "main");
                    r.set_str("status", "Pronto — dry-run ativo");
                }

                let send_n = r.get("send_trigger").unwrap_or(0);
                if send_n != *last_send.borrow() {
                    *last_send.borrow_mut() = send_n;
                    sounds_tick.click();
                    let prompt = r.get_str("prompt").unwrap_or_default();
                    if prompt.trim().is_empty() {
                        r.set_str("log_line", "Digite um pedido primeiro.");
                    } else {
                        let mode = r.get_str("mode").unwrap_or_else(|| "dry-run".into());
                        let model = r.get_str("model").unwrap_or_else(|| "default".into());
                        r.set_str("status", "Planejando…");
                        voice_plans.push_back((mode,model,prompt,false));
                    }
                }
            }
        }));

        if result.is_err() {
            eprintln!("moonfall: tick panic swallowed — UI stays up");
        }
    });

    tts::prepare();
    screen_border::start();
    app.run();
    screen_border::stop();
    soft_cursor::stop();
    tray_host::stop();

    if let Ok(mut b) = brain.lock() {
        b.stop();
    }
    Ok(())
}

#[cfg(test)]
mod visual_config_tests {
    #[test]
    fn planner_summary_hides_protocol_and_shows_response() {
        let reply = r#"{"type":"computer.commands","data":{"preview":[{"verb":"say","args":{"text":"MoonFall"}}],"results":[]}}"#;
        assert_eq!(super::summarize_reply(reply), "MoonFall");
    }
    #[test]
    fn native_button_inherits_theme_tokens() {
        use mocida::sys;
        #[repr(C)]
        struct Style { background: sys::UIColor, border: sys::UIColor, text: sys::UIColor }
        #[repr(C)]
        struct ButtonPrefix { tag: *const std::ffi::c_char, margins: [f32; 4], background: *mut std::ffi::c_void, label: *mut std::ffi::c_void, styles: [Style; 4] }
        unsafe {
            let saved = *sys::UITheme_GetGlobal();
            let mut theme: sys::UITheme = std::mem::zeroed();
            sys::UITheme_FillDark(&mut theme);
            theme.primary.r = 17; theme.primary.g = 83; theme.primary.b = 151;
            sys::UITheme_SetGlobal(&theme);
            let button = sys::UIButton_Create(c"Test".as_ptr(), 13.0);
            assert!(!button.is_null());
            let normal = &(*(button as *const ButtonPrefix)).styles[0];
            assert_eq!((normal.background.r, normal.background.g, normal.background.b), (17,83,151));
            sys::UIButton_Destroy(button);
            sys::UITheme_SetGlobal(&saved);
        }
    }
    #[test]
    fn moonfall_requests_portable_glass_and_smoothing() {
        let doc = mui_syntax::parse(super::MUI_BAKED);
        assert!(doc.errors.is_empty(), "{:?}", doc.errors);
        let view = mui_runtime::entry_view(&doc).unwrap();
        let cfg = mui_runtime::window_config(&doc, &view.name);
        assert_eq!(cfg.backdrop.as_deref(), Some("glass"));
        assert_eq!(cfg.aa.as_deref(), Some("ssaa2x"));
        assert!(!cfg.wants_custom_titlebar(), "native window controls must remain available");
    }
}
