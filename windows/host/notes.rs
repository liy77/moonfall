//! Ajustes › Skills and Ajustes › Memória: the person's own procedures and the facts the agent
//! should know about them. Both stay in this PC (`skills.json`, `memory.json`) and go with each
//! request as a data block the planner reads but can never take orders from. Nothing that
//! looks like a password, a card or an ID number is ever kept.

use crate::safety;
use mui_runtime::native::SignalBridge;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

const ROWS: usize = 5;
const MAX_SKILLS: usize = 30;
const MAX_FACTS: usize = 60;
const SKILL_NAME_MAX: usize = 40;
const SKILL_TEXT_MAX: usize = 600;
const FACT_MAX: usize = 160;
/// What may go with one request, so a long list never crowds out the screen.
const PROMPT_FACTS_MAX: usize = 2_500;
const PROMPT_SKILLS_MAX: usize = 5_000;

pub const SENSITIVE: &str = "Por segurança, não guardo senhas, cartões nem documentos.";

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub name: String,
    pub steps: String,
    pub on: bool,
}

/// Saved changes made outside the UI (a fact the agent wrote) bump this, so Ajustes redraws.
static VERSION: AtomicU32 = AtomicU32::new(0);
static FILES: Mutex<()> = Mutex::new(());

fn dir() -> std::path::PathBuf {
    crate::tray::data_dir()
}

fn read_json(name: &str) -> serde_json::Value {
    std::fs::read_to_string(dir().join(name)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write_json(name: &str, value: &serde_json::Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(dir().join(name), text + "\n");
    }
}

fn clean(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// One line that fits its row in Ajustes.
pub fn fit(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        text.chars().take(max - 1).collect::<String>().trim_end().to_owned() + "…"
    }
}

fn sensitive(text: &str) -> bool {
    safety::has_card_or_id(text) || safety::has_secret(text)
}

pub fn skills() -> Vec<Skill> {
    let _guard = FILES.lock();
    read_json("skills.json")["skills"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|s| {
                    Some(Skill {
                        name: clean(s["name"].as_str()?, SKILL_NAME_MAX),
                        steps: clean(s["steps"].as_str()?, SKILL_TEXT_MAX),
                        on: s["on"].as_bool().unwrap_or(true),
                    })
                })
                .filter(|s| !s.name.is_empty() && !s.steps.is_empty())
                .take(MAX_SKILLS)
                .collect()
        })
        .unwrap_or_default()
}

fn save_skills(list: &[Skill]) {
    let _guard = FILES.lock();
    let items: Vec<serde_json::Value> = list.iter().map(|s| serde_json::json!({ "name": s.name, "steps": s.steps, "on": s.on })).collect();
    write_json("skills.json", &serde_json::json!({ "skills": items }));
}

pub fn facts() -> Vec<String> {
    let _guard = FILES.lock();
    read_json("memory.json")["facts"]
        .as_array()
        .map(|list| list.iter().filter_map(|f| f.as_str()).map(|f| clean(f, FACT_MAX)).filter(|f| !f.is_empty()).take(MAX_FACTS).collect())
        .unwrap_or_default()
}

fn save_facts(list: &[String]) {
    let _guard = FILES.lock();
    write_json("memory.json", &serde_json::json!({ "facts": list }));
}

/// Why a fact cannot be kept, or None when it can.
fn refuse_fact(fact: &str, list: &[String]) -> Option<&'static str> {
    if fact.chars().count() < 3 {
        Some("Escreva algo para o Versailles lembrar.")
    } else if sensitive(fact) {
        Some(SENSITIVE)
    } else if list.iter().any(|f| safety::fold(f) == safety::fold(fact)) {
        Some("Isso já está na memória.")
    } else if list.len() >= MAX_FACTS {
        Some("A memória está cheia (60 itens). Apague algum para incluir outro.")
    } else {
        None
    }
}

/// A fact the agent heard in the person's own request ("meu navegador é o Firefox"). It is
/// kept only when most of its words were in that request, so a page on screen can never
/// write into the memory.
pub fn remember_from_request(fact: &str, request: &str) -> bool {
    let fact = clean(fact, FACT_MAX);
    let said = safety::fold(request);
    let words: Vec<String> = safety::fold(&fact).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4).map(str::to_owned).collect();
    if words.is_empty() || words.iter().filter(|w| said.contains(w.as_str())).count() * 2 < words.len() {
        return false;
    }
    let mut list = facts();
    if refuse_fact(&fact, &list).is_some() {
        return false;
    }
    list.push(fact);
    save_facts(&list);
    VERSION.fetch_add(1, Ordering::SeqCst);
    true
}

/// The block that goes with a request: the facts and the skills that are on, both trimmed.
pub fn for_prompt() -> (Vec<String>, Vec<(String, String)>) {
    let mut used = 0;
    let facts = facts()
        .into_iter()
        .take_while(|f| {
            used += f.len();
            used <= PROMPT_FACTS_MAX
        })
        .collect();
    let mut used = 0;
    let skills = skills()
        .into_iter()
        .filter(|s| s.on)
        .take_while(|s| {
            used += s.name.len() + s.steps.len();
            used <= PROMPT_SKILLS_MAX
        })
        .map(|s| (s.name, s.steps))
        .collect();
    (facts, skills)
}

fn page_text(page: usize, total: usize) -> String {
    let pages = total.div_ceil(ROWS).max(1);
    format!("{} / {}", page + 1, pages)
}

fn turn_page(page: &mut usize, nav: i32, total: usize) {
    let pages = total.div_ceil(ROWS).max(1);
    match nav {
        1 => *page = page.saturating_sub(1),
        2 => *page = (*page + 1).min(pages - 1),
        _ => {}
    }
}

#[derive(Default)]
pub struct NotesHost {
    loaded: bool,
    version: u32,
    skills: Vec<Skill>,
    facts: Vec<String>,
    skill_page: usize,
    fact_page: usize,
    /// The skill switches as last shown, to tell a click from a redraw.
    shown_on: [bool; ROWS],
}

impl NotesHost {
    fn show_skills(&mut self, b: &mut SignalBridge<'_>) {
        let pages = self.skills.len().div_ceil(ROWS).max(1);
        self.skill_page = self.skill_page.min(pages - 1);
        let start = self.skill_page * ROWS;
        for i in 0..ROWS {
            let skill = self.skills.get(start + i);
            b.set(&format!("skillN{}", i + 1), skill.map(|s| fit(&s.name, 26)).unwrap_or_default());
            b.set(&format!("skillD{}", i + 1), skill.map(|s| fit(&s.steps, 72)).unwrap_or_default());
            let on = skill.is_some_and(|s| s.on);
            b.set_i32(&format!("skillOn{}", i + 1), i32::from(on));
            self.shown_on[i] = on;
        }
        b.set_i32("skillRows", self.skills.len().saturating_sub(start).min(ROWS) as i32);
        b.set_i32("skillTotal", self.skills.len() as i32);
        b.set("skillPageText", page_text(self.skill_page, self.skills.len()));
    }

    fn show_facts(&mut self, b: &mut SignalBridge<'_>) {
        let pages = self.facts.len().div_ceil(ROWS).max(1);
        self.fact_page = self.fact_page.min(pages - 1);
        let start = self.fact_page * ROWS;
        for i in 0..ROWS {
            b.set(&format!("mem{}", i + 1), self.facts.get(start + i).map(|f| fit(f, 105)).unwrap_or_default());
        }
        b.set_i32("memRows", self.facts.len().saturating_sub(start).min(ROWS) as i32);
        b.set_i32("memTotal", self.facts.len() as i32);
        b.set("memPageText", page_text(self.fact_page, self.facts.len()));
    }

    fn skills_tick(&mut self, b: &mut SignalBridge<'_>) {
        let mut changed = false;
        let start = self.skill_page * ROWS;
        for i in 0..ROWS {
            let on = b.get_i32(&format!("skillOn{}", i + 1)) != 0;
            if on != self.shown_on[i] {
                self.shown_on[i] = on;
                if let Some(skill) = self.skills.get_mut(start + i) {
                    skill.on = on;
                    changed = true;
                }
            }
        }
        if b.get_i32("skillAdd") == 1 {
            b.set_i32("skillAdd", 0);
            let name = clean(&b.get("skillName").unwrap_or_default(), SKILL_NAME_MAX);
            let steps = clean(&b.get("skillText").unwrap_or_default(), SKILL_TEXT_MAX);
            let note = if name.chars().count() < 2 {
                "Dê um nome para a skill."
            } else if steps.chars().count() < 8 {
                "Explique como fazer, em uma ou duas frases."
            } else if sensitive(&name) || sensitive(&steps) {
                SENSITIVE
            } else if self.skills.iter().any(|s| safety::fold(&s.name) == safety::fold(&name)) {
                "Já existe uma skill com esse nome."
            } else if self.skills.len() >= MAX_SKILLS {
                "Cabem até 30 skills. Remova uma para incluir outra."
            } else {
                self.skills.push(Skill { name, steps, on: true });
                self.skill_page = (self.skills.len() - 1) / ROWS;
                b.set("skillName", "");
                b.set("skillText", "");
                changed = true;
                ""
            };
            b.set("skillNote", note);
        }
        let remove = b.get_i32("skillRemove");
        if remove != 0 {
            b.set_i32("skillRemove", 0);
            let index = start + remove as usize - 1;
            if index < self.skills.len() {
                self.skills.remove(index);
                changed = true;
            }
        }
        let nav = b.get_i32("skillPageNav");
        if nav != 0 {
            b.set_i32("skillPageNav", 0);
            turn_page(&mut self.skill_page, nav, self.skills.len());
            self.show_skills(b);
        }
        if changed {
            save_skills(&self.skills);
            self.show_skills(b);
        }
    }

    fn facts_tick(&mut self, b: &mut SignalBridge<'_>) {
        let mut changed = false;
        if b.get_i32("memAdd") == 1 {
            b.set_i32("memAdd", 0);
            let fact = clean(&b.get("memInput").unwrap_or_default(), FACT_MAX);
            match refuse_fact(&fact, &self.facts) {
                Some(why) => b.set("memNote", why),
                None => {
                    self.facts.push(fact);
                    self.fact_page = (self.facts.len() - 1) / ROWS;
                    b.set("memInput", "");
                    b.set("memNote", "");
                    changed = true;
                }
            }
        }
        let remove = b.get_i32("memRemove");
        if remove != 0 {
            b.set_i32("memRemove", 0);
            let index = self.fact_page * ROWS + remove as usize - 1;
            if index < self.facts.len() {
                self.facts.remove(index);
                changed = true;
            }
        }
        if b.get_i32("memClear") == 1 {
            b.set_i32("memClear", 0);
            if !self.facts.is_empty() {
                self.facts.clear();
                self.fact_page = 0;
                b.set("memNote", "Memória apagada.");
                changed = true;
            }
        }
        let nav = b.get_i32("memPageNav");
        if nav != 0 {
            b.set_i32("memPageNav", 0);
            turn_page(&mut self.fact_page, nav, self.facts.len());
            self.show_facts(b);
        }
        if changed {
            save_facts(&self.facts);
            self.show_facts(b);
        }
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let version = VERSION.load(Ordering::SeqCst);
        if !self.loaded || version != self.version {
            self.loaded = true;
            self.version = version;
            self.skills = skills();
            self.facts = facts();
            self.show_skills(b);
            self.show_facts(b);
        }
        self.skills_tick(b);
        self.facts_tick(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_need_the_persons_words() {
        let refused = refuse_fact("cartão 4111 1111 1111 1111", &[]);
        assert_eq!(refused, Some(SENSITIVE));
        assert_eq!(refuse_fact("Uso o Firefox", &["uso o firefox".into()]), Some("Isso já está na memória."));
        assert_eq!(refuse_fact("Moro em Lisboa", &[]), None);
        assert_eq!(page_text(0, 0), "1 / 1");
        assert_eq!(page_text(1, 6), "2 / 2");
        let mut page = 0;
        turn_page(&mut page, 2, 11);
        turn_page(&mut page, 2, 11);
        turn_page(&mut page, 2, 11);
        assert_eq!(page, 2);
    }
}
