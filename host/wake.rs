//! "Acionar pela voz": while idle, the app listens for its name and opens the pill when called,
//! with the rest of the sentence as the request ("MoonFall, abre o YouTube").
//!
//! Off by default: listening keeps the microphone on, so the person turns it on knowingly. The
//! microphone goes through Windows' voice DSP with the music filter, so what the PC plays does
//! not wake it. What is heard is transcribed on this PC by Parakeet and kept only in memory;
//! nothing is logged. The phrases are data: the suggested ones only start the list.

use mui_runtime::native::SignalBridge;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAXIMUM_PHRASES: usize = 8;
const MAXIMUM_PHRASE_LENGTH: usize = 40;
const MAXIMUM_PHRASE_WORDS: usize = 4;
/// A phrase made only of short words ("oi", "ok") would wake on ordinary speech.
const MINIMUM_NAME_LETTERS: usize = 4;
const FOLLOW_UP_RANGE: (i32, i32) = (10, 300);
/// How many filler words may come before the phrase.
const MAXIMUM_LEAD_INS: usize = 2;
/// The pause that ends what was said, and the longest stretch heard at once.
const END_PAUSE: Duration = Duration::from_millis(1000);
const LONGEST: Duration = Duration::from_secs(10);
/// Through the voice DSP a quiet microphone speaks at 30–37 on the meter, under the request
/// threshold, so the name listener counts speech from just above the room's own noise.
const SPEECH_ABOVE_FLOOR: i32 = 14;
const SPEECH_RANGE: (i32, i32) = (22, 38);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sensitivity {
    /// Only the phrase as written (case and accents ignored).
    Strict,
    /// Also the usual recognizer spellings of the name (the default).
    Balanced,
    /// Also spellings a little further from the name. More false wakes in a noisy room.
    Lenient,
}

impl Sensitivity {
    fn name(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Balanced => "balanced",
            Self::Lenient => "lenient",
        }
    }

    fn from_index(i: i32) -> Self {
        match i {
            0 => Self::Strict,
            2 => Self::Lenient,
            _ => Self::Balanced,
        }
    }

    fn index(self) -> i32 {
        match self {
            Self::Strict => 0,
            Self::Balanced => 1,
            Self::Lenient => 2,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub enabled: bool,
    pub phrases: Vec<String>,
    pub follow_up: bool,
    pub follow_up_seconds: i32,
    pub sensitivity: Sensitivity,
    /// "Aprovar falando": a "sim" said aloud confirms an action (click only when off).
    pub spoken_approval: bool,
}

/// The phrases the list starts with, by the app's language.
fn suggested_phrases() -> Vec<String> {
    let list: &[&str] = match crate::i18n::current() {
        0 | 1 => &["Oi Luna", "Oi MoonFall", "Acorda, Luna", "Olá Luna", "Ei Luna"],
        3 => &["Hey Luna", "Hey MoonFall", "Wach auf, Luna", "Hallo Luna"],
        4 => &["Привет Луна", "Эй Луна", "Проснись, Луна", "Привет MoonFall"],
        5 => &["Salut Luna", "Hey MoonFall", "Réveille-toi, Luna", "Bonjour Luna"],
        6 => &["ねえルナ", "ヘイムーンフォール", "起きてルナ", "こんにちはルナ"],
        7 => &["嘿露娜", "嘿MoonFall", "醒醒露娜", "你好露娜"],
        _ => &["Hey Luna", "Hey MoonFall", "Wake Up, Luna", "Hello Luna"],
    };
    list.iter().map(|s| (*s).to_owned()).collect()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            phrases: suggested_phrases(),
            follow_up: true,
            follow_up_seconds: 60,
            sensitivity: Sensitivity::Balanced,
            spoken_approval: false,
        }
    }
}

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("wake.json")
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Self::default();
        let Ok(text) = std::fs::read_to_string(path()) else { return s };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return s };
        s.enabled = json["enabled"].as_bool().unwrap_or(s.enabled);
        if let Some(list) = json["phrases"].as_array() {
            s.phrases = sanitized(list.iter().filter_map(|p| p.as_str().map(str::to_owned)));
        }
        s.follow_up = json["followUp"].as_bool().unwrap_or(s.follow_up);
        s.follow_up_seconds = json["followUpSeconds"]
            .as_i64()
            .map_or(s.follow_up_seconds, |n| (n as i32).clamp(FOLLOW_UP_RANGE.0, FOLLOW_UP_RANGE.1));
        s.sensitivity = match json["sensitivity"].as_str() {
            Some("strict") => Sensitivity::Strict,
            Some("lenient") => Sensitivity::Lenient,
            _ => Sensitivity::Balanced,
        };
        s.spoken_approval = json["spokenApproval"].as_bool().unwrap_or(false);
        s
    }

    /// Saves every choice, the phrase list included, so a later change of language does not
    /// replace phrases the person already has.
    pub fn save(&self) {
        let json = serde_json::json!({
            "enabled": self.enabled,
            "phrases": self.phrases,
            "followUp": self.follow_up,
            "followUpSeconds": self.follow_up_seconds,
            "sensitivity": self.sensitivity.name(),
            "spokenApproval": self.spoken_approval,
        });
        let _ = std::fs::create_dir_all(crate::tray::data_dir());
        let _ = std::fs::write(path(), json.to_string() + "\n");
    }

    pub fn active(&self) -> bool {
        self.enabled && !self.phrases.is_empty()
    }
}

fn cleaned(phrase: &str) -> String {
    phrase
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c.is_whitespace() || c.is_ascii_punctuation() || "“”‘’«»…¡¿".contains(c))
        .to_owned()
}

/// Why `phrase` cannot join `existing`, or None when it can. Ajustes shows the reason.
pub fn problem(phrase: &str, existing: &[String]) -> Option<&'static str> {
    let cleaned = cleaned(phrase);
    if cleaned.is_empty() {
        return Some("Escreva a frase que vai chamar o MoonFall.");
    }
    if cleaned.chars().count() > MAXIMUM_PHRASE_LENGTH {
        return Some("Frase longa demais (até 40 letras).");
    }
    let words: Vec<String> = text::tokens(&cleaned).into_iter().map(|t| t.norm).collect();
    if words.is_empty() {
        return Some("Escreva a frase que vai chamar o MoonFall.");
    }
    if words.len() > MAXIMUM_PHRASE_WORDS {
        return Some("Use no máximo 4 palavras.");
    }
    if !words.iter().any(|w| w.chars().count() >= MINIMUM_NAME_LETTERS) {
        return Some("Inclua um nome de pelo menos 4 letras.");
    }
    let key = words.join(" ");
    let taken = existing.iter().any(|p| text::tokens(p).into_iter().map(|t| t.norm).collect::<Vec<_>>().join(" ") == key);
    taken.then_some("Essa frase já está na lista.")
}

/// Trims and drops invalid or repeated phrases, keeping the order and at most 8.
pub fn sanitized(list: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for phrase in list {
        if kept.len() >= MAXIMUM_PHRASES {
            break;
        }
        if problem(&phrase, &kept).is_none() {
            kept.push(cleaned(&phrase));
        }
    }
    kept
}

/// Text helpers shared by the settings and the detector.
pub mod text {
    /// One word of a transcript: its comparison form and its place in the original text.
    #[derive(Clone, Debug)]
    pub struct Token {
        /// Lowercased, accents removed.
        pub norm: String,
        pub start: usize,
        pub end: usize,
    }

    pub fn normalize(word: &str) -> String {
        crate::safety::fold(word).replace('\u{2019}', "'")
    }

    /// The words of `text`: runs of letters and digits, keeping an apostrophe between letters.
    pub fn tokens(text: &str) -> Vec<Token> {
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let mut tokens = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            while i < chars.len() && !chars[i].1.is_alphanumeric() {
                i += 1;
            }
            if i >= chars.len() {
                break;
            }
            let start = i;
            while i < chars.len() {
                let c = chars[i].1;
                if c.is_alphanumeric() {
                    i += 1;
                } else if (c == '\'' || c == '\u{2019}') && i + 1 < chars.len() && chars[i + 1].1.is_alphabetic() {
                    i += 1;
                } else {
                    break;
                }
            }
            let (from, to) = (chars[start].0, chars.get(i).map_or(text.len(), |c| c.0));
            tokens.push(Token { norm: normalize(&text[from..to]), start: from, end: to });
        }
        tokens
    }

    /// A rough sound skeleton: digraphs folded, soft and hard "c" told apart, silent "h"
    /// dropped, vowels after the first letter dropped and repeated consonants collapsed.
    /// "versailles", "versalhes" and "versales" all give "vrsls".
    pub fn sound_key(normalized: &str) -> String {
        let letters: Vec<char> = normalized.chars().filter(|c| c.is_alphabetic()).collect();
        let mut folded: Vec<char> = Vec::new();
        let mut i = 0;
        while i < letters.len() {
            let letter = letters[i];
            let next = letters.get(i + 1).copied();
            let two = match (letter, next) {
                ('p', Some('h')) => Some('f'),
                ('l', Some('h')) => Some('l'),
                ('n', Some('h')) => Some('n'),
                ('c', Some('h')) | ('s', Some('h')) => Some('x'),
                ('q', Some('u')) => Some('k'),
                ('c', Some('k')) => Some('k'),
                _ => None,
            };
            if let Some(c) = two {
                folded.push(c);
                i += 2;
                continue;
            }
            match (letter, next) {
                ('c', Some(f)) if "eiy".contains(f) => folded.push('s'),
                ('c', _) | ('q', _) => folded.push('k'),
                ('z', _) => folded.push('s'),
                ('w', _) => folded.push('v'),
                ('y', _) => folded.push('i'),
                ('h', _) => {}
                _ => folded.push(letter),
            }
            i += 1;
        }
        let Some(&first) = folded.first() else { return String::new() };
        let mut key = String::from(first);
        for &c in &folded[1..] {
            if !"aeiou".contains(c) && !key.ends_with(c) {
                key.push(c);
            }
        }
        key
    }

    /// Which sound a word starts with, so names never match words that start differently.
    pub fn initial_sound_class(normalized: &str) -> Option<char> {
        let first = sound_key(normalized).chars().next()?;
        Some(match first {
            'b' | 'v' => 'v',
            'k' | 'g' => 'k',
            's' | 'x' | 'j' => 's',
            'a' | 'e' | 'i' | 'o' | 'u' => 'a',
            c => c,
        })
    }

    /// Optimal string alignment distance (edits, with adjacent swaps counting once).
    pub fn edit_distance(lhs: &str, rhs: &str) -> usize {
        let a: Vec<char> = lhs.chars().collect();
        let b: Vec<char> = rhs.chars().collect();
        if a.is_empty() {
            return b.len();
        }
        if b.is_empty() {
            return a.len();
        }
        let mut before = vec![0usize; b.len() + 1];
        let mut previous: Vec<usize> = (0..=b.len()).collect();
        let mut current = vec![0usize; b.len() + 1];
        for i in 1..=a.len() {
            current[0] = i;
            for j in 1..=b.len() {
                let cost = usize::from(a[i - 1] != b[j - 1]);
                let mut value = (previous[j] + 1).min(current[j - 1] + 1).min(previous[j - 1] + cost);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    value = value.min(before[j - 2] + 1);
                }
                current[j] = value;
            }
            std::mem::swap(&mut before, &mut previous);
            std::mem::swap(&mut previous, &mut current);
        }
        previous[b.len()]
    }
}

/// Whether a sentence that starts with the assistant's name talks to it or about it.
///
/// "MoonFall, abre as Notas" is a request; "MoonFall recebeu dez milhões de visitantes" is
/// talk about the palace. The words after the name decide, by grammar: a request opens with an
/// imperative, a question, or the person's own wish; a statement goes on with a verb that has
/// the name for its subject. In doubt it is no request: saying it again costs less than obeying
/// a documentary. The macOS app's CalledByName, in its main rules.
pub mod called {
    use std::collections::HashSet;
    use std::sync::OnceLock;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Reading {
        Request,
        About,
        Unclear,
    }

    /// Words in lowercase, without accents, an apostrophe kept inside ("let's").
    pub fn words(text: &str) -> Vec<String> {
        let folded = crate::safety::fold(&text.replace('\u{2019}', "'"));
        let mut out = Vec::new();
        for word in folded.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-').filter(|w| !w.is_empty()) {
            // "Fecha-o notas" is "fecha o Notas".
            let split = ["-os", "-as", "-o", "-a"].iter().find(|a| word.len() > a.len() + 3 && word.ends_with(*a));
            match split {
                Some(article) => {
                    out.push(word[..word.len() - article.len()].to_owned());
                    out.push(article[1..].to_owned());
                }
                None => out.push(word.to_owned()),
            }
        }
        out
    }

    const COURTESY: &[&str] = &["agora", "entao", "ai", "hoje", "ok", "ei", "oi", "now", "so", "just", "rapido", "bom", "actually"];
    const BARE_COMMANDS: &[&str] =
        &["proxima", "proximo", "anterior", "mais", "next", "previous", "again", "repeat", "zoom", "undo", "redo", "mute", "pausa", "pause", "stop", "para"];
    const SUBJECT_FOLLOWERS: &[&str] = &[
        "e", "foi", "era", "sera", "fica", "ficou", "ficava", "tem", "tinha", "teve", "esta", "estava", "de", "do", "da", "dos", "das", "no", "na",
        "nos", "nas", "em", "que", "ou", "tambem", "nao", "ja", "ainda", "nunca", "sempre", "com", "is", "was", "has", "had", "isn't", "wasn't",
        "of", "in", "that", "which", "who", "and", "or", "too", "will", "can", "must", "may", "might", "does", "doesn't", "never", "always",
        "also", "still", "at", "on", "with", "itself",
    ];
    const IRREGULAR_PAST: &[&str] = &[
        "deu", "viu", "leu", "fez", "veio", "quis", "pos", "trouxe", "disse", "teve", "foi", "era", "serviu", "became", "began", "stood", "took",
        "gave", "went", "came", "saw", "grew", "kept", "made", "lost", "won", "held", "cost", "drew", "fell", "rose", "sat", "got", "was", "were",
        "had",
    ];
    const NOT_PAST: &[&str] = &[
        "need", "feed", "speed", "embed", "seed", "indeed", "museu", "ateu", "chapeu", "europeu", "estou", "trava", "lava", "oitava", "brava",
    ];
    const MAC_NOUNS: &[&str] = &[
        "battery", "bateria", "volume", "brightness", "brilho", "modo", "mode", "lembrete", "reminder", "alarme", "alarm", "timer", "cronometro",
        "wifi", "wi-fi", "bluetooth", "weather", "clima", "tempo", "previsao", "forecast", "noticias", "news", "agenda", "calendario", "calendar",
        "screenshot", "email", "emails", "e-mail", "mail", "mensagem", "mensagens", "message", "messages", "notificacoes", "notifications",
        "dolar", "euro", "placar", "score", "cotacao", "tela", "screen", "microfone", "microphone", "musica", "music", "som", "sound",
    ];
    const FUNCTION_WORDS: &[&str] = &[
        "once", "then", "when", "where", "while", "with", "under", "over", "near", "inside", "outside", "like", "unlike", "from", "into", "after",
        "before", "since", "until", "despite", "during", "behind", "beside", "besides", "through", "both", "even", "half", "home", "perhaps",
        "because", "although", "though", "above", "below", "around", "across", "entre", "sobre", "para", "contra", "durante", "onde", "embora",
        "hoje", "ontem", "agora", "toda", "este", "esta", "esse", "essa", "aquela", "aquele", "sede", "obra", "casa", "antiga", "grande",
    ];
    const TIMES: &[&str] = &[
        "uma", "duas", "tres", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez", "onze", "doze", "meio-dia", "meia-noite", "segunda",
        "terca", "quarta", "quinta", "sexta", "sabado", "domingo", "segundas", "tercas", "quartas", "quintas", "sextas", "sabados", "domingos",
        "janeiro", "fevereiro", "marco", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro", "dia",
        "dias", "ano", "anos", "seculo", "feriados", "semana", "semanas",
    ];
    const REGULAR_ORDERS: &[&str] = &[
        "abrir", "fechar", "rolar", "clicar", "digitar", "escrever", "pressionar", "apertar", "salvar", "imprimir", "minimizar", "maximizar",
        "selecionar", "voltar", "avancar", "recarregar", "atualizar", "aumentar", "diminuir", "abaixar", "baixar", "tirar", "colar", "copiar",
        "recortar", "mandar", "enviar", "encaminhar", "responder", "lembrar", "criar", "ligar", "desligar", "ativar", "desativar", "reiniciar",
        "organizar", "resumir", "contar", "arrastar", "procurar", "falar", "repetir", "achar", "encontrar", "pesquisar", "buscar", "tocar",
        "colocar", "botar", "entrar", "acessar", "mostrar", "pular", "pausar", "despausar", "continuar", "parar", "cancelar", "apagar",
        "excluir", "eliminar", "deletar", "remover", "arquivar", "mover", "renomear", "traduzir", "corrigir", "marcar", "desmarcar", "agendar",
        "adicionar", "anotar", "ajudar", "explicar", "verificar", "checar", "calcular", "converter", "comparar", "comprar", "pagar", "reservar",
        "publicar", "postar", "comentar", "compartilhar", "anexar", "trocar", "mudar", "passar", "deixar", "esperar", "olhar", "virar",
        "conectar", "desconectar", "instalar", "encerrar", "iniciar", "comecar", "terminar", "completar", "preencher", "esvaziar", "limpar",
        "ordenar", "filtrar", "listar", "gravar", "tentar", "chamar", "avisar", "escutar", "silenciar", "alternar", "travar", "destravar",
        "bloquear", "puxar", "levar", "guardar", "juntar", "girar", "ampliar", "reduzir", "navegar", "visitar", "assistir", "acordar",
        "destacar", "sublinhar", "esconder", "ocultar", "duplicar", "agrupar", "inserir", "emparelhar", "soletrar", "formatar", "alinhar",
        "centralizar", "descartar",
    ];
    const IRREGULAR_ORDERS: &[&str] = &[
        "sobe", "suba", "subir", "desce", "desca", "descer", "le", "leia", "ler", "ve", "veja", "ver", "vai", "va", "ir", "faz", "faca", "fazer",
        "diz", "diga", "dizer", "poe", "ponha", "sai", "saia", "sair", "desfaz", "desfaca", "desfazer", "refaz", "refaca", "refazer", "ouve",
        "ouca", "ouvir", "traz", "traga", "trazer", "dar", "mantem", "mantenha", "segue", "siga", "seguir", "sugere", "sugira", "traduz",
        "traduza", "reduz", "reduza", "pede", "peca", "pedir", "renomeia", "renomeie", "bloqueia", "bloqueie", "confere", "confira", "conferir",
        "chega", "cancela",
    ];
    const ENGLISH_ORDERS: &[&str] = &[
        "open", "close", "scroll", "click", "type", "write", "press", "select", "undo", "redo", "reload", "refresh", "go", "turn", "mute",
        "unmute", "save", "print", "call", "send", "remind", "create", "make", "add", "search", "play", "find", "show", "visit", "enter", "exit",
        "skip", "jump", "pause", "unpause", "resume", "continue", "stop", "cancel", "delete", "remove", "archive", "move", "rename", "translate",
        "fix", "correct", "mark", "schedule", "book", "buy", "order", "pay", "reply", "forward", "email", "text", "tell", "read", "give", "get",
        "help", "explain", "check", "calculate", "convert", "compare", "copy", "paste", "cut", "drag", "drop", "zoom", "minimize", "maximize",
        "switch", "change", "set", "put", "let", "take", "bring", "keep", "wait", "start", "launch", "run", "quit", "share", "post", "publish",
        "attach", "download", "upload", "install", "restart", "shut", "lower", "raise", "increase", "decrease", "summarize", "sort", "filter",
        "list", "look", "watch", "listen", "record", "join", "fill", "clear", "empty", "do", "try", "repeat", "organize", "note", "draft",
        "answer", "ask", "say", "speak", "rewind", "navigate", "draw", "count", "define", "lock", "unlock", "spell", "highlight", "hide",
        "connect", "disconnect", "wake", "duplicate", "insert", "replace", "crop", "rotate", "resize", "export", "import", "pin", "unpin",
        "shuffle", "silence", "reboot",
    ];

    /// "Abrir": abrir, abre, abra, abram; "publicar": publica, publique.
    fn forms(infinitive: &str) -> Vec<String> {
        let stem = &infinitive[..infinitive.len() - 2];
        match &infinitive[infinitive.len() - 2..] {
            "ar" => {
                let soft = if let Some(s) = stem.strip_suffix('c') {
                    format!("{s}qu")
                } else if stem.ends_with('g') {
                    format!("{stem}u")
                } else {
                    stem.to_owned()
                };
                vec![infinitive.to_owned(), format!("{stem}a"), format!("{soft}e"), format!("{soft}em")]
            }
            "er" => vec![infinitive.to_owned(), format!("{stem}e"), format!("{stem}a"), format!("{stem}am")],
            _ => {
                if stem.ends_with('u') {
                    return vec![infinitive.to_owned(), format!("{stem}i"), format!("{stem}a"), format!("{stem}am")];
                }
                // The last "e" of the stem closes: transferir, transfira.
                let mut closed: Vec<char> = stem.chars().collect();
                if let Some(v) = closed.iter().rposition(|c| "aeiou".contains(*c)) {
                    if closed[v] == 'e' {
                        closed[v] = 'i';
                    }
                }
                let closed: String = closed.into_iter().collect();
                vec![infinitive.to_owned(), format!("{stem}e"), format!("{closed}a"), format!("{closed}am")]
            }
        }
    }

    /// Verbs the assistant is asked for, in every form of the order.
    pub fn imperatives() -> &'static HashSet<String> {
        static SET: OnceLock<HashSet<String>> = OnceLock::new();
        SET.get_or_init(|| {
            let mut set: HashSet<String> = REGULAR_ORDERS.iter().flat_map(|v| forms(v)).collect();
            set.extend(IRREGULAR_ORDERS.iter().map(|s| (*s).to_owned()));
            set.extend(ENGLISH_ORDERS.iter().map(|s| (*s).to_owned()));
            // Words that are something else far more often.
            for w in ["de", "da", "por", "ordem", "do"] {
                set.remove(w);
            }
            set
        })
    }

    /// A verb in the past or the imperfect, third person: "recebeu", "virou", "opened".
    pub fn is_past(word: &str) -> bool {
        if IRREGULAR_PAST.contains(&word) {
            return true;
        }
        if word.chars().count() < 4 || NOT_PAST.contains(&word) {
            return false;
        }
        ["ou", "eu", "iu", "aram", "eram", "iram", "ava", "avam"].iter().any(|s| word.ends_with(s))
            || (word.chars().count() >= 5 && word.ends_with("ed"))
    }

    /// "eu quero ouvir Adele", "me mostra", "você pode abrir", "can you", "I need".
    fn opens_wish(words: &[String]) -> bool {
        let first = words[0].as_str();
        let next = words.get(1).map_or("", String::as_str);
        let third = words.get(2).map_or("", String::as_str);
        if ["me", "quero", "queria", "preciso", "gostaria", "vamos", "let's", "lets", "please"].contains(&first) {
            return true;
        }
        match first {
            "eu" => ["quero", "queria", "preciso", "gostaria", "vou", "posso", "to", "estou", "tenho", "nao"].contains(&next),
            "i" => ["want", "need", "would", "wanna", "have", "am"].contains(&next),
            "i'd" | "i'm" => true,
            "voce" | "vc" => ["pode", "consegue", "poderia", "sabe", "podia"].contains(&next),
            "pode" | "poderia" | "podia" | "consegue" => next == "me" || (next.ends_with('r') && imperatives().contains(next)),
            "da" => ["pra", "para"].contains(&next) && third.ends_with('r'),
            "tem" => {
                if next == "como" {
                    third.ends_with('r')
                } else {
                    ["algum", "alguma", "alguem"].contains(&next)
                }
            }
            "can" | "could" | "would" | "will" => next == "you" || next == "i",
            _ => false,
        }
    }

    /// "que horas são", "qual a previsão", "onde fica", "is it going to rain".
    fn opens_question(words: &[String], paused: bool, asks: bool) -> bool {
        let first = words[0].as_str();
        let next = words.get(1).map_or("", String::as_str);
        let third = words.get(2).map_or("", String::as_str);
        match first {
            "qual" | "quais" | "quanto" | "quanta" | "quantos" | "quantas" | "quem" | "what" | "what's" | "whats" | "how" | "why" => true,
            "por" | "o" => next == "que",
            "que" => ["horas", "hora", "dia", "data", "mes", "ano", "temperatura", "musica", "filme"].contains(&next),
            "onde" | "quando" | "como" | "when" | "where" => {
                asks || next == "did"
                    || (["was", "were"].contains(&next) && ["i", "my", "it", "the", "we", "you"].contains(&third))
                    || ["fica", "ficam", "esta", "estao", "e", "se", "faco", "faz", "eu", "encontro", "vai", "is", "are", "do", "does", "can", "will"]
                        .contains(&next)
            }
            "is" | "are" | "do" | "does" | "will" | "am" | "was" => ["it", "there", "i", "you", "my", "we", "anyone", "they"].contains(&next),
            "sera" => next == "que",
            "ta" | "esta" | "tas" | "estas" => next == "me",
            "who" => asks || (!paused && !next.is_empty()),
            "which" => asks,
            _ => false,
        }
    }

    /// Requests that name a thing of this PC, or of the day, and no verb: "volume", "bateria".
    fn is_about_the_pc(words: &[String]) -> bool {
        let fillers = ["e", "and", "any", "algum", "alguma", "the", "what", "about", "new", "novo", "nova", "tem"];
        let rest: Vec<&String> = words.iter().skip_while(|w| fillers.contains(&w.as_str())).collect();
        let Some(first) = rest.first() else { return false };
        MAC_NOUNS.contains(&first.as_str())
            && words.len() <= 8
            && !rest[1..].iter().any(|w| is_past(w) || ["is", "are", "was", "were", "has", "foi", "era", "sao", "tem", "fica"].contains(&w.as_str()))
    }

    /// "abre às nove", "fecha às segundas": the third person of a timetable.
    fn is_timetable(verb: &str, rest: &[String]) -> bool {
        if !["abre", "fecha", "encerra", "comeca", "toca", "funciona", "para", "vai", "volta", "muda"].contains(&verb) {
            return false;
        }
        let is_time = |w: &str| w.chars().next().is_some_and(|c| c.is_ascii_digit()) || TIMES.contains(&w);
        rest.iter().enumerate().any(|(i, w)| {
            let next = rest.get(i + 1).map_or("", String::as_str);
            match w.as_str() {
                "as" | "aos" | "das" | "em" | "no" | "na" | "nos" | "nas" | "de" | "desde" | "ate" | "ao" => is_time(next) || next == "publico",
                "durante" | "diariamente" | "sempre" | "somente" | "apenas" => i == 0,
                _ => false,
            }
        })
    }

    /// "vai receber uma mostra", "volta a cobrar entrada", "conta com 700 quartos".
    fn is_statement(verb: &str, rest: &[String]) -> bool {
        let next = rest.first().map_or("", String::as_str);
        let after = rest.get(1).map_or("", String::as_str);
        match verb {
            "vai" => next.len() > 3 && next.ends_with('r'),
            "volta" | "comeca" | "chega" | "continua" | "passa" | "ajuda" => {
                (next == "a" && after.len() > 2 && after.ends_with('r'))
                    || (verb == "passa" && next == "por")
                    || (verb == "chega" && ["a", "ao", "aos"].contains(&next))
                    || (verb == "continua" && (next.ends_with("ado") || next.ends_with("ido") || ["aberto", "sendo"].contains(&next)))
            }
            "conta" => next == "com",
            _ => false,
        }
    }

    /// With a pause after the name, a verb nobody listed: "MoonFall, desfragmenta o disco".
    fn is_unknown_imperative(word: &str, next: &str) -> bool {
        if word.chars().count() <= 3 || FUNCTION_WORDS.contains(&word) || is_past(word) {
            return false;
        }
        if ["o", "a", "os", "as", "esse", "essa", "este", "esta", "isso", "meu", "minha", "meus", "minhas", "tudo"].contains(&next) {
            return (word.ends_with('a') || word.ends_with('e')) && !word.ends_with("dade");
        }
        ["the", "this", "that", "these", "my", "all", "it"].contains(&next)
            && (!word.ends_with('s') || word.ends_with("ss"))
            && !word.ends_with("ly")
            && !word.ends_with("ing")
    }

    fn strip_courtesy(mut words: Vec<String>) -> Vec<String> {
        loop {
            if words.len() >= 2 && words[0] == "por" && words[1] == "favor" {
                words.drain(..2);
            } else if words.first().is_some_and(|w| COURTESY.contains(&w.as_str())) {
                words.remove(0);
            } else {
                return words;
            }
        }
    }

    /// Reads `rest`, the words after the name. `paused`: a comma or another pause mark
    /// separates them from it.
    pub fn reading(rest: &str, paused: bool) -> Reading {
        let asks = rest.contains('?');
        let trimmed = rest.trim_end_matches(|c: char| !c.is_alphanumeric());
        let has_comma = trimmed.contains(',');
        let words = strip_courtesy(words(rest));
        let Some(first) = words.first().map(String::as_str) else { return Reading::Request };
        let next = words.get(1).map_or("", String::as_str);

        if is_about_the_pc(&words) || opens_wish(&words) || opens_question(&words, paused, asks) {
            return Reading::Request;
        }
        if words.len() <= 3 && BARE_COMMANDS.contains(&first) {
            return Reading::Request;
        }
        if imperatives().contains(first) {
            let tells = is_timetable(first, &words[1..]) || is_statement(first, &words[1..]);
            return if !asks && tells { Reading::About } else { Reading::Request };
        }
        if paused && asks {
            return Reading::Request;
        }
        if paused {
            if ["nao", "don't", "dont"].contains(&first) && imperatives().contains(next) {
                return Reading::Request;
            }
            return if is_unknown_imperative(first, next) && !has_comma { Reading::Request } else { Reading::Unclear };
        }
        if SUBJECT_FOLLOWERS.contains(&first) || is_past(first) {
            return Reading::About;
        }
        Reading::Unclear
    }

    /// Whether `text`, said without the name, is a request: for the open window after one.
    pub fn is_request(text: &str) -> bool {
        let words = strip_courtesy(words(text));
        if words.len() < 2 && !words.first().is_some_and(|w| BARE_COMMANDS.contains(&w.as_str())) {
            return false;
        }
        reading(text, false) == Reading::Request
    }

    /// What was said while a request runs: stop it, or redo it with this correction.
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub enum Spoken {
        Stop,
        Correct(String),
    }

    const STOP_WORDS: &[&str] =
        &["para", "pare", "parar", "paralisa", "cancela", "cancele", "cancelar", "stop", "espera", "espere", "chega", "aborta", "cancel", "wait"];
    /// Words that may go with a stop word without making it a correction ("não, para agora").
    const STOP_COMPANY: &[&str] = &["agora", "ai", "isso", "tudo", "por", "favor", "pode", "ja", "nao", "no", "please", "now", "it", "that", "ei", "oi", "hey"];
    const FILLERS: &[&str] = &[
        "mm", "mmm", "hmm", "hm", "mhm", "mm-hmm", "uh", "um", "ah", "oh", "eh", "ahn", "hum", "yeah", "yes", "yep", "well", "okay", "ok", "so", "ta", "uhum",
    ];
    /// What the recognizer writes for a cough, a click or a noise in a quiet room.
    const NOISE: &[&str] = &["i don't know", "thank you", "thanks for watching", "you", "bye", "the end", "obrigado por assistir"];

    /// None for fillers and noise, so a cough does not stop the agent.
    pub fn during_turn(text: &str) -> Option<Spoken> {
        let words = words(text);
        if words.is_empty() || NOISE.contains(&words.join(" ").as_str()) {
            return None;
        }
        let content: Vec<&str> = words.iter().map(String::as_str).filter(|w| !FILLERS.contains(w)).collect();
        if content.is_empty() {
            return None;
        }
        if content.len() <= 4
            && content.iter().any(|w| STOP_WORDS.contains(w))
            && content.iter().all(|w| STOP_WORDS.contains(w) || STOP_COMPANY.contains(w))
        {
            return Some(Spoken::Stop);
        }
        if content.len() < 2 || !content.iter().any(|w| w.chars().count() >= 3) {
            return None;
        }
        Some(Spoken::Correct(text.trim().to_owned()))
    }
}

/// Fillers that may come before the name without making it a mention ("ok", "um", "então"),
/// and the greetings that may come between the name said twice.
const LEAD_INS: &[&str] = &[
    "oi", "ola", "ei", "o", "ok", "okay", "entao", "bom", "ta", "ah", "eh", "hum", "hm", "e", "alo", "ai", "hey", "hi", "hello", "um", "uh", "so",
    "well", "oh", "yo", "alright", "and", "please",
];
const GREETINGS: &[&str] = &["oi", "ola", "ei", "alo", "ok", "okay", "hey", "hi", "hello"];
/// How the recognizer writes a short greeting before the name ("Ei" often comes out as "Ai").
const GREETING_SOUNDS: &[&str] = &["oi", "ola", "ei", "alo", "ok", "okay", "hey", "hi", "hello", "ai", "ae", "eh", "hei", "hay", "ey"];

/// Finds a wake phrase at the start of what was heard.
///
/// - Direct call only: the phrase must open the utterance, after at most two fillers. A name in
///   the middle never wakes, and neither does the name as the subject of a sentence.
/// - Said again: the name in a row, with or without a greeting between, is one call.
/// - Recognizer mistakes: long words match by sound and spelling distance, bounded by the
///   sensitivity, and a name split in two ("Ver sailles") is tried joined.
pub struct Detector {
    sensitivity: Sensitivity,
    phrases: Vec<Vec<String>>,
}

impl Detector {
    pub fn new(phrases: &[String], sensitivity: Sensitivity) -> Self {
        let mut compiled: Vec<(usize, Vec<String>)> = phrases
            .iter()
            .map(|p| text::tokens(p).into_iter().map(|t| t.norm).collect::<Vec<_>>())
            .filter(|w| !w.is_empty())
            .enumerate()
            .collect();
        // Longest first, so "Oi MoonFall" wins over "MoonFall" on "Oi MoonFall, …".
        compiled.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        Self { sensitivity, phrases: compiled.into_iter().map(|(_, w)| w).collect() }
    }

    /// Some(request) when `heard` calls the app: the rest of the speech, if any.
    pub fn evaluate(&self, heard: &str) -> Option<Option<String>> {
        let tokens = text::tokens(heard);
        if tokens.is_empty() {
            return None;
        }
        let mut start = 0;
        loop {
            for phrase in &self.phrases {
                let Some(first) = self.match_phrase(phrase, &tokens, start) else { continue };
                let end = self.end_of_repeated_name(first, &tokens);
                let request = Self::rest(end, &tokens, heard);
                let reading = match &request {
                    None => called::Reading::Request,
                    Some(r) => called::reading(r, Self::paused(&heard[tokens[end - 1].end..tokens[end].start])),
                };
                if reading == called::Reading::Request {
                    return Some(request);
                }
            }
            if start < tokens.len() && start < MAXIMUM_LEAD_INS && LEAD_INS.contains(&tokens[start].norm.as_str()) {
                start += 1;
                if start == tokens.len() {
                    return None;
                }
            } else {
                return None;
            }
        }
    }

    /// Whether `heard` opens with the name only to talk about it ("MoonFall é lindo").
    pub fn only_mentions(&self, heard: &str) -> bool {
        let tokens = text::tokens(heard);
        self.evaluate(heard).is_none() && self.phrases.iter().any(|p| self.match_phrase(p, &tokens, 0).is_some())
    }

    fn paused(gap: &str) -> bool {
        gap.chars().any(|c| ",:;.!?—–-".contains(c))
    }

    fn rest(end: usize, tokens: &[text::Token], heard: &str) -> Option<String> {
        let rest = heard[tokens.get(end)?.start..].trim();
        (!rest.is_empty()).then(|| rest.to_owned())
    }

    fn match_phrase(&self, phrase: &[String], tokens: &[text::Token], start: usize) -> Option<usize> {
        if let Some(end) = self.match_words(phrase, tokens, start) {
            return Some(end);
        }
        // The recognizer wrote the whole phrase as one word ("Ei MoonFall" heard as "Aimonfall").
        if phrase.len() > 1 {
            let joined = phrase.concat();
            let first = &tokens.get(start)?.norm;
            if self.word_matches(first, &joined) {
                return Some(start + 1);
            }
            if let Some(next) = tokens.get(start + 1) {
                if self.word_matches(&format!("{first}{}", next.norm), &joined) {
                    return Some(start + 2);
                }
            }
        }
        None
    }

    fn match_words(&self, phrase: &[String], tokens: &[text::Token], start: usize) -> Option<usize> {
        let mut position = start;
        for word in phrase {
            let candidate = &tokens.get(position)?.norm;
            if self.word_matches(candidate, word) || (GREETINGS.contains(&word.as_str()) && GREETING_SOUNDS.contains(&candidate.as_str())) {
                position += 1;
                continue;
            }
            // A name split in two by the recognizer ("ver sailles").
            if word.chars().count() >= MINIMUM_NAME_LETTERS && position + 1 < tokens.len() {
                let joined = format!("{candidate}{}", tokens[position + 1].norm);
                if self.word_matches(&joined, word) {
                    position += 2;
                    continue;
                }
            }
            return None;
        }
        Some(position)
    }

    /// Somebody who got no answer calls again: "MoonFall, MoonFall", "MoonFall… oi
    /// MoonFall". Returns where the last of the names said in a row ends.
    fn end_of_repeated_name(&self, first: usize, tokens: &[text::Token]) -> usize {
        let mut end = first;
        while end < tokens.len() {
            let starts = if GREETINGS.contains(&tokens[end].norm.as_str()) { vec![end, end + 1] } else { vec![end] };
            let next = starts
                .into_iter()
                .flat_map(|s| self.phrases.iter().filter_map(move |p| self.match_phrase(p, tokens, s)))
                .max()
                .unwrap_or(end);
            if next <= end {
                break;
            }
            end = next;
        }
        end
    }

    /// Whether a heard word is the phrase word, within the sensitivity.
    pub fn word_matches(&self, candidate: &str, word: &str) -> bool {
        if candidate == word {
            return true;
        }
        // A possessive ("MoonFall's") is a mention, never a call.
        if candidate.contains('\'') && !word.contains('\'') {
            return false;
        }
        let (cl, wl) = (candidate.chars().count(), word.chars().count());
        if wl < MINIMUM_NAME_LETTERS || self.sensitivity == Sensitivity::Strict || cl < 3 {
            return false;
        }
        if cl.abs_diff(wl) > 2.max(wl / 3) {
            return false;
        }
        if text::initial_sound_class(candidate) != text::initial_sound_class(word) {
            return false;
        }
        let distance = text::edit_distance(candidate, word);
        let (ck, wk) = (text::sound_key(candidate), text::sound_key(word));
        let key_distance = text::edit_distance(&ck, &wk);
        match self.sensitivity {
            Sensitivity::Strict => false,
            Sensitivity::Balanced => match key_distance {
                0 => distance <= 1.max(wl / 3),
                1 if wl >= 5 && wk.chars().count() >= 3 => distance <= 2,
                _ => false,
            },
            Sensitivity::Lenient => match key_distance {
                0 => distance <= 2.max(wl / 3 + 1),
                1 if wl >= 5 => distance <= 2.max(wl / 3),
                _ => false,
            },
        }
    }
}

/// The thread that listens for the name while the setting is on, and for corrections while a
/// request runs, whenever nothing else uses the microphone (the pill's own dictation, a spoken
/// approval, a reply being spoken).
struct Listener {
    running: Arc<AtomicBool>,
}

impl Listener {
    fn start(settings: Arc<Mutex<Settings>>) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let r = running.clone();
        let _ = std::thread::Builder::new().name("moonfall-wake".into()).spawn(move || listen(&r, &settings));
        Self { running }
    }
}

impl Drop for Listener {
    /// Not joined: a transcription in flight would hold the UI thread when a request ends.
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Off,
    /// Idle: waiting for the name.
    Name,
    /// A request is running: what is said corrects or stops it.
    Turn,
}

fn mode(settings: &Mutex<Settings>) -> Mode {
    if crate::speech::speaking() || crate::approval::listening() {
        return Mode::Off;
    }
    if crate::agent::BUSY.load(Ordering::SeqCst) {
        return Mode::Turn;
    }
    let active = settings.lock().map(|s| s.active()).unwrap_or(false);
    if crate::tray::pill_open() || !active { Mode::Off } else { Mode::Name }
}

/// `MOONFALL_WAKE_TRACE=1` writes what the listener heard to %TEMP%\moonfall-wake.log.
fn trace(message: &str) {
    if std::env::var_os("MOONFALL_WAKE_TRACE").is_none() {
        return;
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("moonfall-wake.log")) {
        let _ = writeln!(f, "{message}");
    }
}

fn listen(running: &AtomicBool, settings: &Mutex<Settings>) {
    let buffer = Arc::new(Mutex::new(Vec::<i16>::with_capacity(16_000 * 4)));
    let mut mic: Option<crate::voice::MicMonitor> = None;
    let mut utterances = crate::voice::Utterances::new();
    let mut floor = 15f32;
    let mut was = Mode::Off;
    while running.load(Ordering::SeqCst) {
        let now = mode(settings);
        if now != was {
            utterances.reset();
            if let Ok(mut b) = buffer.lock() {
                b.clear();
            }
            was = now;
        }
        if now == Mode::Off {
            mic = None;
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        let Some(m) = &mic else {
            if let Ok(mut b) = buffer.lock() {
                b.clear();
            }
            mic = Some(crate::voice::open_mic(crate::voice::mic_options(true), buffer.clone()));
            continue;
        };
        if let Some(error) = m.error.lock().ok().and_then(|mut e| e.take()) {
            trace(&format!("mic error: {error}"));
            mic = None;
            std::thread::sleep(Duration::from_secs(3));
            continue;
        }
        std::thread::sleep(Duration::from_millis(40));
        let level = m.level.load(Ordering::Relaxed);
        floor = if (level as f32) < floor { floor * 0.8 + level as f32 * 0.2 } else { floor + (level as f32 - floor) * 0.004 };
        let speech = (floor.round() as i32 + SPEECH_ABOVE_FLOOR).clamp(SPEECH_RANGE.0, SPEECH_RANGE.1);
        let Some(utterance) = utterances.feed_at(level, &buffer, END_PAUSE, LONGEST, speech, (speech - 10).max(6)) else { continue };
        let Ok(heard) = crate::voice::transcribe_now(&utterance) else { continue };
        drop(utterance);
        trace(&format!("{now:?} heard: {heard:?}"));
        if heard.trim().is_empty() || mode(settings) != now {
            continue;
        }
        let current = settings.lock().map(|s| s.clone()).unwrap_or_default();
        let detector = Detector::new(&current.phrases, current.sensitivity);
        if now == Mode::Turn {
            // The name is optional mid-request: "MoonFall, não, o outro" counts as "não, o outro".
            let said = match detector.evaluate(&heard) {
                Some(Some(rest)) => rest,
                Some(None) => continue,
                None => heard,
            };
            if let Some(spoken) = called::during_turn(&said) {
                trace(&format!("turn: {spoken:?}"));
                crate::agent::heard_during_turn(spoken);
            }
        } else if let Some(request) = detector.evaluate(&heard) {
            crate::tray::wake_with(request);
        } else if current.follow_up
            && crate::tray::last_request().is_some_and(|t| t.elapsed() < Duration::from_secs(current.follow_up_seconds as u64))
            && called::is_request(&heard)
            && !detector.only_mentions(&heard)
        {
            // The open window: right after a request the name is optional.
            crate::tray::wake_with(Some(heard));
        }
    }
}

/// Ajustes › Voz › Acionar pela voz.
#[derive(Default)]
pub struct WakeHost {
    initialized: bool,
    settings: Arc<Mutex<Settings>>,
    shown: Option<Settings>,
    listener: Option<Listener>,
    parakeet: bool,
    checked: Option<Instant>,
}

impl WakeHost {
    fn show(&self, b: &mut SignalBridge<'_>, s: &Settings) {
        b.set_i32("wakeOn", i32::from(s.enabled));
        b.set_i32("wakeSens", s.sensitivity.index());
        b.set_i32("wakeFollow", i32::from(s.follow_up));
        b.set_i32("wakeSecs", s.follow_up_seconds);
        b.set_i32("spokenApproval", i32::from(s.spoken_approval));
        b.set_i32("wakeCount", s.phrases.len() as i32);
        for i in 0..MAXIMUM_PHRASES {
            b.set(&format!("wakeP{i}"), s.phrases.get(i).cloned().unwrap_or_default());
        }
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            let s = Settings::load();
            crate::approval::set_spoken(s.spoken_approval);
            self.show(b, &s);
            *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = s.clone();
            self.shown = Some(s);
        }
        let mut s = self.shown.clone().unwrap_or_default();
        s.enabled = b.get_i32("wakeOn") == 1;
        s.sensitivity = Sensitivity::from_index(b.get_i32("wakeSens"));
        s.follow_up = b.get_i32("wakeFollow") == 1;
        s.follow_up_seconds = b.get_i32("wakeSecs").clamp(FOLLOW_UP_RANGE.0, FOLLOW_UP_RANGE.1);
        s.spoken_approval = b.get_i32("spokenApproval") == 1;

        if b.get_i32("wakeAdd") == 1 {
            b.set_i32("wakeAdd", 0);
            let phrase = b.get("wakeNew").unwrap_or_default().to_owned();
            if s.phrases.len() >= MAXIMUM_PHRASES {
                b.set("wakeNote", crate::i18n::tr("A lista já tem 8 frases."));
            } else if let Some(problem) = problem(&phrase, &s.phrases) {
                b.set("wakeNote", crate::i18n::tr(problem));
            } else {
                s.phrases.push(cleaned(&phrase));
                b.set("wakeNew", "");
                b.set("wakeNote", "");
            }
        }
        let remove = b.get_i32("wakeDel");
        if remove > 0 {
            b.set_i32("wakeDel", 0);
            let index = (remove - 1) as usize;
            if index < s.phrases.len() {
                s.phrases.remove(index);
            }
            b.set("wakeNote", "");
        }

        if self.shown.as_ref() != Some(&s) {
            s.save();
            crate::approval::set_spoken(s.spoken_approval);
            self.show(b, &s);
            *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = s.clone();
            self.shown = Some(s.clone());
        }

        // Parakeet may be downloaded while Ajustes is open: looked at again now and then.
        if self.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.checked = Some(Instant::now());
            self.parakeet = crate::voice::parakeet_ready();
        }
        // Also on while a request runs, wake or not, so the person can correct or stop it aloud.
        let should = (s.active() || crate::agent::BUSY.load(Ordering::SeqCst)) && self.parakeet;
        if should != self.listener.is_some() {
            crate::voice::hold_parakeet(should);
            self.listener = should.then(|| Listener::start(self.settings.clone()));
        }
        let state = if !s.enabled {
            ""
        } else if !self.parakeet {
            "Baixe o Parakeet acima para acionar pela voz."
        } else if s.phrases.is_empty() {
            "Adicione uma frase para acionar."
        } else {
            "Ouvindo o nome. O microfone fica ligado neste PC; nada sai dele."
        };
        b.set("wakeState", crate::i18n::tr(state));
        let words = b.get_i32("wordsCount").max(0);
        let wake_y = match words {
            0 => 1110,
            1..=3 => 1150,
            4..=6 => 1190,
            7..=9 => 1230,
            10..=12 => 1270,
            _ => 1310,
        };
        b.set_i32("wakeY", wake_y);
        b.set_i32("voiceStackH", wake_y + if s.enabled { 470 } else { 80 });

        if b.get_i32("screen") == 1 && b.get_i32("tab") == 6 {
            let source = match crate::capture::LAST_SOURCE.load(Ordering::Relaxed) {
                1 => "Última captura: gravação de tela do Windows.",
                2 => "Última captura: método clássico do Windows (GDI), porque a gravação de tela não estava disponível.",
                _ => "Nenhuma captura de tela desde que o app abriu.",
            };
            b.set("captureSource", crate::i18n::tr(source));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detector() -> Detector {
        Detector::new(&["Versailles".into(), "Oi Versailles".into()], Sensitivity::Balanced)
    }

    #[test]
    fn sound_keys() {
        assert_eq!(text::sound_key("versailles"), "vrsls");
        assert_eq!(text::sound_key("versalhes"), "vrsls");
        assert_eq!(text::sound_key("versales"), "vrsls");
        assert_eq!(text::edit_distance("ca", "ac"), 1);
    }

    #[test]
    fn calls_and_mentions() {
        let d = detector();
        assert_eq!(d.evaluate("Versailles, abre o YouTube."), Some(Some("abre o YouTube.".into())));
        assert_eq!(d.evaluate("Versalhes abre a calculadora"), Some(Some("abre a calculadora".into())));
        assert_eq!(d.evaluate("Oi, Versailles."), Some(None));
        assert_eq!(d.evaluate("Versailles"), Some(None));
        assert_eq!(d.evaluate("Ver sailles, que horas são?"), Some(Some("que horas são?".into())));
        assert_eq!(d.evaluate("Versailles, Versailles, pausa a música"), Some(Some("pausa a música".into())));
        assert_eq!(d.evaluate("Versailles recebeu dez milhões de visitantes"), None);
        assert_eq!(d.evaluate("Versailles é lindo"), None);
        assert_eq!(d.evaluate("o time do Versailles ganhou"), None);
        assert_eq!(d.evaluate("Versailles abre às nove"), None);
        assert!(d.only_mentions("Versailles é lindo"));
    }

    #[test]
    fn phrase_heard_as_one_word_or_other_greeting() {
        let d = Detector::new(&["Ei MoonFall".into()], Sensitivity::Balanced);
        assert_eq!(d.evaluate("Aimonfall."), Some(None));
        assert_eq!(d.evaluate("Ai MoonFall, abre o YouTube"), Some(Some("abre o YouTube".into())));
        assert_eq!(d.evaluate("Hey Moon Fall"), Some(None));
        assert_eq!(d.evaluate("Moonlight"), None);
    }

    #[test]
    fn spoken_while_a_request_runs() {
        use called::{during_turn, Spoken};
        assert_eq!(during_turn("Para!"), Some(Spoken::Stop));
        assert_eq!(during_turn("Não, para agora."), Some(Spoken::Stop));
        assert_eq!(during_turn("cancela"), Some(Spoken::Stop));
        assert_eq!(during_turn("Não, é o outro arquivo."), Some(Spoken::Correct("Não, é o outro arquivo.".into())));
        assert_eq!(during_turn("abre no Chrome, não no Edge"), Some(Spoken::Correct("abre no Chrome, não no Edge".into())));
        assert_eq!(during_turn("Mm-hmm."), None);
        assert_eq!(during_turn("I don't know."), None);
        assert_eq!(during_turn("Yeah."), None);
        assert_eq!(during_turn("ok"), None);
    }

    #[test]
    fn strict_takes_only_the_phrase() {
        let d = Detector::new(&["Versailles".into()], Sensitivity::Strict);
        assert_eq!(d.evaluate("Versalhes, abre o Paint"), None);
        assert!(d.evaluate("versailles, abre o Paint").is_some());
    }

    #[test]
    fn phrase_rules() {
        assert!(problem("ok", &[]).is_some());
        assert!(problem("Oi Versailles", &["oi versailles".into()]).is_some());
        assert!(problem("Ei Jarvis", &[]).is_none());
        assert_eq!(sanitized(["  Versailles! ".into(), "versailles".into()]), vec!["Versailles".to_owned()]);
    }

    #[test]
    fn open_window_requests() {
        assert!(called::is_request("abre o bloco de notas"));
        assert!(called::is_request("que horas são"));
        assert!(!called::is_request("hoje eu fui ao mercado"));
        assert!(!called::is_request("legal"));
    }
}
