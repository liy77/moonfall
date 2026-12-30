//! Rhythm detection for the AOT app. Every call goes through
//! `mf_call(op, args)`, where `args` points at a block of 64-bit values.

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
        59 => {
            let lanes = &mut *(a[0] as *mut Lanes);
            lanes.feed(f(a[1]), &*(a[2] as *const Grey));
            a[4] = b(lanes.speed);
            a[5] = b(lanes.line as f64);
            a[6] = b(lanes.reach as f64);
            a[7] = b(lanes.tall as f64);
            lanes.spans.len() as i64
        }
        60 => {
            let lanes = &*(a[0] as *const Lanes);
            let start = a[3].max(0) as usize;
            let room = a[2].max(0) as usize;
            let out = std::slice::from_raw_parts_mut(a[1] as *mut i64, room * 3);
            for (&(lane, top, bottom), row) in lanes.spans.iter().skip(start).zip(out.chunks_exact_mut(3)) {
                row.copy_from_slice(&[lane as i64, b(top as f64), b(bottom.map_or(-1.0, |y| y as f64))]);
            }
            lanes.spans.len().saturating_sub(start).min(room) as i64
        }
        _ => -1,
    }
}

/// # Safety
/// `args` must point at the values `op` expects.
#[no_mangle]
pub unsafe extern "C" fn mf_call(op: i64, args: *mut i64) -> i64 {
    let a = std::slice::from_raw_parts_mut(args, 8);
    match op {
        40..=60 => rhythm_call(op, a),
        _ => -1,
    }
}
