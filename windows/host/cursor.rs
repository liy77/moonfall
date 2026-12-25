//! The agent's own pointer: a click-through layer that glides to each target before the agent
//! acts there and ripples on a click, so the person sees where it works while their own pointer
//! stays theirs. Next to it the agent leaves short comment balloons that stay pinned where it
//! acted and fade on their own. All of it exists only during an agent turn; its thread ends
//! with the turn.

#[cfg(target_os = "windows")]
mod win {
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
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

use crate::tray::PillBitmapInfo as BitmapInfo;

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
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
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
    fn GetCursorPos(point: *mut Point) -> i32;
    fn GetDC(hwnd: Hwnd) -> isize;
    fn ReleaseDC(hwnd: Hwnd, dc: isize) -> i32;
    fn MonitorFromPoint(point: Point, flags: u32) -> isize;
    fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    fn SetThreadDpiAwarenessContext(context: isize) -> isize;
    fn DrawTextW(dc: isize, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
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
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        precision: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> isize;
    fn SetTextColor(dc: isize, color: u32) -> u32;
    fn SetBkMode(dc: isize, mode: i32) -> i32;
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
const HWND_TOPMOST: Hwnd = -1;
const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_NOACTIVATE: u32 = 0x10;
const ULW_ALPHA: u32 = 0x2;
const AC_SRC_ALPHA: u8 = 0x1;
const PM_REMOVE: u32 = 0x1;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const PER_MONITOR_AWARE_V2: isize = -4;

/// The arrow, tip at the origin, in 96-dpi pixels.
const ARROW: [(f32, f32); 7] = [(0., 0.), (0., 17.), (4.3, 13.1), (7.2, 19.6), (10., 18.4), (7.1, 12.), (12.3, 12.)];
/// Window side and the tip's place in it, in 96-dpi pixels; the margin holds the click ripple.
const SIDE: f32 = 64.;
const TIP: f32 = 22.;
const RIPPLE_MAX: f32 = 20.;
const FRAME: Duration = Duration::from_millis(8);

enum Cmd {
    Glide(i32, i32, Sender<()>),
    Tap,
    Note(String),
}

/// How long a balloon stays, how many stay at once, and how long a note waits for the pointer
/// to reach the step it belongs to before it appears where the pointer is.
const BALLOON_LIFE: Duration = Duration::from_millis(6500);
const MAX_BALLOONS: usize = 4;
const NOTE_WAIT: Duration = Duration::from_millis(700);

static CHANNEL: Mutex<Option<Sender<Cmd>>> = Mutex::new(None);

/// Shows the pointer for one agent turn; dropping it fades the pointer out and ends its thread.
pub struct Session {
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start() -> Self {
        let (tx, rx) = channel();
        let mut start = Point::default();
        unsafe { GetCursorPos(&mut start) };
        let thread = std::thread::Builder::new().name("versailles-cursor".into()).spawn(move || run(rx, start)).ok();
        if thread.is_some() {
            if let Ok(mut slot) = CHANNEL.lock() {
                *slot = Some(tx);
            }
        }
        Self { thread }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut slot) = CHANNEL.lock() {
            slot.take();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Where the person's pointer is, on screen.
pub fn pointer() -> (i32, i32) {
    let mut p = Point::default();
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Moves the agent's pointer to a screen point and waits until it arrives.
pub fn glide(x: i32, y: i32) {
    let Some(tx) = CHANNEL.lock().ok().and_then(|s| s.clone()) else { return };
    let (done, arrived) = channel();
    if tx.send(Cmd::Glide(x, y, done)).is_ok() {
        let _ = arrived.recv_timeout(Duration::from_millis(1500));
    }
}

/// A click ripple where the pointer is; does not wait for the animation.
pub fn tap() {
    if let Some(tx) = CHANNEL.lock().ok().and_then(|s| s.clone()) {
        let _ = tx.send(Cmd::Tap);
    }
}

/// A comment balloon beside the step the agent is about to take; it appears when the pointer
/// arrives there (or where the pointer is, for steps without a place).
pub fn note(text: &str) {
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return;
    }
    if let Some(tx) = CHANNEL.lock().ok().and_then(|s| s.clone()) {
        let _ = tx.send(Cmd::Note(text));
        return;
    }
    // Standalone Liquid Glass balloon with arrow when no cursor session is active.
    let _ = std::thread::Builder::new().name("versailles-balloon".into()).spawn(move || {
        unsafe { SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2) };
        let mut pt = Point { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        let Some(mut b) = Balloon::create((pt.x, pt.y), &text) else { return };
        while b.update(Instant::now()) {
            let mut msg = Msg::default();
            while unsafe { PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) } != 0 {
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(FRAME);
        }
    });
}

fn run(rx: Receiver<Cmd>, start: Point) {
    unsafe { SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2) };
    let Some(mut layer) = Layer::create(start) else { return };
    layer.fade(0., 1., 140);
    let mut balloons: Vec<Balloon> = Vec::new();
    let mut pending: Option<(String, Instant)> = None;
    loop {
        layer.pump();
        let wait = if balloons.is_empty() && pending.is_none() { 100 } else { 16 };
        match rx.recv_timeout(Duration::from_millis(wait)) {
            Ok(Cmd::Glide(x, y, done)) => {
                layer.glide(x, y);
                let _ = done.send(());
                if let Some((text, _)) = pending.take() {
                    place(&mut balloons, &layer, &text);
                }
            }
            Ok(Cmd::Tap) => layer.tap(),
            Ok(Cmd::Note(text)) => {
                if let Some((earlier, _)) = pending.replace((text, Instant::now())) {
                    place(&mut balloons, &layer, &earlier);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if pending.as_ref().is_some_and(|(_, at)| at.elapsed() >= NOTE_WAIT) {
            let (text, _) = pending.take().expect("pending note");
            place(&mut balloons, &layer, &text);
        }
        let now = Instant::now();
        balloons.retain_mut(|b| b.update(now));
    }
    // The pointer and the balloons leave together.
    let started = Instant::now();
    let fading: Vec<f32> = balloons.iter().map(|b| b.alpha).collect();
    loop {
        let t = (started.elapsed().as_secs_f32() * 1000. / 220.).min(1.);
        layer.alpha = 1. - t;
        layer.present(false);
        for (b, from) in balloons.iter_mut().zip(&fading) {
            b.alpha = from * (1. - t);
            b.present();
        }
        layer.pump();
        if t >= 1. {
            break;
        }
        std::thread::sleep(FRAME);
    }
}

fn place(balloons: &mut Vec<Balloon>, layer: &Layer, text: &str) {
    let anchor = (layer.pos.0.round() as i32, layer.pos.1.round() as i32);
    // A new balloon on the same spot replaces the one there.
    for b in balloons.iter_mut() {
        if (b.anchor.0 - anchor.0).abs() < 24 && (b.anchor.1 - anchor.1).abs() < 24 {
            b.leave();
        }
    }
    let staying = balloons.iter().filter(|b| !b.leaving()).count();
    if staying >= MAX_BALLOONS {
        if let Some(oldest) = balloons.iter_mut().find(|b| !b.leaving()) {
            oldest.leave();
        }
    }
    if let Some(b) = Balloon::create(anchor, text) {
        balloons.push(b);
    }
    // The pointer stays above its balloons.
    unsafe { SetWindowPos(layer.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

fn create_layer_window() -> Hwnd {
    let class: Vec<u16> = "VersaillesAgentCursor".encode_utf16().chain(Some(0)).collect();
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let wc = WndClass {
        size: std::mem::size_of::<WndClass>() as u32,
        style: 0,
        proc_: layer_proc,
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
    // A second turn, or the balloons, find the class already registered.
    unsafe { RegisterClassExW(&wc) };
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
    unsafe { CreateWindowExW(ex, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 1, 1, 0, 0, instance, std::ptr::null_mut()) }
}

/// A 32-bit top-down DIB selected into its own memory DC.
struct Canvas {
    dc: isize,
    bitmap: isize,
    previous: isize,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Self> {
        let info = BitmapInfo {
            size: std::mem::size_of::<BitmapInfo>() as u32,
            width: w,
            height: -h,
            planes: 1,
            bit_count: 32,
            ..Default::default()
        };
        unsafe {
            let screen = GetDC(0);
            let dc = CreateCompatibleDC(screen);
            let mut bits: *mut u8 = std::ptr::null_mut();
            let bitmap = CreateDIBSection(screen, &info, 0, &mut bits, 0, 0);
            ReleaseDC(0, screen);
            if dc == 0 || bitmap == 0 || bits.is_null() {
                if bitmap != 0 {
                    DeleteObject(bitmap);
                }
                if dc != 0 {
                    DeleteDC(dc);
                }
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            Some(Self { dc, bitmap, previous, bits: bits as *mut u32, w, h })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

const DT_WORDBREAK: u32 = 0x10;
const DT_NOPREFIX: u32 = 0x800;
const DT_CALCRECT: u32 = 0x400;
const DT_END_ELLIPSIS: u32 = 0x8000;
const ANTIALIASED_QUALITY: u32 = 4;
const TRANSPARENT_BK: i32 = 1;

/// Balloon metrics in 96-dpi pixels.
const BALLOON_TEXT_MAX: f32 = 250.;
const BALLOON_PAD_X: f32 = 12.;
const BALLOON_PAD_Y: f32 = 8.;
const BALLOON_RADIUS: f32 = 11.;
const BALLOON_TAIL: f32 = 10.;
/// Room for the soft shadow around the body.
const BALLOON_MARGIN: f32 = 6.;

struct Balloon {
    hwnd: Hwnd,
    canvas: Canvas,
    origin: Point,
    anchor: (i32, i32),
    born: Instant,
    /// When it started to leave early (replaced, or too many on screen).
    leave_at: Option<Instant>,
    alpha: f32,
}

impl Balloon {
    fn create(anchor: (i32, i32), text: &str) -> Option<Self> {
        let s = dpi_scale_at(anchor.0, anchor.1);
        let px = |v: f32| (v * s).round() as i32;
        let wide: Vec<u16> = text.chars().take(140).collect::<String>().encode_utf16().collect();
        let face: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
        let font = unsafe { CreateFontW(-px(13.), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY, 0, face.as_ptr()) };
        if font == 0 {
            return None;
        }
        // Measure, wrapping at the balloon's width (at most about three lines).
        let measure = Canvas::new(1, 1)?;
        let old_font = unsafe { SelectObject(measure.dc, font) };
        let mut r = Rect { left: 0, top: 0, right: px(BALLOON_TEXT_MAX), bottom: 0 };
        unsafe { DrawTextW(measure.dc, wide.as_ptr(), wide.len() as i32, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX) };
        unsafe { SelectObject(measure.dc, old_font) };
        drop(measure);
        let (tw, th) = (r.right.max(px(20.)), r.bottom.min(px(13.) * 4).max(px(14.)));

        let (m, tail) = (px(BALLOON_MARGIN), px(BALLOON_TAIL));
        let body_w = tw + 2 * px(BALLOON_PAD_X);
        let body_h = th + 2 * px(BALLOON_PAD_Y);
        let (w, h) = (body_w + tail + 2 * m, body_h + 2 * m);

        // Right of the pointer, its tail at the arrow; flipped to the left near the screen edge.
        let monitor = unsafe { MonitorFromPoint(Point { x: anchor.0, y: anchor.1 }, MONITOR_DEFAULTTONEAREST) };
        let mut info = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, ..Default::default() };
        let work = if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            info.work
        } else {
            Rect { left: i32::MIN / 2, top: i32::MIN / 2, right: i32::MAX / 2, bottom: i32::MAX / 2 }
        };
        let apex_y = m + px(14.).min(body_h / 2);
        let mut flip = false;
        let mut x = anchor.0 + px(20.) - m;
        if x + w > work.right {
            flip = true;
            x = anchor.0 - px(8.) - w + m;
        }
        let y = (anchor.1 + px(6.) - apex_y).clamp(work.top, (work.bottom - h).max(work.top));
        let apex_y = anchor.1 + px(6.) - y;

        let mut canvas = Canvas::new(w, h)?;
        let mut text_layer = Canvas::new(w, h)?;
        let body_left = if flip { m } else { m + tail };
        let mut text_rect = Rect {
            left: body_left + px(BALLOON_PAD_X),
            top: m + px(BALLOON_PAD_Y),
            right: body_left + px(BALLOON_PAD_X) + tw,
            bottom: m + px(BALLOON_PAD_Y) + th,
        };
        unsafe {
            let old = SelectObject(text_layer.dc, font);
            SetBkMode(text_layer.dc, TRANSPARENT_BK);
            SetTextColor(text_layer.dc, 0x00ff_ffff);
            DrawTextW(text_layer.dc, wide.as_ptr(), wide.len() as i32, &mut text_rect, DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS);
            SelectObject(text_layer.dc, old);
            DeleteObject(font);
        }
        let coverage: Vec<f32> = text_layer.pixels().iter().map(|p| ((p >> 8) & 0xff) as f32 / 255.).collect();
        drop(text_layer);

        let radius = BALLOON_RADIUS * s;
        let (bl, bt, br, bb) = (body_left as f32, m as f32, (body_left + body_w) as f32, (m + body_h) as f32);
        let apex = if flip { (w as f32 - 0.5, apex_y as f32) } else { (0.5, apex_y as f32) };
        let base_x = if flip { br - 1. } else { bl + 1. };
        let half = 7. * s;
        let sdf = |fx: f32, fy: f32| {
            let body = rounded_box(fx, fy, bl, bt, br, bb, radius);
            let tip = triangle(fx, fy, apex, (base_x, apex.1 - half), (base_x, apex.1 + half));
            body.min(tip)
        };
        let pixels = canvas.pixels();
        if let Some(back) = mui_runtime::native::desktop_glass::capture_rect(x, y, w, h) {
            // Text layer (premultiplied white) goes on top of the Liquid Glass balloon + arrow.
            for py in 0..h {
                for qx in 0..w {
                    let i = (py * w + qx) as usize;
                    let c = (coverage[i].clamp(0., 1.) * 255.).round() as u32;
                    pixels[i] = (c << 24) | (c << 16) | (c << 8) | c;
                }
            }
            mui_runtime::native::desktop_glass::paint_shape(pixels, &back, s, radius * 0.85, sdf);
        } else {
            for py in 0..h {
                for qx in 0..w {
                    let (fx, fy) = (qx as f32 + 0.5, py as f32 + 0.5);
                    let mut out = [0f32; 4];
                    let shadow = rounded_box(fx, fy - 1.5 * s, bl, bt, br, bb, radius);
                    over(&mut out, [0., 0., 0.], 0.28 * (1. - (shadow / (5. * s)).clamp(0., 1.)));
                    let d = sdf(fx, fy);
                    // Border first, then the glass fill inside it, then the text.
                    over(&mut out, [1., 1., 1.], 0.22 * (0.5 - d).clamp(0., 1.));
                    let t = ((fy - bt) / (bb - bt)).clamp(0., 1.);
                    let fill = [0.10 - 0.04 * t, 0.15 - 0.05 * t, 0.27 - 0.08 * t];
                    over(&mut out, fill, 0.93 * (0.5 - (d + 1.0 * s)).clamp(0., 1.));
                    over(&mut out, [1., 1., 1.], coverage[(py * w + qx) as usize]);
                    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
                    pixels[(py * w + qx) as usize] = (byte(out[3]) << 24) | (byte(out[0]) << 16) | (byte(out[1]) << 8) | byte(out[2]);
                }
            }
        }

        let hwnd = create_layer_window();
        if hwnd == 0 {
            return None;
        }
        let balloon = Self { hwnd, canvas, origin: Point { x, y }, anchor, born: Instant::now(), leave_at: None, alpha: 0. };
        balloon.present();
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Some(balloon)
    }

    fn leave(&mut self) {
        if self.leave_at.is_none() {
            self.leave_at = Some(Instant::now());
        }
    }

    fn leaving(&self) -> bool {
        self.leave_at.is_some()
    }

    /// Fades in, stays, fades out; false once it is gone.
    fn update(&mut self, now: Instant) -> bool {
        let age = now.duration_since(self.born).as_secs_f32();
        let fade_in = (age / 0.16).min(1.);
        let out_from = self.leave_at.map_or(BALLOON_LIFE.as_secs_f32(), |at| at.duration_since(self.born).as_secs_f32());
        let fade_out = 1. - ((age - out_from) / 0.45).clamp(0., 1.);
        let alpha = fade_in.min(fade_out);
        if (alpha - self.alpha).abs() > 0.004 {
            self.alpha = alpha;
            self.present();
        }
        fade_out > 0.
    }

    fn present(&self) {
        let size = Size { cx: self.canvas.w, cy: self.canvas.h };
        let src = Point::default();
        let blend = Blend { op: 0, flags: 0, alpha: (self.alpha.clamp(0., 1.) * 255.).round() as u8, format: AC_SRC_ALPHA };
        unsafe { UpdateLayeredWindow(self.hwnd, 0, &self.origin, &size, self.canvas.dc, &src, 0, &blend, ULW_ALPHA) };
    }
}

impl Drop for Balloon {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Signed distance to a rounded rectangle; negative inside.
fn rounded_box(x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, radius: f32) -> f32 {
    let (cx, cy) = ((l + r) / 2., (t + b) / 2.);
    let (hx, hy) = ((r - l) / 2. - radius, (b - t) / 2. - radius);
    let (qx, qy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
    let outside = (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt();
    outside + qx.max(qy).min(0.) - radius
}

/// Signed distance to a triangle (approximate outside the edges); negative inside.
fn triangle(x: f32, y: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    let edge = |p: (f32, f32), q: (f32, f32)| {
        let (ex, ey) = (q.0 - p.0, q.1 - p.1);
        let len = (ex * ex + ey * ey).sqrt().max(1e-3);
        ((x - p.0) * ey - (y - p.1) * ex) / len
    };
    let winding = if (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) > 0. { 1. } else { -1. };
    edge(a, b).max(edge(b, c)).max(edge(c, a)) * winding
}

unsafe extern "system" fn layer_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn dpi_scale_at(x: i32, y: i32) -> f32 {
    let (mut dx, mut dy) = (96u32, 96u32);
    let monitor = unsafe { MonitorFromPoint(Point { x, y }, MONITOR_DEFAULTTONEAREST) };
    if unsafe { GetDpiForMonitor(monitor, 0, &mut dx, &mut dy) } != 0 {
        dx = 96;
    }
    dx.max(96) as f32 / 96.
}

struct Layer {
    hwnd: Hwnd,
    dc: isize,
    bitmap: isize,
    previous: isize,
    bits: *mut u32,
    scale: f32,
    side: i32,
    /// Where the tip is, on screen.
    pos: (f32, f32),
    alpha: f32,
}

impl Layer {
    fn create(start: Point) -> Option<Self> {
        let hwnd = create_layer_window();
        if hwnd == 0 {
            return None;
        }
        let mut layer = Self {
            hwnd,
            dc: 0,
            bitmap: 0,
            previous: 0,
            bits: std::ptr::null_mut(),
            scale: 0.,
            side: 0,
            pos: (start.x as f32, start.y as f32),
            alpha: 0.,
        };
        layer.resize(dpi_scale_at(start.x, start.y));
        if layer.bits.is_null() {
            return None;
        }
        layer.draw(1., None);
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Some(layer)
    }

    fn release_bitmap(&mut self) {
        unsafe {
            if self.dc != 0 {
                SelectObject(self.dc, self.previous);
                DeleteDC(self.dc);
            }
            if self.bitmap != 0 {
                DeleteObject(self.bitmap);
            }
        }
        self.dc = 0;
        self.bitmap = 0;
        self.bits = std::ptr::null_mut();
    }

    fn resize(&mut self, scale: f32) {
        if (scale - self.scale).abs() < 0.01 && !self.bits.is_null() {
            return;
        }
        self.release_bitmap();
        self.scale = scale;
        self.side = (SIDE * scale).round() as i32;
        let info = BitmapInfo {
            size: std::mem::size_of::<BitmapInfo>() as u32,
            width: self.side,
            height: -self.side,
            planes: 1,
            bit_count: 32,
            ..Default::default()
        };
        unsafe {
            let screen = GetDC(0);
            self.dc = CreateCompatibleDC(screen);
            let mut bits: *mut u8 = std::ptr::null_mut();
            self.bitmap = CreateDIBSection(screen, &info, 0, &mut bits, 0, 0);
            ReleaseDC(0, screen);
            if self.dc == 0 || self.bitmap == 0 || bits.is_null() {
                self.release_bitmap();
                return;
            }
            self.previous = SelectObject(self.dc, self.bitmap);
            self.bits = bits as *mut u32;
        }
    }

    fn origin(&self) -> Point {
        let tip = TIP * self.scale;
        Point { x: (self.pos.0 - tip).round() as i32, y: (self.pos.1 - tip).round() as i32 }
    }

    /// Renders the arrow (pressed in by `press`, 1 = at rest) and an optional ripple
    /// (radius in 96-dpi pixels, opacity), then puts the layer on screen.
    fn draw(&mut self, press: f32, ripple: Option<(f32, f32)>) {
        if self.bits.is_null() {
            return;
        }
        let side = self.side;
        let s = self.scale;
        let tip = TIP * s;
        // A little larger than the system pointer, so the two are never confused.
        let unit = s * 1.35 * press;
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, (side * side) as usize) };
        for py in 0..side {
            for px in 0..side {
                let (fx, fy) = (px as f32 + 0.5 - tip, py as f32 + 0.5 - tip);
                let mut out = [0f32; 4];
                if let Some((radius, opacity)) = ripple {
                    let r = (fx * fx + fy * fy).sqrt();
                    let ring = ((1.1 * s + 0.5) - (r - radius * s).abs()).clamp(0., 1.) * opacity;
                    let fill = if r < radius * s { 0.14 * opacity } else { 0. };
                    over(&mut out, [0.40, 0.95, 1.0], ring.max(fill));
                }
                let shadow = signed_distance(fx - 0.9 * s, fy - 1.7 * s, unit);
                over(&mut out, [0., 0., 0.], 0.32 * (1. - (shadow / (3.2 * s)).clamp(0., 1.)));
                let d = signed_distance(fx, fy, unit);
                over(&mut out, [1., 1., 1.], (0.5 + 1.5 * s - d).clamp(0., 1.));
                let t = (fy / (19. * unit)).clamp(0., 1.);
                let fill = [0.50 - 0.34 * t, 0.97 - 0.31 * t, 1.0 - 0.12 * t];
                over(&mut out, fill, (0.5 - d).clamp(0., 1.));
                let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
                pixels[(py * side + px) as usize] = (byte(out[3]) << 24) | (byte(out[0]) << 16) | (byte(out[1]) << 8) | byte(out[2]);
            }
        }
        self.present(true);
    }

    fn present(&self, with_bitmap: bool) {
        let dst = self.origin();
        let size = Size { cx: self.side, cy: self.side };
        let src = Point::default();
        let blend = Blend { op: 0, flags: 0, alpha: (self.alpha.clamp(0., 1.) * 255.).round() as u8, format: AC_SRC_ALPHA };
        unsafe {
            if with_bitmap {
                UpdateLayeredWindow(self.hwnd, 0, &dst, &size, self.dc, &src, 0, &blend, ULW_ALPHA);
            } else {
                UpdateLayeredWindow(self.hwnd, 0, &dst, std::ptr::null(), 0, std::ptr::null(), 0, &blend, ULW_ALPHA);
            }
        }
    }

    fn pump(&self) {
        let mut msg = Msg::default();
        while unsafe { PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) } != 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn fade(&mut self, from: f32, to: f32, ms: u64) {
        let started = Instant::now();
        loop {
            let t = (started.elapsed().as_secs_f32() * 1000. / ms as f32).min(1.);
            self.alpha = from + (to - from) * t;
            self.present(false);
            self.pump();
            if t >= 1. {
                break;
            }
            std::thread::sleep(FRAME);
        }
    }

    /// An eased glide along a slight arc, quicker for short hops.
    fn glide(&mut self, x: i32, y: i32) {
        unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        let from = self.pos;
        let to = (x as f32, y as f32);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let distance = (dx * dx + dy * dy).sqrt();
        if distance >= 1. {
            let bend = (distance * 0.12).min(70.);
            let control = ((from.0 + to.0) / 2. - dy / distance * bend, (from.1 + to.1) / 2. + dx / distance * bend);
            let ms = (180. + distance * 0.32).clamp(220., 650.);
            let started = Instant::now();
            loop {
                let t = (started.elapsed().as_secs_f32() * 1000. / ms).min(1.);
                let e = if t < 0.5 { 4. * t * t * t } else { 1. - (-2. * t + 2.).powi(3) / 2. };
                let u = 1. - e;
                self.pos = (
                    u * u * from.0 + 2. * u * e * control.0 + e * e * to.0,
                    u * u * from.1 + 2. * u * e * control.1 + e * e * to.1,
                );
                self.present(false);
                self.pump();
                if t >= 1. {
                    break;
                }
                std::thread::sleep(FRAME);
            }
        }
        self.pos = to;
        let scale = dpi_scale_at(x, y);
        if (scale - self.scale).abs() >= 0.01 {
            self.resize(scale);
            self.draw(1., None);
        } else {
            self.present(false);
        }
    }

    fn tap(&mut self) {
        let started = Instant::now();
        let ms = 300.;
        loop {
            let t = (started.elapsed().as_secs_f32() * 1000. / ms).min(1.);
            let press = if t < 0.35 { 1. - 0.12 * (t / 0.35) } else { 0.88 + 0.12 * ((t - 0.35) / 0.65) };
            let grow = 1. - (1. - t).powi(3);
            self.draw(press, Some((4. + (RIPPLE_MAX - 4.) * grow, 0.9 * (1. - t))));
            self.pump();
            if t >= 1. {
                break;
            }
            std::thread::sleep(FRAME);
        }
        self.draw(1., None);
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.release_bitmap();
        unsafe { DestroyWindow(self.hwnd) };
    }
}

#[cfg(test)]
mod tests {
    /// Shows the pointer gliding and tapping on screen; sends no input.
    #[test]
    #[ignore]
    fn shows_the_pointer() {
        unsafe { super::SetThreadDpiAwarenessContext(super::PER_MONITOR_AWARE_V2) };
        let session = super::Session::start();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let notes = ["Vou abrir a conversa da Ana", "Digitando a mensagem", "Agora é só enviar", "Pronto, mensagem enviada"];
        for ((x, y), note) in [(700, 300), (1100, 520), (820, 640), (1000, 340)].into_iter().zip(notes) {
            super::note(note);
            super::glide(x, y);
            super::tap();
            std::thread::sleep(std::time::Duration::from_millis(900));
        }
        drop(session);
    }

    #[test]
    fn balloon_shapes() {
        assert!(super::rounded_box(50., 20., 0., 0., 100., 40., 10.) < 0.);
        assert!(super::rounded_box(1., 1., 0., 0., 100., 40., 10.) > 0.);
        let (a, b, c) = ((0., 10.), (8., 4.), (8., 16.));
        assert!(super::triangle(6., 10., a, b, c) < 0.);
        assert!(super::triangle(-2., 10., a, b, c) > 0.);
        assert!(super::triangle(6., 10., a, c, b) < 0.);
    }

    #[test]
    fn arrow_inside_and_outside() {
        assert!(super::signed_distance(2., 8., 1.) < 0.);
        assert!(super::signed_distance(-3., 5., 1.) > 0.);
        assert!(super::signed_distance(20., 20., 1.) > 0.);
    }
}

/// Premultiplied "over": paints `color` at `coverage` on top of `out` (r, g, b, a).
fn over(out: &mut [f32; 4], color: [f32; 3], coverage: f32) {
    if coverage <= 0. {
        return;
    }
    let keep = 1. - coverage;
    for i in 0..3 {
        out[i] = color[i] * coverage + out[i] * keep;
    }
    out[3] = coverage + out[3] * keep;
}

/// Distance in pixels from a point (relative to the tip) to the arrow's edge; negative inside.
fn signed_distance(x: f32, y: f32, unit: f32) -> f32 {
    let p = (x / unit, y / unit);
    let n = ARROW.len();
    let mut best = f32::MAX;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (ARROW[i], ARROW[j]);
        let e = (b.0 - a.0, b.1 - a.1);
        let w = (p.0 - a.0, p.1 - a.1);
        let h = ((w.0 * e.0 + w.1 * e.1) / (e.0 * e.0 + e.1 * e.1)).clamp(0., 1.);
        let (qx, qy) = (w.0 - e.0 * h, w.1 - e.1 * h);
        best = best.min(qx * qx + qy * qy);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    let d = best.sqrt() * unit;
    if inside { -d } else { d }
}
}

#[cfg(target_os = "windows")]
pub use win::{glide, note, pointer, tap, Session, PER_MONITOR_AWARE_V2};

#[cfg(not(target_os = "windows"))]
pub const PER_MONITOR_AWARE_V2: isize = -4;

#[cfg(not(target_os = "windows"))]
pub struct Session;
#[cfg(not(target_os = "windows"))]
impl Session {
    pub fn start() -> Self {
        Self
    }
}
#[cfg(not(target_os = "windows"))]
pub fn pointer() -> (i32, i32) {
    (0, 0)
}
#[cfg(not(target_os = "windows"))]
pub fn glide(_x: i32, _y: i32) {}
#[cfg(not(target_os = "windows"))]
pub fn tap() {}
#[cfg(not(target_os = "windows"))]
pub fn note(_text: &str) {}
