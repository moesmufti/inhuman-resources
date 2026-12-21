//! Pixels: a canvas, sprites, a small font, and the art of the cast.

/// Colours are 0xAARRGGBB, which is the byte order that CoreGraphics reads without a copy.
pub type Rgb = u32;

pub const INK: Rgb = 0xFF1B1D2A;
pub const WHITE: Rgb = 0xFFF2F0E6;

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
    pub fn soften(&mut self) {
        for p in &mut self.px {
            let [b, g, r, _] = p.to_le_bytes().map(u32::from);
            let gray = (r * 77 + g * 150 + b * 29) >> 8;
            let soft = |c: u32| (c * 11 + gray * 5) >> 4;
            *p = 0xFF000000 | soft(r) << 16 | soft(g) << 8 | soft(b);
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

    pub fn text(&mut self, s: &str, x: i32, y: i32, c: Rgb) {
        let mut x = x;
        for ch in plain(s) {
            let cols = glyph(ch);
            for (i, bits) in cols.iter().enumerate() {
                for row in 0..8 {
                    if bits >> row & 1 == 1 {
                        self.dot(x + i as i32, y + row, c);
                    }
                }
            }
            x += advance(ch);
        }
    }

    /// Text with a dark drop shadow, centred on `cx`.
    pub fn label(&mut self, s: &str, cx: i32, y: i32, c: Rgb) {
        let x = cx - text_w(s) / 2;
        self.text(s, x + 1, y + 1, 0xC0101018);
        self.text(s, x, y, c);
    }
}

/// `c` over `under`, with `a` from 0 to 255. Two channels in one go.
fn blend(under: Rgb, c: Rgb, a: u32) -> Rgb {
    let a = a + (a >> 7);
    let of = |mask: u32| (((under & mask) as u64 * (256 - a) as u64 + (c & mask) as u64 * a as u64) >> 8) as u32 & mask;
    0xFF000000 | of(0xFF00FF) | of(0x00FF00)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let ch = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    0xFF000000 | ch(16) | ch(8) | ch(0)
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

// ── Font ────────────────────────────────────────────────────────

/// The classic 5x7 face, one byte per column, lowest bit on top, from ' ' to '~'.
/// Letters such as g and p go one row lower.
#[rustfmt::skip]
const FONT: [[u8; 5]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], [0x00, 0x00, 0x5F, 0x00, 0x00], [0x00, 0x07, 0x00, 0x07, 0x00],
    [0x14, 0x7F, 0x14, 0x7F, 0x14], [0x24, 0x2A, 0x7F, 0x2A, 0x12], [0x23, 0x13, 0x08, 0x64, 0x62],
    [0x36, 0x49, 0x55, 0x22, 0x50], [0x00, 0x00, 0x07, 0x00, 0x00], [0x00, 0x1C, 0x22, 0x41, 0x00],
    [0x00, 0x41, 0x22, 0x1C, 0x00], [0x08, 0x2A, 0x1C, 0x2A, 0x08], [0x08, 0x08, 0x3E, 0x08, 0x08],
    [0x00, 0x50, 0x30, 0x00, 0x00], [0x00, 0x08, 0x08, 0x08, 0x00], [0x00, 0x60, 0x60, 0x00, 0x00],
    [0x20, 0x10, 0x08, 0x04, 0x02], [0x3E, 0x41, 0x41, 0x3E, 0x00], [0x00, 0x42, 0x7F, 0x40, 0x00],
    [0x42, 0x61, 0x51, 0x49, 0x46], [0x21, 0x41, 0x45, 0x4B, 0x31], [0x18, 0x14, 0x12, 0x7F, 0x10],
    [0x27, 0x45, 0x45, 0x45, 0x39], [0x3C, 0x4A, 0x49, 0x49, 0x30], [0x01, 0x71, 0x09, 0x05, 0x03],
    [0x36, 0x49, 0x49, 0x49, 0x36], [0x06, 0x49, 0x49, 0x29, 0x1E], [0x00, 0x66, 0x66, 0x00, 0x00],
    [0x00, 0x56, 0x36, 0x00, 0x00], [0x08, 0x14, 0x22, 0x41, 0x00], [0x14, 0x14, 0x14, 0x14, 0x14],
    [0x00, 0x41, 0x22, 0x14, 0x08], [0x02, 0x01, 0x51, 0x09, 0x06], [0x32, 0x49, 0x79, 0x41, 0x3E],
    [0x7E, 0x11, 0x11, 0x11, 0x7E], [0x7F, 0x49, 0x49, 0x49, 0x36], [0x3E, 0x41, 0x41, 0x41, 0x22],
    [0x7F, 0x41, 0x41, 0x22, 0x1C], [0x7F, 0x49, 0x49, 0x49, 0x41], [0x7F, 0x09, 0x09, 0x09, 0x01],
    [0x3E, 0x41, 0x49, 0x49, 0x7A], [0x7F, 0x08, 0x08, 0x08, 0x7F], [0x00, 0x41, 0x7F, 0x41, 0x00],
    [0x20, 0x40, 0x41, 0x3F, 0x01], [0x7F, 0x08, 0x14, 0x22, 0x41], [0x7F, 0x40, 0x40, 0x40, 0x40],
    [0x7F, 0x02, 0x0C, 0x02, 0x7F], [0x7F, 0x04, 0x08, 0x10, 0x7F], [0x3E, 0x41, 0x41, 0x41, 0x3E],
    [0x7F, 0x09, 0x09, 0x09, 0x06], [0x3E, 0x41, 0x51, 0x21, 0x5E], [0x7F, 0x09, 0x19, 0x29, 0x46],
    [0x46, 0x49, 0x49, 0x49, 0x31], [0x01, 0x01, 0x7F, 0x01, 0x01], [0x3F, 0x40, 0x40, 0x40, 0x3F],
    [0x1F, 0x20, 0x40, 0x20, 0x1F], [0x3F, 0x40, 0x38, 0x40, 0x3F], [0x63, 0x14, 0x08, 0x14, 0x63],
    [0x07, 0x08, 0x70, 0x08, 0x07], [0x61, 0x51, 0x49, 0x45, 0x43], [0x00, 0x7F, 0x41, 0x41, 0x00],
    [0x02, 0x04, 0x08, 0x10, 0x20], [0x00, 0x41, 0x41, 0x7F, 0x00], [0x04, 0x02, 0x01, 0x02, 0x04],
    [0x40, 0x40, 0x40, 0x40, 0x40], [0x00, 0x01, 0x02, 0x04, 0x00], [0x20, 0x54, 0x54, 0x54, 0x78],
    [0x7F, 0x48, 0x44, 0x44, 0x38], [0x38, 0x44, 0x44, 0x44, 0x20], [0x38, 0x44, 0x44, 0x48, 0x7F],
    [0x38, 0x54, 0x54, 0x54, 0x18], [0x08, 0x7E, 0x09, 0x01, 0x02], [0x18, 0xA4, 0xA4, 0xA4, 0x7C],
    [0x7F, 0x08, 0x04, 0x04, 0x78], [0x00, 0x44, 0x7D, 0x40, 0x00], [0x40, 0x80, 0x84, 0x7D, 0x00],
    [0x7F, 0x10, 0x28, 0x44, 0x00], [0x00, 0x41, 0x7F, 0x40, 0x00], [0x7C, 0x04, 0x18, 0x04, 0x78],
    [0x7C, 0x08, 0x04, 0x04, 0x78], [0x38, 0x44, 0x44, 0x44, 0x38], [0xFC, 0x24, 0x24, 0x24, 0x18],
    [0x18, 0x24, 0x24, 0x24, 0xFC], [0x7C, 0x08, 0x04, 0x04, 0x08], [0x48, 0x54, 0x54, 0x54, 0x20],
    [0x04, 0x3F, 0x44, 0x40, 0x20], [0x3C, 0x40, 0x40, 0x20, 0x7C], [0x1C, 0x20, 0x40, 0x20, 0x1C],
    [0x3C, 0x40, 0x30, 0x40, 0x3C], [0x44, 0x28, 0x10, 0x28, 0x44], [0x1C, 0xA0, 0xA0, 0xA0, 0x7C],
    [0x44, 0x64, 0x54, 0x4C, 0x44], [0x00, 0x08, 0x36, 0x41, 0x00], [0x00, 0x00, 0x7F, 0x00, 0x00],
    [0x00, 0x41, 0x36, 0x08, 0x00], [0x10, 0x08, 0x08, 0x10, 0x08],
];

/// The glyph's own columns, without the empty ones beside it.
fn glyph(c: u8) -> &'static [u8] {
    let g = &FONT[(c - b' ') as usize];
    let first = g.iter().position(|b| *b != 0).unwrap_or(0);
    let last = g.iter().rposition(|b| *b != 0).unwrap_or(1);
    &g[first..=last]
}

fn advance(c: u8) -> i32 {
    glyph(c).len() as i32 + 1
}

pub fn text_w(s: &str) -> i32 {
    plain(s).map(advance).sum::<i32>() - 1
}

/// Text in the letters that the font has: accents go, emoji go.
fn plain(s: &str) -> impl Iterator<Item = u8> + '_ {
    let two = |a, b| [Some(a), Some(b)];
    s.chars()
        .flat_map(move |c| {
            let one = match c {
                ' '..='~' => c as u8,
                'à'..='å' => b'a',
                'ç' => b'c',
                'Ç' => b'C',
                'Ñ' => b'N',
                'Ì'..='Ï' => b'I',
                'ý' | 'ÿ' => b'y',
                'Ý' => b'Y',
                'è'..='ë' => b'e',
                'ì'..='ï' => b'i',
                'ñ' => b'n',
                'ò'..='ö' | 'ø' => b'o',
                'ù'..='ü' => b'u',
                'À'..='Å' => b'A',
                'È'..='Ë' => b'E',
                'Ò'..='Ö' | 'Ø' => b'O',
                'Ù'..='Ü' => b'U',
                '‘' | '’' | '′' => b'\'',
                '“' | '”' => b'"',
                '–' | '—' | '−' | '‑' | '·' | '•' => b'-',
                '×' => b'x',
                '→' | '›' | '»' => b'>',
                '←' | '‹' | '«' => b'<',
                '…' => return two(b'.', b'.'),
                'ß' => return two(b's', b's'),
                'æ' => return two(b'a', b'e'),
                'œ' => return two(b'o', b'e'),
                '\u{a0}' | '\n' | '\t' => b' ',
                _ => return [None; 2],
            };
            [Some(one), None]
        })
        .flatten()
}

/// Break text into at most `lines` lines of `width` pixels; the last one ends in ".." when cut.
pub fn wrap(s: &str, width: i32, lines: usize) -> Vec<String> {
    let text: String = plain(s).map(char::from).collect();
    let mut out: Vec<String> = vec![String::new()];
    let mut words = text.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let count = out.len();
        let line = out.last_mut().expect("one line");
        let joined = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if text_w(&joined) <= width {
            *line = joined;
        } else if count < lines && !line.is_empty() && text_w(word) <= width {
            out.push(word.to_string());
        } else {
            *line = cut(&joined, width, true);
            if count == lines || words.peek().is_none() {
                break;
            }
            out.push(String::new());
        }
    }
    out.retain(|l| !l.is_empty());
    out
}

/// As much of the text as fits, with ".." after it when it does not fit or when `always`.
pub fn cut(s: &str, width: i32, always: bool) -> String {
    if !always && text_w(s) <= width {
        return s.to_string();
    }
    let mut t: String = plain(s).map(char::from).collect();
    while !t.is_empty() && text_w(&format!("{t}..")) > width {
        t.pop();
    }
    format!("{}..", t.trim_end())
}

// ── Cast ────────────────────────────────────────────────────────

macro_rules! art {
    ($($name:literal),+ $(,)?) => { [$(include_bytes!(concat!("../assets/people/", $name, ".png")) as &[u8]),+] };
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

pub fn mini(seed: u64, shirt: Rgb) -> Sprite {
    let (hair_colour, skin, pants) = palette(seed);
    Sprite::letters(&MINI, |b| match b {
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

pub fn hash(s: &str) -> u64 {
    // FNV-1a, then a mix so that the high bits differ for similar ids too.
    let h = s.bytes().fold(0xcbf29ce484222325, |h: u64, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    (h ^ h >> 32).wrapping_mul(0x9E3779B97F4A7C15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_text_stays_inside_its_width() {
        let title = "Fix the café menu: één list for all of the prices 🎈 with averyveryverylongwordthatneverfits";
        for width in [40, 94, 200] {
            let lines = wrap(title, width, 2);
            assert!(lines.len() <= 2);
            assert!(lines.iter().all(|l| text_w(l) <= width), "{lines:?}");
        }
        assert_eq!(wrap("Short title", 94, 2), ["Short title"]);
        assert!(wrap(title, 94, 2)[1].ends_with(".."));
        assert!(wrap("", 94, 2).is_empty());
        assert!(wrap("🎈🎈", 94, 2).is_empty());
        assert_eq!(wrap("Größe → 3×4…", 94, 2), ["Grosse > 3x4.."]);
    }

    #[test]
    fn every_look_can_be_drawn() {
        for i in 0..200 {
            let look = Look::new(hash(&format!("thread-{i}")), 0xFF2563EB);
            assert_eq!((look.sheet.w, look.sheet.h), (128, 96));
        }
    }
}
