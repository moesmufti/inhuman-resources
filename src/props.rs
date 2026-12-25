//! Small things: what people have on their desk, the cat, the cloud and the parcel.

use crate::draw::{Paint, Pen, Rgb, Shape, alpha, hi, lo};
use crate::season::Season;

/// The thing that this person took from home. It stands on (0, 0).
pub fn toy(p: &mut Pen, seed: u64) {
    match (seed >> 40) % 7 {
        // Books, with a small stone on them.
        0 => {
            for (n, c) in [0xFF6E4A3E, 0xFF3F5B66, 0xFFA79A84].into_iter().enumerate() {
                let (x, y) = ([-3.4, -3.0, -2.6][n], -1.5 * (n as f32 + 1.0));
                p.fill(
                    Shape::round(x, y, 6.6 - n as f32 * 0.7, 1.4, 0.3),
                    Paint::Down(y, hi(c, 0.15), y + 1.4, lo(c, 0.2)),
                );
            }
        }
        // A duck, to explain the bug to.
        1 => {
            let c = 0xFFB08F4A;
            p.fill(
                Shape::blob(&[
                    (-3.0, -2.6),
                    (-1.4, -2.2),
                    (0.2, -2.6),
                    (2.2, -2.4),
                    (2.6, -0.8),
                    (1.4, 0.0),
                    (-1.6, 0.0),
                    (-2.7, -1.0),
                ]),
                Paint::Down(-3.0, hi(c, 0.15), 0.0, lo(c, 0.3)),
            );
            p.fill(Shape::disc(1.3, -3.8, 1.45, 1.45), Paint::Down(-5.2, hi(c, 0.25), -2.4, lo(c, 0.12)));
            p.fill(Shape::poly(&[(2.5, -4.1), (3.9, -3.5), (2.5, -3.1)]), 0xFF9A5A3C);
        }
        // A small plant.
        2 => {
            for (x, y) in [(-2.6, -5.6), (-1.0, -7.0), (0.9, -6.8), (2.5, -5.4), (0.0, -5.6)] {
                p.fill(
                    Shape::limb(&[(0.0, -2.6, 0.7), (x * 0.7, y * 0.75, 1.7), (x, y, 0.5)]),
                    Paint::Down(-7.0, 0xFF7C9A7E, -2.0, 0xFF3F5E50),
                );
            }
            pot(p, 2.0, 3.0, 0xFF9A9186);
        }
        // Headphones.
        3 => {
            p.fill(Shape::curve(&[(-2.6, -1.6), (-2.2, -4.4), (0.0, -5.6), (2.2, -4.4), (2.6, -1.6)], 0.9), 0xFF39424E);
            for x in [-2.7, 2.7] {
                p.fill(Shape::round(x - 0.95, -3.2, 1.9, 3.2, 0.8), Paint::Down(-3.2, 0xFF596674, 0.0, 0xFF262D38));
            }
        }
        // A camera.
        4 => {
            p.fill(
                Shape::round(-3.2, -3.9, 6.4, 3.9, 0.7).and(Shape::round(-1.4, -4.8, 2.8, 1.6, 0.4)),
                Paint::Down(-4.8, 0xFF4B5560, 0.0, 0xFF252B34),
            );
            p.fill(Shape::disc(0.2, -1.9, 1.55, 1.55), 0xFF141A22);
            p.fill(Shape::disc(-0.2, -2.3, 0.5, 0.5), 0xFF7D97A6);
        }
        // A globe.
        5 => {
            p.fill(
                Shape::limb(&[(0.0, -1.6, 0.6), (0.0, -0.4, 0.6)]).and(Shape::round(-1.7, -0.6, 3.4, 0.7, 0.3)),
                0xFF6B4A36,
            );
            p.fill(Shape::disc(0.0, -4.0, 2.5, 2.5), Paint::Across(-2.5, 0xFF6F93A0, 2.5, 0xFF2E4858));
            p.fill(Shape::blob(&[(-1.6, -5.2), (-0.2, -5.6), (0.2, -4.2), (-0.9, -2.8), (-1.8, -3.8)]), 0xFF7C8F72);
        }
        // Two pots from a holiday.
        _ => {
            p.fill(
                Shape::blob(&[
                    (-2.6, 0.0),
                    (-3.2, -2.2),
                    (-2.2, -4.0),
                    (-2.2, -5.4),
                    (-0.9, -5.4),
                    (-0.9, -4.0),
                    (0.0, -2.2),
                    (-0.5, 0.0),
                ]),
                Paint::Across(-3.2, 0xFFA9654E, 0.0, 0xFF5E372E),
            );
            p.fill(
                Shape::blob(&[(0.6, 0.0), (0.1, -1.4), (0.8, -2.7), (2.4, -2.7), (3.0, -1.4), (2.5, 0.0)]),
                Paint::Across(0.0, 0xFFB7AE9F, 3.0, 0xFF6C675F),
            );
        }
    }
}

pub fn pot(p: &mut Pen, half: f32, high: f32, c: Rgb) {
    p.fill(
        Shape::corners(-half, -high, half * 2.0, high, [half * 0.12, half * 0.12, half * 0.45, half * 0.45]),
        Paint::Across(-half, hi(c, 0.14), half, lo(c, 0.42)),
    );
    p.fill(Shape::disc(0.0, -high, half, half * 0.16), lo(c, 0.55));
}

const FUR: Rgb = 0xFFB07A4E;
const CREAM: Rgb = 0xFFDCCFBC;
const STRIPE: Rgb = 0x5A5A3420;

fn fur(top: f32) -> Paint {
    Paint::Down(top, hi(FUR, 0.20), 0.0, lo(FUR, 0.22))
}

/// A cat from the side that looks at you, with its head on the right. `sits`: on its robot. `step` is
/// how far it is in its steps, as an angle, `tail` from 0 to 1.
pub fn cat(p: &mut Pen, sits: bool, step: f32, tail: f32, season: Season) {
    if sits {
        let up = [(-3.4, -1.4), (-6.2, -2.4), (-6.8, -6.0), (-5.6, -9.0 - tail), (-6.6, -11.6 - tail)];
        p.fill(Shape::curve(&up, 1.5), lo(FUR, 0.12));
        p.fill(Shape::line(&[(-6.4, -11.0 - tail), (-6.6, -11.8 - tail)], 1.5), CREAM);
        let body = [(-4.4, 0.0), (-4.9, -3.2), (-3.2, -6.4), (-0.4, -8.6), (2.2, -9.4), (3.8, -7.0), (3.6, 0.0)];
        p.fill(Shape::blob(&body), fur(-9.6));
        for (x, y) in [(-3.4, -5.4), (-1.6, -7.0)] {
            p.fill(Shape::curve(&[(x, y), (x + 0.9, y + 1.4), (x + 0.8, y + 2.8)], 0.6), STRIPE);
        }
        p.fill(Shape::blob(&[(1.4, -7.4), (3.3, -7.0), (3.3, -3.0), (1.8, -3.0)]), CREAM);
        for x in [1.4, 3.0] {
            p.fill(Shape::limb(&[(x, -4.6, 1.7), (x + 0.1, -0.7, 1.6)]), Paint::Down(-4.6, FUR, -0.4, CREAM));
        }
        face(p, 1.8, -10.6, season);
    } else {
        let p = &mut p.shift(0.0, 0.25 * (2.0 * step).cos());
        let up = [(-5.6, -6.0), (-7.8, -7.4), (-7.8, -10.6 - tail), (-6.8, -13.0 - tail), (-7.6, -15.0 - tail)];
        p.fill(Shape::curve(&up, 1.4), lo(FUR, 0.10));
        p.fill(Shape::line(&[(-7.4, -14.4 - tail), (-7.6, -15.2 - tail)], 1.4), CREAM);
        for (x, way, dark) in [(-4.2, -1.0, 0.32), (3.4, 1.0, 0.32), (-5.0, 1.0, 0.08), (2.6, -1.0, 0.08)] {
            // A foot is up while it goes forward.
            let (s, up) = (way * step.sin(), 0.9 * (way * step.cos()).max(0.0));
            let paint = Paint::Down(-4.4, lo(FUR, dark), 0.0, lo(CREAM, dark));
            p.fill(
                Shape::limb(&[
                    (x, -4.4, 2.1),
                    (x + s * 0.6 + up * 0.5, -2.6 - up * 0.4, 1.8),
                    (x + s * 1.9, -0.7 - up, 1.5),
                ]),
                paint,
            );
        }
        let body = [(-6.6, -4.4), (-5.6, -7.4), (-1.0, -7.4), (3.4, -7.8), (5.0, -5.6), (3.4, -3.2), (-5.0, -2.8)];
        p.fill(Shape::blob(&body), Paint::Down(-7.8, hi(FUR, 0.20), -2.8, lo(FUR, 0.20)));
        for x in [-4.0, -1.6] {
            p.fill(Shape::curve(&[(x, -7.3), (x + 0.5, -5.8), (x + 0.2, -4.6)], 0.6), STRIPE);
        }
        face(p, 5.2, -9.4, season);
    }
}

fn face(p: &mut Pen, x: f32, y: f32, season: Season) {
    let p = &mut p.shift(x, y);
    for m in [-1.0, 1.0] {
        let p = &mut p.scale(m, 1.0);
        p.fill(Shape::poly(&[(0.4, -2.0), (2.7, -5.0), (3.1, -0.8)]), lo(FUR, 0.04));
        p.fill(Shape::poly(&[(1.3, -2.2), (2.5, -3.9), (2.7, -1.6)]), 0xFFD9A08C);
    }
    let head = [(0.0, -2.6), (2.2, -2.2), (3.3, 0.0), (2.2, 2.1), (0.0, 2.6), (-2.2, 2.1), (-3.3, 0.0), (-2.2, -2.2)];
    p.fill(Shape::blob(&head), Paint::Down(-2.6, hi(FUR, 0.24), 2.6, lo(FUR, 0.06)));
    p.fill(Shape::disc(0.0, 1.2, 1.7, 1.15), CREAM);
    p.fill(Shape::poly(&[(-0.45, 0.4), (0.45, 0.4), (0.0, 1.0)]), 0xFF8A4A44);
    for m in [-1.0, 1.0] {
        p.fill(Shape::disc(m * 1.25, -0.1, 0.32, 0.40), 0xFF1D1C20);
    }
    season.hat(&mut p.shift(0.0, -2.1));
}

/// The cat on the floor next to somebody. It looks at you.
pub fn waiting_cat(p: &mut Pen, tail: f32, season: Season) {
    let up = [(2.4, -0.8), (5.4, -1.2), (6.0, -4.6), (4.9, -7.6 - tail), (5.9, -10.0 - tail)];
    p.fill(Shape::curve(&up, 1.45), lo(FUR, 0.12));
    p.fill(Shape::line(&[(5.7, -9.4 - tail), (5.9, -10.2 - tail)], 1.45), CREAM);
    let body = [(-3.5, 0.0), (-3.8, -3.4), (-2.2, -7.2), (0.0, -8.6), (2.2, -7.2), (3.8, -3.4), (3.5, 0.0)];
    p.fill(Shape::blob(&body), fur(-9.0));
    p.fill(Shape::blob(&[(-1.4, -1.0), (-1.6, -5.0), (0.0, -7.8), (1.6, -5.0), (1.4, -1.0)]), CREAM);
    for x in [-1.4, 1.4] {
        p.fill(Shape::limb(&[(x, -4.6, 1.6), (x, -0.7, 1.7)]), Paint::Down(-5.0, FUR, -0.6, CREAM));
    }
    face(p, 0.0, -10.2, season);
}

/// On the fifth of December: a shoe with a carrot for the horse. It stands on (0, 0).
pub fn shoe(p: &mut Pen) {
    p.fill(Shape::limb(&[(-1.4, -4.6, 1.5), (-2.6, -9.0, 0.5)]), Paint::Down(-9.0, 0xFFB9683A, -4.0, 0xFFD98A4A));
    for (dx, dy) in [(0.6, -8.0), (-0.4, -8.8), (-1.6, -8.4)] {
        p.fill(Shape::curve(&[(-1.2, -5.4), (dx * 0.6, -7.0), (dx, dy)], 0.55), 0xFF6F9070);
    }
    let shoe = [(-3.8, -5.2), (0.4, -5.2), (1.2, -3.2), (4.4, -2.4), (5.2, -0.6), (4.6, 0.0), (-3.8, 0.0)];
    p.fill(Shape::poly(&shoe), Paint::Down(-5.2, 0xFF7D5540, 0.0, 0xFF4A3028));
    p.fill(Shape::rect(-4.0, -0.7, 9.2, 0.8), 0xFF2B2224);
}

/// Bad weather for one person. The middle of the cloud is (0, 0).
pub fn cloud(p: &mut Pen, t: f64) {
    for n in 0..7 {
        let down = ((t * 4.5 + (n * 5) as f64) % 11.0) as f32;
        let x = -7.2 + n as f32 * 2.4;
        let seen = (0.75 - down * 0.05) * (down / 2.0).min(1.0) * ((11.0 - down) / 2.0).min(1.0);
        p.fill(Shape::line(&[(x, 3.4 + down), (x - 0.7, 6.2 + down)], 0.42), alpha(0xFF9DB9C9, seen));
    }
    let puffs = [
        (-7.0, 1.0, 3.6, 2.8),
        (-3.4, -1.6, 4.4, 4.0),
        (1.8, -2.8, 4.8, 4.4),
        (6.4, -0.2, 4.0, 3.4),
        (0.0, 1.6, 8.6, 2.4),
    ];
    let all = |up: f32, by: f32| {
        puffs.iter().fold(Shape::default(), |s, (x, y, rx, ry)| s.and(Shape::disc(*x, *y - up, *rx * by, *ry * by)))
    };
    p.fill(all(0.0, 1.0), Paint::Down(-7.0, 0xFF93A2AF, 4.0, 0xFF4A596A));
    p.fill(all(1.0, 0.72), Paint::Down(-7.0, alpha(0xFFC3CCD2, 0.55), 1.0, alpha(0xFFC3CCD2, 0.0)));
}

/// A new version of this program: it stands on (0, 0).
pub fn parcel(p: &mut Pen) {
    p.fill(Shape::round(-6.0, -8.6, 12.0, 8.6, 0.4), Paint::Down(-8.6, 0xFFA98863, 0.0, 0xFF6E5540));
    p.fill(Shape::rect(-1.0, -8.6, 2.0, 8.6), 0xFFC7B08C);
    p.fill(
        Shape::line(&[(3.6, -2.4), (3.6, -5.8)], 0.7).and(Shape::poly(&[(2.2, -5.2), (5.0, -5.2), (3.6, -7.2)])),
        0xFF3F6E58,
    );
}
