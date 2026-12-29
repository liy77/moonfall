//! Temporary system-wide animated cursor on Windows; macOS uses the native overlay.
#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    type Handle = *mut c_void;
    const OCR_NORMAL: u32 = 32512;
    const OCR_HAND: u32 = 32649;
    const SPI_SETCURSORS: u32 = 0x0057;
    const SYNCHRONIZE: u32 = 0x00100000;
    const INFINITE: u32 = 0xffffffff;
    const SIZE: usize = 40;
    static RUNNING: AtomicBool = AtomicBool::new(false);
    static WORKER: OnceLock<Mutex<Option<JoinHandle<()>>>> = OnceLock::new();
    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        xppm: i32,
        yppm: i32,
        used: u32,
        important: u32,
    }
    #[repr(C)]
    struct RgbQuad {
        b: u8,
        g: u8,
        r: u8,
        a: u8,
    }
    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [RgbQuad; 1],
    }
    #[repr(C)]
    struct IconInfo {
        icon: i32,
        hot_x: u32,
        hot_y: u32,
        mask: Handle,
        color: Handle,
    }
    #[link(name = "user32")]
    extern "system" {
        fn CreateIconIndirect(info: *const IconInfo) -> Handle;
        fn DestroyCursor(cursor: Handle) -> i32;
        fn CopyIcon(icon: Handle) -> Handle;
        fn SetSystemCursor(cursor: Handle, id: u32) -> i32;
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut c_void, flags: u32) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateDIBSection(
            dc: Handle,
            info: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            section: Handle,
            offset: u32,
        ) -> Handle;
        fn CreateBitmap(
            width: i32,
            height: i32,
            planes: u32,
            bits_pixel: u32,
            bits: *const c_void,
        ) -> Handle;
        fn DeleteObject(object: Handle) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    fn restore() {
        unsafe {
            SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0);
        }
    }
    pub fn guardian(pid: u32) {
        use std::io::Write;
        unsafe {
            let handle = OpenProcess(SYNCHRONIZE, 0, pid);
            if handle.is_null() {
                return;
            }
            println!("READY");
            let _ = std::io::stdout().flush();
            WaitForSingleObject(handle, INFINITE);
            CloseHandle(handle);
        }
        restore();
    }
    const P: [(f32, f32); 7] = [
        (5.0, 4.0),
        (5.0, 24.0),
        (10.0, 19.0),
        (15.0, 30.0),
        (19.0, 28.0),
        (14.0, 17.0),
        (22.0, 17.0),
    ];
    fn inside(x: f32, y: f32) -> bool {
        let mut hit = false;
        let mut j = P.len() - 1;
        for i in 0..P.len() {
            let (xi, yi) = P[i];
            let (xj, yj) = P[j];
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                hit = !hit;
            }
            j = i;
        }
        hit
    }
    fn edge_distance(x: f32, y: f32) -> f32 {
        let mut best = f32::MAX;
        for i in 0..P.len() {
            let a = P[i];
            let b = P[(i + 1) % P.len()];
            let dx = b.0 - a.0;
            let dy = b.1 - a.1;
            let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let ex = x - (a.0 + dx * t);
            let ey = y - (a.1 + dy * t);
            best = best.min((ex * ex + ey * ey).sqrt());
        }
        best
    }
    fn color(t: f32) -> (f32, f32, f32) {
        let stops = [
            (0.24, 0.86, 0.98),
            (0.24, 0.48, 0.98),
            (0.60, 0.36, 0.96),
            (0.94, 0.31, 0.60),
            (0.98, 0.55, 0.78),
        ];
        let v = t.rem_euclid(1.0) * 5.0;
        let i = v.floor() as usize;
        let f = v - i as f32;
        let a = stops[i];
        let b = stops[(i + 1) % 5];
        (
            a.0 + (b.0 - a.0) * f,
            a.1 + (b.1 - a.1) * f,
            a.2 + (b.2 - a.2) * f,
        )
    }
    fn set_frame(phase: f32) -> bool {
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: 40,
                width: SIZE as i32,
                height: -(SIZE as i32),
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                xppm: 0,
                yppm: 0,
                used: 0,
                important: 0,
            },
            colors: [RgbQuad {
                b: 0,
                g: 0,
                r: 0,
                a: 0,
            }],
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                std::ptr::null_mut(),
                &info,
                0,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                return false;
            }
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, SIZE * SIZE);
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let mut cover = 0u32;
                    for sy in 0..4 {
                        for sx in 0..4 {
                            if inside(
                                x as f32 + (sx as f32 + 0.5) / 4.0,
                                y as f32 + (sy as f32 + 0.5) / 4.0,
                            ) {
                                cover += 1;
                            }
                        }
                    }
                    let distance = edge_distance(x as f32 + 0.5, y as f32 + 0.5);
                    let glow = ((4.0 - distance).max(0.0) / 4.0 * 64.0) as u32;
                    let a = (cover * 255 / 16).max(glow);
                    let (mut r, mut g, mut b) = color(phase + (x as f32 + y as f32) / 45.0);
                    if cover > 0 && distance < 0.8 {
                        r = r * 0.55 + 0.45;
                        g = g * 0.55 + 0.45;
                        b = b * 0.55 + 0.45;
                    }
                    let (r, g, b) = (
                        (r * a as f32) as u32,
                        (g * a as f32) as u32,
                        (b * a as f32) as u32,
                    );
                    pixels[y * SIZE + x] = (a << 24) | (r << 16) | (g << 8) | b;
                }
            }
            let zeros = [0u8; SIZE * SIZE / 8];
            let mask = CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, zeros.as_ptr().cast());
            if mask.is_null() {
                DeleteObject(bitmap);
                return false;
            }
            let icon = CreateIconIndirect(&IconInfo {
                icon: 0,
                hot_x: 5,
                hot_y: 4,
                mask,
                color: bitmap,
            });
            DeleteObject(mask);
            DeleteObject(bitmap);
            if icon.is_null() {
                return false;
            }
            let hand = CopyIcon(icon);
            if SetSystemCursor(icon, OCR_NORMAL) == 0 {
                DestroyCursor(icon);
                if !hand.is_null() {
                    DestroyCursor(hand);
                }
                return false;
            }
            if !hand.is_null() && SetSystemCursor(hand, OCR_HAND) == 0 {
                DestroyCursor(hand);
            }
            true
        }
    }
    pub fn start() {
        if std::env::var("MOONFALL_SYSTEM_CURSOR").ok().as_deref() == Some("0") {
            return;
        }
        if RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        use std::io::BufRead;
        let ready = std::env::current_exe()
            .ok()
            .and_then(|exe| {
                std::process::Command::new(exe)
                    .args([
                        "--moonfall-cursor-guardian",
                        &std::process::id().to_string(),
                    ])
                    .creation_flags(0x08000000)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .ok()
            })
            .and_then(|mut child| child.stdout.take())
            .map(|out| {
                let mut line = String::new();
                std::io::BufReader::new(out).read_line(&mut line).is_ok() && line.trim() == "READY"
            })
            .unwrap_or(false);
        if !ready {
            RUNNING.store(false, Ordering::SeqCst);
            return;
        }
        let worker = thread::spawn(|| {
            let mut n = 0;
            while RUNNING.load(Ordering::SeqCst) {
                if !set_frame(n as f32 / 14.0) {
                    break;
                }
                n = (n + 1) % 14;
                thread::sleep(Duration::from_millis(200));
            }
            restore();
        });
        *WORKER.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(worker);
    }
    pub fn stop() {
        if !RUNNING.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Some(lock) = WORKER.get() {
            if let Ok(mut guard) = lock.lock() {
                if let Some(worker) = guard.take() {
                    let _ = worker.join();
                }
            }
        }
        restore();
    }
}
#[cfg(windows)]
pub fn guardian(pid: u32) {
    windows::guardian(pid)
}
#[cfg(windows)]
pub fn start(_: &std::path::Path, _: i32, _: i32) {
    windows::start()
}
#[cfg(windows)]
pub fn tick() {}
#[cfg(windows)]
pub fn stop() {
    windows::stop()
}

#[cfg(target_os = "macos")]
mod ffi {
    use std::os::raw::c_char;
    extern "C" {
        pub fn moonfall_soft_cursor_start(path: *const c_char, x: i32, y: i32);
        pub fn moonfall_soft_cursor_tick();
        pub fn moonfall_soft_cursor_stop();
    }
}
#[cfg(target_os = "macos")]
pub fn start(path: &std::path::Path, x: i32, y: i32) {
    use std::ffi::CString;
    if let Ok(p) = CString::new(path.to_string_lossy().as_bytes()) {
        unsafe { ffi::moonfall_soft_cursor_start(p.as_ptr(), x, y) }
    }
}
#[cfg(target_os = "macos")]
pub fn tick() {
    unsafe { ffi::moonfall_soft_cursor_tick() }
}
#[cfg(target_os = "macos")]
pub fn stop() {
    unsafe { ffi::moonfall_soft_cursor_stop() }
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn start(_: &std::path::Path, _: i32, _: i32) {}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn tick() {}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn stop() {}
