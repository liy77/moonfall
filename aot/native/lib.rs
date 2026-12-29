//! Model inference and sample-level audio for the AOT app. Every call goes through
//! `mf_call(op, args)`, where `args` points at a block of 64-bit values.

mod aec;
#[allow(dead_code)]
mod rhythm;

unsafe fn rhythm_call(op: i64, a: &mut [i64]) -> i64 {
    use rhythm::{Grey, Lanes, Rings};
    let f = |v: i64| f64::from_bits(v as u64);
    let b = |v: f64| v.to_bits() as i64;
    match op {
        40 => Box::into_raw(Box::new(Grey::default())) as i64,
        41 => {
            let g = &mut *(a[0] as *mut Grey);
            let (w, h) = (a[2].max(0) as usize, a[3].max(0) as usize);
            if w > 0 && h > 0 {
                g.fill(std::slice::from_raw_parts(a[1] as *const u8, w * h * 4), w * 4, w, h);
            }
            a[4] = g.w as i64;
            a[5] = g.h as i64;
            g.step as i64
        }
        42 => {
            drop(Box::from_raw(a[0] as *mut Grey));
            0
        }
        43 => {
            let known = (a[0] != 0).then(|| (f(a[1]) as f32, f(a[2])));
            Box::into_raw(Box::new(Rings::new(known))) as i64
        }
        44 => {
            drop(Box::from_raw(a[0] as *mut Rings));
            0
        }
        45 => {
            let r = &mut *(a[0] as *mut Rings);
            r.feed(f(a[1]), &*(a[2] as *const Grey));
            a[3] = b(r.radius as f64);
            a[4] = b(r.speed);
            a[5] = b(r.size() as f64);
            a[6] = r.settled() as i64;
            match r.spin {
                Some((x, y, until)) => {
                    let out = std::slice::from_raw_parts_mut(a[7] as *mut f64, 3);
                    out.copy_from_slice(&[x as f64, y as f64, until]);
                    1
                }
                None => 0,
            }
        }
        46 => match (*(a[0] as *const Rings)).next() {
            Some(d) => {
                a[1] = d.id as i64;
                a[2] = b(d.x as f64);
                a[3] = b(d.y as f64);
                a[4] = b(d.due);
                1
            }
            None => 0,
        },
        47 => {
            (*(a[0] as *mut Rings)).skip(a[1] as u64);
            0
        }
        48 => {
            (*(a[0] as *mut Rings)).leave_slider();
            0
        }
        49 => {
            (*(a[0] as *mut Rings)).pressed(a[1] as u64, f(a[2]));
            0
        }
        50 => match (*(a[0] as *const Rings)).began() {
            Some((x, y)) => {
                a[1] = b(x as f64);
                a[2] = b(y as f64);
                1
            }
            None => 0,
        },
        51 => match (*(a[0] as *mut Rings)).ball(f(a[1]), &*(a[2] as *const Grey)) {
            Some((x, y)) => {
                a[3] = b(x as f64);
                a[4] = b(y as f64);
                1
            }
            None => 0,
        },
        52 => {
            let (x, y) = (*(a[0] as *const Rings)).pace();
            a[1] = b(x as f64);
            a[2] = b(y as f64);
            0
        }
        53 => Box::into_raw(Box::new(Lanes::new(a[0].max(1) as usize))) as i64,
        54 => {
            drop(Box::from_raw(a[0] as *mut Lanes));
            0
        }
        55 => {
            (*(a[0] as *mut Lanes)).feed(f(a[1]), &*(a[2] as *const Grey));
            0
        }
        56 => {
            let notes = (*(a[0] as *const Lanes)).coming();
            let room = a[2].max(0) as usize;
            let out = std::slice::from_raw_parts_mut(a[1] as *mut i64, room * 4);
            for (n, o) in notes.iter().zip(out.chunks_exact_mut(4)) {
                o.copy_from_slice(&[n.id as i64, n.lane as i64, b(n.due), b(n.end)]);
            }
            notes.len().min(room) as i64
        }
        57 => {
            (*(a[0] as *mut Lanes)).pressed(a[1] as u64);
            0
        }
        58 => match (*(a[0] as *const Lanes)).end_of(a[1] as u64) {
            Some(end) => {
                a[2] = b(end);
                1
            }
            None => 0,
        },
        _ => -1,
    }
}

use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::{DynValue, Tensor, TensorElementType};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

thread_local! {
    static ERROR: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn failed(e: impl std::fmt::Display) -> i64 {
    ERROR.with(|slot| *slot.borrow_mut() = e.to_string().into_bytes());
    0
}

unsafe fn text(at: i64, len: i64) -> String {
    if len <= 0 {
        return String::new();
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(at as *const u8, len as usize)).into_owned()
}

unsafe fn copy_text(value: &[u8], out: i64, room: i64) -> i64 {
    let n = value.len().min(room.max(0) as usize);
    if n > 0 {
        std::ptr::copy_nonoverlapping(value.as_ptr(), out as *mut u8, n);
    }
    n as i64
}

fn environment() -> Result<&'static Environment, String> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::environment::init().with_name("moonfall").build().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(Clone::clone)
}

fn open(path: &str, threads: usize) -> Result<Session, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    Session::builder(environment()?)
        .map_err(|x| e(&x))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|x| e(&x))?
        .with_intra_threads(threads)
        .map_err(|x| e(&x))?
        .commit_from_file(path)
        .map_err(|x| e(&x))
}

/// One tensor: name, name length, kind (1 f32, 6 i32, 7 i64), data, rank, dims[6].
const DESCRIPTOR: usize = 11;

unsafe fn input(d: &[i64]) -> Result<(String, DynValue), String> {
    let name = text(d[0], d[1]);
    let rank = d[4] as usize;
    let shape: Vec<usize> = d[5..5 + rank].iter().map(|v| *v as usize).collect();
    let n: usize = shape.iter().product();
    let at = d[3] as usize;
    let value = match d[2] {
        1 => Tensor::from_array((shape, std::slice::from_raw_parts(at as *const f32, n).to_vec())).map(|t| t.into_dyn()),
        6 => Tensor::from_array((shape, std::slice::from_raw_parts(at as *const i32, n).to_vec())).map(|t| t.into_dyn()),
        7 => Tensor::from_array((shape, std::slice::from_raw_parts(at as *const i64, n).to_vec())).map(|t| t.into_dyn()),
        k => return Err(format!("unsupported tensor kind {k}")),
    }
    .map_err(|e| e.to_string())?;
    Ok((name, value))
}

struct Output {
    name: String,
    kind: i64,
    shape: Vec<i64>,
    data: Vec<u64>,
    bytes: usize,
}

fn bytes_of<T: Copy>(values: &[T]) -> (Vec<u64>, usize) {
    let bytes = std::mem::size_of_val(values);
    let mut data = vec![0u64; bytes.div_ceil(8).max(1)];
    unsafe { std::ptr::copy_nonoverlapping(values.as_ptr() as *const u8, data.as_mut_ptr() as *mut u8, bytes) };
    (data, bytes)
}

fn output(name: &str, value: &DynValue) -> Option<Output> {
    let kind = value.dtype().tensor_type()?;
    let (code, shape, (data, bytes)) = match kind {
        TensorElementType::Float32 => {
            let (s, v) = value.try_extract_tensor::<f32>().ok()?;
            (1, s.iter().copied().collect(), bytes_of(v))
        }
        TensorElementType::Int32 => {
            let (s, v) = value.try_extract_tensor::<i32>().ok()?;
            (6, s.iter().copied().collect(), bytes_of(v))
        }
        TensorElementType::Int64 => {
            let (s, v) = value.try_extract_tensor::<i64>().ok()?;
            (7, s.iter().copied().collect(), bytes_of(v))
        }
        _ => return None,
    };
    Some(Output { name: name.to_owned(), kind: code, shape, data, bytes })
}

unsafe fn run(session: &mut Session, inputs: i64, count: i64) -> Result<Vec<Output>, String> {
    let all = std::slice::from_raw_parts(inputs as *const i64, count as usize * DESCRIPTOR);
    let mut feeds = Vec::with_capacity(count as usize);
    for d in all.chunks_exact(DESCRIPTOR) {
        feeds.push(input(d)?);
    }
    let outputs = session.run(feeds).map_err(|e| e.to_string())?;
    Ok(outputs.iter().filter_map(|(name, value)| output(name, &value)).collect())
}

// ---- microphone ----

#[repr(C)]
struct WaveFormatEx {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WaveHdr {
    data: *mut u8,
    buffer_length: u32,
    bytes_recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut WaveHdr,
    reserved: usize,
}

#[repr(C)]
struct WaveInCapsW {
    mid: u16,
    pid: u16,
    driver_version: u32,
    pname: [u16; 32],
    formats: u32,
    channels: u16,
    reserved: u16,
}

#[link(name = "winmm")]
extern "system" {
    fn waveInOpen(phwi: *mut *mut c_void, device_id: u32, pwfx: *const WaveFormatEx, callback: usize, instance: usize, fdw_open: u32) -> u32;
    fn waveInPrepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInUnprepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInAddBuffer(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInStart(hwi: *mut c_void) -> u32;
    fn waveInStop(hwi: *mut c_void) -> u32;
    fn waveInReset(hwi: *mut c_void) -> u32;
    fn waveInClose(hwi: *mut c_void) -> u32;
    fn waveInGetNumDevs() -> u32;
    fn waveInGetDevCapsW(device_id: usize, caps: *mut WaveInCapsW, size: u32) -> u32;
}

fn microphone_name(id: u32) -> String {
    let mut caps: WaveInCapsW = unsafe { std::mem::zeroed() };
    let ok = unsafe { waveInGetDevCapsW(id as usize, &mut caps, std::mem::size_of::<WaveInCapsW>() as u32) };
    if ok != 0 {
        return format!("Microfone {}", id + 1);
    }
    let len = caps.pname.iter().position(|&c| c == 0).unwrap_or(caps.pname.len());
    String::from_utf16_lossy(&caps.pname[..len])
}

#[derive(Default)]
struct Meter {
    smooth: f32,
}

impl Meter {
    fn update(&mut self, samples: &[i16]) -> i32 {
        if samples.is_empty() {
            return self.smooth.round() as i32;
        }
        let sum: f64 = samples.iter().map(|&s| (s as f64 / 32768.0).powi(2)).sum();
        let rms = (sum / samples.len() as f64).sqrt() as f32;
        let db = if rms > 1e-6 { 20.0 * rms.log10() } else { -90.0 };
        let target = ((db + 55.0) / 49.0 * 100.0).clamp(0.0, 100.0);
        self.smooth = if target > self.smooth { self.smooth * 0.35 + target * 0.65 } else { self.smooth * 0.72 + target * 0.28 };
        self.smooth.round() as i32
    }
}

#[derive(Default)]
struct Shared {
    running: AtomicBool,
    level: AtomicI32,
    error: AtomicI32,
    keep: bool,
    samples: Mutex<Vec<i16>>,
}

impl Shared {
    fn hear(&self, meter: &mut Meter, samples: &[i16]) {
        if self.keep {
            self.samples.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(samples);
        }
        self.level.store(meter.update(samples), Ordering::Relaxed);
    }
}

struct Mic {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn plain_mic(device: u32, s: &Shared) {
    let fmt = WaveFormatEx { format_tag: 1, channels: 1, samples_per_sec: 16_000, avg_bytes_per_sec: 32_000, block_align: 2, bits_per_sample: 16, cb_size: 0 };
    let mut handle: *mut c_void = std::ptr::null_mut();
    let res = unsafe { waveInOpen(&mut handle, device, &fmt, 0, 0, 0) };
    if res != 0 || handle.is_null() {
        s.error.store(if res == 2 { 1 } else { 2 }, Ordering::SeqCst);
        s.running.store(false, Ordering::SeqCst);
        return;
    }
    let mut bufs = [vec![0u8; 1920], vec![0u8; 1920]];
    let mut hdrs: [WaveHdr; 2] = unsafe { std::mem::zeroed() };
    for i in 0..2 {
        hdrs[i].data = bufs[i].as_mut_ptr();
        hdrs[i].buffer_length = 1920;
    }
    let size = std::mem::size_of::<WaveHdr>() as u32;
    unsafe {
        for h in &mut hdrs {
            waveInPrepareHeader(handle, h, size);
            waveInAddBuffer(handle, h, size);
        }
        waveInStart(handle);
    }
    let mut meter = Meter::default();
    let mut block: Vec<i16> = Vec::with_capacity(960);
    while s.running.load(Ordering::Relaxed) {
        let mut got = false;
        for (i, h) in hdrs.iter_mut().enumerate() {
            if h.flags & 1 != 0 {
                got = true;
                let n = (h.bytes_recorded as usize).min(bufs[i].len()) & !1;
                block.clear();
                block.extend(bufs[i][..n].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])));
                s.hear(&mut meter, &block);
                h.flags &= !1;
                h.bytes_recorded = 0;
                unsafe { waveInAddBuffer(handle, h, size) };
            }
        }
        if !got {
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
    }
    unsafe {
        waveInStop(handle);
        waveInReset(handle);
        for h in &mut hdrs {
            waveInUnprepareHeader(handle, h, size);
        }
        waveInClose(handle);
    }
}

fn start_mic(choice: usize, flags: i64) -> Mic {
    let shared = Arc::new(Shared { keep: flags & 4 != 0, ..Default::default() });
    shared.running.store(true, Ordering::SeqCst);
    let s = shared.clone();
    let device = if choice == 0 { 0xFFFF_FFFF } else { (choice - 1) as u32 };
    let name = (choice > 0).then(|| microphone_name(device));
    let thread = std::thread::spawn(move || {
        if flags & 1 != 0 {
            let mut meter = Meter::default();
            let mut on_audio = |samples: &[i16]| s.hear(&mut meter, samples);
            let mut started = false;
            while s.running.load(Ordering::Relaxed) && aec::run(name.as_deref(), flags & 2 != 0, &s.running, &mut on_audio).is_ok() {
                started = true;
            }
            if started || !s.running.load(Ordering::Relaxed) {
                if started && s.running.load(Ordering::Relaxed) {
                    s.error.store(3, Ordering::SeqCst);
                }
                s.level.store(0, Ordering::Relaxed);
                return;
            }
        }
        plain_mic(device, &s);
        s.level.store(0, Ordering::Relaxed);
    });
    Mic { shared, thread: Some(thread) }
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptCreateHash(alg: *mut c_void, hash: *mut *mut c_void, object: *mut u8, size: u32, secret: *const u8, secret_size: u32, flags: u32) -> i32;
    fn BCryptHashData(hash: *mut c_void, data: *const u8, size: u32, flags: u32) -> i32;
    fn BCryptFinishHash(hash: *mut c_void, out: *mut u8, size: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(hash: *mut c_void) -> i32;
}

fn argmax(values: &[f32]) -> usize {
    let mut best = 0;
    for (i, v) in values.iter().enumerate() {
        if *v > values[best] {
            best = i;
        }
    }
    best
}

fn speech_span(samples: &[i16], margin: usize) -> (usize, usize) {
    const FRAME: usize = 320;
    let energy: Vec<f32> = samples
        .chunks(FRAME)
        .map(|c| (c.iter().map(|&s| (s as f32).powi(2)).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let peak = energy.iter().copied().fold(0f32, f32::max);
    let floor = (peak * 0.06).max(120.0);
    let first = energy.iter().position(|&e| e >= floor);
    let last = energy.iter().rposition(|&e| e >= floor);
    match (first, last) {
        (Some(a), Some(z)) => ((a * FRAME).saturating_sub(margin), ((z + 1) * FRAME + margin).min(samples.len())),
        _ => (0, samples.len()),
    }
}

/// # Safety
/// `args` must point at the values `op` expects.
#[no_mangle]
pub unsafe extern "C" fn mf_call(op: i64, args: *mut i64) -> i64 {
    let a = std::slice::from_raw_parts_mut(args, 8);
    match op {
        0 => ERROR.with(|e| copy_text(&e.borrow(), a[0], a[1])),
        1 => match open(&text(a[0], a[1]), a[2].max(1) as usize) {
            Ok(s) => Box::into_raw(Box::new(Mutex::new(s))) as i64,
            Err(e) => failed(e),
        },
        2 => {
            drop(Box::from_raw(a[0] as *mut Mutex<Session>));
            0
        }
        3 => {
            let mut s = (*(a[0] as *const Mutex<Session>)).lock().unwrap_or_else(|e| e.into_inner());
            match run(&mut s, a[1], a[2]) {
                Ok(out) => Box::into_raw(Box::new(out)) as i64,
                Err(e) => failed(e),
            }
        }
        4 => {
            let out = &*(a[0] as *const Vec<Output>);
            let wanted = text(a[1], a[2]);
            let found = if wanted.is_empty() { out.first() } else { out.iter().find(|o| o.name == wanted) };
            let Some(o) = found else { return 0 };
            let d = std::slice::from_raw_parts_mut(a[3] as *mut i64, DESCRIPTOR);
            d[0] = o.bytes as i64;
            d[1] = 0;
            d[2] = o.kind;
            d[3] = o.data.as_ptr() as i64;
            d[4] = o.shape.len() as i64;
            for i in 0..6 {
                d[5 + i] = o.shape.get(i).copied().unwrap_or(0);
            }
            1
        }
        5 => {
            drop(Box::from_raw(a[0] as *mut Vec<Output>));
            0
        }
        6 => {
            let s = (*(a[0] as *const Mutex<Session>)).lock().unwrap_or_else(|e| e.into_inner());
            let Some(i) = s.inputs().get(a[1] as usize) else { return -1 };
            a[4] = i.dtype().tensor_type().map_or(0, |t| t as i64);
            copy_text(i.name().as_bytes(), a[2], a[3])
        }
        10 => unsafe { waveInGetNumDevs() as i64 },
        11 => copy_text(microphone_name(a[0] as u32).as_bytes(), a[1], a[2]),
        12 => Box::into_raw(Box::new(start_mic(a[0].max(0) as usize, a[1]))) as i64,
        13 => {
            let mut mic = Box::from_raw(a[0] as *mut Mic);
            mic.shared.running.store(false, Ordering::SeqCst);
            if let Some(t) = mic.thread.take() {
                let _ = t.join();
            }
            0
        }
        14 => {
            let mic = &*(a[0] as *const Mic);
            a[1] = mic.shared.error.load(Ordering::SeqCst) as i64;
            a[2] = mic.shared.samples.lock().unwrap_or_else(|e| e.into_inner()).len() as i64;
            mic.shared.level.load(Ordering::Relaxed) as i64
        }
        15 => {
            let mic = &*(a[0] as *const Mic);
            let mut samples = mic.shared.samples.lock().unwrap_or_else(|e| e.into_inner());
            let n = samples.len().min(a[2].max(0) as usize);
            std::ptr::copy_nonoverlapping(samples.as_ptr(), a[1] as *mut i16, n);
            samples.drain(..n);
            n as i64
        }
        16 => aec::sound_playing().map_or(-1, |on| on as i64),
        20 => {
            let from = std::slice::from_raw_parts(a[0] as *const i16, a[2] as usize);
            let to = std::slice::from_raw_parts_mut(a[1] as *mut f32, a[2] as usize);
            for (t, f) in to.iter_mut().zip(from) {
                *t = *f as f32 / 32768.0;
            }
            0
        }
        21 => {
            let from = std::slice::from_raw_parts(a[0] as *const f32, a[2] as usize);
            let to = std::slice::from_raw_parts_mut(a[1] as *mut i16, a[2] as usize);
            for (t, f) in to.iter_mut().zip(from) {
                *t = (f.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            0
        }
        22 => {
            let samples = std::slice::from_raw_parts(a[0] as *const i16, a[1] as usize);
            let (start, end) = speech_span(samples, a[2] as usize);
            a[3] = end as i64;
            start as i64
        }
        23 => {
            // Log-softmax of the first `a[1]` logits in place; returns the likeliest.
            let logits = std::slice::from_raw_parts_mut(a[0] as *mut f32, a[1] as usize);
            let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let total = logits.iter().map(|l| (l - max).exp()).sum::<f32>().ln() + max;
            for l in logits.iter_mut() {
                *l -= total;
            }
            argmax(logits) as i64
        }
        24 => argmax(std::slice::from_raw_parts(a[0] as *const f32, a[1] as usize)) as i64,
        25 => {
            // One frame of an encoder output [dim, total].
            let (dim, total, t) = (a[2] as usize, a[3] as usize, a[4] as usize);
            let from = std::slice::from_raw_parts(a[0] as *const f32, dim * total);
            let to = std::slice::from_raw_parts_mut(a[1] as *mut f32, dim);
            for d in 0..dim {
                to[d] = from[d * total + t];
            }
            0
        }
        29 => {
            #[link(name = "winmm")]
            extern "system" {
                fn PlaySoundW(sound: *const u8, module: isize, flags: u32) -> i32;
            }
            // SND_MEMORY | SND_NODEFAULT | SND_SYNC
            let ok = PlaySoundW(a[0] as *const u8, 0, if a[0] == 0 { 0 } else { 6 });
            (ok != 0) as i64
        }
        30 => {
            // 24 kHz to 16 kHz 16-bit samples.
            let groups = (a[2] / 3).max(0) as usize;
            let from = std::slice::from_raw_parts(a[0] as *const i16, groups * 3);
            let to = std::slice::from_raw_parts_mut(a[1] as *mut i16, groups * 2);
            for (f, t) in from.chunks_exact(3).zip(to.chunks_exact_mut(2)) {
                let (x, y, z) = (f[0] as i32, f[1] as i32, f[2] as i32);
                t[0] = ((2 * x + y) / 3) as i16;
                t[1] = ((y + 2 * z) / 3) as i16;
            }
            (groups * 2) as i64
        }
        27 => {
            // Reads up to `a[3]` bytes of a file from `a[4]` into `a[2]`.
            use std::io::{Read, Seek, SeekFrom};
            let Ok(mut f) = std::fs::File::open(text(a[0], a[1])) else { return -1 };
            if f.seek(SeekFrom::Start(a[4].max(0) as u64)).is_err() {
                return -1;
            }
            let out = std::slice::from_raw_parts_mut(a[2] as *mut u8, a[3].max(0) as usize);
            let mut done = 0;
            while done < out.len() {
                match f.read(&mut out[done..]) {
                    Ok(0) => break,
                    Ok(n) => done += n,
                    Err(_) => return -1,
                }
            }
            done as i64
        }
        28 => {
            use std::io::Read;
            let Ok(mut f) = std::fs::File::open(text(a[0], a[1])) else { return 0 };
            let mut hash = std::ptr::null_mut();
            if BCryptCreateHash(0x41 as *mut c_void, &mut hash, std::ptr::null_mut(), 0, std::ptr::null(), 0, 0) != 0 {
                return 0;
            }
            let mut chunk = vec![0u8; 1 << 20];
            let mut ok = true;
            loop {
                match f.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        if BCryptHashData(hash, chunk.as_ptr(), n as u32, 0) != 0 {
                            ok = false;
                            break;
                        }
                    }
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            let mut digest = [0u8; 32];
            ok &= BCryptFinishHash(hash, digest.as_mut_ptr(), 32, 0) == 0;
            BCryptDestroyHash(hash);
            if !ok {
                return 0;
            }
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            copy_text(hex.as_bytes(), a[2], 64)
        }
        26 => {
            std::ptr::copy(a[0] as *const u8, a[1] as *mut u8, a[2] as usize);
            0
        }
        40..=58 => rhythm_call(op, a),
        _ => -1,
    }
}
