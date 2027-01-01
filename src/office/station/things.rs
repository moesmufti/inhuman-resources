//! The parts of the station: walls, furniture, suits, and what stands in the lounge. Each stands on the floor
//! at (x, y), unless it says something else.

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::battery::{self, Dock};
use crate::draw::{Canvas, Paint, Pen, Rgb, Shape, alpha, hi, lo, mix, tone};
use crate::feed::{Limit, Period};
use crate::motion::ease;
use crate::people::{Arm, Look, Pose};
use crate::season::Season;
use crate::{board, room, screen};

use super::{BACK, COLLAR, FRONT, LOCK, SHADOW, SILL, THICK};

/// The colours of the station by daylight, from 0 to 1: pale by day, and deep blue at night.
#[derive(Clone, Copy)]
pub struct Skin(pub f32);

impl Skin {
    fn by(self, night: Rgb, day: Rgb) -> Rgb {
        mix(night, day, self.0)
    }

    pub fn wall(self) -> Rgb {
        self.by(0xFF405368, 0xFFB4BBBD)
    }

    /// The beams and the edges.
    pub fn hull(self) -> Rgb {
        self.by(0xFF25344A, 0xFF9AA8B2)
    }

    pub fn floor(self) -> Rgb {
        self.by(0xFF394B61, 0xFF7F8A91)
    }

    /// What people touch: the tops of the desks, and the shells of the chairs.
    pub fn shell(self) -> Rgb {
        self.by(0xFF8095A8, 0xFFE4E5E1)
    }

    fn body(self) -> Rgb {
        self.by(0xFF4A5E74, 0xFFB5BEC2)
    }

    /// A thin edge that catches the light.
    fn edge(self) -> Rgb {
        self.by(0xFF8BA3B8, 0xFFF0F3F2)
    }

    /// The inside of what is hollow.
    fn dark(self) -> Rgb {
        self.by(0xFF141E2C, 0xFF3B4C5C)
    }
}

/// A smooth round disc, also when it is large.
fn disc(x: f32, y: f32, rx: f32, ry: f32) -> Shape {
    let at = |n: i32| (n as f32 / 96.0 * TAU).sin_cos();
    Shape::poly(&(0..96).map(at).map(|(s, k)| (x + rx * k, y + ry * s)).collect::<Vec<_>>())
}

fn ring(x: f32, y: f32, r: f32, width: f32) -> Shape {
    let at = |n: i32| (n as f32 / 48.0 * TAU).sin_cos();
    Shape::line(&(0..=48).map(at).map(|(s, k)| (x + r * k, y + r * s)).collect::<Vec<_>>(), width)
}

/// The outline of a box with large round corners.
fn pill_points(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<(f32, f32)> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let corners = [(x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r), (x + w - r, y + r)];
    let turn = |(n, (cx, cy)): (usize, (f32, f32))| {
        (0..=16).map(move |i| {
            let (s, k) = ((n as f32 + i as f32 / 16.0) * FRAC_PI_2).sin_cos();
            (cx + r * k, cy + r * s)
        })
    };
    corners.into_iter().enumerate().flat_map(turn).collect()
}

pub fn pill(x: f32, y: f32, w: f32, h: f32, r: f32) -> Shape {
    Shape::poly(&pill_points(x, y, w, h, r))
}

/// A round corner at (x, y): it fills the way of `sx` and `sy`.
pub fn corner(c: &mut Canvas, (x, y): (f32, f32), (sx, sy): (f32, f32), r: f32, paint: Rgb) {
    let mut points = vec![(x, y)];
    points.extend(
        (0..=8)
            .map(|n| (n as f32 / 8.0 * FRAC_PI_2).sin_cos())
            .map(|(s, k)| (x + sx * r * (1.0 - s), y + sy * r * (1.0 - k))),
    );
    c.fill(&Shape::poly(&points), paint);
}

// ── The hull ────────────────────────────────────────────────────

/// The quiet wall below the glass.
pub fn low_wall(c: &mut Canvas, s: Skin, w: f32, floor: f32) {
    let (top, end) = (floor + SILL, floor + BACK);
    c.fill(&Shape::rect(0.0, top, w, end - top), Paint::Down(top, s.wall(), end, lo(s.wall(), 0.16)));
    c.fill(&Shape::rect(0.0, top, w, 1.7), Paint::Down(top, s.edge(), top + 1.7, hi(s.wall(), 0.04)));
    c.fill(
        &Shape::rect(0.0, top + 1.7, w, 1.6),
        Paint::Down(top + 1.7, alpha(SHADOW, 0.16), top + 3.3, alpha(SHADOW, 0.0)),
    );
    // The joints of its panels.
    let mut x = 58.0;
    while x < w {
        c.fill(&Shape::rect(x, top + 3.4, 0.35, end - top - 5.0), alpha(SHADOW, 0.16));
        x += 56.0;
    }
    c.fill(&Shape::rect(0.0, end - 1.6, w, 1.6), lo(s.wall(), 0.34));
}

/// A deck. `floor` is the floor of its row.
pub fn deck(c: &mut Canvas, s: Skin, w: f32, floor: f32) {
    let (back, front) = (floor + BACK, floor + FRONT);
    c.fill(
        &Shape::rect(0.0, back, w, front - back),
        Paint::Down(back, lo(s.floor(), 0.10), front, hi(s.floor(), 0.05)),
    );
    c.fill(&Shape::rect(0.0, back, w, 4.0), Paint::Down(back, alpha(SHADOW, 0.24), back + 4.0, alpha(SHADOW, 0.0)));
    c.fill(&Shape::rect(0.0, front, w, THICK), Paint::Down(front, s.hull(), front + THICK, lo(s.hull(), 0.5)));
    c.fill(&Shape::rect(0.0, front - 0.2, w, 0.6), s.edge());
}

/// The wall in front of the tunnel, `wide` from the left.
pub fn shaft(c: &mut Canvas, s: Skin, (top, end): (f32, f32), wide: f32) {
    c.fill(&Shape::rect(0.0, top, wide, end - top), Paint::Across(0.0, lo(s.wall(), 0.10), wide, s.wall()));
    c.fill(&Shape::rect(wide - 0.5, top, 0.5, (end + SILL - BACK - top).max(0.0)), alpha(s.edge(), 0.7));
    c.fill(&Shape::rect(0.0, end - 1.6, wide, 1.6), lo(s.wall(), 0.34));
    if top > 0.0 {
        c.fill(&Shape::rect(0.0, top, wide, 3.0), Paint::Down(top, alpha(SHADOW, 0.3), top + 3.0, alpha(SHADOW, 0.0)));
    }
}

/// An opening of the tunnel: `half` its width and `high`.
pub fn opening(c: &mut Canvas, s: Skin, (x, end): (f32, f32), (half, high): (f32, f32)) {
    let top = end - high;
    c.fill(
        &pill(x - half - 1.9, top - 1.9, half * 2.0 + 3.8, high + 2.4, half + 1.9),
        Paint::Down(top, s.edge(), end, s.body()),
    );
    c.fill(
        &pill(x - half, top, half * 2.0, high, half),
        Paint::Across(x - half, lo(s.dark(), 0.35), x + half, s.dark()),
    );
    // The other side of the tunnel, with a rail to pull at.
    c.fill(&Shape::rect(x + half * 0.42, top + half * 0.5, 0.8, high - half), alpha(s.edge(), 0.35));
}

/// The upper half of the frame of an opening, for who is behind it.
pub fn frame(c: &mut Canvas, s: Skin, (x, end): (f32, f32), (half, high): (f32, f32)) {
    let (top, r) = (end - high, half + 0.95);
    let arc = (0..=24).map(|n| (n as f32 / 24.0 * std::f32::consts::PI).sin_cos());
    let mut way = vec![(x - r, end - half)];
    way.extend(arc.map(|(sin, cos)| (x - r * cos, top + half - r * sin)));
    way.push((x + r, end - half));
    c.fill(&Shape::line(&way, 1.9), Paint::Down(top, s.edge(), end, s.body()));
}

pub fn leaf(c: &mut Canvas, s: Skin, (x, end): (f32, f32), (half, high): (f32, f32)) {
    let top = end - high;
    c.fill(
        &pill(x - half - 1.9, top - 1.9, half * 2.0 + 3.8, high + 2.4, half + 1.9),
        Paint::Down(top, s.edge(), end, s.body()),
    );
    c.fill(&pill(x - half - 0.5, top - 0.5, half * 2.0 + 1.0, high + 0.6, half + 0.5), lo(s.wall(), 0.5));
    c.fill(
        &pill(x - half, top, half * 2.0, high, half),
        Paint::Across(x - half, hi(s.body(), 0.10), x + half, lo(s.body(), 0.14)),
    );
    c.fill(&disc(x, top + half + 1.6, 4.4, 4.4), lo(s.body(), 0.35));
    c.fill(
        &disc(x, top + half + 1.6, 3.6, 3.6),
        Paint::Down(top + half - 2.0, 0xFF33506E, top + half + 5.2, 0xFF16273C),
    );
    c.fill(&Shape::round(x + half - 4.4, end - high * 0.44, 1.2, 7.0, 0.6), s.edge());
}

/// The middle of an airlock above this floor.
pub fn lock(floor: f32) -> f32 {
    floor + BACK - 4.4 - LOCK
}

/// The airlock of who needs you: open, with a soft light in it. That is the one warm thing here.
pub fn airlock(c: &mut Canvas, s: Skin, x: f32, floor: f32) {
    let (line, cy, r) = (floor + BACK - 0.4, lock(floor), LOCK);
    let night = 1.0 - s.0;
    // The collar is a part of the low wall, and it comes up before the glass.
    c.fill(&disc(x, cy, COLLAR, COLLAR), Paint::Down(cy - COLLAR, s.edge(), cy, s.wall()));
    c.fill(&disc(x, cy, COLLAR - 0.6, COLLAR - 0.6), Paint::Down(cy - r, s.wall(), cy + r, lo(s.wall(), 0.14)));
    c.fill(&disc(x, cy + 0.5, r + 4.0, r + 4.0), alpha(SHADOW, 0.22));
    c.fill(&disc(x, cy, r + 3.4, r + 3.4), Paint::Down(cy - r, s.edge(), cy + r, s.body()));
    c.fill(&disc(x, cy, r + 1.0, r + 1.0), 0xFF6E4A22);
    c.bright(|c| {
        // One tone, a little lower at night: it says enough in the dark.
        let amber = |light: Rgb, dark: Rgb| mix(light, dark, night);
        // The wall of the chamber, and the outer door at its end.
        c.fill(
            &disc(x, cy, r, r),
            Paint::Down(cy - r, amber(0xFFD98F30, 0xFFC07F2C), cy + r, amber(0xFFC27A26, 0xFFA96C24)),
        );
        let deep = r * 0.80;
        c.fill(
            &disc(x, cy - 0.7, deep, deep),
            Paint::Down(cy - deep, amber(0xFFFFC05A, 0xFFEDAB48), cy + deep, amber(0xFFF0A63C, 0xFFDB9634)),
        );
        for (k, a) in [(0.78, 0.16), (0.56, 0.18), (0.34, 0.20)] {
            c.fill(&disc(x, cy - 1.6, deep * k, deep * k), alpha(amber(0xFFFFE0A0, 0xFFFFCF82), a));
        }
        // Its light on the deck.
        let k = r / 18.0;
        c.beam(x, (line, 12.0 * k), (line + 18.0, 19.0 * k), room::AMBER, 0.40 + 0.04 * night);
    });
}

/// The question, on a small screen beside the airlock: the desk is away.
pub fn question(c: &mut Canvas, s: Skin, x: f32, floor: f32) {
    room::ground_shadow(c, x, floor - 0.4, 7.0);
    c.fill(&Shape::disc(x, floor - 1.0, 5.6, 1.5), Paint::Down(floor - 2.4, s.shell(), floor + 0.4, s.body()));
    c.fill(
        &Shape::rect(x - 0.9, floor - 26.0, 1.8, 25.0),
        Paint::Across(x - 0.9, s.shell(), x + 0.9, lo(s.body(), 0.3)),
    );
    let to = |u: f32, v: f32| (x + (u - screen::W / 2.0) * 0.74, floor - 36.0 + v * 0.80);
    c.fill(
        &Shape::round(-1.4, -1.4, screen::W + 2.8, screen::H + 2.8, 1.6).map(to),
        Paint::Down(floor - 37.0, s.shell(), floor - 22.0, s.body()),
    );
    c.bright(|c| screen::question_mark(&mut screen::Glass { c, to: &to }));
}

// ── The clock ───────────────────────────────────────────────────

pub fn clock_case(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    c.fill(&disc(x, y + 0.6, 10.2, 10.2), alpha(SHADOW, 0.22));
    c.fill(&disc(x, y, 9.6, 9.6), Paint::Down(y - 9.6, s.edge(), y + 9.6, s.body()));
    c.fill(&disc(x, y, 8.2, 8.2), Paint::Down(y - 8.0, 0xFF22324A, y + 8.0, 0xFF18243A));
    for n in 0..12 {
        let (s, k) = (n as f32 / 12.0 * TAU).sin_cos();
        let from = if n % 3 == 0 { 5.6 } else { 6.6 };
        c.fill(&Shape::line(&[(x + s * from, y - k * from), (x + s * 7.3, y - k * 7.3)], 0.5), 0xFFB9C9D4);
    }
}

pub fn clock_hands(c: &mut Canvas, x: f32, y: f32, local: i64) {
    let day = local.rem_euclid(86400) as f32;
    c.in_light(|c| {
        for (turn, long, wide) in [(day / 43200.0, 4.0, 1.1), (day / 60.0 % 60.0 / 60.0, 6.2, 0.75)] {
            let (s, k) = (turn * TAU).sin_cos();
            c.fill(&Shape::line(&[(x - s * 1.2, y + k * 1.2), (x + s * long, y - k * long)], wide), 0xFFEDF2F3);
        }
        c.fill(&Shape::disc(x, y, 0.9, 0.9), 0xFFEDF2F3);
    });
}

/// The hatch of the probe, on the left side of a post at `x`.
pub fn launcher(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    c.fill(&Shape::round(x - 4.4, y - 5.0, 6.0, 10.0, 1.4), Paint::Down(y - 5.0, s.edge(), y + 5.0, s.body()));
    c.fill(&Shape::round(x - 5.4, y - 3.6, 2.4, 7.2, 1.0), Paint::Down(y - 3.6, s.dark(), y + 3.6, lo(s.dark(), 0.4)));
}

/// A routine starts: a small probe, around (0, 0).
pub fn probe(p: &mut Pen) {
    for m in [-1.0, 1.0] {
        p.fill(Shape::line(&[(0.0, 0.0), (m * 4.4, 0.0)], 0.6), 0xFFAEBCC6);
        p.fill(Shape::round(m * 6.8 - 2.6, -2.0, 5.2, 4.0, 0.4), Paint::Down(-2.0, 0xFF6F93BC, 2.0, 0xFF33527A));
        for n in [-1.0, 0.0, 1.0] {
            p.fill(Shape::rect(m * 6.8 + n * 1.5 - 0.12, -2.0, 0.24, 4.0), 0x90D7E3EA);
        }
    }
    p.fill(Shape::round(-2.4, -2.8, 4.8, 5.6, 1.3), Paint::Down(-2.8, 0xFFF0F3F2, 2.8, 0xFF8FA0AD));
    p.fill(Shape::disc(0.0, 0.3, 1.3, 1.3), 0xFF22344C);
    p.fill(Shape::disc(-0.4, -0.1, 0.4, 0.4), 0xFFBFD6E6);
    p.fill(Shape::line(&[(0.0, -2.8), (0.0, -5.0)], 0.4), 0xFFAEBCC6);
    p.fill(Shape::disc(0.0, -5.2, 0.7, 0.7), 0xFFDDE5E9);
}

// ── The desks ───────────────────────────────────────────────────

/// The top of a desk: `y` is its front edge.
fn top(c: &mut Canvas, s: Skin, x: f32, y: f32, half: f32, deep: f32) {
    let board = [(x - half, y), (x - half + 2.0, y - deep), (x + half - 2.0, y - deep), (x + half, y)];
    c.fill(&Shape::poly(&board), Paint::Down(y - deep, lo(s.shell(), 0.10), y, s.shell()));
    c.fill(&Shape::round(x - half, y - 0.2, half * 2.0, 1.9, 0.8), Paint::Down(y - 0.2, s.edge(), y + 1.7, s.body()));
}

/// A desk with its front at `y`. With a `front` it hides the legs of who sits behind it.
pub fn desk(c: &mut Canvas, s: Skin, x: f32, y: f32, front: bool) {
    const HALF: f32 = 29.0;
    c.haze((x - HALF + 5.0, y - 6.0, HALF * 2.0 - 10.0, 7.0), 3.0, 4.6, alpha(SHADOW, 0.42));
    if front {
        let body = Shape::corners(x - HALF + 3.0, y - 14.0, HALF * 2.0 - 6.0, 13.6, [0.6, 0.6, 5.0, 5.0]);
        c.fill(&body, Paint::Down(y - 14.0, s.body(), y, lo(s.body(), 0.30)));
        c.fill(
            &Shape::rect(x - HALF + 3.0, y - 14.0, HALF * 2.0 - 6.0, 2.6),
            Paint::Down(y - 14.0, alpha(SHADOW, 0.30), y - 11.4, alpha(SHADOW, 0.0)),
        );
    } else {
        for m in [-1.0, 1.0] {
            let leg = [
                (x + m * (HALF - 3.0), y - 14.0),
                (x + m * (HALF - 10.0), y - 14.0),
                (x + m * (HALF - 8.4), y - 0.4),
                (x + m * (HALF - 5.0), y - 0.4),
            ];
            c.fill(&Shape::poly(&leg), Paint::Down(y - 14.0, s.body(), y, lo(s.body(), 0.36)));
        }
    }
    top(c, s, x, y - 14.8, HALF, 9.2);
}

/// A desk for two that look at each other.
pub fn pair(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    c.haze((x - 26.0, y - 10.0, 52.0, 11.0), 4.0, 6.0, alpha(SHADOW, 0.42));
    for m in [-1.0, 1.0] {
        let foot = [
            (x + m * 12.0, y - 14.0),
            (x + m * 24.0, y - 14.0),
            (x + m * 20.4, y - 2.4),
            (x + m * 23.0, y - 0.6),
            (x + m * 11.0, y - 0.6),
            (x + m * 14.6, y - 2.4),
        ];
        c.fill(&Shape::poly(&foot), Paint::Down(y - 14.0, lo(s.body(), 0.12), y, lo(s.body(), 0.34)));
    }
    top(c, s, x, y - 14.8, 40.0, 14.6);
    for m in [-1.0, 1.0] {
        let cx = x + m * 18.0;
        c.haze((cx - 6.0, y - 21.0, 12.0, 1.8), 0.8, 2.0, alpha(SHADOW, 0.35));
        c.fill(&Shape::disc(cx, y - 20.8, 5.0, 1.2), s.body());
        c.fill(&Shape::rect(cx - 0.9, y - 31.0, 1.8, 10.0), lo(s.body(), 0.3));
        room::frame(c, &room::slant((cx, y), m));
        let keys = [(28.5, -18.2), (33.6, -18.2), (34.4, -23.4), (29.8, -23.4)];
        c.fill(
            &Shape::poly(&keys.map(|(dx, dy)| (x + m * dx, y + dy))),
            Paint::Down(y - 24.0, 0xFF5E6E7C, y - 18.0, 0xFF74838F),
        );
    }
}

// ── The module ──────────────────────────────────────────────────

/// The shell of a module, from `l` to `r` and from `u` to `e`, with a ring in the colour of the account. In it
/// the floor starts at `floor`. Gives the right side of the room.
pub fn module(c: &mut Canvas, s: Skin, (l, r): (f32, f32), (u, e): (f32, f32), floor: f32, account: Rgb) -> f32 {
    c.haze((l + 8.0, e - 7.0, r - l - 16.0, 8.0), 4.0, 5.0, alpha(SHADOW, 0.5));
    // The short tunnel that docks it to the deck, with a frame around its end.
    if l - 9.0 > super::SHAFT {
        let round = |a: f32| Paint::Down(e - 66.0, lo(s.shell(), a), e, lo(s.body(), a + 0.2));
        c.fill(&Shape::rect(l - 6.0, e - 60.0, 14.0, 55.0), round(0.22));
        for dx in [-3.4, -0.8] {
            c.fill(&Shape::rect(l + dx, e - 60.0, 0.7, 55.0), alpha(SHADOW, 0.28));
        }
        c.fill(&Shape::round(l - 9.0, e - 64.0, 4.4, 60.4, 2.0), round(0.02));
        c.fill(&Shape::rect(l - 4.6, e - 60.0, 1.2, 55.0), alpha(SHADOW, 0.22));
    }
    c.fill(&pill(l, u, r - l, e - u, 17.0), Paint::Down(u, s.shell(), e, lo(s.body(), 0.16)));
    c.fill(
        &pill(l + 2.6, u + 2.6, r - l - 5.2, e - u - 5.2, 14.6),
        Paint::Down(u, lo(account, 0.06), e, lo(account, 0.30)),
    );
    let (il, iu, w, h) = (l + 4.0, u + 4.0, r - l - 8.0, e - u - 8.0);
    c.fill(&pill(il, iu, w, h, 13.2), Paint::Down(iu, lo(s.wall(), 0.30), iu + h, lo(s.wall(), 0.18)));
    let low: Vec<_> = pill_points(il, iu, w, h, 13.2).into_iter().map(|(x, y)| (x, y.max(floor))).collect();
    c.fill(&Shape::poly(&low), Paint::Down(floor, lo(s.floor(), 0.06), iu + h, lo(s.floor(), 0.16)));
    c.bright(|c| c.fill(&Shape::round(il + 15.0, iu + 1.6, w - 30.0, 0.9, 0.45), alpha(0xFFE9EFF0, 0.55)));
    il + w
}

/// A bank of five seats, three deep, around `x`.
pub fn benches(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    for row in 0..3 {
        let seat = y - 48.0 + 20.0 * row as f32;
        for col in -2..=2 {
            let cx = x + 16.0 * col as f32;
            c.fill(
                &Shape::round(cx - 3.8, seat - 7.0, 7.6, 9.0, 2.8),
                Paint::Down(seat - 7.0, hi(s.body(), 0.06), seat + 2.0, lo(s.body(), 0.28)),
            );
        }
        // A ledge that carries the desks.
        c.fill(
            &Shape::round(x - 36.0, seat + 7.0, 72.0, 3.4, 1.4),
            Paint::Down(seat + 7.0, lo(s.body(), 0.30), seat + 10.4, lo(s.body(), 0.5)),
        );
        top(c, s, x, seat + 6.6, 37.6, 5.4);
    }
}

/// What hides somebody at a bench below the chest: a laptop, or a sheet of paper.
pub fn bench_top(c: &mut Canvas, s: Skin, x: f32, y: f32, paper: bool, shirt: Rgb) {
    c.fill(&Shape::rect(x - 4.4, y + 1.6, 8.8, 1.8), lo(s.shell(), 0.08));
    if paper {
        let sheet = [(x - 3.4, y + 5.4), (x - 2.6, y + 2.0), (x + 3.0, y + 2.0), (x + 3.6, y + 5.4)];
        c.fill(&Shape::poly(&sheet), 0xFFEDEEEA);
        let lines = Shape::line(&[(x - 1.6, y + 3.2), (x + 2.0, y + 3.2)], 0.4);
        c.fill(&lines.and(Shape::line(&[(x - 1.8, y + 4.3), (x + 1.2, y + 4.3)], 0.4)), 0xFF7E888C);
    } else {
        let lid = Shape::corners(x - 4.4, y - 0.8, 8.8, 5.8, [0.7, 0.7, 0.2, 0.2]);
        c.fill(&lid, Paint::Down(y - 0.8, 0xFF9AA8B3, y + 5.0, 0xFF66757F));
        c.fill(&Shape::disc(x, y + 2.0, 1.0, 1.0), shirt);
    }
}

// ── Outside ─────────────────────────────────────────────────────

/// Paint something, with a thin edge of light around its upper side.
pub fn with_edge(c: &mut Canvas, colour: Rgb, wide: f32, paint: impl Fn(&mut Canvas, f32, f32)) {
    c.flat = Some(colour);
    paint(c, wide, -wide);
    c.flat = None;
    paint(c, 0.0, 0.0);
}

/// What the right arm of somebody outside does. The left one is on the tablet, or on the belt.
#[derive(Clone, Copy, PartialEq)]
pub enum Hand {
    /// It holds the line of another one.
    Out,
    Work,
    Chin,
    Free,
}

/// Somebody outside, around (0, 0).
pub fn astronaut(p: &mut Pen, look: &Look, suit: Rgb, tablet: bool, right: Hand) {
    const METAL: Rgb = 0xFFC9D2D7;
    let cloth = |dark: f32| Paint::Down(-31.0, lo(hi(suit, 0.16), dark), 0.0, lo(suit, 0.28 + dark));
    let glove = |y: f32| Paint::Down(y - 2.0, 0xFFE6EBEC, y + 2.0, 0xFF93A2AD);
    let p = &mut p.shift(0.0, 19.0);
    // Its legs go after its head, and its hand works.
    let (kick, taps) = (look.stir.tilt * 9.0, look.stir.hands[1]);
    // The pack on the back.
    p.fill(Shape::round(-7.4, -31.6, 14.8, 16.0, 3.0), Paint::Down(-31.0, 0xFFB4C0C8, -16.0, 0xFF5D6E7F));
    for (hip, knee, foot, dark) in
        [((2.2, -16.0), (5.0, -9.6), (3.4, -3.0), 0.16), ((-2.2, -16.0), (-3.6, -8.4), (-5.0, -1.0), 0.0)]
    {
        let leg = [(hip.0, hip.1, 5.6), (knee.0 - kick * 0.4, knee.1, 4.4), (foot.0 - kick, foot.1, 3.8)];
        p.fill(Shape::limb(&leg), cloth(dark));
        let foot = (foot.0 - kick, foot.1);
        let boot = Shape::limb(&[(foot.0, foot.1 + 0.6, 4.2), (foot.0 + 0.5, foot.1 + 2.0, 4.2)]);
        p.fill(boot, Paint::Down(-4.0, METAL, 2.0, 0xFF7B8B98));
    }
    let (hand, elbow) = match right {
        Hand::Out => (super::REACH, (9.4, -23.6)),
        Hand::Work => ((5.2, -19.2 - taps * 1.6), (8.8, -21.8 - taps)),
        Hand::Chin => ((3.8, -28.4), (9.4, -23.4)),
        Hand::Free => ((12.0, -19.6), (9.2, -24.6)),
    };
    let arm = Shape::limb(&[(4.8, -26.8, 4.6), (elbow.0, elbow.1, 4.0), (hand.0, hand.1, 3.2)]);
    p.fill(arm.clone(), cloth(0.10));
    let half = [(2.0, -30.0), (5.0, -29.2), (6.4, -26.4), (6.0, -21.0), (5.4, -16.0), (2.6, -14.2)];
    let all: Vec<_> = half.into_iter().chain(half.iter().rev().map(|(x, y)| (-x, *y))).collect();
    p.fill(Shape::blob(&all), cloth(0.0));
    let outline = p.c.flat.is_some();
    if outline {
        p.fill(Shape::disc(0.0, -35.0, 6.7, 6.5), 0xFFF0F3F3);
        return p.fill(Shape::limb(&[(-4.8, -26.8, 4.6), (-8.4, -21.6, 4.0), (-4.0, -18.4, 3.2)]), cloth(0.0));
    }
    p.fill(Shape::line(&[(-5.2, -16.4), (5.2, -16.4)], 1.4), 0xFF8C9BA7);
    p.fill(Shape::round(-3.0, -25.6, 6.0, 4.4, 0.9), Paint::Down(-25.6, 0xFFDDE3E5, -21.0, 0xFF8494A1));
    // The helmet, with the head in it.
    p.fill(Shape::disc(0.0, -35.0, 6.7, 6.5), Paint::Down(-41.6, 0xFFF0F3F3, -28.4, 0xFF8295A4));
    p.fill(Shape::disc(0.0, -34.8, 5.3, 5.0), Paint::Down(-40.0, 0xFF1D2B3D, -30.0, 0xFF2D4054));
    look.head(&mut p.scale(0.98, 0.98), (0.0, -34.6), 0);
    p.fill(Shape::curve(&[(-4.0, -35.8), (-3.0, -38.0), (-0.8, -39.2)], 0.8), 0x90F2F8FA);
    p.fill(Shape::curve(&[(-4.6, -30.6), (0.0, -29.0), (4.6, -30.6)], 1.9), 0xFFB4C1CA);
    // The other arm, with what it works on.
    if tablet {
        p.fill(Shape::round(-3.6, -23.0, 9.0, 6.4, 0.8), 0xFF1C2937);
        p.fill(Shape::round(-3.0, -22.4, 7.8, 5.2, 0.4), Paint::Down(-22.4, 0xFFB5CEDA, -17.0, 0xFF7B9DB0));
    }
    if matches!(right, Hand::Work | Hand::Chin) {
        p.fill(arm, cloth(0.10));
    }
    p.fill(Shape::disc(hand.0, hand.1, 1.8, 1.8), glove(hand.1));
    p.fill(Shape::limb(&[(-4.8, -26.8, 4.6), (-8.4, -21.6, 4.0), (-4.0, -18.4, 3.2)]), cloth(0.0));
    p.fill(Shape::disc(-3.4, -18.2, 1.8, 1.8), glove(-18.2));
}

/// The ring in the glass where the lines of a team come in.
pub fn port(c: &mut Canvas, (x, y): (f32, f32)) {
    c.fill(&Shape::disc(x, y, 2.5, 2.5), 0xFF1B2735);
    c.fill(&Shape::disc(x, y, 2.0, 2.0), Paint::Down(y - 2.0, 0xFFC3CFD6, y + 2.0, 0xFF6A7C8B));
    c.fill(&Shape::disc(x, y, 0.9, 0.9), 0xFF14202C);
}

/// A helmet that somebody took off, with its middle on (0, 0).
pub fn helmet(p: &mut Pen) {
    p.fill(Shape::disc(0.0, 0.0, 5.4, 5.2), Paint::Down(-5.2, 0xFFF0F3F3, 5.0, 0xFF8497A6));
    p.fill(Shape::disc(1.2, 0.2, 3.9, 3.7), Paint::Down(-4.0, 0xFF22334A, 4.0, 0xFF3E566C));
    p.fill(Shape::curve(&[(-1.2, -0.8), (-0.2, -2.4), (1.6, -2.9)], 0.7), 0x90F2F8FA);
    p.fill(Shape::round(-4.4, 4.0, 8.8, 1.7, 0.8), 0xFFB3C0C9);
}

// ── The lounge ──────────────────────────────────────────────────

/// The back wall with its low window, and the soft floor.
pub fn lounge_wall(c: &mut Canvas, s: Skin, w: f32, (top, floor, h): (f32, f32, f32), slot: Option<(f32, f32)>) {
    let mut all = vec![vec![(0.0, top), (w, top), (w, floor), (0.0, floor)]];
    let (up, high) = (top + 5.6, floor - top - 13.0);
    let hole = slot.map(|(from, to)| pill_points(from, up, to - from, high, high / 2.0));
    if let Some(hole) = &hole {
        all.push(hole.iter().rev().copied().collect());
    }
    c.fill(&Shape::outlines(all), Paint::Down(top, lo(s.wall(), 0.12), floor, lo(s.wall(), 0.04)));
    if let Some(mut hole) = hole {
        hole.push(hole[0]);
        c.fill(&Shape::line(&hole, 1.6), s.hull());
    }
    c.fill(&Shape::rect(0.0, top, w, 5.0), Paint::Down(top, alpha(SHADOW, 0.30), top + 5.0, alpha(SHADOW, 0.0)));
    c.fill(&Shape::rect(0.0, floor - 1.6, w, 1.6), lo(s.wall(), 0.34));
    c.fill(&Shape::rect(0.0, floor, w, h - floor), Paint::Down(floor, lo(s.floor(), 0.08), h, hi(s.floor(), 0.04)));
    c.fill(&Shape::rect(0.0, floor, w, 4.0), Paint::Down(floor, alpha(SHADOW, 0.22), floor + 4.0, alpha(SHADOW, 0.0)));
}

const FABRIC: Rgb = 0xFF5F7E93;

pub fn sofa(c: &mut Canvas, x: f32, y: f32) {
    let y = y - 1.0;
    c.haze((x - 20.0, y - 4.0, 40.0, 5.0), 2.0, 5.0, alpha(SHADOW, 0.45));
    c.fill(&Shape::round(x - 15.0, y - 4.0, 30.0, 3.8, 1.0), 0xFF2B3946);
    c.fill(
        &Shape::round(x - 23.0, y - 20.0, 46.0, 17.0, 7.0),
        Paint::Down(y - 20.0, hi(FABRIC, 0.12), y - 4.0, lo(FABRIC, 0.38)),
    );
    c.fill(
        &Shape::round(x - 18.6, y - 11.6, 37.2, 7.0, 2.6),
        Paint::Down(y - 11.6, hi(FABRIC, 0.24), y - 4.6, lo(FABRIC, 0.18)),
    );
    c.fill(&Shape::rect(x - 0.2, y - 11.4, 0.4, 6.4), alpha(SHADOW, 0.25));
}

/// A shell on one foot; `m` is 1 when it looks to the right.
pub fn armchair(c: &mut Canvas, s: Skin, x: f32, y: f32, m: f32) {
    room::ground_shadow(c, x, y - 0.6, 9.0);
    let p = &mut Pen::new(c, x, y);
    let p = &mut p.scale(m, 1.0);
    p.fill(Shape::disc(-1.0, -0.8, 6.6, 1.4), s.body());
    p.fill(Shape::rect(-2.0, -6.4, 2.0, 5.8), lo(s.body(), 0.2));
    let shell = [
        (-13.4, -25.0),
        (-10.4, -27.0),
        (-7.0, -17.0),
        (-3.0, -11.4),
        (4.6, -10.4),
        (10.4, -11.4),
        (10.8, -7.6),
        (5.0, -5.0),
        (-4.0, -4.8),
        (-9.0, -7.6),
        (-12.0, -16.0),
    ];
    p.fill(Shape::blob(&shell), Paint::Down(-27.0, s.edge(), -5.0, s.body()));
    let seat = [(-10.0, -23.0, 3.0), (-7.0, -14.0, 3.4), (-1.0, -10.6, 3.6), (7.0, -10.6, 3.2)];
    p.fill(Shape::limb(&seat), Paint::Down(-24.0, hi(FABRIC, 0.10), -9.0, lo(FABRIC, 0.28)));
}

pub fn low_table(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    room::ground_shadow(c, x, y, 7.0);
    c.fill(&Shape::rect(x - 0.9, y - 9.0, 1.8, 8.4), lo(s.body(), 0.2));
    c.fill(&Shape::disc(x, y - 0.8, 4.6, 1.2), s.body());
    c.fill(&Shape::disc(x, y - 8.8, 9.0, 2.2), s.body());
    c.fill(&Shape::disc(x, y - 9.6, 9.0, 2.2), Paint::Across(x - 9.0, s.edge(), x + 9.0, s.shell()));
}

pub fn pouf(c: &mut Canvas, x: f32, y: f32) {
    room::ground_shadow(c, x, y, 8.4);
    c.fill(
        &Shape::round(x - 9.0, y - 10.0, 18.0, 10.0, 4.4),
        Paint::Down(y - 10.0, hi(FABRIC, 0.20), y, lo(FABRIC, 0.38)),
    );
    c.fill(&Shape::rect(x - 8.6, y - 5.2, 17.2, 0.4), alpha(SHADOW, 0.25));
}

/// Asleep until there are tokens again: in a pod of glass, under a blanket. The head is on the side of `m`.
pub fn pod(c: &mut Canvas, s: Skin, x: f32, y: f32, m: f32, look: &Look) {
    c.haze((x - 20.0, y - 2.4, 40.0, 3.0), 1.5, 4.0, 0x80060A14);
    let foot = [(x - 9.0, y - 9.0), (x + 9.0, y - 9.0), (x + 13.0, y - 0.6), (x - 13.0, y - 0.6)];
    c.fill(&Shape::poly(&foot), Paint::Down(y - 9.0, s.body(), y, lo(s.body(), 0.35)));
    let p = &mut Pen::new(c, x, y - 17.0);
    let p = &mut p.scale(m, 1.0);
    let p = &mut p.turn((0.0, 0.0), -0.16);
    // The shell, the cold inside, who sleeps, and the glass.
    p.fill(Shape::round(-24.4, -9.8, 48.8, 19.6, 9.8), Paint::Down(-10.0, s.edge(), 10.0, lo(s.body(), 0.1)));
    p.fill(Shape::round(-22.4, -7.8, 44.8, 15.6, 7.8), Paint::Down(-8.0, 0xFF1F3A50, 8.0, 0xFF6E9DB4));
    p.fill(Shape::round(-19.0, 2.8, 38.0, 4.2, 2.1), 0xFFD3E0E5);
    p.fill(Shape::round(10.0, 0.6, 9.4, 4.0, 1.9), 0xFFEEF3F4);
    look.paint(&mut p.turn((0.0, 0.0), FRAC_PI_2).scale(-1.0, 1.0).shift(-0.4, 17.6), Pose::Stand(2), Arm::Down);
    let blanket = [
        (-20.0, 3.6),
        (-19.6, -2.6),
        (-14.0, -4.6),
        (-4.0, -4.6),
        (4.0, -5.2),
        (7.6, -3.8),
        (8.4, 0.6),
        (7.4, 5.0),
        (-10.0, 5.6),
    ];
    p.fill(Shape::blob(&blanket), Paint::Down(-5.0, 0xFFC5D6DE, 6.0, 0xFF7E9BAC));
    p.fill(Shape::curve(&[(-13.0, -4.0), (-11.4, 0.0), (-12.0, 4.6)], 0.4), alpha(SHADOW, 0.16));
    p.fill(Shape::curve(&[(-3.0, -4.2), (-1.6, 0.4), (-2.4, 4.8)], 0.4), alpha(SHADOW, 0.16));
    p.fill(Shape::round(-22.4, -7.8, 44.8, 15.6, 7.8), Paint::Down(-8.0, 0x40D6EBF3, 8.0, 0x107FB0C8));
    p.fill(Shape::curve(&[(-19.0, -2.4), (-16.6, -5.2), (-12.0, -6.4), (2.0, -6.5)], 0.9), 0xA0F2FAFC);
}

/// The same where there is no room to lie down: it stands.
pub fn high_pod(c: &mut Canvas, s: Skin, x: f32, y: f32, look: &Look) {
    room::ground_shadow(c, x, y, 12.0);
    c.fill(
        &Shape::round(x - 11.4, y - 4.0, 22.8, 5.0, 2.0),
        Paint::Down(y - 4.0, s.body(), y + 1.0, lo(s.body(), 0.35)),
    );
    let shell = |c: &mut Canvas, d: f32, paint: Paint| {
        c.fill(&Shape::round(x - 11.0 + d, y - 45.0 + d, 22.0 - d * 2.0, 43.0 - d * 2.0, 11.0 - d), paint);
    };
    shell(c, 0.0, Paint::Across(x - 11.0, s.edge(), x + 11.0, lo(s.body(), 0.1)));
    shell(c, 1.9, Paint::Down(y - 44.0, 0xFF1F3A50, y - 3.0, 0xFF6E9DB4));
    look.paint(&mut Pen::new(c, x, y - 4.6).scale(0.84, 0.84), Pose::Stand(0), Arm::Down);
    // The cold in it comes up to the shoulders.
    let cold = Shape::corners(x - 9.1, y - 27.0, 18.2, 23.1, [2.0, 2.0, 9.1, 9.1]);
    c.fill(&cold, Paint::Down(y - 27.0, 0x60C5D6DE, y - 18.0, 0xE8B4CAD5));
    shell(c, 1.9, Paint::Down(y - 44.0, 0x38D6EBF3, y - 3.0, 0x107FB0C8));
    c.fill(&Shape::curve(&[(x - 6.8, y - 22.0), (x - 7.0, y - 34.0), (x - 4.4, y - 39.6)], 0.9), 0xA0F2FAFC);
}

/// Bad luck for one person: a few small stones with cold tails. They come down slowly, only here.
/// For who stands they are higher and closer together, because the deck is above them.
pub fn meteors(c: &mut Canvas, s: Skin, (x, y): (f32, f32), stands: bool, t: f64) {
    for (n, (dx, up, r)) in
        [(-8.0, 38.0, 1.1), (-1.6, 41.4, 0.9), (4.4, 37.4, 1.3), (10.6, 40.8, 1.0)].into_iter().enumerate()
    {
        let (up, fall) = if stands { (44.0 + (up - 39.4) * 0.4, 0.2) } else { (up, 0.7) };
        let on = ((t * 0.8 + (n * 3) as f64) % 6.0) as f32;
        // It comes and goes in the air.
        let (down, seen) = (on * fall, ease(on * 1.4) * ease((6.0 - on) * 1.4));
        let (mx, my) = (x + dx - down * 0.6, y - up + down);
        let tail = [(mx - r * 0.3, my - r * 0.9), (mx + 4.4 + r, my - 6.4 - r), (mx + r * 0.9, my + r * 0.2)];
        c.fill(&Shape::poly(&tail), Paint::Down(my - 6.4 - r, 0x00CFE4F0, my, alpha(0xFFDCEBF3, 0.78 * seen)));
        let r = r * 1.25;
        c.fill(
            &Shape::disc(mx, my, r, r),
            Paint::Down(my - r, alpha(s.by(0xFFB3A79E, 0xFF94857A), seen), my + r, alpha(0xFF4A423C, seen)),
        );
    }
}

/// A petal or a leaf in the air, around (0, 0).
pub fn petal(p: &mut Pen, colour: Rgb) {
    let half = [(0.0, -2.0), (0.9, -0.7), (0.7, 0.8), (0.0, 1.8)];
    let all: Vec<_> = half.into_iter().chain(half[1..3].iter().rev().map(|(x, y)| (-x, *y))).collect();
    p.fill(Shape::blob(&all), Paint::Across(-0.9, hi(colour, 0.15), 0.9, lo(colour, 0.25)));
    p.fill(Shape::line(&[(0.0, -1.6), (0.0, 2.6)], 0.24), lo(colour, 0.4));
}

/// A table for ping-pong around `x`. To play alone, one half of it stands up.
pub fn pong(c: &mut Canvas, s: Skin, x: f32, y: f32, alone: bool) {
    let y = y - 2.0;
    let felt = 0xFF40707F;
    let (from, to) = if alone { (-9.0, 14.0) } else { (-27.0, 27.0) };
    c.haze((x + from + 2.0, y - 5.0, to - from - 4.0, 6.0), 3.0, 5.0, alpha(SHADOW, 0.4));
    for dx in [from + 5.0, to - 4.0] {
        c.fill(&Shape::line(&[(x + dx, y - 13.0), (x + dx, y - 0.6)], 1.4), lo(s.body(), 0.25));
        c.fill(&Shape::round(x + dx - 3.4, y - 1.4, 6.8, 1.6, 0.7), s.body());
    }
    let on = |u: f32, v: f32| (x + if u < 0.0 { -from * u } else { to * u } * (1.0 - 0.09 * v), y - 14.0 - 9.0 * v);
    let line = 0xFFDCE6E8;
    if alone {
        let up = [on(1.0, 0.0), on(1.0, 1.0), (on(1.0, 1.0).0 + 0.4, y - 45.0), (on(1.0, 0.0).0 + 1.2, y - 37.0)];
        c.fill(&Shape::poly(&up), Paint::Down(y - 45.0, hi(felt, 0.20), y - 14.0, lo(felt, 0.10)));
        c.fill(&Shape::line(&[up[1], up[2], up[3], up[0]], 0.7), line);
    }
    c.fill(
        &Shape::poly(&[on(-1.0, 0.0), on(-1.0, 1.0), on(1.0, 1.0), on(1.0, 0.0)]),
        Paint::Down(y - 23.0, felt, y - 14.0, hi(felt, 0.14)),
    );
    c.fill(&Shape::rect(x + from, y - 14.0, to - from, 1.3), lo(felt, 0.45));
    for (a, b) in [
        ((-0.98, 0.05), (0.98, 0.05)),
        ((-0.98, 0.95), (0.98, 0.95)),
        ((-0.98, 0.05), (-0.98, 0.95)),
        ((-0.98, 0.5), (0.98, 0.5)),
    ] {
        c.fill(&Shape::line(&[on(a.0, a.1), on(b.0, b.1)], 0.4), alpha(line, 0.8));
    }
    if !alone {
        let net = [(x - 0.3, y - 13.6), (x - 0.3, y - 17.0), (x + 0.4, y - 26.0), (x + 0.4, y - 23.0)];
        c.fill(&Shape::poly(&net), alpha(line, 0.5));
        c.fill(&Shape::line(&[net[1], net[2]], 0.6), line);
    }
}

pub fn tv(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    c.haze((x - 14.0, y - 2.0, 28.0, 3.0), 1.5, 4.0, alpha(SHADOW, 0.45));
    c.fill(&Shape::round(x - 12.0, y - 2.6, 24.0, 2.6, 1.2), Paint::Down(y - 2.6, s.shell(), y, s.body()));
    c.fill(&Shape::rect(x - 1.6, y - 12.0, 3.2, 10.0), lo(s.body(), 0.2));
    c.fill(&Shape::round(x - 20.6, y - 34.2, 41.2, 24.2, 1.8), Paint::Down(y - 34.0, s.edge(), y - 10.0, s.body()));
    c.fill(&Shape::rect(x - 19.2, y - 32.8, 38.4, 21.4), Paint::Down(y - 33.0, 0xFF22324A, y - 11.0, 0xFF152033));
    let shine = [(x + 2.0, y - 32.8), (x + 13.0, y - 32.8), (x, y - 11.4), (x - 11.0, y - 11.4)];
    c.fill(&Shape::poly(&shine), 0x10DDE8EC);
}

/// The fish live in a ball of water, over a ring that keeps it in place.
pub fn water(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    room::ground_shadow(c, x, y, 9.0);
    let stand = [(x - 4.0, y - 8.0), (x + 4.0, y - 8.0), (x + 8.0, y), (x - 8.0, y)];
    c.fill(&Shape::poly(&stand), Paint::Down(y - 8.0, s.shell(), y, s.body()));
    c.fill(&Shape::disc(x, y - 9.0, 9.0, 2.4), s.body());
    c.fill(&Shape::disc(x, y - 9.8, 9.0, 2.4), s.edge());
    c.fill(&Shape::disc(x, y - 9.8, 7.0, 1.6), s.dark());
    c.bright(|c| {
        c.fill(&disc(x, y - 25.0, 12.0, 11.6), Paint::Down(y - 37.0, 0xFF7FB2C6, y - 13.0, 0xFF2D6580));
        c.fill(&Shape::curve(&[(x - 9.0, y - 28.0), (x - 7.0, y - 32.0), (x - 3.0, y - 34.6)], 1.2), 0xA0EAF6FA);
        for (dx, dy, r) in [(6.0, -30.0, 0.8), (7.4, -26.0, 0.5), (15.0, -34.0, 1.2)] {
            c.fill(&Shape::disc(x + dx, y + dy, r, r), 0x80D5ECF4);
        }
    });
}

pub fn fish(c: &mut Canvas, x: f32, y: f32, t: f64) {
    let fine = |v: f32| (v * 16.0).round() / 16.0;
    for (n, colour) in [(0, 0xFFD08A5E), (1, 0xFFE3D2AC), (2, 0xFFBFD0D9)] {
        let ((side, down), way) = room::swims(t, n, 12.0);
        let p = &mut Pen::new(c, x - 6.0 + fine(side), y - 29.0 + n as f32 * 4.0 + fine(down));
        let p = &mut p.scale(way, 1.0);
        let tail = Shape::poly(&[(-1.4, 0.0), (-2.8, -1.1), (-2.8, 1.1)]);
        p.fill(Shape::blob(&[(-1.6, 0.0), (0.0, -1.1), (1.9, 0.0), (0.0, 1.1)]).and(tail), colour);
    }
}

/// A bag to drink from, with a straw. Its middle is (0, 0).
fn pouch(p: &mut Pen, colour: Rgb) {
    p.fill(Shape::line(&[(0.6, -2.4), (1.4, -5.0)], 0.6), 0xFFF0F3F2);
    p.fill(Shape::round(-1.9, -2.7, 3.8, 5.4, 0.9), Paint::Across(-1.9, 0xFFEFF2F1, 1.9, 0xFFA9B6BE));
    p.fill(Shape::round(-1.3, -0.8, 2.6, 2.4, 0.4), colour);
}

pub fn coffee(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    c.haze((x - 11.0, y - 3.0, 22.0, 4.0), 1.5, 4.0, alpha(SHADOW, 0.45));
    c.fill(
        &Shape::corners(x - 11.0, y - 36.0, 22.0, 36.0, [5.0, 5.0, 1.6, 1.6]),
        Paint::Across(x - 11.0, s.shell(), x + 11.0, s.body()),
    );
    c.fill(&Shape::round(x - 7.4, y - 30.0, 14.8, 12.4, 2.0), s.dark());
    c.fill(&Shape::rect(x - 1.4, y - 30.0, 2.8, 2.6), s.edge());
    c.fill(&Shape::rect(x - 7.0, y - 12.0, 14.0, 0.5), alpha(SHADOW, 0.25));
    pouch(&mut Pen::new(c, x, y - 21.0), 0xFF8A5F43);
    pouch(&mut Pen::new(c, x - 6.4, y - 39.0), 0xFF8A5F43);
    pouch(&mut Pen::new(c, x - 1.6, y - 39.0), 0xFF6F93A4);
}

/// Friday from four o'clock: the drinks stand on a table, and one does not.
pub fn drinks(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    room::ground_shadow(c, x, y, 6.0);
    c.fill(&Shape::rect(x - 0.9, y - 22.0, 1.8, 21.0), lo(s.body(), 0.25));
    c.fill(&Shape::disc(x, y - 0.8, 4.6, 1.2), s.body());
    c.fill(&Shape::disc(x, y - 21.6, 8.6, 2.2), s.body());
    c.fill(&Shape::disc(x, y - 22.4, 8.6, 2.2), Paint::Across(x - 8.6, s.edge(), x + 8.6, s.shell()));
    // Closed glasses, or the beer is everywhere.
    for (dx, up, turn) in [(-5.8, 25.6, 0.0), (6.0, 25.2, 0.0), (2.4, 35.0, 0.5)] {
        let p = &mut Pen::new(c, x + dx, y - up);
        let p = &mut p.turn((0.0, 0.0), turn);
        p.fill(Shape::line(&[(0.4, -2.6), (1.4, -5.4)], 0.5), 0xFFF0F3F2);
        p.fill(Shape::disc(0.0, 0.0, 2.5, 3.2), Paint::Down(-3.0, 0xFFF1EBDC, -0.6, 0xFFC19A56));
        p.fill(Shape::curve(&[(-1.5, 0.8), (-1.6, -0.8), (-0.9, -2.0)], 0.5), 0x90FFFFFF);
    }
    c.fill(&Shape::disc(x, y - 22.8, 4.4, 1.2), 0xFFB9C4CA);
    for (dx, dy) in [(-2.4, 0.0), (0.0, 0.3), (2.0, 0.0), (-1.2, -1.5), (1.0, -1.5)] {
        c.fill(&Shape::disc(x + dx, y - 24.0 + dy, 1.15, 1.1), Paint::Down(y - 26.0, 0xFFA8713E, y - 22.6, 0xFF6B4326));
    }
}

/// A dome of glass over what stands there.
pub fn dome(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    let glass = Shape::corners(x - 14.6, y - 47.0, 29.2, 47.0, [14.6, 14.6, 1.0, 1.0]);
    c.fill(&glass, Paint::Across(x - 14.6, 0x38E4F0F4, x + 14.6, 0x18A9C6D4));
    let mut edge = vec![(x - 14.6, y)];
    edge.extend(
        (0..=20)
            .map(|n| (n as f32 / 20.0 * std::f32::consts::PI).sin_cos())
            .map(|(s, k)| (x - 14.6 * k, y - 32.4 - 14.6 * s)),
    );
    edge.push((x + 14.6, y));
    c.fill(&Shape::line(&edge, 0.5), 0x90EAF3F6);
    c.fill(&Shape::curve(&[(x - 11.6, y - 30.0), (x - 10.0, y - 37.0), (x - 5.6, y - 42.4)], 1.0), 0x90F4FAFB);
    c.fill(&Shape::round(x - 16.0, y - 1.6, 32.0, 2.8, 1.2), Paint::Down(y - 1.6, s.edge(), y + 1.2, s.body()));
}

// ── The display and the tanks ───────────────────────────────────

/// The mission display, with the same two figures as the whiteboard.
pub fn display(c: &mut Canvas, (x, y): (i32, i32), [day, all]: &[String; 2]) {
    const INK_DAY: Rgb = 0xFFE3EEF3;
    const INK_ALL: Rgb = 0xFF8FABBD;
    let (x, y, w) = (x as f32, y as f32 - 1.0, board::WIDTH as f32);
    c.haze((x + 1.0, y + 2.0, w - 2.0, 29.0), 2.0, 3.0, alpha(SHADOW, 0.4));
    c.in_light(|c| {
        c.fill(&Shape::round(x - 1.0, y - 1.0, w + 2.0, 31.0, 3.4), Paint::Down(y, 0xFFC6D0D5, y + 30.0, 0xFF74858F))
    });
    c.fill(&Shape::round(x, y, w, 29.0, 2.6), Paint::Down(y, 0xFF1A2B40, y + 29.0, 0xFF111D2D));
    c.fill(
        &Shape::poly(&[(x + 31.0, y + 0.4), (x + 40.0, y + 0.4), (x + 28.0, y + 28.6), (x + 19.0, y + 28.6)]),
        0x0CFFFFFF,
    );
    let (cx, cy) = (x + 8.4, y + 8.6);
    c.fill(&ring(cx, cy, 3.1, 0.8), INK_DAY);
    c.fill(&Shape::line(&[(cx, cy - 1.8), (cx, cy), (cx + 1.4, cy + 0.6)], 0.75), INK_DAY);
    let ever = (0..=28).map(|n| n as f32 / 28.0 * TAU).map(|t| (cx + 3.9 * t.cos(), y + 20.4 + 1.9 * (2.0 * t).sin()));
    c.fill(&Shape::line(&ever.collect::<Vec<_>>(), 0.85), INK_ALL);
    board::write(c, day, x + w - 4.0, y + 4.8, INK_DAY);
    board::write(c, all, x + w - 4.0, y + 16.6, INK_ALL);
}

/// The oxygen: one tank for each limit, in the colour of the account. How full it is, is what is left.
pub fn tanks(c: &mut Canvas, s: Skin, docks: &[Dock], limits: &[(Limit, Rgb)]) {
    for row in docks.chunk_by(|a, b| a.y == b.y) {
        let ends = row.iter().map(|d| (d.x, d.x + d.width()));
        let (from, to) = ends.fold((i32::MAX, 0), |(a, b), (from, to)| (a.min(from), b.max(to)));
        let (x, y, w) = (from as f32, (row[0].y + battery::BASE) as f32, (to - from) as f32);
        c.haze((x + 1.0, y + 2.6, w - 2.0, 1.8), 0.9, 2.4, alpha(SHADOW, 0.45));
        c.in_light(|c| {
            // A rail holds them to the wall.
            c.fill(&Shape::round(x, y - 9.4, w, 1.5, 0.7), Paint::Down(y - 9.4, s.edge(), y - 7.9, s.body()));
            c.fill(&Shape::round(x, y, w, 3.4, 1.4), Paint::Down(y, s.shell(), y + 3.4, lo(s.body(), 0.15)));
        });
    }
    for dock in docks {
        let colour = tone(limits[dock.first].1);
        let y = (dock.y + battery::BASE) as f32;
        let plate = Shape::round(dock.x as f32 + 1.6, y - 1.1, dock.width() as f32 - 5.2, 1.5, 0.5);
        c.fill(&plate, Paint::Down(y - 1.1, hi(colour, 0.12), y + 0.4, lo(colour, 0.2)));
        for (i, x) in dock.cells() {
            let limit = &limits[i].0;
            let (from, end) = battery::window(dock.y, limit.period);
            let (x, wide) = (x as f32 + 0.9, battery::CELL);
            let metal = if limit.period == Period::Fable { 0xFFCFC3A4 } else { 0xFF8E9FAC };
            let round = |from: Rgb| Paint::Across(x, hi(from, 0.26), x + wide, lo(from, 0.44));
            let cx = x + wide / 2.0;
            // The valve, the round shoulder and the wall.
            c.fill(&Shape::rect(cx - 0.7, from - 4.6, 1.4, 2.4), round(0xFF5F7282));
            c.fill(&Shape::round(cx - 2.0, from - 5.4, 4.0, 1.3, 0.6), round(0xFF9FB0BC));
            c.fill(&Shape::corners(x, from - 3.0, wide, end - from + 4.0, [3.2, 3.2, 0.8, 0.8]), round(metal));
            c.fill(&Shape::rect(x + 0.5, from, wide - 1.0, end - from), 0xFF131E2B);
            let left = f32::from(limit.left()) / 100.0;
            if left > 0.0 {
                let deep = (left * (end - from)).max(1.0);
                let gas = Shape::rect(x + 0.5, end - deep, wide - 1.0, deep);
                c.fill(&gas, Paint::Across(x, hi(colour, 0.20), x + wide, lo(colour, 0.24)));
                c.fill(&Shape::rect(x + 0.5, end - deep, wide - 1.0, 0.5), hi(colour, 0.45));
            }
            c.fill(&Shape::rect(x + 1.2, from, 0.7, end - from), alpha(0xFFE8F0F2, 0.20));
        }
    }
}

// ── The cat, and the parcel ─────────────────────────────────────

/// The drone below the cat. It hangs at (x, y).
pub fn drone(c: &mut Canvas, s: Skin, x: f32, y: f32) {
    for m in [-1.0, 1.0] {
        c.fill(&Shape::line(&[(x + m * 6.0, y - 1.0), (x + m * 12.0, y - 2.0)], 1.5), 0xFF70828F);
        c.fill(&Shape::disc(x + m * 13.4, y - 2.2, 4.2, 1.4), Paint::Down(y - 3.6, 0xFFDCE3E6, y - 0.8, 0xFF6C7D8B));
        c.fill(&Shape::disc(x + m * 13.4, y - 2.6, 3.2, 0.8), 0xFF2E3C4A);
    }
    c.fill(&Shape::disc(x, y - 0.4, 10.0, 3.4), Paint::Down(y - 3.0, s.shell(), y + 3.0, lo(s.body(), 0.2)));
    c.fill(&Shape::disc(x, y - 2.0, 9.4, 2.4), Paint::Across(x - 9.4, 0xFFF0F3F2, x + 9.4, 0xFFBAC5CB));
}

/// A bowl of glass over the head of the cat, with its hat on top.
pub fn bowl(p: &mut Pen, x: f32, y: f32, season: Season) {
    let y = y - 0.4;
    p.fill(Shape::disc(x, y, 5.9, 5.7), 0x30CFE6F0);
    p.fill(ring(x, y, 5.8, 0.4), 0xC0E6F1F5);
    p.fill(Shape::curve(&[(x - 4.2, y - 0.8), (x - 3.3, y - 3.2), (x - 1.2, y - 4.5)], 0.9), 0xB0F4FAFB);
    p.fill(Shape::round(x - 3.9, y + 4.4, 7.8, 1.7, 0.8), Paint::Down(y + 4.4, 0xFFDDE4E7, y + 6.1, 0xFF93A3AE));
    if season != Season::Valentine {
        season.hat(&mut p.shift(x, y - 5.4));
    }
}

/// A new version of this program: a crate with straps. It stands on (0, 0).
pub fn crate_(p: &mut Pen) {
    p.fill(Shape::round(-6.4, -9.4, 12.8, 9.4, 1.6), Paint::Down(-9.4, 0xFFE3E7E6, 0.0, 0xFF93A2AC));
    for x in [-3.6, 2.4] {
        p.fill(Shape::rect(x, -9.4, 1.2, 9.4), 0xFF4F6B80);
    }
    p.fill(Shape::round(-1.7, -6.8, 3.4, 4.2, 0.4), 0xFFF6F7F4);
    let arrow =
        Shape::line(&[(0.0, -3.4), (0.0, -5.0)], 0.6).and(Shape::poly(&[(-1.1, -4.7), (1.1, -4.7), (0.0, -6.2)]));
    p.fill(arrow, 0xFF3F7E60);
}
