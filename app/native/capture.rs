//! Screen capture helpers — returns a short text hint + optional JPEG path.
//! Full pixel pipelines vary by OS; we capture a downscaled JPEG when tools exist.

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn tmp_jpeg() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dir = std::env::temp_dir();
    dir.join(format!("moonfall-frame-{}.jpg", ms))
        .to_string_lossy()
        .into_owned()
}

/// Grab a JPEG screenshot. Returns path or "" on failure.
pub fn capture_jpeg_path() -> String {
    let path = tmp_jpeg();

    #[cfg(target_os = "macos")]
    {
        // screencapture: -x silent, -t jpg, -C capture cursor optional omitted
        let ok = Command::new("screencapture")
            .args(["-x", "-t", "jpg", &path])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && std::path::Path::new(&path).is_file() {
            return path;
        }
    }

    #[cfg(target_os = "windows")]
    {
        let script = format!(
            r#"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$bmp.Save('{}', [System.Drawing.Imaging.ImageFormat]::Jpeg)
$g.Dispose(); $bmp.Dispose()
"#,
            path.replace('\\', "\\\\")
        );
        let ok = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && std::path::Path::new(&path).is_file() {
            return path;
        }
    }

    String::new()
}

/// Short hint for the planner when we cannot send image bytes to Cursor yet.
pub fn capture_hint() -> String {
    let path = capture_jpeg_path();
    if path.is_empty() {
        return "screen: capture unavailable".into();
    }
    let meta = std::fs::metadata(&path)
        .map(|m| m.len())
        .unwrap_or(0);
    format!("screen: latest frame saved at {} ({} bytes). Infer UI from user intent.", path, meta)
}
