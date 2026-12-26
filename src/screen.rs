//! What the monitors show: each kind of work has its own screen, so the office needs no words.

use crate::draw::{Canvas, Paint, Pen, Rgb, Shape, alpha, hash, hi, mix};
use crate::feed::Act;
use crate::motion::rem;

pub const W: f32 = 26.0;
pub const H: f32 = 15.0;

/// A screen of W by H somewhere in the room: `to` gives the place of a point of it.
pub struct Glass<'a> {
    pub c: &'a mut Canvas,
    pub to: &'a dyn Fn(f32, f32) -> (f32, f32),
}

impl Glass<'_> {
    fn fill(&mut self, shape: Shape, paint: impl Into<Paint>) {
        let paint = match paint.into() {
            Paint::Down(a, from, b, to) => Paint::Down((self.to)(W / 2.0, a).1, from, (self.to)(W / 2.0, b).1, to),
            other => other,
        };
        self.c.fill(&shape.map(self.to), paint);
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        let (left, right) = (x.clamp(0.0, W), (x + w).clamp(0.0, W));
        let (top, end) = (y.clamp(0.0, H), (y + h).clamp(0.0, H));
        if right > left && end > top {
            self.fill(Shape::rect(left, top, right - left, end - top), c);
        }
    }

    /// A line of text, or a part of it.
    fn words(&mut self, x: f32, y: f32, w: f32, c: Rgb) {
        let right = (x + w).min(W - 1.2);
        if right > x + 0.4 && y > 0.4 && y < H - 0.6 {
            self.fill(Shape::line(&[(x, y), (right, y)], 0.72), c);
        }
    }
}

/// Goes from 0 to `most` and back.
pub fn bounce(t: i64, most: i32) -> f32 {
    to_and_fro(t as f64, most as f32)
}

/// The same between two whole numbers.
pub fn to_and_fro(t: f64, most: f32) -> f32 {
    let at = rem(t, 2.0 * most as f64) as f32;
    at.min(2.0 * most - at)
}

/// `t` counts seconds. `team` has the colours of the interns.
pub fn paint(p: &mut Glass, act: Act, t: i64, seed: u64, mine: Rgb, team: &[Rgb]) {
    let t = t + (seed % 64) as i64;
    let dice = |n: i64| hash(&format!("{seed} {n}"));
    let part = |h: u64, most: u64| (h % most) as f32;
    match act {
        // A terminal: lines come in from below.
        Act::Shell => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF13242A, H, 0xFF0D1A20));
            for row in 0..6 {
                let h = dice(t / 2 + row as i64);
                let colour = [0xFF76B99A, 0xFF76B99A, 0xFF4E8873, 0xFF9DB1AE, 0xFFB3A078][h as usize % 5];
                if h % 7 != 0 {
                    p.words(1.8, 1.7 + row as f32 * 1.9, 3.0 + part(h >> 8, 19), colour);
                }
            }
            p.words(1.8, 13.2, 1.6, 0xFF7FB1CF);
            p.rect(4.4, 12.6, 0.9, 1.3, 0xFFC9D6D6);
        }
        // An editor: the line at the cursor grows.
        Act::Edit => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF232E42, H, 0xFF1B2436));
            p.rect(0.0, 0.0, 3.0, H, 0xFF2B384F);
            let (line, typed) = (t / 7, (t % 7 + 1) as f32 * 3.0);
            p.rect(3.0, 10.3, W, 1.9, 0xFF2B3950);
            for row in 0..7 {
                let n = line - 5 + row as i64;
                let (h, at) = (dice(n), 1.6 + row as f32 * 1.93);
                let mut left = 4.4 + part(h, 4) * 1.7;
                let end = if row == 5 { left + typed } else { W - 2.0 };
                for bit in 0..1 + (h >> 4) % 3 {
                    let h = h >> (8 + bit * 8);
                    let long = (2.0 + part(h, 7)).min(end - left);
                    let colour = [0xFFA996C4, 0xFF85A6CF, 0xFFC4937A, 0xFF9DB98F, 0xFF97A3B8][(h >> 3) as usize % 5];
                    if row < 6 && long > 0.0 {
                        p.words(left, at, long, colour);
                    }
                    left += long + 1.1;
                }
                if row < 6 && n % 3 != 0 {
                    p.rect(0.9, at - 0.5, 0.6, 1.0, 0xFF6FA98A); // A changed line.
                }
                if row == 5 {
                    p.rect(left.min(W - 2.0) - 0.6, at - 0.8, 0.35, 1.6, 0xFFDDE3E6);
                }
            }
        }
        // A list of files, with a light that goes through it.
        Act::Files => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFFB4C1C6, H, 0xFF9FAFB7));
            p.rect(0.0, 0.0, 7.4, H, 0xFF8799A5);
            for row in 0..5 {
                let (h, at) = (dice(row as i64 + t / 10 * 5), 1.6 + row as f32 * 2.95);
                let now = t / 2 % 5 == row as i64;
                if now {
                    p.rect(7.4, at - 1.4, W, 2.8, 0xFF4B7396);
                }
                p.words(1.5, at, 3.6, 0xFFB2BFC6);
                p.fill(Shape::round(8.8, at - 0.75, 1.6, 1.5, 0.3), if h % 3 == 0 { 0xFF5F7788 } else { 0xFFA98962 });
                p.words(12.0, at, 4.0 + part(h >> 8, 9), if now { 0xFFE1E8EA } else { 0xFF586B78 });
            }
        }
        // A web page that scrolls.
        Act::Web => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFFBECACD, H, 0xFFA6B6BC));
            let down = (t / 2 % 9) as f32;
            for n in 0..3 {
                let h = dice(t / 18 + n);
                let top = 3.6 + n as f32 * 9.0 - down;
                let colour = [0xFF5F8CA3, 0xFFA8705A, 0xFF6C9179, 0xFF887399][h as usize % 4];
                let (picture, words) = if h & 16 == 0 { (2.0, 13.6) } else { (15.0, 2.6) };
                p.words(2.6, top + 0.6, 11.0 + part(h >> 8, 8), 0xFF3D4D5A);
                p.rect(picture, (top + 2.0).max(3.0), 9.4, (5.0_f32).min(top + 7.0 - 3.0).max(0.0), colour);
                for line in 0..3 {
                    p.words(words, top + 2.6 + line as f32 * 1.8, 7.6 + part(h >> (line + 8), 3), 0xFF7D909B);
                }
            }
            p.rect(0.0, 0.0, W, 2.6, 0xFF7E929E);
            p.fill(Shape::line(&[(7.0, 1.3), (22.0, 1.3)], 1.3), 0xFFB9C6CB);
            (0..3).for_each(|n| p.fill(Shape::disc(1.6 + n as f32 * 1.5, 1.3, 0.42, 0.42), 0xFFB9C6CB));
        }
        // A machine at work: three bars.
        Act::Tool => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF1D3341, H, 0xFF162733));
            for (row, colour) in [0xFF6BA6BF, 0xFFB4906A, 0xFF7DAA8B].into_iter().enumerate() {
                let long = ((t * (row as i64 + 2) / 2 + (seed >> row) as i64 % 20) % 24) as f32;
                let at = 3.4 + row as f32 * 4.1;
                p.fill(Shape::line(&[(3.4, at), (22.6, at)], 2.0), 0xFF10202B);
                p.fill(Shape::line(&[(3.4, at), (3.4 + long.min(19.2), at)], 2.0), colour);
            }
        }
        // A chat: your words are pale, its words have its own colour.
        Act::Write => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF25334A, H, 0xFF1C283B));
            let (now, typed) = (t / 12, (t % 12) as f32 * 1.6);
            for n in 0..4 {
                let (message, at) = (now - n as i64, H - 2.4 - n as f32 * 3.7);
                let me = message % 3 != 0;
                let long = if n == 0 { 3.0 + typed.min(15.0) } else { 7.0 + part(dice(message), 11) };
                let left = if me { 2.6 } else { W - 2.6 - long };
                p.fill(
                    Shape::line(&[(left, at), (left + long, at)], 2.9),
                    if me { mix(mine, 0xFF25334A, 0.12) } else { 0xFFA9B7BE },
                );
                p.words(left, at, long, if me { hi(mine, 0.5) } else { 0xFF6B7D89 });
            }
        }
        // Deep in thought for so long that the screen saver came on.
        Act::Think => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF141C2C, H, 0xFF101622));
            let (left, top) = (4.0 + bounce(t, 18), 4.0 + bounce(t, 7));
            for (r, a) in [(3.6, 0.16), (2.5, 0.30), (1.5, 1.0)] {
                p.fill(Shape::disc(left, top, r, r), alpha(hi(mine, 0.1), a));
            }
        }
        // The old disk cleaner: loose blocks become one neat pile.
        Act::Clean => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF9FB0B8, H, 0xFF8C9FAA));
            for n in 0..40 {
                let (left, top, done) = (1.4 + (n % 8) as f32 * 3.0, 1.0 + (n / 8) as f32 * 2.75, t % 44);
                let colour = if n < done {
                    0xFF44708F
                } else if n == done {
                    0xFFB8674F
                } else if dice(n) % 5 < 2 {
                    0xFF8799A5
                } else {
                    [0xFF6F96AE, 0xFF759B84][(dice(n) >> 9) as usize % 2]
                };
                p.fill(Shape::round(left, top, 2.3, 2.1, 0.4), colour);
            }
        }
        // A video call with the interns. One of them talks.
        Act::Meet => {
            p.rect(0.0, 0.0, W, H, 0xFF141C28);
            let count = team.len().clamp(2, 6);
            let (cols, rows) = (count.div_ceil(2).max(2) as f32, if count > 2 { 2.0 } else { 1.0 });
            let (w, h) = ((W - 0.8) / cols, (H - 0.8) / rows);
            for n in 0..count {
                let (left, top) = (0.8 + n as f32 % cols * w, 0.8 + (n as f32 / cols).floor() * h);
                let colour = team.get(n).copied().unwrap_or(mine);
                let talks = t / 4 % count as i64 == n as i64;
                if talks {
                    p.rect(left - 0.5, top - 0.5, w + 0.2, h + 0.2, 0xFFC3D3D8);
                }
                let (w, h) = (w - 0.8, h - 0.8);
                p.fill(
                    Shape::rect(left, top, w, h),
                    Paint::Down(top, mix(colour, 0xFF8FA2AC, 0.72), top + h, mix(colour, 0xFF54687A, 0.7)),
                );
                let (cx, foot) = (left + w / 2.0, top + h);
                p.fill(Shape::corners(cx - 2.5, foot - 2.3, 5.0, 2.3, [1.6, 1.6, 0.0, 0.0]), colour);
                p.fill(
                    Shape::disc(cx, foot - 3.5, 1.2, 1.5),
                    [0xFFC68F6E, 0xFF7A513D, 0xFFDDAE90][dice(n as i64) as usize % 3],
                );
                p.fill(
                    Shape::corners(cx - 1.35, foot - 5.3, 2.7, 1.6, [1.2, 1.2, 0.2, 0.2]),
                    [0xFF3A2A24, 0xFF8A6242, 0xFF22252E][dice(n as i64 + 9) as usize % 3],
                );
            }
        }
        // Nothing to do but wait: a game of Pong.
        Act::Wait => {
            p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF172231, H, 0xFF121B28));
            (0..5).for_each(|n| p.rect(W / 2.0 - 0.2, n as f32 * 3.2 + 0.6, 0.4, 1.6, 0xFF3F4E60));
            let (ball, high) = (bounce(t, 21), bounce(t * 5 / 6, 14));
            let follow = |far: f32| (high - 1.5 + far / 6.0).clamp(0.8, H - 4.8);
            p.fill(Shape::round(1.4, follow(ball), 0.9, 4.0, 0.4), hi(mine, 0.2));
            p.fill(Shape::round(W - 2.3, follow(21.0 - ball), 0.9, 4.0, 0.4), 0xFFB9C6CB);
            p.fill(Shape::disc(2.6 + ball, high.clamp(1.0, 14.0), 0.65, 0.65), 0xFFDDE3E6);
        }
    }
}

/// The person at this monitor has a question for you: all of the screen has the light.
pub fn alarm(p: &mut Glass) {
    p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFFFFC05A, H, 0xFFF09A2C));
    let [hook, dot] = question((W / 2.0, H / 2.0), 1.0);
    p.fill(hook.and(dot), 0xFF5A3410);
}

/// The same question on a dark screen, for a room that says it with another light.
pub fn question_mark(p: &mut Glass) {
    p.fill(Shape::rect(0.0, 0.0, W, H), Paint::Down(0.0, 0xFF2A3038, H, 0xFF1C222B));
    let [hook, dot] = question((W / 2.0, H / 2.0), 0.9);
    p.fill(hook.and(dot), 0xFFD9A657);
}

/// A question mark, 10 high, around its middle.
fn question((x, y): (f32, f32), k: f32) -> [Shape; 2] {
    let hook = [(-2.5, -2.9), (-1.6, -4.5), (0.3, -4.9), (2.3, -3.9), (2.3, -1.9), (0.6, -0.5), (0.0, 1.5)];
    [
        Shape::curve(&hook.map(|(dx, dy)| (x + dx * k, y + dy * k)), 1.7 * k),
        Shape::disc(x, y + 4.3 * k, 1.05 * k, 1.05 * k),
    ]
}

/// The same question on the back of a laptop. Around (0, 0).
pub fn ask(p: &mut Pen) {
    let [hook, dot] = question((0.0, 0.0), 0.72);
    p.fill(hook.and(dot), 0xFF5A3410);
}

/// The colour of the light that a screen throws on the desk.
pub fn glow(act: Option<Act>) -> Rgb {
    match act {
        None => 0xFFFFA436,
        Some(Act::Files | Act::Web | Act::Clean) => 0xFF9FC0CE,
        Some(Act::Shell) => 0xFF5FA48E,
        _ => 0xFF6C93BC,
    }
}

/// The kind of work as a sticker on the back of a laptop, for who looks at you. Around (0, 0), 6 wide.
pub fn sticker(p: &mut Pen, act: Act, c: Rgb) {
    let bold = 0.95;
    match act {
        Act::Shell => {
            p.fill(Shape::line(&[(-2.6, -1.8), (-0.8, 0.0), (-2.6, 1.8)], bold), c);
            p.fill(Shape::line(&[(0.4, 1.9), (2.8, 1.9)], bold), c);
        }
        Act::Edit => {
            p.fill(Shape::poly(&[(-2.4, 2.4), (-2.0, 0.6), (1.4, -2.8), (2.8, -1.4), (-0.6, 2.0)]), c);
        }
        Act::Files => {
            p.fill(Shape::round(-2.9, -1.4, 5.8, 3.9, 0.5).and(Shape::round(-2.9, -2.4, 2.8, 2.0, 0.5)), c);
        }
        Act::Web => {
            p.fill(Shape::disc(0.0, 0.0, 2.7, 2.7), c);
            p.fill(
                Shape::line(&[(-2.5, 0.0), (2.5, 0.0)], 0.45).and(Shape::line(&[(0.0, -2.5), (0.0, 2.5)], 0.45)),
                0xFF8D9AA4,
            );
        }
        Act::Tool => {
            for n in 0..4 {
                let (s, k) = (n as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                p.fill(Shape::line(&[(-2.6 * s, -2.6 * k), (2.6 * s, 2.6 * k)], bold), c);
            }
            p.fill(Shape::disc(0.0, 0.0, 1.8, 1.8), c);
            p.fill(Shape::disc(0.0, 0.0, 0.8, 0.8), 0xFF8D9AA4);
        }
        Act::Write => {
            p.fill(
                Shape::round(-2.9, -2.3, 5.8, 3.8, 1.2).and(Shape::poly(&[(-1.8, 1.0), (0.2, 1.0), (-1.9, 2.9)])),
                c,
            );
        }
        Act::Think => (-1..=1).for_each(|n| p.fill(Shape::disc(n as f32 * 2.1, 0.0, 0.75, 0.75), c)),
        Act::Clean => {
            (0..3).for_each(|n| {
                p.fill(
                    Shape::line(
                        &[(-2.4 + n as f32, -1.9 + n as f32 * 1.9), (2.4 - n as f32, -1.9 + n as f32 * 1.9)],
                        bold,
                    ),
                    c,
                )
            });
        }
        Act::Meet => {
            for x in [-1.5, 1.5] {
                p.fill(
                    Shape::disc(x, -1.3, 1.1, 1.1).and(Shape::corners(x - 1.4, 0.2, 2.8, 2.2, [1.2, 1.2, 0.2, 0.2])),
                    c,
                );
            }
        }
        Act::Wait => {
            p.fill(
                Shape::poly(&[(-1.9, -2.5), (1.9, -2.5), (0.0, 0.2)]).and(Shape::poly(&[
                    (0.0, -0.2),
                    (1.9, 2.5),
                    (-1.9, 2.5),
                ])),
                c,
            );
        }
    }
}
