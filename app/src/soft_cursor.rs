//! System-wide soft moon pointer (Freefall-style overlay).
//! The OS arrow is hidden; our PNG follows the mouse on every screen.

#[cfg(target_os = "macos")]
mod ffi {
    use std::os::raw::c_char;
    extern "C" {
        pub fn moonfall_soft_cursor_start(path: *const c_char, hot_x: i32, hot_y: i32);
        pub fn moonfall_soft_cursor_tick();
        pub fn moonfall_soft_cursor_stop();
    }
}

#[cfg(target_os = "macos")]
pub fn start(path: &std::path::Path, hot_x: i32, hot_y: i32) {
    use std::ffi::CString;
    let Ok(c) = CString::new(path.to_string_lossy().as_bytes()) else {
        return;
    };
    unsafe { ffi::moonfall_soft_cursor_start(c.as_ptr(), hot_x, hot_y) };
}

#[cfg(not(target_os = "macos"))]
pub fn start(_path: &std::path::Path, _hot_x: i32, _hot_y: i32) {}

#[cfg(target_os = "macos")]
pub fn tick() {
    unsafe { ffi::moonfall_soft_cursor_tick() };
}

#[cfg(not(target_os = "macos"))]
pub fn tick() {}

#[cfg(target_os = "macos")]
pub fn stop() {
    unsafe { ffi::moonfall_soft_cursor_stop() };
}

#[cfg(not(target_os = "macos"))]
pub fn stop() {}
