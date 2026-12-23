//! The office: where everybody sits, walks and floats, and how it is painted.

use std::collections::{HashMap, VecDeque};

use crate::battery::{self, Dock};
use crate::board;
use crate::draw::{Canvas, INK, Look, Rgb, Sprite, WHITE, balloon, cut, hash, mix, text_w, wrap};
use crate::feed::{Account, Act, Intern, Limit, Person, Snapshot, State, spare_colour};
use crate::props::{self, Props};
use crate::room::{self, Art, Sun};
use crate::screen;
use crate::season::{self, Season};
use crate::tokens::Tokens;

pub const CORRIDOR: i32 = 30;
const CELL_W: i32 = 84;
const CELL_H: i32 = 78;
const BALLOONS: usize = 6;
const BENCH_SEATS: usize = 15;
/// Space above the first row.
const TOP: i32 = 8;
/// The cat has its own lane, between the desks and the lounge.
const LANE: i32 = 14;
/// Who waits for you for so many seconds gets the cat.
const LONG: i64 = 600;
/// The bird of the clock stays out for so many seconds.
const CUCKOO: i64 = 60;
const SOFA_W: i32 = 58;
const SOFA_H: i32 = 46;

pub const STEPS_PER_SECOND: u64 = 12;
/// The steps between two pictures of a calm office.
#[cfg(target_os = "macos")]
pub const CALM: u64 = 6;

const AMBER: Rgb = 0xFFFFC02E;
const RED: Rgb = 0xFFFF6B5E;
const SOFT: Rgb = 0xFFB9C0D4;
const NEEDS_YOU: &str = "Needs you";

// ── Layout ──────────────────────────────────────────────────────

/// The floor plan. Sizes are in art pixels; `zoom` is the number of screen pixels per art pixel.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub zoom: i32,
    pub w: i32,
    pub h: i32,
    pub cols: i32,
    pub regular: i32,
    pub cell_w: i32,
    row_h: i32,
    pub tables: Vec<Table>,
    pub lounge_y: i32,
    pub lounge_cols: i32,
    pub lounge_rows: i32,
    pub sofa_w: i32,
    sofa_h: i32,
    pub docks: Vec<Dock>,
    /// The left top of the whiteboard.
    pub board: Option<(i32, i32)>,
    dock_slots: i32,
}

/// What there is to do at a place in the lounge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rest {
    Sofa,
    /// Two places that belong together, the left one and the right one: armchairs with a table,
    /// beanbags at a TV, and the two ends of a ping-pong table.
    Chat(Half),
    Tv(Half),
    Pong(Half),
    Arcade,
    /// The driving simulator.
    Race,
    Fish,
    Coffee,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Half {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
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
        let column = n / BENCH_SEATS * 5 + n % 5;
        let row = n % BENCH_SEATS / 5;
        ((self.x + 48 + column as i32 * 16) as f32, (self.y - 48 + row as i32 * 20) as f32)
    }
}

impl Plan {
    /// Use the largest whole pixels that fit both the desks and the lounge.
    fn fit((width, height): (i32, i32), need: Need) -> Self {
        let plan = |zoom: i32, w: i32, h: i32| {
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
                let mut dock = Dock { first, count, x: 0, y: 0 };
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
            let dock_slots = if docks.is_empty() && board.is_none() {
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
            let lounge = |rows: i32| (h - TOP - LANE - rows * CELL_H) / SOFA_H;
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
            let lounge_rows = lounge(rows);
            let spare = h - TOP - LANE - rows * CELL_H - lounge_rows * SOFA_H;
            let row_h = CELL_H + (spare / (rows + 1)).min(24);
            let sofa_h = SOFA_H + ((spare - rows * (row_h - CELL_H)) / lounge_rows).min(16);
            for table in &mut tables {
                table.y = TOP + (rows - table.y) * row_h - 6;
            }
            let lounge_y = TOP + rows * row_h + LANE;
            let stand = |row: i32, high: i32| lounge_y + (lounge_rows - 1 - row) * sofa_h + SOFA_H - high - 4;
            for dock in &mut docks {
                dock.y = stand(dock.y, battery::HEIGHT);
            }
            let board = board.map(|(x, row)| (x, stand(row, board::HEIGHT)));
            let regular = cols * rows - reserved;
            Some(Self {
                zoom,
                w,
                h,
                cols,
                regular,
                tables,
                cell_w,
                row_h,
                lounge_y,
                lounge_cols,
                lounge_rows,
                sofa_w,
                sofa_h,
                docks,
                board,
                dock_slots,
            })
        };
        for z in (1..=16).rev() {
            if let Some(p) = plan(z, (width + z - 1) / z, (height + z - 1) / z) {
                return p;
            }
        }
        // Even at 1:1 the window is too small. Draw a larger office and scale it down.
        let widest = need.tables.iter().map(|t| t.0 as i32 + 1).max().unwrap_or(2);
        let mut w = width.max(CORRIDOR + widest * CELL_W);
        let mut h = height.max(TOP + CELL_H + LANE + SOFA_H);
        loop {
            if let Some(p) = plan(1, w, h) {
                return p;
            }
            w += w / 8;
            h += h / 8;
        }
    }

    fn desks(&self) -> i32 {
        self.regular + self.tables.len() as i32
    }

    pub fn sofas(&self) -> i32 {
        self.lounge_cols * self.lounge_rows - self.dock_slots
    }

    /// Where the wall meets the floor: just behind the first desks.
    pub fn floor(&self) -> i32 {
        TOP + self.row_h - 37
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
            0 => &[Sofa, Chat(Left), Chat(Right), Race, Pong(Left), Pong(Right), Arcade, Coffee, Fish],
            1 if wide => &[Tv(Left), Tv(Right), Sofa, Chat(Left), Chat(Right), Fish, Sofa],
            1 => &[Tv(Left), Tv(Right), Pong(Left), Pong(Right), Coffee],
            _ => &[Chat(Left), Chat(Right), Sofa, Sofa],
        };
        let rest = plan[col as usize % plan.len()];
        // No place for the other half.
        match rest {
            Chat(Left) | Tv(Left) if col + 1 == self.lounge_cols || i + 1 == self.sofas() => Sofa,
            Pong(Left) if col + 1 == self.lounge_cols || i + 1 == self.sofas() => Arcade,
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
                Rest::Arcade | Rest::Race | Rest::Tv(_) => 1,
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
        (x + side, TOP + (i / self.cols + 1) * self.row_h - 4)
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
            Spot::Desk(i) if self.faces(i) == 0 => vec![(x + 36.0, y), (x + 36.0, y + 24.0)],
            Spot::Desk(_) => vec![(x, y + 12.0)],
            Spot::Sofa(_) => vec![(x, y + 5.0)],
            Spot::Door => vec![(x, y)],
        }
    }

    fn route(&self, from: (f32, f32), left: Option<Spot>, to: Spot) -> VecDeque<(f32, f32)> {
        let mut path: VecDeque<_> = left.map_or(vec![from], |s| self.way(s)).into();
        let (mut last, hall) = (self.way(to), CORRIDOR as f32 / 2.0);
        let (start, aisle) = (path.back().map_or(from.1, |p| p.1), last.last().map_or(0.0, |p| p.1));
        if (start - aisle).abs() > 1.0 {
            path.extend([(hall, start), (hall, aisle)]);
        }
        last.reverse();
        path.extend(last);
        path.push_back(self.at(to));
        path
    }

    /// A small team floats beside the monitor or just above it.
    fn air(&self, view: i32, team: usize) -> Vec<(f32, f32)> {
        if view == 1 && team <= 4 {
            let mut low = vec![(21.0, 36.0), (-21.0, 36.0), (35.0, 42.0), (-35.0, 42.0)];
            low.truncate(team);
            low.sort_by(|a, b| f32::total_cmp(&a.0, &b.0));
            return low;
        }
        let n = team as i32;
        let gap = ((self.cell_w - 4) / n.max(1)).min(17);
        (0..n)
            .map(|i| {
                let up = match view {
                    1 => 58,
                    2 | 3 => 53 + i % 2 * 4, // Above the monitor.
                    _ => 41 + i % 2 * 4,
                };
                (((2 * i + 1 - n) * gap / 2) as f32, up as f32)
            })
            .collect()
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
    /// The work is done: confetti, since so many seconds, from this place.
    party: Option<(f32, (f32, f32))>,
}

/// An intern on a balloon or at the team table.
struct Float {
    intern: Intern,
    balloon: Sprite,
    mini: Sprite,
    seated: bool,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    /// After the end: did it go well, and how long ago.
    end: Option<(bool, f32)>,
}

impl Worker {
    /// Where the string of a balloon at this x is tied: to a side of the chair, or to a hand.
    fn hand(&self, x: f32) -> (f32, f32) {
        match self.works() {
            true => (self.x + if x < self.x { -7.0 } else { 7.0 }, self.y - if self.view == 1 { 8.0 } else { 13.0 }),
            false => (self.x + 8.0, self.y - 10.0),
        }
    }

    fn at_desk(&self) -> bool {
        matches!(self.spot, Some(Spot::Desk(_)))
    }

    /// Sits at the desk?
    fn works(&self) -> bool {
        self.at_desk() && self.path.is_empty()
    }

    /// How far it goes to each side, up and down from its feet, with the monitor in front of it.
    fn size(&self) -> (i32, i32, i32) {
        if self.works() && self.view == 1 { (27, 49, 3) } else { (12, 32, 2) }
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
    /// It is not on the robot.
    away: bool,
}

pub struct Office {
    workers: Vec<Worker>,
    cat: Cat,
    plan: Plan,
    screen: (i32, i32),
    /// Seconds that a plan with larger pixels was possible.
    roomy_for: u32,
    /// The room, for this sun, for this season, and for these places in use.
    room: Canvas,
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
    hat: Option<Sprite>,
    art: Art,
    props: Props,
    accounts: HashMap<String, Account>,
    limits: Vec<(Limit, Rgb)>,
    tokens: Option<Tokens>,
    problem: Option<String>,
    steps: u64,
    /// Seconds since the start: the steps, in an f64 because an f32 stops to count after some weeks.
    time: f64,
    /// The time of the last step, in Unix seconds.
    now: i64,
    opened: bool,
    /// The mouse, in screen pixels: who is under it gets a card.
    pub mouse: Option<(i32, i32)>,
}

impl Office {
    pub fn new() -> Self {
        Self {
            workers: vec![],
            cat: Cat::default(),
            plan: Plan::fit((1, 1), Need::default()),
            screen: (0, 0),
            roomy_for: 0,
            room: Canvas::new(1, 1),
            sun: Sun::at(0),
            season: Season::Winter,
            drinks: false,
            asleep: 0,
            routine: 0,
            used: vec![],
            newer: false,
            hat: None,
            art: Art::new(),
            props: Props::new(),
            accounts: HashMap::new(),
            limits: vec![],
            tokens: None,
            problem: None,
            steps: 0,
            time: 0.0,
            now: 0,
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
            self.room.w = 0; // Paint the room again.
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
            self.room.w = 0;
            self.limits = limits;
        }
        if self.tokens.as_ref().map(board::figures) != news.tokens.as_ref().map(board::figures) {
            self.room.w = 0;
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
                party: None,
            });
        }
        for w in &mut self.workers {
            sync_floats(w, &self.accounts, self.opened);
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
            || self.plan.docks.iter().map(|t| t.count).ne(need.sets.iter().copied())
            || self.plan.tables.iter().map(|t| (t.benches, t.colour)).ne(need.tables.iter().copied());
        if changed || need.desks > self.plan.regular || need.sofas > self.plan.sofas() {
            let mut next = need;
            if next.sofas > self.plan.sofas() {
                next.desks += 1;
            }
            self.build(Plan::fit(self.screen, next));
        }
        let plan = &self.plan;
        // Team desks follow the regular desks in the same order as their leaders.
        let mut tables = plan.tables.iter().enumerate();
        for w in self.workers.iter_mut().filter(|w| !w.leaves()) {
            if w.benches() > 0 && wants_desk(&w.person.state) {
                let (i, table) = tables.next().unwrap();
                let desk = Spot::Desk(plan.regular + i as i32);
                w.spot = Some(desk);
                w.path.clear();
                w.view = 0;
                (w.x, w.y) = plan.at(desk);
                for (n, f) in w.floats.iter_mut().filter(|f| f.end.is_none()).enumerate() {
                    f.seated = true;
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
                let best = free.iter().position(|s| plan.is_fun(*s) == plays(w));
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
            for f in &mut w.floats {
                (f.x, f.y) = (f.x + w.x - x, f.y + w.y - y);
            }
        }
        let seat = self.lap();
        self.cat = Cat { seat, away: seat.is_some(), ..Cat::default() };
        (self.cat.x, self.cat.y) = seat.unwrap_or_default();
    }

    /// The place on the floor next to who waits for you the longest, when that is too long.
    fn lap(&self) -> Option<(f32, f32)> {
        let waits = |w: &&Worker| w.person.state == State::NeedsYou && w.works() && w.person.since > 0;
        let first = self.workers.iter().filter(waits).min_by_key(|w| (w.person.since, &w.person.id))?;
        if self.now - first.person.since < LONG {
            return None;
        }
        // On the free side, and in front of the desk when it stands behind one.
        let (dx, dy) = [(-20.0, 20.0), (-20.0, 3.0), (18.0, 7.0), (-18.0, 7.0)][first.view as usize];
        Some((first.x + dx, first.y + dy))
    }

    /// Where the robot is, and if it goes to the left: one way, a long rest, and back.
    fn robot(&self) -> (i32, bool) {
        let long = (self.plan.w - CORRIDOR - 34).max(1) as i64;
        let at = (self.time * 2.0) as i64 % (4 * long);
        let left = at >= 2 * long;
        (CORRIDOR + 8 + if left { long - (at - 2 * long).min(long) } else { at.min(long) } as i32, left)
    }

    /// The floor under the robot.
    fn lane(&self) -> i32 {
        self.plan.lounge_y - 4
    }

    fn move_cat(&mut self, dt: f32) {
        let (seat, (robot, left), lane) = (self.lap(), self.robot(), self.lane() as f32);
        let ride = (robot + 9) as f32;
        // Not through the big plant in the corner.
        let hall = CORRIDOR as f32 - 3.0;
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
        }
        let mut step = 40.0 * dt;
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
            self.build(Plan::fit(self.screen, self.need()));
            self.seat_all();
            self.snap();
        }
    }

    /// Active interns always have a boss at a desk.
    fn need(&self) -> Need {
        let sets = self.limits.chunk_by(|a, b| a.0.account == b.0.account).map(|set| set.len()).collect();
        let mut need = Need { sets, board: self.tokens.is_some(), ..Need::default() };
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
        self.roomy_for = 0;
        self.room = Canvas::new(0, 0); // To paint again.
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

    /// Does something move that needs all steps on the screen? Without it, one picture in `CALM`
    /// steps looks the same: the clocks of all other things change at most once in that time.
    #[cfg(any(target_os = "macos", test))]
    pub fn lively(&self) -> bool {
        let moves = |f: &Float| !f.seated && (f.end.is_some() || f.age < 1.0 || f.vx.abs() + f.vy.abs() > 8.0);
        let busy = |w: &Worker| !w.path.is_empty() || w.party.is_some() || w.floats.iter().any(moves);
        let strolls = !self.cat.path.is_empty() || (self.cat.away && self.cat.seat.is_none());
        strolls || self.workers.iter().any(|w| w.spot.is_some() && busy(w))
    }

    /// One step of 1/12 second.
    pub fn tick(&mut self, unix: i64) {
        self.now = unix;
        let dt = 1.0 / STEPS_PER_SECOND as f32;
        self.steps += 1;
        self.time = self.steps as f64 / STEPS_PER_SECOND as f64;
        // Use larger pixels again, but only with a free desk and when the office is calm for a while.
        if self.steps.is_multiple_of(STEPS_PER_SECOND) {
            let need = self.need();
            let better = Plan::fit(self.screen, Need { desks: need.desks + 1, sofas: need.sofas + 1, ..need });
            let fits = better.zoom > self.plan.zoom || (better.zoom == self.plan.zoom && better.w < self.plan.w);
            self.roomy_for = if fits { self.roomy_for + 1 } else { 0 };
            if self.roomy_for >= 60 {
                self.build(better);
                self.seat_all();
                self.snap();
            }
        }
        for w in &mut self.workers {
            let mut step = 72.0 * dt;
            while let Some(&(tx, ty)) = w.path.front() {
                let (dx, dy) = (tx - w.x, ty - w.y);
                let far = dx.abs() + dy.abs();
                if far > 0.01 {
                    w.view = if dx.abs() > dy.abs() { if dx > 0.0 { 2 } else { 3 } } else { (dy < 0.0) as i32 };
                }
                if far > step {
                    (w.x, w.y) = (w.x + dx / far * step, w.y + dy / far * step);
                    break;
                }
                step -= far;
                (w.x, w.y) = (tx, ty);
                w.path.pop_front();
                if w.path.is_empty() {
                    w.view = w.spot.map_or(0, |s| self.plan.view(s));
                }
            }
            w.party = w.party.map(|(t, at)| (t + dt, at)).filter(|(t, _)| *t < PARTY);
            float_on(w, &self.plan, self.time, dt);
        }
        self.workers.retain(|w| !(w.leaves() && w.path.is_empty()));
        self.move_cat(dt);
    }

    // ── Paint ───────────────────────────────────────────────────

    pub fn paint(&mut self, c: &mut Canvas, unix: i64) {
        let local = crate::local(unix);
        let (sun, season, drinks) = (Sun::at(local), Season::at(local), season::drinks(local));
        let places = || (0..self.plan.desks()).map(Spot::Desk).chain((0..self.plan.sofas()).map(Spot::Sofa));
        let used: Vec<Spot> = places().filter(|s| self.workers.iter().any(|w| w.spot == Some(*s))).collect();
        let same = (sun, season, drinks) == (self.sun, self.season, self.drinks) && used == self.used;
        if self.room.w != self.plan.w || !same {
            let parcel = self.newer.then_some(&self.props.parcel);
            let (limits, tokens) = (&self.limits, self.tokens.as_ref());
            self.room = room::paint(&self.plan, &self.art, (sun, season, drinks), &used, parcel, limits, tokens);
            room::homes(&mut self.room, &self.plan, sun, self.asleep);
            self.hat = season.hat().map(props::draw);
            (self.sun, self.season, self.drinks, self.used) = (sun, season, drinks, used);
        }
        (c.w, c.h) = (self.plan.w, self.plan.h);
        c.px.clone_from(&self.room.px);
        let cuckoo = (0..CUCKOO).contains(&(unix - self.routine));
        room::alive(c, &self.plan, &self.art, season, &self.used, (local, self.second(0)), cuckoo);
        for dock in &self.plan.docks {
            dock.marks(c, &self.limits, unix);
        }

        let mut order: Vec<&Worker> = self.workers.iter().filter(|w| w.spot.is_some()).collect();
        order.sort_by(|a, b| a.y.total_cmp(&b.y));
        for w in order.iter().filter(|w| w.person.state == State::NeedsYou && w.works()) {
            c.glow(w.x as i32, w.y as i32 - 12, 52, 34, AMBER & 0xFFFFFF | 0x90 << 24);
        }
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
        // The lane of the robot is in front of the desks and behind the lounge. The cat can be further away.
        let (robot, cat) = (self.plan.lounge_y as f32, if self.cat.away { self.cat.y } else { f32::MAX });
        let behind = |y: f32| order.partition_point(|w| w.y < y);
        let (robot, cat) = (behind(robot), behind(cat));
        for (n, w) in order.iter().map(Some).chain([None]).enumerate() {
            if n == robot {
                self.paint_robot(c);
            }
            if n == cat && self.cat.away {
                self.paint_cat(c);
            }
            if let Some(w) = w {
                self.paint_person(c, w);
            }
        }
        for w in &order {
            for f in &w.floats {
                self.paint_float(c, f);
            }
            self.paint_mood(c, w);
        }
        for (t, (x, y)) in self.workers.iter().filter_map(|w| w.party) {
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
        // All is soft, except who needs you.
        c.soften();
        for w in order.iter().filter(|w| w.person.state == State::NeedsYou) {
            self.paint_mood(c, w);
        }
        self.paint_notes(c, unix);
        let (w, h) = self.screen;
        if w > 0 && (c.w > w || c.h > h) {
            // Downsample in place. Every source pixel is at or after its destination.
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = self.art_pixel(x, y);
                    c.px[(y * w + x) as usize] = c.px[(sy * c.w + sx) as usize];
                }
            }
            (c.w, c.h) = (w, h);
            c.px.truncate((w * h) as usize);
        }
    }

    fn art_pixel(&self, x: i32, y: i32) -> (i32, i32) {
        let (w, h) = self.screen;
        if w > 0 && (self.plan.w > w || self.plan.h > h) {
            (x * self.plan.w / w, y * self.plan.h / h)
        } else {
            (x / self.plan.zoom, y / self.plan.zoom)
        }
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
        let ((x, left), y) = (self.robot(), self.lane());
        c.oval(x + 9, y + 1, 11, 2, 0x48000000);
        c.pill(x - 1, y - 5, 20, 6, INK);
        c.rect(x, y - 4, 18, 2, 0xFFD5D9E4);
        c.rect(x, y - 2, 18, 2, 0xFF8C93A8);
        c.rect(if left { x + 1 } else { x + 16 }, y - 4, 1, 1, 0xFF5BD17F);
        if !self.cat.away {
            self.paint_long_cat(c, &self.props.cat, (x + 9, y - 3), left);
        }
    }

    /// The cat on the floor: it walks, or it sits next to somebody and looks at you.
    fn paint_cat(&self, c: &mut Canvas) {
        let (x, y) = (self.cat.x.round() as i32, self.cat.y.round() as i32);
        c.oval(x, y, 8, 2, 0x48000000);
        if !self.cat.path.is_empty() || self.cat.seat.is_none() {
            let feet = if (self.time * 4.0) as i64 % 2 == 0 { &self.props.cat } else { &self.props.step };
            return self.paint_long_cat(c, feet, (x, y + 1), self.cat.left);
        }
        let (cat, lift) = (&self.props.sits, self.beat(3.0, 0));
        c.blit(cat, x - 5, y + 1 - cat.h);
        // Its tail lies on the floor, and the tip goes up and down.
        for (colour, fat) in [(INK, 1), (0xFFF28C3A, 0)] {
            c.rect(x + 2, y - 2 - fat, 5, 2 + 2 * fat, colour);
            c.rect(x + 6, y - 4 - lift - fat, 2, 3 + lift + 2 * fat, colour);
        }
        if let Some(hat) = &self.hat {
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
        if let Some(hat) = &self.hat {
            c.blit(hat, if left { x - 4 } else { x + 4 } - hat.w / 2, y - 8 - hat.h);
        }
    }

    fn paint_person(&self, c: &mut Canvas, w: &Worker) {
        let seed = hash(&w.person.id);
        // The strings go behind the head.
        for f in w.floats.iter().filter(|f| f.end.is_none() && !f.seated) {
            let from = boss_of(f, w).map_or(w.hand(f.x), |b| (b.x, b.y + 1.0));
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
            let stands = !matches!(rest, Some(Rest::Sofa | Rest::Chat(_) | Rest::Tv(_) | Rest::Race));
            let frame = match w.person.state {
                _ if !rests => [0, 1, 2, 1][(self.time * 6.0) as usize % 4],
                _ if stands => 1,
                State::Done { unread: true } => 5, // It holds the result for you.
                _ => 7,
            };
            // Who plays, moves with the stick or with the road.
            let x = x + match rest.filter(|_| rests) {
                Some(Rest::Arcade) => self.beat(2.0, seed),
                Some(Rest::Race) => room::bend(self.second(0)).signum(),
                _ => 0,
            };
            c.rect(x - 6, y - 1, 12, 2, 0x40000000);
            self.body(c, w, (frame, w.view), (x, y - 31), seed);
            match rest.filter(|_| rests) {
                Some(Rest::Tv(_)) => room::beanbag(c, x, y),
                Some(Rest::Race) => room::race_seat(c, w.x as i32, y),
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
                Rest::Arcade | Rest::Race | Rest::Fish | Rest::Tv(_) => {}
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
        c.part(&w.look.sheet, (frame * 16, view.min(2) * 32, 16, 32), x - 8, y, view == 3);
        let asleep = matches!(w.person.state, State::Napping(_)) && w.path.is_empty();
        if view == 0 && (asleep || (self.time + (seed % 97) as f64) % (4.0 + (seed % 9) as f64 * 0.5) < 0.5) {
            c.part(&w.look.lids, (frame * 16, 0, 16, 32), x - 8, y, false);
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
            for (colour, fat) in [(INK, 1), (0, 0)] {
                for n in 0..9 {
                    let side = 6 + (n + 1) / 2 * (1 + wave) / 2;
                    let fill = if colour != 0 { colour } else { [w.shirt, w.look.skin][(n > 3) as usize] };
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
        let (toy, desk) = (self.props.toy(seed), pile(w.view));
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
            c.blit(&self.props.bulb, x + 8, y - 37);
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
                c.blit(&self.props.cloud, x - 8, y - 41);
            }
            State::Napping(_) => {
                for n in 0..=(self.second(0) / 2 % 3) as i32 {
                    c.label("z", x + 8 - n * 4, y + 1 - n * 5, WHITE);
                }
            }
            _ => {}
        }
    }

    fn paint_float(&self, c: &mut Canvas, f: &Float) {
        let (x, y) = (f.x.round() as i32, f.y.round() as i32);
        if f.seated {
            c.part(&f.mini, (0, 0, 11, 10), x - 5, y - 9, false);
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
                c.blit(&f.balloon, bx, by);
            }
            None if f.age < 0.5 => {
                // Inflate.
                let r = (f.age * 10.0) as i32;
                c.pill(x - r / 2 - 1, y - 11 - r, r + 2, r + 2, self.colour(&f.intern.account));
            }
            None => c.blit(&f.balloon, bx, by),
        }
        // The intern, with legs that swing.
        let seed = hash(&f.intern.id);
        let swing = if f.end.is_some() { self.beat(0.1, seed) } else { self.beat(4.0, seed) };
        c.part(&f.mini, (0, 0, 11, 10), x - 5, y - 9, false);
        c.part(&f.mini, (0, 10, 11, 4), x - 5 + swing, y + 1, false);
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

    /// Who is under the mouse, in art pixels: a person, or one of its interns.
    fn under(&self, (x, y): (i32, i32)) -> Option<(&Worker, Option<&Float>)> {
        let over = |cx: f32, cy: f32, (side, up, down)| within((x, y), (cx as i32, cy as i32), (side, up, down));
        let here = || self.workers.iter().filter(|w| w.spot.is_some());
        let intern = here().find_map(|w| {
            let near = |f: &&Float| f.end.is_none() && over(f.x, f.y, (6, if f.seated { 10 } else { 22 }, 5));
            w.floats.iter().find(near).map(|f| (w, Some(f)))
        });
        intern.or_else(|| here().find(|w| over(w.x, w.y, w.size())).map(|w| (w, None)))
    }

    /// The link that opens the thread under the mouse in T3 Code.
    #[cfg(any(target_os = "macos", test))]
    pub fn link(&self) -> Option<String> {
        let (x, y) = self.mouse?;
        let person = &self.under(self.art_pixel(x, y))?.0.person;
        let safe = |b: u8| match b {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        };
        let [machine, id] = [&person.machine, &person.id].map(|s| s.bytes().map(safe).collect::<String>());
        (!machine.is_empty()).then(|| format!("t3code://threads/{machine}/{id}"))
    }

    /// The only words: who is under the mouse, and what is wrong.
    fn paint_notes(&self, c: &mut Canvas, unix: i64) {
        if let Some(p) = &self.problem {
            let s = cut(p, c.w - 20, false);
            c.pill(c.w / 2 - text_w(&s) / 2 - 5, 8, text_w(&s) + 10, 13, INK);
            c.text(&s, c.w / 2 - text_w(&s) / 2, 11, RED);
        }
        let Some((x, y)) = self.mouse.map(|(x, y)| self.art_pixel(x, y)) else { return };
        // Since when, unless it just began.
        let lasts = |what: &str, since: i64| match unix - since {
            60.. if since > 0 => format!("{what}, {}", span(unix - since)),
            _ => what.into(),
        };
        match self.under((x, y)) {
            Some((_, Some(f))) => {
                let what = if f.intern.needs_you { NEEDS_YOU } else { doing(f.intern.act) };
                let note = lasts(what, f.intern.since);
                let place = (f.x as i32, f.y as i32 - if f.seated { 10 } else { 22 }, f.y as i32 + 6);
                return self.card(c, &f.intern.title, &f.intern.account, &note, place);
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
                let (_, up, down) = w.size();
                let place = (w.x as i32, w.y as i32 - up, w.y as i32 + down + 1);
                return self.card(c, &w.person.title, &w.person.account, &note, place);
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
        let (px, py) = self.plan.parcel();
        if self.newer && within((x, y), (px, py), (6, 11, 1)) {
            self.card(c, "A new version is ready", "Inhuman Resources", "Run ./app.sh", (px, py - 11, py + 2));
        }
    }

    /// A card above `top`, or below `end` when there is no room above.
    fn card(&self, c: &mut Canvas, title: &str, account: &str, note: &str, (x, top, end): (i32, i32, i32)) {
        let lines = wrap(title, (c.w - 20).clamp(20, 150), 3);
        let name = self.accounts.get(account).map_or(account, |a| a.name.as_str());
        let name = cut(name, (c.w - 32 - text_w(note)).max(12), false);
        let name = name.as_str();
        let last = text_w(name) + 18 + text_w(note);
        let wide = lines.iter().map(|l| text_w(l)).max().unwrap_or(0).max(last) + 10;
        let high = lines.len() as i32 * 10 + 17;
        let left = (x - wide / 2).clamp(2, (c.w - wide - 2).max(2));
        let y = if top - high - 3 >= 2 { top - high - 3 } else { (end + 3).min(c.h - high - 2) };
        c.pill(left + 1, y + 2, wide, high, 0x60000000);
        c.pill(left - 1, y - 1, wide + 2, high + 2, INK);
        c.pill(left, y, wide, high, 0xFF262B42);
        for (i, line) in lines.iter().enumerate() {
            c.text(line, left + 5, y + 4 + i as i32 * 10, WHITE);
        }
        let y = y + high - 12;
        c.pill(left + 5, y, 7, 7, self.colour(account));
        c.text(name, left + 15, y, SOFT);
        c.text(note, left + 23 + text_w(name), y, if note.starts_with(NEEDS_YOU) { AMBER } else { WHITE });
    }

    fn colour(&self, account: &str) -> Rgb {
        colour_of(&self.accounts, account)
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

/// Where the papers of the interns go, seen from the chair of who looks this way.
fn pile(view: i32) -> (i32, i32) {
    [(-3, 7), (20, -17), (41, -14), (-41, -14)][view as usize]
}

/// How long the confetti flies.
const PARTY: f32 = 1.6;
const CONFETTI: [Rgb; 6] = [0xFFFF5A5A, AMBER, 0xFF5BD17F, 0xFF5AA9FF, 0xFFFF7AD0, WHITE];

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

fn wants_desk(s: &State) -> bool {
    matches!(s, State::Working(_) | State::NeedsYou)
}

fn span(seconds: i64) -> String {
    match seconds.max(0) {
        s @ 0..3600 => format!("{}m", s / 60),
        s @ 3600..172_800 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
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

fn sync_floats(w: &mut Worker, accounts: &HashMap<String, Account>, opened: bool) {
    for f in &mut w.floats {
        let now = w.person.interns.iter().find(|i| i.id == f.intern.id);
        let ended = now.map_or(Some(true), |i| i.ended);
        if let Some(i) = now {
            f.intern = i.clone();
        }
        if let (Some(ok), None) = (ended, f.end) {
            f.end = Some((ok, 0.0));
            (f.vx, f.vy) = (0.0, -20.0);
            if !ok {
                f.balloon = balloon(0xFF8C8F98);
            }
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
            let (x, y) = w.hand(w.x);
            let age = if opened { 0.0 } else { 9.0 };
            w.floats.push(Float {
                intern: i.clone(),
                balloon: balloon(colour_of(accounts, &i.account)),
                mini: crate::draw::mini(hash(&i.id), colour_of(accounts, &i.account)),
                seated: false,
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

fn float_on(w: &mut Worker, plan: &Plan, time: f64, dt: f32) {
    if w.floats.iter().all(|f| f.seated) {
        return;
    }
    let row: Vec<String> = team(w).iter().filter(|f| !f.seated).map(|f| f.intern.id.clone()).collect();
    let air = plan.air(w.view_at_rest(), row.len());
    let goals: HashMap<String, (f32, f32)> =
        row.into_iter().zip(air).map(|(id, (dx, up))| (id, (w.x + dx, w.y - up))).collect();
    let (hand, works) = (w.hand(w.x), w.works());
    let (pile, desk) = if works { pile(w.view) } else { (16, -2) };
    let (pile, desk) = (w.x + pile as f32, w.y + desk as f32);
    let mut delivered = 0;
    for f in &mut w.floats {
        if f.seated {
            continue;
        }
        let goal = goals.get(&f.intern.id).copied();
        f.age += dt;
        let phase = (hash(&f.intern.id) % 100) as f32;
        match &mut f.end {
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
                let sway = |speed: f64| (time * speed + phase as f64).sin() as f32 * 1.4;
                let (gx, gy) = (gx + sway(0.3), gy + sway(0.45));
                // A soft spring: the balloon trails behind when the boss walks.
                f.vx += ((gx - f.x) * 30.0 - f.vx * 7.0) * dt;
                f.vy += ((gy - f.y) * 30.0 - f.vy * 7.0) * dt;
                (f.x, f.y) = (f.x + f.vx * dt, f.y + f.vy * dt);
            }
        }
    }
    w.floats.retain(|f| match f.end {
        Some((true, t)) => {
            let landed = f.y >= desk && t > 0.1;
            delivered += landed as i32;
            !landed
        }
        Some((false, t)) => t < 2.6,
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

    fn run(o: &mut Office, seconds: f32) {
        let mut c = Canvas::new(1, 1);
        for _ in 0..(seconds * 12.0) as i32 {
            o.tick(0);
            o.paint(&mut c, 0);
        }
    }

    const WORK: State = State::Working(Act::Edit);

    #[test]
    fn a_thread_walks_in_works_rests_and_goes_home() {
        let mut o = Office::new();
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
    }

    #[test]
    fn interns_float_then_deliver_or_fly_away() {
        let mut o = Office::new();
        o.resize(1600, 900);
        o.update(news(vec![person(
            "x",
            WORK,
            vec![intern("1", None, None), intern("2", None, None), intern("3", Some("1"), None)],
        )]));
        run(&mut o, 3.0);
        let w = &o.workers[0];
        assert_eq!(w.floats.len(), 3);
        assert!(w.floats.iter().all(|f| f.y < w.y - 25.0), "they float above the head");
        assert!(boss_of(&w.floats[2], w).is_some_and(|b| b.intern.id == "1"));
        o.update(news(vec![person(
            "x",
            WORK,
            vec![intern("1", None, Some(true)), intern("2", None, Some(false)), intern("3", Some("1"), None)],
        )]));
        run(&mut o, 3.0);
        let w = &o.workers[0];
        assert_eq!((w.papers, w.floats.len()), (1, 1), "one paper; the failed one brings none");
        assert!(boss_of(&w.floats[0], w).is_none(), "the last one is now tied to the boss");
    }

    #[test]
    fn everybody_gets_a_place_of_their_own() {
        let mut o = Office::new();
        o.resize(1280, 800);
        for n in [3, 9, 25, 60, 4, 0] {
            o.update(news(
                (0..n).map(|i| person(&i.to_string(), if i % 5 == 4 { State::Failed } else { WORK }, vec![])).collect(),
            ));
            run(&mut o, 70.0);
            let mut spots: Vec<_> = o.workers.iter().filter_map(|w| w.spot).map(|s| format!("{s:?}")).collect();
            let desks = spots.iter().filter(|s| s.starts_with("Desk")).count();
            assert_eq!(desks as i32, (0..n).filter(|i| i % 5 != 4).count() as i32);
            spots.sort();
            spots.dedup();
            assert_eq!(spots.len(), o.workers.iter().filter(|w| w.spot.is_some()).count());
        }
    }

    #[test]
    fn a_large_team_sits_beside_its_leader_without_raising_the_wall() {
        let mut o = Office::new();
        o.resize(2000, 1254);
        let crew =
            |n| news(vec![person("lead", WORK, (0..n).map(|i| intern(&format!("helper{i}"), None, None)).collect())]);
        o.update(crew(4));
        o.update(crew(45));
        assert!(!o.lively(), "the table needs no spring animation");
        for (width, height) in [(2000, 1254), (320, 240), (1080, 1920)] {
            o.resize(width, height);
            let w = &o.workers[0];
            assert_eq!(w.floats.len(), 45);
            assert!(o.plan.floor() <= TOP + CELL_H + 24 - 37);
            assert!(w.floats.iter().all(|f| f.seated && f.x > w.x && (w.y - f.y).abs() < 45.0));
            let mut c = Canvas::new(1, 1);
            o.paint(&mut c, 0);
            let before = c.px.clone();
            let f = o.workers[0].floats.last().unwrap();
            let last = (f.x as i32 * width / o.plan.w, f.y as i32 * height / o.plan.h);
            o.mouse = Some(last);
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
    }

    #[test]
    fn every_intern_has_a_seat_and_a_card() {
        let mut o = Office::new();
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
                o.mouse = Some((x * o.plan.zoom, y * o.plan.zoom));
                o.paint_notes(&mut card, 0);
                let mut expected = Canvas::new(c.w, c.h);
                let (x, y) = (f.x as i32, f.y as i32);
                o.card(&mut expected, &f.intern.title, "b", "Edits files", (x, y - 10, y + 6));
                assert!(card.px == expected.px, "card for {}", f.intern.id);
            }
        }
    }

    #[test]
    fn a_click_opens_the_thread_and_the_card_says_how_long() {
        let mut o = Office::new();
        o.resize(1600, 900);
        let mut boss = person("mcp:launch 1", WORK, vec![intern("1", None, None)]);
        boss.since = 1000;
        o.update(news(vec![boss.clone()]));
        let zoom = o.plan.zoom;
        let at = |x: f32, y: f32| Some((x as i32 * zoom, y as i32 * zoom));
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
    }

    #[test]
    fn batteries_stay_together_and_leave_everyone_a_seat() {
        let mut o = Office::new();
        let mut snapshot = news((0..17).map(|i| person(&i.to_string(), State::Failed, vec![])).collect());
        for id in 0..10 {
            use crate::feed::Period::*;
            for period in [Session, Weekly, Fable] {
                snapshot.limits.push(Limit { account: id.to_string(), period, used: 0.0, reset: None, minutes: None });
            }
        }
        o.update(snapshot.clone());
        for (width, height) in [(1600, 900), (320, 240), (640, 960), (200, 190)] {
            o.resize(width, height);
            let plan = &o.plan;
            assert_eq!(plan.docks.len(), 10);
            assert!(plan.sofas() >= 17);
            for (i, t) in plan.docks.iter().enumerate() {
                assert_eq!((t.first, t.count), (3 * i, 3));
                assert!(t.x >= CORRIDOR && t.x + t.width() <= plan.w);
                assert!(t.y >= plan.lounge_y && t.y + battery::HEIGHT <= plan.h);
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
    }

    #[test]
    fn hovering_a_battery_shows_all_account_limits_and_only_highlights_that_row() {
        let mut o = Office::new();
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
            let x = dock.x + 6 + selected * 10;
            o.mouse = Some((x * plan.zoom, (dock.y + 15) * plan.zoom));
            let mut actual = blank();
            o.paint_notes(&mut actual, 0);
            let mut expected = blank();
            dock.card(&mut expected, &o.limits, &o.accounts["0"].name, selected as usize, 0);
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
    }

    #[test]
    fn the_whiteboard_has_its_own_place_and_a_card() {
        let mut o = Office::new();
        let mut snapshot = crate::demo::at(9.0, 0);
        o.update(snapshot.clone());
        for (width, height) in [(1600, 900), (320, 240), (640, 960), (200, 190), (3440, 1440)] {
            o.resize(width, height);
            let (plan, (x, y)) = (&o.plan, o.plan.board.unwrap());
            assert!(x >= CORRIDOR && y >= plan.lounge_y && y + board::HEIGHT <= plan.h);
            let row = |top: i32, high: i32| y < top + high && top < y + board::HEIGHT;
            assert!(
                plan.docks.iter().all(|d| !row(d.y, battery::HEIGHT) || x + board::WIDTH < d.x || d.x + d.width() < x)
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
        assert_eq!(o.room.w, plan.w, "the same figures: no new paint");
        snapshot.tokens.as_mut().unwrap().day += 100_000_000;
        o.update(snapshot.clone());
        o.paint(&mut c, 0);
        assert!(o.plan == plan && c.px != before);
        let (x, y) = plan.board.unwrap();
        o.mouse = Some(((x + 9) * plan.zoom, (y + 9) * plan.zoom));
        let (mut actual, mut expected) = (Canvas::new(plan.w, plan.h), Canvas::new(plan.w, plan.h));
        o.paint_notes(&mut actual, 0);
        board::card(&mut expected, (x, y), &snapshot.tokens.unwrap());
        assert!(actual.px == expected.px);
        snapshot.tokens = None;
        o.update(snapshot);
        assert_eq!(o.plan.board, None);
    }

    #[test]
    fn the_cat_sits_with_who_waits_the_longest() {
        let mut o = Office::new();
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
    }

    #[test]
    fn the_bird_the_lights_and_the_drinks_come_and_go() {
        let mut o = Office::new();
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
        assert!(other(&dark, &look(0, night - 59, night)) > 9, "a routine just started");
        for routine in [night - 60, night + 1] {
            assert_eq!(other(&dark, &look(0, routine, night)), 0);
        }
        // The same place in another week, so only the drinks differ much from the cooler.
        let [thursday, friday] = ["2027-06-10", "2027-06-11"].map(|day| look(0, 0, time(day, 16)));
        assert!(other(&thursday, &friday) > 200);
    }

    #[test]
    fn who_is_read_goes_to_play() {
        let mut o = Office::new();
        o.resize(1600, 900);
        let people = |unread| news((0..9).map(|i| person(&i.to_string(), State::Done { unread }, vec![])).collect());
        let players = |o: &Office| o.workers.iter().filter(|w| w.spot.is_some_and(|s| o.plan.is_fun(s))).count();
        o.update(people(true));
        let sits = players(&o);
        o.update(people(false));
        let games = (0..o.plan.sofas()).filter(|i| o.plan.is_fun(Spot::Sofa(*i))).count();
        assert!(games > 2 && sits < games);
        assert_eq!(players(&o), games.min(9), "no game stays free");
        run(&mut o, 20.0);
        assert!(o.workers.iter().all(|w| w.path.is_empty() && (w.x, w.y) == o.plan.at(w.spot.unwrap())));
    }

    #[test]
    fn a_full_lounge_and_a_full_office_make_room_for_everyone() {
        let mut o = Office::new();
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
        assert_eq!((c.w, c.h), (320, 240));
        let before = c.px.clone();
        let w = o.workers.last().unwrap();
        o.mouse = Some((w.x as i32 * c.w / o.plan.w, (w.y as i32 - 10) * c.h / o.plan.h));
        o.paint(&mut c, 0);
        assert!(c.px != before, "the mouse follows the smaller picture");
        let mut points = std::collections::HashSet::new();
        for w in &o.workers {
            assert!(w.spot.is_some());
            assert!(points.insert((w.x as i32, w.y as i32)));
            assert!(w.x < o.plan.w as f32 && w.y < o.plan.h as f32);
        }
    }

    #[test]
    fn who_sits_stays() {
        // One thread that starts and ends again and again must not make everybody jump.
        let people = |work: i32, all: i32| {
            let state = |i| if i < work { WORK } else { State::Done { unread: false } };
            news((0..all).map(|i| person(&i.to_string(), state(i), vec![])).collect())
        };
        for screen in [(2560, 1520), (1728, 2100), (3440, 1440), (1080, 1920), (1280, 800)] {
            for (work, rest) in (1..12).flat_map(|w| [0, 2, 4, 5, 8].map(|r| (w, r))) {
                let mut o = Office::new();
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
    }

    #[test]
    fn it_still_moves_after_a_year() {
        let mut o = Office::new();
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
    }

    #[test]
    fn a_new_version_is_a_parcel_at_the_door() {
        let mut o = Office::new();
        o.resize(1600, 900);
        let mut look = |newer, problem: Option<&str>| {
            o.update(Snapshot { newer, problem: problem.map(Into::into), ..news(vec![]) });
            let ((x, y), mut c) = (o.plan.parcel(), Canvas::new(1, 1));
            o.paint(&mut c, 0);
            c.px[((y - 3) * c.w + x) as usize]
        };
        let floor = look(false, None);
        let parcel = look(true, None);
        assert_ne!(parcel, floor);
        assert_eq!(look(false, Some("Cannot read")), look(true, Some("Cannot read")), "an error says nothing about it");
        assert_eq!(look(false, None), floor, "the new version runs");
    }

    #[test]
    fn any_window_size_can_be_painted() {
        let mut o = Office::new();
        let many = (0..30).map(|i| intern(&format!("i{i}"), None, None)).collect();
        o.update(news(vec![person("x", State::NeedsYou, many), person("y", State::Napping("15:00".into()), vec![])]));
        for (w, h) in [(1, 1), (50, 900), (900, 40), (320, 240), (3456, 2234), (5120, 1440)] {
            o.resize(w, h);
            run(&mut o, 1.0);
            assert!(o.plan.w * o.plan.zoom >= w && o.plan.h * o.plan.zoom >= h, "covers the window");
        }
    }
}
