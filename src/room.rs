//! The room: wall, windows, floor, light. It is painted once and copied for each picture.

use std::f64::consts::TAU;

use crate::draw::{Canvas, INK, Rgb, Sprite, WHITE, hash, mix};
use crate::feed::{Act, Limit};
use crate::office::{CORRIDOR, Half, Plan, Rest, Spot};
use crate::season::{self, Season};
use crate::tokens::Tokens;
use crate::{board, props, screen};

pub struct Art {
    desk: Sprite,
    sofas: [Sprite; 3],
    armchairs: [Sprite; 3],
    plants: [Sprite; 3],
    pictures: [Sprite; 3],
    shoe: Sprite,
    bird: Sprite,
}

impl Art {
    pub fn new() -> Self {
        macro_rules! art {
            ($name:literal) => {
                Sprite::png(include_bytes!(concat!("../assets/office/", $name, ".png")))
            };
        }
        let colours = [0xFFB0345C, 0xFF2F8F86, 0xFFD08A2E];
        let (sofa, armchair) = (art!("sofa"), art!("armchair"));
        Self {
            desk: art!("desk"),
            sofas: colours.map(|c| sofa.tint(c)),
            armchairs: colours.map(|c| armchair.tint(c)),
            plants: [art!("plant_big"), art!("plant"), art!("cactus")],
            pictures: [art!("whiteboard"), art!("painting"), art!("shelf")],
            shoe: props::draw(&props::SHOE),
            bird: props::draw(&props::BIRD),
        }
    }
}

/// Where the sun is: its height in steps (below 0 at night), and if it is past noon.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sun {
    height: i32,
    past_noon: bool,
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
    fn light(self) -> f32 {
        let t = ((self.height + 6) as f32 / 18.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// The red of the morning and of the evening.
    fn red(self) -> f32 {
        (1.0 - (self.height as f32 - 1.0).abs() / 8.0).max(0.0)
    }
}

pub const WALL: Rgb = 0xFF59648C;
const CHAIR: Rgb = 0xFF4A5270;
const WINDOW: (i32, i32) = (40, 25);
/// The small lights of December.
const LIGHT: Rgb = 0xFFF2CF8E;
/// The lamp of somebody in the city.
const HOME: Rgb = 0xFFFFCF70;

/// `used` are the places of somebody: those have a lamp on.
pub fn paint(
    p: &Plan,
    art: &Art,
    (sun, season, drinks): (Sun, Season, bool),
    used: &[Spot],
    parcel: Option<&Sprite>,
    limits: &[(Limit, Rgb)],
    tokens: Option<&Tokens>,
) -> Canvas {
    let mut c = Canvas::new(p.w, p.h);
    let (light, floor) = (sun.light(), p.floor());
    planks(&mut c, floor, p.lounge_y);
    carpet(&mut c, p.lounge_y);

    // The wall.
    c.rect(0, 0, p.w, floor, WALL);
    c.rect(0, 0, p.w, 3, 0xFF3B4366);
    c.rect(0, floor - 8, p.w, 8, 0xFF4B557A);
    c.rect(0, floor - 9, p.w, 1, 0xFF6C78A2);
    c.rect(0, floor - 2, p.w, 2, 0xFF343B58);
    c.rect(0, floor, p.w, 2, 0x50000000);
    for i in 0..p.cols {
        sunlight(&mut c, p.at(Spot::Desk(i)).0 as i32, floor, p.lounge_y, sun);
    }
    for i in (1..p.cols).filter(|i| *i != clock_at(p)) {
        let s = &art.pictures[i as usize % 3];
        c.blit(s, CORRIDOR + i * p.cell_w - s.w / 2, window_y(p) + 5);
    }

    for table in &p.tables {
        team_table(&mut c, art, table.x, table.y, table.benches, table.colour);
    }
    for i in 0..p.regular {
        let (free, (x, y)) = (!used.contains(&Spot::Desk(i)), p.desk(i));
        // The chair is in front of a desk or behind it.
        if free && p.faces(i) == 0 {
            empty_chair(&mut c, p, i);
        }
        match p.faces(i) {
            0 => desk(&mut c, art, x, y + 4),
            1 => {
                desk(&mut c, art, x, y - 7);
                monitor(&mut c, x, y);
            }
            2 => table(&mut c, x, y),
            _ => {}
        }
        if free && p.faces(i) != 0 {
            empty_chair(&mut c, p, i);
        }
    }
    let mut plant = |s: &Sprite, x: i32, y: i32| {
        c.oval(x, y - 2, s.w / 3 + 1, 3, 0x48000000);
        c.blit(s, x - s.w / 2, y - s.h);
    };
    let [big, tall, cactus] = &art.plants;
    for desk in 0..p.regular {
        let (i, row) = (desk % p.cols, desk / p.cols);
        if p.faces(desk) == 3 || (i + row) % 2 == 0 {
            continue;
        }
        let y = p.desk(desk).1 - 6;
        if i == 0 && p.lounge_y - y < 40 {
            continue; // The big plant stands there.
        }
        plant(if row % 2 == 0 { tall } else { cactus }, CORRIDOR + i * p.cell_w, y);
    }
    plant(big, 10, p.lounge_y - 2);
    if let Some(s) = parcel {
        plant(s, p.parcel().0, p.parcel().1);
    }
    if season == Season::Sinterklaas {
        plant(&art.shoe, 5, floor + 11); // On the other side of the door.
    }
    for i in 0..p.sofas() {
        let ((x, y), (px, _)) = (p.lounge(i), at(p, Spot::Sofa(i)));
        let colour = (i + i / p.lounge_cols) as usize % 3;
        match p.rest(i) {
            Rest::Sofa => {
                c.oval(x, y - 1, 19, 4, 0x48000000);
                c.blit(&art.sofas[colour], x - 16, y - 17);
            }
            Rest::Chat(Half::Left) => {
                let middle = x + p.sofa_w / 2;
                c.oval(middle, y - 3, 44, 9, 0xFF8C4A5E);
                c.oval(middle, y - 3, 41, 7, 0xFFC98A7A);
                c.oval(middle, y - 3, 36, 5, 0xFFB26A6A);
                Extra::Table.paint(&mut c, middle, y);
                c.part(&art.armchairs[colour], (0, 0, 16, 16), px - 10, y - 17, false);
            }
            Rest::Chat(Half::Right) => c.part(&art.armchairs[colour], (0, 0, 16, 16), px - 6, y - 17, true),
            Rest::Tv(_) if !used.contains(&Spot::Sofa(i)) => {
                c.oval(px, y - 10, 8, 5, INK);
                c.oval(px, y - 10, 7, 4, 0xFF8D70DA);
                beanbag(&mut c, px, y);
            }
            Rest::Race if !used.contains(&Spot::Sofa(i)) => race_seat(&mut c, px, y),
            _ => {}
        }
    }
    let (bright, dark): (Vec<_>, Vec<_>) = things(p, (season, drinks), used).partition(|e| e.3 && e.0.glow().is_some());
    for (extra, x, y, _) in dark {
        match extra {
            Extra::Plant => c.blit(tall, x - 8, y - 32),
            Extra::Cactus => c.blit(cactus, x - 8, y - 32),
            _ => extra.paint(&mut c, x, y),
        }
    }

    for dock in &p.docks {
        dock.paint(&mut c, limits);
    }
    if let (Some(at), Some(tokens)) = (p.board, tokens) {
        board::paint(&mut c, at, &board::figures(tokens));
    }

    // Night falls in the room too. Who is there has a lamp.
    for px in &mut c.px {
        *px = mix(*px, 0xFF0D1233, 0.42 * (1.0 - light));
    }
    for i in 0..p.cols {
        let (x, y) = (at(p, Spot::Desk(i)).0 - WINDOW.0 / 2, window_y(p));
        window(&mut c, x, y, WINDOW.0, WINDOW.1, sun);
        if season.snows() {
            c.rect(x - 3, y + WINDOW.1, WINDOW.0 + 6, 2, WHITE);
            c.rect(x + 4, y + WINDOW.1 - 1, 9, 1, WHITE);
            c.rect(x + 25, y + WINDOW.1 - 1, 12, 1, WHITE);
        }
    }
    let (lights, garland) = (season.lights(), season.garland());
    if lights || !garland.is_empty() {
        (0..p.w).for_each(|x| c.dot(x, wire(x), 0xFF1F3A2C));
    }
    if lights {
        (5..p.w).step_by(14).for_each(|x| c.rect(x, wire(x) + 1, 1, 2, LIGHT));
    }
    // The roof of the clock is in front of the wire.
    let clear = |x: &i32| (x - CORRIDOR - clock_at(p) * p.cell_w).abs() > 14;
    for (x, rows) in (10..p.w).step_by(21).filter(clear).zip(garland.iter().cycle()) {
        let s = props::draw(rows);
        c.blit(&s, x - s.w / 2, wire(x));
    }
    for spot in used {
        let (x, y) = at(p, *spot);
        let (r, up, shine) = if matches!(spot, Spot::Desk(_)) { (50, -20, 0.26) } else { (36, -10, 0.14) };
        c.glow(x, y + up, r, r * 5 / 8, alpha(0xFFFFD08A, shine * (1.0 - light)));
    }
    for (extra, x, y, _) in bright {
        c.glow(x, y - 16, 38, 28, alpha(extra.glow().unwrap_or(0), 0.24 * (1.0 - light)));
        extra.paint(&mut c, x, y);
    }
    vignette(&mut c);
    door(&mut c, p, false);
    c
}

/// The parts of the room that move by themselves. `t` counts seconds. A game without players is off.
/// `cuckoo`: a routine just started.
pub fn alive(c: &mut Canvas, p: &Plan, art: &Art, season: Season, used: &[Spot], (local, t): (i64, i64), cuckoo: bool) {
    let rockets = season == Season::NewYear && Sun::at(local).light() < 0.3;
    for i in 0..p.cols {
        let (x, y) = (at(p, Spot::Desk(i)).0 - WINDOW.0 / 2, window_y(p));
        // Outside, behind the bar in the middle of the window.
        let mut outside = |side: i32, down: i32, wide: i32, colour: Rgb| {
            if (0..WINDOW.1).contains(&down) && side >= 0 && side + wide <= WINDOW.0 {
                let bar = |s: i32| (WINDOW.0 / 2 - 1..=WINDOW.0 / 2).contains(&s);
                (side..side + wide).filter(|s| !bar(*s)).for_each(|s| c.dot(x + s, y + down, colour));
            }
        };
        let (falls, snows) = (season.falls(), season.snows());
        for (n, colour) in falls.iter().cycle().take(if snows { 8 } else { 4 }).enumerate() {
            let h = hash(&format!("flake {i} {n}"));
            let down = (t / (1 + n as i64 % 2) + (h >> 16) as i64 % WINDOW.1 as i64) % WINDOW.1 as i64;
            let side = (h % WINDOW.0 as u64) as i32 + (t / 4 + n as i64) as i32 % 2;
            outside(side, down as i32, if snows { 1 } else { 2 }, *colour);
        }
        if rockets {
            // One rocket at a time: it opens slowly and it fades.
            let (turn, age) = ((t + i as i64 * 5) / 8, (t + i as i64 * 5) % 8);
            let h = hash(&format!("rocket {i} {turn}"));
            let (side, down) = (8 + (h % 24) as i32, 6 + (h >> 8) as i32 % 5);
            let colour = [0xFFF2CF8E, 0xFFE58A8A, 0xFF8FC7E8, 0xFF9AD6A4][(h >> 16) as usize % 4];
            match age {
                0 => outside(side, down + 7, 1, colour),
                1 => outside(side, down + 3, 1, colour),
                2..6 => {
                    for ray in 0..15 {
                        let far = (age - 1).min(3) as f64 * if ray % 3 == 0 { 1.0 } else { 1.9 };
                        let (dx, dy) = (ray as f64 / 15.0 * TAU).sin_cos();
                        let (dx, dy) = ((dx * far).round() as i32, (dy * far).round() as i32);
                        outside(side + dx, down + dy, 1, alpha(colour, 1.6 - 0.25 * age as f32));
                    }
                }
                _ => {}
            }
        }
    }
    if p.cols > 1 {
        let (x, y) = (CORRIDOR + clock_at(p) * p.cell_w, window_y(p));
        clock(c, x, y, local);
        if cuckoo {
            c.blit(&art.bird, x - art.bird.w / 2, y + 1 + (t % 2) as i32); // It bows.
        }
    }
    for (extra, x, y, _) in things(p, (season, season::drinks(local)), used).filter(|e| e.3) {
        extra.alive(c, x, y, t);
    }
}

fn at(p: &Plan, spot: Spot) -> (i32, i32) {
    let (x, y) = p.at(spot);
    (x as i32, y as i32)
}

fn window_y(p: &Plan) -> i32 {
    (p.floor() - 45) / 2 + 5
}

/// The clock hangs between two windows, near the middle.
fn clock_at(p: &Plan) -> i32 {
    (p.cols / 2).max(1)
}

/// The wire of the lights hangs between nails.
fn wire(x: i32) -> i32 {
    let t = (x % 42) as f32 / 42.0;
    4 + (t * (1.0 - t) * 16.0) as i32
}

/// A desk with its back legs at `y - 25` and its front legs at `y`.
fn desk(c: &mut Canvas, art: &Art, x: i32, y: i32) {
    c.oval(x, y + 1, 31, 5, 0x48000000);
    // The art has a small desk. This one gets a longer middle part.
    (0..12).for_each(|i| c.part(&art.desk, (23, 0, 1, 32), x - 6 + i, y - 32, false));
    c.part(&art.desk, (0, 0, 24, 32), x - 30, y - 32, false);
    c.part(&art.desk, (24, 0, 24, 32), x + 6, y - 32, false);
}

/// One rug joins the leader's desk to the little desks of the team.
fn team_table(c: &mut Canvas, art: &Art, x: i32, y: i32, benches: usize, colour: Rgb) {
    let width = 82 + 80 * benches as i32;
    let wool = mix(0xFF514B5B, colour, 0.18);
    let trim = mix(0xFFBEAAA0, colour, 0.48);
    c.pill(x - 38, y - 63, width, 71, 0xFF353040);
    c.pill(x - 37, y - 62, width - 2, 69, wool);
    c.pill(x - 35, y - 60, width - 6, 65, trim);
    c.pill(x - 34, y - 59, width - 8, 63, wool);
    desk(c, art, x, y + 4);

    for bank in 0..benches as i32 {
        let middle = x + 80 * (bank + 1);
        for row in 0..3 {
            let seat = y - 48 + 20 * row;
            c.oval(middle, seat + 8, 38, 2, 0x48000000);
            for dx in [-35, 32] {
                c.rect(middle + dx, seat + 4, 3, 5, INK);
                c.rect(middle + dx + 1, seat + 5, 1, 3, 0xFF869196);
            }
            for col in -2..=2 {
                let cx = middle + 16 * col;
                c.pill(cx - 5, seat - 6, 11, 6, INK);
                c.pill(cx - 4, seat - 5, 9, 5, trim);
            }
            c.rect(middle - 38, seat - 3, 76, 10, 0xFF4E2B33);
            c.rect(middle - 37, seat - 2, 74, 8, 0xFF8A5E46);
            c.rect(middle - 37, seat - 2, 74, 6, 0xFFB38A57);
            c.rect(middle - 37, seat + 4, 74, 1, 0xFFD6AE6E);
        }
    }
}

/// The part of a desk that hides who sits behind it: x, y, width and height.
pub fn front((x, y): (i32, i32)) -> (i32, i32, i32, i32) {
    (x - 28, y - 17, 56, 17)
}

/// A monitor and a keyboard on the desk of who looks at the wall.
fn monitor(c: &mut Canvas, x: i32, y: i32) {
    let (sx, sy) = (x - screen::W / 2, y - 46);
    c.rect(x - 7, y - 26, 14, 3, INK);
    c.rect(x - 6, y - 26, 12, 1, 0xFF6B7391);
    c.rect(x - 2, y - 29, 4, 4, 0xFF343A52);
    c.pill(sx - 2, sy - 2, screen::W + 4, screen::H + 5, INK);
    c.pill(sx - 1, sy - 1, screen::W + 2, screen::H + 3, FRAME);
    c.rect(sx, sy, screen::W, screen::H, OFF);
    (0..5).for_each(|i| c.rect(sx + 4 + i, sy + 2 + i, 3, 1, SHINE));
    c.rect(x + 9, sy + screen::H + 1, 1, 1, 0xFF6BD68A);
    c.rect(x - 9, y - 21, 20, 6, INK);
    c.rect(x - 8, y - 20, 18, 4, KEYS);
    (0..9).for_each(|i| c.rect(x - 8 + i * 2, y - 19 + i % 2, 1, 1, 0xFF8C93A8));
    c.pill(x + 13, y - 20, 4, 5, 0xFF343A52);
}

/// A table for two that look at each other, with their monitors turned to you a bit.
fn table(c: &mut Canvas, x: i32, y: i32) {
    c.oval(x, y - 1, 44, 5, 0x48000000);
    for leg in [-38, 33] {
        c.rect(x + leg, y - 8, 5, 9, INK);
        c.rect(x + leg + 1, y - 8, 3, 8, 0xFF697A80);
    }
    c.rect(x - 40, y - 28, 80, 22, 0xFF8A5E46);
    c.rect(x - 39, y - 27, 78, 18, 0xFFB38A57);
    c.rect(x - 39, y - 10, 78, 1, 0xFFD6AE6E);
    c.rect(x - 40, y - 7, 80, 1, 0xFF4E2B33);
    for side in [-1, 1] {
        c.rect(x + side * 18 - 5, y - 22, 10, 3, INK);
        c.rect(x + side * 18 - 1, y - 27, 3, 6, 0xFF343A52);
        for n in 0..HALF {
            let (px, py) = slant(x - side * -18, y, side, n);
            c.rect(px, py - 2, 1, screen::H + 5, INK);
        }
        for n in 1..HALF - 1 {
            let (px, py) = slant(x - side * -18, y, side, n);
            c.rect(px, py - 1, 1, screen::H + 3, FRAME);
            if n > 1 && n < HALF - 2 {
                c.rect(px, py, 1, screen::H, OFF);
            }
        }
        c.rect(x + side * 34 - 4, y - 18, 8, 6, INK);
        c.rect(x + side * 34 - 3, y - 17, 6, 4, KEYS);
    }
}

const FRAME: Rgb = 0xFF3A415C;
const OFF: Rgb = 0xFF171A28;
/// The light of the room in a screen that is off.
const SHINE: Rgb = 0xFF232840;
const KEYS: Rgb = 0xFFC3C8D6;
/// The width of a monitor that you see from the side, with its frame.
const HALF: i32 = screen::W / 2 + 4;

/// Column `n` of a monitor at `x` that is turned: the end near you is lower. `side` is -1 for the
/// one on the left side of the table.
fn slant(x: i32, y: i32, side: i32, n: i32) -> (i32, i32) {
    let near = if side < 0 { n } else { HALF - 1 - n };
    (x - HALF / 2 + n, y - 44 + near / 3)
}

/// Show `glass` on the screen of who sits at (x, y) and looks this way. A laptop shows you its back,
/// with a sticker for the kind of work.
pub fn light_up(c: &mut Canvas, (x, y): (i32, i32), view: i32, glass: &Canvas, (act, shirt): (Option<Act>, Rgb)) {
    let all = glass.copy(0, 0, screen::W, screen::H);
    match view {
        0 => {
            c.pill(x - 9, y - 8, 18, 12, INK);
            c.pill(x - 8, y - 7, 16, 10, 0xFFC7CCDA);
            c.rect(x - 7, y - 7, 14, 1, WHITE);
            let sticker = act.map_or(&[][..], screen::sticker);
            for (row, line) in sticker.iter().enumerate() {
                let left = x - line.len() as i32 / 2;
                for (n, _) in line.bytes().enumerate().filter(|(_, b)| *b == b'x') {
                    c.dot(left + n as i32, y - 1 - sticker.len() as i32 / 2 + row as i32, shirt);
                }
            }
            c.rect(x - 8, y + 2, 16, 1, 0xFF8C93A8);
        }
        1 => c.blit(&all, x - screen::W / 2, y - 46),
        _ => {
            let side = if view == 2 { -1 } else { 1 };
            for n in 2..HALF - 2 {
                let (px, py) = slant(x - side * 28, y, side, n);
                c.part(&all, ((n - 2) * 2, 0, 1, screen::H), px, py, false);
            }
        }
    }
}

/// A chair that nobody sits in.
pub fn empty_chair(c: &mut Canvas, p: &Plan, i: i32) {
    let ((x, y), view) = (at(p, Spot::Desk(i)), p.faces(i));
    let (dx, dy) = [(0, 0), (0, -2), (3, 0), (-3, 0)][view as usize];
    chair(c, x + dx, y + dy, view);
}

/// An office chair that turns: the part behind who sits in it (view 0, 2 and 3) or in front (view 1).
pub fn chair(c: &mut Canvas, x: i32, y: i32, view: i32) {
    c.rect(x - 1, y - 4, 2, 5, 0xFF2A2F42);
    c.rect(x - 6, y, 12, 2, INK);
    for wheel in [-6, -1, 4] {
        c.rect(x + wheel, y + 1, 2, 2, 0xFF2A2F42);
    }
    let mut back = |x: i32, y: i32, w: i32, h: i32| {
        c.pill(x - 1, y - 1, w + 2, h + 2, INK);
        c.pill(x, y, w, h, CHAIR);
        c.rect(x + 1, y, w - 2, 1, 0xFF6C76A0);
    };
    match view {
        1 => back(x - 6, y - 9, 12, 6),
        0 => {
            back(x - 7, y - 20, 14, 10);
            back(x - 7, y - 8, 14, 3);
        }
        _ => {
            let side = if view == 2 { -8 } else { 5 };
            back(x - 6, y - 8, 12, 3);
            back(x + side, y - 19, 3, 12);
        }
    }
}

// ── The lounge ──────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Extra {
    Tree,
    Vase(Season),
    Parasol,
    Pumpkins,
    Arcade,
    Coffee,
    Tank,
    Cooler,
    Drinks,
    Plant,
    Cactus,
    Lamp,
    Table,
    Pong,
    Tv,
    Race,
}

/// All that stands in the lounge, and if it is on.
fn things(p: &Plan, today: (Season, bool), used: &[Spot]) -> impl Iterator<Item = (Extra, i32, i32, bool)> {
    extras(p, today).chain(games(p, used))
}

/// What stands between the places.
fn extras(p: &Plan, (season, drinks): (Season, bool)) -> impl Iterator<Item = (Extra, i32, i32, bool)> {
    use Extra::*;
    let first = match season {
        Season::Sinterklaas | Season::Christmas | Season::NewYear => Tree,
        Season::Spring | Season::Valentine | Season::Easter | Season::KingsDay => Vase(season),
        Season::Summer => Parasol,
        Season::Halloween => Pumpkins,
        Season::Winter | Season::Autumn => Plant,
    };
    // Nobody drinks water at the drinks.
    let all = [first, Lamp, if drinks { Drinks } else { Cooler }, Plant, Lamp, Cactus, Plant];
    let gaps = (0..p.sofas()).filter(|i| {
        i % p.lounge_cols > 0
            && !matches!(p.rest(*i), Rest::Chat(Half::Right) | Rest::Tv(Half::Right) | Rest::Pong(Half::Right))
    });
    gaps.enumerate().map(move |(n, i)| {
        let (x, y) = p.lounge(i);
        (all.get(n).copied().unwrap_or(all[3 + n % 4]), x - p.sofa_w / 2, y - 2, true)
    })
}

/// What people can do there.
fn games(p: &Plan, used: &[Spot]) -> impl Iterator<Item = (Extra, i32, i32, bool)> {
    (0..p.sofas()).filter_map(|i| {
        let ((x, y), on) = (p.lounge(i), |i| used.contains(&Spot::Sofa(i)));
        match p.rest(i) {
            Rest::Arcade => Some((Extra::Arcade, x, y - 9, on(i))),
            Rest::Fish => Some((Extra::Tank, x + 8, y - 2, true)),
            Rest::Coffee => Some((Extra::Coffee, x + 8, y - 2, on(i))),
            Rest::Pong(Half::Left) => Some((Extra::Pong, x + p.sofa_w / 2, y - 2, true)),
            Rest::Race => Some((Extra::Race, x, y - 21, on(i))),
            Rest::Tv(Half::Left) => Some((Extra::Tv, x + p.sofa_w / 2, y - 22, on(i) || on(i + 1))),
            _ => None,
        }
    })
}

/// It hides the legs of who sits in it and looks away from you.
pub fn beanbag(c: &mut Canvas, x: i32, y: i32) {
    c.oval(x, y, 13, 3, 0x48000000);
    c.oval(x, y - 5, 12, 7, INK);
    c.oval(x, y - 5, 11, 6, 0xFF6C4BC2);
    c.oval(x - 2, y - 7, 6, 2, 0xFF8D70DA);
}

/// The seat of the driving simulator, in front of who drives.
pub fn race_seat(c: &mut Canvas, x: i32, y: i32) {
    c.rect(x - 10, y - 1, 20, 3, INK);
    c.pill(x - 8, y - 13, 16, 13, INK);
    c.pill(x - 7, y - 12, 14, 11, 0xFFD7332B);
    c.rect(x - 7, y - 10, 2, 8, 0xFF8E1F1B);
    c.rect(x + 5, y - 10, 2, 8, 0xFF8E1F1B);
    c.rect(x - 1, y - 12, 2, 11, WHITE);
}

/// How far the road bends at this moment, from -3 to 3. `t` counts seconds.
pub fn bend(t: i64) -> i32 {
    ((t as f64 / 9.0).sin() * 2.2 + (t as f64 / 4.0).sin() * 1.2).round() as i32
}

impl Extra {
    /// The colour of its light.
    fn glow(self) -> Option<Rgb> {
        Some(match self {
            Extra::Tree => 0xFFFFD08A,
            Extra::Lamp => 0xFFFFC870,
            Extra::Pumpkins => 0xFFFFA84A,
            Extra::Tank | Extra::Tv | Extra::Race => 0xFF5CC8FF,
            Extra::Arcade => 0xFFE07AFF,
            _ => return None,
        })
    }

    fn paint(self, c: &mut Canvas, x: i32, y: i32) {
        c.oval(x, y - 1, 10, 3, 0x48000000);
        match self {
            Extra::Tree => {
                c.rect(x - 2, y - 6, 4, 5, 0xFF5E3C26);
                for (row, half) in [1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 6, 7, 8, 9, 10].into_iter().enumerate() {
                    let top = y - 35 + row as i32 * 2;
                    c.rect(x - half - 1, top, half * 2 + 2, 2, INK);
                    c.rect(x - half, top, half * 2, 2, if row % 5 == 4 { 0xFF1F6B41 } else { 0xFF2F8F57 });
                }
                for (dx, up) in [(0, 31), (-3, 27), (3, 23), (-5, 18), (1, 19), (6, 15), (-2, 11), (-8, 9), (7, 8)] {
                    c.rect(x + dx, y - up, 1, 2, LIGHT);
                }
                c.rect(x - 1, y - 39, 2, 5, LIGHT);
                c.rect(x - 2, y - 38, 4, 2, LIGHT);
                c.rect(x + 5, y - 6, 7, 6, 0xFFE0453A);
                c.rect(x + 8, y - 6, 1, 6, 0xFFFFE08A);
                c.rect(x - 11, y - 5, 6, 5, 0xFF3B82F6);
                c.rect(x - 11, y - 3, 6, 1, WHITE);
            }
            // Flowers, or at Easter branches with eggs, in a vase from Delft.
            Extra::Vase(season) => {
                let (stem, colours): (Rgb, &[Rgb]) = match season {
                    Season::Easter => (0xFF7B5A3C, &[0xFFF2A7B5, 0xFF8FC7E8, 0xFFFFE08A]),
                    Season::Valentine => (0xFF2F8F57, &[0xFFD7332B]),
                    Season::KingsDay => (0xFF2F8F57, &[0xFFF28C3A]),
                    _ => (0xFF2F8F57, &[0xFFE0453A, 0xFFFFD84A, 0xFFF2A7B5]),
                };
                let tips = [(-9, 25), (-6, 31), (-2, 27), (1, 34), (4, 28), (7, 32), (10, 25)];
                for (dx, up) in tips {
                    c.string((x as f32, y as f32 - 13.0), ((x + dx) as f32, (y - up) as f32), 0.0, stem);
                }
                for ((dx, up), colour) in tips.into_iter().zip(colours.iter().cycle()) {
                    if season == Season::Easter {
                        c.rect(x + dx - 1, y - up, 3, 4, *colour);
                        c.rect(x + dx - 1, y - up + 2, 3, 1, WHITE);
                    } else {
                        c.rect(x + dx - 1, y - up - 2, 3, 4, *colour);
                        c.rect(x + dx, y - up - 2, 1, 1, mix(*colour, INK, 0.3));
                    }
                }
                c.pill(x - 6, y - 14, 12, 14, INK);
                c.pill(x - 5, y - 13, 10, 12, WHITE);
                for row in [-11, -4] {
                    c.rect(x - 5, y + row, 10, 1, 0xFF3B6FC4);
                }
                (0..4).for_each(|n| c.rect(x - 4 + n * 2 + n / 2, y - 8 + n % 2, 1, 2, 0xFF3B6FC4));
            }
            Extra::Parasol => {
                c.rect(x - 2, y - 32, 4, 32, INK);
                c.rect(x - 1, y - 32, 2, 31, 0xFFD9D4C4);
                for row in 0..11 {
                    let half = [3, 6, 8, 10, 11, 12, 13, 14, 14, 15, 15][row as usize];
                    c.rect(x - half - 1, y - 38 + row, half * 2 + 2, 1, INK);
                    for dx in -half..half {
                        let stripe = (dx * 15 / half + 15) / 6 % 2 == 0;
                        c.dot(x + dx, y - 38 + row, if stripe { 0xFFD9564A } else { WHITE });
                    }
                }
                c.rect(x - 16, y - 27, 32, 1, INK);
                // A ball for the beach.
                c.pill(x + 5, y - 9, 10, 10, INK);
                c.pill(x + 6, y - 8, 8, 8, WHITE);
                c.rect(x + 6, y - 7, 2, 6, 0xFF4F9BEA);
                c.rect(x + 10, y - 8, 2, 8, 0xFFFFD84A);
            }
            Extra::Pumpkins => {
                for (px, py, rx, ry) in [(x - 2, y - 8, 10, 8), (x + 9, y - 4, 5, 4)] {
                    c.rect(px - 1, py - ry - 3, 2, 4, 0xFF3F7A45);
                    for (colour, line) in [(INK, 1), (0xFFD97A2B, 0)] {
                        (0..3).for_each(|n| c.oval(px, py - n, rx + line, ry - 1 + line, colour));
                    }
                    for rib in [-rx / 2, rx / 2] {
                        c.rect(px + rib, py - ry + 2, 1, ry * 2 - 3, 0xFFB8611F);
                    }
                }
                // A candle burns in the large one, and it grins.
                let face = [".x....x.", "xxx..xxx", "........", "x......x", "xxx.x.xx", ".xxxxxx."];
                for (row, line) in face.iter().enumerate() {
                    for (n, _) in line.bytes().enumerate().filter(|(_, b)| *b == b'x') {
                        c.dot(x - 6 + n as i32, y - 12 + row as i32, 0xFFFFE08A);
                    }
                }
            }
            Extra::Arcade => {
                c.pill(x - 9, y - 35, 18, 35, INK);
                c.rect(x - 8, y - 34, 16, 33, 0xFF7A3FB0);
                c.rect(x - 8, y - 34, 16, 5, 0xFFFFC02E);
                c.rect(x - 5, y - 32, 10, 1, 0xFFE0453A);
                c.rect(x - 6, y - 28, 12, 11, INK);
                c.rect(x - 8, y - 16, 16, 4, 0xFFB57AE0);
                c.rect(x - 5, y - 17, 1, 3, INK);
                c.rect(x - 6, y - 18, 3, 2, 0xFFE0453A);
                c.rect(x + 1, y - 15, 2, 1, 0xFF5BD17F);
                c.rect(x + 4, y - 15, 2, 1, 0xFFFFE08A);
                c.rect(x - 3, y - 8, 6, 4, 0xFF3C2058);
            }
            Extra::Coffee => {
                c.rect(x - 11, y - 15, 22, 15, INK);
                c.rect(x - 10, y - 14, 20, 3, 0xFFD9B98A);
                c.rect(x - 10, y - 11, 20, 10, 0xFF7B4F33);
                c.rect(x, y - 10, 1, 8, 0xFF5E3C26);
                c.rect(x - 8, y - 29, 13, 16, INK);
                c.rect(x - 7, y - 28, 11, 14, 0xFFC7CCDA);
                c.rect(x - 7, y - 28, 11, 3, 0xFFE0453A);
                c.rect(x - 5, y - 23, 7, 8, 0xFF343A52);
                c.rect(x - 3, y - 18, 3, 3, WHITE);
                c.rect(x + 6, y - 17, 3, 3, WHITE);
                c.rect(x + 6, y - 20, 3, 3, 0xFFFFC02E);
            }
            Extra::Tank => {
                c.rect(x - 12, y - 11, 24, 11, INK);
                c.rect(x - 11, y - 10, 22, 9, 0xFF6E452B);
                c.rect(x, y - 9, 1, 7, 0xFF4E2F1D);
                c.rect(x - 12, y - 28, 24, 18, INK);
                c.rect(x - 11, y - 27, 22, 2, 0xFFBFE9F5);
                c.rect(x - 11, y - 25, 22, 13, 0xFF2E8FC0);
                c.rect(x - 11, y - 14, 22, 3, 0xFFE3C78A);
            }
            Extra::Cooler => {
                c.rect(x - 6, y - 18, 12, 18, INK);
                c.rect(x - 5, y - 17, 10, 16, WHITE);
                c.rect(x - 3, y - 14, 2, 2, 0xFF3B82F6);
                c.rect(x + 1, y - 14, 2, 2, 0xFFE0453A);
                c.pill(x - 6, y - 31, 12, 14, INK);
                c.pill(x - 5, y - 30, 10, 12, 0xFF7CC8EE);
                c.rect(x - 4, y - 28, 2, 7, 0xFFC9EBFA);
            }
            // A high table with bitterballen, mustard and beer, and the crate below it.
            Extra::Drinks => {
                for leg in [-10, 8] {
                    c.rect(x + leg, y - 18, 2, 18, INK);
                }
                for n in 0..4 {
                    c.rect(x - 7 + n * 4, y - 13, 2, 4, 0xFF5E3C26);
                    c.rect(x - 7 + n * 4, y - 14, 2, 1, 0xFFFFD84A);
                }
                c.rect(x - 8, y - 10, 16, 10, INK);
                c.rect(x - 7, y - 9, 14, 8, 0xFF2F8F57);
                c.rect(x - 7, y - 9, 14, 1, 0xFF5BC46E);
                c.rect(x - 3, y - 7, 6, 2, INK);
                c.rect(x - 12, y - 21, 24, 4, INK);
                c.rect(x - 11, y - 20, 22, 2, 0xFFC79A63);
                for (dx, up) in [(-6, 23), (-3, 23), (0, 23), (-5, 26), (-2, 26)] {
                    c.rect(x + dx - 1, y - up - 1, 4, 4, INK);
                }
                for (dx, up) in [(-6, 23), (-3, 23), (0, 23), (-5, 26), (-2, 26)] {
                    c.rect(x + dx, y - up, 2, 2, 0xFFB8691F);
                    c.dot(x + dx, y - up, 0xFFE0963F);
                }
                c.rect(x - 9, y - 21, 14, 1, WHITE);
                for (dx, high) in [(-11, 7), (6, 7)] {
                    c.rect(x + dx, y - 21 - high, 5, high + 1, INK);
                    c.rect(x + dx + 1, y - 20 - high, 3, high - 1, 0xFFF2B53A);
                    c.rect(x + dx + 1, y - 20 - high, 3, 2, WHITE);
                }
            }
            Extra::Lamp => {
                c.rect(x - 4, y - 3, 8, 3, INK);
                c.rect(x - 1, y - 28, 2, 26, 0xFF2A2F42);
                for row in 0..9 {
                    let half = 4 + row / 2;
                    c.rect(x - half - 1, y - 37 + row, half * 2 + 2, 1, INK);
                    c.rect(x - half, y - 37 + row, half * 2, 1, if row == 8 { 0xFFE8B04A } else { 0xFFFFE3A0 });
                }
            }
            Extra::Table => {
                c.rect(x - 9, y - 10, 18, 10, INK);
                c.rect(x - 8, y - 9, 16, 5, 0xFFC79A63);
                c.rect(x - 8, y - 4, 16, 3, 0xFF8A5A3A);
                c.rect(x - 6, y - 12, 8, 4, 0xFF3B82F6);
                c.rect(x - 5, y - 13, 7, 2, 0xFFFFC02E);
                c.rect(x + 4, y - 13, 3, 4, WHITE);
            }
            Extra::Pong => {
                c.oval(x, y, 27, 4, 0x48000000);
                for leg in [-24, 21] {
                    c.rect(x + leg, y - 8, 3, 9, 0xFF2A2F42);
                }
                c.rect(x - 27, y - 19, 54, 14, INK);
                c.rect(x - 26, y - 18, 52, 10, 0xFF1E7A63);
                c.rect(x - 26, y - 18, 52, 1, WHITE);
                c.rect(x - 26, y - 13, 52, 1, 0xFF8CCBB9);
                c.rect(x - 26, y - 8, 52, 2, WHITE);
                c.rect(x - 1, y - 23, 2, 17, WHITE);
                (0..4).for_each(|n| c.rect(x - 1 + n % 2, y - 21 + n * 4, 1, 2, 0xFF8C93A8));
            }
            Extra::Tv => {
                c.rect(x - 16, y - 5, 32, 6, INK);
                c.rect(x - 15, y - 4, 30, 4, 0xFF7B4F33);
                c.pill(x - 19, y - 26, 38, 22, INK);
                c.rect(x - 18, y - 25, 36, 20, FRAME);
                c.rect(x - 17, y - 24, 34, 18, OFF);
                (0..6).for_each(|n| c.rect(x - 12 + n, y - 21 + n, 3, 1, SHINE));
            }
            Extra::Race => {
                // The screen, and the wheel on its stand.
                c.rect(x - 2, y - 4, 4, 8, INK);
                c.pill(x - 21, y - 27, 42, 24, INK);
                c.rect(x - 20, y - 26, 40, 22, FRAME);
                c.rect(x - 19, y - 25, 38, 20, OFF);
                (0..6).for_each(|n| c.rect(x - 14 + n, y - 22 + n, 3, 1, SHINE));
                c.rect(x - 13, y + 1, 26, 3, INK);
                c.oval(x, y + 5, 11, 5, INK);
                c.oval(x, y + 5, 9, 3, 0xFF4A5270);
            }
            Extra::Plant | Extra::Cactus => {}
        }
    }

    fn alive(self, c: &mut Canvas, x: i32, y: i32, t: i64) {
        let back = |t: i64, most: i64| (t.rem_euclid(2 * most)).min(2 * most - t.rem_euclid(2 * most)) as i32;
        match self {
            Extra::Arcade => {
                // Invaders that go left and right, and a shot.
                let side = back(t / 2, 4);
                for (n, row) in (0..3).flat_map(|n| (0..2).map(move |r| (n, r))) {
                    c.rect(x - 5 + n * 3 + side / 2, y - 27 + row * 3, 2, 2, [0xFF5BD17F, 0xFFFF7AD0][row as usize]);
                }
                c.rect(x - 4 + back(t, 7), y - 19, 2, 1, WHITE);
                c.rect(x + 1 - side, y - 20 - (t % 4) as i32, 1, 1, 0xFFFFE08A);
            }
            Extra::Coffee => {
                let up = (t % 4) as i32;
                c.dot(x - 2 + up % 2, y - 20 - up, 0xB0FFFFFF);
                c.dot(x + 7 - up % 2, y - 22 - up, 0x80FFFFFF);
            }
            Extra::Tank => {
                for (n, colour) in [(0, 0xFFFF8A3C), (1, 0xFFFFE08A), (2, 0xFFFF6FA0)] {
                    let at = t / (1 + n) + n * 9;
                    let (side, right) = (back(at, 17), at.rem_euclid(34) < 17);
                    let (fx, fy) = (x - 9 + side, y - 24 + n as i32 * 3);
                    c.rect(fx, fy, 3, 2, colour);
                    c.rect(if right { fx - 1 } else { fx + 3 }, fy, 1, 1, colour);
                    c.dot(if right { fx + 2 } else { fx }, fy, INK);
                }
                for n in 0..2 {
                    c.rect(x - 8 + n * 14 + (t / 5) as i32 % 2, y - 18, 1, 2, 0xFF3FBF6E);
                    c.rect(x - 8 + n * 14, y - 16, 1, 3, 0xFF3FBF6E);
                }
            }
            // A road that comes to you.
            Extra::Race => {
                let (left, top, turn) = (x - 19, y - 25, bend(t));
                c.rect(left, top, 38, 8, 0xFF7FB2D0);
                c.rect(left, top + 5, 38, 3, 0xFFDDBE93);
                for n in 0..5 {
                    let hill = (n * 9 - turn * 2 + (bend(t / 8) * 3)).rem_euclid(38);
                    c.rect(left + hill, top + 6, 5.min(38 - hill), 2, 0xFF5B6FA8);
                }
                for row in 0..12 {
                    let (far, near) = (11 - row, row + 1);
                    let stripe = (40 / near as i64 + t) % 4 < 2;
                    let (middle, half) = (19 + turn * far * far / 22, 1 + near * 5 / 4);
                    let mut part = |from: i32, to: i32, colour: Rgb| {
                        let (from, to) = (from.clamp(0, 38), to.clamp(0, 38));
                        c.rect(left + from, top + 8 + row, to - from, 1, colour);
                    };
                    part(0, 38, 0xFF4A9058);
                    part(middle - half - 1, middle + half + 1, 0xFFC9C6BC);
                    part(middle - half, middle + half, 0xFF555B70);
                    if stripe {
                        part(middle, middle + 1 + near / 8, WHITE);
                    }
                }
                // The car in front.
                let (cx, cy) = (x - 3 + turn * 2 + back(t / 2, 4) - 2, top + 11 + back(t / 5, 2));
                c.rect(cx, cy, 7, 4, INK);
                c.rect(cx + 1, cy - 1, 5, 4, 0xFFFFC02E);
                c.rect(cx + 2, cy, 3, 1, 0xFF2A2F42);
                c.rect(cx + 1, cy + 2, 1, 1, 0xFFE0453A);
                c.rect(cx + 5, cy + 2, 1, 1, 0xFFE0453A);
            }
            // A match: two teams run after a ball.
            Extra::Tv => {
                let (left, top) = (x - 17, y - 24);
                c.rect(left, top, 34, 18, 0xFF3F8F5A);
                c.rect(x, top, 1, 18, 0xFFCDEBD3);
                for side in [left, left + 31] {
                    c.rect(side, top + 5, 3, 8, 0xFFCDEBD3);
                }
                let (bx, by) = (2 + back(t, 29), 2 + back(t + 5, 13));
                for n in 0..8 {
                    let (home, row) = (n % 4 * 8 + 3, n / 4 * 8 + n % 3 * 2);
                    let (px, py) = (home + (bx - home) / 3, row + (by - row) / 3);
                    c.rect(left + px, top + py, 1, 2, if n % 2 == 0 { 0xFFE0453A } else { 0xFF2447C7 });
                }
                c.rect(left + bx, top + by, 1, 1, WHITE);
            }
            Extra::Cooler => {
                let up = (t % 40) as i32;
                if up < 10 {
                    c.dot(x + 1, y - 20 - up, WHITE);
                }
            }
            _ => {}
        }
    }
}

/// A cuckoo clock. The bird lives behind the small door in its roof.
fn clock(c: &mut Canvas, x: i32, y: i32, local: i64) {
    const WOOD: Rgb = 0xFF8A5A3A;
    for (side, long) in [(-5, 3), (4, 5)] {
        c.rect(x + side, y + 25, 1, long, 0xFF2A2F42);
        c.rect(x + side - 1, y + 25 + long, 3, 3, 0xFF5E3C26);
    }
    c.rect(x - 10, y + 3, 20, 22, INK);
    c.rect(x - 9, y + 3, 18, 21, WOOD);
    for (colour, more) in [(INK, 1), (0xFFA8553A, 0)] {
        for row in 0..6 {
            let half = 1 + row * 2 + more;
            c.rect(x - half, y - 1 + row - more, half * 2, 1 + 2 * more, colour);
        }
    }
    c.rect(x - 3, y + 2, 6, 6, INK);
    c.rect(x - 2, y + 3, 4, 4, 0xFFB08B66);
    c.rect(x, y + 3, 1, 4, 0xFF6E452B);
    let y = y + 16;
    c.oval(x, y, 7, 7, INK);
    c.oval(x, y, 6, 6, WHITE);
    let minutes = local.rem_euclid(86400) as f64 / 60.0;
    for (turn, long, colour) in [(minutes / 720.0, 3.0, INK), (minutes / 60.0, 5.0, 0xFF5A607A)] {
        let (dx, dy) = ((turn * TAU).sin() * long, -(turn * TAU).cos() * long);
        c.string((x as f32, y as f32), (x as f32 + dx as f32, y as f32 + dy as f32), 0.0, colour);
    }
}

// ── The room itself ─────────────────────────────────────────────

/// A plain carpet with a fine weave, below a step.
fn carpet(c: &mut Canvas, top: i32) {
    c.rect(0, top, c.w, c.h - top, 0xFF383F58);
    for y in (top + 4..c.h).step_by(3) {
        (y % 2 * 3..c.w).step_by(6).for_each(|x| c.dot(x, y, 0xFF3E4660));
    }
    c.rect(0, top, c.w, 1, 0xFF8A6A50);
    c.rect(0, top + 1, c.w, 2, 0x50000000);
}

/// Long planks of different lengths and tones.
fn planks(c: &mut Canvas, from: i32, to: i32) {
    for y in from..to {
        let row = (y - from) / 7;
        let edge = (y - from) % 7 == 6;
        let mut x = -((hash(&format!("row {row}")) % 90) as i32);
        for n in 0.. {
            let h = hash(&format!("{row} {n}"));
            let long = 70 + (h % 60) as i32;
            let tone = mix(0xFF74533F, 0xFF65462F, (h >> 12 & 255) as f32 / 255.0);
            c.rect(x, y, long - 1, 1, if edge { mix(tone, 0xFF3A261A, 0.35) } else { tone });
            c.rect(x + long - 1, y, 1, 1, mix(tone, 0xFF3A261A, 0.5));
            if (y - from) % 7 == (h >> 20) as i32 % 5 {
                c.rect(x + 8 + (h >> 24) as i32 % 20, y, 18, 1, mix(tone, 0xFF3A261A, 0.14)); // Grain.
            }
            x += long;
            if x >= c.w {
                break;
            }
        }
    }
}

/// A window on the city, with the light of this moment.
fn window(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, sun: Sun) {
    let (light, red) = (sun.light(), sun.red());
    c.rect(x - 2, y - 2, w + 4, h + 4, INK);
    c.rect(x - 1, y - 1, w + 2, h + 2, mix(0xFF8D86A0, 0xFFE2DCCB, light));
    let high = mix(mix(0xFF0B1030, 0xFF5DA9E0, light), 0xFF7A5C9E, red * 0.4);
    let low = mix(mix(0xFF232B5C, 0xFFBFE3F2, light), 0xFFFF9A5A, red * 0.85);
    let house = mix(mix(0xFF0C1026, 0xFF6F86A3, light), 0xFF6B4A66, red * 0.4);
    for yy in 0..h {
        for xx in 0..w {
            let (wx, up) = (x + xx, h - 1 - yy);
            let roof = roof(wx, h);
            let spark = hash(&format!("{wx} {yy}"));
            c.dot(
                wx,
                y + yy,
                if up < roof {
                    let lit = wx % 8 % 3 == 1 && up % 3 == 1 && up + 1 < roof && !spark.is_multiple_of(3);
                    if lit { mix(mix(house, HOME, 0.3), mix(house, WHITE, 0.2), light) } else { house }
                } else if spark.is_multiple_of(41) && light < 0.5 {
                    mix(high, WHITE, 0.7 * (1.0 - light * 2.0))
                } else {
                    // The steps of the sky are wide, as in the rest of the art.
                    mix(high, low, (yy * 5 / h) as f32 / 4.0)
                },
            );
        }
    }
    let frame = mix(0xFF8D86A0, 0xFFE2DCCB, light);
    c.rect(x + w / 2 - 1, y, 2, h, frame);
    c.rect(x - 3, y + h + 1, w + 6, 2, mix(frame, WHITE, 0.2));
    c.rect(x - 3, y + h + 3, w + 6, 1, 0x60000000);
}

/// How high the house is that stands at `x` outside, in a window of `h` high.
fn roof(x: i32, h: i32) -> i32 {
    h / 5 + (hash(&format!("house {}", x / 8)) % (h as u64 * 2 / 5).max(1)) as i32
}

/// In the dark: one bright window in the city for each thread that you snoozed. A new one does not
/// move the others.
pub fn homes(c: &mut Canvas, p: &Plan, sun: Sun, asleep: usize) {
    let mut free = vec![];
    for i in 0..p.cols {
        let left = at(p, Spot::Desk(i)).0 - WINDOW.0 / 2;
        for side in (1..WINDOW.0 - 1).filter(|s| (left + s) % 8 % 3 == 1 && (left + s) % 8 < 7) {
            // Not behind the bar in the middle.
            if (WINDOW.0 / 2 - 2..=WINDOW.0 / 2).contains(&side) {
                continue;
            }
            for up in (1..roof(left + side, WINDOW.1) - 1).step_by(3) {
                free.push((hash(&format!("home {i} {side} {up}")), left + side, window_y(p) + WINDOW.1 - 2 - up));
            }
        }
    }
    free.sort();
    for (_, x, y) in free.into_iter().take(asleep) {
        c.rect(x, y, 2, 2, alpha(HOME, 1.0 - sun.light()));
    }
}

/// Sun on the floor, below a window.
fn sunlight(c: &mut Canvas, x: i32, floor: i32, end: i32, sun: Sun) {
    let warm = mix(0xFFFFF0C4, 0xFFFFA25E, sun.red());
    let lean = if sun.past_noon { 1 } else { -1 };
    for y in 2..40.min(end - floor) {
        let left = x - WINDOW.0 / 2 + lean * y / 2 - y / 8;
        let fade = 1.0 - y as f32 / 44.0;
        let half = WINDOW.0 / 2 + y / 8 - 1;
        for pane in [left, left + half + 2] {
            c.rect(pane, floor + y, half, 1, alpha(warm, 0.24 * sun.light() * fade));
        }
    }
}

/// Darker corners, so that the eye goes to the middle.
fn vignette(c: &mut Canvas) {
    let (w, h) = (c.w as f32, c.h as f32);
    for y in 0..c.h {
        for x in 0..c.w {
            let (dx, dy) = (x as f32 / w * 2.0 - 1.0, y as f32 / h * 2.0 - 1.0);
            let far = ((dx * dx * dx * dx + dy * dy * dy * dy) * 4.0) as i32; // In steps.
            c.dot(x, y, alpha(0xFF090B1A, 0.045 * far as f32));
        }
    }
}

pub fn door(c: &mut Canvas, p: &Plan, open: bool) {
    let (x, floor) = (CORRIDOR / 2 - 9, p.floor());
    let y = floor - 27;
    c.rect(x - 1, y - 1, 20, 28, INK);
    c.rect(x, y, 18, 27, 0xFFB08B66);
    c.rect(x + 2, y + 2, 14, 25, if open { 0xFF12142A } else { 0xFF8A5A3A });
    if open {
        c.rect(x + 2, y + 2, 4, 25, 0xFF8A5A3A);
        c.rect(x + 5, y + 2, 1, 25, 0xFF5E3C26);
    } else {
        c.rect(x + 4, y + 4, 10, 8, 0xFF6E452B);
        c.rect(x + 4, y + 15, 10, 9, 0xFF7B4F33);
        c.rect(x + 13, y + 13, 2, 2, 0xFFFFC02E);
    }
}

fn alpha(c: Rgb, a: f32) -> Rgb {
    (c & 0xFFFFFF) | (((a.clamp(0.0, 1.0) * 255.0) as u32) << 24)
}
