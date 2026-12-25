//! "Aprovar falando" (off by default): when the safety gate asks "Posso continuar?", the person
//! may answer aloud instead of clicking. A "não" always counts; a "sim" counts only when the PC
//! was playing nothing while it was said, so the voice of a video cannot approve anything.
//! Paying, buying, transferring, bank pages and permanent deletion are always click only.
//! The answer is heard after the question has been read aloud, transcribed on this PC, kept
//! in memory and never logged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static SPOKEN: AtomicBool = AtomicBool::new(false);
static LISTENING: AtomicBool = AtomicBool::new(false);

pub fn set_spoken(on: bool) {
    SPOKEN.store(on, Ordering::SeqCst);
}

/// Whether an answer is being listened for (the name listener steps aside).
pub fn listening() -> bool {
    LISTENING.load(Ordering::SeqCst)
}

/// Money, banks and what cannot be undone: only a click approves them.
pub fn click_only(summary: &str) -> bool {
    let folded = crate::safety::fold(summary);
    const STEMS: [&str; 16] = [
        "pag", "compr", "transfer", "banc", "pix", "boleto", "cartao", "permanente", "definitiv", "pay", "purchase", "buy", "bank", "transfer",
        "permanently", "checkout",
    ];
    folded.split(|c: char| !c.is_alphanumeric()).any(|w| STEMS.iter().any(|s| w.starts_with(s)))
}

/// Some(true) for an approval, Some(false) for a refusal, None for anything else. A refusal
/// anywhere wins: "sim, não, espera" is no.
pub fn classify(heard: &str) -> Option<bool> {
    let words = crate::wake::called::words(heard);
    const NO: [&str; 12] = ["nao", "cancela", "cancelar", "cancele", "para", "pare", "espera", "no", "nope", "cancel", "stop", "wait"];
    if words.iter().any(|w| NO.contains(&w.as_str())) || heard.to_lowercase().contains("nem pensar") {
        return Some(false);
    }
    let words: Vec<&str> = words.iter().map(String::as_str).skip_while(|w| ["ok", "entao", "bom", "e", "hum", "so", "well", "oh"].contains(w)).collect();
    let yes = match words.as_slice() {
        ["sim", ..] | ["pode", ..] | ["confirmo", ..] | ["confirma", ..] | ["confirmar", ..] | ["claro", ..] | ["continua", ..] => true,
        ["yes", ..] | ["yeah", ..] | ["yep", ..] | ["confirm", ..] | ["sure", ..] => true,
        ["go", "ahead", ..] | ["manda", "ver", ..] => true,
        _ => false,
    };
    yes.then_some(true)
}

/// Listening for one answer, until dropped.
pub struct Answer {
    running: Arc<AtomicBool>,
    result: Arc<Mutex<Option<bool>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Answer {
    /// None when spoken answers are off, the action is click only, or Parakeet is missing.
    pub fn listen(summary: &str) -> Option<Self> {
        if !SPOKEN.load(Ordering::SeqCst) || click_only(summary) || !crate::voice::parakeet_ready() {
            return None;
        }
        let running = Arc::new(AtomicBool::new(true));
        let result = Arc::new(Mutex::new(None));
        let (r, out) = (running.clone(), result.clone());
        let thread = std::thread::Builder::new()
            .name("versailles-answer".into())
            .spawn(move || {
                let answer = hear(&r);
                *out.lock().unwrap_or_else(|e| e.into_inner()) = answer;
            })
            .ok()?;
        Some(Self { running, result, thread: Some(thread) })
    }

    pub fn answer(&self) -> Option<bool> {
        *self.result.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        LISTENING.store(false, Ordering::SeqCst);
    }
}

fn hear(running: &AtomicBool) -> Option<bool> {
    // The question is read aloud first; the answer is heard after it.
    std::thread::sleep(Duration::from_millis(400));
    let waited = Instant::now();
    while crate::speech::speaking() && waited.elapsed() < Duration::from_secs(20) {
        if !running.load(Ordering::SeqCst) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    LISTENING.store(true, Ordering::SeqCst);
    crate::voice::warm_parakeet();
    let buffer = Arc::new(Mutex::new(Vec::<i16>::new()));
    let mic = crate::voice::open_mic(crate::voice::mic_options(false), buffer.clone());
    let mut utterances = crate::voice::Utterances::new();
    // Whether the speakers played anything since the last answer began.
    let mut played = false;
    let mut answer = None;
    while running.load(Ordering::SeqCst) && answer.is_none() {
        std::thread::sleep(Duration::from_millis(40));
        if mic.error.lock().ok().and_then(|mut e| e.take()).is_some() {
            break;
        }
        played |= crate::aec::sound_playing().unwrap_or(true);
        let level = mic.level.load(Ordering::Relaxed);
        let Some(utterance) = utterances.feed(level, &buffer, Duration::from_millis(600), Duration::from_secs(6)) else { continue };
        let heard = crate::voice::transcribe_now(&utterance).unwrap_or_default();
        answer = match classify(&heard) {
            Some(false) => Some(false),
            Some(true) if !played => Some(true),
            _ => None,
        };
        played = false;
    }
    drop(mic);
    LISTENING.store(false, Ordering::SeqCst);
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        assert_eq!(classify("Sim."), Some(true));
        assert_eq!(classify("Pode continuar"), Some(true));
        assert_eq!(classify("ok, pode"), Some(true));
        assert_eq!(classify("Yes, go ahead"), Some(true));
        assert_eq!(classify("Não."), Some(false));
        assert_eq!(classify("sim, não, espera"), Some(false));
        assert_eq!(classify("Cancela isso"), Some(false));
        assert_eq!(classify("o que é isso"), None);
    }

    #[test]
    fn money_and_deletion_need_a_click() {
        assert!(click_only("Pagar R$ 120,00 com o cartão"));
        assert!(click_only("Excluir permanentemente 3 arquivos"));
        assert!(click_only("Confirmar a compra no site"));
        assert!(!click_only("Enviar o e-mail para Ana"));
        assert!(!click_only("Clicar em Salvar"));
    }
}
