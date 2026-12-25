//! Ajustes › Histórico: the requests made to Versailles and how each ended, kept only in this
//! PC (`requests.json`, the last 200). Requests are stored with passwords, cards and ID numbers
//! covered, never what was on screen. Turning the switch off deletes the list.

use crate::safety;
use mui_runtime::native::SignalBridge;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

const ROWS: usize = 6;
const MAX_ENTRIES: usize = 200;
const TEXT_MAX: usize = 160;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Done = 0,
    Answer = 1,
    Asked = 2,
    Failed = 3,
    Cancelled = 4,
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    when: String,
    request: String,
    kind: i32,
    detail: String,
}

static VERSION: AtomicU32 = AtomicU32::new(0);
static FILE: Mutex<()> = Mutex::new(());

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(time: *mut SystemTime);
}

#[cfg(target_os = "windows")]
fn now_text() -> String {
    let mut t = SystemTime::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}/{:02} {:02}:{:02}", t.day, t.month, t.hour, t.minute)
}

#[cfg(not(target_os = "windows"))]
fn now_text() -> String {
    std::process::Command::new("date")
        .arg("+%d/%m %H:%M")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("requests.json")
}

fn clean(text: &str) -> String {
    let text = safety::redact(&text.split_whitespace().collect::<Vec<_>>().join(" "));
    if text.chars().count() <= TEXT_MAX {
        text
    } else {
        text.chars().take(TEXT_MAX - 1).collect::<String>() + "…"
    }
}

fn read() -> Vec<Entry> {
    let _guard = FILE.lock();
    let json: serde_json::Value = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    json["entries"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|e| {
                    Some(Entry {
                        when: e["when"].as_str()?.to_owned(),
                        request: e["request"].as_str()?.to_owned(),
                        kind: e["kind"].as_i64().unwrap_or(0) as i32,
                        detail: e["detail"].as_str().unwrap_or("").to_owned(),
                    })
                })
                .take(MAX_ENTRIES)
                .collect()
        })
        .unwrap_or_default()
}

fn write(list: &[Entry]) {
    let _guard = FILE.lock();
    if list.is_empty() {
        let _ = std::fs::remove_file(path());
        return;
    }
    let entries: Vec<serde_json::Value> =
        list.iter().map(|e| serde_json::json!({ "when": e.when, "request": e.request, "kind": e.kind, "detail": e.detail })).collect();
    if let Ok(text) = serde_json::to_string_pretty(&serde_json::json!({ "entries": entries })) {
        let _ = std::fs::create_dir_all(crate::tray::data_dir());
        let _ = std::fs::write(path(), text + "\n");
    }
}

/// Adds a finished request at the top (newest first), when Histórico is on.
pub fn record(request: &str, kind: Kind, detail: &str) {
    if !crate::prefs::history_on() {
        return;
    }
    let request = clean(request.lines().next().unwrap_or(request));
    if request.is_empty() {
        return;
    }
    let detail = if safety::has_card_or_id(detail) || safety::has_secret(detail) { String::new() } else { clean(detail) };
    let mut list = read();
    list.insert(0, Entry { when: now_text(), request, kind: kind as i32, detail });
    list.truncate(MAX_ENTRIES);
    write(&list);
    VERSION.fetch_add(1, Ordering::SeqCst);
}

fn result_text(kind: i32) -> &'static str {
    match kind {
        0 => "Pronto",
        1 => "Respondeu",
        2 => "Perguntou",
        3 => "Não deu",
        _ => "Cancelado",
    }
}

#[derive(Default)]
pub struct JournalHost {
    loaded: bool,
    version: u32,
    on: bool,
    entries: Vec<Entry>,
    page: usize,
}

impl JournalHost {
    fn show(&mut self, b: &mut SignalBridge<'_>) {
        let pages = self.entries.len().div_ceil(ROWS).max(1);
        self.page = self.page.min(pages - 1);
        let start = self.page * ROWS;
        for i in 0..ROWS {
            let e = self.entries.get(start + i);
            let n = i + 1;
            b.set(&format!("jTime{n}"), e.map(|e| e.when.clone()).unwrap_or_default());
            b.set(&format!("jText{n}"), e.map(|e| crate::notes::fit(&e.request, 70)).unwrap_or_default());
            let result = e.map(|e| {
                let label = crate::i18n::tr(result_text(e.kind));
                if e.detail.is_empty() { label } else { crate::notes::fit(&format!("{label} · {}", e.detail), 86) }
            });
            b.set(&format!("jResult{n}"), result.unwrap_or_default());
            b.set_i32(&format!("jKind{n}"), e.map_or(0, |e| e.kind));
        }
        b.set_i32("jRows", self.entries.len().saturating_sub(start).min(ROWS) as i32);
        b.set_i32("jTotal", self.entries.len() as i32);
        b.set("jPageText", format!("{} / {}", self.page + 1, pages));
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let version = VERSION.load(Ordering::SeqCst);
        if !self.loaded || version != self.version {
            if !self.loaded {
                self.on = crate::prefs::history_on();
            }
            self.loaded = true;
            self.version = version;
            self.entries = read();
            self.show(b);
        }
        let on = crate::prefs::history_on();
        if on != self.on {
            self.on = on;
            if !on {
                self.entries.clear();
                write(&self.entries);
                self.show(b);
            }
        }
        let mut changed = false;
        let start = self.page * ROWS;
        let remove = b.get_i32("jRemove");
        if remove != 0 {
            b.set_i32("jRemove", 0);
            let index = start + remove as usize - 1;
            if index < self.entries.len() {
                self.entries.remove(index);
                changed = true;
            }
        }
        let repeat = b.get_i32("jRepeat");
        if repeat != 0 {
            b.set_i32("jRepeat", 0);
            if let Some(e) = self.entries.get(start + repeat as usize - 1) {
                crate::tray::open_pill_with(e.request.clone());
            }
        }
        if b.get_i32("journalClear") == 1 {
            b.set_i32("journalClear", 0);
            if !self.entries.is_empty() {
                self.entries.clear();
                self.page = 0;
                changed = true;
            }
        }
        let nav = b.get_i32("jPageNav");
        if nav != 0 {
            b.set_i32("jPageNav", 0);
            let pages = self.entries.len().div_ceil(ROWS).max(1);
            self.page = if nav == 1 { self.page.saturating_sub(1) } else { (self.page + 1).min(pages - 1) };
            self.show(b);
        }
        if changed {
            write(&self.entries);
            self.show(b);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn requests_are_covered_and_short() {
        let text = super::clean("paga com 4111 1111 1111 1111 por favor");
        assert!(!text.contains("4111 1111"), "{text}");
        assert!(super::clean(&"a".repeat(400)).chars().count() <= super::TEXT_MAX);
        assert_eq!(super::result_text(3), "Não deu");
    }
}
