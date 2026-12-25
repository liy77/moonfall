//! Spoken replies (Ajustes › Voz › Responder com voz, off by default): the agent's answers,
//! questions and refusals are read aloud right away, by Kokoro on this PC when it is chosen and
//! downloaded, otherwise by a natural xAI voice (POST /v1/tts, the person's own xAI key). Never
//! the Windows voice. Audio is played from memory and never written to disk; the text is never
//! logged. A new reply, a dictation or a new request cuts it short.

use mui_runtime::native::SignalBridge;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const TTS_URL: &str = "https://api.x.ai/v1/tts";
const VOICES_URL: &str = "https://api.x.ai/v1/tts/voices";
/// Built-in voices, used until the live list arrives.
const DEFAULT_VOICES: &[&str] = &["eve", "ara", "leo", "rex", "sal"];
const MAX_CHARS: usize = 600;

#[cfg(target_os = "windows")]
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(sound: *const u8, module: isize, flags: u32) -> i32;
}
#[cfg(target_os = "windows")]
const SND_MEMORY: u32 = 0x4;
#[cfg(target_os = "windows")]
const SND_NODEFAULT: u32 = 0x2;
#[cfg(target_os = "windows")]
const SND_SYNC: u32 = 0x0;

fn play_wav(audio: &[u8]) {
    #[cfg(target_os = "windows")]
    unsafe {
        PlaySoundW(audio.as_ptr(), 0, SND_MEMORY | SND_NODEFAULT | SND_SYNC);
    }
    #[cfg(target_os = "macos")]
    {
        let tmp = std::env::temp_dir().join(format!("versailles-tts-{}.wav", std::process::id()));
        if std::fs::write(&tmp, audio).is_ok() {
            let _ = Command::new("afplay").arg(&tmp).status();
            let _ = std::fs::remove_file(&tmp);
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Ok(mut child) = Command::new("aplay").args(["-q", "-"]).stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(audio);
            }
            let _ = child.wait();
        }
    }
}

fn stop_audio() {
    #[cfg(target_os = "windows")]
    unsafe {
        PlaySoundW(std::ptr::null(), 0, 0);
    }
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static VOICE: Mutex<String> = Mutex::new(String::new());
/// Each utterance gets a number; a newer one (or stop) makes an older one stay quiet.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static LOCAL_KOKORO: AtomicBool = AtomicBool::new(false);
/// Replies being made or played: whoever listens waits for them to end.
static SPEAKING: AtomicU32 = AtomicU32::new(0);

/// Whether a reply is on its way to the speakers or playing.
pub fn speaking() -> bool {
    SPEAKING.load(Ordering::SeqCst) > 0
}

fn path() -> std::path::PathBuf {
    crate::tray::data_dir().join("speech.json")
}

fn load() -> (bool, String, bool) {
    let json: serde_json::Value = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let voice = json["voice"].as_str().filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    let local = json["backend"].as_str() == Some("kokoro");
    (json["speak"].as_bool().unwrap_or(false), voice.unwrap_or("eve").to_owned(), local)
}

fn save(speak: bool, voice: &str, local: bool) {
    let backend = if local { "kokoro" } else { "xai" };
    let text = serde_json::json!({ "speak": speak, "voice": voice, "backend": backend }).to_string();
    let _ = std::fs::create_dir_all(crate::tray::data_dir());
    let _ = std::fs::write(path(), text + "\n");
}

fn config_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Runs curl with its whole configuration (key included) on stdin; returns the body and the
/// HTTP status.
fn curl(config: &str, max_time: u32) -> Result<(Vec<u8>, u16), String> {
    let mut command = Command::new("curl.exe");
    command
        .args(["-sS", "--max-time", &max_time.to_string(), "--connect-timeout", "8", "-w", "%{http_code}", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::platform::no_window(&mut command);
    let mut child = command.spawn().map_err(|_| "curl.exe não encontrado neste PC.".to_owned())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let mut out = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_end(&mut out);
    }
    let _ = child.wait();
    if out.len() < 3 {
        return Err("Sem resposta da xAI.".into());
    }
    let status = std::str::from_utf8(&out[out.len() - 3..]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    out.truncate(out.len() - 3);
    Ok((out, status))
}

fn synthesize(key: &str, voice: &str, text: &str) -> Result<Vec<u8>, String> {
    let language = crate::i18n::LANGS.get(crate::i18n::current()).map(|l| l.3).unwrap_or("pt-BR");
    let body = serde_json::json!({
        "text": text,
        "voice_id": voice,
        "language": language,
        "output_format": { "codec": "wav", "sample_rate": 24000 },
    });
    let config = format!(
        "url = {}\nheader = {}\nheader = \"Content-Type: application/json\"\ndata-binary = {}\n",
        config_string(TTS_URL),
        config_string(&format!("Authorization: Bearer {key}")),
        config_string(&body.to_string()),
    );
    let (mut audio, status) = curl(&config, 30)?;
    match status {
        200 if fix_wav(&mut audio) => Ok(audio),
        200 => Err("A xAI mandou um áudio que não sei tocar.".into()),
        401 | 403 => Err("A xAI recusou a chave para voz.".into()),
        429 => Err("A xAI limitou as respostas faladas por agora.".into()),
        s => Err(format!("A voz da xAI falhou (HTTP {s}).")),
    }
}

/// xAI sends a streaming WAV whose header claims an unknown length; Windows would read past
/// the buffer, so the RIFF and data sizes are set to what actually arrived.
fn fix_wav(audio: &mut [u8]) -> bool {
    if audio.len() < 44 || &audio[..4] != b"RIFF" || &audio[8..12] != b"WAVE" {
        return false;
    }
    let mut at = 12;
    while at + 8 <= audio.len() {
        let size = u32::from_le_bytes([audio[at + 4], audio[at + 5], audio[at + 6], audio[at + 7]]) as usize;
        if &audio[at..at + 4] == b"data" {
            let data = (audio.len() - at - 8) & !1;
            audio[at + 4..at + 8].copy_from_slice(&(data as u32).to_le_bytes());
            let riff = (at + 8 + data - 8) as u32;
            audio[4..8].copy_from_slice(&riff.to_le_bytes());
            return data > 0;
        }
        at += 8 + size + (size & 1);
    }
    false
}

/// Stops what is being said, if anything.
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    stop_audio();
}

fn say(text: &str, voice: String, on_error: Option<Arc<Mutex<Option<String>>>>) {
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return;
    }
    let text: String = text.chars().take(MAX_CHARS).collect();
    stop();
    let generation = GENERATION.load(Ordering::SeqCst);
    SPEAKING.fetch_add(1, Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("versailles-speech".into()).spawn(move || {
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                SPEAKING.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _done = Done;
        let Some(key) = crate::providers::xai_key() else {
            if let Some(slot) = on_error {
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some("Para ouvir as respostas, salve sua chave da xAI em Provedores.".into());
            }
            return;
        };
        match synthesize(&key, &voice, &text) {
            Ok(audio) => {
                if GENERATION.load(Ordering::SeqCst) == generation {
                    play_wav(&audio);
                }
            }
            Err(message) => {
                if let Some(slot) = on_error {
                    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
                }
            }
        }
    });
    if spawned.is_err() {
        SPEAKING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Whether the local voice reads this reply: chosen, downloaded, and in a language it reads.
fn local_ready() -> bool {
    LOCAL_KOKORO.load(Ordering::SeqCst) && crate::local_ai::is_kokoro_ready() && crate::kokoro::speaks_language()
}

/// Kokoro on this PC: each sentence plays as soon as it is made while the next one is made.
/// If the model fails, the reply goes to the xAI voice instead.
fn say_local(text: &str, on_error: Option<Arc<Mutex<Option<String>>>>) {
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return;
    }
    let text: String = text.chars().take(MAX_CHARS).collect();
    stop();
    let generation = GENERATION.load(Ordering::SeqCst);
    SPEAKING.fetch_add(1, Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("versailles-kokoro".into()).spawn(move || {
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                SPEAKING.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let done = Done;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let player = std::thread::Builder::new().name("versailles-kokoro-play".into()).spawn(move || {
            let _done = done;
            for audio in rx {
                if GENERATION.load(Ordering::SeqCst) != generation {
                    break;
                }
                play_wav(&audio);
            }
        });
        if player.is_err() {
            return;
        }
        let mut spoke = false;
        for ids in crate::kokoro::chunks(&text) {
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            match crate::kokoro::synthesize(&ids) {
                Ok(samples) => {
                    spoke = true;
                    if tx.send(crate::kokoro::wav(&samples)).is_err() {
                        return;
                    }
                }
                Err(message) => {
                    if !spoke {
                        drop(tx);
                        if crate::providers::xai_key().is_some() {
                            let voice = VOICE.lock().map(|v| v.clone()).unwrap_or_default();
                            say(&text, voice, on_error);
                        } else if let Some(slot) = on_error {
                            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
                        }
                    }
                    return;
                }
            }
        }
    });
    if spawned.is_err() {
        SPEAKING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Loads Kokoro in the background so the first reply needs no wait; once per run.
fn warm_local() {
    static WARMED: AtomicBool = AtomicBool::new(false);
    if crate::local_ai::is_kokoro_ready() && !WARMED.swap(true, Ordering::SeqCst) {
        let _ = std::thread::Builder::new().name("versailles-kokoro-load".into()).spawn(crate::kokoro::warm);
    }
}

/// Reads a reply aloud when the person turned spoken replies on.
pub fn speak(text: &str) {
    if ENABLED.load(Ordering::SeqCst) {
        if local_ready() {
            say_local(text, None);
            return;
        }
        let voice = VOICE.lock().map(|v| v.clone()).unwrap_or_default();
        say(text, voice, None);
    }
}

/// A short "on it" the moment a request starts. Its audio is kept after the first time, so it
/// plays at once with either voice; anything said next interrupts it.
pub fn acknowledge(text: &str) {
    static CACHE: Mutex<Option<(String, Arc<Vec<u8>>)>> = Mutex::new(None);
    if !ENABLED.load(Ordering::SeqCst) {
        return;
    }
    let local = local_ready();
    let voice = VOICE.lock().map(|v| v.clone()).unwrap_or_default();
    let key = format!("{local}|{voice}|{text}");
    stop();
    let generation = GENERATION.load(Ordering::SeqCst);
    let cached = CACHE.lock().ok().and_then(|c| c.as_ref().filter(|(k, _)| *k == key).map(|(_, a)| a.clone()));
    let text = text.to_owned();
    SPEAKING.fetch_add(1, Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("versailles-ack".into()).spawn(move || {
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                SPEAKING.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _done = Done;
        let audio = match cached {
            Some(a) => a,
            None => {
                let made = if local {
                    let samples: Option<Vec<f32>> =
                        crate::kokoro::chunks(&text).iter().map(|ids| crate::kokoro::synthesize(ids).ok()).collect::<Option<Vec<_>>>().map(|v| v.concat());
                    samples.map(|s| crate::kokoro::wav(&s))
                } else {
                    crate::providers::xai_key().and_then(|k| synthesize(&k, &voice, &text).ok())
                };
                let Some(made) = made else { return };
                let made = Arc::new(made);
                if let Ok(mut c) = CACHE.lock() {
                    *c = Some((key, made.clone()));
                }
                made
            }
        };
        if GENERATION.load(Ordering::SeqCst) == generation {
            play_wav(&audio);
        }
    });
    if spawned.is_err() {
        SPEAKING.fetch_sub(1, Ordering::SeqCst);
    }
}

fn label(voice: &str) -> String {
    let mut chars = voice.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[derive(Default)]
pub struct SpeechHost {
    initialized: bool,
    speak: i32,
    backend: i32,
    voices: Vec<String>,
    voice: String,
    fetch: Option<Arc<Mutex<Option<Vec<String>>>>>,
    fetched: bool,
    error: Option<Arc<Mutex<Option<String>>>>,
}

impl SpeechHost {
    /// Publishes the voices the settings list shows (up to eight) and which one is chosen.
    fn publish(&self, b: &mut SignalBridge<'_>) {
        b.set_i32("ttsVoiceCount", self.voices.len().min(8) as i32);
        let at = self.voices.iter().position(|v| *v == self.voice).unwrap_or(0);
        b.set_i32("ttsVoiceIdx", at as i32);
        for i in 0..8 {
            let key = format!("ttsVoice{i}");
            let text = self.voices.get(i).map(|v| label(v)).unwrap_or_default();
            b.set(&key, text);
        }
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            let (speak, voice, local) = load();
            ENABLED.store(speak, Ordering::SeqCst);
            LOCAL_KOKORO.store(local, Ordering::SeqCst);
            *VOICE.lock().unwrap_or_else(|e| e.into_inner()) = voice.clone();
            self.speak = i32::from(speak);
            self.backend = i32::from(local);
            self.voices = DEFAULT_VOICES.iter().map(|v| (*v).to_owned()).collect();
            if !self.voices.contains(&voice) {
                self.voices.insert(0, voice.clone());
            }
            self.voice = voice;
            b.set_i32("speakReplies", self.speak);
            b.set_i32("ttsBackend", self.backend);
            b.set("ttsVoice", label(&self.voice));
            self.publish(b);
            if speak && local {
                warm_local();
            }
        }

        let speak = b.get_i32("speakReplies");
        if speak != self.speak {
            self.speak = speak;
            ENABLED.store(speak == 1, Ordering::SeqCst);
            if speak == 0 {
                stop();
            } else if self.backend == 1 {
                warm_local();
            }
            save(speak == 1, &self.voice, self.backend == 1);
        }

        let backend = b.get_i32("ttsBackend");
        if backend != self.backend {
            self.backend = backend;
            LOCAL_KOKORO.store(backend == 1, Ordering::SeqCst);
            stop();
            if backend == 1 && self.speak == 1 {
                warm_local();
            }
            save(self.speak == 1, &self.voice, backend == 1);
        }

        // The live voice list, once per run, when the voice settings are on screen.
        if !self.fetched && b.get_i32("screen") == 1 && b.get_i32("tab") == 1 && crate::providers::xai_key().is_some() {
            self.fetched = true;
            let slot = Arc::new(Mutex::new(None));
            let out = slot.clone();
            let _ = std::thread::Builder::new().name("versailles-voices".into()).spawn(move || {
                let Some(key) = crate::providers::xai_key() else { return };
                let config = format!("url = {}\nheader = {}\n", config_string(VOICES_URL), config_string(&format!("Authorization: Bearer {key}")));
                let voices = curl(&config, 12).ok().filter(|(_, s)| *s == 200).and_then(|(body, _)| {
                    let json: serde_json::Value = serde_json::from_slice(&body).ok()?;
                    let list: Vec<String> = json["voices"]
                        .as_array()?
                        .iter()
                        .filter_map(|v| v["voice_id"].as_str().map(|s| s.to_ascii_lowercase()))
                        .collect();
                    (!list.is_empty()).then_some(list)
                });
                *out.lock().unwrap_or_else(|e| e.into_inner()) = voices.or(Some(Vec::new()));
            });
            self.fetch = Some(slot);
        }
        if let Some(slot) = &self.fetch {
            match slot.lock().ok().and_then(|mut g| g.take()) {
                Some(list) => {
                    self.fetch = None;
                    if !list.is_empty() {
                        let mut list = list;
                        list.sort();
                        list.dedup();
                        if !list.contains(&self.voice) {
                            list.insert(0, self.voice.clone());
                        }
                        self.voices = list;
                        self.publish(b);
                    }
                }
                None => b.keep_animating(),
            }
        }

        // A voice chosen from the list (1-based index into the voices shown).
        let choose = b.get_i32("ttsChoose");
        if choose > 0 {
            b.set_i32("ttsChoose", 0);
            if let Some(v) = self.voices.get((choose - 1) as usize).cloned() {
                self.voice = v;
                *VOICE.lock().unwrap_or_else(|e| e.into_inner()) = self.voice.clone();
                b.set("ttsVoice", label(&self.voice));
                save(self.speak == 1, &self.voice, self.backend == 1);
                self.publish(b);
            }
        }

        let pick = b.get_i32("ttsPick");
        if pick != 0 {
            b.set_i32("ttsPick", 0);
            let n = self.voices.len().max(1);
            let at = self.voices.iter().position(|v| *v == self.voice).unwrap_or(0);
            let next = if pick == 1 { (at + 1) % n } else { (at + n - 1) % n };
            if let Some(v) = self.voices.get(next) {
                self.voice = v.clone();
                *VOICE.lock().unwrap_or_else(|e| e.into_inner()) = self.voice.clone();
                b.set("ttsVoice", label(&self.voice));
                save(self.speak == 1, &self.voice, self.backend == 1);
            }
        }

        if b.get_i32("ttsTest") != 0 {
            b.set_i32("ttsTest", 0);
            b.set("ttsNote", "");
            let slot = Arc::new(Mutex::new(None));
            self.error = Some(slot.clone());
            if self.backend == 1 {
                if !crate::local_ai::is_kokoro_ready() {
                    b.set("ttsNote", "Baixe o Kokoro em Ajustes › Voz.");
                } else if !crate::kokoro::speaks_language() {
                    b.set("ttsNote", "O Kokoro fala português. Neste idioma, as respostas usam a voz da xAI.");
                } else {
                    b.set("ttsNote", "Kokoro falando neste PC, sem internet.");
                    say_local("Oi! Eu sou a voz local do Versailles. É assim que vou te responder, direto deste computador.", Some(slot));
                }
                return;
            }
            let sample = crate::i18n::tr(format!("Oi! Eu sou a voz {} do Versailles. É assim que vou te responder.", label(&self.voice)));
            say(&sample, self.voice.clone(), Some(slot));
        }
        if let Some(slot) = &self.error {
            if let Some(message) = slot.lock().ok().and_then(|mut g| g.take()) {
                b.set("ttsNote", message);
                self.error = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn labels_and_config_escaping() {
        assert_eq!(super::label("eve"), "Eve");
        assert_eq!(super::config_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn streaming_wav_header_gets_real_sizes() {
        let mut wav = b"RIFF\x23\x00\x00\x80WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\xc0\x5d\x00\x00\x80\xbb\x00\x00\x02\x00\x10\x00data\xff\xff\xff\x7f".to_vec();
        wav.extend([1u8; 100]);
        assert!(super::fix_wav(&mut wav));
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 100);
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len() - 8);
        assert!(!super::fix_wav(&mut b"not a wav file at all, but long enough to check".to_vec()));
    }

    /// Speaks a sentence with the saved xAI key (network, sound).
    #[test]
    #[ignore]
    fn speaks_with_saved_key() {
        let key = crate::providers::xai_key().expect("saved xAI key");
        let audio = super::synthesize(&key, "eve", "Pronto, abri a Calculadora para você.").unwrap();
        assert!(audio.len() > 10_000);
        super::play_wav(&audio);
    }
}
