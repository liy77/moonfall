//! Microphone input and rhythm detection for the AOT app. Every call goes through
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

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

// ---- microphone ----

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
        // The Mikasa host owns the waveIn fallback.
        s.error.store(4, Ordering::SeqCst);
        s.level.store(0, Ordering::Relaxed);
    });
    Mic { shared, thread: Some(thread) }
}

/// # Safety
/// `args` must point at the values `op` expects.
#[no_mangle]
pub unsafe extern "C" fn mf_call(op: i64, args: *mut i64) -> i64 {
    let a = std::slice::from_raw_parts_mut(args, 8);
    match op {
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
        40..=58 => rhythm_call(op, a),
        _ => -1,
    }
}
