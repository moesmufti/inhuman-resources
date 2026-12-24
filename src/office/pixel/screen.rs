//! What the monitors show: each kind of work has its own screen, so the office needs no words.

use super::draw::Canvas;
use crate::draw::{INK, Rgb, Slate, WHITE, hash, mix};
use crate::feed::Act;

pub const W: i32 = 26;
pub const H: i32 = 15;

/// Goes from 0 to `most` and back.
fn bounce(t: i64, most: i32) -> i32 {
    let at = t.rem_euclid(2 * most as i64) as i32;
    at.min(2 * most - at)
}

/// Paint on a canvas of W by H. `t` counts seconds. `team` has the colours of the interns.
pub fn paint(p: &mut Canvas, act: Act, t: i64, seed: u64, mine: Rgb, team: &[Rgb]) {
    let t = t + (seed % 64) as i64;
    let dice = |n: i64| hash(&format!("{seed} {n}"));
    match act {
        // A terminal: lines come in from below.
        Act::Shell => {
            p.rect(0, 0, W, H, 0xFF0C1714);
            for row in 0..6 {
                let h = dice(t / 2 + row as i64);
                let colour = [0xFF4FE08A, 0xFF4FE08A, 0xFF2C8A57, 0xFFB7C9BE, 0xFFE8C25A][h as usize % 5];
                p.rect(1, 1 + row * 2, 3 + (h >> 8) as i32 % 21, 1, if h % 7 == 0 { 0xFF0C1714 } else { colour });
            }
            p.rect(1, 13, 2, 1, 0xFF6AB7FF);
            p.rect(4, 13, 2, 1, WHITE);
        }
        // An editor: the line at the cursor grows.
        Act::Edit => {
            p.rect(0, 0, W, H, 0xFF20243A);
            p.rect(0, 0, 2, H, 0xFF2D3350);
            let (line, typed) = (t / 7, (t % 7 + 1) as i32 * 3);
            for row in 0..7 {
                let n = line - 5 + row as i64;
                let (h, at) = (dice(n), 1 + row * 2);
                let mut left = 3 + (h % 4) as i32 * 2;
                let end = if row == 5 { left + typed } else { W - 1 };
                for part in 0..1 + (h >> 4) % 3 {
                    let h = h >> (8 + part * 8);
                    let long = (2 + (h % 7) as i32).min(end - left);
                    let colour = [0xFFC792EA, 0xFF82AAFF, 0xFFF7A66C, 0xFFC3E88D, 0xFFB4BCD8][(h >> 3) as usize % 5];
                    if row < 6 && long > 0 {
                        p.rect(left, at, long, 1, colour);
                    }
                    left += long + 1;
                }
                if row < 6 && n % 3 != 0 {
                    p.rect(0, at, 1, 1, 0xFF5BD17F); // A changed line.
                }
                if row == 5 {
                    p.rect(left.min(W - 2), at - 1, 1, 2, WHITE);
                }
            }
        }
        // A list of files, with a light that goes through it.
        Act::Files => {
            p.rect(0, 0, W, H, 0xFFE9E6DC);
            p.rect(0, 0, 7, H, 0xFFC9CDDA);
            for row in 0..5 {
                let (h, at) = (dice(row as i64 + t / 10 * 5), 1 + row * 3);
                let now = t / 2 % 5 == row as i64;
                if now {
                    p.rect(7, at - 1, W - 7, 3, 0xFF3B82F6);
                }
                p.rect(1, at, 4, 1, 0xFF98A0B8);
                p.rect(9, at, 2, 1, if h % 3 == 0 { 0xFF7C8AA8 } else { 0xFFF2A93B });
                p.rect(12, at, 4 + (h >> 8) as i32 % 9, 1, if now { WHITE } else { 0xFF6B7086 });
            }
        }
        // A web page that scrolls.
        Act::Web => {
            p.rect(0, 0, W, H, WHITE);
            let down = t / 2;
            for yy in 3..H {
                let (block, line) = ((yy as i64 + down) / 9, (yy as i64 + down) % 9);
                let h = dice(block);
                let colour = [0xFF6EC1E4, 0xFFF28C6A, 0xFF8BC98B, 0xFFD9A0DC][h as usize % 4];
                let (picture, words) = if h & 16 == 0 { (2, 13) } else { (15, 2) };
                match line {
                    0 => p.rect(2, yy, 12 + (h >> 8) as i32 % 8, 1, 0xFF3A3F55),
                    2..7 => {
                        p.rect(picture, yy, 9, 1, if line > 4 { mix(colour, INK, 0.25) } else { colour });
                        if line % 2 == 0 {
                            p.rect(words, yy, 8 + (h >> (line + 8)) as i32 % 4, 1, 0xFFA9ABB5);
                        }
                    }
                    _ => {}
                }
            }
            p.rect(0, 0, W, 3, 0xFFB9BFD0);
            for (n, colour) in [0xFFF0655A, 0xFFF4BE4F, 0xFF62C554].into_iter().enumerate() {
                p.rect(1 + n as i32 * 2, 1, 1, 1, colour);
            }
            p.rect(8, 1, 16, 1, WHITE);
        }
        // A machine at work: three bars.
        Act::Tool => {
            p.rect(0, 0, W, H, 0xFF182A3A);
            for (row, colour) in [0xFF4FC3F7, 0xFFFFB74D, 0xFF81C784].into_iter().enumerate() {
                let (long, at) = ((t * (row as i64 + 2) / 2 + (seed >> row) as i64 % 20) % 24, 2 + row as i32 * 4);
                p.rect(2, at, 22, 3, 0xFF0D1823);
                p.rect(2, at, (long as i32).min(22), 3, colour);
                p.rect(2, at, (long as i32).min(22), 1, mix(colour, WHITE, 0.4));
            }
        }
        // A chat: your words are white, its words have its own colour.
        Act::Write => {
            p.rect(0, 0, W, H, 0xFF2A2F45);
            let (now, typed) = (t / 12, (t % 12) as i32 * 2);
            for n in 0..4 {
                let (message, at) = (now - n as i64, H - 4 - n * 4);
                let me = message % 3 != 0;
                let long = if n == 0 { 3 + typed.min(17) } else { 8 + (dice(message) % 12) as i32 };
                p.rect(if me { 1 } else { W - 1 - long }, at, long, 3, if me { mine } else { WHITE });
                p.rect(
                    if me { 2 } else { W - long },
                    at + 1,
                    long - 2,
                    1,
                    if me { mix(mine, WHITE, 0.6) } else { 0xFFA9ABB5 },
                );
            }
        }
        // Deep in thought for so long that the screen saver came on.
        Act::Think => {
            p.rect(0, 0, W, H, 0xFF0B0C16);
            let (left, top) = (bounce(t, W - 8), bounce(t, H - 5));
            p.rect(left + 1, top, 6, 5, mine);
            p.rect(left, top + 1, 8, 3, mine);
            p.rect(left + 2, top + 2, 1, 1, INK);
            p.rect(left + 5, top + 2, 1, 1, INK);
        }
        // The old disk cleaner: loose blocks become one neat pile.
        Act::Clean => {
            p.rect(0, 0, W, H, 0xFFDADCE4);
            for n in 0..40 {
                let (left, top, done) = (1 + n as i32 % 8 * 3, 1 + n as i32 / 8 * 3, t % 44);
                let colour = if n < done {
                    0xFF3B82F6
                } else if n == done {
                    0xFFF0655A
                } else if dice(n) % 5 < 2 {
                    0xFFB9BDCA
                } else {
                    [0xFF7FB2FF, 0xFF8BC98B][(dice(n) >> 9) as usize % 2]
                };
                p.rect(left, top, 2, 2, colour);
            }
        }
        // A video call with the interns. One of them talks.
        Act::Meet => {
            p.rect(0, 0, W, H, 0xFF14161F);
            let count = team.len().clamp(2, 6);
            let (cols, rows) = (count.div_ceil(2).max(2) as i32, if count > 2 { 2 } else { 1 });
            let (w, h) = ((W - 1) / cols, (H - 1) / rows);
            for n in 0..count as i32 {
                let (left, top) = (1 + n % cols * w, 1 + n / cols * h);
                let colour = team.get(n as usize).copied().unwrap_or(mine);
                if t / 4 % count as i64 == n as i64 {
                    p.rect(left - 1, top - 1, w + 1, h + 1, 0xFFFFE08A);
                }
                p.rect(left, top, w - 1, h - 1, mix(colour, WHITE, 0.55));
                let (middle, foot) = (left + (w - 1) / 2, top + h - 1);
                p.rect(middle - 2, foot - 2, 5, 2, mix(colour, INK, 0.1));
                p.rect(middle - 1, foot - 5, 3, 3, [0xFFE9A384, 0xFF8C583F, 0xFFFCD6C4][dice(n as i64) as usize % 3]);
                p.rect(
                    middle - 1,
                    foot - 6,
                    3,
                    1,
                    [0xFF3A2619, 0xFFB5793A, 0xFF23232B][dice(n as i64 + 9) as usize % 3],
                );
            }
        }
        // Nothing to do but wait: a game of Pong.
        Act::Wait => {
            p.rect(0, 0, W, H, 0xFF10131C);
            (0..H / 3 + 1).for_each(|n| p.rect(W / 2, n * 3, 1, 2, 0xFF4A5068));
            let (ball, high) = (bounce(t, W - 5), bounce(t * 5 / 6, H - 1));
            let follow = |far: i32| (high - 2 + far / 6).clamp(0, H - 4);
            p.rect(1, follow(ball), 1, 4, mine);
            p.rect(W - 2, follow(W - 5 - ball), 1, 4, WHITE);
            p.rect(2 + ball, high, 1, 1, WHITE);
        }
    }
}

/// The kind of work as a sticker on the back of a laptop, for who looks at you.
pub fn sticker(act: Act) -> &'static [&'static str] {
    match act {
        Act::Shell => &["x.......", ".x......", "..x.....", ".x......", "x...xxxx"],
        Act::Edit => &[".....xx.", "....xxxx", "...xxxx.", "..xxxx..", ".xxxx...", ".xx....."],
        Act::Files => &["xxxx....", "xxxxxxxx", "x......x", "x......x", "xxxxxxxx"],
        Act::Web => &["..xxxx..", ".x.xx.x.", "xxxxxxxx", "xxxxxxxx", ".x.xx.x.", "..xxxx.."],
        Act::Tool => &["..x..x..", ".xxxxxx.", "xxx..xxx", "xxx..xxx", ".xxxxxx.", "..x..x.."],
        Act::Write => &[".xxxxxx.", "xxxxxxxx", "xxxxxxxx", ".xxxxxx.", ".xx.....", ".x......"],
        Act::Think => &["xx.xx.xx", "xx.xx.xx"],
        Act::Clean => &["....xx..", "....xx..", "...xxxx.", "..xxxxxx", "..x.xx.x"],
        Act::Meet => &[".xx..xx.", ".xx..xx.", "........", "xxxxxxxx", "xxxxxxxx"],
        Act::Wait => &["xxxxxx", ".xxxx.", "..xx..", "..xx..", ".xxxx.", "xxxxxx"],
    }
}

/// The person at this monitor needs you.
pub fn alarm(p: &mut Canvas) {
    p.rect(0, 0, W, H, 0xFFFFC02E);
    p.text("?", W / 2 - 2, 4, INK);
}
