//! Freefall-style tray popover (modes / input / mic) + status item.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[cfg(target_os = "macos")]
mod ffi {
    use std::os::raw::c_char;
    extern "C" {
        pub fn moonfall_tray_start(icon_path: *const c_char, click_wav: *const c_char);
        pub fn moonfall_tray_set_callbacks(
            on_toggle: Option<extern "C" fn(i32)>,
            on_restart: Option<extern "C" fn()>,
            on_quit: Option<extern "C" fn()>,
        );
        pub fn moonfall_tray_set_rich_callbacks(
            on_mode: Option<extern "C" fn(*const c_char)>,
            on_send: Option<extern "C" fn(*const c_char)>,
            on_talk: Option<extern "C" fn(i32)>,
            on_settings: Option<extern "C" fn()>,
        );
        pub fn moonfall_tray_set_visible(visible: i32);
        pub fn moonfall_tray_set_status(status: *const c_char);
        pub fn moonfall_tray_set_brain(brain: *const c_char);
        pub fn moonfall_tray_set_mode(mode: *const c_char);
        pub fn moonfall_tray_stop();
    }
}

static TOGGLE: AtomicBool = AtomicBool::new(false);
static RESTART: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);
pub(crate) static HIDE_REQUEST: AtomicBool = AtomicBool::new(false);
static SETTINGS: AtomicBool = AtomicBool::new(false);
static TALK: AtomicBool = AtomicBool::new(false);
static SHOWN: AtomicBool = AtomicBool::new(false);
static PENDING_MODE: Mutex<Option<String>> = Mutex::new(None);
static PENDING_SEND: Mutex<Option<String>> = Mutex::new(None);

pub(crate) extern "C" fn on_toggle(shown: i32) {
    SHOWN.store(shown != 0, Ordering::SeqCst);
    TOGGLE.store(true, Ordering::SeqCst);
}
pub(crate) extern "C" fn on_restart() {
    RESTART.store(true, Ordering::SeqCst);
}
pub(crate) extern "C" fn on_quit() {
    QUIT.store(true, Ordering::SeqCst);
}
extern "C" fn on_settings() {
    SETTINGS.store(true, Ordering::SeqCst);
}
extern "C" fn on_talk(_down: i32) {
    TALK.store(true, Ordering::SeqCst);
}
extern "C" fn on_mode(mode: *const std::os::raw::c_char) {
    if mode.is_null() {
        return;
    }
    let s = unsafe { CStr::from_ptr(mode) }
        .to_string_lossy()
        .into_owned();
    if let Ok(mut g) = PENDING_MODE.lock() {
        *g = Some(s);
    }
}
extern "C" fn on_send(text: *const std::os::raw::c_char) {
    if text.is_null() {
        return;
    }
    let s = unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned();
    if let Ok(mut g) = PENDING_SEND.lock() {
        *g = Some(s);
    }
}

#[cfg(target_os = "macos")]
pub fn start(icon: &Path, click_wav: &Path) {
    let ic = CString::new(icon.to_string_lossy().as_bytes()).unwrap_or_default();
    let wav = CString::new(click_wav.to_string_lossy().as_bytes()).unwrap_or_default();
    unsafe {
        ffi::moonfall_tray_start(ic.as_ptr(), wav.as_ptr());
        ffi::moonfall_tray_set_callbacks(Some(on_toggle), Some(on_restart), Some(on_quit));
        ffi::moonfall_tray_set_rich_callbacks(
            Some(on_mode),
            Some(on_send),
            Some(on_talk),
            Some(on_settings),
        );
    }
}

#[cfg(windows)]
pub fn start(icon: &Path, _click_wav: &Path) {
    crate::tray_windows::start(icon.with_file_name("tray.ico"));
}
#[cfg(not(any(target_os = "macos", windows)))]
pub fn start(_icon: &Path, _click_wav: &Path) {}
pub fn available() -> bool {
    #[cfg(windows)] { return crate::tray_windows::available(); }
    #[cfg(target_os = "macos")] { return true; }
    #[cfg(not(any(target_os = "macos", windows)))] { false }
}
pub fn take_hide() -> bool { HIDE_REQUEST.swap(false, Ordering::SeqCst) }
pub fn stop() {
    #[cfg(windows)] crate::tray_windows::stop();
    #[cfg(target_os = "macos")] unsafe { ffi::moonfall_tray_stop(); }
}

pub fn take_toggle() -> Option<bool> {
    if TOGGLE.swap(false, Ordering::SeqCst) {
        Some(SHOWN.load(Ordering::SeqCst))
    } else {
        None
    }
}

pub fn take_restart() -> bool {
    RESTART.swap(false, Ordering::SeqCst)
}

pub fn take_quit() -> bool {
    QUIT.swap(false, Ordering::SeqCst)
}

pub fn take_settings() -> bool {
    SETTINGS.swap(false, Ordering::SeqCst)
}

pub fn take_talk() -> bool {
    TALK.swap(false, Ordering::SeqCst)
}

pub fn take_mode() -> Option<String> {
    PENDING_MODE.lock().ok().and_then(|mut g| g.take())
}

pub fn take_send() -> Option<String> {
    PENDING_SEND.lock().ok().and_then(|mut g| g.take())
}

pub fn set_visible(v: bool) {
    #[cfg(target_os = "macos")]
    unsafe {
        ffi::moonfall_tray_set_visible(if v { 1 } else { 0 });
    }
    SHOWN.store(v, Ordering::SeqCst);
}

pub fn set_status(s: &str) {
    #[cfg(target_os = "macos")]
    {
        if let Ok(c) = CString::new(s) {
            unsafe { ffi::moonfall_tray_set_status(c.as_ptr()) };
        }
    }
}

pub fn set_brain(s: &str) {
    #[cfg(target_os = "macos")]
    {
        if let Ok(c) = CString::new(s) {
            unsafe { ffi::moonfall_tray_set_brain(c.as_ptr()) };
        }
    }
}

pub fn set_mode(s: &str) {
    #[cfg(target_os = "macos")]
    {
        if let Ok(c) = CString::new(s) {
            unsafe { ffi::moonfall_tray_set_mode(c.as_ptr()) };
        }
    }
}
