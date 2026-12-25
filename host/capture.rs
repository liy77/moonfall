//! The screen picture the planner sees: the window in front, as the person sees it, scaled down
//! to at most 1568 pixels on its long side and about 1.15 megapixels, with every password field
//! painted black, encoded as JPEG in memory. The app's own windows (the pill, the agent's
//! pointer, the border) are kept out of it. Nothing is written to disk or logged.
//!
//! Windows Graphics Capture, the system's own screen recording (what ScreenCaptureKit is on
//! macOS), takes the monitor under the window, so its menus and pop-ups come too and windows
//! drawn by the GPU are not black; the part under the window is kept. GDI is the fallback
//! where that is not available.

#[cfg(target_os = "windows")]
mod win {
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct EncoderParameter {
    guid: Guid,
    count: u32,
    kind: u32,
    value: *mut c_void,
}

#[repr(C)]
struct EncoderParameters {
    count: u32,
    params: [EncoderParameter; 1],
}

#[repr(C)]
struct StartupInput {
    version: u32,
    callback: *mut c_void,
    suppress_thread: i32,
    suppress_codecs: i32,
}

type EnumProc = unsafe extern "system" fn(isize, isize) -> i32;

#[link(name = "user32")]
extern "system" {
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn FillRect(dc: isize, rect: *const Rect, brush: isize) -> i32;
    fn EnumWindows(proc_: EnumProc, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn GetWindowDisplayAffinity(hwnd: isize, affinity: *mut u32) -> i32;
    fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn CreateCompatibleBitmap(dc: isize, w: i32, h: i32) -> isize;
    fn SelectObject(dc: isize, obj: isize) -> isize;
    fn DeleteObject(obj: isize) -> i32;
    fn SetStretchBltMode(dc: isize, mode: i32) -> i32;
    fn SetBrushOrgEx(dc: isize, x: i32, y: i32, old: *mut c_void) -> i32;
    fn StretchBlt(dst: isize, x: i32, y: i32, w: i32, h: i32, src: isize, sx: i32, sy: i32, sw: i32, sh: i32, rop: u32) -> i32;
    fn StretchDIBits(
        dc: isize, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: *const c_void,
        info: *const DibHeader, usage: u32, rop: u32,
    ) -> i32;
    fn GetStockObject(index: i32) -> isize;
}

/// BITMAPINFOHEADER of a top-down 32-bit picture (BITMAPINFO without colour table).
#[repr(C)]
struct DibHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: u32,
    clr_important: u32,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(hwnd: isize, attribute: u32, value: *mut c_void, size: u32) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CreateStreamOnHGlobal(global: isize, delete_on_release: i32, stream: *mut *mut c_void) -> i32;
    fn GetHGlobalFromStream(stream: *mut c_void, global: *mut isize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalSize(mem: isize) -> usize;
    fn GlobalLock(mem: isize) -> *mut u8;
    fn GlobalUnlock(mem: isize) -> i32;
    fn GetCurrentProcessId() -> u32;
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const StartupInput, output: *mut c_void) -> i32;
    fn GdipCreateBitmapFromHBITMAP(hbm: isize, palette: isize, bitmap: *mut *mut c_void) -> i32;
    fn GdipSaveImageToStream(image: *mut c_void, stream: *mut c_void, clsid: *const Guid, params: *const EncoderParameters) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
}

const SRCCOPY: u32 = 0x00CC_0020;
const CAPTUREBLT: u32 = 0x4000_0000;
const HALFTONE: i32 = 4;
const BLACK_BRUSH: i32 = 4;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const WDA_NONE: u32 = 0;
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;
const SM_CXVIRTUALSCREEN: i32 = 78;
const SM_CYVIRTUALSCREEN: i32 = 79;

/// The longest side and the area the providers read without shrinking the picture again.
const MAX_SIDE: f64 = 1568.0;
const MAX_AREA: f64 = 1_150_000.0;
const QUALITY: u32 = 80;

/// One screen picture, and how its pixels map back to the screen.
#[derive(Clone, Debug)]
pub struct Picture {
    pub base64: String,
    pub width: u32,
    pub height: u32,
    /// Screen point (physical pixels) of the picture's top-left corner.
    pub origin: (i32, i32),
    /// Screen pixels per picture pixel.
    pub scale: f64,
}

impl Picture {
    /// A pixel of the picture as a screen point, or None outside it.
    pub fn to_screen(&self, x: f64, y: f64) -> Option<(i32, i32)> {
        if !(0.0..=self.width as f64).contains(&x) || !(0.0..=self.height as f64).contains(&y) {
            return None;
        }
        Some((self.origin.0 + (x * self.scale).round() as i32, self.origin.1 + (y * self.scale).round() as i32))
    }

    /// A box in picture fractions (0..1) as the screen point at its centre.
    pub fn box_center(&self, left: f64, top: f64, right: f64, bottom: f64) -> Option<(i32, i32)> {
        self.to_screen((left + right) / 2.0 * self.width as f64, (top + bottom) / 2.0 * self.height as f64)
    }
}

/// The visible bounds of a window, without the invisible resize border around it.
fn bounds(hwnd: isize) -> Option<Rect> {
    let mut r = Rect::default();
    let ok = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut Rect).cast(), std::mem::size_of::<Rect>() as u32) } == 0;
    if !ok && unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
        return None;
    }
    // Only the part on the screens can be seen.
    let (vx, vy) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };
    let (vw, vh) = unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
    r.left = r.left.max(vx);
    r.top = r.top.max(vy);
    r.right = r.right.min(vx + vw);
    r.bottom = r.bottom.min(vy + vh);
    (r.right - r.left >= 16 && r.bottom - r.top >= 16).then_some(r)
}

/// While alive, the app's own visible windows are left out of screen captures.
struct HideOwn {
    windows: Vec<isize>,
}

unsafe extern "system" fn collect_own(hwnd: isize, lparam: isize) -> i32 {
    let list = &mut *(lparam as *mut Vec<isize>);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 {
        let mut affinity = 0;
        if GetWindowDisplayAffinity(hwnd, &mut affinity) != 0 && affinity == WDA_NONE {
            list.push(hwnd);
        }
    }
    1
}

impl HideOwn {
    fn start() -> Self {
        let mut windows: Vec<isize> = Vec::new();
        unsafe {
            EnumWindows(collect_own, (&mut windows as *mut Vec<isize>) as isize);
            windows.retain(|&w| SetWindowDisplayAffinity(w, WDA_EXCLUDEFROMCAPTURE) != 0);
        }
        if !windows.is_empty() {
            // The compositor applies it on its next frame.
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        Self { windows }
    }
}

impl Drop for HideOwn {
    fn drop(&mut self) {
        for &w in &self.windows {
            unsafe { SetWindowDisplayAffinity(w, WDA_NONE) };
        }
    }
}

fn gdiplus() -> bool {
    static TOKEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TOKEN.get_or_init(|| {
        let input = StartupInput { version: 1, callback: std::ptr::null_mut(), suppress_thread: 0, suppress_codecs: 0 };
        let mut token = 0usize;
        unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == 0 }
    })
}

/// Encodes a bitmap as JPEG through GDI+, entirely in memory.
fn jpeg(bitmap: isize) -> Option<Vec<u8>> {
    if !gdiplus() {
        return None;
    }
    // image/jpeg encoder and the Quality parameter, as GDI+ publishes them.
    let clsid = Guid { data1: 0x557C_F401, data2: 0x1A04, data3: 0x11D3, data4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E] };
    let mut quality = QUALITY;
    let params = EncoderParameters {
        count: 1,
        params: [EncoderParameter {
            guid: Guid { data1: 0x1D5B_E4B5, data2: 0xFA4A, data3: 0x452D, data4: [0x9C, 0xDD, 0x5D, 0xB3, 0x51, 0x05, 0xE7, 0xEB] },
            count: 1,
            kind: 4,
            value: (&mut quality as *mut u32).cast(),
        }],
    };
    unsafe {
        let mut image: *mut c_void = std::ptr::null_mut();
        if GdipCreateBitmapFromHBITMAP(bitmap, 0, &mut image) != 0 || image.is_null() {
            return None;
        }
        let mut stream: *mut c_void = std::ptr::null_mut();
        if CreateStreamOnHGlobal(0, 1, &mut stream) != 0 || stream.is_null() {
            GdipDisposeImage(image);
            return None;
        }
        let saved = GdipSaveImageToStream(image, stream, &clsid, &params) == 0;
        GdipDisposeImage(image);
        let mut out = None;
        let mut global = 0isize;
        if saved && GetHGlobalFromStream(stream, &mut global) == 0 {
            let size = GlobalSize(global);
            let data = GlobalLock(global);
            if !data.is_null() && size > 0 {
                out = Some(std::slice::from_raw_parts(data, size).to_vec());
            }
            GlobalUnlock(global);
        }
        // IUnknown::Release is the third entry of the stream's vtable.
        let vtable = *(stream as *const *const usize);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtable.add(2));
        release(stream);
        out
    }
}

/// Size of the picture for a capture of `w` x `h` screen pixels.
fn fit(w: i32, h: i32) -> (i32, i32) {
    let (wf, hf) = (w as f64, h as f64);
    let scale = (MAX_SIDE / wf.max(hf)).min((MAX_AREA / (wf * hf)).sqrt()).min(1.0);
    (((wf * scale).round() as i32).max(1), ((hf * scale).round() as i32).max(1))
}

/// Which capture made the last picture, for Ajustes: 0 none yet, 1 Windows Graphics Capture,
/// 2 GDI.
pub static LAST_SOURCE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Takes the picture of a window as it is on screen. `masks` are screen rectangles (physical
/// pixels) painted black before encoding: the password fields.
pub fn window(hwnd: isize, masks: &[(i32, i32, i32, i32)]) -> Option<Picture> {
    let r = bounds(hwnd)?;
    let _hidden = HideOwn::start();
    if hwnd != crate::uia::desktop() {
        if let Some(frame) = wgc::grab((r.left, r.top, r.right, r.bottom)) {
            let picture = encode(frame.left, frame.top, frame.screen_width, frame.screen_height, masks, |dc, pw, ph| unsafe {
                let header = DibHeader {
                    size: std::mem::size_of::<DibHeader>() as u32,
                    width: frame.width,
                    height: -frame.height,
                    planes: 1,
                    bit_count: 32,
                    compression: 0,
                    size_image: 0,
                    x_ppm: 0,
                    y_ppm: 0,
                    clr_used: 0,
                    clr_important: 0,
                };
                StretchDIBits(dc, 0, 0, pw, ph, 0, 0, frame.width, frame.height, frame.pixels.as_ptr().cast(), &header, 0, SRCCOPY) != 0
            });
            if picture.is_some() {
                LAST_SOURCE.store(1, std::sync::atomic::Ordering::Relaxed);
                return picture;
            }
        }
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let picture = encode(r.left, r.top, w, h, masks, |dc, pw, ph| unsafe {
        let screen = GetDC(0);
        if screen == 0 {
            return false;
        }
        let copied = StretchBlt(dc, 0, 0, pw, ph, screen, r.left, r.top, w, h, SRCCOPY | CAPTUREBLT) != 0;
        ReleaseDC(0, screen);
        copied
    });
    if picture.is_some() {
        LAST_SOURCE.store(2, std::sync::atomic::Ordering::Relaxed);
    }
    picture
}

/// Draws `w` x `h` screen pixels at (`left`, `top`) scaled into a bitmap with `draw`, blacks out
/// the masks and encodes it.
fn encode(
    left: i32, top: i32, w: i32, h: i32, masks: &[(i32, i32, i32, i32)], draw: impl FnOnce(isize, i32, i32) -> bool,
) -> Option<Picture> {
    let (pw, ph) = fit(w, h);
    let scale = w as f64 / pw as f64;
    unsafe {
        let screen = GetDC(0);
        if screen == 0 {
            return None;
        }
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, pw, ph);
        ReleaseDC(0, screen);
        if dc == 0 || bitmap == 0 {
            if bitmap != 0 {
                DeleteObject(bitmap);
            }
            if dc != 0 {
                DeleteDC(dc);
            }
            return None;
        }
        let old = SelectObject(dc, bitmap);
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, std::ptr::null_mut());
        let copied = draw(dc, pw, ph);
        let black = GetStockObject(BLACK_BRUSH);
        for &(l, t, rr, b) in masks {
            let to = |v: i32, o: i32| ((v - o) as f64 / scale).round() as i32;
            let m = Rect { left: to(l, left) - 2, top: to(t, top) - 2, right: to(rr, left) + 2, bottom: to(b, top) + 2 };
            if m.right > 0 && m.bottom > 0 && m.left < pw && m.top < ph {
                FillRect(dc, &m, black);
            }
        }
        SelectObject(dc, old);
        DeleteDC(dc);
        let encoded = if copied { jpeg(bitmap) } else { None };
        DeleteObject(bitmap);
        let encoded = encoded?;
        Some(Picture { base64: base64(&encoded), width: pw as u32, height: ph as u32, origin: (left, top), scale })
    }
}

mod wgc {
    use std::time::{Duration, Instant};
    use windows::core::{factory, Interface};
    use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Win32::Foundation::{HMODULE, POINT};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX, D3D11_CPU_ACCESS_READ,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    /// BGRA rows of a part of the screen and where it is.
    pub struct Frame {
        pub pixels: Vec<u8>,
        pub width: i32,
        pub height: i32,
        pub left: i32,
        pub top: i32,
        /// The screen pixels the frame covers.
        pub screen_width: i32,
        pub screen_height: i32,
    }

    /// The part of the monitor under the screen rectangle `r` (left, top, right, bottom), without
    /// the pointer and without the yellow border where Windows allows it.
    pub fn grab(r: (i32, i32, i32, i32)) -> Option<Frame> {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return None;
        }
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: (r.0 + r.2) / 2, y: (r.1 + r.3) / 2 }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return None;
            }
            let m = info.rcMonitor;
            let (l, t, rr, b) = (r.0.max(m.left), r.1.max(m.top), r.2.min(m.right), r.3.min(m.bottom));
            if rr - l < 16 || b - t < 16 {
                return None;
            }
            let mut devices = DEVICES.lock().unwrap_or_else(|p| p.into_inner());
            if devices.is_none() {
                *devices = make_devices();
            }
            let Devices(device, context, direct3d) = devices.as_ref()?;
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().ok()?;
            let item: GraphicsCaptureItem = interop.CreateForMonitor(monitor).ok()?;
            let size = item.Size().ok()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(direct3d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, size).ok()?;
            let session = pool.CreateCaptureSession(&item).ok()?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIsBorderRequired(false);
            if session.StartCapture().is_err() {
                let _ = pool.Close();
                return None;
            }
            let deadline = Instant::now() + Duration::from_millis(700);
            let frame = loop {
                if let Ok(frame) = pool.TryGetNextFrame() {
                    break Some(frame);
                }
                if Instant::now() > deadline {
                    break None;
                }
                std::thread::sleep(Duration::from_millis(4));
            };
            let out = frame.and_then(|frame| {
                let texture: ID3D11Texture2D = frame.Surface().ok()?.cast::<IDirect3DDxgiInterfaceAccess>().ok()?.GetInterface().ok()?;
                let _ = frame.Close();
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                texture.GetDesc(&mut desc);
                // The frame is in the monitor's pixels; with a scaled desktop they may differ.
                let (mw, mh) = ((m.right - m.left) as f64, (m.bottom - m.top) as f64);
                let (sx, sy) = (desc.Width as f64 / mw, desc.Height as f64 / mh);
                let cx = (((l - m.left) as f64) * sx).round().max(0.0) as u32;
                let cy = (((t - m.top) as f64) * sy).round().max(0.0) as u32;
                let cw = ((((rr - l) as f64) * sx).round() as u32).min(desc.Width.saturating_sub(cx));
                let ch = ((((b - t) as f64) * sy).round() as u32).min(desc.Height.saturating_sub(cy));
                if cw < 16 || ch < 16 {
                    return None;
                }
                let staging_desc = D3D11_TEXTURE2D_DESC {
                    Width: cw,
                    Height: ch,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: desc.Format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                let mut staging: Option<ID3D11Texture2D> = None;
                device.CreateTexture2D(&staging_desc, None, Some(&mut staging)).ok()?;
                let staging = staging?;
                let area = D3D11_BOX { left: cx, top: cy, front: 0, right: cx + cw, bottom: cy + ch, back: 1 };
                context.CopySubresourceRegion(&staging, 0, 0, 0, 0, &texture, 0, Some(&area));
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
                let row = cw as usize * 4;
                let mut pixels = vec![0u8; row * ch as usize];
                for y in 0..ch as usize {
                    let src = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                    std::ptr::copy_nonoverlapping(src, pixels.as_mut_ptr().add(y * row), row);
                }
                context.Unmap(&staging, 0);
                Some(Frame {
                    pixels,
                    width: cw as i32,
                    height: ch as i32,
                    left: m.left + (cx as f64 / sx).round() as i32,
                    top: m.top + (cy as f64 / sy).round() as i32,
                    screen_width: (cw as f64 / sx).round() as i32,
                    screen_height: (ch as f64 / sy).round() as i32,
                })
            });
            let _ = session.Close();
            let _ = pool.Close();
            if out.is_none() {
                // A lost device (driver update, GPU reset) is made again next time.
                *devices = None;
            }
            out
        }
    }

    /// The GPU device the captures share: making it costs more than a capture.
    struct Devices(ID3D11Device, ID3D11DeviceContext, IDirect3DDevice);
    // Used only under the mutex, one capture at a time.
    unsafe impl Send for Devices {}
    static DEVICES: std::sync::Mutex<Option<Devices>> = std::sync::Mutex::new(None);

    unsafe fn make_devices() -> Option<Devices> {
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .ok()?;
        let (device, context) = (device?, context?);
        let dxgi: IDXGIDevice = device.cast().ok()?;
        let direct3d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi).ok()?.cast().ok()?;
        Some(Devices(device, context, direct3d))
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_points() {
        assert_eq!(fit(800, 600), (800, 600));
        let (w, h) = fit(3840, 2160);
        assert!(w <= 1568 && (w * h) as f64 <= MAX_AREA * 1.01, "{w}x{h}");
        let p = Picture { base64: String::new(), width: 1000, height: 500, origin: (100, 50), scale: 2.0 };
        assert_eq!(p.to_screen(10.0, 20.0), Some((120, 90)));
        assert_eq!(p.to_screen(1001.0, 0.0), None);
        assert_eq!(p.box_center(0.0, 0.0, 0.5, 0.5), Some((600, 300)));
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
    }

    /// Takes a real picture of the taskbar (nothing leaves the PC) and checks it is a JPEG.
    #[test]
    #[ignore]
    fn captures_the_taskbar() {
        #[link(name = "user32")]
        extern "system" {
            fn FindWindowW(class: *const u16, title: *const u16) -> isize;
            fn SetThreadDpiAwarenessContext(context: isize) -> isize;
        }
        unsafe { SetThreadDpiAwarenessContext(-4) };
        let class: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain(Some(0)).collect();
        let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let p = window(hwnd, &[]).expect("no picture");
            let source = LAST_SOURCE.load(std::sync::atomic::Ordering::Relaxed);
            println!("{}x{} {} base64 chars in {:?} source={source}", p.width, p.height, p.base64.len(), started.elapsed());
            assert!(p.base64.starts_with("/9j/"));
        }
    }
}
}

#[cfg(target_os = "windows")]
pub use win::{base64, window, Picture, LAST_SOURCE};

#[cfg(not(target_os = "windows"))]
#[derive(Clone, Debug)]
pub struct Picture {
    pub base64: String,
    pub width: u32,
    pub height: u32,
    pub origin: (i32, i32),
    pub scale: f64,
}

#[cfg(not(target_os = "windows"))]
impl Picture {
    pub fn to_screen(&self, x: f64, y: f64) -> Option<(i32, i32)> {
        if !(0.0..=self.width as f64).contains(&x) || !(0.0..=self.height as f64).contains(&y) {
            return None;
        }
        Some((
            self.origin.0 + (x * self.scale).round() as i32,
            self.origin.1 + (y * self.scale).round() as i32,
        ))
    }

    pub fn box_center(&self, l: f64, t: f64, r: f64, b: f64) -> Option<(i32, i32)> {
        self.to_screen((l + r) * 0.5, (t + b) * 0.5)
    }
}

#[cfg(not(target_os = "windows"))]
pub static LAST_SOURCE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(not(target_os = "windows"))]
pub fn window(_hwnd: isize, _masks: &[(i32, i32, i32, i32)]) -> Option<Picture> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(n >> 18) & 63] as char);
        out.push(TABLE[(n >> 12) & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n & 63] as char } else { '=' });
    }
    out
}
