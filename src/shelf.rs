//! The machines in the lounge: this Mac in the middle, the linked ones next to it, and a cable for each link.
//! Who is at a desk there stands on its machine as a small figure, in the colour of the account. Here are also
//! the order of the machines and their card, which are the same in each style, and the art of the studio.

use std::f32::consts::PI;

use crate::draw::{Canvas, Paint, Rgb, Shape, Slate, WHITE, alpha, hash, hi, lo, mix, tone};
use crate::feed::{Kind, Line, Machine};
use crate::motion::{ease, rem};
use crate::office::Style;

pub const HEIGHT: i32 = 42;
/// This Mac and four others. Who has more sees the ones with the last news.
const MOST: usize = 4;
/// More figures than this do not fit on a machine: the card has the number.
pub const FIGURES: usize = 4;
const SOFT: Rgb = 0xFFB9C0D4;
/// A light goes along a cable each so many seconds, and it takes so long.
const TURN: f64 = 11.0;
const TRIP: f64 = 2.6;

/// Somebody at a desk: a number for its looks, and the colour of its account.
pub type Figure = (u64, Rgb);

#[derive(Clone, PartialEq, Debug)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub line: Line,
    pub staff: Vec<Figure>,
    /// Somebody there works, and does not only wait for you.
    pub busy: bool,
}

/// A link: the two places, from the left to the right, and how deep the cable hangs, from 1.
#[derive(Clone, PartialEq, Debug)]
pub struct Cord {
    pub ends: [usize; 2],
    pub deep: usize,
    /// How far the plugs are from the middle of their machines, in plugs.
    pub plugs: [f32; 2],
}

/// The machines from the left to the right, and their links.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Net {
    pub places: Vec<Place>,
    /// Which of them is this Mac.
    pub me: usize,
    pub cords: Vec<Cord>,
}

impl Net {
    /// This Mac is the first of `machines`. Who is linked with each other is on the same side of it, so that
    /// the cables do not cross.
    pub fn new(machines: &[Machine], links: &[[String; 2]]) -> Self {
        let Some((me, others)) = machines.split_first().filter(|(_, others)| !others.is_empty()) else {
            return Self::default();
        };
        let mut others: Vec<&Machine> = others.iter().collect();
        others.sort_by_key(|m| match m.line {
            Line::Open => (0, 0),
            Line::Quiet(since) => (1, -since),
            Line::Cut => (2, 0),
        });
        others.truncate(MOST);
        others.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        let linked = |a: &Machine, b: &Machine| links.iter().any(|l| l.contains(&a.id) && l.contains(&b.id));
        // Groups of machines that have links with each other. The largest one comes first.
        let mut groups: Vec<Vec<&Machine>> = vec![];
        for m in others {
            let (near, far): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.iter().any(|o| linked(o, m)));
            groups = far;
            groups.push(near.into_iter().flatten().chain([m]).collect());
        }
        groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
        let mut sides: [Vec<&Machine>; 2] = [vec![], vec![]];
        for group in groups {
            let side = (sides[0].len() > sides[1].len()) as usize;
            for m in group {
                let side = if sides[side].len() < MOST / 2 { side } else { 1 - side };
                sides[side].push(m);
            }
        }
        let [right, left] = sides;
        let index = left.len();
        let order: Vec<&Machine> = left.into_iter().chain([me]).chain(right).collect();
        let mut cords = vec![];
        for (a, b) in (0..order.len()).flat_map(|a| (a + 1..order.len()).map(move |b| (a, b))) {
            if a == index || b == index || linked(order[a], order[b]) {
                cords.push(Cord { ends: [a, b], deep: 1, plugs: [0.0; 2] });
            }
        }
        // A cable hangs below all that are between its ends.
        cords.sort_by_key(|c| c.ends[1] - c.ends[0]);
        for n in 0..cords.len() {
            let [a, b] = cords[n].ends;
            let inside = cords[..n].iter().filter(|c| c.ends[0] >= a && c.ends[1] <= b);
            cords[n].deep = 1 + inside.map(|c| c.deep).max().unwrap_or(0);
        }
        for place in 0..order.len() {
            // At the left those to the left, the nearest one first. At the right the furthest one first.
            let mut here: Vec<(bool, usize, usize)> = vec![];
            for (n, c) in cords.iter().enumerate() {
                let Some(end) = c.ends.iter().position(|e| *e == place) else { continue };
                let far = c.ends[1] - c.ends[0];
                here.push((end == 0, if end == 0 { usize::MAX - far } else { far }, n));
            }
            here.sort();
            let middle = (here.len() as f32 - 1.0) / 2.0;
            for (at, (first, _, n)) in here.iter().enumerate() {
                cords[*n].plugs[!first as usize] = at as f32 - middle;
            }
        }
        let place = |m: &&Machine| Place {
            id: m.id.clone(),
            name: m.name.clone(),
            kind: m.kind,
            line: m.line,
            staff: vec![],
            busy: false,
        };
        Self { places: order.iter().map(place).collect(), me: index, cords }
    }

    /// Is this the cable of a link that ended?
    pub fn cut(&self, cord: &Cord) -> bool {
        cord.ends.contains(&self.me) && cord.ends.iter().any(|n| self.places[*n].line == Line::Cut)
    }

    /// Where the light in this cable is, from 0 to 1. It comes now and then, when somebody works at the other
    /// end, and it comes back the next time.
    pub fn light(&self, cord: &Cord, t: f64) -> Option<f32> {
        let other = cord.ends.iter().find(|n| **n != self.me).filter(|_| cord.ends.contains(&self.me))?;
        let place = &self.places[*other];
        if !place.busy || place.line != Line::Open {
            return None;
        }
        let t = t + (hash(&place.id) % 97) as f64 * TURN / 97.0;
        let (turn, age) = ((t / TURN) as u64, rem(t, TURN));
        let at = ease((age / TRIP) as f32);
        (age < TRIP).then_some(if turn.is_multiple_of(2) { at } else { 1.0 - at })
    }

    /// The card of a machine. `place` is its box.
    pub fn card<S: Slate>(&self, c: &mut S, n: usize, (x, y, w, h): (i32, i32, i32, i32), unix: i64) {
        let (at, most) = (&self.places[n], c.units());
        let others = self.cords.iter().filter(|c| c.ends.contains(&n) && !c.ends.contains(&self.me));
        let others: Vec<&str> =
            others.flat_map(|c| c.ends).filter(|e| *e != n).map(|e| &self.places[e].name[..]).collect();
        let link = match at.line {
            _ if n == self.me => "This Mac".into(),
            Line::Cut => "The link with this Mac ended".into(),
            _ => ["Linked with this Mac"].into_iter().chain(others).collect::<Vec<_>>().join(" and "),
        };
        let staff = match at.staff.len() {
            0 => "Nobody at a desk".into(),
            n => format!("{n} at a desk"),
        };
        let silent = match at.line {
            Line::Open => None,
            Line::Quiet(since) => Some(format!("o news for {}", crate::office::span(unix - since))),
            Line::Cut => Some("o news".into()),
        };
        let note = match silent {
            None => staff,
            Some(news) if at.staff.is_empty() => format!("N{news}"),
            Some(news) => format!("{staff}, n{news}"),
        };
        let mut colours: Vec<Rgb> = vec![];
        at.staff.iter().for_each(|s| {
            if !colours.contains(&s.1) {
                colours.push(s.1)
            }
        });
        colours.truncate(6);
        let dots = colours.len() as i32 * 9 + if colours.is_empty() { 0 } else { 3 };
        let room = (most.0 - 20).clamp(20, 170);
        let (name, links) = (S::cut(&at.name, room, false), S::wrap(&link, room, 2));
        let widest = links.iter().map(|l| S::text_w(l)).max().unwrap_or(0).max(dots + S::text_w(&note));
        let (wide, last) = (S::text_w(&name).max(widest) + 2 * S::PAD, 10 + 10 * links.len() as i32);
        let high = last + 10 + S::PAD;
        let left = (x + w / 2 - wide / 2).clamp(2, (most.0 - wide - 2).max(2));
        let top = if y > high + 5 { y - high - 4 } else { (y + h + 3).min(most.1 - high - 2) };
        c.panel(left, top, wide, high);
        let (left, top) = (left + S::PAD, top + S::PAD - 1);
        c.text(&name, left, top, WHITE);
        for (i, link) in links.iter().enumerate() {
            c.text(link, left, top + 10 + 10 * i as i32, SOFT);
        }
        for (i, colour) in colours.iter().enumerate() {
            c.swatch(left + i as i32 * 9, top + last, *colour);
        }
        c.text(&note, left + dots, top + last, WHITE);
    }
}

/// Where the machines stand.
#[derive(Clone, PartialEq, Debug)]
pub struct Shelf {
    pub x: i32,
    pub y: i32,
    /// How many machines, and which one is this Mac.
    pub count: usize,
    pub me: usize,
    pub style: Style,
}

impl Shelf {
    /// The room for a machine, and for this Mac.
    fn cells(&self) -> (i32, i32) {
        match self.style {
            Style::Studio => (17, 24),
            Style::Pixel => (20, 27),
            Style::Station => (27, 32),
        }
    }

    /// In the station two machines are above each other, at each side of this Mac.
    fn columns(&self) -> (i32, i32) {
        let (left, right) = (self.me as i32, (self.count - self.me) as i32 - 1);
        if self.style == Style::Station { (left.min(1), right.min(1)) } else { (left, right) }
    }

    pub fn width(&self) -> i32 {
        let ((cell, mine), (left, right)) = (self.cells(), self.columns());
        2 * self.edge() + mine + (left + right) * cell
    }

    fn edge(&self) -> i32 {
        if self.style == Style::Station { 6 } else { 3 }
    }

    /// What a card about this machine must not hide: the cables and the beams too, so all below and above it.
    pub fn clear(&self, n: usize) -> (i32, i32, i32, i32) {
        let (x, _, w, _) = self.place(n);
        (x, self.y, w, HEIGHT)
    }

    /// The box of a machine with its figures.
    pub fn place(&self, n: usize) -> (i32, i32, i32, i32) {
        let ((cell, mine), (left, _), me) = (self.cells(), self.columns(), self.me);
        let middle = self.x + self.edge() + left * cell;
        if n == me {
            return (middle, self.y, mine, HEIGHT - 8);
        }
        if self.style == Style::Station {
            let (x, side) = if n < me { (self.x + self.edge(), 0..me) } else { (middle + mine, me + 1..self.count) };
            if side.len() == 1 {
                return (x, self.y + 7, cell, 20);
            }
            // The one that is linked with more is not always the same: so the first one is above.
            let low = (n - side.start) as i32;
            return (x, self.y + 1 + 16 * low, cell, 16);
        }
        let x =
            if n < me { self.x + self.edge() + n as i32 * cell } else { middle + mine + (n - me - 1) as i32 * cell };
        (x, self.y, cell, HEIGHT - 8)
    }

    pub fn middle(&self, n: usize) -> f32 {
        let (x, _, w, _) = self.place(n);
        x as f32 + w as f32 / 2.0
    }

    pub fn hit(&self, (x, y): (i32, i32)) -> Option<usize> {
        let inside = |(left, top, w, h)| (left..left + w).contains(&x) && (top..top + h).contains(&y);
        (0..self.count).find(|n| inside(self.place(*n)))
    }
}

// ── The sideboard of the studio ─────────────────────────────────

/// The top of the sideboard, the floor of a machine on it, and the end of its body, seen from the shelf.
const TOP: f32 = 24.4;
const STAND: f32 = 26.6;
const END: f32 = 38.2;
const PLUGS: f32 = 2.3;
/// How deep the cables hang.
const DEEP: [f32; 4] = [4.4, 7.4, 9.6, 11.0];
const CORD: Rgb = 0xFFDDD2BC;

/// A place on a cable that hangs between two plugs at the same height, from 0 to 1.
pub fn hang(from: f32, to: f32, deep: f32, t: f32) -> (f32, f32) {
    let (sin, cos) = (t * PI).sin_cos();
    let half = (to - from) / 2.0;
    (from + half - half * cos, deep * sin.max(0.0).powf(0.85))
}

/// The machines with their cables, and the sideboard below them. `day` is the light of the sun.
pub fn paint(c: &mut Canvas, s: &Shelf, net: &Net, day: f32) {
    let (x, y, w) = (s.x as f32, s.y as f32, s.width() as f32);
    c.haze((x + 2.0, y + 40.0, w - 4.0, 1.8), 0.9, 2.6, 0x90060A14);
    c.in_light(|c| {
        for foot in [x + 4.0, x + w - 5.6] {
            c.fill(&Shape::rect(foot, y + END - 0.6, 1.6, 3.6), 0xFF2E2B30);
        }
        let front = Shape::corners(x + 1.0, y + TOP + 3.0, w - 2.0, END - TOP - 3.0, [0.0, 0.0, 0.9, 0.9]);
        c.fill(&front, Paint::Down(y + TOP + 3.0, 0xFF35231F, y + END, 0xFF4A302A));
        for n in 1..3 {
            c.fill(&Shape::rect(x + w * n as f32 / 3.0, y + TOP + 4.0, 0.35, END - TOP - 5.0), 0xFF2A1B19);
        }
        let top = [(x + 1.6, y + TOP), (x + w - 1.6, y + TOP), (x + w, y + TOP + 2.8), (x, y + TOP + 2.8)];
        c.fill(&Shape::poly(&top), Paint::Down(y + TOP, 0xFF8A5D47, y + TOP + 2.8, 0xFFA06E53));
        c.fill(&Shape::rect(x, y + TOP + 2.8, w, 1.0), 0xFF6C4636);
    });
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
        let ([from, to], y) = (ends(s, cord), s.y as f32 + TOP + 3.4);
        let (x, down) = hang(from, to, DEEP[cord.deep.min(4) - 1], at);
        // It is not there at once.
        let seen = ease(at.min(1.0 - at) * 8.0);
        c.shine((x, y + down), (4.2, 4.2), 0xFFF4EBD2, 0.34 * seen);
        c.fill(&Shape::disc(x, y + down, 0.85, 0.85), alpha(0xFFFFFBEF, seen));
    }
}

fn ends(s: &Shelf, cord: &Cord) -> [f32; 2] {
    [0, 1].map(|n| s.middle(cord.ends[n]) + cord.plugs[n] * PLUGS)
}

fn cable(c: &mut Canvas, s: &Shelf, net: &Net, cord: &Cord) {
    let ([from, to], y) = (ends(s, cord), s.y as f32 + TOP + 3.4);
    let deep = DEEP[cord.deep.min(4) - 1];
    let plug = |c: &mut Canvas, x: f32, y: f32| {
        c.fill(&Shape::round(x - 0.85, y - 1.0, 1.7, 2.0, 0.4), 0xFF262E38);
        c.fill(&Shape::rect(x - 0.45, y - 1.7, 0.9, 0.8), 0xFFA9B2B8);
    };
    c.in_light(|c| {
        if net.cut(cord) {
            // It is out: it lies on the floor below its machine.
            let (here, there) = if cord.ends[0] == net.me { (from, to) } else { (to, from) };
            let (m, floor) = ((there - here).signum(), s.y as f32 + 40.2);
            let end = there - m * 3.0;
            let line = [(here, y), (here + m * 0.6, y + 8.0), (here + m * 3.4, floor), (end - m * 4.0, floor - 0.4)];
            let line = [&line[..], &[(end, floor + 0.2)]].concat();
            c.fill(&Shape::curve(&line, 0.95), lo(CORD, 0.25));
            c.fill(&Shape::round(end - 1.0, floor - 0.7, 2.2, 1.6, 0.4), 0xFF262E38);
            c.fill(&Shape::rect(end + if m > 0.0 { 1.1 } else { -1.8 }, floor - 0.3, 0.8, 0.8), 0xFFA9B2B8);
            return plug(c, here, y);
        }
        let line: Vec<_> = (0..=22).map(|n| hang(from, to, deep, n as f32 / 22.0)).collect();
        let at = |by: f32| line.iter().map(|(x, down)| (x + by * 0.4, y + down + by)).collect::<Vec<_>>();
        c.fill(&Shape::line(&at(0.7), 1.0), 0x60060A14);
        c.fill(&Shape::line(&at(0.0), 0.95), CORD);
        plug(c, from, y);
        plug(c, to, y);
    });
}

fn machine(c: &mut Canvas, s: &Shelf, net: &Net, n: usize, day: f32) {
    let place = &net.places[n];
    let (x, y) = (s.middle(n), s.y as f32 + STAND);
    let mine = n == net.me;
    let on = place.line == Line::Open;
    let wide = match place.kind {
        _ if mine => 20.0,
        Kind::Laptop => 14.6,
        Kind::Small => 12.4,
        Kind::Tower => 9.6,
    };
    c.haze((x - wide / 2.0, y - 0.6, wide, 1.0), 0.5, 1.4, 0x80060A14);
    if mine {
        return mine_at(c, net, (x, y), day);
    }
    let staff = &place.staff[..place.staff.len().min(FIGURES)];
    match place.kind {
        Kind::Laptop if !on => c.in_light(|c| {
            // The lid is down.
            c.fill(&Shape::round(x - 7.3, y - 1.5, 14.6, 1.3, 0.6), 0xFF7F8A93);
            c.fill(
                &Shape::round(x - 7.3, y - 2.8, 14.6, 1.5, 0.7),
                Paint::Down(y - 2.8, 0xFFB3BBC0, y - 1.3, 0xFF8E989F),
            );
            c.fill(&Shape::rect(x - 1.4, y - 1.6, 2.8, 0.4), 0xFF59646E);
        }),
        Kind::Laptop => {
            c.in_light(|c| {
                c.fill(&Shape::corners(x - 6.2, y - 11.2, 12.4, 9.8, [0.9, 0.9, 0.2, 0.2]), 0xFF98A3AB);
                c.fill(&Shape::corners(x - 5.9, y - 10.9, 11.8, 9.4, [0.7, 0.7, 0.1, 0.1]), 0xFF222B36);
                let base = [(x - 6.2, y - 1.6), (x + 6.2, y - 1.6), (x + 7.4, y - 0.2), (x - 7.4, y - 0.2)];
                c.fill(&Shape::poly(&base), Paint::Down(y - 1.6, 0xFF8D99A2, y - 0.2, 0xFFC0C8CC));
                c.fill(&Shape::round(x - 7.4, y - 0.4, 14.8, 0.7, 0.3), 0xFF77828C);
            });
            glass(c, (x - 5.3, y - 10.3, 10.6, 8.0), staff.is_empty());
        }
        Kind::Small => c.in_light(|c| {
            let light = if on { 0.0 } else { 0.22 };
            let round = Paint::Down(y - 4.8, lo(0xFFDDE1E2, light), y, lo(0xFF939DA4, light));
            c.fill(&Shape::round(x - 6.2, y - 4.8, 12.4, 4.8, 1.4), round);
            c.fill(&Shape::round(x - 6.2, y - 4.8, 12.4, 1.5, 0.75), lo(0xFFEEF0EF, light));
            for at in [-4.4, -2.5] {
                c.fill(&Shape::round(x + at, y - 2.4, 1.3, 0.6, 0.3), 0xFF4B555F);
            }
        }),
        Kind::Tower => c.in_light(|c| {
            let side = Paint::Across(x - 4.8, 0xFF4E5A68, x + 4.8, 0xFF333D49);
            c.fill(&Shape::round(x - 4.8, y - 15.4, 9.6, 15.4, 0.9), side);
            for n in 0..3 {
                let top = y - 13.6 + n as f32 * 2.7;
                c.fill(&Shape::round(x - 3.2, top, 6.4, 1.8, 0.3), 0xFF202832);
                c.fill(&Shape::rect(x - 2.6, top + 0.7, 2.6, 0.4), 0xFF566372);
            }
            for n in 0..3 {
                c.fill(&Shape::rect(x - 3.2, y - 4.6 + n as f32 * 1.1, 3.6, 0.35), 0xFF222A34);
            }
        }),
    }
    let lamp = match place.kind {
        Kind::Small => Some((x + 4.4, y - 2.1)),
        Kind::Tower => Some((x + 2.8, y - 3.2)),
        Kind::Laptop => None,
    };
    if let Some(at) = lamp {
        let colour = if on { 0xFFA6DCC0 } else { 0xFF3A434D };
        c.fill(&Shape::disc(at.0, at.1, 0.5, 0.5), colour);
        if on {
            c.shine(at, (2.4, 2.4), 0xFF9BD0B4, 0.3);
        }
    }
    let feet: [(f32, f32); FIGURES] = match place.kind {
        // On the box, and on the wood in front of a screen.
        Kind::Small => row(staff.len(), 3.5, y - 4.0),
        Kind::Laptop => row(staff.len(), 3.5, y + 0.8),
        Kind::Tower => [(-2.3, y - 15.0), (2.3, y - 15.0), (-2.6, y + 0.8), (2.6, y + 0.8)],
    };
    for (who, (dx, y)) in staff.iter().zip(feet) {
        // Alone it stands in the middle.
        let dx = if staff.len() == 1 { 0.0 } else { dx };
        figure(c, (x + dx, y), *who);
    }
}

/// So many next to each other, around the middle.
fn row(count: usize, step: f32, y: f32) -> [(f32, f32); FIGURES] {
    std::array::from_fn(|n| ((n as f32 - (count as f32 - 1.0) / 2.0) * step, y))
}

/// A screen that is on. Nobody is there: it rests.
fn glass(c: &mut Canvas, (x, y, w, h): (f32, f32, f32, f32), rests: bool) {
    let colour = if rests { 0xFF31475A } else { 0xFF4A6B84 };
    c.in_own_colour(|c| {
        c.fill(&Shape::rect(x, y, w, h), Paint::Down(y, hi(colour, 0.06), y + h, lo(colour, 0.15)));
        let gloss = [(x + w * 0.55, y), (x + w * 0.85, y), (x + w * 0.45, y + h), (x + w * 0.15, y + h)];
        c.fill(&Shape::poly(&gloss), 0x12FFFFFF);
    });
    if !rests {
        for (n, long) in [0.62, 0.4, 0.74].into_iter().enumerate() {
            c.fill(&Shape::rect(x + w * 0.12, y + h * (0.2 + n as f32 * 0.16), w * long, h * 0.06), 0x70CFE2EC);
        }
    }
}

/// This Mac, with the office on its screen: the same one that you look at.
fn mine_at(c: &mut Canvas, net: &Net, (x, y): (f32, f32), day: f32) {
    let place = &net.places[net.me];
    let laptop = place.kind == Kind::Laptop;
    c.in_light(|c| {
        if laptop {
            c.fill(&Shape::corners(x - 8.9, y - 16.8, 17.8, 13.6, [1.0, 1.0, 0.2, 0.2]), 0xFFA3ADB4);
            c.fill(&Shape::corners(x - 8.5, y - 16.4, 17.0, 13.0, [0.8, 0.8, 0.1, 0.1]), 0xFF1C242E);
            let base = [(x - 8.9, y - 3.4), (x + 8.9, y - 3.4), (x + 10.2, y - 1.9), (x - 10.2, y - 1.9)];
            c.fill(&Shape::poly(&base), Paint::Down(y - 3.4, 0xFF98A3AB, y - 1.9, 0xFFC9D0D3));
            c.fill(&Shape::round(x - 10.2, y - 2.1, 20.4, 0.7, 0.3), 0xFF7C8790);
        } else {
            // A screen on a foot.
            c.fill(&Shape::rect(x - 1.3, y - 4.6, 2.6, 2.8), 0xFF7C8790);
            c.fill(&Shape::round(x - 9.6, y - 17.4, 19.2, 13.4, 0.9), 0xFFA3ADB4);
            c.fill(&Shape::round(x - 9.2, y - 17.0, 18.4, 12.6, 0.7), 0xFF1C242E);
        }
        // The dock, or the box below the screen.
        let colour = match place.kind {
            Kind::Laptop => 0xFF5C6874,
            Kind::Small => 0xFFC3CACD,
            Kind::Tower => 0xFF434F5C,
        };
        c.fill(
            &Shape::round(x - 9.0, y - 1.7, 18.0, 2.4, 0.8),
            Paint::Down(y - 1.7, hi(colour, 0.08), y + 0.7, lo(colour, 0.3)),
        );
    });
    let (left, top, w, h) = if laptop { (x - 8.0, y - 15.9, 16.0, 11.8) } else { (x - 8.7, y - 16.5, 17.4, 11.4) };
    c.in_own_colour(|c| office(c, (left, top, w, h), net, day));
    c.shine((x, top + h / 2.0), (w * 0.9, h), 0xFFB79C80, 0.05);
    // At both sides, so that the plugs are free.
    let feet = [-8.2, 8.2, -4.8, 4.8].map(|dx| (dx, y + 1.0));
    for (who, (dx, y)) in place.staff.iter().zip(feet) {
        figure(c, (x + dx, y), *who);
    }
}

/// A very small office: the windows, some desks with everybody who works, and the lounge.
pub fn office(c: &mut Canvas, (x, y, w, h): (f32, f32, f32, f32), net: &Net, day: f32) {
    let at = |dx: f32, dy: f32, wide: f32, high: f32| Shape::rect(x + dx * w, y + dy * h, wide * w, high * h);
    c.fill(&at(0.0, 0.0, 1.0, 1.0), 0xFF2F3E4E);
    let sky = mix(0xFF45506E, 0xFF9DBFD2, day);
    for dx in [0.06, 0.53] {
        c.fill(&at(dx, 0.07, 0.41, 0.20), sky);
    }
    c.fill(&at(0.0, 0.34, 1.0, 0.47), 0xFF8A6C55);
    c.fill(&at(0.0, 0.81, 1.0, 0.19), 0xFF4C6C63);
    let mut all = net.places.iter().flat_map(|p| &p.staff).map(|s| tone(s.1));
    for (dx, dy) in [(0.10, 0.50), (0.42, 0.50), (0.74, 0.50), (0.24, 0.72), (0.58, 0.72)] {
        c.fill(&at(dx, dy, 0.18, 0.06), 0xFF5E4334);
        if let Some(colour) = all.next() {
            c.fill(&Shape::disc(x + (dx + 0.09) * w, y + (dy - 0.03) * h, 0.055 * w, 0.055 * w), colour);
        }
    }
    c.fill(&at(0.10, 0.87, 0.20, 0.08), 0xFF9A5F54);
    c.fill(&at(0.62, 0.86, 0.13, 0.08), 0xFFB9C0C2);
}

/// A wooden figure. Its feet are at (x, y).
fn figure(c: &mut Canvas, (x, y): (f32, f32), (seed, colour): Figure) {
    let (skin, hair, shirt) = (skin(seed), hair(seed), tone(colour));
    c.in_own_colour(|c| {
        c.fill(&Shape::disc(x, y - 0.1, 1.7, 0.45), 0x70060A14);
        let body =
            [(x - 1.5, y - 0.1), (x - 1.25, y - 2.5), (x - 0.5, y - 3.5), (x + 0.5, y - 3.5), (x + 1.25, y - 2.5)];
        let body = Shape::poly(&[&body[..], &[(x + 1.5, y - 0.1)]].concat());
        c.fill(&body, Paint::Across(x - 1.5, hi(shirt, 0.10), x + 1.5, lo(shirt, 0.18)));
        c.fill(&Shape::disc(x, y - 4.5, 1.25, 1.3), skin);
        let cap = [(x - 1.35, y - 4.4), (x - 1.2, y - 5.4), (x, y - 6.05), (x + 1.2, y - 5.4), (x + 1.35, y - 4.4)];
        c.fill(&Shape::poly(&[&cap[..], &[(x + 0.5, y - 4.95), (x - 0.6, y - 4.95)]].concat()), hair);
    });
}

pub fn skin(seed: u64) -> Rgb {
    [0xFFE0B08C, 0xFFCB9469, 0xFF8C5D40, 0xFF64432F][(seed >> 16) as usize % 4]
}

pub fn hair(seed: u64) -> Rgb {
    [0xFF3A2A22, 0xFF6A4630, 0xFFB08850, 0xFF26262C, 0xFF8E4A34, 0xFFB5B2AA][(seed >> 8) as usize % 6]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::INK;

    fn net(others: &[(&str, Line)], links: &[[&str; 2]]) -> Net {
        let machine = |(id, line): &(&str, Line)| Machine {
            id: id.to_string(),
            name: id.to_string(),
            kind: Kind::Small,
            line: *line,
        };
        let all: Vec<_> = [("me", Line::Open)].iter().chain(others).map(machine).collect();
        Net::new(&all, &links.iter().map(|l| l.map(String::from)).collect::<Vec<_>>())
    }

    fn names(net: &Net) -> Vec<&str> {
        net.places.iter().map(|p| &p.id[..]).collect()
    }

    #[test]
    fn linked_machines_are_on_one_side_and_no_cables_cross() {
        use Line::Open;
        assert_eq!(net(&[], &[]), Net::default());
        assert_eq!(names(&net(&[("a", Open)], &[])), ["me", "a"]);
        let all = [("a", Open), ("b", Open), ("c", Open), ("d", Open)];
        let net = net(&all[..3], &[["a", "c"]]);
        assert_eq!((names(&net), net.me), (vec!["b", "me", "a", "c"], 1));
        assert_eq!(net.cords.len(), 4, "one to each of them, and one between the two");
        for links in [vec![], vec![["a", "c"]], vec![["a", "b"], ["c", "d"]]] {
            let net = self::net(&all, &links);
            assert_eq!((net.places.len(), net.me, net.cords.len()), (5, 2, 4 + links.len()));
            let s = Shelf { x: 0, y: 0, count: 5, me: 2, style: Style::Studio };
            let all: Vec<_> = net.cords.iter().map(|c| (ends(&s, c), c.deep)).collect();
            for (n, (a, deep)) in all.iter().enumerate() {
                for (b, other) in &all[n + 1..] {
                    let inside = |x: f32| a[0] < x && x < a[1];
                    assert_eq!(inside(b[0]), inside(b[1]), "{links:?}: {a:?} crosses {b:?}");
                    let within = b[0] < a[0] && a[1] < b[1];
                    assert!(!within || deep < other, "{links:?}: {a:?} hangs as deep as {b:?}");
                }
            }
        }
    }

    #[test]
    fn the_machines_with_the_last_news_have_a_place() {
        let all =
            [("a", Line::Cut), ("b", Line::Quiet(5)), ("c", Line::Quiet(9)), ("d", Line::Open), ("e", Line::Open)];
        let net = net(&[&all[..], &[("f", Line::Open)]].concat(), &[]);
        let mut names = names(&net);
        names.sort();
        assert_eq!(names, ["c", "d", "e", "f", "me"]);
    }

    #[test]
    fn a_light_goes_along_a_cable_when_somebody_works_there() {
        let mut net = net(&[("a", Line::Open)], &[]);
        let trips = |net: &Net| (0..2200).filter(|n| net.light(&net.cords[0], *n as f64 / 10.0).is_some()).count();
        assert_eq!(trips(&net), 0);
        net.places[1].busy = true;
        assert!((500..560).contains(&trips(&net)), "it rests in between: {}", trips(&net));
        net.places[1].line = Line::Quiet(0);
        assert_eq!(trips(&net), 0);
    }

    #[test]
    fn each_machine_has_its_own_place_and_its_card_stays_in_the_smallest_office() {
        for style in [Style::Studio, Style::Pixel, Style::Station] {
            for (count, me) in [(2, 0), (3, 1), (4, 1), (5, 2)] {
                let s = Shelf { x: 20, y: 90, count, me, style };
                for n in 0..count {
                    let (x, y, w, h) = s.place(n);
                    assert!(x >= s.x && x + w <= s.x + s.width() && y >= s.y && y + h <= s.y + HEIGHT, "{style:?}");
                    for at in [(x, y), (x + w - 1, y + h - 1)] {
                        assert_eq!(s.hit(at), Some(n), "{style:?}, {count}");
                    }
                }
            }
        }
        let mut net = net(&[("a", Line::Quiet(5)), ("b", Line::Cut)], &[["a", "b"]]);
        net.places[1].name = "A machine with a name that is too long for any card".repeat(3);
        net.places.iter_mut().for_each(|p| p.staff = (0..9).map(|n| (n, 0xFF000000 | n as Rgb)).collect());
        for (n, place) in [(0, (150, 110, 17, 34)), (1, (30, 4, 17, 34)), (2, (180, 60, 17, 34))] {
            let mut c = Canvas::new(198, 146);
            net.card(&mut c, n, place, 900);
            for row in c.px.chunks_exact(c.w as usize) {
                assert_eq!((row[0], row[row.len() - 1]), (INK, INK));
            }
        }
    }
}
