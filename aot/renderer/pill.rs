//! Composites the command pill: the canvas, its text fields and the listening waves over
//! Mocida's Liquid Glass of the desktop, presented as a per-pixel alpha layer.

use mui_runtime::native::desktop_glass;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::Mutex;
use std::time::Instant;

type Hwnd = isize;
type Handler = extern "system" fn(Hwnd, u32, usize, isize) -> isize;
type Subclass = extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCHITTEST: u32 = 0x0084;
const WM_TIMER: u32 = 0x0113;
const WM_PRINTCLIENT: u32 = 0x0318;
const EM_GETSEL: u32 = 0x00B0;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x80;
const WS_EX_LAYERED: isize = 0x0008_0000;
const FRAME_TIMER: usize = 0x7e11;
const CANVAS_ID_SUB: usize = 0x7e12;
const DRAG_ID: usize = 0x7e13;
const BACKDROP_TIMER: usize = 0x7e14;
const CANVAS_ID: i32 = 100;
const ICON: i32 = 64;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Point { x: i32, y: i32 }
#[repr(C)]
#[derive(Default)]
struct BitmapInfo { size: u32, width: i32, height: i32, planes: u16, bits: u16, compression: u32, image: u32, xppm: i32, yppm: i32, used: u32, important: u32 }
#[repr(C)]
#[derive(Default)]
struct Gui { size: u32, flags: u32, active: Hwnd, focus: Hwnd, capture: Hwnd, menu: Hwnd, moving: Hwnd, caret: Hwnd, rect: Rect }
#[repr(C)]
struct FileInfo { icon: isize, index: i32, attributes: u32, name: [u16; 260], kind: [u16; 80] }

#[link(name = "user32")]
extern "system" {
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn PostMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
    fn SendMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
    fn GetWindowTextLengthW(h: Hwnd) -> i32;
    fn GetDlgItem(h: Hwnd, id: i32) -> Hwnd;
    fn IsWindowVisible(h: Hwnd) -> i32;
    fn IsZoomed(h: Hwnd) -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn GetWindowLongPtrW(h: Hwnd, i: i32) -> isize;
    fn SetWindowLongPtrW(h: Hwnd, i: i32, v: isize) -> isize;
    fn ScreenToClient(h: Hwnd, p: *mut Point) -> i32;
    fn GetWindowRect(h: Hwnd, r: *mut Rect) -> i32;
    fn GetClientRect(h: Hwnd, r: *mut Rect) -> i32;
    fn GetDpiForWindow(h: Hwnd) -> u32;
    fn GetDC(h: Hwnd) -> isize;
    fn ReleaseDC(h: Hwnd, dc: isize) -> i32;
    fn SetTimer(h: Hwnd, id: usize, ms: u32, f: usize) -> usize;
    fn KillTimer(h: Hwnd, id: usize) -> i32;
    fn UpdateLayeredWindow(h: Hwnd, dst_dc: isize, dst: *const Point, size: *const Point, src_dc: isize, src: *const Point, key: u32, blend: *const [u8; 4], flags: u32) -> i32;
    fn EnumChildWindows(h: Hwnd, f: extern "system" fn(Hwnd, isize) -> i32, p: isize) -> i32;
    fn GetClassNameW(h: Hwnd, name: *mut u16, max: i32) -> i32;
    fn GetFocus() -> Hwnd;
    fn GetGUIThreadInfo(thread: u32, info: *mut Gui) -> i32;
    fn GetCaretBlinkTime() -> u32;
    fn MapWindowPoints(from: Hwnd, to: Hwnd, p: *mut Point, n: u32) -> i32;
    fn DrawIconEx(dc: isize, x: i32, y: i32, icon: isize, cx: i32, cy: i32, step: u32, brush: isize, flags: u32) -> i32;
    fn DestroyIcon(icon: isize) -> i32;
    fn PrivateExtractIconsW(file: *const u16, index: i32, cx: i32, cy: i32, icons: *mut isize, ids: *mut u32, n: u32, flags: u32) -> u32;
}
#[link(name = "gdi32")]
extern "system" {
    fn SetViewportOrgEx(dc: isize, x: i32, y: i32, old: *mut Point) -> i32;
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn CreateDIBSection(dc: isize, info: *const BitmapInfo, usage: u32, bits: *mut *mut u32, section: isize, offset: u32) -> isize;
    fn SelectObject(dc: isize, o: isize) -> isize;
    fn DeleteObject(o: isize) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn GetTickCount() -> u32;
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(m: isize, name: *const u8) -> usize;
}
#[link(name = "shell32")]
extern "system" {
    fn SHGetFileInfoW(path: *const u16, attrs: u32, info: *mut FileInfo, size: u32, flags: u32) -> usize;
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

static SET_SUB: AtomicUsize = AtomicUsize::new(0);
static DEF_SUB: AtomicUsize = AtomicUsize::new(0);

unsafe fn subclass(h: Hwnd, f: Subclass, id: usize) -> bool {
    if SET_SUB.load(SeqCst) == 0 {
        let m = LoadLibraryW(wide("comctl32.dll").as_ptr());
        if m == 0 { return false; }
        // Ordinals work with both versions of comctl32.
        let set = GetProcAddress(m, 410 as *const u8);
        let def = GetProcAddress(m, 413 as *const u8);
        if set == 0 || def == 0 { return false; }
        DEF_SUB.store(def, SeqCst);
        SET_SUB.store(set, SeqCst);
    }
    let set: extern "system" fn(Hwnd, Subclass, usize, usize) -> i32 = std::mem::transmute(SET_SUB.load(SeqCst));
    set(h, f, id, 0) != 0
}

unsafe fn next(h: Hwnd, m: u32, w: usize, l: isize) -> isize {
    let def: Handler = std::mem::transmute(DEF_SUB.load(Relaxed));
    def(h, m, w, l)
}

static MAIN: AtomicIsize = AtomicIsize::new(0);
static HANDLER: AtomicUsize = AtomicUsize::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
static RESIZING: AtomicBool = AtomicBool::new(false);
static LIGHT: AtomicBool = AtomicBool::new(false);
static MASCOT: AtomicBool = AtomicBool::new(true);
static BUSY: AtomicBool = AtomicBool::new(false);
static WAVES: AtomicBool = AtomicBool::new(false);
static LEVEL: AtomicI32 = AtomicI32::new(-1);
static WAVE_LEVEL: AtomicU32 = AtomicU32::new(0);
static DROP: AtomicI32 = AtomicI32::new(-1);
static TIMER: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicBool = AtomicBool::new(false);
static PRESENT: AtomicU32 = AtomicU32::new(0);
static CANVAS: AtomicIsize = AtomicIsize::new(0);
static LAYOUT_DIRTY: AtomicBool = AtomicBool::new(true);
static LAYER_DIRTY: AtomicBool = AtomicBool::new(true);
static LAST: AtomicU64 = AtomicU64::new(0);
static LAYOUT: Mutex<Vec<Hwnd>> = Mutex::new(Vec::new());
static PIXELS: Mutex<(i32, i32, Vec<u32>)> = Mutex::new((0, 0, Vec::new()));
static APP_ICON: Mutex<Option<(Vec<u32>, Instant)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

fn present_message() -> u32 {
    let mut id = PRESENT.load(Relaxed);
    if id == 0 {
        id = unsafe { RegisterWindowMessageW(wide("MoonFallPillPresent").as_ptr()) };
        PRESENT.store(id, Relaxed);
    }
    id
}

fn clock() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn frame_ms() -> u32 {
    if MASCOT.load(Relaxed) || LEVEL.load(Relaxed) >= 0 || BUSY.load(Relaxed) { return 33; }
    match unsafe { GetCaretBlinkTime() } {
        0 | u32::MAX => 500,
        ms => ms.clamp(250, 1000),
    }
}

unsafe fn timer(h: Hwnd, ms: Option<u32>) {
    TIMER.store(ms.is_some(), SeqCst);
    match ms {
        Some(ms) => { SetTimer(h, FRAME_TIMER, ms, 0); }
        None => { KillTimer(h, FRAME_TIMER); }
    }
}

fn animate() {
    let main = MAIN.load(SeqCst);
    if main != 0 && OPEN.load(SeqCst) {
        unsafe { timer(main, Some(if GetForegroundWindow() == main { frame_ms() } else { 120 })) }
    }
}

fn redraw() {
    LAYER_DIRTY.store(true, SeqCst);
    animate();
}

fn caret_in(main: Hwnd) -> bool {
    let mut g = Gui { size: std::mem::size_of::<Gui>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut g) != 0 && g.caret != 0 && g.active == main }
}

unsafe fn class_of(h: Hwnd) -> String {
    let mut buf = [0u16; 16];
    let n = GetClassNameW(h, buf.as_mut_ptr(), 16);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

extern "system" fn collect(h: Hwnd, list: isize) -> i32 {
    unsafe {
        let mut r = Rect::default();
        GetClientRect(h, &mut r);
        if IsWindowVisible(h) != 0 && r.right > 4 && r.bottom > 4 && class_of(h).eq_ignore_ascii_case("Edit") {
            (*(list as *mut Vec<Hwnd>)).push(h);
        }
    }
    1
}

extern "system" fn canvas_proc(h: Hwnd, m: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
    let out = unsafe { next(h, m, w, l) };
    if m == WM_PAINT {
        LAYOUT_DIRTY.store(true, SeqCst);
        LAYER_DIRTY.store(true, SeqCst);
        if OPEN.load(SeqCst) && !PENDING.swap(true, SeqCst) {
            unsafe { PostMessageW(MAIN.load(SeqCst), present_message(), 0, 0) };
        }
    }
    out
}

fn point_of(l: isize) -> Point { Point { x: (l as i16) as i32, y: ((l >> 16) as i16) as i32 } }

unsafe fn on_strip(l: isize) -> bool {
    let main = MAIN.load(SeqCst);
    let mut p = point_of(l);
    let mut r = Rect::default();
    if main == 0 || ScreenToClient(main, &mut p) == 0 || GetClientRect(main, &mut r) == 0 { return false; }
    let s = GetDpiForWindow(main).max(96) as f32 / 96.0;
    let (x, y) = (p.x as f32, p.y as f32);
    if OPEN.load(SeqCst) {
        return x < 56.0 * s || y < 10.0 * s || y > r.bottom as f32 - 10.0 * s;
    }
    p.y >= 0 && y < 36.0 * s && p.x >= 0 && x < r.right as f32 - 124.0 * s
}

unsafe fn on_edge(l: isize) -> bool {
    let main = MAIN.load(SeqCst);
    let mut p = point_of(l);
    let mut r = Rect::default();
    if main == 0 || OPEN.load(SeqCst) || IsZoomed(main) != 0 || ScreenToClient(main, &mut p) == 0 || GetClientRect(main, &mut r) == 0 { return false; }
    let e = 8 * GetDpiForWindow(main).max(96) as i32 / 96;
    p.x < e || p.y < e || p.x >= r.right - e || p.y >= r.bottom - e
}

extern "system" fn drag_proc(h: Hwnd, m: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
    unsafe {
        if m == WM_NCHITTEST && (on_strip(l) || on_edge(l)) { return -1; }
        next(h, m, w, l)
    }
}

extern "system" fn hook_static(h: Hwnd, _: isize) -> i32 {
    unsafe { if class_of(h).eq_ignore_ascii_case("Static") { subclass(h, drag_proc, DRAG_ID); } }
    1
}

fn request_present() {
    if OPEN.load(SeqCst) && !PENDING.swap(true, SeqCst) {
        unsafe { PostMessageW(MAIN.load(SeqCst), present_message(), 1, 0) };
    }
}

fn present(h: Hwnd, dirty: bool) {
    if dirty { LAYER_DIRTY.store(true, SeqCst); }
    PENDING.store(false, SeqCst);
    LAST.store(clock(), Relaxed);
    frame(h);
}

extern "system" fn main_proc(h: Hwnd, m: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
    unsafe {
        let handler: Handler = std::mem::transmute(HANDLER.load(SeqCst));
        if m == WM_CLOSE && handler(h, m, w, l) == 0 { return 0; }
        if m == WM_NCHITTEST && on_strip(l) { return 2; }
        if OPEN.load(SeqCst) {
            if m == WM_GETMINMAXINFO { return 0; }
            if m == WM_ACTIVATE {
                handler(h, m, w, l);
                if w & 0xffff == 0 {
                    let live = BUSY.load(Relaxed) || MASCOT.load(Relaxed) || LEVEL.load(Relaxed) >= 0;
                    timer(h, live.then_some(120));
                    present(h, true);
                } else {
                    timer(h, Some(frame_ms()));
                }
            }
            if m == present_message() {
                let wait = 33u64.saturating_sub(clock().saturating_sub(LAST.load(Relaxed)));
                if w == 1 && wait > 0 { SetTimer(h, BACKDROP_TIMER, wait as u32, 0); } else { present(h, false); }
                return 0;
            }
            if m == WM_TIMER && w == BACKDROP_TIMER {
                KillTimer(h, BACKDROP_TIMER);
                present(h, false);
                return 0;
            }
            if m == WM_PAINT {
                let out = next(h, m, w, l);
                present(h, true);
                return out;
            }
            if m == WM_TIMER && w == FRAME_TIMER {
                present(h, true);
                let idle = !BUSY.load(Relaxed) && LEVEL.load(Relaxed) < 0;
                if idle && !MASCOT.load(Relaxed) && GetForegroundWindow() != h && !caret_in(h) { timer(h, None); }
                return 0;
            }
        } else if m == WM_TIMER && w == FRAME_TIMER {
            timer(h, None);
            return 0;
        }
        next(h, m, w, l)
    }
}

fn waves(px: &mut [u32], w: i32, h: i32, s: f32) {
    let target = LEVEL.load(Relaxed);
    if target < 0 || !WAVES.load(Relaxed) {
        WAVE_LEVEL.store(0f32.to_bits(), Relaxed);
        return;
    }
    let prev = f32::from_bits(WAVE_LEVEL.load(Relaxed));
    let goal = target as f32 / 100.;
    let level = prev + (goal - prev) * if goal > prev { 0.55 } else { 0.18 };
    WAVE_LEVEL.store(level.to_bits(), Relaxed);
    let t = unsafe { GetTickCount() } as f32 / 1000.;
    let stops: [[f32; 3]; 4] = if LIGHT.load(Relaxed) {
        [[226., 52., 128.], [124., 64., 236.], [36., 104., 236.], [0., 150., 196.]]
    } else {
        [[255., 102., 176.], [176., 120., 255.], [92., 156., 255.], [86., 236., 255.]]
    };
    let palette = |u: f32| -> [f32; 3] {
        let u = (u + 0.06 * (t * 0.7).sin()).clamp(0., 1.) * 3.;
        let i = (u.floor() as usize).min(2);
        let f = u - i as f32;
        let f = f * f * (3. - 2. * f);
        let (a, b) = (stops[i], stops[i + 1]);
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
    };
    const BARS: usize = 7;
    let (left, right, middle) = (56. * s, 98. * s, 30. * s);
    let step = (right - left) / (BARS - 1) as f32;
    let half = 1.6 * s;
    let glow = 4.5 * s;
    let centre = (BARS - 1) as f32 / 2.;
    for i in 0..BARS {
        let k = i as f32;
        let env = (-((k - centre) / (BARS as f32 * 0.28)).powi(2)).exp();
        let wobble = 0.55 + 0.45 * (t * 7.3 + k * 0.62).sin() * (t * 3.1 + k * 1.7).cos();
        let breathe = 0.5 + 0.5 * (t * 2.4 + k * 0.35).sin();
        let reach = (1.4 + 1.1 * breathe) * s + level.powf(0.8) * env * wobble.abs() * 14. * s;
        let x = left + k * step;
        let color = palette(k / (BARS - 1) as f32);
        let (y0, y1) = (middle - reach, middle + reach);
        let pad = half + glow + 1.;
        let (px0, px1) = ((x - pad).floor().max(0.) as i32, (x + pad).ceil().min(w as f32 - 1.) as i32);
        let (py0, py1) = ((y0 - pad).floor().max(0.) as i32, (y1 + pad).ceil().min(h as f32 - 1.) as i32);
        let strength = 0.6 + 0.4 * env;
        for py in py0..=py1 {
            for qx in px0..=px1 {
                let (fx, fy) = (qx as f32 + 0.5, py as f32 + 0.5);
                let dy = if fy < y0 + half { fy - (y0 + half) } else if fy > y1 - half { fy - (y1 - half) } else { 0. };
                let d = ((fx - x).powi(2) + dy.powi(2)).sqrt() - half;
                let body = (0.5 - d).clamp(0., 1.);
                let halo = if d > 0. { (1. - d / glow).clamp(0., 1.).powi(2) * 0.32 } else { 0. };
                let cov = (body + halo * (1. - body)) * strength;
                if cov <= 0. { continue; }
                let core = (1. - ((fx - x).abs() / half.max(0.5))).clamp(0., 1.) * body * 0.35;
                let p = &mut px[(py * w + qx) as usize];
                let old = *p;
                let ch = |shift: u32, idx: usize| {
                    let base = ((old >> shift) & 0xff) as f32;
                    let c = color[idx] + (255. - color[idx]) * core;
                    ((base + (c - base) * cov).round().clamp(0., 255.) as u32) << shift
                };
                *p = ch(16, 0) | ch(8, 1) | ch(0, 2);
            }
        }
    }
}

unsafe fn editors(main: Hwnd, list: &[Hwnd], dc: isize, px: &mut [u32], bw: i32, bh: i32, s: f32) {
    let focus = GetFocus();
    let light = LIGHT.load(Relaxed);
    for &e in list {
        let mut o = Point::default();
        let mut r = Rect::default();
        MapWindowPoints(e, main, &mut o, 1);
        GetClientRect(e, &mut r);
        let (x0, y0) = (o.x.max(0), o.y.max(0));
        let (x1, y1) = ((o.x + r.right).min(bw), (o.y + r.bottom).min(bh));
        if x1 <= x0 || y1 <= y0 { continue; }
        let (ew, eh) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let at = |row: usize| ((y0 + row as i32) * bw + x0) as usize;
        let mut saved = vec![0u32; ew * eh];
        for row in 0..eh { saved[row * ew..(row + 1) * ew].copy_from_slice(&px[at(row)..at(row) + ew]); }
        let mut prev = Point::default();
        SetViewportOrgEx(dc, o.x, o.y, &mut prev);
        SendMessageW(e, WM_PRINTCLIENT, dc as usize, 4);
        SetViewportOrgEx(dc, prev.x, prev.y, std::ptr::null_mut());
        let mut g = Gui { size: std::mem::size_of::<Gui>() as u32, ..Default::default() };
        let has = GetGUIThreadInfo(GetCurrentThreadId(), &mut g) != 0 && (g.caret == e || (g.caret == 0 && e == focus));
        let mut caret = None;
        if has {
            let blink = GetCaretBlinkTime();
            if blink == 0 || blink == u32::MAX || (GetTickCount() / blink) % 2 == 0 {
                let c = g.rect;
                let (x, y) = if g.caret == e { (c.left, c.top) } else { (2, ((r.bottom as f32 - 17. * s) * 0.5) as i32) };
                let cw = (c.right - c.left).max((s.round() as i32).max(1));
                let chh = if c.bottom > c.top { c.bottom - c.top } else { (17. * s).round() as i32 };
                caret = Some((o.x + x, o.y + y, cw, chh));
            }
        }
        let bg = px[at(0)];
        let (mut from, mut to) = (0u32, 0u32);
        SendMessageW(e, EM_GETSEL, &mut from as *mut u32 as usize, &mut to as *mut u32 as isize);
        let ink = if light { [11u32, 19, 38] } else { [255u32; 3] };
        let strength = if GetWindowTextLengthW(e) == 0 { 185 } else { 255 };
        let split = |p: u32| ((p & 0xff) as i32, ((p >> 8) & 0xff) as i32, ((p >> 16) & 0xff) as i32);
        let (bb, bgc, br) = split(bg);
        let diff = |p: u32| { let (b, g, r) = split(p); (r - br).abs().max((g - bgc).abs()).max((b - bb).abs()) };
        let mut most = 0;
        for row in 0..eh { for &p in &px[at(row)..at(row) + ew] { most = most.max(diff(p)); } }
        for row in 0..eh {
            for col in 0..ew {
                let i = at(row) + col;
                let p = px[i];
                let d = diff(p);
                let base = saved[row * ew + col];
                if d <= 6 { px[i] = base; continue; }
                let mut t = ((d - 6) * 255 / 120).min(255) as u32;
                let (b, g, r) = split(p);
                let (mut r, mut g, mut b) = (r as u32, g as u32, b as u32);
                if from == to && most > 12 {
                    t = ((d - 6) * 255 / (most - 6)).min(255) as u32 * strength / 255;
                    [r, g, b] = ink;
                }
                let inv = 255 - t;
                let mix = |c: u32, sh: u32| ((c * t + ((base >> sh) & 0xff) * inv + 127) / 255) << sh;
                px[i] = mix(r, 16) | mix(g, 8) | mix(b, 0);
            }
        }
        if let Some((cx, cy, cw, chh)) = caret {
            let ink = if light { 0x0010_1828 } else { 0x00ff_ffff };
            for y in cy.max(0)..(cy + chh).min(bh) {
                for x in cx.max(0)..(cx + cw).min(bw) { px[(y * bw + x) as usize] = ink; }
            }
        }
    }
}

fn icon_shown() -> bool {
    let mut slot = lock(&APP_ICON);
    if slot.as_ref().is_some_and(|(_, at)| at.elapsed().as_secs() >= 30) {
        *slot = None;
        drop(slot);
        redraw();
        return false;
    }
    slot.is_some()
}

fn draw_icon(px: &mut [u32], w: i32, h: i32, s: f32) {
    if !icon_shown() { return; }
    let Some(icon) = lock(&APP_ICON).as_ref().map(|(p, _)| p.clone()) else { return };
    let n = ICON as usize;
    let (x0, y0) = ((16. * s).round() as i32, (14. * s).round() as i32);
    let sz = (32. * s).round().max(1.) as i32;
    let ratio = n as f32 / sz as f32;
    let ch = |p: u32, sh: u32| ((p >> sh) & 0xff) as f32;
    for dy in 0..sz {
        let py = y0 + dy;
        if py < 0 || py >= h { continue; }
        for dx in 0..sz {
            let qx = x0 + dx;
            if qx < 0 || qx >= w { continue; }
            let (sx0, sy0) = ((dx as f32 * ratio) as usize, (dy as f32 * ratio) as usize);
            let sx1 = (((dx + 1) as f32 * ratio).ceil() as usize).clamp(sx0 + 1, n);
            let sy1 = (((dy + 1) as f32 * ratio).ceil() as usize).clamp(sy0 + 1, n);
            let mut sum = [0f32; 4];
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let p = icon[sy * n + sx];
                    for (k, sh) in [24, 16, 8, 0].into_iter().enumerate() { sum[k] += ch(p, sh); }
                }
            }
            let count = ((sx1 - sx0) * (sy1 - sy0)) as f32;
            let [a, r, g, b] = sum.map(|v| v / count);
            if a < 0.5 { continue; }
            let i = (py * w + qx) as usize;
            let dst = px[i];
            let keep = 1. - a / 255.;
            let over = |src: f32, sh: u32| ((src + ch(dst, sh) * keep).round().min(255.) as u32) << sh;
            px[i] = over(a, 24) | over(r, 16) | over(g, 8) | over(b, 0);
        }
    }
}

unsafe fn layer(h: Hwnd, mem: isize, px: &mut [u32], w: i32, hh: i32, s: f32) {
    let list = {
        let mut layout = lock(&LAYOUT);
        if LAYOUT_DIRTY.swap(false, SeqCst) || layout.is_empty() {
            let mut found: Vec<Hwnd> = Vec::new();
            EnumChildWindows(h, collect, &mut found as *mut Vec<Hwnd> as isize);
            for &e in &found { subclass(e, canvas_proc, CANVAS_ID_SUB); }
            *layout = found;
        }
        layout.clone()
    };
    let canvas = GetDlgItem(h, CANVAS_ID);
    if canvas != 0 {
        if CANVAS.swap(canvas, SeqCst) != canvas { subclass(canvas, canvas_proc, CANVAS_ID_SUB); }
        let (mut at, mut old) = (Point::default(), Point::default());
        MapWindowPoints(canvas, h, &mut at, 1);
        SetViewportOrgEx(mem, at.x, at.y, &mut old);
        SendMessageW(canvas, WM_PRINTCLIENT, mem as usize, 4);
        SetViewportOrgEx(mem, old.x, old.y, std::ptr::null_mut());
    }
    editors(h, &list, mem, px, w, hh, s);
    waves(px, w, hh, s);
    let light = LIGHT.load(Relaxed);
    let luna = MASCOT.load(Relaxed);
    let (inset, rad) = (4. * s, 26. * s);
    let (wf, hf) = (w as f32, hh as f32);
    for (idx, p) in px.iter_mut().enumerate() {
        let x = (idx as i32 % w) as f32 + 0.5;
        let y = (idx as i32 / w) as f32 + 0.5;
        let cx = (x - wf * 0.5).abs() - (wf * 0.5 - inset - rad);
        let cy = (y - hf * 0.5).abs() - (hf * 0.5 - inset - rad);
        let dist = cx.max(0.).hypot(cy.max(0.)) + cx.max(cy).min(0.) - rad;
        if dist >= 1. { *p = 0; continue; }
        let mask = (0.5 - dist).clamp(0., 1.);
        let (b, g, r) = (*p & 0xff, (*p >> 8) & 0xff, (*p >> 16) & 0xff);
        if !light {
            let peak = r.max(g).max(b);
            let m = |c: u32| ((c as f32 * mask).round() as u32).min(255);
            let cover = (15.9 * s + 0.5 - (x - 32. * s).hypot(y - 30. * s)).clamp(0., 1.);
            let solid = if luna { (cover * 255.).round() as u32 } else { 0 };
            *p = (m(peak).max(solid) << 24) | (m(r) << 16) | (m(g) << 8) | m(b);
            continue;
        }
        let alpha = ((236. * mask).round() as u32).min(255);
        let sc = |c: u32| (c * alpha + 127) / 255;
        *p = (alpha << 24) | (sc(r) << 16) | (sc(g) << 8) | sc(b);
    }
    if !luna { draw_icon(px, w, hh, s); }
}

fn shape(phase: i32) -> (i32, i32, i32) {
    let t = phase.clamp(0, 100) as f32 / 100.;
    let a = ((t - 0.34) / 0.66).clamp(0., 1.);
    let wide = a * a * (3. - 2. * a);
    let fall = (t / 0.68).min(1.);
    let top = 31. + 49. * fall * fall * (3. - 2. * fall) - 6. * wide;
    ((24. + 380. * wide).round() as i32, (24. + 110. * wide).round() as i32, top.round() as i32)
}

fn contour(px: &mut [u32], width: i32, s: f32) {
    let p = DROP.load(Relaxed);
    if p < 0 { return; }
    let (w, h, top) = shape(p);
    let r = (h as f32 / 2.).min(24.);
    let blend = (0.9 * (60 - p) as f32).clamp(0., 14.);
    for (i, q) in px.iter_mut().enumerate() {
        let x = ((i as i32 % width) as f32 + 0.5) / s - 230.;
        let y = ((i as i32 / width) as f32 + 0.5) / s;
        if y < 48. { continue; }
        let a = (x.abs() - 200.).max(0.).hypot(y - 30.) - 26.;
        let dx = x.abs() - (w as f32 / 2. - r);
        let dy = (y - top as f32 - h as f32 / 2.).abs() - (h as f32 / 2. - r);
        let d = dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - r;
        let join = (blend - (a - d).abs()).max(0.);
        let dist = a.min(d) - join * join / (4. * blend.max(0.001));
        if dist >= 0.5 {
            *q = 0;
        } else if dist > -0.5 {
            let m = ((0.5 - dist) * 255.).round() as u32;
            let o = *q;
            let part = |sh: u32| (((o >> sh) & 255) * m / 255) << sh;
            *q = part(0) | part(8) | part(16) | part(24);
        }
    }
}

fn info(w: i32, h: i32) -> BitmapInfo {
    BitmapInfo { size: std::mem::size_of::<BitmapInfo>() as u32, width: w, height: -h, planes: 1, bits: 32, ..Default::default() }
}

fn frame(h: Hwnd) {
    if RESIZING.load(SeqCst) { return; }
    unsafe {
        let mut c = Rect::default();
        GetClientRect(h, &mut c);
        let (w, hh) = (c.right - c.left, c.bottom - c.top);
        if w <= 0 || hh <= 0 { return; }
        let s = GetDpiForWindow(h).max(96) as f32 / 96.;
        if !TIMER.load(SeqCst) && caret_in(h) { timer(h, Some(frame_ms())); }
        desktop_glass::follow(h, request_present);
        let mut back = desktop_glass::backdrop();
        let screen = GetDC(0);
        let mem = CreateCompatibleDC(screen);
        let mut bits: *mut u32 = std::ptr::null_mut();
        let bmp = CreateDIBSection(screen, &info(w, hh), 0, &mut bits, 0, 0);
        if mem != 0 && bmp != 0 && !bits.is_null() {
            let old = SelectObject(mem, bmp);
            let px = std::slice::from_raw_parts_mut(bits, (w * hh) as usize);
            {
                let mut kept = lock(&PIXELS);
                if LAYER_DIRTY.swap(false, SeqCst) || (kept.0, kept.1) != (w, hh) {
                    layer(h, mem, px, w, hh, s);
                    *kept = (w, hh, px.to_vec());
                } else {
                    px.copy_from_slice(&kept.2);
                }
            }
            if let Some(b) = back.as_mut() {
                desktop_glass::make_legible(&mut b.pixels, LIGHT.load(Relaxed));
                desktop_glass::paint_composed(px, b, &desktop_glass::regions(), s);
            }
            contour(px, w, s);
            let mut o = Rect::default();
            GetWindowRect(h, &mut o);
            let dst = Point { x: o.left, y: o.top };
            let size = Point { x: w, y: hh };
            let src = Point::default();
            let blend = [0u8, 0, 255, 1];
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if ex & WS_EX_LAYERED == 0 { SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW | WS_EX_LAYERED); }
            if UpdateLayeredWindow(h, screen, &dst, &size, mem, &src, 0, &blend, 2) == 0 {
                SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW) & !WS_EX_LAYERED);
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW | WS_EX_LAYERED);
                UpdateLayeredWindow(h, screen, &dst, &size, mem, &src, 0, &blend, 2);
            }
            SelectObject(mem, old);
        }
        if bmp != 0 { DeleteObject(bmp); }
        if mem != 0 { DeleteDC(mem); }
        ReleaseDC(0, screen);
    }
}

/// Hooks the main window. `handler` sees WM_CLOSE (0 keeps it open) and the pill's WM_ACTIVATE.
#[no_mangle]
pub extern "C" fn mui_pill_attach(main: isize, handler: usize) -> i32 {
    if main == 0 || handler == 0 { return 0; }
    MAIN.store(main, SeqCst);
    HANDLER.store(handler, SeqCst);
    unsafe { subclass(main, main_proc, 1) as i32 }
}

/// Controls the compositor. Must run on the renderer thread for the window operations.
#[no_mangle]
pub extern "C" fn mui_pill_set(what: i32, value: i64) -> i64 {
    let main = MAIN.load(SeqCst);
    let on = value != 0;
    unsafe {
        match what {
            0 => {
                OPEN.store(on, SeqCst);
                if !on && main != 0 {
                    timer(main, None);
                    desktop_glass::stop();
                }
            }
            1 => {
                RESIZING.store(on, SeqCst);
                if !on && main != 0 {
                    LAYER_DIRTY.store(true, SeqCst);
                    timer(main, Some(frame_ms()));
                }
            }
            2 => MASCOT.store(on, Relaxed),
            3 => {
                BUSY.store(on, Relaxed);
                if on { animate(); }
            }
            4 => WAVES.store(on, Relaxed),
            5 => {
                let level = if value < 0 { -1 } else { value.min(100) as i32 };
                if LEVEL.swap(level, Relaxed) < 0 && level >= 0 { animate(); }
            }
            6 => DROP.store(value as i32, Relaxed),
            7 => {
                if LIGHT.swap(on, Relaxed) != on { LAYER_DIRTY.store(true, SeqCst); }
            }
            8 => mui_runtime::native::set_auto_ink(if value < 0 { None } else { Some(on) }),
            9 => return match desktop_glass::behind_is_light() { Some(true) => 1, Some(false) => 0, None => -1 },
            10 => if main != 0 { EnumChildWindows(main, hook_static, 0); },
            11 => LAYER_DIRTY.store(true, SeqCst),
            12 => return icon_shown() as i64,
            13 => if lock(&APP_ICON).take().is_some() { redraw(); },
            _ => {}
        }
    }
    0
}

/// Shows the shell icon of a program in the logo's place.
#[no_mangle]
pub unsafe extern "C" fn mui_pill_icon(path: *const u16) -> i32 {
    if MASCOT.load(Relaxed) || path.is_null() { return 0; }
    let size = std::mem::size_of::<FileInfo>() as u32;
    let mut fi: FileInfo = std::mem::zeroed();
    let (mut icon, mut drawn) = (0isize, ICON);
    if SHGetFileInfoW(path, 0, &mut fi, size, 0x1000) != 0 && fi.name[0] != 0 {
        let mut id = 0u32;
        if PrivateExtractIconsW(fi.name.as_ptr(), fi.index, ICON, ICON, &mut icon, &mut id, 1, 0) != 1 { icon = 0; }
    }
    if icon == 0 {
        let mut fi: FileInfo = std::mem::zeroed();
        if SHGetFileInfoW(path, 0, &mut fi, size, 0x100) == 0 || fi.icon == 0 { return 0; }
        icon = fi.icon;
        drawn = 32;
    }
    let dc = CreateCompatibleDC(0);
    let mut bits: *mut u32 = std::ptr::null_mut();
    let bmp = CreateDIBSection(dc, &info(ICON, ICON), 0, &mut bits, 0, 0);
    let mut out = Vec::new();
    if bmp != 0 && !bits.is_null() {
        let old = SelectObject(dc, bmp);
        let px = std::slice::from_raw_parts_mut(bits, (ICON * ICON) as usize);
        px.fill(0);
        let at = (ICON - drawn) / 2;
        DrawIconEx(dc, at, at, icon, drawn, drawn, 0, 0, 3);
        let any = px.iter().any(|p| (*p >> 24) != 0);
        out = px.iter().map(|&p| {
            let (b, g, r) = (p & 0xff, (p >> 8) & 0xff, (p >> 16) & 0xff);
            let a = if any { p >> 24 } else if (r | g | b) != 0 { 255 } else { 0 };
            let pm = |c: u32| (c * a + 127) / 255;
            (a << 24) | (pm(r) << 16) | (pm(g) << 8) | pm(b)
        }).collect();
        SelectObject(dc, old);
    }
    if bmp != 0 { DeleteObject(bmp); }
    DeleteDC(dc);
    DestroyIcon(icon);
    if out.is_empty() { return 0; }
    *lock(&APP_ICON) = Some((out, Instant::now()));
    redraw();
    1
}
