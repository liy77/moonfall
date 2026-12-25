//! Languages (Ajustes › Geral › Idioma). The interface is written in Brazilian Portuguese; the
//! other languages are tables in ui/i18n/<code>.txt, one "source|||translation" per line.
//! The .mui is translated once when it loads; changing the language restarts the app. Host
//! messages go through `tr`. A source with `{}` is a template: the pieces it captures are
//! translated too, so "Enviar: “Ok” em Chrome" becomes "Send: “Ok” in Chrome".

use mui_runtime::native::SignalBridge;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Code, the name in its own language, its flag, and the xAI voice language.
pub const LANGS: [(&str, &str, &str, &str); 8] = [
    ("pt-BR", "Português (Brasil)", "assets/flags/br.png", "pt-BR"),
    ("pt-PT", "Português (Portugal)", "assets/flags/pt.png", "pt-PT"),
    ("en", "English", "assets/flags/gb.png", "en"),
    ("de", "Deutsch", "assets/flags/de.png", "de"),
    ("ru", "Русский", "assets/flags/ru.png", "ru"),
    ("fr", "Français", "assets/flags/fr.png", "fr"),
    ("ja", "日本語", "assets/flags/jp.png", "ja"),
    ("zh-CN", "简体中文", "assets/flags/cn.png", "zh"),
];

const TABLES: [&str; 8] = [
    "",
    include_str!("../ui/i18n/pt-PT.txt"),
    include_str!("../ui/i18n/en.txt"),
    include_str!("../ui/i18n/de.txt"),
    include_str!("../ui/i18n/ru.txt"),
    include_str!("../ui/i18n/fr.txt"),
    include_str!("../ui/i18n/ja.txt"),
    include_str!("../ui/i18n/zh-CN.txt"),
];

static CURRENT: AtomicUsize = AtomicUsize::new(usize::MAX);

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

#[cfg(not(target_os = "windows"))]
fn from_windows() -> usize {
    let raw = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if raw.starts_with("pt_br") || raw.starts_with("pt-br") {
        0
    } else if raw.starts_with("pt") {
        1
    } else if raw.starts_with("de") {
        3
    } else if raw.starts_with("fr") {
        4
    } else if raw.starts_with("ja") {
        5
    } else if raw.starts_with("ru") {
        6
    } else if raw.starts_with("zh") {
        7
    } else {
        2
    }
}

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("language.txt")
}

/// The Windows display language, mapped to one of ours; anything else gets English.
#[cfg(target_os = "windows")]
fn from_windows() -> usize {
    let id = unsafe { GetUserDefaultUILanguage() };
    match (id & 0x3ff, id >> 10) {
        (0x16, 2) => 1,
        (0x16, _) => 0,
        (0x09, _) => 2,
        (0x07, _) => 3,
        (0x19, _) => 4,
        (0x0c, _) => 5,
        (0x11, _) => 6,
        (0x04, _) => 7,
        _ => 2,
    }
}

pub fn current() -> usize {
    let i = CURRENT.load(Ordering::Relaxed);
    if i != usize::MAX {
        return i;
    }
    let saved = std::fs::read_to_string(path()).ok().and_then(|s| LANGS.iter().position(|l| l.0 == s.trim()));
    let i = saved.unwrap_or_else(from_windows);
    CURRENT.store(i, Ordering::Relaxed);
    i
}

pub fn save(index: usize) {
    if let Some(lang) = LANGS.get(index) {
        let _ = std::fs::create_dir_all(crate::tray::data_dir());
        let _ = std::fs::write(path(), lang.0);
    }
}

/// The language xAI should speak in.
struct Table {
    exact: HashMap<&'static str, &'static str>,
    /// Literal pieces around each `{}`, and the translation; most specific first.
    templates: Vec<(Vec<&'static str>, &'static str)>,
}

fn parse(text: &'static str) -> Table {
    let mut exact = HashMap::new();
    let mut templates = Vec::new();
    for line in text.lines() {
        let Some((source, target)) = line.split_once("|||") else { continue };
        if source.is_empty() || target.is_empty() || source.starts_with('#') {
            continue;
        }
        if source.contains("{}") {
            templates.push((source.split("{}").collect::<Vec<_>>(), target));
        } else {
            exact.insert(source, target);
        }
    }
    templates.sort_by_key(|(parts, _): &(Vec<&str>, &str)| std::cmp::Reverse(parts.iter().map(|p| p.len()).sum::<usize>()));
    Table { exact, templates }
}

fn table(index: usize) -> Option<&'static Table> {
    static PARSED: [OnceLock<Table>; TABLES.len()] = [const { OnceLock::new() }; TABLES.len()];
    (index > 0 && index < TABLES.len()).then(|| PARSED[index].get_or_init(|| parse(TABLES[index])))
}

/// Matches `text` against a template's literal pieces; returns the captured pieces.
fn captures<'a>(parts: &[&str], text: &'a str) -> Option<Vec<&'a str>> {
    let (first, rest) = parts.split_first()?;
    let mut tail = text.strip_prefix(first)?;
    let mut found = Vec::new();
    for (i, part) in rest.iter().enumerate() {
        let last = i + 1 == rest.len();
        let at = if last {
            if !tail.ends_with(part) {
                return None;
            }
            tail.len() - part.len()
        } else if part.is_empty() {
            return None;
        } else {
            tail.find(part)?
        };
        found.push(&tail[..at]);
        tail = &tail[at + part.len()..];
    }
    (found.iter().all(|c| !c.is_empty())).then_some(found)
}

fn translate(table: &Table, text: &str, templates: bool, depth: u8) -> Option<String> {
    if let Some(t) = table.exact.get(text) {
        return Some((*t).to_owned());
    }
    if !templates || depth > 3 || text.len() > 400 {
        return None;
    }
    for (parts, target) in &table.templates {
        let Some(found) = captures(parts, text) else { continue };
        let mut out = String::with_capacity(target.len() + text.len());
        let mut pieces = target.split("{}");
        out.push_str(pieces.next().unwrap_or(""));
        for (capture, piece) in found.iter().zip(pieces) {
            out.push_str(&translate(table, capture, true, depth + 1).unwrap_or_else(|| (*capture).to_owned()));
            out.push_str(piece);
        }
        return Some(out);
    }
    None
}

/// A host message in the chosen language (unknown text comes back unchanged).
pub fn tr(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    match table(current()) {
        Some(t) => translate(t, text, true, 0).unwrap_or_else(|| text.to_owned()),
        None => text.to_owned(),
    }
}

/// Translates every string literal of the .mui that the table knows; comments are skipped.
pub fn localize_mui(source: &str) -> String {
    match table(current()) {
        Some(table) => localize_with(source, table),
        None => source.to_owned(),
    }
}

fn localize_with(source: &str, table: &Table) -> String {
    let mut out = String::with_capacity(source.len() + source.len() / 4);
    let bytes = source.as_bytes();
    let (mut i, mut copied) = (0, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' => {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b'"' && bytes[end] != b'\n' {
                    end += if bytes[end] == b'\\' { 2 } else { 1 };
                }
                if end >= bytes.len() || bytes[end] != b'"' {
                    i = end;
                    continue;
                }
                let keep = kept_value(&source[..i]);
                if let Some(t) = table.exact.get(&source[start..end]).filter(|_| !keep) {
                    out.push_str(&source[copied..start]);
                    out.push_str(t);
                    copied = end;
                }
                i = end + 1;
            }
            _ => i += 1,
        }
    }
    out.push_str(&source[copied..]);
    out
}

/// Signals whose values the host reads back (provider names, shortcut keys) keep their
/// original text, and so does any literal a condition compares against.
const KEPT_SIGNALS: [&str; 4] = ["editName", "editHost", "shortcutA", "shortcutB"];

fn kept_value(before: &str) -> bool {
    let line = before.rsplit('\n').next().unwrap_or("").trim_end();
    if line.ends_with("==") || line.ends_with("!=") {
        return true;
    }
    let line = line.strip_suffix("signal(").map(str::trim_end).unwrap_or(line);
    let Some(line) = line.strip_suffix('=') else { return false };
    let name = line.trim_end().rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("");
    KEPT_SIGNALS.contains(&name)
}

/// Ajustes › Geral › Idioma: picking another language saves it and restarts the app in it.
#[derive(Default)]
pub struct LanguageHost {
    initialized: bool,
    /// Last value seen in each display signal, so only new text is looked up.
    seen: HashMap<&'static str, String>,
}

/// Text signals the host modules fill with Portuguese status text. Their values are never
/// read back by the host, so they can be shown translated. The pill's detail is not here:
/// it holds the person's request and the model's words.
const DISPLAY: [&str; 51] = [
    "pillTitle", "demoNote", "modelName", "effortName", "effortNote", "optTitle", "optNote", "opt1", "opt2", "opt3", "opt4",
    "opt5", "opt6", "opt7", "opt8", "guardNote", "micName", "micStatus", "parakeetStatus", "providerNote",
    "shortcutNote", "ttsNote", "stChatGPT", "stGemini", "stGrok", "stJev", "stOpenCode", "stQuebraGalho", "stXai",
    "skillNote", "memNote", "slackStatus", "slackNote", "discordStatus", "discordNote", "jResult1", "jResult2",
    "jResult3", "jResult4", "jResult5", "jResult6", "qwenStatus", "showuiStatus", "kokoroStatus",
    "teamsStatus", "teamsNote", "emailStatus", "emailNote", "waStatus", "waApp", "waNote",
];

impl LanguageHost {
    /// Runs after the other hosts each tick.
    pub fn translate_display(&mut self, b: &mut SignalBridge<'_>) {
        if current() == 0 {
            return;
        }
        for name in DISPLAY {
            let value = b.get(name).unwrap_or_default();
            if self.seen.get(name).is_some_and(|s| s == value) {
                continue;
            }
            let shown = tr(value);
            if shown != value {
                b.set(name, shown.as_str());
            }
            self.seen.insert(name, shown);
        }
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            b.set_i32("langIndex", current() as i32);
        }
        let pick = b.get_i32("langPick");
        if pick == 0 {
            return;
        }
        b.set_i32("langPick", 0);
        let index = (pick - 1) as usize;
        if index < LANGS.len() && index != current() {
            save(index);
            b.set_i32("langIndex", index as i32);
            crate::tray::relaunch();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Table {
        parse("Enviar|||Send\n{}: {} em {}|||{}: {} in {}\nAbrindo {}…|||Opening {}…\nFechar|||Close\n")
    }

    #[test]
    fn templates_translate_their_pieces() {
        let t = sample();
        assert_eq!(translate(&t, "Enviar: “Ok” em Chrome", true, 0).as_deref(), Some("Send: “Ok” in Chrome"));
        assert_eq!(translate(&t, "Abrindo Calculadora…", true, 0).as_deref(), Some("Opening Calculadora…"));
        assert_eq!(translate(&t, "Abrindo Calculadora…", false, 0), None);
        assert_eq!(translate(&t, "nada a ver", true, 0), None);
    }

    #[test]
    fn mui_literals_but_not_comments() {
        let t = sample();
        let src = "// \"Fechar\" here\nButton(\"Fechar\", x: 1)\nText(\"Fechar ${a}\", t: \"a\\\"b\")\n";
        assert_eq!(localize_with(src, &t), "// \"Fechar\" here\nButton(\"Close\", x: 1)\nText(\"Fechar ${a}\", t: \"a\\\"b\")\n");
        let src = "mut shortcutB = signal(\"Fechar\")\nmut note = signal(\"Fechar\")\nif x == \"Fechar\" { Text(\"Fechar\") }\nonClick: { editName = \"Fechar\"; note = \"Fechar\" }\n";
        assert_eq!(
            localize_with(src, &t),
            "mut shortcutB = signal(\"Fechar\")\nmut note = signal(\"Close\")\nif x == \"Fechar\" { Text(\"Close\") }\nonClick: { editName = \"Fechar\"; note = \"Close\" }\n"
        );
    }

    #[test]
    fn every_table_keeps_placeholders() {
        for (i, text) in TABLES.iter().enumerate().skip(1) {
            for line in text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
                let (s, t) = line.split_once("|||").unwrap_or_else(|| panic!("{}: no separator in {line:?}", LANGS[i].0));
                assert_eq!(s.matches("{}").count(), t.matches("{}").count(), "{}: {line:?}", LANGS[i].0);
                let vars = |x: &str| {
                    let mut v: Vec<String> = x.match_indices("${").map(|(at, _)| x[at..].split('}').next().unwrap_or("").to_owned()).collect();
                    v.sort();
                    v
                };
                assert_eq!(vars(s), vars(t), "{}: {line:?}", LANGS[i].0);
                assert!(!t.contains('"') || t.contains("\\\""), "{}: raw quote in {line:?}", LANGS[i].0);
            }
        }
    }

    #[test]
    fn interface_validates_in_every_language() {
        for (i, text) in TABLES.iter().enumerate().skip(1) {
            let source = localize_with(crate::SOURCE, &parse(text));
            assert_ne!(source, crate::SOURCE, "{}", LANGS[i].0);
            mui_runtime::validate_source(&source).unwrap_or_else(|e| panic!("{}: {e}", LANGS[i].0));
            for kept in ["shortcutB = \"Espaço\"", "shortcutB == \"Espaço\""] {
                assert!(source.contains(kept), "{}: {kept}", LANGS[i].0);
            }
        }
    }
}
