use mui_runtime::native::SignalBridge;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

// --- Windows Multimedia (winmm.dll) microphone capture ---

const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
const WAVE_FORMAT_PCM: u16 = 1;
const WHDR_DONE: u32 = 0x0000_0001;
const MMSYSERR_NOERROR: u32 = 0;

#[repr(C)]
struct WaveFormatEx {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WaveHdr {
    data: *mut u8,
    buffer_length: u32,
    bytes_recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut WaveHdr,
    reserved: usize,
}

#[cfg(target_os = "windows")]
#[link(name = "winmm")]
extern "system" {
    fn waveInOpen(
        phwi: *mut *mut c_void,
        device_id: u32,
        pwfx: *const WaveFormatEx,
        callback: usize,
        instance: usize,
        fdw_open: u32,
    ) -> u32;
    fn waveInPrepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInUnprepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInAddBuffer(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInStart(hwi: *mut c_void) -> u32;
    fn waveInStop(hwi: *mut c_void) -> u32;
    fn waveInReset(hwi: *mut c_void) -> u32;
    fn waveInClose(hwi: *mut c_void) -> u32;
    fn waveInGetNumDevs() -> u32;
    fn waveInGetDevCapsW(device_id: usize, caps: *mut WaveInCapsW, size: u32) -> u32;
}

#[repr(C)]
struct WaveInCapsW {
    mid: u16,
    pid: u16,
    driver_version: u32,
    pname: [u16; 32],
    formats: u32,
    channels: u16,
    reserved: u16,
}

const DEFAULT_MIC: &str = "Padrão do Windows";

/// Capture devices in waveIn order. Index 0 of the result is the system default.
#[cfg(target_os = "windows")]
fn list_microphones() -> Vec<String> {
    let mut names = vec![DEFAULT_MIC.to_owned()];
    let count = unsafe { waveInGetNumDevs() };
    for id in 0..count {
        let mut caps = WaveInCapsW {
            mid: 0,
            pid: 0,
            driver_version: 0,
            pname: [0; 32],
            formats: 0,
            channels: 0,
            reserved: 0,
        };
        let ok = unsafe {
            waveInGetDevCapsW(id as usize, &mut caps, std::mem::size_of::<WaveInCapsW>() as u32)
        };
        if ok == MMSYSERR_NOERROR {
            let len = caps.pname.iter().position(|&c| c == 0).unwrap_or(caps.pname.len());
            names.push(String::from_utf16_lossy(&caps.pname[..len]));
        } else {
            names.push(format!("Microfone {}", id + 1));
        }
    }
    names
}

#[cfg(not(target_os = "windows"))]
fn list_microphones() -> Vec<String> {
    vec![DEFAULT_MIC.to_owned()]
}

pub(crate) struct MicMonitor {
    running: Arc<AtomicBool>,
    pub(crate) level: Arc<AtomicI32>,
    pub(crate) error: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

/// How a microphone is opened: through Windows' echo canceller, which also takes out the music
/// the PC plays, or as it is; and with noise suppression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct MicOptions {
    pub(crate) cancel_echo: bool,
    pub(crate) reduce_noise: bool,
}

static MIC_CHOICE: Mutex<Option<String>> = Mutex::new(None);
static ECHO: AtomicBool = AtomicBool::new(true);
static MUSIC: AtomicBool = AtomicBool::new(true);
static NOISE: AtomicBool = AtomicBool::new(false);

/// The options for a request's microphone (echo cancelling) or for the one that waits for the
/// name (music filter).
pub(crate) fn mic_options(waiting_for_name: bool) -> MicOptions {
    let cancel_echo = if waiting_for_name { MUSIC.load(Ordering::Relaxed) } else { ECHO.load(Ordering::Relaxed) };
    MicOptions { cancel_echo, reduce_noise: NOISE.load(Ordering::Relaxed) }
}

/// Opens the chosen microphone; the samples go to `capture`, in memory only.
pub(crate) fn open_mic(options: MicOptions, capture: Arc<Mutex<Vec<i16>>>) -> MicMonitor {
    let name = MIC_CHOICE.lock().ok().and_then(|n| n.clone());
    let choice = name.as_ref().and_then(|n| list_microphones().iter().position(|m| m == n)).unwrap_or(0);
    MicMonitor::start(choice, Some(capture), options)
}

pub(crate) fn parakeet_ready() -> bool {
    is_parakeet_ready(&parakeet_dir())
}

/// Transcribes in this thread, with the person's own words put where the model was unsure.
pub(crate) fn transcribe_now(samples: &[i16]) -> Result<String, String> {
    transcribe(samples, &parakeet_dir())
}

/// Starts loading Parakeet now, for an answer about to be heard.
pub(crate) fn warm_parakeet() {
    #[cfg(feature = "versailles-asr")]
    crate::asr::warm(&parakeet_dir());
}

/// Keeps Parakeet loaded while the name is listened for.
pub(crate) fn hold_parakeet(on: bool) {
    #[cfg(feature = "versailles-asr")]
    crate::asr::hold(on, &parakeet_dir());
    #[cfg(not(feature = "versailles-asr"))]
    let _ = on;
}

/// Whether a live transcript stops where a sentence cannot end ("abre o X no", "manda pra").
pub(crate) fn sounds_unfinished(text: &str) -> bool {
    const OPEN_ENDINGS: &[&str] = &[
        "no", "na", "nos", "nas", "o", "a", "os", "as", "de", "do", "da", "dos", "das", "em", "e", "pra", "pro", "para", "com", "um", "uma",
        "que", "ou", "pelo", "pela", "por", "meu", "minha", "seu", "sua", "mas", "se", "the", "to", "in", "on", "of", "and", "my", "with", "for", "at",
    ];
    let text = text.trim();
    if text.ends_with(',') {
        return true;
    }
    let last = text.trim_end_matches(|c: char| !c.is_alphanumeric()).rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
    OPEN_ENDINGS.contains(&crate::safety::fold(last).as_str())
}

/// Cuts what a microphone records into utterances by its level: one starts when the voice rises
/// and ends after a pause. Shared by the name listener and the spoken answer.
pub(crate) struct Utterances {
    started: Option<usize>,
    quiet_since: Option<Instant>,
}

impl Utterances {
    pub(crate) fn new() -> Self {
        Self { started: None, quiet_since: None }
    }

    /// Feeds the meter level and how many samples `buffer` holds; returns a finished utterance.
    /// Keeps the buffer short while nobody speaks.
    pub(crate) fn feed(&mut self, level: i32, buffer: &Mutex<Vec<i16>>, pause: Duration, longest: Duration) -> Option<Vec<i16>> {
        self.feed_at(level, buffer, pause, longest, SPEECH_LEVEL, QUIET_LEVEL)
    }

    /// `feed` with the levels that count as talking and as quiet chosen by the caller.
    pub(crate) fn feed_at(
        &mut self,
        level: i32,
        buffer: &Mutex<Vec<i16>>,
        pause: Duration,
        longest: Duration,
        speech: i32,
        quiet: i32,
    ) -> Option<Vec<i16>> {
        let mut samples = buffer.lock().ok()?;
        let now = Instant::now();
        const LEAD: usize = 16_000 * 3 / 10;
        match self.started {
            None if level >= speech => {
                self.started = Some(samples.len().saturating_sub(LEAD));
                self.quiet_since = None;
            }
            None => {
                if samples.len() > LEAD * 2 {
                    let cut = samples.len() - LEAD;
                    samples.drain(..cut);
                }
            }
            Some(start) => {
                if level >= speech {
                    self.quiet_since = None;
                } else if level <= quiet && self.quiet_since.is_none() {
                    self.quiet_since = Some(now);
                }
                let paused = self.quiet_since.is_some_and(|q| now - q >= pause);
                let long = samples.len() - start >= (longest.as_millis() as usize) * 16;
                if paused || long {
                    let utterance = samples[start..].to_vec();
                    samples.clear();
                    self.started = None;
                    self.quiet_since = None;
                    return (utterance.len() >= 16_000 * 3 / 10).then_some(utterance);
                }
            }
        }
        None
    }

    pub(crate) fn reset(&mut self) {
        self.started = None;
        self.quiet_since = None;
    }
}

impl MicMonitor {
    /// `choice` 0 is the Windows default; `k` opens waveIn device `k - 1`.
    /// With `capture`, the 16 kHz mono samples are kept in memory (never written to disk).
    fn start(choice: usize, capture: Option<Arc<Mutex<Vec<i16>>>>, options: MicOptions) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let level = Arc::new(AtomicI32::new(0));
        let error = Arc::new(Mutex::new(None));
        let r = running.clone();
        let l = level.clone();
        let e = error.clone();
        let device = if choice == 0 { WAVE_MAPPER } else { (choice - 1) as u32 };
        let name = (choice > 0).then(|| list_microphones().get(choice).cloned()).flatten();
        let thread = thread::spawn(move || {
            if options.cancel_echo {
                let mut meter = Meter::default();
                let mut on_audio = |samples: &[i16]| {
                    if let Some(c) = &capture {
                        if let Ok(mut s) = c.lock() {
                            s.extend_from_slice(samples);
                        }
                    }
                    l.store(meter.update(samples), Ordering::Relaxed);
                };
                let mut started = false;
                while r.load(Ordering::Relaxed) && crate::aec::run(name.as_deref(), options.reduce_noise, &r, &mut on_audio).is_ok() {
                    started = true;
                }
                if started || !r.load(Ordering::Relaxed) {
                    l.store(0, Ordering::Relaxed);
                    return;
                }
            }
            mic_loop(device, r, l, e, capture)
        });
        Self {
            running,
            level,
            error,
            thread: Some(thread),
        }
    }

    fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.level.store(0, Ordering::Relaxed);
    }
}

impl Drop for MicMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(target_os = "windows")]
fn mic_loop(
    device: u32,
    running: Arc<AtomicBool>,
    level: Arc<AtomicI32>,
    error: Arc<Mutex<Option<String>>>,
    capture: Option<Arc<Mutex<Vec<i16>>>>,
) {
    let fmt = WaveFormatEx {
        format_tag: WAVE_FORMAT_PCM,
        channels: 1,
        samples_per_sec: 16_000,
        avg_bytes_per_sec: 32_000,
        block_align: 2,
        bits_per_sample: 16,
        cb_size: 0,
    };
    let mut handle: *mut c_void = std::ptr::null_mut();
    let res = unsafe { waveInOpen(&mut handle, device, &fmt, 0, 0, 0) };
    if res != MMSYSERR_NOERROR || handle.is_null() {
        let msg = if res == 2 {
            "Nenhum microfone encontrado neste PC."
        } else {
            "Não foi possível abrir o microfone. Verifique as Configurações do Windows."
        };
        if let Ok(mut guard) = error.lock() {
            *guard = Some(msg.to_owned());
        }
        running.store(false, Ordering::SeqCst);
        return;
    }

    // Two 60ms buffers at 16kHz mono 16-bit PCM = 1920 bytes each.
    let mut bufs = [vec![0u8; 1920], vec![0u8; 1920]];
    let mut hdrs = [
        WaveHdr {
            data: bufs[0].as_mut_ptr(),
            buffer_length: bufs[0].len() as u32,
            bytes_recorded: 0,
            user: 0,
            flags: 0,
            loops: 0,
            next: std::ptr::null_mut(),
            reserved: 0,
        },
        WaveHdr {
            data: bufs[1].as_mut_ptr(),
            buffer_length: bufs[1].len() as u32,
            bytes_recorded: 0,
            user: 0,
            flags: 0,
            loops: 0,
            next: std::ptr::null_mut(),
            reserved: 0,
        },
    ];
    let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
    unsafe {
        for h in &mut hdrs {
            waveInPrepareHeader(handle, h, hdr_size);
            waveInAddBuffer(handle, h, hdr_size);
        }
        waveInStart(handle);
    }

    let mut meter = Meter::default();
    let mut block: Vec<i16> = Vec::with_capacity(960);
    while running.load(Ordering::Relaxed) {
        let mut got = false;
        for (i, h) in hdrs.iter_mut().enumerate() {
            if (h.flags & WHDR_DONE) != 0 {
                got = true;
                let n = (h.bytes_recorded as usize).min(bufs[i].len()) & !1;
                block.clear();
                block.extend(bufs[i][..n].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])));
                if let Some(samples) = &capture {
                    if let Ok(mut s) = samples.lock() {
                        s.extend_from_slice(&block);
                    }
                }
                level.store(meter.update(&block), Ordering::Relaxed);
                h.flags &= !WHDR_DONE;
                h.bytes_recorded = 0;
                unsafe {
                    waveInAddBuffer(handle, h, hdr_size);
                }
            }
        }
        if !got {
            thread::sleep(Duration::from_millis(12));
        }
    }

    unsafe {
        waveInStop(handle);
        waveInReset(handle);
        for h in &mut hdrs {
            waveInUnprepareHeader(handle, h, hdr_size);
        }
        waveInClose(handle);
    }
    level.store(0, Ordering::Relaxed);
}

#[cfg(not(target_os = "windows"))]
fn mic_loop(
    _device: u32,
    running: Arc<AtomicBool>,
    _level: Arc<AtomicI32>,
    error: Arc<Mutex<Option<String>>>,
    _capture: Option<Arc<Mutex<Vec<i16>>>>,
) {
    if let Ok(mut g) = error.lock() {
        *g = Some("Captura de microfone ainda em implementação neste sistema.".into());
    }
    running.store(false, Ordering::Relaxed);
}

/// The 0..100 level the meter and the pause detection read, smoothed: up fast, down slower.
#[derive(Default)]
struct Meter {
    smooth: f32,
}

impl Meter {
    fn update(&mut self, samples: &[i16]) -> i32 {
        if samples.is_empty() {
            return self.smooth.round() as i32;
        }
        let sum: f64 = samples.iter().map(|&s| (s as f64 / 32768.0).powi(2)).sum();
        let rms = (sum / samples.len() as f64).sqrt() as f32;
        let db = if rms > 1e-6 { 20.0 * rms.log10() } else { -90.0 };
        let target = ((db + 55.0) / 49.0 * 100.0).clamp(0.0, 100.0);
        self.smooth = if target > self.smooth { self.smooth * 0.35 + target * 0.65 } else { self.smooth * 0.72 + target * 0.28 };
        self.smooth.round() as i32
    }
}

// --- Parakeet ONNX model download / removal ---

// v3 is the multilingual Parakeet (Portuguese included), the same family as the macOS app.
const PARAKEET_BASE_URL: &str =
    "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main";
const PARAKEET_FILES: &[(&str, u64)] = &[
    ("vocab.txt", 94_000),
    ("nemo128.onnx", 140_000),
    ("decoder_joint-model.int8.onnx", 23_600_000),
    ("encoder-model.int8.onnx", 636_400_000),
];
const PARAKEET_EST_TOTAL: u64 = 660_200_000;
const PARAKEET_V2_DIR: &str = "parakeet-tdt-0.6b-v2-onnx";

fn app_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("MoonFall")
}

fn parakeet_dir() -> PathBuf {
    app_data_dir().join("models").join("parakeet-tdt-0.6b-v3-onnx")
}

#[cfg(feature = "versailles-asr")]
fn transcribe(samples: &[i16], dir: &Path) -> Result<String, String> {
    crate::asr::transcribe(samples, dir)
}

#[cfg(not(feature = "versailles-asr"))]
fn transcribe(_: &[i16], _: &Path) -> Result<String, String> {
    Err("Transcrição indisponível nesta versão.".into())
}

fn spawn_transcription(audio: Vec<i16>) -> Arc<Mutex<Option<Result<String, String>>>> {
    let slot = Arc::new(Mutex::new(None));
    let out = slot.clone();
    thread::spawn(move || {
        let result = transcribe(&audio, &parakeet_dir());
        if let Ok(mut g) = out.lock() {
            *g = Some(result);
        }
    });
    slot
}

fn is_parakeet_ready(dir: &Path) -> bool {
    PARAKEET_FILES
        .iter()
        .all(|(name, _)| fs::metadata(dir.join(name)).map(|m| m.len() > 0).unwrap_or(false))
}

struct DownloadState {
    progress: AtomicI32,
    done: AtomicBool,
    failed: AtomicBool,
    cancelled: AtomicBool,
    status: Mutex<String>,
    child: Mutex<Option<Child>>,
}

struct ParakeetDownloader {
    state: Arc<DownloadState>,
    thread: Option<JoinHandle<()>>,
}

impl ParakeetDownloader {
    fn start(dir: PathBuf) -> Self {
        let state = Arc::new(DownloadState {
            progress: AtomicI32::new(0),
            done: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            status: Mutex::new("Conectando…".into()),
            child: Mutex::new(None),
        });
        let st = state.clone();
        let thread = thread::spawn(move || download_parakeet(dir, st));
        Self {
            state,
            thread: Some(thread),
        }
    }

    fn cancel(&mut self) {
        self.state.cancelled.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.state.child.lock() {
            if let Some(child) = guard.as_mut() {
                let _ = child.kill();
            }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for ParakeetDownloader {
    fn drop(&mut self) {
        if !self.state.done.load(Ordering::Relaxed) {
            self.cancel();
        }
    }
}

fn download_parakeet(dir: PathBuf, st: Arc<DownloadState>) {
    if fs::create_dir_all(&dir).is_err() {
        set_status(&st.status, "Não foi possível criar a pasta do modelo.");
        st.failed.store(true, Ordering::SeqCst);
        st.done.store(true, Ordering::SeqCst);
        return;
    }

    let mut completed_bytes: u64 = 0;
    for &(name, _) in PARAKEET_FILES {
        if st.cancelled.load(Ordering::SeqCst) {
            cleanup_parts(&dir);
            st.done.store(true, Ordering::SeqCst);
            return;
        }
        let dest = dir.join(name);
        if let Ok(m) = fs::metadata(&dest) {
            if m.len() > 0 {
                completed_bytes += m.len();
                continue;
            }
        }
        let part = dir.join(format!("{name}.part"));
        let _ = fs::remove_file(&part);
        let url = format!("{PARAKEET_BASE_URL}/{name}");
        let child = Command::new("curl.exe")
            .args(["-sSL", "--fail", "-o"])
            .arg(&part)
            .arg(&url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(child) = child else {
            set_status(&st.status, "curl.exe não encontrado neste PC.");
            st.failed.store(true, Ordering::SeqCst);
            st.done.store(true, Ordering::SeqCst);
            return;
        };
        if let Ok(mut guard) = st.child.lock() {
            *guard = Some(child);
        }

        loop {
            if st.cancelled.load(Ordering::SeqCst) {
                if let Ok(mut guard) = st.child.lock() {
                    if let Some(c) = guard.as_mut() {
                        let _ = c.kill();
                    }
                    *guard = None;
                }
                cleanup_parts(&dir);
                st.done.store(true, Ordering::SeqCst);
                return;
            }
            let current = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let total = completed_bytes + current;
            let pct = ((total as f64 / PARAKEET_EST_TOTAL as f64) * 100.0).clamp(0.0, 99.0) as i32;
            st.progress.store(pct, Ordering::Relaxed);
            let mb = total / (1024 * 1024);
            let total_mb = PARAKEET_EST_TOTAL / (1024 * 1024);
            set_status(&st.status, &format!("Baixando… {mb} MB / {total_mb} MB"));

            let finished = if let Ok(mut guard) = st.child.lock() {
                if let Some(c) = guard.as_mut() {
                    match c.try_wait() {
                        Ok(Some(status)) => {
                            *guard = None;
                            Some(status.success())
                        }
                        Ok(None) => None,
                        Err(_) => {
                            *guard = None;
                            Some(false)
                        }
                    }
                } else {
                    Some(false)
                }
            } else {
                Some(false)
            };

            match finished {
                Some(true) => {
                    let size = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                    if size == 0 || fs::rename(&part, &dest).is_err() {
                        cleanup_parts(&dir);
                        set_status(&st.status, "Falha ao salvar o arquivo do modelo.");
                        st.failed.store(true, Ordering::SeqCst);
                        st.done.store(true, Ordering::SeqCst);
                        return;
                    }
                    completed_bytes += size;
                    break;
                }
                Some(false) => {
                    cleanup_parts(&dir);
                    set_status(&st.status, "Falha no download. Verifique a conexão e tente de novo.");
                    st.failed.store(true, Ordering::SeqCst);
                    st.done.store(true, Ordering::SeqCst);
                    return;
                }
                None => thread::sleep(Duration::from_millis(120)),
            }
        }
    }

    st.progress.store(100, Ordering::Relaxed);
    set_status(&st.status, "");
    st.done.store(true, Ordering::SeqCst);
}

fn cleanup_parts(dir: &Path) {
    for &(name, _) in PARAKEET_FILES {
        let _ = fs::remove_file(dir.join(format!("{name}.part")));
    }
}

fn set_status(slot: &Mutex<String>, msg: &str) {
    if let Ok(mut guard) = slot.lock() {
        guard.clear();
        guard.push_str(msg);
    }
}

// --- Settings persistence (%LOCALAPPDATA%\MoonFall\settings.json) ---

#[derive(Clone, Copy, PartialEq, Eq)]
struct VoiceSettings {
    voice: i32,
    silent: i32,
    lower_sound: i32,
    reduce_noise: i32,
    keep_loaded: i32,
    echo_cancel: i32,
    music_filter: i32,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            voice: 9,
            silent: 0,
            lower_sound: 1,
            reduce_noise: 0,
            keep_loaded: 0,
            echo_cancel: 1,
            music_filter: 1,
        }
    }
}

fn apply_options(s: VoiceSettings) {
    ECHO.store(s.echo_cancel == 1, Ordering::Relaxed);
    MUSIC.store(s.music_filter == 1, Ordering::Relaxed);
    NOISE.store(s.reduce_noise == 1, Ordering::Relaxed);
}

fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

fn microphone_path() -> PathBuf {
    app_data_dir().join("microphone.txt")
}

fn load_microphone() -> Option<String> {
    fs::read_to_string(microphone_path())
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn save_microphone(name: &str) {
    let path = microphone_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, name);
}

fn load_settings() -> VoiceSettings {
    let mut s = VoiceSettings::default();
    let Ok(text) = fs::read_to_string(settings_path()) else {
        return s;
    };
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().trim_matches('"');
        let val = v.trim().trim_end_matches(',').parse::<i32>().ok();
        let Some(n) = val else { continue };
        match key {
            "voice" => s.voice = n,
            "silent" => s.silent = n,
            "lowerSound" => s.lower_sound = n,
            "reduceNoise" => s.reduce_noise = n,
            "keepLoaded" => s.keep_loaded = n,
            "echoCancel" => s.echo_cancel = n,
            "musicFilter" => s.music_filter = n,
            _ => {}
        }
    }
    s
}

fn save_settings(s: VoiceSettings) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = format!(
        "{{\n  \"voice\": {},\n  \"silent\": {},\n  \"lowerSound\": {},\n  \"reduceNoise\": {},\n  \"keepLoaded\": {},\n  \"echoCancel\": {},\n  \"musicFilter\": {}\n}}\n",
        s.voice, s.silent, s.lower_sound, s.reduce_noise, s.keep_loaded, s.echo_cancel, s.music_filter
    );
    let _ = fs::write(path, json);
}

// --- Host bridge called on every UI tick ---

type Slot = Arc<Mutex<Option<Result<String, String>>>>;

/// A spoken request from the command pill, kept only in memory.
struct Dictation {
    mic: MicMonitor,
    samples: Arc<Mutex<Vec<i16>>>,
    started: Instant,
    heard_speech: bool,
    quiet_since: Option<Instant>,
    /// Samples recorded when speech was last heard; a pass that covers them is final.
    speech_until: usize,
    /// The pass running now and the last one finished, each with how many samples it read.
    inflight: Option<(usize, Slot)>,
    done: Option<(usize, String)>,
    last_pass: Instant,
}

/// Speech level (0..100) that counts as talking, and the pause that ends the request.
/// Through the voice DSP a quiet microphone speaks at 30–42, so talking starts at 32.
const SPEECH_LEVEL: i32 = 32;
const QUIET_LEVEL: i32 = 18;
const END_PAUSE: Duration = Duration::from_millis(1000);
/// A sentence that stops on "no", "o", "de", "pra"… is still going: the pause may be longer.
const UNFINISHED_PAUSE: Duration = Duration::from_millis(2200);
/// While the person speaks, the recording is transcribed again this often, so the text shows
/// up live and is already done when the pause ends.
const LIVE_EVERY: Duration = Duration::from_millis(350);
/// Samples a finished pass may miss at the end and still count (the meter lags the audio).
const SPEECH_SLACK: usize = 16_000 / 10;
const MAX_DICTATION: Duration = Duration::from_secs(30);
const NO_SPEECH_TIMEOUT: Duration = Duration::from_secs(8);
/// In a conversation, how long the pill stays idle (no request, nothing playing) before it
/// listens again; it also bridges the moment between a sent request and the agent starting.
const RESUME_AFTER: Duration = Duration::from_millis(1200);

pub struct VoiceHost {
    initialized: bool,
    mic: Option<MicMonitor>,
    downloader: Option<ParakeetDownloader>,
    saved: VoiceSettings,
    mics: Vec<String>,
    mic_choice: usize,
    mic_open: usize,
    dictation: Option<Dictation>,
    transcribing: Option<Slot>,
    #[cfg_attr(not(feature = "versailles-asr"), allow(dead_code))]
    kept_checked: bool,
    /// "Falar" turned into a conversation: every pause sends a request, and the pill listens
    /// again once the reply is done, until the stop button.
    converse: bool,
    resume_since: Option<Instant>,
}

impl Default for VoiceHost {
    fn default() -> Self {
        Self {
            initialized: false,
            mic: None,
            downloader: None,
            saved: VoiceSettings::default(),
            mics: Vec::new(),
            mic_choice: 0,
            mic_open: 0,
            dictation: None,
            transcribing: None,
            kept_checked: false,
            converse: false,
            resume_since: None,
        }
    }
}

impl VoiceHost {
    fn end_conversation(&mut self, b: &mut SignalBridge<'_>) {
        self.converse = false;
        self.resume_since = None;
        b.set_i32("pillConverse", 0);
    }

    /// The pill's "Falar" button: a conversation. Each pause transcribes what was said locally
    /// with Parakeet and sends it as a request; once the agent and its spoken reply are done,
    /// the pill listens again, until the round stop button. Audio never leaves memory.
    fn dictation_tick(&mut self, b: &mut SignalBridge<'_>) {
        let on_pill = b.get_i32("screen") == 2;
        let pill_mic = b.get_i32("pillMic");

        if b.get_i32("pillEnd") == 1 {
            b.set_i32("pillEnd", 0);
            self.end_conversation(b);
        }
        if self.converse && !on_pill {
            self.end_conversation(b);
        }
        if self.converse && pill_mic == 0 && self.dictation.is_none() && self.transcribing.is_none() {
            let phase = b.get_i32("pillAgent");
            let idle = !crate::agent::BUSY.load(Ordering::SeqCst)
                && !crate::speech::speaking()
                && b.get_i32("pillSubmit") == 0
                && phase != 1
                && phase != 2;
            if !idle {
                self.resume_since = None;
            } else if self.resume_since.get_or_insert_with(Instant::now).elapsed() >= RESUME_AFTER {
                self.resume_since = None;
                if phase != 0 {
                    b.set_i32("pillAgentReset", 1);
                }
                b.set_i32("pillMic", 1);
            }
            b.keep_animating();
        }

        if on_pill && pill_mic == 1 && self.dictation.is_none() && self.transcribing.is_none() {
            if !is_parakeet_ready(&parakeet_dir()) {
                b.set_i32("pillMic", 0);
                crate::tray::notice(b, "Baixe o Parakeet em Ajustes › Voz.");
                return;
            }
            crate::speech::stop();
            #[cfg(feature = "versailles-asr")]
            crate::asr::warm(&parakeet_dir());
            let samples = Arc::new(Mutex::new(Vec::with_capacity(16_000 * 10)));
            self.dictation = Some(Dictation {
                mic: MicMonitor::start(self.mic_choice, Some(samples.clone()), mic_options(false)),
                samples,
                started: Instant::now(),
                heard_speech: false,
                quiet_since: None,
                speech_until: 0,
                inflight: None,
                done: None,
                last_pass: Instant::now(),
            });
            b.set("pillText", "");
            b.set("pillTitle", "Ouvindo… fale seu pedido");
            if !self.converse {
                self.converse = true;
                b.set_i32("pillConverse", 1);
            }
        }

        if let Some(d) = &mut self.dictation {
            let error = d.mic.error.lock().ok().and_then(|mut e| e.take());
            if let Some(message) = error {
                self.dictation = None;
                self.end_conversation(b);
                b.set_i32("pillMic", 0);
                crate::tray::notice(b, &message);
            } else if !on_pill {
                // The pill was closed: drop the recording without transcribing it.
                self.dictation = None;
            } else {
                let level = d.mic.level.load(Ordering::Relaxed);
                let now = Instant::now();
                let recorded = d.samples.lock().map(|s| s.len()).unwrap_or(0);
                let mut pause_began = false;
                if level >= SPEECH_LEVEL {
                    d.heard_speech = true;
                    d.quiet_since = None;
                    d.speech_until = recorded;
                } else if d.heard_speech && level <= QUIET_LEVEL && d.quiet_since.is_none() {
                    d.quiet_since = Some(now);
                    pause_began = true;
                }

                // Live pass: collect a finished one, start the next on new speech.
                if let Some((len, slot)) = &d.inflight {
                    if let Some(result) = slot.lock().ok().and_then(|mut g| g.take()) {
                        let len = *len;
                        d.inflight = None;
                        if let Ok(text) = result {
                            let text = text.trim().to_owned();
                            if !text.is_empty() {
                                b.set("pillText", text.as_str());
                            }
                            d.done = Some((len, text));
                        }
                    }
                }
                let covered = d.done.as_ref().map_or(0, |(len, _)| *len);
                if d.heard_speech
                    && d.inflight.is_none()
                    && recorded > covered + 16_000 / 5
                    && (pause_began || now - d.last_pass >= LIVE_EVERY)
                {
                    let audio = d.samples.lock().map(|s| s.clone()).unwrap_or_default();
                    d.inflight = Some((audio.len(), spawn_transcription(audio)));
                    d.last_pass = now;
                }

                let pause = if d.done.as_ref().is_some_and(|(_, text)| sounds_unfinished(text)) { UNFINISHED_PAUSE } else { END_PAUSE };
                let paused = d.quiet_since.is_some_and(|q| now - q >= pause);
                let too_long = now - d.started >= MAX_DICTATION;
                if !d.heard_speech && now - d.started >= NO_SPEECH_TIMEOUT {
                    // Nobody spoke yet: keep listening without holding on to the silence.
                    if let Ok(mut s) = d.samples.lock() {
                        s.clear();
                    }
                    d.started = now;
                }
                if pill_mic == 0 || paused || too_long {
                    let d = self.dictation.take().expect("dictation");
                    let needed = d.speech_until.saturating_sub(SPEECH_SLACK);
                    let samples = d.samples.clone();
                    drop(d.mic);
                    let audio = samples.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
                    b.set_i32("pillMic", 0);
                    if audio.len() < 16_000 / 2 || !d.heard_speech {
                        crate::tray::notice(b, "Não ouvi nada. Tente de novo.");
                    } else if let Some((_, text)) = d.done.filter(|(len, text)| *len >= needed && !text.is_empty()) {
                        // The live pass already heard everything that was said.
                        let slot: Slot = Arc::new(Mutex::new(Some(Ok(text))));
                        self.transcribing = Some(slot);
                    } else if let Some((_, slot)) = d.inflight.filter(|(len, _)| *len >= needed) {
                        b.set("pillTitle", "Transcrevendo…"); b.set_i32("pillAgent", 1);
                        self.transcribing = Some(slot);
                    } else {
                        b.set("pillTitle", "Transcrevendo…"); b.set_i32("pillAgent", 1);
                        self.transcribing = Some(spawn_transcription(audio));
                    }
                }
                b.keep_animating();
            }
        }

        crate::tray::set_listening(self.dictation.as_ref().map(|d| d.mic.level.load(Ordering::Relaxed)));

        if let Some(slot) = &self.transcribing {
            let result = slot.lock().ok().and_then(|mut g| g.take());
            match result {
                Some(Ok(text)) => {
                    self.transcribing = None;
                    if on_pill {
                        if text.trim().is_empty() {
                            crate::tray::notice(b, "Não entendi. Tente de novo.");
                        } else {
                            b.set("pillText", text.trim());
                            b.set("pillTitle", "Digite seu pedido");
                            b.set_i32("pillSubmit", 1);
                        }
                    }
                }
                Some(Err(_)) => {
                    self.transcribing = None;
                    if on_pill {
                        crate::tray::notice(b, "Não consegui transcrever. Tente de novo.");
                    }
                }
                None => b.keep_animating(),
            }
        }
    }
}

impl VoiceHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            let ready = is_parakeet_ready(&parakeet_dir());
            b.set_i32("parakeetReady", i32::from(ready));
            self.saved = load_settings();
            if self.saved.voice == 0 && !ready {
                self.saved.voice = 9;
            }
            b.set_i32("voice", self.saved.voice);
            b.set_i32("silent", self.saved.silent);
            b.set_i32("lowerSound", self.saved.lower_sound);
            b.set_i32("reduceNoise", self.saved.reduce_noise);
            b.set_i32("keepLoaded", self.saved.keep_loaded);
            b.set_i32("echoCancel", self.saved.echo_cancel);
            b.set_i32("musicFilter", self.saved.music_filter);
            apply_options(self.saved);
            self.mics = list_microphones();
            self.mic_choice = load_microphone()
                .and_then(|name| self.mics.iter().position(|m| *m == name))
                .unwrap_or(0);
            b.set("micName", self.mics[self.mic_choice].as_str());
            *MIC_CHOICE.lock().unwrap_or_else(|p| p.into_inner()) = (self.mic_choice > 0).then(|| self.mics[self.mic_choice].clone());
            // The English-only v2 model is no longer used once v3 is in place.
            let old = app_data_dir().join("models").join(PARAKEET_V2_DIR);
            if ready && old.exists() {
                let _ = fs::remove_dir_all(old);
            }
            return;
        }

        self.dictation_tick(b);

        let pick = b.get_i32("micPick");
        if pick != 0 {
            b.set_i32("micPick", 0);
            // Devices can be plugged in or removed while the app is open.
            let current = self.mics.get(self.mic_choice).cloned();
            self.mics = list_microphones();
            let n = self.mics.len();
            let at = current
                .and_then(|name| self.mics.iter().position(|m| *m == name))
                .unwrap_or(0);
            self.mic_choice = if pick == 1 { (at + 1) % n } else { (at + n - 1) % n };
            let name = self.mics[self.mic_choice].clone();
            b.set("micName", name.as_str());
            b.set("micStatus", "");
            save_microphone(&name);
            *MIC_CHOICE.lock().unwrap_or_else(|p| p.into_inner()) = (self.mic_choice > 0).then(|| name.clone());
        }

        // Stop mic test automatically when leaving the Voice screen.
        let screen = b.get_i32("screen");
        let on_voice = (screen == 0 && b.get_i32("page") == 2)
            || (screen == 1 && b.get_i32("tab") == 1);
        let want_mic = on_voice && b.get_i32("micTest") == 1;

        if want_mic {
            if self.mic.is_some() && self.mic_open != self.mic_choice {
                self.mic = None;
            }
            if self.mic.is_none() {
                b.set("micStatus", "");
                self.mic_open = self.mic_choice;
                self.mic = Some(MicMonitor::start(self.mic_choice, None, mic_options(false)));
            }
            let mut mic_err = None;
            if let Some(m) = &self.mic {
                if let Ok(mut err) = m.error.lock() {
                    mic_err = err.take();
                }
            }
            if let Some(msg) = mic_err {
                b.set("micStatus", msg);
                b.set_i32("micTest", 0);
                b.set_i32("micLevel", 0);
                self.mic = None;
            }
            if let Some(m) = &self.mic {
                b.set_i32("micLevel", m.level.load(Ordering::Relaxed));
                b.keep_animating();
            }
        } else {
            if self.mic.is_some() {
                self.mic = None;
            }
            if b.get_i32("micTest") != 0 && !on_voice {
                b.set_i32("micTest", 0);
            }
            if b.get_i32("micLevel") != 0 {
                b.set_i32("micLevel", 0);
            }
        }

        // Parakeet download / cancel / remove actions.
        let action = b.get_i32("parakeetAction");
        if action != 0 {
            b.set_i32("parakeetAction", 0);
            match action {
                1 => {
                    if self.downloader.is_none() && !is_parakeet_ready(&parakeet_dir()) {
                        b.set_i32("parakeetDownloading", 1);
                        b.set_i32("parakeetProgress", 0);
                        b.set("parakeetStatus", "Conectando…");
                        self.downloader = Some(ParakeetDownloader::start(parakeet_dir()));
                    }
                }
                2 => {
                    if let Some(mut dl) = self.downloader.take() {
                        dl.cancel();
                    }
                    b.set_i32("parakeetDownloading", 0);
                    b.set_i32("parakeetProgress", 0);
                    b.set("parakeetStatus", "");
                }
                3 => {
                    if let Some(mut dl) = self.downloader.take() {
                        dl.cancel();
                    }
                    let _ = fs::remove_dir_all(parakeet_dir());
                    b.set_i32("parakeetReady", 0);
                    b.set_i32("parakeetDownloading", 0);
                    b.set_i32("parakeetProgress", 0);
                    b.set("parakeetStatus", "");
                    if b.get_i32("voice") == 0 {
                        b.set_i32("voice", 9);
                    }
                }
                4 => {
                    if let Some(mut dl) = self.downloader.take() {
                        dl.cancel();
                    }
                    let _ = fs::remove_dir_all(parakeet_dir());
                    b.set_i32("parakeetReady", 0);
                    b.set_i32("parakeetDownloading", 1);
                    b.set_i32("parakeetProgress", 0);
                    b.set("parakeetStatus", "Conectando…");
                    self.downloader = Some(ParakeetDownloader::start(parakeet_dir()));
                }
                _ => {}
            }
        }

        if let Some(dl) = &self.downloader {
            let pct = dl.state.progress.load(Ordering::Relaxed);
            b.set_i32("parakeetProgress", pct);
            if let Ok(msg) = dl.state.status.lock() {
                b.set("parakeetStatus", msg.as_str());
            }
            if dl.state.done.load(Ordering::SeqCst) {
                let ok = !dl.state.failed.load(Ordering::SeqCst)
                    && !dl.state.cancelled.load(Ordering::SeqCst)
                    && is_parakeet_ready(&parakeet_dir());
                self.downloader = None;
                b.set_i32("parakeetDownloading", 0);
                if ok {
                    b.set_i32("parakeetReady", 1);
                    b.set_i32("voice", 0);
                    b.set("parakeetStatus", "");
                }
            } else {
                b.keep_animating();
            }
        }

        // Persist voice settings whenever they change.
        let current = VoiceSettings {
            voice: b.get_i32("voice"),
            silent: b.get_i32("silent"),
            lower_sound: b.get_i32("lowerSound"),
            reduce_noise: b.get_i32("reduceNoise"),
            keep_loaded: b.get_i32("keepLoaded"),
            echo_cancel: b.get_i32("echoCancel"),
            music_filter: b.get_i32("musicFilter"),
        };
        if current != self.saved {
            #[cfg(feature = "versailles-asr")]
            if current.keep_loaded != self.saved.keep_loaded || current.voice != self.saved.voice {
                self.keep_parakeet(current.voice == 0 && current.keep_loaded == 1);
            }
            self.saved = current;
            save_settings(current);
            apply_options(current);
        }
        #[cfg(feature = "versailles-asr")]
        if !self.kept_checked {
            self.kept_checked = true;
            self.keep_parakeet(self.saved.voice == 0 && self.saved.keep_loaded == 1);
        }
    }

    /// "Manter a voz sempre pronta": Parakeet stays loaded instead of being released when idle.
    #[cfg(feature = "versailles-asr")]
    fn keep_parakeet(&self, on: bool) {
        let dir = parakeet_dir();
        crate::asr::keep_loaded(on && is_parakeet_ready(&dir), &dir);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unfinished_sentences_wait_longer() {
        assert!(super::sounds_unfinished("Abra o X no"));
        assert!(super::sounds_unfinished("manda pra"));
        assert!(super::sounds_unfinished("abre o Chrome e,"));
        assert!(!super::sounds_unfinished("Abra o X no navegador."));
        assert!(!super::sounds_unfinished("abre o bloco de notas"));
    }
}