//! Windows accessibility for the agent: reads the window in front through UI Automation into a
//! planner snapshot, and acts on it with UIA patterns and synthetic input. Runs only on the
//! agent's worker thread (MTA). Screen text is never logged.

#[cfg(target_os = "windows")]
mod win {
use crate::planner::{Element, Snapshot, Target};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_I4};
use windows::Win32::UI::Accessibility::*;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    data: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeyInput {
    vk: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
union InputUnion {
    mouse: MouseInput,
    key: KeyInput,
}

#[repr(C)]
struct Input {
    kind: u32,
    u: InputUnion,
}

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
    fn GetDesktopWindow() -> isize;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn GetWindowTextW(hwnd: isize, buf: *mut u16, len: i32) -> i32;
    fn GetAncestor(hwnd: isize, flags: u32) -> isize;
    fn IsWindow(hwnd: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SetThreadDpiAwarenessContext(context: isize) -> isize;
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn GetDoubleClickTime() -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(process: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    fn CloseHandle(handle: isize) -> i32;
    fn GetCurrentProcessId() -> u32;
}

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_EXTENDEDKEY: u32 = 0x1;
const KEYEVENTF_KEYUP: u32 = 0x2;
const KEYEVENTF_UNICODE: u32 = 0x4;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x2;
const MOUSEEVENTF_LEFTUP: u32 = 0x4;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x8;
const MOUSEEVENTF_RIGHTUP: u32 = 0x10;
const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x20;
const MOUSEEVENTF_MIDDLEUP: u32 = 0x40;
const MOUSEEVENTF_WHEEL: u32 = 0x800;
const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
const MOUSEEVENTF_MOVE: u32 = 0x1;
const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;
const SM_CXVIRTUALSCREEN: i32 = 78;
const SM_CYVIRTUALSCREEN: i32 = 79;
const GA_ROOT: u32 = 2;
const SW_RESTORE: i32 = 9;
const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;
const SWP_SHOWWINDOW: u32 = 0x40;
const SWP_HIDEWINDOW: u32 = 0x80;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const VK_ESCAPE: i32 = 0x1b;

/// Raw elements read per window before filtering; big pages stay bounded.
const MAX_RAW: i32 = 4000;
const MAX_KEPT: usize = 900;

pub fn init_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        // UI Automation reports physical pixels; the cursor must be placed in the same ones.
        SetThreadDpiAwarenessContext(crate::cursor::PER_MONITOR_AWARE_V2);
    }
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() }
}

/// The whole desktop, for a picture when no window is in front.
pub fn desktop() -> isize {
    unsafe { GetDesktopWindow() }
}

pub fn own_process() -> u32 {
    unsafe { GetCurrentProcessId() }
}

pub fn window_process(hwnd: isize) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

pub fn root(hwnd: isize) -> isize {
    let r = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if r == 0 { hwnd } else { r }
}

pub fn is_window(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 }
}

pub fn window_title(hwnd: isize) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Executable name in lower case without ".exe" ("chrome", "msedge", "explorer").
pub fn process_name(pid: u32) -> String {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle == 0 {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        let file = path.rsplit('\\').next().unwrap_or("");
        file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file).to_lowercase()
    }
}

/// Esc pressed by the person since the last call (cancels the turn).
pub fn escape_pressed() -> bool {
    unsafe { GetAsyncKeyState(VK_ESCAPE) as u16 & 0x8000 != 0 }
}

#[allow(non_upper_case_globals)]
fn role(control: UIA_CONTROLTYPE_ID) -> &'static str {
    match control {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_ComboBoxControlTypeId => "comboBox",
        UIA_EditControlTypeId => "textField",
        UIA_HyperlinkControlTypeId => "link",
        UIA_ImageControlTypeId => "image",
        UIA_ListItemControlTypeId => "listItem",
        UIA_ListControlTypeId => "list",
        UIA_MenuControlTypeId => "menu",
        UIA_MenuBarControlTypeId => "menuBar",
        UIA_MenuItemControlTypeId => "menuItem",
        UIA_ProgressBarControlTypeId => "progressIndicator",
        UIA_RadioButtonControlTypeId => "radio",
        UIA_ScrollBarControlTypeId => "scrollBar",
        UIA_SliderControlTypeId => "slider",
        UIA_SpinnerControlTypeId => "spinner",
        UIA_StatusBarControlTypeId => "statusBar",
        UIA_TabControlTypeId => "tabGroup",
        UIA_TabItemControlTypeId => "tab",
        UIA_TextControlTypeId => "staticText",
        UIA_ToolBarControlTypeId => "toolbar",
        UIA_ToolTipControlTypeId => "tooltip",
        UIA_TreeControlTypeId => "outline",
        UIA_TreeItemControlTypeId => "treeItem",
        UIA_DataGridControlTypeId | UIA_TableControlTypeId => "table",
        UIA_DataItemControlTypeId => "row",
        UIA_DocumentControlTypeId => "document",
        UIA_WindowControlTypeId => "window",
        UIA_HeaderControlTypeId => "header",
        UIA_HeaderItemControlTypeId => "cell",
        UIA_TitleBarControlTypeId => "titleBar",
        UIA_SeparatorControlTypeId => "separator",
        UIA_ThumbControlTypeId => "thumb",
        UIA_CalendarControlTypeId => "calendar",
        UIA_AppBarControlTypeId => "toolbar",
        _ => "group",
    }
}

fn variant_string(v: &VARIANT) -> Option<String> {
    unsafe {
        if v.vt() == VT_BSTR {
            let s = v.Anonymous.Anonymous.Anonymous.bstrVal.to_string();
            Some(s)
        } else {
            None
        }
    }
}

fn variant_bool(v: &VARIANT) -> bool {
    unsafe { v.vt() == VT_BOOL && v.Anonymous.Anonymous.Anonymous.boolVal.0 != 0 }
}

fn variant_i32(v: &VARIANT) -> Option<i32> {
    unsafe { (v.vt() == VT_I4).then(|| v.Anonymous.Anonymous.Anonymous.lVal) }
}

pub struct Observer {
    automation: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    condition: IUIAutomationCondition,
}

/// One read of a window: the snapshot the planner sees and the live elements behind it.
pub struct Live {
    pub snapshot: Snapshot,
    pub hwnd: isize,
    elements: Vec<IUIAutomationElement>,
    /// (text, hidden) pairs for the injection detector.
    pub texts: Vec<(String, bool)>,
}

const PROPS: [UIA_PROPERTY_ID; 16] = [
    UIA_NamePropertyId,
    UIA_ControlTypePropertyId,
    UIA_BoundingRectanglePropertyId,
    UIA_IsEnabledPropertyId,
    UIA_HasKeyboardFocusPropertyId,
    UIA_IsOffscreenPropertyId,
    UIA_IsPasswordPropertyId,
    UIA_ValueValuePropertyId,
    UIA_ValueIsReadOnlyPropertyId,
    UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsTogglePatternAvailablePropertyId,
    UIA_IsExpandCollapsePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId,
    UIA_IsSelectionItemPatternAvailablePropertyId,
    UIA_SelectionItemIsSelectedPropertyId,
    UIA_ToggleToggleStatePropertyId,
];

impl Observer {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(|e| format!("UI Automation: {e}"))?;
            let cache = automation.CreateCacheRequest().map_err(|e| e.to_string())?;
            for p in PROPS {
                cache.AddProperty(p).map_err(|e| e.to_string())?;
            }
            let condition = automation.ControlViewCondition().map_err(|e| e.to_string())?;
            Ok(Self { automation, cache, condition })
        }
    }

    pub fn observe(&self, hwnd: isize) -> Result<Live, String> {
        let hwnd = root(hwnd);
        let pid = window_process(hwnd);
        let mut snapshot = Snapshot { app: process_name(pid), window: window_title(hwnd), ..Default::default() };
        let mut live = Live { snapshot: Snapshot::default(), hwnd, elements: Vec::new(), texts: Vec::new() };
        live.texts.push((snapshot.window.clone(), false));
        let mut window_rect = Rect::default();
        unsafe { GetWindowRect(hwnd, &mut window_rect) };
        unsafe {
            let root_el = self
                .automation
                .ElementFromHandle(HWND(hwnd as *mut _))
                .map_err(|_| "Não consegui ler essa janela.".to_owned())?;
            let all = root_el
                .FindAllBuildCache(TreeScope_Descendants, &self.condition, &self.cache)
                .map_err(|_| "Não consegui ler essa janela.".to_owned())?;
            let count = all.Length().unwrap_or(0);
            snapshot.truncated = count > MAX_RAW;
            for i in 0..count.min(MAX_RAW) {
                let Ok(el) = all.GetElement(i) else { continue };
                let control = el.CachedControlType().unwrap_or(UIA_CustomControlTypeId);
                let role = role(control);
                let name = el.CachedName().map(|b| b.to_string()).unwrap_or_default();
                let r = el.CachedBoundingRectangle().unwrap_or_default();
                let rect = (r.left, r.top, r.right, r.bottom);
                let empty = r.right - r.left <= 1 || r.bottom - r.top <= 1;
                let offscreen = el.CachedIsOffscreen().map(|b| b.as_bool()).unwrap_or(false);
                let outside = r.right < window_rect.left || r.left > window_rect.right || r.bottom < window_rect.top || r.top > window_rect.bottom;
                let get = |p| el.GetCachedPropertyValue(p).unwrap_or_default();
                let password = el.CachedIsPassword().map(|b| b.as_bool()).unwrap_or(false);
                let value_available = variant_bool(&get(UIA_IsValuePatternAvailablePropertyId));
                let read_only = variant_bool(&get(UIA_ValueIsReadOnlyPropertyId));
                let value = if value_available && !password { variant_string(&get(UIA_ValueValuePropertyId)) } else { None };
                let hidden = empty || offscreen || outside;
                if !name.trim().is_empty() {
                    live.texts.push((name.clone(), hidden));
                }
                if let Some(v) = &value {
                    if !v.trim().is_empty() && role != "textField" {
                        live.texts.push((v.clone(), hidden));
                    }
                }
                let structural = matches!(role, "group" | "window" | "titleBar" | "separator" | "thumb" | "scrollBar" | "header" | "list" | "outline" | "table" | "menuBar" | "toolbar" | "tabGroup" | "statusBar" | "progressIndicator" | "image" | "tooltip");
                if empty || (structural && name.trim().is_empty()) || (role == "staticText" && name.trim().is_empty()) {
                    continue;
                }
                if live.elements.len() >= MAX_KEPT {
                    snapshot.truncated = true;
                    continue;
                }
                let mut actions = Vec::new();
                if variant_bool(&get(UIA_IsInvokePatternAvailablePropertyId)) {
                    actions.push("press");
                }
                if variant_bool(&get(UIA_IsTogglePatternAvailablePropertyId)) {
                    actions.push("toggle");
                }
                if variant_bool(&get(UIA_IsExpandCollapsePatternAvailablePropertyId)) {
                    actions.push("expand");
                }
                if variant_bool(&get(UIA_IsSelectionItemPatternAvailablePropertyId)) {
                    actions.push("select");
                }
                if value_available && !read_only {
                    actions.push("set-value");
                }
                let selected = variant_bool(&get(UIA_SelectionItemIsSelectedPropertyId))
                    || variant_i32(&get(UIA_ToggleToggleStatePropertyId)) == Some(1);
                snapshot.elements.push(Element {
                    role: role.to_owned(),
                    name,
                    value,
                    enabled: el.CachedIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
                    focused: el.CachedHasKeyboardFocus().map(|b| b.as_bool()).unwrap_or(false),
                    selected,
                    offscreen: offscreen || outside,
                    password,
                    actions,
                    rect,
                });
                live.elements.push(el);
            }
        }
        live.snapshot = snapshot;
        Ok(live)
    }
}

// --- Input ---

fn send(inputs: &[Input]) -> bool {
    let n = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<Input>() as i32) };
    n as usize == inputs.len()
}

fn key(vk: u16, up: bool) -> Input {
    let extended = matches!(vk, 0x21..=0x28 | 0x2d | 0x2e | 0x5b | 0x5c | 0x6f | 0x90);
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    Input { kind: INPUT_KEYBOARD, u: InputUnion { key: KeyInput { vk, scan: 0, flags, time: 0, extra: 0 } } }
}

fn unicode(unit: u16, up: bool) -> Input {
    let flags = KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 };
    Input { kind: INPUT_KEYBOARD, u: InputUnion { key: KeyInput { vk: 0, scan: unit, flags, time: 0, extra: 0 } } }
}

fn mouse(flags: u32, data: i32) -> Input {
    Input { kind: INPUT_MOUSE, u: InputUnion { mouse: MouseInput { dx: 0, dy: 0, data: data as u32, flags, time: 0, extra: 0 } } }
}

/// A button event pinned to a screen point, so it lands there even once the pointer moves on.
fn mouse_at(flags: u32, x: i32, y: i32) -> Input {
    let (left, top) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2), GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2)) };
    let dx = ((x - left) as i64 * 65535 / (w - 1) as i64) as i32;
    let dy = ((y - top) as i64 * 65535 / (h - 1) as i64) as i32;
    let flags = flags | MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    Input { kind: INPUT_MOUSE, u: InputUnion { mouse: MouseInput { dx, dy, data: 0, flags, time: 0, extra: 0 } } }
}

/// The person's pointer goes back where they left it once the agent's input is delivered.
struct GiveBack((i32, i32));

impl Drop for GiveBack {
    fn drop(&mut self) {
        std::thread::sleep(Duration::from_millis(60));
        unsafe { SetCursorPos(self.0 .0, self.0 .1) };
    }
}

fn vk_for(name: &str) -> Option<u16> {
    Some(match name {
        "return" => 0x0d,
        "escape" => 0x1b,
        "tab" => 0x09,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "forward-delete" => 0x2e,
        "insert" => 0x2d,
        "home" => 0x24,
        "end" => 0x23,
        "page-up" => 0x21,
        "page-down" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "print-screen" => 0x2c,
        "comma" => 0xbc,
        "period" => 0xbe,
        "slash" => 0xbf,
        "backslash" => 0xdc,
        "minus" => 0xbd,
        "equal" => 0xbb,
        "left-bracket" => 0xdb,
        "right-bracket" => 0xdd,
        "semicolon" => 0xba,
        "quote" => 0xde,
        "grave" => 0xc0,
        "ctrl" => 0x11,
        "alt" => 0x12,
        "shift" => 0x10,
        "win" => 0x5b,
        k if k.len() == 1 => {
            let c = k.as_bytes()[0];
            match c {
                b'a'..=b'z' => (c - b'a' + 0x41) as u16,
                b'0'..=b'9' => c as u16,
                _ => return None,
            }
        }
        k if k.starts_with('f') => {
            let n: u16 = k[1..].parse().ok()?;
            if !(1..=19).contains(&n) {
                return None;
            }
            0x70 + n - 1
        }
        _ => return None,
    })
}

/// A normalized combo ("ctrl+shift+t"): modifiers down, key, modifiers up.
pub fn press(combo: &str) -> Result<(), String> {
    let vks: Vec<u16> = combo.split('+').map(|p| vk_for(p).ok_or_else(|| format!("tecla desconhecida: {p}"))).collect::<Result<_, _>>()?;
    let mut inputs: Vec<Input> = vks.iter().map(|&vk| key(vk, false)).collect();
    inputs.extend(vks.iter().rev().map(|&vk| key(vk, true)));
    if send(&inputs) { Ok(()) } else { Err("o Windows bloqueou a tecla".into()) }
}

/// Types text as Unicode keystrokes; a new line is Shift+Enter (a line break, not a send),
/// a tab is the Tab key.
pub fn type_text(text: &str) -> Result<(), String> {
    let mut batch: Vec<Input> = Vec::new();
    let flush = |batch: &mut Vec<Input>| -> Result<(), String> {
        if !batch.is_empty() && !send(batch) {
            return Err("o Windows bloqueou a digitação".into());
        }
        batch.clear();
        std::thread::sleep(Duration::from_millis(8));
        Ok(())
    };
    for c in text.chars() {
        match c {
            '\r' => {}
            '\n' => {
                batch.extend([key(0x10, false), key(0x0d, false), key(0x0d, true), key(0x10, true)]);
            }
            '\t' => batch.extend([key(0x09, false), key(0x09, true)]),
            c => {
                let mut buf = [0u16; 2];
                for &unit in c.encode_utf16(&mut buf).iter() {
                    batch.push(unicode(unit, false));
                    batch.push(unicode(unit, true));
                }
            }
        }
        if batch.len() >= 64 {
            flush(&mut batch)?;
        }
    }
    flush(&mut batch)
}

/// Brings a window to the front; a press of Alt lifts the foreground lock when needed.
pub fn activate(hwnd: isize) -> bool {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        if GetForegroundWindow() == hwnd {
            return true;
        }
        if SetForegroundWindow(hwnd) != 0 {
            return true;
        }
        send(&[key(0x12, false), key(0x12, true)]);
        SetForegroundWindow(hwnd) != 0
    }
}

/// Clicks a screen point (physical pixels).
pub fn click_at(x: i32, y: i32, button: &str, count: u32, pill: isize) -> Result<(), String> {
    crate::cursor::glide(x, y);
    let _back = GiveBack(crate::cursor::pointer());
    let _uncover = Uncover::at(pill, x, y);
    if unsafe { SetCursorPos(x, y) } == 0 {
        return Err("não consegui mover o ponteiro".into());
    }
    std::thread::sleep(Duration::from_millis(30));
    crate::cursor::tap();
    let (down, up) = match button {
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };
    for n in 0..count.max(1) {
        if n > 0 {
            std::thread::sleep(Duration::from_millis((unsafe { GetDoubleClickTime() } as u64 / 4).clamp(40, 120)));
        }
        if !send(&[mouse_at(down, x, y), mouse_at(up, x, y)]) {
            return Err("o Windows bloqueou o clique".into());
        }
    }
    Ok(())
}

/// Turns the wheel over a screen point, or wherever the pointer is.
pub fn scroll_at(point: Option<(i32, i32)>, dx: i32, dy: i32, pill: isize) -> Result<(), String> {
    // The wheel goes to the window under the pointer, so it must stay there until sent.
    let mut _back = None;
    let mut _uncover = None;
    if let Some((x, y)) = point {
        crate::cursor::glide(x, y);
        _back = Some(GiveBack(crate::cursor::pointer()));
        _uncover = Uncover::at(pill, x, y);
        unsafe { SetCursorPos(x, y) };
        std::thread::sleep(Duration::from_millis(30));
    }
    // One wheel notch (120) moves about 100 pixels; positive DY scrolls down.
    let notches = |d: i32| (d as f32 / 100. * 120.).round() as i32;
    let mut inputs = Vec::new();
    if dy != 0 {
        inputs.push(mouse(MOUSEEVENTF_WHEEL, -notches(dy)));
    }
    if dx != 0 {
        inputs.push(mouse(MOUSEEVENTF_HWHEEL, notches(dx)));
    }
    if send(&inputs) { Ok(()) } else { Err("o Windows bloqueou a rolagem".into()) }
}

/// Leaves the pointer over a screen point (hover menus, tooltips); it stays there.
pub fn move_to(x: i32, y: i32, pill: isize) -> Result<(), String> {
    crate::cursor::glide(x, y);
    let _uncover = Uncover::at(pill, x, y);
    if unsafe { SetCursorPos(x, y) } == 0 || !send(&[mouse_at(0, x, y)]) {
        return Err("não consegui mover o ponteiro".into());
    }
    // Hover menus open after a short rest.
    std::thread::sleep(Duration::from_millis(400));
    Ok(())
}

/// Presses at one screen point, moves in steps and releases at another.
pub fn drag(from: (i32, i32), to: (i32, i32), pill: isize) -> Result<(), String> {
    crate::cursor::glide(from.0, from.1);
    let _back = GiveBack(crate::cursor::pointer());
    let _uncover = Uncover::at(pill, from.0, from.1);
    unsafe { SetCursorPos(from.0, from.1) };
    std::thread::sleep(Duration::from_millis(40));
    if !send(&[mouse_at(MOUSEEVENTF_LEFTDOWN, from.0, from.1)]) {
        return Err("o Windows bloqueou o arrasto".into());
    }
    const STEPS: i32 = 12;
    for i in 1..=STEPS {
        let x = from.0 + (to.0 - from.0) * i / STEPS;
        let y = from.1 + (to.1 - from.1) * i / STEPS;
        send(&[mouse_at(0, x, y)]);
        crate::cursor::glide(x, y);
        std::thread::sleep(Duration::from_millis(16));
    }
    std::thread::sleep(Duration::from_millis(60));
    if !send(&[mouse_at(MOUSEEVENTF_LEFTUP, to.0, to.1)]) {
        return Err("o Windows bloqueou o arrasto".into());
    }
    Ok(())
}

/// What is under a screen point, for the safety gate: role, name, whether it is a password
/// field, and the process that owns it.
pub struct UnderPoint {
    pub role: String,
    pub name: String,
    pub password: bool,
    pub process: u32,
}

impl Observer {
    pub fn element_at(&self, x: i32, y: i32) -> Option<UnderPoint> {
        unsafe {
            let el = self.automation.ElementFromPoint(windows::Win32::Foundation::POINT { x, y }).ok()?;
            let control = el.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
            let mut name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
            // A caption inside a control speaks for it: take the nearest named ancestor control.
            let mut role = role(control).to_owned();
            if matches!(role.as_str(), "staticText" | "image" | "group") {
                if let Ok(walker) = self.automation.ControlViewWalker() {
                    let mut current = el.clone();
                    for _ in 0..3 {
                        let Ok(parent) = walker.GetParentElement(&current) else { break };
                        let parent_role = role_of(&parent);
                        if matches!(parent_role, "button" | "link" | "menuItem" | "tab" | "listItem" | "treeItem" | "checkbox" | "radio" | "comboBox") {
                            role = parent_role.to_owned();
                            let parent_name = parent.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                            if !parent_name.trim().is_empty() {
                                name = parent_name;
                            }
                            break;
                        }
                        current = parent;
                    }
                }
            }
            Some(UnderPoint {
                role,
                name,
                password: el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false),
                process: el.CurrentProcessId().unwrap_or(0) as u32,
            })
        }
    }
}

fn role_of(el: &IUIAutomationElement) -> &'static str {
    role(unsafe { el.CurrentControlType() }.unwrap_or(UIA_CustomControlTypeId))
}

/// Hides a window of ours (the pill) while the mouse acts where it sits.
struct Uncover {
    hwnd: isize,
}

impl Uncover {
    fn at(pill: isize, x: i32, y: i32) -> Option<Self> {
        if pill == 0 {
            return None;
        }
        let mut r = Rect::default();
        unsafe { GetWindowRect(pill, &mut r) };
        if x >= r.left && x < r.right && y >= r.top && y < r.bottom && unsafe { IsWindowVisible(pill) } != 0 {
            unsafe { SetWindowPos(pill, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW) };
            std::thread::sleep(Duration::from_millis(60));
            Some(Self { hwnd: pill })
        } else {
            None
        }
    }
}

impl Drop for Uncover {
    fn drop(&mut self) {
        unsafe { SetWindowPos(self.hwnd, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }
}

impl Live {
    fn element(&self, index: usize) -> Option<&IUIAutomationElement> {
        self.elements.get(index)
    }

    /// The point to act on: the element's centre, scrolled into view first when it is off screen.
    fn point(&self, target: &Target) -> Option<(i32, i32)> {
        match target {
            Target::Focused => {
                let i = self.snapshot.focused()?;
                let (l, t, r, b) = self.snapshot.elements[i].rect;
                Some(((l + r) / 2, (t + b) / 2))
            }
            Target::Element(i) => {
                let info = self.snapshot.elements.get(*i)?;
                let mut rect = info.rect;
                if info.offscreen {
                    if let Some(el) = self.element(*i) {
                        unsafe {
                            if let Ok(scroll) = el.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId) {
                                let _ = scroll.ScrollIntoView();
                                std::thread::sleep(Duration::from_millis(250));
                            }
                            if let Ok(r) = el.CurrentBoundingRectangle() {
                                rect = (r.left, r.top, r.right, r.bottom);
                            }
                        }
                    }
                }
                let (l, t, r, b) = rect;
                (r - l > 1 && b - t > 1).then_some(((l + r) / 2, (t + b) / 2))
            }
            // Picture points and descriptions are turned into screen points by the agent.
            Target::Point(..) | Target::Described(_) => None,
        }
    }

    /// The screen point an element target acts on (scrolled into view when needed).
    pub fn screen_point(&self, target: &Target) -> Option<(i32, i32)> {
        self.point(target)
    }

    pub fn click(&self, target: &Target, button: &str, count: u32, pill: isize) -> Result<(), String> {
        let Some((x, y)) = self.point(target) else {
            // No position: fall back to the element's own action.
            if let Target::Element(i) = target {
                if let Some(el) = self.element(*i) {
                    unsafe {
                        if let Ok(invoke) = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                            return invoke.Invoke().map_err(|_| "o controle não respondeu".to_owned());
                        }
                        if let Ok(toggle) = el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
                            return toggle.Toggle().map_err(|_| "o controle não respondeu".to_owned());
                        }
                        if let Ok(select) = el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
                            return select.Select().map_err(|_| "o controle não respondeu".to_owned());
                        }
                    }
                }
            }
            return Err("o elemento não está visível".into());
        };
        click_at(x, y, button, count, pill)
    }

    pub fn scroll(&self, target: &Target, dx: i32, dy: i32, pill: isize) -> Result<(), String> {
        scroll_at(self.point(target), dx, dy, pill)
    }

    /// Puts the keyboard focus on a field: UIA focus first, a click when that does not take.
    pub fn focus(&self, target: &Target, pill: isize) -> Result<(), String> {
        self.point_to(target);
        if let Target::Element(i) = target {
            if let Some(el) = self.element(*i) {
                if unsafe { el.SetFocus() }.is_ok() {
                    std::thread::sleep(Duration::from_millis(60));
                    let focused = unsafe { el.CurrentHasKeyboardFocus() }.map(|b| b.as_bool()).unwrap_or(false);
                    if focused {
                        return Ok(());
                    }
                }
            }
        }
        if matches!(target, Target::Focused) {
            return Ok(());
        }
        self.click(target, "left", 1, pill)
    }

    /// Shows where a keyboard action goes: the agent's pointer moves there, the person's does not.
    pub fn point_to(&self, target: &Target) {
        if let Some((x, y)) = self.point(target) {
            crate::cursor::glide(x, y);
        }
    }

    pub fn set_value(&self, index: usize, text: &str) -> Result<(), String> {
        self.point_to(&Target::Element(index));
        let el = self.element(index).ok_or("elemento sumiu")?;
        unsafe {
            let value = el
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .map_err(|_| "esse campo não aceita valor direto".to_owned())?;
            value.SetValue(&windows::core::BSTR::from(text)).map_err(|_| "o campo recusou o valor".to_owned())
        }
    }

    /// The element is still the same control (the screen may have changed under the plan).
    pub fn still_there(&self, index: usize) -> bool {
        self.element(index).is_some_and(|el| unsafe { el.CurrentControlType().is_ok() })
    }
}

#[cfg(test)]
mod tests {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    }

    /// Reads the taskbar (no input is sent): the observer must find its buttons.
    #[test]
    #[ignore]
    fn reads_the_taskbar() {
        super::init_thread();
        let class: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain(Some(0)).collect();
        let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        assert_ne!(hwnd, 0);
        let observer = super::Observer::new().unwrap();
        let started = std::time::Instant::now();
        let live = observer.observe(hwnd).unwrap();
        let buttons = live.snapshot.elements.iter().filter(|e| e.role == "button").count();
        println!("app={} elements={} buttons={} in {:?}", live.snapshot.app, live.snapshot.elements.len(), buttons, started.elapsed());
        assert_eq!(live.snapshot.app, "explorer");
        assert!(buttons > 0);
    }
}
}

#[cfg(target_os = "windows")]
pub use win::{
    activate, click_at, desktop, drag, escape_pressed, foreground, init_thread, is_window,
    move_to, own_process, press, process_name, root, scroll_at, type_text, window_process,
    window_title, Live, Observer, UnderPoint,
};

#[cfg(not(target_os = "windows"))]
pub use non_win::{
    activate, click_at, desktop, drag, escape_pressed, foreground, init_thread, is_window,
    move_to, own_process, press, process_name, root, scroll_at, type_text, window_process,
    window_title, Live, Observer, UnderPoint,
};

#[cfg(not(target_os = "windows"))]
mod non_win {
    use crate::planner::{Element, Snapshot, Target};
    pub fn init_thread() {}
    pub fn foreground() -> isize { 0 }
    pub fn desktop() -> isize { 0 }
    pub fn own_process() -> u32 { std::process::id() }
    pub fn window_process(_hwnd: isize) -> u32 { 0 }
    pub fn root(_hwnd: isize) -> isize { 0 }
    pub fn is_window(_hwnd: isize) -> bool { false }
    pub fn window_title(_hwnd: isize) -> String { String::new() }
    pub fn process_name(_pid: u32) -> String { String::new() }
    pub fn escape_pressed() -> bool { false }
    pub struct Observer;
    pub struct Live {
        pub snapshot: Snapshot,
        pub hwnd: isize,
        pub texts: Vec<(String, bool)>,
    }
    impl Observer {
        pub fn new() -> Result<Self, String> { Ok(Self) }
        pub fn observe(&self, _hwnd: isize) -> Result<Live, String> {
            Err("Accessibility backend not yet wired on this OS".into())
        }
        pub fn element_at(&self, _x: i32, _y: i32) -> Option<UnderPoint> { None }
    }
    impl Live {
        pub fn screen_point(&self, _target: &Target) -> Option<(i32, i32)> { None }
        pub fn still_there(&self, _id: usize) -> bool { false }
        pub fn click(&self, _target: &Target, _button: &str, _count: u32, _pill: isize) -> Result<(), String> {
            Err("Accessibility backend not yet wired on this OS".into())
        }
        pub fn scroll(&self, _target: &Target, _dx: i32, _dy: i32, _pill: isize) -> Result<(), String> {
            Err("Accessibility backend not yet wired on this OS".into())
        }
        pub fn focus(&self, _target: &Target, _pill: isize) -> Result<(), String> {
            Err("Accessibility backend not yet wired on this OS".into())
        }
        pub fn point_to(&self, _target: &Target) {}
        pub fn set_value(&self, _id: usize, _text: &str) -> Result<(), String> {
            Err("Accessibility backend not yet wired on this OS".into())
        }
    }
    pub struct UnderPoint {
        pub role: String,
        pub name: String,
        pub password: bool,
        pub process: u32,
    }
    pub fn press(_combo: &str) -> Result<(), String> { Err("Not yet wired on this OS".into()) }
    pub fn type_text(_text: &str) -> Result<(), String> { Err("Not yet wired on this OS".into()) }
    pub fn activate(_hwnd: isize) -> bool { false }
    pub fn click_at(_x: i32, _y: i32, _button: &str, _count: u32, _pill: isize) -> Result<(), String> { Err("Not yet wired on this OS".into()) }
    pub fn scroll_at(_point: Option<(i32, i32)>, _dx: i32, _dy: i32, _pill: isize) -> Result<(), String> { Err("Not yet wired on this OS".into()) }
    pub fn move_to(_x: i32, _y: i32, _pill: isize) -> Result<(), String> { Err("Not yet wired on this OS".into()) }
    pub fn drag(_from: (i32, i32), _to: (i32, i32), _pill: isize) -> Result<(), String> { Err("Not yet wired on this OS".into()) }
}

/// Waits for the screen to settle after an action, ending early on cancel.
pub fn settle(ms: u64, cancelled: impl Fn() -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        if cancelled() {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    true
}