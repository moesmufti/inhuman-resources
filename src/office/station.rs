//! The same people in a space station. Who is where, and what that means, is in `crate::office`. Here is
//! how it looks: decks in front of one long window, with one view of the Earth behind all of them. The places
//! that only the station has are here too: outside the glass, at an airlock and in the tunnel.

mod earth;
mod orbit;
mod things;

use std::f32::consts::TAU;
use std::rc::Rc;
use std::sync::Arc;

use super::*;
use crate::draw::Light;
use crate::room::{Extra, Lamp, lamp};
use earth::{Globe, smooth};
use things::{Hand, Skin};

// ── Places ──────────────────────────────────────────────────────

/// Space above the first row, and the height of a row.
pub const TOP: i32 = 18;
pub const ROW: i32 = 90;
/// The middle of the tunnel on the left. It connects the decks, and people come in through it.
pub const TUNNEL: f32 = 14.0;
/// Where who needs you stands, seen from its chair: in front of its airlock. At a table for two that is
/// behind the chair, and the others put their desk away for it.
pub const ASIDE: [(f32, f32); 4] = [(-14.0, 15.0), (-14.0, 3.0), (0.0, 4.0), (0.0, 4.0)];
/// How many seconds you see somebody whose line broke.
pub const LOST: f32 = 9.0;

/// The back edge and the front edge of a deck, seen from the floor of its row, and how thick it is.
const BACK: f32 = -9.0;
const FRONT: f32 = 8.0;
const THICK: f32 = 3.0;
/// The end of the glass, seen from there. Below it is a low wall, so that the work is in front of something calm.
const SILL: f32 = -34.0;
/// Half of an airlock, and of the round collar in the wall that it is in. Somebody outside fits above it.
const LOCK: f32 = 16.0;
const COLLAR: f32 = LOCK + 5.8;
/// Half of the opening of the tunnel, and its height.
const HATCH: (f32, f32) = (8.6, 41.0);
/// The width of the wall in front of the tunnel.
const SHAFT: f32 = 28.0;
/// From one person outside to the next, and how large they are.
const GAP: f32 = 23.0;
const SMALL: f32 = 0.60;
/// How far from its boss somebody can be. The line does not go along more than one or two windows.
const FAR: f32 = 74.0;

const SHADOW: Rgb = 0xFF050912;

/// The posts of the window: one after the first place, and then one after each two.
fn posts(p: &Plan) -> impl Iterator<Item = f32> {
    let end = p.w - 12;
    (1..=p.cols).step_by(2).map(|i| CORRIDOR + i * p.cell_w).filter(move |x| *x < end).map(|x| x as f32)
}

/// The floors of the rows of desks, from the top.
fn rows(p: &Plan) -> impl Iterator<Item = f32> {
    (0..(p.lounge_y - LANE - p.top) / p.row_h).map(|r| p.row(r) as f32)
}

/// Where the glass above a deck starts.
fn glass(p: &Plan, floor: f32) -> f32 {
    if floor < p.row(0) as f32 + 1.0 { 3.4 } else { floor - p.row_h as f32 + FRONT + THICK }
}

/// The wall of the lounge: its top, and where it meets the floor.
fn lounge_wall(p: &Plan) -> (f32, f32) {
    (p.lounge_y as f32 - LANE as f32 - 4.0 + FRONT + THICK, p.lounge(0).1 as f32 - 15.0)
}

/// The hatch of the probe: high on the first post, on its left side.
fn launcher(p: &Plan) -> (f32, f32) {
    let high = p.row(0) as f32 + SILL;
    (posts(p).next().unwrap_or(p.w as f32), 3.4 + (high - 3.4) * 0.22)
}

/// The middle of the airlock of a desk, and the floor of its row.
fn airlock(p: &Plan, desk: i32) -> (f32, f32) {
    (p.at(Spot::Desk(desk)).0 + ASIDE[p.faces(desk) as usize].0, p.desk(desk).1 as f32)
}

/// The part of the glass that a module covers.
fn hull(t: &Table) -> (f32, f32) {
    (t.x as f32 - 45.0, t.x as f32 + 47.0 + 80.0 * t.benches as f32)
}

/// Where the lines of a team come through the glass, close to the hand of the boss at its desk.
pub fn port(p: &Plan, w: &Worker) -> (f32, f32) {
    if let (true, Some(Spot::Desk(i))) = (w.calls(), w.spot) {
        // The hands are not free. The lines are tied to a ring on the collar of the airlock: always at the same
        // side, and not at that of the monitor.
        let ((x, floor), (dx, dy)) = (airlock(p, i), (COLLAR * 0.93, COLLAR * 0.56));
        let left = p.faces(i) == 2 && x - COLLAR - 6.0 > SHAFT || x + COLLAR + 6.0 > p.w as f32;
        return (if left { x - dx } else { x + dx }, things::lock(floor) - dy);
    }
    let (x, y) = w.hand(Style::Station, w.x);
    match w.view {
        0 => (x + if x < w.x { -2.0 } else { 2.0 }, (y - 7.0).min(w.y + 12.0 + SILL - 4.0)),
        // The monitor is before the glass: the ring is higher than its corner.
        1 => (x + 8.0, w.y - 50.0),
        _ => (x + if x < w.x { -2.0 } else { 2.0 }, w.y - 50.0),
    }
}

/// The row that somebody outside belongs to: the first floor below it.
fn row_of(p: &Plan, y: f32) -> Option<f32> {
    rows(p).find(|floor| *floor > y)
}

/// The threshold of the opening that is the closest to this height: there somebody goes into the tunnel.
pub fn gate(p: &Plan, y: f32) -> f32 {
    openings(p).map(|o| o.0).min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs())).unwrap_or(y)
}

/// The end of the free part of the last deck: a module there is closed.
pub fn free_deck(p: &Plan) -> i32 {
    let last = rows(p).last().unwrap_or(0.0);
    let modules = p.tables.iter().filter(|t| (t.y as f32 - last).abs() < 9.0).map(|t| hull(t).0 as i32 - 10);
    modules.min().unwrap_or(p.w)
}

/// A place outside for each intern: in front of glass, and not behind a post or a module. All teams of a row
/// share the window, and each takes what is close to its boss.
pub fn outside(p: &Plan, workers: &[Worker]) -> HashMap<String, (f32, f32)> {
    let mut all = HashMap::new();
    let desk = |w: &Worker| match w.spot {
        Some(Spot::Desk(i)) if i < p.regular => Some(i),
        _ => None,
    };
    for (row, floor) in rows(p).enumerate() {
        let here = |w: &&Worker| desk(w).is_some_and(|i| i / p.cols == row as i32);
        let mut teams: Vec<(f32, Vec<&Float>)> = workers
            .iter()
            .filter(here)
            .map(|w| (p.at(w.spot.unwrap()).0, team(w).into_iter().filter(|f| !f.seated).collect::<Vec<_>>()))
            .filter(|t| !t.1.is_empty())
            .collect();
        if teams.is_empty() {
            continue;
        }
        teams.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut walls: Vec<(f32, f32)> = posts(p).map(|x| (x - 1.0, x + 1.0)).collect();
        if row == 0 {
            // The way of the probe.
            let x = launcher(p).0;
            walls.push((x - 34.0, x));
        }
        walls.extend(p.tables.iter().filter(|t| (t.y as f32 - floor).abs() < 9.0).map(hull));
        walls.push((p.w as f32, p.w as f32));
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The lowest place is above an airlock.
        let (top, low) = (glass(p, floor) + 14.5, floor - 64.0);
        let sky = (low - top).clamp(0.0, 15.0);
        let (mut free, mut panes, mut from) = (vec![], vec![], SHAFT);
        for (left, right) in walls {
            let count = ((left - from) / GAP) as i32;
            if left - from > 16.0 {
                let side = (GAP * 0.4).min((left - from) / 2.0);
                panes.push((from + side, left - side));
            }
            free.extend((0..count).map(|n| from + (left - from) * (n as f32 + 0.5) / count as f32));
            from = from.max(right);
        }
        // Who drifts away keeps its place: nobody goes in front of it.
        for f in workers.iter().flat_map(|w| &w.floats).filter(|f| matches!(f.end, Some((false, _)))) {
            if row_of(p, f.y) == Some(floor) {
                free.retain(|x| (x - f.x).abs() > GAP * 0.6);
            }
        }
        let mut mine: Vec<Vec<(f32, f32)>> = vec![vec![]; teams.len()];
        for n in 0..teams.iter().map(|t| t.1.len()).max().unwrap_or(0) {
            for (t, (x, team)) in teams.iter().enumerate().filter(|(_, t)| n < t.1.len()) {
                let far = |at: f32| (at - x).abs();
                let best = (0..free.len()).min_by(|a, b| far(free[*a]).total_cmp(&far(free[*b])));
                let to = |pane: &(f32, f32)| x.clamp(pane.0, pane.1);
                let pane = panes.iter().min_by(|a, b| far(to(a)).total_cmp(&far(to(b))));
                if let Some(b) = best.filter(|b| far(free[*b]) < FAR.max(pane.map_or(0.0, |p| far(to(p))))) {
                    mine[t].push((free.remove(b), low));
                    continue;
                }
                // Very full: they are in front of each other, in the window that is the closest.
                let side = (n as f32 - (team.len() - 1) as f32 / 2.0) * 12.0;
                let x = pane.map_or(x + side, |p| (to(p) + side).clamp(p.0, p.1));
                mine[t].push((x, low - (n % 2) as f32 * 5.0));
            }
        }
        for ((boss, team), mut places) in teams.into_iter().zip(mine) {
            // Who is close to the boss is the highest: the lines of the others go below.
            let far = |at: &(f32, f32)| (at.0 - boss).abs();
            places.sort_by(|a, b| far(a).total_cmp(&far(b)));
            let most = (places.len() - 1).max(2) as f32;
            places.iter_mut().enumerate().for_each(|(n, at)| at.1 -= sky * (1.0 - n as f32 / most).max(0.0));
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
            all.extend(team.into_iter().map(|f| f.intern.id.clone()).zip(places));
        }
    }
    all
}

/// The part of an airlock that is in front of the glass, in boxes.
fn collar(x: f32, floor: f32) -> impl Iterator<Item = (f32, f32, f32, f32)> {
    let (y, high) = (things::lock(floor), COLLAR / 6.0);
    (0..6).map(move |n| {
        let half = (COLLAR * COLLAR - (COLLAR - (n as f32 + 0.7) * high).powi(2)).sqrt();
        (x - half, y - COLLAR + n as f32 * high, half * 2.0, high + 1.0)
    })
}

/// All that is in front of what is outside: the walls, the posts, and what is higher than the low wall.
pub fn before_glass(p: &Plan, floor: f32, calls: &[Spot]) -> Vec<(i32, i32, i32, i32)> {
    let (top, low, w) = (glass(p, floor), floor + SILL, p.w as f32);
    let mut all = vec![(0.0, top - 90.0, w, 90.0), (0.0, low, w, 90.0), (0.0, top, SHAFT, low - top)];
    all.extend(posts(p).map(|x| (x - 1.0, top, 2.0, low - top)));
    for i in (0..p.regular).filter(|i| (p.row(i / p.cols) as f32 - floor).abs() < 1.0) {
        let (x, called) = (p.desk(i).0 as f32, calls.contains(&Spot::Desk(i)));
        if called {
            all.extend(collar(airlock(p, i).0, floor));
            if p.faces(i) < 2 {
                // The top of the sign with the question.
                all.push((airlock(p, i).0 + 29.0, floor - 38.0, 22.0, 4.0));
            }
        }
        match p.faces(i) {
            1 if !called => all.push((x - 14.0, floor - 48.0, 28.0, 14.0)),
            // Both screens are higher at the side of who looks at them.
            2 => all.extend(
                [-1.0, 1.0]
                    .into_iter()
                    .flat_map(|m| {
                        (0..4).map(move |n| {
                            (x + m * 18.0 + m * (n as f32 * 4.4 - 8.8) + if m < 0.0 { -4.4 } else { 0.0 }, n)
                        })
                    })
                    .map(|(x, n)| (x, floor - 43.8 - n as f32 * 0.9, 4.4, 10.0)),
            ),
            _ => {}
        }
    }
    for t in p.tables.iter().filter(|t| (t.y as f32 - floor).abs() < 9.0) {
        let (from, to) = hull(t);
        all.push((from, top, to - from, low - top));
        if from - 9.0 > SHAFT {
            // The short tunnel that docks it, and the frame around its end: see `things::module`.
            let y = t.y as f32;
            all.extend([(from - 9.0, y - 54.0, 5.0, low - y + 54.0), (from - 6.0, y - 50.0, 6.0, low - y + 50.0)]);
        }
    }
    boxes(all)
}

/// The same boxes in whole units.
fn boxes(all: Vec<(f32, f32, f32, f32)>) -> Vec<(i32, i32, i32, i32)> {
    let whole = |(x, y, w, h): (f32, f32, f32, f32)| {
        let (left, top) = (x.round() as i32, y.round() as i32);
        (left, top, (x + w).round() as i32 - left, (y + h).round() as i32 - top)
    };
    all.into_iter().map(whole).collect()
}

/// Paint behind all these boxes.
fn behind_all(c: &mut Canvas, boxes: &[(i32, i32, i32, i32)], paint: impl FnOnce(&mut Canvas)) {
    fn next(c: &mut Canvas, boxes: &[(i32, i32, i32, i32)], paint: Box<dyn FnOnce(&mut Canvas) + '_>) {
        match boxes.split_first() {
            Some((first, rest)) => c.behind(*first, |c| next(c, rest, paint)),
            None => paint(c),
        }
    }
    next(c, boxes, Box::new(paint));
}

// ── The light ───────────────────────────────────────────────────

fn light_map(p: &Plan, sun: Sun, lamps: &[Lamp]) -> Light {
    let halved = if p.fine < 2.0 { 0 } else { 1 };
    let f = p.fine / (1 << halved) as f32;
    let [wide, high] = [p.w, p.h].map(|v| ((v as f32 * p.fine).ceil() as usize).div_ceil(1 << halved));
    let day = sun.light();
    let sky = [(0.58, 1.08), (0.63, 1.10), (0.73, 1.12)].map(|(n, d)| n + (d - n) * day);
    let red = [0.09, 0.00, -0.02].map(|c| c * sun.red());
    let roof = lounge_wall(p).0;
    let mut map = Vec::with_capacity(wide * high);
    for row in 0..high {
        // The lounge is a bit more closed.
        let much = 1.0 - 0.07 * smooth((row as f32 / f - roof) / 6.0);
        let here = [0, 1, 2].map(|n| (sky[n] + red[n]) * much);
        map.extend((0..wide).map(|x| {
            let side = (x as f32 / f / p.w as f32 * 2.0 - 1.0).abs().powi(3);
            here.map(|c| c * (1.0 - 0.10 * side))
        }));
    }
    room::lit_by(map, lamps, (f, wide, halved))
}

/// All lamps that are on: cool, and at the work. Only the airlock of who needs you is warm.
fn lamps(p: &Plan, used: &[Spot], calls: &[Spot], day: f32) -> Vec<Lamp> {
    const COOL: Rgb = 0xFFDDE8F0;
    let dusk = 1.0 - day;
    let mut all = vec![];
    for i in (0..p.desks()).filter(|i| used.contains(&Spot::Desk(*i))) {
        if calls.contains(&Spot::Desk(i)) {
            let (x, y) = airlock(p, i);
            all.push(lamp((x, y - 14.0), (36.0, 30.0), room::AMBER, 0.34 - 0.28 * day));
        } else {
            let (x, y) = p.at(Spot::Desk(i));
            all.push(lamp((x, y - 18.0), (52.0, 40.0), COOL, 0.03 + 0.36 * dusk));
        }
    }
    for t in &p.tables {
        let (from, to) = hull(t);
        let middle = ((from + to) / 2.0, t.y as f32 - 30.0);
        all.push(lamp(middle, ((to - from) * 0.62, 56.0), COOL, 0.02 + 0.36 * dusk));
    }
    for i in (0..p.sofas()).filter(|i| used.contains(&Spot::Sofa(*i))) {
        let (x, y) = p.at(Spot::Sofa(i));
        all.push(lamp((x, y - 20.0), (54.0, 36.0), COOL, 0.04 + 0.34 * dusk));
    }
    all
}

// ── The room ────────────────────────────────────────────────────

/// All that stays the same until somebody sits down or the time of day changes.
pub fn room(
    c: &mut Canvas,
    p: &Plan,
    (sun, season, drinks): (Sun, Season, bool),
    [used, calls, plays, naps]: [&[Spot]; 4],
    (newer, asleep): (bool, usize),
    limits: &[(Limit, Rgb)],
    (tokens, net): (Option<&Tokens>, &Net),
) {
    let (day, w, h) = (sun.light(), p.w as f32, p.h as f32);
    let (dusk, s) = (1.0 - day, Skin(day));
    let on = |i: i32| used.contains(&Spot::Desk(i));
    let calls_at = |i: i32| calls.contains(&Spot::Desk(i));
    c.light = Some(Rc::new(light_map(p, sun, &lamps(p, used, calls, day))));

    c.lit = false;
    let first = p.row(0) as f32 + SILL;
    let earth = Globe::new((w, h), 3.4 + (first - 3.4) * 0.50, day, sun.red(), sun.past_noon);
    let view = earth.clone();
    let view: Arc<dyn Fn(f32, f32, u32) -> Rgb + Send + Sync> = Arc::new(move |x, y, seed| view.pixel(x, y, seed));
    let glasses = rows(p).map(|y| (glass(p, y) - 1.0, y + SILL + 1.0));
    let (top, floor) = lounge_wall(p);
    for (top, end) in glasses.chain([(top, floor)]) {
        c.backdrop(format_args!("{sun:?} {first}"), (SHAFT - 1.0, top, w, end - top), view.clone());
    }
    towns(c, p, &earth, (asleep, calls), dusk);
    c.lit = true;
    let ends = (p.shelf.as_ref().map(|s| s.x), p.board, p.docks.first().map(|d| d.x));
    c.same(format_args!("hull {:?} {ends:?} {day}", (p.w, p.h, p.row_h, p.top, p.cell_w, p.lounge_y, p.sofa_h)), |c| {
        for y in rows(p) {
            things::low_wall(c, s, w, y);
            things::deck(c, s, w, y);
        }
        window(c, p, s);
        lounge_room(c, p, s);
        daylight(c, p, day);
    });
    if season.snows() {
        frost(c, p, day);
    }
    garland(c, p, season, dusk);
    for i in (0..p.regular).filter(|i| calls_at(*i)) {
        let (x, y) = airlock(p, i);
        things::airlock(c, s, x, y);
    }

    // The desks.
    for i in 0..p.regular {
        let ((x, y), free) = (p.desk(i), !on(i));
        let (x, y) = (x as f32, y as f32);
        let away = calls_at(i) && p.faces(i) < 2;
        match p.faces(i) {
            _ if away => things::question(c, s, airlock(p, i).0 + 40.0, y),
            0 => {
                if free {
                    room::empty_chair(c, p, i);
                }
                things::desk(c, s, x, y + 2.0, true);
            }
            1 => {
                things::desk(c, s, x, y - 8.0, false);
                room::monitor(c, x, y);
            }
            2 => things::pair(c, s, x, y),
            _ => {}
        }
        if free && p.faces(i) != 0 {
            room::empty_chair(c, p, i);
        }
    }
    for (n, t) in p.tables.iter().enumerate() {
        module(c, t, s, calls_at(p.regular + n as i32));
    }
    // In a narrow window a module comes up to its wall.
    tunnel(c, p, s);
    let floor = p.row(0) as f32;
    if season == Season::Sinterklaas {
        room::ground_shadow(c, 6.0, floor + 6.0, 5.0);
        props::shoe(&mut Pen::new(c, 5.6, floor + 6.0));
    }
    if newer {
        let (x, y) = p.parcel();
        room::ground_shadow(c, x as f32, y as f32, 7.0);
        things::crate_(&mut Pen::new(c, x as f32, y as f32));
    }
    lounge(c, p, s, (used, naps));
    // Who plays alone needs the room beside the table.
    let tables: Vec<f32> = (0..p.sofas()).filter(|i| p.rest(*i) == Rest::Solo).map(|i| p.lounge(i).0 as f32).collect();
    for (extra, x, y, on) in room::things(p, (season, drinks), plays) {
        let table = tables.iter().find(|t| (0.0..p.sofa_w as f32 * 0.5 + 14.0).contains(&(x as f32 - **t)));
        let x = match (extra, table) {
            (Extra::Plant | Extra::Snake, Some(_)) => continue,
            (Extra::Cooler | Extra::Drinks, Some(table)) => table + p.sofa_w as f32 * 0.5 + 3.0,
            _ => x as f32,
        };
        thing(c, s, extra, (x, y as f32), on);
    }
    c.lit = false;
    if let (Some(at), Some(tokens)) = (p.board, tokens) {
        things::display(c, at, &board::figures(tokens));
    }
    if let Some(shelf) = p.shelf.as_ref().filter(|_| !net.places.is_empty()) {
        orbit::paint(c, s, shelf);
    }
    things::tanks(c, s, &p.docks, limits);
    c.grain();
}

/// One small town on the night side of the Earth for each thread that you snoozed: some lights together, so
/// that it is no star. A new one does not move the others.
fn towns(c: &mut Canvas, p: &Plan, earth: &Globe, (asleep, calls): (usize, &[Spot]), dusk: f32) {
    /// Paler than a lamp, and far from the colour of who needs you.
    const LIT: Rgb = 0xFFEDE9DA;
    let free = |x: f32, y: f32| {
        let glass = rows(p).any(|floor| (glass(p, floor) + 5.0..floor + SILL - 15.0).contains(&y));
        let hull = |t: &Table| {
            let (from, to) = hull(t);
            (from - 8.0..to + 8.0).contains(&x) && (t.y as f32 - 90.0..t.y as f32).contains(&y)
        };
        let lock = |s: &Spot| {
            let Spot::Desk(i @ 0..) = *s else { return false };
            let (at, floor) = airlock(p, i);
            i < p.regular && (at - x).hypot(things::lock(floor) - y) < COLLAR + 8.0
        };
        glass
            && (SHAFT + 9.0..p.w as f32 - 9.0).contains(&x)
            && posts(p).all(|r| (r - x).abs() > 9.0)
            && !p.tables.iter().any(hull)
            && !calls.iter().any(lock)
    };
    for (n, (x, y)) in earth.towns(asleep, free).into_iter().enumerate() {
        for k in 0..26 {
            let dice = hash(&format!("street {n} {k}"));
            // Streets go out from the middle: most lights are there.
            let (turn, far) = ((dice % 5) as f32 * 1.26 + n as f32, ((dice >> 8) % 100) as f32 / 100.0);
            let out = far.powf(1.3);
            let (dx, dy) = (turn.cos() * out * 6.6, turn.sin() * out * 3.2);
            let (jx, jy) = ((dice >> 20) % 10, (dice >> 28) % 10);
            let r = 0.36 - 0.12 * far;
            let at = (x + dx + jx as f32 / 6.0 - 0.8, y + dy + jy as f32 / 9.0 - 0.5);
            c.fill(&Shape::disc(at.0, at.1, r, r * 0.86), alpha(LIT, (0.95 - 0.45 * far) * dusk));
        }
    }
}

/// The beam above the window and its posts.
fn window(c: &mut Canvas, p: &Plan, s: Skin) {
    let w = p.w as f32;
    c.fill(&Shape::rect(0.0, 0.0, w, 3.4), Paint::Down(0.0, lo(s.hull(), 0.25), 3.4, s.hull()));
    for y in rows(p) {
        let (from, to) = (glass(p, y), y + SILL);
        for x in posts(p) {
            let round = Paint::Across(x - 1.0, hi(s.hull(), 0.10), x + 1.0, lo(s.hull(), 0.38));
            c.fill(&Shape::rect(x - 1.0, from - 0.2, 2.0, to - from + 0.4), round);
            for (side, at) in [(-1.0, x - 0.9), (1.0, x + 0.9)] {
                things::corner(c, (at, from), (side, 1.0), 3.4, s.hull());
                things::corner(c, (at, to), (side, -1.0), 3.4, s.wall());
            }
        }
        for (side, x) in [(1.0, SHAFT), (-1.0, w)] {
            things::corner(c, (x, from), (side, 1.0), 9.0, if side > 0.0 { s.wall() } else { s.hull() });
            things::corner(c, (x, to), (side, -1.0), 9.0, s.wall());
        }
    }
}

/// The openings of the tunnel: the floor of each, and its height.
fn openings(p: &Plan) -> impl Iterator<Item = (f32, f32)> {
    rows(p).map(|y| (y + BACK, HATCH.1)).chain([(lounge_wall(p).1, 27.0)])
}

/// Does somebody go up or down in the tunnel?
fn between_decks((x, y): (f32, f32), path: &VecDeque<(f32, f32)>) -> bool {
    (x - TUNNEL).abs() < 1.0 && path.front().is_some_and(|to| (to.0 - TUNNEL).abs() < 1.0 && (to.1 - y).abs() > 0.1)
}

/// Who is in the tunnel is behind its wall: you see only what is in an opening.
fn in_tunnel(c: &mut Canvas, p: &Plan, s: Skin, y: f32, paint: impl FnOnce(&mut Canvas)) {
    let (half, mut from) = (HATCH.0, 0.0);
    let mut walls =
        vec![(0.0, 0.0, TUNNEL - half, p.h as f32), (TUNNEL + half, 0.0, SHAFT - TUNNEL - half, p.h as f32)];
    for (floor, high) in openings(p) {
        let top = floor - high;
        walls.push((0.0, from, SHAFT, top - from));
        // The round top of the opening.
        for n in 0..4 {
            let half = (half * half - (half - n as f32 * 2.0 - 1.0).powi(2)).sqrt();
            walls.push((0.0, top + n as f32 * 2.0, TUNNEL - half, 2.0));
            walls.push((TUNNEL + half, top + n as f32 * 2.0, SHAFT - TUNNEL - half, 2.0));
        }
        // Below the threshold is the deck.
        from = floor;
    }
    walls.push((0.0, from, SHAFT, p.h as f32 - from));
    behind_all(c, &boxes(walls), paint);
    for (floor, high) in openings(p).filter(|(floor, high)| (floor - high..floor + 48.0).contains(&y)) {
        c.in_light(|c| things::frame(c, s, (TUNNEL, floor), (half, high)));
    }
}

/// The wall of the tunnel, with an opening at each deck.
fn tunnel(c: &mut Canvas, p: &Plan, s: Skin) {
    let mut from = 0.0;
    for (floor, high) in openings(p) {
        things::shaft(c, s, (from, floor), SHAFT);
        things::opening(c, s, (TUNNEL, floor), (HATCH.0, high));
        from = floor - BACK + FRONT + THICK;
    }
    leaf(c, p, s, false);
    things::clock_case(c, s, TUNNEL, clock(p));
    let (x, y) = launcher(p);
    things::launcher(c, s, x, y);
}

/// The door of the first deck: it goes aside when somebody passes.
fn leaf(c: &mut Canvas, p: &Plan, s: Skin, open: bool) {
    let floor = p.row(0) as f32 + BACK;
    if open {
        things::opening(c, s, (TUNNEL, floor), HATCH);
    } else {
        things::leaf(c, s, (TUNNEL, floor), HATCH);
    }
}

/// The middle of the clock, above the first opening.
fn clock(p: &Plan) -> f32 {
    p.row(0) as f32 + BACK - HATCH.1 - 27.0
}

/// How far the wire of a feast hangs down, `t` from 0 to 1.
fn sag(t: f32) -> f32 {
    3.6 + t * (1.0 - t) * 15.0
}

/// The parts of the wire along the first window: the left side, and how wide.
fn wires(p: &Plan) -> Vec<(f32, f32)> {
    let mut ends: Vec<f32> = [SHAFT + 1.0].into_iter().chain(posts(p)).collect();
    ends.push(p.w as f32);
    let parts = ends.windows(2).flat_map(|e| {
        let count = ((e[1] - e[0]) / 42.0).round().max(1.0);
        let wide = (e[1] - e[0]) / count;
        (0..count as i32).map(move |n| (e[0] + n as f32 * wide, wide))
    });
    parts.filter(|(_, wide)| *wide > 24.0).collect()
}

/// The wire with the lights of December, or with the things of a feast.
fn garland(c: &mut Canvas, p: &Plan, season: Season, dusk: f32) {
    if !season.lights() && !season.hangs() {
        return;
    }
    for (n, (x, wide)) in wires(p).into_iter().enumerate() {
        let wire: Vec<_> = (0..=14).map(|i| i as f32 / 14.0).map(|t| (x + t * wide, sag(t))).collect();
        c.fill(&Shape::line(&wire, 0.4), 0xFF4E5F6C);
        if season.lights() {
            c.bright(|c| {
                for t in (0..8).map(|i| (i as f32 + 0.5) / 8.0) {
                    let (x, y) = (x + t * wide, sag(t) + 0.9);
                    c.shine((x, y), (3.0, 3.0), 0xFFFFE6C4, 0.05 + 0.13 * dusk);
                    c.fill(&Shape::disc(x, y, 0.6, 0.8), 0xFFF3E3C6);
                }
            });
        } else {
            for (i, t) in [0.22, 0.5, 0.78].into_iter().enumerate() {
                // An edge of light, or you do not see what is dark before the night.
                things::with_edge(c, mix(0xFF4A5C72, 0xFF8FA3B2, 1.0 - dusk), 0.3, |c, dx, dy| {
                    season.garland(&mut Pen::new(c, x + t * wide + dx, sag(t) + dy), n * 3 + i);
                });
            }
        }
    }
}

/// Ice on the outside of the glass, along its lower edge and in the corners.
fn frost(c: &mut Canvas, p: &Plan, day: f32) {
    let ice = |a: f32| alpha(mix(0xFF9FB4CC, 0xFFF2F7F9, day), a);
    for y in rows(p) {
        let end = y + SILL;
        let ends: Vec<f32> = [SHAFT].into_iter().chain(posts(p)).chain([p.w as f32]).collect();
        for e in ends.windows(2) {
            let (from, to) = (e[0] + 1.0, e[1] - 1.0);
            // Many thin layers, one in the other, so that you see no edge. More in the corners, and each one
            // is another one.
            let [left, right] = [from, to].map(|at| 7.0 + (hash(&format!("ice {at} {y}")) % 80) as f32 / 10.0);
            for n in 1..=12 {
                let much = n as f32 / 12.0;
                let count = ((to - from) / 1.2).ceil();
                let mut edge = vec![(from, end)];
                edge.extend((0..=count as i32).map(|i| {
                    let x = i as f32 / count * (to - from);
                    let wave = ((x + from) * 0.21).sin() * 0.5 + ((x + from) * 0.083 + y).sin() * 0.8;
                    // Small needles at the edge.
                    let needle = (hash(&format!("needle {i} {from}")) % 100) as f32 / 100.0 * 0.9;
                    let sides = left * (-x / 7.0).exp() + right * (-(to - from - x) / 7.0).exp();
                    (from + x, end - (2.2 + wave + needle + sides) * much)
                }));
                edge.push((to, end));
                c.fill(&Shape::poly(&edge), ice(0.075));
            }
        }
    }
}

/// The module of a large team: it is docked to the deck, and you look into it.
fn module(c: &mut Canvas, t: &Table, s: Skin, called: bool) {
    let (x, y) = (t.x as f32, t.y as f32);
    let (from, to) = hull(t);
    let ir = things::module(c, s, (from, to), (y - 74.0, y + 10.0), y - 9.0, tone(t.colour));
    if called {
        things::airlock(c, s, x + ASIDE[0].0, y);
        things::question(c, s, x + ASIDE[0].0 + 40.0, y);
    } else {
        things::desk(c, s, x, y + 2.0, true);
    }
    for bank in 0..t.benches {
        things::benches(c, s, (x + 80.0 * (bank as f32 + 1.0)).min(ir - 42.0), y);
    }
}

/// The light of the Earth on the decks, with the shadows of the posts in it.
fn daylight(c: &mut Canvas, p: &Plan, day: f32) {
    let light = |a: f32| alpha(0xFFF4FAFB, a * (0.16 + 0.84 * day));
    let ends: Vec<f32> = [SHAFT].into_iter().chain(posts(p)).chain([p.w as f32 + 30.0]).collect();
    let mut patch = |(from, to): (f32, f32), (back, front): (f32, f32), much: f32, end: f32| {
        let on = |x: f32, y: f32| (x + (y - back) * 0.8, y);
        // The second is a bit larger: a soft edge.
        for wide in [0.0, 1.4] {
            let all = [on(from - wide, back), on(to + wide, back), on(to + wide, front), on(from - wide, front)];
            c.fill(&Shape::poly(&all), Paint::Down(back, light(much), front, light(end)));
        }
    };
    for floor in rows(p) {
        for e in ends.windows(2) {
            patch((e[0] + 3.0, e[1] - 3.0), (floor + BACK + 0.4, floor + FRONT - 0.4), 0.17, 0.05);
        }
    }
    let (_, floor) = lounge_wall(p);
    if let Some((from, to)) = slot(p) {
        patch((from + 8.0, to - 8.0), (floor + 0.4, (floor + 34.0).min(p.h as f32)), 0.13, 0.0);
    }
}

/// The low window of the lounge, up to the display and the tanks. Only when it is not a peephole.
fn slot(p: &Plan) -> Option<(f32, f32)> {
    let shelf = p.shelf.as_ref().map(|s| s.x as f32);
    let right = shelf.or(p.board.map(|b| b.0 as f32)).or(p.docks.first().map(|d| d.x as f32)).unwrap_or(p.w as f32);
    Some((SHAFT + 10.0, right - 11.0)).filter(|(from, to)| to - from > 60.0)
}

/// The wall of the lounge with its low window, and the floor.
fn lounge_room(c: &mut Canvas, p: &Plan, s: Skin) {
    let ((top, floor), w, h) = (lounge_wall(p), p.w as f32, p.h as f32);
    things::lounge_wall(c, s, w, (top, floor, h), slot(p));
}

fn lounge(c: &mut Canvas, p: &Plan, s: Skin, (used, naps): (&[Spot], &[Spot])) {
    for i in (0..p.sofas()).filter(|i| room::stands(p, used, *i)) {
        let ((x, y), at) = (p.lounge(i), p.at(Spot::Sofa(i)));
        let (x, y, free) = (x as f32, y as f32, !used.contains(&Spot::Sofa(i)));
        match p.rest(i) {
            // Who sleeps there has a pod: see `guest`.
            Rest::Sofa if naps.contains(&Spot::Sofa(i)) => {}
            Rest::Sofa => things::sofa(c, x, y),
            Rest::Tv(_) if free => things::pouf(c, at.0, y),
            Rest::Race if free => room::race_seat(c, at.0, y),
            Rest::Chat(half) if free => things::armchair(c, s, at.0, y, if half == Half::Left { 1.0 } else { -1.0 }),
            _ => {}
        }
        if p.rest(i) == Rest::Chat(Half::Left) {
            things::low_table(c, s, x + (p.sofa_w / 2) as f32, y - 8.0);
        }
    }
}

/// The things that the studio has in its lounge, as they are here.
fn thing(c: &mut Canvas, s: Skin, extra: Extra, (x, y): (f32, f32), on: bool) {
    match extra {
        // Nobody can hear a piano here: who is free plays ping-pong against the other half of the table.
        Extra::Piano => things::pong(c, s, x + 11.0, y + 8.0, true),
        Extra::Pong => things::pong(c, s, x, y + 2.0, false),
        Extra::Tv => things::tv(c, s, x, y),
        Extra::Tank => things::water(c, s, x, y),
        Extra::Coffee => things::coffee(c, s, x, y),
        Extra::Drinks => things::drinks(c, s, x, y),
        // The tree is below a dome, or its needles go everywhere.
        Extra::Tree => {
            let (x, y) = (x + 5.0, y + 8.0);
            extra.paint(c, x, y, on);
            things::dome(c, s, x, y);
        }
        // Lower than the deck above.
        Extra::Vase(_) => extra.paint(c, x + 3.0, y + 5.0, on),
        Extra::Olive => room::plant(c, x + 3.0, y + 5.0, room::Leaf::Fig, 0.84, 7),
        // There is light enough, and who plays needs the room.
        Extra::Lamp => {}
        _ => extra.paint(c, x, y, on),
    }
}

// ── What moves ──────────────────────────────────────────────────

/// The glove of the arm that reaches out, and the clip for the own line at the side of the belt.
const REACH: (f32, f32) = (13.6, -27.4);
const CLIP: (f32, f32) = (5.6, -16.0);

impl Office {
    /// All that can change without a new room.
    pub(super) fn paint_station(&self, c: &mut Canvas, unix: i64, local: i64) {
        let (p, s) = (&self.plan, Skin(self.sun.light()));
        let (since, day) = (unix - self.routine, s.0);
        // A part of a second more, or it would go in steps.
        let part = (self.slow() - self.turned).clamp(0.0, 1.0) as f32;
        let since = (0..CUCKOO).contains(&since).then_some(since as f32 + part);
        self.alive(c, (local, self.slow()), since);
        for dock in &p.docks {
            dock.marks(c, &self.limits, unix);
        }
        if let Some(shelf) = &p.shelf {
            orbit::alive(c, shelf, &self.net, self.slow(), day);
        }
        let mut order: Vec<&Worker> = self.workers.iter().filter(|w| w.spot.is_some()).collect();
        order.sort_by(|a, b| a.y.total_cmp(&b.y));
        let dark = self.focus.1 > 0.0;
        // Who is outside is behind all of them. With the mouse on a machine some of them come later.
        let behind: Vec<&Worker> = order.iter().copied().filter(|w| !dark || !self.in_sight(w)).collect();
        self.paint_outside(c, &behind);
        let cat = self.cat.away.then_some((self.cat.x, self.cat.y));
        let door = |(x, y): (f32, f32)| (x - TUNNEL).abs() < 14.0 && (-8.0..40.0).contains(&(y - p.at(Spot::Door).1));
        if order.iter().map(|w| (w.x, w.y)).chain(cat).any(door) {
            c.in_light(|c| leaf(c, p, s, true));
        }
        for w in &order {
            // The chair of who is on the way to it, or who just got up.
            match w.spot.filter(|_| !w.path.is_empty()) {
                Some(Spot::Desk(i)) if !(w.person.state == State::NeedsYou && self.calls.contains(&Spot::Desk(i))) => {
                    let front = if p.faces(i) == 0 { room::front(p.desk(i)) } else { (0, 0, 0, 0) };
                    c.behind(front, |c| room::empty_chair(c, p, i));
                }
                Some(Spot::Sofa(i)) => {
                    let (x, y) = p.at(Spot::Sofa(i));
                    c.in_light(|c| match p.rest(i) {
                        Rest::Chat(half) => things::armchair(c, s, x, y, if half == Half::Left { 1.0 } else { -1.0 }),
                        Rest::Tv(_) => things::pouf(c, x, y),
                        Rest::Race => room::race_seat(c, x, y),
                        _ => {}
                    });
                }
                _ => {}
            }
        }
        if dark {
            let (sight, dark): (Vec<_>, Vec<_>) = order.into_iter().partition(|w| self.in_sight(w));
            self.paint_team_of(c, &dark, !self.cat.away);
            self.darken(c, |c, shelf, net, n, day| orbit::paint_one(c, shelf, net, n, self.slow(), day));
            // The airlock of who needs you is not in the dark.
            for i in self.calls.iter().filter_map(|s| if let Spot::Desk(i) = s { Some(*i) } else { None }) {
                if i < p.regular {
                    let (x, y) = airlock(p, i);
                    c.in_light(|c| {
                        things::airlock(c, s, x, y);
                        if p.faces(i) < 2 {
                            things::question(c, s, x + 40.0, p.desk(i).1 as f32);
                        }
                    });
                }
            }
            self.paint_outside(c, &sight);
            self.paint_team_of(c, &sight, self.cat.away);
        } else {
            self.paint_team_of(c, &order, true);
        }
        self.paint_notes(c, unix);
    }

    /// These people from the back to the front, and the drone and the cat when `pets`.
    fn paint_team_of(&self, c: &mut Canvas, order: &[&Worker], pets: bool) {
        let (p, s) = (&self.plan, Skin(self.sun.light()));
        // The lane of the cat is in front of the desks and behind the lounge. It can be further away.
        let (lane, cat) = (p.lounge_y as f32, if self.cat.away { self.cat.y } else { f32::MAX });
        let behind = |y: f32| order.partition_point(|w| w.y < y);
        let (lane, cat) = (behind(lane), behind(cat));
        for (n, w) in order.iter().map(Some).chain([None]).enumerate() {
            if n == lane && pets {
                self.paint_drone(c, s);
            }
            if n == cat && pets && self.cat.away {
                self.paint_space_cat(c);
            }
            if let Some(w) = w {
                self.paint_crew(c, w);
            }
        }
        for w in order {
            for f in w.floats.iter().filter(|f| f.seated) {
                let key = number(("bench", f.key(), bits(self.still(f)), s.0.to_bits()));
                c.same(format_args!("{key}"), |c| self.at_bench(c, s, f));
            }
        }
        for (t, (x, y)) in order.iter().filter_map(|w| w.party) {
            // Without weight it goes to all sides, and it does not fall.
            let (open, a) = (1.0 - (-2.6 * t).exp(), 1.0 - (t / PARTY).powi(3));
            for n in 0..18 {
                let h = hash(&format!("confetti {n}"));
                let (sin, cos) = (n as f32 / 18.0 * TAU).sin_cos();
                let far = (16.0 + (h % 22) as f32) * open;
                let (px, py) = (x + cos * far, y - 24.0 + sin * far * 0.8);
                let p = &mut Pen::new(c, px, py);
                let p = &mut p.turn((0.0, 0.0), h as f32 % 6.0 + t);
                p.fill(Shape::rect(-0.6, -0.8, 1.2, 1.6), alpha(CONFETTI[n % CONFETTI.len()], a));
            }
        }
    }

    /// The parts of the station that move by themselves. `t` counts seconds.
    fn alive(&self, c: &mut Canvas, (local, t): (i64, f64), probe: Option<f32>) {
        let (p, season) = (&self.plan, self.season);
        let floor = p.row(0) as f32;
        // Below the wire of a feast.
        let (top, low) = (glass(p, floor) + 12.0, floor + SILL);
        behind_all(c, &before_glass(p, floor, &self.calls), |c| {
            // Ice in the winter goes by without weight.
            let falls = if season.snows() { season.falls() } else { &[] };
            for (n, colour) in falls.iter().cycle().take(14).enumerate() {
                let h = hash(&format!("flake {n}"));
                let wide = p.w as i64 + 20;
                let x = ((h % wide as u64) as f64 + t * (2 + n % 3) as f64 / 4.0) % wide as f64;
                let y = top
                    + ((h >> 16) % 1000) as f32 / 1000.0 * (low - top)
                    + screen::to_and_fro(t * 0.6 + n as f64, 3.0) * 0.4;
                let (x, y) = (self.whole(x as f32 - 10.0), self.whole(y));
                c.in_soft_light(|c| {
                    // A crystal, large enough that it is no star.
                    let r = 1.3 + (h >> 40) as f32 % 3.0 * 0.3;
                    for (sin, cos) in [0.1, 0.43, 0.77].map(|a| (a * TAU / 2.0 + n as f32).sin_cos()) {
                        let ends = [(x - cos * r, y - sin * r), (x + cos * r, y + sin * r)];
                        c.fill(&Shape::line(&ends, 0.34), alpha(*colour, 0.75));
                    }
                });
            }
            if let Some(age) = probe {
                // It comes out of its hatch, looks around, and goes back in the last seconds.
                let out = smooth(age / 6.0) * smooth((CUCKOO as f32 - 1.0 - age) / 6.0);
                let (x, y) = launcher(p);
                let (out, y) = (self.whole(out * 28.0), self.whole(y + out * 3.0 + 0.25 * drift(t, 3.0, 9)));
                // It is behind its hatch until it is out of the mouth, which is at the left.
                c.behind((x as i32 - 4, y as i32 - 12, 40, 24), |c| {
                    c.in_soft_light(|c| things::probe(&mut Pen::new(c, x + 10.0 - out, y)));
                });
            }
        });
        if season == Season::NewYear && Sun::at(local).light() < 0.3 {
            self.fireworks(c, t as i64);
        }
        things::clock_hands(c, TUNNEL, clock(p), local);
        let local = (season, crate::season::drinks(local));
        let mut first = !season.snows();
        for (extra, x, y, on) in room::things(p, local, &self.plays) {
            let (x, y) = (x as f32, y as f32);
            if first && y < p.lounge(0).1 as f32 && matches!(extra, Extra::Vase(_) | Extra::Pumpkins | Extra::Plant) {
                // What comes off the flowers or the plant stays in the air around it.
                first = false;
                for (n, colour) in season.falls().iter().cycle().take(6).enumerate() {
                    let (h, slow) = (hash(&format!("petal {n}")), t / 3.0 + n as f64 * 2.0);
                    let turn =
                        self.whole(((n * 60) as f64 + (h % 40) as f64 + slow * 7.0).to_radians() as f32 * 2.0) / 2.0;
                    let far = 11.0 + (h >> 8) as f32 % 60.0 / 10.0 + self.whole(screen::to_and_fro(slow, 8.0) * 0.25);
                    let at = (x + 4.0 + (n as f32 * 1.05).cos() * far, y - 24.0 + (n as f32 * 1.05).sin() * far * 0.9);
                    c.in_soft_light(|c| things::petal(&mut Pen::new(c, at.0, at.1).turn((0.0, 0.0), turn), *colour));
                }
            }
            match extra {
                Extra::Tank => things::fish(c, x, y, t),
                Extra::Tv | Extra::Race if on => extra.alive(c, x, y, t),
                _ => {}
            }
        }
    }

    /// New Year from above: now and then a small light opens slowly over the dark land, and it fades.
    fn fireworks(&self, c: &mut Canvas, t: i64) {
        let p = &self.plan;
        for (row, floor) in rows(p).enumerate() {
            let (top, low) = (glass(p, floor) + if row == 0 { 34.0 } else { 6.0 }, floor + SILL - 5.0);
            behind_all(c, &before_glass(p, floor, &self.calls), |c| {
                for i in 0..p.w as i64 / 80 {
                    let at = t + i * 5 + row as i64 * 4;
                    let (turn, age) = (at / 11, at % 11);
                    if !(1..9).contains(&age) {
                        continue;
                    }
                    let h = hash(&format!("rocket {row} {i} {turn}"));
                    let (x, y) = ((i * 80 + 10 + (h % 60) as i64) as f32, top + (h >> 8) as f32 % (low - top).max(1.0));
                    let colour = [0xFFE8D5A8, 0xFFDB8A78, 0xFF8FBAD4, 0xFFA3CBA8][(h >> 16) as usize % 4];
                    let (far, a) = (8.4 * (1.0 - 0.62_f32.powf(age as f32)), 0.85 - (age - 1) as f32 * 0.10);
                    for ray in 0..12 {
                        let (s, k) = (ray as f32 / 12.0 * TAU).sin_cos();
                        let on = |t: f32| (x + k * far * t, y + s * far * t * 0.8);
                        let long = [1.0, 0.66][ray % 2];
                        c.fill(&Shape::line(&[on(long * 0.40), on(long)], 0.42), alpha(colour, a * 0.7));
                        c.fill(&Shape::disc(on(long).0, on(long).1, 0.42, 0.42), alpha(hi(colour, 0.3), a));
                    }
                }
            });
        }
    }

    // ── Outside ─────────────────────────────────────────────────

    /// The small teams, and the lines from them to the glass.
    fn paint_outside(&self, c: &mut Canvas, order: &[&Worker]) {
        let p = &self.plan;
        for floor in rows(p) {
            // The boss can be on the way to another deck.
            let team = |w: &Worker| -> Vec<usize> {
                (0..w.floats.len())
                    .filter(|n| !w.floats[*n].seated && row_of(p, w.floats[*n].y) == Some(floor))
                    .collect()
            };
            let here = |w: &&&Worker| !team(w).is_empty();
            if !order.iter().any(|w| here(&w)) {
                continue;
            }
            behind_all(c, &before_glass(p, floor, &self.calls), |c| {
                for w in order.iter().filter(here) {
                    // Also who is not in front of this floor: a line can go to its hand.
                    let floats = w.floats.iter().fold(0_u64, |all, f| {
                        let end = f.end.map(|e| (e.0, e.1.to_bits()));
                        let at = (bits(self.still(f)), bits(self.drift(f)));
                        all.rotate_left(7) ^ number((f.key(), at, end, f.age.min(1.0).to_bits()))
                    });
                    let at = (w.works(), w.calls(), w.view, bits((w.x, w.y)), bits(w.ring), self.sun);
                    let key = number(("outside", floor.to_bits(), floats, at));
                    c.same(format_args!("{key}"), |c| self.paint_team(c, w, &team(w)));
                }
            });
        }
    }

    /// The light of the Earth on the edge of somebody.
    fn edge(&self) -> Rgb {
        mix(mix(0xFF56728F, 0xFF9DB6C4, self.sun.light()), 0xFFCDA3A6, self.sun.red() * 0.5)
    }

    /// Where a point of an astronaut is in the room.
    fn on_suit(&self, f: &Float, (x, y): (f32, f32)) -> (f32, f32) {
        let (at, (m, turn)) = (self.still(f), self.drift(f));
        let (s, k) = turn.sin_cos();
        let (x, y) = (x * m * SMALL, (y + 19.0) * SMALL);
        (at.0 + k * x - s * y, at.1 + s * x + k * y)
    }

    /// To which side somebody outside looks, and how it lies in the air.
    fn drift(&self, f: &Float) -> (f32, f32) {
        let seed = hash(&f.intern.id);
        // Who holds the line of another one reaches out to it: that one is always on the right.
        let mine = |w: &&Worker| w.floats.iter().any(|o| o.intern.id == f.intern.id);
        let boss = self.workers.iter().find(mine);
        let leads = boss.is_some_and(|w| w.floats.iter().any(|o| o.intern.boss.as_ref() == Some(&f.intern.id)));
        let m = if leads || f.x < boss.map_or(0.0, |w| w.x) { 1.0 } else { -1.0 };
        let lost = if let Some((false, t)) = f.end { t * 0.16 } else { 0.0 };
        // Slowly to one side and back, each at its own moment.
        let t = rem(self.slow() * 0.31 + (seed % 100) as f64, std::f64::consts::TAU);
        (m, ((seed >> 9) % 100) as f32 / 100.0 * 0.6 - 0.3 + self.whole(1.3 * t.sin() as f32) / 16.0 + lost)
    }

    /// The clip on its belt at the side of `to`, and the way of its line from there.
    fn clip(&self, f: &Float, to: (f32, f32)) -> [(f32, f32); 2] {
        let side = if to.0 < self.still(f).0 { -1.0 } else { 1.0 } * self.drift(f).0;
        [(CLIP.0 * side, CLIP.1), ((CLIP.0 + 4.6) * side, CLIP.1 + 3.4)].map(|at| self.on_suit(f, at))
    }

    fn paint_team(&self, c: &mut Canvas, w: &Worker, team: &[usize]) {
        let line = mix(0xFFB7C9D6, 0xFFF4F7F6, self.sun.light());
        let hole = w.ring;
        let team = || team.iter().map(|n| &w.floats[*n]);
        let end = |f: &Float| boss_of(f, w).map_or(hole, |b| self.on_suit(b, REACH));
        for f in team().filter(|f| f.end.is_none() && w.works()) {
            let to = end(f);
            let [from, out] = self.clip(f, to);
            // It leaves the belt to the side, and hangs below who is closer to the boss.
            let (dx, dy) = (to.0 - out.0, to.1 - out.1);
            let low = (dx.abs() * 0.12).min(6.0);
            let way = [from, out, (out.0 + dx * 0.5, out.1 + dy * 0.5 + low), to];
            c.fill(&Shape::curve(&way, 1.1), alpha(0xFF0A1420, 0.25));
            c.fill(&Shape::curve(&way, 0.5), line);
        }
        for f in team() {
            let ((x, y), (m, turn)) = (self.still(f), self.drift(f));
            let small = match f.end {
                // Farther and farther away.
                Some((false, t)) => 1.0 - 0.62 * t / LOST,
                Some((true, _)) => ((hole.0 - x).hypot(hole.1 - y) / 26.0).clamp(0.12, 1.0),
                None => (f.age * 1.4).clamp(0.12, 1.0),
            };
            let act = f.intern.act;
            let lost = matches!(f.end, Some((false, _)));
            let suit = if lost { mix(f.look.shirt, 0xFF76808A, 0.8) } else { hi(f.look.shirt, 0.08) };
            let tablet = f.end.is_none() && !matches!(act, Act::Think | Act::Meet | Act::Wait);
            let leads = w.floats.iter().any(|o| o.end.is_none() && o.intern.boss.as_ref() == Some(&f.intern.id));
            let hand = match act {
                _ if leads => Hand::Out,
                _ if tablet => Hand::Work,
                Act::Think if !lost => Hand::Chin,
                _ => Hand::Free,
            };
            c.in_soft_light(|c| {
                things::with_edge(c, self.edge(), 0.22, |c, dx, dy| {
                    let p = &mut Pen::new(c, x + dx, y + dy);
                    let p = &mut p.turn((0.0, 0.0), turn);
                    things::astronaut(&mut p.scale(m * SMALL * small, SMALL * small), &f.look, suit, tablet, hand);
                });
                let [(rx, ry), _] = self.clip(f, if lost { (x + m, y) } else { end(f) });
                if lost {
                    // The end of the broken line.
                    let loose =
                        [(rx, ry), (rx + m * 4.0, ry + 2.0), (rx + m * 3.4, ry + 6.0), (rx + m * 7.0, ry + 8.4)];
                    c.fill(&Shape::curve(&loose, 0.5), line);
                }
                if !matches!(f.end, Some((true, _))) {
                    c.fill(&Shape::disc(rx, ry, 0.8, 0.8), 0xFF3B4854);
                    c.fill(&Shape::disc(rx, ry, 0.4, 0.4), 0xFFC9D2D7);
                }
                if let Some(b) = boss_of(f, w).filter(|_| f.end.is_none()) {
                    let (gx, gy) = self.on_suit(b, REACH);
                    c.fill(&Shape::disc(gx, gy, 1.15, 1.15), 0xFFB7C3CB);
                }
            });
            if f.end.is_none() && f.intern.needs_you {
                c.shine((x + 8.0, y - 9.0), (7.0, 7.0), room::AMBER, 0.35);
                c.fill(&Shape::disc(x + 8.0, y - 9.0, 1.8, 1.8), Canvas::CALL);
            }
        }
        if holds(w) && row_of(&self.plan, hole.1) == team().next().and_then(|f| row_of(&self.plan, f.y)) {
            c.in_light(|c| things::port(c, hole));
        }
    }

    // ── People ──────────────────────────────────────────────────

    fn paint_crew(&self, c: &mut Canvas, w: &Worker) {
        if between_decks((w.x, w.y), &w.path) {
            return in_tunnel(c, &self.plan, Skin(self.sun.light()), w.y, |c| self.paint_whole(c, w));
        }
        self.paint_whole(c, w);
    }

    fn paint_whole(&self, c: &mut Canvas, w: &Worker) {
        let seed = hash(&w.person.id);
        // The stones above who failed always fall.
        let falls = if w.path.is_empty() && w.person.state == State::Failed { self.steps / SMALL_STEPS } else { 0 };
        let key = number((self.person_key(w, seed), holds(w), self.sun, self.drinks, falls));
        c.same(format_args!("crew {key}"), |c| {
            let (x, y) = (w.x, w.y);
            // Who is behind a desk: the desk stays in front of the person.
            let near = |i: &i32| {
                let (dx, dy) = self.plan.desk(*i);
                self.plan.faces(*i) == 0 && (dx - x as i32).abs() < 38 && y as i32 == dy - 12 && !w.calls()
            };
            let desk = (0..self.plan.desks()).find(near).map_or((0, 0, 0, 0), |i| room::front(self.plan.desk(i)));
            c.behind(desk, |c| {
                c.in_soft_light(|c| match w.works() {
                    true if w.calls() => self.caller(c, w),
                    true => self.at_panel(c, w),
                    false => self.guest(c, w, seed),
                });
            });
            if w.calls() && w.view > 1 {
                let side = if w.view == 2 { -1.0 } else { 1.0 };
                let to = room::slant((x - side * 28.0, y), side);
                screen::question_mark(&mut screen::Glass { c, to: &to });
            }
        });
        if w.works() && !w.calls() {
            self.paint_things(c, w, seed);
            c.same(format_args!("line {key}"), |c| self.inside_line(c, w));
        }
    }

    /// The end of the lines, from the ring in the glass to the hand.
    fn inside_line(&self, c: &mut Canvas, w: &Worker) {
        if !holds(w) {
            return;
        }
        let ((x, y), (hx, hy)) = (w.ring, w.hand(Style::Station, w.x));
        let m = if hx < w.x { -1.0 } else { 1.0 };
        let line = mix(0xFFB7C9D6, 0xFFF4F7F6, self.sun.light());
        // One bundle, and its end hangs out of the fist.
        let way = [(x, y), (x + m * 1.2, y + (hy - y) * 0.4), (hx + m * 0.5, hy - 2.4), (hx, hy + 0.6)];
        c.fill(&Shape::curve(&way, 1.3), alpha(0xFF0A1420, 0.40));
        c.fill(&Shape::curve(&way, 0.75), line);
        c.fill(&Shape::curve(&[(hx, hy + 1.2), (hx + m * 1.0, hy + 4.0), (hx + m * 0.2, hy + 6.0)], 0.55), line);
        // The line ends in the fist, so the fist is in front of it.
        c.in_soft_light(|c| c.fill(&Shape::disc(hx, hy, 1.35, 1.25), w.look.skin));
    }

    /// Who needs you: before the open airlock.
    fn caller(&self, c: &mut Canvas, w: &Worker) {
        let ((dx, dy), up) = (w.aside(Style::Station), ease(w.upright));
        let (x, y) = (w.x + dx * up, w.y + dy * up);
        // The light is behind: the shadow comes to you.
        let long = [(x - 3.6, y - 1.0), (x + 3.6, y - 1.0), (x + 5.0, y + 4.6), (x - 5.0, y + 4.6)];
        c.fill(&Shape::poly(&long), Paint::Down(y - 1.0, 0x80060A14, y + 4.6, 0x10060A14));
        c.haze((x - 4.6, y - 1.0, 9.2, 1.8), 0.9, 2.4, 0x90060A14);
        // A dark line around it, so that no colour of a sweater goes away in the light.
        c.flat = Some(0xFF5E3D1C);
        for (dx, dy) in [(-0.4, 0.0), (0.4, 0.0), (0.0, -0.4)] {
            w.look.paint(&mut Pen::new(c, x + dx, y + dy), Pose::Stand(0), Arm::Call);
        }
        c.flat = None;
        w.look.paint(&mut Pen::new(c, x, y), Pose::Stand(0), Arm::Call);
    }

    fn at_panel(&self, c: &mut Canvas, w: &Worker) {
        let (x, y, view) = (w.x, w.y, w.view);
        let arm = w.busy.0;
        let m = if view == 3 { -1.0 } else { 1.0 };
        room::chair_foot(c, x, y);
        things::with_edge(c, self.edge(), 0.2, |c, dx, dy| {
            let (x, y) = (x + dx, y + dy);
            if view != 1 {
                room::chair(c, x, y, view);
            }
            w.look.paint(&mut Pen::new(c, x, y).scale(m, 1.0), Pose::Desk(view.min(2)), arm);
            if view == 1 {
                room::chair(c, x, y, 1);
            }
        });
        if view > 1 && arm != Arm::Keys {
            // The other hand is on the table.
            c.fill(&Shape::disc(x + m * 9.9, y - 15.7, 1.35, 1.15), lo(w.look.skin, 0.12));
        }
    }

    /// Somebody who is on the way, or who is in the lounge.
    pub(super) fn guest(&self, c: &mut Canvas, w: &Worker, seed: u64) {
        let (x, y, m) = (w.x, w.y, if w.view == 3 { -1.0 } else { 1.0 });
        let skin = Skin(self.sun.light());
        let shadow = |c: &mut Canvas, x: f32| c.haze((x - 5.0, y - 1.2, 10.0, 1.6), 0.8, 2.8, 0x70060A14);
        if !w.path.is_empty() {
            // Nobody walks here: a push, and you glide. Behind a desk that is still above the deck.
            let behind = |floor: &f32| (floor - 20.0..floor + BACK + 1.6).contains(&y);
            let deck = rows(&self.plan).find(behind).filter(|_| (x - TUNNEL).abs() > 1.0);
            let y = deck.map_or(y, |floor| floor + BACK + 1.6);
            c.haze((x - 5.0, y - 1.2, 10.0, 1.6), 0.8, 2.8, 0x70060A14);
            return things::with_edge(c, self.edge(), 0.2, |c, dx, dy| {
                let p = &mut Pen::new(c, x + dx, y - 3.0 + dy);
                if w.view < 2 {
                    w.look.paint(p, Pose::Stand(w.view), Arm::Down);
                } else {
                    w.look.flies(&mut p.scale(m, 1.0).turn((0.0, -18.0), 0.5), Arm::Down);
                }
            });
        }
        let Some(Spot::Sofa(i)) = w.spot else { return };
        let (rest, free) = (self.plan.rest(i), w.plays());
        // A flag is not in front of what stands there.
        let away = !free && matches!(rest, Rest::Coffee | Rest::Solo | Rest::Pong(Half::Left))
            || !free && rest == Rest::Fish && !self.drinks;
        let m = match rest {
            // Two people in front of one screen: each has its sign at its own side.
            Rest::Tv(Half::Left) => -1.0,
            Rest::Tv(Half::Right) => 1.0,
            _ if away => -m,
            _ => m,
        };
        if w.naps() {
            return match rest {
                // Not against the table.
                Rest::Chat(_) => things::pod(c, skin, x - m * 5.0, y, m, &w.look),
                Rest::Sofa => things::pod(c, skin, x, y, m, &w.look),
                _ => things::high_pod(c, skin, x, y, &w.look),
            };
        }
        let (pose, arm) = match rest {
            Rest::Solo | Rest::Pong(_) if free => return self.player(c, w, m),
            // This one only had no better place.
            Rest::Solo => (Pose::Stand(2), w.holds(seed, Arm::Flag)),
            _ => w.sits(rest, w.holds(seed, Arm::Flag)),
        };
        match pose {
            Pose::Stand(..) => shadow(c, x),
            Pose::Chair => things::armchair(c, skin, x, y, m),
            _ => {}
        }
        things::with_edge(c, self.edge(), 0.2, |c, dx, dy| {
            w.look.paint(&mut Pen::new(c, x + dx, y + dy).scale(m, 1.0), pose, arm);
        });
        match w.person.state {
            State::Failed => {
                let aside = if matches!(rest, Rest::Tv(_)) { 7.0 } else { 2.0 };
                things::meteors(c, skin, (x + m * aside, y), matches!(pose, Pose::Stand(..)), self.slow());
            }
            // Just back: the helmet is off.
            State::Done { unread: true } if rest == Rest::Sofa => things::helmet(&mut Pen::new(c, x - 13.0, y - 16.4)),
            _ => {}
        }
        match rest {
            Rest::Tv(_) => things::pouf(c, x, y),
            Rest::Race => room::race_seat(c, x, y),
            _ => {}
        }
    }

    /// Ping-pong without weight.
    fn player(&self, c: &mut Canvas, w: &Worker, m: f32) {
        let Some((game, side)) = self.game(w) else { return };
        let (x, y) = (w.x, w.y - 9.0 - w.look.stir.breath);
        // Its shadow says how high it is.
        c.haze((x - 9.0, w.y - 2.0, 15.0, 1.4), 0.7, 3.0, 0x70060A14);
        let swing = game.swing(side);
        things::with_edge(c, self.edge(), 0.2, |c, dx, dy| {
            let p = &mut Pen::new(c, x - m * 3.0 + dx, y + dy);
            let p = &mut p.scale(m, 1.0);
            w.look.flies(&mut p.turn((0.0, -18.0), 0.72 + 0.04 * swing), Arm::Bat(swing));
        });
        // One of the two paints the ball for both. Nothing pulls it down: it goes straight on. Who is alone
        // gets it back from the wall.
        let (at, f) = game.ball();
        let (bx, up) = match side {
            Some(0) => (15.0 + at * 45.6, 31.0),
            Some(_) => return,
            None => (15.0 + 19.0 * (1.0 - (2.0 * f - 1.0).abs()), 31.0 + 3.0 * (1.0 - (2.0 * f - 1.0).abs())),
        };
        // Between two games it hangs in the air, at the bat.
        let (x, y) = (w.x + m * bx, w.y - up);
        c.fill(&Shape::disc(x, y, 1.1, 1.1), 0xFFF3F4EE);
        c.fill(&Shape::disc(x + m * 0.3, y + 0.4, 0.7, 0.6), 0x4035506A);
    }

    // ── The cat ─────────────────────────────────────────────────

    /// What it wears. Its hat is on the bowl, and only a bow is below its chin.
    fn cat_wears(&self) -> Season {
        if self.season == Season::Valentine { Season::Valentine } else { Season::Autumn }
    }

    /// A small drone that looks after the floor, and mostly the cat on it.
    fn paint_drone(&self, c: &mut Canvas, s: Skin) {
        let ((x, left), y) = (self.robot(), self.lane() as f32 - 5.0 + self.whole(0.35 * drift(self.slow(), 2.6, 1)));
        let deck = self.lane() as f32 - 0.6;
        let (x, m) = (self.whole(x + 9.0), if left { -1.0 } else { 1.0 });
        c.haze((x - 9.0, deck, 18.0, 1.2), 0.6, 1.6, 0x80060A14);
        c.in_soft_light(|c| {
            things::drone(c, s, x, y);
            if !self.cat.away {
                let pen = &mut Pen::new(c, x, y - 2.0);
                let pen = &mut pen.scale(m * CAT, CAT);
                props::cat(pen, true, 0.0, self.tail(), self.cat_wears());
                things::bowl(pen, 1.8, -10.6, self.season);
            }
        });
    }

    /// The cat on its own: it glides, or it sits next to somebody and looks at you.
    fn paint_space_cat(&self, c: &mut Canvas) {
        if between_decks((self.cat.x, self.cat.y), &self.cat.path) {
            return in_tunnel(c, &self.plan, Skin(self.sun.light()), self.cat.y, |c| self.paint_whole_cat(c, true));
        }
        self.paint_whole_cat(c, false);
    }

    /// In the tunnel it looks at you, because there it has no room for its length.
    fn paint_whole_cat(&self, c: &mut Canvas, narrow: bool) {
        let (x, y) = (self.cat.x, self.cat.y);
        c.haze((x - 6.0, y - 1.0, 12.0, 1.8), 0.9, 2.0, 0x80060A14);
        c.in_soft_light(|c| {
            if !narrow && (!self.cat.path.is_empty() || self.cat.seat.is_none()) {
                let pen = &mut Pen::new(c, x, y - 3.0);
                let pen = &mut pen.scale(if self.cat.left { -CAT } else { CAT }, CAT);
                props::cat(pen, false, 0.8, self.tail(), self.cat_wears());
                things::bowl(pen, 5.2, -9.4, self.season);
            } else {
                let pen = &mut Pen::new(c, x, y);
                let pen = &mut pen.scale(CAT, CAT);
                props::waiting_cat(pen, self.tail(), self.cat_wears());
                things::bowl(pen, 0.0, -10.2, self.season);
            }
        });
    }

    /// Somebody of a large team, at its small desk in the module.
    fn at_bench(&self, c: &mut Canvas, s: Skin, f: &Float) {
        let (x, y) = self.still(f);
        c.in_soft_light(|c| f.look.at_bench(&mut Pen::new(c, x, y + 0.6).scale(0.72, 0.72), hash(&f.intern.id) >> 20));
        let paper = matches!(f.intern.act, Act::Web | Act::Files | Act::Clean);
        c.in_light(|c| things::bench_top(c, s, x, y, paper, f.look.shirt));
        if f.intern.needs_you {
            c.shine((x, y - 17.0), (7.0, 7.0), room::AMBER, 0.35);
            c.fill(&Shape::disc(x, y - 17.0, 1.7, 1.7), Canvas::CALL);
        }
    }
}

/// Does it hold the line of somebody outside?
pub fn holds(w: &Worker) -> bool {
    w.works() && w.floats.iter().any(|f| f.end.is_none() && !f.seated)
}
