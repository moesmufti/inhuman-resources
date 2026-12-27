//! The people: grown-up figures without faces. Everything is around the middle between their feet, in
//! units; a standing person is 36 high.

use std::f32::consts::TAU;

use crate::draw::{Paint, Pen, Rgb, Shape, alpha, hi, lo, mix, tone};
use crate::motion::{Aside, Stir, ease, foot, knee};

const HAIR: [Rgb; 8] = [0xFF3B2A24, 0xFF59402F, 0xFF8A6242, 0xFFA5834F, 0xFF22252E, 0xFF7A4030, 0xFFA5A39E, 0xFF2C2A33];
const SKIN: [Rgb; 5] = [0xFFDDAE90, 0xFFC68F6E, 0xFF9C6A4D, 0xFF6B4635, 0xFFE6BFA6];
const LEGS: [Rgb; 5] = [0xFF2F3A4C, 0xFF3A3A40, 0xFF54493F, 0xFF262C38, 0xFF45525C];

/// How one employee looks.
#[derive(Clone)]
pub struct Look {
    pub skin: Rgb,
    pub hair: Rgb,
    style: usize,
    pub shirt: Rgb,
    legs: Rgb,
    beard: bool,
    glasses: bool,
    /// 0 a round neck, 1 a collar, 2 a cardigan.
    top: u64,
    /// How it moves at this moment.
    pub stir: Stir,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Arm {
    Down,
    /// "Can you come?"
    Call,
    Mug,
    /// The result, with a check on it.
    Result,
    /// The same on the flag of a mission.
    Flag,
    /// One hand up, with the lines of the interns in it.
    Hold,
    Tablet,
    /// The head rests on it.
    Head,
    /// The bat is back (-1), ready (0) or forward (1).
    Bat(f32),
    /// Seen from behind: both hands far apart on the keys of a piano.
    Piano,
    Keys,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Pose {
    /// The view: 0 front, 1 back, 2 side.
    Stand(i32),
    /// At a desk.
    Desk(i32),
    /// The same (0 front, 1 back), and it looks to the side.
    Aside(i32),
    /// On a sofa, seen from the front.
    Sofa,
    /// In a low armchair, seen from the side.
    Chair,
    /// Asleep in that chair.
    Nap,
    /// On something without a back, seen from behind. How high the seat is.
    Stool(f32),
}

impl Look {
    pub fn new(seed: u64, shirt: Rgb) -> Self {
        let pick = |shift: u32, n: usize| (seed >> shift) as usize % n;
        let style = pick(3, 8);
        Self {
            skin: SKIN[pick(16, SKIN.len())],
            // Dark skin goes with dark or grey hair.
            hair: match (pick(16, SKIN.len()), pick(8, HAIR.len())) {
                (2 | 3, n) => [HAIR[0], HAIR[4], HAIR[7], HAIR[6]][n % 4],
                (_, n) => HAIR[n],
            },
            style,
            shirt: tone(shirt),
            legs: LEGS[pick(24, LEGS.len())],
            beard: style < 3 && pick(32, 2) == 0,
            glasses: pick(36, 4) == 0,
            top: seed >> 44 & 3,
            stir: Stir::default(),
        }
    }

    pub fn paint(&self, p: &mut Pen, pose: Pose, arm: Arm) {
        match pose {
            Pose::Stand(0) => self.front(p, arm),
            Pose::Stand(1) => self.back(p),
            Pose::Stand(_) => self.side(p, arm),
            Pose::Desk(0) => self.bust(p, arm, 0),
            Pose::Desk(1) => self.seen_from_behind(p, 0.0, if arm == Arm::Hold { arm } else { Arm::Keys }, 1),
            Pose::Aside(0) => self.bust(p, arm, 2),
            Pose::Aside(_) => self.seen_from_behind(p, 0.0, Arm::Keys, 2),
            Pose::Desk(_) => self.at_table(p, arm),
            Pose::Sofa => self.on_sofa(p, arm),
            Pose::Chair => self.in_chair(p, arm),
            Pose::Nap => self.asleep(p),
            Pose::Stool(up) => self.seen_from_behind(p, up, arm, 1),
        }
    }

    // ── How it moves ────────────────────────────────────────────

    /// The body above the hips: it breathes, and it leans.
    fn upper<'p>(&self, p: &'p mut Pen) -> Pen<'p> {
        p.turn((0.0, -16.0), self.stir.lean).taller(-15.0, 1.0 + self.stir.breath / 16.0)
    }

    /// How much lower it is while it stands or walks: it just got up, and each step goes down and up.
    fn low(&self) -> f32 {
        5.0 * self.stir.still + 0.55 * self.stir.gait * (2.0 * TAU * self.stir.step).cos()
    }

    /// How far the arm at the side of the first foot is forward (the other one is back), from -1 to 1.
    fn arms(&self) -> f32 {
        -self.stir.gait * (TAU * self.stir.step).cos()
    }

    /// One of its two feet while it walks: how far forward, and how high.
    fn foot(&self, other: bool) -> (f32, f32) {
        let (ahead, up) = foot(self.stir.step + if other { 0.5 } else { 0.0 });
        (ahead * self.stir.gait, up * self.stir.gait)
    }

    /// The elbow and the hand on their way from where they work to the place of the pose.
    fn comes(&self, from: [(f32, f32); 2], to: [(f32, f32); 2]) -> [(f32, f32); 2] {
        between(to, from, self.stir.late)
    }

    /// The elbow and the hand with a mug: here, or at the mouth.
    fn sips(&self, arm: Arm, here: [(f32, f32); 2], mouth: [(f32, f32); 2]) -> [(f32, f32); 2] {
        between(here, mouth, if arm == Arm::Mug { self.stir.sip } else { 0.0 })
    }

    // ── Parts ───────────────────────────────────────────────────

    fn cloth(&self) -> Paint {
        Paint::Down(-30.0, hi(self.shirt, 0.16), -13.0, lo(self.shirt, 0.30))
    }

    fn sleeve(&self, dark: f32) -> Paint {
        Paint::Down(-29.0, lo(hi(self.shirt, 0.12), dark), -14.0, lo(self.shirt, 0.22 + dark))
    }

    fn hand(&self, p: &mut Pen, x: f32, y: f32) {
        p.fill(Shape::disc(x, y, 1.05, 1.15), self.skin);
    }

    fn shoe(&self, p: &mut Pen, x: f32, y: f32, long: f32) {
        p.fill(
            Shape::corners(x - 1.2, y - 1.6, long, 1.8, [0.8, 1.2, 0.3, 0.3]),
            Paint::Down(y - 1.6, 0xFF3A3532, y, 0xFF1D1C20),
        );
    }

    /// Chest and shoulders from the neck to the hips, from the front or from behind.
    fn trunk(&self, p: &mut Pen, front: bool) {
        let half = [(1.4, -30.2), (4.0, -29.0), (5.3, -27.2), (5.0, -23.0), (4.1, -19.0), (4.2, -15.6), (2.0, -15.1)];
        let mut all = half.to_vec();
        all.extend(half.iter().rev().map(|(x, y)| (-x, *y)));
        p.fill(Shape::blob(&all), self.cloth());
        // The side away from the light.
        p.fill(
            Shape::blob(&[
                (5.2, -27.0),
                (4.9, -23.0),
                (4.0, -19.0),
                (4.1, -15.6),
                (2.4, -15.4),
                (2.9, -20.0),
                (3.6, -25.0),
            ]),
            alpha(0xFF10182A, 0.16),
        );
        // The lamp above, on the shoulders.
        for (side, much) in [(-1.0, 0.50), (1.0, 0.28)] {
            let edge = [(side * 5.0, -27.3), (side * 4.0, -28.5), (side * 1.9, -29.8)];
            p.fill(Shape::curve(&edge, 0.55), alpha(hi(self.shirt, 0.62), much));
        }
        if front {
            p.fill(Shape::blob(&[(-1.6, -30.3), (0.0, -28.4), (1.6, -30.3), (0.0, -31.0)]), lo(self.skin, 0.12));
            match self.top {
                1 => {
                    for side in [-1.0, 1.0] {
                        let flap = [(side * 1.5, -30.8), (side * 2.5, -29.6), (side * 0.9, -27.9), (0.0, -28.7)];
                        p.fill(Shape::poly(&flap), hi(self.shirt, 0.32));
                    }
                    p.fill(Shape::line(&[(0.0, -28.0), (0.0, -15.6)], 0.3), alpha(0xFF10182A, 0.28));
                }
                2 => {
                    let under = [(-1.5, -30.4), (1.5, -30.4), (0.8, -24.0), (0.6, -15.3), (-0.6, -15.3), (-0.8, -24.0)];
                    p.fill(Shape::poly(&under), 0xFFC4BFB4);
                    p.fill(Shape::blob(&[(-1.4, -30.6), (0.0, -28.8), (1.4, -30.6)]), lo(self.skin, 0.12));
                }
                _ => {}
            }
        }
    }

    /// `(x, y)` is the middle of the head: 0 front, 1 back, 2 side.
    pub fn head(&self, p: &mut Pen, (x, y): (f32, f32), view: i32) {
        let p = &mut p.turn((x, y + 3.4), self.stir.tilt);
        let p = &mut p.shift(x, y + self.stir.nod);
        let (skin, hair) = (self.skin, self.hair);
        let locks = Paint::Down(-4.2, hi(hair, 0.16), 3.0, lo(hair, 0.18));
        let shine = alpha(hi(hair, 0.55), 0.42);
        // What hangs behind the neck.
        match (self.style, view) {
            (4, 0) => p.fill(
                Shape::blob(&[(-2.9, -2.0), (2.9, -2.0), (3.5, 2.0), (3.1, 6.2), (-3.1, 6.2), (-3.5, 2.0)]),
                lo(hair, 0.2),
            ),
            (3, 0) => p.fill(
                Shape::blob(&[(-2.9, -2.0), (2.9, -2.0), (3.3, 2.6), (1.6, 3.4), (-1.6, 3.4), (-3.3, 2.6)]),
                lo(hair, 0.2),
            ),
            _ => {}
        }
        p.fill(
            Shape::limb(&[(-0.2, 1.4, 2.3), (-0.3, 4.4, 2.5)]),
            Paint::Down(1.6, lo(skin, 0.34), 4.4, lo(skin, 0.14)),
        );
        match view {
            0 => {
                let half = [(1.7, -2.4), (2.2, -0.4), (1.9, 1.5), (0.8, 2.9)];
                let mut all = vec![(0.0, -2.9)];
                all.extend(half);
                all.extend(half.iter().rev().map(|(x, y)| (-x, *y)));
                p.fill(Shape::disc(-2.25, 0.1, 0.5, 0.8).and(Shape::disc(2.25, 0.1, 0.5, 0.8)), lo(skin, 0.14));
                p.fill(Shape::blob(&all), Paint::Down(-2.6, hi(skin, 0.10), 3.0, lo(skin, 0.10)));
                p.fill(
                    Shape::blob(&[(2.1, -1.0), (1.9, 1.5), (0.8, 2.8), (0.7, 1.6), (1.2, 0.0)]),
                    alpha(lo(skin, 0.5), 0.35),
                );
                if self.beard {
                    p.fill(
                        Shape::blob(&[
                            (-2.2, -0.2),
                            (-1.5, 1.0),
                            (0.0, 0.8),
                            (1.5, 1.0),
                            (2.2, -0.2),
                            (1.9, 2.1),
                            (0.7, 3.5),
                            (-0.7, 3.5),
                            (-1.9, 2.1),
                        ]),
                        lo(hair, 0.1),
                    );
                }
                if self.glasses {
                    for side in [-1.05, 1.05] {
                        p.fill(Shape::round(side - 0.85, -0.7, 1.7, 1.3, 0.5), 0xFF23262E);
                        p.fill(Shape::round(side - 0.55, -0.45, 1.1, 0.8, 0.3), mix(skin, 0xFFB9CAD2, 0.45));
                    }
                }
                let cap: &[(f32, f32)] = match self.style {
                    // A parting.
                    0 => &[
                        (-2.5, 0.2),
                        (-2.9, -1.6),
                        (-1.9, -3.5),
                        (0.3, -4.1),
                        (2.3, -3.3),
                        (2.9, -1.4),
                        (2.4, 0.2),
                        (2.0, -1.3),
                        (0.6, -2.3),
                        (-1.0, -1.7),
                        (-2.0, -1.0),
                    ],
                    // Short.
                    1 => &[
                        (-2.4, -0.5),
                        (-2.6, -2.2),
                        (-1.5, -3.7),
                        (0.0, -3.9),
                        (1.5, -3.7),
                        (2.6, -2.2),
                        (2.4, -0.5),
                        (1.9, -1.8),
                        (0.0, -2.3),
                        (-1.9, -1.8),
                    ],
                    // Back from the forehead.
                    2 => &[
                        (-2.5, 0.2),
                        (-2.8, -1.8),
                        (-1.6, -4.1),
                        (1.0, -4.5),
                        (2.8, -3.0),
                        (2.4, 0.2),
                        (2.0, -1.6),
                        (0.4, -2.7),
                        (-1.6, -2.1),
                    ],
                    // A bob with a fringe.
                    3 => &[
                        (-3.2, 2.6),
                        (-3.2, -1.4),
                        (-1.9, -3.7),
                        (0.0, -4.2),
                        (1.9, -3.7),
                        (3.2, -1.4),
                        (3.2, 2.6),
                        (2.3, 2.7),
                        (2.1, -0.5),
                        (0.0, -1.0),
                        (-2.1, -0.5),
                        (-2.3, 2.7),
                    ],
                    // Long, over the shoulders.
                    4 => &[
                        (-3.3, 5.6),
                        (-3.3, -0.8),
                        (-2.2, -3.6),
                        (0.0, -4.2),
                        (2.2, -3.6),
                        (3.3, -0.8),
                        (3.3, 5.6),
                        (2.3, 4.6),
                        (2.2, 0.2),
                        (1.4, -1.9),
                        (-0.4, -2.9),
                        (-1.7, -1.4),
                        (-2.2, 0.8),
                        (-2.3, 4.6),
                    ],
                    // Up in a knot, and short curls.
                    _ => &[
                        (-2.5, 0.0),
                        (-2.7, -1.8),
                        (-1.7, -3.5),
                        (0.0, -3.9),
                        (1.7, -3.5),
                        (2.7, -1.8),
                        (2.5, 0.0),
                        (1.9, -1.7),
                        (0.0, -2.5),
                        (-1.9, -1.7),
                    ],
                };
                match self.style {
                    5 | 6 => p.fill(Shape::disc(0.3, -4.5, 1.7, 1.5), locks),
                    7 => {
                        let curls = [
                            (-2.5, -1.0, 1.6),
                            (-2.2, -2.9, 1.8),
                            (-0.6, -3.9, 1.9),
                            (1.2, -3.8, 1.9),
                            (2.5, -2.6, 1.8),
                            (2.6, -0.8, 1.5),
                        ];
                        let all =
                            curls.iter().fold(Shape::default(), |s, (x, y, r)| s.and(Shape::disc(*x, *y, *r, *r)));
                        p.fill(all, locks);
                    }
                    _ => {}
                }
                p.fill(Shape::blob(cap), locks);
                p.fill(Shape::curve(&[(-2.0, -2.3), (-1.0, -3.2), (0.4, -3.5)], 0.55), shine);
            }
            1 => {
                let shape: &[(f32, f32)] = match self.style {
                    3 => &[
                        (-3.2, 2.8),
                        (-3.2, -1.2),
                        (-1.9, -3.6),
                        (0.0, -4.1),
                        (1.9, -3.6),
                        (3.2, -1.2),
                        (3.2, 2.8),
                        (0.0, 3.3),
                    ],
                    4 => &[
                        (-3.3, 6.0),
                        (-3.3, -0.8),
                        (-2.1, -3.5),
                        (0.0, -4.1),
                        (2.1, -3.5),
                        (3.3, -0.8),
                        (3.3, 6.0),
                        (0.0, 7.4),
                    ],
                    7 => &[
                        (-3.7, 0.4),
                        (-3.6, -2.6),
                        (-1.9, -4.9),
                        (0.0, -5.4),
                        (1.9, -4.9),
                        (3.6, -2.6),
                        (3.7, 0.4),
                        (2.0, 2.5),
                        (-2.0, 2.5),
                    ],
                    _ => &[
                        (-2.4, 1.0),
                        (-2.7, -1.4),
                        (-1.7, -3.6),
                        (0.0, -4.0),
                        (1.7, -3.6),
                        (2.7, -1.4),
                        (2.4, 1.0),
                        (1.2, 2.5),
                        (-1.2, 2.5),
                    ],
                };
                p.fill(Shape::disc(-2.4, 0.2, 0.5, 0.8).and(Shape::disc(2.4, 0.2, 0.5, 0.8)), lo(skin, 0.14));
                if matches!(self.style, 5 | 6) {
                    p.fill(Shape::disc(0.0, -4.4, 1.9, 1.6), locks);
                }
                p.fill(Shape::blob(shape), locks);
                p.fill(Shape::curve(&[(-1.9, -1.7), (-1.2, -2.9), (0.3, -3.3)], 0.6), shine);
            }
            _ => {
                let face = [
                    (-0.6, -2.9),
                    (1.4, -2.7),
                    (2.1, -1.3),
                    (2.15, -0.5),
                    (2.85, 0.5),
                    (2.2, 0.9),
                    (2.2, 1.7),
                    (1.5, 2.8),
                    (0.2, 2.5),
                    (-1.0, 1.6),
                    (-1.5, -0.5),
                ];
                p.fill(Shape::blob(&face), Paint::Down(-2.6, hi(skin, 0.12), 3.0, lo(skin, 0.14)));
                if self.beard {
                    p.fill(
                        Shape::blob(&[
                            (-0.6, 0.2),
                            (0.5, 1.0),
                            (2.2, 1.2),
                            (2.2, 2.2),
                            (1.5, 3.4),
                            (0.1, 2.8),
                            (-0.9, 1.6),
                        ]),
                        lo(hair, 0.1),
                    );
                }
                if self.glasses {
                    p.fill(Shape::line(&[(-0.4, -0.5), (1.9, -0.5)], 0.32), 0xFF23262E);
                    p.fill(Shape::round(1.0, -0.8, 1.2, 1.3, 0.4), 0xFF23262E);
                }
                match self.style {
                    3 => p.fill(
                        Shape::blob(&[
                            (1.8, -1.0),
                            (1.6, -3.2),
                            (-0.3, -4.1),
                            (-2.5, -3.3),
                            (-3.3, -0.8),
                            (-3.1, 2.4),
                            (-1.4, 3.1),
                            (0.6, 2.7),
                            (0.7, 0.2),
                            (0.9, -1.0),
                        ]),
                        locks,
                    ),
                    4 => p.fill(
                        Shape::blob(&[
                            (1.7, -1.8),
                            (1.4, -3.4),
                            (-0.3, -4.1),
                            (-2.5, -3.2),
                            (-3.3, -0.8),
                            (-3.6, 3.0),
                            (-4.1, 6.6),
                            (-1.9, 6.0),
                            (-0.4, 2.2),
                            (0.1, -0.4),
                            (0.7, -1.6),
                        ]),
                        locks,
                    ),
                    7 => {
                        let curls = [
                            (1.0, -3.4, 1.7),
                            (-0.6, -4.1, 1.9),
                            (-2.4, -3.2, 2.0),
                            (-3.0, -1.4, 1.8),
                            (-2.4, 0.4, 1.6),
                            (-0.9, -2.0, 1.6),
                        ];
                        p.fill(
                            curls.iter().fold(Shape::default(), |s, (x, y, r)| s.and(Shape::disc(*x, *y, *r, *r))),
                            locks,
                        );
                    }
                    n => {
                        if n >= 5 {
                            p.fill(Shape::disc(-2.6, -3.3, 1.7, 1.6), locks);
                        }
                        let cap = [
                            (1.9, -1.9),
                            (1.6, -3.4),
                            (-0.3, -4.0),
                            (-2.3, -3.2),
                            (-3.0, -1.0),
                            (-2.6, 1.0),
                            (-1.5, 1.9),
                            (-1.0, 0.6),
                            (-0.6, -0.9),
                            (0.6, -1.7),
                        ];
                        p.fill(Shape::blob(&cap), locks);
                        p.fill(Shape::disc(-0.75, 0.3, 0.5, 0.75), lo(skin, 0.12));
                    }
                }
                p.fill(Shape::curve(&[(-2.2, -2.0), (-1.4, -2.9), (0.0, -3.4)], 0.55), shine);
            }
        }
    }

    /// Without weight, from the side: the legs trail, and the head looks where it goes.
    pub fn flies(&self, p: &mut Pen, arm: Arm) {
        for (knee, foot, dark) in [((2.4, -10.0), (-1.2, -4.2), 0.25), ((-0.8, -9.0), (-5.8, -4.2), 0.0)] {
            let p = &mut p.turn(foot, 0.5);
            self.shoe(p, foot.0, foot.1 + 1.6, 4.0);
            let p = &mut p.turn(foot, -0.5);
            p.fill(
                Shape::limb(&[(0.0, -16.6, 5.0), (knee.0, knee.1, 3.8), (foot.0, foot.1, 2.7)]),
                Paint::Down(-17.0, lo(self.legs, dark), 0.0, lo(self.legs, 0.3 + dark)),
            );
        }
        let far = [(0.6, -27.0, 2.9), (4.4, -22.4, 2.4), (8.4, -23.0, 1.9)];
        self.hand(p, 9.2, -23.2);
        p.fill(Shape::limb(&far), self.sleeve(0.3));
        self.torso(p);
        self.head(&mut p.turn((0.2, -30.0), -0.62), (0.7, -32.8), 2);
        self.reach(p, (0.2, -27.0), (4.6, -26.0), (7.4, -31.0), arm);
    }

    // ── Poses ───────────────────────────────────────────────────

    /// The legs from the front (`way` is 1) or from behind (-1): the foot that is forward is closer to you, or
    /// farther away. Gives how far the hips are to the side, above the foot that carries it.
    fn legs(&self, p: &mut Pen, way: f32) -> f32 {
        let (low, sway) = (self.low(), 0.55 * self.stir.gait * (TAU * self.stir.step).sin());
        for side in [-1.0, 1.0] {
            let (ahead, up) = self.foot(side < 0.0);
            let down = way * ahead * 0.9 - up * 1.8;
            let leg = [
                (side * 2.0 + sway, -16.6 + low, 4.5),
                (side * 2.0 + sway * 0.6, -9.0 + low * 0.5 - up * 1.4, 3.4),
                (side * 2.1, -1.8 + down, 2.6),
            ];
            self.shoe(p, side * 2.1, down, 2.4);
            let light = if way > 0.0 { 0.08 } else { 0.04 };
            p.fill(Shape::limb(&leg), Paint::Down(-17.0, hi(self.legs, light), 0.0, lo(self.legs, 0.35)));
        }
        sway
    }

    /// An arm that hangs, from the front or from behind: the elbow, and the end of the sleeve.
    fn hangs(&self, side: f32) -> [(f32, f32); 2] {
        let forward = (self.arms() * side).max(0.0);
        [(side * 5.7, -21.6 - forward * 0.5), (side * (5.4 - forward * 1.1), -16.4 - forward * 1.8)]
    }

    fn front(&self, p: &mut Pen, arm: Arm) {
        let sway = self.legs(p, 1.0);
        let p = &mut p.shift(sway, self.low());
        let p = &mut self.upper(p);
        let [elbow, end] = self.hangs(-1.0);
        p.fill(Shape::limb(&[(-4.4, -27.4, 3.2), (elbow.0, elbow.1, 2.6), (end.0, end.1, 2.1)]), self.sleeve(0.0));
        self.hand(p, end.0, end.1 + 1.2);
        self.trunk(p, true);
        self.head(p, (0.0, -32.9), 0);
        let rest = self.hangs(1.0);
        if arm != Arm::Call {
            let [elbow, end] = rest;
            p.fill(Shape::limb(&[(4.4, -27.4, 3.2), (elbow.0, elbow.1, 2.6), (end.0, end.1, 2.1)]), self.sleeve(0.12));
            return self.hand(p, end.0, end.1 + 1.2);
        }
        let [elbow, end] = self.comes(rest, [(8.1, -31.8), (7.3 + self.stir.hands[1], -38.3)]);
        let hand = (end.0 + (end.0 - elbow.0) * 0.12, end.1 - 1.1 + 2.2 * self.stir.late);
        self.hand(p, hand.0, hand.1);
        if self.stir.late < 0.4 {
            let fingers = Shape::line(&[(hand.0 + 0.1, hand.1 - 0.2), (hand.0 + 0.6, hand.1 - 1.8)], 0.75)
                .and(Shape::line(&[(hand.0 - 0.2, hand.1 - 0.2), (hand.0 - 0.3, hand.1 - 2.0)], 0.75));
            p.fill(fingers, self.skin);
        }
        p.fill(Shape::limb(&[(4.3, -27.5, 3.3), (elbow.0, elbow.1, 2.6), (end.0, end.1, 2.0)]), self.sleeve(0.0));
    }

    fn back(&self, p: &mut Pen) {
        let sway = self.legs(p, -1.0);
        let p = &mut p.shift(sway, self.low());
        let p = &mut self.upper(p);
        for side in [-1.0, 1.0] {
            let [elbow, end] = self.hangs(side);
            let end = (end.0 - side * 0.2, end.1);
            p.fill(
                Shape::limb(&[(side * 4.4, -27.4, 3.2), (elbow.0, elbow.1, 2.6), (end.0, end.1, 2.1)]),
                self.sleeve(0.06),
            );
            self.hand(p, end.0, end.1 + 1.2);
        }
        self.trunk(p, false);
        self.head(p, (0.0, -32.9), 1);
    }

    fn side(&self, p: &mut Pen, arm: Arm) {
        let low = self.low();
        for (other, dark) in [(true, 0.25), (false, 0.0)] {
            let (ahead, up) = self.foot(other);
            let (hip, end) = ((0.0, -16.6 + low), (ahead * 7.0, -1.9 - up * 2.2));
            // The heel comes up first, and it also comes down first.
            let pitch = -0.5 * up * ahead - 0.14 * (ahead - 0.6).max(0.0);
            self.shoe(&mut p.turn(end, pitch), end.0, end.1 + 1.9, 4.2);
            let mid = knee(hip, end, 7.35);
            p.fill(
                Shape::limb(&[(hip.0, hip.1, 5.0), (mid.0 + 0.2, mid.1, 3.7), (end.0, end.1, 2.6)]),
                Paint::Down(-17.0, lo(self.legs, dark), 0.0, lo(self.legs, 0.3 + dark)),
            );
        }
        let p = &mut p.shift(0.0, low);
        let p = &mut self.upper(p);
        // An arm that swings: the elbow bends when it comes forward.
        let swings = |x: f32, s: f32| {
            let bend = s.max(0.0);
            [(x - 0.4 + s * 2.3, -21.5 + s * s * 0.3), (x + 0.8 + s * 4.4 + bend, -16.5 - bend * 2.0 - s * s * 0.4)]
        };
        let arms = self.arms();
        let [elbow, end] = match arm {
            Arm::Bat(_) => [(3.0, -22.6), (5.6, -21.0)],
            _ => swings(1.0, -arms),
        };
        p.fill(Shape::limb(&[(0.5, -27.0, 2.9), (elbow.0, elbow.1, 2.4), (end.0, end.1, 1.9)]), self.sleeve(0.3));
        if self.stir.gait > 0.0 && !matches!(arm, Arm::Bat(_)) {
            self.hand(p, end.0 + (end.0 - elbow.0) * 0.2, end.1 + (end.1 - elbow.1) * 0.2);
        }
        self.torso(p);
        self.head(p, (0.7, -32.8), 2);
        let up = self.stir.hands[1];
        let [elbow, to] = match arm {
            Arm::Mug | Arm::Tablet => self.sips(arm, [(1.4, -21.6), (6.0, -23.4)], [(3.8, -23.0), (3.8, -28.8)]),
            Arm::Result | Arm::Flag => [(3.0, -22.6 - up * 0.5), (7.4, -26.0 - up)],
            Arm::Bat(s) => [(3.4 + s * 0.8, -23.4 - s * 0.6), (8.2 + s * 0.9, -22.6 - s * 2.4)],
            _ => swings(0.0, arms),
        };
        self.reach(p, (0.2, -27.0), elbow, to, arm);
        if matches!(arm, Arm::Result | Arm::Flag) {
            proof(p, 8.6, -31.6 - up, arm);
        }
    }

    /// Chest from the side, from the neck to the hips.
    fn torso(&self, p: &mut Pen) {
        let shape = [
            (-0.8, -30.2),
            (1.3, -29.8),
            (3.0, -26.6),
            (2.9, -22.0),
            (2.6, -16.6),
            (0.0, -15.2),
            (-2.5, -16.4),
            (-2.6, -21.0),
            (-3.0, -26.0),
            (-2.4, -29.2),
        ];
        p.fill(Shape::blob(&shape), self.cloth());
        p.fill(Shape::curve(&[(-2.8, -26.6), (-2.3, -28.7), (-0.8, -29.8)], 0.55), alpha(hi(self.shirt, 0.62), 0.45));
    }

    /// An arm with its hand, and what is in it.
    fn reach(&self, p: &mut Pen, from: (f32, f32), elbow: (f32, f32), to: (f32, f32), arm: Arm) {
        match arm {
            Arm::Mug => mug(p, to.0 + 0.9, to.1 + 0.8, self.shirt),
            Arm::Tablet => {
                let p = &mut p.turn(to, -0.5);
                p.fill(
                    Shape::round(to.0 - 0.6, to.1 - 6.4, 1.1, 8.0, 0.5),
                    Paint::Down(to.1 - 6.0, 0xFF8FA4AE, to.1, 0xFF46525E),
                );
            }
            Arm::Bat(swing) => {
                let p = &mut p.turn(to, swing * 0.55);
                p.fill(Shape::line(&[(to.0, to.1), (to.0 + 1.0, to.1 - 2.0)], 0.9), 0xFFA9825C);
                p.fill(Shape::disc(to.0 + 1.5, to.1 - 3.6, 1.1, 2.4), 0xFF9A4438);
            }
            _ => {}
        }
        self.hand(p, to.0, to.1);
        p.fill(
            Shape::limb(&[
                (from.0, from.1, 3.3),
                (elbow.0, elbow.1, 2.7),
                (to.0 + (elbow.0 - to.0) * 0.16, to.1 + (elbow.1 - to.1) * 0.16, 2.0),
            ]),
            self.sleeve(0.08),
        );
    }

    /// Behind a desk: head, shoulders and arms.
    fn bust(&self, p: &mut Pen, arm: Arm, face: i32) {
        let p = &mut p.shift(0.0, 5.0 * (1.0 - self.stir.still));
        let p = &mut self.upper(p);
        let raised = matches!(arm, Arm::Mug | Arm::Head | Arm::Hold);
        for (side, up) in [(-1.0, self.stir.hands[0]), (1.0, self.stir.hands[1])] {
            if side > 0.0 && raised {
                continue;
            }
            p.fill(
                Shape::limb(&[
                    (side * 4.3, -27.3, 3.3),
                    (side * 6.3, -21.2 - up * 0.5, 2.8),
                    (side * 4.4, -18.0 - up, 2.2),
                ]),
                self.sleeve(0.06),
            );
        }
        self.trunk(p, true);
        self.head(p, (0.0, -32.9), face);
        if raised {
            let to = match arm {
                Arm::Hold => [(8.4, -23.2), (9.2, -30.4)],
                Arm::Mug => [(7.6, -21.6), (2.4, -28.0)],
                _ => [(7.6, -21.6), (3.6, -29.8)],
            };
            let [elbow, to] = self.comes([(6.3, -21.2), (4.4, -17.0)], to);
            self.reach(p, (4.3, -27.3), elbow, to, arm);
        }
    }

    /// The arms of a `bust` on the desk in front of it, with the hands so far from the middle.
    pub fn forearms(&self, p: &mut Pen, near: f32) {
        let p = &mut p.shift(0.0, 5.0 * (1.0 - self.stir.still));
        for (side, up) in [(-1.0, self.stir.hands[0]), (1.0, self.stir.hands[1])] {
            let (x, y) = (side * near, -11.8 - up * 0.4);
            let arm = [(side * 6.0, -17.6, 2.6), (side * 5.0, -14.0, 2.2), (x + side, y, 1.7)];
            p.fill(Shape::limb(&arm), self.sleeve(0.04));
            self.hand(p, x, y);
        }
    }

    /// Seen from behind on a chair (`Keys`), that the caller paints in front, or on a stool.
    fn seen_from_behind(&self, p: &mut Pen, up: f32, arm: Arm, face: i32) {
        let whole = p;
        let sinks = (5.6 - up) * (1.0 - self.stir.still);
        let keys = matches!(arm, Arm::Keys | Arm::Hold);
        {
            let p = &mut whole.shift(0.0, sinks);
            let p = &mut self.upper(p);
            for (side, lift) in [(-1.0, self.stir.hands[0]), (1.0, self.stir.hands[1])] {
                let (elbow, to) = match arm {
                    Arm::Hold if side > 0.0 => {
                        let [elbow, to] = self.comes([(7.2, -22.6), (5.2, -21.8)], [(8.4, -24.6), (9.6, -30.4)]);
                        (elbow, to)
                    }
                    Arm::Keys | Arm::Hold => ((7.2, -22.6 - lift * 0.6), (5.2, -21.8 - lift)),
                    Arm::Piano => {
                        // The hands go over the keys while the body goes from side to side.
                        let over = self.stir.lean * 40.0 * side;
                        ((8.2 + over * 0.5, -23.6), (9.0 + over, -28.0 - lift * 1.2))
                    }
                    // Up beside the head, so that you see the sheet.
                    Arm::Result | Arm::Flag if side > 0.0 => ((8.4, -25.4 - lift * 0.5), (9.6, -31.0 - lift)),
                    _ => ((7.2, -22.6 - lift * 0.6), (4.6, -18.6 - lift)),
                };
                if matches!(arm, Arm::Result | Arm::Flag) && side > 0.0 {
                    proof(p, 10.4, -36.0 - lift, arm);
                    self.hand(p, 9.8, -31.6 - lift);
                }
                if arm == Arm::Piano {
                    self.hand(p, side * to.0, to.1 - 0.9);
                }
                if arm == Arm::Hold && side > 0.0 {
                    self.hand(p, to.0 + 0.1, to.1 - 0.8);
                }
                p.fill(
                    Shape::limb(&[(side * 4.4, -27.3, 3.3), (side * elbow.0, elbow.1, 2.7), (side * to.0, to.1, 2.1)]),
                    self.sleeve(0.06),
                );
            }
            self.trunk(p, false);
        }
        if !keys {
            let p = &mut whole.shift(0.0, 5.6 - up);
            for side in [-1.0, 1.0] {
                let y = up - 5.6;
                self.shoe(p, side * 3.0, y - 1.4, 2.4);
                p.fill(
                    Shape::limb(&[(side * 2.4, -13.0, 4.4), (side * 3.0, y - 3.0, 2.7)]),
                    Paint::Down(-14.0, self.legs, y, lo(self.legs, 0.4)),
                );
            }
        }
        let p = &mut whole.shift(0.0, sinks);
        self.head(&mut self.upper(p), (0.0, -32.7), face);
    }

    /// At the end of a table, seen from the side.
    fn at_table(&self, p: &mut Pen, arm: Arm) {
        let (sits, [far, near]) = (1.0 - self.stir.still, self.stir.hands);
        self.seated_legs(p, 12.0, 7.0);
        let p = &mut p.shift(0.0, 5.0 * sits);
        let p = &mut p.turn((0.0, -16.0), 0.07);
        let p = &mut self.upper(p);
        let other = [(0.6, -26.8, 2.9), (4.0, -21.6 - far * 0.5, 2.5), (9.2, -21.4 - far, 1.9)];
        p.fill(Shape::limb(&other), self.sleeve(0.3));
        self.torso(p);
        self.head(p, (0.9, -32.7), 2);
        let keys = [(2.6, -21.0 - near * 0.5), (8.8, -20.8 - near)];
        let [elbow, to] = match arm {
            Arm::Mug => self.comes(keys, [(3.4, -22.6), (4.1, -28.6)]),
            Arm::Head => self.comes(keys, [(4.2, -21.6), (2.9, -29.8)]),
            Arm::Hold => self.comes(keys, [(4.8, -22.8), (6.6, -30.0)]),
            _ => keys,
        };
        self.reach(p, (0.2, -26.8), elbow, to, arm);
    }

    fn seated_legs(&self, p: &mut Pen, seat: f32, knee: f32) {
        // Who comes from its feet has its hips high and its knees back.
        let up = self.stir.still;
        let (seat, knee, back) = (seat + (16.6 - seat) * up, knee * (1.0 - up), up * (seat - 9.0));
        for (dark, dx) in [(0.3, 0.8), (0.0, 0.0)] {
            let foot = knee + dx - 0.6;
            self.shoe(p, foot, 0.0, 4.2);
            let leg = [(0.0, -seat, 5.0), (knee + dx, -seat + 0.2 + back, 4.0), (foot, -1.8, 2.7)];
            p.fill(
                Shape::limb(&leg),
                Paint::Down(-seat - 2.0, lo(hi(self.legs, 0.08), dark), 0.0, lo(self.legs, 0.3 + dark)),
            );
        }
    }

    fn on_sofa(&self, p: &mut Pen, arm: Arm) {
        {
            let p = &mut p.shift(0.0, 5.4 * (1.0 - self.stir.still));
            let p = &mut self.upper(p);
            p.fill(Shape::limb(&[(-4.3, -27.3, 3.3), (-6.8, -21.6, 2.8), (-4.6, -17.2, 2.1)]), self.sleeve(0.0));
            self.trunk(p, true);
            self.head(p, (0.0, -32.9), 0);
            if matches!(arm, Arm::Result | Arm::Flag) {
                let up = self.stir.hands[1];
                self.reach(p, (4.3, -27.3), (8.4, -23.4 - up * 0.5), (9.6, -28.4 - up), arm);
                proof(p, 10.2, -33.6 - up, arm);
                self.hand(p, 9.5, -28.8 - up);
            } else {
                let [elbow, to] = self.sips(arm, [(6.8, -21.6), (2.6, -21.0)], [(7.4, -22.0), (1.8, -28.0)]);
                self.reach(p, (4.3, -27.3), elbow, to, arm);
            }
        }
        // The thighs come to you, and the feet are crossed on the floor.
        for (side, foot, up) in [(1.0, -1.2, 1.0), (-1.0, 1.6, 0.0)] {
            self.shoe(p, foot, 1.8 - up, 3.0);
            let shin = [(side * 3.5, -8.6, 4.4), (foot, -0.2 - up, 2.8)];
            p.fill(Shape::limb(&shin), Paint::Down(-9.0, self.legs, 1.0, lo(self.legs, 0.38)));
            let lap = [
                (side * 0.2, -11.4),
                (side * 3.8, -11.8),
                (side * 5.6, -9.8),
                (side * 5.2, -7.4),
                (side * 2.4, -7.2),
                (side * 0.4, -8.8),
            ];
            p.fill(Shape::blob(&lap), Paint::Down(-12.0, hi(self.legs, 0.15), -7.0, lo(self.legs, 0.04)));
        }
        p.fill(Shape::blob(&[(-1.6, -11.4), (1.6, -11.4), (1.3, -7.6), (-1.3, -7.6)]), lo(self.legs, 0.22));
        self.hand(p, -4.0, -11.6);
    }

    fn in_chair(&self, p: &mut Pen, arm: Arm) {
        if arm == Arm::Head && matches!(self.style, 3 | 4) {
            // Hair that hangs would hide the hands.
            return Self { style: 6, ..self.clone() }.in_chair(p, arm);
        }
        self.seated_legs(p, 9.6, if arm == Arm::Head { 6.4 } else { 7.6 });
        let bent = arm == Arm::Head;
        let sits = 1.0 - self.stir.still;
        let p = &mut p.shift(0.0, 7.0 * sits);
        let p = &mut p.turn((0.0, -16.0), if bent { 0.42 } else { -0.13 } * sits);
        let p = &mut self.upper(p);
        self.torso(p);
        if bent {
            // The head in the hands, elbows on the knees.
            let mut low = p.turn((0.7, -30.0), 0.5);
            self.head(&mut low, (1.0, -32.4), 2);
            self.reach(p, (0.2, -27.0), (6.2, -22.0), (4.0, -31.2), arm);
        } else {
            self.head(p, (0.7, -32.8), 2);
            let up = self.stir.hands[1];
            let hand = if matches!(arm, Arm::Result | Arm::Flag) { (7.4, -25.4 - up) } else { (6.0, -23.8) };
            let [elbow, to] = self.sips(arm, [(1.6, -21.2), hand], [(3.8, -22.8), (3.8, -28.8)]);
            self.reach(p, (0.2, -27.0), elbow, to, arm);
            if matches!(arm, Arm::Result | Arm::Flag) {
                proof(p, 8.6, -30.6 - up, arm);
            }
        }
    }

    /// Far back in the chair, the feet on a stool, under a blanket.
    fn asleep(&self, p: &mut Pen) {
        for dy in [0.6, 0.0] {
            self.shoe(p, 18.4, -8.2 + dy, 2.6);
            p.fill(
                Shape::limb(&[(0.0, -9.6, 5.0), (9.0, -10.6 + dy, 4.0), (18.0, -8.8 + dy, 2.7)]),
                lo(self.legs, 0.2),
            );
        }
        {
            let p = &mut p.shift(2.2, 7.4);
            let p = &mut p.turn((0.0, -16.0), -0.62);
            let p = &mut self.upper(p);
            self.torso(p);
            let mut back = p.turn((0.4, -30.0), -0.30);
            self.head(&mut back, (0.7, -32.8), 2);
        }
        let p = &mut p.shift(0.0, 0.0).taller(-7.0, 1.0 + self.stir.breath * 0.06);
        let wool = 0xFF8D877C;
        let over = [
            (1.2, -13.6),
            (3.4, -14.8),
            (8.0, -13.8),
            (15.4, -11.8),
            (16.4, -7.6),
            (13.0, -5.6),
            (6.0, -6.6),
            (2.0, -7.6),
            (0.8, -10.4),
        ];
        p.fill(Shape::blob(&over), Paint::Down(-15.0, hi(wool, 0.16), -5.0, lo(wool, 0.34)));
        for t in [0.0, 4.6, 9.2] {
            p.fill(
                Shape::curve(&[(4.0 + t, -14.0 + t * 0.2), (4.8 + t, -10.6 + t * 0.16), (4.0 + t, -7.4)], 0.4),
                alpha(0xFF10182A, 0.20),
            );
        }
    }

    /// An intern in the air, below its balloon: the left hand holds the thread.
    pub fn aloft(&self, p: &mut Pen, swing: f32) {
        {
            let p = &mut p.turn((0.0, -17.0), swing);
            for (side, dark) in [(1.0, 0.2), (-1.0, 0.0)] {
                self.shoe(p, side * 1.5 - 0.2, side * 0.8, 2.6);
                p.fill(
                    Shape::limb(&[
                        (side * 1.7, -16.6, 4.4),
                        (side * 1.6, -9.0, 3.4),
                        (side * 1.5, -1.8 + side * 0.8, 2.5),
                    ]),
                    Paint::Down(-17.0, lo(self.legs, dark), 0.0, lo(self.legs, 0.3 + dark)),
                );
            }
        }
        let p = &mut self.upper(p);
        self.trunk(p, true);
        self.head(p, (0.0, -32.9), 0);
        self.hand(p, -3.6, -40.0);
        p.fill(Shape::limb(&[(-4.3, -27.6, 3.3), (-6.4, -33.4, 2.7), (-4.1, -39.0, 2.1)]), self.sleeve(0.0));
    }

    /// The free arm of an intern in the air, in front of what it carries.
    pub fn near_arm(&self, p: &mut Pen) {
        let up = self.stir.hands[1];
        let arm = [(4.4, -27.4, 3.2), (6.4, -22.0 - up * 0.5, 2.7), (3.6, -18.6 - up, 2.1)];
        p.fill(Shape::limb(&arm), self.sleeve(0.10));
        self.hand(p, 2.8, -18.4 - up);
    }

    /// An intern at a bench: only head, shoulders and arms.
    pub fn at_bench(&self, p: &mut Pen, seed: u64) {
        let Aside { turn, talk, thinks, drinks } = self.stir.aside;
        let p = &mut p.shift(0.0, 17.0);
        let m = if seed & 1 == 0 { 1.0 } else { -1.0 };
        let p = &mut p.scale(m, 1.0);
        // The side where the other one of a chat sits, and how far it looks there.
        let (to, turn) = (if turn * m < 0.0 { -1.0 } else { 1.0 }, ease(turn.abs()));
        let p = &mut p.turn((0.0, -16.0), 0.05 * to * turn);
        let p = &mut self.upper(p);
        let (talk, thinks) = (ease(talk) * turn, ease(thinks));
        // The mug stands behind the laptop: first the hand goes there.
        let (takes, lifts) = (ease(drinks / 0.3), ease((drinks - 0.3) / 0.7));
        let arm = |side: f32, up: f32| {
            let mut at = [(5.9, -21.2 - up * 0.8), (4.0, -18.6 - up)];
            if side > 0.0 {
                at = between(at, [(6.6, -21.6), (2.9, -29.6)], thinks);
                at = between(at, between([(6.4, -19.6), (4.4, -13.4)], [(7.2, -21.8), (2.8, -27.6)], lifts), takes);
            }
            if side == to { between(at, [(7.6, -21.8), (9.4, -28.0)], talk) } else { at }
        };
        // A hand that does something else than work is in front of the body.
        let busy = |side: f32| side > 0.0 && thinks.max(takes) > 0.0 || side == to && talk > 0.0;
        let sides = [(-1.0, self.stir.hands[0]), (1.0, self.stir.hands[1])];
        for (side, up) in sides.into_iter().filter(|s| !busy(s.0)) {
            let [elbow, hand] = arm(side, up);
            let limb = [(side * 4.3, -27.3, 3.3), (side * elbow.0, elbow.1, 2.8), (side * hand.0, hand.1, 2.2)];
            p.fill(Shape::limb(&limb), self.sleeve(0.06));
        }
        self.trunk(p, true);
        {
            let p = &mut p.turn((0.0, -30.0), 0.10 * thinks);
            // A head on its way is narrow: so you do not see that the side is another drawing.
            let p = &mut p.scale(to * (0.82 + 0.18 * (2.0 * turn - 1.0).abs()), 1.0);
            if turn > 0.5 { self.head(p, (0.6, -32.8), 2) } else { self.head(&mut p.scale(to, 1.0), (0.0, -32.9), 0) }
        }
        for (side, up) in sides.into_iter().filter(|s| busy(s.0)) {
            let [elbow, hand] = arm(side, up);
            let holds = if side > 0.0 && lifts > 0.0 { Arm::Mug } else { Arm::Keys };
            self.reach(&mut p.scale(side, 1.0), (4.3, -27.3), elbow, hand, holds);
        }
    }
}

fn between(a: [(f32, f32); 2], b: [(f32, f32); 2], t: f32) -> [(f32, f32); 2] {
    [0, 1].map(|n| (a[n].0 + (b[n].0 - a[n].0) * t, a[n].1 + (b[n].1 - a[n].1) * t))
}

pub fn mug(p: &mut Pen, x: f32, y: f32, colour: Rgb) {
    p.fill(Shape::disc(x + 1.5, y - 1.9, 1.1, 1.1), lo(colour, 0.25));
    p.fill(
        Shape::corners(x - 1.5, y - 3.6, 3.0, 3.6, [0.3, 0.3, 0.9, 0.9]),
        Paint::Across(x - 1.5, hi(colour, 0.22), x + 1.5, lo(colour, 0.15)),
    );
    p.fill(Shape::disc(x, y - 3.5, 1.5, 0.55), hi(colour, 0.35));
    p.fill(Shape::disc(x, y - 3.4, 1.15, 0.36), 0xFF3A2A24);
}

fn proof(p: &mut Pen, x: f32, y: f32, arm: Arm) {
    if arm != Arm::Flag {
        return result(p, x, y);
    }
    // The hand is about 5 lower. The pole goes through it.
    let p = &mut p.shift(x - 0.6, y);
    p.fill(Shape::line(&[(0.0, 11.0), (0.0, -13.4)], 0.9), Paint::Across(-0.5, 0xFFC4CED4, 0.5, 0xFF6F7E8A));
    p.fill(Shape::disc(0.0, -13.8, 0.9, 0.9), 0xFFC4CED4);
    let cloth = [
        (0.2, -12.6),
        (4.4, -13.6),
        (9.0, -12.2),
        (15.0, -13.4),
        (14.6, -8.0),
        (15.0, -3.0),
        (9.0, -1.8),
        (4.4, -3.2),
        (0.2, -2.2),
    ];
    p.fill(Shape::poly(&cloth), Paint::Across(0.0, 0xFFDDE3E2, 15.0, 0xFFB9C4C8));
    p.fill(Shape::poly(&[(4.4, -13.6), (9.0, -12.2), (9.0, -1.8), (4.4, -3.2)]), 0x1A16283A);
    // The cloth goes away from who looks to the left, but the check is not a mirror image.
    let way = if p.spot(1.0, 0.0).0 < p.spot(0.0, 0.0).0 { -1.0 } else { 1.0 };
    let check = [(-3.3, -7.6), (-0.9, -5.2), (3.3, -10.6)].map(|(x, y)| (7.5 + x * way, y));
    p.fill(Shape::line(&check, 1.9), 0xFF1F7A50);
}

/// A sheet of paper with a green check.
fn result(p: &mut Pen, x: f32, y: f32) {
    // Also for who looks to the left the check is not a mirror image.
    let p = &mut p.shift(x, y);
    let way = if p.spot(1.0, 0.0).0 < p.spot(0.0, 0.0).0 { -1.0 } else { 1.0 };
    let p = &mut p.scale(way, 1.0);
    let p = &mut p.turn((0.0, 0.0), 0.06);
    p.fill(Shape::round(-4.6, -5.8, 9.2, 11.6, 0.5), Paint::Down(-6.0, 0xFFBDB9AD, 6.0, 0xFFA7A499));
    p.fill(Shape::line(&[(-2.4, 0.2), (-0.6, 2.2), (2.6, -2.4)], 1.7), 0xFF1F7A50);
}
