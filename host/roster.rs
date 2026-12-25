//! The person's provider lists, as on macOS: for Texto (who plans and writes) and Decisão (who
//! finds things on the screen picture), the order, which are on, and whether each is ready now.
//! The first ready provider does the work and the next ones take over when it fails. Saved in
//! `providers.json`; the Claude risk notice acceptance is kept there too. The lists in Ajustes
//! are filled from here into fixed row slots.

use crate::decision::{Decider, Wire};
use crate::i18n;
use crate::llm::{self, ClaudeState, Kind};
use crate::providers;
use mui_runtime::native::SignalBridge;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Decision,
    Text,
}

impl Group {
    fn key(self) -> &'static str {
        match self {
            Group::Decision => "decision",
            Group::Text => "text",
        }
    }
    fn prefix(self) -> &'static str {
        match self {
            Group::Decision => "d",
            Group::Text => "t",
        }
    }
    fn defaults(self) -> &'static [&'static str] {
        match self {
            Group::Decision => &["grok", "jev", "gemini-decisions", "opencode", "quebragalho"],
            Group::Text => &["grok", "chatgpt", "claude", "gemini", "anthropic", "openai"],
        }
    }
}

/// One provider: its id, the name its model choice is saved under, its icon, and the host its
/// editor saves the key for.
struct Entry {
    id: &'static str,
    name: &'static str,
    icon: i32,
    host: &'static str,
    credential: &'static str,
}

const ENTRIES: &[Entry] = &[
    Entry { id: "grok", name: "Grok Build", icon: 1, host: "api.cursor.sh", credential: "api.x.ai" },
    Entry { id: "jev", name: "TypeSafe Jev", icon: 2, host: "jev.dev", credential: "jev.dev" },
    Entry { id: "gemini-decisions", name: "Google Gemini Decisions", icon: 3, host: "generativelanguage.googleapis.com", credential: "generativelanguage.googleapis.com" },
    Entry { id: "opencode", name: "OpenCode", icon: 4, host: "opencode.ai", credential: "opencode.ai" },
    Entry { id: "quebragalho", name: "QuebraGalho", icon: 5, host: "api.quebragalho.dev", credential: "api.quebragalho.dev" },
    Entry { id: "chatgpt", name: "ChatGPT (seu plano)", icon: 6, host: "chatgpt.com", credential: "chatgpt.com" },
    Entry { id: "claude", name: "Claude (sua assinatura)", icon: 7, host: "claude.ai", credential: "" },
    Entry { id: "gemini", name: "Google Gemini", icon: 3, host: "generativelanguage.googleapis.com", credential: "generativelanguage.googleapis.com" },
    Entry { id: "anthropic", name: "Anthropic", icon: 8, host: "api.anthropic.com", credential: "api.anthropic.com" },
    Entry { id: "openai", name: "OpenAI Compatible", icon: 6, host: "api.openai.com", credential: "api.openai.com" },
];

fn entry(id: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.id == id)
}

fn entry_by_name(name: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.name == name)
}

fn text_kind(id: &str) -> Option<Kind> {
    Some(match id {
        "grok" => Kind::Grok,
        "chatgpt" => Kind::ChatGPT,
        "claude" => Kind::Claude,
        "gemini" => Kind::Gemini,
        "anthropic" => Kind::Anthropic,
        "openai" => Kind::OpenAI,
        _ => return None,
    })
}

#[derive(Clone, Debug, Default)]
struct Saved {
    decision: Vec<String>,
    text: Vec<String>,
    /// "decision:id" / "text:id" turned off with the Ativo switch.
    off: Vec<String>,
    claude_consent: bool,
}

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("providers.json")
}

/// The saved order, with any provider it lacks added at the end and unknown ones dropped.
fn order(saved: &[String], group: Group) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in saved {
        if group.defaults().contains(&id.as_str()) && !out.contains(id) {
            out.push(id.clone());
        }
    }
    for id in group.defaults() {
        if !out.iter().any(|x| x == id) {
            out.push((*id).to_owned());
        }
    }
    out
}

fn load() -> Saved {
    let v: serde_json::Value = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let list = |k: &str| -> Vec<String> { v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default() };
    Saved {
        decision: order(&list("decision"), Group::Decision),
        text: order(&list("text"), Group::Text),
        off: list("off"),
        claude_consent: v["claudeConsent"].as_bool().unwrap_or(false),
    }
}

fn save(s: &Saved) {
    let v = serde_json::json!({ "decision": s.decision, "text": s.text, "off": s.off, "claudeConsent": s.claude_consent });
    let _ = std::fs::create_dir_all(crate::tray::data_dir());
    if let Ok(text) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(path(), text + "\n");
    }
}

impl Saved {
    fn list(&self, g: Group) -> &Vec<String> {
        match g {
            Group::Decision => &self.decision,
            Group::Text => &self.text,
        }
    }
    fn list_mut(&mut self, g: Group) -> &mut Vec<String> {
        match g {
            Group::Decision => &mut self.decision,
            Group::Text => &mut self.text,
        }
    }
    fn is_on(&self, g: Group, id: &str) -> bool {
        !self.off.iter().any(|x| *x == format!("{}:{id}", g.key()))
    }
}

pub fn claude_consent() -> bool {
    load().claude_consent
}

/// Claude Code's sign-in as last checked; None until a check ran.
static CLAUDE: Mutex<Option<ClaudeState>> = Mutex::new(None);

fn has_credential(e: &Entry) -> bool {
    !e.credential.is_empty() && providers::cred_read(e.credential).is_some_and(|k| !k.trim().is_empty())
}

/// Ready to take a request now. Claude Code counts once accepted and installed; a missing
/// login shows up when it runs, and the next provider takes over.
fn ready(e: &Entry, s: &Saved) -> bool {
    match e.id {
        "claude" => {
            s.claude_consent && llm::find_claude().is_some() && !matches!(*CLAUDE.lock().unwrap_or_else(|p| p.into_inner()), Some(ClaudeState::SignedOut))
        }
        _ => has_credential(e),
    }
}

/// The Texto providers that can take the request, in the person's order.
pub fn text_chain() -> Vec<(Kind, &'static str)> {
    let s = load();
    s.text
        .iter()
        .filter(|id| s.is_on(Group::Text, id))
        .filter_map(|id| entry(id))
        .filter(|e| ready(e, &s))
        .filter_map(|e| Some((text_kind(e.id)?, e.name)))
        .collect()
}

/// The Decisão provider that finds described things on the picture: the first one on and
/// ready. Grok first means the planner places points itself, so there is none.
pub fn decider() -> Option<Decider> {
    let s = load();
    let e = s.decision.iter().filter(|id| s.is_on(Group::Decision, id)).filter_map(|id| entry(id)).find(|e| ready(e, &s))?;
    let (model, _) = crate::models::choice(e.name);
    let wire = match e.id {
        "jev" => Wire::SystemOne { url: "https://api.typesafe.ai/v1/systemone".into(), opencode: false },
        "opencode" => Wire::SystemOne { url: "https://opencode.ai/inference/systemone/v1/systemone".into(), opencode: true },
        "quebragalho" => Wire::SystemOne { url: "https://api.quebragalho.dev/v1/systemone".into(), opencode: false },
        "gemini-decisions" => Wire::Gemini,
        _ => return None,
    };
    let label = match e.id {
        "jev" => "Jev",
        "opencode" => "OpenCode",
        "quebragalho" => "QuebraGalho",
        _ => "Gemini Decisions",
    };
    Some(Decider { label, host: e.credential, model, wire })
}

/// The status a row shows.
fn status(e: &Entry, s: &Saved, on: bool) -> (&'static str, bool) {
    if !on {
        return ("Desligado", false);
    }
    match e.id {
        "grok" => {
            if has_credential(e) { ("Pronto", true) } else { ("Falta a chave da xAI", false) }
        }
        "chatgpt" => {
            if has_credential(e) { ("Conectado ao ChatGPT", true) } else { ("Entre com o ChatGPT", false) }
        }
        "claude" => {
            if !s.claude_consent {
                ("Aceite o aviso", false)
            } else if llm::find_claude().is_none() {
                ("Claude Code não instalado", false)
            } else {
                match *CLAUDE.lock().unwrap_or_else(|p| p.into_inner()) {
                    Some(ClaudeState::SignedOut) => ("Entre no Claude Code", false),
                    Some(ClaudeState::NotInstalled) => ("Claude Code não instalado", false),
                    Some(ClaudeState::Ready) => ("Pronto", true),
                    None => ("Instalado", true),
                }
            }
        }
        _ => {
            if has_credential(e) { ("Chave salva", true) } else { ("Falta a chave", false) }
        }
    }
}

fn claude_text(state: Option<ClaudeState>) -> &'static str {
    match state {
        None => "Verificando o Claude Code…",
        Some(ClaudeState::NotInstalled) => "O Claude Code não está instalado. Instale com o comando que está em claude.com/claude-code e tente de novo.",
        Some(ClaudeState::SignedOut) => "O Claude Code não está conectado. Abra o Terminal, rode claude uma vez e entre na sua conta.",
        Some(ClaudeState::Ready) => "Claude Code instalado e conectado à sua conta.",
    }
}

type Check = Arc<Mutex<Option<ClaudeState>>>;

/// Distance between two provider rows.
const PITCH: i32 = 46;
/// A row's drag distance while nobody holds it; a press sets it to 0.
const IDLE: i32 = 9999;

/// A row being dragged: where it was, where it would land, and how far the pointer went.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Drag {
    group: Group,
    from: usize,
    to: usize,
    dy: i32,
}

#[derive(Default)]
pub struct RosterHost {
    visible: bool,
    drag: Option<Drag>,
    /// Where the first row sits on the screen showing the lists.
    top: i32,
    /// Signals whose change means a credential may have changed.
    watched: String,
    edit_key: String,
    edit_active: i32,
    consent: i32,
    check: Option<Check>,
}

impl RosterHost {
    fn group_of(b: &SignalBridge<'_>) -> Option<Group> {
        match b.get_i32("provGroup") {
            0 => Some(Group::Decision),
            1 => Some(Group::Text),
            _ => None,
        }
    }

    fn fill(&self, b: &mut SignalBridge<'_>) {
        let s = load();
        for g in [Group::Decision, Group::Text] {
            let p = g.prefix();
            let list = s.list(g);
            let mut first = true;
            for (k, id) in list.iter().enumerate() {
                let Some(e) = entry(id) else { continue };
                let on = s.is_on(g, id);
                let (text, ok) = status(e, &s, on);
                let usable = on && ready(e, &s);
                let role = if !on {
                    ""
                } else if usable && first {
                    first = false;
                    "Principal"
                } else if usable {
                    "Reserva"
                } else {
                    ""
                };
                let n = k + 1;
                b.set_i32(&format!("{p}P{n}"), i32::from(role == "Principal"));
                b.set(&format!("{p}N{n}"), &i18n::tr(e.name));
                b.set_i32(&format!("{p}I{n}"), e.icon);
                b.set(&format!("{p}S{n}"), &i18n::tr(text));
                b.set_i32(&format!("{p}K{n}"), i32::from(ok));
                b.set(&format!("{p}R{n}"), &i18n::tr(role));
            }
            b.set_i32(&format!("{p}Count"), list.len() as i32);
        }
    }

    /// Puts every row in its slot, or, while one is dragged, that row under the pointer and the
    /// others where they would land if it were dropped now.
    fn place(&self, b: &mut SignalBridge<'_>, top: i32) {
        let s = load();
        for g in [Group::Decision, Group::Text] {
            let p = g.prefix();
            let n = s.list(g).len();
            let dragged = self.drag.filter(|d| d.group == g);
            for k in 0..n {
                let (y, lifted) = match dragged {
                    Some(d) if d.from == k => {
                        let y = top + (k as i32) * PITCH + d.dy;
                        (y.clamp(top - PITCH / 2, top + (n as i32 - 1) * PITCH + PITCH / 2), 1)
                    }
                    Some(d) => {
                        let mut slot = k;
                        if k > d.from && k <= d.to {
                            slot -= 1;
                        } else if k < d.from && k >= d.to {
                            slot += 1;
                        }
                        (top + slot as i32 * PITCH, 0)
                    }
                    None => (top + k as i32 * PITCH, 0),
                };
                b.set_i32(&format!("{p}Y{}", k + 1), y);
                b.set_i32(&format!("{p}L{}", k + 1), lifted);
            }
        }
    }

    /// Follows a row being dragged and, when it is let go, saves the new order or, for a tap,
    /// opens that provider.
    fn drag_rows(&mut self, b: &mut SignalBridge<'_>) -> bool {
        let Some(group) = Self::group_of(b) else { return false };
        let p = group.prefix();
        let n = load().list(group).len();
        let mut moved = false;
        for k in 0..n {
            let name = format!("{p}Dy{}", k + 1);
            let dy = b.get_i32(&name);
            if dy == IDLE {
                continue;
            }
            let from = self.drag.filter(|d| d.group == group).map_or(k, |d| d.from);
            let to = ((from as i32 * PITCH + dy) as f32 / PITCH as f32).round().clamp(0., (n - 1) as f32) as usize;
            let next = Drag { group, from, to, dy };
            if self.drag != Some(next) {
                self.drag = Some(next);
                moved = true;
            }
            break;
        }
        if b.get_i32("rowDrop") == 1 {
            b.set_i32("rowDrop", 0);
            if let Some(d) = self.drag.take() {
                if d.dy.abs() < 4 {
                    b.set_i32("rowOpen", if d.group == Group::Decision { 10 } else { 20 } + d.from as i32 + 1);
                } else if d.from != d.to {
                    let mut s = load();
                    let list = s.list_mut(d.group);
                    let id = list.remove(d.from);
                    list.insert(d.to, id);
                    save(&s);
                }
            }
            for g in [Group::Decision, Group::Text] {
                for k in 1..=g.defaults().len() {
                    b.set_i32(&format!("{}Dy{k}", g.prefix()), IDLE);
                }
            }
            return true;
        }
        moved
    }

    fn start_check(&mut self) {
        if self.check.is_some() {
            return;
        }
        let slot: Check = Arc::new(Mutex::new(None));
        let out = slot.clone();
        std::thread::spawn(move || {
            let state = llm::claude_state();
            if let Ok(mut g) = out.lock() {
                *g = Some(state);
            }
        });
        self.check = Some(slot);
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let visible = (b.get_i32("screen") == 1 && b.get_i32("tab") == 0) || (b.get_i32("screen") == 0 && b.get_i32("page") == 3);
        if !visible {
            self.visible = false;
            return;
        }
        let mut dirty = !self.visible;
        self.visible = true;

        let watched = format!(
            "{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}",
            b.get("providerNote").unwrap_or(""),
            b.get("stGrok").unwrap_or(""),
            b.get("stChatGPT").unwrap_or(""),
            b.get("stXai").unwrap_or(""),
            b.get_i32("editing")
        );
        if watched != self.watched {
            self.watched = watched;
            dirty = true;
        }

        let top = if b.get_i32("screen") == 1 { 152 } else { 176 };
        let mut moved = top != self.top;
        self.top = top;
        if self.drag_rows(b) {
            if b.get_i32("rowDrop") == 0 && self.drag.is_some() {
                moved = true;
            } else {
                dirty = true;
            }
        }

        let open = b.get_i32("rowOpen");
        if open != 0 {
            b.set_i32("rowOpen", 0);
            let group = if open / 10 == 1 { Group::Decision } else { Group::Text };
            let k = (open % 10) as usize;
            let s = load();
            if let Some(e) = s.list(group).get(k.wrapping_sub(1)).and_then(|id| entry(id)) {
                b.set("editName", e.name);
                b.set("editHost", e.host);
                b.set_i32("editGrok", i32::from(e.id == "grok"));
                b.set_i32("editChatGPT", i32::from(e.id == "chatgpt"));
                b.set("providerNote", "");
                b.set("apiKey", "");
                b.set_i32("editing", 1);
            }
        }

        // The editor: which provider, its Ativo switch and, for Claude, the notice and the check.
        let editing = b.get_i32("editing") == 1;
        let name = b.get("editName").unwrap_or("").to_owned();
        let group = Self::group_of(b);
        let key = if editing { format!("{:?}/{name}", group) } else { String::new() };
        if key != self.edit_key {
            self.edit_key = key;
            let e = entry_by_name(&name);
            let claude = editing && e.is_some_and(|e| e.id == "claude");
            b.set_i32("editClaude", i32::from(claude));
            let s = load();
            let active = match (e, group) {
                (Some(e), Some(g)) if s.list(g).iter().any(|x| x == e.id) => i32::from(s.is_on(g, e.id)),
                _ => 1,
            };
            self.edit_active = active;
            b.set_i32("editActive", active);
            self.consent = i32::from(s.claude_consent);
            b.set_i32("claudeConsent", self.consent);
            if claude {
                b.set("claudeState", &i18n::tr(claude_text(*CLAUDE.lock().unwrap_or_else(|p| p.into_inner()))));
                self.start_check();
            }
        }
        if editing {
            let active = b.get_i32("editActive");
            if active != self.edit_active {
                self.edit_active = active;
                if let (Some(e), Some(g)) = (entry_by_name(&name), group) {
                    let mut s = load();
                    let tag = format!("{}:{}", g.key(), e.id);
                    s.off.retain(|x| *x != tag);
                    if active == 0 {
                        s.off.push(tag);
                    }
                    save(&s);
                }
                dirty = true;
            }
            let consent = b.get_i32("claudeConsent");
            if consent != self.consent {
                self.consent = consent;
                let mut s = load();
                s.claude_consent = consent == 1;
                save(&s);
                if consent == 1 {
                    self.start_check();
                }
                dirty = true;
            }
            if b.get_i32("claudeCheck") == 1 {
                b.set_i32("claudeCheck", 0);
                if let Ok(mut g) = CLAUDE.lock() {
                    *g = None;
                }
                b.set("claudeState", &i18n::tr(claude_text(None)));
                self.start_check();
            }
        }
        let finished = self.check.as_ref().and_then(|c| c.lock().ok().and_then(|mut g| g.take()));
        if let Some(state) = finished {
            self.check = None;
            if let Ok(mut g) = CLAUDE.lock() {
                *g = Some(state);
            }
            b.set("claudeState", &i18n::tr(claude_text(Some(state))));
            dirty = true;
        } else if self.check.is_some() {
            b.keep_animating();
        }

        if dirty {
            self.fill(b);
        }
        if dirty || moved {
            self.place(b, top);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_orders_keep_every_provider_once() {
        let saved: Vec<String> = ["claude", "grok", "claude", "banana"].iter().map(|s| s.to_string()).collect();
        let o = order(&saved, Group::Text);
        assert_eq!(o, ["claude", "grok", "chatgpt", "gemini", "anthropic", "openai"]);
        assert_eq!(order(&[], Group::Decision), Group::Decision.defaults());
        let s = Saved { off: vec!["text:grok".into()], ..Default::default() };
        assert!(!s.is_on(Group::Text, "grok") && s.is_on(Group::Decision, "grok"));
    }
}
