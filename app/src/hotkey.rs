//! Control+Space push-to-talk hotkey (Freefall-style).

use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "macos")]
mod ffi {
    extern "C" {
        pub fn moonfall_hotkey_start(on_talk: Option<extern "C" fn(i32)>);
        pub fn moonfall_hotkey_stop();
    }
}

static TALK_DOWN: AtomicBool = AtomicBool::new(false);
static TALK_EDGE: AtomicBool = AtomicBool::new(false);
static LAST_DOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn on_talk(down: i32) {
    let d = down != 0;
    TALK_DOWN.store(d, Ordering::SeqCst);
    TALK_EDGE.store(true, Ordering::SeqCst);
}

#[cfg(target_os = "macos")]
pub fn start() {
    unsafe { ffi::moonfall_hotkey_start(Some(on_talk)) };
}

#[cfg(not(target_os = "macos"))]
pub fn start() {}

pub fn take_edge() -> Option<bool> {
    if !TALK_EDGE.swap(false, Ordering::SeqCst) {
        return None;
    }
    let d = TALK_DOWN.load(Ordering::SeqCst);
    LAST_DOWN.store(d, Ordering::SeqCst);
    Some(d)
}

pub fn is_down() -> bool {
    TALK_DOWN.load(Ordering::SeqCst)
}
