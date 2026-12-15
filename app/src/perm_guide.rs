//! Floating drag-to-allow guide over macOS System Settings (Grok Build style).

#[cfg(target_os = "macos")]
mod ffi {
    use std::os::raw::c_char;
    extern "C" {
        pub fn moonfall_perm_guide_show(
            kind: *const c_char,
            app_path: *const c_char,
            app_name: *const c_char,
        );
        pub fn moonfall_perm_guide_hide();
        pub fn moonfall_perm_guide_tick();
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    Accessibility,
    ScreenRecording,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Accessibility => "accessibility",
            Kind::ScreenRecording => "screen",
        }
    }
}

#[cfg(target_os = "macos")]
pub fn show(kind: Kind, app_path: &std::path::Path, app_name: &str) {
    use std::ffi::CString;
    let Ok(k) = CString::new(kind.as_str()) else {
        return;
    };
    let Ok(p) = CString::new(app_path.to_string_lossy().as_bytes()) else {
        return;
    };
    let Ok(n) = CString::new(app_name) else {
        return;
    };
    unsafe { ffi::moonfall_perm_guide_show(k.as_ptr(), p.as_ptr(), n.as_ptr()) };
}

#[cfg(not(target_os = "macos"))]
pub fn show(_kind: Kind, _app_path: &std::path::Path, _app_name: &str) {}

#[cfg(target_os = "macos")]
pub fn hide() {
    unsafe { ffi::moonfall_perm_guide_hide() };
}

#[cfg(not(target_os = "macos"))]
pub fn hide() {}

#[cfg(target_os = "macos")]
pub fn tick() {
    unsafe { ffi::moonfall_perm_guide_tick() };
}

#[cfg(not(target_os = "macos"))]
pub fn tick() {}

/// Best-effort path to the running .app bundle (or executable for unpackaged runs).
pub fn host_app_path() -> std::path::PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(exe) = std::env::current_exe() {
            // .../MoonFall.app/Contents/MacOS/MoonFall → MoonFall.app
            if let Some(macos) = exe.parent() {
                if let Some(contents) = macos.parent() {
                    if let Some(app) = contents.parent() {
                        if app.extension().and_then(|e| e.to_str()) == Some("app") {
                            return app.to_path_buf();
                        }
                    }
                }
            }
            return exe;
        }
    }
    std::path::PathBuf::from("/Applications/MoonFall.app")
}
