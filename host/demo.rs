use mui_runtime::native::SignalBridge;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// --- Process list (kernel32 Toolhelp) to confirm Calculator really opened ---

#[cfg(target_os = "windows")]
const TH32CS_SNAPPROCESS: u32 = 0x2;
#[cfg(target_os = "windows")]
const INVALID_HANDLE_VALUE: isize = -1;

#[cfg(target_os = "windows")]
#[repr(C)]
struct ProcessEntry32W {
    size: u32,
    usage: u32,
    process_id: u32,
    default_heap_id: usize,
    module_id: u32,
    threads: u32,
    parent_process_id: u32,
    pri_class_base: i32,
    flags: u32,
    exe_file: [u16; 260],
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> isize;
    fn Process32FirstW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}

/// Calculator is a Store app (CalculatorApp.exe); older Windows builds ship win32calc.exe.
#[cfg(target_os = "windows")]
const CALCULATOR_EXES: [&str; 2] = ["calculatorapp.exe", "win32calc.exe"];

#[cfg(target_os = "windows")]
fn calculator_running() -> bool {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return false;
    }
    let mut entry: ProcessEntry32W = unsafe { std::mem::zeroed() };
    entry.size = std::mem::size_of::<ProcessEntry32W>() as u32;
    let mut found = false;
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while ok && !found {
        let len = entry.exe_file.iter().position(|&c| c == 0).unwrap_or(260);
        let name = String::from_utf16_lossy(&entry.exe_file[..len]).to_ascii_lowercase();
        found = CALCULATOR_EXES.contains(&name.as_str());
        ok = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snapshot) };
    found
}

#[cfg(not(target_os = "windows"))]
fn calculator_running() -> bool {
    Command::new("pgrep")
        .args(["-i", "calc"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

// --- Final test: "abre a Calculadora" ---

enum DemoResult {
    Succeeded,
    ActionDidNotRun,
    ActionFailed,
}

impl DemoResult {
    fn message(&self) -> &'static str {
        match self {
            Self::Succeeded => "A Calculadora foi aberta pelo Versailles.",
            Self::ActionDidNotRun => {
                "A ação não rodou. Tente de novo ou use Pular teste para continuar e refazer depois nos Ajustes."
            }
            Self::ActionFailed => {
                "A ação rodou, mas a Calculadora não abriu. Confira se ela está instalada e tente de novo."
            }
        }
    }
}

fn run_demo() -> DemoResult {
    let launched = Command::new("calc.exe")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if launched.is_err() {
        return DemoResult::ActionDidNotRun;
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if calculator_running() {
            return DemoResult::Succeeded;
        }
        thread::sleep(Duration::from_millis(200));
    }
    DemoResult::ActionFailed
}

#[derive(Default)]
pub struct DemoHost {
    pending: Option<Arc<Mutex<Option<DemoResult>>>>,
}

impl DemoHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if let Some(slot) = &self.pending {
            match slot.lock().ok().and_then(|mut g| g.take()) {
                Some(result) => {
                    self.pending = None;
                    b.set_i32("demoRunning", 0);
                    b.set_i32("demoDone", i32::from(matches!(result, DemoResult::Succeeded)));
                    b.set("demoNote", result.message());
                }
                None => b.keep_animating(),
            }
        }

        if b.get_i32("demoAction") == 0 {
            return;
        }
        b.set_i32("demoAction", 0);
        if self.pending.is_some() {
            return;
        }
        let slot = Arc::new(Mutex::new(None));
        let out = slot.clone();
        thread::spawn(move || {
            let result = run_demo();
            if let Ok(mut g) = out.lock() {
                *g = Some(result);
            }
        });
        self.pending = Some(slot);
        b.set_i32("demoRunning", 1);
        b.set_i32("demoDone", 0);
        b.set("demoNote", "Abrindo a Calculadora…");
        b.keep_animating();
    }
}
