//! On/off choices that only the agent reads: reactions with emoji, the border around the screen
//! while it acts, notes it may save to Memória by itself, and whether requests go to Histórico.
//! Saved in `prefs.json`; the agent thread reads them through atomics, never the UI.

use mui_runtime::native::SignalBridge;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

/// Switch signal, saved key and default. The border and self-written memory start off.
const SWITCHES: &[(&str, &str, bool)] = &[
    ("reactions", "reactions", true),
    ("screenBorder", "screenBorder", false),
    ("memAuto", "memoryAuto", false),
    ("journalOn", "history", true),
    ("mascot", "mascot", true),
];

/// Theme pickers (0..=2): the floating bar and the Ajustes window.
const THEMES: &[(&str, &str, i32)] = &[
    ("pillTheme", "pillTheme", 0),
    ("uiTheme", "uiTheme", 0),
];

static VALUES: [AtomicBool; 5] = [AtomicBool::new(true), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(true), AtomicBool::new(true)];
static THEME_VALUES: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];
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
    for (i, (_, key, default)) in THEMES.iter().enumerate() {
        let v = json[key].as_i64().map_or(*default, |n| (n as i32).clamp(0, 2));
        THEME_VALUES[i].store(v, Ordering::SeqCst);
    }
}

fn save() {
    let mut map: serde_json::Map<String, serde_json::Value> =
        SWITCHES.iter().enumerate().map(|(i, (_, key, _))| ((*key).to_owned(), VALUES[i].load(Ordering::SeqCst).into())).collect();
    for (i, (_, key, _)) in THEMES.iter().enumerate() {
        map.insert((*key).to_owned(), THEME_VALUES[i].load(Ordering::SeqCst).into());
    }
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
    shown: Option<([bool; 5], [i32; 2])>,
}

impl PrefsHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let (shown, themes) = match &mut self.shown {
            Some(s) => s,
            None => {
                load();
                let values: [bool; 5] = std::array::from_fn(|i| VALUES[i].load(Ordering::SeqCst));
                for ((signal, _, _), on) in SWITCHES.iter().zip(values) {
                    b.set_i32(signal, i32::from(on));
                }
                let tvals: [i32; 2] = std::array::from_fn(|i| THEME_VALUES[i].load(Ordering::SeqCst));
                for ((signal, _, _), v) in THEMES.iter().zip(tvals) {
                    b.set_i32(signal, v);
                }
                self.shown.insert((values, tvals))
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
        for (i, (signal, _, _)) in THEMES.iter().enumerate() {
            let v = b.get_i32(signal).clamp(0, 2);
            if themes[i] != v {
                themes[i] = v;
                THEME_VALUES[i].store(v, Ordering::SeqCst);
                changed = true;
            }
        }
        let pill = b.get_i32("screen") == 2 && shown[4];
        if pill || (b.get_i32("screen") == 1 && b.get_i32("tab") == 14) {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let tick = (START.get_or_init(std::time::Instant::now).elapsed().as_millis() / 180) as usize;
            let mood = if !pill { b.get_i32("demoFace") }
                else if b.get_i32("pillMic") == 1 { 1 }
                else { match b.get_i32("pillAgent") {
                    1 if b.get("pillTitle") == Some(crate::i18n::tr("Pensando…").as_str()) => 2,
                    1 => 3, 2 | 4 => 5, 3 if b.get_i32("pillReact") == 11 => 5, 3 => 4, _ => 0,
                }};
            let frames: &[i32] = match mood {
                1 => &[6,6,6,0,6,6,6,6,6,3],
                2 => &[2,2,2,2,3,5,5,5,5,9],
                3 => &[1,1,8,4,4,8,3,0],
                4 => &[7,7,7,0,7,7,7,0],
                5 => &[9,9,9,9,3],
                _ => &[0,0,0,0,1,1,1,0,0,3,0,0,0,4,4,4,0,0],
            };
            let frame = frames[tick % frames.len()];
            if b.get_i32("lunaFrame") != frame { b.set_i32("lunaFrame", frame); }
        }
        if changed {
            save();
        }
    }
}
