//! On/off choices that only the agent reads: reactions with emoji, the border around the screen
//! while it acts, notes it may save to Memória by itself, and whether requests go to Histórico.
//! Saved in `prefs.json`; the agent thread reads them through atomics, never the UI.

use mui_runtime::native::SignalBridge;
use std::sync::atomic::{AtomicBool, Ordering};

/// Switch signal, saved key and default. The border and self-written memory start off.
const SWITCHES: &[(&str, &str, bool)] = &[
    ("reactions", "reactions", true),
    ("screenBorder", "screenBorder", false),
    ("memAuto", "memoryAuto", false),
    ("journalOn", "history", true),
];

static VALUES: [AtomicBool; 4] = [AtomicBool::new(true), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(true)];
static LOADED: AtomicBool = AtomicBool::new(false);

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("prefs.json")
}

fn load() {
    if LOADED.swap(true, Ordering::SeqCst) {
        return;
    }
    let json: serde_json::Value = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for (i, (_, key, default)) in SWITCHES.iter().enumerate() {
        VALUES[i].store(json[key].as_bool().unwrap_or(*default), Ordering::SeqCst);
    }
}

fn save() {
    let map: serde_json::Map<String, serde_json::Value> =
        SWITCHES.iter().enumerate().map(|(i, (_, key, _))| ((*key).to_owned(), VALUES[i].load(Ordering::SeqCst).into())).collect();
    if let Ok(text) = serde_json::to_string_pretty(&serde_json::Value::Object(map)) {
        let _ = std::fs::create_dir_all(crate::tray::data_dir());
        let _ = std::fs::write(path(), text + "\n");
    }
}

fn get(i: usize) -> bool {
    load();
    VALUES[i].load(Ordering::SeqCst)
}

pub fn reactions() -> bool {
    get(0)
}

pub fn screen_border() -> bool {
    get(1)
}

pub fn memory_auto() -> bool {
    get(2)
}

pub fn history_on() -> bool {
    get(3)
}

#[derive(Default)]
pub struct PrefsHost {
    shown: Option<[bool; 4]>,
}

impl PrefsHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let shown = match &mut self.shown {
            Some(s) => s,
            None => {
                load();
                let values: [bool; 4] = std::array::from_fn(|i| VALUES[i].load(Ordering::SeqCst));
                for ((signal, _, _), on) in SWITCHES.iter().zip(values) {
                    b.set_i32(signal, i32::from(on));
                }
                self.shown.insert(values)
            }
        };
        let mut changed = false;
        for (i, (signal, _, _)) in SWITCHES.iter().enumerate() {
            let on = b.get_i32(signal) != 0;
            if shown[i] != on {
                shown[i] = on;
                VALUES[i].store(on, Ordering::SeqCst);
                changed = true;
            }
        }
        if changed {
            save();
        }
    }
}
