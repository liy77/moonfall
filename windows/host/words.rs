//! The words this person uses and the recognizer gets wrong: names of apps, sites, people.
//!
//! Kept only on this PC, in personal_words.json, and read when a transcription starts. They say
//! who the person knows and what they use, so they never go to a log.

use std::sync::Mutex;

pub const MAXIMUM_COUNT: usize = 100;
/// Longer than this is a sentence, not a name.
pub const MAXIMUM_LENGTH: usize = 60;

static LIST: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("personal_words.json")
}

pub fn cleaned(entry: &str) -> String {
    entry.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Why a cleaned word cannot be in the list, if it cannot.
pub fn problem(word: &str) -> Option<&'static str> {
    if !word.chars().any(char::is_alphanumeric) {
        return Some("Escreva uma palavra com letras.");
    }
    (word.chars().count() > MAXIMUM_LENGTH).then_some("Palavra longa demais.")
}

/// Equal for two ways of writing the same word.
fn key(word: &str) -> String {
    crate::safety::fold(word)
}

/// Without spare spaces, empty entries or repetitions (capitals and accents do not make another word).
pub fn tidy(entries: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    for entry in entries {
        if kept.len() >= MAXIMUM_COUNT {
            break;
        }
        let word = cleaned(&entry);
        if problem(&word).is_none() && seen.insert(key(&word)) {
            kept.push(word);
        }
    }
    kept
}

pub fn list() -> Vec<String> {
    let mut guard = LIST.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .get_or_insert_with(|| {
            let text = std::fs::read_to_string(path()).unwrap_or_default();
            tidy(serde_json::from_str::<Vec<String>>(&text).unwrap_or_default())
        })
        .clone()
}

#[cfg(test)]
pub fn use_for_test(words: Vec<String>) {
    *LIST.lock().unwrap_or_else(|e| e.into_inner()) = Some(tidy(words));
}

pub fn save(words: Vec<String>) -> Vec<String> {
    let words = tidy(words);
    let path = path();
    if words.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else if let Ok(text) = serde_json::to_string_pretty(&words) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, text);
    }
    *LIST.lock().unwrap_or_else(|e| e.into_inner()) = Some(words.clone());
    words
}

/// Adds one word; Err says why it was not added.
pub fn add(entry: &str) -> Result<Vec<String>, &'static str> {
    let word = cleaned(entry);
    if let Some(problem) = problem(&word) {
        return Err(problem);
    }
    let mut words = list();
    if words.iter().any(|w| key(w) == key(&word)) {
        return Err("Essa palavra já está na lista.");
    }
    if words.len() >= MAXIMUM_COUNT {
        return Err("A lista já tem 100 palavras.");
    }
    words.push(word);
    Ok(save(words))
}

pub fn remove(index: usize) -> Vec<String> {
    let mut words = list();
    if index < words.len() {
        words.remove(index);
    }
    save(words)
}

/// Lowercase words without accents or punctuation.
pub fn plain_words(text: &str) -> Vec<String> {
    key(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// How a word sounds, roughly, to someone who reads Portuguese or English: letters that are
/// often the same sound become one. Only to find what is worth asking the model about; it never
/// decides alone.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundKey {
    pub sounds: Vec<u8>,
    /// Vowels, which change most from one speaker to another, weigh half.
    pub weight: f64,
}

const GROUPS: [(&str, &str); 23] = [
    ("sch", "x"),
    ("sh", "x"),
    ("ch", "x"),
    ("ph", "f"),
    ("th", "t"),
    ("ck", "k"),
    ("qu", "k"),
    ("lh", "li"),
    ("nh", "ni"),
    ("ce", "se"),
    ("ci", "si"),
    ("cy", "si"),
    ("ge", "je"),
    ("gi", "ji"),
    ("ee", "i"),
    ("oo", "u"),
    ("ou", "u"),
    ("c", "k"),
    ("q", "k"),
    ("z", "s"),
    ("y", "i"),
    ("w", "u"),
    ("h", ""),
];

fn is_vowel(sound: u8) -> bool {
    matches!(sound, b'a' | b'e' | b'i' | b'o' | b'u')
}

fn weight(sound: u8) -> f64 {
    if is_vowel(sound) {
        0.5
    } else {
        1.0
    }
}

fn swap(a: u8, b: u8) -> f64 {
    if a == b {
        return 0.0;
    }
    if is_vowel(a) && is_vowel(b) {
        return 0.5;
    }
    let pair = |x: u8, y: u8| (a == x && b == y) || (a == y && b == x);
    // One letter, two sounds: the G of "GitHub" and the G of "gente".
    if pair(b'g', b'j') {
        return 0.25;
    }
    let near = pair(b'b', b'p')
        || pair(b'd', b't')
        || pair(b'g', b'k')
        || pair(b'f', b'v')
        || pair(b's', b'x')
        || pair(b'j', b'x')
        || pair(b'm', b'n')
        || pair(b'l', b'u')
        || pair(b'l', b'r')
        || pair(b'd', b'j');
    if near {
        0.5
    } else {
        1.0
    }
}

impl SoundKey {
    pub fn new(text: &str) -> Self {
        Self::of_words(&plain_words(text))
    }

    pub fn of_words(words: &[String]) -> Self {
        let letters: Vec<u8> = words.iter().flat_map(|w| w.bytes()).collect();
        let mut sounds: Vec<u8> = Vec::new();
        let mut at = 0;
        while at < letters.len() {
            let group = GROUPS.iter().find(|(from, _)| letters[at..].starts_with(from.as_bytes()));
            let (to, used): (&[u8], usize) = match group {
                Some((from, to)) => (to.as_bytes(), from.len()),
                None => (&letters[at..at + 1], 1),
            };
            for &sound in to {
                if sounds.last() != Some(&sound) {
                    sounds.push(sound);
                }
            }
            at += used;
        }
        // "tube", "clube": a last E is written more often than said.
        if sounds.len() > 3 && sounds.last() == Some(&b'e') {
            sounds.pop();
        }
        let weight = sounds.iter().map(|&s| weight(s)).sum();
        Self { sounds, weight }
    }

    /// 1 for the same sounds, 0 for nothing in common.
    pub fn similarity(&self, other: &SoundKey) -> f64 {
        if self.sounds.is_empty() || other.sounds.is_empty() {
            return 0.0;
        }
        let mut row = vec![0.0f64];
        for &sound in &other.sounds {
            row.push(row[row.len() - 1] + weight(sound));
        }
        for &mine in &self.sounds {
            let w = weight(mine);
            let mut diagonal = row[0];
            row[0] += w;
            for (j, &theirs) in other.sounds.iter().enumerate() {
                let cost = (row[j + 1] + w).min(row[j] + weight(theirs)).min(diagonal + swap(mine, theirs));
                diagonal = row[j + 1];
                row[j + 1] = cost;
            }
        }
        (1.0 - row[other.sounds.len()] / self.weight.max(other.weight)).max(0.0)
    }
}

/// Chips shown per page in Ajustes › Voz › Palavras pessoais.
pub const PAGE: usize = 12;

/// Ajustes › Voz › Palavras pessoais.
#[derive(Default)]
pub struct WordsHost {
    initialized: bool,
    page: i32,
}

impl WordsHost {
    fn show(&mut self, b: &mut mui_runtime::native::SignalBridge<'_>, words: &[String]) {
        let pages = words.len().div_ceil(PAGE).max(1) as i32;
        self.page = self.page.clamp(0, pages - 1);
        b.set_i32("wordsCount", words.len() as i32);
        b.set_i32("wordsPages", pages);
        b.set_i32("wordsPageShown", self.page + 1);
        let first = self.page as usize * PAGE;
        for i in 0..PAGE {
            b.set(&format!("word{i}"), words.get(first + i).cloned().unwrap_or_default());
        }
    }

    pub fn tick(&mut self, b: &mut mui_runtime::native::SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            let words = list();
            self.show(b, &words);
        }
        let mut changed = None;
        if b.get_i32("wordAdd") == 1 {
            b.set_i32("wordAdd", 0);
            let entry = b.get("wordNew").unwrap_or_default().to_owned();
            match add(&entry) {
                Ok(words) => {
                    b.set("wordNew", "");
                    b.set("wordNote", "");
                    self.page = ((words.len() - 1) / PAGE) as i32;
                    changed = Some(words);
                }
                Err(why) => b.set("wordNote", crate::i18n::tr(why)),
            }
        }
        let remove_at = b.get_i32("wordDel");
        if remove_at > 0 {
            b.set_i32("wordDel", 0);
            b.set("wordNote", "");
            changed = Some(remove(self.page as usize * PAGE + (remove_at - 1) as usize));
        }
        let step = b.get_i32("wordsStep");
        if step != 0 {
            b.set_i32("wordsStep", 0);
            self.page += if step == 1 { 1 } else { -1 };
            if changed.is_none() {
                changed = Some(list());
            }
        }
        if let Some(words) = changed {
            self.show(b, &words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_alike() {
        assert!(SoundKey::new("GitHub").similarity(&SoundKey::new("guitar rub")) > 0.5);
        assert!(SoundKey::new("Zoom").similarity(&SoundKey::new("som")) >= 0.6);
        assert!(SoundKey::new("Notion").similarity(&SoundKey::new("geladeira")) < 0.4);
        assert_eq!(SoundKey::new("Discord").similarity(&SoundKey::new("discord")), 1.0);
    }

    #[test]
    fn tidies_the_list() {
        let list = tidy(["  GitHub ".into(), "github".into(), "...".into(), "Ana Clara".into()]);
        assert_eq!(list, vec!["GitHub".to_owned(), "Ana Clara".to_owned()]);
    }
}
