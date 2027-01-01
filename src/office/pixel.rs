//! The old style: the office in large pixels, with the people and the furniture of Pixel Agents. Who is
//! where, and what that means, is in `crate::office`. Here is only how it looks.

mod battery;
mod board;
mod draw;
mod props;
mod room;
mod screen;
mod shelf;

use std::ops::Deref;

use super::*;
use crate::draw::INK;
use draw::{Look, Mini, Sprite};
use props::Props;
pub use room::WALL;

type Canvas = draw::Canvas;

const AMBER: Rgb = 0xFFFFC02E;

/// All that this style must remember. It is only there while the office has this style.
pub struct Art {
    room: Canvas,
    /// The same pixels, soft.
    soft_room: Vec<u32>,
    picture: Canvas,
    things: room::Art,
    props: Props,
    /// What the cat wears.
    hat: Option<Sprite>,
    /// Everybody, with the colour of the shirt.
    looks: HashMap<String, (Rgb, Look)>,
    minis: HashMap<String, (Rgb, Mini)>,
    balloons: HashMap<Rgb, Sprite>,
}

/// The balloon of an intern that failed.
const GREY: Rgb = 0xFF8C8F98;

impl Art {
    pub fn new() -> Self {
        Self {
            room: Canvas::new(1, 1),
            soft_room: vec![],
            picture: Canvas::new(1, 1),
            things: room::Art::new(),
            props: Props::new(),
            hat: None,
            looks: HashMap::new(),
            minis: HashMap::new(),
            balloons: HashMap::from([(GREY, draw::balloon(GREY))]),
        }
    }

    /// Paint the office, and give it to `c`. Says if the picture is another one than the last.
    pub fn paint(&mut self, o: &Office, c: &mut crate::draw::Canvas, unix: i64, new_room: bool) -> bool {
        self.dress(o);
        let plan = &o.plan;
        if new_room {
            let parcel = o.newer.then_some(&self.props.parcel);
            let (today, tokens) = ((o.sun, o.season, o.drinks), (o.tokens.as_ref(), &o.net));
            self.room = room::paint(plan, &self.things, today, &o.used, parcel, &o.limits, tokens);
            room::homes(&mut self.room, plan, o.sun, o.asleep);
            self.hat = props::hat(o.season);
            self.soft_room.clone_from(&self.room.px);
            self.soft_room.iter_mut().for_each(|p| *p = draw::soft(*p));
        }
        let mut picture = std::mem::replace(&mut self.picture, Canvas::new(0, 0));
        (picture.w, picture.h) = (plan.w, plan.h);
        picture.px.clone_from(&self.room.px);
        Painter { office: o, art: self }.paint(&mut picture, unix);
        let changed = c.show((plan.w, plan.h, plan.fine), &picture.px);
        self.picture = picture;
        changed
    }

    /// How many people and interns have clothes.
    #[cfg(test)]
    pub fn wardrobe(&self) -> (usize, usize) {
        (self.looks.len(), self.minis.len())
    }

    /// Make the clothes of who is new, and forget who is gone.
    fn dress(&mut self, o: &Office) {
        let interns = || o.workers.iter().flat_map(|w| &w.floats);
        if self.looks.len() > o.workers.len() {
            self.looks.retain(|id, _| o.workers.iter().any(|w| w.person.id == *id));
        }
        if self.minis.len() > interns().count() {
            self.minis.retain(|id, _| interns().any(|f| f.intern.id == *id));
        }
        for w in &o.workers {
            if self.looks.get(&w.person.id).is_none_or(|l| l.0 != w.shirt) {
                let look = Look::new(hash(&w.person.id), w.shirt);
                self.looks.insert(w.person.id.clone(), (w.shirt, look));
            }
        }
        for f in interns() {
            let shirt = o.colour(&f.intern.account);
            if self.minis.get(&f.intern.id).is_none_or(|m| m.0 != shirt) {
                let mini = draw::mini(hash(&f.intern.id), shirt);
                self.minis.insert(f.intern.id.clone(), (shirt, mini));
            }
            self.balloons.entry(shirt).or_insert_with(|| draw::balloon(shirt));
        }
    }
}

struct Painter<'a> {
    office: &'a Office,
    art: &'a Art,
}

impl Deref for Painter<'_> {
    type Target = Office;

    fn deref(&self) -> &Office {
        self.office
    }
}

impl Painter<'_> {
    fn look(&self, w: &Worker) -> &Look {
        &self.art.looks[&w.person.id].1
    }

    fn balloon(&self, f: &Float) -> &Sprite {
        let colour = if f.end.is_some() { GREY } else { self.colour(&f.intern.account) };
        &self.art.balloons[&colour]
    }

    /// All that can change without a new room.
    fn paint(&self, c: &mut Canvas, unix: i64) {
        let local = self.clock.1;
        let cuckoo = (0..CUCKOO).contains(&(unix - self.routine));
        room::alive(c, &self.plan, &self.art.things, self.season, &self.used, (local, self.second(0)), cuckoo);
        for dock in &self.plan.docks {
            battery::marks(dock, c, &self.limits, unix);
        }
        if let Some(s) = &self.plan.shelf {
            shelf::alive(c, s, &self.net, self.time);
        }

        let mut order: Vec<&Worker> = self.workers.iter().filter(|w| w.spot.is_some()).collect();
        order.sort_by(|a, b| a.y.total_cmp(&b.y));
        let glow = |c: &mut Canvas, w: &Worker| {
            c.glow(w.x as i32, w.y as i32 - 12, 44, 29, AMBER & 0xFFFFFF | 0x58 << 24);
        };
        order.iter().filter(|w| w.person.state == State::NeedsYou && w.works()).for_each(|w| glow(c, w));
        if order.iter().any(|w| w.x < CORRIDOR as f32 && w.y < self.plan.at(Spot::Door).1 + 14.0) {
            room::door(c, &self.plan, true);
        }
        for w in &order {
            // The chair of who is on the way to it, or who just got up.
            if let Some(Spot::Desk(i)) = w.spot.filter(|_| !w.path.is_empty()) {
                let (x, y, wide, high) = room::front(self.plan.desk(i));
                let desk = c.copy(x, y, wide, high);
                room::empty_chair(c, &self.plan, i);
                if self.plan.faces(i) == 0 {
                    c.blit(&desk, x, y);
                }
            }
        }
        if self.focus.1 > 0.0 {
            let (sight, dark): (Vec<_>, Vec<_>) = order.iter().partition(|w| self.in_sight(w));
            self.paint_team(c, &dark, !self.cat.away);
            c.rect(0, 0, self.plan.w, self.plan.h, self.shade());
            if let Some(s) = self.plan.shelf.as_ref().filter(|s| self.focus.0 < s.count) {
                shelf::paint_one(c, s, &self.net, self.focus.0, self.sun.light());
            }
            // Its light is not in the dark.
            sight.iter().filter(|w| w.person.state == State::NeedsYou && w.works()).for_each(|w| glow(c, w));
            self.paint_team(c, &sight, self.cat.away);
        } else {
            self.paint_team(c, &order, true);
        }
        // All is soft, except who needs you.
        c.soften(&self.art.room, &self.art.soft_room);
        for w in order.iter().filter(|w| w.person.state == State::NeedsYou) {
            self.paint_mood(c, w);
        }
        self.paint_notes(c, unix);
    }

    /// These people with their interns, from the back to the front, and the robot and the cat when `pets`.
    fn paint_team(&self, c: &mut Canvas, order: &[&Worker], pets: bool) {
        // The lane of the robot is in front of the desks and behind the lounge. The cat can be further away.
        let (robot, cat) = (self.plan.lounge_y as f32, if self.cat.away { self.cat.y } else { f32::MAX });
        let behind = |y: f32| order.partition_point(|w| w.y < y);
        let (robot, cat) = (behind(robot), behind(cat));
        for (n, w) in order.iter().map(Some).chain([None]).enumerate() {
            if n == robot && pets {
                self.paint_robot(c);
            }
            if n == cat && pets && self.cat.away {
                self.paint_cat(c);
            }
            if let Some(w) = w {
                self.paint_person(c, w);
            }
        }
        for w in order {
            for (f, bench) in w.floats.iter().zip(w.at_benches(self.time)) {
                self.paint_float(c, f, bench);
            }
            self.paint_mood(c, w);
        }
        for (t, (x, y)) in order.iter().filter_map(|w| w.party) {
            for n in 0..16 {
                let h = hash(&format!("confetti {n}"));
                let (side, up) = ((h % 90) as f32 - 45.0, 35.0 + (h >> 8 & 63) as f32);
                let (px, py) = (x + side * t.min(1.2), y - 24.0 - up * t + 55.0 * t * t);
                if py < y + 8.0 {
                    let wide = 1 + ((t * 12.0) as u64 + h) as i32 % 2;
                    c.rect(px as i32, py as i32, wide, 2, CONFETTI[n % CONFETTI.len()]);
                }
            }
        }
    }

    /// A robot that cleans the floor, and mostly the cat on it.
    fn paint_robot(&self, c: &mut Canvas) {
        let ((x, left), y) = (self.robot(), self.lane());
        let x = x as i32;
        c.oval(x + 9, y + 1, 11, 2, 0x48000000);
        c.pill(x - 1, y - 5, 20, 6, INK);
        c.rect(x, y - 4, 18, 2, 0xFFD5D9E4);
        c.rect(x, y - 2, 18, 2, 0xFF8C93A8);
        c.rect(if left { x + 1 } else { x + 16 }, y - 4, 1, 1, 0xFF5BD17F);
        if !self.cat.away {
            self.paint_long_cat(c, &self.art.props.cat, (x + 9, y - 3), left);
        }
    }

    /// The cat on the floor: it walks, or it sits next to somebody and looks at you.
    fn paint_cat(&self, c: &mut Canvas) {
        let (x, y) = (self.cat.x.round() as i32, self.cat.y.round() as i32);
        c.oval(x, y, 8, 2, 0x48000000);
        if !self.cat.path.is_empty() || self.cat.seat.is_none() {
            let feet = if (self.time * 4.0) as i64 % 2 == 0 { &self.art.props.cat } else { &self.art.props.step };
            return self.paint_long_cat(c, feet, (x, y + 1), self.cat.left);
        }
        let (cat, lift) = (&self.art.props.sits, self.beat(3.0, 0));
        c.blit(cat, x - 5, y + 1 - cat.h);
        // Its tail lies on the floor, and the tip goes up and down.
        for (colour, fat) in [(INK, 1), (0xFFF28C3A, 0)] {
            c.rect(x + 2, y - 2 - fat, 5, 2 + 2 * fat, colour);
            c.rect(x + 6, y - 4 - lift - fat, 2, 3 + lift + 2 * fat, colour);
        }
        if let Some(hat) = &self.art.hat {
            c.blit(hat, x - 2 - hat.w / 2, y + 4 - cat.h - hat.h);
        }
    }

    /// The cat from the side. (x, y) is the middle of its feet.
    fn paint_long_cat(&self, c: &mut Canvas, cat: &Sprite, (x, y): (i32, i32), left: bool) {
        // The tail goes up and down.
        let (tail, lift) = (if left { x + 6 } else { x - 8 }, self.beat(3.0, 0));
        c.rect(tail - 1, y - 11 + lift, 4, 7, INK);
        c.rect(tail, y - 10 + lift, 2, 7, 0xFFF28C3A);
        c.part(cat, (0, 0, cat.w, cat.h), x - 7, y - cat.h, left);
        if let Some(hat) = &self.art.hat {
            c.blit(hat, if left { x - 4 } else { x + 4 } - hat.w / 2, y - 8 - hat.h);
        }
    }

    fn paint_person(&self, c: &mut Canvas, w: &Worker) {
        let seed = hash(&w.person.id);
        // The strings go behind the head.
        for f in w.floats.iter().filter(|f| f.end.is_none() && !f.seated) {
            let from = boss_of(f, w).map_or(w.hand(Style::Pixel, f.x), |b| (b.x, b.y + 1.0));
            c.string(from, (f.x, f.y), 3.0, 0x78E8E4D4);
        }
        // Who is behind a desk: keep the desk as it is, and put it back in front of the person.
        let (x, y) = (w.x.round() as i32, w.y.round() as i32);
        let near = |i: &i32| {
            let (dx, dy) = self.plan.desk(*i);
            self.plan.faces(*i) == 0 && (dx - x).abs() < 38 && y == dy - 12
        };
        let desk = (0..self.plan.desks()).find(near).map(|i| room::front(self.plan.desk(i)));
        let kept = desk.map(|(x, y, w, h)| (c.copy(x, y, w, h), x, y));
        if w.works() {
            self.paint_worker(c, w, (x, y), seed);
        } else {
            let rests = w.path.is_empty();
            let rest = w.spot.and_then(|s| if let Spot::Sofa(i) = s { Some(self.plan.rest(i)) } else { None });
            let stands = !matches!(rest, Some(Rest::Sofa | Rest::Chat(_) | Rest::Tv(_) | Rest::Solo));
            let frame = match w.person.state {
                _ if !rests => [0, 1, 2, 1][(self.time * 6.0) as usize % 4],
                _ if stands => 1,
                State::Done { unread: true } => 5, // It holds the result for you.
                _ => 7,
            };
            // Who plays, moves with the stick or with the road.
            let x = x + match rest.filter(|_| rests) {
                Some(Rest::Arcade) => self.beat(2.0, seed),
                Some(Rest::Solo) => room::bend(self.second(0)).signum(),
                _ => 0,
            };
            c.rect(x - 6, y - 1, 12, 2, 0x40000000);
            self.body(c, w, (frame, w.view), (x, y - 31), seed);
            match rest.filter(|_| rests) {
                Some(Rest::Tv(_)) => room::beanbag(c, x, y),
                Some(Rest::Solo) => room::race_seat(c, w.x as i32, y),
                _ => {}
            }
        }
        if let Some((desk, x, y)) = kept {
            c.blit(&desk, x, y);
        }
        if w.works() {
            self.paint_things(c, w, (x, y), seed);
        } else if let Some(Spot::Sofa(i)) = w.spot.filter(|_| w.path.is_empty()) {
            // You read the result: time for yourself.
            let free = w.person.state == State::Done { unread: false };
            let hand = x + [-3, 0, 3, -9][w.view as usize];
            match self.plan.rest(i) {
                Rest::Arcade | Rest::Solo | Rest::Race | Rest::Fish | Rest::Tv(_) => {}
                Rest::Pong(half) => {
                    let other = if half == Half::Left { i + 1 } else { i - 1 };
                    let two = self.workers.iter().any(|o| o.spot == Some(Spot::Sofa(other)) && o.path.is_empty());
                    self.paint_pong(c, half, two, (x, y));
                }
                Rest::Coffee => mug(c, hand, y - 16, w.shirt),
                _ if free && seed >> 50 & 1 == 0 => {
                    c.pill(hand, y - 11, 6, 8, INK);
                    c.rect(hand + 1, y - 10, 4, 6, 0xFF9FD5E0);
                }
                _ if free => mug(c, hand, y - 11, w.shirt),
                _ => {}
            }
        }
    }

    /// The bat of a player, and the ball: a rally for two, or somebody alone who keeps the ball up.
    fn paint_pong(&self, c: &mut Canvas, half: Half, two: bool, (x, y): (i32, i32)) {
        let (left, t) = (half == Half::Left, (self.time * 2.0) as i64);
        let at = (t % 8) as i32;
        let hits = if two { at == if left { 0 } else { 4 } } else { t % 4 == 0 };
        let (side, lift) = (if left { 1 } else { -1 }, if hits { 4 } else { 0 });
        let bat = x + side * 9;
        c.pill(bat - 3, y - 18 - lift, 6, 7, INK);
        c.rect(bat - 2, y - 17 - lift, 4, 5, 0xFFE0453A);
        c.rect(bat - 1, y - 12 - lift, 2, 3, 0xFFC79A63);
        let (bx, by) = match two {
            // One of the two paints the ball for both: from bat to bat, with a bounce on the table.
            true if left => (12 + at.min(8 - at) * 13, [20, 25, 24, 17, 20, 25, 24, 17][at as usize]),
            true => return,
            false => (side * 9, 20 + [0, 5, 7, 5][(t % 4) as usize]),
        };
        c.rect(x + bx - 1, y - by - 1, 3, 3, INK);
        c.rect(x + bx, y - by, 2, 2, WHITE);
    }

    /// Draw a person, with eyes that blink.
    fn body(&self, c: &mut Canvas, w: &Worker, (frame, view): (i32, i32), (x, y): (i32, i32), seed: u64) {
        c.part(&self.look(w).sheet, (frame * 16, view.min(2) * 32, 16, 32), x - 8, y, view == 3);
        let asleep = matches!(w.person.state, State::Napping(_)) && w.path.is_empty();
        if view == 0 && (asleep || (self.time + (seed % 97) as f64) % (4.0 + (seed % 9) as f64 * 0.5) < 0.5) {
            c.part(&self.look(w).lids, (frame * 16, 0, 16, 32), x - 8, y, false);
        }
    }

    /// Now and then: an idea, or a sip of coffee.
    fn pause(&self, act: Act, seed: u64) -> Pause {
        match (self.second(seed) + (seed % 211) as i64) % (50 + seed as i64 % 30) {
            0..3 if act == Act::Think => Pause::Idea,
            0..3 => Pause::Sip,
            _ => Pause::None,
        }
    }

    /// Somebody in the chair at a desk, or out of it when you must come.
    fn paint_worker(&self, c: &mut Canvas, w: &Worker, (x, y): (i32, i32), seed: u64) {
        let State::Working(act) = w.person.state else {
            room::chair(c, x + [16, 17, -15, 15][w.view as usize], y, if w.view == 2 { 2 } else { 3 });
            let (wave, top) = (self.beat(1.0, 0), y - 28);
            c.rect(x - 6, y + 2, 12, 2, 0x40000000);
            self.body(c, w, (1, 0), (x, top), seed);
            // An arm in the air.
            let look = self.look(w);
            for (colour, fat) in [(INK, 1), (0, 0)] {
                for n in 0..9 {
                    let side = 6 + (n + 1) / 2 * (1 + wave) / 2;
                    let fill = if colour != 0 { colour } else { [w.shirt, look.skin][(n > 3) as usize] };
                    c.rect(x + side - fat, top + 19 - n - fat, 2 + 2 * fat, 1 + 2 * fat, fill);
                }
            }
            return;
        };
        let (view, frame) = match (self.pause(act, seed), act) {
            (Pause::Sip, _) if w.view == 1 => (2, 7),
            (Pause::Sip | Pause::Idea, _) | (_, Act::Think) => (w.view, 7),
            (_, Act::Files | Act::Web | Act::Clean | Act::Meet) => (w.view, 5 + self.beat(4.0, seed)),
            _ => (w.view, 3 + self.beat(1.0, seed)),
        };
        if view != 1 {
            room::chair(c, x, y, view);
        }
        // A person that sits lower in its frame goes up, so that the head stays in place.
        self.body(c, w, (frame, view), (x, y - 31 - [5, 0, 2, 2][view as usize]), seed);
        if view == 1 {
            room::chair(c, x, y, 1);
        }
    }

    /// The screen of a worker, and what lies on the desk.
    fn paint_things(&self, c: &mut Canvas, w: &Worker, (x, y): (i32, i32), seed: u64) {
        let act = if let State::Working(act) = w.person.state { Some(act) } else { None };
        let pause = act.map_or(Pause::None, |a| self.pause(a, seed));
        let mut glass = Canvas::new(screen::W, screen::H);
        let team: Vec<Rgb> = team(w).iter().map(|f| self.colour(&f.intern.account)).collect();
        match act {
            Some(act) => screen::paint(&mut glass, act, self.second(seed), seed, w.shirt, &team),
            None => screen::alarm(&mut glass),
        }
        room::light_up(c, (x, y), w.view, &glass, (act, w.shirt));
        let (toy, desk) = (self.art.props.toy(seed), Style::Pixel.pile(w.view));
        let [(tx, ty), (mx, my)] =
            [[(-21, 4), (12, -1)], [(-23, -16), (-17, -22)], [(30, -11), (15, -14)], [(-30, -11), (-23, -14)]]
                [w.view as usize];
        c.blit(toy, x + tx - toy.w / 2, y + ty - toy.h);
        for n in 0..w.papers.min(9) {
            let (px, py) = (x + desk.0 - 4 + n * 5 % 3, y + desk.1 - 1 - n * 2);
            c.rect(px, py, 9, 3, WHITE);
            c.rect(px, py + 2, 9, 1, 0xFF9A927E);
        }
        match pause {
            Pause::Sip => mug(c, x + [-2, 4, 4, -11][w.view as usize], y - 17, w.shirt),
            _ => mug(c, x + mx, y + my, w.shirt),
        }
        if matches!(pause, Pause::Idea) {
            c.blit(&self.art.props.bulb, x + 8, y - 37);
        }
    }

    /// What you must know, above the head.
    fn paint_mood(&self, c: &mut Canvas, w: &Worker) {
        if !w.path.is_empty() {
            return;
        }
        let (x, y) = (w.x as i32 - 22, w.y as i32 - if w.at_desk() { 43 } else { 31 });
        let rest = if let Some(Spot::Sofa(i)) = w.spot { Some(self.plan.rest(i)) } else { None };
        // The right one of a pair has its bubble on the right, away from the other one.
        let right = matches!(rest, Some(Rest::Chat(Half::Right) | Rest::Tv(Half::Right) | Rest::Pong(Half::Right)));
        let mut bubble = |x: i32, fill: Rgb, right: bool| {
            c.pill(x - 1, y - 1, 13, 13, INK);
            c.pill(x, y, 11, 11, fill);
            c.rect(if right { x } else { x + 8 }, y + 11, 3, 2, fill);
        };
        match w.person.state {
            State::NeedsYou => {
                let right = w.view == 3;
                let x = if right { x + 34 } else { x - 6 };
                bubble(x, AMBER, right);
                c.text("!", x + 5, y + 2, INK);
            }
            State::Done { unread: true } => {
                let x = if right { x + 33 } else { x };
                bubble(x, WHITE, right);
                for (dx, dy) in [(2, 5), (3, 6), (4, 7), (5, 6), (6, 5), (7, 4), (8, 3)] {
                    c.rect(x + dx, y + dy, 1, 2, 0xFF2E9E54);
                }
            }
            State::Failed => {
                // A cloud of its own.
                let (x, y, t) = (w.x as i32, w.y as i32, self.second(0));
                for n in 0..5 {
                    let down = (t + n * 3) % 5;
                    c.rect(x - 6 + n as i32 * 3, y - 31 + down as i32 * 4, 1, 2, 0xFF7CC8EE);
                }
                c.blit(&self.art.props.cloud, x - 8, y - 41);
            }
            State::Napping(_) => {
                for n in 0..=(self.second(0) / 2 % 3) as i32 {
                    c.label("z", x + 8 - n * 4, y + 1 - n * 5, WHITE);
                }
            }
            _ => {}
        }
    }

    /// An intern at a bench, without what is in front of it.
    fn paint_bench(&self, c: &mut Canvas, f: &Float, mini: &Mini, (x, y): (i32, i32), bench: Bench) {
        // Who works looks up and down.
        let down = if bench == Bench::Works { self.beat(9.0, hash(&f.intern.id)) } else { 0 };
        let side = if let Bench::Chats(side, _) = bench { side as i32 } else { 0 };
        let art = if side == 0 { &mini.front } else { &mini.aside };
        c.part(art, (0, 0, 11, 10 - down), x - 5, y - 9 + down, side < 0);
        match bench {
            // A hand at the chin.
            Bench::Thinks => c.rect(x + 1, y - 4, 2, 3, mix(mini.skin, INK, 0.25)),
            Bench::Drinks => {
                // Below the eyes, a bit to the side, with the hand that holds it.
                c.rect(x, y - 4, 3, 3, mix(self.colour(&f.intern.account), WHITE, 0.25));
                c.rect(x, y - 4, 3, 1, 0xFF4E2F1D);
                c.rect(x + 3, y - 3, 1, 2, mix(mini.skin, INK, 0.25));
            }
            Bench::Chats(_, Some(high)) => {
                let (hand, top) = (x + side * 5, y - if high { 5 } else { 3 });
                c.rect(hand - 1, top - 1, 3, 4, INK);
                c.rect(hand, top, 1, 2, mini.skin);
            }
            _ => {}
        }
    }

    fn paint_float(&self, c: &mut Canvas, f: &Float, bench: Bench) {
        let (x, y, mini) = (f.x.round() as i32, f.y.round() as i32, &self.art.minis[&f.intern.id].1);
        if f.seated {
            self.paint_bench(c, f, mini, (x, y), bench);
            if f.intern.needs_you {
                c.pill(x + 3, y - 11, 6, 9, INK);
                c.text("!", x + 5, y - 10, AMBER);
            }
            // A laptop or a sheet of paper in front of each intern.
            if matches!(f.intern.act, Act::Web | Act::Files | Act::Clean) {
                c.rect(x - 3, y - 1, 7, 5, INK);
                c.rect(x - 2, y - 1, 5, 4, WHITE);
                c.rect(x - 1, y, 3, 1, 0xFF8890A0);
            } else {
                c.pill(x - 5, y - 1, 11, 6, INK);
                c.rect(x - 4, y, 9, 4, 0xFFA9B8C7);
                c.rect(x - 1, y + 1, 3, 2, self.colour(&f.intern.account));
            }
            return;
        }
        let (bx, by) = (x - 5, y - 21);
        match f.end {
            Some((true, t)) if t < 0.3 => {
                for i in 0..10 {
                    let a = i as f32 * 0.628;
                    let r = 4.0 + t * 45.0;
                    let (px, py) = (bx as f32 + 5.0 + a.cos() * r, by as f32 + 5.0 + a.sin() * r);
                    c.rect(px as i32, py as i32, 2, 2, [self.colour(&f.intern.account), WHITE, AMBER][i % 3]);
                }
            }
            Some((true, _)) => {}
            Some((false, t)) => {
                for i in 1..5 {
                    let back = t - i as f32 * 0.07;
                    c.dot(x + (back * 23.0).sin() as i32 * 2, y - 10 + i * 4, 0xA0FFFFFF);
                }
                c.blit(self.balloon(f), bx, by);
            }
            None if f.age < 0.5 => {
                // Inflate.
                let r = (f.age * 10.0) as i32;
                c.pill(x - r / 2 - 1, y - 11 - r, r + 2, r + 2, self.colour(&f.intern.account));
            }
            None => c.blit(self.balloon(f), bx, by),
        }
        // The intern, with legs that swing.
        let seed = hash(&f.intern.id);
        let swing = if f.end.is_some() { self.beat(0.1, seed) } else { self.beat(4.0, seed) };
        c.part(&mini.front, (0, 0, 11, 10), x - 5, y - 9, false);
        c.part(&mini.front, (0, 10, 11, 4), x - 5 + swing, y + 1, false);
        if f.end.is_some() {
            return;
        }
        if f.intern.needs_you {
            c.pill(x + 5, y - 12, 7, 11, INK);
            c.text("!", x + 8, y - 10, AMBER);
            return;
        }
        match f.intern.act {
            Act::Shell | Act::Edit | Act::Tool | Act::Write => {
                c.rect(x - 4, y - 2, 9, 5, INK);
                c.rect(x - 3, y - 1, 7, 3, 0xFF6CC0DC);
            }
            Act::Files | Act::Web | Act::Clean => {
                c.rect(x - 3, y - 2, 7, 5, INK);
                c.rect(x - 2, y - 2, 5, 4, WHITE);
                c.rect(x - 1, y - 1, 3, 1, 0xFF8890A0);
            }
            Act::Think => {
                for n in 0..=((self.second(seed) / 2) % 3) as i32 {
                    c.rect(x + 7, y - 4 - n * 3, 2, 2, WHITE);
                }
            }
            Act::Meet | Act::Wait => {}
        }
    }
}

fn mug(c: &mut Canvas, x: i32, y: i32, colour: Rgb) {
    c.rect(x, y, 6, 6, INK);
    c.rect(x + 5, y + 1, 3, 4, INK);
    c.rect(x + 1, y + 1, 4, 4, mix(colour, WHITE, 0.25));
    c.rect(x + 1, y + 1, 4, 1, 0xFF4E2F1D);
    c.rect(x + 6, y + 2, 1, 2, mix(colour, WHITE, 0.25));
}

/// What somebody does between the work.
enum Pause {
    None,
    Idea,
    Sip,
}

const CONFETTI: [Rgb; 6] = [0xFFFF5A5A, AMBER, 0xFF5BD17F, 0xFF5AA9FF, 0xFFFF7AD0, WHITE];
