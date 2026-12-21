//! The account's coffee set. The liquid and the small numbers both show what is left.

use crate::draw::{Canvas, INK};

pub const WIDTH: i32 = 22;
pub const HEIGHT: i32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glass {
    Cup,
    Pot,
    Syrup,
    Monthly,
}

pub fn glass(c: &mut Canvas, x: i32, y: i32, kind: Glass, colour: u32, left: u8) {
    let left = left.min(100);
    let (x, top, h) = match kind {
        Glass::Cup => {
            c.rect(x, y + 30, 20, 2, INK);
            c.rect(x + 1, y + 30, 18, 1, colour);
            (x + 1, y + 16, 14)
        }
        Glass::Pot | Glass::Monthly => {
            // Knob, lid and spout.
            c.rect(x + 6, y + 4, 7, 3, INK);
            c.rect(x + 3, y + 6, 13, 5, INK);
            c.rect(x + 4, y + 7, 11, 4, colour);
            c.rect(x + 5, y + 7, 5, 1, 0x80FFFFFF);
            c.rect(x, y + 9, 4, 3, INK);
            c.rect(x, y + 10, 3, 1, colour);
            (x + 1, y + 10, 22)
        }
        Glass::Syrup => {
            // A brass pump and a coloured collar.
            c.rect(x + 10, y + 2, 3, 5, INK);
            c.rect(x + 2, y, 13, 3, INK);
            c.rect(x + 2, y + 2, 2, 3, INK);
            c.rect(x + 3, y + 1, 11, 1, 0xFFE0BE80);
            c.rect(x + 7, y + 6, 9, 6, INK);
            c.rect(x + 8, y + 7, 7, 2, colour);
            c.rect(x + 9, y + 10, 5, 2, 0xFFA3AAB9);
            c.rect(x + 6, y + 11, 11, 2, INK);
            (x + 3, y + 12, 20)
        }
    };
    if kind != Glass::Syrup {
        // An open handle.
        c.pill(x + 16, top + 2, 5, h - 5, INK);
        c.rect(x + 17, top + 3, 3, h - 7, colour);
        c.rect(x + 17, top + 5, 2, h - 11, 0xFF404257);
    }

    c.pill(x, top, 17, h, INK);
    c.rect(x + 1, top + 1, 15, h - 2, 0xFF8994A6);
    c.rect(x + 1, top + 1, 15, 1, colour);
    c.rect(x + 1, top + 2, 1, 3, 0xFFC8D6E4);
    c.rect(x + 2, top + 2, 13, h - 4, 0xFF51586D);
    if left > 0 {
        let depth = ((i32::from(left) * (h - 4) + 50) / 100).max(1);
        let surface = top + h - 2 - depth;
        let (body, foam) = match kind {
            Glass::Syrup => (0xFF8A4F24, 0xFFD3924D),
            _ => (0xFF57342A, 0xFFAB6944),
        };
        c.rect(x + 2, surface, 13, depth, body);
        c.rect(x + 2, surface, 13, 1, foam);
    }
    percent(c, x + 8, top + (h - 5) / 2, left);
}

fn percent(c: &mut Canvas, cx: i32, y: i32, left: u8) {
    // Each row has three bits. A narrow leading 1 lets 100% fit in thirteen pixels.
    const DIGITS: [[u8; 5]; 10] = [
        [7, 5, 5, 5, 7],
        [2, 6, 2, 2, 7],
        [7, 1, 7, 4, 7],
        [7, 1, 7, 1, 7],
        [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7],
        [7, 4, 7, 5, 7],
        [7, 1, 2, 2, 2],
        [7, 5, 7, 5, 7],
        [7, 5, 7, 1, 7],
    ];
    let mut glyph = |x: i32, rows: [u8; 5]| {
        for (dy, row) in rows.into_iter().enumerate() {
            for dx in 0..3 {
                if row & (4 >> dx) != 0 {
                    c.dot(x + dx, y + dy as i32 + 1, 0x80251F29);
                    c.dot(x + dx, y + dy as i32, 0xD4EEE4CF);
                }
            }
        }
    };
    let n = usize::from(left);
    let x = match n {
        0..=9 => cx - 3,
        10..=99 => {
            glyph(cx - 5, DIGITS[n / 10]);
            cx - 1
        }
        _ => {
            glyph(cx - 8, [1; 5]);
            glyph(cx - 4, DIGITS[0]);
            cx
        }
    };
    glyph(x, DIGITS[n % 10]);
    glyph(x + 4, [5, 1, 2, 4, 5]);
}

/// Each account keeps its glasses together on one small cabinet.
#[derive(Clone, Debug, PartialEq)]
pub struct Tray {
    pub x: i32,
    pub y: i32,
    pub first: usize,
    pub count: usize,
}

impl Tray {
    pub fn width(&self) -> i32 {
        self.count as i32 * WIDTH + 6
    }

    pub fn glasses(&self) -> impl Iterator<Item = (usize, i32, i32)> {
        (0..self.count).map(|i| (self.first + i, self.x + 3 + i as i32 * WIDTH, self.y))
    }

    pub fn cabinet(&self, c: &mut Canvas) {
        let (x, y, w) = (self.x, self.y + HEIGHT - 2, self.width());
        c.rect(x, y, w, 12, INK);
        c.rect(x + 1, y + 1, w - 2, 3, 0xFFB88C68);
        c.rect(x + 1, y + 4, w - 2, 1, 0xFFDBB98B);
        c.rect(x + 1, y + 6, w - 2, 5, 0xFF795438);
        c.rect(x + w / 2 - 4, y + 7, 8, 2, INK);
        c.rect(x + w / 2 - 3, y + 7, 6, 1, 0xFFC7AF84);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_percentage_is_distinct_and_stays_inside_its_glass() {
        for kind in [Glass::Cup, Glass::Pot, Glass::Syrup, Glass::Monthly] {
            let mut seen = std::collections::HashSet::new();
            let mut c = Canvas::new(WIDTH + 2, HEIGHT + 2);
            for left in 0..=100 {
                c.px.fill(0);
                glass(&mut c, 1, 1, kind, 0xFF668BCE, left);
                assert!(seen.insert(c.px.clone()), "{kind:?} at {left}%");
                for (y, row) in c.px.chunks_exact(c.w as usize).enumerate() {
                    assert_eq!((row[0], row[row.len() - 1]), (0, 0));
                    if y == 0 || y == c.h as usize - 1 {
                        assert!(row.iter().all(|&p| p == 0));
                    }
                }
            }
        }
    }
}
