// Eyes for rhythm games: where the next notes are and when they are due, read only from the
// picture. Nothing here knows a game, a song or a map; the size of the circles and the speed of
// the notes are learned from the first ones.
//
// Rings: circles that a larger ring closes in on (osu!). The note is due when they meet.
// Lanes: notes that slide down in columns to a line (osu!mania, piano tiles).
//
// Notices: THIRD_PARTY_LICENSES.txt.
// Times are seconds on the clock of the frames that are fed in; `play.mika` moves and presses.

use ::std::collections:: { VecDeque }  ;

const ANGLES: usize = 72;
const TAU: f32 = std::f32::consts::TAU;

/// A picture scaled down by `step`: the brightest channel, so a ring of any colour stands out.
#[derive(Clone, Default)]
pub struct Grey {
    pub w: usize,
    pub h: usize,
    pub step: usize,
    pub px: Vec<u8>,
}

impl Grey {
    #[inline]
    fn at(&self, x: usize, y: usize) -> i32 {
        return self.px[y * self.w + x] as i32
    }

    /// Takes a picture of four bytes a pixel, blue first, whose rows are `stride` bytes apart.
    pub fn fill(&mut self, data: &[u8], stride: usize, w: usize, h: usize) {
        self.step = step_for(w, h);
        self.w = w / self.step;
        self.h = h / self.step;
        self.px.clear();
        self.px.reserve(self.w * self.h);
        for y in 0..self.h {
            let row = &data[y * self.step * stride..][..w * 4];
            self.px.extend(row.chunks_exact(4 * self.step).map(|p| p[0].max(p[1]).max(p[2])));
        }
    }
}

/// By how much a picture is scaled down: the short side stays near 500 pixels.
pub fn step_for(w: usize, h: usize) -> usize {
    return ((w.min(h) as f32 / 500.0).round() as usize).max(1)
}

#[derive(Clone, Debug)]
pub struct Note {
    pub id: u64,
    /// Pixels of the picture before it was scaled down.
    pub x: f32,
    pub y: f32,
    pub due: f64,
    pub lane: usize,
    /// A long note: when to let go. 0 for a short one.
    pub end: f64,
    pub sure: bool,
    pub done: bool,
    seen: Vec<(f64, f32)>,
}

/// When and where to press.
#[derive(Clone, Copy, Debug)]
pub struct Due {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub due: f64,
}

#[derive(Clone, Copy)]
struct Edge {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    size: f32,
}

#[derive(Clone, Copy, Debug)]
struct Ring {
    x: f32,
    y: f32,
    r: f32,
    part: f32,
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    return if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

fn quantile(mut v: Vec<f32>, q: f32) -> f32 {
    if v.is_empty() {
        return 0.0
    }
    v.sort_by(|a, b| a.total_cmp(b));
    return v[((v.len() - 1) as f32 * q).round() as usize]
}

/// The straight line through the points: slope, and height at `points[0].0`.
fn line_fit(points: &[(f64, f32)]) -> (f64, f64) {
    let n = points.len() as f64;
    let t0 = points.first().map_or(0.0, |p| p.0);
    let mt = points.iter().map(|p| p.0 - t0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1 as f64).sum::<f64>() / n;
    let mut up = 0.0;
    let mut down = 0.0;
    for p in points {
        up += (p.0 - t0 - mt) * (p.1 as f64 - my);
        down += (p.0 - t0 - mt) * (p.0 - t0 - mt);
    }
    let slope = if down > 1e-12 { up / down } else { 0.0 };
    return (slope, my - slope * mt)
}

/// Points of the box (left, top, right, bottom) where the brightness jumps by more than `least`.
/// With `before`, only what differs from that picture by more than `by` counts (`only`), or comes
/// first when there are too many.
#[allow(clippy::too_many_arguments)]
fn edges(g: &Grey, area: (usize, usize, usize, usize), least: i32, most: usize, before: Option<&[u8]>, by: i32, only: bool, out: &mut Vec<Edge>) {
    out.clear();
    let (l, t, r, b) = (area.0.max(1), area.1.max(1), area.2.min(g.w - 1), area.3.min(g.h - 1));
    let floor = least * least;
    for y in t..b {
        let up = &g.px[(y - 1) * g.w..y * g.w];
        let here = &g.px[y * g.w..(y + 1) * g.w];
        let below = &g.px[(y + 1) * g.w..(y + 2) * g.w];
        for x in l..r {
            let gx = here[x + 1] as i32 - here[x - 1] as i32;
            let gy = below[x] as i32 - up[x] as i32;
            let s = gx * gx + gy * gy;
            if s <= floor {
                continue;
            }
            let mut bonus = 0.0;
            if let Some(old) = before {
                if (here[x] as i32 - old[y * g.w + x] as i32).abs() > by {
                    bonus = 1000.0;
                } else if only {
                    continue;
                }
            }
            let size = (s as f32).sqrt();
            out.push(Edge { x: x as f32, y: y as f32, dx: gx as f32 / size, dy: gy as f32 / size, size: size + bonus });
        }
    }
    if out.len() > most {
        out.select_nth_unstable_by(most, |a, b| b.size.total_cmp(&a.size));
        out.truncate(most);
    }
    for e in out.iter_mut() {
        if e.size >= 1000.0 {
            e.size -= 1000.0;
        }
    }
}

/// How much of a circle of a radius lies around every point, on a picture of half the size:
/// about 1 for a full, clean one.
#[derive(Default)]
struct Field {
    w: usize,
    h: usize,
    votes: Vec<u16>,
    rows: Vec<u16>,
    sum: Vec<f32>,
}

impl Field {
    fn clear(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.sum.clear();
        self.sum.resize(w * h, 0.0);
    }

    /// Adds the circles of radius `r` (in pixels of the full picture), at most `cap` for each point.
    fn add(&mut self, e: &[Edge], origin: (f32, f32), r: f32, cap: f32) {
        let (w, h) = (self.w, self.h);
        self.votes.clear();
        self.votes.resize(w * h, 0);
        for p in e {
            let (x, y) = ((p.x - origin.0) * 0.5 + 0.5, (p.y - origin.1) * 0.5 + 0.5);
            let (ox, oy) = (p.dx * r * 0.5, p.dy * r * 0.5);
            for (px, py) in [(x + ox, y + oy), (x - ox, y - oy)] {
                if px >= 0.0 && py >= 0.0 {
                    let (px, py) = (px as usize, py as usize);
                    if px < w && py < h {
                        self.votes[py * w + px] += 1;
                    }
                }
            }
        }
        // Each point takes its neighbours too: first along the rows, then down the columns.
        self.rows.clear();
        self.rows.extend_from_slice(&self.votes);
        for y in 0..h {
            let from = &self.votes[y * w..(y + 1) * w];
            let to = &mut self.rows[y * w..(y + 1) * w];
            for x in 1..w.saturating_sub(1) {
                to[x] = from[x - 1] + from[x] + from[x + 1];
            }
        }
        let scale = 1.0 / (TAU * r * 0.5);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let mut n = self.rows[i];
                if y > 0 && y + 1 < h {
                    n += self.rows[i - w] + self.rows[i + w];
                }
                if n > 0 {
                    self.sum[i] += (n as f32 * scale).min(cap);
                }
            }
        }
    }

    /// The highest places (in pixels of this field), none nearer to a higher one than `apart`.
    fn peaks(&self, least: f32, apart: f32, most: usize) -> Vec<(f32, f32)> {
        let mut at: Vec<(f32, usize)> = self.sum.iter().enumerate().filter(|(_, v)| **v > least).map(|(i, v)| (*v, i)).collect();
        if at.len() > 4000 {
            at.select_nth_unstable_by(4000, |a, b| b.0.total_cmp(&a.0));
            at.truncate(4000);
        }
        at.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let mut tops: Vec<(usize, usize)> = Vec::new();
        for (_, i) in at {
            let (x, y) = (i % self.w, i / self.w);
            let near = tops.iter().any(|p| {
                let (dx, dy) = (p.0 as f32 - x as f32, p.1 as f32 - y as f32);
                dx * dx + dy * dy < apart * apart
            });
            if !near {
                tops.push((x, y));
                if tops.len() >= most {
                    break;
                }
            }
        }
        return tops
            .into_iter()
            .map(|(x, y)| {
                let (mut sx, mut sy, mut all) = (0.0, 0.0, 0.0);
                for v in y.saturating_sub(2)..(y + 3).min(self.h) {
                    for u in x.saturating_sub(2)..(x + 3).min(self.w) {
                        let weight = self.sum[v * self.w + u];
                        if weight > least {
                            sx += u as f32 * weight;
                            sy += v as f32 * weight;
                            all += weight;
                        }
                    }
                }
                (sx / all, sy / all)
            })
            .collect()
    }
}

/// Solves size + dx cos + dy sin = far for the points in use.
fn circle_fit(points: &[(usize, f32)], turn: &[(f32, f32)]) -> Option<[f32; 3]> {
    let mut m = [[0f64; 4]; 3];
    for &(a, far) in points {
        let row = [1.0, turn[a].0 as f64, turn[a].1 as f64];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += row[i] * row[j];
            }
            m[i][3] += row[i] * far as f64;
        }
    }
    for i in 0..3 {
        let pivot = (i..3).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs())).unwrap_or(i);
        m.swap(i, pivot);
        if m[i][i].abs() < 1e-6 {
            return None
        }
        for j in 0..3 {
            if j != i {
                let k = m[j][i] / m[i][i];
                for c in i..4 {
                    m[j][c] -= k * m[i][c];
                }
            }
        }
    }
    return Some([(m[0][3] / m[0][0]) as f32, (m[1][3] / m[1][1]) as f32, (m[2][3] / m[2][2]) as f32])
}

/// Room that `around` works in, kept between calls.
#[derive(Default)]
struct Scan {
    turn: Vec<(f32, f32)>,
    p: Vec<i16>,
    ridge: Vec<i16>,
}

impl Scan {
    /// Thin circles around a point, `count` radii from `from` on: middle, radius and how much of
    /// the way round they can be seen. The middle may lie a few pixels beside the point.
    fn around(&mut self, g: &Grey, x: f32, y: f32, from: f32, count: usize, line: usize, least: i16) -> Vec<Ring> {
        let mut out = Vec::new();
        if count < 2 * line + 3 {
            return out
        }
        if self.turn.is_empty() {
            self.turn = (0..ANGLES).map(|a| (a as f32 / ANGLES as f32 * TAU)).map(|a| (a.cos(), a.sin())).collect();
        }
        self.p.clear();
        self.p.resize(ANGLES * count, -1);
        self.ridge.clear();
        self.ridge.resize(ANGLES * count, 0);
        let mut inside = vec![0u16; count];
        let mut seen = vec![0u16; count];
        let mut strength = vec![0f32; count];
        for a in 0..ANGLES {
            let (c, s) = self.turn[a];
            let row = &mut self.p[a * count..(a + 1) * count];
            for k in 0..count {
                let r = from + k as f32;
                let (px, py) = (x + c * r + 0.5, y + s * r + 0.5);
                if px >= 0.0 && py >= 0.0 {
                    let (px, py) = (px as usize, py as usize);
                    if px < g.w && py < g.h {
                        row[k] = g.px[py * g.w + px] as i16;
                        inside[k] += 1;
                    }
                }
            }
            let ridge = &mut self.ridge[a * count..(a + 1) * count];
            let mut last_hit = -9i32;
            let mut marked = 0usize;
            for k in line..count - line {
                if row[k] < 0 {
                    continue;
                }
                // Brighter than on both sides.
                let v = row[k] - row[k - line].max(row[k + line]).max(0);
                ridge[k] = v;
                if v > least {
                    strength[k] += v as f32;
                    last_hit = k as i32;
                    // A thin line may lie a pixel or two further in or out at some angles.
                    let (lo, hi) = (k.saturating_sub(2).max(marked), (k + 3).min(count));
                    for n in lo..hi {
                        seen[n] += 1;
                    }
                    marked = hi.max(marked);
                }
            }
            let _ = last_hit;
        }
        let mut left: Vec<f32> = (0..count)
            .map(|k| if inside[k] as f32 > 0.4 * ANGLES as f32 { (seen[k] as f32 / inside[k] as f32).min(1.0) } else { 0.0 })
            .collect();
        for _ in 0..5 {
            let score = |k: &usize| left[*k] * 1000.0 + (strength[*k] / ANGLES as f32).min(99.0);
            let Some(k) = (0..count).max_by(|a, b| score(a).total_cmp(&score(b))) else { break };
            if left[k] < 0.62 {
                break;
            }
            for v in left[k.saturating_sub(2 * line)..(k + 2 * line + 1).min(count)].iter_mut() {
                *v = 0.0;
            }
            let (lo, hi) = (k.saturating_sub(line + 1), (k + line + 2).min(count));
            let mut found: Vec<(usize, f32)> = Vec::with_capacity(ANGLES);
            for a in 0..ANGLES {
                let row = &self.ridge[a * count..(a + 1) * count];
                if row[lo..hi].iter().any(|v| *v > least) {
                    let (mut far, mut all) = (0.0, 0.0);
                    for n in lo..hi {
                        let weight = (row[n].max(0) as f32) * (row[n].max(0) as f32);
                        far += weight * (from + n as f32);
                        all += weight;
                    }
                    found.push((a, far / all));
                }
            }
            let mut fit = None;
            for _ in 0..2 {
                fit = circle_fit(&found, &self.turn);
                let Some(f) = fit else { break };
                let turn = &self.turn;
                found.retain(|(a, far)| (far - f[0] - f[1] * turn[*a].0 - f[2] * turn[*a].1).abs() < 1.5);
                if (found.len() as f32) < 0.35 * ANGLES as f32 {
                    fit = None;
                    break;
                }
            }
            if let Some(f) = fit {
                let part = found.len() as f32 / inside[k].max(1) as f32;
                if part > 0.55 {
                    out.push(Ring { x: x + f[1], y: y + f[2], r: f[0], part });
                }
            }
        }
        return out
    }
}

/// For every radius up to `most`: how strong an edge runs around there, if it runs most of the way.
fn outline(e: &[Edge], x: f32, y: f32, most: usize) -> Vec<f32> {
    let mut seen = vec![0f32; (most + 3) * ANGLES];
    for p in e {
        let (dx, dy) = (p.x - x, p.y - y);
        let far = (dx * dx + dy * dy).sqrt();
        if far >= most as f32 + 1.0 || (dx * p.dx + dy * p.dy).abs() <= 0.95 * far.max(1.0) {
            continue;
        }
        let turn = ((dy.atan2(dx) / TAU + 0.5) * ANGLES as f32) as usize % ANGLES;
        let cell = &mut seen[(far + 0.5) as usize * ANGLES + turn];
        *cell = cell.max(p.size);
    }
    return seen
        .chunks_exact(ANGLES)
        .map(|row| if row.iter().filter(|v| **v > 0.0).count() as f32 > 0.55 * ANGLES as f32 { row.iter().sum::<f32>() / ANGLES as f32 } else { 0.0 })
        .collect()
}

/// The largest radius with a peak of at least `part` of the highest one.
fn outer(line: &[f32], part: f32) -> Option<f32> {
    let top = line.iter().fold(0f32, |a, b| a.max(*b));
    return (1..line.len().saturating_sub(1)).rev().find(|&k| line[k] >= line[k - 1] && line[k] >= line[k + 1] && line[k] > part * top).map(|k| k as f32)
}

/// The speed of a ring that gets smaller all the time, and one moment with its size then.
fn closing(rings: &[(f64, f32)]) -> Option<(f64, f64, f64)> {
    if rings.len() < 7 {
        return None
    }
    let last = rings.iter().map(|r| r.0).fold(f64::MIN, f64::max);
    let mut best: (usize, f64, usize) = (0, 0.0, 0);
    let mut tried = 0;
    'pairs: for i in 0..rings.len() {
        for j in i + 1..rings.len() {
            let gone = rings[j].0 - rings[i].0;
            if gone <= 0.07 {
                continue;
            }
            let speed = (rings[i].1 - rings[j].1) as f64 / gone;
            if speed <= 15.0 {
                continue;
            }
            tried += 1;
            if tried > 3000 {
                break 'pairs;
            }
            let count = rings.iter().filter(|r| (r.1 as f64 - (rings[i].1 as f64 - speed * (r.0 - rings[i].0))).abs() < 1.6).count();
            if count > best.0 {
                best = (count, speed, i);
            }
        }
    }
    if best.0 < 7 {
        return None
    }
    let start = rings[best.2];
    let mine: Vec<(f64, f32)> = rings.iter().copied().filter(|r| (r.1 as f64 - (start.1 as f64 - best.1 * (r.0 - start.0))).abs() < 1.6).collect();
    let times = |list: &[(f64, f32)], from: f64| {
        let mut n = 0;
        let mut was = f64::MIN;
        for r in list {
            if r.0 >= from && r.0 != was {
                n += 1;
                was = r.0;
            }
        }
        n
    };
    let (first, end) = (mine[0].0, mine[mine.len() - 1].0);
    // A real ring is there in nearly every frame, up to now.
    let own = times(&mine, first);
    if own < 7 || end - first < 0.09 || end < last - 0.05 || (own as f32) < 0.7 * times(rings, first) as f32 {
        return None
    }
    let (slope, at_first) = line_fit(&mine);
    let small = mine.iter().fold(f32::MAX, |a, r| a.min(r.1));
    let large = mine.iter().fold(0f32, |a, r| a.max(r.1));
    if slope > -15.0 || large < 1.12 * small {
        return None
    }
    return Some((-slope, last, at_first + slope * (last - first)))
}

/// Before the size is known: a place, and what was seen around it.
struct Place {
    x: f32,
    y: f32,
    seen: u32,
    last: f64,
    rings: Vec<(f64, f32)>,
    still: VecDeque<Vec<f32>>,
}

/// Feed it frames, and it keeps the list of notes that are coming.
#[derive(Default)]
pub struct Rings {
    /// Of a circle, in pixels of the small picture; 0 until the first note has shown it.
    pub radius: f32,
    /// How fast a ring closes, in the same pixels a second.
    pub speed: f64,
    /// Something to spin: where, and until when.
    pub spin: Option<(f32, f32, f64)>,
    notes: Vec<Note>,
    next: u64,
    step: f32,
    trail: Vec<Place>,
    sizes: Vec<f64>,
    speeds: Vec<f64>,
    wheel: Vec<(f64, f32)>,
    path: Vec<(f64, f32, f32)>,
    fresh: f64,
    old: VecDeque<(f64, Vec<u8>)>,
    spare: Vec<Vec<u8>>,
    turn: usize,
    patience: f64,
    edges: Vec<Edge>,
    field: Field,
    scan: Scan,
}

/// The ring is looked for up to so many radii away.
const FAR: f32 = 4.4;

impl Rings {
    /// The size and speed of an earlier run: the first note need not teach them again.
    pub fn new(known: Option<(f32, f64)>) -> Self {
        let (radius, speed) = known.unwrap_or((0.0, 0.0));
        return Self { radius, speed, patience: if speed > 0.0 { 6.0 } else { 1.5 }, ..Default::default() }
    }

    pub fn coming(&self) -> Vec<Note> {
        let mut out: Vec<Note> = self.notes.iter().filter(|n| n.sure && !n.done).cloned().collect();
        out.sort_by(|a, b| a.due.total_cmp(&b.due));
        return out
    }

    /// The note to press next.
    pub fn next(&self) -> Option<Due> {
        return self.notes.iter().filter(|n| n.sure && !n.done).min_by(|a, b| a.due.total_cmp(&b.due)).map(|n| Due { id: n.id, x: n.x, y: n.y, due: n.due })
    }

    /// Lets a note go by that can no longer be hit.
    pub fn skip(&mut self, id: u64) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.done = true;
        }
    }

    /// Where the slider being followed began; None while none is.
    pub fn began(&self) -> Option<(f32, f32)> {
        return self.path.first().map(|p| (p.1 * self.step, p.2 * self.step))
    }

    pub fn leave_slider(&mut self) {
        self.path.clear();
    }

    /// The size of a circle in pixels of the full picture.
    pub fn size(&self) -> f32 {
        return self.radius * self.step
    }

    /// True once size and speed rest on several notes and are worth keeping for the next try.
    pub fn settled(&self) -> bool {
        return self.speed > 0.0 && self.sizes.len() >= 5
    }

    /// The note was pressed. If it is a slider, a ball now runs away from it.
    pub fn pressed(&mut self, id: u64, t: f64) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.done = true;
            self.path = vec![(t, n.x / self.step, n.y / self.step)];
        }
    }

    pub fn feed(&mut self, t: f64, g: &Grey) {
        self.step = g.step as f32;
        let life = if self.speed > 0.0 { (3.2 * self.radius as f64 / self.speed).min(2.0) } else { 1.0 };
        while self.old.len() > 1 && (self.old[1].0 <= t - life || self.old[0].1.len() != g.px.len()) {
            if let Some(gone) = self.old.pop_front() {
                self.spare.push(gone.1);
            }
        }
        if self.old.front().is_some_and(|f| f.1.len() != g.px.len()) {
            self.old.clear();
        }
        let before = self.old.pop_front();
        self.find_wheel(t, g);
        let past = before.as_ref().map(|b| b.1.as_slice());
        if self.speed > 0.0 {
            self.watch(t, g, past);
            if self.notes.iter().any(|n| n.sure && !n.done) {
                self.fresh = t;
            } else if t - self.fresh > self.patience && self.sizes.len() < 5 {
                // Nothing came of it: perhaps that was no note.
                self.speed = 0.0;
                self.trail.clear();
                self.patience = 1.5;
            }
        } else {
            self.fresh = t;
            if past.is_some() {
                self.learn(t, g, past);
            }
        }
        if let Some(b) = before {
            self.old.push_front(b);
        }
        if self.old.back().is_none_or(|f| t - f.0 > 0.05) {
            let mut copy = self.spare.pop().unwrap_or_default();
            copy.clear();
            copy.extend_from_slice(&g.px);
            self.old.push_back((t, copy));
        }
        self.notes.retain(|n| n.due > t - 0.5 && (n.sure || n.seen[n.seen.len() - 1].0 > t - 0.25));
    }

    /// A large ring that closes in on the middle of the picture, where no note is.
    fn find_wheel(&mut self, t: f64, g: &Grey) {
        let unit = g.w.min(g.h) as f32;
        let mut best: Option<Ring> = None;
        // Its line is as thick as the picture is large.
        let line = ((unit / 110.0).round() as usize).max(3);
        for down in [0.0, 0.016] {
            let (x, y) = (g.w as f32 / 2.0, g.h as f32 / 2.0 + down * unit);
            let step = self.step;
            if self.notes.iter().any(|n| n.sure && (n.x / step - x).hypot(n.y / step - y) < 0.06 * unit) {
                self.wheel.clear();
                return
            }
            for ring in self.scan.around(g, x, y, unit * 0.12, (unit * 0.36) as usize, line, 6) {
                if best.is_none_or(|b| ring.part > b.part) {
                    best = Some(ring);
                }
                self.wheel.push((t, ring.r));
            }
        }
        self.wheel.retain(|w| w.0 > t - 0.7);
        let Some(best) = best else { return };
        let Some((speed, _, size)) = closing(&self.wheel) else { return };
        // The ring of a note is quicker, and it is not seen from so far out.
        let widest = self.wheel.iter().fold(0f32, |a, w| a.max(w.1));
        if self.wheel.len() >= 10 && widest > 0.2 * unit && (self.speed == 0.0 || speed < 0.75 * self.speed || size > (FAR * self.radius) as f64) {
            self.spin = Some((best.x * self.step, best.y * self.step, t + (size / speed * 0.95).max(0.2)));
        }
    }

    /// Where the ball of the pressed slider is in the newest frame. None while nothing moves there.
    pub fn ball(&mut self, t: f64, g: &Grey) -> Option<(f32, f32)> {
        let &(t0, x0, y0) = self.path.last()?;
        let before = self.old.iter().rev().find(|f| t - f.0 > 0.03)?;
        let r = self.radius;
        if r <= 0.0 || before.1.len() != g.px.len() {
            return None
        }
        let (vx, vy) = self.pace();
        let ahead = (t - t0).min(0.12) as f32;
        let (x, y) = (x0 + vx / self.step * ahead, y0 + vy / self.step * ahead);
        let reach = r * 3.2;
        let (l, u) = ((x - reach).max(0.0) as usize, (y - reach).max(0.0) as usize);
        let (right, down) = (((x + reach).max(0.0) as usize).min(g.w), ((y + reach).max(0.0) as usize).min(g.h));
        if right < l + r as usize || down < u + r as usize {
            return None
        }
        edges(g, (l, u, right, down), 12, 6000, Some(&before.1), 10, true, &mut self.edges);
        if self.edges.len() < 25 {
            return None
        }
        // Ball and ring around it have one middle, whatever their sizes are.
        self.field.clear((right - l) / 2 + 1, (down - u) / 2 + 1);
        for k in [0.65, 0.8, 0.9, 1.0, 1.3, 1.6, 2.0, 2.4] {
            self.field.add(&self.edges, (l as f32, u as f32), r * k, 0.6);
        }
        let w = self.field.w;
        let mut top = 0f32;
        for (i, v) in self.field.sum.iter_mut().enumerate() {
            let far = ((2 * (i % w) + l) as f32 - x).hypot((2 * (i / w) + u) as f32 - y);
            *v *= (1.25 - far / (1.7 * r)).clamp(0.0, 1.0);
            top = top.max(*v);
        }
        if top < 0.45 {
            return None
        }
        let (px, py) = *self.field.peaks(top * 0.999, r, 1).first()?;
        let (x, y) = (2.0 * px + l as f32, 2.0 * py + u as f32);
        self.path.push((t, x, y));
        return Some((x * self.step, y * self.step))
    }

    /// How fast the ball moves now, in pixels of the full picture a second.
    pub fn pace(&self) -> (f32, f32) {
        let late = &self.path[self.path.len().saturating_sub(5)..];
        if late.len() < 3 || late[late.len() - 1].0 - late[0].0 < 0.03 {
            return (0.0, 0.0)
        }
        let xs: Vec<(f64, f32)> = late.iter().map(|p| (p.0, p.1)).collect();
        let ys: Vec<(f64, f32)> = late.iter().map(|p| (p.0, p.2)).collect();
        return (line_fit(&xs).0 as f32 * self.step, line_fit(&ys).0 as f32 * self.step)
    }

    fn watch(&mut self, t: f64, g: &Grey, past: Option<&[u8]>) {
        let r = self.radius;
        let step = self.step;
        edges(g, (0, 0, g.w, g.h), 9, 30_000, past, 5, false, &mut self.edges);
        // The rim of a circle has several edges; half the size is enough to find the place.
        self.field.clear(g.w / 2 + 1, g.h / 2 + 1);
        for k in [0.88, 0.94, 1.0] {
            self.field.add(&self.edges, (0.0, 0.0), r * k, f32::MAX);
        }
        let mut places: Vec<(f32, f32)> = self.field.peaks(1.0, r * 0.15, 16).into_iter().map(|p| (2.0 * p.0, 2.0 * p.1)).collect();
        // A circle under a slider or another circle is not always found again.
        for n in self.notes.iter().filter(|n| !n.done && n.due > t) {
            let (x, y) = (n.x / step, n.y / step);
            if !places.iter().any(|p| (p.0 - x).hypot(p.1 - y) < 0.3 * r) {
                places.push((x, y));
            }
        }
        // Notes on one heap: each lies a tenth of its size beside the one before.
        for n in self.coming().iter().take(4) {
            for k in [-0.1, 0.1] {
                places.push((n.x / step + k * r, n.y / step + k * r));
            }
        }
        let line = ((r * 0.09).round() as usize).max(2);
        let count = (r * (FAR - 1.0)) as usize + 2 * line;
        let mut rings: Vec<Ring> = Vec::new();
        for (x, y) in places {
            for ring in self.scan.around(g, x, y, r, count, line, 4) {
                let known = rings.iter().any(|o| (ring.x - o.x).abs() < 2.0 && (ring.y - o.y).abs() < 2.0 && (ring.r - o.r).abs() < 2.0);
                if ring.r > r * 1.12 && !known {
                    rings.push(ring);
                }
            }
        }
        for ring in rings {
            self.add(t, ring.x * step, ring.y * step, ring.r);
        }
        self.refine(t);
    }

    /// The first note gives only a rough size and speed. Every later one makes them better.
    fn refine(&mut self, t: f64) {
        let life = 3.0 * self.radius as f64 / self.speed;
        for n in self.coming().iter().take(3) {
            if n.due - t > 0.3 * life && self.sizes.len() < 40 {
                // Its ring is still far away from the circle.
                let mut line = outline(&self.edges, n.x / self.step, n.y / self.step, (self.radius * 1.3) as usize);
                for v in line.iter_mut().take((self.radius * 0.7) as usize) {
                    *v = 0.0;
                }
                if line.iter().any(|v| *v > 12.0) {
                    if let Some(top) = outer(&line, 0.5) {
                        self.sizes.push(top as f64);
                    }
                }
            }
            let seen = &n.seen;
            if seen.len() >= 10 && seen.len() % 5 == 0 && seen[seen.len() - 1].0 - seen[0].0 > 0.3 * life && self.speeds.len() < 40 {
                let (m, c) = line_fit(seen);
                let clean = seen.iter().all(|s| (s.1 as f64 - c - m * (s.0 - seen[0].0)).abs() < 2.0);
                if clean && (-m / self.speed - 1.0).abs() < 0.2 {
                    self.speeds.push(-m);
                }
            }
        }
        if self.sizes.len() >= 5 {
            self.radius = median(self.sizes.clone()) as f32;
        }
        if self.speeds.len() >= 2 {
            self.speed = median(self.speeds.clone());
        }
        let (radius, speed) = (self.radius, self.speed);
        for n in self.notes.iter_mut() {
            n.due = due_of(&n.seen, radius, speed);
        }
    }

    fn add(&mut self, t: f64, x: f32, y: f32, size: f32) {
        let reach = 0.4 * self.radius * self.step;
        let due = t + (size - self.radius) as f64 / self.speed;
        let (radius, speed) = (self.radius, self.speed);
        let same = self
            .notes
            .iter_mut()
            .filter(|n| (n.x - x).hypot(n.y - y) < reach && (n.due - due).abs() < 0.045)
            .min_by(|a, b| (a.due - due).abs().total_cmp(&(b.due - due).abs()));
        let Some(n) = same else {
            self.next += 1;
            self.notes.push(Note { id: self.next, x, y, due, lane: 0, end: 0.0, sure: false, done: false, seen: vec![(t, size)] });
            return
        };
        if n.seen[n.seen.len() - 1].0 == t {
            return
        }
        n.seen.push((t, size));
        let k = n.seen.len().min(20) as f32;
        n.x += (x - n.x) / k;
        n.y += (y - n.y) / k;
        n.due = due_of(&n.seen, radius, speed);
        if !n.sure && n.seen.len() >= 4 && t - n.seen[0].0 > 0.04 {
            // A circle that stands still would be due later with every frame. This one must
            // close in about as fast as the others.
            let slope = -line_fit(&n.seen).0;
            n.sure = n.due - n.seen[0].0 > 0.9 * radius as f64 / speed && (slope / speed - 1.0).abs() < 0.35;
        }
    }

    /// Finds a circle that stays as it is, with a ring around it that closes in steadily.
    fn learn(&mut self, t: f64, g: &Grey, past: Option<&[u8]>) {
        edges(g, (0, 0, g.w, g.h), 9, 16_000, past, 5, true, &mut self.edges);
        if self.edges.len() < 60 {
            return
        }
        let high = g.w.min(g.h) as f32;
        // A third of the sizes in every frame: a circle stays for many frames.
        self.turn = (self.turn + 1) % 3;
        for n in (self.turn..12).step_by(3) {
            let r = high * 0.035 * (0.13f32 / 0.035).powf(n as f32 / 11.0);
            self.field.clear(g.w / 2 + 1, g.h / 2 + 1);
            self.field.add(&self.edges, (0.0, 0.0), r, f32::MAX);
            for (x, y) in self.field.peaks(0.8, r / 2.0, 6) {
                let (x, y) = (2.0 * x, 2.0 * y);
                match self.trail.iter_mut().find(|p| (p.x - x).hypot(p.y - y) < 5.0) {
                    Some(p) => {
                        p.seen += u32::from(p.last != t);
                        p.last = t;
                    }
                    None => self.trail.push(Place { x, y, seen: 1, last: t, rings: Vec::new(), still: VecDeque::new() }),
                }
            }
        }
        self.trail.retain(|p| p.last > t - 0.2);
        self.trail.sort_by(|a, b| b.seen.cmp(&a.seen));
        let from = high * 0.03;
        let most = (high * 0.15) as usize;
        let mut near = Vec::new();
        for i in 0..self.trail.len().min(10) {
            let p = &mut self.trail[i];
            let rings = self.scan.around(g, p.x, p.y, from, (high * 0.42) as usize, 3, 4);
            if let Some(first) = rings.first().filter(|_| p.seen < 6) {
                // The middle of the ring is the exact middle of the circle.
                p.x = first.x;
                p.y = first.y;
            }
            p.rings.retain(|r| r.0 > t - 1.2);
            p.rings.extend(rings.iter().map(|r| (t, r.r)));
            let area = (
                (p.x as usize).saturating_sub(most + 3),
                (p.y as usize).saturating_sub(most + 3),
                (p.x.max(0.0) as usize + most + 4).min(g.w),
                (p.y.max(0.0) as usize + most + 4).min(g.h),
            );
            edges(g, area, 9, 30_000, None, 0, false, &mut near);
            p.still.push_back(outline(&near, p.x, p.y, most));
            if p.still.len() > 10 {
                p.still.pop_front();
            }
            let Some((speed, at, size)) = closing(&p.rings) else { continue };
            if p.still.len() < 5 {
                continue;
            }
            // The closing ring is somewhere else in every frame; what stays is the circle.
            let late: Vec<&Vec<f32>> = p.still.iter().rev().take(7).collect();
            let stays: Vec<f32> = (0..late[0].len())
                .map(|k| if (k as f32) < from || k as f64 >= size * 0.95 { 0.0 } else { quantile(late.iter().map(|l| l[k]).collect(), 0.25) })
                .collect();
            if !stays.iter().any(|v| *v >= 8.0) {
                continue;
            }
            // The outer edge, not that of the number or the rim inside.
            let Some(r) = outer(&stays, 0.65) else { continue };
            let widest = p.rings.iter().fold(0f32, |a, x| a.max(x.1));
            let life = 3.0 * r as f64 / speed;
            if !(0.25..2.1).contains(&life) || widest < 1.6 * r || size - (r as f64) < 0.6 * r as f64 {
                continue;
            }
            self.radius = r;
            self.speed = speed;
            let (x, y) = (p.x * self.step, p.y * self.step);
            let seen: Vec<(f64, f32)> =
                p.rings.iter().copied().filter(|x| (x.1 as f64 - (size + speed * (at - x.0))).abs() < 0.08 * r as f64).collect();
            for (when, ring) in seen {
                self.add(when, x, y, ring);
            }
            self.trail.clear();
            return
        }
    }
}

fn due_of(seen: &[(f64, f32)], radius: f32, speed: f64) -> f64 {
    return median(seen[seen.len().saturating_sub(12)..].iter().map(|s| s.0 + (s.1 - radius) as f64 / speed).collect())
}

/// A patch that differs from the ground: its box, in pixels of the small picture.
#[derive(Clone, Copy)]
struct Patch {
    x: f32,
    w: f32,
    h: f32,
    bottom: f32,
}

/// Connected cells of a mask: box (left, top, right, bottom) and how many cells.
pub fn patches(mask: &mut [bool], w: usize, h: usize) -> Vec<((usize, usize, usize, usize), usize)> {
    let mut out = Vec::new();
    let mut todo: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if !mask[start] {
            continue;
        }
        mask[start] = false;
        todo.push(start);
        let mut area = (w, h, 0, 0);
        let mut count = 0;
        while let Some(i) = todo.pop() {
            let (x, y) = (i % w, i / w);
            count += 1;
            area = (area.0.min(x), area.1.min(y), area.2.max(x + 1), area.3.max(y + 1));
            let mut visit = |j: usize| {
                if mask[j] {
                    mask[j] = false;
                    todo.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < w {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - w);
            }
            if y + 1 < h {
                visit(i + w);
            }
        }
        out.push((area, count));
    }
    return out
}

/// Notes that slide down side by side. It learns where the columns are, how fast the notes
/// come, and where the line is.
pub struct Lanes {
    count: usize,
    step: f32,
    speed: f64,
    line: f32,
    reach: f32,
    tall: f32,
    columns: Vec<(f32, f32)>,
    notes: Vec<Note>,
    next: u64,
    ground: Vec<u8>,
    wide: usize,
    old: VecDeque<(f64, Vec<u8>)>,
    boxes: (f64, Vec<Patch>),
    moves: Vec<(f32, f32, f32, f64)>,
    speeds: Vec<(f64, f64)>,
    painted: f64,
}

impl Lanes {
    pub fn new(count: usize) -> Self {
        return Self {
            count,
            step: 1.0,
            speed: 0.0,
            line: 0.0,
            reach: 0.0,
            tall: 0.0,
            columns: Vec::new(),
            notes: Vec::new(),
            next: 0,
            ground: Vec::new(),
            wide: 0,
            old: VecDeque::new(),
            boxes: (0.0, Vec::new()),
            moves: Vec::new(),
            speeds: Vec::new(),
            painted: 0.0,
        }
    }

    pub fn coming(&self) -> Vec<Note> {
        let mut out: Vec<Note> = self.notes.iter().filter(|n| n.sure && !n.done).cloned().collect();
        out.sort_by(|a, b| a.due.total_cmp(&b.due));
        return out
    }

    pub fn pressed(&mut self, id: u64) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.done = true;
        }
    }

    /// When the held note `id` ends, as far as it is known now.
    pub fn end_of(&self, id: u64) -> Option<f64> {
        return self.notes.iter().find(|n| n.id == id && n.end > 0.0).map(|n| n.end)
    }

    pub fn feed(&mut self, t: f64, g: &Grey) {
        self.step = g.step as f32;
        if self.wide != g.w || (!self.ground.is_empty() && self.ground.len() != g.px.len()) {
            let count = self.count;
            *self = Lanes::new(count);
            self.step = g.step as f32;
            self.wide = g.w;
        }
        if self.speed > 0.0 {
            self.watch(t, g);
        } else {
            self.learn(t, g);
        }
        self.notes.retain(|n| n.due.max(n.end) > t - 0.3 && (n.sure || n.seen[n.seen.len() - 1].0 > t - 0.2));
    }

    fn learn(&mut self, t: f64, g: &Grey) {
        if self.old.back().is_none_or(|f| t - f.0 > 0.09) {
            self.old.push_back((t, g.px.clone()));
            if self.old.len() > 24 {
                self.old.pop_front();
            }
        }
        if self.old.len() < 8 {
            return
        }
        if self.ground.is_empty() || t - self.painted > 0.8 {
            // What is there most of the time is the ground.
            self.painted = t;
            let frames: Vec<&Vec<u8>> = self.old.iter().rev().step_by(2).map(|f| &f.1).collect();
            let mut cell = vec![0u8; frames.len()];
            self.ground = (0..g.px.len())
                .map(|i| {
                    for (k, f) in frames.iter().enumerate() {
                        cell[k] = f[i];
                    }
                    cell.sort_unstable();
                    cell[cell.len() / 2]
                })
                .collect();
        }
        // On a fast screen the notes move by less than a pixel from frame to frame.
        if t - self.boxes.0 < 0.014 {
            return
        }
        let (hw, hh) = (g.w / 2, g.h / 2);
        let mut mask: Vec<bool> = (0..hw * hh)
            .map(|i| {
                let j = (i / hw) * 2 * g.w + (i % hw) * 2;
                (g.px[j] as i32 - self.ground[j] as i32).abs() > 24
            })
            .collect();
        let mut now = Vec::new();
        for ((l, u, r, b), cells) in patches(&mut mask, hw, hh) {
            let (w, h) = (2.0 * (r - l) as f32, 2.0 * (b - u) as f32);
            let wide = g.w as f32;
            if 0.015 * wide < w && w < 0.3 * wide && h > 5.0 && 4.0 * cells as f32 > 0.4 * w * h && u > 0 && 2 * b + 2 < g.h {
                now.push(Patch { x: (l + r) as f32, w, h, bottom: 2.0 * b as f32 });
            }
        }
        let gone = t - self.boxes.0;
        for p in &now {
            for q in &self.boxes.1 {
                let down = p.bottom - q.bottom;
                if (p.x - q.x).abs() <= 4.0 && (p.w - q.w).abs() <= 6.0 && (p.h - q.h).abs() <= 6.0 && down > 1.0 && down < 0.12 * g.h as f32 {
                    self.moves.push((p.x, p.w, p.h, down as f64 / gone));
                }
            }
        }
        self.boxes = (t, now);
        let extra = self.moves.len().saturating_sub(400);
        self.moves.drain(..extra);
        if self.moves.len() < 6 * self.count {
            return
        }
        let speed = median(self.moves.iter().map(|m| m.3).collect());
        let kept: Vec<(f32, f32, f32, f64)> = self.moves.iter().copied().filter(|m| (m.3 / speed - 1.0).abs() < 0.35).collect();
        let width = quantile(kept.iter().map(|m| m.1).collect(), 0.5);
        let mut xs: Vec<f32> = kept.iter().filter(|m| (m.1 - width).abs() < 0.3 * width).map(|m| m.0).collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        let mut groups: Vec<Vec<f32>> = Vec::new();
        for x in xs {
            match groups.last_mut() {
                Some(last) if x - last[last.len() - 1] <= 0.4 * width => last.push(x),
                _ => groups.push(vec![x]),
            }
        }
        groups.retain(|c| c.len() >= 3);
        if groups.len() != self.count {
            return
        }
        self.columns = groups.into_iter().map(|c| (quantile(c, 0.5), width)).collect();
        self.tall = quantile(kept.iter().map(|m| m.2).collect(), 0.3);
        if let Some((line, reach)) = self.find_line(g.h) {
            self.reach = reach;
            self.line = line;
            self.speed = speed;
        }
    }

    /// The brightness of a row of the ground inside a column.
    fn row_mean(px: &[u8], wide: usize, x: f32, half: f32, y: usize) -> f32 {
        let (l, r) = ((x - half).max(0.0) as usize, ((x + half) as usize + 1).min(wide));
        return px[y * wide + l..y * wide + r].iter().map(|v| *v as f32).sum::<f32>() / (r - l).max(1) as f32
    }

    /// A row, or a band of keys, that crosses every column in the lower part of the ground, and
    /// how far a note is past it when due: onto a line it falls with its lower edge, onto a band
    /// of keys with its middle.
    fn find_line(&self, high: usize) -> Option<(f32, f32)> {
        let mut across = vec![f32::MAX; high];
        for &(x, w) in &self.columns {
            let rows: Vec<f32> = (0..high).map(|y| Self::row_mean(&self.ground, self.wide, x, 0.3 * w, y)).collect();
            for y in 0..high {
                let jump = if y >= 2 && y + 2 < high { (rows[y + 2] - rows[y - 2]).abs() } else { 0.0 };
                across[y] = across[y].min(jump);
            }
        }
        for (y, v) in across.iter_mut().enumerate() {
            if y < (0.45 * high as f32) as usize || y >= (0.985 * high as f32) as usize {
                *v = 0.0;
            }
        }
        let top = across.iter().fold(0f32, |a, b| a.max(*b));
        if top < 8.0 {
            return None
        }
        let first = across.iter().position(|v| *v > 0.5 * top)?;
        // The upper edge; its lower edge follows when it is a band of keys.
        let end = (first + (2.5 * self.tall).max(12.0) as usize).min(high);
        let last = (first..end).rev().find(|y| across[*y] > 0.5 * top)?;
        // A jump is seen from two rows away on both sides.
        if (last - first) as f32 - 4.0 < 0.35 * self.tall {
            return Some((first as f32 + 2.0, 0.0))
        }
        return Some(((first + last) as f32 / 2.0, self.tall / 2.0))
    }

    fn watch(&mut self, t: f64, g: &Grey) {
        let cut = (self.line - 0.3 * self.tall) as usize;
        for lane in 0..self.columns.len() {
            let (x, w) = self.columns[lane];
            let (l, r) = ((x - 0.25 * w).max(0.0) as usize, ((x + 0.25 * w) as usize + 1).min(g.w));
            let mut top: Option<usize> = None;
            for y in 0..=cut.min(g.h) {
                let there = y < cut.min(g.h) && {
                    let row = y * g.w;
                    let off: i32 = (row + l..row + r).map(|i| (g.px[i] as i32 - self.ground[i] as i32).abs()).sum();
                    off > 18 * (r - l) as i32
                };
                match (there, top) {
                    (true, None) => top = Some(y),
                    (false, Some(from)) => {
                        top = None;
                        if (y - from) as f32 >= 0.4 * self.tall {
                            self.add(t, lane, x, from as f32, if y >= cut { None } else { Some(y as f32) });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn add(&mut self, t: f64, lane: usize, x: f32, top: f32, bottom: Option<f32>) {
        let end = t + (self.line - top - self.reach) as f64 / self.speed;
        let Some(bottom) = bottom else {
            // A long note that is held now: only its upper end still tells something.
            for n in self.notes.iter_mut().filter(|n| n.lane == lane && n.end > 0.0) {
                if (n.end - end > 3.0 || (n.end - end).abs() < 0.15) && top > 0.0 {
                    n.end = end;
                }
            }
            return
        };
        // The same note as in the frame before is where its speed has brought it since.
        let (speed, line, tall, reach) = (self.speed, self.line, self.tall, self.reach);
        let far = |n: &Note| {
            let (when, at) = n.seen[n.seen.len() - 1];
            (at as f64 + speed * (t - when) - bottom as f64).abs()
        };
        let same = self
            .notes
            .iter_mut()
            .filter(|n| n.lane == lane && t - n.seen[n.seen.len() - 1].0 < 0.2)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .filter(|n| far(n) < (0.8 * tall as f64).max(0.025 * speed));
        let n = match same {
            Some(n) => {
                if n.seen[n.seen.len() - 1].0 == t {
                    return
                }
                n.seen.push((t, bottom));
                n
            }
            None => {
                self.next += 1;
                self.notes.push(Note { id: self.next, x: x * self.step, y: line * self.step, due: 0.0, lane, end: 0.0, sure: false, done: false, seen: vec![(t, bottom)] });
                let last = self.notes.len() - 1;
                &mut self.notes[last]
            }
        };
        if n.seen.len() >= 3 && t - n.seen[0].0 > 0.02 {
            let slope = line_fit(&n.seen).0;
            n.sure = n.sure || (slope / speed - 1.0).abs() < 0.35;
            let long = t - n.seen[0].0;
            if n.seen.len() % 10 == 0 && long > 0.12 && (slope / speed - 1.0).abs() < 0.35 {
                self.speeds.push((long, slope));
                self.speeds.sort_by(|a, b| b.0.total_cmp(&a.0));
                self.speeds.truncate(9);
                self.speed = median(self.speeds.iter().map(|s| s.1).collect());
            }
        }
        let speed = self.speed;
        n.due = median(n.seen[n.seen.len().saturating_sub(12)..].iter().map(|s| s.0 + (line - s.1 + reach) as f64 / speed).collect());
        if bottom - top > 1.8 * tall {
            // Its upper end may not be on the screen yet.
            n.end = if top > 0.0 { end } else { end + 5.0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super:: {*};

    struct Random(u64);
    impl Random {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            return ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
        }
    }

    fn disc(g: &mut Grey, x: f32, y: f32, from: f32, to: f32, v: u8) {
        let reach = to + 1.5;
        for py in (y - reach).max(0.0) as usize..((y + reach).max(0.0) as usize).min(g.h) {
            for px in (x - reach).max(0.0) as usize..((x + reach).max(0.0) as usize).min(g.w) {
                let d = (px as f32 - x).hypot(py as f32 - y);
                let cover = ((to + 0.5 - d).min(d - from + 0.5)).clamp(0.0, 1.0);
                let i = py * g.w + px;
                g.px[i] = (g.px[i] as f32 * (1.0 - cover) + v as f32 * cover) as u8;
            }
        }
    }

    fn scenery(w: usize, h: usize, rnd: &mut Random) -> Grey {
        let mut g = Grey { w, h, step: 2, px: (0..w * h).map(|i| 25 + ((i % w) as f32 / 31.0).sin().abs() as u8 * 20 + ((i / w) / 40 % 3) as u8 * 9).collect() };
        for _ in 0..14 {
            let (x, y, r) = (rnd.next() * w as f32, rnd.next() * h as f32, 20.0 + rnd.next() * 60.0);
            disc(&mut g, x, y, 0.0, r, 40 + (rnd.next() * 45.0) as u8);
        }
        return g
    }

    /// Plays a random map drawn frame by frame. Returns notes, hits, mean and worst error (ms),
    /// and the milliseconds a frame took.
    fn play_rings(seed: u64, ring: f64, beat: f64, r: f32, fps: f64) -> (usize, usize, f64, f64, f64) {
        let mut rnd = Random(seed);
        let (w, h) = (960usize, 540usize);
        let ground = scenery(w, h, &mut rnd);
        let mut map: Vec<(f64, f32, f32)> = Vec::new();
        let mut t = 2.0;
        while t < 14.0 {
            map.push((t, 2.0 * r + rnd.next() * (w as f32 - 4.0 * r), 2.0 * r + rnd.next() * (h as f32 - 4.0 * r)));
            t += beat * if rnd.next() > 0.75 { 2.0 } else { 1.0 };
        }
        let mut eyes = Rings::new(None);
        let mut gone = vec![false; map.len()];
        let mut errors = Vec::new();
        let mut spent = 0.0;
        let mut frames = 0.0;
        let mut now = 0.0;
        while now < 15.0 {
            let mut g = ground.clone();
            for (i, n) in map.iter().enumerate().rev() {
                if gone[i] || now < n.0 - ring || now > n.0 + 0.05 {
                    continue;
                }
                disc(&mut g, n.1, n.2, 0.0, r, 190);
                disc(&mut g, n.1, n.2, r * 0.86, r, 255);
                disc(&mut g, n.1, n.2, r * 0.15, r * 0.3, 255);
                let far = r * (1.0 + 3.0 * ((n.0 - now).max(0.0) / ring) as f32);
                disc(&mut g, n.1, n.2, far - 1.0, far + 1.0, 235);
            }
            let begin = std::time::Instant::now();
            eyes.feed(now, &g);
            spent += begin.elapsed().as_secs_f64() * 1000.0;
            frames += 1.0;
            let next = now + 1.0 / fps;
            for n in eyes.coming() {
                if n.due < next {
                    eyes.pressed(n.id, n.due);
                    let hit = map.iter().enumerate().filter(|(i, m)| !gone[*i] && (n.due - m.0).abs() < 0.12 && (n.x / 2.0 - m.1).hypot(n.y / 2.0 - m.2) < r).map(|(i, _)| i).next();
                    if let Some(i) = hit {
                        gone[i] = true;
                        errors.push((n.due - map[i].0) * 1000.0);
                    }
                }
            }
            now = next;
        }
        let mean = errors.iter().sum::<f64>() / errors.len().max(1) as f64;
        let worst = errors.iter().fold(0f64, |a, e| a.max(e.abs()));
        return (map.len(), errors.len(), mean, worst, spent / frames)
    }

    /// The large ring in the middle closes in over the length of the spinner.
    #[test]
    fn sees_a_wheel() {
        for (size, wide, last) in [(1usize, 4.0f32, 3.5f64), (1, 2.0, 2.0), (1, 3.0, 5.0), (2, 8.0, 3.5), (2, 4.0, 2.0)] {
            let (w, h) = (640 * size, 348 * size);
            let k0 = size as f32;
            let mut rings = Rings::new(Some((23.0 * k0, 114.0 * size as f64)));
            let mut seen = 0.0;
            for k in 0..(last * 60.0) as usize {
                let t = 1.0 + k as f64 / 60.0;
                let mut g = Grey { w, h, step: 2, px: vec![22; w * h] };
                let r = 126.0 * k0 * (1.0 - k as f32 / (last as f32 * 60.0));
                disc(&mut g, 320.0 * k0, 174.0 * k0, (r - wide / 2.0).max(0.0), r + wide / 2.0, 200);
                rings.feed(t, &g);
                if rings.spin.is_some_and(|s| t < s.2) {
                    seen += 1.0;
                }
            }
            println!("wheel {size} {wide} {last}: {:.0} %", seen / last / 0.6);
            assert!(seen > 0.75 * last * 60.0);
        }
    }

    #[test]
    fn plays_rings() {
        let cases = [
            ("easy 60", 1.3, 0.62, 26.0, 60.0, 0.93),
            ("normal 60", 0.9, 0.42, 22.0, 60.0, 0.93),
            ("hard 60", 0.6, 0.28, 19.0, 60.0, 0.9),
            ("hard 144", 0.6, 0.28, 19.0, 144.0, 0.9),
            ("insane 144", 0.45, 0.17, 18.0, 144.0, 0.85),
        ];
        let runs: Vec<_> = cases.iter().map(|c| std::thread::spawn({
            let c = *c;
            move || play_rings(7, c.1, c.2, c.3, c.4)
        })).collect();
        let mut wrong = Vec::new();
        for (&(name, _, _, _, _, least), run) in cases.iter().zip(runs) {
            let (all, hit, mean, worst, ms) = run.join().unwrap();
            println!("rings {name}: {hit}/{all}, mean {mean:.1} ms, worst {worst:.1} ms, {ms:.2} ms a frame");
            if (hit as f64) < least * all as f64 || mean.abs() >= 12.0 {
                wrong.push(name);
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn plays_lanes() {
        // Keys as a band the notes stop in the middle of, and a thin line they fall onto.
        play_lanes(6);
        play_lanes(1);
    }

    fn play_lanes(half: usize) {
        let below = if half < 3 { 0.0 } else { 6.0 };
        let (w, h) = (960usize, 540usize);
        let mut rnd = Random(3);
        let mut ground = scenery(w, h, &mut rnd);
        let (left, wide, line, speed) = (320usize, 60usize, 470usize, 420.0f64);
        for y in 0..h {
            for x in left..left + 4 * wide {
                ground.px[y * w + x] = if (line - if half < 3 { 0 } else { half }..line + half).contains(&y) { 120 } else { 18 };
            }
        }
        // Lane, start and end of each note.
        let mut map: Vec<(usize, f64, f64)> = Vec::new();
        let mut t = 2.0;
        while t < 14.0 {
            let lane = (rnd.next() * 4.0) as usize;
            let long = if rnd.next() < 0.12 { 0.5 } else { 0.0 };
            map.push((lane, t, t + long));
            t += 0.2 + long;
        }
        let mut eyes = Lanes::new(4);
        let mut hit = vec![false; map.len()];
        let mut errors: Vec<f64> = Vec::new();
        let mut now = 0.0;
        while now < 15.0 {
            let mut g = ground.clone();
            for (i, n) in map.iter().enumerate() {
                let bottom = (line as f64 - (n.1 - now) * speed).min(if hit[i] { line as f64 } else { 1e9 });
                let top = line as f64 - (n.2 - now) * speed;
                if hit[i] && now > n.2 || bottom < -10.0 || top > h as f64 {
                    continue;
                }
                for y in (top - 12.0 + below).max(0.0) as usize..((bottom + below).max(0.0) as usize).min(h) {
                    for x in left + n.0 * wide + 3..left + (n.0 + 1) * wide - 3 {
                        g.px[y * w + x] = 235;
                    }
                }
            }
            eyes.feed(now, &g);
            let next = now + 1.0 / 60.0;
            for n in eyes.coming() {
                if n.due < next {
                    eyes.pressed(n.id);
                    if let Some(i) = map.iter().enumerate().position(|(i, m)| !hit[i] && m.0 == n.lane && (m.1 - n.due).abs() < 0.12) {
                        hit[i] = true;
                        errors.push((n.due - map[i].1) * 1000.0);
                    }
                }
            }
            now = next;
        }
        let mean = errors.iter().sum::<f64>() / errors.len().max(1) as f64;
        println!("lanes: {}/{}, mean {mean:.1} ms", errors.len(), map.len());
        assert!(errors.len() as f64 > 0.85 * map.len() as f64);
        assert!(mean.abs() < 4.0);
    }
}
