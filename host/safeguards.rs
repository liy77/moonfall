//! Ajustes › Salvaguardas: the kinds of action that always need the person's authorization, and
//! their own rules (a word, app or site that makes the agent ask or refuse). Saved in
//! `safeguards.json`; the agent reads it at the start of every turn and applies it after the
//! SafetyGate (`safety::guard`), which can only make a step stricter.

use crate::safety::Guards;
use mui_runtime::native::SignalBridge;

const MAX_RULES: usize = 6;

/// Switch signal, saved key, and its default (the macOS defaults: apagar para sempre and
/// senhas e instaladores start on).
const SWITCHES: &[(&str, &str, bool)] = &[
    ("askSend", "send", false),
    ("askPay", "pay", false),
    ("askDeleteForever", "deleteForever", true),
    ("askTrash", "trash", false),
    ("askClose", "close", false),
    ("askCopy", "copy", false),
    ("askTerminal", "terminal", false),
    ("askInstallers", "installers", true),
];

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("safeguards.json")
}

struct Saved {
    switches: Vec<bool>,
    rules: Vec<(String, bool)>,
}

fn read() -> Saved {
    let json: serde_json::Value = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let switches = SWITCHES.iter().map(|(_, key, default)| json["ask"][key].as_bool().unwrap_or(*default)).collect();
    let rules = json["rules"]
        .as_array()
        .map(|rules| {
            rules
                .iter()
                .filter_map(|r| Some((r["term"].as_str()?.trim().to_owned(), r["block"].as_bool().unwrap_or(false))))
                .filter(|(t, _)| !t.is_empty())
                .take(MAX_RULES)
                .collect()
        })
        .unwrap_or_default();
    Saved { switches, rules }
}

fn write(saved: &Saved) {
    let ask: serde_json::Map<String, serde_json::Value> =
        SWITCHES.iter().zip(&saved.switches).map(|((_, key, _), on)| ((*key).to_owned(), serde_json::Value::from(*on))).collect();
    let rules: Vec<serde_json::Value> = saved.rules.iter().map(|(term, block)| serde_json::json!({ "term": term, "block": block })).collect();
    let json = serde_json::json!({ "ask": ask, "rules": rules });
    if let Ok(text) = serde_json::to_string_pretty(&json) {
        let _ = std::fs::create_dir_all(crate::tray::data_dir());
        let _ = std::fs::write(path(), text + "\n");
    }
}

/// The safeguards as the agent applies them.
pub fn load() -> Guards {
    let s = read();
    let on = |i: usize| s.switches.get(i).copied().unwrap_or(false);
    Guards {
        send: on(0),
        pay: on(1),
        delete_forever: on(2),
        trash: on(3),
        close: on(4),
        copy: on(5),
        terminal: on(6),
        installers: on(7),
        rules: s.rules,
    }
}

#[derive(Default)]
pub struct SafeguardHost {
    saved: Option<Saved>,
}

impl SafeguardHost {
    fn show_rules(saved: &Saved, b: &mut SignalBridge<'_>) {
        for i in 0..MAX_RULES {
            let (term, block) = saved.rules.get(i).cloned().unwrap_or_default();
            b.set(&format!("guard{}", i + 1), term);
            b.set_i32(&format!("guardKind{}", i + 1), i32::from(block));
        }
        b.set_i32("guardCount", saved.rules.len() as i32);
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let saved = match &mut self.saved {
            Some(s) => s,
            None => {
                let s = read();
                for ((signal, _, _), on) in SWITCHES.iter().zip(&s.switches) {
                    b.set_i32(signal, i32::from(*on));
                }
                Self::show_rules(&s, b);
                self.saved.insert(s)
            }
        };

        let mut changed = false;
        for (i, (signal, _, _)) in SWITCHES.iter().enumerate() {
            let on = b.get_i32(signal) != 0;
            if saved.switches[i] != on {
                saved.switches[i] = on;
                changed = true;
            }
        }

        let add = b.get_i32("guardAdd");
        if add != 0 {
            b.set_i32("guardAdd", 0);
            let term: String = b.get("guardInput").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
            let folded = crate::safety::fold(&term);
            if term.chars().count() < 2 {
                b.set("guardNote", "Digite uma palavra, um app ou um site.");
            } else if saved.rules.iter().any(|(t, _)| crate::safety::fold(t) == folded) {
                b.set("guardNote", "Essa regra já existe.");
            } else if saved.rules.len() >= MAX_RULES {
                b.set("guardNote", "Cabem até 6 regras. Remova uma para incluir outra.");
            } else {
                let term: String = term.chars().take(40).collect();
                saved.rules.push((term, add == 2));
                b.set("guardInput", "");
                b.set("guardNote", "");
                Self::show_rules(saved, b);
                changed = true;
            }
        }

        let remove = b.get_i32("guardRemove");
        if remove != 0 {
            b.set_i32("guardRemove", 0);
            let index = remove as usize - 1;
            if index < saved.rules.len() {
                saved.rules.remove(index);
                Self::show_rules(saved, b);
                changed = true;
            }
        }

        if changed {
            write(saved);
        }
    }
}
