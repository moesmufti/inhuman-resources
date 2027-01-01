//! The office: where everybody sits, walks and floats, and how it is painted.

mod pixel;
mod station;

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem::discriminant;

use crate::battery::Dock;
use crate::board;
use crate::draw::{Canvas, Paint, Pen, Rgb, Shape, Slate, WHITE, alpha, hash, hi, lo, mix, tone};
use crate::feed::{Account, Act, Intern, Limit, Person, Snapshot, State, spare_colour};
use crate::motion::{Bench, Game, LIFT, SIT, STRIDE, Stir, WALK, arc, drift, ease, rem};
use crate::people::{self, Arm, Look, Pose};
use crate::props;
use crate::room::{self, Sun};
use crate::screen;
use crate::season::{self, Season};
use crate::shelf::{self, Net, Shelf};
use crate::tokens::Tokens;

pub const CORRIDOR: i32 = 30;
const CELL_W: i32 = 84;
/// More pixels for each unit than this are not worth their memory: on a large display macOS scales the
/// picture up.
const FINE: f32 = 4.0;
const BALLOONS: usize = 6;
/// The first interns get a chair next to their boss. The others float.
const CHAIRS: usize = 2;
/// How long it takes to roll to the desk, and to leave it.
const COMES: f32 = 0.7;
const BENCH_SEATS: usize = 15;
/// The seats in one row of a bench.
const ROW: usize = 5;
/// The cat has its own lane, between the desks and the lounge.
const LANE: i32 = 14;
/// Who waits for you for so many seconds gets the cat.
const LONG: i64 = 600;
/// The bird of the clock stays out for so many seconds.
const CUCKOO: i64 = 60;
const SOFA_W: i32 = 58;
const SOFA_H: i32 = 46;

/// The pictures per second while something moves. Also a display with 60 per second shows each one
/// equally long.
pub const STEPS_PER_SECOND: u64 = 30;
/// The steps between two pictures of a small and slow movement, also while somebody else walks.
const SMALL_STEPS: u64 = 3;
/// The same in the pixel style, where a calm office changes two times per second.
#[cfg(any(target_os = "macos", test))]
const CALM: u64 = STEPS_PER_SECOND / 2;

const SOFT: Rgb = 0xFFB9C0D4;
const NEEDS_YOU: &str = "Needs you";

/// How the office looks. Who is where, and what that means, is the same in each style.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Style {
    /// An illustration of a studio, with light from the sun and from lamps.
    #[default]
    Studio,
    /// The old one, in large pixels: see `pixel`.
    Pixel,
    /// The same people in a space station, by the hand of the studio: see `station`.
    Station,
}

impl Style {
    /// All of them, with their names for `--style` and in the menu.
    pub const ALL: [(Self, &str, &str); 3] = [
        (Self::Studio, "studio", "Studio"),
        (Self::Pixel, "pixel", "Pixel Art"),
        (Self::Station, "station", "Space Station"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL.into_iter().find(|s| s.0 == self).expect("one of them").1
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.1 == name).map(|s| s.0)
    }

    #[cfg(target_os = "macos")]
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()].0
    }

    /// The station has the measures of the studio, unless it says something else.
    fn of<T>(self, studio: T, pixel: T) -> T {
        if self == Self::Pixel { pixel } else { studio }
    }

    /// The colour behind the picture: the wall.
    #[cfg(target_os = "macos")]
    pub fn wall(self) -> Rgb {
        self.of(room::WALL, pixel::WALL)
    }

    /// Space above the first row.
    fn top(self) -> i32 {
        if self == Self::Station {
            return station::TOP;
        }
        self.of(34, 8)
    }

    fn cell_h(self) -> i32 {
        if self == Self::Station {
            return station::ROW;
        }
        self.of(74, 78)
    }

    /// Where people walk in the corridor. In the studio that is between the big plant and the desks.
    fn hall(self) -> f32 {
        if self == Self::Station {
            return station::TUNNEL;
        }
        self.of(22.0, CORRIDOR as f32 / 2.0)
    }

    /// Where the papers of the interns go, seen from the chair of who looks this way.
    fn pile(self, view: i32) -> (i32, i32) {
        self.of([(22, -2), (24, -24), (41, -16), (-41, -16)], [(-3, 7), (20, -17), (41, -14), (-41, -14)])
            [view as usize]
    }
}

// ── Layout ──────────────────────────────────────────────────────

/// The floor plan. Sizes are in units; `zoom` is the number of screen pixels per unit.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub style: Style,
    pub zoom: f32,
    /// The number of pixels that the office paints for each unit, in both directions. The pixel style has
    /// one, and macOS makes it large.
    pub fine: f32,
    pub w: i32,
    pub h: i32,
    pub cols: i32,
    pub regular: i32,
    pub cell_w: i32,
    row_h: i32,
    /// Space above the first row.
    top: i32,
    pub tables: Vec<Table>,
    pub lounge_y: i32,
    pub lounge_cols: i32,
    pub lounge_rows: i32,
    pub sofa_w: i32,
    sofa_h: i32,
    pub docks: Vec<Dock>,
    /// The left top of the whiteboard.
    pub board: Option<(i32, i32)>,
    /// Where the linked machines stand.
    pub shelf: Option<Shelf>,
    dock_slots: i32,
}

/// What there is to do at a place in the lounge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rest {
    Sofa,
    /// Two places that belong together, the left one and the right one: armchairs with a table,
    /// poufs at a TV, and the two ends of a ping-pong table.
    Chat(Half),
    Tv(Half),
    Pong(Half),
    /// Something to play alone: the piano, or the driving simulator in the pixel style.
    Solo,
    /// The driving simulator in the other styles.
    Race,
    /// Only in the pixel style.
    Arcade,
    Fish,
    Coffee,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Half {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub enum Spot {
    Desk(i32),
    Sofa(i32),
    Door,
}

#[derive(Default)]
struct Need {
    desks: i32,
    sofas: i32,
    sets: Vec<usize>,
    board: bool,
    /// How many machines, and which one is this Mac.
    machines: Option<(usize, usize)>,
    tables: Vec<(usize, Rgb)>,
}

/// One desk for the leader and banks of five seats, three deep, on the same rug.
#[derive(Clone, PartialEq, Debug)]
pub struct Table {
    pub x: i32,
    pub y: i32,
    pub benches: usize,
    pub colour: Rgb,
}

impl Table {
    fn seat(&self, n: usize) -> (f32, f32) {
        let column = n / BENCH_SEATS * ROW + n % ROW;
        let row = n % BENCH_SEATS / ROW;
        ((self.x + 48 + column as i32 * 16) as f32, (self.y - 48 + row as i32 * 20) as f32)
    }
}

impl Plan {
    /// Use the largest unit that fits both the desks and the lounge.
    fn fit((width, height): (i32, i32), need: Need, style: Style) -> Self {
        let (top, cell_h) = (style.top(), style.cell_h());
        let plan = |zoom: f32| {
            let [w, h] = [width, height].map(|v| (v.max(1) as f32 / zoom).ceil() as i32);
            let cols = (w - CORRIDOR) / CELL_W;
            let lounge_cols = (w - CORRIDOR) / SOFA_W;
            if cols < 2 {
                return None;
            }
            let (cell_w, sofa_w) = ((w - CORRIDOR) / cols, (w - CORRIDOR) / lounge_cols);
            // Fill the back of the last lounge row from the right. Only the first
            // row of docks can share space with seats. Never split an account.
            let (mut docks, mut row, mut right) = (Vec::new(), 0, w - 3);
            let mut first: usize = need.sets.iter().sum();
            for &count in need.sets.iter().rev() {
                first -= count;
                let mut dock = Dock { first, count, x: 0, y: 0, style };
                if right - dock.width() < CORRIDOR {
                    row += 1;
                    right = w - 3;
                }
                right -= dock.width();
                dock.x = right;
                dock.y = row;
                docks.push(dock);
            }
            docks.reverse();
            // The whiteboard stands to the left of them.
            let mut board = None;
            if need.board {
                if right - board::WIDTH - 5 < CORRIDOR {
                    row += 1;
                    right = w - 3;
                }
                right -= board::WIDTH + 5;
                board = Some((right, row));
            }
            // And the machines are next to it.
            let mut shelf = None;
            if let Some((count, me)) = need.machines {
                let mut new = Shelf { x: 0, y: 0, count, me, style };
                if right - new.width() - 5 < CORRIDOR {
                    row += 1;
                    right = w - 3;
                }
                right -= new.width() + 5;
                (new.x, new.y) = (right, row);
                shelf = Some(new);
            }
            let dock_slots = if docks.is_empty() && board.is_none() && shelf.is_none() {
                0
            } else {
                row * lounge_cols + lounge_cols - (right - CORRIDOR) / sofa_w
            };
            // Fill from the last desk backwards. A table must stay together on one row.
            // Keep the first row for ordinary desks, since it is against the wall.
            let mut tables = Vec::new();
            let mut reserved = 0;
            for &(benches, colour) in &need.tables {
                let width = benches as i32 + 1;
                if width > cols {
                    return None;
                }
                let left = cols - reserved % cols;
                if width > left {
                    reserved += left;
                }
                reserved += width;
                let x = CORRIDOR + (cols - (reserved - 1) % cols - 1) * cell_w + CELL_W / 2;
                tables.push(Table { x, y: (reserved - 1) / cols, benches, colour });
            }
            let rows_for = |n: i32| {
                let regular = n.max(if tables.is_empty() { 4 } else { cols });
                (regular + reserved + cols - 1) / cols
            };
            let lounge = |rows: i32| (h - top - LANE - rows * cell_h) / SOFA_H;
            let places = need.sofas.max(1) + dock_slots;
            let mut rows = rows_for(need.desks);
            if lounge(rows) * lounge_cols < places {
                return None;
            }
            // Keep spare desks only if nobody loses a place in the lounge.
            for spare in [2, 1] {
                let more = rows_for(need.desks + spare);
                if lounge(more) * lounge_cols >= places {
                    rows = more;
                    break;
                }
            }
            let mut lounge_rows = lounge(rows);
            if style == Style::Station {
                // A high window shows more of the sky, and not more of an empty floor.
                lounge_rows = lounge_rows.min((places + lounge_cols) / lounge_cols);
            }
            let spare = h - top - LANE - rows * cell_h - lounge_rows * SOFA_H;
            let row_h = cell_h + (spare / (rows + 1)).min(24);
            let sofa_h = SOFA_H + ((spare - rows * (row_h - cell_h)) / lounge_rows).min(16);
            let left = h - top - LANE - rows * row_h - lounge_rows * sofa_h;
            let top = if style == Style::Station { top + left.max(0) } else { top };
            for table in &mut tables {
                table.y = top + (rows - table.y) * row_h - 6;
            }
            let lounge_y = top + rows * row_h + LANE;
            let stand = |row: i32, high: i32| lounge_y + (lounge_rows - 1 - row) * sofa_h + SOFA_H - high - 4;
            for dock in &mut docks {
                dock.y = stand(dock.y, Dock::high(style));
            }
            let board = board.map(|(x, row)| (x, stand(row, board::HEIGHT)));
            if let Some(shelf) = &mut shelf {
                shelf.y = stand(shelf.y, shelf::HEIGHT);
            }
            let regular = cols * rows - reserved;
            Some(Self {
                style,
                zoom,
                fine: zoom.min(style.of(FINE, 1.0)),
                w,
                h,
                cols,
                regular,
                tables,
                cell_w,
                row_h,
                top,
                lounge_y,
                lounge_cols,
                lounge_rows,
                sofa_w,
                sofa_h,
                docks,
                board,
                shelf,
                dock_slots,
            })
        };
        // In a window that is too small for one pixel per unit, all is smaller.
        // Large pixels are all of the same size.
        let step = style.of(1, 4);
        let steps = (4 / step..=64 / step).rev().map(|n| (n * step) as f32 / 4.0);
        let smaller = std::iter::successors(Some(0.9_f32), |z| Some(z * 0.9));
        steps.chain(smaller).find_map(plan).expect("a small office")
    }

    fn desks(&self) -> i32 {
        self.regular + self.tables.len() as i32
    }

    pub fn sofas(&self) -> i32 {
        self.lounge_cols * self.lounge_rows - self.dock_slots
    }

    /// Where the wall meets the floor: just behind the first desks.
    pub fn floor(&self) -> i32 {
        if self.style == Style::Station {
            return self.row(0) - 2;
        }
        self.top + self.row_h - 37
    }

    /// The floor in front of the desks of a row.
    pub fn row(&self, row: i32) -> i32 {
        self.top + (row + 1) * self.row_h - 4
    }

    /// The middle of the parcel next to the door, and the floor there.
    pub fn parcel(&self) -> (i32, i32) {
        (CORRIDOR + 4, self.floor() + 6)
    }

    /// How somebody sits at a desk: 0 looks at you, 1 looks at the wall, and 2 and 3 share a table
    /// and look at each other. Each row has all of them.
    pub fn faces(&self, desk: i32) -> i32 {
        if desk >= self.regular {
            return 0;
        }
        let (col, row) = (desk % self.cols, desk / self.cols);
        let shift = if self.cols == 2 { 1 + row * 2 } else { row };
        match (col + shift) % 4 {
            0 => 1,
            // Nobody to share a table with.
            1 if col + 1 == self.cols || desk + 1 == self.regular => 0,
            2 if col == 0 => 0,
            3 => 0,
            n => n + 1,
        }
    }

    pub fn rest(&self, i: i32) -> Rest {
        use {Half::*, Rest::*};
        let (col, row) = (i % self.lounge_cols, i / self.lounge_cols);
        let wide = self.lounge_cols > 5;
        let plan: &[Rest] = match row {
            0 if self.style == Style::Pixel => {
                &[Sofa, Chat(Left), Chat(Right), Solo, Pong(Left), Pong(Right), Arcade, Coffee, Fish]
            }
            1 if wide && self.style == Style::Pixel => {
                &[Tv(Left), Tv(Right), Sofa, Chat(Left), Chat(Right), Fish, Sofa]
            }
            0 => &[Sofa, Chat(Left), Chat(Right), Solo, Pong(Left), Pong(Right), Race, Coffee],
            1 if self.style == Style::Pixel => &[Tv(Left), Tv(Right), Pong(Left), Pong(Right), Coffee],
            1 if self.lounge_cols > 6 => {
                &[Tv(Left), Tv(Right), Chat(Left), Chat(Right), Fish, Chat(Left), Chat(Right), Sofa]
            }
            1 if wide => &[Tv(Left), Tv(Right), Chat(Left), Chat(Right), Race, Sofa],
            1 => &[Tv(Left), Tv(Right), Pong(Left), Pong(Right), Race],
            _ => &[Chat(Left), Chat(Right), Sofa, Sofa],
        };
        let rest = plan[col as usize % plan.len()];
        // No place for the other half.
        match rest {
            Chat(Left) | Tv(Left) if col + 1 == self.lounge_cols || i + 1 == self.sofas() => Sofa,
            Pong(Left) if col + 1 == self.lounge_cols || i + 1 == self.sofas() => self.style.of(Fish, Arcade),
            _ => rest,
        }
    }

    /// Is this a place to play?
    fn is_fun(&self, spot: Spot) -> bool {
        matches!(spot, Spot::Sofa(i) if !matches!(self.rest(i), Rest::Sofa | Rest::Chat(_) | Rest::Tv(_)))
    }

    /// Which side you see of somebody who is there.
    fn view(&self, spot: Spot) -> i32 {
        match spot {
            Spot::Desk(i) => self.faces(i),
            Spot::Sofa(i) => match self.rest(i) {
                Rest::Sofa => 0,
                Rest::Solo | Rest::Race | Rest::Arcade | Rest::Tv(_) => 1,
                Rest::Chat(Half::Right) | Rest::Pong(Half::Right) => 3,
                _ => 2,
            },
            Spot::Door => 0,
        }
    }

    /// The middle of a place in the lounge, and the floor there.
    pub fn lounge(&self, i: i32) -> (i32, i32) {
        (
            CORRIDOR + i % self.lounge_cols * self.sofa_w + self.sofa_w / 2,
            self.lounge_y + i / self.lounge_cols * self.sofa_h + SOFA_H - 5,
        )
    }

    /// The middle of a desk, and the floor in front of it.
    pub fn desk(&self, i: i32) -> (i32, i32) {
        if i >= self.regular {
            let table = &self.tables[(i - self.regular) as usize];
            return (table.x, table.y);
        }
        let side = [0, 0, self.cell_w / 2, -self.cell_w / 2][self.faces(i) as usize];
        let x = CORRIDOR + i % self.cols * self.cell_w + self.cell_w / 2;
        (x + side, self.row(i / self.cols))
    }

    /// Where the feet are.
    pub fn at(&self, spot: Spot) -> (f32, f32) {
        let (x, y) = match spot {
            Spot::Desk(i) => {
                let ((x, y), (dx, dy)) = (self.desk(i), [(0, -12), (0, 0), (-46, 0), (46, 0)][self.faces(i) as usize]);
                (x + dx, y + dy)
            }
            Spot::Sofa(i) => {
                // How far the two of a pair are from the middle between them.
                let near = |half: Half, far: i32| match half {
                    Half::Left => self.sofa_w / 2 - far,
                    Half::Right => far - self.sofa_w / 2,
                };
                let (x, y) = self.lounge(i);
                let side = match self.rest(i) {
                    Rest::Chat(half) => near(half, 26),
                    Rest::Tv(half) => near(half, 14),
                    Rest::Pong(half) => near(half, 38),
                    Rest::Fish | Rest::Coffee => -13,
                    // Who floats needs more room beside the table than who sits at a piano.
                    Rest::Solo if self.style == Style::Station => -12,
                    _ => 0,
                };
                (x + side, y)
            }
            Spot::Door => (CORRIDOR / 2, self.floor() + 1),
        };
        (x as f32, y as f32)
    }

    /// The way from a spot to the aisle in front of it. Who sits behind a desk walks around it.
    fn way(&self, spot: Spot) -> Vec<(f32, f32)> {
        let (x, y) = self.at(spot);
        match spot {
            // A deck ends just in front of the desks.
            Spot::Desk(i) if self.style == Style::Station && self.faces(i) == 0 => {
                vec![(x + 36.0, y), (x + 36.0, y + 17.0)]
            }
            Spot::Desk(_) if self.style == Style::Station => vec![(x, y + 5.0)],
            Spot::Desk(i) if self.faces(i) == 0 => vec![(x + 36.0, y), (x + 36.0, y + 24.0)],
            Spot::Desk(_) => vec![(x, y + 12.0)],
            Spot::Sofa(_) => vec![(x, y + 5.0)],
            Spot::Door => vec![(x, y)],
        }
    }

    fn route(&self, from: (f32, f32), left: Option<Spot>, to: Spot) -> VecDeque<(f32, f32)> {
        let mut path: VecDeque<_> = left.map_or(vec![from], |s| self.way(s)).into();
        let (mut last, hall) = (self.way(to), self.style.hall());
        let (start, aisle) = (path.back().map_or(from.1, |p| p.1), last.last().map_or(0.0, |p| p.1));
        if (start - aisle).abs() > 1.0 {
            if self.style != Style::Station {
                path.extend([(hall, start), (hall, aisle)]);
            } else {
                // Through the openings of the tunnel, and not through the deck in front of them.
                if left.is_some() || (from.0 - hall).abs() > 1.0 {
                    path.extend([(hall + 12.0, start), (hall, station::gate(self, start))]);
                }
                path.extend([(hall, station::gate(self, aisle)), (hall + 12.0, aisle)]);
            }
        }
        last.reverse();
        path.extend(last);
        path.push_back(self.at(to));
        path
    }

    /// The places of a small team: beside the head of the boss when they fit there, or else above it.
    fn air(&self, view: i32, team: usize) -> Vec<(f32, f32)> {
        let pixel = self.style == Style::Pixel;
        if team <= 4 && if pixel { view == 1 } else { view < 2 } {
            let near = self.style.of([22.0, 47.0, 37.0, 57.0], [21.0, 36.0, 35.0, 42.0]);
            let mut low = near.chunks(2).flat_map(|at| [(at[0], at[1]), (-at[0], at[1])]).collect::<Vec<_>>();
            low.truncate(team);
            low.sort_by(|a, b| f32::total_cmp(&a.0, &b.0));
            return low;
        }
        // At a table for two: behind the chair, away from the monitors.
        if !pixel && view > 1 && team <= 2 {
            let m = if view == 2 { -1.0 } else { 1.0 };
            let mut low = vec![(m * 17.0, 47.0), (m * 32.0, 57.0)];
            low.truncate(team);
            low.sort_by(|a, b| f32::total_cmp(&a.0, &b.0));
            return low;
        }
        let n = team as i32;
        let gap = ((self.cell_w - 4) / n.max(1)).min(17);
        let up = |i: i32| match view {
            _ if !pixel => 70 + i % 2 * 5,
            1 => 58,
            2 | 3 => 53 + i % 2 * 4, // Above the monitor.
            _ => 41 + i % 2 * 4,
        };
        (0..n).map(|i| (((2 * i + 1 - n) * gap / 2) as f32, up(i) as f32)).collect()
    }

    /// The middle of the wall between the two rows of windows. The clock hangs there, and not behind the
    /// lamp of a table for two.
    pub fn pier(&self) -> f32 {
        let after = (self.cols / 2).max(1);
        (CORRIDOR + (after + (after % 4 == 2) as i32) * self.cell_w) as f32
    }
}

// ── People ──────────────────────────────────────────────────────

struct Worker {
    person: Person,
    look: Look,
    shirt: Rgb,
    x: f32,
    y: f32,
    /// 0 front, 1 back, 2 right, 3 left.
    view: i32,
    path: VecDeque<(f32, f32)>,
    /// None until seated.
    spot: Option<Spot>,
    floats: Vec<Float>,
    papers: i32,
    /// In the station: the ring in the glass where the lines of its team come in, also when it just left.
    ring: (f32, f32),
    /// The work is done: confetti, since so many seconds, from this place.
    party: Option<(f32, (f32, f32))>,
    /// How fast it walks now, and how far it is in its two steps.
    speed: f32,
    step: f32,
    /// From 0 (it sits) to 1 (it stands).
    upright: f32,
    /// What its hand does at the desk, and how far the hand is there: 0 is on the keys.
    busy: (Arm, f32),
}

/// An intern on a balloon, next to its boss or at the team table.
#[derive(Clone)]
struct Float {
    intern: Intern,
    look: Look,
    seated: bool,
    /// It sits on this chair next to its boss.
    chair: Option<usize>,
    /// How you see that chair, and at which side the boss is: it stays so when the boss goes away.
    view: (i32, f32),
    /// The middle of the desk there.
    desk: f32,
    /// Itself in the place that it just left: a balloon when it took a chair, and the other way around.
    was: Option<Box<Float>>,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    /// How long it is in its place. Who was there before us is there for ever.
    age: f32,
    /// After the end: did it go well, and how long ago.
    end: Option<(bool, f32)>,
}

impl Float {
    /// How far it came in, from 0 to 1.
    fn came(&self) -> f32 {
        ease(self.age / COMES)
    }

    /// How much you see of who sits next to the boss, from 0 to 1.
    fn seen(&self) -> f32 {
        self.came() * (1.0 - self.end.map_or(0.0, |e| ease(e.1 / COMES)))
    }

    /// Itself in the place that it leaves now, and how much you still see of it.
    fn left(&self) -> Option<(&Float, f32)> {
        self.was.as_deref().filter(|_| self.age < COMES).map(|was| (was, 1.0 - self.came()))
    }

    /// What its picture depends on, but not where it is.
    fn key(&self) -> (&str, Rgb, u8, bool, u64) {
        (&self.intern.id, self.look.shirt, self.intern.act as u8, self.intern.needs_you, self.look.stir.bits())
    }

    /// Go to another place: here it fades away, and there it comes.
    fn moves_on(&mut self) {
        self.was = None;
        self.was = Some(Box::new(self.clone()));
        self.age = 0.0;
    }

    /// Does it move so that you see all steps?
    fn moves(&self) -> bool {
        if self.chair.is_some() {
            return self.age < COMES || self.end.is_some();
        }
        // Who drifts away outside the station goes slowly after a moment.
        let ends = self.end.is_some_and(|(delivers, t)| delivers || t < 3.0);
        !self.seated && (ends || self.age < 1.0 || self.vx.abs() + self.vy.abs() > 8.0)
    }
}

impl Worker {
    /// The hand that holds the string of an intern at this x.
    fn hand(&self, style: Style, x: f32) -> (f32, f32) {
        let m = if x < self.x { -1.0 } else { 1.0 };
        if style == Style::Pixel {
            // A side of the chair.
            let (dx, up) = match self.works() {
                true => (m * 7.0, if self.view == 1 { 8.0 } else { 13.0 }),
                false => (8.0, 10.0),
            };
            return (self.x + dx, self.y - up);
        }
        if style == Style::Station && self.works() {
            // The hand that is up: see `Arm::Hold`.
            let (dx, up) = match self.view {
                _ if self.calls() => (self.aside(style).0 - 5.4, 15.2 - self.aside(style).1),
                0 => (9.2, 25.4),
                1 => (9.7, 25.6),
                2 => (7.6, 24.5),
                _ => (-7.6, 24.5),
            };
            return (self.x + dx, self.y - up);
        }
        let (dx, up) = match (self.works(), self.view) {
            // The other one is up.
            (true, _) if self.calls() => {
                let (dx, dy) = self.aside(style);
                (dx - 5.4, 15.2 - dy)
            }
            (true, 0) => (m * 6.4, 15.4),
            (true, 1) => (m * 6.6, 16.6),
            (true, 2) => (9.0, 15.6),
            (true, _) => (-9.0, 15.6),
            _ => (m * 4.4, 16.0),
        };
        (self.x + dx, self.y - up)
    }

    fn at_desk(&self) -> bool {
        matches!(self.spot, Some(Spot::Desk(_)))
    }

    /// Sits at the desk?
    fn works(&self) -> bool {
        self.at_desk() && self.path.is_empty()
    }

    /// Stands at its desk with a hand up?
    fn calls(&self) -> bool {
        self.works() && self.person.state == State::NeedsYou
    }

    /// Where it stands then, seen from its chair: the hand is beside the monitor and not in front of it.
    fn aside(&self, style: Style) -> (f32, f32) {
        if style == Style::Station {
            // In front of the airlock.
            return station::ASIDE[self.view as usize];
        }
        // The second intern sits at that side.
        [(0.0, 0.0), (9.0 - 3.0 * self.help(1), 7.0), (0.0, 3.0), (0.0, 3.0)][self.view as usize]
    }

    /// Does it stand, or does it go to stand?
    fn stands(&self, plan: &Plan) -> bool {
        match self.spot {
            _ if !self.path.is_empty() => true,
            Some(Spot::Desk(_)) => self.calls(),
            Some(Spot::Sofa(i)) => {
                let rest = plan.rest(i);
                matches!(rest, Rest::Coffee | Rest::Fish | Rest::Arcade | Rest::Pong(_))
                    || rest == Rest::Solo && plan.style == Style::Station
            }
            _ => true,
        }
    }

    /// Go on for one step along the path, with a soft start and a soft end.
    fn walk(&mut self, plan: &Plan, dt: f32) {
        const PUSH: f32 = 100.0;
        let far = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).abs() + (b.1 - a.1).abs();
        let Some(&next) = self.path.front() else { return };
        if self.upright < 0.6 {
            return; // First get up.
        }
        let mut most = f32::MAX;
        let (mut at, mut sum) = ((self.x, self.y), 0.0);
        for (n, to) in self.path.iter().enumerate() {
            sum += far(at, *to);
            // Slower at a corner, and slow at the end.
            let turns = self.path.get(n + 1).is_none_or(|on| {
                let ((ax, ay), (bx, by)) = ((to.0 - at.0, to.1 - at.1), (on.0 - to.0, on.1 - to.1));
                ax * bx + ay * by < 0.9 * ax.hypot(ay) * bx.hypot(by)
            });
            let there = if n + 1 == self.path.len() { 7.0 } else { WALK * 0.6 };
            if turns {
                most = most.min((there * there + 2.0 * PUSH * sum).sqrt());
            }
            at = *to;
        }
        self.speed = (self.speed + PUSH * dt).min(WALK).min(most);
        let mut step = self.speed * dt;
        self.step = (self.step + step / STRIDE).fract();
        let mut to = next;
        loop {
            let ((dx, dy), left) = ((to.0 - self.x, to.1 - self.y), far((self.x, self.y), to));
            if left > 0.01 {
                self.view = if dx.abs() > dy.abs() { if dx > 0.0 { 2 } else { 3 } } else { (dy < 0.0) as i32 };
            }
            if left > step {
                (self.x, self.y) = (self.x + dx / left * step, self.y + dy / left * step);
                return;
            }
            step -= left;
            (self.x, self.y) = to;
            self.path.pop_front();
            let Some(&more) = self.path.front() else { break };
            to = more;
        }
        (self.view, self.speed) = (self.spot.map_or(0, |s| plan.view(s)), 0.0);
    }

    /// Everything that its body does at this moment.
    fn stir(&mut self, plan: &Plan, game: Option<(Game, Option<i64>)>, steps: u64, dt: f32) {
        let time = steps as f64 / STEPS_PER_SECOND as f64;
        let (seed, stands) = (hash(&self.person.id), self.stands(plan));
        let by = dt / SIT;
        self.upright = if stands { (self.upright + by).min(1.0) } else { (self.upright - by).max(0.0) };
        let wants = match self.person.state {
            State::Working(_) if plan.style == Style::Station && station::holds(self) => Arm::Hold,
            State::Working(Act::Think) => Arm::Head,
            State::Working(_) if sips(time, seed) => Arm::Mug,
            _ => Arm::Keys,
        };
        if wants != self.busy.0 {
            self.busy.1 -= dt / LIFT;
            if self.busy.1 <= 0.0 {
                // The lines are in the hand at once.
                self.busy = (wants, if wants == Arm::Hold { 1.0 } else { 0.0 });
            }
        } else {
            self.busy.1 = (self.busy.1 + dt / LIFT).min(1.0);
        }
        let up = ease(self.upright);
        let still = if stands { 1.0 - up } else { up };
        let on = self.path.is_empty();
        // Small movements go in fewer steps, and not all of them in the same picture.
        let moves = !on || game.is_some() || self.upright != stands as i32 as f32;
        if !moves && !(steps + seed).is_multiple_of(SMALL_STEPS) {
            return;
        }
        let mut stir = match self.person.state {
            _ if !on && plan.style == Style::Station => Stir::default(), // Without weight nobody walks.
            _ if !on => Stir { step: self.step, gait: ease(self.speed / WALK * 1.1), ..Stir::default() },
            _ if self.calls() => Stir { late: still, ..Stir::calls(time, seed) },
            State::Working(act) => {
                let types = !matches!(act, Act::Think | Act::Meet | Act::Wait) && self.busy.0 == Arm::Keys;
                Stir { late: 1.0 - ease(self.busy.1), ..Stir::at_work(time, seed, types) }
            }
            State::Napping(_) => {
                // Without a chair to lie in, the head goes down.
                let lies = matches!(self.spot, Some(Spot::Sofa(i)) if matches!(plan.rest(i), Rest::Chat(_)));
                let much = if lies || plan.style == Style::Station { 0.0 } else { 1.0 };
                Stir { tilt: 0.2 * much, nod: 1.1 * much, ..Stir::asleep(time, seed) }
            }
            State::Failed => Stir { tilt: 0.0, ..Stir::asleep(time, seed) },
            _ => match (game, self.spot) {
                (Some((game, side)), _) => Stir::plays(time, seed, game.swing(side)),
                (_, Some(Spot::Sofa(i))) if self.plays() && plan.rest(i) == Rest::Solo => Stir::at_piano(time, seed),
                (_, Some(Spot::Sofa(i))) if self.plays() && plan.rest(i) == Rest::Race => {
                    Stir::drives(time, seed, room::bend(time))
                }
                (_, Some(Spot::Sofa(i))) => {
                    let mug = self.sits(plan.rest(i), self.holds(seed, Arm::Result)).1 == Arm::Mug;
                    Stir::at_rest(time, seed, mug)
                }
                _ => Stir::default(),
            },
        };
        stir.still = still;
        self.look.stir = stir.round(plan.fine);
    }

    /// How far to the side of its place in the station somebody is who needs you: not at the desk.
    fn before_airlock(&self, style: Style) -> f32 {
        if style == Style::Station && self.calls() { self.aside(style).0 } else { 0.0 }
    }

    /// How far it goes to each side, up and down from its feet, with the monitor in front of it.
    fn size(&self, style: Style) -> (i32, i32, i32) {
        if style == Style::Pixel {
            return if self.works() && self.view == 1 { (27, 49, 3) } else { (12, 32, 2) };
        }
        let down = 2 + if self.calls() { self.aside(style).1 as i32 } else { 0 };
        match self.works() {
            true if self.view == 1 && !(self.calls() && style == Style::Station) => (27, 49, down),
            true if self.calls() => (12, 44 - down, down),
            _ => (12, 38, down),
        }
    }

    /// You read the result, so it has time for a game.
    fn plays(&self) -> bool {
        self.path.is_empty() && self.person.state == State::Done { unread: false }
    }

    fn naps(&self) -> bool {
        self.path.is_empty() && matches!(self.person.state, State::Napping(_))
    }

    /// How it sits or stands in the lounge. `hold` is what is in its hands when it does nothing with that place.
    fn sits(&self, rest: Rest, hold: Arm) -> (Pose, Arm) {
        let look = if self.plays() { Arm::Down } else { hold };
        match rest {
            Rest::Sofa => (Pose::Sofa, hold),
            Rest::Chat(_) => (Pose::Chair, hold),
            Rest::Tv(_) => (Pose::Stool(-3.0), look),
            Rest::Solo => (Pose::Stool(-1.0), if self.plays() { Arm::Piano } else { hold }),
            Rest::Race => (Pose::Stool(-1.0), look),
            Rest::Coffee => (Pose::Stand(2), if self.plays() { Arm::Mug } else { hold }),
            Rest::Fish | Rest::Arcade => (Pose::Stand(2), look),
            // This one only had no better place.
            Rest::Pong(_) => (Pose::Stand(2), hold),
        }
    }

    /// What it has in its hands in the lounge. `result` is what somebody shows who is done.
    fn holds(&self, seed: u64, result: Arm) -> Arm {
        match self.person.state {
            State::Done { unread: true } => result,
            State::Failed => Arm::Head,
            _ if self.plays() && seed >> 50 & 1 == 0 => Arm::Tablet,
            _ if self.plays() => Arm::Mug,
            _ => Arm::Down,
        }
    }

    /// The chairs of its helpers: on both sides, or at the long side of a table for two.
    fn beside(&self, n: usize) -> (f32, f32) {
        let (dx, dy) = match self.view {
            0 => ([20.5, -20.5][n], 0.0),
            // The first one is not at the side of the hand that goes up, and the second one makes room for it.
            1 => {
                let room = 4.0 * ease(self.upright);
                ([-20.5, 20.5 + room][n], -3.0)
            }
            view => ([20.6, 35.4][n] * if view == 2 { 1.0 } else { -1.0 }, 1.0),
        };
        (self.x + dx, self.y + dy)
    }

    /// How much you see of an intern on this chair, from 0 to 1. One can take the place of another.
    fn help(&self, n: usize) -> f32 {
        self.floats.iter().filter(|f| f.chair == Some(n)).map(Float::seen).sum::<f32>().min(1.0)
    }

    fn benches(&self) -> usize {
        let count = self.floats.iter().filter(|f| f.end.is_none()).count();
        // Keep the table through small changes around the threshold.
        if count > BALLOONS || (count > 4 && self.floats.iter().any(|f| f.seated)) {
            count.div_ceil(BENCH_SEATS)
        } else {
            0
        }
    }

    /// What each intern does when it is at the benches. Now and then two neighbours have a chat.
    fn at_benches(&self, time: f64) -> Vec<Bench> {
        let alone = |f: &Float| match hash(&f.intern.id) {
            _ if !f.seated || f.intern.needs_you => Bench::Works,
            seed if sips(time, seed) => Bench::Drinks,
            seed => Bench::alone(time, seed, f.intern.act == Act::Think),
        };
        let mut all: Vec<Bench> = self.floats.iter().map(alone).collect();
        let seated: Vec<usize> = (0..all.len()).filter(|n| self.floats[*n].seated).collect();
        let seed = hash(&self.person.id);
        for (n, row) in seated.chunks(ROW).enumerate() {
            let Some((left, two)) = Bench::chat(time, seed.rotate_left(11 * n as u32), row.len()) else { continue };
            let places = [row[left], row[left + 1]];
            if places.iter().all(|n| !self.floats[*n].intern.needs_you) {
                places.iter().zip(two).for_each(|(n, bench)| all[*n] = bench);
            }
        }
        all
    }

    /// While it walks, the balloons go above it.
    fn view_at_rest(&self) -> i32 {
        if self.works() { self.view } else { 0 }
    }

    fn leaves(&self) -> bool {
        self.spot == Some(Spot::Door)
    }
}

/// The cat rides on the robot, but it goes to who waits for you too long.
#[derive(Default)]
struct Cat {
    x: f32,
    y: f32,
    left: bool,
    /// Where it sits or goes to; none when it belongs on the robot.
    seat: Option<(f32, f32)>,
    path: VecDeque<(f32, f32)>,
    /// How far it is in its steps.
    step: f32,
    /// It is not on the robot.
    away: bool,
}

pub struct Office {
    workers: Vec<Worker>,
    cat: Cat,
    plan: Plan,
    screen: (i32, i32),
    /// Seconds that a plan with a larger unit was possible.
    roomy_for: u32,
    /// The room, for this sun, for this season, and for these places in use.
    room: Canvas,
    /// The art of the pixel style, when the office has that one.
    pixels: Option<Box<pixel::Art>>,
    /// Something else in the room is new.
    stale: bool,
    /// How many plans there were: a new one has other places.
    plans: u64,
    sun: Sun,
    season: Season,
    /// Friday afternoon.
    drinks: bool,
    /// How many people are at home, because you snoozed them.
    asleep: usize,
    /// When the last routine started.
    routine: i64,
    used: Vec<Spot>,
    /// A parcel at the door: there is a newer version of this program.
    newer: bool,
    /// The desks of who needs you: their light is a part of the room.
    calls: Vec<Spot>,
    /// The places of who has time for a game.
    plays: Vec<Spot>,
    naps: Vec<Spot>,
    /// The desks where an intern hides the lamp.
    helped: Vec<Spot>,
    accounts: HashMap<String, Account>,
    limits: Vec<(Limit, Rgb)>,
    tokens: Option<Tokens>,
    /// The linked machines, with who is at a desk there.
    net: Net,
    /// The machine under the mouse, or the last one, and how dark the rest is for it, from 0 to 1.
    focus: (usize, f32),
    problem: Option<String>,
    steps: u64,
    /// Seconds since the start: the steps, in an f64 because an f32 stops to count after some weeks.
    time: f64,
    /// The time of the last step, in Unix seconds.
    now: i64,
    /// The time of the last picture: in Unix seconds, and on the clocks of this Mac.
    clock: (i64, i64),
    /// Our own time when that second started: the two clocks do not step together.
    turned: f64,
    opened: bool,
    /// The mouse, in screen pixels: who is under it gets a card.
    pub mouse: Option<(i32, i32)>,
}

impl Office {
    pub fn new() -> Self {
        Self {
            workers: vec![],
            cat: Cat::default(),
            plan: Plan::fit((1, 1), Need::default(), Style::default()),
            screen: (0, 0),
            roomy_for: 0,
            room: Canvas::new(1, 1),
            pixels: None,
            stale: true,
            plans: 0,
            sun: Sun::at(0),
            season: Season::Winter,
            drinks: false,
            asleep: 0,
            routine: 0,
            used: vec![],
            newer: false,
            calls: vec![],
            plays: vec![],
            naps: vec![],
            helped: vec![],
            accounts: HashMap::new(),
            limits: vec![],
            tokens: None,
            net: Net::default(),
            focus: (0, 0.0),
            problem: None,
            steps: 0,
            time: 0.0,
            now: 0,
            clock: (i64::MIN, 0),
            turned: 0.0,
            opened: false,
            mouse: None,
        }
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// A new state from T3 Code.
    pub fn update(&mut self, news: Snapshot) {
        self.problem = news.problem;
        if self.problem.is_some() {
            return; // Keep the last known office on the screen.
        }
        self.routine = news.routine;
        if (news.newer, news.asleep) != (self.newer, self.asleep) {
            (self.newer, self.asleep) = (news.newer, news.asleep);
            self.stale = true;
        }
        self.accounts = news.accounts.into_iter().map(|a| (a.id.clone(), a)).collect();
        let limits: Vec<_> = news
            .limits
            .into_iter()
            .map(|limit| {
                let colour = self.colour(&limit.account);
                (limit, colour)
            })
            .collect();
        if self.limits != limits {
            self.stale = true;
            self.limits = limits;
        }
        if self.tokens.as_ref().map(board::figures) != news.tokens.as_ref().map(board::figures) {
            self.stale = true;
        }
        self.tokens = news.tokens;
        let mut people: HashMap<String, Person> = HashMap::new();
        let mut order = vec![];
        for p in news.people {
            order.push(p.id.clone());
            people.insert(p.id.clone(), p);
        }
        let accounts = &self.accounts;
        for w in &mut self.workers {
            match people.remove(&w.person.id) {
                Some(p) => {
                    let shirt = colour_of(accounts, &p.account);
                    if shirt != w.shirt {
                        (w.shirt, w.look) = (shirt, Look::new(hash(&p.id), shirt));
                    }
                    // Back at the door on the way out: stay.
                    if w.leaves() {
                        w.spot = None;
                    }
                    if w.works() && wants_desk(&w.person.state) && matches!(p.state, State::Done { .. }) {
                        w.party = Some((0.0, (w.x, w.y)));
                    }
                    w.person = p;
                }
                None => {
                    w.person.interns.clear();
                    if !w.leaves() {
                        w.path = self.plan.route((w.x, w.y), w.spot.filter(|_| w.path.is_empty()), Spot::Door);
                        w.spot = Some(Spot::Door);
                    }
                }
            }
        }
        let (x, y) = self.plan.at(Spot::Door);
        for person in order.iter().filter_map(|id| people.remove(id)) {
            let shirt = colour_of(accounts, &person.account);
            let look = Look::new(hash(&person.id), shirt);
            let (path, floats) = (VecDeque::new(), vec![]);
            self.workers.push(Worker {
                person,
                look,
                shirt,
                x,
                y,
                view: 0,
                path,
                spot: None,
                floats,
                papers: 0,
                ring: (0.0, 0.0),
                party: None,
                speed: 0.0,
                step: 0.0,
                upright: 1.0,
                busy: (Arm::Keys, 0.0),
            });
        }
        for w in &mut self.workers {
            sync_floats(w, &self.accounts, self.opened, self.plan.style);
        }
        let mut net = Net::new(&news.machines, &news.links);
        for w in self.workers.iter().filter(|w| !w.leaves() && wants_desk(&w.person.state)) {
            if let Some(place) = net.places.iter_mut().find(|p| p.id == w.person.machine) {
                place.staff.push((hash(&w.person.id), w.shirt));
                place.busy |= w.person.state != State::NeedsYou;
            }
        }
        if net != self.net {
            (self.net, self.stale) = (net, true);
        }
        self.seat_all();
        if !self.opened {
            self.opened = true;
            self.snap();
        }
    }

    /// Give everybody a place: a desk to work, a sofa to rest. Who has a place keeps it.
    fn seat_all(&mut self) {
        let need = self.need();
        let changed = self.plan.board.is_some() != need.board
            || self.plan.shelf.as_ref().map(|s| (s.count, s.me)) != need.machines
            || self.plan.docks.iter().map(|t| t.count).ne(need.sets.iter().copied())
            || self.plan.tables.iter().map(|t| (t.benches, t.colour)).ne(need.tables.iter().copied());
        if changed || need.desks > self.plan.regular || need.sofas > self.plan.sofas() {
            let mut next = need;
            if next.sofas > self.plan.sofas() {
                next.desks += 1;
            }
            self.build(Plan::fit(self.screen, next, self.plan.style));
        }
        let plan = &self.plan;
        // Team desks follow the regular desks in the same order as their leaders.
        let mut tables = plan.tables.iter().enumerate();
        for w in self.workers.iter_mut().filter(|w| !w.leaves()) {
            if w.benches() > 0 && wants_desk(&w.person.state) {
                // Who is just ready next to the boss hands in its paper, and does not go along.
                let brings = |f: &&Float| f.chair.is_some() && matches!(f.end, Some((true, 0.0)));
                w.papers += w.floats.iter().filter(brings).count() as i32;
                w.floats.retain(|f| f.chair.is_none() || f.end.is_none());
                let (i, table) = tables.next().unwrap();
                let desk = Spot::Desk(plan.regular + i as i32);
                w.spot = Some(desk);
                w.path.clear();
                w.view = 0;
                (w.x, w.y) = plan.at(desk);
                for (n, f) in w.floats.iter_mut().filter(|f| f.end.is_none()).enumerate() {
                    (f.seated, f.chair, f.was) = (true, None, None);
                    (f.x, f.y) = table.seat(n);
                    (f.vx, f.vy) = (0.0, 0.0);
                }
            } else {
                for f in &mut w.floats {
                    if f.seated {
                        f.seated = false;
                        (f.x, f.y) = (w.x, w.y - 18.0);
                        f.age = 0.0;
                    }
                }
            }
        }
        for desk in [true, false] {
            let place = |n: usize| if desk { Spot::Desk(n as i32) } else { Spot::Sofa(n as i32) };
            let seats = if desk { plan.regular } else { plan.sofas() } as usize;
            let mut group: Vec<&mut Worker> = self
                .workers
                .iter_mut()
                .filter(|w| !w.leaves() && wants_desk(&w.person.state) == desk && (!desk || w.benches() == 0))
                .collect();
            group.sort_by_key(|w| {
                let urgent = matches!(w.person.state, State::NeedsYou | State::Failed | State::Done { unread: true });
                (!urgent, if desk { !w.at_desk() as i64 } else { -w.person.since })
            });
            let mut free: Vec<Spot> = (0..seats).map(place).collect();
            let (sits, standing): (Vec<_>, Vec<_>) =
                group.into_iter().partition(|w| w.spot.is_some_and(|s| free.contains(&s)));
            free.retain(|s| !sits.iter().any(|w| w.spot == Some(*s)));
            // You read the result: now it can play, when a game is free. The others sit down.
            let plays = |w: &Worker| w.person.state == State::Done { unread: false };
            let bored = sits.into_iter().filter(|w| plays(w) && w.spot.is_some_and(|s| !plan.is_fun(s)));
            let anything = standing.into_iter().map(|w| (w, Some(0)));
            for (w, other) in anything.chain(bored.map(|w| (w, None))) {
                // In the station who sleeps needs the room for a pod.
                let lies = plan.style == Style::Station && matches!(w.person.state, State::Napping(_));
                let bed = |s: &Spot| matches!(s, Spot::Sofa(i) if matches!(plan.rest(*i), Rest::Chat(_)));
                let best = free.iter().position(|s| lies && bed(s));
                let best = best.or_else(|| free.iter().position(|s| plan.is_fun(*s) == plays(w)));
                let Some(to) = best.or(other).map(|n| free.remove(n)) else { continue };
                w.path = plan.route((w.x, w.y), w.spot.filter(|_| w.path.is_empty()), to);
                w.spot = Some(to);
                if !desk {
                    w.papers = 0;
                }
            }
        }
        if changed {
            self.snap();
        }
    }

    /// Put everybody in place at once, without a walk.
    fn snap(&mut self) {
        for w in &mut self.workers {
            let Some(spot) = w.spot else { continue };
            let (x, y) = (w.x, w.y);
            (w.x, w.y) = self.plan.at(spot);
            (w.view, w.path) = (self.plan.view(spot), VecDeque::new());
            if self.plan.style == Style::Station && w.works() {
                w.ring = station::port(&self.plan, w);
            }
            for f in &mut w.floats {
                (f.x, f.y) = (f.x + w.x - x, f.y + w.y - y);
            }
            (w.speed, w.upright) = (0.0, w.stands(&self.plan) as i32 as f32);
        }
        let seat = self.lap();
        self.cat = Cat { seat, away: seat.is_some(), ..Cat::default() };
        (self.cat.x, self.cat.y) = seat.unwrap_or_default();
    }

    /// The place on the floor next to who waits for you the longest, when that is too long.
    fn lap(&self) -> Option<(f32, f32)> {
        let waits = |w: &&Worker| w.calls() && w.person.since > 0;
        let first = self.workers.iter().filter(waits).min_by_key(|w| (w.person.since, &w.person.id))?;
        if self.now - first.person.since < LONG {
            return None;
        }
        // On the free side, and in front of the desk when it stands behind one.
        let (dx, dy) = if self.plan.style == Style::Station {
            [(3.0, 17.0), (3.0, 5.0), (18.0, 5.0), (-18.0, 5.0)]
        } else {
            // With an intern on that side it sits at the other foot.
            let side = if first.floats.iter().any(|f| f.chair == Some(1)) { (-7.0, 9.0) } else { (24.0, 8.0) };
            [(-20.0, 20.0), self.plan.style.of(side, (-20.0, 3.0)), (18.0, 7.0), (-18.0, 7.0)]
        }[first.view as usize];
        Some((first.x + dx, first.y + dy))
    }

    /// Where the robot is, and if it goes to the left: one way, a long rest, and back.
    fn robot(&self) -> (f32, bool) {
        if self.plan.style == Style::Station {
            // It rests at the tunnel, so that the cat on it is not next to somebody who does not wait.
            // It does not go through a module.
            let (home, long) = (station::TUNNEL - 9.0, (station::free_deck(&self.plan) - 36) as f32);
            if long < 24.0 {
                return (home, false);
            }
            let at = (self.slow() * 2.0 % (4.0 * long as f64)) as f32;
            return (home + if at < long { at } else { (2.0 * long - at).max(0.0) }, at >= long);
        }
        let long = (self.plan.w - CORRIDOR - 34).max(1) as f32;
        let at = (self.slow() * 2.0 % (4.0 * long as f64)) as f32;
        let left = at >= 2.0 * long;
        (CORRIDOR as f32 + 8.0 + if left { long - (at - 2.0 * long).min(long) } else { at.min(long) }, left)
    }

    /// The floor under the robot.
    fn lane(&self) -> i32 {
        if self.plan.style == Style::Station {
            // In front of the desks of the last deck, and above its edge.
            return self.plan.lounge_y - LANE + 2;
        }
        self.plan.lounge_y - self.plan.style.of(10, 4)
    }

    fn move_cat(&mut self, dt: f32) {
        let (seat, (robot, left), lane) = (self.lap(), self.robot(), self.lane() as f32);
        let ride = robot + 9.0;
        // Not through the big plant in the corner.
        let hall = if self.plan.style == Style::Station { self.plan.style.hall() } else { CORRIDOR as f32 - 3.0 };
        let cat = &mut self.cat;
        if seat != cat.seat {
            cat.seat = seat;
            if !cat.away {
                (cat.x, cat.y, cat.away) = (ride, lane, true);
            }
            // As people do: along the desks of a row, and through the corridor to another row.
            let (x, y) = seat.unwrap_or((hall, lane));
            let side = if (cat.y - y).abs() < 5.5 { cat.x } else { hall };
            cat.path = [(side, cat.y), (side, y), (x, y)].into();
            if self.plan.style == Style::Station && side == hall {
                let gates = [cat.y, y].map(|y| (hall, station::gate(&self.plan, y)));
                cat.path = [(hall + 12.0, cat.y), gates[0], gates[1], (hall + 12.0, y), (x, y)].into();
            }
        }
        let mut step = 34.0 * dt;
        cat.step = (cat.step + step / 13.0).fract();
        while let Some(&(tx, ty)) = cat.path.front() {
            let (dx, dy) = (tx - cat.x, ty - cat.y);
            let far = dx.abs() + dy.abs();
            if dx.abs() > 0.01 {
                cat.left = dx < 0.0;
            }
            if far > step {
                (cat.x, cat.y) = (cat.x + dx / far * step, cat.y + dy / far * step);
                return;
            }
            step -= far;
            (cat.x, cat.y) = (tx, ty);
            cat.path.pop_front();
        }
        if cat.away && cat.seat.is_none() {
            // Back in the lane: the robot is slower.
            let dx = ride - cat.x;
            cat.left = if dx.abs() > step { dx < 0.0 } else { left };
            cat.x += dx.clamp(-step, step);
            cat.away = dx.abs() > step;
        }
    }

    /// Screen size in pixels. Cheap when nothing changed.
    pub fn resize(&mut self, w: i32, h: i32) {
        if (w, h) != self.screen && w > 0 && h > 0 {
            self.screen = (w, h);
            self.build(Plan::fit(self.screen, self.need(), self.plan.style));
            self.seat_all();
            self.snap();
        }
    }

    /// Paint the office in this style from now on.
    pub fn set_style(&mut self, style: Style) {
        if style != self.plan.style {
            // Only one style has its pictures in memory.
            (self.pixels, self.room) = (None, Canvas::new(1, 1));
            for w in &mut self.workers {
                w.party = None; // It is on the old floor.
                // Only the studio has chairs for the interns. Who was on the way out has brought its paper.
                w.floats.retain(|f| f.chair.is_none() || f.end.is_none_or(|e| e.1 == 0.0));
                for f in &mut w.floats {
                    (f.chair, f.was, f.age) = (None, None, f32::INFINITY);
                }
            }
            self.build(Plan::fit(self.screen, self.need(), style));
            self.seat_all();
            self.snap();
        }
    }

    /// Active interns always have a boss at a desk.
    fn need(&self) -> Need {
        let sets = self.limits.chunk_by(|a, b| a.0.account == b.0.account).map(|set| set.len()).collect();
        let machines = Some((self.net.places.len(), self.net.me)).filter(|m| m.0 > 0);
        let mut need = Need { sets, board: self.tokens.is_some(), machines, ..Need::default() };
        for w in self.workers.iter().filter(|w| !w.leaves()) {
            if wants_desk(&w.person.state) {
                let benches = w.benches();
                if benches > 0 {
                    need.tables.push((benches, w.shirt));
                } else {
                    need.desks += 1;
                }
            } else {
                need.sofas += 1;
            }
        }
        need
    }

    fn build(&mut self, plan: Plan) {
        let retained = self.plan.regular.min(plan.regular);
        self.plan = plan;
        self.plans += 1;
        self.roomy_for = 0;
        self.stale = true;
        // Old team indices can now refer to another desk or lie outside the room.
        for w in &mut self.workers {
            if matches!(w.spot, Some(Spot::Desk(i)) if i >= retained) {
                w.spot = None;
                w.path.clear();
            }
        }
        self.snap();
    }

    // ── Movement ────────────────────────────────────────────────

    /// Does somebody work? Not when T3 Code cannot be read: the office on the screen is old then.
    #[cfg(target_os = "macos")]
    pub fn somebody_works(&self) -> bool {
        self.problem.is_none() && self.workers.iter().any(|w| matches!(w.person.state, State::Working(_)))
    }

    /// Does something move that needs all steps on the screen? Without weight a ball is slow.
    #[cfg(any(target_os = "macos", test))]
    pub fn lively(&self) -> bool {
        let soft = self.plan.style != Style::Pixel;
        let busy = |w: &Worker| {
            let rises = soft && w.upright != w.stands(&self.plan) as i32 as f32;
            !w.path.is_empty()
                || rises
                || w.party.is_some()
                || w.floats.iter().any(Float::moves)
                || self.plan.style == Style::Studio && self.game(w).is_some_and(|(game, _)| game.on())
        };
        let strolls = !self.cat.path.is_empty() || (self.cat.away && self.cat.seat.is_none());
        let fades = self.focus.1 != self.machine().is_some() as i32 as f32;
        strolls || fades || self.workers.iter().any(|w| w.spot.is_some() && busy(w))
    }

    /// The steps of one picture. Who sits and works moves a little: for that one half of the steps is enough.
    #[cfg(any(target_os = "macos", test))]
    pub fn pace(&self) -> u64 {
        match self.plan.style {
            _ if self.lively() => 1,
            Style::Pixel if self.mouse.is_some() => CALM / 2, // The card must come fast.
            Style::Pixel => CALM,
            _ => SMALL_STEPS,
        }
    }

    /// The game that somebody plays with a ball, and at which end of the table when there are two.
    fn game(&self, w: &Worker) -> Option<(Game, Option<i64>)> {
        let Some(Spot::Sofa(i)) = w.spot.filter(|_| w.plays()) else { return None };
        let slow = self.plan.style == Style::Station;
        match self.plan.rest(i) {
            Rest::Pong(half) if self.partner(half, i) => {
                let right = half == Half::Right;
                let table = (i - right as i32) as u64;
                Some((Game::at(self.time, if slow { 2.1 } else { 1.25 }, table), Some(right as i64)))
            }
            Rest::Pong(_) => Some((Game::at(self.time, if slow { 2.6 } else { 0.95 }, i as u64), None)),
            Rest::Solo if slow => Some((Game::at(self.time, 2.6, i as u64), None)),
            _ => None,
        }
    }

    /// One step: the time of one picture while something moves.
    pub fn tick(&mut self, unix: i64) {
        let dt = 1.0 / STEPS_PER_SECOND as f32;
        self.steps += 1;
        self.time = self.steps as f64 / STEPS_PER_SECOND as f64;
        if unix != self.now {
            (self.now, self.turned) = (unix, self.time);
        }
        // Use a larger unit again, but only with a free desk and when the office is calm for a while.
        if self.steps.is_multiple_of(STEPS_PER_SECOND) {
            let need = self.need();
            let roomy = Need { desks: need.desks + 1, sofas: need.sofas + 1, ..need };
            let better = Plan::fit(self.screen, roomy, self.plan.style);
            // In the station the sky gets the room of an empty part of the lounge again.
            let sky = self.plan.style == Style::Station
                && better.lounge_rows < self.plan.lounge_rows
                && better.regular == self.plan.regular;
            let fits = better.zoom > self.plan.zoom
                || (better.zoom == self.plan.zoom && (better.w < self.plan.w || better.w == self.plan.w && sky));
            self.roomy_for = if fits { self.roomy_for + 1 } else { 0 };
            if self.roomy_for >= 60 {
                self.build(better);
                self.seat_all();
                self.snap();
            }
        }
        let in_station = self.plan.style == Style::Station;
        let outside = if in_station { station::outside(&self.plan, &self.workers) } else { HashMap::new() };
        let games: Vec<_> = self.workers.iter().map(|w| self.game(w)).collect();
        for (w, game) in self.workers.iter_mut().zip(games) {
            w.walk(&self.plan, dt);
            if self.plan.style != Style::Pixel {
                w.stir(&self.plan, game, self.steps, dt);
            } else {
                w.upright = 1.0; // Its people stand up at once.
            }
            w.party = w.party.map(|(t, at)| (t + dt, at)).filter(|(t, _)| *t < PARTY);
            float_on(w, &self.plan, &outside, self.time, dt);
            // The pixel style has no small movements: it paints these at once.
            let doing = if self.plan.style == Style::Pixel { vec![] } else { w.at_benches(self.time) };
            for (f, bench) in w.floats.iter_mut().zip(doing) {
                let seed = hash(&f.intern.id);
                if (self.steps + seed).is_multiple_of(SMALL_STEPS) {
                    let types = !on_paper(f.intern.act) && has_work(f.intern.act) && bench == Bench::Works;
                    let aside = f.look.stir.aside.go(bench, SMALL_STEPS as f32 * dt);
                    f.look.stir = Stir { aside, ..Stir::at_work(self.time, seed, types) }.round(self.plan.fine);
                }
            }
        }
        self.workers.retain(|w| !(w.leaves() && w.path.is_empty()));
        self.move_cat(dt);
        match self.machine() {
            Some(n) => self.focus = (n, (self.focus.1 + dt / FADES).min(1.0)),
            None => self.focus.1 = (self.focus.1 - dt / FADES).max(0.0),
        }
    }

    /// The machine under the mouse. Somebody in front of it comes first.
    fn machine(&self) -> Option<usize> {
        let at = self.unit(self.mouse?);
        let n = self.plan.shelf.as_ref()?.hit(at)?;
        self.under(at).is_none().then_some(n)
    }

    /// With the mouse on a machine you see who is there. But who needs you is never in the dark.
    fn in_sight(&self, w: &Worker) -> bool {
        let here = |p: &shelf::Place| p.id == w.person.machine;
        self.focus.1 == 0.0 || w.person.state == State::NeedsYou || self.net.places.get(self.focus.0).is_some_and(here)
    }

    /// How dark the rest of the office is then.
    fn shade(&self) -> Rgb {
        alpha(0xFF070B14, 0.62 * ease(self.focus.1))
    }

    // ── Paint ───────────────────────────────────────────────────

    /// Paint the office, and say if the picture is another one than the last.
    pub fn paint(&mut self, c: &mut Canvas, unix: i64) -> bool {
        let mut new = std::mem::take(&mut self.stale);
        // There are more pictures than seconds.
        if self.clock.0 != unix {
            let local = crate::local(unix);
            let today = (Sun::at(local), Season::at(local), season::drinks(local));
            new |= today != (self.sun, self.season, self.drinks);
            (self.clock, (self.sun, self.season, self.drinks)) = ((unix, local), today);
        }
        let ((sun, season, drinks), local) = ((self.sun, self.season, self.drinks), self.clock.1);
        let (plan, workers) = (&self.plan, &self.workers);
        let places = (0..plan.desks()).map(Spot::Desk).chain((0..plan.sofas()).map(Spot::Sofa));
        new |= renew(&mut self.used, places.filter(|s| workers.iter().any(|w| w.spot == Some(*s))));
        new |= renew(&mut self.calls, workers.iter().filter(|w| w.calls()).filter_map(|w| w.spot));
        // The television is on for each person who sits there.
        let watches = |w: &Worker| {
            w.path.is_empty() && matches!(w.spot, Some(Spot::Sofa(i)) if matches!(plan.rest(i), Rest::Tv(_)))
        };
        new |= renew(&mut self.plays, workers.iter().filter(|w| w.plays() || watches(w)).filter_map(|w| w.spot));
        new |= renew(&mut self.naps, workers.iter().filter(|w| w.naps()).filter_map(|w| w.spot));
        // An intern in front of a desk lamp: only a bit of the lamp would come out behind its head.
        let hides = |f: &Float| f.chair == Some(0) && f.end.is_none() && f.age >= COMES;
        let helped = workers.iter().filter(|w| w.view == 0 && w.works() && w.floats.iter().any(hides));
        new |= renew(&mut self.helped, helped.filter_map(|w| w.spot));
        if self.plan.style == Style::Pixel {
            let mut art = self.pixels.take().unwrap_or_else(|| Box::new(pixel::Art::new()));
            let changed = art.paint(self, c, unix, new);
            self.pixels = Some(art);
            return changed;
        }
        let size = (self.plan.w, self.plan.h, self.plan.fine);
        if new {
            let (plan, limits, tokens) = (&self.plan, &self.limits, (self.tokens.as_ref(), &self.net));
            let used = [&self.used, &self.calls, &self.plays, &self.naps].map(Vec::as_slice);
            let (today, news) = ((sun, season, drinks), (self.newer, self.asleep));
            self.room.again(size, None, |c| match plan.style {
                Style::Studio => {
                    room::paint(c, plan, today, [used[0], used[1], used[2], &self.helped], news, limits, tokens)
                }
                Style::Station => station::room(c, plan, today, used, news, limits, tokens),
                Style::Pixel => unreachable!("it has its own room"),
            });
        }
        c.again(size, Some(&self.room), |c| match self.plan.style {
            Style::Studio => self.paint_over(c, unix, local),
            Style::Station => self.paint_station(c, unix, local),
            Style::Pixel => unreachable!("it is painted above"),
        })
    }

    /// All that can change without a new room.
    fn paint_over(&self, c: &mut Canvas, unix: i64, local: i64) {
        let season = self.season;
        let cuckoo = (0..CUCKOO).contains(&(unix - self.routine));
        room::alive(c, &self.plan, season, &self.plays, (local, self.slow()), cuckoo);
        for dock in &self.plan.docks {
            dock.marks(c, &self.limits, unix);
        }
        if let Some(s) = &self.plan.shelf {
            shelf::alive(c, s, &self.net, self.slow());
        }

        let mut order: Vec<&Worker> = self.workers.iter().filter(|w| w.spot.is_some()).collect();
        order.sort_by(|a, b| a.y.total_cmp(&b.y));
        if order.iter().any(|w| w.x < CORRIDOR as f32 && w.y < self.plan.at(Spot::Door).1 + 14.0) {
            room::door(c, &self.plan, true);
        }
        for w in &order {
            // The chair of who is on the way to it, or who just got up.
            match w.spot.filter(|_| !w.path.is_empty()) {
                Some(Spot::Desk(i)) => {
                    let front = if self.plan.faces(i) == 0 { room::front(self.plan.desk(i)) } else { (0, 0, 0, 0) };
                    c.behind(front, |c| room::empty_chair(c, &self.plan, i));
                }
                Some(Spot::Sofa(i)) => {
                    let (x, y) = self.plan.at(Spot::Sofa(i));
                    c.in_light(|c| match self.plan.rest(i) {
                        Rest::Tv(_) => room::pouf(c, x, y),
                        Rest::Solo => room::stool(c, x, y),
                        Rest::Race => room::race_seat(c, x, y),
                        _ => {}
                    });
                }
                _ => {}
            }
        }
        if self.focus.1 > 0.0 {
            let (sight, dark): (Vec<_>, Vec<_>) = order.into_iter().partition(|w| self.in_sight(w));
            self.paint_all(c, &dark, !self.cat.away);
            self.darken(c, shelf::paint_one);
            self.paint_all(c, &sight, self.cat.away);
        } else {
            self.paint_all(c, &order, true);
        }
        self.paint_notes(c, unix);
    }

    /// Everything is darker now, but not the machine under the mouse. `one` paints it again.
    fn darken(&self, c: &mut Canvas, one: impl FnOnce(&mut Canvas, &Shelf, &Net, usize, f32)) {
        let (w, h) = (self.plan.w as f32, self.plan.h as f32);
        c.fill(&Shape::rect(0.0, 0.0, w, h), self.shade());
        if let Some(s) = self.plan.shelf.as_ref().filter(|s| self.focus.0 < s.count) {
            one(c, s, &self.net, self.focus.0, self.sun.light());
        }
    }

    /// These people with their interns, from the back to the front, and the robot and the cat when `pets`.
    fn paint_all(&self, c: &mut Canvas, order: &[&Worker], pets: bool) {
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
            for (was, seen) in w.floats.iter().filter_map(Float::left).filter(|(was, _)| was.chair.is_none()) {
                let place = (was.x as i32 - 24, was.y as i32 - 48, 48, 74);
                let key = number(("left", &was.intern.id, self.steps, was.look.stir.bits()));
                c.same(format_args!("{key}"), |c| {
                    c.fade(place, seen, |c| self.paint_float(c, was));
                });
            }
            for f in w.floats.iter().filter(|f| f.chair.is_none()) {
                let (at, hangs, moves) = (self.still(f), self.hangs(f), if f.moves() { self.steps } else { 0 });
                let key = number(("intern", f.key(), f.seated, moves, bits(at), bits(hangs)));
                c.same(format_args!("{key}"), |c| {
                    let seen = if f.left().is_some() { f.came() } else { 1.0 };
                    c.fade((f.x as i32 - 24, f.y as i32 - 48, 48, 74), seen, |c| self.paint_float(c, f));
                });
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
                    c.fill(&Shape::rect(px, py, wide as f32 * 0.7, 1.6), CONFETTI[n % CONFETTI.len()]);
                }
            }
        }
    }

    /// The place in the room at a pixel of the screen.
    fn unit(&self, (x, y): (i32, i32)) -> (i32, i32) {
        ((x as f32 / self.plan.zoom) as i32, (y as f32 / self.plan.zoom) as i32)
    }

    /// The time for what moves slowly by itself: see `SMALL_STEPS`.
    fn slow(&self) -> f64 {
        (self.steps / SMALL_STEPS * SMALL_STEPS) as f64 / STEPS_PER_SECOND as f64
    }

    /// The clock of everything that always moves. One half of the seeds steps half a second later, so
    /// that not all things change at the same time.
    fn second(&self, seed: u64) -> i64 {
        (self.time + (seed % 2) as f64 / 2.0) as i64
    }

    /// A counter that steps every `seconds`, out of phase per person.
    fn beat(&self, seconds: f64, seed: u64) -> i32 {
        ((self.time / seconds + (seed % 7) as f64 * 0.37) as i64 % 2) as i32
    }

    /// A robot that cleans the floor, and mostly the cat on it.
    fn paint_robot(&self, c: &mut Canvas) {
        let ((x, left), y) = (self.robot(), self.lane() as f32);
        let x = self.whole(x + 9.0);
        c.haze((x - 9.0, y - 0.6, 18.0, 1.8), 0.9, 2.6, 0x90060A14);
        c.in_soft_light(|c| {
            c.fill(&Shape::disc(x, y - 1.4, 10.4, 2.7), 0xFF58646E);
            c.fill(&Shape::disc(x, y - 2.8, 10.4, 2.7), Paint::Across(x - 10.4, 0xFFDADDDA, x + 10.4, 0xFFA3ACB0));
            c.fill(&Shape::disc(x, y - 3.0, 8.0, 1.9), 0xFFC2C8C8);
            if !self.cat.away {
                let pen = &mut Pen::new(c, x, y - 2.8);
                props::cat(&mut pen.scale(if left { -CAT } else { CAT }, CAT), true, 0.0, self.tail(), self.season);
            }
        });
        c.fill(&Shape::disc(if left { x - 8.0 } else { x + 8.0 }, y - 1.2, 0.5, 0.4), 0xFF9BD0B4);
    }

    /// The tail of the cat goes up or down, and rests there.
    fn tail(&self) -> f32 {
        self.whole(0.5 + drift(self.slow(), 3.4, 5))
    }

    /// The cat on the floor: it walks, or it sits next to somebody and looks at you.
    fn paint_cat(&self, c: &mut Canvas) {
        let (x, y) = (self.cat.x, self.cat.y);
        c.haze((x - 6.0, y - 1.0, 12.0, 1.8), 0.9, 2.0, 0x80060A14);
        c.in_soft_light(|c| {
            let pen = &mut Pen::new(c, x, y);
            if !self.cat.path.is_empty() || self.cat.seat.is_none() {
                let step = self.cat.step * std::f32::consts::TAU;
                let way = if self.cat.left { -CAT } else { CAT };
                props::cat(&mut pen.scale(way, CAT), false, step, self.tail(), self.season);
            } else {
                props::waiting_cat(&mut pen.scale(CAT, CAT), self.tail(), self.season);
            }
        });
    }

    fn paint_person(&self, c: &mut Canvas, w: &Worker) {
        let seed = hash(&w.person.id);
        // The threads go behind the head, and to the belt: so they do not cross another intern.
        let mut thread = |f: &Float, seen: f32| {
            let to = self.belt(f);
            let from = boss_of(f, w).map_or(w.hand(Style::Studio, f.x), |b| self.belt(b));
            // Dark against a bright window, and light at night.
            let ink = alpha(mix(0xFFD5D8D0, 0xFF3E4A55, self.sun.light()), 0.85 * seen);
            c.thread(from, to, 1.4, 0.45, ink);
        };
        for f in w.floats.iter().filter(|f| f.end.is_none() && !f.seated) {
            if f.chair.is_none() {
                thread(f, if f.left().is_some() { f.came() } else { 1.0 });
            }
            if let Some((was, seen)) = f.left().filter(|(was, _)| was.chair.is_none()) {
                thread(was, seen);
            }
        }
        self.paint_whole_person(c, w, seed);
        for (f, left) in w.floats.iter().flat_map(|f| [Some((f, 1.0)), f.left()]).flatten() {
            let Some(chair) = f.chair else { continue };
            // The papers of the boss are in the place of its own one.
            let reads = w.papers > 0 && f.view.0 == chair as i32;
            let seen = f.seen() * left;
            let key = ("help", f.key(), bits((f.x, f.y)), f.view.0, bits((f.view.1, seen)), chair, reads);
            c.same(format_args!("{}", number(key)), |c| {
                // It comes from the side where the boss is not.
                let x = f.x - f.view.1 * 3.0 * (1.0 - seen);
                c.fade((x as i32 - 15, f.y as i32 - 48, 31, 54), seen, |c| self.paint_helper(c, f, x, reads));
            });
        }
    }

    /// An intern in its chair at `x`. `reads`: it does so in the papers of the boss.
    fn paint_helper(&self, c: &mut Canvas, f: &Float, x: f32, reads: bool) {
        const SIZE: f32 = 0.85;
        let (y, (view, to)) = (f.y, f.view);
        // The first one looks at what the boss does, and the other one at its own work.
        let looks = f.chair == Some(0);
        let turn = if looks { to } else { 1.0 };
        let asks = f.intern.needs_you && f.end.is_none();
        let laptop = asks || has_work(f.intern.act) && !on_paper(f.intern.act);
        let paper = !laptop && on_paper(f.intern.act) && !reads;
        let body = |c: &mut Canvas, view: i32| {
            let pose = if looks { Pose::Aside(view) } else { Pose::Desk(view) };
            c.in_soft_light(|c| f.look.paint(&mut Pen::new(c, x, y).scale(turn * SIZE, SIZE), pose, Arm::Keys));
        };
        let sheet = |c: &mut Canvas, x: f32, y: f32| {
            c.fill(&Shape::poly(&[(x - 3.4, y + 3.2), (x - 2.8, y), (x + 2.8, y), (x + 3.4, y + 3.2)]), 0xFFC4C4BC);
            let lines = Shape::line(&[(x - 1.8, y + 1.0), (x + 1.8, y + 1.0)], 0.35);
            c.fill(&lines.and(Shape::line(&[(x - 2.0, y + 2.1), (x + 1.0, y + 2.1)], 0.35)), 0xFF7E888C);
        };
        // Who needs you has the same screen as a boss who does.
        let alarm = |top: f32, end: f32| Paint::Down(top, 0xFFFFC05A, end, 0xFFF09A2C);
        if view == 0 {
            // The desk hides the chair.
            c.behind(room::front(((x + to * 20.5) as i32, y as i32 + 12)), |c| body(c, 0));
            if !laptop {
                let near = if paper { 3.0 } else { 0.9 };
                c.in_soft_light(|c| f.look.forearms(&mut Pen::new(c, x, y).scale(turn * SIZE, SIZE), near));
            }
            c.in_light(|c| {
                if laptop {
                    c.haze((x - 5.6, y - 5.4, 11.2, 1.0), 0.5, 1.2, 0x8C060A14);
                    c.fill(&Shape::round(x - 5.7, y - 6.3, 11.4, 1.0, 0.4), 0xFF6E7983);
                    let lid = Shape::corners(x - 5.3, y - 13.2, 10.6, 7.2, [0.7, 0.7, 0.2, 0.2]);
                    if asks {
                        return c.bright(|c| {
                            c.fill(&lid, alarm(y - 13.2, y - 6.0));
                            screen::ask(&mut Pen::new(c, x, y - 9.6).scale(0.62, 0.62));
                        });
                    }
                    c.fill(&lid, Paint::Down(y - 13.2, 0xFFA3AEB6, y - 6.0, 0xFF75818B));
                    screen::sticker(&mut Pen::new(c, x, y - 9.6).scale(0.78, 0.78), f.intern.act, f.look.shirt);
                } else if paper {
                    sheet(c, x, y - 8.6);
                }
            });
            if asks {
                c.shine((x, y - 10.0), (13.0, 11.0), room::AMBER, 0.12);
            } else if laptop {
                c.shine((x, y - 17.0), (8.5, 8.5), screen::glow(Some(f.intern.act)), 0.11);
            }
        } else {
            // On the desk in front of it, and not at the things of the boss. At a table for two that is
            // also in front of the foot of the monitor.
            let (up, aside) = if view == 1 {
                (y - 2.0, (x - to * 3.4).clamp(f.desk - 22.6, f.desk + 22.6) - x)
            } else {
                (y + 1.8, -to * 5.6)
            };
            c.in_light(|c| {
                if laptop {
                    let x = x + if view == 1 { aside } else { 0.0 };
                    c.haze((x - 5.4, up - 22.0, 10.8, 2.0), 0.6, 1.2, 0x70060A14);
                    let keys = [(x - 5.0, up - 22.6), (x + 5.0, up - 22.6), (x + 5.6, up - 20.2), (x - 5.6, up - 20.2)];
                    c.fill(&Shape::poly(&keys), 0xFF8A969E);
                } else if paper {
                    sheet(c, x + aside, y - 23.0);
                }
                room::small_chair_foot(c, x, y, SIZE);
            });
            if laptop {
                let x = x + if view == 1 { aside } else { 0.0 };
                c.fill(&Shape::round(x - 5.0, up - 29.4, 10.0, 6.8, 0.6), 0xFF2A333E);
                let (screen, ink) = (Shape::rect(x - 4.4, up - 28.8, 8.8, 5.6), screen::glow(Some(f.intern.act)));
                if asks {
                    c.fill(&screen, alarm(up - 28.8, up - 23.2));
                    screen::ask(&mut Pen::new(c, x, up - 26.0).scale(0.5, 0.5));
                    c.shine((x, up - 27.0), (13.0, 11.0), room::AMBER, 0.3);
                } else {
                    c.fill(&screen, 0xFF22303C);
                    for (n, long) in [6.4, 4.0, 7.2].into_iter().enumerate() {
                        c.fill(&Shape::rect(x - 3.6, up - 27.9 + n as f32 * 1.4, long, 0.5), alpha(ink, 0.75));
                    }
                    c.shine((x, up - 27.0), (10.0, 9.0), ink, 0.10);
                }
            }
            body(c, 1);
            c.in_light(|c| room::small_chair(c, x, y, 1, SIZE));
        }
    }

    /// All that the picture of a body depends on, with the chair. What is on the desk has a key of its own.
    fn person_key(&self, w: &Worker, seed: u64) -> u64 {
        // The ball is a part of who plays at the left, or alone.
        let game = self.game(w).map(|(game, side)| (side, if game.busy() { self.steps } else { 0 }));
        let state = match w.person.state {
            State::Working(act) => (0, act as u8),
            State::Done { unread } => (1, unread as u8),
            State::NeedsYou => (2, 0),
            State::Failed => (3, 0),
            State::Napping(_) => (4, 0),
        };
        // `busy` never holds a bat, and only the card says when a nap ends.
        number((
            (self.plans, seed, w.spot, w.view, bits((w.x, w.y)), w.shirt),
            (state, game, w.path.is_empty()),
            (w.look.stir.bits(), w.upright.to_bits(), discriminant(&w.busy.0), bits((w.help(0), w.help(1)))),
        ))
    }

    fn paint_whole_person(&self, c: &mut Canvas, w: &Worker, seed: u64) {
        let (x, y) = (w.x, w.y);
        // Who stands in front of the desk is also in front of what lies on it.
        let before = w.calls() && w.view == 1;
        if before {
            self.paint_things(c, w, seed);
        }
        c.same(format_args!("person {}", self.person_key(w, seed)), |c| {
            // Who is behind a desk: the desk stays in front of the person.
            let near = |i: &i32| {
                let (dx, dy) = self.plan.desk(*i);
                self.plan.faces(*i) == 0 && (dx - x as i32).abs() < 38 && y as i32 == dy - 12
            };
            let desk = (0..self.plan.desks()).find(near).map_or((0, 0, 0, 0), |i| room::front(self.plan.desk(i)));
            c.behind(desk, |c| {
                c.in_soft_light(|c| if w.works() { self.paint_worker(c, w) } else { self.paint_guest(c, w, seed) });
            });
        });
        if w.works() && !before {
            self.paint_things(c, w, seed);
        }
    }

    /// Somebody who walks, or who is in the lounge.
    fn paint_guest(&self, c: &mut Canvas, w: &Worker, seed: u64) {
        let (x, y) = (w.x, w.y);
        let rests = w.path.is_empty();
        let place = w.spot.filter(|_| rests);
        let rest = place.and_then(|s| if let Spot::Sofa(i) = s { Some((i, self.plan.rest(i))) } else { None });
        let free = w.plays();
        let hold = w.holds(seed, Arm::Result);
        let game = self.game(w);
        let (pose, arm) = match rest.map(|r| r.1) {
            None => (Pose::Stand(w.view.min(2)), Arm::Down),
            Some(Rest::Chat(_)) if w.naps() => (Pose::Nap, Arm::Down),
            Some(Rest::Pong(_)) if free => {
                let swing = game.map_or(0.0, |(game, side)| game.swing(side) * if side.is_some() { 1.0 } else { 0.4 });
                (Pose::Stand(2), Arm::Bat(swing))
            }
            Some(rest) => w.sits(rest, hold),
        };
        let m = if w.view == 3 { -1.0 } else { 1.0 };
        if matches!(pose, Pose::Stand(..)) {
            c.haze((x - 4.6, y - 1.0, 9.2, 1.8), 0.9, 2.4, 0x90060A14);
        }
        if pose == Pose::Nap {
            room::footstool(c, x + m * 17.0, y + 0.6);
        }
        w.look.paint(&mut Pen::new(c, x, y).scale(m, 1.0), pose, arm);
        match rest.map(|r| r.1) {
            Some(Rest::Tv(_)) => room::pouf(c, x, y),
            Some(Rest::Solo) => room::stool(c, x, y),
            Some(Rest::Race) => room::race_seat(c, x, y),
            Some(Rest::Pong(_)) if free => {
                let Some((game, side)) = game else { return };
                // One of the two paints the ball for both: from bat to bat, with a bounce on the table.
                let (at, f) = game.ball();
                let flies = match side {
                    Some(0) if f < 0.72 => (12.0 + at * 52.0, arc(27.0, 23.0, 7.0, f / 0.72)),
                    Some(0) => (12.0 + at * 52.0, arc(23.0, 27.0, 1.2, (f - 0.72) / 0.28)),
                    Some(_) => return,
                    None => (11.0, arc(28.0, 28.0, 7.0, f)),
                };
                // Between two games it is in the other hand.
                let k = game.held();
                let (bx, up) = (flies.0 + (6.8 - flies.0) * k, flies.1 + (22.4 - flies.1) * k + 5.0 * k * (1.0 - k));
                c.fill(&Shape::disc(x + m * bx, y - up, 0.9, 0.9), 0xFFDAD9CF);
            }
            _ => {}
        }
    }

    /// Does somebody play at the other end of the table?
    fn partner(&self, half: Half, i: i32) -> bool {
        let other = if half == Half::Left { i + 1 } else { i - 1 };
        self.workers.iter().any(|o| o.spot == Some(Spot::Sofa(other)) && o.plays())
    }

    /// Somebody in the chair at a desk, or out of it when you must come.
    fn paint_worker(&self, c: &mut Canvas, w: &Worker) {
        let (x, y, view) = (w.x, w.y, w.view);
        if w.calls() {
            // The chair is pushed away.
            let up = ease(w.upright);
            let dx = [15.0, -12.0, -10.0, 10.0][view as usize];
            // Not on the chair of an intern at that side.
            let less = [15.0, -6.0, 0.0, 0.0][view as usize] * w.help(0);
            let dx = (dx - less) * up;
            room::chair_foot(c, x + dx, y - 1.0);
            room::chair(c, x + dx, y - 1.0, if matches!(view, 1 | 2) { 2 } else { 3 });
            let (x, y) = (x + w.aside(self.plan.style).0 * up, y + w.aside(self.plan.style).1 * up);
            c.haze((x - 4.6, y - 1.0, 9.2, 1.8), 0.9, 2.4, 0x90060A14);
            if view != 0 {
                // The lamp is behind: the shadow comes to you.
                let long = [(x - 3.4, y - 1.0), (x + 3.4, y - 1.0), (x + 6.6, y + 17.0), (x - 6.6, y + 17.0)];
                c.fill(&Shape::poly(&long), Paint::Down(y - 1.0, 0x70060A14, y + 17.0, 0x00060A14));
            }
            return w.look.paint(&mut Pen::new(c, x, y), Pose::Stand(0), Arm::Call);
        }
        room::chair_foot(c, x, y);
        if view != 1 {
            room::chair(c, x, y, view);
        }
        let m = if view == 3 { -1.0 } else { 1.0 };
        w.look.paint(&mut Pen::new(c, x, y).scale(m, 1.0), Pose::Desk(view.min(2)), w.busy.0);
        if view == 1 {
            room::chair(c, x, y, 1);
        }
    }

    /// The screen of a worker, and what lies on the desk.
    fn paint_things(&self, c: &mut Canvas, w: &Worker, seed: u64) {
        let (x, y) = (w.x, w.y);
        let act = if let State::Working(act) = w.person.state { Some(act) } else { None };
        let sips = act.is_some() && w.busy.0 == Arm::Mug;
        let team: Vec<Rgb> = team(w).iter().map(|f| tone(self.colour(&f.intern.account))).collect();
        let shirt = w.look.shirt;
        // Only a screen that you see changes with the time.
        let now = if act.is_some() && w.view != 0 { self.second(seed) } else { 0 };
        let key = (
            ("things", seed, w.view, bits((x, y)), shirt, w.papers),
            (act.map(|a| a as u8), now, sips, &team, bits((w.help(0), w.help(1)))),
        );
        c.same(format_args!("{}", number(key)), |c| {
            room::light_up(c, (x, y), w.view, act, shirt, |g| match act {
                Some(act) => screen::paint(g, act, now, seed, shirt, &team),
                None => screen::alarm(g),
            });
            let (toy, desk) = (
                [(-19.0, -3.4), (-21.0, -26.0), (34.0, -23.0), (-34.0, -23.0)][w.view as usize],
                Style::Studio.pile(w.view),
            );
            // Not at the elbow of the first intern.
            let side = 15.0 - 2.0 * w.help(0);
            let (mx, my) = [(11.4, -2.0), (13.0, -24.6), (side, -17.0), (-side, -17.0)][w.view as usize];
            c.in_own_colour(|c| {
                // An intern needs the place of the toy.
                let (tx, ty) = (x + toy.0, y + toy.1);
                let free = 1.0 - w.help(if w.view == 1 { 0 } else { 1 });
                if free > 0.0 {
                    c.fade((tx as i32 - 9, ty as i32 - 18, 18, 22), free, |c| {
                        props::toy(&mut Pen::new(c, tx, ty), seed)
                    });
                }
                for n in 0..w.papers.min(9) {
                    let (px, py) = (x + (desk.0 + n * 5 % 3) as f32 - 4.0, y + desk.1 as f32 - 1.0 - n as f32 * 0.8);
                    let sheet = [(px, py), (px + 1.6, py - 3.0), (px + 9.0, py - 3.0), (px + 8.2, py)];
                    c.fill(&Shape::poly(&sheet), Paint::Down(py - 3.0, 0xFFC9C7BC, py, 0xFFE2E0D6));
                    c.fill(&Shape::rect(px, py, 8.2, 0.4), 0xFF8E8D86);
                }
                if !sips {
                    people::mug(&mut Pen::new(c, x + mx, y + my), 0.0, 0.0, shirt);
                }
            });
        });
    }

    /// What you must know, above the head.
    fn paint_mood(&self, c: &mut Canvas, w: &Worker) {
        if !w.path.is_empty() {
            return;
        }
        let (x, y, t) = (w.x, w.y, self.slow());
        let m = if w.view == 3 { -1.0 } else { 1.0 };
        match w.person.state {
            State::Failed => {
                // It is colder and darker around it.
                c.haze((x - 11.0, y - 44.0, 24.0, 40.0), 8.0, 12.0, 0x3C101A2C);
                let cloud = &mut Pen::new(c, x + m * 2.4, y - 43.0);
                props::cloud(&mut cloud.scale(1.3, 1.2), t);
            }
            State::Napping(_) => {
                // On a dark patch: also by day you see them against the carpet.
                let (left, top) = (x - m * 14.0, y - 41.0);
                c.haze((left - 5.0, top - 5.0, 10.0, 12.0), 5.0, 9.0, 0x6A101A2C);
                // Two of them on their way up: each one comes slowly, and goes away in the air.
                for n in 0..2 {
                    let k = (t / 7.0 + n as f64 * 0.5).fract() as f32;
                    let s = self.whole(1.1 + k * 1.1);
                    let (zx, zy) = (left - m * (k * 9.0 - 3.6) - s, top + 5.0 - k * 13.0);
                    let (zx, zy) = (self.whole(zx + 0.5 * (k * 9.0).sin()), self.whole(zy));
                    let z = [(zx, zy), (zx + 2.4 * s, zy), (zx, zy + 2.6 * s), (zx + 2.4 * s, zy + 2.6 * s)];
                    let seen = ease(k * 5.0) * ease((1.0 - k) * 4.0);
                    c.fill(&Shape::line(&z, 0.95), alpha(0xFFE9EEF0, 0.92 * seen));
                }
            }
            State::Done { unread: false } => {
                // Some music comes out of the piano.
                let Some(Spot::Sofa(i)) = w.spot.filter(|_| self.plan.style == Style::Studio) else { return };
                for n in (0..2).filter(|_| self.plan.rest(i) == Rest::Solo) {
                    let k = (t / 8.0 + n as f64 * 0.42).fract() as f32;
                    let side = [9.0, -4.0][n] + 1.6 * (k * 7.0 + n as f32).sin();
                    let (nx, ny) = (self.whole(x + side), self.whole(y - 46.0 - k * 13.0));
                    let ink = alpha(0xFFE9E2D2, 0.62 * ease(k * 5.0) * ease((1.0 - k) * 2.4));
                    c.fill(&Shape::disc(nx, ny, 1.25, 0.95), ink);
                    c.fill(&Shape::curve(&[(nx + 1.0, ny), (nx + 1.0, ny - 5.0), (nx + 2.8, ny - 3.4)], 0.5), ink);
                }
            }
            _ => {}
        }
    }

    /// In steps that the eye does not see, so that what moves slowly is not in each picture a new one.
    fn whole(&self, v: f32) -> f32 {
        let steps = self.plan.fine * 4.0;
        (v * steps).round() / steps
    }

    /// Where an intern is on the picture.
    fn still(&self, f: &Float) -> (f32, f32) {
        if f.seated { (f.x, f.y) } else { (self.whole(f.x), self.whole(f.y)) }
    }

    /// How an intern hangs on its balloon: the angle of all of it, and that of its legs. They come after it.
    fn hangs(&self, f: &Float) -> (f32, f32) {
        let seed = hash(&f.intern.id);
        let t = rem(self.slow() * 0.75 + (seed % 100) as f64, std::f64::consts::TAU);
        let (lean, legs) = match f.end {
            _ if f.seated => (0.0, 0.0),
            Some((_, t)) => (0.0, 0.12 * (t * 19.0).sin()),
            None => {
                let lean = (f.vx * 0.006).clamp(-0.24, 0.24);
                (lean + 0.030 * (t as f32).sin(), lean * 0.8 + 0.02 + 0.075 * (t as f32 - 0.9).sin())
            }
        };
        (self.whole(lean * 14.0) / 14.0, self.whole(legs * 10.0) / 10.0)
    }

    /// Where the thread is tied to an intern on a balloon.
    fn belt(&self, f: &Float) -> (f32, f32) {
        let ((x, y), (sin, cos)) = (self.still(f), self.hangs(f).0.sin_cos());
        if f.chair.is_some() {
            return (x, y - 14.0);
        }
        (x - HOLD + HOLD * cos - 13.0 * sin, y - 2.0 + HOLD * sin + 13.0 * cos)
    }

    fn paint_float(&self, c: &mut Canvas, f: &Float) {
        let ((x, y), shirt) = (self.still(f), f.look.shirt);
        let calls = |c: &mut Canvas, x: f32, y: f32| {
            c.shine((x, y), (9.0, 9.0), room::AMBER, 0.45);
            c.fill(&Shape::disc(x, y, 1.7, 1.7), Canvas::CALL);
        };
        let paper = on_paper(f.intern.act);
        if f.seated {
            c.in_soft_light(|c| {
                f.look.at_bench(&mut Pen::new(c, x, y + 0.6).scale(0.72, 0.72), hash(&f.intern.id) >> 20)
            });
            c.shine((x, y - 5.0), (7.0, 7.0), 0xFF7FA9C4, 0.20);
            c.in_light(|c| {
                // The bench hides them below the chest. A laptop or a sheet of paper is in front of each.
                c.fill(&Shape::rect(x - 4.4, y + 1.6, 8.8, 1.8), hi(0xFF8E674C, 0.08));
                if paper {
                    c.fill(
                        &Shape::poly(&[(x - 3.4, y + 5.4), (x - 2.6, y + 2.0), (x + 3.0, y + 2.0), (x + 3.6, y + 5.4)]),
                        0xFFC4C4BC,
                    );
                    c.fill(
                        &Shape::line(&[(x - 1.6, y + 3.2), (x + 2.0, y + 3.2)], 0.4)
                            .and(Shape::line(&[(x - 1.8, y + 4.3), (x + 1.2, y + 4.3)], 0.4)),
                        0xFF7E888C,
                    );
                } else {
                    c.fill(
                        &Shape::corners(x - 4.4, y - 0.8, 8.8, 5.8, [0.7, 0.7, 0.2, 0.2]),
                        Paint::Down(y - 0.8, 0xFF9CA8B0, y + 5.0, 0xFF6F7C87),
                    );
                    c.fill(&Shape::disc(x, y + 2.0, 1.0, 1.0), shirt);
                }
            });
            if f.intern.needs_you {
                calls(c, x, y - 17.0);
            }
            return;
        }
        let (lean, legs) = self.hangs(f);
        let failed = matches!(f.end, Some((false, _)));
        let colour = if failed { 0xFF7D858E } else { shirt };
        let knot = (x - HOLD, y - 5.0);
        match f.end {
            Some((true, t)) if t < 0.3 => {
                for i in 0..10 {
                    let (s, k) = (i as f32 * 0.628).sin_cos();
                    let r = 4.0 + t * 45.0;
                    let at = (knot.0 + k * r, knot.1 - 7.0 + s * r);
                    c.fill(&Shape::disc(at.0, at.1, 0.8, 0.8), [shirt, 0xFFD5D3C8][i % 2]);
                }
            }
            Some((true, _)) => {}
            _ => {
                let grown = 1.2 * if f.end.is_none() { (f.age * 2.0).min(1.0) } else { 1.0 };
                c.in_soft_light(|c| {
                    let pen = &mut Pen::new(c, x, y);
                    let pen = &mut pen.turn((-HOLD, -2.0), lean);
                    pen.fill(Shape::line(&[(-HOLD, -2.0), (-HOLD, -5.0)], 0.4), 0xFFC4C8C4);
                    let pen = &mut pen.shift(-HOLD, -5.0);
                    balloon(&mut pen.scale(grown, grown), colour);
                });
            }
        }
        c.in_soft_light(|c| {
            let pen = &mut Pen::new(c, x, y);
            let pen = &mut pen.turn((-HOLD, -2.0), lean);
            let pen = &mut pen.shift(0.0, 20.0);
            let pen = &mut pen.scale(0.56, 0.56);
            f.look.aloft(pen, legs);
            if f.end.is_none() && has_work(f.intern.act) {
                // What it works on, in its free arm.
                let (sheet, line) = if paper { (0xFFCDCCC2, 0xFF8A9296) } else { (0xFF8B98A2, 0xFF5B6874) };
                pen.fill(Shape::round(0.6, -25.4, 8.2, 6.8, 0.6), sheet);
                let lines = Shape::line(&[(2.2, -23.2), (7.2, -23.2)], 0.6);
                pen.fill(lines.and(Shape::line(&[(2.2, -21.2), (5.8, -21.2)], 0.6)), line);
            }
            f.look.near_arm(pen);
        });
        if f.end.is_none() && f.intern.needs_you {
            calls(c, x + 7.0, y + 1.0);
        }
    }

    /// Who is under the mouse, in units: a person, or one of its interns.
    fn under(&self, (x, y): (i32, i32)) -> Option<(&Worker, Option<&Float>)> {
        let (style, aloft) = (self.plan.style, self.plan.style.of((7, 20, 20), (6, 22, 5)));
        let over = |cx: f32, cy: f32, (side, up, down)| within((x, y), (cx as i32, cy as i32), (side, up, down));
        let here = || self.workers.iter().filter(|w| w.spot.is_some());
        let intern = here().find_map(|w| {
            let near = |f: &&Float| {
                f.end.is_none()
                    && over(
                        f.x,
                        f.y,
                        if f.seated {
                            (6, 10, 5)
                        } else if f.chair.is_some() {
                            (7, 28, 0)
                        } else {
                            aloft
                        },
                    )
            };
            w.floats.iter().find(near).map(|f| (w, Some(f)))
        });
        intern.or_else(|| here().find(|w| over(w.x + w.before_airlock(style), w.y, w.size(style))).map(|w| (w, None)))
    }

    /// The link that opens the thread under the mouse in T3 Code.
    #[cfg(any(target_os = "macos", test))]
    pub fn link(&self) -> Option<String> {
        let person = &self.under(self.unit(self.mouse?))?.0.person;
        let safe = |b: u8| match b {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        };
        let [machine, id] = [&person.machine, &person.id].map(|s| s.bytes().map(safe).collect::<String>());
        // In the demo there is nothing to open.
        let real = self.net.places.get(self.net.me).is_none_or(|p| !p.id.is_empty());
        (real && !machine.is_empty()).then(|| format!("t3code://threads/{machine}/{id}"))
    }

    /// The only words: who is under the mouse, and what is wrong.
    fn paint_notes<S: Slate>(&self, c: &mut S, unix: i64) {
        if let Some(p) = &self.problem {
            let (wide, s) = (c.units().0, S::cut(p, c.units().0 - 20, false));
            let left = wide / 2 - S::text_w(&s) / 2;
            c.panel(left - 6, 7, S::text_w(&s) + 12, 15);
            c.text(&s, left, 11, S::RED);
        }
        let Some((x, y)) = self.mouse.map(|at| self.unit(at)) else { return };
        // Since when, unless it just began.
        let lasts = |what: &str, since: i64| match unix - since {
            60.. if since > 0 => format!("{what}, {}", span(unix - since)),
            _ => what.into(),
        };
        match self.under((x, y)) {
            Some((w, Some(f))) => {
                let what = if f.intern.needs_you { NEEDS_YOU } else { doing(f.intern.act) };
                let note = lasts(what, f.intern.since);
                let (up, down) = if f.seated {
                    (10, 6)
                } else if f.chair.is_some() {
                    (28, 1)
                } else {
                    self.plan.style.of((21, 21), (22, 6))
                };
                let place = (f.x as i32, f.y as i32 - up, f.y as i32 + down);
                // Outside it is beside the suit, so that you still see the line and the boss.
                let side = if self.plan.style != Style::Station || f.seated {
                    0
                } else if f.x < w.x {
                    -1
                } else {
                    1
                };
                return self.card(c, &f.intern.title, &f.intern.account, (&note, side), place);
            }
            Some((w, None)) => {
                let since = w.person.since;
                let note = match &w.person.state {
                    State::Working(act) => lasts(doing(*act), since),
                    State::NeedsYou => lasts(NEEDS_YOU, since),
                    State::Done { .. } => format!("Done {} ago", span(unix - since)),
                    State::Failed => format!("Failed {} ago", span(unix - since)),
                    State::Napping(until) => format!("Naps until {until}"),
                };
                let (_, up, down) = w.size(self.plan.style);
                let place = ((w.x + w.before_airlock(self.plan.style)) as i32, w.y as i32 - up, w.y as i32 + down + 1);
                return self.card(c, &w.person.title, &w.person.account, (&note, 0), place);
            }
            None => {}
        }
        for dock in &self.plan.docks {
            if let Some(selected) = dock.hit(x, y) {
                let account = &self.limits[dock.first].0.account;
                let name = self.accounts.get(account).map_or(account, |a| &a.name);
                return dock.card(c, &self.limits, name, selected, unix);
            }
        }
        if let (Some(at), Some(tokens)) = (self.plan.board, &self.tokens)
            && board::hit(at, (x, y))
        {
            return board::card(c, at, tokens);
        }
        if let Some(s) = &self.plan.shelf
            && let Some(n) = s.hit((x, y))
        {
            return self.net.card(c, n, s.clear(n), unix);
        }
        let (px, py) = self.plan.parcel();
        if self.newer && within((x, y), (px, py), (6, 11, 1)) {
            self.card(c, "A new version is ready", "Inhuman Resources", ("Run ./app.sh", 0), (px, py - 11, py + 2));
        }
    }

    /// A card above `top`, or below `end` when there is no room above. With a `side` it is beside the place: at
    /// the left (-1) or at the right (1), or at the other side when there is no room.
    fn card<S: Slate>(
        &self,
        c: &mut S,
        title: &str,
        account: &str,
        (note, side): (&str, i32),
        (x, top, end): (i32, i32, i32),
    ) {
        let ((w, h), pad) = (c.units(), S::PAD);
        let lines = S::wrap(title, (w - 20).clamp(20, 150), 3);
        let name = self.accounts.get(account).map_or(account, |a| a.name.as_str());
        let name = S::cut(name, (w - 32 - S::text_w(note)).max(12), false);
        let name = name.as_str();
        let last = S::text_w(name) + 18 + S::text_w(note);
        let wide = lines.iter().map(|l| S::text_w(l)).max().unwrap_or(0).max(last) + 2 * pad;
        let high = lines.len() as i32 * 10 + 12 + pad;
        let left = (x - wide / 2).clamp(2, (w - wide - 2).max(2));
        let y = if top - high - 3 >= 2 { top - high - 3 } else { (end + 3).min(h - high - 2) };
        let (before, after) = (x - 12 - wide, x + 12);
        let (left, y) = match side {
            -1 if before >= 2 => (before, top.max(2)),
            -1 | 1 if after + wide <= w - 2 => (after, top.max(2)),
            1 if before >= 2 => (before, top.max(2)),
            _ => (left, y),
        };
        c.panel(left, y, wide, high);
        for (i, line) in lines.iter().enumerate() {
            c.text(line, left + pad, y + pad - 1 + i as i32 * 10, WHITE);
        }
        let y = y + high - 12;
        c.swatch(left + pad, y, self.colour(account));
        c.text(name, left + 15, y, SOFT);
        c.text(note, left + 23 + S::text_w(name), y, if note.starts_with(NEEDS_YOU) { S::CALL } else { WHITE });
    }

    fn colour(&self, account: &str) -> Rgb {
        colour_of(&self.accounts, account)
    }
}

/// The hand of an intern in the air is so far beside its middle.
const HOLD: f32 = 2.0;

/// A balloon; its knot is on (0, 0).
fn balloon(p: &mut Pen, colour: Rgb) {
    let shape =
        [(0.0, -0.4), (-2.4, -3.0), (-4.4, -6.6), (-3.7, -10.4), (0.0, -12.2), (3.7, -10.4), (4.4, -6.6), (2.4, -3.0)];
    p.fill(Shape::poly(&[(-0.9, 0.5), (0.0, -0.8), (0.9, 0.5)]), lo(colour, 0.3));
    p.fill(Shape::blob(&shape), Paint::Down(-12.0, hi(colour, 0.12), 0.0, lo(colour, 0.36)));
    p.fill(
        Shape::blob(&[(4.1, -8.6), (4.3, -6.4), (2.4, -3.0), (0.2, -0.8), (1.9, -4.0), (2.8, -7.0)]),
        alpha(lo(colour, 0.7), 0.35),
    );
    p.fill(
        Shape::blob(&[(-2.7, -7.6), (-2.6, -9.4), (-1.0, -10.7), (-1.3, -9.4), (-2.0, -8.4)]),
        alpha(0xFFF0E8DC, 0.42),
    );
}

/// The size of the cat: a bit more than a real one, or nobody would see it.
const CAT: f32 = 1.22;

/// How long it takes until the rest is dark, when the mouse goes to a machine.
const FADES: f32 = 0.35;

/// How long the confetti flies.
const PARTY: f32 = 1.6;
const CONFETTI: [Rgb; 5] = [0xFFB5654F, 0xFFC9A36A, 0xFF6F9A84, 0xFF6C8FB0, 0xFFD9D5C8];

/// Now and then somebody drinks some coffee.
fn sips(time: f64, seed: u64) -> bool {
    rem(time + (seed % 211) as f64, (50 + seed % 30) as f64) <= 3.0
}

/// Does an intern read this, or has it a screen?
fn on_paper(act: Act) -> bool {
    matches!(act, Act::Web | Act::Files | Act::Clean)
}

/// Has it something in its hands?
fn has_work(act: Act) -> bool {
    !matches!(act, Act::Think | Act::Meet | Act::Wait)
}

fn doing(act: Act) -> &'static str {
    match act {
        Act::Shell => "Runs a command",
        Act::Edit => "Edits files",
        Act::Files => "Digs in files",
        Act::Web => "Surfs the web",
        Act::Tool => "Uses a tool",
        Act::Write => "Writes to you",
        Act::Think => "Thinks",
        Act::Clean => "Cleans up",
        Act::Meet => "Leads the interns",
        Act::Wait => "Waits",
    }
}

fn colour_of(accounts: &HashMap<String, Account>, id: &str) -> Rgb {
    accounts.get(id).map_or_else(|| spare_colour(id), |a| a.colour)
}

/// Keep these places. Says if they are other ones than before.
fn renew(old: &mut Vec<Spot>, now: impl Iterator<Item = Spot> + Clone) -> bool {
    let other = now.clone().ne(old.iter().copied());
    if other {
        *old = now.collect();
    }
    other
}

fn wants_desk(s: &State) -> bool {
    matches!(s, State::Working(_) | State::NeedsYou)
}

pub fn span(seconds: i64) -> String {
    match seconds.max(0) {
        s @ 0..3600 => format!("{}m", s / 60),
        s @ 3600..172_800 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

/// A number for all that a part of the picture depends on. To write it all as text first takes much longer.
fn number(all: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    all.hash(&mut hasher);
    hasher.finish()
}

fn bits((x, y): (f32, f32)) -> (u32, u32) {
    (x.to_bits(), y.to_bits())
}

/// Is this point in a box around the feet of somebody: so far to each side, up and down?
fn within((x, y): (i32, i32), (cx, cy): (i32, i32), (side, up, down): (i32, i32, i32)) -> bool {
    (x - cx).abs() <= side && (cy - up..=cy + down).contains(&y)
}

// ── Balloons ────────────────────────────────────────────────────

/// The intern that this one is tied to, when it is not tied to the boss.
fn boss_of<'a>(f: &Float, w: &'a Worker) -> Option<&'a Float> {
    let id = f.intern.boss.as_ref()?;
    w.floats.iter().find(|b| b.intern.id == *id && b.end.is_none())
}

/// The interns that still work, each one right after the intern it works for.
fn team(w: &Worker) -> Vec<&Float> {
    let mut order: Vec<&Float> = vec![];
    for f in w.floats.iter().filter(|f| f.end.is_none()) {
        let after = boss_of(f, w).and_then(|b| order.iter().position(|o| o.intern.id == b.intern.id));
        order.insert(after.map_or(order.len(), |i| i + 1), f);
    }
    order
}

fn sync_floats(w: &mut Worker, accounts: &HashMap<String, Account>, opened: bool, style: Style) {
    for f in &mut w.floats {
        let now = w.person.interns.iter().find(|i| i.id == f.intern.id);
        let ended = now.map_or(Some(true), |i| i.ended);
        if let Some(i) = now {
            f.intern = i.clone();
        }
        if let (Some(ok), None) = (ended, f.end) {
            f.end = Some((ok, 0.0));
            (f.vx, f.vy) = (0.0, -20.0);
        }
    }
    // A seated team hands in papers at its table, without a shower of falling interns.
    let mut papers = 0;
    w.floats.retain(|f| {
        if let (true, Some((ok, _))) = (f.seated, f.end) {
            papers += ok as i32;
            return false;
        }
        true
    });
    if w.works() {
        w.papers += papers;
    }
    for i in w.person.interns.iter().filter(|i| i.ended.is_none()) {
        if !w.floats.iter().any(|f| f.intern.id == i.id) {
            let (x, y) = w.hand(style, w.x);
            let age = if opened { 0.0 } else { f32::INFINITY };
            w.floats.push(Float {
                intern: i.clone(),
                look: Look::new(hash(&i.id), colour_of(accounts, &i.account)),
                seated: false,
                chair: None,
                view: (0, 1.0),
                desk: 0.0,
                was: None,
                x,
                y,
                vx: 0.0,
                vy: 0.0,
                age,
                end: None,
            });
        }
    }
}

/// One step of the interns that sit next to their boss: who comes, who goes, and how many papers they bring.
fn help(w: &mut Worker, dt: f32) -> i32 {
    let free = w.works() && w.benches() == 0;
    let mut papers = 0;
    let (places, view, middle) = ([0, 1].map(|n| w.beside(n)), w.view, w.x);
    let mut taken = [false; CHAIRS];
    for f in w.floats.iter_mut().filter(|f| f.end.is_none()) {
        match f.chair {
            Some(n) if free => taken[n] = true,
            Some(_) => {
                // The boss goes, so it takes a balloon.
                f.moves_on();
                (f.chair, f.y) = (None, f.y - 10.0);
            }
            None => {}
        }
    }
    for f in w.floats.iter_mut().filter(|f| !f.seated) {
        // Who ends has left its chair for the next one.
        let empty = taken.iter().position(|t| free && !t);
        if let (None, None, Some(n)) = (f.chair, f.end, empty) {
            taken[n] = true;
            if f.age > 0.0 && f.age.is_finite() {
                f.moves_on();
            }
            (f.chair, f.vx, f.vy) = (Some(n), 0.0, 0.0);
        }
        let Some(n) = f.chair else { continue };
        if free {
            (f.x, f.y) = places[n];
            (f.view, f.desk) = ((view, if f.x < middle { 1.0 } else { -1.0 }), middle);
        }
        f.age += dt;
        if let Some((ok, t)) = &mut f.end {
            papers += (*ok && *t == 0.0) as i32;
            *t += dt;
        }
    }
    papers
}

/// One step of the interns in the air. `outside` are the places of those outside a station.
fn float_on(w: &mut Worker, plan: &Plan, outside: &HashMap<String, (f32, f32)>, time: f64, dt: f32) {
    if plan.style == Style::Station && w.works() {
        w.ring = station::port(plan, w);
    }
    if w.floats.iter().all(|f| f.seated) {
        return;
    }
    let mut delivered = 0;
    if plan.style == Style::Studio {
        delivered += help(w, dt);
    }
    let row: Vec<String> =
        team(w).iter().filter(|f| !f.seated && f.chair.is_none()).map(|f| f.intern.id.clone()).collect();
    let mut air = plan.air(w.view_at_rest(), row.len());
    if let (Some(first), Some(last)) = (air.first(), air.last())
        && plan.style == Style::Studio
        && w.y < plan.row(0) as f32 + 8.0
    {
        // Not in front of the clock.
        let (left, right, clock) = (w.x + first.0 - 17.0, w.x + last.0 + 17.0, plan.pier());
        if left < clock && clock < right {
            let aside = clock - if w.x < clock { right } else { left };
            air.iter_mut().for_each(|a| a.0 += aside);
        }
    }
    if w.floats.iter().any(|f| f.chair.is_some()) {
        // Not with their feet on the head of a helper.
        air.iter_mut().for_each(|a| a.1 += 7.0);
    }
    let goals: HashMap<String, (f32, f32)> =
        row.into_iter().zip(air).map(|(id, (dx, up))| (id, (w.x + dx, w.y - up))).collect();
    let (goals, station) = if plan.style == Style::Station { (outside, true) } else { (&goals, false) };
    let (hand, port, works) = (w.hand(plan.style, w.x), w.ring, w.works());
    let (pile, desk) = if works { plan.style.pile(w.view) } else { (16, -2) };
    let (pile, desk) = (w.x + pile as f32, w.y + desk as f32);
    for f in &mut w.floats {
        if f.seated || f.chair.is_some() {
            continue;
        }
        let goal = goals.get(&f.intern.id).copied();
        // Who was there before us and got no chair comes to a free one like all others.
        f.age = if f.age.is_finite() { f.age + dt } else { 9.0 };
        let phase = (hash(&f.intern.id) % 100) as f32;
        match &mut f.end {
            Some((true, t)) if station => {
                // Somebody pulls it in, along its line.
                *t += dt;
                let (dx, dy) = (port.0 - f.x, port.1 - f.y);
                let step = (70.0 * dt / dx.hypot(dy).max(0.01)).min(1.0);
                (f.x, f.y) = (f.x + dx * step, f.y + dy * step);
            }
            Some((false, t)) if station => {
                // The line broke. Nothing stops it: it goes on for ever.
                *t += dt;
                let speed = 1.6 + 6.0 * (-*t).exp();
                (f.vx, f.vy) = (0.0, 0.0);
                f.x += (phase / 50.0 - 1.0) * speed * dt;
                f.y -= speed * dt;
            }
            Some((true, t)) => {
                // The balloon is gone: the intern falls on the desk.
                *t += dt;
                f.vy += 260.0 * dt;
                f.y += f.vy * dt;
                f.x += (pile - f.x) * (6.0 * dt).min(1.0);
            }
            Some((false, t)) => {
                *t += dt;
                f.x += (*t * 6.0 + phase).cos() * 150.0 * dt;
                f.y -= (4.0 + *t * 18.0 + (*t * 12.0 + phase).sin() * 40.0) * dt;
            }
            None => {
                let (gx, gy) = goal.unwrap_or(hand);
                let slow = if station { 0.5 } else { 1.0 };
                let sway = |speed: f64| (time * speed * slow + phase as f64).sin() as f32 * 1.4;
                let (gx, gy) = (gx + sway(0.3), gy + sway(0.45));
                // A soft spring: the balloon trails behind when the boss walks.
                f.vx += ((gx - f.x) * 30.0 - f.vx * 7.0) * dt;
                f.vy += ((gy - f.y) * 30.0 - f.vy * 7.0) * dt;
                (f.x, f.y) = (f.x + f.vx * dt, f.y + f.vy * dt);
            }
        }
    }
    w.floats.retain(|f| match f.end {
        Some((_, t)) if f.chair.is_some() => t < COMES,
        Some((true, t)) => {
            let landed =
                if station { (f.x - port.0).hypot(f.y - port.1) < 1.0 || t > 4.0 } else { f.y >= desk && t > 0.1 };
            delivered += landed as i32;
            !landed
        }
        Some((false, t)) => t < if station { station::LOST } else { 2.6 },
        None => true,
    });
    if works {
        w.papers += delivered;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str, state: State, interns: Vec<Intern>) -> Person {
        Person {
            id: id.into(),
            title: format!("Thread {id}"),
            account: "a".into(),
            state,
            since: 0,
            machine: "mac".into(),
            interns,
        }
    }

    fn intern(id: &str, boss: Option<&str>, ended: Option<bool>) -> Intern {
        Intern {
            id: id.into(),
            boss: boss.map(Into::into),
            title: "Job".into(),
            account: "b".into(),
            act: Act::Edit,
            needs_you: false,
            since: 0,
            ended,
        }
    }

    fn news(people: Vec<Person>) -> Snapshot {
        Snapshot { people, ..Default::default() }
    }

    /// The pixel in the middle of a unit.
    fn mouse(plan: &Plan, x: i32, y: i32) -> Option<(i32, i32)> {
        Some(((x as f32 + 0.5) * plan.zoom, (y as f32 + 0.5) * plan.zoom)).map(|(x, y)| (x as i32, y as i32))
    }

    /// A test for each style: the rules are the same.
    fn each(test: impl Fn(Style)) {
        Style::ALL.into_iter().for_each(|(style, ..)| test(style));
    }

    fn office(style: Style) -> Office {
        let mut o = Office::new();
        o.set_style(style);
        o
    }

    fn run(o: &mut Office, seconds: f32) {
        let mut c = Canvas::new(1, 1);
        for step in 0..(seconds * STEPS_PER_SECOND as f32) as i32 {
            o.tick(0);
            if step % 6 == 0 {
                o.paint(&mut c, 0);
            }
        }
    }

    const WORK: State = State::Working(Act::Edit);

    #[test]
    fn a_thread_walks_in_works_rests_and_goes_home() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            o.update(news(vec![]));
            o.update(news(vec![person("x", WORK, vec![])]));
            assert!(!o.workers[0].path.is_empty(), "walks in from the door");
            run(&mut o, 15.0);
            assert_eq!((o.workers[0].x, o.workers[0].y), o.plan.at(Spot::Desk(0)));
            o.update(news(vec![person("x", State::Done { unread: true }, vec![])]));
            run(&mut o, 15.0);
            assert_eq!((o.workers[0].x, o.workers[0].y), o.plan.at(Spot::Sofa(0)));
            o.update(news(vec![]));
            run(&mut o, 15.0);
            assert!(o.workers.is_empty());
        });
    }

    #[test]
    fn interns_float_then_deliver_or_fly_away() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            o.update(news(vec![person(
                "x",
                WORK,
                vec![intern("1", None, None), intern("2", None, None), intern("3", Some("1"), None)],
            )]));
            run(&mut o, 3.0);
            let w = &o.workers[0];
            assert_eq!(w.floats.len(), 3);
            let (sits, floats): (Vec<_>, Vec<_>) = w.floats.iter().partition(|f| f.chair.is_some());
            assert_eq!(sits.len(), style.of(CHAIRS, 0) * (style == Style::Studio) as usize);
            assert!(floats.iter().all(|f| f.y < w.y - 25.0), "they float above the head");
            assert!(boss_of(&w.floats[2], w).is_some_and(|b| b.intern.id == "1"));
            o.update(news(vec![person(
                "x",
                WORK,
                vec![intern("1", None, Some(true)), intern("2", None, Some(false)), intern("3", Some("1"), None)],
            )]));
            // In the station you see it for a longer time.
            run(&mut o, if style == Style::Station { station::LOST + 1.0 } else { 3.0 });
            let w = &o.workers[0];
            assert_eq!((w.papers, w.floats.len()), (1, 1), "one paper; the failed one brings none");
            assert!(boss_of(&w.floats[0], w).is_none(), "the last one is now tied to the boss");
        });
    }

    #[test]
    fn an_intern_leaves_its_chair_for_another_style() {
        let team = |end| person("x", WORK, ["1", "2", "3"].map(|id| intern(id, None, end)).to_vec());
        for style in [Style::Station, Style::Pixel] {
            let mut o = office(Style::Studio);
            o.resize(1600, 900);
            o.update(news(vec![team(None)]));
            run(&mut o, 5.0);
            o.set_style(style);
            assert!(o.workers[0].floats.iter().all(|f| f.chair.is_none()));
            run(&mut o, 5.0);
            o.update(news(vec![team(Some(true))]));
            run(&mut o, 15.0);
            assert_eq!((o.workers[0].floats.len(), o.workers[0].papers), (0, 3));
        }
    }

    #[test]
    fn an_intern_does_not_jump_to_a_chair_or_away_from_it() {
        // It was there before us, or it came later.
        for later in [false, true] {
            let mut o = office(Style::Studio);
            o.resize(1600, 900);
            let team =
                |end| person("x", WORK, vec![intern("1", None, end), intern("2", None, None), intern("3", None, None)]);
            if later {
                o.update(news(vec![]));
            }
            o.update(news(vec![team(None)]));
            run(&mut o, 20.0);
            assert!(o.workers[0].floats[2].chair.is_none());
            o.update(news(vec![team(Some(true))]));
            o.tick(0);
            let third = &o.workers[0].floats[2];
            assert!(third.chair == Some(0) && third.seen() < 0.1);
            assert!(third.left().is_some_and(|(was, seen)| was.chair.is_none() && seen > 0.9));
            run(&mut o, 5.0);
            assert_eq!((o.workers[0].floats.len(), o.workers[0].papers), (2, 1));
            // The boss gets up, and the intern still works.
            o.update(news(vec![Person { state: State::Done { unread: true }, ..team(Some(true)) }]));
            o.tick(0);
            let third = &o.workers[0].floats[1];
            assert!(third.chair.is_none() && third.left().is_some_and(|(was, _)| was.chair == Some(0)));
        }
    }

    #[test]
    fn a_ready_intern_brings_one_paper_when_the_team_grows() {
        let mut o = office(Style::Studio);
        o.resize(1600, 900);
        let team = |more: i32| {
            let mut all = vec![intern("1", None, (more > 0).then_some(true))];
            all.extend((2..more + 3).map(|i| intern(&i.to_string(), None, None)));
            person("x", WORK, all)
        };
        o.update(news(vec![team(0)]));
        run(&mut o, 5.0);
        o.update(news(vec![team(1)]));
        run(&mut o, 0.3);
        o.update(news(vec![team(9)]));
        run(&mut o, 5.0);
        assert!(o.workers[0].floats.iter().all(|f| f.seated));
        assert_eq!(o.workers[0].papers, 1);
    }

    #[test]
    fn everybody_gets_a_place_of_their_own() {
        each(|style| {
            let mut o = office(style);
            o.resize(1280, 800);
            for n in [3, 9, 25, 60, 4, 0] {
                o.update(news(
                    (0..n)
                        .map(|i| person(&i.to_string(), if i % 5 == 4 { State::Failed } else { WORK }, vec![]))
                        .collect(),
                ));
                run(&mut o, 70.0);
                let mut spots: Vec<_> = o.workers.iter().filter_map(|w| w.spot).map(|s| format!("{s:?}")).collect();
                let desks = spots.iter().filter(|s| s.starts_with("Desk")).count();
                assert_eq!(desks as i32, (0..n).filter(|i| i % 5 != 4).count() as i32);
                spots.sort();
                spots.dedup();
                assert_eq!(spots.len(), o.workers.iter().filter(|w| w.spot.is_some()).count());
            }
        });
    }

    #[test]
    fn a_large_team_sits_beside_its_leader_without_raising_the_wall() {
        each(|style| {
            let mut o = office(style);
            o.resize(2000, 1254);
            let crew = |n| {
                news(vec![person("lead", WORK, (0..n).map(|i| intern(&format!("helper{i}"), None, None)).collect())])
            };
            o.update(crew(4));
            o.update(crew(45));
            assert!(!o.lively(), "the table needs no spring animation");
            for (width, height) in [(2000, 1254), (320, 240), (1080, 1920)] {
                o.resize(width, height);
                let w = &o.workers[0];
                assert_eq!(w.floats.len(), 45);
                assert!(o.plan.floor() <= o.plan.top + style.cell_h() + 24 - 37 || style == Style::Station);
                assert!(w.floats.iter().all(|f| f.seated && f.x > w.x && (w.y - f.y).abs() < 45.0));
                let mut c = Canvas::new(1, 1);
                o.paint(&mut c, 0);
                let before = c.px.clone();
                let f = o.workers[0].floats.last().unwrap();
                o.mouse = mouse(&o.plan, f.x as i32, f.y as i32);
                o.paint(&mut c, 0);
                assert!(c.px != before);
                o.mouse = None;
            }
            o.update(crew(6));
            assert!(o.workers[0].floats.iter().all(|f| f.seated));
            o.update(crew(4));
            assert!(o.plan.tables.is_empty());
            assert_eq!(o.workers[0].papers, 41);
            assert!(o.workers[0].floats.iter().all(|f| !f.seated));
        });
    }

    #[test]
    fn neighbours_in_a_large_team_chat_but_not_with_who_needs_you() {
        let mut o = office(Style::Studio);
        o.resize(1600, 900);
        let mut crew: Vec<Intern> = (0..18).map(|i| intern(&format!("i{i}"), None, None)).collect();
        crew[7].needs_you = true;
        o.update(news(vec![person("lead", WORK, crew)]));
        let (mut chats, mut drinks) = (0, 0);
        for _ in 0..180 * STEPS_PER_SECOND {
            o.tick(0);
            assert!(!o.lively(), "it needs no quick pictures");
            let w = &o.workers[0];
            let now = w.at_benches(o.time);
            assert_eq!(now[7], Bench::Works, "who needs you sits still");
            for (n, bench) in now.iter().enumerate() {
                let Bench::Chats(side, _) = *bench else { continue };
                let other = if side > 0.0 { n + 1 } else { n - 1 };
                assert!(matches!(now[other], Bench::Chats(back, _) if back == -side), "{n} talks to nobody");
                assert_eq!(w.floats[n].y, w.floats[other].y, "in the same row");
                assert_eq!((w.floats[n].x - w.floats[other].x).abs(), 16.0);
                chats += 1;
            }
            drinks += now.iter().filter(|b| **b == Bench::Drinks).count();
        }
        let part = chats as f32 / (180 * STEPS_PER_SECOND * 18) as f32;
        assert!((0.05..0.3).contains(&part) && drinks > 0, "most of them work: {part}");
        // Without a bench it is all over.
        o.update(news(vec![person("lead", WORK, vec![intern("i1", None, None), intern("i2", None, None)])]));
        run(&mut o, 2.0);
        assert!(o.workers[0].floats.iter().all(|f| f.look.stir.aside == Default::default()));
    }

    #[test]
    fn every_intern_has_a_seat_and_a_card() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            o.update(news(
                (0..8)
                    .map(|i| {
                        let crew = (0..30)
                            .map(|j| {
                                let mut f = intern(&format!("{i}-{j}"), None, None);
                                f.title = f.id.clone();
                                f
                            })
                            .collect();
                        person(&i.to_string(), WORK, crew)
                    })
                    .collect(),
            ));
            for _ in 0..5 * STEPS_PER_SECOND {
                o.tick(0);
            }
            let mut c = Canvas::new(1, 1);
            o.paint(&mut c, 0);
            let mut points = vec![];
            for w in &o.workers {
                assert_eq!(w.floats.len(), 30);
                for f in &w.floats {
                    let (x, y) = (f.x.round() as i32, f.y.round() as i32);
                    assert!(f.seated && (5..c.w - 5).contains(&x) && (10..c.h - 5).contains(&y));
                    assert!(points.iter().all(|&(a, b): &(i32, i32)| (a - x).abs() >= 9 || (b - y).abs() >= 16));
                    points.push((x, y));
                    let mut card = Canvas::new(c.w, c.h);
                    o.mouse = mouse(&o.plan, x, y);
                    o.paint_notes(&mut card, 0);
                    let mut expected = Canvas::new(c.w, c.h);
                    let (x, y) = (f.x as i32, f.y as i32);
                    o.card(&mut expected, &f.intern.title, "b", ("Edits files", 0), (x, y - 10, y + 6));
                    assert!(card.px == expected.px, "card for {}", f.intern.id);
                }
            }
        });
    }

    #[test]
    fn a_click_opens_the_thread_and_the_card_says_how_long() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let mut boss = person("mcp:launch 1", WORK, vec![intern("1", None, None)]);
            boss.since = 1000;
            o.update(news(vec![boss.clone()]));
            run(&mut o, 3.0); // The balloon goes up.
            let plan = o.plan.clone();
            let at = |x: f32, y: f32| mouse(&plan, x as i32, y as i32);
            assert_eq!(o.link(), None, "no mouse");
            let (w, f) = (&o.workers[0], &o.workers[0].floats[0]);
            let places = [at(w.x, w.y - 10.0), at(f.x, f.y - 10.0)];
            for place in places {
                o.mouse = place;
                assert_eq!(o.link().unwrap(), "t3code://threads/mac/mcp%3Alaunch%201");
            }
            o.mouse = places[0];
            let card = |o: &Office, unix| {
                let mut c = Canvas::new(o.plan.w, o.plan.h);
                o.paint_notes(&mut c, unix);
                c.px
            };
            assert!(card(&o, 1000) == card(&o, 1059) && card(&o, 1059) != card(&o, 1060));
            o.mouse = Some((0, 0));
            assert_eq!(o.link(), None, "nobody there");
            boss.machine.clear();
            o.update(news(vec![boss]));
            o.mouse = places[0];
            assert_eq!(o.link(), None, "made-up agents have no thread");
            assert_eq!([59, 3600, 172_799, 172_800].map(span), ["0m", "1h", "47h", "2d"]);
        });
    }

    #[test]
    fn a_click_on_the_head_works_in_each_place() {
        let done = |unread| State::Done { unread };
        let states = [WORK, State::NeedsYou, State::Failed, done(true), done(false), State::Napping("9:00".into())];
        for (style, state) in [Style::Studio, Style::Station].into_iter().flat_map(|s| states.clone().map(|t| (s, t))) {
            let mut o = office(style);
            o.resize(1600, 900);
            o.update(news((0..16).map(|i| person(&i.to_string(), state.clone(), vec![])).collect()));
            for n in 0..o.workers.len() {
                let w = &o.workers[n];
                // Who works sits lower, and who calls stands beside the chair.
                let (dx, up) = match (w.works(), w.calls()) {
                    (_, true) => (w.aside(style).0, 32.9 - w.aside(style).1),
                    (true, _) => (0.0, 28.0),
                    _ => (0.0, 26.0),
                };
                let (x, y) = (w.x + dx, w.y - up);
                for y in [y, y - 3.0] {
                    o.mouse = mouse(&o.plan, x as i32, y as i32);
                    assert_eq!(o.link().unwrap(), format!("t3code://threads/mac/{n}"), "{state:?}");
                }
            }
        }
    }

    #[test]
    fn a_new_result_is_visible_also_in_a_full_lounge() {
        for style in [Style::Studio, Style::Station] {
            let mut o = office(style);
            o.resize(1600, 900);
            let all = |count: usize, unread| {
                news((0..count).map(|i| person(&i.to_string(), State::Done { unread }, vec![])).collect())
            };
            let full = |o: &Office| o.workers.iter().filter(|w| o.plan.is_fun(w.spot.unwrap())).count();
            // Come one by one until people only have a place at a game.
            let count = (1..40).find(|n| {
                o.update(all(*n, true));
                full(&o) > 2
            });
            let count = count.expect("a full lounge");
            run(&mut o, 40.0);
            let green = |c: &Canvas| {
                let is = |p: &&Rgb| {
                    let [r, g, b] = [16, 8, 0].map(|s| (**p >> s & 255) as i32);
                    g > r + 45 && g > b + 14
                };
                c.px.iter().filter(is).count()
            };
            let mut seen = |n: usize| {
                let mut c = Canvas::fine(o.plan.w, o.plan.h, o.plan.fine);
                o.workers[n].person.state = State::Done { unread: true };
                match style {
                    Style::Station => o.guest(&mut c, &o.workers[n], 0),
                    _ => o.paint_guest(&mut c, &o.workers[n], 0),
                }
                green(&c)
            };
            assert!((0..count).all(|n| seen(n) > 40), "{:?}", (0..count).map(seen).collect::<Vec<_>>());
            // They do not play before you read it.
            assert!(!o.workers.iter().any(Worker::plays));
            o.update(all(count, false));
            run(&mut o, 40.0);
            assert!(!o.plays.is_empty());
        }
    }

    #[test]
    fn batteries_stay_together_and_leave_everyone_a_seat() {
        each(|style| {
            let mut o = office(style);
            let mut snapshot = news((0..17).map(|i| person(&i.to_string(), State::Failed, vec![])).collect());
            for id in 0..10 {
                use crate::feed::Period::*;
                for period in [Session, Weekly, Fable] {
                    snapshot.limits.push(Limit {
                        account: id.to_string(),
                        period,
                        used: 0.0,
                        reset: None,
                        minutes: None,
                    });
                }
            }
            o.update(snapshot.clone());
            for (width, height) in [(1600, 900), (320, 240), (640, 960), (200, 190)] {
                o.resize(width, height);
                let plan = &o.plan;
                assert_eq!(plan.docks.len(), 10);
                assert!(plan.sofas() >= 17);
                for (i, t) in plan.docks.iter().enumerate() {
                    assert_eq!((t.first, t.count, t.style), (3 * i, 3, style));
                    assert!(t.x >= CORRIDOR && t.x + t.width() <= plan.w);
                    assert!(t.y >= plan.lounge_y && t.y + t.height() <= plan.h);
                    for seat in 0..plan.sofas() {
                        let (x, y) = plan.lounge(seat);
                        assert!(y < t.y || x + plan.sofa_w / 2 <= t.x);
                    }
                }
                assert!(o.workers.iter().all(|w| matches!(w.spot, Some(Spot::Sofa(i)) if i < plan.sofas())));
                o.paint(&mut Canvas::new(1, 1), 0);
            }
            snapshot.limits.clear();
            o.update(snapshot);
            assert!(o.plan.docks.is_empty());
            assert_eq!(o.plan.dock_slots, 0);
        });
    }

    #[test]
    fn hovering_a_battery_shows_all_account_limits_and_only_highlights_that_row() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let mut snapshot = crate::demo::at(9.0, 0);
            snapshot.people.clear();
            o.update(snapshot.clone());
            let plan = o.plan.clone();
            let dock = &plan.docks[0];
            let blank = || Canvas::new(plan.w, plan.h);
            let mut c = blank();
            o.paint_notes(&mut c, 0);
            assert!(c.px == blank().px);
            for selected in 0..3 {
                let x = dock.cells().nth(selected).unwrap().1 + 4;
                o.mouse = mouse(&plan, x, dock.y + 15);
                let mut actual = blank();
                o.paint_notes(&mut actual, 0);
                let mut expected = blank();
                dock.card(&mut expected, &o.limits, &o.accounts["0"].name, selected, 0);
                assert!(actual.px == expected.px && actual.px != c.px);
                c = actual;
            }
            o.mouse = None;
            o.paint(&mut c, 0);
            snapshot.limits[2].used = 0.0;
            o.update(snapshot);
            let mut next = blank();
            o.paint(&mut next, 0);
            assert_eq!(o.plan, plan);
            assert!(c.px != next.px);
        });
    }

    #[test]
    fn the_whiteboard_has_its_own_place_and_a_card() {
        each(|style| {
            let mut o = office(style);
            let mut snapshot = crate::demo::at(9.0, 0);
            o.update(snapshot.clone());
            for (width, height) in [(1600, 900), (320, 240), (640, 960), (200, 190), (3440, 1440)] {
                o.resize(width, height);
                let (plan, (x, y)) = (&o.plan, o.plan.board.unwrap());
                assert!(x >= CORRIDOR && y >= plan.lounge_y && y + board::HEIGHT <= plan.h);
                let row = |top: i32, high: i32| y < top + high && top < y + board::HEIGHT;
                assert!(
                    plan.docks.iter().all(|d| !row(d.y, d.height()) || x + board::WIDTH < d.x || d.x + d.width() < x)
                );
                for seat in 0..plan.sofas() {
                    let (sx, sy) = plan.lounge(seat);
                    assert!(sy < y || sx + plan.sofa_w / 2 <= x, "{width}x{height}: seat {seat}");
                }
            }
            o.resize(1600, 900);
            let (plan, mut c) = (o.plan.clone(), Canvas::new(1, 1));
            o.paint(&mut c, 0);
            let before = c.px.clone();
            snapshot.tokens.as_mut().unwrap().day += 1000;
            o.update(snapshot.clone());
            assert!(!o.stale, "the same figures: no new paint");
            snapshot.tokens.as_mut().unwrap().day += 100_000_000;
            o.update(snapshot.clone());
            o.paint(&mut c, 0);
            assert!(o.plan == plan && c.px != before);
            let (x, y) = plan.board.unwrap();
            o.mouse = mouse(&plan, x + 9, y + 9);
            let (mut actual, mut expected) = (Canvas::new(plan.w, plan.h), Canvas::new(plan.w, plan.h));
            o.paint_notes(&mut actual, 0);
            board::card(&mut expected, (x, y), &snapshot.tokens.unwrap());
            assert!(actual.px == expected.px);
            snapshot.tokens = None;
            o.update(snapshot);
            assert_eq!(o.plan.board, None);
        });
    }

    #[test]
    fn the_linked_machines_have_their_own_place_and_a_card() {
        each(|style| {
            let mut o = office(style);
            let mut snapshot = crate::demo::at(9.0, 0);
            o.update(snapshot.clone());
            for (width, height) in [(1600, 900), (320, 240), (640, 960), (200, 190), (3440, 1440)] {
                o.resize(width, height);
                let (plan, s) = (&o.plan, o.plan.shelf.clone().unwrap());
                assert!(s.x >= CORRIDOR && s.y >= plan.lounge_y && s.y + shelf::HEIGHT <= plan.h);
                assert!(s.x + s.width() < plan.w);
                let board = plan.board.map(|(x, y)| (x, y, board::HEIGHT)).into_iter();
                for (x, y, high) in board.chain(plan.docks.iter().map(|d| (d.x, d.y, d.height()))) {
                    let row = s.y < y + high && y < s.y + shelf::HEIGHT;
                    assert!(!row || s.x + s.width() < x, "{width}x{height}");
                }
                for seat in 0..plan.sofas() {
                    let (x, y) = plan.lounge(seat);
                    assert!(y < s.y || x + plan.sofa_w / 2 <= s.x, "{width}x{height}: seat {seat}");
                }
            }
            o.resize(1600, 900);
            let figures: Vec<_> = o.net.places.iter().map(|p| (&p.name[..], p.staff.len(), p.busy)).collect();
            assert_eq!(
                figures,
                [("Server", 2, true), ("MacBook", 3, true), ("Mac mini", 3, true), ("Old MacBook", 0, false)]
            );
            let (plan, s) = (o.plan.clone(), o.plan.shelf.clone().unwrap());
            let (x, y, w, h) = s.place(2);
            o.mouse = mouse(&plan, x + w / 2, y + h / 2);
            let (mut actual, mut expected) = (Canvas::new(plan.w, plan.h), Canvas::new(plan.w, plan.h));
            o.paint_notes(&mut actual, 0);
            o.net.card(&mut expected, 2, s.clear(2), 0);
            assert!(actual.px == expected.px);
            assert_eq!(o.link(), None, "nothing to open in the demo");
            // Nobody new, and no new paint.
            o.stale = false;
            o.update(snapshot.clone());
            assert!(!o.stale);
            snapshot.machines.pop();
            o.update(snapshot.clone());
            assert_eq!(o.plan.shelf.as_ref().map(|s| (s.count, s.me)), Some((3, 0)), "the two are linked");
            (snapshot.machines, snapshot.links) = (vec![], vec![]);
            o.update(snapshot);
            assert_eq!(o.plan.shelf, None, "this Mac is alone");
        });
    }

    #[test]
    fn the_mouse_on_a_machine_shows_who_is_there_and_never_hides_who_needs_you() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            o.update(crate::demo::at(9.0, 0));
            run(&mut o, 1.0);
            let sight = |o: &Office| {
                let mut all: Vec<_> = o.workers.iter().filter(|w| o.in_sight(w)).map(|w| w.person.id.clone()).collect();
                all.sort();
                all
            };
            assert_eq!(sight(&o).len(), 12, "all of them");
            let (x, y, w, h) = o.plan.shelf.as_ref().unwrap().place(2);
            o.mouse = mouse(&o.plan, x + w / 2, y + h / 2);
            assert!(o.lively(), "it gets dark softly");
            let (mut c, mut steps, mut last) = (Canvas::new(1, 1), vec![], 0.0);
            for _ in 0..15 {
                o.tick(0);
                o.paint(&mut c, 0);
                steps.push(o.focus.1 - last);
                last = o.focus.1;
            }
            assert!(o.focus == (2, 1.0) && steps.iter().all(|s| *s < 0.11), "{steps:?}");
            assert_eq!(sight(&o), ["cy", "ed", "flo", "gus", "kim"]);
            let corner = c.pixel(o.plan.w - 2, o.plan.lounge_y - 20);
            o.mouse = None;
            run(&mut o, 1.0);
            assert_eq!((o.focus.1, sight(&o).len()), (0.0, 12));
            o.paint(&mut c, 0);
            assert!(c.pixel(o.plan.w - 2, o.plan.lounge_y - 20) & 0xFF > corner & 0xFF, "light again");
        });
    }

    #[test]
    fn the_cat_sits_with_who_waits_the_longest() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let asks = |id: &str, since: i64| Person { since, ..person(id, State::NeedsYou, vec![]) };
            let mut c = Canvas::new(1, 1);
            let mut at = |o: &mut Office, unix: i64| {
                for _ in 0..60 * STEPS_PER_SECOND {
                    o.tick(unix);
                    o.paint(&mut c, unix);
                }
                assert!(!o.lively(), "the cat is where it wants to be");
                let near = |w: &&Worker| (w.x - o.cat.x).abs() < 24.0 && (w.y - o.cat.y).abs() < 24.0;
                o.workers.iter().filter(|_| o.cat.away).find(near).map(|w| w.person.id.clone())
            };
            // Four desks: each way to sit. Nobody knows since when the first one waits.
            o.update(news(vec![
                asks("a", 0),
                asks("b", 1500),
                asks("c", 1400),
                asks("d", 1600),
                person("e", WORK, vec![]),
            ]));
            assert_eq!(at(&mut o, 1999), None, "not long enough");
            assert_eq!(at(&mut o, 2000).as_deref(), Some("c"));
            assert_eq!(at(&mut o, 9000).as_deref(), Some("c"), "it stays");
            o.resize(1280, 800);
            assert!(!o.lively(), "in another window it sits there at once");
            assert_eq!(at(&mut o, 9000).as_deref(), Some("c"));
            o.update(news(vec![asks("b", 1500), person("c", WORK, vec![]), asks("d", 1600)]));
            o.tick(9000);
            let hall = o.cat.path.iter().any(|p| p.0 < CORRIDOR as f32);
            assert!(!hall, "they are in one row");
            assert_eq!(at(&mut o, 9000).as_deref(), Some("b"), "the next one");
            o.update(news(vec![person("b", WORK, vec![]), asks("d", 1600)]));
            assert_eq!(at(&mut o, 9000).as_deref(), Some("d"));
            o.update(news(vec![person("b", WORK, vec![]), person("d", WORK, vec![])]));
            assert_eq!(at(&mut o, 9000), None, "back on the robot");
            assert!(!o.cat.away);
        });
    }

    #[test]
    fn the_bird_the_lights_and_the_drinks_come_and_go() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let mut look = |asleep: usize, routine: i64, unix: i64| {
                o.update(Snapshot { asleep, routine, ..news(vec![]) });
                let mut c = Canvas::new(1, 1);
                o.paint(&mut c, unix);
                c.px
            };
            let other = |a: &[Rgb], b: &[Rgb]| a.iter().zip(b).filter(|(a, b)| a != b).count();
            // 11 June 2027 is a Friday. The clocks of the test follow this Mac.
            let time = |day: &str, hour: i64| {
                let unix = season::day(day).unwrap() * 86400 + hour * 3600;
                unix - (crate::local(unix) - unix)
            };
            let night = time("2027-06-10", 1);
            let dark = look(0, 0, night);
            assert!(other(&dark, &look(1, 0, night)) >= 4, "a light in the city");
            assert!(other(&look(1, 0, night), &look(9, 0, night)) >= 32);
            assert_eq!(other(&look(100_000, 0, night), &look(200_000, 0, night)), 0, "the city is full");
            // In its last seconds the probe is behind its hatch again.
            let late = if style == Style::Station { 52 } else { 59 };
            assert!(other(&dark, &look(0, night - late, night)) > 9, "a routine just started");
            for routine in [night - 60, night + 1] {
                assert_eq!(other(&dark, &look(0, routine, night)), 0);
            }
            // The same place in another week, so only the drinks differ much from the cooler.
            let [thursday, friday] = ["2027-06-10", "2027-06-11"].map(|day| look(0, 0, time(day, 16)));
            assert!(other(&thursday, &friday) > 200);
        });
    }

    #[test]
    fn fireworks_stay_behind_the_windows() {
        let night = season::day("2027-01-01").unwrap() * 86400 + 23 * 3600;
        let night = night - (crate::local(night) - night);
        for style in [Style::Studio, Style::Station] {
            let mut o = office(style);
            o.resize(1600, 900);
            let crew = (0..12).map(|i| intern(&i.to_string(), None, None)).collect();
            o.update(news(vec![person("boss", WORK, crew)]));
            run(&mut o, 20.0);
            // The bar across the windows, or the frame of the tunnel to the module: left, top, right and end.
            let (left, top, right, end) = if style == Style::Studio {
                (CORRIDOR as f32 + 10.0, 20.1, o.plan.w as f32, 20.8)
            } else {
                let t = &o.plan.tables[0];
                (t.x as f32 - 53.6, t.y as f32 - 52.0, t.x as f32 - 50.4, t.y as f32 - 36.0)
            };
            let (mut c, mut sparks) = (Canvas::new(1, 1), false);
            for second in 0..200 {
                o.steps += STEPS_PER_SECOND as u64;
                o.paint(&mut c, night + second);
                let (fine, wide) = (o.plan.fine, c.size().0 as usize);
                let whole = |v: f32| (v * fine).round() as usize;
                for y in whole(top)..whole(end) {
                    let row = y * wide + whole(left)..y * wide + whole(right).min(wide);
                    assert!(c.px[row.clone()] == o.room.px[row], "{style:?}: in front of it at second {second}");
                }
                sparks |= c.px != o.room.px;
            }
            assert!(sparks);
        }
    }

    #[test]
    fn who_is_read_goes_to_play() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let people =
                |unread| news((0..9).map(|i| person(&i.to_string(), State::Done { unread }, vec![])).collect());
            let players = |o: &Office| o.workers.iter().filter(|w| w.spot.is_some_and(|s| o.plan.is_fun(s))).count();
            o.update(people(true));
            let sits = players(&o);
            o.update(people(false));
            let games = (0..o.plan.sofas()).filter(|i| o.plan.is_fun(Spot::Sofa(*i))).count();
            assert!(games > 2 && sits < games);
            assert_eq!(players(&o), games.min(9), "no game stays free");
            run(&mut o, 20.0);
            assert!(o.workers.iter().all(|w| w.path.is_empty() && (w.x, w.y) == o.plan.at(w.spot.unwrap())));
        });
    }

    #[test]
    fn a_full_lounge_and_a_full_office_make_room_for_everyone() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let mut people: Vec<_> =
                (0..35).map(|i| person(&i.to_string(), State::Done { unread: i == 0 }, vec![])).collect();
            o.update(news(people.clone()));
            assert!(o.workers.iter().all(|w| matches!(w.spot, Some(Spot::Sofa(_)))));
            o.resize(320, 240);
            people.extend((0..10).map(|i| person(&format!("work{i}"), WORK, vec![])));
            people.push(person("me", State::NeedsYou, vec![]));
            o.update(news(people));
            o.snap();
            assert_eq!(o.workers.iter().filter(|w| w.at_desk()).count(), 11);
            let mut c = Canvas::new(1, 1);
            o.paint(&mut c, 0);
            let (wide, high) = c.size();
            assert!((320..330).contains(&wide) && (240..250).contains(&high), "a small picture for a small window");
            let before = c.px.clone();
            let w = o.workers.last().unwrap();
            o.mouse = mouse(
                &o.plan,
                (w.x + if style == Style::Station { w.aside(style).0 } else { 0.0 }) as i32,
                w.y as i32 - 10,
            );
            o.paint(&mut c, 0);
            assert!(c.px != before, "the mouse follows the smaller picture");
            let mut points = std::collections::HashSet::new();
            for w in &o.workers {
                assert!(w.spot.is_some());
                assert!(points.insert((w.x as i32, w.y as i32)));
                assert!(w.x < o.plan.w as f32 && w.y < o.plan.h as f32);
            }
        });
    }

    #[test]
    fn who_sits_stays() {
        each(|style| {
            // One thread that starts and ends again and again must not make everybody jump.
            let people = |work: i32, all: i32| {
                let state = |i| if i < work { WORK } else { State::Done { unread: false } };
                news((0..all).map(|i| person(&i.to_string(), state(i), vec![])).collect())
            };
            for screen in [(2560, 1520), (1728, 2100), (3440, 1440), (1080, 1920), (1280, 800)] {
                for (work, rest) in (1..12).flat_map(|w| [0, 2, 4, 5, 8].map(|r| (w, r))) {
                    let mut o = office(style);
                    o.resize(screen.0, screen.1);
                    let mut plans = vec![];
                    for n in [work, work - 1, work, work - 1, work] {
                        o.update(people(n, work + rest));
                        (0..62 * STEPS_PER_SECOND).for_each(|_| o.tick(0));
                        plans.push(o.plan.clone());
                    }
                    assert!(plans[1..].iter().all(|p| *p == plans[1]), "{screen:?} {work} {rest} {plans:?}");
                }
            }
        });
    }

    #[test]
    fn it_still_moves_after_a_year() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            o.update(news(vec![person("x", State::Working(Act::Think), vec![])]));
            assert!(!o.lively());
            o.update(news(vec![person("x", State::Working(Act::Think), vec![intern("1", None, None)])]));
            o.steps = 365 * 86400 * STEPS_PER_SECOND;
            assert!(o.lively(), "the balloon goes up");
            (0..10 * STEPS_PER_SECOND).for_each(|_| o.tick(0));
            assert_eq!(o.time, 365.0 * 86400.0 + 10.0);
            assert!((o.workers[0].floats[0].x - o.workers[0].x).abs() < 40.0);
            assert!(!o.lively(), "now it only sways");
        });
    }

    #[test]
    fn a_new_version_is_a_parcel_at_the_door() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let mut look = |newer, problem: Option<&str>| {
                o.update(Snapshot { newer, problem: problem.map(Into::into), ..news(vec![]) });
                let ((x, y), mut c) = (o.plan.parcel(), Canvas::new(1, 1));
                o.paint(&mut c, 0);
                c.pixel(x, y - 6)
            };
            let floor = look(false, None);
            let parcel = look(true, None);
            assert_ne!(parcel, floor);
            assert_eq!(
                look(false, Some("Cannot read")),
                look(true, Some("Cannot read")),
                "an error says nothing about it"
            );
            assert_eq!(look(false, None), floor, "the new version runs");
        });
    }

    #[test]
    fn a_picture_that_is_painted_in_parts_is_the_same() {
        each(|style| {
            let mut o = office(style);
            o.resize(1600, 900);
            let (start, mut parts, mut changed) = (1_798_000_000, Canvas::new(1, 1), 0);
            const S: i64 = STEPS_PER_SECOND as i64;
            for step in 0..S * 40 {
                // The sun sets in the mean time.
                let (second, now) = (step / S, start + step / S + step / (8 * S) * 1500);
                if step % S == 0 {
                    let mut news = crate::demo::at(second as f32, now);
                    if second % 16 > 11 {
                        // The figures and the accounts come and go.
                        (news.tokens, news.limits) = (None, vec![]);
                    }
                    for p in news.people.iter_mut().filter(|p| second % 14 > 8 && !p.interns.is_empty()) {
                        // Who has a team starts to need you, and works again.
                        p.state = State::NeedsYou;
                    }
                    o.update(news);
                    let machine = o.plan.shelf.as_ref().unwrap().place(second as usize / 9 % 4);
                    o.mouse = match second % 9 {
                        // On a machine the rest of the office gets dark.
                        1 | 2 | 4 => mouse(&o.plan, machine.0 + 4, machine.1 + 12),
                        n => (n % 3 == 0).then_some((700, 300)),
                    };
                }
                o.tick(now);
                changed += o.paint(&mut parts, now) as i32;
                if step % 13 == 0 {
                    // The same with a new room.
                    let (room, mut whole) = (std::mem::replace(&mut o.room, Canvas::new(1, 1)), Canvas::new(1, 1));
                    o.stale = true;
                    o.paint(&mut whole, now);
                    assert!(room.px == o.room.px, "the room at step {step}");
                    assert!(parts.px == whole.px, "step {step}");
                    o.room = room;
                    assert!(!o.paint(&mut parts, now), "nothing moved");
                }
            }
            assert!(changed > 100);
        });
    }

    #[test]
    fn any_window_size_can_be_painted() {
        each(|style| {
            let mut o = office(style);
            let many = (0..30).map(|i| intern(&format!("i{i}"), None, None)).collect();
            o.update(news(vec![
                person("x", State::NeedsYou, many),
                person("y", State::Napping("15:00".into()), vec![]),
            ]));
            for (w, h) in [(1, 1), (50, 900), (900, 40), (320, 240), (3456, 2234), (5120, 1440)] {
                o.resize(w, h);
                run(&mut o, 1.0);
                assert!(o.plan.w as f32 * o.plan.zoom >= w as f32 && o.plan.h as f32 * o.plan.zoom >= h as f32);
            }
        });
    }

    #[test]
    fn a_change_of_style_keeps_everybody_and_the_picture_is_that_of_the_style() {
        let now = 1_798_000_000;
        let demo = |o: &mut Office| {
            o.resize(1600, 900);
            o.update(crate::demo::at(9.0, now));
            (0..40 * STEPS_PER_SECOND).for_each(|_| o.tick(now));
        };
        let (mut o, mut c) = (office(Style::Studio), Canvas::new(1, 1));
        demo(&mut o);
        let who = |o: &Office| -> Vec<_> {
            o.workers.iter().map(|w| (w.person.id.clone(), w.at_desk(), w.floats.len(), w.papers)).collect()
        };
        let before = who(&o);
        for style in
            [Style::Pixel, Style::Station, Style::Studio, Style::Pixel, Style::Pixel, Style::Studio, Style::Station]
        {
            o.set_style(style);
            assert_eq!((o.plan.style, who(&o)), (style, before.clone()));
            assert!(o.workers.iter().all(|w| w.path.is_empty() && (w.x, w.y) == o.plan.at(w.spot.unwrap())));
            o.paint(&mut c, now);
            assert_eq!((o.pixels.is_some(), o.room.w > 1), (style == Style::Pixel, style != Style::Pixel));
            // On a new canvas it is the same.
            let mut whole = Canvas::new(1, 1);
            o.stale = true;
            o.paint(&mut whole, now);
            assert!(c.size() == whole.size() && c.px == whole.px, "{style:?}");
            assert!(!o.paint(&mut c, now), "nothing moved");
        }
    }

    #[test]
    fn in_the_station_nobody_outside_is_behind_a_post_or_an_airlock() {
        let mut o = office(Style::Station);
        for (w, h) in [(1600, 900), (640, 480), (1080, 1920), (900, 1600), (2560, 1440)] {
            o.resize(w, h);
            for (calls, count) in (0..4).flat_map(|calls| [2, 3, 6, 9].map(|count| (calls, count))) {
                let crew = |n: usize| (0..2 + n % 2).map(|i| intern(&format!("{n}-{i}"), None, None)).collect();
                let state = |n| if n < calls { State::NeedsYou } else { WORK };
                o.update(news((0..count).map(|n| person(&n.to_string(), state(n), crew(n))).collect()));
                run(&mut o, 20.0);
                let places: Vec<_> = station::outside(&o.plan, &o.workers).into_iter().collect();
                let rows = (0..9).map(|r| o.plan.row(r) as f32);
                let all: usize = (0..count).map(|n| 2 + n % 2).sum();
                assert_eq!(places.len(), all, "{w}x{h}: each one has a place");
                for (n, (id, (x, y))) in places.iter().enumerate() {
                    let floor = rows.clone().find(|floor| floor > y).unwrap();
                    let near = |&(left, top, wide, high): &(i32, i32, i32, i32)| {
                        (left - 6..left + wide + 6).contains(&(*x as i32)) && (top..top + high).contains(&(*y as i32))
                    };
                    let walls = station::before_glass(&o.plan, floor, &o.calls);
                    assert!(!walls.iter().any(near), "{w}x{h}, {calls} calls: {id} at {x}, {y}");
                    let apart = |(_, at): &(String, (f32, f32))| (at.0 - x).hypot(at.1 - y) > 12.0;
                    assert!(count > 3 || w < h || places[..n].iter().all(apart), "{w}x{h}: {id} is behind another one");
                }
            }
        }
    }

    #[test]
    fn whose_line_broke_stays_in_sight_when_the_boss_walks_away() {
        let mut o = office(Style::Station);
        o.resize(1600, 900);
        let team =
            |state, ended| news(vec![person("a", state, vec![intern("1", None, ended)]), person("b", WORK, vec![])]);
        o.update(team(WORK, None));
        run(&mut o, 20.0);
        o.update(team(State::Done { unread: true }, Some(false)));
        for step in 0..12 * 8 {
            o.tick(0);
            let paint = |o: &mut Office| {
                let mut c = Canvas::new(1, 1);
                o.stale = true;
                o.paint(&mut c, 0);
                c.px
            };
            let with = paint(&mut o);
            let floats = o.workers.iter_mut().map(|w| std::mem::take(&mut w.floats)).collect::<Vec<_>>();
            assert!(with != paint(&mut o), "gone at step {step}");
            o.workers.iter_mut().zip(floats).for_each(|(w, f)| w.floats = f);
        }
    }

    #[test]
    fn who_is_out_of_tokens_sleeps_on_each_seat() {
        for style in [Style::Studio, Style::Station] {
            let mut o = office(style);
            o.resize(1600, 900);
            let state = State::Napping("9:00".into());
            o.update(news((0..14).map(|i| person(&i.to_string(), state.clone(), vec![])).collect()));
            run(&mut o, 40.0);
            let paint = |o: &mut Office| {
                let mut c = Canvas::new(1, 1);
                o.stale = true;
                o.paint(&mut c, 0);
                c.px
            };
            let naps = paint(&mut o);
            // The same people on the same seats, and nothing to see about them.
            o.workers.iter_mut().for_each(|w| w.person.state = WORK);
            let sits = paint(&mut o);
            let (wide, fine) = ((o.plan.w as f32 * o.plan.fine).ceil() as usize, o.plan.fine);
            for w in &o.workers {
                let at =
                    |x: i32, up: i32| ((w.y - up as f32) * fine) as usize * wide + ((w.x + x as f32) * fine) as usize;
                let other = (-9..9).flat_map(|x| (10..44).map(move |up| (x, up))).filter(|(x, up)| {
                    let n = at(*x, *up);
                    sits[n] != naps[n]
                });
                assert!(other.count() > 20, "{style:?} {:?}", w.spot.map(|_| (w.x, w.y)));
            }
        }
    }

    #[test]
    fn each_style_is_in_the_list_at_its_number() {
        for (n, (style, name, _)) in Style::ALL.into_iter().enumerate() {
            assert!(style as usize == n && Style::named(name) == Some(style));
        }
    }

    #[test]
    fn the_pixel_style_forgets_who_is_gone() {
        let mut o = office(Style::Pixel);
        o.resize(1600, 900);
        for n in [30, 3, 12] {
            let crew = (0..4).map(|i| intern(&format!("{n}-{i}"), None, None)).collect();
            let mut people = vec![person("boss", WORK, crew)];
            people.extend((1..n).map(|i| person(&format!("{n} {i}"), WORK, vec![])));
            o.update(news(people));
            run(&mut o, 30.0);
            let art = o.pixels.as_ref().unwrap();
            assert_eq!(art.wardrobe(), (o.workers.len(), 4));
        }
    }
}
