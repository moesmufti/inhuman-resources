//! The whiteboard in the lounge: the tokens of the last 24 hours, and of all time.

use crate::draw::{Canvas, INK, Rgb, WHITE, text_w};
use crate::season::date;
use crate::tokens::{Tokens, short};

pub const WIDTH: i32 = 48;
pub const HEIGHT: i32 = 38;
const SOFT: Rgb = 0xFFB9C0D4;
/// The markers.
const BLUE: Rgb = 0xFF2C50A8;
const GREY: Rgb = 0xFF666E84;

/// One turn of the clock.
const CLOCK: &[&str] = &["..xxx..", ".x...x.", "x..x..x", "x..xx.x", "x.....x", ".x...x.", "..xxx.."];
/// Without an end.
const EVER: &[&str] = &[".xx.xx.", "x..x..x", "x..x..x", ".xx.xx."];

/// What somebody wrote on it.
pub fn figures(tokens: &Tokens) -> [String; 2] {
    [short(tokens.day), short(tokens.all)]
}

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
        c.text(text, x + WIDTH - 5 - text_w(text), row, ink);
    }
}

pub fn hit((left, top): (i32, i32), (x, y): (i32, i32)) -> bool {
    (left..left + WIDTH).contains(&x) && (top..top + HEIGHT).contains(&y)
}

pub fn card(c: &mut Canvas, (left, top): (i32, i32), tokens: &Tokens) {
    let (year, month, day) = date(crate::local(tokens.since).div_euclid(86400));
    let since = format!("Since {day:02}/{month:02}/{year}");
    let (w, h) = (112, 54);
    let x = (left + WIDTH / 2 - w / 2).clamp(2, (c.w - w - 2).max(2));
    let y = if top > h + 5 { top - h - 4 } else { (top + HEIGHT + 3).min(c.h - h - 2) };
    c.pill(x + 1, y + 2, w, h, 0x60000000);
    c.pill(x - 1, y - 1, w + 2, h + 2, INK);
    c.pill(x, y, w, h, 0xFF262B42);
    let [today, all] = figures(tokens);
    let rows = [
        ("Tokens", String::new(), WHITE),
        ("Last 24 hours", today, WHITE),
        ("All time", all, WHITE),
        (&since, String::new(), SOFT),
    ];
    for (n, (label, figure, colour)) in rows.iter().enumerate() {
        let y = y + 5 + n as i32 * 12;
        c.text(label, x + 6, y, if n == 0 { WHITE } else { SOFT });
        if !figure.is_empty() {
            c.text(figure, x + w - 6 - text_w(figure), y, *colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widest_figures_fit_between_the_signs_and_the_edge() {
        for n in [0, 999, 444_000, 4_440_000, 88_800_000_000, 444_000_000_000] {
            assert!(text_w(&short(n)) <= WIDTH - 5 - 14, "{}", short(n));
        }
    }

    #[test]
    fn the_card_stays_in_the_smallest_office() {
        let tokens = Tokens { day: 1, all: 2, since: 0 };
        for at in [(150, 110), (30, 4)] {
            let mut c = Canvas::new(198, 146);
            card(&mut c, at, &tokens);
            for row in c.px.chunks_exact(c.w as usize) {
                assert_eq!((row[0], row[row.len() - 1]), (INK, INK));
            }
        }
    }
}
