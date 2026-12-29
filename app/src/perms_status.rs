//! Poll macOS TCC permission state for the UI.

#[cfg(target_os = "macos")]
mod ffi {
    extern "C" {
        pub fn moonfall_perm_accessibility_ok() -> i32;
        pub fn moonfall_perm_screen_ok() -> i32;
    }
}

#[cfg(target_os = "macos")]
pub fn accessibility_ok() -> bool {
    unsafe { ffi::moonfall_perm_accessibility_ok() != 0 }
}

#[cfg(not(target_os = "macos"))]
pub fn accessibility_ok() -> bool {
    cfg!(windows)
}

#[cfg(target_os = "macos")]
pub fn screen_ok() -> bool {
    unsafe { ffi::moonfall_perm_screen_ok() != 0 }
}

#[cfg(not(target_os = "macos"))]
pub fn screen_ok() -> bool {
    cfg!(windows)
}
