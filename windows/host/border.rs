//! Ajustes › Ações › "Borda na tela enquanto age" (off by default): a glowing frame around the
//! monitor Versailles is using while an agent turn runs, so the person sees at a glance that
//! Versailles is acting on the computer. One click-through layered window covers that monitor
//! and its bitmap is drawn once as a single continuous ring (corners included); only its
//! opacity breathes. It exists only during a turn and stays out of screenshots and recordings.

#[cfg(target_os = "windows")]
mod win {
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

type Hwnd = isize;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Size {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct Blend {
    op: u8,
    flags: u8,
    alpha: u8,
    format: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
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
struct WndClass {
    size: u32,
    style: u32,
    proc_: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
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
#[derive(Default)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
    private: u32,
}

use crate::tray::PillBitmapInfo as BitmapInfo;

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(class: *const WndClass) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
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
        param: *mut std::ffi::c_void,
    ) -> Hwnd;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn UpdateLayeredWindow(
        hwnd: Hwnd,
        dst_dc: isize,
        dst: *const Point,
        size: *const Size,
        src_dc: isize,
        src: *const Point,
        key: u32,
        blend: *const Blend,
        flags: u32,
    ) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn GetDC(hwnd: Hwnd) -> isize;
    fn ReleaseDC(hwnd: Hwnd, dc: isize) -> i32;
    fn MonitorFromWindow(hwnd: Hwnd, flags: u32) -> isize;
    fn GetForegroundWindow() -> Hwnd;
    fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    fn SetThreadDpiAwarenessContext(context: isize) -> isize;
    fn SetWindowDisplayAffinity(hwnd: Hwnd, affinity: u32) -> i32;
}

#[link(name = "shcore")]
extern "system" {
    fn GetDpiForMonitor(monitor: isize, kind: i32, x: *mut u32, y: *mut u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn CreateDIBSection(dc: isize, info: *const BitmapInfo, usage: u32, bits: *mut *mut u8, section: isize, offset: u32) -> isize;
    fn SelectObject(dc: isize, object: isize) -> isize;
    fn DeleteObject(object: isize) -> i32;
    fn DeleteDC(dc: isize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x8;
const WS_EX_TRANSPARENT: u32 = 0x20;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const WS_EX_LAYERED: u32 = 0x80000;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const SW_SHOWNOACTIVATE: i32 = 4;
const ULW_ALPHA: u32 = 0x2;
const AC_SRC_ALPHA: u8 = 0x1;
const PM_REMOVE: u32 = 0x1;
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
const MONITOR_DEFAULTTONEAREST: u32 = 0x2;

/// Glow depth in 96-dpi pixels, the breathing period, and the frame pace while it breathes.
const DEPTH: f32 = 14.;
const PERIOD: f32 = 2.4;
const FRAME: Duration = Duration::from_millis(33);

/// Shows the frame for one agent turn; dropping it fades the frame out and ends its thread.
pub struct Session {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new().name("versailles-border".into()).spawn(move || run(&flag)).ok();
        Self { stop, thread }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

unsafe extern "system" fn frame_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// The monitor Versailles is on: the one of its window, else the one of the window in front.
fn in_use_monitor() -> Option<(Rect, f32)> {
    let main = crate::tray::main_window();
    let hwnd = if main != 0 { main } else { unsafe { GetForegroundWindow() } };
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let (mut dx, mut dy) = (96u32, 96u32);
    if unsafe { GetDpiForMonitor(monitor, 0, &mut dx, &mut dy) } != 0 {
        dx = 96;
    }
    Some((info.monitor, dx.max(96) as f32 / 96.))
}

/// The glow's colour at `t` (0..1 around the screen): Versailles cyan into a soft violet and back.
fn colour(t: f32) -> [f32; 3] {
    let k = 0.5 - 0.5 * (t * std::f32::consts::TAU).cos();
    let cyan = [0.40, 0.95, 1.0];
    let violet = [0.55, 0.45, 1.0];
    [cyan[0] + (violet[0] - cyan[0]) * k, cyan[1] + (violet[1] - cyan[1]) * k, cyan[2] + (violet[2] - cyan[2]) * k]
}

/// Opacity `d` pixels in from the screen edge: a bright rim and a soft falloff inward.
fn falloff(d: f32, depth: f32, scale: f32) -> f32 {
    let rim = (2.2 * scale - d).clamp(0., 1.);
    let glow = (1. - d / depth).clamp(0., 1.).powi(2) * 0.75;
    rim.max(glow)
}

/// One layered window over the whole monitor: its bitmap is the continuous ring of light.
struct Frame {
    hwnd: Hwnd,
    dc: isize,
    bitmap: isize,
    previous: isize,
    pos: Point,
    size: (i32, i32),
}

impl Frame {
    fn create(screen: Rect, scale: f32) -> Option<Self> {
        let depth = (DEPTH * scale).round().max(4.) as i32;
        let (sw, sh) = (screen.right - screen.left, screen.bottom - screen.top);
        if sw <= 0 || sh <= 0 {
            return None;
        }
        let class: Vec<u16> = "VersaillesScreenBorder".encode_utf16().chain(Some(0)).collect();
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let wc = WndClass {
            size: std::mem::size_of::<WndClass>() as u32,
            style: 0,
            proc_: frame_proc,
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
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let pos = Point { x: screen.left, y: screen.top };
        let hwnd = unsafe { CreateWindowExW(ex, class.as_ptr(), std::ptr::null(), WS_POPUP, pos.x, pos.y, sw, sh, 0, 0, instance, std::ptr::null_mut()) };
        if hwnd == 0 {
            return None;
        }
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
        let info = BitmapInfo { size: std::mem::size_of::<BitmapInfo>() as u32, width: sw, height: -sh, planes: 1, bit_count: 32, ..Default::default() };
        let (dc, bitmap, bits) = unsafe {
            let screen_dc = GetDC(0);
            let dc = CreateCompatibleDC(screen_dc);
            let mut bits: *mut u8 = std::ptr::null_mut();
            let bitmap = CreateDIBSection(screen_dc, &info, 0, &mut bits, 0, 0);
            ReleaseDC(0, screen_dc);
            (dc, bitmap, bits)
        };
        if dc == 0 || bitmap == 0 || bits.is_null() {
            unsafe {
                if bitmap != 0 {
                    DeleteObject(bitmap);
                }
                if dc != 0 {
                    DeleteDC(dc);
                }
                DestroyWindow(hwnd);
            }
            return None;
        }
        let previous = unsafe { SelectObject(dc, bitmap) };
        let pixels = unsafe { std::slice::from_raw_parts_mut(bits as *mut u32, (sw * sh) as usize) };
        let (cx, cy) = (sw as f32 * 0.5, sh as f32 * 0.5);
        let depth_f = depth as f32;
        for y in 0..sh {
            for x in 0..sw {
                // Distance in from the nearest screen edge; the colour follows the angle around the centre,
                // so the ring has no seam and no gap at the corners.
                let d = x.min(y).min(sw - 1 - x).min(sh - 1 - y) as f32;
                let index = (y * sw + x) as usize;
                if d >= depth_f {
                    pixels[index] = 0;
                    continue;
                }
                let a = falloff(d + 0.5, depth_f, scale);
                let angle = ((y as f32 + 0.5 - cy).atan2(x as f32 + 0.5 - cx) / std::f32::consts::TAU) + 0.5;
                let c = colour(angle);
                let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
                pixels[index] = (byte(a) << 24) | (byte(c[0] * a) << 16) | (byte(c[1] * a) << 8) | byte(c[2] * a);
            }
        }
        let frame = Self { hwnd, dc, bitmap, previous, pos, size: (sw, sh) };
        frame.present(0., true);
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Some(frame)
    }

    fn present(&self, alpha: f32, with_bitmap: bool) {
        let blend = Blend { op: 0, flags: 0, alpha: (alpha.clamp(0., 1.) * 255.).round() as u8, format: AC_SRC_ALPHA };
        let size = Size { cx: self.size.0, cy: self.size.1 };
        let src = Point::default();
        unsafe {
            if with_bitmap {
                UpdateLayeredWindow(self.hwnd, 0, &self.pos, &size, self.dc, &src, 0, &blend, ULW_ALPHA);
            } else {
                UpdateLayeredWindow(self.hwnd, 0, std::ptr::null(), std::ptr::null(), 0, std::ptr::null(), 0, &blend, ULW_ALPHA);
            }
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
            DestroyWindow(self.hwnd);
        }
    }
}

fn pump() {
    let mut msg = Msg::default();
    while unsafe { PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) } != 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn run(stop: &AtomicBool) {
    unsafe { SetThreadDpiAwarenessContext(crate::cursor::PER_MONITOR_AWARE_V2) };
    let Some((rect, scale)) = in_use_monitor() else { return };
    let Some(frame) = Frame::create(rect, scale) else { return };
    let started = Instant::now();
    let breathe = |t: f32| 0.78 + 0.22 * (t * std::f32::consts::TAU / PERIOD).sin();
    while !stop.load(Ordering::SeqCst) {
        let t = started.elapsed().as_secs_f32();
        let fade_in = (t / 0.25).min(1.);
        frame.present(fade_in * breathe(t), false);
        pump();
        std::thread::sleep(FRAME);
    }
    let from = breathe(started.elapsed().as_secs_f32()) * (started.elapsed().as_secs_f32() / 0.25).min(1.);
    let leaving = Instant::now();
    loop {
        let k = (leaving.elapsed().as_secs_f32() / 0.22).min(1.);
        frame.present(from * (1. - k), false);
        pump();
        if k >= 1. {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glow_is_bright_at_the_edge_and_gone_inside() {
        assert!(falloff(0.5, 14., 1.) > 0.95);
        assert!(falloff(13.9, 14., 1.) < 0.01);
        assert!(falloff(6., 14., 1.) < falloff(3., 14., 1.));
        let a = colour(0.);
        let b = colour(0.5);
        assert!(a[1] > b[1]);
    }

    #[test]
    fn colour_is_continuous_around_the_ring() {
        // The seam of the angle (0 and 1) is the same colour, so the ring closes without a cut.
        let (start, end) = (colour(0.), colour(1.));
        for k in 0..3 {
            assert!((start[k] - end[k]).abs() < 1e-5);
        }
    }

    /// Shows the frame on the monitor in use for two seconds.
    #[test]
    #[ignore]
    fn shows_the_frame() {
        let session = Session::start();
        std::thread::sleep(Duration::from_secs(2));
        drop(session);
    }
}
}

#[cfg(target_os = "windows")]
pub use win::Session;

#[cfg(not(target_os = "windows"))]
pub struct Session;

#[cfg(not(target_os = "windows"))]
impl Session {
    pub fn start() -> Self {
        Self
    }
}
