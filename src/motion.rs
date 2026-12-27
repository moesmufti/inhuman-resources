//! How bodies move: the breath, a look aside, fingers on the keys, a step, a hit of the ball. All of it is
//! small and soft, and most of it is a function of the time. The eye must see that the office lives, but
//! only when it looks: so things move and then rest, and not all at the same moment.

use std::f32::consts::{PI, TAU};

/// The distance of two steps, in units: the feet stay about where they are on the floor.
pub const STRIDE: f32 = 32.0;
/// How fast people walk, in units per second.
pub const WALK: f32 = 42.0;
/// How long it takes to sit down, and to bring a hand to the head.
pub const SIT: f32 = 0.45;
pub const LIFT: f32 = 0.5;

/// What a body does at this moment. With all zeros it is exactly as its pose says.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Stir {
    /// How high the chest is, in units.
    pub breath: f32,
    /// The upper body forward, and the head to the side, as angles.
    pub lean: f32,
    pub tilt: f32,
    /// How low the head is, in units.
    pub nod: f32,
    /// How far each hand is up from where it works: the far one, or the left one, and the other.
    pub hands: [f32; 2],
    /// The mug is on its way to the mouth: from 0 to 1.
    pub sip: f32,
    /// The hand is still on its way to the place that the pose says: 1 is not yet there at all.
    pub late: f32,
    /// The same for the body. It just sat down, or it just got up.
    pub still: f32,
    /// Where in its two steps it is, from 0 to 1, and how large these are.
    pub step: f32,
    pub gait: f32,
    /// What somebody at a bench does besides its work.
    pub aside: Aside,
}

impl Stir {
    /// Somebody at its work. `types`: with the hands on the keys, and not with a sheet or a thought.
    pub fn at_work(t: f64, seed: u64, types: bool) -> Self {
        let hands = if types { keys(t, seed) } else { [0.0; 2] };
        // Who types looks at the screen. Who reads or thinks moves its head more.
        let much = if types { 0.6 } else { 1.0 };
        Self {
            breath: breath(t, seed, 7.0),
            lean: 0.030 * drift(t, 17.0, seed ^ 0xA1),
            tilt: 0.110 * much * drift(t, 8.0, seed ^ 0xB2),
            nod: 0.45 * much * drift(t, 6.0, seed ^ 0xC3).max(0.0),
            hands,
            ..Self::default()
        }
    }

    /// Somebody who has nothing to do. `drinks`: it holds a mug.
    pub fn at_rest(t: f64, seed: u64, drinks: bool) -> Self {
        let sip = if drinks { sip(t, seed) } else { 0.0 };
        Self {
            breath: breath(t, seed, 7.6),
            lean: 0.025 * drift(t, 14.0, seed ^ 0xA1) - 0.03 * sip,
            tilt: 0.120 * drift(t, 9.0, seed ^ 0xB2) - 0.10 * sip,
            nod: 0.35 * drift(t, 7.0, seed ^ 0xC3).max(0.0),
            hands: [0.0, 0.9 * drift(t, 10.0, seed ^ 0xD4).max(0.0)],
            sip,
            ..Self::default()
        }
    }

    /// Somebody who needs you: now and then the hand that is up waves a little.
    pub fn calls(t: f64, seed: u64) -> Self {
        let s = turns(t, 8.0, seed ^ 0xF6).1 * 8.0;
        let wave = 0.9 * ease(s / 0.4) * ease((2.4 - s) / 0.5) * (s * TAU * 1.15).sin();
        Self { hands: [0.0, wave], ..Self::at_rest(t, seed, false) }
    }

    /// At the piano: the hands go over the keys, and the body goes along.
    pub fn at_piano(t: f64, seed: u64) -> Self {
        let beat = (t * 0.9 % 1.0) as f32 * TAU;
        let hit = |a: f32| 0.9 * (beat * 2.0 + a).sin().max(0.0);
        Self {
            breath: breath(t, seed, 7.2),
            lean: 0.030 * ((t * 0.225 % 1.0) as f32 * TAU).sin(),
            tilt: 0.10 * drift(t, 5.0, seed),
            nod: 0.3 * hit(0.0),
            hands: [hit(0.0), hit(PI)],
            ..Self::default()
        }
    }

    /// In the racing seat: the hands and the body go with the road. `bend` is from -1 (left) to 1.
    pub fn drives(t: f64, seed: u64, bend: f32) -> Self {
        let rest = Self::at_rest(t, seed, false);
        Self { lean: 0.055 * bend, tilt: 0.10 * bend, nod: 0.0, hands: [1.3 * bend, -1.3 * bend], ..rest }
    }

    /// At a game with a ball: the feet apart, and the body goes with the bat.
    pub fn plays(t: f64, seed: u64, swing: f32) -> Self {
        let rest = Self::at_rest(t, seed, false);
        Self { lean: 0.05 + 0.045 * swing, tilt: 0.04, nod: 0.0, hands: [0.0; 2], gait: 0.34, ..rest }
    }

    /// Asleep: only a slow and deep breath.
    pub fn asleep(t: f64, seed: u64) -> Self {
        Self { breath: 1.5 * breath(t, seed, 8.4), ..Self::default() }
    }

    /// The same in steps that the eye does not see: `fine` is the number of pixels in a unit. So a
    /// picture in which nobody moves as much as that is not painted.
    pub fn round(self, fine: f32) -> Self {
        let units = |v: f32| (v * fine * 4.0).round() / (fine * 4.0);
        // The head is about 6 units from where it turns.
        let turns = |v: f32| units(v * 6.0) / 6.0;
        Self {
            breath: units(self.breath),
            // The shoulders are 14 units from the hips.
            lean: units(self.lean * 14.0) / 14.0,
            tilt: turns(self.tilt),
            nod: units(self.nod),
            hands: self.hands.map(units),
            ..self
        }
    }

    /// For the key of a picture.
    pub fn bits(&self) -> u64 {
        let Self { breath, lean, tilt, nod, hands: [a, b], sip, late, still, step, gait, aside } = *self;
        let Aside { turn, talk, thinks, drinks } = aside;
        [breath, lean, tilt, nod, a, b, sip, late, still, step, gait, turn, talk, thinks, drinks]
            .iter()
            .fold(0, |all: u64, v| (all.rotate_left(9) ^ (v + 0.0).to_bits() as u64).wrapping_mul(0x9E3779B97F4A7C15))
    }
}

/// From 0 to 1 with a soft start and a soft end.
pub fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Exactly `x % y`, for numbers that are not below 0. The one of macOS takes longer each day that the office is
/// open: here the processor does it in some steps, without a rounding.
pub fn rem(x: f64, y: f64) -> f64 {
    debug_assert!(x >= 0.0 && x / y < 9e15);
    let left = (-(x / y).trunc()).mul_add(y, x);
    // The division can go up to the next whole number.
    if left < 0.0 { left + y } else { left }
}

/// A number from -1 to 1 that is always the same for this seed and `n`.
fn dice(seed: u64, n: i64) -> f32 {
    let h = (seed ^ (n as u64).wrapping_mul(0x9E3779B97F4A7C15)).wrapping_mul(0xBF58476D1CE4E5B9);
    let h = (h ^ h >> 29).wrapping_mul(0x94D049BB133111EB);
    (h >> 40) as f32 / (1 << 23) as f32 - 1.0
}

/// The time in turns of so many seconds: the number of the turn, and how far it is. Each seed starts at
/// another moment.
fn turns(t: f64, seconds: f64, seed: u64) -> (i64, f32) {
    let at = t / seconds + (seed >> 7 & 1023) as f64 / 1024.0;
    (at.floor() as i64, at.fract() as f32)
}

/// From -1 to 1: it goes softly to another place, and stays there until the next turn.
pub fn drift(t: f64, seconds: f64, seed: u64) -> f32 {
    let (n, f) = turns(t, seconds, seed);
    // Mostly close to the middle.
    let place = |n: i64| dice(seed, n) * dice(seed, n).abs();
    let (a, b) = (place(n), place(n + 1));
    a + (b - a) * ease(f * seconds as f32 / 1.4)
}

/// The chest comes up faster than it goes down, and then it rests. That rest also keeps the office cheap:
/// of all small movements this one is painted the most.
fn breath(t: f64, seed: u64, seconds: f64) -> f32 {
    let (_, f) = turns(t, seconds + (seed >> 20 & 7) as f64 * 0.2, seed);
    0.42 * if f < 0.26 { ease(f / 0.26) } else { 1.0 - ease((f - 0.26) / 0.36) }
}

/// Two hands on the keys: some words, and then a moment to look at them.
fn keys(t: f64, seed: u64) -> [f32; 2] {
    let seconds = 7.0 + (seed >> 23 & 3) as f64;
    let (n, f) = turns(t, seconds, seed ^ 0xD4);
    let long = 0.45 + 0.2 * dice(seed, n);
    let on = ease(f * 12.0) * ease((long - f) * 12.0);
    if on == 0.0 {
        return [0.0; 2];
    }
    let t = (f * seconds as f32) * TAU;
    // Not as a machine: the speed is the same, but each touch is another one.
    let hit = |a: f32| on * 0.55 * (0.62 + 0.38 * (t * 0.43 + a * 2.0).sin()) * (t * 1.9 + a).sin().max(0.0);
    [hit(0.0), hit(PI * 1.12)]
}

/// Now and then the mug goes to the mouth.
fn sip(t: f64, seed: u64) -> f32 {
    let (_, f) = turns(t, 13.0 + (seed >> 26 & 7) as f64, seed ^ 0xE5);
    let s = f * 13.0;
    ease(s / 0.9) * ease((3.0 - s) / 1.0)
}

/// Where a foot is: how far before the body (from -1 to 1), and how high. One half of the time it is on
/// the floor and goes back with it.
pub fn foot(step: f32) -> (f32, f32) {
    let at = step.rem_euclid(1.0);
    if at < 0.5 {
        return (1.0 - 4.0 * at, 0.0);
    }
    let up = (at - 0.5) * 2.0;
    (-(PI * up).cos(), (PI * up).sin())
}

/// Where the knee is between the hip and the foot: a leg is as long as it is, and a knee only goes forward.
pub fn knee(hip: (f32, f32), foot: (f32, f32), half: f32) -> (f32, f32) {
    let (dx, dy) = (foot.0 - hip.0, foot.1 - hip.1);
    let far = dx.hypot(dy).max(0.01);
    let out = (half * half - far * far / 4.0).max(0.0).sqrt();
    (hip.0 + dx / 2.0 + dy / far * out, hip.1 + dy / 2.0 - dx / far * out)
}

// ── The benches of a large team ─────────────────────────────────

/// In each row two neighbours can have a chat, one time in so many seconds.
const ROUND: f64 = 22.0;
/// How long that chat is, and how long one of them has the word.
const CHAT: f32 = 12.0;
const WORD: f32 = 4.0;

/// What an intern at a bench does now. It means nothing: it is only life.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bench {
    Works,
    /// The head rests on a hand.
    Thinks,
    Drinks,
    /// It looks at who sits on this side: -1 left, 1 right. Who talks has a hand up: low or high.
    Chats(f32, Option<bool>),
}

impl Bench {
    /// Somebody that nobody talks to. `thinks`: that is its work.
    pub fn alone(t: f64, seed: u64, thinks: bool) -> Self {
        let (n, _) = turns(t, 11.0, seed ^ 0x17);
        if dice(seed ^ 0x17, n) < if thinks { 0.4 } else { -0.85 } { Self::Thinks } else { Self::Works }
    }

    /// The chat in a row of so many people: the place of the left one, and what the two do.
    pub fn chat(t: f64, seed: u64, people: usize) -> Option<(usize, [Self; 2])> {
        let (n, f) = turns(t, ROUND, seed);
        // When it is the last one, nobody talks.
        let left = ((dice(seed, n) + 1.0) / 2.0 * people as f32) as usize;
        let s = f * ROUND as f32;
        if left + 1 >= people || s >= CHAT {
            return None;
        }
        let word = s % WORD;
        let hand = (0.6..3.2).contains(&word).then_some(word % 1.6 >= 0.8);
        let first = ((s / WORD) as i64 + (dice(!seed, n) > 0.0) as i64) % 2 == 0;
        Some((left, [Self::Chats(1.0, hand.filter(|_| first)), Self::Chats(-1.0, hand.filter(|_| !first))]))
    }
}

/// How far a body is with that. With all zeros it only works.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Aside {
    /// The head to who sits on the left (-1) or on the right (1).
    pub turn: f32,
    /// The hand of who talks, from 0 to 1.
    pub talk: f32,
    /// The hand at the head, and the mug at the mouth.
    pub thinks: f32,
    pub drinks: f32,
}

impl Aside {
    /// One step of `dt` seconds to what it does now.
    pub fn go(self, to: Bench, dt: f32) -> Self {
        let near = |v: f32, to: f32, seconds: f32| {
            let step = dt / seconds;
            if (to - v).abs() <= step { to } else { v + step * (to - v).signum() }
        };
        let (turn, hand) = if let Bench::Chats(side, hand) = to { (side, hand) } else { (0.0, None) };
        Self {
            turn: near(self.turn, turn, 0.6),
            talk: near(self.talk, hand.map_or(0.0, |high| if high { 1.0 } else { 0.6 }), 0.9),
            thinks: near(self.thinks, (to == Bench::Thinks) as i32 as f32, 0.7),
            drinks: near(self.drinks, (to == Bench::Drinks) as i32 as f32, 0.9),
        }
    }
}

// ── Ping-pong ───────────────────────────────────────────────────

/// So many hits, and then somebody has the ball in its hand for a moment.
const HITS: i64 = 8;
const PAUSE: f64 = 6.0;

/// A game: when it is, and who hits. `cross` is the time from one bat to the other.
#[derive(Clone, Copy)]
pub struct Game {
    /// Seconds since the first hit.
    t: f32,
    cross: f32,
}

impl Game {
    pub fn at(t: f64, cross: f32, seed: u64) -> Self {
        let long = HITS as f64 * cross as f64 + PAUSE;
        // The game starts with the pause.
        let t = (t + (seed % 5) as f64 * 2.3).rem_euclid(long) - PAUSE;
        Self { t: t as f32, cross }
    }

    /// Does the ball fly?
    pub fn on(&self) -> bool {
        self.t >= 0.0
    }

    /// Does the ball move, also from the hand to the bat and back?
    pub fn busy(&self) -> bool {
        self.held() < 1.0
    }

    /// How much the ball is in the hand between two games: 0 is at the bat.
    pub fn held(&self) -> f32 {
        if self.on() {
            return 0.0;
        }
        ease((self.t + PAUSE as f32) / 0.5).min(ease(-self.t / 0.6))
    }

    /// How far the ball is from the first bat to the second one, and how far this flight is.
    pub fn ball(&self) -> (f32, f32) {
        if !self.on() {
            return (0.0, 0.0);
        }
        let (n, f) = ((self.t / self.cross) as i64, (self.t / self.cross).fract());
        (if n % 2 == 0 { f } else { 1.0 - f }, f)
    }

    /// The bat of one of the two, or of who plays alone: -1 is back, 0 is ready, and it hits on its way to 1.
    pub fn swing(&self, side: Option<i64>) -> f32 {
        let every = if side.is_some() { 2 } else { 1 };
        let near = |n: i64| {
            let n = n * every + side.unwrap_or(0);
            // The last ball is not hit: the first one catches it.
            (0..HITS).contains(&n).then_some(self.t - n as f32 * self.cross)
        };
        let n = (self.t / self.cross / every as f32).floor() as i64;
        (n - 1..=n + 1).filter_map(near).map(stroke).sum()
    }
}

/// The bat, so many seconds after the ball touched it.
fn stroke(d: f32) -> f32 {
    match d {
        ..-0.55 => 0.0,
        ..-0.16 => -ease((d + 0.55) / 0.39),
        ..0.14 => 2.0 * ease((d + 0.16) / 0.30) - 1.0,
        _ => 1.0 - ease((d - 0.14) / 0.6),
    }
}

/// The height of something that is thrown from `a` to `b`, `top` above the straight line.
pub fn arc(a: f32, b: f32, top: f32, f: f32) -> f32 {
    a + (b - a) * f + 4.0 * top * f * (1.0 - f)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that moves goes in small steps: nothing jumps between two pictures.
    #[test]
    fn nothing_jumps() {
        let step = 1.0 / 30.0;
        for seed in (0..40).map(|n| crate::draw::hash(&n.to_string())) {
            let all = |t: f64| {
                let (a, b) = (Stir::at_work(t, seed, true), Stir::at_rest(t, seed, true));
                [a.breath, a.lean, a.tilt, a.nod, a.hands[0], a.hands[1], b.breath, b.lean, b.tilt, b.nod, b.sip]
            };
            for n in 0..3000 {
                let (before, after) = (all(n as f64 * step), all((n + 1) as f64 * step));
                for (a, b) in before.iter().zip(after) {
                    assert!((a - b).abs() < 0.25, "{before:?} {after:?}");
                }
            }
        }
    }

    #[test]
    fn a_chat_has_two_people_and_goes_softly() {
        let (mut chats, mut seen) = (0, [0; 4]);
        for seed in (0..20).map(|n| crate::draw::hash(&n.to_string())) {
            let mut two = [Aside::default(); 2];
            for n in 0..3000 {
                let chat = Bench::chat(n as f64 / 10.0, seed, 5);
                if let Some((left, [Bench::Chats(a, one), Bench::Chats(b, other)])) = chat {
                    assert!((a, b) == (1.0, -1.0) && (one.is_none() || other.is_none()), "one of them talks");
                    seen[left] += 1;
                    chats += 1;
                }
                let goals = chat.map_or([Bench::alone(n as f64 / 10.0, seed, true); 2], |c| c.1);
                for (body, goal) in two.iter_mut().zip(goals) {
                    let new = body.go(goal, 0.1);
                    for (a, b) in [(body.turn, new.turn), (body.talk, new.talk), (body.thinks, new.thinks)] {
                        assert!((a - b).abs() < 0.2, "{body:?} {new:?}");
                    }
                    *body = new;
                }
            }
        }
        assert!((0.3..0.6).contains(&(chats as f32 / 60000.0)) && seen.iter().all(|n| *n > 0), "{chats} {seen:?}");
        assert!((0..300).all(|n| Bench::chat(n as f64, 7, 1).is_none()), "nobody talks alone");
    }

    #[test]
    fn a_rest_is_exact() {
        for n in 0..200_000_u64 {
            let h = crate::draw::hash(&n.to_string());
            let y = [TAU as f64, std::f64::consts::TAU, 0.1, 39.7, 1052.0][n as usize % 5];
            // Also just below, on and just above a multiple.
            let whole = (h >> 44) as f64 * y;
            for x in [(h >> 16) as f64, (h >> 20) as f64 / 1e4, whole, whole.next_down().max(0.0), whole.next_up()] {
                assert_eq!(rem(x, y).to_bits(), (x % y).to_bits(), "{x} % {y}");
            }
        }
    }

    #[test]
    fn a_foot_stays_on_the_floor_and_a_leg_keeps_its_length() {
        for n in 0..100 {
            let (a, b) = (foot(n as f32 / 100.0), foot((n + 1) as f32 / 100.0));
            assert!((a.0 - b.0).abs() < 0.08 && (a.1 - b.1).abs() < 0.08, "{a:?} {b:?}");
            let (hip, end) = ((0.0, -16.6), (a.0 * 7.0, -1.9 - a.1 * 2.4));
            let mid = knee(hip, end, 7.8);
            for (x, y) in [hip, end] {
                assert!((mid.0 - x).hypot(mid.1 - y) < 8.6);
            }
            assert!(mid.0 >= end.0 / 2.0 - 0.01, "a knee does not go back");
        }
    }

    #[test]
    fn the_ball_is_at_the_bat_that_hits() {
        for n in 0..HITS {
            let game = Game { t: n as f32 * 1.3 + 0.001, cross: 1.3 };
            let (at, _) = game.ball();
            assert!((at - (n % 2) as f32).abs() < 0.01);
            let bats = [game.swing(Some(0)), game.swing(Some(1))];
            assert!(bats[(n % 2) as usize].abs() < 0.3 && bats[1 - (n % 2) as usize] < 0.3, "{bats:?}");
        }
        // Around all of the game no bat and no ball jumps.
        let long = HITS as f64 * 1.3 + PAUSE;
        let all = |t: f64| {
            let g = Game::at(t, 1.3, 0);
            [g.ball().0, g.swing(Some(0)), g.swing(Some(1))]
        };
        for n in 0..(long * 60.0) as i64 {
            let (a, b) = (all(n as f64 / 30.0), all((n + 1) as f64 / 30.0));
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.45), "{n}: {a:?} {b:?}");
        }
    }
}
