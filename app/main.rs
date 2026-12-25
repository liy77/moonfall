//! MoonFall.exe: the Windows app itself. The interface (versailles.mui and its images) is
//! embedded in the executable; MocidaUI renders it natively and the host modules give it
//! the microphone, Parakeet, credentials, the final test and the notification-area icon.
#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

use mui_runtime::native::{self, Options, Outcome};
use std::path::{Path, PathBuf};

#[path = "../host/aec.rs"]
mod aec;
#[path = "../host/agent.rs"]
mod agent;
#[path = "../host/approval.rs"]
mod approval;
#[path = "../host/asr.rs"]
mod asr;
#[path = "../host/kokoro.rs"]
mod kokoro;
#[path = "../host/border.rs"]
mod border;
#[path = "../host/capture.rs"]
mod capture;
#[path = "../host/connections.rs"]
mod connections;
#[path = "../host/mcp.rs"]
mod mcp;
#[path = "../host/cursor.rs"]
mod cursor;
#[path = "../host/decision.rs"]
mod decision;
#[path = "../host/demo.rs"]
mod demo;
mod embedded;
#[path = "../host/fastpath.rs"]
mod fastpath;
#[path = "../host/history.rs"]
mod history;
#[path = "../host/i18n.rs"]
mod i18n;
#[path = "../host/journal.rs"]
mod journal;
#[path = "../host/llm.rs"]
mod llm;
#[path = "../host/local_ai.rs"]
mod local_ai;
#[allow(dead_code)]
#[path = "../host/platform.rs"]
mod platform;
#[allow(dead_code)]
#[path = "../host/updates.rs"]
mod updates;
#[allow(dead_code)]
#[path = "../host/report.rs"]
mod report;
#[path = "../host/models.rs"]
mod models;
#[path = "../host/notes.rs"]
mod notes;
#[path = "../host/planner.rs"]
mod planner;
#[path = "../host/prefs.rs"]
mod prefs;
#[path = "../host/providers.rs"]
mod providers;
#[path = "../host/roster.rs"]
mod roster;
#[path = "../host/safeguards.rs"]
mod safeguards;
#[path = "../host/safety.rs"]
mod safety;
#[path = "../host/speech.rs"]
mod speech;
#[path = "../host/tray.rs"]
mod tray;
#[path = "../host/uia.rs"]
mod uia;
#[path = "../host/voice.rs"]
mod voice;
#[path = "../host/wake.rs"]
mod wake;
#[path = "../host/words.rs"]
mod words;

const SOURCE: &str = include_str!("../ui/versailles.mui");

fn main() {
    if let Err(message) = run() {
        tray::fatal(&format!("{}\n\n{message}", i18n::tr("O MoonFall não conseguiu abrir.")));
    }
}

/// Images are read from disk by the renderer, so the embedded copies are kept in sync under
/// %LOCALAPPDATA%\MoonFall\app (rewritten only when their bytes change).
fn unpack() -> Result<PathBuf, String> {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("MoonFall")
        .join("app");
    for (name, bytes) in embedded::FILES {
        let path = dir.join(name);
        if std::fs::read(&path).is_ok_and(|old| old == *bytes) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(dir)
}

fn run() -> Result<(), String> {
    tray::wait_for_previous();
    let Some(_instance) = tray::SingleInstance::acquire() else {
        return Ok(());
    };
    tray::migrate_from_versailles();
    let dir = unpack()?;
    let onboarded = tray::onboarded();
    let background = onboarded && std::env::args().any(|a| a == "--background");
    // Once set up, MoonFall opens on Ajustes, like the macOS app. Started hidden, it holds an
    // empty screen until the window is shown, so the pill opens without tearing Ajustes down.
    let source = if background {
        tray::start_idle();
        SOURCE.replacen("mut screen = signal(0)", "mut screen = signal(2)", 1)
    } else if onboarded {
        SOURCE.replacen("mut screen = signal(0)", "mut screen = signal(1)", 1)
    } else {
        SOURCE.to_owned()
    };
    let mut args = std::env::args().skip_while(|a| a != "--tab").skip(1);
    let source = match args.next().and_then(|t| t.parse::<u8>().ok()).filter(|t| *t <= 14) {
        Some(tab) => source.replacen("mut tab = signal(0)", &format!("mut tab = signal({tab})"), 1),
        None => source,
    };
    let source = i18n::localize_mui(&source);
    mui_runtime::validate_source(&source)?;
    let doc = mui_syntax::parse(&source);
    let entry = mui_runtime::entry_view(&doc).ok_or("missing entry view")?;
    let cfg = mui_runtime::window_config(&doc, &entry.name);

    let mut voice_host = voice::VoiceHost::default();
    let mut provider_host = providers::ProviderHost::default();
    let mut demo_host = demo::DemoHost::default();
    let mut tray_host = tray::TrayHost::default();
    let mut agent_host = agent::AgentHost::default();
    let mut history_host = history::HistoryHost::default();
    let mut model_host = models::ModelHost::default();
    let mut safeguard_host = safeguards::SafeguardHost::default();
    let mut speech_host = speech::SpeechHost::default();
    let mut local_ai_host = local_ai::LocalAiHost::default();
    let mut language_host = i18n::LanguageHost::default();
    let mut prefs_host = prefs::PrefsHost::default();
    let mut notes_host = notes::NotesHost::default();
    let mut journal_host = journal::JournalHost::default();
    let mut connections_host = connections::ConnectionsHost::default();
    let mut mcp_host = mcp::McpHost::default();
    let mut roster_host = roster::RosterHost::default();
    let mut wake_host = wake::WakeHost::default();
    let mut words_host = words::WordsHost::default();
    let mut tick = |b: &mut native::SignalBridge<'_>| {
        language_host.tick(b);
        prefs_host.tick(b);
        notes_host.tick(b);
        journal_host.tick(b);
        connections_host.tick(b);
        mcp_host.tick(b);
        history_host.tick(b);
        voice_host.tick(b);
        wake_host.tick(b);
        words_host.tick(b);
        local_ai_host.tick(b);
        provider_host.tick(b);
        roster_host.tick(b);
        model_host.tick(b);
        safeguard_host.tick(b);
        speech_host.tick(b);
        demo_host.tick(b);
        tray_host.tick(b);
        agent_host.tick(b);
        language_host.translate_display(b);
    };
    let mut ready = |_: &str| tray::install();
    let options = Options {
        base_dir: Some(Path::new(&dir)),
        seed: None,
        hidden: background,
        probe: false,
        on_ready: Some(&mut ready),
        on_poll: None,
        on_tick: Some(&mut tick),
    };
    // SAFETY: run() is invoked once, synchronously, from main().
    match unsafe { native::try_run(&doc, &cfg, options) }? {
        Outcome::Closed { .. } => Ok(()),
        Outcome::Unsupported(reason) => Err(reason),
        Outcome::Reload(_) => Err("unexpected reload request".into()),
    }
}
