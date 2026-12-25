//! Resident-app shell for MoonFall: one instance, system tray / menu bar integration,
//! close-to-tray, global shortcut and launch-at-login.
#[cfg(target_os = "windows")]
mod imp {
use crate::fastpath;
use mui_runtime::native::{desktop_glass, SignalBridge};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};

type Hwnd = isize;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;
type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

const WM_NULL: u32 = 0x0000;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SIZE: u32 = 0x0005;
const WM_SETICON: u32 = 0x0080;
const WM_HOTKEY: u32 = 0x0312;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_APP: u32 = 0x8000;
const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW_EXISTING: u32 = WM_APP + 2;
const WM_FOCUS_PILL: u32 = WM_APP + 3;
const WM_WAKE: u32 = WM_APP + 4;
const WM_ACTIVATE: u32 = 0x0006;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WA_INACTIVE: usize = 0;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_POPUP: isize = 0x8000_0000u32 as i32 as isize;
const WS_VISIBLE: isize = 0x1000_0000;
const WS_CLIPCHILDREN: isize = 0x0200_0000;
const WS_EX_TOOLWINDOW: isize = 0x80;
const SWP_NOACTIVATE: u32 = 0x10;
const SWP_FRAMECHANGED: u32 = 0x20;
const SWP_SHOWWINDOW: u32 = 0x40;
const HWND_TOPMOST: Hwnd = -1;
const HWND_NOTOPMOST: Hwnd = -2;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const VK_ESCAPE: u32 = 0x1B;
const ESCAPE_ID: i32 = 2;
/// Single-row Liquid Glass invocation bar at the top of the screen.
const PILL_W: f32 = 460.;
const PILL_H: f32 = 60.;
const PILL_TOP: f32 = 16.;
const WS_EX_LAYERED: isize = 0x0008_0000;
const WM_PRINTCLIENT: u32 = 0x0318;
const WM_PAINT: u32 = 0x000F;
const WM_TIMER: u32 = 0x0113;
/// Child controls (text field, buttons) repaint on their own, which a layered window never
/// shows, so the open pill re-presents its layer at about 30 fps. Closed, it costs nothing.
const PILL_FRAME_TIMER: usize = 0x7e11;
/// The waves animate at 30 fps; otherwise the timer only blinks the caret, and every change of the
/// composition or the field presents on its own (see canvas_subclass).
const PILL_WAVE_MS: u32 = 33;
const PRF_CLIENT: isize = 0x4;
const ULW_ALPHA: u32 = 0x2;
const AC_SRC_OVER: u8 = 0;
const AC_SRC_ALPHA: u8 = 1;

const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x1;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;

const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;
const MF_STRING: u32 = 0x0;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RIGHTBUTTON: u32 = 0x2;
const TPM_NONOTIFY: u32 = 0x80;
const TPM_RETURNCMD: u32 = 0x100;
const IMAGE_ICON: u32 = 1;
const SM_CXICON: i32 = 11;
const SM_CXSMICON: i32 = 49;
const MOD_ALT: u32 = 0x1;
const MOD_CONTROL: u32 = 0x2;
const MOD_SHIFT: u32 = 0x4;
const MOD_NOREPEAT: u32 = 0x4000;
const ERROR_ALREADY_EXISTS: u32 = 183;
const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const KEY_SET_VALUE: u32 = 0x0002;
const KEY_QUERY_VALUE: u32 = 0x0001;
const REG_SZ: u32 = 1;

const CMD_OPEN: usize = 1;
const CMD_SETTINGS: usize = 2;
const CMD_QUIT: usize = 3;
const HOTKEY_ID: i32 = 1;
const TRAY_CLASS: &str = "MoonFallTray";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

#[repr(C)]
struct WndClassExW {
    size: u32,
    style: u32,
    proc_: WndProc,
    cls_extra: i32,
    wnd_extra: i32,
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu_name: *const u16,
    class_name: *const u16,
    icon_small: isize,
}

#[repr(C)]
struct NotifyIconDataW {
    size: u32,
    hwnd: Hwnd,
    id: u32,
    flags: u32,
    callback_message: u32,
    icon: isize,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon_icon: isize,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct MonitorInfo {
    size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}

#[repr(C)]
#[derive(Default)]
struct PillSize {
    cx: i32,
    cy: i32,
}

#[repr(C)]
#[derive(Default)]
struct PillBlend {
    op: u8,
    flags: u8,
    alpha: u8,
    format: u8,
}

/// BITMAPINFOHEADER for a top-down 32-bit DIB (negative height).
#[repr(C)]
#[derive(Default)]
pub(crate) struct PillBitmapInfo {
    pub size: u32,
    pub width: i32,
    pub height: i32,
    pub planes: u16,
    pub bit_count: u16,
    pub compression: u32,
    pub size_image: u32,
    pub x_ppm: i32,
    pub y_ppm: i32,
    pub clr_used: u32,
    pub clr_important: u32,
}

#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct GuiThreadInfo {
    size: u32,
    flags: u32,
    active: Hwnd,
    focus: Hwnd,
    capture: Hwnd,
    menu_owner: Hwnd,
    move_size: Hwnd,
    caret: Hwnd,
    caret_rect: Rect,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(class: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: isize,
        instance: isize,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn GetDlgItem(hwnd: Hwnd, id: i32) -> Hwnd;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn IsIconic(hwnd: Hwnd) -> i32;
    fn IsZoomed(hwnd: Hwnd) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn EnumThreadWindows(thread: u32, f: unsafe extern "system" fn(Hwnd, isize) -> i32, p: isize) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn LoadImageW(instance: isize, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> isize;
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: isize, flags: u32, x: i32, y: i32, reserved: i32, hwnd: Hwnd, rect: *const c_void) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn RegisterHotKey(hwnd: Hwnd, id: i32, modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: Hwnd, id: i32) -> i32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, kind: u32) -> i32;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn ScreenToClient(hwnd: Hwnd, pt: *mut Point) -> i32;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn MonitorFromPoint(point: Point, flags: u32) -> isize;
    fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn GetDC(hwnd: Hwnd) -> isize;
    fn SetTimer(hwnd: Hwnd, id: usize, ms: u32, f: usize) -> usize;
    fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn ReleaseDC(hwnd: Hwnd, dc: isize) -> i32;
    fn InvalidateRect(hwnd: Hwnd, rect: *const Rect, erase: i32) -> i32;
    fn SetWindowDisplayAffinity(hwnd: Hwnd, affinity: u32) -> i32;
    fn UpdateLayeredWindow(
        hwnd: Hwnd, dst_dc: isize, dst: *const Point, size: *const PillSize, src_dc: isize,
        src: *const Point, key: u32, blend: *const PillBlend, flags: u32,
    ) -> i32;
    fn EnumChildWindows(parent: Hwnd, f: unsafe extern "system" fn(Hwnd, isize) -> i32, p: isize) -> i32;
    fn GetClassNameW(hwnd: Hwnd, name: *mut u16, max: i32) -> i32;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
    fn GetFocus() -> Hwnd;
    fn GetGUIThreadInfo(thread: u32, info: *mut GuiThreadInfo) -> i32;
    fn GetCaretBlinkTime() -> u32;
    fn MapWindowPoints(from: Hwnd, to: Hwnd, points: *mut Point, count: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn SetViewportOrgEx(dc: isize, x: i32, y: i32, previous: *mut Point) -> i32;
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn CreateDIBSection(
        dc: isize, info: *const PillBitmapInfo, usage: u32, bits: *mut *mut u8, section: isize, offset: u32,
    ) -> isize;
    fn SelectObject(dc: isize, object: isize) -> isize;
    fn DeleteObject(object: isize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetCurrentThreadId() -> u32;
    fn GetTickCount() -> u32;
    fn CreateMutexW(attrs: *const c_void, owner: i32, name: *const u16) -> isize;
    fn GetLastError() -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn WaitForSingleObject(handle: isize, millis: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *mut NotifyIconDataW) -> i32;
}

#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: Hwnd, proc_: SubclassProc, id: usize, data: usize) -> i32;
    fn DefSubclassProc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(key: isize, sub: *const u16, options: u32, access: u32, out: *mut isize) -> i32;
    fn RegSetValueExW(key: isize, name: *const u16, reserved: u32, kind: u32, data: *const u8, len: u32) -> i32;
    fn RegQueryValueExW(key: isize, name: *const u16, reserved: *mut u32, kind: *mut u32, data: *mut u8, len: *mut u32) -> i32;
    fn RegDeleteValueW(key: isize, name: *const u16) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

static TRAY: AtomicIsize = AtomicIsize::new(0);
static MAIN: AtomicIsize = AtomicIsize::new(0);
const WM_NCHITTEST: u32 = 0x0084;
const HTTRANSPARENT: isize = -1;
const HTCAPTION: isize = 2;

/// Whether a screen point (a WM_NCHITTEST lparam) is on the empty strip along the top of
/// Ajustes that moves the window. The strip stops above the tab switcher and short of the
/// minimize, maximize and close buttons.
fn on_drag_strip(lparam: isize) -> bool {
    let main = MAIN.load(Ordering::SeqCst);
    if main == 0 || PILL.load(Ordering::SeqCst) {
        return false;
    }
    let mut pt = Point { x: (lparam as i16) as i32, y: ((lparam >> 16) as i16) as i32 };
    let mut rc = Rect::default();
    unsafe {
        if ScreenToClient(main, &mut pt) == 0 || GetClientRect(main, &mut rc) == 0 {
            return false;
        }
        let scale = GetDpiForWindow(main).max(96) as f32 / 96.0;
        pt.y >= 0 && (pt.y as f32) < 36.0 * scale && pt.x >= 0 && (pt.x as f32) < rc.right as f32 - 124.0 * scale
    }
}

/// The MoonFall window (its pill lives on the same one): the monitor it is on is the one in use.
pub fn main_window() -> isize {
    MAIN.load(Ordering::SeqCst)
}
static QUITTING: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);
/// Next UI tick: 1 = open Ajustes, 2 = the pill just opened, 3 = the pill just closed.
static REQUEST: AtomicU8 = AtomicU8::new(0);
static PILL: AtomicBool = AtomicBool::new(false);
static PREVIOUS: AtomicIsize = AtomicIsize::new(0);
/// The hidden window shows the empty screen, so opening the pill does not tear down Ajustes.
static IDLE: AtomicBool = AtomicBool::new(false);
const SCREEN_IDLE: i32 = 2;
static RESTORE_VISIBLE: AtomicBool = AtomicBool::new(false);

/// Started in the background: the window begins on the empty screen.
pub fn start_idle() {
    IDLE.store(true, Ordering::SeqCst);
}
/// The light pill theme ("Claro") needs a dark caret.
static PILL_LIGHT: AtomicBool = AtomicBool::new(false);
/// Microphone level (0..100) while the pill listens, -1 otherwise.
static LISTEN_LEVEL: AtomicI32 = AtomicI32::new(-1);
/// The level the waves show, eased toward LISTEN_LEVEL frame by frame (f32 bits).
static WAVE_LEVEL: AtomicU32 = AtomicU32::new(0);

/// A short note on the single-row pill, shown where replies go (the request field has no
/// title row): app text, so it is translated.
pub fn notice(b: &mut SignalBridge<'_>, text: &str) {
    b.set("pillDetail", crate::i18n::tr(text));
    b.set_i32("pillAgent", 3);
}

/// The icon of the app currently being opened (premultiplied BGRA, `APP_ICON_SIZE` square) and
/// when it was set.
static MASCOT: AtomicBool = AtomicBool::new(true);
static APP_ICON: std::sync::Mutex<Option<(Vec<u32>, std::time::Instant)>> = std::sync::Mutex::new(None);
const APP_ICON_SIZE: i32 = 64;
const APP_ICON_SECONDS: u64 = 30;

#[repr(C)]
struct ShFileInfoW {
    icon: isize,
    i_icon: i32,
    attributes: u32,
    display_name: [u16; 260],
    type_name: [u16; 80],
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetFileInfoW(path: *const u16, attrs: u32, info: *mut ShFileInfoW, size: u32, flags: u32) -> usize;
}

extern "system" {
    fn DrawIconEx(dc: isize, x: i32, y: i32, icon: isize, cx: i32, cy: i32, step: u32, brush: isize, flags: u32) -> i32;
    fn DestroyIcon(icon: isize) -> i32;
    fn PrivateExtractIconsW(file: *const u16, index: i32, cx: i32, cy: i32, icons: *mut isize, ids: *mut u32, n: u32, flags: u32) -> u32;
}

/// The icon a shortcut or program shows, at `size` and without the shortcut arrow: from the
/// file its icon lives in, or the shell's own (32 px) when it has none.
fn app_hicon(path: &[u16], size: i32) -> Option<(isize, i32)> {
    const SHGFI_ICON: u32 = 0x100;
    const SHGFI_ICONLOCATION: u32 = 0x1000;
    let mut info = ShFileInfoW { icon: 0, i_icon: 0, attributes: 0, display_name: [0; 260], type_name: [0; 80] };
    let size_of = std::mem::size_of::<ShFileInfoW>() as u32;
    if unsafe { SHGetFileInfoW(path.as_ptr(), 0, &mut info, size_of, SHGFI_ICONLOCATION) } != 0 && info.display_name[0] != 0 {
        let mut icon = 0isize;
        let mut id = 0u32;
        let got = unsafe { PrivateExtractIconsW(info.display_name.as_ptr(), info.i_icon, size, size, &mut icon, &mut id, 1, 0) };
        if got == 1 && icon != 0 {
            return Some((icon, size));
        }
    }
    let mut info = ShFileInfoW { icon: 0, i_icon: 0, attributes: 0, display_name: [0; 260], type_name: [0; 80] };
    let ok = unsafe { SHGetFileInfoW(path.as_ptr(), 0, &mut info, size_of, SHGFI_ICON) };
    (ok != 0 && info.icon != 0).then_some((info.icon, 32))
}

/// Extracts the shell icon for `target` (an .exe or .lnk path) and shows it in the left slot
/// of the pill for a few seconds while the app opens.
pub fn set_app_icon(target: &str) {
    let resolved = if std::path::Path::new(target).is_absolute() {
        target.to_owned()
    } else {
        let winapps = std::env::var("LOCALAPPDATA")
            .ok()
            .map(|d| std::path::Path::new(&d).join("Microsoft").join("WindowsApps").join(target));
        if let Some(p) = winapps.filter(|p| p.exists()) {
            p.to_string_lossy().into_owned()
        } else {
            let sys = std::path::Path::new(r"C:\Windows\System32").join(target);
            if sys.exists() {
                sys.to_string_lossy().into_owned()
            } else {
                let win = std::path::Path::new(r"C:\Windows").join(target);
                if win.exists() { win.to_string_lossy().into_owned() } else { target.to_owned() }
            }
        }
    };
    let wide: Vec<u16> = resolved.encode_utf16().chain(Some(0)).collect();
    let Some((hicon, drawn)) = app_hicon(&wide, APP_ICON_SIZE) else { return };
    const N: i32 = APP_ICON_SIZE;
    let dc = unsafe { CreateCompatibleDC(0) };
    let mut bits: *mut u8 = std::ptr::null_mut();
    let bmi = PillBitmapInfo {
        size: std::mem::size_of::<PillBitmapInfo>() as u32,
        width: N,
        height: -N,
        planes: 1,
        bit_count: 32,
        compression: 0,
        size_image: 0,
        x_ppm: 0,
        y_ppm: 0,
        clr_used: 0,
        clr_important: 0,
    };
    let bmp = unsafe { CreateDIBSection(dc, &bmi, 0, &mut bits, 0, 0) };
    let mut pixels = Vec::new();
    if bmp != 0 && !bits.is_null() {
        let old = unsafe { SelectObject(dc, bmp) };
        let slice = unsafe { std::slice::from_raw_parts_mut(bits as *mut u32, (N * N) as usize) };
        slice.fill(0);
        // DI_NORMAL = 3. A 32 px shell icon is drawn at its own size, centred, not stretched.
        let at = (N - drawn) / 2;
        unsafe { DrawIconEx(dc, at, at, hicon, drawn, drawn, 0, 0, 3) };
        // Ensure premultiplied BGRA (some legacy icons leave alpha 0 on opaque pixels).
        let any_alpha = slice.iter().any(|p| (*p >> 24) != 0);
        pixels = slice
            .iter()
            .map(|&p| {
                let (b, g, r) = (p & 0xff, (p >> 8) & 0xff, (p >> 16) & 0xff);
                let a = if any_alpha { (p >> 24) & 0xff } else if (r | g | b) != 0 { 255 } else { 0 };
                let pm = |c: u32| (c * a + 127) / 255;
                (a << 24) | (pm(r) << 16) | (pm(g) << 8) | pm(b)
            })
            .collect();
        unsafe {
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
    }
    unsafe {
        DeleteDC(dc);
        DestroyIcon(hicon);
    }
    if !pixels.is_empty() {
        if let Ok(mut slot) = APP_ICON.lock() {
            *slot = Some((pixels, std::time::Instant::now()));
        }
        LAYER_DIRTY.store(true, Ordering::SeqCst);
        animate_pill();
    }
}

/// Clears the temporary app icon so the MoonFall logo returns.
pub fn clear_app_icon() {
    if let Ok(mut slot) = APP_ICON.lock() {
        if slot.take().is_some() {
            LAYER_DIRTY.store(true, Ordering::SeqCst);
        }
    }
}

/// Whether an app's icon replaces the logo now (the .mui hides the logo meanwhile).
fn app_icon_shown() -> bool {
    let Ok(mut slot) = APP_ICON.lock() else { return false };
    if slot.as_ref().is_some_and(|(_, at)| at.elapsed() > std::time::Duration::from_secs(APP_ICON_SECONDS)) {
        *slot = None;
        LAYER_DIRTY.store(true, Ordering::SeqCst);
    }
    slot.is_some()
}

/// Paints the app's icon over the glass in the logo's place, filtered down to the pill's scale.
fn draw_app_icon(pixels: &mut [u32], w: i32, h: i32, scale: f32) {
    if !app_icon_shown() {
        return;
    }
    let Some(icon) = APP_ICON.lock().ok().and_then(|s| s.as_ref().map(|(p, _)| p.clone())) else { return };
    let n = APP_ICON_SIZE as usize;
    let (x0, y0) = ((16. * scale).round() as i32, (14. * scale).round() as i32);
    let sz = (32. * scale).round().max(1.) as i32;
    let ratio = n as f32 / sz as f32;
    let channel = |p: u32, shift: u32| ((p >> shift) & 0xff) as f32;
    for dy in 0..sz {
        let py = y0 + dy;
        if py < 0 || py >= h {
            continue;
        }
        for dx in 0..sz {
            let px = x0 + dx;
            if px < 0 || px >= w {
                continue;
            }
            // Box filter over the source pixels this output pixel covers (premultiplied).
            let (sx0, sy0) = ((dx as f32 * ratio) as usize, (dy as f32 * ratio) as usize);
            let (sx1, sy1) = ((((dx + 1) as f32 * ratio).ceil() as usize).clamp(sx0 + 1, n), (((dy + 1) as f32 * ratio).ceil() as usize).clamp(sy0 + 1, n));
            let mut sum = [0f32; 4];
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let p = icon[sy * n + sx];
                    for (k, shift) in [24, 16, 8, 0].into_iter().enumerate() {
                        sum[k] += channel(p, shift);
                    }
                }
            }
            let count = ((sx1 - sx0) * (sy1 - sy0)) as f32;
            let [a, r, g, b] = sum.map(|v| v / count);
            if a < 0.5 {
                continue;
            }
            let i = (py * w + px) as usize;
            let dst = pixels[i];
            let keep = 1. - a / 255.;
            let over = |src: f32, shift: u32| ((src + channel(dst, shift) * keep).round().min(255.) as u32) << shift;
            pixels[i] = over(a, 24) | over(r, 16) | over(g, 8) | over(b, 0);
        }
    }
}

/// Called by the voice host on every tick of a dictation, and with None when it ends.
pub fn set_listening(level: Option<i32>) {
    let was = LISTEN_LEVEL.swap(level.map_or(-1, |l| l.clamp(0, 100)), Ordering::Relaxed);
    if was < 0 && level.is_some() {
        animate_pill();
    }
}

/// The frame timer stops while the pill sits idle behind other windows; listening and working
/// start it again.
fn animate_pill() {
    let main = MAIN.load(Ordering::SeqCst);
    if main != 0 && PILL.load(Ordering::SeqCst) {
        let ms = if pill_in_front() { pill_frame_ms() } else { PILL_BEHIND_MS };
        unsafe { frame_timer(main, Some(ms)) };
    }
}

/// MocidaUI's native shapes have fixed sizes, so the listening waves are painted here, on the
/// pill's layer, inside the glass field the .mui shows while the microphone is on: rounded
/// bars in a pink-violet-blue-cyan gradient across the field, each with a soft glow.
fn draw_waves(pixels: &mut [u32], w: i32, h: i32, scale: f32) {
    let target = LISTEN_LEVEL.load(Ordering::Relaxed);
    if target < 0 {
        WAVE_LEVEL.store(0f32.to_bits(), Ordering::Relaxed);
        return;
    }
    let previous = f32::from_bits(WAVE_LEVEL.load(Ordering::Relaxed));
    let goal = target as f32 / 100.;
    let level = previous + (goal - previous) * if goal > previous { 0.55 } else { 0.18 };
    WAVE_LEVEL.store(level.to_bits(), Ordering::Relaxed);

    let t = unsafe { GetTickCount() } as f32 / 1000.;
    let light = PILL_LIGHT.load(Ordering::Relaxed);
    let stops: [[f32; 3]; 4] = if light {
        [[226., 52., 128.], [124., 64., 236.], [36., 104., 236.], [0., 150., 196.]]
    } else {
        [[255., 102., 176.], [176., 120., 255.], [92., 156., 255.], [86., 236., 255.]]
    };
    // The gradient drifts slowly across the field while it listens.
    let palette = |u: f32| -> [f32; 3] {
        let u = (u + 0.06 * (t * 0.7).sin()).clamp(0., 1.) * 3.;
        let i = (u.floor() as usize).min(2);
        let f = u - i as f32;
        let f = f * f * (3. - 2. * f);
        let (a, b) = (stops[i], stops[i + 1]);
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
    };
    const BARS: usize = 7;
    let (left, right, middle) = (56. * scale, 98. * scale, 30. * scale);
    let step = (right - left) / (BARS - 1) as f32;
    let half_width = 1.6 * scale;
    let glow = 4.5 * scale;
    let centre = (BARS - 1) as f32 / 2.;
    for i in 0..BARS {
        let k = i as f32;
        let envelope = (-((k - centre) / (BARS as f32 * 0.28)).powi(2)).exp();
        let wobble = 0.55 + 0.45 * (t * 7.3 + k * 0.62).sin() * (t * 3.1 + k * 1.7).cos();
        let breathe = 0.5 + 0.5 * (t * 2.4 + k * 0.35).sin();
        // Silent, the bars still breathe a little: it is listening, just not hearing anything.
        let reach = (1.4 + 1.1 * breathe) * scale + level.powf(0.8) * envelope * wobble.abs() * 14. * scale;
        let x = left + k * step;
        let color = palette(k / (BARS - 1) as f32);
        let (y0, y1) = (middle - reach, middle + reach);
        let pad = half_width + glow + 1.;
        let (px0, px1) = ((x - pad).floor().max(0.) as i32, (x + pad).ceil().min(w as f32 - 1.) as i32);
        let (py0, py1) = ((y0 - pad).floor().max(0.) as i32, (y1 + pad).ceil().min(h as f32 - 1.) as i32);
        let strength = 0.6 + 0.4 * envelope;
        for py in py0..=py1 {
            for px in px0..=px1 {
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                let dy = if fy < y0 + half_width {
                    fy - (y0 + half_width)
                } else if fy > y1 - half_width {
                    fy - (y1 - half_width)
                } else {
                    0.
                };
                let d = ((fx - x).powi(2) + dy.powi(2)).sqrt() - half_width;
                let body = (0.5 - d).clamp(0., 1.);
                let halo = if d > 0. { (1. - d / glow).clamp(0., 1.).powi(2) * 0.32 } else { 0. };
                let coverage = (body + halo * (1. - body)) * strength;
                if coverage <= 0. {
                    continue;
                }
                // A brighter core along the middle of each bar.
                let core = (1. - ((fx - x).abs() / half_width.max(0.5))).clamp(0., 1.) * body * 0.35;
                let pixel = &mut pixels[(py * w + px) as usize];
                let channel = |shift: u32, idx: usize| {
                    let base = ((*pixel >> shift) & 0xff) as f32;
                    let c = color[idx] + (255. - color[idx]) * core;
                    ((base + (c - base) * coverage).round().clamp(0., 255.) as u32) << shift
                };
                *pixel = channel(16, 0) | channel(8, 1) | channel(0, 2);
            }
        }
    }
}

/// What the window was before it became the pill.
struct Saved {
    style: isize,
    ex_style: isize,
    rect: Rect,
    visible: bool,
}
static SAVED: std::sync::Mutex<Option<Saved>> = std::sync::Mutex::new(None);
/// The window has the pill's style and size. Hidden between calls it keeps them, because
/// restyling and resizing relays out the whole UI and is what made the pill slow to open.
static SHAPED: AtomicBool = AtomicBool::new(false);
/// A request was sent from this pill: it stays on screen until closed, even behind other windows.
static KEEP: AtomicBool = AtomicBool::new(false);
/// Frame interval while the kept pill is behind other windows: no caret to blink, only the
/// agent's progress to show.
const PILL_BEHIND_MS: u32 = 120;

fn pill_frame_ms() -> u32 {
    if MASCOT.load(Ordering::Relaxed) || LISTEN_LEVEL.load(Ordering::Relaxed) >= 0 || crate::agent::BUSY.load(Ordering::SeqCst) {
        PILL_WAVE_MS
    } else {
        match unsafe { GetCaretBlinkTime() } {
            0 | u32::MAX => 500,
            ms => ms.clamp(250, 1000),
        }
    }
}

pub fn fatal(message: &str) {
    let text = wide(message);
    let caption = wide("MoonFall");
    unsafe { MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10) };
}

// --- One instance: a second launch shows the running app and leaves. ---

pub struct SingleInstance(#[allow(dead_code)] isize);

impl SingleInstance {
    pub fn acquire() -> Option<Self> {
        let name = wide("Local\\MoonFall.App");
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle != 0 && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return Some(Self(handle));
        }
        let class = wide(TRAY_CLASS);
        let existing = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        if existing != 0 {
            unsafe { PostMessageW(existing, WM_SHOW_EXISTING, 0, 0) };
        }
        None
    }
}

// --- Onboarding state (the macOS app also lives in the menu bar once set up). ---

pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("MoonFall")
}

pub fn onboarded() -> bool {
    data_dir().join("onboarded").is_file()
}

/// The app was called Versailles: its settings, models and autostart entry move over once.
pub fn migrate_from_versailles() {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let (old, new) = (base.join("Versailles"), data_dir());
    if old.is_dir() && !new.exists() {
        let _ = std::fs::rename(&old, &new);
    }
    let (sub, name) = (wide(RUN_KEY), wide("Versailles"));
    let mut key = 0isize;
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_QUERY_VALUE | KEY_SET_VALUE, &mut key) } != 0 {
        return;
    }
    let mut len = 0u32;
    let found = unsafe {
        RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
    } == 0;
    if found {
        unsafe { RegDeleteValueW(key, name.as_ptr()) };
    }
    unsafe { RegCloseKey(key) };
    if found {
        set_launch_at_login(true);
    }
}

fn mark_onboarded() {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("onboarded"), b"1");
}

// --- Start with Windows (HKCU Run) ---

fn launch_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" --background", exe.display()))
}

fn launch_at_login() -> bool {
    let (sub, name) = (wide(RUN_KEY), wide("MoonFall"));
    let mut key = 0isize;
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_QUERY_VALUE, &mut key) } != 0 {
        return false;
    }
    let mut len = 0u32;
    let found = unsafe {
        RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
    } == 0;
    unsafe { RegCloseKey(key) };
    found
}

fn set_launch_at_login(on: bool) {
    let (sub, name) = (wide(RUN_KEY), wide("MoonFall"));
    let mut key = 0isize;
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_SET_VALUE, &mut key) } != 0 {
        return;
    }
    if on {
        if let Some(cmd) = launch_command() {
            let data = wide(&cmd);
            unsafe {
                RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32)
            };
        }
    } else {
        unsafe { RegDeleteValueW(key, name.as_ptr()) };
    }
    unsafe { RegCloseKey(key) };
}

// --- Global shortcut ---

/// Maps the Atalho choices of the UI to RegisterHotKey arguments.
fn hotkey_for(a: &str, b: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    for part in a.split_whitespace() {
        mods |= match part {
            "Ctrl" => MOD_CONTROL,
            "Alt" => MOD_ALT,
            "Shift" => MOD_SHIFT,
            // The Windows key is reserved by the shell for its own shortcuts.
            _ => return None,
        };
    }
    let vk = match b {
        "Espaço" => 0x20,
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.as_bytes()[0].to_ascii_uppercase() as u32,
        _ => return None,
    };
    (mods != 0).then_some((mods, vk))
}

// --- Windows ---

fn show_main() {
    let main = MAIN.load(Ordering::SeqCst);
    if main == 0 {
        return;
    }
    if !PILL.load(Ordering::SeqCst) {
        unshape(main);
    }
    // Hidden, the window holds the pill's screen; Ajustes is built first and shown by the tick.
    if IDLE.load(Ordering::SeqCst) {
        let _ = REQUEST.compare_exchange(0, 4, Ordering::SeqCst, Ordering::SeqCst);
        wake(main);
        return;
    }
    unsafe {
        ShowWindow(main, if IsIconic(main) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(main);
    }
}

fn hide_main() {
    let main = MAIN.load(Ordering::SeqCst);
    if main != 0 {
        unsafe { ShowWindow(main, SW_HIDE) };
        let _ = REQUEST.compare_exchange(0, 5, Ordering::SeqCst, Ordering::SeqCst);
        wake(main);
    }
}

/// Runs the UI tick for a hidden window, which gets no input or paint to run it: the native
/// host lays out on WM_SIZE and ticks after every layout.
fn wake(main: Hwnd) {
    unsafe { PostMessageW(main, WM_SIZE, 0, 0) };
}

fn toggle_main() {
    let main = MAIN.load(Ordering::SeqCst);
    if main != 0 && unsafe { IsWindowVisible(main) } != 0 && unsafe { GetForegroundWindow() } == main {
        hide_main();
    } else {
        show_main();
    }
}

// --- Command pill (the Windows counterpart of the macOS notch panel) ---

/// Prints each visible text field at its place in the layer, plus a blinking caret, which
/// WM_PRINT never includes. Only the text and caret are composited onto the glass surface,
/// discarding the native Edit control's opaque rectangular background.
unsafe fn print_editors(main: Hwnd, editors: &[Hwnd], dc: isize, pixels: &mut [u32], bw: i32, bh: i32, scale: f32) {
    let focus = unsafe { GetFocus() };
    for &editor in editors {
        let mut origin = Point::default();
        let mut rc = Rect::default();
        unsafe {
            MapWindowPoints(editor, main, &mut origin, 1);
            GetClientRect(editor, &mut rc);
        }
        let x0 = origin.x.max(0);
        let y0 = origin.y.max(0);
        let x1 = (origin.x + rc.right).min(bw);
        let y1 = (origin.y + rc.bottom).min(bh);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let ew = (x1 - x0) as usize;
        let eh = (y1 - y0) as usize;
        let mut saved = vec![0u32; ew * eh];
        for row in 0..eh {
            let src = ((y0 + row as i32) * bw + x0) as usize;
            saved[row * ew..(row + 1) * ew].copy_from_slice(&pixels[src..src + ew]);
        }
        unsafe {
            let mut previous = Point::default();
            SetViewportOrgEx(dc, origin.x, origin.y, &mut previous);
            // WM_PRINTCLIENT draws the text at the client origin, where the caret is measured;
            // WM_PRINT would shift it again by the field's inner frame.
            SendMessageW(editor, WM_PRINTCLIENT, dc as usize, PRF_CLIENT);
            SetViewportOrgEx(dc, previous.x, previous.y, std::ptr::null_mut());
        }
        // The system caret is a screen overlay that printing never includes: draw it where
        // Windows keeps it for this field.
        let mut gui = GuiThreadInfo { size: std::mem::size_of::<GuiThreadInfo>() as u32, ..Default::default() };
        let has_caret = unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut gui) } != 0
            && (gui.caret == editor || (gui.caret == 0 && editor == focus));
        let mut caret = None;
        if has_caret {
            let blink = unsafe { GetCaretBlinkTime() };
            let elapsed = unsafe { GetTickCount() };
            if blink == 0 || blink == u32::MAX || (elapsed / blink) % 2 == 0 {
                let r = gui.caret_rect;
                let (x, y) = if gui.caret == editor { (r.left, r.top) } else { (2, ((rc.bottom as f32 - 17. * scale) * 0.5) as i32) };
                let w = (r.right - r.left).max((scale.round() as i32).max(1));
                let h = if r.bottom > r.top { r.bottom - r.top } else { (17. * scale).round() as i32 };
                caret = Some((origin.x + x, origin.y + y, w, h));
            }
        }
        // Sample the native Edit's solid background at its top-left corner and keep only text/caret.
        let bg = pixels[(y0 * bw + x0) as usize];
        let (bg_b, bg_g, bg_r) = ((bg & 0xff) as i32, ((bg >> 8) & 0xff) as i32, ((bg >> 16) & 0xff) as i32);
        for row in 0..eh {
            let dst = ((y0 + row as i32) * bw + x0) as usize;
            for col in 0..ew {
                let p = pixels[dst + col];
                let (b, g, r) = ((p & 0xff) as i32, ((p >> 8) & 0xff) as i32, ((p >> 16) & 0xff) as i32);
                let diff = (r - bg_r).abs().max((g - bg_g).abs()).max((b - bg_b).abs());
                let base = saved[row * ew + col];
                if diff <= 6 {
                    pixels[dst + col] = base;
                } else {
                    let t = ((diff - 6) * 255 / 120).min(255) as u32;
                    let inv = 255 - t;
                    let (sb, sg, sr) = (base & 0xff, (base >> 8) & 0xff, (base >> 16) & 0xff);
                    let nr = (r as u32 * t + sr * inv + 127) / 255;
                    let ng = (g as u32 * t + sg * inv + 127) / 255;
                    let nb = (b as u32 * t + sb * inv + 127) / 255;
                    pixels[dst + col] = (nr << 16) | (ng << 8) | nb;
                }
            }
        }
        // After the background is taken out: the caret starts at the field's corner, where
        // that background is sampled.
        if let Some((cx, cy, cw, ch)) = caret {
            let ink = if PILL_LIGHT.load(Ordering::Relaxed) { 0x0010_1828 } else { 0x00ff_ffff };
            for y in cy.max(0)..(cy + ch).min(bh) {
                for x in cx.max(0)..(cx + cw).min(bw) {
                    pixels[(y * bw + x) as usize] = ink;
                }
            }
        }
    }
}

static FRAME_TIMER_ON: AtomicBool = AtomicBool::new(false);

/// Starts the pill's frame timer at `ms`, or stops it.
unsafe fn frame_timer(main: Hwnd, ms: Option<u32>) {
    match ms {
        Some(ms) => {
            FRAME_TIMER_ON.store(true, Ordering::SeqCst);
            unsafe { SetTimer(main, PILL_FRAME_TIMER, ms, 0) };
        }
        None => {
            FRAME_TIMER_ON.store(false, Ordering::SeqCst);
            unsafe { KillTimer(main, PILL_FRAME_TIMER) };
        }
    }
}

/// Whether a text field of `main` shows the caret: its blink needs the frame timer.
fn caret_in(main: Hwnd) -> bool {
    let mut gui = GuiThreadInfo { size: std::mem::size_of::<GuiThreadInfo>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut gui) != 0 && gui.caret != 0 && gui.active == main }
}

/// Control id of the composed canvas, the first native control of the view.
const CANVAS_ID: i32 = 100;

unsafe extern "system" fn collect_child(hwnd: Hwnd, list: isize) -> i32 {
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }
    let mut rc = Rect::default();
    unsafe { GetClientRect(hwnd, &mut rc) };
    if rc.right <= 4 || rc.bottom <= 4 {
        return 1;
    }
    let mut buf = [0u16; 16];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), 16) };
    let name = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    let edit = name.eq_ignore_ascii_case("Edit");
    if edit || name.eq_ignore_ascii_case("Static") {
        unsafe { (*(list as *mut Vec<(Hwnd, bool)>)).push((hwnd, edit)) };
    }
    1
}

/// The pill's text fields.
fn pill_editors(main: Hwnd) -> Vec<Hwnd> {
    let mut found: Vec<(Hwnd, bool)> = Vec::new();
    unsafe { EnumChildWindows(main, collect_child, &mut found as *mut Vec<(Hwnd, bool)> as isize) };
    found.into_iter().filter(|&(_, edit)| edit).map(|(hwnd, _)| hwnd).collect()
}

/// The canvas repaints whenever the composition changes (hover, springs, text). A layered
/// window never shows those paints, so each one schedules a single present of the layer;
/// this keeps the pill live even while it sits behind other windows without its timer.
static PRESENT_PENDING: AtomicBool = AtomicBool::new(false);
static PRESENT_MSG: AtomicU32 = AtomicU32::new(0);
static HOOKED_CANVAS: AtomicIsize = AtomicIsize::new(0);
/// Set by each paint: the controls may have moved, so the next present looks them up again.
static LAYOUT_DIRTY: AtomicBool = AtomicBool::new(true);
static PILL_LAYOUT: std::sync::Mutex<Vec<Hwnd>> = std::sync::Mutex::new(Vec::new());
/// Set when the pill's own pixels changed; otherwise a present only redraws the glass.
static LAYER_DIRTY: AtomicBool = AtomicBool::new(true);
const CANVAS_SUBCLASS_ID: usize = 0x7e12;

fn present_message() -> u32 {
    let mut id = PRESENT_MSG.load(Ordering::Relaxed);
    if id == 0 {
        let name = wide("MoonFallPillPresent");
        id = unsafe { RegisterWindowMessageW(name.as_ptr()) };
        PRESENT_MSG.store(id, Ordering::Relaxed);
    }
    id
}

unsafe extern "system" fn canvas_subclass(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize, _: usize, _: usize) -> isize {
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    if msg == WM_PAINT {
        LAYOUT_DIRTY.store(true, Ordering::SeqCst);
        LAYER_DIRTY.store(true, Ordering::SeqCst);
    }
    if msg == WM_PAINT && PILL.load(Ordering::SeqCst) && !PRESENT_PENDING.swap(true, Ordering::SeqCst) {
        unsafe { PostMessageW(MAIN.load(Ordering::SeqCst), present_message(), 0, 0) };
    }
    result
}

const DRAG_SUBCLASS_ID: usize = 0x7e13;

unsafe extern "system" fn drag_passthrough(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize, _: usize, _: usize) -> isize {
    if msg == WM_NCHITTEST && on_drag_strip(lparam) {
        return HTTRANSPARENT;
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn hook_static_child(hwnd: Hwnd, _: isize) -> i32 {
    let mut buf = [0u16; 16];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), 16) };
    if String::from_utf16_lossy(&buf[..n.max(0) as usize]).eq_ignore_ascii_case("Static") {
        unsafe { SetWindowSubclass(hwnd, drag_passthrough, DRAG_SUBCLASS_ID, 0) };
    }
    1
}

/// Every native layer of Ajustes covers the top of the window, so each lets the drag strip
/// through to the window itself. Layers come and go with the screen, so this runs again.
fn hook_drag_strip(main: Hwnd) {
    static TICKS: AtomicU32 = AtomicU32::new(0);
    if TICKS.fetch_add(1, Ordering::Relaxed) % 30 == 0 {
        unsafe { EnumChildWindows(main, hook_static_child, 0) };
    }
}

fn hook_canvas(canvas: Hwnd) {
    if canvas != 0 && HOOKED_CANVAS.swap(canvas, Ordering::SeqCst) != canvas {
        unsafe { SetWindowSubclass(canvas, canvas_subclass, CANVAS_SUBCLASS_ID, 0) };
    }
}

/// The windows behind the pill changed: one present picks the new picture up.
fn request_present() {
    if PILL.load(Ordering::SeqCst) && !PRESENT_PENDING.swap(true, Ordering::SeqCst) {
        unsafe { PostMessageW(MAIN.load(Ordering::SeqCst), present_message(), 1, 0) };
    }
}

const BACKDROP_TIMER: usize = 0x7e13;
const BACKDROP_MS: u64 = 33;
static LAST_PRESENT_MS: AtomicU64 = AtomicU64::new(0);

fn clock_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

fn since_present_ms() -> u64 {
    clock_ms().saturating_sub(LAST_PRESENT_MS.load(Ordering::Relaxed))
}

/// Presents the pill after its own pixels may have changed.
fn present_pill(hwnd: Hwnd) {
    LAYER_DIRTY.store(true, Ordering::SeqCst);
    present_glass(hwnd);
}

/// Presents the pill; its own pixels are drawn again only when they changed.
fn present_glass(hwnd: Hwnd) {
    PRESENT_PENDING.store(false, Ordering::SeqCst);
    LAST_PRESENT_MS.store(clock_ms(), Ordering::Relaxed);
    let start = std::time::Instant::now();
    present_pill_frame(hwnd);
    plog("pill", start);
}

/// Opt-in timings (MOCIDA_PROFILE), never content.
fn plog(tag: &str, start: std::time::Instant) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("MOCIDA_PROFILE").is_some()) {
        return;
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("mocida-profile.log")) {
        let _ = writeln!(f, "{tag} {:.2}", start.elapsed().as_secs_f64() * 1000.);
    }
}

/// The pill's own pixels, premultiplied, kept between presents.
static PILL_PIXELS: std::sync::Mutex<(i32, i32, Vec<u32>)> = std::sync::Mutex::new((0, 0, Vec::new()));

/// Prints the canvas, the text fields and the waves, and turns them into premultiplied BGRA.
unsafe fn draw_layer(hwnd: Hwnd, mem: isize, pixels: &mut [u32], w: i32, h: i32, scale: f32) {
    let editors = {
        let Ok(mut layout) = PILL_LAYOUT.lock() else { return };
        if LAYOUT_DIRTY.swap(false, Ordering::SeqCst) || layout.is_empty() {
            *layout = pill_editors(hwnd);
            // Typing repaints only the field: it presents the layer as the canvas does.
            for &editor in layout.iter() {
                unsafe { SetWindowSubclass(editor, canvas_subclass, CANVAS_SUBCLASS_ID, 0) };
            }
        }
        layout.clone()
    };
    let canvas = unsafe { GetDlgItem(hwnd, CANVAS_ID) };
    hook_canvas(canvas);
    let t0 = std::time::Instant::now();
    if canvas != 0 {
        let mut at = Point::default();
        let mut saved = Point::default();
        unsafe {
            MapWindowPoints(canvas, hwnd, &mut at, 1);
            SetViewportOrgEx(mem, at.x, at.y, &mut saved);
            SendMessageW(canvas, WM_PRINTCLIENT, mem as usize, PRF_CLIENT);
            SetViewportOrgEx(mem, saved.x, saved.y, std::ptr::null_mut());
        }
    }
    plog("pill-canvas", t0);
    let t0 = std::time::Instant::now();
    unsafe { print_editors(hwnd, &editors, mem, pixels, w, h, scale) };
    plog("pill-editors", t0);
    draw_waves(pixels, w, h, scale);
    let light = PILL_LIGHT.load(Ordering::Relaxed);
    for pixel in pixels.iter_mut() {
        let (b, g, r) = (*pixel & 0xff, (*pixel >> 8) & 0xff, (*pixel >> 16) & 0xff);
        let peak = r.max(g).max(b);
        if !light {
            // The layer is drawn over black, so each pixel already is its colour
            // premultiplied by a coverage of its brightest channel: dark glass bodies
            // become nearly clear over the live glass, rims and text stay solid.
            *pixel = (peak << 24) | (r << 16) | (g << 8) | b;
            continue;
        }
        // Pure black (#000000) is transparent. Dark text of the light theme stays visible.
        let alpha = if peak <= 2 {
            0
        } else if peak < 40 {
            (peak - 2) * 70 / 38
        } else if peak < 110 {
            70 + (peak - 40) * 90 / 70
        } else {
            160 + (peak - 110) * 95 / 145
        };
        // Premultiplied BGRA, as UpdateLayeredWindow expects.
        let scaled = |c: u32| (c * alpha + 127) / 255;
        *pixel = (alpha << 24) | (scaled(r) << 16) | (scaled(g) << 8) | scaled(b);
    }
    if !MASCOT.load(Ordering::Relaxed) { draw_app_icon(pixels, w, h, scale); }
}

/// Draws the pill into a per-pixel alpha layer, over Mocida's Liquid Glass of the desktop
/// behind it. Only the composed canvas and the text fields are printed: the window's other
/// children are invisible hit targets, and printing them all repainted the canvas once per child.
fn present_pill_frame(hwnd: Hwnd) {
    let mut client = Rect::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (w, h) = (client.right - client.left, client.bottom - client.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.;
    if !FRAME_TIMER_ON.load(Ordering::SeqCst) && caret_in(hwnd) {
        unsafe { frame_timer(hwnd, Some(pill_frame_ms())) };
    }
    let t0 = std::time::Instant::now();
    desktop_glass::follow(hwnd, request_present);
    let backdrop = desktop_glass::backdrop();
    plog("pill-backdrop", t0);

    unsafe {
        let screen = GetDC(0);
        let mem = CreateCompatibleDC(screen);
        let info = PillBitmapInfo {
            size: std::mem::size_of::<PillBitmapInfo>() as u32,
            width: w,
            height: -h,
            planes: 1,
            bit_count: 32,
            ..Default::default()
        };
        let mut bits: *mut u8 = std::ptr::null_mut();
        let bitmap = CreateDIBSection(screen, &info, 0, &mut bits, 0, 0);
        if mem != 0 && bitmap != 0 && !bits.is_null() {
            let previous = SelectObject(mem, bitmap);
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
            if let Ok(mut kept) = PILL_PIXELS.lock() {
                if LAYER_DIRTY.swap(false, Ordering::SeqCst) || (kept.0, kept.1) != (w, h) {
                    draw_layer(hwnd, mem, pixels, w, h, scale);
                    *kept = (w, h, pixels.to_vec());
                } else {
                    pixels.copy_from_slice(&kept.2);
                }
            }
            if let Some(back) = backdrop.as_ref() {
                let t0 = std::time::Instant::now();
                desktop_glass::paint(pixels, back, &desktop_glass::regions(), scale);
                plog("pill-liquid", t0);
            }
            let mut origin = Rect::default();
            GetWindowRect(hwnd, &mut origin);
            let dst = Point { x: origin.left, y: origin.top };
            let size = PillSize { cx: w, cy: h };
            let src = Point::default();
            let blend = PillBlend { op: AC_SRC_OVER, flags: 0, alpha: 255, format: AC_SRC_ALPHA };
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if ex & WS_EX_LAYERED == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW | WS_EX_LAYERED);
            }
            if UpdateLayeredWindow(hwnd, screen, &dst, &size, mem, &src, 0, &blend, ULW_ALPHA) == 0 {
                // Reset WS_EX_LAYERED in case something switched the window to LWA mode.
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW) & !WS_EX_LAYERED);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW | WS_EX_LAYERED);
                UpdateLayeredWindow(hwnd, screen, &dst, &size, mem, &src, 0, &blend, ULW_ALPHA);
            }
            SelectObject(mem, previous);
        }
        if bitmap != 0 {
            DeleteObject(bitmap);
        }
        if mem != 0 {
            DeleteDC(mem);
        }
        ReleaseDC(0, screen);
    }
}

fn open_pill() {
    let main = MAIN.load(Ordering::SeqCst);
    if main == 0 || PILL.swap(true, Ordering::SeqCst) {
        return;
    }
    KEEP.store(false, Ordering::SeqCst);
    let reshape = !SHAPED.load(Ordering::SeqCst);
    if reshape {
        let mut rect = Rect::default();
        unsafe { GetWindowRect(main, &mut rect) };
        let saved = Saved {
            style: unsafe { GetWindowLongPtrW(main, GWL_STYLE) },
            ex_style: unsafe { GetWindowLongPtrW(main, GWL_EXSTYLE) },
            rect,
            visible: unsafe { IsWindowVisible(main) } != 0,
        };
        if let Ok(mut slot) = SAVED.lock() {
            *slot = Some(saved);
        }
    }
    crate::history::refresh_if_stale();
    // The agent acts on the window the person was using when they called the pill.
    let front = unsafe { GetForegroundWindow() };
    if front != main {
        PREVIOUS.store(front, Ordering::SeqCst);
    }
    let mut cursor = Point::default();
    let mut info = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, ..Default::default() };
    unsafe {
        GetCursorPos(&mut cursor);
        GetMonitorInfoW(MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    let scale = unsafe { GetDpiForWindow(main) }.max(96) as f32 / 96.;
    let (w, h) = ((PILL_W * scale).round() as i32, (PILL_H * scale).round() as i32);
    let x = info.work.left + (info.work.right - info.work.left - w) / 2;
    let y = info.work.top + (PILL_TOP * scale).round() as i32;
    REQUEST.store(2, Ordering::SeqCst);
    unsafe {
        let mut flags = SWP_SHOWWINDOW;
        if reshape {
            let ex_style = GetWindowLongPtrW(main, GWL_EXSTYLE);
            SetWindowLongPtrW(main, GWL_STYLE, WS_POPUP | WS_CLIPCHILDREN);
            SetWindowLongPtrW(main, GWL_EXSTYLE, ex_style | WS_EX_TOOLWINDOW | WS_EX_LAYERED);
            SHAPED.store(true, Ordering::SeqCst);
            flags |= SWP_FRAMECHANGED;
        }
        SetWindowDisplayAffinity(main, 0);
        SetWindowPos(main, HWND_TOPMOST, x, y, w, h, flags);
        InvalidateRect(main, std::ptr::null(), 1);
        frame_timer(main, Some(pill_frame_ms()));
        SetForegroundWindow(main);
        RegisterHotKey(TRAY.load(Ordering::SeqCst), ESCAPE_ID, MOD_NOREPEAT, VK_ESCAPE);
        PostMessageW(TRAY.load(Ordering::SeqCst), WM_FOCUS_PILL, 0, 0);
    }
}

static PENDING_REQUEST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Opens the pill and sends `text` as a request (Histórico › Repetir).
pub fn open_pill_with(text: String) {
    if crate::agent::BUSY.load(Ordering::SeqCst) {
        return;
    }
    if let Ok(mut slot) = PENDING_REQUEST.lock() {
        *slot = Some(text);
    }
    open_pill();
}

/// The pill opened by the name starts listening when nothing followed it.
static LISTEN_ON_OPEN: AtomicBool = AtomicBool::new(false);
static LAST_REQUEST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Called by the name listener, on its own thread: the pill opens on the tray's thread, with
/// the request said after the name or ready to hear it.
pub fn wake_with(request: Option<String>) {
    if crate::agent::BUSY.load(Ordering::SeqCst) || PILL.load(Ordering::SeqCst) {
        return;
    }
    match request {
        Some(text) => {
            if let Ok(mut slot) = PENDING_REQUEST.lock() {
                *slot = Some(text);
            }
        }
        None => LISTEN_ON_OPEN.store(true, Ordering::SeqCst),
    }
    unsafe { PostMessageW(TRAY.load(Ordering::SeqCst), WM_WAKE, 0, 0) };
}

/// When the last request was sent, for the open window after it.
pub fn last_request() -> Option<std::time::Instant> {
    LAST_REQUEST.lock().ok().and_then(|t| *t)
}

fn close_pill() {
    let main = MAIN.load(Ordering::SeqCst);
    if main == 0 || !PILL.swap(false, Ordering::SeqCst) {
        return;
    }
    unsafe { UnregisterHotKey(TRAY.load(Ordering::SeqCst), ESCAPE_ID) };
    let visible = SAVED.lock().ok().and_then(|s| s.as_ref().map(|s| s.visible)).unwrap_or(false);
    RESTORE_VISIBLE.store(visible, Ordering::SeqCst);
    REQUEST.store(3, Ordering::SeqCst);
    unsafe {
        SetWindowDisplayAffinity(main, 0);
        frame_timer(main, None);
        ShowWindow(main, SW_HIDE);
    }
    desktop_glass::stop();
    // Called over the open window, the pill gives it back; otherwise it stays pill-shaped and
    // hidden until the next call.
    if visible {
        unshape(main);
        unsafe { ShowWindow(main, SW_SHOW) };
    } else {
        wake(main);
    }
}

/// Gives the window its normal style and size back.
fn unshape(main: Hwnd) {
    if !SHAPED.swap(false, Ordering::SeqCst) {
        return;
    }
    let Some(saved) = SAVED.lock().ok().and_then(|mut s| s.take()) else { return };
    unsafe {
        SetWindowLongPtrW(main, GWL_STYLE, saved.style & !WS_VISIBLE);
        SetWindowLongPtrW(main, GWL_EXSTYLE, saved.ex_style);
        let r = saved.rect;
        SetWindowPos(main, HWND_NOTOPMOST, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOACTIVATE);
        // Back to the normal, opaque window: the content must be drawn again.
        InvalidateRect(main, std::ptr::null(), 1);
    }
}

pub fn pill_open() -> bool {
    PILL.load(Ordering::SeqCst)
}

pub fn pill_window() -> isize {
    if pill_open() { MAIN.load(Ordering::SeqCst) } else { 0 }
}

pub fn previous_window() -> isize {
    PREVIOUS.load(Ordering::SeqCst)
}

/// While the agent works, Esc belongs to the apps it acts on (the turn watches for a real
/// Esc press itself), so the pill's global Esc hotkey steps aside.
pub fn agent_started() {
    unsafe { UnregisterHotKey(TRAY.load(Ordering::SeqCst), ESCAPE_ID) };
    animate_pill();
}

pub fn agent_finished() {
    // The open window for the next request counts from when this one ended.
    if let Ok(mut t) = LAST_REQUEST.lock() {
        *t = Some(std::time::Instant::now());
    }
    if pill_open() && pill_in_front() {
        unsafe { RegisterHotKey(TRAY.load(Ordering::SeqCst), ESCAPE_ID, MOD_NOREPEAT, VK_ESCAPE) };
    }
}

fn pill_in_front() -> bool {
    let main = MAIN.load(Ordering::SeqCst);
    main != 0 && unsafe { GetForegroundWindow() } == main
}

fn toggle_pill() {
    if !PILL.load(Ordering::SeqCst) {
        open_pill();
    } else if KEEP.load(Ordering::SeqCst) && !pill_in_front() {
        // The kept pill is behind the person's work: the shortcut brings it back to type in.
        let main = MAIN.load(Ordering::SeqCst);
        unsafe {
            SetForegroundWindow(main);
            PostMessageW(TRAY.load(Ordering::SeqCst), WM_FOCUS_PILL, 0, 0);
        }
    } else {
        close_pill();
    }
}

unsafe extern "system" fn focus_edit(hwnd: Hwnd, _: isize) -> i32 {
    let mut buf = [0u16; 16];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), 16) };
    if String::from_utf16_lossy(&buf[..n.max(0) as usize]).eq_ignore_ascii_case("Edit") && unsafe { IsWindowVisible(hwnd) } != 0 {
        unsafe { SetFocus(hwnd) };
        return 0;
    }
    1
}

/// Changing the language rebuilds the whole interface, so the app starts a fresh copy of
/// itself on Ajustes › Geral and quits; the copy waits for this process to let go first.
pub fn relaunch() {
    let Ok(exe) = std::env::current_exe() else { return };
    let spawned = std::process::Command::new(exe)
        .args(["--after", &std::process::id().to_string(), "--tab", "7"])
        .spawn();
    if spawned.is_ok() {
        quit();
    }
}

/// `--after PID`: wait (up to 10 s) for the copy that started this one to exit, so the
/// single-instance lock and the notification-area icon are free.
pub fn wait_for_previous() {
    let mut args = std::env::args();
    while let Some(arg) = args.next() {
        if arg != "--after" {
            continue;
        }
        let Some(pid) = args.next().and_then(|p| p.parse::<u32>().ok()) else { return };
        const SYNCHRONIZE: u32 = 0x0010_0000;
        let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
        if handle != 0 {
            unsafe {
                WaitForSingleObject(handle, 10_000);
                CloseHandle(handle);
            }
        }
        return;
    }
}

fn quit() {
    close_pill();
    QUITTING.store(true, Ordering::SeqCst);
    remove_icon();
    let main = MAIN.load(Ordering::SeqCst);
    if main != 0 {
        unsafe { PostMessageW(main, WM_CLOSE, 0, 0) };
    }
}

fn app_icon(size_metric: i32) -> isize {
    let size = unsafe { GetSystemMetrics(size_metric) };
    unsafe { LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as *const u16, IMAGE_ICON, size, size, 0) }
}

fn notify_data() -> NotifyIconDataW {
    let mut data: NotifyIconDataW = unsafe { std::mem::zeroed() };
    data.size = std::mem::size_of::<NotifyIconDataW>() as u32;
    data.hwnd = TRAY.load(Ordering::SeqCst);
    data.id = 1;
    data
}

fn add_icon() {
    let mut data = notify_data();
    data.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.callback_message = WM_TRAY;
    data.icon = app_icon(SM_CXSMICON);
    for (slot, c) in data.tip.iter_mut().zip("MoonFall".encode_utf16()) {
        *slot = c;
    }
    unsafe { Shell_NotifyIconW(NIM_ADD, &mut data) };
}

fn remove_icon() {
    let mut data = notify_data();
    unsafe { Shell_NotifyIconW(NIM_DELETE, &mut data) };
}

fn show_menu(hwnd: Hwnd) {
    let menu = unsafe { CreatePopupMenu() };
    if menu == 0 {
        return;
    }
    let items: [(usize, &str); 3] = [(CMD_OPEN, "Abrir o MoonFall"), (CMD_SETTINGS, "Ajustes…"), (CMD_QUIT, "Sair do MoonFall")];
    for (id, label) in items {
        if id == CMD_QUIT {
            unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null()) };
        }
        let text = wide(&crate::i18n::tr(label));
        unsafe { AppendMenuW(menu, MF_STRING, id, text.as_ptr()) };
    }
    let mut at = Point::default();
    unsafe {
        GetCursorPos(&mut at);
        // Required so the menu closes when the person clicks elsewhere.
        SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, at.x, at.y, 0, hwnd, std::ptr::null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        run_command(picked as usize);
    }
}

fn run_command(id: usize) {
    match id {
        CMD_OPEN => show_main(),
        CMD_SETTINGS => {
            REQUEST.store(1, Ordering::SeqCst);
            show_main();
        }
        CMD_QUIT => quit(),
        _ => {}
    }
}

unsafe extern "system" fn tray_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_TRAY => match lparam as u32 {
            WM_LBUTTONUP => toggle_main(),
            WM_RBUTTONUP => show_menu(hwnd),
            _ => {}
        },
        WM_SHOW_EXISTING => {
            close_pill();
            show_main();
        }
        WM_HOTKEY if wparam as i32 == ESCAPE_ID => close_pill(),
        WM_HOTKEY => toggle_pill(),
        WM_WAKE => {
            if !PILL.load(Ordering::SeqCst) {
                open_pill();
            }
        }
        WM_FOCUS_PILL => {
            let main = MAIN.load(Ordering::SeqCst);
            if PILL.load(Ordering::SeqCst) && main != 0 {
                unsafe { EnumChildWindows(main, focus_edit, 0) };
            }
        }
        WM_DESTROY => remove_icon(),
        m if m != 0 && m as isize == TASKBAR_CREATED.load(Ordering::SeqCst) => add_icon(),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}

/// Closing the window keeps MoonFall running in the notification area, as on macOS.
unsafe extern "system" fn main_subclass(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize, _: usize, _: usize) -> isize {
    if msg == WM_CLOSE && !QUITTING.load(Ordering::SeqCst) {
        if PILL.load(Ordering::SeqCst) {
            close_pill();
        } else {
            hide_main();
        }
        return 0;
    }
    if msg == WM_NCHITTEST && on_drag_strip(lparam) {
        return HTCAPTION;
    }
    if PILL.load(Ordering::SeqCst) {
        // The pill is far below the window's minimum size.
        if msg == WM_GETMINMAXINFO {
            return 0;
        }
        if msg == WM_ACTIVATE {
            let busy = crate::agent::BUSY.load(Ordering::SeqCst);
            let tray = TRAY.load(Ordering::SeqCst);
            if wparam & 0xffff == WA_INACTIVE {
                // Clicking elsewhere keeps the pill on top; the shortcut brings it back to the
                // front, and Esc or the shortcut again closes it. Esc belongs to the other window.
                KEEP.store(true, Ordering::SeqCst);
                unsafe {
                    UnregisterHotKey(tray, ESCAPE_ID);
                    if busy || MASCOT.load(Ordering::Relaxed) || LISTEN_LEVEL.load(Ordering::SeqCst) >= 0 {
                        frame_timer(hwnd, Some(PILL_BEHIND_MS));
                    } else {
                        // Idle behind other windows: one still frame, no timer.
                        frame_timer(hwnd, None);
                    }
                }
                present_pill(hwnd);
            } else {
                unsafe {
                    if !busy {
                        RegisterHotKey(tray, ESCAPE_ID, MOD_NOREPEAT, VK_ESCAPE);
                    }
                    frame_timer(hwnd, Some(pill_frame_ms()));
                }
                // The next request acts on the window the person just left for the pill.
                let left = lparam;
                if left != 0 && crate::uia::window_process(left) != crate::uia::own_process() {
                    PREVIOUS.store(crate::uia::root(left), Ordering::SeqCst);
                }
            }
        }
        if msg == present_message() {
            // Windows behind may redraw at the monitor's rate; the glass follows at most 30 fps.
            let wait = BACKDROP_MS.saturating_sub(since_present_ms());
            if wparam == 1 && wait > 0 {
                unsafe { SetTimer(hwnd, BACKDROP_TIMER, wait as u32, 0) };
            } else {
                present_glass(hwnd);
            }
            return 0;
        }
        if msg == WM_TIMER && wparam == BACKDROP_TIMER {
            unsafe { KillTimer(hwnd, BACKDROP_TIMER) };
            present_glass(hwnd);
            return 0;
        }
        // Repaint the layer after the window has drawn its content.
        if msg == WM_PAINT {
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            present_pill(hwnd);
            return result;
        }
        if msg == WM_TIMER && wparam == PILL_FRAME_TIMER {
            present_pill(hwnd);
            let idle = !crate::agent::BUSY.load(Ordering::SeqCst) && LISTEN_LEVEL.load(Ordering::SeqCst) < 0;
            if idle && !MASCOT.load(Ordering::Relaxed) && unsafe { GetForegroundWindow() } != hwnd && !caret_in(hwnd) {
                unsafe { frame_timer(hwnd, None) };
            }
            return 0;
        }
    } else if msg == WM_TIMER && wparam == PILL_FRAME_TIMER {
        unsafe { frame_timer(hwnd, None) };
        return 0;
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn find_main(hwnd: Hwnd, _: isize) -> i32 {
    if hwnd == TRAY.load(Ordering::SeqCst) {
        return 1;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 64) };
    if String::from_utf16_lossy(&buf[..n.max(0) as usize]) == "MoonFall" {
        MAIN.store(hwnd, Ordering::SeqCst);
        return 0;
    }
    1
}

/// Runs once on the UI thread, right after the window exists.
pub fn install() {
    if TRAY.load(Ordering::SeqCst) != 0 {
        return;
    }
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let class = wide(TRAY_CLASS);
    let wc = WndClassExW {
        size: std::mem::size_of::<WndClassExW>() as u32,
        style: 0,
        proc_: tray_proc,
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: 0,
        cursor: 0,
        background: 0,
        menu_name: std::ptr::null(),
        class_name: class.as_ptr(),
        icon_small: 0,
    };
    unsafe { RegisterClassExW(&wc) };
    let title = wide("MoonFall Tray");
    // A hidden top-level window (not message-only) also receives TaskbarCreated after Explorer restarts.
    let tray = unsafe {
        CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, 0, 0, instance, std::ptr::null_mut())
    };
    if tray == 0 {
        return;
    }
    TRAY.store(tray, Ordering::SeqCst);
    let msg = wide("TaskbarCreated");
    TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(msg.as_ptr()) } as isize, Ordering::SeqCst);
    add_icon();

    unsafe { EnumThreadWindows(GetCurrentThreadId(), find_main, 0) };
    let main = MAIN.load(Ordering::SeqCst);
    if main != 0 {
        unsafe {
            SetWindowSubclass(main, main_subclass, 1, 0);
            SendMessageW(main, WM_SETICON, 0, app_icon(SM_CXSMICON));
            SendMessageW(main, WM_SETICON, 1, app_icon(SM_CXICON));
        }
    }
}

// --- Signals shared with versailles.mui ---

#[derive(Default)]
pub struct TrayHost {
    initialized: bool,
    screen_before_pill: i32,
    hotkey: Option<(String, String)>,
    launch: i32,
}

impl TrayHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            self.launch = i32::from(launch_at_login());
            b.set_i32("launchAtLogin", self.launch);
        }
        MASCOT.store(b.get_i32("mascot") == 1, Ordering::Relaxed);
        let icon = i32::from(app_icon_shown());
        if b.get_i32("pillAppIcon") != icon {
            b.set_i32("pillAppIcon", icon);
        }
        let main = MAIN.load(Ordering::SeqCst);
        let zoomed = i32::from(main != 0 && unsafe { IsZoomed(main) } != 0);
        if b.get_i32("winMaximized") != zoomed {
            b.set_i32("winMaximized", zoomed);
        }
        if main != 0 && !PILL.load(Ordering::SeqCst) {
            hook_drag_strip(main);
        }
        match REQUEST.swap(0, Ordering::SeqCst) {
            request @ (1 | 4) => {
                if IDLE.swap(false, Ordering::SeqCst) {
                    b.set_i32("screen", 1);
                    let main = MAIN.load(Ordering::SeqCst);
                    unsafe {
                        ShowWindow(main, if IsIconic(main) != 0 { SW_RESTORE } else { SW_SHOW });
                        SetForegroundWindow(main);
                    }
                } else if request == 1 {
                    b.set_i32("screen", 1);
                }
            }
            5 => {
                if !PILL.load(Ordering::SeqCst) && b.get_i32("screen") == 1 {
                    IDLE.store(true, Ordering::SeqCst);
                    b.set_i32("screen", SCREEN_IDLE);
                }
            }
            2 => {
                self.screen_before_pill = b.get_i32("screen");
                b.set_i32("screen", 2);
                b.set_i32("pillMic", 0);
                b.set_i32("pillAgent", 0);
                b.set("pillTitle", "Digite seu pedido");
                b.set("pillText", "");
                b.set_i32("pillReact", 0);
                if let Some(text) = PENDING_REQUEST.lock().ok().and_then(|mut s| s.take()) {
                    b.set("pillText", text);
                    b.set_i32("pillSubmit", 1);
                } else if LISTEN_ON_OPEN.swap(false, Ordering::SeqCst) {
                    b.set_i32("pillMic", 1);
                }
                // The layer must show the pill's screen, not the one it replaced.
                let main = MAIN.load(Ordering::SeqCst);
                if main != 0 {
                    unsafe { InvalidateRect(main, std::ptr::null(), 1) };
                }
            }
            3 => {
                b.set_i32("pillMic", 0);
                let back = if RESTORE_VISIBLE.load(Ordering::SeqCst) || self.screen_before_pill == 0 {
                    self.screen_before_pill
                } else {
                    IDLE.store(true, Ordering::SeqCst);
                    SCREEN_IDLE
                };
                b.set_i32("screen", back);
            }
            _ => {}
        }
        PILL_LIGHT.store(b.get_i32("pillTheme") == 2, Ordering::Relaxed);
        if b.get_i32("pillClose") == 1 {
            b.set_i32("pillClose", 0);
            unsafe { PostMessageW(TRAY.load(Ordering::SeqCst), WM_HOTKEY, ESCAPE_ID as usize, 0) };
        }
        if b.get_i32("pillSubmit") == 1 {
            b.set_i32("pillSubmit", 0);
            let text = b.get("pillText").unwrap_or_default().trim().to_owned();
            if !text.is_empty() && !crate::agent::BUSY.load(Ordering::SeqCst) {
                KEEP.store(true, Ordering::SeqCst);
                if let Ok(mut t) = LAST_REQUEST.lock() {
                    *t = Some(std::time::Instant::now());
                }
                match fastpath::run(&text) {
                    fastpath::Outcome::Opened(app) => {
                        crate::journal::record(&text, crate::journal::Kind::Done, &format!("Abriu {app}"));
                        let said = format!("{} {app}…", crate::i18n::tr("Abrindo"));
                        crate::speech::speak(&said);
                        crate::cursor::note(&said);
                        b.set("pillDetail", said);
                        b.set_i32("pillAgent", 3);
                        b.set("pillText", "");
                    }
                    fastpath::Outcome::NotFound(mut app) => {
                        crate::journal::record(&text, crate::journal::Kind::Failed, "");
                        if app.chars().count() > 28 {
                            app = app.chars().take(27).collect::<String>() + "…";
                        }
                        let said = format!("Não achei “{app}” neste PC.");
                        crate::speech::speak(&said);
                        b.set("pillDetail", said);
                        b.set_i32("pillAgent", 3);
                    }
                    fastpath::Outcome::Done(said) => {
                        crate::journal::record(&text, crate::journal::Kind::Done, &said);
                        crate::speech::speak(&said);
                        b.set("pillDetail", said);
                        b.set_i32("pillAgent", 3);
                        b.set("pillText", "");
                    }
                    fastpath::Outcome::Refused(why) => {
                        crate::journal::record(&text, crate::journal::Kind::Failed, why);
                        crate::speech::speak(&crate::i18n::tr(why));
                        notice(b, why);
                    }
                    fastpath::Outcome::Unsupported => crate::agent::submit(text),
                }
            }
        }
        if b.get_i32("hideWindow") == 1 {
            b.set_i32("hideWindow", 0);
            hide_main();
        }
        if b.get_i32("screen") == 0 && b.get_i32("page") == 6 && !onboarded() {
            mark_onboarded();
        }
        let launch = b.get_i32("launchAtLogin");
        if launch != self.launch {
            self.launch = launch;
            set_launch_at_login(launch == 1);
        }
        let shortcut = (
            b.get("shortcutA").unwrap_or_default().to_owned(),
            b.get("shortcutB").unwrap_or_default().to_owned(),
        );
        if self.hotkey.as_ref() != Some(&shortcut) {
            let tray = TRAY.load(Ordering::SeqCst);
            if tray != 0 {
                unsafe { UnregisterHotKey(tray, HOTKEY_ID) };
                let register = |a: &str, k: &str| {
                    hotkey_for(a, k).is_some_and(|(mods, vk)| unsafe {
                        RegisterHotKey(tray, HOTKEY_ID, mods | MOD_NOREPEAT, vk) != 0
                    })
                };
                let mut shortcut = shortcut;
                let note = if register(&shortcut.0, &shortcut.1) {
                    ""
                } else if self.hotkey.is_none() && shortcut == ("Alt".into(), "Espaço".into()) && register("Ctrl Alt", "Espaço") {
                    // PowerToys Run takes Alt + Espaço by default.
                    shortcut = ("Ctrl Alt".into(), "Espaço".into());
                    b.set("shortcutA", "Ctrl Alt");
                    "Alt + Espaço já é usado por outro app neste PC (por exemplo, o PowerToys Run). O MoonFall ficou com Ctrl + Alt + Espaço."
                } else {
                    "O Windows reserva essa combinação ou outro app já usa. Escolha outra."
                };
                b.set("shortcutNote", note);
                self.hotkey = Some(shortcut);
            }
        }
    }
}
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use mui_runtime::native::SignalBridge;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static PILL: AtomicBool = AtomicBool::new(false);
    static LAST_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);
    static PENDING_NOTICE: Mutex<Option<String>> = Mutex::new(None);

    pub struct SingleInstance(#[allow(dead_code)] isize);

    impl SingleInstance {
        pub fn acquire() -> Option<Self> {
            Some(Self(0))
        }
    }

    pub fn data_dir() -> PathBuf {
        crate::platform::data_dir()
    }

    pub fn onboarded() -> bool {
        data_dir().join("onboarded").is_file()
    }

    pub fn start_idle() {}

    pub fn notice(b: &mut SignalBridge<'_>, text: &str) {
        b.set("pillAgentText", text);
        if let Ok(mut g) = PENDING_NOTICE.lock() {
            *g = Some(text.to_string());
        }
    }

    pub fn set_app_icon(_target: &str) {}
    pub fn clear_app_icon() {}
    pub fn set_listening(_level: Option<i32>) {}

    pub fn fatal(message: &str) {
        eprintln!("MoonFall fatal: {message}");
    }

    pub fn open_pill_with(_text: String) {
        PILL.store(true, Ordering::SeqCst);
        if let Ok(mut g) = LAST_REQUEST.lock() {
            *g = Some(Instant::now());
        }
    }

    pub fn wake_with(_request: Option<String>) {
        PILL.store(true, Ordering::SeqCst);
        if let Ok(mut g) = LAST_REQUEST.lock() {
            *g = Some(Instant::now());
        }
    }

    pub fn last_request() -> Option<Instant> {
        LAST_REQUEST.lock().ok().and_then(|g| *g)
    }

    pub fn pill_open() -> bool {
        PILL.load(Ordering::SeqCst)
    }

    pub fn pill_window() -> isize {
        0
    }

    pub fn previous_window() -> isize {
        0
    }

    pub fn agent_started() {}
    pub fn agent_finished() {}
    pub fn relaunch() {}
    pub fn wait_for_previous() {}
    pub fn install() {}
    pub fn migrate_from_versailles() {}

    #[derive(Default)]
    pub struct TrayHost {
        initialized: bool,
    }

    impl TrayHost {
        pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
            if !self.initialized {
                self.initialized = true;
                b.set_i32("launchAtLogin", 0);
            }
            if b.get_i32("onboardingDone") != 0 && !onboarded() {
                let dir = data_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join("onboarded"), b"1");
            }
        }
    }
}

pub use imp::*;
