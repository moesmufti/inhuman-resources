//! The linked machines on a folding table, as at a LAN party. Their order, their places and their card are
//! those of `crate::shelf`.

use super::draw::Canvas;
use crate::draw::{INK, Rgb, WHITE, hi, lo, mix};
use crate::feed::{Kind, Line};
use crate::shelf::{Cord, FIGURES, Figure, HEIGHT, Net, Shelf, hair, hang, skin};

/// The floor of a machine, and the place of the plugs, seen from the shelf.
const STAND: i32 = 26;
const PLUG: i32 = 27;
const DEEP: [f32; 4] = [5.0, 8.0, 11.0, 12.0];
const CORD: Rgb = 0xFFE9DFC6;
const GREEN: Rgb = 0xFF6BE08F;

pub fn paint(c: &mut Canvas, s: &Shelf, net: &Net, day: f32) {
    let (x, y, w) = (s.x, s.y, s.width());
    c.oval(x + w / 2, y + HEIGHT - 2, w / 2, 2, 0x48000000);
    for leg in [x + 3, x + w - 7] {
        c.rect(leg, y + 29, 4, 12, INK);
        c.rect(leg + 1, y + 29, 2, 11, 0xFF5E6787);
    }
    c.rect(x, y + 22, w, 10, INK);
    c.rect(x + 1, y + 23, w - 2, 1, 0xFFC09A6B);
    c.rect(x + 1, y + 24, w - 2, 5, 0xFFA8845C);
    c.rect(x + 1, y + 29, w - 2, 2, 0xFF7E5C48);
    (0..net.places.len()).for_each(|n| machine(c, s, net, n, day));
    net.cords.iter().for_each(|cord| cable(c, s, net, cord));
}

/// One machine with its cables again, in front of what is dark around it.
pub fn paint_one(c: &mut Canvas, s: &Shelf, net: &Net, n: usize, day: f32) {
    machine(c, s, net, n, day);
    net.cords.iter().filter(|cord| cord.ends.contains(&n)).for_each(|cord| cable(c, s, net, cord));
}

/// The lights that go along the cables.
pub fn alive(c: &mut Canvas, s: &Shelf, net: &Net, t: f64) {
    for cord in &net.cords {
        let Some(at) = net.light(cord, t) else { continue };
        let [from, to] = ends(s, cord);
        let (x, down) = hang(from, to, DEEP[cord.deep.min(4) - 1], at);
        let (x, y) = (x.round() as i32, s.y + PLUG + 1 + down.round() as i32);
        c.glow(x, y, 4, 4, 0x60FFF6DC);
        c.rect(x - 1, y - 1, 2, 2, WHITE);
    }
}

fn ends(s: &Shelf, cord: &Cord) -> [f32; 2] {
    [0, 1].map(|n| (s.middle(cord.ends[n]) + cord.plugs[n] * 3.0).round())
}

fn cable(c: &mut Canvas, s: &Shelf, net: &Net, cord: &Cord) {
    let ([from, to], y) = (ends(s, cord), s.y + PLUG);
    if net.cut(cord) {
        // It is out: it lies on the floor below its machine.
        let (here, there) = if cord.ends[0] == net.me { (from as i32, to as i32) } else { (to as i32, from as i32) };
        let (m, floor) = ((there - here).signum(), s.y + HEIGHT - 2);
        let dim = lo(CORD, 0.25);
        c.rect(here, y, 1, floor - y, dim);
        let end = there - 4 * m;
        c.rect(here.min(end), floor, (end - here).abs() + 1, 1, dim);
        c.rect(end - 1, floor - 1, 3, 3, INK);
        c.rect(end + 2 * m, floor, 1, 1, 0xFFBBBFD0);
        return;
    }
    let steps = ((to - from) * 2.0) as i32;
    for (by, colour) in [(1, 0x50000000), (0, CORD)] {
        let mut last = (i32::MIN, 0);
        for n in 0..=steps {
            let (x, down) = hang(from, to, DEEP[cord.deep.min(4) - 1], n as f32 / steps as f32);
            let at = (x.round() as i32, y + 1 + down.round() as i32 + by);
            if at != last {
                c.dot(at.0, at.1, colour);
                last = at;
            }
        }
    }
    for x in [from, to] {
        c.rect(x as i32 - 1, y - 1, 3, 2, INK);
    }
}

fn machine(c: &mut Canvas, s: &Shelf, net: &Net, n: usize, day: f32) {
    let place = &net.places[n];
    let (x, y) = (s.middle(n) as i32, s.y + STAND);
    let on = place.line == Line::Open;
    let staff = &place.staff[..place.staff.len().min(FIGURES)];
    // The screen, or the front, is dark when nobody knows what the machine does.
    let dim = |colour: Rgb| if on { colour } else { lo(colour, 0.35) };
    if n == net.me {
        let (left, top) = (x - 10, y - 15);
        c.rect(left, top, 20, 13, INK);
        office(c, (left + 1, top + 1), net, day);
        if place.kind == Kind::Laptop {
            c.rect(left - 1, y - 3, 22, 4, INK);
            c.rect(left, y - 2, 20, 1, 0xFFE6E7EE);
            c.rect(left, y - 1, 20, 1, 0xFFA9B0C2);
            c.rect(left + 7, y - 1, 6, 1, 0xFF7C849B);
        } else {
            let colour = if place.kind == Kind::Small { 0xFFC9CEDB } else { 0xFF4C546E };
            c.rect(x - 2, y - 2, 4, 1, 0xFF8C93A8);
            c.rect(x - 8, y - 2, 16, 4, INK);
            c.rect(x - 7, y - 1, 14, 2, colour);
            c.rect(x + 4, y, 1, 1, GREEN);
        }
        // At both sides, so that the plugs are free.
        for (who, dx) in staff.iter().zip([-11, 7, -7, 3]) {
            figure(c, (x + dx, y - 1), *who);
        }
        return;
    }
    match place.kind {
        Kind::Laptop if !on => {
            // The lid is down.
            c.rect(x - 7, y - 4, 14, 5, INK);
            c.rect(x - 6, y - 3, 12, 1, 0xFF9AA1B3);
            c.rect(x - 6, y - 1, 12, 1, 0xFF7C849B);
        }
        Kind::Laptop => {
            c.rect(x - 6, y - 10, 12, 9, INK);
            let glass = if staff.is_empty() { 0xFF36527A } else { 0xFF5B9CC4 };
            c.rect(x - 5, y - 9, 10, 6, glass);
            if staff.is_empty() {
                c.rect(x - 1, y - 7, 2, 2, hi(glass, 0.18));
            } else {
                c.rect(x - 4, y - 8, 5, 1, hi(glass, 0.5));
                c.rect(x - 4, y - 6, 7, 1, hi(glass, 0.35));
            }
            c.rect(x - 7, y - 3, 14, 4, INK);
            c.rect(x - 6, y - 2, 12, 1, 0xFFE6E7EE);
            c.rect(x - 6, y - 1, 12, 1, 0xFFA9B0C2);
        }
        Kind::Small => {
            c.rect(x - 7, y - 5, 14, 6, INK);
            c.rect(x - 6, y - 4, 12, 2, dim(0xFFEDEEF4));
            c.rect(x - 6, y - 2, 12, 2, dim(0xFFC2C7D6));
            c.rect(x - 5, y - 2, 1, 1, 0xFF7C849B);
            c.rect(x - 3, y - 2, 1, 1, 0xFF7C849B);
            c.rect(x + 4, y - 2, 1, 1, if on { GREEN } else { INK });
        }
        Kind::Tower => {
            c.rect(x - 5, y - 14, 10, 15, INK);
            c.rect(x - 4, y - 13, 8, 13, 0xFF454D67);
            for n in 0..3 {
                c.rect(x - 3, y - 12 + n * 3, 6, 2, 0xFF2A3048);
                c.rect(x - 2, y - 11 + n * 3, 3, 1, 0xFF66708F);
            }
            c.rect(x - 3, y - 2, 1, 1, if on { GREEN } else { INK });
            c.rect(x, y - 2, 3, 1, 0xFF66708F);
        }
    }
    let count = staff.len() as i32;
    for (n, who) in staff.iter().enumerate() {
        let n = n as i32;
        // On the box, and on the table in front of a screen.
        let (dx, floor) = match place.kind {
            Kind::Small => (n * 4 - count * 2, y - 5),
            Kind::Laptop => (n * 4 - count * 2, y + 2),
            Kind::Tower if count == 1 => (-2, y - 14),
            Kind::Tower => (n % 2 * 4 - 4, if n < 2 { y - 14 } else { y + 2 }),
        };
        figure(c, (x + dx, floor), *who);
    }
}

/// A very small office: the windows, the desks with everybody who works, and the lounge.
fn office(c: &mut Canvas, (x, y): (i32, i32), net: &Net, day: f32) {
    c.rect(x, y, 18, 11, 0xFF6B4A3C);
    c.rect(x, y, 18, 3, 0xFF4A5480);
    for dx in [1, 6, 11] {
        c.rect(x + dx, y, 4, 2, mix(0xFF2A3360, 0xFF8CCBEE, day));
    }
    c.rect(x, y + 9, 18, 2, 0xFF3D4560);
    let mut all = net.places.iter().flat_map(|p| &p.staff);
    for (dx, dy) in [(1, 5), (7, 5), (13, 5), (3, 8), (10, 8)] {
        c.rect(x + dx, y + dy, 4, 1, 0xFFB08A60);
        if let Some((_, colour)) = all.next() {
            c.rect(x + dx + 1, y + dy - 1, 1, 1, *colour);
        }
    }
}

/// Somebody of three by four pixels, with a dark line around. (x, y) is the left end of that line.
fn figure(c: &mut Canvas, (x, y): (i32, i32), (seed, colour): Figure) {
    c.rect(x, y - 6, 5, 6, INK);
    c.rect(x + 1, y - 5, 3, 1, hair(seed));
    c.rect(x + 1, y - 4, 3, 1, skin(seed));
    c.rect(x + 1, y - 3, 3, 2, colour);
}
