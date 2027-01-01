//! The room: the city behind the windows, the floor, the furniture, and above all the light. It is
//! painted once and copied for each picture. The map of the light stays with the picture, so that who
//! walks into the light of a lamp gets that light.

use std::f64::consts::TAU;
use std::rc::Rc;
use std::sync::LazyLock;

use crate::draw::{Canvas, Light, Paint, Pen, Rgb, Shape, alpha, hash, hi, lo, mix, tone};
use crate::feed::{Act, Limit};
use crate::motion::{drift, ease, rem};
use crate::office::{CORRIDOR, Half, Plan, Rest, Spot};
use crate::season::Season;
use crate::shelf::{self, Net};
use crate::tokens::Tokens;
use crate::{battery, board, props, screen};

/// Where the sun is: its height in steps (below 0 at night), and if it is past noon.
#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub struct Sun {
    height: i32,
    pub past_noon: bool,
}

impl Sun {
    /// The sun above the Netherlands, for a local time in Unix seconds.
    pub fn at(local: i64) -> Self {
        let (day, hour) = (local.div_euclid(86400) as f64, local.rem_euclid(86400) as f64 / 3600.0);
        let tilt = -0.409 * ((day + 10.0) / 365.25 * TAU).cos();
        let turn = (hour - 12.67) / 24.0 * TAU;
        let height = 0.788 * tilt.sin() + 0.616 * tilt.cos() * turn.cos();
        Self { height: (height.clamp(-0.2, 0.25) * 60.0).round() as i32, past_noon: turn > 0.0 }
    }

    /// Daylight from 0 to 1.
    pub fn light(self) -> f32 {
        let t = ((self.height + 6) as f32 / 18.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// The red of the morning and of the evening.
    pub fn red(self) -> f32 {
        (1.0 - (self.height as f32 - 1.0).abs() / 8.0).max(0.0)
    }
}

pub const WALL: Rgb = 0xFF3B4C5C;
const WALNUT: Rgb = 0xFF805A43;
const STEEL: Rgb = 0xFF2B333E;
const SHADOW: Rgb = 0xFF060A14;
/// The light of a lamp, of a window in the city, and of who needs you. A lamp is pale, so that nothing
/// else has the colour of the last one.
const WARM: Rgb = 0xFFFFDDB4;
const HOME: Rgb = 0xFFFFD08A;
pub const AMBER: Rgb = 0xFFFFA526;
const WIN_TOP: f32 = 7.0;
/// Under the windows is a low wall.
const LOW: f32 = 13.0;

// ── The light ───────────────────────────────────────────────────

/// `c` is red, green and blue: how much it adds.
pub struct Lamp {
    at: (f32, f32),
    size: (f32, f32),
    c: [f32; 3],
}

pub fn lamp(at: (f32, f32), size: (f32, f32), c: Rgb, strength: f32) -> Lamp {
    Lamp { at, size, c: [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0 * strength) }
}

fn light_map(p: &Plan, sun: Sun, lamps: &[Lamp]) -> Light {
    let halved = if p.fine < 2.0 { 0 } else { 1 };
    let step = 1 << halved;
    let f = p.fine / step as f32;
    let (wide, high) = [p.w, p.h].map(|v| ((v as f32 * p.fine).ceil() as usize).div_ceil(step)).into();
    let day = sun.light();
    let sky: [f32; 3] = [(0.36, 1.13), (0.42, 1.12), (0.62, 1.10)].map(|(n, d)| n + (d - n) * day);
    let red = [0.12, -0.03, -0.16].map(|c| c * sun.red());
    let floor = p.floor() as f32;
    // Darker to the sides and the corners.
    let side = |v: usize, most: i32| (v as f32 / f / most as f32 * 2.0 - 1.0).abs().powi(3);
    let sides: Vec<f32> = (0..wide).map(|x| side(x, p.w)).collect();
    let mut map = Vec::with_capacity(wide * high);
    for row in 0..high {
        let (y, up) = (row as f32 / f, side(row, p.h) * 0.7);
        let deep = ((y - floor) / (p.h as f32 - floor)).clamp(0.0, 1.0);
        let far = if y < floor { 0.70 + 0.22 * y / floor } else { 1.06 - (0.30 - 0.16 * day) * deep.powf(0.75) };
        let here = [0, 1, 2].map(|n| (sky[n] + red[n]) * far);
        map.extend(sides.iter().map(|x| {
            let corner = 1.0 - (0.20 - 0.12 * day) * (x + up).min(1.3);
            here.map(|c| c * corner)
        }));
    }
    lit_by(map, lamps, (f, wide, halved))
}

/// The light of the sky with that of the lamps. `f` is the number of its points in a unit.
pub fn lit_by(mut map: Vec<[f32; 3]>, lamps: &[Lamp], (f, wide, halved): (f32, usize, usize)) -> Light {
    let high = map.len() / wide;
    for l in lamps {
        let from = |v: f32, most: usize| ((v * f).max(0.0) as usize).min(most);
        for yy in from(l.at.1 - l.size.1, high)..from(l.at.1 + l.size.1, high) {
            let dy = (yy as f32 / f - l.at.1) / l.size.1;
            for xx in from(l.at.0 - l.size.0, wide)..from(l.at.0 + l.size.0, wide) {
                let dx = (xx as f32 / f - l.at.0) / l.size.0;
                let t = (1.0 - dx * dx - dy * dy).max(0.0);
                let at = &mut map[yy * wide + xx];
                (0..3).for_each(|n| at[n] += l.c[n] * t * t);
            }
        }
    }
    let map = map.iter().map(|c| c.iter().fold(0, |all, v| all << 8 | ((v * 128.0) as u32).min(255))).collect();
    Light { halved, wide, map }
}

// ── The room ────────────────────────────────────────────────────

/// `used` are the places of somebody: those have a lamp on. `calls` are the desks of who needs you, and
/// `plays` the places of who has time for a game. `asleep` is the number of threads that you snoozed.
pub fn paint(
    c: &mut Canvas,
    p: &Plan,
    (sun, season, drinks): (Sun, Season, bool),
    [used, calls, plays, helped]: [&[Spot]; 4],
    (newer, asleep): (bool, usize),
    limits: &[(Limit, Rgb)],
    (tokens, net): (Option<&Tokens>, &Net),
) {
    let (day, floor) = (sun.light(), p.floor() as f32);
    let dusk = 1.0 - day;
    // The desks with a lamp above them: the place, how wide, and the light.
    let mut hanging: Vec<(f32, f32, i32, Option<bool>)> = vec![];
    let mut hidden = vec![];
    for i in 0..p.regular + p.tables.len() as i32 {
        let ((x, y), view) = (p.desk(i), p.faces(i));
        let on = |i: i32| used.contains(&Spot::Desk(i)).then(|| calls.contains(&Spot::Desk(i)));
        let light = match view {
            2 => on(i).max(on(i + 1)),
            3 => continue,
            _ => on(i),
        };
        hanging.push((x as f32, y as f32, view, light));
        hidden.push(helped.contains(&Spot::Desk(i)));
    }
    let mut lamps = vec![];
    for &(x, y, view, light) in &hanging {
        match light {
            Some(true) => {
                // Less by day, or all in it has the same yellow.
                lamps.push(lamp((x, y - 14.0), (54.0, 39.0), AMBER, 0.74 - 0.36 * day));
                lamps.push(lamp((x, y - 16.0), (84.0, 58.0), AMBER, 0.12 - 0.03 * day));
                // By day too: it takes the other colours away from the sun.
                let mut only = lamp((x, y - 14.0), (60.0, 43.0), AMBER, 0.0);
                only.c = [0.03, -0.11, -0.27].map(|c| c * day);
                lamps.push(only);
            }
            Some(false) => {
                let wide = if view == 2 { 74.0 } else { 54.0 };
                lamps.push(lamp((x, y - 15.0), (wide, 38.0), WARM, 0.18 + 0.46 * dusk));
            }
            None => {}
        }
    }
    for t in &p.tables {
        let wide = 80.0 * t.benches as f32;
        lamps.push(lamp(
            (t.x as f32 + 40.0 + wide / 2.0, t.y as f32 - 26.0),
            (wide * 0.72, 50.0),
            WARM,
            0.15 + 0.49 * dusk,
        ));
    }
    let things: Vec<_> = things(p, (season, drinks), plays).collect();
    for (extra, x, y, on) in things.iter().filter(|e| e.3) {
        if let (true, Some((colour, much))) = (*on, extra.glow()) {
            lamps.push(lamp((*x as f32, *y as f32 - 14.0), (52.0, 38.0), colour, much * (0.36 + 0.38 * dusk)));
        }
    }
    // The lamps to read by.
    let reading: Vec<(f32, f32, bool)> = (0..p.sofas())
        .filter(|i| stands(p, used, *i))
        .filter_map(|i| {
            let ((x, y), on) = (p.lounge(i), |i| used.contains(&Spot::Sofa(i)));
            match p.rest(i) {
                Rest::Sofa if i % p.lounge_cols == 0 => Some((x as f32 - 24.0, y as f32 - 9.0, on(i))),
                Rest::Chat(Half::Left) => Some(((x + p.sofa_w / 2) as f32, y as f32 - 12.0, on(i) || on(i + 1))),
                _ => None,
            }
        })
        .collect();
    for (x, y, _) in reading.iter().filter(|r| r.2) {
        lamps.push(lamp((x + 14.0, y - 8.0), (52.0, 34.0), WARM, 0.24 + 0.40 * dusk));
    }
    if let Some(s) = &p.shelf {
        let wide = s.width() as f32;
        lamps.push(lamp((s.x as f32 + wide / 2.0, s.y as f32 + 16.0), (wide * 0.7, 40.0), 0xFFD9CDBE, 0.46 * dusk));
    }
    if let Some((x, y)) = p.board {
        lamps.push(lamp((x as f32 + 50.0, y as f32 + 12.0), (110.0, 40.0), 0xFFD9CDBE, 0.50 * dusk));
    }
    let pier = p.pier();
    lamps.push(lamp((pier, 40.0), (26.0, 40.0), WARM, 0.12 + 0.34 * dusk));
    lamps.push(lamp((16.0, floor - 20.0), (30.0, 46.0), WARM, 0.10 + 0.34 * dusk));
    c.light = Some(Rc::new(light_map(p, sun, &lamps)));

    c.lit = true;
    // The parts that stay the same when somebody sits down.
    let size = (p.w, p.h, p.floor(), p.lounge_y);
    c.same(format_args!("ground {size:?}"), |c| ground(c, p));
    c.lit = false;
    // No sun on the floor in the light of who needs you.
    let dark: Vec<f32> = hanging.iter().filter(|h| h.3 == Some(true) && first(p, h.1)).map(|h| h.0).collect();
    sunlight(c, p, sun, &dark);
    c.same(format_args!("city {size:?} {sun:?} {season:?}"), |c| {
        city(c, p, sun, season);
        if season.snows() {
            drifts(c, p, day);
        }
    });
    homes(c, p, sun, asleep);
    c.lit = true;
    c.same(format_args!("wall {size:?} {sun:?} {season:?}"), |c| {
        wall(c, p);
        garland(c, p, season, dusk);
        door(c, p, false);
    });
    clock_case(c, pier);
    for table in &p.tables {
        rug(c, table.x as f32, table.y as f32, table.benches, table.colour);
    }

    // The furniture from the back to the front.
    for i in 0..p.regular + p.tables.len() as i32 {
        let (free, (x, y)) = (!used.contains(&Spot::Desk(i)), p.desk(i));
        let (fx, fy) = (x as f32, y as f32);
        let view = p.faces(i);
        if free && view == 0 && i < p.regular {
            empty_chair(c, p, i);
        }
        match view {
            0 => desk(c, fx, fy + 2.0, true),
            1 => {
                desk(c, fx, fy - 8.0, false);
                monitor(c, fx, fy);
            }
            2 => table(c, fx, fy),
            _ => {}
        }
        if free && view != 0 {
            empty_chair(c, p, i);
        }
    }
    for table in &p.tables {
        benches(c, table.x as f32, table.y as f32, table.benches);
    }
    for desk in 0..p.regular {
        let (i, row) = (desk % p.cols, desk / p.cols);
        if p.faces(desk) == 3 || (i + row) % 2 == 0 {
            continue;
        }
        // The first one leaves the way free.
        let aside = if i == 0 { 5 } else { 0 };
        let (x, y) = ((CORRIDOR + i * p.cell_w + aside) as f32, p.desk(desk).1 as f32 - 9.0);
        if i == 0 && p.lounge_y as f32 - y < 40.0 {
            continue; // The big plant stands there.
        }
        plant(c, x, y, if row % 2 == 0 { Leaf::Snake } else { Leaf::Rubber }, 0.86, desk as u64);
    }
    plant(c, 7.0, p.lounge_y as f32 - 5.0, Leaf::Fig, 1.12, 3);
    if season == Season::Sinterklaas {
        ground_shadow(c, 6.0, floor + 10.0, 5.0);
        props::shoe(&mut Pen::new(c, 5.6, floor + 10.0));
    }
    if newer {
        let (x, y) = p.parcel();
        ground_shadow(c, x as f32, y as f32, 7.0);
        props::parcel(&mut Pen::new(c, x as f32, y as f32));
    }
    lounge_rugs(c, p, used);
    for &(x, y, on) in &reading {
        reading_lamp(c, x, y, on, dusk);
    }
    lounge(c, p, used);
    for (extra, x, y, on) in &things {
        extra.paint(c, *x as f32, *y as f32, *on);
    }
    c.lit = false;
    battery::shelves(c, &p.docks);
    for dock in &p.docks {
        dock.paint(c, limits);
    }
    if let (Some(at), Some(tokens)) = (p.board, tokens) {
        board::paint(c, at, &board::figures(tokens));
    }
    if let Some(s) = &p.shelf {
        shelf::paint(c, s, net, day);
    }

    // The lamps, and their light in the air. Only the first row is below the ceiling.
    for (&(x, y, view, light), hidden) in hanging.iter().zip(hidden) {
        if first(p, y) {
            pendant(c, x, y - 57.0, view == 2, light, dusk);
        } else if !hidden {
            desk_lamp(c, x, y, view, light, dusk);
        }
    }
    for (extra, x, y, on) in &things {
        if let (true, Some((colour, much))) = (*on, extra.glow()) {
            c.shine((*x as f32, *y as f32 - 26.0), (40.0, 34.0), colour, much * (0.02 + 0.07 * dusk));
        }
    }
    // The pale light of the windows hangs in the room.
    for (from, to) in panes(p) {
        c.shine(
            ((from + to) / 2.0, floor - 24.0),
            ((to - from) * 0.62, 62.0),
            mix(0xFF50689A, 0xFFC9D6DA, day),
            0.07 + 0.05 * day,
        );
    }
    shafts(c, p, sun, &dark);
    c.grain();
}

/// Is this the floor of a desk in the first row?
fn first(p: &Plan, y: f32) -> bool {
    y < p.row(0) as f32 + 6.0
}

pub fn ground_shadow(c: &mut Canvas, x: f32, y: f32, half: f32) {
    c.haze((x - half, y - 1.6, half * 2.0, 2.6), 1.3, half * 0.32 + 1.0, alpha(SHADOW, 0.55));
}

/// A number for each flake of snow, and for each leaf.
static FLAKES: LazyLock<[u64; 70]> = LazyLock::new(|| std::array::from_fn(|n| hash(&format!("flake {n}"))));

/// The parts of the room that move by themselves. `t` counts seconds. A game without players is off.
/// `cuckoo`: a routine just started.
pub fn alive(c: &mut Canvas, p: &Plan, season: Season, plays: &[Spot], (local, t): (i64, f64), cuckoo: bool) {
    let (end, glass, inside) = (p.floor() as f32 - LOW, panes(p), indoors(p, season));
    let wires: Vec<_> = bays(p).filter(|_| season.lights() || season.hangs()).collect();
    // Outside: not in front of a frame, of the wire of a feast, or of a thing in the room.
    let outside = |x: f32, y: f32| {
        let clear = |(a, b): &(f32, f32)| *a < x && x < *b - 2.0 && (1.6..BAY - 1.6).contains(&((x - a) % BAY));
        let free = |(l, t, r, b): &(f32, f32, f32, f32)| x < *l || *r < x || y < *t || *b < y;
        let off_wire = |(a, wide): &(f32, f32)| {
            let t = (x - a) / wide;
            !(0.0..=1.0).contains(&t) || !(-0.7..2.3).contains(&(y - sag(*wide, t)))
        };
        WIN_TOP + 1.6 < y
            && y < end - 1.4
            && glass.iter().any(clear)
            && inside.iter().all(free)
            && wires.iter().all(off_wire)
    };
    let falls = season.falls();
    let count = if season.snows() { 70 } else { 14 };
    for ((n, h), colour) in FLAKES.iter().enumerate().take(count).zip(falls.iter().cycle()) {
        let (high, near) = ((end - WIN_TOP) as f64, n % 3);
        // What is near falls faster, and all of it goes a bit from side to side.
        let down = rem(t * [2.6, 1.7, 1.1][near] + rem((h >> 16) as f64, high), high);
        let aside = rem(t * 0.4 + n as f64, TAU).sin() as f32 * 1.2;
        let fine = |v: f32| (v * c.fine * 3.0).round() / (c.fine * 3.0);
        let (x, y) = (fine((h % p.w as u64) as f32 + aside), fine(WIN_TOP + down as f32));
        let (shape, colour) = if outside(x, y) {
            let (rx, ry) = if season.snows() { (0.55, 0.55) } else { (0.95, 0.6) };
            (Shape::disc(x, y, rx, ry), alpha(*colour, 0.75))
        } else {
            // Nothing to see, but the next picture has the same number of shapes: so `Canvas::again` finds what
            // changed without a search.
            (Shape::rect(n as f32, 0.0, 0.1, 0.1), 0)
        };
        c.in_soft_light(|c| c.fill(&shape, colour));
    }
    if season == Season::NewYear && Sun::at(local).light() < 0.3 {
        // One rocket at a time above each part of the city: it opens slowly and it fades.
        let t = t as i64;
        for i in 0..p.w as i64 / 90 {
            let (turn, age) = ((t + i * 5) / 9, (t + i * 5) % 9);
            let h = hash(&format!("rocket {i} {turn}"));
            let (x, y) = ((i * 90 + 20 + (h % 56) as i64) as f32, 18.0 + (h >> 8) as f32 % 9.0);
            let colour = [0xFFEFD08C, 0xFFDB8A78, 0xFF8FBAD4, 0xFFA3CBA8][(h >> 16) as usize % 4];
            let mut spark = |x: f32, y: f32, r: f32, a: f32| {
                if outside(x, y) {
                    c.fill(&Shape::disc(x, y, r, r), alpha(colour, a));
                }
            };
            match age {
                0 | 1 => {
                    (0..4).for_each(|n| spark(x, y + 14.0 - age as f32 * 7.0 + n as f32, 0.4, 0.8 - 0.2 * n as f32))
                }
                2..8 => {
                    let (open, a) = ((age - 1) as f32, 1.0 - (age - 2) as f32 * 0.15);
                    for ray in 0..42 {
                        let far = [4.6, 8.0, 10.6][ray % 3] * (1.0 - 0.62_f32.powf(open));
                        let (s, k) = (ray as f32 / 42.0 * TAU as f32).sin_cos();
                        spark(x + k * far, y + s * far * 0.9 + open * open * 0.08, 0.42, a);
                    }
                }
                _ => {}
            }
        }
    }
    clock_hands(c, p.pier(), local, cuckoo.then_some(0.5 + 0.5 * drift(t, 1.6, 3)));
    for (extra, x, y, _) in games(p, plays).filter(|e| e.3) {
        extra.alive(c, x as f32, y as f32, t);
    }
}

/// The windows, from left to right.
fn panes(p: &Plan) -> [(f32, f32); 2] {
    [(CORRIDOR as f32 + 8.0, p.pier() - 17.0), (p.pier() + 17.0, p.w as f32 + 8.0)]
}

/// The parts of the windows between two frames: the left side, and how wide.
fn bays(p: &Plan) -> impl Iterator<Item = (f32, f32)> {
    panes(p).into_iter().flat_map(|(from, to)| {
        let next = move |x: &f32| Some(x + BAY).filter(|x| *x < to - 4.0);
        std::iter::successors(Some(from).filter(|x| *x < to - 4.0), next).map(move |x| (x, BAY.min(to - x)))
    })
}

/// The things on the sill: the middle, half of the width, how high, and which one.
fn on_sill(p: &Plan) -> impl Iterator<Item = (f32, f32, f32, u64)> {
    let row = |i: i32| (CORRIDOR + i * p.cell_w) as f32;
    let all = [
        (row(1) - 12.0, 9.4, 10.0, 0),
        (row(2) - 5.0, 4.0, 7.0, 1),
        (row(4) + 8.0, 6.0, 11.0, 2),
        (row(5) + 14.0, 9.4, 10.0, 0),
    ];
    all.into_iter().filter(|(x, ..)| {
        let glass = panes(p).iter().any(|(from, to)| (from + 11.0..to - 11.0).contains(x));
        glass && *x < p.w as f32 - 10.0 && p.cols > 3
    })
}

/// Boxes around all that is in front of the glass, with the bar across it: left, top, right and end.
fn indoors(p: &Plan, season: Season) -> Vec<(f32, f32, f32, f32)> {
    let end = p.floor() as f32 - LOW;
    let mut all: Vec<_> = on_sill(p).map(|(x, half, high, _)| (x - half, end - high, x + half, end)).collect();
    all.extend(panes(p).map(|(from, to)| (from, WIN_TOP + 12.4, to, WIN_TOP + 14.5)));
    for i in (0..p.regular).filter(|i| p.faces(*i) != 3) {
        let (x, y) = p.desk(i);
        let (x, y) = (x as f32, y as f32 - 57.0);
        if first(p, y + 57.0) {
            let half = if p.faces(i) == 2 { 22.0 } else { 8.6 };
            all.extend([(x - half, y - 9.0, x + half, y + 2.4), (x - 1.0, 0.0, x + 1.0, y)]);
            if p.faces(i) == 2 {
                // Where its two cords come together.
                all.push((x - 8.6, y - 15.6, x + 8.6, y - 9.0));
            }
        }
    }
    if season.hangs() {
        all.extend(garlands(p).map(|(x, y)| (x - 5.4, y, x + 5.4, y + 7.6)));
    }
    all
}

// ── Walls and floor ─────────────────────────────────────────────

fn ground(c: &mut Canvas, p: &Plan) {
    let (w, floor, end) = (p.w as f32, p.floor() as f32, p.lounge_y as f32);
    // Smoked oak in long boards.
    c.fill(&Shape::rect(0.0, floor, w, end - floor), 0xFF8F7B68);
    let (mut y, mut row) = (floor, 0);
    while y < end {
        // Boards look wider when they are near.
        let high = 5.0 + 2.2 * (y - floor) / (end - floor);
        let mut x = -((hash(&format!("row {row}")) % 90) as f32);
        for n in 0.. {
            let h = hash(&format!("{row} {n}"));
            let long = 74.0 + (h % 70) as f32;
            let tone = mix(0xFF9A846E, 0xFF836F5E, (h >> 12 & 255) as f32 / 255.0);
            c.fill(&Shape::rect(x, y, long, high), Paint::Across(x, tone, x + long, mix(tone, 0xFF8C7763, 0.6)));
            // The grain of the wood.
            for line in 0..2 {
                let h = hash(&format!("{row} {n} {line}"));
                let (from, v) = (x + (h % 30) as f32, y + 1.0 + (h >> 8 & 255) as f32 / 255.0 * (high - 2.0));
                let to = (from + 18.0 + (h >> 16) as f32 % 34.0).min(x + long - 2.0);
                c.fill(&Shape::rect(from, v, to - from, 0.22), 0x1C2A1C14);
            }
            c.fill(&Shape::rect(x + long - 0.2, y, 0.35, high), 0x38101418);
            x += long;
            if x >= w {
                break;
            }
        }
        c.fill(&Shape::rect(0.0, y + high - 0.3, w, 0.35), 0x40101418);
        (y, row) = (y + high, row + 1);
    }
    // A step down to a carpet.
    c.fill(&Shape::rect(0.0, end, w, p.h as f32 - end), Paint::Down(end, 0xFF66827F, p.h as f32, 0xFF5A7472));
    c.fill(&Shape::rect(0.0, end - 1.2, w, 1.4), 0xFF9A7A60);
    c.fill(&Shape::rect(0.0, end + 0.2, w, 5.0), Paint::Down(end, alpha(SHADOW, 0.55), end + 5.2, alpha(SHADOW, 0.0)));
}

/// The sun falls through the windows on the floor, and the floor has a soft shine.
fn sunlight(c: &mut Canvas, p: &Plan, sun: Sun, dark: &[f32]) {
    let (floor, day) = (p.floor() as f32, sun.light());
    let glow = mix(mix(0xFF41557E, 0xFFC3CECB, day), 0xFFE0A070, sun.red() * 0.6);
    let lean = if sun.past_noon { 0.62 } else { -0.62 };
    let warm = mix(0xFFFFEBCB, 0xFFFFB27A, sun.red());
    for (from, to) in panes(p) {
        c.fill(
            &Shape::rect(from, floor, to - from, 34.0),
            Paint::Down(floor, alpha(glow, 0.15 - 0.08 * day), floor + 34.0, alpha(glow, 0.0)),
        );
    }
    for (x, wide) in bays(p).filter(|b| lit(b, lean, dark)) {
        let (near, far, wide) = (3.0, 62.0, wide - 2.4);
        let patch = [
            (x + 1.2 + lean * near, floor + near),
            (x + 1.2 + wide + lean * near, floor + near),
            (x + 1.2 + wide + lean * far + 1.0, floor + far),
            (x + 1.2 + lean * far - 1.0, floor + far),
        ];
        c.fill(
            &Shape::poly(&patch),
            Paint::Down(floor + near, alpha(warm, 0.42 * day), floor + far, alpha(warm, 0.04 * day)),
        );
    }
}

/// Does the sun through this part of the window stay away from the places in `dark`?
fn lit((x, wide): &(f32, f32), lean: f32, dark: &[f32]) -> bool {
    dark.iter().all(|at| (x + wide / 2.0 + lean * 26.0 - at).abs() > 52.0)
}

/// The same light in the air between the window and the floor.
fn shafts(c: &mut Canvas, p: &Plan, sun: Sun, dark: &[f32]) {
    let (floor, day) = (p.floor() as f32, sun.light());
    let lean = if sun.past_noon { 0.62 } else { -0.62 };
    let warm = mix(0xFFFFEBCB, 0xFFFFB27A, sun.red());
    for (x, wide) in bays(p).filter(|b| lit(b, lean, dark)) {
        let (wide, top, end) = (wide - 2.4, WIN_TOP + 14.0, floor + 40.0);
        let on = |y: f32| x + 1.2 + lean * (y - floor);
        for (a, b, from, to) in [(top, floor, 0.02, 0.07), (floor, end, 0.07, 0.0)] {
            c.fill(
                &Shape::poly(&[(on(a), a), (on(a) + wide, a), (on(b) + wide, b), (on(b), b)]),
                Paint::Down(a, alpha(warm, from * day), b, alpha(warm, to * day)),
            );
        }
    }
}

/// How wide one pane is.
const BAY: f32 = 28.0;

/// The city, in layers of haze.
fn city(c: &mut Canvas, p: &Plan, sun: Sun, season: Season) {
    let (day, red) = (sun.light(), sun.red());
    let (w, end) = (p.w as f32, p.floor() as f32 - LOW + 1.0);
    let high = mix(mix(0xFF0E1730, 0xFF6897B5, day), 0xFF66648A, red * 0.5);
    let low = mix(mix(0xFF454965, 0xFFBFCBCD, day), 0xFFDB946A, red * 0.8);
    let near = mix(mix(0xFF0B111F, 0xFF557587, day), 0xFF4C4258, red * 0.5);
    c.fill(&Shape::rect(0.0, 0.0, w, end), Paint::Down(0.0, high, end - 14.0, low));
    // Where the sun is, or was.
    c.shine((w * 0.70, end - 10.0), (150.0, 46.0), mix(0xFFC08A70, 0xFFFFE9CF, day), 0.22 + 0.10 * (1.0 - day));
    // Long clouds, hardly there.
    for n in 0..7 {
        let h = hash(&format!("cloud {n}"));
        let (x, y) = ((h % 560) as f32 - 20.0, 9.0 + (h >> 12) as f32 % 22.0);
        let wide = 50.0 + (h >> 24) as f32 % 60.0;
        c.haze((x, y, wide, 1.0), 0.5, 3.6, alpha(mix(low, 0xFFFFFFFF, 0.25 * day), 0.20));
    }
    if day < 0.4 {
        let (x, y) = (w * 0.845, 26.0);
        c.shine((x, y), (30.0, 24.0), 0xFFA9B4CC, 0.20);
        c.fill(&Shape::disc(x, y, 3.6, 3.6), alpha(0xFFC9CCCE, 0.80 * (1.0 - day)));
        c.fill(
            &Shape::disc(x - 1.0, y + 0.6, 1.0, 0.8).and(Shape::disc(x + 1.2, y - 1.0, 0.8, 0.7)),
            alpha(0xFF8E97AA, 0.5),
        );
    }
    if day < 0.5 {
        for n in 0..70 {
            let h = hash(&format!("star {n}"));
            let (x, y) = ((h % 5300) as f32 / 10.0, (h >> 16) as f32 % 26.0 + 2.0);
            c.fill(&Shape::disc(x, y, 0.28, 0.28), alpha(0xFFD5DEEA, (0.5 - y / 60.0) * (1.0 - day * 2.0)));
        }
    }
    for (n, (depth, least, more)) in [(0.24, 14.0, 17.0), (0.48, 9.0, 18.0), (0.84, 4.0, 14.0)].into_iter().enumerate()
    {
        let colour = mix(low, near, depth);
        let mut x = -((hash(&format!("street {n}")) % 9) as f32);
        for i in 0.. {
            let h = hash(&format!("house {n} {i}"));
            let wide = 6.0 + (h % 10) as f32 + n as f32;
            let up = least + more * ((h >> 8 & 255) as f32 / 255.0).powf(1.7);
            let top = end - up;
            let body = Paint::Down(top, colour, end + 2.0, mix(colour, low, 0.62));
            let kind = h >> 20 & 7;
            let shape = match kind {
                // A pointed roof, a tower with steps, and a mast.
                0 => Shape::poly(&[
                    (x, end),
                    (x, top + 3.0),
                    (x + wide / 2.0, top - 1.0),
                    (x + wide, top + 3.0),
                    (x + wide, end),
                ]),
                1 => Shape::rect(x, top + 5.0, wide, up).and(Shape::rect(x + wide * 0.22, top, wide * 0.56, up)),
                2 if up > least + more * 0.4 => {
                    Shape::rect(x, top, wide, up).and(Shape::rect(x + wide / 2.0 - 0.25, top - 7.0, 0.5, 8.0))
                }
                _ => Shape::rect(x, top, wide + 0.2, up),
            };
            c.fill(&shape, body);
            if season.snows() && kind > 1 {
                c.fill(&Shape::round(x, top - 0.7, wide, 1.1, 0.5), mix(colour, 0xFFF2F4F2, 0.35 + 0.45 * day));
            }
            // The side to the sun.
            if kind > 2 && day > 0.2 {
                c.fill(
                    &Shape::rect(x + wide - 1.6, top, 1.8, up),
                    Paint::Down(top, alpha(0xFFFFEBD5, 0.16 * day), end, alpha(0xFFFFEBD5, 0.0)),
                );
            }
            if n > 0 {
                let lit = mix(mix(colour, HOME, 0.44), mix(colour, 0xFFDCE6E8, 0.22), day);
                for (row, col) in (0..(up / 2.6) as i32).flat_map(|r| (0..(wide / 2.0) as i32).map(move |k| (r, k))) {
                    let h = hash(&format!("{n} {i} {row} {col}"));
                    let (wx, wy) = (x + 1.0 + col as f32 * 1.9, top + 6.4 + row as f32 * 2.6);
                    if h % 5 < 2 && wy < end - 1.0 && wx < x + wide - 1.2 {
                        c.fill(&Shape::rect(wx, wy, 0.8, 1.0), alpha(lit, 0.65));
                    }
                }
            }
            x += wide + if h >> 30 & 3 == 0 { 3.0 } else { 0.0 };
            if x > w {
                break;
            }
        }
        // Haze between one street and the next.
        c.fill(&Shape::rect(0.0, end - 22.0, w, 22.0), Paint::Down(end - 22.0, alpha(low, 0.0), end, alpha(low, 0.34)));
    }
}

/// Snow against the glass, on the sill outside.
fn drifts(c: &mut Canvas, p: &Plan, day: f32) {
    let end = p.floor() as f32 - LOW;
    for (x, wide) in bays(p).map(|(x, wide)| (x + 0.7, wide - 1.6)) {
        let up = |n: u64| end - 1.6 - (hash(&format!("drift {x} {n}")) % 100) as f32 / 60.0;
        let edge = [
            (x, end),
            (x, up(0) - 1.4),
            (x + wide * 0.3, up(1)),
            (x + wide * 0.7, up(2)),
            (x + wide, up(3) - 1.2),
            (x + wide, end),
        ];
        let snow = |dark: Rgb, light: Rgb| mix(dark, light, day);
        c.fill(
            &Shape::poly(&edge),
            Paint::Down(end - 4.0, snow(0xFF7C88A6, 0xFFDDE4E8), end, snow(0xFF4D5876, 0xFFAEBCC6)),
        );
    }
}

/// How far the wire of a feast hangs down, `t` from 0 to 1 between two frames.
fn sag(wide: f32, t: f32) -> f32 {
    WIN_TOP + 1.6 + t * (1.0 - t) * 14.0 * wide / BAY
}

/// Where the things of a feast hang on that wire.
fn garlands(p: &Plan) -> impl Iterator<Item = (f32, f32)> {
    bays(p).flat_map(|(x, wide)| {
        let two = [0.25, 0.75].map(|t| (x + t * wide, sag(wide, t)));
        two.into_iter().take(if wide < BAY * 0.7 { 0 } else { 2 })
    })
}

/// The wire with the lights of December, or with the things of a feast, from frame to frame.
fn garland(c: &mut Canvas, p: &Plan, season: Season, dusk: f32) {
    if !season.lights() && !season.hangs() {
        return;
    }
    for (x, wide) in bays(p) {
        let wire: Vec<_> = (0..=12).map(|i| i as f32 / 12.0).map(|t| (x + t * wide, sag(wide, t))).collect();
        c.fill(&Shape::line(&wire, 0.35), 0xFF1C2A28);
        if season.lights() {
            c.bright(|c| {
                let count = (wide / BAY * 6.0) as i32;
                for t in (0..count).map(|i| (i as f32 + 0.5) / count as f32) {
                    let (x, y) = (x + t * wide, sag(wide, t) + 0.9);
                    c.shine((x, y), (4.0, 4.0), HOME, 0.12 + 0.28 * dusk);
                    c.fill(&Shape::disc(x, y, 0.6, 0.8), mix(0xFFE8D2A8, 0xFFFFE6B4, dusk));
                }
            });
        }
    }
    if season.hangs() {
        for (n, (x, y)) in garlands(p).enumerate() {
            season.garland(&mut Pen::new(c, x, y), n);
        }
    }
}

fn wall(c: &mut Canvas, p: &Plan) {
    let (w, floor) = (p.w as f32, p.floor() as f32);
    let end = floor - LOW;
    let plaster = Paint::Down(0.0, lo(WALL, 0.18), floor, hi(WALL, 0.05));
    let [(a, b), (d, e)] = panes(p);
    for (from, to) in [(0.0, a), (b, d), (e, w)] {
        if to > from {
            c.fill(&Shape::rect(from, 0.0, to - from, floor), plaster);
        }
    }
    c.fill(&Shape::rect(0.0, 0.0, w, WIN_TOP), Paint::Down(0.0, lo(WALL, 0.55), WIN_TOP, lo(WALL, 0.35)));
    // The low wall with a deep sill, on which things stand.
    for (from, to) in [(a, b), (d, e)] {
        c.fill(&Shape::rect(from, end, to - from, LOW), Paint::Down(end, lo(WALL, 0.05), floor, lo(WALL, 0.30)));
        c.fill(
            &Shape::rect(from, end + 1.8, to - from, 2.6),
            Paint::Down(end + 1.8, alpha(SHADOW, 0.45), end + 4.4, alpha(SHADOW, 0.0)),
        );
        c.fill(
            &Shape::rect(from - 1.0, end - 0.6, to - from + 2.0, 2.4),
            Paint::Down(end - 0.6, 0xFFA98A70, end + 1.8, 0xFF6E5443),
        );
        // Slim frames of steel.
        c.fill(&Shape::rect(to - 1.2, WIN_TOP, 1.4, end - WIN_TOP - 0.6), 0xFF1E252F);
        c.fill(&Shape::rect(from, WIN_TOP - 0.4, to - from, 1.3), 0xFF1E252F);
        c.fill(&Shape::rect(from, WIN_TOP + 13.0, to - from, 0.9), 0xFF28313B);
    }
    for (x, _) in bays(p) {
        c.fill(
            &Shape::rect(x - 0.65, WIN_TOP, 1.3, end - WIN_TOP - 0.6),
            Paint::Across(x - 0.65, 0xFF3A4550, x + 0.65, 0xFF1E252F),
        );
    }
    c.fill(&Shape::rect(0.0, floor - 1.6, w, 1.6), lo(WALL, 0.55));
    c.haze((-6.0, floor - 1.0, w + 12.0, 2.0), 1.0, 4.5, alpha(SHADOW, 0.6));
    // On the sill.
    let y = end - 0.4;
    for (x, _, _, n) in on_sill(p) {
        let p = &mut Pen::new(c, x, y);
        match n {
            0 => {
                let backs = [0xFF6E4A3E, 0xFF8C8272, 0xFF3F5B66, 0xFF4C5A4C, 0xFF9A7A5C, 0xFF50455A];
                let mut left = -9.0;
                for i in 0..8 {
                    let h = hash(&format!("book {x} {i}"));
                    let (wide, high) = (1.5 + (h % 3) as f32 * 0.4, 6.0 + (h >> 4) as f32 % 3.0);
                    let back = backs[(h >> 9) as usize % 6];
                    p.fill(
                        Shape::round(left, -high, wide, high, 0.2),
                        Paint::Across(left, hi(back, 0.1), left + wide, lo(back, 0.25)),
                    );
                    left += wide + 0.15;
                }
            }
            1 => {
                props::toy(&mut p.scale(1.1, 1.1), 6 << 40);
            }
            _ => {
                for (dx, dy) in [(-4.0, -7.0), (-1.6, -9.4), (1.0, -8.4), (3.6, -6.4), (4.6, -3.4), (-4.8, -3.6)] {
                    p.fill(
                        Shape::limb(&[(0.0, -3.4, 0.8), (dx * 0.6, dy * 0.8, 2.0), (dx, dy, 0.5)]),
                        Paint::Down(-9.0, 0xFF7C9A7E, -2.0, 0xFF36524A),
                    );
                }
                props::pot(p, 2.6, 3.8, 0xFF8F6A58);
            }
        }
    }
}

pub fn door(c: &mut Canvas, p: &Plan, open: bool) {
    let (x, floor) = (CORRIDOR as f32 / 2.0 - 10.0, p.floor() as f32);
    let y = floor - 45.0;
    let was = std::mem::replace(&mut c.lit, true);
    c.fill(&Shape::rect(x - 1.6, y - 1.6, 23.2, 46.6), 0xFF26303B);
    let wood = Paint::Down(y, hi(WALNUT, 0.02), floor, lo(WALNUT, 0.42));
    // The light of the hall.
    let hall = Paint::Down(y, 0xFF8F7560, floor, 0xFF54433C);
    if open {
        c.bright(|c| c.fill(&Shape::rect(x, y, 20.0, 45.0), hall));
        c.fill(&Shape::poly(&[(x, y), (x + 6.0, y + 2.0), (x + 6.0, floor + 2.0), (x, floor)]), wood);
    } else {
        c.fill(&Shape::rect(x, y, 20.0, 45.0), wood);
        for n in 1..4 {
            c.fill(&Shape::rect(x + n as f32 * 5.0, y, 0.3, 45.0), 0x30101418);
        }
        c.bright(|c| c.fill(&Shape::rect(x + 12.2, y + 5.0, 3.6, 24.0), hall));
        c.fill(&Shape::line(&[(x + 17.6, y + 21.0), (x + 17.6, y + 27.0)], 0.8), 0xFFB59A78);
    }
    c.lit = was;
}

/// A wooden case with a round face, and the small house of the bird on top.
fn clock_case(c: &mut Canvas, x: f32) {
    let y = 27.0;
    c.haze((x - 8.0, y - 7.0, 17.0, 19.0), 2.0, 3.0, alpha(SHADOW, 0.45));
    c.fill(
        &Shape::poly(&[
            (x - 9.0, y - 7.0),
            (x, y - 14.5),
            (x + 9.0, y - 7.0),
            (x + 9.0, y + 10.0),
            (x - 9.0, y + 10.0),
        ]),
        Paint::Down(y - 14.0, hi(WALNUT, 0.12), y + 10.0, lo(WALNUT, 0.34)),
    );
    c.fill(&Shape::line(&[(x - 10.2, y - 5.8), (x, y - 14.6), (x + 10.2, y - 5.8)], 1.3), lo(WALNUT, 0.42));
    c.fill(&Shape::disc(x, y - 8.2, 2.2, 2.4), 0xFF1C1E24);
    c.fill(&Shape::disc(x, y + 1.6, 7.0, 7.0), 0xFF27303A);
    c.fill(&Shape::disc(x, y + 1.6, 6.3, 6.3), Paint::Down(y - 5.0, 0xFFCFCDC2, y + 8.0, 0xFFA9ABA6));
    for n in 0..12 {
        let (s, k) = (n as f32 / 12.0 * TAU as f32).sin_cos();
        c.fill(&Shape::line(&[(x + s * 5.4, y + 1.6 + k * 5.4), (x + s * 4.8, y + 1.6 + k * 4.8)], 0.35), 0xFF59616A);
    }
    // A swing below it.
    c.fill(&Shape::line(&[(x, y + 10.0), (x + 1.4, y + 18.0)], 0.4), 0xFF9A8468);
    c.fill(&Shape::disc(x + 1.5, y + 19.0, 1.7, 1.7), Paint::Down(y + 17.0, 0xFFC4A67E, y + 21.0, 0xFF75604A));
}

fn clock_hands(c: &mut Canvas, x: f32, local: i64, bird: Option<f32>) {
    let y = 28.6;
    let minutes = local.rem_euclid(86400) as f64 / 60.0;
    c.in_light(|c| {
        for (turn, long, wide) in [(minutes / 720.0, 3.1, 1.0), (minutes / 60.0, 4.8, 0.7)] {
            let (s, k) = (turn * TAU).sin_cos();
            c.fill(&Shape::line(&[(x, y), (x + s as f32 * long, y - k as f32 * long)], wide), 0xFF2A313A);
        }
        if let Some(bow) = bird {
            // It stands on a perch in front of its dark door, and looks to the right.
            let p = &mut Pen::new(c, x, y - 8.4);
            p.fill(Shape::disc(0.0, -1.0, 3.6, 3.8), 0xFF14171D);
            p.fill(Shape::line(&[(-2.6, 2.6), (3.0, 2.6)], 0.7), 0xFF9A8468);
            let p = &mut p.turn((0.0, 2.2), bow * 0.20);
            let blue = 0xFF7FA6BE;
            p.fill(Shape::poly(&[(-1.6, 0.2), (-5.2, 2.4), (-4.0, 0.0), (-2.0, -1.4)]), lo(blue, 0.35));
            let body = [(-2.4, 0.4), (-1.0, -1.8), (1.4, -2.2), (2.2, 0.0), (1.0, 2.2), (-1.0, 2.2)];
            p.fill(Shape::blob(&body), Paint::Down(-2.2, blue, 2.2, 0xFFD8D2C4));
            p.fill(Shape::disc(1.5, -3.0, 1.7, 1.6), hi(blue, 0.12));
            p.fill(Shape::poly(&[(2.9, -3.6), (5.0, -2.8), (2.9, -2.2)]), 0xFFC79A5C);
            p.fill(Shape::disc(1.9, -3.3, 0.34, 0.34), 0xFF14171D);
        }
    });
}

// ── Desks ───────────────────────────────────────────────────────

/// A desk with its front legs at `y`. With a `panel` it hides the legs of who sits behind it.
fn desk(c: &mut Canvas, x: f32, y: f32, panel: bool) {
    c.haze((x - 27.0, y - 8.0, 54.0, 9.0), 3.0, 5.0, alpha(SHADOW, 0.62));
    if panel {
        c.fill(
            &Shape::rect(x - 25.5, y - 14.0, 51.0, 11.0),
            Paint::Down(y - 14.0, lo(WALNUT, 0.50), y - 3.0, lo(WALNUT, 0.68)),
        );
    } else {
        for side in [-1.0, 1.0] {
            c.fill(&Shape::line(&[(x + side * 24.0, y - 14.0), (x + side * 24.0, y - 6.0)], 1.1), lo(STEEL, 0.4));
        }
    }
    for side in [-1.0, 1.0] {
        c.fill(
            &Shape::line(&[(x + side * 26.6, y - 14.0), (x + side * 26.6, y - 0.4)], 1.3),
            Paint::Down(y - 14.0, hi(STEEL, 0.12), y, lo(STEEL, 0.2)),
        );
    }
    top(c, x, y - 14.8, 29.0, 9.2);
}

/// The top of a desk: `y` is its front edge.
fn top(c: &mut Canvas, x: f32, y: f32, half: f32, deep: f32) {
    let board = [(x - half, y), (x - half + 1.8, y - deep), (x + half - 1.8, y - deep), (x + half, y)];
    c.fill(&Shape::poly(&board), Paint::Down(y - deep, hi(WALNUT, 0.06), y, hi(WALNUT, 0.24)));
    for n in 1..4 {
        let t = n as f32 / 4.0;
        c.fill(
            &Shape::line(&[(x - half + 3.0 + t * 9.0, y - deep * t), (x + half - 14.0 + t * 8.0, y - deep * t)], 0.25),
            alpha(lo(WALNUT, 0.5), 0.20),
        );
    }
    c.fill(&Shape::rect(x - half, y, half * 2.0, 1.5), Paint::Down(y, hi(WALNUT, 0.10), y + 1.5, lo(WALNUT, 0.34)));
}

/// The part of a desk that hides who sits behind it: x, y, width and height.
pub fn front((x, y): (i32, i32)) -> (i32, i32, i32, i32) {
    (x - 27, y - 22, 54, 24)
}

/// Where a point of the screen is, for who looks at the wall with the feet at (x, y).
fn straight((x, y): (f32, f32)) -> impl Fn(f32, f32) -> (f32, f32) {
    move |u, v| (x + (u - screen::W / 2.0) * 0.92, y - 46.0 + v * 0.92)
}

/// The same for a monitor around `x` on a table with its front legs at `y`: it is turned to you, and
/// the end near you is lower. `side` is -1 on the left side of the table.
pub fn slant((x, y): (f32, f32), side: f32) -> impl Fn(f32, f32) -> (f32, f32) {
    move |u, v| {
        let across = u / screen::W;
        let near = if side < 0.0 { across } else { 1.0 - across };
        (x - 7.6 + 15.2 * across, y - 46.5 + 3.6 * near + v / screen::H * (12.4 + 2.4 * near))
    }
}

const OFF: Rgb = 0xFF161D28;

pub fn frame(c: &mut Canvas, to: &dyn Fn(f32, f32) -> (f32, f32)) {
    let (w, h) = (screen::W, screen::H);
    c.fill(&Shape::round(-1.0, -0.9, w + 2.0, h + 2.0, 0.8).map(to), 0xFF2C3440);
    c.fill(&Shape::rect(0.0, 0.0, w, h).map(to), Paint::Down(to(0.0, 0.0).1, 0xFF25303D, to(0.0, h).1, OFF));
    c.fill(&Shape::poly(&[(12.0, 0.0), (19.0, 0.0), (10.0, h), (3.0, h)]).map(to), 0x12DDE8EC);
}

/// A monitor and a keyboard on the desk of who looks at the wall.
pub fn monitor(c: &mut Canvas, x: f32, y: f32) {
    c.haze((x - 6.0, y - 28.6, 12.0, 1.6), 0.8, 1.6, alpha(SHADOW, 0.5));
    c.fill(&Shape::round(x - 5.0, y - 29.2, 10.0, 1.6, 0.8), 0xFF4A5663);
    c.fill(&Shape::rect(x - 1.1, y - 33.0, 2.2, 4.2), 0xFF39434F);
    frame(c, &straight((x, y)));
    c.fill(&Shape::round(x - 8.0, y - 26.0, 14.0, 2.4, 0.5), Paint::Down(y - 26.0, 0xFF8F9AA2, y - 23.6, 0xFF6A747D));
    c.fill(&Shape::disc(x + 9.4, y - 24.8, 1.0, 1.3), 0xFF8F9AA2);
}

/// A table for two that look at each other, with their monitors turned to you a bit.
fn table(c: &mut Canvas, x: f32, y: f32) {
    c.haze((x - 37.0, y - 12.0, 74.0, 13.0), 4.0, 6.0, alpha(SHADOW, 0.62));
    for side in [-1.0, 1.0] {
        for (dx, up) in [(28.0, 5.0), (34.0, 0.4)] {
            c.fill(
                &Shape::line(&[(x + side * 31.0, y - 14.0), (x + side * dx, y - up)], 1.2),
                Paint::Down(y - 14.0, hi(STEEL, 0.12), y, lo(STEEL, 0.2)),
            );
        }
    }
    top(c, x, y - 14.8, 40.0, 14.6);
    for side in [-1.0, 1.0] {
        let cx = x + side * 18.0;
        c.haze((cx - 6.0, y - 21.0, 12.0, 1.8), 0.8, 2.0, alpha(SHADOW, 0.5));
        c.fill(&Shape::disc(cx, y - 20.8, 5.0, 1.2), 0xFF4A5663);
        c.fill(&Shape::rect(cx - 0.9, y - 31.0, 1.8, 10.0), 0xFF39434F);
        frame(c, &slant((cx, y), side));
        let keys = [(28.5, -18.2), (33.6, -18.2), (34.4, -23.4), (29.8, -23.4)];
        c.fill(
            &Shape::poly(&keys.map(|(dx, dy)| (x + side * dx, y + dy))),
            Paint::Down(y - 24.0, 0xFF7E8891, y - 18.0, 0xFF949FA6),
        );
    }
}

/// Show what somebody at (x, y) does, on the screen for this view. A laptop shows you its back, with a
/// sticker for the kind of work.
pub fn light_up(
    c: &mut Canvas,
    (x, y): (f32, f32),
    view: i32,
    act: Option<Act>,
    shirt: Rgb,
    show: impl Fn(&mut screen::Glass),
) {
    let glow = screen::glow(act);
    let much = if act.is_none() { 0.28 } else { 0.11 };
    match view {
        0 => {
            // Its light on who sits behind it.
            c.shine((x, y - 19.0), (11.0, 11.0), glow, much * 1.1);
            let lid = Shape::corners(x - 6.9, y - 15.4, 13.8, 9.4, [0.9, 0.9, 0.2, 0.2]);
            c.in_light(|c| {
                c.haze((x - 7.0, y - 5.4, 14.0, 1.2), 0.6, 1.4, alpha(SHADOW, 0.55));
                c.fill(&Shape::round(x - 7.4, y - 6.4, 14.8, 1.2, 0.5), 0xFF6E7983);
                c.fill(&lid, Paint::Down(y - 15.4, 0xFFA3AEB6, y - 6.0, 0xFF75818B));
            });
            match act {
                Some(act) => c.in_light(|c| screen::sticker(&mut Pen::new(c, x, y - 10.8), act, shirt)),
                None => {
                    c.fill(&lid, Paint::Down(y - 15.4, 0xFFFFC05A, y - 6.0, 0xFFF09A2C));
                    screen::ask(&mut Pen::new(c, x, y - 10.7));
                }
            }
        }
        1 => {
            show(&mut screen::Glass { c, to: &straight((x, y)) });
            c.shine((x, y - 34.0), (30.0, 20.0), glow, much);
        }
        _ => {
            let side = if view == 2 { -1.0 } else { 1.0 };
            show(&mut screen::Glass { c, to: &slant((x - side * 28.0, y), side) });
            c.shine((x - side * 20.0, y - 30.0), (22.0, 20.0), glow, much);
        }
    }
}

/// A chair that nobody sits in.
pub fn empty_chair(c: &mut Canvas, p: &Plan, i: i32) {
    let ((x, y), view) = (p.at(Spot::Desk(i)), p.faces(i));
    let (dx, dy) = [(3.0, -2.0), (4.0, -1.0), (1.0, 0.0), (-1.0, 0.0)][view as usize];
    c.in_light(|c| {
        chair_foot(c, x + dx, y + dy);
        chair(c, x + dx, y + dy, view);
    });
}

pub fn chair_foot(c: &mut Canvas, x: f32, y: f32) {
    small_chair_foot(c, x, y, 1.0);
}

/// The same with this size.
pub fn small_chair_foot(c: &mut Canvas, x: f32, y: f32, size: f32) {
    ground_shadow(c, x, y, 6.5 * size);
    let p = &mut Pen::new(c, x, y);
    let p = &mut p.scale(size, size);
    for dx in [-6.0, -3.4, 3.4, 6.0] {
        let dy = if f32::abs(dx) > 4.0 { -1.0 } else { 0.4 };
        p.fill(Shape::line(&[(0.0, -2.8), (dx, dy)], 1.0), lo(STEEL, 0.15));
        p.fill(Shape::disc(dx, dy + 0.5, 0.8, 0.7), 0xFF161B24);
    }
    p.fill(Shape::line(&[(0.0, -9.0), (0.0, -2.4)], 1.4), Paint::Across(-0.7, 0xFF6B7682, 0.7, 0xFF2B333E));
}

/// An office chair: the part behind who sits in it (view 0, 2 and 3) or in front (view 1).
pub fn chair(c: &mut Canvas, x: f32, y: f32, view: i32) {
    small_chair(c, x, y, view, 1.0);
}

/// The same with this size.
pub fn small_chair(c: &mut Canvas, x: f32, y: f32, view: i32, size: f32) {
    let p = &mut Pen::new(c, x, y);
    let p = &mut p.scale(size, size);
    const CLOTH: Rgb = 0xFF46535F;
    let seat = Paint::Down(-11.4, hi(CLOTH, 0.10), -8.4, lo(CLOTH, 0.45));
    match view {
        0 => {
            p.fill(
                Shape::round(-5.8, -24.0, 11.6, 13.0, 3.0),
                Paint::Down(-24.0, hi(CLOTH, 0.10), -11.0, lo(CLOTH, 0.35)),
            );
            p.fill(Shape::round(-6.6, -11.4, 13.2, 3.0, 1.4), seat);
        }
        1 => {
            p.fill(Shape::round(-6.6, -11.0, 13.2, 3.0, 1.4), seat);
            p.fill(Shape::rect(-0.9, -13.0, 1.8, 4.0), STEEL);
            p.fill(
                Shape::corners(-5.7, -21.0, 11.4, 9.4, [2.6, 2.6, 3.4, 3.4]),
                Paint::Down(-21.0, hi(CLOTH, 0.18), -11.6, lo(CLOTH, 0.32)),
            );
            p.fill(Shape::line(&[(-3.6, -20.4), (3.6, -20.4)], 0.5), alpha(0xFFDDE8EC, 0.22));
        }
        _ => {
            let m = if view == 2 { 1.0 } else { -1.0 };
            p.fill(Shape::round(-6.0, -11.2, 12.0, 2.9, 1.3), seat);
            p.fill(Shape::curve(&[(-m * 4.4, -9.6), (-m * 6.4, -12.6), (-m * 6.2, -17.0)], 1.0), STEEL);
            p.fill(
                Shape::limb(&[(-m * 5.4, -13.0, 2.0), (-m * 5.8, -18.0, 2.3), (-m * 6.6, -23.0, 1.7)]),
                Paint::Down(-24.0, hi(CLOTH, 0.14), -12.0, lo(CLOTH, 0.32)),
            );
        }
    }
}

/// A lamp on a desk: at the right end of it, or in the middle of a table for two.
fn desk_lamp(c: &mut Canvas, x: f32, y: f32, view: i32, light: Option<bool>, dusk: f32) {
    let (metal, steel) = if light == Some(true) { (0xFF5B4630, 0xFF6B5638) } else { (0xFF3B4E49, 0xFF55636A) };
    let colour = if light == Some(true) { AMBER } else { WARM };
    let much = match light {
        Some(true) => 0.24,
        Some(false) => 0.06 + 0.13 * dusk,
        None => 0.0,
    };
    let bulb = if light.is_some() { mix(0xFFDCCDB2, 0xFFF6E2C0, dusk) } else { lo(metal, 0.4) };
    if view == 2 {
        let y = y - 25.6;
        c.in_light(|c| {
            c.haze((x - 4.4, y - 0.6, 8.8, 1.6), 0.8, 1.6, alpha(SHADOW, 0.5));
            c.fill(&Shape::disc(x, y, 3.8, 1.1), steel);
            c.fill(&Shape::rect(x - 0.45, y - 17.0, 0.9, 17.0), steel);
            c.fill(
                &Shape::corners(x - 8.6, y - 19.6, 17.2, 3.2, [1.8, 1.8, 0.3, 0.3]),
                Paint::Down(y - 19.6, hi(metal, 0.22), y - 16.4, lo(metal, 0.2)),
            );
        });
        c.bright(|c| {
            c.fill(&Shape::round(x - 7.8, y - 16.6, 15.6, 0.8, 0.4), bulb);
            if much > 0.0 {
                c.beam(x, (y - 16.0, 7.8), (y + 6.0, 17.0), colour, much);
            }
        });
        return;
    }
    // Its foot is at the back of the desk, and its head comes to the middle.
    let (x, y) = (x + 21.6, y - [18.4, 28.6][view as usize]);
    c.in_light(|c| {
        c.haze((x - 3.4, y - 0.5, 6.8, 1.4), 0.7, 1.4, alpha(SHADOW, 0.5));
        c.fill(&Shape::disc(x, y, 2.9, 0.9), steel);
        c.fill(&Shape::limb(&[(x, y - 0.4, 0.8), (x + 3.2, y - 8.6, 0.8), (x - 3.4, y - 14.8, 0.8)]), steel);
        c.fill(&Shape::disc(x + 3.2, y - 8.6, 0.8, 0.8), lo(steel, 0.3));
        let head = [(-1.0, -1.6), (1.4, -1.5), (3.0, 2.6), (-3.8, 2.6)];
        c.fill(
            &Shape::poly(&head.map(|(dx, dy)| (x - 4.0 + dx, y - 15.0 + dy))),
            Paint::Across(x - 7.8, hi(metal, 0.24), x - 1.0, lo(metal, 0.24)),
        );
    });
    c.bright(|c| {
        c.fill(&Shape::round(x - 7.4, y - 12.7, 6.0, 0.7, 0.35), bulb);
        if much > 0.0 {
            c.beam(x - 4.4, (y - 12.2, 3.2), (y + 3.6, 8.6), colour, much);
        }
    });
}

/// A lamp above a desk. `light` is none when it is off, and true for who needs you.
fn pendant(c: &mut Canvas, x: f32, y: f32, long: bool, light: Option<bool>, dusk: f32) {
    let call = light == Some(true);
    let colour = if call { AMBER } else { WARM };
    let cord = Paint::Down(0.0, 0xFF141A22, y - 10.0, 0xC0141A22);
    let half = if long { 21.0 } else { 7.6 };
    c.bright(|c| {
        if long {
            // Two cords come together in one.
            let knot = y - 15.0;
            c.fill(&Shape::line(&[(x - 17.0, y - 2.0), (x, knot), (x + 17.0, y - 2.0)], 0.4), 0xC0141A22);
            c.fill(&Shape::rect(x - 0.22, 0.0, 0.44, knot), cord);
        } else {
            c.fill(&Shape::rect(x - 0.22, 0.0, 0.44, y - 5.0), cord);
        }
        let strength = match light {
            Some(true) => 0.22,
            Some(false) => 0.04 + 0.06 * dusk,
            None => 0.0,
        };
        if strength > 0.0 {
            c.beam(x, (y, half * 0.92), (y + 60.0, half + if long { 18.0 } else { 24.0 }), colour, strength);
            c.shine((x, y + 1.0), (half + 10.0, 11.0), colour, strength * 1.2);
        }
    });
    let metal = if call { 0xFF5B4630 } else { 0xFF33443F };
    c.in_light(|c| {
        if long {
            c.fill(
                &Shape::round(x - half, y - 2.4, half * 2.0, 2.4, 0.7),
                Paint::Down(y - 2.4, hi(metal, 0.18), y, lo(metal, 0.3)),
            );
        } else {
            let shade = [
                (x - 7.6, y),
                (x - 6.8, y - 2.9),
                (x - 3.9, y - 5.3),
                (x - 1.2, y - 6.2),
                (x - 0.9, y - 7.8),
                (x + 0.9, y - 7.8),
                (x + 1.2, y - 6.2),
                (x + 3.9, y - 5.3),
                (x + 6.8, y - 2.9),
                (x + 7.6, y),
            ];
            c.fill(&Shape::poly(&shade), Paint::Across(x - 7.0, hi(metal, 0.20), x + 7.0, lo(metal, 0.42)));
        }
    });
    if light.is_some() {
        let core = if call { 0xFFFFD98A } else { mix(0xFFDCCDB2, 0xFFF6E2C0, dusk) };
        c.fill(&Shape::round(x - half + 0.5, y - 0.4, half * 2.0 - 1.0, if long { 0.9 } else { 1.5 }, 0.7), core);
    } else {
        c.in_light(|c| c.fill(&Shape::round(x - half + 0.5, y - 0.4, half * 2.0 - 1.0, 0.9, 0.5), 0xFF59646C));
    }
}

/// One rug joins the leader's desk to the little desks of the team.
fn rug(c: &mut Canvas, x: f32, y: f32, benches: usize, colour: Rgb) {
    let (left, top, w, h) = (x - 38.0, y - 65.0, 82.0 + 80.0 * benches as f32, 73.0);
    let wool = mix(0xFF646B70, tone(colour), 0.20);
    c.haze((left + 0.6, top + 1.4, w - 1.0, h), 3.0, 1.6, alpha(SHADOW, 0.5));
    c.fill(&Shape::round(left, top, w, h, 2.0), Paint::Down(top, wool, top + h, lo(wool, 0.10)));
    // A fringe at both ends.
    for n in 0..24 {
        let v = top + 1.8 + n as f32 * (h - 3.6) / 23.0;
        for (a, b) in [(left, left - 1.9), (left + w, left + w + 1.9)] {
            c.fill(&Shape::line(&[(a, v), (b, v + 0.3)], 0.5), mix(0xFFA7A49A, tone(colour), 0.2));
        }
    }
    let trim = mix(0xFFA7A9AB, tone(colour), 0.45);
    let (l, t, r, b) = (left + 2.4, top + 2.4, left + w - 2.4, top + h - 2.4);
    for (a, b) in [((l, t), (r, t)), ((r, t), (r, b)), ((r, b), (l, b)), ((l, b), (l, t))] {
        c.fill(&Shape::line(&[a, b], 0.7), alpha(trim, 0.85));
    }
    let mut x = l + 5.0;
    while x < r - 3.0 {
        for y in [t + 3.0, b - 3.0] {
            let diamond = [(x - 2.4, y), (x, y - 1.3), (x + 2.4, y), (x, y + 1.3)];
            c.fill(&Shape::poly(&diamond), alpha(trim, 0.42));
        }
        x += 7.0;
    }
}

fn benches(c: &mut Canvas, x: f32, y: f32, benches: usize) {
    for bank in 0..benches {
        let middle = x + 80.0 * (bank as f32 + 1.0);
        for row in 0..3 {
            let seat = y - 48.0 + 20.0 * row as f32;
            for col in -2..=2 {
                let cx = middle + 16.0 * col as f32;
                c.fill(
                    &Shape::round(cx - 3.8, seat - 7.0, 7.6, 9.0, 2.2),
                    Paint::Down(seat - 7.0, 0xFF52606D, seat + 2.0, 0xFF333E4A),
                );
            }
            c.haze((middle - 37.0, seat + 6.0, 74.0, 4.0), 1.6, 2.6, alpha(SHADOW, 0.55));
            for dx in [-36.0, 36.0] {
                c.fill(&Shape::line(&[(middle + dx, seat + 7.0), (middle + dx, seat + 10.6)], 0.9), STEEL);
            }
            top(c, middle, seat + 6.6, 38.6, 5.4);
        }
    }
}

// ── The lounge ──────────────────────────────────────────────────

const SEATS: [Rgb; 3] = [0xFF8A5546, 0xFF496173, 0xFF5B6E5E];

/// The first two rows of the lounge always stand there. In the others you see only what somebody uses, so
/// that a high window is not a shop for furniture.
pub fn stands(p: &Plan, used: &[Spot], i: i32) -> bool {
    let on = |i: i32| used.contains(&Spot::Sofa(i));
    let other = match p.rest(i) {
        Rest::Chat(Half::Left) => i + 1,
        Rest::Chat(Half::Right) => i - 1,
        _ => i,
    };
    i / p.lounge_cols < 2 || on(i) || on(other)
}

/// One rug below each group: a sofa and the two armchairs next to it share theirs.
fn lounge_rugs(c: &mut Canvas, p: &Plan, used: &[Spot]) {
    for i in (0..p.sofas()).filter(|i| p.rest(*i) == Rest::Chat(Half::Left) && stands(p, used, *i)) {
        let (x, y) = p.lounge(i);
        let (x, y) = ((x + p.sofa_w / 2) as f32, y as f32 - 3.0);
        let shared = i % p.lounge_cols > 0 && p.rest(i - 1) == Rest::Sofa && stands(p, used, i - 1);
        let (from, to) = (if shared { x - 27.0 - p.sofa_w as f32 * 1.5 } else { x - 50.0 }, x + 50.0);
        let end = (y + 8.0).min(p.h as f32 - 2.5);
        c.haze((from + 1.0, y - 11.0, to - from - 2.0, end - y + 10.5), 9.0, 1.6, alpha(SHADOW, 0.4));
        for (n, colour) in [(0.0, 0xFF9A8876), (1.6, 0xFFB7A78F), (2.4, 0xFF9A8876)] {
            c.fill(
                &Shape::round(from + n * 1.5, y - 11.5 + n, to - from - n * 3.0, end - y + 11.5 - n * 2.0, 9.0),
                Paint::Down(y - 12.0, colour, y + 12.0, lo(colour, 0.12)),
            );
        }
    }
    for i in (0..p.sofas()).filter(|i| p.rest(*i) == Rest::Tv(Half::Left)) {
        let (x, y) = p.lounge(i);
        let (x, y) = ((x + p.sofa_w / 2) as f32, y as f32);
        let on = |u: f32, v: f32| (x + u * (44.0 - 3.0 * v), y + 5.0 - 27.0 * v);
        for (k, colour) in [(1.0, 0xFF87685C), (0.93, 0xFFA98E7C), (0.91, 0xFF87685C)] {
            let v = (1.0 - k) * 0.9;
            c.fill(
                &Shape::poly(&[on(-k, v), on(-k, 1.0 - v), on(k, 1.0 - v), on(k, v)]),
                Paint::Down(y - 22.0, colour, y + 5.0, lo(colour, 0.14)),
            );
        }
    }
}

fn lounge(c: &mut Canvas, p: &Plan, used: &[Spot]) {
    for i in (0..p.sofas()).filter(|i| stands(p, used, *i)) {
        let ((x, y), (px, _)) = (p.lounge(i), p.at(Spot::Sofa(i)));
        let (x, y) = (x as f32, y as f32);
        let colour = SEATS[(i + i / p.lounge_cols) as usize % 3];
        match p.rest(i) {
            Rest::Sofa => sofa(c, x, y, colour),
            Rest::Chat(half) => {
                if half == Half::Left {
                    coffee_table(c, x + (p.sofa_w / 2) as f32, y - 7.0);
                }
                armchair(c, px, y, if half == Half::Left { 1.0 } else { -1.0 }, colour);
            }
            Rest::Tv(_) if !used.contains(&Spot::Sofa(i)) => pouf(c, px, y),
            Rest::Solo if !used.contains(&Spot::Sofa(i)) => stool(c, px, y),
            Rest::Race if !used.contains(&Spot::Sofa(i)) => race_seat(c, px, y),
            _ => {}
        }
    }
}

/// A thin lamp that looks over a shoulder.
fn reading_lamp(c: &mut Canvas, x: f32, y: f32, on: bool, dusk: f32) {
    ground_shadow(c, x, y, 4.0);
    let p = &mut Pen::new(c, x, y);
    p.fill(Shape::disc(0.0, -0.6, 3.6, 1.0), 0xFF2B3038);
    p.fill(Shape::curve(&[(0.0, -1.0), (0.0, -30.0), (1.6, -36.0), (7.0, -38.0)], 0.8), 0xFF8F7A60);
    let p = &mut p.turn((8.6, -36.6), -0.35);
    p.fill(
        Shape::corners(4.6, -39.2, 8.0, 4.2, [3.6, 3.6, 0.3, 0.3]),
        Paint::Across(4.6, 0xFF6C7F78, 12.6, 0xFF2C3B38),
    );
    if on {
        p.c.lit = false;
        p.fill(Shape::round(4.9, -35.6, 7.4, 1.0, 0.5), mix(0xFFDCCDB2, 0xFFF6E2C0, dusk));
        p.c.shine((x + 10.0, y - 33.4), (15.0, 13.0), WARM, 0.04 + 0.13 * dusk);
        p.c.lit = true;
    }
}

fn sofa(c: &mut Canvas, x: f32, y: f32, colour: Rgb) {
    let y = y - 1.0;
    c.haze((x - 22.0, y - 4.0, 44.0, 5.0), 2.0, 5.0, alpha(SHADOW, 0.7));
    for dx in [-19.0, 19.0] {
        c.fill(&Shape::line(&[(x + dx, y - 3.0), (x + dx * 1.03, y - 0.2)], 1.0), 0xFF4A3529);
    }
    c.fill(
        &Shape::round(x - 20.0, y - 19.6, 40.0, 15.0, 3.0),
        Paint::Down(y - 20.0, hi(colour, 0.14), y - 6.0, lo(colour, 0.34)),
    );
    c.fill(&Shape::rect(x - 0.2, y - 19.0, 0.4, 9.0), alpha(SHADOW, 0.30));
    for dx in [-19.4, 0.2] {
        c.fill(
            &Shape::round(x + dx, y - 11.0, 19.2, 5.2, 1.7),
            Paint::Down(y - 11.0, hi(colour, 0.20), y - 5.8, lo(colour, 0.22)),
        );
    }
    c.fill(&Shape::round(x - 20.0, y - 6.2, 40.0, 3.6, 0.8), lo(colour, 0.40));
    for (dx, away) in [(-23.4, 0.0), (18.6, 0.14)] {
        c.fill(
            &Shape::corners(x + dx, y - 14.4, 4.8, 12.0, [2.2, 2.2, 0.8, 0.8]),
            Paint::Down(y - 14.4, lo(hi(colour, 0.18), away), y - 2.4, lo(colour, 0.36)),
        );
    }
    let pillow = if colour == SEATS[0] { 0xFFA79A84 } else { 0xFF8E5C4A };
    let p = &mut Pen::new(c, x - 14.0, y - 13.6);
    p.turn((0.0, 0.0), -0.22)
        .fill(Shape::round(-4.2, -3.8, 8.4, 7.6, 1.7), Paint::Down(-4.0, hi(pillow, 0.12), 4.0, lo(pillow, 0.25)));
}

/// A shell on thin legs; `m` is 1 when it looks to the right.
fn armchair(c: &mut Canvas, x: f32, y: f32, m: f32, colour: Rgb) {
    ground_shadow(c, x, y - 0.6, 10.0);
    let p = &mut Pen::new(c, x, y);
    let p = &mut p.scale(m, 1.0);
    for leg in [
        [(-6.0, -6.0), (-8.6, -0.2)],
        [(6.6, -6.0), (8.4, -0.2)],
        [(-3.0, -6.0), (-3.8, -2.0)],
        [(4.0, -6.0), (4.6, -2.0)],
    ] {
        p.fill(Shape::line(&leg, 0.95), 0xFF5D4333);
    }
    let shell = [
        (-12.4, -26.0),
        (-9.4, -26.6),
        (-6.4, -17.0),
        (-3.0, -10.6),
        (4.6, -9.4),
        (9.4, -9.4),
        (9.6, -6.4),
        (5.0, -5.0),
        (-4.0, -4.8),
        (-8.0, -7.6),
        (-10.6, -16.0),
    ];
    p.fill(Shape::blob(&shell), Paint::Down(-26.0, hi(colour, 0.20), -5.0, lo(colour, 0.36)));
    p.fill(
        Shape::limb(&[(-6.6, -14.6, 2.0), (0.0, -14.6, 1.9), (6.0, -14.0, 1.8)]),
        Paint::Down(-16.0, hi(colour, 0.10), -13.0, lo(colour, 0.3)),
    );
    p.fill(Shape::line(&[(6.2, -13.6), (6.8, -8.6)], 0.8), 0xFF5D4333);
}

/// Where the feet go of who sleeps in an armchair.
pub fn footstool(c: &mut Canvas, x: f32, y: f32) {
    ground_shadow(c, x, y, 5.4);
    for dx in [-3.8, 3.8] {
        c.fill(&Shape::line(&[(x + dx * 0.8, y - 4.6), (x + dx, y - 0.2)], 0.9), 0xFF5D4333);
    }
    c.fill(
        &Shape::round(x - 5.4, y - 7.6, 10.8, 3.8, 1.6),
        Paint::Down(y - 7.6, hi(SEATS[2], 0.16), y - 3.8, lo(SEATS[2], 0.36)),
    );
}

fn coffee_table(c: &mut Canvas, x: f32, y: f32) {
    ground_shadow(c, x, y, 8.6);
    for dx in [-6.0, 0.0, 6.0] {
        c.fill(&Shape::line(&[(x + dx * 0.7, y - 7.0), (x + dx, y - 0.4)], 0.9), 0xFF4A3529);
    }
    c.fill(&Shape::disc(x, y - 7.0, 10.0, 2.7), lo(WALNUT, 0.42));
    c.fill(&Shape::disc(x, y - 7.8, 10.0, 2.7), Paint::Across(x - 10.0, hi(WALNUT, 0.20), x + 10.0, lo(WALNUT, 0.06)));
    c.fill(&Shape::poly(&[(x - 6.4, y - 7.4), (x - 5.0, y - 9.2), (x + 0.6, y - 9.2), (x - 0.4, y - 7.4)]), 0xFF9AA6A8);
    c.fill(&Shape::poly(&[(x - 5.6, y - 8.0), (x - 4.4, y - 9.6), (x + 0.2, y - 9.6), (x - 0.8, y - 8.0)]), 0xFF6D4A40);
    props::pot(&mut Pen::new(c, x + 5.0, y - 7.6), 1.4, 3.0, 0xFFA7A094);
}

/// It hides the legs of who sits on it and looks away from you.
pub fn pouf(c: &mut Canvas, x: f32, y: f32) {
    ground_shadow(c, x, y, 9.0);
    let hide = 0xFF7A5748;
    c.fill(
        &Shape::blob(&[
            (x - 9.6, y - 5.0),
            (x - 7.6, y - 9.2),
            (x, y - 10.2),
            (x + 7.6, y - 9.2),
            (x + 9.6, y - 5.0),
            (x + 7.8, y - 0.8),
            (x, y),
            (x - 7.8, y - 0.8),
        ]),
        Paint::Down(y - 10.0, hi(hide, 0.18), y, lo(hide, 0.48)),
    );
    for dx in [-4.0, 0.0, 4.0] {
        c.fill(
            &Shape::curve(&[(x + dx * 0.4, y - 9.8), (x + dx * 1.25, y - 5.0), (x + dx * 0.9, y - 0.4)], 0.35),
            alpha(SHADOW, 0.26),
        );
    }
}

/// The stool at the piano, in front of who plays.
pub fn stool(c: &mut Canvas, x: f32, y: f32) {
    ground_shadow(c, x, y, 8.0);
    for dx in [-6.6, 6.6] {
        c.fill(&Shape::line(&[(x + dx, y - 9.0), (x + dx * 1.06, y - 0.2)], 1.2), 0xFF241F20);
    }
    c.fill(&Shape::round(x - 8.6, y - 11.4, 17.2, 3.6, 1.4), Paint::Down(y - 11.4, 0xFF6A4A40, y - 7.8, 0xFF33262A));
}

/// The seat of the driving simulator, from behind.
pub fn race_seat(c: &mut Canvas, x: f32, y: f32) {
    ground_shadow(c, x, y, 8.0);
    c.fill(&Shape::round(x - 7.4, y - 3.0, 14.8, 2.4, 0.9), 0xFF20252D);
    for dx in [-5.0, 5.0] {
        c.fill(&Shape::line(&[(x + dx, y - 6.0), (x + dx, y - 2.0)], 1.3), 0xFF2B313A);
    }
    let half = [(2.6, -19.4), (4.6, -18.2), (5.6, -14.4), (5.0, -10.6), (7.0, -8.0), (6.6, -4.6), (3.0, -3.8)];
    let all: Vec<_> = half.into_iter().chain(half.iter().rev().map(|(x, y)| (-x, *y))).collect();
    let back = Shape::blob(&all).map(|dx, dy| (x + dx, y + dy));
    c.fill(&back, Paint::Down(y - 19.0, 0xFF4A535F, y - 4.0, 0xFF232932));
    c.fill(&Shape::line(&[(x, y - 18.4), (x, y - 5.0)], 2.0), 0xFF8C5146);
    for dx in [-2.6, 2.6] {
        c.fill(&Shape::round(x + dx - 1.0, y - 16.6, 2.0, 2.2, 0.8), 0xFF1A1F27);
    }
}

/// How much the road of the simulator bends at this moment, from -1 (left) to 1.
pub fn bend(t: f64) -> f32 {
    drift(t, 5.6, 77) + 0.35 * drift(t, 3.7, 78)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Extra {
    Tree,
    Vase(Season),
    Olive,
    Pumpkins,
    Coffee,
    Tank,
    Cooler,
    Drinks,
    Plant,
    Snake,
    Lamp,
    Pong,
    Tv,
    Piano,
    Race,
}

/// All that stands in the lounge, and if it is on.
pub fn things(p: &Plan, today: (Season, bool), used: &[Spot]) -> impl Iterator<Item = (Extra, i32, i32, bool)> {
    let mut all: Vec<_> = extras(p, today).chain(games(p, used)).collect();
    all.sort_by_key(|e| e.2);
    all.into_iter()
}

/// What stands between the places.
fn extras(p: &Plan, (season, drinks): (Season, bool)) -> impl Iterator<Item = (Extra, i32, i32, bool)> {
    use Extra::*;
    let first = match season {
        Season::Sinterklaas | Season::Christmas | Season::NewYear => Tree,
        Season::Spring | Season::Valentine | Season::Easter | Season::KingsDay => Vase(season),
        Season::Summer => Olive,
        Season::Halloween => Pumpkins,
        Season::Winter | Season::Autumn => Plant,
    };
    // Nobody drinks water at the drinks.
    let water = if drinks { Drinks } else { Cooler };
    // Each with its place next to a neighbour, so that things stand in groups and nothing is too close.
    let mut all = if p.lounge_cols > 6 {
        vec![(first, 0), (Lamp, 0), (Plant, -1), (water, 5), (Plant, 12), (Snake, 0), (Plant, 6)]
    } else {
        vec![(first, 0), (water, -3), (Plant, 0), (Snake, 0)]
    };
    let gaps = (0..p.sofas()).filter(|i| {
        i % p.lounge_cols > 0
            && i / p.lounge_cols < 2
            && !matches!(p.rest(*i), Rest::Chat(Half::Right) | Rest::Tv(Half::Right) | Rest::Pong(Half::Right))
    });
    // The drinks have a place in each lounge, but not the place of a feast.
    let (count, at) = (gaps.clone().count(), if p.lounge_cols > 6 { 3 } else { 1 });
    if drinks && (2..=at).contains(&count) {
        // On the left of the piano, or on the right of it.
        all[count - 1] = (Drinks, if count == 2 { -7 } else { 5 });
    }
    gaps.enumerate().map(move |(n, i)| {
        let ((x, y), (what, near)) = (p.lounge(i), all.get(n).copied().unwrap_or(([Plant, Snake][n % 2], 0)));
        (what, x - p.sofa_w / 2 + near, y - 9, true)
    })
}

/// What people can do there.
fn games(p: &Plan, used: &[Spot]) -> impl Iterator<Item = (Extra, i32, i32, bool)> {
    (0..p.sofas()).filter_map(|i| {
        let ((x, y), on) = (p.lounge(i), |i| used.contains(&Spot::Sofa(i)));
        match p.rest(i) {
            Rest::Fish => Some((Extra::Tank, x + 8, y - 2, true)),
            Rest::Coffee => Some((Extra::Coffee, x + 8, y - 2, on(i))),
            Rest::Pong(Half::Left) => Some((Extra::Pong, x + p.sofa_w / 2, y - 2, true)),
            Rest::Solo => Some((Extra::Piano, x, y - 8, on(i))),
            Rest::Race => Some((Extra::Race, x, y - 9, on(i))),
            Rest::Tv(Half::Left) => Some((Extra::Tv, x + p.sofa_w / 2, y - 9, on(i) || on(i + 1))),
            _ => None,
        }
    })
}

impl Extra {
    /// The colour of its light, and how much.
    fn glow(self) -> Option<(Rgb, f32)> {
        Some(match self {
            Extra::Lamp => (WARM, 0.95),
            Extra::Tree => (WARM, 0.6),
            Extra::Pumpkins => (WARM, 0.4),
            Extra::Tank | Extra::Tv | Extra::Race => (0xFF7FB4CC, 0.6),
            Extra::Piano => (WARM, 0.55),
            _ => return None,
        })
    }

    pub fn paint(self, c: &mut Canvas, x: f32, y: f32, on: bool) {
        match self {
            Extra::Plant => plant(c, x, y, Leaf::Rubber, 0.92, x as u64),
            Extra::Snake => plant(c, x, y, Leaf::Snake, 0.95, x as u64),
            Extra::Olive => plant(c, x, y, Leaf::Olive, 1.0, 7),
            Extra::Lamp => {
                ground_shadow(c, x, y, 5.0);
                c.fill(&Shape::disc(x, y - 0.7, 4.6, 1.3), 0xFF2B3038);
                c.fill(
                    &Shape::rect(x - 0.45, y - 32.0, 0.9, 31.5),
                    Paint::Across(x - 0.45, 0xFFA88C68, x + 0.45, 0xFF54463A),
                );
                let shade = [(x - 4.6, y - 39.6), (x + 4.6, y - 39.6), (x + 7.4, y - 29.0), (x - 7.4, y - 29.0)];
                c.bright(|c| {
                    c.fill(&Shape::poly(&shade), Paint::Down(y - 39.6, 0xFF9A7A5A, y - 29.0, 0xFFCDA577));
                    c.fill(&Shape::rect(x - 7.4, y - 29.6, 14.8, 0.6), 0xFF8A6A4E);
                });
            }
            Extra::Tree => {
                ground_shadow(c, x, y, 9.0);
                c.fill(&Shape::rect(x - 1.2, y - 6.0, 2.4, 6.0), 0xFF4A3529);
                for n in 0..5 {
                    let (up, half) = (6.0 + n as f32 * 6.6, 11.4 - n as f32 * 1.95);
                    let tier = [
                        (x - half, y - up),
                        (x, y - up - 12.0),
                        (x + half, y - up),
                        (x + half * 0.4, y - up + 1.2),
                        (x - half * 0.4, y - up + 1.2),
                    ];
                    c.fill(&Shape::poly(&tier), Paint::Across(x - half, 0xFF55776A, x + half, 0xFF243E3A));
                }
                c.bright(|c| {
                    for n in 0..22 {
                        let h = hash(&format!("light {n}"));
                        let up = 7.0 + (h % 32) as f32;
                        let half = (11.0 - up * 0.27).max(0.4);
                        c.fill(
                            &Shape::disc(x + ((h >> 8 & 255) as f32 / 127.0 - 1.0) * half * 0.8, y - up, 0.5, 0.5),
                            0xFFE9C492,
                        );
                    }
                });
            }
            // Flowers in a tall vase.
            Extra::Vase(season) => {
                ground_shadow(c, x, y, 6.4);
                for dx in [-4.4, 4.4] {
                    c.fill(&Shape::line(&[(x + dx * 0.8, y - 12.0), (x + dx, y - 0.4)], 1.0), 0xFF4A3529);
                }
                c.fill(
                    &Shape::round(x - 6.6, y - 13.6, 13.2, 1.8, 0.6),
                    Paint::Down(y - 13.6, hi(WALNUT, 0.2), y - 11.8, lo(WALNUT, 0.3)),
                );
                let colours: &[Rgb] = match season {
                    Season::Easter => &[0xFFC7B08C, 0xFF8FA6B0, 0xFFB98E86],
                    Season::KingsDay => &[0xFFC07040],
                    Season::Valentine => &[0xFF9A4438],
                    _ => &[0xFFB0665A, 0xFFC9A48E, 0xFF9A4F4C],
                };
                let tips = [(-7.2, 32.0), (-4.4, 36.6), (-1.0, 34.0), (2.2, 38.4), (5.0, 34.6), (7.8, 31.0)];
                for (n, (dx, up)) in tips.into_iter().enumerate() {
                    let (tx, ty) = (x + dx, y - up);
                    c.fill(
                        &Shape::curve(&[(x + dx * 0.15, y - 21.0), (x + dx * 0.5, y - 27.0), (tx, ty)], 0.6),
                        0xFF5C7A62,
                    );
                    c.fill(
                        &Shape::limb(&[
                            (x + dx * 0.2, y - 22.0, 1.2),
                            (x + dx * 0.9, y - 25.4, 2.0),
                            (x + dx * 1.35, y - 28.4, 0.5),
                        ]),
                        0xFF4C6B58,
                    );
                    let bud = colours[n % colours.len()];
                    c.fill(
                        &Shape::blob(&[
                            (tx - 1.5, ty - 3.2),
                            (tx, ty - 3.8),
                            (tx + 1.5, ty - 3.2),
                            (tx + 1.6, ty - 0.8),
                            (tx, ty + 0.4),
                            (tx - 1.6, ty - 0.8),
                        ]),
                        Paint::Down(ty - 3.8, hi(bud, 0.2), ty, lo(bud, 0.2)),
                    );
                }
                let vase = [
                    (x - 1.7, y - 22.6),
                    (x + 1.7, y - 22.6),
                    (x + 2.0, y - 20.0),
                    (x + 3.8, y - 17.0),
                    (x + 2.6, y - 13.7),
                    (x - 2.6, y - 13.7),
                    (x - 3.8, y - 17.0),
                    (x - 2.0, y - 20.0),
                ];
                c.fill(&Shape::blob(&vase), Paint::Across(x - 3.8, 0xFFB5BDBB, x + 3.8, 0xFF5C6B77));
            }
            Extra::Pumpkins => {
                for (px, r) in [(x - 2.0, 8.0), (x + 8.6, 4.8)] {
                    ground_shadow(c, px, y, r);
                    let skin = 0xFFA8683E;
                    for (dx, wide, dark) in [
                        (-0.62, 0.44, 0.12),
                        (0.62, 0.44, 0.34),
                        (-0.3, 0.46, 0.0),
                        (0.3, 0.46, 0.16),
                        (0.0, 0.40, 0.05),
                    ] {
                        c.fill(
                            &Shape::disc(px + dx * r, y - r * 0.72, wide * r, r * 0.74),
                            Paint::Down(y - r * 1.5, lo(hi(skin, 0.18), dark), y, lo(skin, 0.4)),
                        );
                    }
                    c.fill(
                        &Shape::curve(&[(px, y - r * 1.4), (px + 0.6, y - r * 1.6), (px + 1.8, y - r * 1.74)], 1.1),
                        0xFF5F6B4C,
                    );
                }
            }
            Extra::Coffee => {
                c.haze((x - 13.0, y - 3.0, 27.0, 4.0), 1.5, 4.0, alpha(SHADOW, 0.65));
                c.fill(
                    &Shape::rect(x - 13.0, y - 16.0, 27.0, 15.0),
                    Paint::Down(y - 16.0, lo(WALNUT, 0.16), y - 1.0, lo(WALNUT, 0.52)),
                );
                for dx in [-4.0, 5.0] {
                    c.fill(&Shape::rect(x + dx, y - 15.0, 0.35, 13.0), alpha(SHADOW, 0.5));
                }
                c.fill(
                    &Shape::poly(&[
                        (x - 14.0, y - 16.0),
                        (x - 12.6, y - 19.6),
                        (x + 13.6, y - 19.6),
                        (x + 15.0, y - 16.0),
                    ]),
                    Paint::Down(y - 19.6, 0xFF9DA3A0, y - 16.0, 0xFFBFC1BA),
                );
                c.fill(&Shape::rect(x - 14.0, y - 16.0, 29.0, 1.0), 0xFF7E8482);
                // The machine.
                c.fill(
                    &Shape::round(x - 9.6, y - 31.0, 14.0, 13.0, 1.4),
                    Paint::Across(x - 9.6, 0xFFA9B3B8, x + 4.4, 0xFF525F6A),
                );
                c.fill(&Shape::rect(x - 8.0, y - 26.4, 10.8, 6.6), 0xFF1D242E);
                c.fill(&Shape::rect(x - 4.0, y - 26.4, 2.6, 2.0), 0xFF8F9AA0);
                c.fill(&Shape::round(x - 4.4, y - 22.4, 3.4, 2.6, 0.7), 0xFFB9B4A6);
                for n in 0..3 {
                    c.fill(
                        &Shape::round(x + 7.0, y - 20.4 - n as f32 * 1.8, 4.0, 1.9, 0.6),
                        if n % 2 == 0 { 0xFFB9B4A6 } else { 0xFF7C93A0 },
                    );
                }
            }
            Extra::Tank => {
                ground_shadow(c, x, y, 14.0);
                c.fill(
                    &Shape::rect(x - 14.0, y - 12.0, 28.0, 11.0),
                    Paint::Down(y - 12.0, lo(WALNUT, 0.14), y - 1.0, lo(WALNUT, 0.52)),
                );
                c.bright(|c| {
                    c.fill(
                        &Shape::round(x - 13.0, y - 30.0, 26.0, 18.0, 0.6),
                        Paint::Down(y - 30.0, 0xFF5D8E9E, y - 12.0, 0xFF1E4450),
                    );
                    c.fill(&Shape::rect(x - 13.0, y - 14.4, 26.0, 2.4), 0xFF7E735E);
                });
            }
            Extra::Cooler => {
                ground_shadow(c, x, y, 6.0);
                c.fill(
                    &Shape::round(x - 5.4, y - 22.0, 10.8, 22.0, 1.0),
                    Paint::Across(x - 5.4, 0xFFAEB6B6, x + 5.4, 0xFF69757E),
                );
                c.fill(&Shape::round(x - 3.4, y - 18.4, 6.8, 5.6, 0.6), 0xFF36424D);
                c.fill(
                    &Shape::rect(x - 1.8, y - 18.4, 1.0, 1.8).and(Shape::rect(x + 0.8, y - 18.4, 1.0, 1.8)),
                    0xFFB9C2C4,
                );
                c.fill(
                    &Shape::corners(x - 4.8, y - 35.0, 9.6, 12.4, [2.4, 2.4, 1.0, 1.0]),
                    Paint::Across(x - 4.8, 0xD09DBBC6, x + 4.8, 0xD04F7284),
                );
                c.fill(&Shape::line(&[(x - 3.0, y - 32.0), (x - 3.0, y - 25.0)], 0.7), 0x60E4EEF0);
            }
            Extra::Drinks => {
                ground_shadow(c, x, y, 9.0);
                c.fill(&Shape::rect(x - 0.7, y - 22.0, 1.4, 21.0), STEEL);
                c.fill(&Shape::disc(x, y - 0.8, 6.0, 1.5), STEEL);
                c.fill(&Shape::disc(x, y - 21.6, 12.0, 3.0), lo(WALNUT, 0.45));
                c.fill(
                    &Shape::disc(x, y - 22.4, 12.0, 3.0),
                    Paint::Across(x - 12.0, hi(WALNUT, 0.2), x + 12.0, lo(WALNUT, 0.05)),
                );
                for (dx, dy) in [(-8.0, 0.0), (6.4, 0.6), (9.0, -0.8)] {
                    let (gx, gy) = (x + dx, y - 22.0 + dy);
                    c.fill(
                        &Shape::corners(gx - 1.4, gy - 6.0, 2.8, 6.0, [0.2, 0.2, 0.7, 0.7]),
                        Paint::Down(gy - 6.0, 0xFFD8D0BC, gy - 4.4, 0xFFB08A48),
                    );
                }
                c.fill(&Shape::disc(x - 0.6, y - 22.8, 4.2, 1.2), 0xFFB5B2A8);
                for (dx, dy) in [(-2.4, 0.0), (0.0, 0.3), (2.0, 0.0), (-1.2, -1.5), (1.0, -1.5)] {
                    c.fill(
                        &Shape::disc(x - 0.6 + dx, y - 24.0 + dy, 1.15, 1.1),
                        Paint::Down(y - 26.0, 0xFFA8713E, y - 22.6, 0xFF6B4326),
                    );
                }
            }
            Extra::Pong => {
                c.haze((x - 25.0, y - 8.0, 50.0, 8.0), 3.0, 5.5, alpha(SHADOW, 0.66));
                for dx in [-20.0, 20.0] {
                    c.fill(&Shape::line(&[(x + dx * 0.94, y - 14.0), (x + dx, y - 0.4)], 1.2), STEEL);
                    c.fill(&Shape::line(&[(x + dx * 0.90, y - 14.0), (x + dx * 0.9, y - 6.0)], 1.0), lo(STEEL, 0.3));
                }
                let felt = 0xFF3D6268;
                let on = |u: f32, v: f32| (x + u * (27.0 - 2.6 * v), y - 14.0 - 11.0 * v);
                c.fill(
                    &Shape::poly(&[on(-1.0, 0.0), on(-1.0, 1.0), on(1.0, 1.0), on(1.0, 0.0)]),
                    Paint::Down(y - 25.0, felt, y - 14.0, hi(felt, 0.12)),
                );
                c.fill(&Shape::rect(x - 27.0, y - 14.0, 54.0, 1.3), lo(felt, 0.45));
                let chalk = 0xFFA9B9B6;
                for (a, b) in [
                    (on(-0.985, 0.04), on(0.985, 0.04)),
                    (on(-0.985, 0.95), on(0.985, 0.95)),
                    (on(-0.985, 0.04), on(-0.985, 0.95)),
                    (on(0.985, 0.04), on(0.985, 0.95)),
                    (on(-0.985, 0.48), on(0.985, 0.48)),
                ] {
                    c.fill(&Shape::line(&[a, b], 0.45), chalk);
                }
                let net = [(x - 0.3, y - 13.6), (x - 0.3, y - 16.0), (x + 0.5, y - 27.0), (x + 0.5, y - 25.0)];
                c.fill(&Shape::poly(&net), alpha(0xFFB9C4C4, 0.5));
                c.fill(&Shape::line(&[net[1], net[2]], 0.6), 0xFFC4CAC4);
            }
            Extra::Tv => {
                c.haze((x - 24.0, y - 3.0, 48.0, 4.0), 1.5, 4.5, alpha(SHADOW, 0.66));
                c.fill(
                    &Shape::rect(x - 24.0, y - 9.0, 48.0, 7.6),
                    Paint::Down(y - 9.0, lo(WALNUT, 0.10), y - 1.4, lo(WALNUT, 0.5)),
                );
                c.fill(&Shape::rect(x - 24.6, y - 9.8, 49.2, 1.1), hi(WALNUT, 0.16));
                for dx in [-8.0, 8.0] {
                    c.fill(&Shape::rect(x + dx, y - 8.6, 0.35, 7.0), alpha(SHADOW, 0.5));
                }
                c.fill(&Shape::round(x - 6.0, y - 10.8, 12.0, 1.2, 0.5), 0xFF2B333E);
                c.fill(&Shape::round(x - 20.0, y - 33.6, 40.0, 23.0, 0.8), 0xFF2A323D);
                c.fill(&Shape::rect(x - 19.2, y - 32.8, 38.4, 21.4), Paint::Down(y - 33.0, 0xFF25303D, y - 11.0, OFF));
                c.fill(
                    &Shape::poly(&[(x + 2.0, y - 32.8), (x + 13.0, y - 32.8), (x, y - 11.4), (x - 11.0, y - 11.4)]),
                    0x10DDE8EC,
                );
            }
            // A driving simulator: a wide screen on a frame, and the wheel in front of it.
            Extra::Race => {
                c.haze((x - 20.0, y - 4.0, 40.0, 5.0), 1.5, 4.5, alpha(SHADOW, 0.6));
                for side in [-1.0, 1.0] {
                    let frame = [(x + side * 15.0, y - 24.0), (x + side * 15.0, y - 2.4), (x + side * 11.0, y - 0.8)];
                    c.fill(&Shape::line(&frame, 1.3), Paint::Down(y - 24.0, hi(STEEL, 0.05), y, lo(STEEL, 0.35)));
                }
                c.fill(&Shape::line(&[(x - 15.0, y - 13.0), (x + 15.0, y - 13.0)], 1.2), lo(STEEL, 0.2));
                // The two ends of the screen come to you.
                let edge = |out: f32| {
                    let (w, h) = (23.0 + out, 8.4 + out);
                    let half = [(-1.0, 1.0), (-0.52, 0.94), (0.0, 0.92), (0.52, 0.94), (1.0, 1.0)];
                    let up = half.map(|(u, v)| (x + u * w, y - 28.6 - v * h));
                    let down = half.map(|(u, v)| (x - u * w, y - 28.6 + v * h));
                    Shape::poly(&[up, down].concat())
                };
                c.fill(&edge(0.9), 0xFF2A323D);
                c.fill(&edge(0.0), Paint::Down(y - 37.0, 0xFF25303D, y - 20.0, OFF));
                c.fill(&Shape::disc(x, y - 10.4, 7.0, 5.2), 0xFF1D2128);
                c.fill(&Shape::disc(x, y - 10.4, 5.5, 3.8), 0xFF39414C);
                c.fill(&Shape::disc(x, y - 10.4, 2.0, 1.7), 0xFF1D2128);
            }
            // An upright piano, with a small lamp and the notes.
            Extra::Piano => {
                c.haze((x - 23.0, y - 5.0, 46.0, 6.0), 2.0, 5.0, alpha(SHADOW, 0.7));
                let lacquer = 0xFF3A2F30;
                c.fill(
                    &Shape::rect(x - 23.0, y - 33.0, 46.0, 32.0),
                    Paint::Down(y - 33.0, hi(lacquer, 0.10), y - 1.0, lo(lacquer, 0.4)),
                );
                c.fill(
                    &Shape::rect(x - 24.0, y - 34.4, 48.0, 1.8),
                    Paint::Down(y - 34.4, hi(lacquer, 0.30), y - 32.6, lacquer),
                );
                c.fill(&Shape::rect(x - 21.0, y - 31.0, 42.0, 9.4), alpha(0xFF6A5048, 0.55));
                c.fill(
                    &Shape::rect(x - 23.0, y - 18.0, 46.0, 4.4),
                    Paint::Down(y - 18.0, 0xFF241D20, y - 13.6, 0xFF4A3C3A),
                );
                c.fill(&Shape::rect(x - 21.0, y - 18.6, 42.0, 2.6), 0xFFA29D92);
                for n in (0..29).filter(|n| !matches!(n % 7, 2 | 6)) {
                    c.fill(&Shape::rect(x - 20.0 + n as f32 * 1.42, y - 18.6, 0.75, 1.5), 0xFF1D1A1E);
                }
                c.fill(
                    &Shape::poly(&[(x - 7.6, y - 29.6), (x - 0.4, y - 29.0), (x - 0.4, y - 20.4), (x - 7.6, y - 20.8)])
                        .and(Shape::poly(&[
                            (x + 0.4, y - 29.0),
                            (x + 7.6, y - 29.6),
                            (x + 7.6, y - 20.8),
                            (x + 0.4, y - 20.4),
                        ])),
                    0xFF8E877A,
                );
                c.fill(
                    &Shape::curve(&[(x + 16.0, y - 34.4), (x + 16.0, y - 39.0), (x + 12.6, y - 39.8)], 0.7),
                    0xFF9A8468,
                );
                let glass = if on { 0xFFE2B987 } else { 0xFF6B7A72 };
                let paint =
                    |c: &mut Canvas| c.fill(&Shape::corners(x + 8.6, y - 40.8, 7.0, 2.4, [1.2, 1.2, 0.3, 0.3]), glass);
                if on {
                    c.bright(paint)
                } else {
                    paint(c)
                }
                props::pot(&mut Pen::new(c, x - 17.0, y - 34.2), 1.8, 4.0, 0xFF8F6A58);
            }
        }
    }

    pub fn alive(self, c: &mut Canvas, x: f32, y: f32, t: f64) {
        let steps = c.fine * 4.0;
        let fine = |v: f32| (v * steps).round() / steps;
        match self {
            Extra::Coffee => {
                // It comes out of the cup, and it is gone before you look at it.
                for n in 0..2 {
                    let k = (t / 5.0 + n as f64 * 0.5).fract() as f32;
                    let (up, side) = (fine(k * 6.0), fine(0.7 * (k * 6.0 + n as f32 * 2.0).sin()));
                    let way =
                        [(x - 2.7, y - 22.4 - up), (x - 3.0 + side, y - 24.4 - up), (x - 2.2 - side, y - 26.4 - up)];
                    let seen = 0.24 * ease(k * 4.0) * ease((1.0 - k) * 2.0);
                    c.fill(&Shape::curve(&way, 0.7), alpha(0xFFE4EAEA, seen));
                }
            }
            Extra::Tank => {
                for (n, colour) in [(0, 0xFFC07A54), (1, 0xFFC4B08C), (2, 0xFF9AB0BC)] {
                    let ((side, down), way) = swims(t, n, 18.0);
                    let p = &mut Pen::new(c, x - 9.0 + fine(side), y - 26.0 + n as f32 * 4.0 + fine(down));
                    let p = &mut p.scale(way, 1.0);
                    p.fill(
                        Shape::blob(&[(-1.6, 0.0), (0.0, -1.1), (1.9, 0.0), (0.0, 1.1)]).and(Shape::poly(&[
                            (-1.4, 0.0),
                            (-2.8, -1.1),
                            (-2.8, 1.1),
                        ])),
                        colour,
                    );
                }
            }
            // A road in the evening, that comes to you slowly.
            Extra::Race => {
                let (top, end, turn) = (y - 36.3, y - 20.9, fine(bend(t) * 4.0) / 4.0);
                let sky = top + 6.8;
                c.fill(&Shape::rect(x - 22.0, top, 44.0, 7.0), Paint::Down(top, 0xFF7C93A8, sky, 0xFFD3B490));
                let at = (t * 0.015 % 1.0) as f32 * 60.0;
                for n in 0..5 {
                    // The hills go to the side when the road bends.
                    let hill = fine((n as f32 * 12.0 + at - turn * 3.0).rem_euclid(60.0) - 30.0);
                    let (from, to) = ((hill - 7.0).clamp(-22.0, 22.0), (hill + 7.0).clamp(-22.0, 22.0));
                    let peak = 2.6 + (n * 7 % 4) as f32 * 0.4;
                    let near = |u: f32| sky - peak * (1.0 - (u - hill).abs() / 7.0);
                    let mid = hill.clamp(-22.0, 22.0);
                    let hill = [(from, sky), (from, near(from)), (mid, near(mid)), (to, near(to)), (to, sky)];
                    c.fill(&Shape::poly(&hill.map(|(u, v)| (x + u, v))), 0xFF64768C);
                }
                c.fill(&Shape::rect(x - 22.0, sky, 44.0, end - sky), Paint::Down(sky, 0xFF7C8F74, end, 0xFF4C6552));
                // How far down is 0 at the horizon and 1 at the end of the screen.
                let on = |side: f32, down: f32| {
                    let middle = turn * 15.0 * (1.0 - down) * (1.0 - down);
                    (x + (middle + side * (0.5 + 12.5 * down)).clamp(-22.0, 22.0), sky + (end - sky) * down)
                };
                let strip = |from: f32, to: f32| {
                    let downs = [0.0, 0.15, 0.3, 0.5, 0.75, 1.0];
                    let there = downs.map(|d| on(from, d));
                    Shape::poly(&there.into_iter().chain(downs.iter().rev().map(|d| on(to, *d))).collect::<Vec<_>>())
                };
                c.fill(&strip(-1.12, 1.12), 0xFFBDB6A6);
                c.fill(&strip(-1.0, 1.0), Paint::Down(sky, 0xFF6A6F78, end, 0xFF454B56));
                for n in 0..4 {
                    let far = (t * 0.32 + n as f64 / 4.0).fract() as f32;
                    let (from, to) = (far * far, (far + 0.10) * (far + 0.10));
                    let to = to.min(1.0);
                    let dash = [on(-0.05, from), on(0.05, from), on(0.05, to), on(-0.05, to)];
                    c.fill(&Shape::poly(&dash), alpha(0xFFD8D4C6, 0.9));
                }
                // The car in front.
                let (cx, cy) = on(0.45 + 0.25 * drift(t, 6.0, 79), 0.34);
                let (cx, cy) = (fine(cx), fine(cy));
                c.fill(&Shape::round(cx - 1.8, cy - 2.4, 3.6, 2.6, 0.6), 0xFF3C5568);
                c.fill(&Shape::round(cx - 1.2, cy - 2.2, 2.4, 0.9, 0.3), 0xFF9DB2BC);
                for dx in [-1.2, 1.2] {
                    c.fill(&Shape::disc(cx + dx, cy - 0.6, 0.35, 0.3), 0xFFA5574C);
                }
            }
            // A match, from high above: a field in the evening.
            Extra::Tv => {
                let (left, top) = (x - 19.2, y - 32.8);
                c.fill(&Shape::rect(left, top, 38.4, 21.4), Paint::Down(top, 0xFF4E7A64, top + 21.4, 0xFF2F5548));
                c.fill(&Shape::rect(x - 0.2, top, 0.4, 21.4), 0x70D5DEDA);
                let (bx, by) =
                    (3.0 + fine(screen::to_and_fro(t, 32.0)), 3.0 + fine(screen::to_and_fro(t * 0.9 + 5.0, 14.0)));
                for n in 0..8 {
                    let (home, row) = ((n % 4 * 9 + 4) as f32, (n / 4 * 9 + n % 3 * 2 + 2) as f32);
                    let (px, py) = (home + fine((bx - home) / 3.0), row + fine((by - row) / 3.0));
                    c.fill(
                        &Shape::limb(&[(left + px, top + py, 1.0), (left + px, top + py + 1.6, 0.8)]),
                        if n % 2 == 0 { 0xFFB0685A } else { 0xFFA9BAC6 },
                    );
                }
                c.fill(&Shape::disc(left + bx, top + by, 0.5, 0.5), 0xFFE4EAEA);
            }
            _ => {}
        }
    }
}

/// Where fish number `n` is between the two sides of its water, and how you see it: it turns at each side.
pub fn swims(t: f64, n: i64, long: f32) -> ((f32, f32), f32) {
    let at = t * [0.9, 0.55, 0.38][n as usize % 3] + n as f64 * 9.0;
    let (side, right) = (screen::to_and_fro(at, long), at.rem_euclid(2.0 * long as f64) < long as f64);
    let turns = (side.min(long - side) / 0.7).clamp(0.12, 1.0);
    ((side, 0.5 * drift(t, 5.0, n as u64)), if right { turns } else { -turns })
}

// ── Plants ──────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
pub enum Leaf {
    Fig,
    Rubber,
    Snake,
    Olive,
}

pub fn plant(c: &mut Canvas, x: f32, y: f32, leaf: Leaf, size: f32, seed: u64) {
    c.in_own_colour(|c| green(c, x, y, leaf, size, seed));
}

fn green(c: &mut Canvas, x: f32, y: f32, leaf: Leaf, size: f32, seed: u64) {
    ground_shadow(c, x, y, 6.0 * size);
    let p = &mut Pen::new(c, x, y);
    let p = &mut p.scale(size, size);
    let dice = |n: u64| (hash(&format!("leaf {seed} {n}")) % 1000) as f32 / 1000.0;
    // A leaf from (x, y) in this direction (0 is up), with its own light.
    let one = |p: &mut Pen, at: (f32, f32), turn: f32, long: f32, wide: f32, green: Rgb| {
        let p = &mut p.turn(at, turn);
        let p = &mut p.shift(at.0, at.1);
        let shape = [
            (0.0, 0.0),
            (-wide * 0.8, -long * 0.35),
            (-wide * 0.72, -long * 0.72),
            (0.0, -long),
            (wide * 0.72, -long * 0.72),
            (wide * 0.8, -long * 0.35),
        ];
        // Light from above: a leaf that hangs is darker.
        let dark = (turn.abs() / 2.6).min(0.8) * 0.5;
        p.fill(Shape::blob(&shape), lo(hi(green, 0.10), dark));
        p.fill(
            Shape::poly(&[(0.0, -0.4), (wide * 0.7, -long * 0.36), (wide * 0.64, -long * 0.70), (0.0, -long * 0.97)]),
            alpha(SHADOW, 0.17),
        );
        p.fill(Shape::line(&[(0.0, 0.0), (0.0, -long * 0.88)], 0.28), alpha(hi(green, 0.6), 0.30));
    };
    match leaf {
        Leaf::Snake => {
            for n in 0..9 {
                let lean = (n as f32 - 4.0) * 0.105 + (dice(n) - 0.5) * 0.10;
                let long = 17.0 + 11.0 * dice(n + 20) - (n as f32 - 4.0).abs() * 1.2;
                let base = ((n as f32 - 4.0) * 0.75, -7.6);
                let green = mix(0xFF5F8270, 0xFF3C5F58, dice(n + 40));
                let p = &mut p.turn(base, lean);
                let p = &mut p.shift(base.0, base.1);
                p.fill(
                    Shape::blob(&[(-1.0, 0.0), (-1.5, -long * 0.5), (0.0, -long), (1.5, -long * 0.5), (1.0, 0.0)]),
                    Paint::Down(-long, hi(green, 0.14), 0.0, lo(green, 0.35)),
                );
                p.fill(
                    Shape::curve(&[(-1.0, -1.0), (-1.35, -long * 0.5), (-0.1, -long * 0.97)], 0.34),
                    alpha(0xFFB9BC92, 0.5),
                );
            }
            props::pot(p, 5.2, 8.6, 0xFF8D8A83);
        }
        Leaf::Olive => {
            p.fill(Shape::curve(&[(0.0, -8.0), (-0.8, -16.0), (0.6, -24.0)], 1.4), 0xFF6B5A4A);
            for n in 0..46 {
                let (a, r) = (dice(n) * TAU as f32, dice(n + 60).sqrt());
                let at = (a.cos() * r * 9.6, -30.0 + a.sin() * r * 9.0);
                let green = mix(0xFF8A9C82, 0xFF4F6A5C, dice(n + 120) * 0.6 + (at.1 + 39.0) / 40.0);
                one(p, at, (dice(n + 180) - 0.5) * 4.4, 4.6, 0.95, green);
            }
            props::pot(p, 5.0, 9.0, 0xFF9A614C);
        }
        Leaf::Fig | Leaf::Rubber => {
            let fig = leaf == Leaf::Fig;
            let (stems, high): (&[f32], f32) = if fig { (&[-5.0, 0.6, 6.0], 36.0) } else { (&[-2.6, 2.6], 26.0) };
            for (s, dx) in stems.iter().enumerate() {
                let s = s as u64;
                let up = high * (0.80 + 0.26 * dice(s + 7));
                let on = |t: f32| (dx * t * t.sqrt() * 1.2, -8.0 - (up - 8.0) * t);
                p.fill(Shape::curve(&[on(0.0), on(0.5), on(1.0)], 0.9), 0xFF5A4C40);
                let count = if fig { 9 } else { 8 };
                for n in 0..count {
                    let t = 0.24 + 0.76 * n as f32 / (count - 1) as f32;
                    let side = if n % 2 == 0 { 1.0 } else { -1.0 };
                    let turn = side * (1.85 - 1.35 * t) + (dice(s * 31 + n) - 0.5) * 0.5;
                    let green = mix(0xFF3F6258, 0xFF6E9078, t * 0.75 + 0.25 * dice(s * 17 + n + 50));
                    let (long, wide) = if fig { (10.4, 3.9) } else { (9.0, 2.6) };
                    let k = 1.12 - 0.35 * t;
                    one(p, on(t), if n + 1 == count { turn * 0.3 } else { turn }, long * k, wide * k, green);
                }
            }
            if fig { props::pot(p, 7.0, 10.4, 0xFF77706A) } else { props::pot(p, 4.8, 8.6, 0xFF8F6A58) }
        }
    }
}

/// In the dark: one bright window in the city for each thread that you snoozed. A new one does not
/// move the others.
fn homes(c: &mut Canvas, p: &Plan, sun: Sun, asleep: usize) {
    /// Paler than a lamp, and far from the colour of who needs you.
    const LIT: Rgb = 0xFFF6F0DC;
    let (end, dark) = (p.floor() as f32 - LOW, 1.0 - sun.light());
    let inside = indoors(p, Season::Winter);
    let clear =
        |x: f32, y: f32| inside.iter().all(|(l, t, r, b)| x + 4.0 < *l || r + 2.4 < x || y + 3.6 < *t || b + 1.6 < y);
    let mut free = vec![];
    for (from, to) in panes(p) {
        for n in 0..((to.min(p.w as f32) - from) / 7.0) as i32 {
            for row in 0..3 {
                let (x, y) = (from + 3.4 + n as f32 * 7.0, end - 6.4 - row as f32 * 4.2);
                if (2.4..BAY - 3.6).contains(&((x - from) % BAY)) && clear(x, y) {
                    free.push((hash(&format!("home {n} {row} {from}")) % 10007, x, y));
                }
            }
        }
    }
    free.sort_by_key(|f| f.0);
    for (_, x, y) in free.into_iter().take(asleep) {
        c.shine((x + 0.8, y + 1.0), (4.4, 4.4), LIT, 0.34 * dark);
        c.fill(&Shape::rect(x, y, 1.7, 2.1), alpha(LIT, 0.95 * dark));
    }
}
