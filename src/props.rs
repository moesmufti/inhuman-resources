//! Small things: what people have on their desk, and the cat.

use crate::draw::{INK, Rgb, Sprite, WHITE};

const TOYS: [&[&str]; 10] = [
    &["...yyy..", "...yyky.", "...yyyoo", "y.yyyy..", "yyyyyyy.", ".yyyyy.."],
    &["..g.g..", ".gGgGg.", "g.gGg.g", "..gGg..", ".nnnnn.", "..nnn.."],
    &["rrrrrr.", "bbbbbbb", ".gggggg", "yyyyyy."],
    &["ttttttt", "tbbbbbt", "tbpbpbt", "tbrbvbt", "ttttttt"],
    &[".ss.", ".vp.", "vpvv", "vvpv", "vpvv", ".pv.", ".ss."],
    &["...r...", ".sssss.", ".sbsbs.", ".sssss.", "s.sss.s", "..s.s.."],
    &["yyyyy", "yyywy", ".yyy.", "..y..", ".nnn."],
    &["..r..", ".rrr.", "rrrrr", ".pkp.", ".www.", ".bwb.", ".bbb."],
    &[".bbb.", "bgbbb", "bggbb", "bbbgb", ".bbb.", "..n..", ".nnn."],
    &["..kk...", ".k..k..", "rr..rr.", "rr..rr."],
];

const CAT: [&str; 9] = [
    "........o..o",
    "........oooo",
    "........okok",
    "..ooooo.oppo",
    ".oooOoOoooo.",
    "ooOoOoOoooo.",
    "ooOooooooow.",
    "oooooooooow.",
    ".wwoooowwo..",
];

/// The cat with its feet together: every other step of its walk.
const STEP: [&str; 9] = [
    "........o..o",
    "........oooo",
    "........okok",
    "..ooooo.oppo",
    ".oooOoOoooo.",
    "ooOoOoOoooo.",
    "ooOooooooow.",
    "oooooooooow.",
    "ww..oo..ww..",
];

/// The cat next to somebody. It looks at you.
const SITS: [&str; 12] = [
    "o...o..", "oo.oo..", "ooooo..", "okoko..", "oopoo..", ".www...", ".owoO..", "oowooo.", "oowooO.", "oowoooo",
    "oowoooo", "wwowwoo",
];

/// Somebody waits for Sinterklaas: a wooden shoe with a carrot.
pub const SHOE: [&str; 8] =
    [".g.g....", "..g.....", ".ooo....", ".ooo....", "yyooy...", "yyyyyy.y", "yyyryyyy", ".yyyyyy."];

/// The bird of the clock.
pub const BIRD: [&str; 5] = [".bbb.", "bkbkb", "bbybb", "bwwwb", ".www."];

const CLOUD: [&str; 7] = [
    ".....sss......",
    "...ssssss.ss..",
    "..sssssssssss.",
    ".ssssssssssss.",
    "sssssssssssSss",
    "sSsssSSssSSSSs",
    ".SSSSSSSSSSSS.",
];

/// A new version of this program.
const PARCEL: [&str; 9] = [
    "ttttwwtttt",
    "ttttwwtttt",
    "nnnnssnnnn",
    "tttttttttt",
    "ttttGGtttt",
    "tttGGGGttt",
    "ttttGGtttt",
    "ttttGGtttt",
    "tttttttttt",
];

const BULB: [&str; 8] = [".yyy.", "yywyy", "ywyyy", "yyyyy", ".yyy.", ".yyy.", "..s..", "..s.."];

fn colour(b: u8) -> Rgb {
    match b {
        b'r' => 0xFFE0453A,
        b'o' => 0xFFF28C3A,
        b'O' => 0xFFC7652A,
        b'y' => 0xFFFFD84A,
        b'g' => 0xFF5BC46E,
        b'G' => 0xFF2F8F57,
        b'b' => 0xFF4F9BEA,
        b'p' => 0xFFF2A7B5,
        b'v' => 0xFF9B5DE0,
        b'w' => WHITE,
        b'k' => INK,
        b's' => 0xFFA9B0C4,
        b'S' => 0xFF7C8398,
        b'n' => 0xFF8A5A3A,
        b't' => 0xFFC79A63,
        _ => 0,
    }
}

pub struct Props {
    toys: Vec<Sprite>,
    pub cat: Sprite,
    pub step: Sprite,
    pub sits: Sprite,
    pub cloud: Sprite,
    pub bulb: Sprite,
    pub parcel: Sprite,
}

pub fn draw(rows: &[&str]) -> Sprite {
    Sprite::letters(rows, colour)
}

impl Props {
    pub fn new() -> Self {
        Self {
            toys: TOYS.map(draw).into(),
            cat: draw(&CAT),
            step: draw(&STEP),
            sits: draw(&SITS),
            cloud: draw(&CLOUD),
            bulb: draw(&BULB),
            parcel: draw(&PARCEL),
        }
    }

    /// The thing that this person took from home.
    pub fn toy(&self, seed: u64) -> &Sprite {
        &self.toys[(seed >> 40) as usize % self.toys.len()]
    }
}
