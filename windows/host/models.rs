//! Model and reasoning effort per provider, chosen in the provider editor through two glass
//! combo boxes. MocidaUI's native forms have no list, so a combo's options are eight fixed
//! slots this host fills and pages; the choices are saved in `models.json`. Work happens only
//! while the editor is open, and the model list is fetched once per open combo.

use crate::providers;
use mui_runtime::native::SignalBridge;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const SLOTS: usize = 8;

/// The effort values a provider's API takes, with the label shown in the combo. "" sends none,
/// so the model uses its own default.
const XAI: &[(&str, &str)] = &[("", "Padrão do modelo"), ("low", "Baixo"), ("medium", "Médio"), ("high", "Alto"), ("xhigh", "Máximo")];
const OPENAI: &[(&str, &str)] =
    &[("", "Padrão do modelo"), ("none", "Nenhum"), ("minimal", "Mínimo"), ("low", "Baixo"), ("medium", "Médio"), ("high", "Alto")];
const GEMINI: &[(&str, &str)] = &[("", "Padrão do modelo"), ("minimal", "Mínimo"), ("low", "Baixo"), ("medium", "Médio"), ("high", "Alto")];
const ANTHROPIC: &[(&str, &str)] = &[("", "Padrão do modelo"), ("low", "Baixo"), ("medium", "Médio"), ("high", "Alto")];
const NO_EFFORT: &[(&str, &str)] = &[("", "Padrão do modelo")];

struct Provider {
    name: &'static str,
    host: &'static str,
    model: &'static str,
    effort: &'static str,
    efforts: &'static [(&'static str, &'static str)],
}

/// The providers of the editor, with the macOS presets' default models.
const PROVIDERS: &[Provider] = &[
    // The agent plans with Grok through the xAI API; "low" is what measured fastest for it.
    Provider { name: "Grok Build", host: "api.cursor.sh", model: "grok-4.7", effort: "low", efforts: XAI },
    Provider { name: "TypeSafe Jev", host: "jev.dev", model: "jev-1.16.0", effort: "", efforts: NO_EFFORT },
    Provider { name: "Google Gemini Decisions", host: "generativelanguage.googleapis.com", model: "gemini-decision-2", effort: "", efforts: NO_EFFORT },
    Provider { name: "OpenCode", host: "opencode.ai", model: "jev-1.16", effort: "", efforts: NO_EFFORT },
    Provider { name: "QuebraGalho", host: "api.quebragalho.dev", model: "jev-1.14", effort: "", efforts: NO_EFFORT },
    Provider { name: "ChatGPT (seu plano)", host: "chatgpt.com", model: "gpt-6.2-sol", effort: "", efforts: OPENAI },
    Provider { name: "Claude (sua assinatura)", host: "claude.ai", model: "claude-haiku-5-5", effort: "", efforts: NO_EFFORT },
    Provider { name: "Google Gemini", host: "generativelanguage.googleapis.com", model: "gemini-3.5-flash-lite", effort: "", efforts: GEMINI },
    Provider { name: "Anthropic", host: "api.anthropic.com", model: "claude-haiku-5-5", effort: "", efforts: ANTHROPIC },
    Provider { name: "OpenAI Compatible", host: "api.openai.com", model: "gpt-6-luna", effort: "none", efforts: OPENAI },
    Provider { name: "OpenAI Speech", host: "api.openai.com", model: "whisper-1", effort: "", efforts: NO_EFFORT },
];

fn provider(name: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.name == name)
}

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("models.json")
}

fn load() -> HashMap<String, (String, String)> {
    let Ok(text) = std::fs::read_to_string(path()) else { return HashMap::new() };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&text) else { return HashMap::new() };
    map.into_iter()
        .filter_map(|(name, v)| {
            let model = v.get("model")?.as_str()?.to_owned();
            let effort = v.get("effort").and_then(|e| e.as_str()).unwrap_or("").to_owned();
            Some((name, (model, effort)))
        })
        .collect()
}

fn save(choices: &HashMap<String, (String, String)>) {
    let map: serde_json::Map<String, serde_json::Value> = choices
        .iter()
        .map(|(name, (model, effort))| (name.clone(), serde_json::json!({ "model": model, "effort": effort })))
        .collect();
    if let Ok(text) = serde_json::to_string_pretty(&serde_json::Value::Object(map)) {
        let _ = std::fs::create_dir_all(crate::tray::data_dir());
        let _ = std::fs::write(path(), text + "\n");
    }
}

/// The model and effort chosen for a provider, or its defaults. Effort "" means send none, and
/// so does an effort the model was found not to take.
pub fn choice(name: &str) -> (String, String) {
    let saved = load().remove(name);
    let p = provider(name);
    let (model, effort) = saved.unwrap_or_else(|| p.map(|p| (p.model.to_owned(), p.effort.to_owned())).unwrap_or_default());
    let effort = match accepted(name, &model) {
        Some(list) if !list.contains(&effort) => String::new(),
        _ => effort,
    };
    (model, effort)
}

/// How a provider says which efforts a model takes.
#[derive(Clone, Copy, PartialEq)]
enum Check {
    /// One tiny call per level, once per model.
    Ask(crate::llm::Kind),
    /// Gemini's model page says whether the model thinks.
    GeminiPage,
    /// No way to ask: the provider's list as it is.
    Trust,
    /// Decision models and the ones without any effort.
    None,
}

fn check(name: &str) -> Check {
    use crate::llm::Kind;
    match name {
        "Grok Build" => Check::Ask(Kind::Grok),
        "OpenAI Compatible" => Check::Ask(Kind::OpenAI),
        "Anthropic" => Check::Ask(Kind::Anthropic),
        "Google Gemini" => Check::GeminiPage,
        "ChatGPT (seu plano)" => Check::Trust,
        _ => Check::None,
    }
}

fn cache_path() -> std::path::PathBuf {
    crate::tray::data_dir().join("efforts.json")
}

fn cache_key(name: &str, model: &str) -> String {
    format!("{name}/{model}")
}

/// The efforts `model` was found to take ("" not included), when it was checked.
fn accepted(name: &str, model: &str) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(cache_path()).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let list = json.get(cache_key(name, model))?.as_array()?;
    Some(list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
}

fn models_cache_path() -> std::path::PathBuf {
    crate::tray::data_dir().join("models-cache.json")
}

const MODELS_CACHE_TTL_SECS: u64 = 24 * 60 * 60;

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_models_cache() -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    let Ok(text) = std::fs::read_to_string(models_cache_path()) else { return out };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return out };
    let Some(obj) = json.as_object() else { return out };
    let now = now_secs();
    for (k, v) in obj {
        let ts = v.get("ts").and_then(|t| t.as_u64()).unwrap_or(0);
        if now.saturating_sub(ts) > MODELS_CACHE_TTL_SECS {
            continue;
        }
        if let Some(arr) = v.get("models").and_then(|m| m.as_array()) {
            let list: Vec<String> = arr.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect();
            if !list.is_empty() {
                out.insert(k.clone(), list);
            }
        }
    }
    out
}

fn save_models_cache(name: &str, list: &[String]) {
    if list.is_empty() {
        return;
    }
    let mut json: serde_json::Value = std::fs::read_to_string(models_cache_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if !json.is_object() {
        json = serde_json::json!({});
    }
    json[name] = serde_json::json!({ "ts": now_secs(), "models": list });
    let _ = std::fs::create_dir_all(crate::tray::data_dir());
    let _ = std::fs::write(models_cache_path(), json.to_string() + "\n");
}

fn remember(name: &str, model: &str, list: &[String]) {
    let mut json: serde_json::Value = std::fs::read_to_string(cache_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    if !json.is_object() {
        json = serde_json::json!({});
    }
    json[cache_key(name, model)] = serde_json::json!(list);
    let _ = std::fs::create_dir_all(crate::tray::data_dir());
    let _ = std::fs::write(cache_path(), json.to_string() + "\n");
}

/// Finds out which of `levels` the model takes. None when the provider could not tell.
fn find_efforts(name: &str, model: &str, levels: &[&str]) -> Option<Vec<String>> {
    match check(name) {
        Check::Ask(kind) => {
            let mut found = Vec::new();
            for level in levels {
                if crate::llm::accepts_effort(kind, model, level)? {
                    found.push((*level).to_owned());
                }
            }
            Some(found)
        }
        Check::GeminiPage => providers::gemini_thinks(model).map(|thinks| if thinks { levels.iter().map(|l| (*l).to_owned()).collect() } else { Vec::new() }),
        Check::Trust => Some(levels.iter().map(|l| (*l).to_owned()).collect()),
        Check::None => Some(Vec::new()),
    }
}

type Fetch = Arc<Mutex<Option<Result<Vec<String>, String>>>>;
type Probe = Arc<Mutex<Option<Option<Vec<String>>>>>;

#[derive(Default)]
pub struct ModelHost {
    choices: Option<HashMap<String, (String, String)>>,
    name: String,
    open: i32,
    page: usize,
    effort_idx: i32,
    /// Model lists fetched while the app runs (hydrated from disk cache), per provider.
    lists: HashMap<String, Vec<String>>,
    lists_loaded: bool,
    fetch: Option<(String, Fetch)>,
    note: String,
    /// Where the open combo sits on the current screen.
    combo_top: i32,
    /// The model whose efforts are being found out, by its cache key.
    probe: Option<(String, Probe)>,
    /// Models the provider could not tell about while the app runs; not asked again.
    unknown: std::collections::HashSet<String>,
}

impl ModelHost {
    fn current(&mut self) -> (String, String) {
        let choices = self.choices.get_or_insert_with(load);
        choices.get(&self.name).cloned().unwrap_or_else(|| {
            provider(&self.name).map(|p| (p.model.to_owned(), p.effort.to_owned())).unwrap_or_default()
        })
    }

    fn options(&mut self) -> Vec<String> {
        let (model, _) = self.current();
        match self.open {
            1 => {
                let mut list = self.lists.get(&self.name).cloned().unwrap_or_default();
                if !model.is_empty() && !list.contains(&model) {
                    list.insert(0, model);
                }
                list
            }
            2 => self.efforts().iter().map(|(_, l)| (*l).to_owned()).collect(),
            _ => Vec::new(),
        }
    }

    /// The efforts the current model takes, "Padrão do modelo" first; just that one while it is
    /// not known yet.
    fn efforts(&mut self) -> Vec<(&'static str, &'static str)> {
        let (model, _) = self.current();
        let all = provider(&self.name).map(|p| p.efforts).unwrap_or(NO_EFFORT);
        if check(&self.name) == Check::None {
            return all[..1].to_vec();
        }
        match accepted(&self.name, &model) {
            Some(list) => all.iter().filter(|(v, _)| v.is_empty() || list.iter().any(|a| a == v)).copied().collect(),
            None => all[..1].to_vec(),
        }
    }

    fn show_labels(&mut self, b: &mut SignalBridge<'_>) {
        let (model, effort) = self.current();
        let efforts = self.efforts();
        let idx = efforts.iter().position(|(v, _)| *v == effort).unwrap_or(0);
        let label = efforts.get(idx).map(|(_, l)| *l).unwrap_or("Padrão do modelo");
        let max = efforts.len().saturating_sub(1) as i32;
        self.effort_idx = idx as i32;
        let key = cache_key(&self.name, &model);
        let note = if max > 0 {
            ""
        } else if check(&self.name) == Check::None {
            "Este provedor não tem nível de esforço."
        } else if self.probe.as_ref().is_some_and(|(k, _)| *k == key) {
            "Verificando os níveis de esforço deste modelo…"
        } else if self.unknown.contains(&key) {
            "Não consegui perguntar ao provedor. Confira a chave e abra de novo."
        } else {
            "Este modelo não tem nível de esforço."
        };
        b.set("modelName", if model.is_empty() { "Escolher modelo".to_owned() } else { model.clone() });
        b.set_i32("modelIcon", Self::icon_for(&self.name, &model));
        b.set("effortName", label);
        b.set("effortNote", note);
        b.set_i32("effortMax", max);
        b.set_i32("effortIdx", self.effort_idx);
    }

    /// Picks the provider/model logo id (1..=9) matching `assets/providers/*.png`.
/// 9 is the official Grok model mark (distinct from the Grok Build cube).
fn icon_for(provider: &str, model: &str) -> i32 {
    let m = model.to_ascii_lowercase();
    if m.contains("grok") { return 9; }
    if m.contains("gemini") { return 3; }
    if m.contains("claude") { return 7; }
    if m.contains("gpt") || m.contains("chatgpt") || m.contains("codex")
        || m.starts_with("o1") || m.starts_with("o3") || m.starts_with("o4") { return 6; }
    if m.contains("anthropic") { return 8; }
    let p = provider.to_ascii_lowercase();
    if p.contains("grok") { 9 }
    else if p.contains("jev") { 2 }
    else if p.contains("gemini") { 3 }
    else if p.contains("opencode") { 4 }
    else if p.contains("quebra") { 5 }
    else if p.contains("chatgpt") || p.contains("openai") { 6 }
    else if p.contains("claude") { 7 }
    else if p.contains("anthropic") { 8 }
    else { 9 }
}

/// Starts finding out the current model's efforts when nobody has yet.
    fn ask_efforts(&mut self) {
        let (model, _) = self.current();
        let key = cache_key(&self.name, &model);
        if model.is_empty() || check(&self.name) == Check::None || self.probe.is_some() || self.unknown.contains(&key) || accepted(&self.name, &model).is_some() {
            return;
        }
        let levels: Vec<&'static str> = provider(&self.name).map(|p| p.efforts.iter().map(|(v, _)| *v).filter(|v| !v.is_empty()).collect()).unwrap_or_default();
        let slot: Probe = Arc::new(Mutex::new(None));
        let out = slot.clone();
        let name = self.name.clone();
        std::thread::spawn(move || {
            let found = find_efforts(&name, &model, &levels);
            if let Some(list) = &found {
                remember(&name, &model, list);
            }
            if let Ok(mut g) = out.lock() {
                *g = Some(found);
            }
        });
        self.probe = Some((key, slot));
    }

    fn fill(&mut self, b: &mut SignalBridge<'_>) {
        let options = self.options();
        let pages = options.len().div_ceil(SLOTS).max(1);
        self.page = self.page.min(pages - 1);
        let (model, effort) = self.current();
        let selected = match self.open {
            1 => options.iter().position(|o| *o == model),
            _ => self.efforts().iter().position(|(v, _)| *v == effort),
        };
        let start = self.page * SLOTS;
        for slot in 0..SLOTS {
            let text = options.get(start + slot).cloned().unwrap_or_default();
            let ic = if self.open == 1 && !text.is_empty() { Self::icon_for(&self.name, &text) } else { 0 };
            b.set(&format!("opt{}", slot + 1), text);
            b.set_i32(&format!("optIcon{}", slot + 1), ic);
        }
        b.set_i32("optCount", options.len().saturating_sub(start).min(SLOTS) as i32);
        b.set_i32("optSel", selected.filter(|i| i / SLOTS == self.page).map_or(0, |i| (i % SLOTS + 1) as i32));
        b.set_i32("optPages", pages as i32);
        b.set("optPageText", format!("{} / {}", self.page + 1, pages));
        b.set("optTitle", if self.open == 1 { "Modelo" } else { "Esforço de raciocínio" });
        b.set("optNote", self.note.clone());
        // The menu opens just above its combo, as tall as its rows.
        let rows = options.len().saturating_sub(start).min(SLOTS) as i32;
        let height = 8 + 31 + rows * 32 + if self.note.is_empty() { 0 } else { 22 } + 8;
        let top = self.combo_top - 8 - height;
        b.set_i32("optMenuH", height);
        b.set_i32("optMenuY", top);
        b.set_i32("optRowsY", top + 8);
    }

    fn close(&mut self, b: &mut SignalBridge<'_>) {
        self.open = 0;
        b.set_i32("comboOpen", 0);
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        let in_settings = b.get_i32("screen") == 1 && b.get_i32("tab") == 0;
        let in_setup = b.get_i32("screen") == 0 && b.get_i32("page") == 3;
        if (!in_settings && !in_setup) || b.get_i32("editing") != 1 {
            if self.open != 0 {
                self.close(b);
            }
            return;
        }
        self.combo_top = if in_settings { 418 } else { 480 };
        let name = b.get("editName").unwrap_or_default();
        if name != self.name {
            self.name = name.to_owned();
            self.note.clear();
            self.close(b);
            self.ask_efforts();
            self.show_labels(b);
        }

        let slider = b.get_i32("effortIdx");
        if slider != self.effort_idx {
            let efforts = self.efforts();
            let idx = (slider.max(0) as usize).min(efforts.len().saturating_sub(1));
            if let Some((value, _)) = efforts.get(idx) {
                let (model, _) = self.current();
                let choices = self.choices.get_or_insert_with(load);
                choices.insert(self.name.clone(), (model, (*value).to_owned()));
                save(choices);
            }
            self.show_labels(b);
        }

        let probed = self.probe.as_ref().and_then(|(key, slot)| slot.lock().ok().and_then(|mut g| g.take()).map(|r| (key.clone(), r)));
        if let Some((key, found)) = probed {
            self.probe = None;
            if found.is_none() {
                self.unknown.insert(key);
            }
            self.show_labels(b);
        } else if self.probe.is_some() {
            b.keep_animating();
        }

        let tap = b.get_i32("comboTap");
        if tap != 0 {
            b.set_i32("comboTap", 0);
            if self.open == tap {
                self.close(b);
            } else {
                self.open = tap;
                self.page = 0;
                self.note.clear();
                if tap == 1 && !self.lists_loaded {
                    self.lists_loaded = true;
                    for (k, v) in load_models_cache() {
                        self.lists.entry(k).or_insert(v);
                    }
                }
                if tap == 1 && !self.lists.contains_key(&self.name) && self.fetch.is_none() {
                    if let Some(p) = provider(&self.name) {
                        let slot: Fetch = Arc::new(Mutex::new(None));
                        let out = slot.clone();
                        let host = p.host;
                        std::thread::spawn(move || {
                            let result = providers::list_models(host);
                            if let Ok(mut g) = out.lock() {
                                *g = Some(result);
                            }
                        });
                        self.fetch = Some((self.name.clone(), slot));
                        self.note = "Carregando os modelos…".into();
                    }
                }
                b.set_i32("comboOpen", tap);
                self.fill(b);
            }
        }

        let nav = b.get_i32("optPage");
        if nav != 0 {
            b.set_i32("optPage", 0);
            let pages = self.options().len().div_ceil(SLOTS).max(1);
            self.page = if nav == 1 { (self.page + 1) % pages } else { (self.page + pages - 1) % pages };
            self.fill(b);
        }

        let pick = b.get_i32("optPick");
        if pick != 0 {
            b.set_i32("optPick", 0);
            let index = self.page * SLOTS + (pick as usize - 1);
            let options = self.options();
            if let (Some(chosen), Some(_)) = (options.get(index), provider(&self.name)) {
                let (mut model, mut effort) = self.current();
                if self.open == 1 {
                    model = chosen.clone();
                } else if let Some((value, _)) = self.efforts().get(index) {
                    effort = (*value).to_owned();
                }
                let choices = self.choices.get_or_insert_with(load);
                choices.insert(self.name.clone(), (model, effort));
                save(choices);
                self.ask_efforts();
                self.show_labels(b);
                self.close(b);
            }
        }

        let finished = self.fetch.as_ref().and_then(|(name, slot)| slot.lock().ok().and_then(|mut g| g.take()).map(|r| (name.clone(), r)));
        if let Some((name, result)) = finished {
            self.fetch = None;
            match result {
                Ok(list) => {
                    save_models_cache(&name, &list);
                    self.lists.insert(name.clone(), list);
                    if name == self.name {
                        self.note.clear();
                    }
                }
                Err(message) => {
                    if name == self.name {
                        self.note = message;
                    }
                }
            }
            if name == self.name && self.open == 1 {
                self.fill(b);
            }
        } else if self.fetch.is_some() {
            b.keep_animating();
        }
    }
}
