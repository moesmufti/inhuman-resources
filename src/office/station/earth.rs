//! The Earth from orbit: one large view behind all decks. It is painted once for each time of day.

use std::cell::RefCell;
use std::sync::Arc;

use crate::draw::{Rgb, hash, mix};

/// The disc in units, and the light.
#[derive(Clone)]
pub struct Globe {
    at: (f32, f32),
    r: f32,
    size: (f32, f32),
    day: f32,
    red: f32,
    past_noon: bool,
    ground: Arc<Ground>,
}

/// Which seas and which clouds: another number is another place.
const SEED: f32 = 8.0;

/// The seas, the land and the clouds: by day and by night. They take the most time, so they are in a grid that
/// stays when only the light, the unit or somebody at a desk changes.
struct Ground {
    /// The place on the disc of the first column. The first row is its highest place.
    left: f32,
    wide: usize,
    px: Vec<[Rgb; 2]>,
}

/// From one place of the grid to the next, when the edge of the Earth is at 1 from its middle.
const STEP: f32 = 1.0 / 860.0;

thread_local! {
    static LAST: RefCell<Option<Arc<Ground>>> = const { RefCell::new(None) };
}

impl Ground {
    fn new(left: f32, wide: usize, high: usize) -> Self {
        let mut px = vec![[0; 2]; wide * high];
        let row = |y: usize, line: &mut [[Rgb; 2]]| {
            let dy = y as f32 * STEP - 1.0;
            for (x, to) in line.iter_mut().enumerate() {
                let dx = left + x as f32 * STEP;
                if dx.hypot(dy) < 1.0 + STEP * 2.0 {
                    *to = ground(dx, dy);
                }
            }
        };
        // All cores for a moment, when the window gets another shape.
        let part = high.div_ceil(8);
        std::thread::scope(|s| {
            for (n, lines) in px.chunks_mut(part * wide).enumerate() {
                s.spawn(move || (n * part..).zip(lines.chunks_mut(wide)).for_each(|(y, line)| row(y, line)));
            }
        });
        Self { left, wide, px }
    }

    /// The grid that has this part of the disc: the last one, when it is large enough and not much too large.
    fn with(left: f32, right: f32, low: f32) -> Arc<Self> {
        let count = |v: f32| (v / STEP).ceil() as usize + 2;
        let (wide, high) = (count(right - left), count(low + 1.0));
        LAST.with_borrow_mut(|last| match last {
            Some(g)
                if g.left <= left
                    && (g.left - left).abs() < 0.1
                    && g.left + (g.wide - 2) as f32 * STEP >= right
                    && (high * g.wide..=high * g.wide * 3 / 2).contains(&g.px.len()) =>
            {
                g.clone()
            }
            // A bit more, so that a small change needs no new one.
            _ => last.insert(Arc::new(Self::new(left - 0.02, wide + count(0.04), high + count(0.04)))).clone(),
        })
    }

    /// The colour by day (0) or by night (1) at a place on the disc, from the four places around it.
    fn at(&self, dx: f32, dy: f32, n: usize) -> Tone {
        let (x, y) = ((dx - self.left).max(0.0) / STEP, (dy + 1.0).max(0.0) / STEP);
        let (tx, ty) = (x.fract(), y.fract());
        let i = (y as usize * self.wide + x as usize).min(self.px.len() - self.wide - 2);
        let row = |i: usize| to(Tone::of(self.px[i][n]), Tone::of(self.px[i + 1][n]), tx);
        to(row(i), row(i + self.wide), ty)
    }
}

/// The colours by day and by night at a place on the disc: its middle is (0, 0), and its edge is at 1.
fn ground(dx: f32, dy: f32) -> [Rgb; 2] {
    let z = (1.0 - dx * dx - dy * dy).max(0.0).sqrt();
    // Turn the ball a little, so that the streets of clouds lie at an angle.
    let (px, py) = (dx * 0.90 - dy * 0.44, dx * 0.44 + dy * 0.90);
    let q = [px * 3.0, py * 6.2, z * 2.6];
    // Slow winds bend the clouds: large shapes first, and fine edges on them.
    let b1 = fbm([q[0] + 3.1, q[1] * 0.9, q[2] + 9.0], 3) - 0.5;
    let b2 = fbm([q[0] * 1.1 + 13.7, q[1] + 5.0, q[2]], 3) - 0.5;
    let cloud = fbm([q[0] * 1.2 + b1 * 4.4 + SEED * 5.3, q[1] * 1.25 + b2 * 3.4, q[2] * 1.2 + b1], 6);
    // Where whole parts of the sky are clear.
    let clear = fbm([px * 2.3 + 31.0 + SEED * 3.7, py * 2.6 + 8.0, z * 2.0], 2);
    let cloud = cloud + (clear - 0.5) * 0.55;
    let (thin, thick) = (smooth((cloud - 0.47) / 0.20), smooth((cloud - 0.56) / 0.17));
    let ground = fbm([px * 3.0 + 7.3 + SEED * 2.9, py * 3.2 + 1.9, z * 3.0 + 4.0], 6);
    let (land, shelf) = (smooth((ground - 0.600) / 0.016), smooth((ground - 0.51) / 0.09));
    let sea = mix(mix(0xFF1B4C78, 0xFF2A6A98, smooth(b2 * 2.0 + 0.5)), 0xFF4590AE, shelf * 0.55);
    let soil = mix(0xFF6F8C78, 0xFF93977A, smooth((ground - 0.61) / 0.07));
    let lit = mix(mix(mix(sea, soil, land * 0.70), 0xFFB4D0DE, thin * 0.50), 0xFFE9F1F2, thick * 0.88);
    let dark = mix(mix(0xFF0B1628, 0xFF102036, shelf), 0xFF182840, land * 0.7);
    [lit, mix(dark, 0xFF263B58, thin * 0.45 + thick * 0.45)]
}

impl Globe {
    /// The highest place of the edge of the Earth is at `top`.
    pub fn new((w, h): (f32, f32), top: f32, day: f32, red: f32, past_noon: bool) -> Self {
        // The limb goes up from the left, has its top right of the middle, and falls a little to the right.
        let r = w.max(h * 1.2) * 1.16;
        let at = (w * 0.66, top + r);
        let ground = Ground::with(-at.0 / r, (w - at.0) / r, (h - at.1) / r);
        Self { at, r, size: (w, h), day, red, past_noon, ground }
    }

    /// How far below the edge of the Earth a point is.
    pub fn deep(&self, x: f32, y: f32) -> f32 {
        self.r - (x - self.at.0).hypot(y - self.at.1)
    }

    /// The colour at a place in units. `seed` is another number for each pixel.
    pub fn pixel(&self, x: f32, y: f32, seed: u32) -> Rgb {
        let (w, h) = self.size;
        let (day, red) = (self.day, self.red);
        let (dx, dy) = ((x - self.at.0) / self.r, (y - self.at.1) / self.r);
        let deep = self.r * (1.0 - (dx * dx + dy * dy).sqrt());
        // From 0 at the side away from the sun to 1 at its side.
        let side = if self.past_noon { 1.0 - x / w } else { x / w };
        let air = || {
            // At night the light comes around the edge at one side.
            let edge = (0.34 + 0.66 * day).max(1.5 * red * (0.25 + 0.75 * side))
                + (0.12 + 0.50 * smooth((x / w - 0.25) / 0.6)) * (1.0 - day);
            let blue = to(Tone::of(0xFF3F74A8), Tone::of(0xFFA3CDE2), day);
            (edge, to(blue, Tone::of(0xFFD98C94), red * 1.4 * smooth(side * 1.4 + 0.15)))
        };
        let c = if deep > 0.0 {
            let by_day = || {
                // Farther from the edge it is calmer and darker: there the people are.
                let calm = 0.04 + 0.44 * smooth((y / h - 0.22) / 0.5);
                let lit = to(self.ground.at(dx, dy, 0), Tone::of(0xFF1A4368), calm);
                if red > 0.0 { to(lit, Tone::of(0xFFC98A92), 0.23 * red * smooth(side * 1.3)) } else { lit }
            };
            let by_night = || self.ground.at(dx, dy, 1);
            let sunny = smooth((side + day * 2.0 - 1.0) / 0.7);
            let c = if sunny <= 0.0 {
                by_night()
            } else if sunny >= 1.0 {
                by_day()
            } else {
                to(by_night(), by_day(), sunny)
            };
            // The air over the edge. Far from it there is none.
            if deep > 240.0 {
                c
            } else {
                let (edge, air) = air();
                let c = to(c, air, (-deep / 11.0).exp() * 0.86 * edge);
                to(c, air, (-deep / 46.0).exp() * 0.30 * edge)
            }
        } else {
            let t = y / h;
            let night = to(Tone::of(0xFF060A15), Tone::of(0xFF0C1526), t);
            let mut c = to(night, to(Tone::of(0xFF10203A), Tone::of(0xFF1D3A5C), t), day);
            // The stars.
            const CELL: f32 = 8.5;
            let (cx, cy) = ((x / CELL).floor(), (y / CELL).floor());
            let k = grid(cx as i32, cy as i32, 77);
            if k & 3 == 0 {
                let (sx, sy) = (unit(k >> 4) * 0.8 + 0.1, unit(k >> 12) * 0.8 + 0.1);
                let far = (x - (cx + sx) * CELL).hypot(y - (cy + sy) * CELL);
                let big = 0.20 + 0.26 * unit(k >> 20).powi(3);
                let much = ((big + 0.22 - far) / 0.28).clamp(0.0, 1.0) * (0.30 + 0.5 * unit(k >> 24));
                c = to(c, Tone::of(0xFFD5DFEA), much * (1.0 - 0.45 * day));
            }
            let (edge, air) = air();
            c = to(c, air, (deep / 3.6).exp() * 0.86 * edge);
            to(c, air, (deep / 30.0).exp() * (0.20 + 0.14 * day) * edge)
        };
        // Less than one step, so that slow changes have no bands.
        let n = (unit(seed.wrapping_mul(0x9E37_79B9) ^ seed >> 3) - 0.5) * 1.6;
        let [r, g, b] = c.0.map(|v| (v + n + 0.5).clamp(0.0, 255.0) as u32);
        0xFF000000 | r << 16 | g << 8 | b
    }

    /// Where the lights are of who you snoozed: on the night side, where no thing is in front.
    pub fn towns(&self, count: usize, free: impl Fn(f32, f32) -> bool) -> Vec<(f32, f32)> {
        let mut all: Vec<(f32, f32)> = vec![];
        let (w, h) = self.size;
        for far in [46.0, 30.0, 18.0, 9.0] {
            for n in 0..9000 {
                if all.len() == count {
                    return all;
                }
                let k = hash(&format!("town {n}"));
                let (x, y) = ((k % 9973) as f32 / 9973.0 * w, (k >> 20) as f32 % 9973.0 / 9973.0 * h);
                if self.deep(x, y) > 9.0 && free(x, y) && all.iter().all(|a| (a.0 - x).hypot((a.1 - y) * 1.4) > far) {
                    all.push((x, y));
                }
            }
        }
        all
    }
}

/// A colour between the steps of a picture: red, green and blue.
#[derive(Clone, Copy)]
struct Tone([f32; 3]);

impl Tone {
    const fn of(c: Rgb) -> Self {
        Self([(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32])
    }
}

/// From one colour to another, `t` from 0 to 1.
fn to(Tone(a): Tone, Tone(b): Tone, t: f32) -> Tone {
    let t = t.clamp(0.0, 1.0);
    Tone([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t])
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn unit(k: u32) -> f32 {
    (k & 255) as f32 / 255.0
}

fn grid(x: i32, y: i32, z: i32) -> u32 {
    let n = (x as u32).wrapping_mul(0x85EB_CA6B)
        ^ (y as u32).wrapping_mul(0x9E37_79B9)
        ^ (z as u32).wrapping_mul(0xC2B2_AE35);
    let n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
    let n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
    n ^ n >> 15
}

/// Smooth noise from 0 to 1.
fn noise([x, y, z]: [f32; 3]) -> f32 {
    let [i, j, k] = [x, y, z].map(|v| v.floor());
    let [u, v, w] = [x - i, y - j, z - k].map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let (i, j, k) = (i as i32, j as i32, k as i32);
    let at = |a: i32, b: i32, c: i32| (grid(i + a, j + b, k + c) & 0xFFFF) as f32 / 65535.0;
    let mixf = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let flat = |c: i32| mixf(mixf(at(0, 0, c), at(1, 0, c), u), mixf(at(0, 1, c), at(1, 1, c), u), v);
    mixf(flat(0), flat(1), w)
}

fn fbm(p: [f32; 3], octaves: i32) -> f32 {
    let (mut sum, mut much, mut all, mut k) = (0.0, 0.5, 0.0, 1.0);
    for n in 0..octaves {
        sum += much * noise(p.map(|v| v * k + n as f32 * 17.3));
        all += much;
        much *= 0.5;
        k *= 2.03;
    }
    sum / all
}
