//! Kokoro, the local voice (Ajustes › Voz › Kokoro): Portuguese text becomes IPA phonemes by
//! rule, the phonemes become Kokoro's tokens, and the ONNX model makes 24 kHz audio on this PC.
//! Nothing leaves the PC and nothing is written to disk; the text is never logged.

use ort::session::Session;
use ort::value::Tensor;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

pub const SAMPLE_RATE: u32 = 24_000;
/// The model reads at most 510 tokens; sentences are cut well before that.
const CHUNK_TOKENS: usize = 400;
const STYLE: usize = 256;
const VOICE: &str = "pf_dora";

// ------------------------------------------------------------------------------------ phonemes

const STRESSED_MARKS: &str = "áéíóúâêô";
const NASAL_MARKS: &str = "ãõ";

fn is_vowel(c: char) -> bool {
    "aeiouáéíóúâêôãõàü".contains(c)
}

/// Words that never carry stress in speech ("de", "que", "o").
const UNSTRESSED: [&str; 30] = [
    "a", "o", "e", "as", "os", "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas", "um", "uns", "se", "que",
    "me", "te", "lhe", "por", "com", "sem", "pra", "pro", "ao", "à", "mas",
];

/// The vowel groups of a word (letter ranges), with u after q/g before e/i left out as a glide.
fn nuclei(w: &[char]) -> Vec<(usize, usize)> {
    let mut groups = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if is_vowel(w[i]) && !glide_u(w, i) {
            let start = i;
            while i < w.len() && is_vowel(w[i]) && !glide_u(w, i) {
                i += 1;
            }
            groups.push((start, i));
        } else {
            i += 1;
        }
    }
    // Final "ia", "io", "ua" after a consonant are two syllables ("Maria", "rio").
    if let Some(&(s, e)) = groups.last() {
        if e == w.len() || (e + 1 == w.len() && w[e] == 's') {
            if e - s == 2 && "iu".contains(w[s]) && "aeo".contains(w[s + 1]) && s > 0 && !is_vowel(w[s - 1]) {
                groups.pop();
                groups.push((s, s + 1));
                groups.push((s + 1, e));
            }
        }
    }
    groups
}

fn glide_u(w: &[char], i: usize) -> bool {
    (w[i] == 'u' || w[i] == 'ü') && i > 0 && "qg".contains(w[i - 1]) && i + 1 < w.len() && "eiéêí".contains(w[i + 1])
}

/// Which vowel group carries the stress.
fn stressed(w: &[char], groups: &[(usize, usize)]) -> usize {
    let n = groups.len();
    if n <= 1 {
        return 0;
    }
    for marks in [STRESSED_MARKS, NASAL_MARKS] {
        if let Some(g) = groups.iter().position(|&(s, e)| w[s..e].iter().any(|c| marks.contains(*c))) {
            return g;
        }
    }
    let text: String = w.iter().collect();
    let penultimate = ["a", "e", "o", "as", "es", "os", "am", "em", "ens"].iter().any(|end| text.ends_with(end));
    if penultimate { n - 2 } else { n - 1 }
}

/// The main vowel of a group: the first of a, e, o (or the only one).
fn nucleus_of(w: &[char], (s, e): (usize, usize)) -> usize {
    (s..e).find(|&i| "aeoáéóâêôãõà".contains(w[i])).unwrap_or(s)
}

/// One word in IPA as espeak-ng writes Brazilian Portuguese, which Kokoro learned from.
pub fn word(raw: &str) -> String {
    let lower = raw.to_lowercase();
    let w: Vec<char> = lower.chars().filter(|c| c.is_alphabetic()).collect();
    if w.is_empty() {
        return String::new();
    }
    let groups = nuclei(&w);
    let stress_group = stressed(&w, &groups);
    let carries_stress = !(groups.len() == 1 && UNSTRESSED.contains(&lower.as_str()));
    let last_group = groups.len().saturating_sub(1);
    let at = |i: usize| w.get(i).copied().unwrap_or(' ');
    let n = w.len();

    // First the vowels, so consonants can look at the sound that follows.
    let mut vowel_sound: Vec<Option<String>> = vec![None; n];
    for (g, &(s, e)) in groups.iter().enumerate() {
        let main = nucleus_of(&w, (s, e));
        let is_stressed = g == stress_group && carries_stress;
        // A nasal consonant closing the syllable ("campo", "bem") nasalizes it.
        let closes_nasal = matches!(at(e), 'm' | 'n') && !is_vowel(at(e + 1)) && at(e + 1) != 'h';
        // The unstressed last syllable, or the vowel of a word said without stress ("de", "que").
        let after_stress = g == last_group && g > stress_group;
        let final_group = after_stress || !carries_stress;
        let ends_word = e == n || (e + 1 == n && w[e] == 's');
        for i in s..e {
            let c = w[i];
            let glide = i != main;
            let mut sound = match c {
                'á' | 'à' => "a".to_owned(),
                'â' => "ɐ".to_owned(),
                'ã' => "ɐ̃".to_owned(),
                'é' => "ɛ".to_owned(),
                'ê' => "e".to_owned(),
                'í' => "i".to_owned(),
                'ó' => "ɔ".to_owned(),
                'ô' => "o".to_owned(),
                'õ' => "o\u{303}".to_owned(),
                'ú' => "u".to_owned(),
                'i' if glide => "j".to_owned(),
                'u' | 'ü' if glide => "w".to_owned(),
                'o' if glide && i > main => "w".to_owned(),
                'e' if glide && i > main => "j".to_owned(),
                'a' if after_stress && ends_word => "ɐ".to_owned(),
                'a' if is_stressed && matches!(at(e), 'm' | 'n') && is_vowel(at(e + 1)) => "ɐ".to_owned(),
                'e' if final_group && ends_word => "ɪ".to_owned(),
                'o' if final_group && ends_word => "ʊ".to_owned(),
                'e' if !is_stressed && i == 0 && matches!(at(1), 's' | 'x') => "i".to_owned(),
                c => c.to_string(),
            };
            if closes_nasal && i == e - 1 && !sound.contains('\u{303}') {
                sound.push('\u{303}');
            }
            // "ão", "õe", "ãe": the second vowel is a nasal glide.
            if glide && i > main && vowel_sound[main].as_deref().is_some_and(|m| m.contains('\u{303}')) {
                sound.push('\u{303}');
            }
            vowel_sound[i] = Some(sound);
        }
        // Final "em", "am": a nasal diphthong ("bem" bẽj̃, "falam" falɐ̃w̃).
        if e + 1 == n && w[e] == 'm' || (e + 2 == n && w[e] == 'n' && w[e + 1] == 's') {
            let base = match w[e - 1] {
                'e' | 'é' | 'ê' => Some("e\u{303}j\u{303}"),
                'a' | 'â' => Some("ɐ\u{303}w\u{303}"),
                _ => None,
            };
            if let (Some(b), true) = (base, e - s == 1) {
                vowel_sound[e - 1] = Some(b.to_owned());
            }
        }
    }

    let palatal_next = |i: usize| -> bool {
        vowel_sound.get(i + 1).and_then(|v| v.as_deref()).is_some_and(|v| v.starts_with('i') || v.starts_with('ɪ'))
    };
    let voiced = |c: char| "bdgvzjlmnr".contains(c);
    let mut out = String::new();
    let mut onset_at: Vec<usize> = vec![0; n];
    let mut i = 0;
    while i < n {
        let c = w[i];
        onset_at[i] = out.len();
        if let Some(v) = &vowel_sound[i] {
            out.push_str(v);
            i += 1;
            continue;
        }
        let next = at(i + 1);
        let prev = if i > 0 { w[i - 1] } else { ' ' };
        let mut skip = 1;
        let sound: &str = match c {
            'b' => "b",
            'p' => "p",
            'f' => "f",
            'v' => "v",
            'k' => "k",
            'w' => "w",
            'y' => "i",
            'd' if palatal_next(i) => "ʤ",
            'd' => "d",
            't' if palatal_next(i) => "ʧ",
            't' => "t",
            'c' if next == 'h' => {
                skip = 2;
                "ʃ"
            }
            'c' if "eiéêí".contains(next) => "s",
            'c' => "k",
            'ç' => "s",
            'g' if "eiéêí".contains(next) => "ʒ",
            'g' => "ɡ",
            'q' => {
                if at(i + 1) == 'u' && glide_u(&w, i + 1) {
                    skip = 2;
                    "k"
                } else if at(i + 1) == 'u' && is_vowel(at(i + 2)) {
                    skip = 2;
                    "kw"
                } else {
                    "k"
                }
            }
            'h' => "",
            'j' => "ʒ",
            'l' if next == 'h' => {
                skip = 2;
                "ʎ"
            }
            'l' if !is_vowel(next) => "w",
            'l' => "l",
            'n' if next == 'h' => {
                skip = 2;
                "ɲ"
            }
            'm' | 'n' if i > 0 && is_vowel(prev) && !is_vowel(next) => "",
            'm' => "m",
            'n' => "n",
            'r' if next == 'r' => {
                skip = 2;
                "x"
            }
            'r' if i == 0 || "nls".contains(prev) => "x",
            'r' => "ɾ",
            's' if next == 's' => {
                skip = 2;
                "s"
            }
            's' if next == 'c' && "eiéêí".contains(at(i + 2)) => {
                skip = 2;
                "s"
            }
            's' if next == 'h' => {
                skip = 2;
                "ʃ"
            }
            's' if i > 0 && is_vowel(prev) && is_vowel(next) => "z",
            's' if i > 0 && voiced(next) && next != ' ' => "z",
            's' => "s",
            'x' if i + 1 == n => "ks",
            'x' if i == 1 && prev == 'e' && is_vowel(next) => "z",
            'x' => "ʃ",
            'z' if i + 1 == n || !is_vowel(next) => "s",
            'z' => "z",
            _ => "",
        };
        out.push_str(sound);
        for k in 1..skip {
            if i + k < n {
                onset_at[i + k] = out.len();
            }
        }
        i += skip;
    }

    // espeak writes the stress mark right before the stressed vowel.
    if carries_stress {
        if let Some(&(s, _)) = groups.get(stress_group) {
            out.insert(onset_at[s].min(out.len()), 'ˈ');
        }
    }
    out
}

const UNITS: [&str; 20] = [
    "zero", "um", "dois", "três", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez", "onze", "doze", "treze",
    "catorze", "quinze", "dezesseis", "dezessete", "dezoito", "dezenove",
];
const TENS: [&str; 10] = ["", "", "vinte", "trinta", "quarenta", "cinquenta", "sessenta", "setenta", "oitenta", "noventa"];
const HUNDREDS: [&str; 10] =
    ["", "cento", "duzentos", "trezentos", "quatrocentos", "quinhentos", "seiscentos", "setecentos", "oitocentos", "novecentos"];

/// 0 to 999 999 in words ("1500" → "mil e quinhentos").
pub fn number(n: u64) -> String {
    fn below_thousand(n: u64) -> String {
        match n {
            0..=19 => UNITS[n as usize].to_owned(),
            20..=99 => {
                let (t, u) = (n / 10, n % 10);
                if u == 0 { TENS[t as usize].to_owned() } else { format!("{} e {}", TENS[t as usize], UNITS[u as usize]) }
            }
            100 => "cem".to_owned(),
            _ => {
                let (h, rest) = (n / 100, n % 100);
                if rest == 0 { HUNDREDS[h as usize].to_owned() } else { format!("{} e {}", HUNDREDS[h as usize], below_thousand(rest)) }
            }
        }
    }
    if n < 1000 {
        return below_thousand(n);
    }
    if n >= 1_000_000 {
        return n.to_string().chars().map(|d| UNITS[d.to_digit(10).unwrap_or(0) as usize]).collect::<Vec<_>>().join(" ");
    }
    let (th, rest) = (n / 1000, n % 1000);
    let head = if th == 1 { "mil".to_owned() } else { format!("{} mil", below_thousand(th)) };
    match rest {
        0 => head,
        r if r < 100 || r % 100 == 0 => format!("{head} e {}", below_thousand(r)),
        r => format!("{head} {}", below_thousand(r)),
    }
}

/// A sentence in IPA: words with stress marks, punctuation kept as pauses.
pub fn phonemize(text: &str) -> String {
    let mut out = String::new();
    let mut current = String::new();
    let flush = |current: &mut String, out: &mut String| {
        if current.is_empty() {
            return;
        }
        let spoken = if current.chars().all(|c| c.is_ascii_digit()) {
            current.parse::<u64>().map(number).unwrap_or_default()
        } else {
            current.clone()
        };
        for part in spoken.split_whitespace() {
            let ipa = word(part);
            if !ipa.is_empty() {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push_str(&ipa);
            }
        }
        current.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() {
            if !current.is_empty() && (c.is_ascii_digit() != current.chars().last().is_some_and(|l| l.is_ascii_digit())) {
                flush(&mut current, &mut out);
            }
            current.push(c);
            continue;
        }
        flush(&mut current, &mut out);
        let mark = match c {
            ',' | ';' | ':' | '.' | '!' | '?' | '…' => Some(c),
            '—' | '–' => Some(','),
            '\n' => Some('.'),
            _ => None,
        };
        if let Some(m) = mark {
            while out.ends_with(' ') {
                out.pop();
            }
            if !out.is_empty() && !out.ends_with(['.', ',', '!', '?', ';', ':', '…']) {
                out.push(m);
            }
            out.push(' ');
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    flush(&mut current, &mut out);
    out.trim().to_owned()
}

/// Kokoro's token ids for each IPA symbol it knows (from its config.json).
fn token(c: char) -> Option<i64> {
    const VOCAB: &[(char, i64)] = &[
        (';', 1), (':', 2), (',', 3), ('.', 4), ('!', 5), ('?', 6), ('—', 9), ('…', 10), ('"', 11), ('(', 12), (')', 13),
        ('“', 14), ('”', 15), (' ', 16), ('\u{303}', 17), ('ʣ', 18), ('ʥ', 19), ('ʦ', 20), ('ʨ', 21), ('ᵝ', 22), ('ꭧ', 23),
        ('A', 24), ('I', 25), ('O', 31), ('Q', 33), ('S', 35), ('T', 36), ('W', 39), ('Y', 41), ('ᵊ', 42), ('a', 43),
        ('b', 44), ('c', 45), ('d', 46), ('e', 47), ('f', 48), ('h', 50), ('i', 51), ('j', 52), ('k', 53), ('l', 54),
        ('m', 55), ('n', 56), ('o', 57), ('p', 58), ('q', 59), ('r', 60), ('s', 61), ('t', 62), ('u', 63), ('v', 64),
        ('w', 65), ('x', 66), ('y', 67), ('z', 68), ('ɑ', 69), ('ɐ', 70), ('ɒ', 71), ('æ', 72), ('β', 75), ('ɔ', 76),
        ('ɕ', 77), ('ç', 78), ('ɖ', 80), ('ð', 81), ('ʤ', 82), ('ə', 83), ('ɚ', 85), ('ɛ', 86), ('ɜ', 87), ('ɟ', 90),
        ('ɡ', 92), ('ɥ', 99), ('ɨ', 101), ('ɪ', 102), ('ʝ', 103), ('ɯ', 110), ('ɰ', 111), ('ŋ', 112), ('ɳ', 113),
        ('ɲ', 114), ('ɴ', 115), ('ø', 116), ('ɸ', 118), ('θ', 119), ('œ', 120), ('ɹ', 123), ('ɾ', 125), ('ɻ', 126),
        ('ʁ', 128), ('ɽ', 129), ('ʂ', 130), ('ʃ', 131), ('ʈ', 132), ('ʧ', 133), ('ʊ', 135), ('ʋ', 136), ('ʌ', 138),
        ('ɣ', 139), ('ɤ', 140), ('χ', 142), ('ʎ', 143), ('ʒ', 147), ('ʔ', 148), ('ˈ', 156), ('ˌ', 157), ('ː', 158),
        ('ʰ', 162), ('ʲ', 164), ('↓', 169), ('→', 171), ('↗', 172), ('↘', 173), ('ᵻ', 177),
    ];
    // Precomposed nasal vowels become vowel + combining tilde.
    VOCAB.iter().find(|(k, _)| *k == c).map(|(_, v)| *v)
}

pub fn tokens(ipa: &str) -> Vec<i64> {
    use std::iter::once;
    ipa.chars()
        .flat_map(|c| match c {
            'ẽ' => vec!['e', '\u{303}'],
            'ĩ' => vec!['i', '\u{303}'],
            'ũ' => vec!['u', '\u{303}'],
            'õ' => vec!['o', '\u{303}'],
            'ã' => vec!['a', '\u{303}'],
            c => once(c).collect(),
        })
        .filter_map(token)
        .collect()
}

/// Splits a reply into pieces the model reads at once, at sentence and then comma boundaries.
pub fn chunks(text: &str) -> Vec<Vec<i64>> {
    let mut out = Vec::new();
    let mut sentence = String::new();
    for c in text.chars() {
        sentence.push(c);
        if matches!(c, '.' | '!' | '?' | '…' | '\n') {
            push_chunk(&sentence, &mut out);
            sentence.clear();
        }
    }
    push_chunk(&sentence, &mut out);
    out
}

fn push_chunk(sentence: &str, out: &mut Vec<Vec<i64>>) {
    let ids = tokens(&phonemize(sentence));
    if ids.is_empty() {
        return;
    }
    if ids.len() <= CHUNK_TOKENS {
        out.push(ids);
        return;
    }
    // Too long: cut after a comma or a space near the limit.
    let mut rest = ids.as_slice();
    while rest.len() > CHUNK_TOKENS {
        let window = &rest[..CHUNK_TOKENS];
        let cut = window.iter().rposition(|&t| t == 3).or_else(|| window.iter().rposition(|&t| t == 16)).map(|p| p + 1).unwrap_or(CHUNK_TOKENS);
        out.push(rest[..cut].to_vec());
        rest = &rest[cut..];
    }
    if !rest.is_empty() {
        out.push(rest.to_vec());
    }
}

// ---------------------------------------------------------------------------------------- model

/// One voice's styles: 510 rows of 256, picked by the token count.
fn read_voice(path: &Path, name: &str) -> Result<Vec<f32>, String> {
    let data = std::fs::read(path).map_err(|_| "Não consegui ler as vozes do Kokoro.".to_owned())?;
    let wanted = format!("{name}.npy");
    let mut at = 0;
    while at + 30 <= data.len() && data[at..at + 4] == [0x50, 0x4b, 0x03, 0x04] {
        let u16_at = |p: usize| u16::from_le_bytes([data[p], data[p + 1]]) as usize;
        let u32_at = |p: usize| u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) as usize;
        let method = u16_at(at + 8);
        let size = u32_at(at + 18);
        let name_len = u16_at(at + 26);
        let extra = u16_at(at + 28);
        let file = String::from_utf8_lossy(&data[at + 30..at + 30 + name_len]).into_owned();
        let start = at + 30 + name_len + extra;
        // ZIP64 entries keep the real size in the extra field.
        let size = if size == 0xFFFF_FFFF && extra >= 20 {
            u64::from_le_bytes(data[at + 30 + name_len + 4..at + 30 + name_len + 12].try_into().unwrap_or([0; 8])) as usize
        } else {
            size
        };
        if file == wanted {
            if method != 0 {
                return Err("As vozes do Kokoro estão compactadas de um jeito que não sei ler.".into());
            }
            let npy = &data[start..(start + size).min(data.len())];
            if npy.len() < 10 || &npy[..6] != b"\x93NUMPY" {
                return Err("Voz do Kokoro inválida.".into());
            }
            let (header_len, header_start) = if npy[6] == 1 { (u16::from_le_bytes([npy[8], npy[9]]) as usize, 10) } else { (u32_at(start + 8), 12) };
            let body = &npy[header_start + header_len..];
            return Ok(body.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect());
        }
        at = start + size;
    }
    Err(format!("A voz {name} não está no arquivo do Kokoro."))
}

struct Model {
    session: Session,
    voice: Vec<f32>,
    token_name: String,
    speed_int: bool,
}

fn model() -> &'static Mutex<Option<Result<Model, String>>> {
    static MODEL: OnceLock<Mutex<Option<Result<Model, String>>>> = OnceLock::new();
    MODEL.get_or_init(|| Mutex::new(None))
}

fn load(dir: &Path) -> Result<Model, String> {
    let session = crate::asr::session_for(&dir.join("kokoro-v1.0.int8.onnx"), 4)?;
    let token_name = session.inputs().iter().map(|i| i.name().to_owned()).find(|n| n == "tokens" || n == "input_ids").unwrap_or_else(|| "tokens".into());
    let speed_int = session.inputs().iter().any(|i| i.name() == "speed" && format!("{:?}", i.dtype()).contains("Int32"));
    let voice = read_voice(&dir.join("voices-v1.0.bin"), VOICE)?;
    if voice.len() < STYLE * 2 {
        return Err("Voz do Kokoro incompleta.".into());
    }
    Ok(Model { session, voice, token_name, speed_int })
}

/// Loads the model once, ahead of the first reply.
pub fn warm() {
    let _ = with_model(|_| Ok(()));
}

fn with_model<T>(f: impl FnOnce(&mut Model) -> Result<T, String>) -> Result<T, String> {
    let mut guard = model().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(load(&crate::local_ai::kokoro_dir()));
    }
    match guard.as_mut() {
        Some(Ok(m)) => f(m),
        Some(Err(e)) => Err(e.clone()),
        None => Err("Kokoro indisponível.".into()),
    }
}

/// Audio samples for one chunk of tokens.
pub fn synthesize(ids: &[i64]) -> Result<Vec<f32>, String> {
    let err = |e: ort::Error| e.to_string();
    with_model(|m| {
        let rows = m.voice.len() / STYLE;
        let row = ids.len().min(rows - 1);
        let style = m.voice[row * STYLE..(row + 1) * STYLE].to_vec();
        let mut padded = Vec::with_capacity(ids.len() + 2);
        padded.push(0i64);
        padded.extend_from_slice(ids);
        padded.push(0);
        let tokens = Tensor::from_array(([1usize, padded.len()], padded)).map_err(err)?;
        let style = Tensor::from_array(([1usize, STYLE], style)).map_err(err)?;
        let outputs = if m.speed_int {
            let speed = Tensor::from_array(([1usize], vec![1i32])).map_err(err)?;
            m.session.run(ort::inputs![m.token_name.as_str() => tokens, "style" => style, "speed" => speed]).map_err(err)?
        } else {
            let speed = Tensor::from_array(([1usize], vec![1.0f32])).map_err(err)?;
            m.session.run(ort::inputs![m.token_name.as_str() => tokens, "style" => style, "speed" => speed]).map_err(err)?
        };
        let (_, audio) = outputs[0].try_extract_tensor::<f32>().map_err(err)?;
        Ok(audio.to_vec())
    })
}

/// 16-bit mono WAV in memory, for PlaySound.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Whether this language is read by the local voice (Portuguese, both variants).
pub fn speaks_language() -> bool {
    crate::i18n::current() <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brazilian_portuguese_by_rule() {
        assert_eq!(word("casa"), "kˈazɐ");
        assert_eq!(word("você"), "vosˈe");
        assert_eq!(word("leite"), "lˈejʧɪ");
        assert_eq!(word("cidade"), "sidˈaʤɪ");
        assert_eq!(word("coração"), "koɾasˈɐ\u{303}w\u{303}");
        assert_eq!(word("carro"), "kˈaxʊ");
        assert_eq!(word("Brasil"), "bɾazˈiw");
        assert_eq!(word("trabalho"), "tɾabˈaʎʊ");
        assert_eq!(word("bem"), "bˈe\u{303}j\u{303}");
        assert_eq!(word("de"), "ʤɪ");
        assert_eq!(word("que"), "kɪ");
        assert_eq!(word("Maria"), "maɾˈiɐ");
        assert_eq!(number(1500), "mil e quinhentos");
        assert_eq!(number(42), "quarenta e dois");
        assert_eq!(phonemize("Pronto, abri a Calculadora."), "pɾˈo\u{303}tʊ, abɾˈi a kawkuladˈoɾɐ.");
    }

    #[test]
    fn every_symbol_is_a_token() {
        let ipa = phonemize("Olá! Abri o navegador e a calculadora para você, são 15 horas. Coração, trabalho, nhoque.");
        let ids = tokens(&ipa);
        let kept: usize = ipa.chars().map(|c| if matches!(c, 'ẽ' | 'ĩ' | 'ũ' | 'õ' | 'ã') { 2 } else { 1 }).sum();
        assert_eq!(ids.len(), kept, "{ipa}");
    }

    /// Kokoro speaks, Parakeet listens: most words must come back (needs both models).
    #[test]
    #[ignore]
    fn parakeet_understands_kokoro() {
        let sentences = [
            "Pronto, abri a calculadora para você.",
            "A reunião mudou para as três horas da tarde.",
            "Enviei a mensagem no WhatsApp da Ana.",
            "Não consegui encontrar esse arquivo no computador.",
        ];
        let mut heard_total = 0;
        let mut words_total = 0;
        for sentence in sentences {
            let mut audio = Vec::new();
            for ids in chunks(sentence) {
                audio.extend(synthesize(&ids).unwrap());
            }
            // 24 kHz → 16 kHz, then a short silence on both sides as a microphone would give.
            let mut pcm: Vec<i16> = vec![0; 3200];
            let mut t = 0.0f32;
            while (t as usize) + 1 < audio.len() {
                let (i, f) = (t as usize, t.fract());
                let v = audio[i] * (1.0 - f) + audio[i + 1] * f;
                pcm.push((v.clamp(-1.0, 1.0) * 30000.0) as i16);
                t += 1.5;
            }
            pcm.extend(std::iter::repeat(0).take(3200));
            let heard = crate::voice::transcribe_now(&pcm).unwrap();
            let norm = |s: &str| crate::safety::fold(s).chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>();
            let said = norm(sentence);
            let got = norm(&heard);
            let words: Vec<&str> = said.split_whitespace().collect();
            let hits = words.iter().filter(|w| got.split_whitespace().any(|g| g == **w)).count();
            println!("said: {sentence}\nheard: {heard}\n{hits}/{} words", words.len());
            heard_total += hits;
            words_total += words.len();
        }
        assert!(heard_total * 10 >= words_total * 7, "{heard_total}/{words_total}");
    }

    /// Speaks with the downloaded model (needs Kokoro in Ajustes › Voz).
    #[test]
    #[ignore]
    fn speaks_locally() {
        let started = std::time::Instant::now();
        let parts = chunks("Pronto! Abri a Calculadora para você. Quer que eu faça mais alguma coisa?");
        let mut all = Vec::new();
        for (i, ids) in parts.iter().enumerate() {
            let audio = synthesize(ids).unwrap();
            println!("chunk {i}: {} tokens → {:.2}s audio at {:?}", ids.len(), audio.len() as f32 / SAMPLE_RATE as f32, started.elapsed());
            all.extend(audio);
        }
        assert!(all.len() > SAMPLE_RATE as usize);
        let audio = wav(&all);
        std::fs::write(std::env::temp_dir().join("kokoro_test.wav"), &audio).unwrap();
    }
}
