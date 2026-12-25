//! Local AI model downloads (Kokoro TTS, ShowUI 2B screen vision, Qwen3 4B reasoning).
//! Mirrors the Parakeet downloader in voice.rs: curl.exe with progress, cancel, and remove,
//! stored under %LOCALAPPDATA%\Versailles\models\.

use mui_runtime::native::SignalBridge;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct ModelSpec {
    id: &'static str,
    folder: &'static str,
    files: &'static [(&'static str, &'static str, u64)],
    est_total: u64,
    sig_ready: &'static str,
    sig_downloading: &'static str,
    sig_progress: &'static str,
    sig_status: &'static str,
    sig_action: &'static str,
}

const KOKORO: ModelSpec = ModelSpec {
    id: "kokoro",
    folder: "kokoro-v1.0-onnx",
    files: &[
        (
            "kokoro-v1.0.int8.onnx",
            "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/kokoro-v1.0.int8.onnx",
            92_361_271,
        ),
        (
            "voices-v1.0.bin",
            "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/voices-v1.0.bin",
            28_214_398,
        ),
    ],
    est_total: 120_575_669,
    sig_ready: "kokoroReady",
    sig_downloading: "kokoroDownloading",
    sig_progress: "kokoroProgress",
    sig_status: "kokoroStatus",
    sig_action: "kokoroAction",
};

const SHOWUI: ModelSpec = ModelSpec {
    id: "showui",
    folder: "showui-2b-gguf",
    files: &[(
        "showui-2b-q4_k_m.gguf",
        "https://huggingface.co/localattention/ShowUI-2B-Q4_K_M-GGUF/resolve/main/showui-2b-q4_k_m.gguf",
        1_250_000_000,
    )],
    est_total: 1_250_000_000,
    sig_ready: "showuiReady",
    sig_downloading: "showuiDownloading",
    sig_progress: "showuiProgress",
    sig_status: "showuiStatus",
    sig_action: "showuiAction",
};

const QWEN3: ModelSpec = ModelSpec {
    id: "qwen3",
    folder: "qwen3-4b-gguf",
    files: &[(
        "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/main/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        2_500_000_000,
    )],
    est_total: 2_500_000_000,
    sig_ready: "qwenReady",
    sig_downloading: "qwenDownloading",
    sig_progress: "qwenProgress",
    sig_status: "qwenStatus",
    sig_action: "qwenAction",
};

const SPECS: [&ModelSpec; 3] = [&KOKORO, &SHOWUI, &QWEN3];

fn models_root() -> PathBuf {
    crate::tray::data_dir().join("models")
}

pub fn kokoro_dir() -> PathBuf {
    models_root().join(KOKORO.folder)
}

pub fn is_kokoro_ready() -> bool {
    is_ready(&KOKORO, &kokoro_dir())
}

#[allow(dead_code)]
pub fn showui_dir() -> PathBuf {
    models_root().join(SHOWUI.folder)
}

#[allow(dead_code)]
pub fn is_showui_ready() -> bool {
    is_ready(&SHOWUI, &showui_dir())
}

#[allow(dead_code)]
pub fn qwen_dir() -> PathBuf {
    models_root().join(QWEN3.folder)
}

#[allow(dead_code)]
pub fn is_qwen_ready() -> bool {
    is_ready(&QWEN3, &qwen_dir())
}

fn is_ready(spec: &ModelSpec, dir: &Path) -> bool {
    spec.files
        .iter()
        .all(|(name, _, _)| fs::metadata(dir.join(name)).map(|m| m.len() > 0).unwrap_or(false))
}

struct DownloadState {
    progress: AtomicI32,
    done: AtomicBool,
    failed: AtomicBool,
    cancelled: AtomicBool,
    status: Mutex<String>,
    child: Mutex<Option<Child>>,
}

struct Downloader {
    state: Arc<DownloadState>,
    thread: Option<JoinHandle<()>>,
}

impl Downloader {
    fn start(spec: &'static ModelSpec, dir: PathBuf) -> Self {
        let state = Arc::new(DownloadState {
            progress: AtomicI32::new(0),
            done: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            status: Mutex::new("Conectando…".into()),
            child: Mutex::new(None),
        });
        let st = Arc::clone(&state);
        let thread = thread::spawn(move || download_model(spec, dir, st));
        Self { state, thread: Some(thread) }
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

fn set_status(st: &DownloadState, msg: impl Into<String>) {
    if let Ok(mut s) = st.status.lock() {
        *s = msg.into();
    }
}

fn download_model(spec: &'static ModelSpec, dir: PathBuf, st: Arc<DownloadState>) {
    if fs::create_dir_all(&dir).is_err() {
        set_status(&st, "Não foi possível criar a pasta do modelo.");
        st.failed.store(true, Ordering::SeqCst);
        st.done.store(true, Ordering::SeqCst);
        return;
    }

    let mut done_bytes = 0u64;
    for &(name, url, est) in spec.files {
        if st.cancelled.load(Ordering::SeqCst) {
            break;
        }
        let dest = dir.join(name);
        if fs::metadata(&dest).map(|m| m.len() > 0).unwrap_or(false) {
            done_bytes += fs::metadata(&dest).map(|m| m.len()).unwrap_or(est);
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let _ = fs::remove_file(&part);

        let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        cmd.args(["-L", "--fail", "--silent", "--show-error", "-o"])
            .arg(&part)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::platform::no_window(&mut cmd);
        let child = cmd.spawn();
        let Ok(child) = child else {
            set_status(&st, "curl.exe não encontrado neste PC.");
            st.failed.store(true, Ordering::SeqCst);
            st.done.store(true, Ordering::SeqCst);
            return;
        };
        if let Ok(mut guard) = st.child.lock() {
            *guard = Some(child);
        }

        let ok = loop {
            if st.cancelled.load(Ordering::SeqCst) {
                if let Ok(mut guard) = st.child.lock() {
                    if let Some(c) = guard.as_mut() {
                        let _ = c.kill();
                    }
                    if let Some(mut c) = guard.take() {
                        let _ = c.wait();
                    }
                }
                let _ = fs::remove_file(&part);
                break false;
            }
            let cur = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let total = done_bytes + cur;
            let pct = ((total * 100) / spec.est_total.max(1)).min(99) as i32;
            st.progress.store(pct, Ordering::Relaxed);
            let mb = total / (1024 * 1024);
            let total_mb = spec.est_total / (1024 * 1024);
            set_status(&st, format!("Baixando… {mb} MB / {total_mb} MB"));

            let status = st.child.lock().ok().and_then(|mut g| {
                let c = g.as_mut()?;
                match c.try_wait() {
                    Ok(Some(s)) => {
                        g.take();
                        Some(Ok(s))
                    }
                    Ok(None) => None,
                    Err(_) => {
                        g.take();
                        Some(Err(()))
                    }
                }
            });
            match status {
                Some(Ok(s)) => break s.success(),
                Some(Err(())) => break false,
                None => thread::sleep(Duration::from_millis(120)),
            }
        };

        if st.cancelled.load(Ordering::SeqCst) {
            break;
        }
        if !ok {
            let _ = fs::remove_file(&part);
            set_status(&st, "Falha no download. Verifique a conexão e tente de novo.");
            st.failed.store(true, Ordering::SeqCst);
            st.done.store(true, Ordering::SeqCst);
            return;
        }
        if fs::rename(&part, &dest).is_err() {
            let _ = fs::remove_file(&part);
            set_status(&st, "Falha ao salvar o arquivo do modelo.");
            st.failed.store(true, Ordering::SeqCst);
            st.done.store(true, Ordering::SeqCst);
            return;
        }
        done_bytes += fs::metadata(&dest).map(|m| m.len()).unwrap_or(est);
    }

    if !st.cancelled.load(Ordering::SeqCst) {
        st.progress.store(100, Ordering::Relaxed);
        set_status(&st, "");
    }
    st.done.store(true, Ordering::SeqCst);
}

#[derive(Default)]
pub struct LocalAiHost {
    initialized: bool,
    downloaders: [Option<Downloader>; 3],
    last_ready: [i32; 4],
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| e.metadata().map(|m| if m.is_file() { m.len() } else { 0 }).unwrap_or(0))
        .sum()
}

fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bytes as f64 >= GB {
        let s = format!("{:.1}", bytes as f64 / GB);
        if crate::i18n::current() <= 1 {
            format!("{} GB", s.replace('.', ","))
        } else {
            format!("{s} GB")
        }
    } else {
        format!("{} MB", (bytes / (1024 * 1024)).max(1))
    }
}

fn update_summary(b: &mut SignalBridge<'_>, ready: [i32; 4]) {
    let count = ready.iter().filter(|&&r| r == 1).count();
    b.set_i32("dlAllReady", i32::from(count == 4));
    let mut bytes = 0u64;
    if ready[0] == 1 {
        bytes += dir_size(&models_root().join("parakeet-tdt-0.6b-v3-onnx"));
    }
    for (i, spec) in SPECS.iter().enumerate() {
        if ready[i + 1] == 1 {
            bytes += dir_size(&models_root().join(spec.folder));
        }
    }
    let summary = if count == 0 {
        crate::i18n::tr("Nenhum componente baixado neste PC.")
    } else if count == 4 {
        format!("{} · {}", crate::i18n::tr("Todos os 4 componentes instalados"), format_bytes(bytes))
    } else {
        format!(
            "{} · {}",
            crate::i18n::tr("{} de 4 instalados").replace("{}", &count.to_string()),
            format_bytes(bytes)
        )
    };
    b.set("dlSummary", &summary);
}

impl LocalAiHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            self.last_ready = [-1; 4];
            for spec in SPECS {
                let ready = is_ready(spec, &models_root().join(spec.folder));
                b.set_i32(spec.sig_ready, i32::from(ready));
            }
        }

        if b.get_i32("dlAction") == 1 {
            b.set_i32("dlAction", 0);
            if b.get_i32("parakeetReady") == 0 && b.get_i32("parakeetDownloading") == 0 {
                b.set_i32("parakeetAction", 1);
            }
            for (i, spec) in SPECS.iter().enumerate() {
                let dir = models_root().join(spec.folder);
                if self.downloaders[i].is_none() && !is_ready(spec, &dir) {
                    b.set_i32(spec.sig_action, 1);
                }
            }
        }

        for (i, spec) in SPECS.iter().enumerate() {
            let dir = models_root().join(spec.folder);
            let action = b.get_i32(spec.sig_action);
            if action != 0 {
                b.set_i32(spec.sig_action, 0);
                match action {
                    1 => {
                        if self.downloaders[i].is_none() && !is_ready(spec, &dir) {
                            b.set_i32(spec.sig_downloading, 1);
                            b.set_i32(spec.sig_progress, 0);
                            b.set(spec.sig_status, "Conectando…");
                            self.downloaders[i] = Some(Downloader::start(spec, dir.clone()));
                        }
                    }
                    2 => {
                        if let Some(mut d) = self.downloaders[i].take() {
                            d.cancel();
                        }
                        b.set_i32(spec.sig_downloading, 0);
                        b.set_i32(spec.sig_progress, 0);
                        b.set(spec.sig_status, "");
                    }
                    3 => {
                        if let Some(mut d) = self.downloaders[i].take() {
                            d.cancel();
                        }
                        let _ = fs::remove_dir_all(&dir);
                        b.set_i32(spec.sig_ready, 0);
                        b.set_i32(spec.sig_downloading, 0);
                        b.set_i32(spec.sig_progress, 0);
                        b.set(spec.sig_status, "");
                    }
                    4 => {
                        if let Some(mut d) = self.downloaders[i].take() {
                            d.cancel();
                        }
                        let _ = fs::remove_dir_all(&dir);
                        b.set_i32(spec.sig_ready, 0);
                        b.set_i32(spec.sig_downloading, 1);
                        b.set_i32(spec.sig_progress, 0);
                        b.set(spec.sig_status, "Conectando…");
                        self.downloaders[i] = Some(Downloader::start(spec, dir.clone()));
                    }
                    _ => {}
                }
            }

            if let Some(dl) = &self.downloaders[i] {
                let pct = dl.state.progress.load(Ordering::Relaxed);
                b.set_i32(spec.sig_progress, pct);
                if let Ok(msg) = dl.state.status.lock() {
                    b.set(spec.sig_status, msg.as_str());
                }
                if dl.state.done.load(Ordering::SeqCst) {
                    let ok = !dl.state.failed.load(Ordering::SeqCst)
                        && !dl.state.cancelled.load(Ordering::SeqCst)
                        && is_ready(spec, &dir);
                    self.downloaders[i] = None;
                    b.set_i32(spec.sig_downloading, 0);
                    if ok {
                        b.set_i32(spec.sig_ready, 1);
                        b.set(spec.sig_status, "");
                    }
                } else {
                    b.keep_animating();
                }
            }
        }

        let ready = [
            b.get_i32("parakeetReady"),
            b.get_i32("kokoroReady"),
            b.get_i32("showuiReady"),
            b.get_i32("qwenReady"),
        ];
        if ready != self.last_ready {
            self.last_ready = ready;
            update_summary(b, ready);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_have_unique_ids_and_signals() {
        let mut ids = std::collections::HashSet::new();
        for s in SPECS {
            assert!(ids.insert(s.id));
            assert!(!s.files.is_empty());
            assert!(s.est_total > 0);
        }
    }
}
