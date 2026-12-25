//! The whiteboard in the lounge: the tokens of the last 24 hours, and of all time.

use crate::draw::{Canvas, Paint, Rgb, Shape, Slate, WHITE};
use crate::season::date;
use crate::tokens::{Tokens, short};

pub const WIDTH: i32 = 48;
pub const HEIGHT: i32 = 38;
const SOFT: Rgb = 0xFFB9C0D4;
/// The markers.
const BLUE: Rgb = 0xFF2F4F86;
const GREY: Rgb = 0xFF56616E;

/// The figures as strokes of a marker, in a box of 4 by 6.
fn strokes(ch: char) -> &'static [&'static [(f32, f32)]] {
    match ch {
        '0' => &[&[(2.0, 0.0), (0.4, 1.4), (0.3, 4.2), (1.9, 6.0), (3.6, 4.4), (3.6, 1.5), (2.0, 0.0)]],
        '1' => &[&[(0.9, 1.3), (2.2, 0.0), (2.1, 6.0)]],
        '2' => &[&[(0.4, 1.3), (1.8, 0.0), (3.4, 1.4), (2.4, 3.4), (0.3, 5.9)], &[(0.3, 5.9), (3.7, 5.8)]],
        '3' => &[&[(0.5, 0.6), (2.2, 0.0), (3.3, 1.5), (1.6, 2.8)], &[(1.6, 2.8), (3.6, 4.2), (2.2, 6.0), (0.3, 5.3)]],
        '4' => &[&[(2.4, 0.0), (0.3, 4.0)], &[(0.3, 4.0), (3.8, 3.9)], &[(2.9, 2.2), (2.8, 6.0)]],
        '5' => &[
            &[(3.4, 0.1), (0.9, 0.2)],
            &[(0.9, 0.2), (0.6, 2.7)],
            &[(0.6, 2.7), (2.4, 2.3), (3.6, 4.2), (2.0, 6.0), (0.3, 5.4)],
        ],
        '6' => &[&[(3.0, 0.1), (0.9, 2.2), (0.4, 4.4), (1.9, 6.0), (3.5, 4.4), (2.1, 3.0), (0.6, 3.9)]],
        '7' => &[&[(0.3, 0.1), (3.6, 0.1)], &[(3.6, 0.1), (1.4, 6.0)]],
        '8' => &[&[
            (2.0, 2.8),
            (0.6, 1.4),
            (2.0, 0.0),
            (3.3, 1.4),
            (2.0, 2.8),
            (0.3, 4.5),
            (2.0, 6.0),
            (3.7, 4.5),
            (2.0, 2.8),
        ]],
        '9' => &[&[(3.4, 2.0), (1.9, 3.2), (0.5, 1.7), (2.0, 0.0), (3.5, 1.7), (3.0, 4.2), (1.6, 6.0)]],
        'B' => &[
            &[(0.5, 0.1), (0.5, 5.9)],
            &[(0.5, 0.1), (2.9, 0.6), (2.6, 2.6), (0.5, 2.9)],
            &[(0.5, 2.9), (3.6, 3.6), (3.0, 5.6), (0.5, 5.9)],
        ],
        'M' => &[
            &[(0.2, 6.0), (0.5, 0.1)],
            &[(0.5, 0.1), (2.0, 3.6)],
            &[(2.0, 3.6), (3.6, 0.1)],
            &[(3.6, 0.1), (3.9, 6.0)],
        ],
        'K' => &[&[(0.5, 0.0), (0.5, 6.0)], &[(3.5, 0.2), (0.6, 3.4)], &[(1.5, 2.6), (3.7, 6.0)]],
        'T' => &[&[(0.2, 0.1), (3.8, 0.1)], &[(2.0, 0.1), (2.0, 6.0)]],
        '.' => &[&[(0.1, 5.8), (0.2, 5.9)]],
        _ => &[],
    }
}

fn wide(ch: char) -> f32 {
    if ch == '.' { 1.9 } else { 6.5 }
}

pub fn write(c: &mut Canvas, text: &str, right: f32, y: f32, ink: Rgb) {
    let mut x = right - text.chars().map(wide).sum::<f32>();
    for ch in text.chars() {
        for stroke in strokes(ch) {
            let at: Vec<_> = stroke.iter().map(|(dx, dy)| (x + dx * 1.22 + (6.0 - dy) * 0.09, y + dy * 1.3)).collect();
            c.fill(&Shape::curve(&at, 1.15), ink);
        }
        x += wide(ch);
    }
}

/// What somebody wrote on it.
pub fn figures(tokens: &Tokens) -> [String; 2] {
    [short(tokens.day), short(tokens.all)]
}

pub fn paint(c: &mut Canvas, (x, y): (i32, i32), [day, all]: &[String; 2]) {
    let (x, y, w, floor) = (x as f32, y as f32, WIDTH as f32, (y + HEIGHT) as f32);
    c.haze((x + 3.0, floor - 2.0, w - 6.0, 2.4), 1.2, 3.0, 0x78060A14);
    c.in_light(|c| {
        for leg in [x + 6.5, x + w - 6.5] {
            c.fill(&Shape::line(&[(leg, y + 20.0), (leg, floor - 2.2)], 1.0), 0xFF6E7984);
            c.fill(
                &Shape::line(&[(leg - 4.0, floor - 0.8), (leg, floor - 2.4), (leg + 4.0, floor - 0.8)], 1.1),
                0xFF59646F,
            );
        }
        c.fill(&Shape::round(x, y, w, 28.0, 1.2), Paint::Down(y, 0xFF8A9199, y + 28.0, 0xFF4C555F));
        c.fill(&Shape::round(x + 0.9, y + 0.9, w - 1.8, 26.2, 0.7), Paint::Down(y, 0xFFB3B9B8, y + 28.0, 0xFF929C9F));
        // The window in the gloss.
        c.fill(
            &Shape::poly(&[(x + 30.0, y + 1.0), (x + 39.0, y + 1.0), (x + 27.0, y + 27.0), (x + 18.0, y + 27.0)]),
            0x16FFFFFF,
        );
        c.fill(&Shape::round(x + 11.0, y + 27.4, w - 22.0, 1.5, 0.5), 0xFF5A646F);
        c.fill(&Shape::line(&[(x + 14.0, y + 27.0), (x + 18.0, y + 27.0)], 0.9), BLUE);
        c.fill(&Shape::line(&[(x + 20.5, y + 27.0), (x + 24.5, y + 27.0)], 0.9), GREY);
        // One turn of the clock, and without an end.
        let (cx, cy) = (x + 8.4, y + 8.2);
        let ring: Vec<_> = (0..=16)
            .map(|n| (n as f32 / 16.0 * 6.4 - 1.2).sin_cos())
            .map(|(s, k)| (cx + 3.1 * k, cy + 3.1 * s))
            .collect();
        c.fill(&Shape::line(&ring, 0.8), BLUE);
        c.fill(&Shape::line(&[(cx, cy - 1.8), (cx, cy), (cx + 1.4, cy + 0.6)], 0.75), BLUE);
        let ever: Vec<_> = (0..=28)
            .map(|n| n as f32 / 28.0 * std::f32::consts::TAU)
            .map(|t| (cx + 3.9 * t.cos(), y + 19.0 + 1.9 * (2.0 * t).sin()))
            .collect();
        c.fill(&Shape::line(&ever, 0.85), GREY);
        write(c, day, x + w - 4.0, y + 4.4, BLUE);
        write(c, all, x + w - 4.0, y + 16.2, GREY);
    });
}

pub fn hit((left, top): (i32, i32), (x, y): (i32, i32)) -> bool {
    (left..left + WIDTH).contains(&x) && (top..top + HEIGHT).contains(&y)
}

pub fn card<S: Slate>(c: &mut S, (left, top): (i32, i32), tokens: &Tokens) {
    let (year, month, day) = date(crate::local(tokens.since).div_euclid(86400));
    let since = format!("Since {day:02}/{month:02}/{year}");
    let ((w, h), most) = ((112, 54), c.units());
    let x = (left + WIDTH / 2 - w / 2).clamp(2, (most.0 - w - 2).max(2));
    let y = if top > h + 5 { top - h - 4 } else { (top + HEIGHT + 3).min(most.1 - h - 2) };
    c.panel(x, y, w, h);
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
            c.text(figure, x + w - 6 - S::text_w(figure), y, *colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::INK;

    #[test]
    fn the_widest_figures_fit_between_the_signs_and_the_edge() {
        for n in [0, 999, 444_000, 4_440_000, 88_800_000_000, 444_000_000_000] {
            assert!(short(n).chars().map(wide).sum::<f32>() <= WIDTH as f32 - 4.0 - 12.8, "{}", short(n));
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
