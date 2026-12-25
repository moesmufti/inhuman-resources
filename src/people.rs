//! The people: grown-up figures without faces. Everything is around the middle between their feet, in
//! units; a standing person is 36 high.

use crate::draw::{Paint, Pen, Rgb, Shape, alpha, hi, lo, mix, tone};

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
}

#[derive(Clone, Copy, PartialEq)]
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
    /// The bat goes up and down.
    Bat(f32),
    Keys,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Pose {
    /// The view (0 front, 1 back, 2 side) and the swing of the legs, from -1 to 1.
    Stand(i32, f32),
    /// At a desk.
    Desk(i32),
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
        }
    }

    pub fn paint(&self, p: &mut Pen, pose: Pose, arm: Arm) {
        match pose {
            Pose::Stand(0, step) => self.front(p, step, arm),
            Pose::Stand(1, step) => self.back(p, step),
            Pose::Stand(_, step) => self.side(p, step, arm),
            Pose::Desk(0) => self.bust(p, arm),
            Pose::Desk(1) => self.seen_from_behind(p, 0.0, if arm == Arm::Hold { arm } else { Arm::Keys }),
            Pose::Desk(_) => self.at_table(p, arm),
            Pose::Sofa => self.on_sofa(p, arm),
            Pose::Chair => self.in_chair(p, arm),
            Pose::Nap => self.asleep(p),
            Pose::Stool(up) => self.seen_from_behind(p, up, arm),
        }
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
        let p = &mut p.shift(x, y);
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

    fn front(&self, p: &mut Pen, step: f32, arm: Arm) {
        for side in [-1.0, 1.0] {
            let lift = (step * side).max(0.0) * 1.6;
            let leg = [(side * 2.0, -16.6, 4.5), (side * 2.0, -9.0 - lift, 3.4), (side * 2.1, -1.8 - lift, 2.6)];
            self.shoe(p, side * 2.1, -lift, 2.4);
            p.fill(Shape::limb(&leg), Paint::Down(-17.0, hi(self.legs, 0.08), 0.0, lo(self.legs, 0.35)));
        }
        let away = [(-4.4, -27.4, 3.2), (-5.7, -21.6, 2.6), (-5.4, -16.4, 2.1)];
        p.fill(Shape::limb(&away), self.sleeve(0.0));
        self.hand(p, -5.4, -15.2);
        self.trunk(p, true);
        self.head(p, (0.0, -32.9), 0);
        match arm {
            Arm::Call => {
                self.hand(p, 7.2, -39.4);
                p.fill(
                    Shape::line(&[(7.3, -39.6), (7.8, -41.2)], 0.75)
                        .and(Shape::line(&[(7.0, -39.6), (6.9, -41.4)], 0.75)),
                    self.skin,
                );
                p.fill(Shape::limb(&[(4.3, -27.5, 3.3), (8.1, -31.8, 2.6), (7.3, -38.3, 2.0)]), self.sleeve(0.0));
            }
            _ => {
                p.fill(Shape::limb(&[(4.4, -27.4, 3.2), (5.7, -21.6, 2.6), (5.4, -16.4, 2.1)]), self.sleeve(0.12));
                self.hand(p, 5.4, -15.2);
            }
        }
    }

    fn back(&self, p: &mut Pen, step: f32) {
        for side in [-1.0, 1.0] {
            let lift = (step * side).max(0.0) * 1.6;
            self.shoe(p, side * 2.1, -lift, 2.4);
            let leg = [(side * 2.0, -16.6, 4.5), (side * 2.0, -9.0 - lift, 3.4), (side * 2.1, -1.8 - lift, 2.6)];
            p.fill(Shape::limb(&leg), Paint::Down(-17.0, hi(self.legs, 0.04), 0.0, lo(self.legs, 0.35)));
            p.fill(
                Shape::limb(&[(side * 4.4, -27.4, 3.2), (side * 5.7, -21.6, 2.6), (side * 5.2, -16.4, 2.1)]),
                self.sleeve(0.06),
            );
            self.hand(p, side * 5.2, -15.2);
        }
        self.trunk(p, false);
        self.head(p, (0.0, -32.9), 1);
    }

    fn side(&self, p: &mut Pen, step: f32, arm: Arm) {
        for (side, dark) in [(-1.0, 0.25), (1.0, 0.0)] {
            let s = step * side;
            let leg = [(0.0, -16.6, 5.0), (s * 2.4 + 0.3, -9.0, 3.6), (s * 3.8, -1.9, 2.6)];
            self.shoe(p, s * 3.8, 0.0, 4.2);
            p.fill(Shape::limb(&leg), Paint::Down(-17.0, lo(self.legs, dark), 0.0, lo(self.legs, 0.3 + dark)));
        }
        let far = match arm {
            Arm::Bat(_) => [(0.6, -27.0, 2.9), (3.0, -22.6, 2.4), (5.6, -21.0, 1.9)],
            _ => [(0.4, -27.0, 2.9), (0.8 + step * 2.0, -21.6, 2.4), (1.6 + step * 3.0, -16.6, 1.9)],
        };
        p.fill(Shape::limb(&far), self.sleeve(0.3));
        self.torso(p);
        self.head(p, (0.7, -32.8), 2);
        match arm {
            Arm::Mug | Arm::Tablet => self.reach(p, (0.2, -27.0), (1.4, -21.6), (6.0, -23.4), arm),
            Arm::Result | Arm::Flag => {
                self.reach(p, (0.2, -27.0), (3.0, -22.6), (7.4, -26.0), arm);
                proof(p, 8.6, -31.6, arm);
            }
            Arm::Bat(up) => self.reach(p, (0.2, -27.0), (3.4, -23.4), (8.2, -22.0 - up), arm),
            _ => self.reach(p, (0.2, -27.0), (-0.4 - step * 2.0, -21.4), (0.8 - step * 3.0, -16.4), arm),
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
            Arm::Bat(_) => {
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
    fn bust(&self, p: &mut Pen, arm: Arm) {
        let p = &mut p.shift(0.0, 5.0);
        for side in [-1.0, 1.0] {
            if side > 0.0 && matches!(arm, Arm::Mug | Arm::Head | Arm::Hold) {
                continue;
            }
            p.fill(
                Shape::limb(&[(side * 4.3, -27.3, 3.3), (side * 6.3, -21.2, 2.8), (side * 4.4, -18.0, 2.2)]),
                self.sleeve(0.06),
            );
        }
        self.trunk(p, true);
        self.head(p, (0.0, -32.9), 0);
        if arm == Arm::Hold {
            self.reach(p, (4.3, -27.3), (8.4, -23.2), (9.2, -30.4), arm);
        }
        if matches!(arm, Arm::Mug | Arm::Head) {
            self.reach(p, (4.3, -27.3), (7.6, -21.6), (3.6, if arm == Arm::Mug { -26.6 } else { -29.8 }), arm);
        }
    }

    /// Seen from behind on a chair (`Keys`), that the caller paints in front, or on a stool.
    fn seen_from_behind(&self, p: &mut Pen, up: f32, arm: Arm) {
        let p = &mut p.shift(0.0, 5.6 - up);
        let keys = matches!(arm, Arm::Keys | Arm::Hold);
        for side in [-1.0, 1.0] {
            let (elbow, to) = match arm {
                Arm::Hold if side > 0.0 => ((8.4, -24.6), (9.6, -30.4)),
                Arm::Keys | Arm::Hold => ((7.2, -22.6), (5.2, -21.8)),
                // Up beside the head, so that you see the sheet.
                Arm::Result | Arm::Flag if side > 0.0 => ((8.4, -25.4), (9.6, -31.0)),
                _ => ((7.2, -22.6), (4.6, -18.6)),
            };
            if matches!(arm, Arm::Result | Arm::Flag) && side > 0.0 {
                proof(p, 10.4, -36.0, arm);
                self.hand(p, 9.8, -31.6);
            }
            if arm == Arm::Hold && side > 0.0 {
                self.hand(p, 9.7, -31.2);
            }
            p.fill(
                Shape::limb(&[(side * 4.4, -27.3, 3.3), (side * elbow.0, elbow.1, 2.7), (side * to.0, to.1, 2.1)]),
                self.sleeve(0.06),
            );
        }
        self.trunk(p, false);
        if !keys {
            for side in [-1.0, 1.0] {
                let y = up - 5.6;
                self.shoe(p, side * 3.0, y - 1.4, 2.4);
                p.fill(
                    Shape::limb(&[(side * 2.4, -13.0, 4.4), (side * 3.0, y - 3.0, 2.7)]),
                    Paint::Down(-14.0, self.legs, y, lo(self.legs, 0.4)),
                );
            }
        }
        self.head(p, (0.0, -32.7), 1);
    }

    /// At the end of a table, seen from the side.
    fn at_table(&self, p: &mut Pen, arm: Arm) {
        self.seated_legs(p, 12.0, 7.0);
        let p = &mut p.shift(0.0, 5.0);
        let p = &mut p.turn((0.0, -16.0), 0.07);
        p.fill(Shape::limb(&[(0.6, -26.8, 2.9), (4.0, -21.6, 2.5), (9.2, -21.4, 1.9)]), self.sleeve(0.3));
        self.torso(p);
        self.head(p, (0.9, -32.7), 2);
        match arm {
            Arm::Mug => self.reach(p, (0.2, -26.8), (2.8, -22.0), (4.9, -27.4), arm),
            Arm::Head => self.reach(p, (0.2, -26.8), (4.2, -21.6), (2.9, -29.8), arm),
            Arm::Hold => self.reach(p, (0.2, -26.8), (4.8, -22.8), (6.6, -30.0), arm),
            _ => self.reach(p, (0.2, -26.8), (2.6, -21.0), (8.8, -20.8), arm),
        }
    }

    fn seated_legs(&self, p: &mut Pen, seat: f32, knee: f32) {
        for (dark, dx) in [(0.3, 0.8), (0.0, 0.0)] {
            let foot = knee + dx - 0.6;
            self.shoe(p, foot, 0.0, 4.2);
            let leg = [(0.0, -seat, 5.0), (knee + dx, -seat + 0.2, 4.0), (foot, -1.8, 2.7)];
            p.fill(
                Shape::limb(&leg),
                Paint::Down(-seat - 2.0, lo(hi(self.legs, 0.08), dark), 0.0, lo(self.legs, 0.3 + dark)),
            );
        }
    }

    fn on_sofa(&self, p: &mut Pen, arm: Arm) {
        {
            let p = &mut p.shift(0.0, 5.4);
            p.fill(Shape::limb(&[(-4.3, -27.3, 3.3), (-6.8, -21.6, 2.8), (-4.6, -17.2, 2.1)]), self.sleeve(0.0));
            self.trunk(p, true);
            self.head(p, (0.0, -32.9), 0);
            if matches!(arm, Arm::Result | Arm::Flag) {
                self.reach(p, (4.3, -27.3), (8.4, -23.4), (9.6, -28.4), arm);
                proof(p, 10.2, -33.6, arm);
                self.hand(p, 9.5, -28.8);
            } else {
                self.reach(p, (4.3, -27.3), (6.8, -21.6), (2.6, -21.0), arm);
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
        let p = &mut p.shift(0.0, 7.0);
        let p = &mut p.turn((0.0, -16.0), if bent { 0.42 } else { -0.13 });
        self.torso(p);
        if bent {
            // The head in the hands, elbows on the knees.
            let mut low = p.turn((0.7, -30.0), 0.5);
            self.head(&mut low, (1.0, -32.4), 2);
            self.reach(p, (0.2, -27.0), (6.2, -22.0), (4.0, -31.2), arm);
        } else {
            self.head(p, (0.7, -32.8), 2);
            self.reach(
                p,
                (0.2, -27.0),
                (1.6, -21.2),
                if matches!(arm, Arm::Result | Arm::Flag) { (7.4, -25.4) } else { (6.0, -23.8) },
                arm,
            );
            if matches!(arm, Arm::Result | Arm::Flag) {
                proof(p, 8.6, -30.6, arm);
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
            self.torso(p);
            let mut back = p.turn((0.4, -30.0), -0.30);
            self.head(&mut back, (0.7, -32.8), 2);
        }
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
        self.trunk(p, true);
        self.head(p, (0.0, -32.9), 0);
        self.hand(p, -3.6, -40.0);
        p.fill(Shape::limb(&[(-4.3, -27.6, 3.3), (-6.4, -33.4, 2.7), (-4.1, -39.0, 2.1)]), self.sleeve(0.0));
    }

    /// The free arm of an intern in the air, in front of what it carries.
    pub fn near_arm(&self, p: &mut Pen) {
        p.fill(Shape::limb(&[(4.4, -27.4, 3.2), (6.4, -22.0, 2.7), (3.6, -18.6, 2.1)]), self.sleeve(0.10));
        self.hand(p, 2.8, -18.4);
    }

    /// An intern at a bench: only head, shoulders and arms. Some look at who is next to them, or think.
    pub fn at_bench(&self, p: &mut Pen, seed: u64) {
        let p = &mut p.shift(0.0, 17.0);
        let m = if seed & 1 == 0 { 1.0 } else { -1.0 };
        let p = &mut p.scale(m, 1.0);
        let way = seed >> 1 & 3;
        for side in [-1.0, 1.0] {
            if side > 0.0 && way == 1 {
                continue;
            }
            p.fill(
                Shape::limb(&[(side * 4.3, -27.3, 3.3), (side * 5.9, -21.2, 2.8), (side * 4.0, -18.6, 2.2)]),
                self.sleeve(0.06),
            );
        }
        self.trunk(p, true);
        match way {
            0 => self.head(p, (0.6, -32.8), 2),
            1 => {
                self.head(&mut p.turn((0.0, -30.0), 0.10), (0.0, -32.9), 0);
                self.reach(p, (4.3, -27.3), (6.6, -21.6), (2.9, -29.6), Arm::Head);
            }
            _ => self.head(&mut p.turn((0.0, -30.0), if way == 2 { 0.07 } else { 0.0 }), (0.0, -32.9), 0),
        }
    }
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
