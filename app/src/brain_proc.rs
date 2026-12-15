//! MoonFall brain supervisor — separate process, restartable, never blocks UI.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// 8766 — avoid Freefall's default 8765 when both are installed.
const DEFAULT_PORT: u16 = 8766;
const HEALTH_MS: u64 = 250;
const START_WAIT_MS: u64 = 2500;

pub struct BrainProc {
    child: Option<Child>,
    port: u16,
    bin: PathBuf,
    log_path: PathBuf,
    last_status: String,
    owned: bool,
    /// When true, supervisor auto-respawns after an unexpected exit.
    want_running: bool,
}

impl BrainProc {
    pub fn new(repo_root: &Path) -> Self {
        Self {
            child: None,
            port: DEFAULT_PORT,
            bin: resolve_brain_bin(repo_root),
            log_path: moonfall_log_dir().join("brain.log"),
            last_status: "parado".into(),
            owned: false,
            want_running: true,
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn status_label(&self) -> String {
        if self.online() {
            if self.owned {
                format!("brain online · :{} (este app)", self.port)
            } else {
                format!("brain online · :{} (externo)", self.port)
            }
        } else {
            format!("brain offline · {}", self.last_status)
        }
    }

    pub fn online(&self) -> bool {
        TcpStream::connect_timeout(
            &format!("127.0.0.1:{}", self.port).parse().unwrap(),
            Duration::from_millis(HEALTH_MS),
        )
        .is_ok()
    }

    pub fn ensure(&mut self) {
        if self.online() {
            if self.child.is_none() {
                self.owned = false;
                self.last_status = "externo".into();
            }
            return;
        }
        let _ = self.start();
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.online() {
            self.last_status = if self.owned {
                "já online".into()
            } else {
                "externo".into()
            };
            return Ok(());
        }

        if !self.bin.is_file() {
            self.last_status = format!("binário ausente: {}", self.bin.display());
            return Err(self.last_status.clone());
        }

        if let Some(parent) = self.log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        {
            let mut f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.log_path)
                .map_err(|e| format!("log: {e}"))?;
            let _ = writeln!(f, "--- moonfall-brain start {} ---", chrono_like_now());
        }

        let log_out = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
            .map_err(|e| format!("log: {e}"))?;
        let log_err = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
            .map_err(|e| format!("log: {e}"))?;

        let mut cmd = Command::new(&self.bin);
        cmd.arg("--port")
            .arg(self.port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_out))
            .stderr(Stdio::from(log_err));

        // Dev tree: …/moonfall/vendor. App bundle: …/Contents/Resources/vendor.
        let cwd = self
            .bin
            .ancestors()
            .find_map(|a| {
                let v = a.join("vendor");
                if v.is_dir() {
                    return Some(a.to_path_buf());
                }
                let res = a.join("Resources").join("vendor");
                if res.is_dir() {
                    return Some(a.join("Resources"));
                }
                None
            });
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }

        match cmd.spawn() {
            Ok(child) => {
                self.child = Some(child);
                self.owned = true;
                self.want_running = true;
                self.last_status = "iniciando…".into();
                let deadline = Instant::now() + Duration::from_millis(START_WAIT_MS);
                while Instant::now() < deadline {
                    if self.online() {
                        self.last_status = "online".into();
                        return Ok(());
                    }
                    if let Some(ch) = self.child.as_mut() {
                        if let Ok(Some(status)) = ch.try_wait() {
                            self.child = None;
                            self.owned = false;
                            self.last_status = format!("saiu ({status})");
                            return Err(self.last_status.clone());
                        }
                    }
                    std::thread::sleep(Duration::from_millis(80));
                }
                if self.online() {
                    self.last_status = "online".into();
                    Ok(())
                } else {
                    self.last_status = "timeout ao subir".into();
                    Err(self.last_status.clone())
                }
            }
            Err(e) => {
                self.last_status = format!("spawn: {e}");
                Err(self.last_status.clone())
            }
        }
    }

    pub fn stop(&mut self) {
        self.want_running = false;
        if let Some(mut ch) = self.child.take() {
            let _ = ch.kill();
            let _ = ch.wait();
            self.owned = false;
            self.last_status = "parado".into();
        }
    }

    pub fn restart(&mut self) -> Result<(), String> {
        self.stop();
        std::thread::sleep(Duration::from_millis(200));
        if self.online() {
            self.owned = false;
            self.last_status = "externo (porta ocupada)".into();
            return Ok(());
        }
        self.start()
    }

    pub fn reaper(&mut self) {
        if let Some(ch) = self.child.as_mut() {
            if let Ok(Some(status)) = ch.try_wait() {
                self.child = None;
                self.owned = false;
                self.last_status = format!("caiu ({status})");
                if self.want_running {
                    let _ = self.start();
                }
            }
        }
    }
}

impl Drop for BrainProc {
    fn drop(&mut self) {
        self.stop();
    }
}

pub type SharedBrain = Arc<Mutex<BrainProc>>;

pub fn shared(repo_root: &Path) -> SharedBrain {
    Arc::new(Mutex::new(BrainProc::new(repo_root)))
}

fn resolve_brain_bin(repo_root: &Path) -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    // Prefer sibling of the UI binary (MoonFall.app/Contents/MacOS/moonfall-brain).
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("moonfall-brain"));
            #[cfg(windows)]
            candidates.push(dir.join("moonfall-brain.exe"));
        }
    }
    candidates.push(repo_root.join("MacOS").join("moonfall-brain"));
    candidates.push(repo_root.join("brain/target/release/moonfall-brain"));
    candidates.push(repo_root.join("brain/target/debug/moonfall-brain"));
    #[cfg(windows)]
    {
        candidates.push(repo_root.join("brain/target/release/moonfall-brain.exe"));
        candidates.push(repo_root.join("brain/target/debug/moonfall-brain.exe"));
    }
    for c in candidates {
        if c.is_file() {
            return c;
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("moonfall-brain")))
        .unwrap_or_else(|| repo_root.join("brain/target/release/moonfall-brain"))
}

fn moonfall_log_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        dirs_home()
            .join("Library")
            .join("Logs")
            .join("MoonFall")
    }
    #[cfg(not(target_os = "macos"))]
    {
        dirs_home().join(".moonfall").join("logs")
    }
}

fn dirs_home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn chrono_like_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}

pub fn moonfall_prefs_path() -> PathBuf {
    // Prefer ~/.moonfall (same dir as accounts/keys) so login + setup stick together.
    dirs_home().join(".moonfall").join("prefs.json")
}

fn moonfall_prefs_path_legacy() -> PathBuf {
    dirs_home()
        .join("Library")
        .join("Application Support")
        .join("MoonFall")
        .join("prefs.json")
}

fn prefs_says_setup_done(raw: &str) -> bool {
    raw.contains("\"setup_done\":true") || raw.contains("\"setup_done\": true")
}

pub fn setup_done() -> bool {
    for path in [moonfall_prefs_path(), moonfall_prefs_path_legacy()] {
        if let Ok(raw) = fs::read_to_string(path) {
            if prefs_says_setup_done(&raw) {
                return true;
            }
        }
    }
    false
}

fn write_setup_done_flag(path: &PathBuf) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let existing = fs::read_to_string(path).unwrap_or_default();
    let raw = if existing.trim().is_empty() || existing.trim() == "{}" {
        "{\"setup_done\":true}".to_string()
    } else if existing.contains("setup_done") {
        existing
            .replace("\"setup_done\":false", "\"setup_done\":true")
            .replace("\"setup_done\": false", "\"setup_done\":true")
    } else {
        let trimmed = existing.trim_end().trim_end_matches('}');
        let sep = if trimmed.trim_end().ends_with('{') {
            ""
        } else {
            ","
        };
        format!("{trimmed}{sep}\"setup_done\":true}}")
    };
    let _ = fs::write(path, raw);
}

pub fn mark_setup_done() {
    write_setup_done_flag(&moonfall_prefs_path());
    // Keep legacy App Support copy in sync if the folder already exists.
    let legacy = moonfall_prefs_path_legacy();
    if legacy.parent().map(|p| p.is_dir()).unwrap_or(false) || moonfall_prefs_path().exists() {
        write_setup_done_flag(&legacy);
    }
}
