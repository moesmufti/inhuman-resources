//! The linked machines as satellites around this Mac, in a glass with some space in it. Their order, their
//! places and their card are those of `crate::shelf`.

use super::SHADOW;
use super::things::{Skin, pill};
use crate::draw::{Canvas, Paint, Pen, Rgb, Shape, alpha, hash, hi, lo, tone};
use crate::feed::{Kind, Line};
use crate::motion::{drift, ease};
use crate::shelf::{Cord, FIGURES, Figure, Net, Shelf, office, skin};

/// The glass, seen from the place.
const GLASS: f32 = 34.0;
const BEAM: Rgb = 0xFFCFE6F4;

/// The stand, and the glass with its stars. What is in it moves: see `alive`.
pub fn paint(c: &mut Canvas, s: Skin, shelf: &Shelf) {
    let (x, y, w) = (shelf.x as f32, shelf.y as f32, shelf.width() as f32);
    let (middle, half) = (x + w / 2.0, (w * 0.22).min(22.0));
    c.haze((middle - half - 3.0, y + 39.6, half * 2.0 + 6.0, 1.6), 0.8, 2.4, alpha(SHADOW, 0.5));
    c.in_light(|c| {
        let foot = [(middle - half + 4.0, y + 33.0), (middle + half - 4.0, y + 33.0), (middle + half, y + 40.0)];
        let foot = Shape::poly(&[&foot[..], &[(middle - half, y + 40.0)]].concat());
        c.fill(&foot, Paint::Down(y + 33.0, lo(s.shell(), 0.28), y + 40.0, s.shell()));
        let rim = Paint::Down(y, hi(s.shell(), 0.2), y + GLASS, lo(s.shell(), 0.2));
        c.fill(&pill(x, y, w, GLASS, GLASS / 2.0), rim);
    });
    let inside = pill(x + 1.5, y + 1.5, w - 3.0, GLASS - 3.0, GLASS / 2.0 - 1.5);
    c.fill(&inside, Paint::Down(y, 0xFF101B33, y + GLASS, 0xFF1A2A4B));
    for n in 0..(w / 3.4) as u64 {
        let h = hash(&format!("star {n}"));
        let (dx, dy) = ((h % 1000) as f32 / 1000.0, (h >> 12 & 1023) as f32 / 1023.0);
        // Not on the round ends.
        let at = (x + 9.0 + dx * (w - 18.0), y + 4.0 + dy * (GLASS - 8.0));
        let r = 0.16 + (h >> 24 & 3) as f32 * 0.07;
        c.fill(&Shape::disc(at.0, at.1, r, r), alpha(0xFFE8F0F6, 0.35 + (h >> 30 & 3) as f32 * 0.15));
    }
}

/// The satellites and their beams. They float a little, each at its own moment.
pub fn alive(c: &mut Canvas, shelf: &Shelf, net: &Net, t: f64, day: f32) {
    net.cords.iter().for_each(|cord| beam(c, shelf, net, cord, t));
    (0..net.places.len()).for_each(|n| satellite(c, shelf, net, n, t, day));
    gloss(c, shelf);
}

/// One machine with its beams again, in front of what is dark around it.
pub fn paint_one(c: &mut Canvas, shelf: &Shelf, net: &Net, n: usize, t: f64, day: f32) {
    for cord in net.cords.iter().filter(|cord| cord.ends.contains(&n)) {
        beam(c, shelf, net, cord, t);
    }
    satellite(c, shelf, net, n, t, day);
}

fn gloss(c: &mut Canvas, shelf: &Shelf) {
    let (x, y, w) = (shelf.x as f32, shelf.y as f32, shelf.width() as f32);
    let line =
        [(x + 6.0, y + 9.6), (x + 9.0, y + 5.4), (x + 14.0, y + 3.5), (x + 20.0, y + 3.2), (x + w * 0.6, y + 3.2)];
    c.fill(&Shape::curve(&line, 0.7), 0x30E4F0F8);
    c.fill(
        &Shape::curve(&[(x + w - 5.4, y + 11.0), (x + w - 3.8, y + 16.0), (x + w - 4.4, y + 21.0)], 0.7),
        0x28E4F0F8,
    );
}

/// Where a satellite is now, in steps that the eye does not see.
fn at(shelf: &Shelf, net: &Net, n: usize, t: f64) -> (f32, f32) {
    let ((_, y, _, h), place) = (shelf.place(n), &net.places[n]);
    let seed = hash(&place.id);
    let small = |v: f32| (v * 16.0).round() / 16.0;
    let (x, y) = (shelf.middle(n), y as f32 + h as f32 / 2.0);
    if n == net.me {
        return (x, y);
    }
    // Away without a beam it is further from the middle.
    let out = if place.line == Line::Cut { (shelf.middle(n) - shelf.middle(net.me)).signum() * 1.6 } else { 0.0 };
    (x + out + small(0.5 * drift(t, 7.0, seed)), y + 1.6 + small(0.6 * drift(t + 2.0, 6.0, seed >> 7)))
}

fn beam(c: &mut Canvas, shelf: &Shelf, net: &Net, cord: &Cord, t: f64) {
    if net.cut(cord) {
        return;
    }
    let [a, b] = cord.ends.map(|n| at(shelf, net, n, t));
    // From the edge of one body to that of the other.
    let edge = |n: usize, (x, y): (f32, f32), (tx, ty): (f32, f32)| {
        let (half, high) = body(net, n);
        let part = (half / (tx - x).abs().max(0.01)).min(high / (ty - y).abs().max(0.01)).min(0.5);
        (x + (tx - x) * part, y + (ty - y) * part)
    };
    let [a, b] = [edge(cord.ends[0], a, b), edge(cord.ends[1], b, a)];
    let quiet = cord.ends.iter().any(|n| net.places[*n].line != Line::Open);
    let much = if quiet { 0.22 } else { 0.62 };
    c.fill(&Shape::line(&[a, b], 1.5), alpha(BEAM, much * 0.22));
    c.fill(&Shape::line(&[a, b], 0.5), alpha(BEAM, much));
    if let Some(part) = net.light(cord, t) {
        let (x, y) = (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
        let seen = ease(part.min(1.0 - part) * 8.0);
        c.shine((x, y), (4.0, 4.0), 0xFFD8EEFA, 0.4 * seen);
        c.fill(&Shape::disc(x, y, 0.85, 0.85), alpha(0xFFFFFFFF, seen));
    }
}

/// Half of the body of a machine, to the side and up.
fn body(net: &Net, n: usize) -> (f32, f32) {
    match net.places[n].kind {
        _ if n == net.me => (8.6, 5.6),
        Kind::Laptop => (4.9, 3.0),
        Kind::Small => (5.2, 1.7),
        Kind::Tower => (2.9, 4.6),
    }
}

/// A wing with cells for the sun, from `x` to the side.
fn wing(p: &mut Pen, (x, y): (f32, f32), (w, h): (f32, f32), on: bool) {
    let blue = if on { 0xFF3F68AE } else { 0xFF2C4066 };
    p.fill(Shape::rect(x, y - h / 2.0, w, h), 0xFF93AED0);
    for (n, m) in (0..3).flat_map(|n| [0, 1].map(|m| (n, m))) {
        let (wide, high) = ((w - 0.8) / 3.0, (h - 0.6) / 2.0);
        let (left, top) = (x + 0.2 + n as f32 * (wide + 0.2), y - h / 2.0 + 0.2 + m as f32 * (high + 0.2));
        p.fill(Shape::rect(left, top, wide, high), Paint::Down(top, hi(blue, 0.08), top + high, lo(blue, 0.12)));
    }
}

fn satellite(c: &mut Canvas, shelf: &Shelf, net: &Net, n: usize, t: f64, day: f32) {
    let place = &net.places[n];
    let (x, y) = at(shelf, net, n, t);
    let (on, mine) = (place.line == Line::Open, n == net.me);
    let staff = &place.staff[..place.staff.len().min(FIGURES)];
    let gone = place.line == Line::Cut;
    let p = &mut Pen::new(c, x, y);
    let p = &mut p.turn((0.0, 0.0), if gone { 0.24 } else { 0.0 });
    let grey = if on { 0.0 } else { 0.30 };
    // The top is where somebody stands.
    let half = body(net, n).0;
    let (top, wing_at) = match place.kind {
        _ if mine => (-7.0, 0.6),
        Kind::Laptop => (-4.2, 0.0),
        Kind::Small => (-1.7, 0.0),
        Kind::Tower => (-4.2, 0.4),
    };
    let (wide, high) = if mine { (5.0, 4.4) } else { (4.0, 2.9) };
    p.fill(Shape::rect(-half - 1.2, wing_at - 0.25, half * 2.0 + 2.4, 0.5), 0xFF9FB2C4);
    wing(p, (-half - 1.0 - wide, wing_at), (wide, high), on);
    wing(p, (half + 1.0, wing_at), (wide, high), on);
    match place.kind {
        _ if mine => {
            p.fill(Shape::round(-8.6, -7.0, 17.2, 12.2, 0.9), 0xFFAEB9C2);
            p.fill(Shape::round(-8.2, -6.6, 16.4, 11.4, 0.7), 0xFF1A222D);
            if place.kind == Kind::Laptop {
                p.fill(Shape::poly(&[(-8.6, 5.0), (8.6, 5.0), (9.8, 6.4), (-9.8, 6.4)]), 0xFFC6CED3);
            } else {
                let colour = if place.kind == Kind::Small { 0xFFD0D7DA } else { 0xFF5A6978 };
                p.fill(Shape::round(-7.0, 5.0, 14.0, 2.0, 0.7), Paint::Down(5.0, colour, 7.0, lo(colour, 0.3)));
            }
        }
        Kind::Laptop if !on => {
            p.fill(Shape::round(-4.9, -0.9, 9.8, 0.9, 0.4), lo(0xFFC0C9CF, grey));
            p.fill(Shape::round(-4.9, 0.2, 9.8, 0.9, 0.4), lo(0xFF9AA5AD, grey));
        }
        Kind::Laptop => {
            p.fill(Shape::round(-4.9, -4.2, 9.8, 6.9, 0.7), 0xFFAEB9C2);
            p.fill(Shape::rect(-4.4, -3.7, 8.8, 5.9), if staff.is_empty() { 0xFF2C4258 } else { 0xFF4F7996 });
            p.fill(Shape::poly(&[(0.6, -3.7), (2.8, -3.7), (-0.4, 2.2), (-2.6, 2.2)]), 0x14FFFFFF);
            p.fill(Shape::poly(&[(-4.9, 2.6), (4.9, 2.6), (5.8, 3.6), (-5.8, 3.6)]), 0xFFC6CED3);
        }
        Kind::Small => {
            let paint = Paint::Down(-1.7, lo(0xFFEFF2F2, grey), 1.7, lo(0xFF9DABB5, grey));
            p.fill(Shape::round(-5.2, -1.7, 10.4, 3.4, 0.9), paint);
            p.fill(Shape::round(-3.9, 0.2, 1.3, 0.5, 0.2), 0xFF5B6A78);
            p.fill(Shape::round(-2.1, 0.2, 1.3, 0.5, 0.2), 0xFF5B6A78);
        }
        Kind::Tower => {
            let paint = Paint::Across(-2.9, lo(0xFFE9EDEE, grey), 2.9, lo(0xFFA9B6BF, grey));
            p.fill(Shape::round(-2.9, -4.2, 5.8, 9.6, 0.7), paint);
            for n in 0..3 {
                p.fill(Shape::round(-1.9, -3.2 + n as f32 * 1.7, 3.8, 1.1, 0.2), 0xFF34465A);
            }
        }
    }
    let lamp = match place.kind {
        _ if mine => None,
        Kind::Small => Some((3.7, 0.4)),
        Kind::Tower => Some((1.3, 4.0)),
        Kind::Laptop => None,
    };
    if let Some((dx, dy)) = lamp.filter(|_| on) {
        p.fill(Shape::disc(dx, dy, 0.42, 0.42), 0xFF8FE0B4);
    }
    // On a narrow one they stand closer.
    let step = if place.kind == Kind::Tower && !mine {
        2.7
    } else if mine {
        4.0
    } else {
        2.9
    };
    for (n, who) in staff.iter().enumerate() {
        let dx = (n as f32 - (staff.len() as f32 - 1.0) / 2.0) * step;
        astronaut(&mut p.shift(dx, if place.kind == Kind::Laptop && !on { -0.9 } else { top }), *who);
    }
    if mine {
        office(c, (x - 7.7, y - 6.1, 15.4, 10.4), net, day);
    }
}

/// Somebody in a suit in the colour of the account. The feet are on (0, 0).
fn astronaut(p: &mut Pen, (seed, colour): Figure) {
    let suit = tone(colour);
    p.fill(Shape::round(-1.05, -2.4, 2.1, 2.5, 0.6), Paint::Across(-1.05, hi(suit, 0.14), 1.05, lo(suit, 0.12)));
    p.fill(Shape::rect(-0.45, -1.7, 0.9, 0.6), 0xFFDDE6EA);
    p.fill(Shape::disc(0.0, -3.5, 1.25, 1.25), 0xFFEDF2F3);
    p.fill(Shape::disc(0.0, -3.45, 0.85, 0.8), lo(skin(seed), 0.25));
}
