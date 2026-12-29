//! In-process MocidaUI renderer for Mikasa's `UiHost`.
//!
//! The renderer runs on its own thread. Inside each tick it hands its signal bridge to the
//! caller and waits until the caller asks for the next tick, so only one side touches the
//! signals at a time.

use mui_runtime::native::{self, Options, Outcome, SignalBridge};
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};

enum Phase {
    Idle,
    Running,
    Tick(usize),
    Closed,
}

struct Shared {
    phase: Phase,
    error: String,
    job: Option<(usize, i64)>,
    done: Option<i64>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { phase: Phase::Idle, error: String::new(), job: None, done: None });
static CHANGED: Condvar = Condvar::new();

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    if len == 0 || ptr.is_null() {
        return "";
    }
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("")
}

fn render(path: PathBuf, hidden: bool) -> Result<(), String> {
    let source = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    mui_runtime::validate_source(&source)?;
    let doc = mui_syntax::parse(&source);
    let entry = mui_runtime::entry_view(&doc).ok_or("missing entry view")?;
    let cfg = mui_runtime::window_config(&doc, &entry.name);
    let mut tick = |bridge: &mut SignalBridge<'_>| {
        let mut s = shared();
        s.phase = Phase::Tick(bridge as *mut SignalBridge<'_> as usize);
        CHANGED.notify_all();
        while matches!(s.phase, Phase::Tick(_)) {
            if let Some((at, value)) = s.job.take() {
                drop(s);
                let call: extern "system" fn(i64) -> i64 = unsafe { std::mem::transmute(at) };
                let out = call(value);
                s = shared();
                s.done = Some(out);
                CHANGED.notify_all();
                continue;
            }
            s = CHANGED.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    };
    let mut poll = || false;
    let options = Options {
        base_dir: path.parent(),
        seed: None,
        hidden,
        probe: false,
        on_ready: None,
        on_poll: Some(&mut poll),
        on_tick: Some(&mut tick),
    };
    match unsafe { native::try_run_layered(&doc, &cfg, options) }? {
        Outcome::Closed { .. } => Ok(()),
        Outcome::Unsupported(reason) => Err(reason),
        Outcome::Reload(_) => Err("unexpected reload".into()),
    }
}

/// Starts the renderer. 0 on success.
#[no_mangle]
pub unsafe extern "C" fn mui_host_start(path: *const u8, len: usize, hidden: i32) -> i32 {
    let path = PathBuf::from(text(path, len));
    {
        let mut s = shared();
        if !matches!(s.phase, Phase::Idle) {
            return -1;
        }
        s.phase = Phase::Running;
    }
    let spawned = std::thread::Builder::new().name("mui-host".into()).stack_size(16 << 20).spawn(move || {
        let result = std::panic::catch_unwind(|| render(path, hidden != 0))
            .unwrap_or_else(|_| Err("the renderer stopped unexpectedly".into()));
        let mut s = shared();
        if let Err(e) = result {
            s.error = e;
        }
        s.phase = Phase::Closed;
        CHANGED.notify_all();
    });
    if spawned.is_err() {
        shared().phase = Phase::Closed;
        return -1;
    }
    0
}

/// Ends the current tick and waits for the next one. 1 while open, 0 once closed.
#[no_mangle]
pub extern "C" fn mui_host_next() -> i32 {
    let mut s = shared();
    if matches!(s.phase, Phase::Tick(_)) {
        s.phase = Phase::Running;
        CHANGED.notify_all();
    }
    loop {
        match s.phase {
            Phase::Tick(_) => return 1,
            Phase::Running => s = CHANGED.wait(s).unwrap_or_else(|e| e.into_inner()),
            Phase::Idle | Phase::Closed => return 0,
        }
    }
}

fn with_bridge<T>(fallback: T, f: impl FnOnce(&mut SignalBridge<'_>) -> T) -> T {
    let s = shared();
    match s.phase {
        // The renderer thread is parked until `mui_host_next`, which only the caller invokes.
        Phase::Tick(ptr) => f(unsafe { &mut *(ptr as *mut SignalBridge<'_>) }),
        _ => fallback,
    }
}

#[no_mangle]
pub unsafe extern "C" fn mui_host_get_i32(name: *const u8, len: usize) -> i32 {
    let name = text(name, len);
    with_bridge(0, |b| b.get_i32(name))
}

#[no_mangle]
pub unsafe extern "C" fn mui_host_set_i32(name: *const u8, len: usize, value: i32) {
    let name = text(name, len);
    with_bridge((), |b| b.set_i32(name, value));
}

/// The value stays valid until the next change or tick.
#[no_mangle]
pub unsafe extern "C" fn mui_host_get(name: *const u8, len: usize, out_len: *mut usize) -> *const u8 {
    let name = text(name, len);
    let (ptr, size) = with_bridge((std::ptr::null(), 0), |b| match b.get(name) {
        Some(v) => (v.as_ptr(), v.len()),
        None => (std::ptr::null(), 0),
    });
    *out_len = size;
    ptr
}

#[no_mangle]
pub unsafe extern "C" fn mui_host_set(name: *const u8, len: usize, value: *const u8, value_len: usize) {
    let name = text(name, len);
    let value = text(value, value_len);
    with_bridge((), |b| b.set(name, value));
}

#[no_mangle]
pub extern "C" fn mui_host_animate() {
    with_bridge((), |b| b.keep_animating());
}

#[no_mangle]
pub unsafe extern "C" fn mui_host_error(out_len: *mut usize) -> *const u8 {
    let s = shared();
    *out_len = s.error.len();
    s.error.as_ptr()
}

/// Runs `at(value)` on the renderer thread during a tick and returns its result.
#[no_mangle]
pub extern "C" fn mui_host_call(at: usize, value: i64) -> i64 {
    let mut s = shared();
    if at == 0 || !matches!(s.phase, Phase::Tick(_)) {
        return -1;
    }
    s.done = None;
    s.job = Some((at, value));
    CHANGED.notify_all();
    loop {
        if let Some(out) = s.done.take() {
            return out;
        }
        s = CHANGED.wait(s).unwrap_or_else(|e| e.into_inner());
    }
}
mod pill;
mod overlay;
