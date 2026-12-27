//! Whole pixels: a canvas, sprites, and the art of the cast.

use crate::draw::{INK, Rgb, Slate, WHITE, blend, mix, plain};
use crate::font;

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

#[derive(Clone)]
pub struct Sprite {
    pub w: i32,
    pub h: i32,
    px: Vec<u32>,
}

/// The same colour with less of it.
pub fn soft(p: Rgb) -> Rgb {
    let [b, g, r, _] = p.to_le_bytes().map(u32::from);
    let gray = (r * 77 + g * 150 + b * 29) >> 8;
    let soft = |c: u32| (c * 11 + gray * 5) >> 4;
    0xFF000000 | soft(r) << 16 | soft(g) << 8 | soft(b)
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h, px: vec![INK; (w * h) as usize] }
    }

    pub fn dot(&mut self, x: i32, y: i32, c: Rgb) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let at = &mut self.px[(y * self.w + x) as usize];
        *at = match c >> 24 {
            255 => c,
            0 => return,
            a => blend(*at, c, a),
        };
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        let (left, right) = (x.clamp(0, self.w), (x + w).clamp(0, self.w));
        for yy in y.max(0)..(y + h).min(self.h) {
            let row = yy * self.w;
            let Some(row) = self.px.get_mut((row + left) as usize..(row + right) as usize) else { return };
            match c >> 24 {
                255 => row.fill(c),
                a => row.iter_mut().for_each(|p| *p = blend(*p, c, a)),
            }
        }
    }

    /// A filled box with its corners cut off.
    pub fn pill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        self.rect(x + 1, y, w - 2, h, c);
        self.rect(x, y + 1, 1, h - 2, c);
        self.rect(x + w - 1, y + 1, 1, h - 2, c);
    }

    pub fn oval(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, c: Rgb) {
        for dy in -ry..=ry {
            let half = (rx as f32 * (1.0 - (dy * dy) as f32 / (ry * ry) as f32).sqrt()) as i32;
            self.rect(cx - half, cy + dy, half * 2, 1, c);
        }
    }

    /// Light that fades out to its edge. `c` has the alpha of the middle.
    pub fn glow(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, c: Rgb) {
        for (dy, dx) in (-ry..=ry).flat_map(|dy| (-rx..=rx).map(move |dx| (dy, dx))) {
            let far = (dx * dx) as f32 / (rx * rx) as f32 + (dy * dy) as f32 / (ry * ry) as f32;
            let a = (c >> 24) as f32 * (1.0 - far).max(0.0);
            self.dot(cx + dx, cy + dy, c & 0xFFFFFF | (a as u32) << 24);
        }
    }

    /// Soft colours: each one goes a part of the way to its own gray.
    pub fn soften(&mut self, room: &Canvas, soft_room: &[u32]) {
        // Most of it is only the room.
        for ((some, room), ready) in self.px.chunks_mut(16).zip(room.px.chunks(16)).zip(soft_room.chunks(16)) {
            if some == room {
                some.copy_from_slice(ready);
            } else {
                some.iter_mut().for_each(|p| *p = soft(*p));
            }
        }
    }

    /// A part of the picture, to put it back later.
    pub fn copy(&self, x: i32, y: i32, w: i32, h: i32) -> Sprite {
        let at = |x: i32, y: i32| match x >= 0 && y >= 0 && x < self.w && y < self.h {
            true => self.px[(y * self.w + x) as usize],
            false => 0,
        };
        Sprite { w, h, px: (0..w * h).map(|i| at(x + i % w, y + i / w)).collect() }
    }

    pub fn blit(&mut self, s: &Sprite, x: i32, y: i32) {
        self.part(s, (0, 0, s.w, s.h), x, y, false);
    }

    /// Draw a part (x, y, w, h) of a sprite, mirrored when `flip`.
    pub fn part(&mut self, s: &Sprite, (sx, sy, w, h): (i32, i32, i32, i32), x: i32, y: i32, flip: bool) {
        for yy in 0..h {
            for xx in 0..w {
                let from = if flip { w - 1 - xx } else { xx };
                self.dot(x + xx, y + yy, s.px[((sy + yy) * s.w + sx + from) as usize]);
            }
        }
    }

    /// A slack string between two points.
    pub fn string(&mut self, a: (f32, f32), b: (f32, f32), slack: f32, c: Rgb) {
        let steps = ((a.0 - b.0).abs().max((a.1 - b.1).abs()) * 1.5).max(1.0) as i32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let sag = slack * 4.0 * t * (1.0 - t);
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t + sag);
            self.dot(x.round() as i32, y.round() as i32, c);
        }
    }

    /// Text with a dark drop shadow, centred on `cx`.
    pub fn label(&mut self, s: &str, cx: i32, y: i32, c: Rgb) {
        let x = cx - Self::text_w(s) / 2;
        self.text(s, x + 1, y + 1, 0xC0101018);
        self.text(s, x, y, c);
    }
}

impl Slate for Canvas {
    const PAD: i32 = 5;
    const CALL: Rgb = 0xFFFFC02E;
    const RED: Rgb = 0xFFFF6B5E;

    fn units(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    fn text_w(s: &str) -> i32 {
        plain(s).map(advance).sum::<i32>() - 1
    }

    fn text(&mut self, s: &str, x: i32, y: i32, c: Rgb) {
        let mut x = x;
        for ch in plain(s) {
            for (i, bits) in font::dots(ch).iter().enumerate() {
                (0..8).filter(|row| bits >> row & 1 == 1).for_each(|row| self.dot(x + i as i32, y + row, c));
            }
            x += advance(ch);
        }
    }

    fn panel(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.pill(x + 1, y + 2, w, h, 0x60000000);
        self.pill(x - 1, y - 1, w + 2, h + 2, INK);
        self.pill(x, y, w, h, 0xFF262B42);
    }

    fn swatch(&mut self, x: i32, y: i32, c: Rgb) {
        self.pill(x, y, 7, 7, c);
    }

    fn row(&mut self, x: i32, y: i32, w: i32, c: Rgb) {
        self.rect(x + 3, y - 2, w - 6, 11, 0xFF373F5A);
        self.rect(x + 2, y - 2, 2, 11, c);
    }
}

fn advance(c: u8) -> i32 {
    font::dots(c).len() as i32 + 1
}

impl Sprite {
    pub fn png(bytes: &[u8]) -> Self {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = dec.read_info().expect("bundled art");
        let mut buf = vec![0; r.output_buffer_size().expect("bundled art")];
        let info = r.next_frame(&mut buf).expect("bundled art");
        let px = match info.color_type {
            png::ColorType::GrayscaleAlpha => {
                buf.as_chunks::<2>().0.iter().map(|p| u32::from_be_bytes([p[1], p[0], p[0], p[0]])).collect()
            }
            _ => buf.as_chunks::<4>().0.iter().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect(),
        };
        Self { w: info.width as i32, h: info.height as i32, px }
    }

    /// Rows of one letter per pixel; `colour` gives the colour of a letter, 0 for none.
    /// A dark line goes around the shape, so the result is 2 pixels wider and higher.
    pub fn letters(rows: &[&str], colour: impl Fn(u8) -> Rgb) -> Self {
        let (w, h) = (rows[0].len() as i32 + 2, rows.len() as i32 + 2);
        let mut px = vec![0; (w * h) as usize];
        for (y, row) in rows.iter().enumerate() {
            for (x, b) in row.bytes().enumerate() {
                px[(y + 1) * w as usize + x + 1] = colour(b);
            }
        }
        let solid = px.clone();
        let at = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && solid[(y * w + x) as usize] != 0;
        for y in 0..h {
            for x in 0..w {
                if !at(x, y) && (at(x - 1, y) || at(x + 1, y) || at(x, y - 1) || at(x, y + 1)) {
                    px[(y * w + x) as usize] = INK;
                }
            }
        }
        Self { w, h, px }
    }

    /// Gray art in a colour: its middle tone becomes the colour, its shading stays.
    pub fn tint(&self, c: Rgb) -> Self {
        let lum = |p: u32| ((p >> 16 & 255) * 3 + (p >> 8 & 255) * 6 + (p & 255)) as f32 / 2550.0;
        let solid: Vec<f32> = self.px.iter().filter(|p| **p >> 24 > 0).map(|p| lum(*p)).collect();
        let mid = (solid.iter().sum::<f32>() / solid.len().max(1) as f32).max(0.05);
        let px = self.px.iter().map(|&p| {
            let l = lum(p);
            let out = if l <= mid { mix(0xFF000000, c, (l / mid).powf(0.8)) } else { mix(c, WHITE, (l - mid) * 1.4) };
            (p & 0xFF000000) | (out & 0xFFFFFF)
        });
        Self { px: px.collect(), ..*self }
    }

    fn swap(&self, table: &[(u32, u32)]) -> Self {
        let px = self.px.iter().map(|&p| {
            let to = table.iter().find(|(from, _)| *from == p & 0xFFFFFF);
            to.map_or(p, |(_, to)| (p & 0xFF000000) | to)
        });
        Self { px: px.collect(), ..*self }
    }

    fn under(&mut self, top: &Sprite) {
        for (a, b) in self.px.iter_mut().zip(&top.px) {
            if b >> 24 > 127 {
                *a = *b;
            }
        }
    }
}

// ── Cast ────────────────────────────────────────────────────────

macro_rules! art {
    ($($name:literal),+ $(,)?) => { [$(include_bytes!(concat!("../../../assets/people/", $name, ".png")) as &[u8]),+] };
}

const HAIR: [&[u8]; 10] = art!(
    "hair_bob",
    "hair_bowl_cut",
    "hair_high_ponytail",
    "hair_long",
    "hair_mop",
    "hair_parted",
    "hair_short",
    "hair_shoulder_length",
    "hair_slicked_back",
    "hair_spiky",
);
const HAIR_COLOURS: [Rgb; 8] =
    [0xFF3A2619, 0xFF6B4423, 0xFFB5793A, 0xFFE0BC6A, 0xFF23232B, 0xFFA33B20, 0xFFB9B4AA, 0xFF5B3F73];
const PANTS: [Rgb; 5] = [0xFF33405E, 0xFF4A4A55, 0xFF6B5842, 0xFF2C2F3A, 0xFF4E6072];
/// Skin as drawn, then the swaps that Pixel Agents uses for its other skins.
const SKIN_FROM: [u32; 10] =
    [0x493e38, 0xe9a384, 0xfbbf97, 0xe29878, 0xc5896e, 0xffd8b2, 0x84523a, 0xffa172, 0x403632, 0xffc694];
const SKINS: [[u32; 10]; 4] = [
    SKIN_FROM,
    [0x705e56, 0xfcd6c4, 0xffede5, 0xcf9d86, 0xe1aa91, 0xfff6f2, 0xba917e, 0xfff7f4, 0x403632, 0xfff7f4],
    [0x423732, 0xb67352, 0xe08d64, 0xac6847, 0x8c583f, 0xffa77c, 0x84523a, 0xffa172, 0x403632, 0xffa172],
    [0x231e1d, 0x5f4132, 0x75503d, 0x593b2c, 0x493227, 0x865e4c, 0x452e24, 0x855b46, 0x221e1c, 0x855b46],
];

const MINI: [&str; 12] = [
    "..hhhhh..",
    ".hhhhhhh.",
    ".hhssshh.",
    ".hsesesh.",
    ".hsssssh.",
    "..sssss..",
    "..ttttt..",
    ".sttttts.",
    ".sttttts.",
    "..ppppp..",
    "..pp.pp..",
    "..kk.kk..",
];

/// The head of an intern who looks to the right: it takes the place of the first rows.
const ASIDE: [&str; 5] = ["..hhhhh..", ".hhhhhhh.", ".hhhssss.", ".hhhsese.", ".hhhssss."];

/// How one employee looks: a sheet of 8 frames (walk 0-2, type 3-4, read 5-6, sit 7) by 3 views
/// (front, back, right).
pub struct Look {
    pub sheet: Sprite,
    /// The front of the sheet again, with only the eyelids: draw it on top to blink.
    pub lids: Sprite,
    pub skin: Rgb,
}

impl Look {
    pub fn new(seed: u64, shirt: Rgb) -> Self {
        let (hair_colour, skin, pants) = palette(seed);
        let [body, eyes, iris, lashes, trousers, top, shoes, beard, moustache, glasses, paper] =
            art!("body", "eyes", "iris", "lashes", "pants", "shirt", "shoes", "beard", "moustache", "glasses", "paper")
                .map(Sprite::png);
        let swaps: Vec<(u32, u32)> = SKIN_FROM.into_iter().zip(*skin).collect();
        let mut sheet = body.swap(&swaps);
        let asleep = sheet.clone();
        sheet.under(&eyes);
        sheet.under(&iris.tint(0xFF4A5A6A));
        let awake = sheet.clone();
        sheet.under(&lashes);
        sheet.under(&trousers.tint(pants));
        sheet.under(&top.tint(shirt));
        sheet.under(&shoes.tint(0xFFD8D8DC));
        sheet.under(&Sprite::png(HAIR[seed as usize % HAIR.len()]).tint(hair_colour));
        match (seed >> 32) % 8 {
            0 => sheet.under(&beard.tint(hair_colour)),
            1 => sheet.under(&moustache.tint(hair_colour)),
            2 | 3 => sheet.under(&glasses),
            _ => {}
        }
        sheet.under(&paper);
        let eye = |i: usize| awake.px[i] != asleep.px[i] && awake.px[i] == sheet.px[i];
        let lid = |i: usize| match (eye(i), eye(i + sheet.w as usize)) {
            (true, true) => asleep.px[i],
            (true, false) => mix(asleep.px[i], INK, 0.6), // The line of a closed eye.
            _ => 0,
        };
        let lids = Sprite { w: sheet.w, h: 32, px: (0..sheet.w as usize * 32).map(lid).collect() };
        Self { sheet, lids, skin: 0xFF000000 | skin[1] }
    }
}

fn palette(seed: u64) -> (Rgb, &'static [Rgb; 10], Rgb) {
    let pick = |shift: u32, n: usize| (seed >> shift) as usize % n;
    let hair_colour = HAIR_COLOURS[pick(8, HAIR_COLOURS.len())];
    let skin = &SKINS[pick(16, SKINS.len())];
    let pants = PANTS[pick(24, PANTS.len())];
    (hair_colour, skin, pants)
}

/// An intern: from the front, and with the head to the right.
pub struct Mini {
    pub front: Sprite,
    pub aside: Sprite,
    pub skin: Rgb,
}

pub fn mini(seed: u64, shirt: Rgb) -> Mini {
    let mut aside = MINI;
    aside[..ASIDE.len()].copy_from_slice(&ASIDE);
    let skin = 0xFF000000 | palette(seed).1[2];
    Mini { front: dressed(&MINI, seed, shirt), aside: dressed(&aside, seed, shirt), skin }
}

fn dressed(rows: &[&str], seed: u64, shirt: Rgb) -> Sprite {
    let (hair_colour, skin, pants) = palette(seed);
    Sprite::letters(rows, |b| match b {
        b'h' => hair_colour,
        b's' => 0xFF000000 | skin[2],
        b'e' | b'k' => INK,
        b't' => shirt,
        b'p' => pants,
        _ => 0,
    })
}

pub fn balloon(c: Rgb) -> Sprite {
    let rows = [
        "..bbbbb..",
        ".bwwbbbb.",
        "bwwbbbbbb",
        "bwbbbbbbb",
        "bbbbbbbbd",
        "bbbbbbbbd",
        ".bbbbbdd.",
        "..bbbdd..",
        "...bdd...",
        "....d....",
    ];
    Sprite::letters(&rows, |b| match b {
        b'b' => c,
        b'w' => mix(c, WHITE, 0.75),
        b'd' => mix(c, INK, 0.3),
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::hash;

    #[test]
    fn every_look_can_be_drawn() {
        for i in 0..200 {
            let look = Look::new(hash(&format!("thread-{i}")), 0xFF2563EB);
            assert_eq!((look.sheet.w, look.sheet.h), (128, 96));
        }
    }
}
