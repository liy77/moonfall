//! Cross-platform mouse/keyboard injection for MoonFall Drive mode.
//! macOS: Quartz via python3 / osascript. Windows: SendInput via PowerShell.

use std::process::Command;

#[cfg(target_os = "macos")]
fn move_to(x: f64, y: f64) -> bool {
    let script = format!(
        "import Quartz; Quartz.CGWarpMouseCursorPosition(({}, {}))",
        x, y
    );
    Command::new("python3")
        .args(["-c", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn click_at(x: f64, y: f64, button: &str) -> bool {
    let right = button == "right";
    let script = format!(
        r#"
import Quartz, time
Quartz.CGWarpMouseCursorPosition(({x}, {y}))
btn = Quartz.kCGMouseButtonRight if {right} else Quartz.kCGMouseButtonLeft
down = Quartz.kCGEventRightMouseDown if {right} else Quartz.kCGEventLeftMouseDown
up = Quartz.kCGEventRightMouseUp if {right} else Quartz.kCGEventLeftMouseUp
for ev in (down, up):
    e = Quartz.CGEventCreateMouseEvent(None, ev, ({x}, {y}), btn)
    Quartz.CGEventPost(Quartz.kCGHIDEventTap, e)
    time.sleep(0.02)
"#,
        x = x,
        y = y,
        right = if right { "True" } else { "False" }
    );
    Command::new("python3")
        .args(["-c", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn type_text(text: &str) -> bool {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "tell application \"System Events\" to keystroke \"{}\"",
        escaped
    );
    Command::new("osascript")
        .args(["-e", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn press_key(combo: &str) -> bool {
    let parts: Vec<&str> = combo.split('+').map(|s| s.trim()).collect();
    let key = parts.last().copied().unwrap_or("");
    let mut using = Vec::new();
    for p in &parts[..parts.len().saturating_sub(1)] {
        match p.to_lowercase().as_str() {
            "cmd" | "command" | "meta" => using.push("command down"),
            "shift" => using.push("shift down"),
            "alt" | "option" => using.push("option down"),
            "ctrl" | "control" => using.push("control down"),
            _ => {}
        }
    }
    let using_clause = if using.is_empty() {
        String::new()
    } else {
        format!(" using {{{}}}", using.join(", "))
    };
    let kl = key.to_lowercase();
    let script = match kl.as_str() {
        "return" | "enter" => format!(
            "tell application \"System Events\" to key code 36{}",
            using_clause
        ),
        "escape" | "esc" => format!(
            "tell application \"System Events\" to key code 53{}",
            using_clause
        ),
        "tab" => format!(
            "tell application \"System Events\" to key code 48{}",
            using_clause
        ),
        "space" => format!(
            "tell application \"System Events\" to key code 49{}",
            using_clause
        ),
        other if other.len() == 1 => format!(
            "tell application \"System Events\" to keystroke \"{}\"{}",
            other, using_clause
        ),
        _ => format!(
            "tell application \"System Events\" to keystroke \"{}\"{}",
            key, using_clause
        ),
    };
    Command::new("osascript")
        .args(["-e", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn scroll_by(dx: f64, dy: f64) -> bool {
    let script = format!(
        "import Quartz; e=Quartz.CGEventCreateScrollWheelEvent(None, Quartz.kCGScrollEventUnitLine, 2, int({}), int({})); Quartz.CGEventPost(Quartz.kCGHIDEventTap, e)",
        -dy / 20.0,
        -dx / 20.0
    );
    Command::new("python3")
        .args(["-c", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn open_app(name: &str) -> bool {
    Command::new("open")
        .args(["-a", name])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn move_to(x: f64, y: f64) -> bool {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point([int]{}, [int]{})",
        x, y
    );
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn click_at(x: f64, y: f64, button: &str) -> bool {
    if !move_to(x, y) {
        return false;
    }
    let (down, up) = if button == "right" {
        ("0x0008", "0x0010")
    } else {
        ("0x0002", "0x0004")
    };
    let script = format!(
        "Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class M {{ [DllImport(\"user32.dll\")] public static extern void mouse_event(int f,int a,int b,int c,int d); }}'; [M]::mouse_event({down},0,0,0,0); [M]::mouse_event({up},0,0,0,0)"
    );
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn send_keys(keys: &str) -> bool {
    Command::new("powershell")
        .env("MOONFALL_SEND_KEYS", keys)
        .args(["-NoProfile", "-NonInteractive", "-Command", "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait($env:MOONFALL_SEND_KEYS)"])
        .status().map(|s| s.success()).unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn type_text(text: &str) -> bool {
    let mut escaped = String::new();
    for ch in text.chars() {
        match ch {
            '+' | '^' | '%' | '~' | '(' | ')' | '[' | ']' | '{' | '}' => {
                escaped.push('{');
                escaped.push(ch);
                escaped.push('}');
            }
            '\n' => escaped.push_str("{ENTER}"),
            '\r' => {}
            _ => escaped.push(ch),
        }
    }
    send_keys(&escaped)
}

#[cfg(target_os = "windows")]
fn press_key(combo: &str) -> bool {
    let parts: Vec<_> = combo.split('+').map(str::trim).collect();
    let Some((key, modifiers)) = parts.split_last() else {
        return false;
    };
    let mut sequence = String::new();
    for modifier in modifiers {
        match modifier.to_lowercase().as_str() {
            "cmd" | "ctrl" | "control" => sequence.push('^'),
            "alt" => sequence.push('%'),
            "shift" => sequence.push('+'),
            _ => return false,
        }
    }
    match key.to_lowercase().as_str() {
        "return" | "enter" => sequence.push_str("{ENTER}"),
        "escape" | "esc" => sequence.push_str("{ESC}"),
        "tab" => sequence.push_str("{TAB}"),
        "space" => sequence.push(' '),
        "backspace" => sequence.push_str("{BACKSPACE}"),
        "delete" => sequence.push_str("{DELETE}"),
        "up" | "down" | "left" | "right" => {
            sequence.push_str(&format!("{{{}}}", key.to_uppercase()))
        }
        key if key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()) => {
            sequence.push_str(key)
        }
        _ => return false,
    }
    send_keys(&sequence)
}

#[cfg(target_os = "windows")]
fn scroll_by(_dx: f64, dy: f64) -> bool {
    let clicks = (-dy / 40.0) as i32;
    let script = format!(
        "Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class M {{ [DllImport(\"user32.dll\")] public static extern void mouse_event(int f,int a,int b,int c,int d); }}'; [M]::mouse_event(0x0800,0,0,{} * 120,0)",
        clicks
    );
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn open_app(name: &str) -> bool {
    Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("Start-Process '{}'", name.replace('\'', "''")),
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn move_to(_: f64, _: f64) -> bool {
    false
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn click_at(_: f64, _: f64, _: &str) -> bool {
    false
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn type_text(_: &str) -> bool {
    false
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn press_key(_: &str) -> bool {
    false
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn scroll_by(_: f64, _: f64) -> bool {
    false
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn open_app(_: &str) -> bool {
    false
}

pub fn act_move(x: f64, y: f64) -> bool {
    move_to(x, y)
}
pub fn act_click(x: f64, y: f64, button: &str) -> bool {
    click_at(x, y, button)
}
pub fn act_type(text: &str) -> bool {
    type_text(text)
}
pub fn act_press(key: &str) -> bool {
    press_key(key)
}
pub fn act_scroll(dx: f64, dy: f64) -> bool {
    scroll_by(dx, dy)
}
pub fn act_open(name: &str) -> bool {
    open_app(name)
}
pub fn act_wait(ms: i64) -> bool {
    std::thread::sleep(std::time::Duration::from_millis(ms.clamp(0, 10_000) as u64));
    true
}
