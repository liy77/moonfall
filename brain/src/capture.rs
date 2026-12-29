//! Screen capture helpers. Captures a JPEG for the planner and removes it after use.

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
            path.replace('\'', "''")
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

/// Read the physical dimensions from a JPEG SOF marker, without decoding pixels.
pub fn jpeg_dimensions(path: &str) -> Option<(u32, u32)> {
    let data = std::fs::read(path).ok()?;
    jpeg_dimensions_bytes(&data)
}
fn jpeg_dimensions_bytes(data: &[u8]) -> Option<(u32, u32)> {
    if !data.starts_with(&[0xff, 0xd8]) { return None; }
    let mut i = 2;
    while i + 3 < data.len() {
        if data[i] != 0xff { return None; }
        while i < data.len() && data[i] == 0xff { i += 1; }
        let marker = *data.get(i)?; i += 1;
        if marker == 0xd9 || marker == 0xda { return None; }
        if marker == 0x01 || (0xd0..=0xd8).contains(&marker) { continue; }
        let len = u16::from_be_bytes([*data.get(i)?, *data.get(i+1)?]) as usize;
        if len < 2 || i.checked_add(len)? > data.len() { return None; }
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            if len < 7 { return None; }
            let h = u16::from_be_bytes([data[i+3],data[i+4]]) as u32;
            let w = u16::from_be_bytes([data[i+5],data[i+6]]) as u32;
            return if w > 0 && h > 0 { Some((w,h)) } else { None };
        }
        i += len;
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_jpeg_dimensions_and_rejects_truncation() {
        let data = [0xff,0xd8,0xff,0xc0,0,7,8,0x05,0xa0,0x0d,0x70];
        assert_eq!(super::jpeg_dimensions_bytes(&data),Some((3440,1440)));
        assert_eq!(super::jpeg_dimensions_bytes(&data[..8]),None);
    }
    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn captures_a_real_jpeg() {
        let path = super::capture_jpeg_path();
        assert!(!path.is_empty(), "screen capture failed");
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(bytes.starts_with(&[0xff, 0xd8, 0xff]));
    }
}
