//! The whiteboard. Its card is the one of `crate::board`.

use super::draw::Canvas;
use crate::board::{HEIGHT, WIDTH};
use crate::draw::{INK, Rgb, Slate};

/// The markers.
const BLUE: Rgb = 0xFF2C50A8;
const GREY: Rgb = 0xFF666E84;

/// One turn of the clock.
const CLOCK: &[&str] = &["..xxx..", ".x...x.", "x..x..x", "x..xx.x", "x.....x", ".x...x.", "..xxx.."];
/// Without an end.
const EVER: &[&str] = &[".xx.xx.", "x..x..x", "x..x..x", ".xx.xx."];

pub fn paint(c: &mut Canvas, (x, y): (i32, i32), [day, all]: &[String; 2]) {
    let floor = y + HEIGHT;
    c.oval(x + WIDTH / 2, floor - 1, WIDTH / 2, 3, 0x48000000);
    for leg in [x + 6, x + WIDTH - 9] {
        c.rect(leg, y + 26, 3, 10, INK);
        c.rect(leg + 1, y + 26, 1, 9, 0xFF8C93A8);
        c.pill(leg - 3, floor - 4, 9, 3, INK);
        c.rect(leg - 2, floor - 3, 7, 1, 0xFF6B7391);
        c.rect(leg - 2, floor - 1, 2, 1, INK);
        c.rect(leg + 3, floor - 1, 2, 1, INK);
    }
    c.pill(x, y, WIDTH, 28, INK);
    c.pill(x + 1, y + 1, WIDTH - 2, 26, 0xFFA3ABBD);
    c.rect(x + 3, y + 3, WIDTH - 6, 22, 0xFFE6E7E4);
    c.rect(x + 3, y + 3, WIDTH - 6, 1, 0xFFC9CCD2);
    // The tray with two markers and the eraser.
    c.rect(x + 11, y + 26, WIDTH - 22, 3, INK);
    c.rect(x + 12, y + 27, WIDTH - 24, 1, 0xFF8C93A8);
    c.rect(x + 14, y + 26, 5, 1, BLUE);
    c.rect(x + 20, y + 26, 5, 1, GREY);
    c.rect(x + 28, y + 25, 5, 2, 0xFF8A5E46);
    for (row, sign, text, ink) in [(y + 6, CLOCK, day, BLUE), (y + 16, EVER, all, GREY)] {
        for (down, line) in sign.iter().enumerate() {
            for (right, _) in line.bytes().enumerate().filter(|(_, b)| *b == b'x') {
                c.dot(x + 6 + right as i32, row + (7 - sign.len() as i32) / 2 + down as i32, ink);
            }
        }
        c.text(text, x + WIDTH - 5 - Canvas::text_w(text), row, ink);
    }
}
