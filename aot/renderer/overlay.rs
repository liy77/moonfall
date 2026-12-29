//! Pixel kernels for the agent's overlays: its pointer, comment balloons and the screen border.

use mui_runtime::native::desktop_glass;

const DART: [(f32, f32); 6] = [(4.3, 0.), (19.2, -7.8), (17., -2.9), (16.35, 0.), (17., 2.9), (19.2, 7.8)];
const ROUND: f32 = 4.3;
const OUTLINE: f32 = 2.65;
const INK: [f32; 3] = [0.149, 0.149, 0.149];

fn over(out: &mut [f32; 4], c: [f32; 3], cov: f32) {
    if cov <= 0. { return; }
    let keep = 1. - cov;
    for i in 0..3 { out[i] = c[i] * cov + out[i] * keep; }
    out[3] = cov + out[3] * keep;
}

fn byte(v: f32) -> u32 { (v.clamp(0., 1.) * 255.).round() as u32 }

fn pack(o: [f32; 4]) -> u32 { (byte(o[3]) << 24) | (byte(o[0]) << 16) | (byte(o[1]) << 8) | byte(o[2]) }

fn dart(x: f32, y: f32, unit: f32, sin: f32, cos: f32) -> f32 {
    let p = ((x * cos + y * sin) / unit, (y * cos - x * sin) / unit);
    let n = DART.len();
    let mut best = f32::MAX;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (DART[i], DART[j]);
        let e = (b.0 - a.0, b.1 - a.1);
        let w = (p.0 - a.0, p.1 - a.1);
        let h = ((w.0 * e.0 + w.1 * e.1) / (e.0 * e.0 + e.1 * e.1)).clamp(0., 1.);
        let (qx, qy) = (w.0 - e.0 * h, w.1 - e.1 * h);
        best = best.min(qx * qx + qy * qy);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 { inside = !inside; }
        j = i;
    }
    let d = best.sqrt();
    (if inside { -d } else { d } - ROUND) * unit
}

/// `args`: scale, press, turn, ripple radius, ripple opacity (negative for none).
#[no_mangle]
pub unsafe extern "C" fn mui_overlay_arrow(pixels: *mut u32, side: i32, args: *const f64) {
    let a = std::slice::from_raw_parts(args, 5);
    let (s, press, turn, radius, opacity) = (a[0] as f32, a[1] as f32, a[2] as f32, a[3] as f32, a[4] as f32);
    let px = std::slice::from_raw_parts_mut(pixels, (side * side) as usize);
    let tip = 22. * s;
    let unit = s * press;
    let (sin, cos) = turn.sin_cos();
    for y in 0..side {
        for x in 0..side {
            let (fx, fy) = (x as f32 + 0.5 - tip, y as f32 + 0.5 - tip);
            let mut out = [0f32; 4];
            if opacity >= 0. {
                let r = (fx * fx + fy * fy).sqrt();
                let ring = ((1.1 * s + 0.5) - (r - radius * s).abs()).clamp(0., 1.) * opacity;
                let fill = if r < radius * s { 0.14 * opacity } else { 0. };
                over(&mut out, [0.40, 0.95, 1.0], ring.max(fill));
            }
            let shadow = dart(fx, fy - 1.6 * s, unit, sin, cos);
            over(&mut out, [0., 0., 0.], 0.34 * (1. - (shadow / (3.4 * s)).clamp(0., 1.)));
            let d = dart(fx, fy, unit, sin, cos);
            over(&mut out, [1., 1., 1.], (0.5 - d).clamp(0., 1.));
            over(&mut out, INK, (0.5 - d - OUTLINE * unit).clamp(0., 1.));
            px[(y * side + x) as usize] = pack(out);
        }
    }
}

fn rounded_box(x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, radius: f32) -> f32 {
    let (cx, cy) = ((l + r) / 2., (t + b) / 2.);
    let (hx, hy) = ((r - l) / 2. - radius, (b - t) / 2. - radius);
    let (qx, qy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
    (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt() + qx.max(qy).min(0.) - radius
}

fn triangle(x: f32, y: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    let edge = |p: (f32, f32), q: (f32, f32)| {
        let (ex, ey) = (q.0 - p.0, q.1 - p.1);
        let len = (ex * ex + ey * ey).sqrt().max(1e-3);
        ((x - p.0) * ey - (y - p.1) * ex) / len
    };
    let winding = if (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) > 0. { 1. } else { -1. };
    edge(a, b).max(edge(b, c)).max(edge(c, a)) * winding
}

/// `text` holds white glyphs on black. `args`: screen x, y, w, h, scale, body l, t, r, b,
/// apex x, apex y, base x.
#[no_mangle]
pub unsafe extern "C" fn mui_overlay_balloon(pixels: *mut u32, text: *const u32, args: *const f64) {
    let a: Vec<f32> = std::slice::from_raw_parts(args, 12).iter().map(|v| *v as f32).collect();
    let (x, y, w, h, s) = (a[0] as i32, a[1] as i32, a[2] as i32, a[3] as i32, a[4]);
    let (bl, bt, br, bb) = (a[5], a[6], a[7], a[8]);
    let apex = (a[9], a[10]);
    let base = a[11];
    let n = (w * h) as usize;
    let px = std::slice::from_raw_parts_mut(pixels, n);
    let glyphs = std::slice::from_raw_parts(text, n);
    let cov = |i: usize| (glyphs[i] >> 8) & 0xff;
    let radius = 11. * s;
    let half = 7. * s;
    let sdf = |fx: f32, fy: f32| {
        let body = rounded_box(fx, fy, bl, bt, br, bb, radius);
        body.min(triangle(fx, fy, apex, (base, apex.1 - half), (base, apex.1 + half)))
    };
    if let Some(back) = desktop_glass::capture_rect(x, y, w, h) {
        let light = back.pixels.iter().map(|p| {
            let [_, r, g, b] = p.to_be_bytes().map(|v| v as u64);
            (299 * r + 587 * g + 114 * b) / 1000
        }).sum::<u64>() / (back.pixels.len().max(1) as u64) > 140;
        let (tr, tg, tb): (u32, u32, u32) = if light { (0x15, 0x17, 0x1b) } else { (255, 255, 255) };
        for (i, p) in px.iter_mut().enumerate() {
            let c = cov(i);
            *p = (c << 24) | ((tr * c / 255) << 16) | ((tg * c / 255) << 8) | (tb * c / 255);
        }
        desktop_glass::paint_shape(px, &back, s, radius * 0.85, sdf);
        return;
    }
    for py in 0..h {
        for qx in 0..w {
            let (fx, fy) = (qx as f32 + 0.5, py as f32 + 0.5);
            let mut out = [0f32; 4];
            let shadow = rounded_box(fx, fy - 1.5 * s, bl, bt, br, bb, radius);
            over(&mut out, [0., 0., 0.], 0.28 * (1. - (shadow / (5. * s)).clamp(0., 1.)));
            let d = sdf(fx, fy);
            over(&mut out, [1., 1., 1.], 0.22 * (0.5 - d).clamp(0., 1.));
            let t = ((fy - bt) / (bb - bt)).clamp(0., 1.);
            over(&mut out, [0.10 - 0.04 * t, 0.15 - 0.05 * t, 0.27 - 0.08 * t], 0.93 * (0.5 - (d + s)).clamp(0., 1.));
            let i = (py * w + qx) as usize;
            over(&mut out, [1., 1., 1.], cov(i) as f32 / 255.);
            px[i] = pack(out);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn mui_overlay_border(pixels: *mut u32, w: i32, h: i32, dpi: i32) {
    let s = dpi.max(96) as f32 / 96.;
    let depth = (14. * s).round().max(4.);
    let px = std::slice::from_raw_parts_mut(pixels, (w * h) as usize);
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    for y in 0..h {
        for x in 0..w {
            let d = x.min(y).min(w - 1 - x).min(h - 1 - y) as f32;
            let i = (y * w + x) as usize;
            if d >= depth { px[i] = 0; continue; }
            let e = d + 0.5;
            let a = (2.2 * s - e).clamp(0., 1.).max((1. - e / depth).clamp(0., 1.).powi(2) * 0.75);
            let t = ((y as f32 + 0.5 - cy).atan2(x as f32 + 0.5 - cx) / std::f32::consts::TAU) + 0.5;
            let k = 0.5 - 0.5 * (t * std::f32::consts::TAU).cos();
            let c = [0.40 + 0.15 * k, 0.95 - 0.5 * k, 1.0];
            px[i] = pack([c[0] * a, c[1] * a, c[2] * a, a]);
        }
    }
}
