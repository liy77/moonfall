//! MoonFall host — tray companion + brain supervisor + Freefall-style setup.

mod accounts;
mod brain_proc;
mod login_job;
mod perm_guide;
mod perms_status;
mod hotkey;
mod soft_cursor;
mod tray_host;
mod ui_sound;

#[path = "backend_gen.rs"]
mod backend;

use accounts::AccountsState;
use brain_proc::{mark_setup_done, setup_done, SharedBrain};
use login_job::LoginPhase;
use std::sync::Mutex;
use std::io::{Read, Write};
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
        ("Source Sans 3", fonts.join("SourceSans3-Semibold.ttf")),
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
    std::fs::read_to_string(mui_path()).unwrap_or_else(|_| MUI_BAKED.to_string())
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
    let Some(path) = moon_cursor_path() else {
        return;
    };
    let p = path.to_string_lossy();
    // Hotspot = tip of the arrow (top-left).
    let hx = 2;
    let hy = 2;
    let _ = mocida::Cursor::Default.set_image(&p, hx, hy);
    let _ = mocida::Cursor::Pointer.set_image(&p, hx, hy);
    let _ = mocida::Cursor::Crosshair.set_image(&p, hx, hy);
    mocida::Cursor::Default.apply();
    // Freefall-style soft overlay on the whole Mac (needs Accessibility).
    soft_cursor::start(&path, hx, hy);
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
    let _ = stream.write_all(b"MOONFALL\n");

    let session = format!(
        r#"{{"type":"session.create","data":{{"mode":"{mode}","modes":["dry-run","guide","drive"],"model":"{model}"}}}}"#
    );
    let _ = stream.write_all(session.as_bytes());
    let _ = stream.write_all(b"\n");

    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    let input =
        format!(r#"{{"type":"input.text.append","data":{{"text":"{escaped}"}}}}"#);
    let _ = stream.write_all(input.as_bytes());
    let _ = stream.write_all(b"\n");
    let _ = stream.flush();

    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let mut last = String::from("enviado");
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while std::time::Instant::now() < deadline {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                let s = String::from_utf8_lossy(&buf);
                for line in s.lines() {
                    let t = line.trim();
                    if let Some(start) = t.find('{') {
                        let json = &t[start..];
                        if json.contains("computer.commands")
                            || json.contains("ink.draw")
                            || json.contains("say")
                            || json.contains("error")
                        {
                            last = json.to_string();
                        }
                        if json.contains("computer.commands") {
                            return last;
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }
    last
}

fn parse_ink(reply: &str) -> Option<(i32, i32, String)> {
    if !reply.contains("ink.draw") && !reply.contains("\"x\"") {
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
    // Mac vibrancy / Liquid Glass: transparent SDL window before App::new.
    // Opaque clear kills the OS effect (same fix as remote-control build-ui.sh).
    mocida::app::request_transparent(true);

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
    // Explicit MSAA / AA even if .mui parsing skipped a field.
    app.set_msaa_samples(4);
    app.set_render_quality(mocida::RenderQuality::High);
    app.set_aa_mode(mocida::AAMode::Coverage);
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
    initial.insert("models_label".into(), "auto-smart".into());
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
    let pending_tray_hide = Rc::new(Cell::new(start_page == "main"));
    let tick_slot = Rc::clone(&slot);
    let brain_tick = Arc::clone(&brain);
    let login_tick = Arc::clone(&login);
    let accounts_tick = Arc::clone(&accounts_shared);
    let sounds_tick = sounds.clone();

    let rebuild = {
        let tick_slot = Rc::clone(&tick_slot);
        let source_cell = Rc::clone(&source_cell);
        move || {
            let seed = tick_slot
                .borrow()
                .as_ref()
                .map(|r| r.values())
                .unwrap_or_default();
            let src = source_cell.borrow().clone();
            let loaded = mui_syntax::loader::load_from(&src, Path::new("MoonFall.mui"));
            let comps = loaded.registry();
            if let Some(v) = mui_runtime::entry_view(&loaded.entry) {
                if let Ok((c, r)) = mui_runtime::build_view_seeded(v, &comps, &seed) {
                    let raw = c.into_raw();
                    unsafe {
                        mocida::sys::UIApp_SetChildren(app_ptr, raw);
                    }
                    *tick_slot.borrow_mut() = Some(r);
                }
            }
        }
    };

    app.on_tick(move || {
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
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
                if let Some(r) = tick_slot.borrow().as_ref() {
                    r.set_str(
                        "status",
                        if shown {
                            "Menu da tray aberto"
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
                    let model = r.get_str("model").unwrap_or_else(|| "auto-smart".into());
                    r.set_str("status", "Planejando…");
                    tray_host::set_status("Planejando…");
                    let reply = brain_send(&brain_tick, &mode, &model, &prompt);
                    r.set_str(
                        "log_line",
                        &backend::format_plan_log(
                            &mode,
                            &reply.chars().take(200).collect::<String>(),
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
                        if provider == "demo" {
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
                    tray_host::set_visible(false);
                    window_hide_g();
                    r.set_str("status", "Na tray — clique o ícone para voltar");
                }

                // Mic button / talk_trigger toggle (UI).
                let talk_n = r.get("talk_trigger").unwrap_or(0);
                if talk_n != *last_talk.borrow() {
                    *last_talk.borrow_mut() = talk_n;
                    sounds_tick.click();
                    let on = r.get("talking").unwrap_or(0) != 0;
                    // MUI already flipped talking in onClick; sync status/audio.
                    if on {
                        r.set_str("status", "Ouvindo… solte ^Space quando terminar");
                        mocida::app::window_show();
                        tray_host::set_visible(true);
                    } else {
                        r.set_str("status", "Áudio capturado — envie o pedido");
                    }
                }

                // Global Control+Space push-to-talk.
                if let Some(down) = hotkey::take_edge() {
                    sounds_tick.click();
                    if down {
                        r.set_int("talking", 1);
                        r.set_str("status", "Ouvindo… (^Space)");
                        mocida::app::window_show();
                        tray_host::set_visible(true);
                    } else {
                        r.set_int("talking", 0);
                        r.set_str("status", "Soltou ^Space — diga o pedido ou Enviar");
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
                    let reply = brain_send(&brain_tick, "dry-run", "auto-smart", "scroll down");
                    r.set_str(
                        "log_line",
                        &backend::format_plan_log(
                            "dry-run",
                            &reply.chars().take(200).collect::<String>(),
                        ),
                    );
                    if let Some((x, y, label)) = parse_ink(&reply) {
                        r.set_int("ink_x", x);
                        r.set_int("ink_y", y);
                        r.set_str("ink_label", &label);
                        r.set_int("ink_visible", 1);
                    }
                    r.set_str("status", "Dry-run ok — nada foi clicado");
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
                        let model = r.get_str("model").unwrap_or_else(|| "auto-smart".into());
                        r.set_str("status", "Planejando…");
                        let reply = brain_send(&brain_tick, &mode, &model, &prompt);
                        r.set_str(
                            "log_line",
                            &backend::format_plan_log(
                                &mode,
                                &reply.chars().take(240).collect::<String>(),
                            ),
                        );
                        if let Some((x, y, label)) = parse_ink(&reply) {
                            r.set_int("ink_x", x);
                            r.set_int("ink_y", y);
                            r.set_str("ink_label", &label);
                            r.set_int("ink_visible", 1);
                        }
                        r.set_str("status", "Pronto");
                    }
                }
            }
        }));

        if result.is_err() {
            eprintln!("moonfall: tick panic swallowed — UI stays up");
        }
    });

    app.run();

    if let Ok(mut b) = brain.lock() {
        b.stop();
    }
    Ok(())
}
