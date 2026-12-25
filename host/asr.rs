//! Local speech-to-text with Parakeet TDT 0.6B v3 (ONNX export by istupakov), run on the CPU
//! with ONNX Runtime. Three graphs: log-mel preprocessor, Conformer encoder, and the
//! prediction/joint network for greedy TDT decoding. Errors never carry audio or text.
//!
//! The graphs stay loaded between dictations (loading the encoder from disk takes longer than
//! running it) and `warm` loads them while the person is still speaking. After `KEEP_LOADED`
//! without use they are released by a thread that only sleeps, so an idle app costs no CPU.

use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Prediction network state: 2 LSTM layers of 640 units (input_states_1 / input_states_2).
const STATE_LAYERS: usize = 2;
const STATE_SIZE: usize = 640;
/// Symbols the decoder may emit on one encoder frame before it must move on.
const MAX_TOKENS_PER_STEP: usize = 10;
const KEEP_LOADED: Duration = Duration::from_secs(10 * 60);
/// Silence kept around the speech when the quiet ends are trimmed (16 kHz samples).
const MARGIN: usize = 16_000 / 4;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// ONNX Runtime allows one environment per process; it lives as long as the app.
fn environment() -> Result<&'static Environment, String> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::environment::init().with_name("versailles").build().map_err(err))
        .as_ref()
        .map_err(Clone::clone)
}

/// An ONNX session on the shared runtime, for the other local models.
pub(crate) fn session_for(path: &Path, threads: usize) -> Result<Session, String> {
    session(path, threads)
}

fn session(path: &Path, threads: usize) -> Result<Session, String> {
    Session::builder(environment()?)
        .map_err(err)?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(err)?
        .with_intra_threads(threads)
        .map_err(err)?
        .commit_from_file(path)
        .map_err(err)
}

/// vocab.txt lines are "<token> <id>"; "▁" marks a word start and `<blk>` is the blank.
fn load_vocab(path: &Path) -> Result<(Vec<String>, usize), String> {
    let text = fs::read_to_string(path).map_err(err)?;
    let mut tokens: Vec<String> = Vec::new();
    let mut blank = None;
    for line in text.lines() {
        let Some((token, id)) = line.rsplit_once(' ') else { continue };
        let Ok(id) = id.trim().parse::<usize>() else { continue };
        if tokens.len() <= id {
            tokens.resize(id + 1, String::new());
        }
        if token == "<blk>" {
            blank = Some(id);
        }
        tokens[id] = token.replace('\u{2581}', " ");
    }
    if tokens.is_empty() {
        return Err("empty vocabulary".into());
    }
    let blank = blank.unwrap_or(tokens.len() - 1);
    Ok((tokens, blank))
}

struct Models {
    dir: PathBuf,
    vocab: Vec<String>,
    blank: usize,
    pre: Session,
    encoder: Session,
    decoder: Session,
}

impl Models {
    fn load(dir: &Path) -> Result<Self, String> {
        let threads = std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4);
        let (vocab, blank) = load_vocab(&dir.join("vocab.txt"))?;
        Ok(Self {
            dir: dir.to_owned(),
            vocab,
            blank,
            pre: session(&dir.join("nemo128.onnx"), 2)?,
            encoder: session(&dir.join("encoder-model.int8.onnx"), threads)?,
            // One small step per token: extra threads only add hand-off time.
            decoder: session(&dir.join("decoder_joint-model.int8.onnx"), 1)?,
        })
    }
}

struct Cache {
    models: Mutex<(Option<Models>, Instant)>,
    used: Condvar,
}

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| {
        std::thread::Builder::new()
            .name("versailles-asr-release".into())
            .spawn(release_when_unused)
            .ok();
        Cache { models: Mutex::new((None, Instant::now())), used: Condvar::new() }
    })
}

/// "Manter a voz sempre pronta": loads the models now and never releases them while on.
static KEEP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Listening for the name, or for a spoken answer, holds the models too.
static HOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn hold(on: bool, dir: &Path) {
    HOLD.store(on, std::sync::atomic::Ordering::SeqCst);
    if on {
        warm(dir);
    } else {
        cache().used.notify_all();
    }
}

pub fn keep_loaded(on: bool, dir: &Path) {
    KEEP.store(on, std::sync::atomic::Ordering::SeqCst);
    if on {
        warm(dir);
    } else {
        cache().used.notify_all();
    }
}

/// Sleeps until the models have gone `KEEP_LOADED` without use, then frees their memory.
fn release_when_unused() {
    let cache = cache();
    let Ok(mut guard) = cache.models.lock() else { return };
    loop {
        if guard.0.is_none() || KEEP.load(std::sync::atomic::Ordering::SeqCst) || HOLD.load(std::sync::atomic::Ordering::SeqCst) {
            guard = match cache.used.wait(guard) {
                Ok(g) => g,
                Err(_) => return,
            };
            continue;
        }
        let idle = guard.1.elapsed();
        if idle >= KEEP_LOADED {
            guard.0 = None;
            continue;
        }
        guard = match cache.used.wait_timeout(guard, KEEP_LOADED - idle) {
            Ok((g, _)) => g,
            Err(_) => return,
        };
    }
}

fn with_models<T>(dir: &Path, f: impl FnOnce(&mut Models) -> Result<T, String>) -> Result<T, String> {
    let cache = cache();
    let mut guard = cache.models.lock().map_err(|_| "asr cache poisoned".to_owned())?;
    if guard.0.as_ref().is_none_or(|m| m.dir != dir) {
        guard.0 = Some(Models::load(dir)?);
    }
    guard.1 = Instant::now();
    cache.used.notify_all();
    let result = f(guard.0.as_mut().expect("models loaded"));
    guard.1 = Instant::now();
    result
}

/// Loads the models in the background (dictation started); a no-op when already loaded.
pub fn warm(dir: &Path) {
    let dir = dir.to_owned();
    let _ = std::thread::Builder::new().name("versailles-asr-warm".into()).spawn(move || {
        let _ = with_models(&dir, |_| Ok(()));
    });
}

fn argmax(values: &[f32]) -> usize {
    let mut best = 0;
    for (i, v) in values.iter().enumerate() {
        if *v > values[best] {
            best = i;
        }
    }
    best
}

/// The span of `samples` that holds speech, with a short margin; the quiet ends only cost
/// encoder time.
fn speech_span(samples: &[i16]) -> (usize, usize) {
    const FRAME: usize = 320;
    let energy: Vec<f32> = samples
        .chunks(FRAME)
        .map(|c| (c.iter().map(|&s| (s as f32).powi(2)).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let peak = energy.iter().copied().fold(0f32, f32::max);
    let floor = (peak * 0.06).max(120.0);
    let first = energy.iter().position(|&e| e >= floor);
    let last = energy.iter().rposition(|&e| e >= floor);
    match (first, last) {
        (Some(a), Some(z)) => ((a * FRAME).saturating_sub(MARGIN), ((z + 1) * FRAME + MARGIN).min(samples.len())),
        _ => (0, samples.len()),
    }
}

/// Transcribes 16 kHz mono PCM. Returns the recognised text (may be empty).
pub fn transcribe(samples: &[i16], dir: &Path) -> Result<String, String> {
    let (start, end) = speech_span(samples);
    let samples = &samples[start..end];
    if samples.len() < 1_600 {
        return Ok(String::new());
    }
    with_models(dir, |m| run(m, samples))
}

/// What the prediction network has read: its LSTM states and the last piece it was given.
#[derive(Clone)]
struct DecState {
    s1: Vec<f32>,
    s2: Vec<f32>,
    last: i32,
}

/// What the model says at one frame from one state.
struct Answer {
    duration: usize,
    logs: Vec<f32>,
    next: DecState,
}

/// The encoder output of one dictation, frame by frame.
struct Encoded {
    data: Vec<f32>,
    dim: usize,
    total: usize,
}

fn ask(m: &mut Models, enc: &Encoded, t: usize, state: &DecState) -> Result<Answer, String> {
    let frame: Vec<f32> = (0..enc.dim).map(|d| enc.data[d * enc.total + t]).collect();
    let outputs = m
        .decoder
        .run(ort::inputs![
            "encoder_outputs" => Tensor::from_array(([1usize, enc.dim, 1], frame)).map_err(err)?,
            "targets" => Tensor::from_array(([1usize, 1], vec![state.last])).map_err(err)?,
            "target_length" => Tensor::from_array(([1usize], vec![1i32])).map_err(err)?,
            "input_states_1" => Tensor::from_array(([STATE_LAYERS, 1, STATE_SIZE], state.s1.clone())).map_err(err)?,
            "input_states_2" => Tensor::from_array(([STATE_LAYERS, 1, STATE_SIZE], state.s2.clone())).map_err(err)?,
        ])
        .map_err(err)?;
    let (_, logits) = outputs["outputs"].try_extract_tensor::<f32>().map_err(err)?;
    let v = m.vocab.len();
    if logits.len() <= v {
        return Err("unexpected decoder output".into());
    }
    let max = logits[..v].iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let total = logits[..v].iter().map(|l| (l - max).exp()).sum::<f32>().ln() + max;
    let logs = logits[..v].iter().map(|l| l - total).collect();
    let duration = argmax(&logits[v..]);
    let (_, s1) = outputs["output_states_1"].try_extract_tensor::<f32>().map_err(err)?;
    let (_, s2) = outputs["output_states_2"].try_extract_tensor::<f32>().map_err(err)?;
    const STATE: usize = STATE_LAYERS * STATE_SIZE;
    Ok(Answer { duration, logs, next: DecState { s1: s1[..STATE].to_vec(), s2: s2[..STATE].to_vec(), last: state.last } })
}

/// A piece the reading wrote: where, and from which state.
struct Timed {
    id: usize,
    frame: usize,
    start: DecState,
}

/// A decision of the reading: at `frame`, with `written` pieces before it, and its log-probability.
struct Step {
    frame: usize,
    written: usize,
    log: f32,
}

fn run(m: &mut Models, samples: &[i16]) -> Result<String, String> {
    let wave: Vec<f32> = samples.iter().map(|&s| s as f32 / 32_768.0).collect();
    let n = wave.len();

    // 1. Log-mel features [1, 128, T].
    let (feature_shape, features, feature_len) = {
        let outputs = m
            .pre
            .run(ort::inputs![
                "waveforms" => Tensor::from_array(([1usize, n], wave)).map_err(err)?,
                "waveforms_lens" => Tensor::from_array(([1usize], vec![n as i64])).map_err(err)?,
            ])
            .map_err(err)?;
        let (shape, data) = outputs["features"].try_extract_tensor::<f32>().map_err(err)?;
        let shape: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
        let (_, lens) = outputs["features_lens"].try_extract_tensor::<i64>().map_err(err)?;
        (shape, data.to_vec(), lens[0])
    };
    // 2. Encoder output [1, D, T'].
    let (enc, frames) = {
        let outputs = m
            .encoder
            .run(ort::inputs![
                "audio_signal" => Tensor::from_array((feature_shape, features)).map_err(err)?,
                "length" => Tensor::from_array(([1usize], vec![feature_len])).map_err(err)?,
            ])
            .map_err(err)?;
        let (shape, data) = outputs["outputs"].try_extract_tensor::<f32>().map_err(err)?;
        if shape.len() != 3 {
            return Err("unexpected encoder output".into());
        }
        let (dim, total) = (shape[1] as usize, shape[2] as usize);
        let (_, lens) = outputs["encoded_lengths"].try_extract_tensor::<i64>().map_err(err)?;
        let frames = (lens[0].max(0) as usize).min(total);
        (Encoded { data: data.to_vec(), dim, total }, frames)
    };
    // 3. Greedy TDT decoding: each step predicts a token and how many frames to skip.
    let blank = m.blank;
    let mut state = DecState { s1: vec![0f32; STATE_LAYERS * STATE_SIZE], s2: vec![0f32; STATE_LAYERS * STATE_SIZE], last: blank as i32 };
    let mut tokens: Vec<Timed> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    let (mut t, mut emitted) = (0usize, 0usize);
    while t < frames {
        let answer = ask(m, &enc, t, &state)?;
        let token = argmax(&answer.logs);
        steps.push(Step { frame: t, written: tokens.len(), log: answer.logs[token] });
        if token != blank {
            let next = DecState { last: token as i32, ..answer.next };
            tokens.push(Timed { id: token, frame: t, start: std::mem::replace(&mut state, next) });
            emitted += 1;
        }
        if answer.duration > 0 {
            t += answer.duration;
            emitted = 0;
        } else if token == blank || emitted >= MAX_TOKENS_PER_STEP {
            t += 1;
            emitted = 0;
        }
    }
    let words = crate::words::list();
    let ids = if words.is_empty() { tokens.iter().map(|t| t.id).collect() } else { fixer::fix(m, &enc, frames, &tokens, &steps, &words)? };
    let text: String = ids.iter().map(|&i| m.vocab[i].as_str()).collect();
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Puts the person's words where the model heard something else.
///
/// The model takes no list of words, so it is asked afterwards. Where it was unsure of what it
/// wrote and that sounds like a word of the list, the word is scored over the same stretch of
/// audio, already encoded: how likely would the model have been to write it there? It goes in
/// only when that is close to what was written. The limits are the macOS app's (WordsBench): no
/// word that was not said, at the price of leaving some mistakes alone.
mod fixer {
    use super::{ask, Answer, DecState, Encoded, Models, Step, Timed};
    use crate::words::{plain_words, SoundKey};
    use std::collections::HashMap;
    use std::ops::Range;
    use std::rc::Rc;

    /// The model is sure of a word it knows ("Discorda": -0.01), and then nobody asks it again.
    const DOUBT: f32 = -0.25;
    /// How much less likely the word may be than what was written, when they sound 70% the same…
    const GREATEST_LOSS: f32 = 5.0;
    /// …and what each further 100% allows.
    const LOSS_PER_SIMILARITY: f32 = 20.0;
    /// Two words of the list this close for one stretch: nobody knows which, so neither.
    const TIE: f32 = 2.0;
    const LONGEST_STRETCH: usize = 3;
    /// A sentence full of doubts must not cost without end.
    const MOST_CALLS: usize = 32;
    /// Model calls one dictation may spend on the list (a few ms each on the CPU).
    const MOST_ASKS: usize = 400;
    /// Past the last piece, how many frames a longer word may still need.
    const FRAMES_AFTER_THE_END: usize = 10;
    const MOST_DURATION: usize = 8;

    struct Entry {
        words: Vec<String>,
        key: SoundKey,
        /// As the person wrote it, and in small letters, which is how the model writes a name it
        /// does not know.
        spellings: Vec<Vec<usize>>,
        least: f64,
    }

    /// The pieces that write `text`, longest first; None when a letter has no piece.
    fn spell(text: &str, pieces: &HashMap<&str, usize>, longest: usize) -> Option<Vec<usize>> {
        let mut ids = Vec::new();
        for word in text.split_whitespace() {
            let chars: Vec<char> = format!(" {word}").chars().collect();
            let mut at = 0;
            while at < chars.len() {
                let found = (1..=longest.min(chars.len() - at)).rev().find_map(|n| {
                    let piece: String = chars[at..at + n].iter().collect();
                    pieces.get(piece.as_str()).map(|&id| (id, n))
                });
                let (id, n) = found?;
                ids.push(id);
                at += n;
            }
        }
        (!ids.is_empty()).then_some(ids)
    }

    fn entries(vocab: &[String], list: &[String]) -> Vec<Entry> {
        let pieces: HashMap<&str, usize> = vocab
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.is_empty() && !p.starts_with('<'))
            .map(|(i, p)| (p.as_str(), i))
            .collect();
        let longest = pieces.keys().map(|p| p.chars().count()).max().unwrap_or(1);
        list.iter()
            .filter_map(|word| {
                let written = spell(word, &pieces, longest)?;
                let mut spellings = vec![written];
                if let Some(small) = spell(&word.to_lowercase(), &pieces, longest) {
                    if small != spellings[0] {
                        spellings.push(small);
                    }
                }
                let key = SoundKey::new(word);
                let least = 0.6 + 0.2 * (4.0 - key.weight).max(0.0);
                Some(Entry { words: plain_words(word), key, spellings, least })
            })
            .collect()
    }

    fn is_in(entries: &[Entry], heard: &[String]) -> bool {
        entries.iter().any(|e| !e.words.is_empty() && heard.windows(e.words.len()).any(|w| w == e.words.as_slice()))
    }

    /// What the reading of these pieces added up to, with the wait after them.
    fn sum(steps: &[Step], span: &Range<usize>, end: usize) -> f32 {
        steps.iter().filter(|s| span.contains(&s.written) || (s.written == span.end && s.frame < end)).map(|s| s.log).sum()
    }

    /// Answers of the model, kept for one dictation: branches that begin alike share them.
    struct Scorer<'a> {
        m: &'a mut Models,
        enc: &'a Encoded,
        tokens: &'a [Timed],
        answers: HashMap<(usize, Vec<usize>, usize), Rc<Answer>>,
        states: HashMap<(usize, Vec<usize>), DecState>,
        asks: usize,
    }

    impl Scorer<'_> {
        fn answer(&mut self, start: usize, prefix: &[usize], frame: usize) -> Result<Option<Rc<Answer>>, String> {
            let key = (start, prefix.to_vec(), frame);
            if let Some(a) = self.answers.get(&key) {
                return Ok(Some(a.clone()));
            }
            let state = match prefix.split_last() {
                None => self.tokens[start].start.clone(),
                Some((&last, before)) => match self.states.get(&(start, prefix.to_vec())) {
                    Some(s) => s.clone(),
                    None => {
                        let parent = self.answers.iter().find(|((s, p, _), _)| *s == start && p.as_slice() == before);
                        let Some((_, parent)) = parent else { return Ok(None) };
                        let state = DecState { last: last as i32, ..parent.next.clone() };
                        self.states.insert((start, prefix.to_vec()), state.clone());
                        state
                    }
                },
            };
            if self.asks >= MOST_ASKS {
                return Ok(None);
            }
            self.asks += 1;
            let answer = Rc::new(ask(self.m, self.enc, frame, &state)?);
            self.answers.insert(key, answer.clone());
            Ok(Some(answer))
        }

        /// The best log-probability of writing exactly `ids` in these frames, walking them the
        /// way the model does, with its own durations. Walks at or below `floor` are dropped.
        fn score(&mut self, ids: &[usize], start: usize, frames: Range<usize>, floor: f32) -> Result<f32, String> {
            let blank = self.m.blank;
            let span = frames.len();
            let mut best = vec![vec![f32::NEG_INFINITY; ids.len() + 1]; span + MOST_DURATION + 1];
            best[0][0] = 0.0;
            for t in 0..span {
                for written in 0..=ids.len() {
                    if best[t][written] <= floor {
                        continue;
                    }
                    let Some(answer) = self.answer(start, &ids[..written], frames.start + t)? else {
                        return Ok(f32::NEG_INFINITY);
                    };
                    let duration = answer.duration.min(MOST_DURATION);
                    let waited = t + duration.max(1);
                    best[waited][written] = best[waited][written].max(best[t][written] + answer.logs[blank]);
                    if written < ids.len() {
                        let next = best[t][written] + answer.logs[ids[written]];
                        best[t + duration][written + 1] = best[t + duration][written + 1].max(next);
                    }
                }
            }
            let end = best[span..].iter().map(|row| row[ids.len()]).fold(f32::NEG_INFINITY, f32::max);
            Ok(if end > floor { end } else { f32::NEG_INFINITY })
        }
    }

    struct Question {
        span: Range<usize>,
        mark: Vec<usize>,
        frames: Range<usize>,
        was: f32,
        entry: usize,
        bonus: f32,
    }

    struct Candidate {
        span: Range<usize>,
        entry: usize,
        value: f32,
    }

    fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
        a.start < b.end && b.start < a.end
    }

    pub(super) fn fix(
        m: &mut Models,
        enc: &Encoded,
        frame_count: usize,
        tokens: &[Timed],
        steps: &[Step],
        list: &[String],
    ) -> Result<Vec<usize>, String> {
        let plain: Vec<usize> = tokens.iter().map(|t| t.id).collect();
        let list = entries(&m.vocab, list);
        if list.is_empty() || tokens.is_empty() {
            return Ok(plain);
        }
        let piece = |id: usize| m.vocab[id].clone();
        let mut words: Vec<Range<usize>> = Vec::new();
        for (i, t) in tokens.iter().enumerate() {
            match words.last_mut() {
                Some(w) if !piece(t.id).starts_with(' ') => w.end = i + 1,
                _ => words.push(i..i + 1),
            }
        }

        let mut questions: Vec<Question> = Vec::new();
        for first in 0..words.len() {
            for last in first..words.len().min(first + LONGEST_STRETCH) {
                let mut span = words[first].start..words[last].end;
                // A comma or a full stop after the word stays, and counts the same for both.
                while span.len() > 1 && plain_words(&piece(tokens[span.end - 1].id)).is_empty() {
                    span.end -= 1;
                }
                let mark = span.end..words[last].end;
                let begin = steps.iter().find(|s| s.written == span.start).map_or(0, |s| s.frame);
                let end = if mark.end < tokens.len() {
                    tokens[mark.end].frame
                } else {
                    frame_count.min(tokens[mark.end - 1].frame + FRAMES_AFTER_THE_END)
                };
                let before = if mark.is_empty() { end } else { tokens[mark.start].frame };
                if begin >= end || sum(steps, &span, before) >= DOUBT {
                    continue;
                }
                let was = sum(steps, &(span.start..mark.end), end);
                let heard: String = tokens[span.clone()].iter().map(|t| piece(t.id)).collect();
                let heard_words = plain_words(&heard);
                let key = SoundKey::of_words(&heard_words);
                if key.sounds.len() <= 1 || is_in(&list, &heard_words) {
                    continue;
                }
                for (index, entry) in list.iter().enumerate() {
                    let similarity = entry.key.similarity(&key);
                    if similarity >= entry.least {
                        questions.push(Question {
                            span: span.clone(),
                            mark: tokens[mark.clone()].iter().map(|t| t.id).collect(),
                            frames: begin..end,
                            was,
                            entry: index,
                            bonus: LOSS_PER_SIMILARITY * (similarity as f32 - 0.7),
                        });
                    }
                }
            }
        }
        if questions.is_empty() {
            return Ok(plain);
        }

        // The most alike first: once one fits, most of the others over the same audio cannot win
        // or tie, and are not asked.
        questions.sort_by(|a, b| b.bonus.total_cmp(&a.bonus));
        let mut scorer = Scorer { m, enc, tokens, answers: HashMap::new(), states: HashMap::new(), asks: 0 };
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut unheard: Vec<&Question> = Vec::new();
        let mut calls = 0;
        for question in &questions {
            let mut least = -GREATEST_LOSS - TIE;
            for other in candidates.iter().filter(|c| overlaps(&c.span, &question.span)) {
                least = least.max(other.value - TIE);
            }
            let mut best = question.was - question.bonus + least;
            // No text is likelier than certain.
            if best >= 0.0 {
                continue;
            }
            if calls >= MOST_CALLS {
                unheard.push(question);
                continue;
            }
            let mut fits = false;
            for spelling in &list[question.entry].spellings {
                calls += 1;
                let ids: Vec<usize> = spelling.iter().chain(&question.mark).copied().collect();
                let value = scorer.score(&ids, question.span.start, question.frames.clone(), best)?;
                if value > best {
                    best = value;
                    fits = true;
                }
            }
            if fits {
                candidates.push(Candidate { span: question.span.clone(), entry: question.entry, value: best - question.was + question.bonus });
            }
        }

        candidates.sort_by(|a, b| b.value.total_cmp(&a.value));
        let mut chosen: Vec<&Candidate> = Vec::new();
        let mut taken: Vec<Range<usize>> = Vec::new();
        for candidate in candidates.iter().filter(|c| c.value > -GREATEST_LOSS) {
            if taken.iter().any(|t| overlaps(t, &candidate.span)) {
                continue;
            }
            taken.push(candidate.span.clone());
            let tied = candidates.iter().any(|o| {
                o.entry != candidate.entry && overlaps(&o.span, &candidate.span) && o.value > candidate.value - TIE
            }) || unheard.iter().any(|q| {
                q.entry != candidate.entry && overlaps(&q.span, &candidate.span) && q.bonus - q.was > candidate.value - TIE
            });
            if !tied {
                chosen.push(candidate);
            }
        }
        chosen.sort_by(|a, b| b.span.start.cmp(&a.span.start));
        let mut result = plain;
        for candidate in chosen {
            result.splice(candidate.span.clone(), list[candidate.entry].spellings[0].iter().copied());
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn trims_quiet_ends() {
        let mut s = vec![0i16; 16_000];
        s.extend(std::iter::repeat_n(8_000i16, 8_000));
        s.extend(vec![0i16; 16_000]);
        let (a, z) = super::speech_span(&s);
        assert!(a > 8_000 && a < 16_000, "{a}");
        assert!(z > 24_000 && z < 32_000, "{z}");
        assert_eq!(super::speech_span(&[0i16; 4_000]), (0, 4_000));
    }

    /// Run with VERSAILLES_ASR_WAV (16 kHz mono 16-bit) and VERSAILLES_ASR_DIR set.
    #[test]
    #[ignore]
    fn transcribes_wav() {
        let wav = std::fs::read(std::env::var("VERSAILLES_ASR_WAV").unwrap()).unwrap();
        let dir = std::path::PathBuf::from(std::env::var("VERSAILLES_ASR_DIR").unwrap());
        let start = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
        let samples: Vec<i16> =
            wav[start..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let words: Vec<String> =
            std::env::var("VERSAILLES_WORDS").unwrap_or_default().split(',').filter(|w| !w.is_empty()).map(str::to_owned).collect();
        for round in 0..2 {
            crate::words::use_for_test(if round == 0 { Vec::new() } else { words.clone() });
            let t = std::time::Instant::now();
            let text = super::transcribe(&samples, &dir).unwrap();
            println!("ASR round {round} ({} words) in {:?}: {text}", if round == 0 { 0 } else { words.len() }, t.elapsed());
            assert!(!text.is_empty());
        }
    }
}
