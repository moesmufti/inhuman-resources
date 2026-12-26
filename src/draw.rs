//! The brush: a canvas, smooth shapes, light and shadow, and text.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use crate::font::glyph;

/// Colours are 0xAARRGGBB, which is the byte order that CoreGraphics reads without a copy.
pub type Rgb = u32;

pub const INK: Rgb = 0xFF1B1D2A;
pub const WHITE: Rgb = 0xFFF2F0E6;

/// A picture. Its size and all places in it are in units; one unit is `fine` by `fine` pixels.
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub fine: f32,
    pub px: Vec<u32>,
    /// Room to work in for `raster`.
    desk: Desk,
    /// The light that falls on each pixel, 128 for the colour as it is. Shapes take it when `lit`.
    pub light: Option<Rc<Light>>,
    pub lit: bool,
    /// How much of that light counts.
    soft: Soft,
    /// The light as each `Soft` makes it, in the rows where a shape asked for it, and for which light that is.
    dim: [Vec<u32>; 3],
    dim_of: Option<Rc<Light>>,
    /// Paint all solid shapes in this one colour: the edge of light around somebody.
    pub flat: Option<Rgb>,
    far: Option<Far>,
    /// The shapes of a picture that changes all the time, see `Canvas::again`.
    list: List,
    /// The list of the last picture.
    last: List,
    /// Write the shapes down, and paint them later.
    writes: bool,
    /// Something else was painted here: the list does not say what the pixels are.
    whole: bool,
    /// The number of this picture, and of the one before it, with the parts that changed between them.
    turn: u64,
    before: u64,
    news: Vec<Place>,
    /// The number of the room under it.
    saw: u64,
}

/// What `raster` needs for a shape. It keeps the memory for the next one.
#[derive(Default)]
struct Desk {
    /// For each pixel: how much more of it a shape covers than of the one before. Between two shapes
    /// they are all zero.
    rows: Vec<i32>,
    /// From where to where the shape goes in each row.
    sides: Vec<[i32; 2]>,
}

impl Desk {
    /// Paint what `rows` says, and make it zero again. For a row, `hue` gives the colours of each four pixels
    /// and their light.
    #[inline(never)]
    fn paint<H: Fn(usize) -> [[u32; 4]; 2]>(
        &mut self,
        px: &mut [Rgb],
        wide: usize,
        [from_x, top, to_x]: [i32; 3],
        hue: impl Fn(i32) -> H,
    ) {
        let zero = from_x & !3;
        let long = (to_x - zero) as usize + 4;
        for ((y, row), &[left, right]) in (top..).zip(self.rows.chunks_exact_mut(long)).zip(&self.sides) {
            if left >= right {
                row[(from_x - zero) as usize] = 0;
                continue;
            }
            let (from, hue) = (left as usize / 4, hue(y));
            let line = px[y as usize * wide + from * 4..].as_chunks_mut::<4>().0;
            let more = row[from * 4 - zero as usize..].as_chunks_mut::<4>().0;
            let last = (right as usize - 1) / 4 - from;
            let (line, more) = (&mut line[..=last], &mut more[..=last]);
            // What is after the end of this part stays.
            let after = line[last];
            let mut sum = 0;
            for (x, (at, more)) in line.iter_mut().zip(more).enumerate() {
                *at = four(*at, hue(from + x), &mut sum, std::mem::take(more));
            }
            let end = (right as usize - 1) % 4;
            line[last] = std::array::from_fn(|n| if n <= end { line[last][n] } else { after[n] });
            row[(right - zero) as usize..][..2].fill(0);
        }
    }
}

/// A part of a picture, from the left and the top to the right and the end.
pub struct Sprite {
    place: Place,
    px: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Soft {
    All,
    /// Things keep their own colour: a coloured light changes them less.
    Colour,
    /// People stay readable too: also dark and bright count for only a half.
    Half,
}

impl Soft {
    fn of(self, light: Rgb) -> Rgb {
        let all = [16, 8, 0].map(|s| light >> s & 255);
        let grey = (all[0] * 5 + all[1] * 9 + all[2] * 2) / 16;
        let less = |v: u32| match self {
            Soft::All => v,
            Soft::Colour => (v + grey) / 2,
            Soft::Half => (((v + grey) / 2).min(162) + 134) / 2,
        };
        all.into_iter().fold(0, |rgb, v| rgb << 8 | less(v))
    }
}

/// A picture far behind all: the colour at a place in units, and a number of the pixel for its grain.
type Far = Arc<dyn Fn(f32, f32, u32) -> Rgb + Send + Sync>;

/// Pixels: the left, the top, and the right and the end after them.
pub type Place = [i32; 4];
type Box4 = (f32, f32, f32, f32);

/// All that is painted over the room, in its order.
#[derive(Default)]
struct List {
    ops: Vec<Op>,
    points: Vec<(f32, f32)>,
    ends: Vec<usize>,
    /// The parts that one call of `Canvas::same` painted: the key, and from where to where in the list.
    sets: Vec<(u64, Mark, Mark)>,
}

/// How many shapes, points and ends there are.
type Mark = [usize; 3];

#[derive(Clone, Copy)]
struct Op {
    art: Art,
    lit: bool,
    soft: Soft,
    /// The pixels that it can touch.
    place: Place,
    /// A hash of all that it is, with its place.
    key: u64,
}

#[derive(Clone, Copy)]
enum Art {
    /// Where its points and its ends stop in the list. They start where those of the last one stop.
    Fill([usize; 4], Paint),
    Haze(Box4, f32, f32, Rgb),
    Shine((f32, f32), (f32, f32), Rgb, f32),
    Beam(f32, (f32, f32), (f32, f32), Rgb, f32),
    Grain,
    /// The far picture with this key, see `Canvas::backdrop`.
    Backdrop(u64),
    Keep,
    PutBack,
    /// All since the last `Keep` is seen only so much, from 0 to 255.
    Fade(u8),
}

/// The light in the room. It changes slowly, so with `halved` = 1 one value is enough for 2 by 2 pixels.
pub struct Light {
    pub halved: usize,
    pub wide: usize,
    pub map: Vec<u32>,
}

const GRAIN: [[f32; 4]; 4] =
    [[0.03, 0.53, 0.16, 0.66], [0.78, 0.28, 0.91, 0.41], [0.22, 0.72, 0.09, 0.59], [0.97, 0.47, 0.84, 0.34]];

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Self::fine(w, h, 1.0)
    }

    pub fn fine(w: i32, h: i32, fine: f32) -> Self {
        let mut c = Self {
            w,
            h,
            fine,
            px: vec![],
            desk: Desk::default(),
            light: None,
            lit: false,
            soft: Soft::All,
            dim: Default::default(),
            dim_of: None,
            flat: None,
            far: None,
            list: List::default(),
            last: List::default(),
            writes: false,
            whole: true,
            turn: 0,
            before: 0,
            news: vec![],
            saw: 0,
        };
        let (wide, high) = c.size();
        c.px = vec![INK; (wide * high) as usize];
        c
    }

    /// Paint a picture that is mostly the same as the last one: only where something changed, and from
    /// nothing or over `room`. Says if anything changed.
    pub fn again(&mut self, size: (i32, i32, f32), room: Option<&Canvas>, paint: impl FnOnce(&mut Self)) -> bool {
        static TURN: AtomicU64 = AtomicU64::new(1);
        // The list of the last picture stays, and the one before it gives its memory.
        std::mem::swap(&mut self.last, &mut self.list);
        self.list.clear();
        let dark = self.light.take();
        let mut whole = self.whole || (self.w, self.h, self.fine) != size;
        if whole {
            self.last.sets.clear(); // Its places are not the same.
        }
        (self.w, self.h, self.fine) = size;
        let (wide, high) = self.size();
        self.px.resize((wide * high) as usize, INK);
        self.light = room.and_then(|r| r.light.clone());
        (self.lit, self.writes) = (false, true);
        paint(self);
        self.writes = false;
        let list = std::mem::take(&mut self.list);
        let all = [0, 0, wide, high];
        let mut parts = vec![];
        // Mostly it is the same light, not only an equal one.
        if let (Some(old), Some(new)) = (&dark, &self.light)
            && !Rc::ptr_eq(old, new)
        {
            old.changes(new).for_each(|p| join(&mut parts, p));
        }
        if let Some(room) = room {
            // The room can be new for the second time since this picture saw it.
            whole |= ![room.turn, room.before].contains(&self.saw);
            if room.turn != self.saw {
                room.news.iter().for_each(|p| join(&mut parts, *p));
            }
            self.saw = room.turn;
        }
        whole |= !list.changes(&self.last, &mut parts);
        if whole {
            parts = vec![all];
        }
        // Some shapes next to each other in the list, and the box around them: most are not near a part.
        let boxes = |ops| <[Op]>::iter(ops).map(|op| op.place).reduce(both).map(|place| (place, ops));
        let groups: Vec<_> = list.ops.chunks(16).filter_map(boxes).collect();
        for part in &mut parts {
            // The last lights can be over the edge.
            *part = [part[0], part[1], part[2].min(wide), part[3].min(high)];
            self.paint_part(room, &list, &groups, *part);
        }
        (self.list, self.lit, self.soft, self.whole) = (list, false, Soft::All, false);
        if room.is_none() {
            (self.dim, self.dim_of) = Default::default(); // Its next picture has another light.
        }
        let changed = !parts.is_empty();
        if changed {
            (self.before, self.turn, self.news) = (self.turn, TURN.fetch_add(1, Ordering::Relaxed), parts);
        }
        changed
    }

    fn paint_part(&mut self, room: Option<&Canvas>, list: &List, groups: &[(Place, &[Op])], part: Place) {
        let mut kept = vec![];
        match room {
            Some(room) => {
                let [left, _, right, _] = part.map(|v| v as usize);
                let wide = room.size().0 as usize;
                for (y, row) in self.rows(part) {
                    row.copy_from_slice(&room.px[y as usize * wide + left..y as usize * wide + right]);
                }
            }
            None => self.rows(part).for_each(|(_, row)| row.fill(INK)),
        }
        for op in groups.iter().filter(|(place, _)| common(*place, part).is_some()).flat_map(|(_, ops)| *ops) {
            let Some(here) = common(op.place, part) else { continue };
            (self.lit, self.soft) = (op.lit, op.soft);
            match op.art {
                Art::Fill([a, b, c, d], paint) => self.raster(&list.points[a..b], &list.ends[c..d], paint, here),
                Art::Haze(at, r, soft, c) => self.fog(at, r, soft, c, here),
                Art::Shine(at, size, c, strength) => self.glow(at, size, c, strength, here),
                Art::Beam(x, top, end, c, strength) => self.ray(x, top, end, c, strength, here),
                Art::Grain => self.paper(here),
                Art::Backdrop(_) => self.horizon(here),
                Art::Keep => kept.push(self.cut(here)),
                Art::Fade(seen) => {
                    if let Some(sprite) = kept.pop() {
                        self.fade_in(&sprite, seen);
                    }
                }
                Art::PutBack => {
                    if let Some(sprite) = kept.pop() {
                        self.put_back(&sprite);
                    }
                }
            }
        }
    }

    /// Where the last call of `again` changed the picture.
    #[cfg(target_os = "macos")]
    pub fn news(&self) -> &[Place] {
        &self.news
    }

    /// Write it down when this is a part of `again`. If not, the caller paints it now.
    fn write(&mut self, art: Art, place: Place) -> bool {
        self.whole |= !self.writes;
        if self.writes && place[0] < place[2] && place[1] < place[3] {
            let (lit, soft) = (self.lit, self.soft);
            let mut key = Key(art.key(&self.list));
            key.add(lit as u32, soft as u32);
            place.iter().for_each(|&p| key.add(p as u32, 0));
            self.list.ops.push(Op { key: key.0, art, lit, soft, place });
        }
        self.writes
    }

    /// Paint something, or take its shapes from the last picture when that had the same `key`. The key
    /// says all that `paint` depends on: see the test that compares with a new picture.
    pub fn same(&mut self, key: std::fmt::Arguments, paint: impl FnOnce(&mut Self)) {
        if !self.writes {
            return paint(self);
        }
        let mut hash = Key(self.lit as u64 * 4 + self.soft as u64);
        let _ = std::fmt::write(&mut hash, key);
        let from = self.list.mark();
        let old = self.last.sets.iter().find(|s| s.0 == hash.0).copied();
        if let Some((_, [op, point, end], [op_to, point_to, end_to])) = old {
            self.list.points.extend_from_slice(&self.last.points[point..point_to]);
            self.list.ends.extend_from_slice(&self.last.ends[end..end_to]);
            self.list.ops.extend(self.last.ops[op..op_to].iter().map(|op| {
                let mut op = *op;
                if let Art::Fill([a, b, c, d], _) = &mut op.art {
                    (*a, *b) = (*a - point + from[1], *b - point + from[1]);
                    (*c, *d) = (*c - end + from[2], *d - end + from[2]);
                }
                op
            }));
        } else {
            paint(self);
        }
        let to = self.list.mark();
        self.list.sets.push((hash.0, from, to));
    }

    /// Paint things that the light of the room falls on.
    pub fn in_light(&mut self, paint: impl FnOnce(&mut Self)) {
        let was = std::mem::replace(&mut self.lit, true);
        paint(self);
        self.lit = was;
    }

    /// Paint things that keep their own colour.
    pub fn in_own_colour(&mut self, paint: impl FnOnce(&mut Self)) {
        self.with(Soft::Colour, paint);
    }

    /// Paint people.
    pub fn in_soft_light(&mut self, paint: impl FnOnce(&mut Self)) {
        self.with(Soft::Half, paint);
    }

    fn with(&mut self, soft: Soft, paint: impl FnOnce(&mut Self)) {
        let was = std::mem::replace(&mut self.soft, soft);
        self.in_light(paint);
        self.soft = was;
    }

    /// Paint things that give light themselves.
    pub fn bright(&mut self, paint: impl FnOnce(&mut Self)) {
        let was = std::mem::replace(&mut self.lit, false);
        paint(self);
        self.lit = was;
    }

    /// Add light to what is there: strongest in the middle, nothing at the edge.
    pub fn shine(&mut self, at: (f32, f32), size: (f32, f32), c: Rgb, strength: f32) {
        if self.flat.is_some() {
            return;
        }
        let place = self.around((at.0 - size.0, at.1 - size.1, size.0 * 2.0, size.1 * 2.0));
        if !self.write(Art::Shine(at, size, c, strength), place) {
            self.glow(at, size, c, strength, place);
        }
    }

    fn glow(&mut self, (cx, cy): (f32, f32), (rx, ry): (f32, f32), c: Rgb, strength: f32, place: Place) {
        let f = self.fine;
        let row = |y: f32| 1.0 - ((y / f - cy) / ry).powi(2);
        let column = |x: f32| ((x / f - cx) / rx).powi(2);
        self.add(place, c, row, column, |left, out| strength * (left - out).max(0.0).powi(2));
    }

    /// A beam from a lamp: from half width `a` at the top to `b` at the bottom, and weaker there.
    pub fn beam(&mut self, x: f32, (top, a): (f32, f32), (end, b): (f32, f32), c: Rgb, strength: f32) {
        let most = a.max(b) * 1.3;
        let place = self.around((x - most, top, most * 2.0, end - top));
        if !self.write(Art::Beam(x, (top, a), (end, b), c, strength), place) {
            self.ray(x, (top, a), (end, b), c, strength, place);
        }
    }

    fn ray(&mut self, x: f32, (top, a): (f32, f32), (end, b): (f32, f32), c: Rgb, strength: f32, place: Place) {
        let f = self.fine;
        let row = |py: f32| {
            let t = ((py / f - top) / (end - top)).clamp(0.0, 1.0);
            (a + (b - a) * t, strength * (1.0 - t).powf(1.3))
        };
        let column = |px: f32| (px / f - x).abs();
        self.add(place, c, row, column, |(half, much), out| {
            let soft = ((1.25 - out / half) / 0.55).clamp(0.0, 1.0);
            much * soft * soft * (3.0 - 2.0 * soft)
        });
    }

    /// The pixels of this box, and one more.
    fn around(&self, (x, y, w, h): Box4) -> Place {
        let (f, (wide, high)) = (self.fine, self.size());
        let from = |v: f32, most: i32| ((v * f) as i32).clamp(0, most);
        [from(x, wide), from(y, high), from(x + w + 1.0, wide), from(y + h + 1.0, high)]
    }

    /// Add light: `much` says how much at a pixel, with what `row` and `column` know about its place.
    fn add<R: Copy>(
        &mut self,
        place: Place,
        c: Rgb,
        row: impl Fn(f32) -> R,
        column: impl Fn(f32) -> f32,
        much: impl Fn(R, f32) -> f32,
    ) {
        let four = |x: i32| std::array::from_fn(|n| column((x + n as i32) as f32 + 0.5));
        let columns: Vec<[f32; 4]> = (place[0]..place[2]).step_by(4).map(four).collect();
        let part = [16, 8, 0].map(|s| (c >> s & 255) as f32);
        // A pattern of less than one step, so that a slow change has no visible bands.
        let grain = |y: i32| std::array::from_fn::<_, 4, _>(|n| GRAIN[y as usize & 3][(place[0] as usize + n) & 3]);
        let row = |y: i32| (row(y as f32 + 0.5), grain(y));
        self.fours(place, row, |(of_row, grain), x, under| {
            let a = columns[(x - place[0]) as usize / 4].map(|of_column| much(of_row, of_column));
            std::array::from_fn(|n| {
                let ch = |i: usize, s: u32| {
                    let under = (under[n] >> s & 255) as f32;
                    ((under + part[i] * a[n] * (1.0 - under * (1.0 / 300.0)) + grain[n]).clamp(0.0, 255.0) as u32) << s
                };
                let new = 0xFF000000 | ch(0, 16) | ch(1, 8) | ch(2, 0);
                if a[n] > 0.003 { new } else { under[n] }
            })
        });
    }

    /// Change the pixels of a part, four in one go: the compiler makes that a lot faster than one by one. `to`
    /// gets what `row` knows about the line, the place of the first pixel, and the four.
    fn fours<R: Copy>(&mut self, place: Place, row: impl Fn(i32) -> R, to: impl Fn(R, i32, [Rgb; 4]) -> [Rgb; 4]) {
        for (y, line) in self.rows(place) {
            let of_row = row(y);
            let (fours, rest) = line.as_chunks_mut();
            let mut last = [0; 4];
            last[..rest.len()].copy_from_slice(rest);
            let all = fours.iter_mut().chain((!rest.is_empty()).then_some(&mut last));
            for (x, at) in (place[0]..).step_by(4).zip(all) {
                *at = to(of_row, x, *at);
            }
            rest.copy_from_slice(&last[..rest.len()]);
        }
    }

    /// A thread that hangs between two points.
    pub fn thread(&mut self, a: (f32, f32), b: (f32, f32), slack: f32, width: f32, c: Rgb) {
        let points: Vec<_> = (0..=14)
            .map(|i| i as f32 / 14.0)
            .map(|t| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t + slack * 4.0 * t * (1.0 - t)))
            .collect();
        let (first, shape) = (self.list.ops.len(), Shape::line(&points, width));
        self.fill(&shape, c);
        // It goes from corner to corner of a large box that is almost empty. In pieces next to each other,
        // only a small part of the picture is new when it moves.
        if self.list.ops.len() == first {
            return;
        }
        let Some(op) = self.list.ops.pop() else { return };
        let ([left, top, right, end], f) = (op.place, self.fine);
        let lies = right - left > end - top;
        let (from, to) = if lies { (left, right) } else { (top, end) };
        let mut start = from;
        while start < to {
            let stop = if to - start < 36 { to } else { start + 24 };
            let along = |p: &(f32, f32)| if lies { *p } else { (p.1, p.0) };
            // The part of the thread between these two, and a bit more.
            let (mut least, mut most) = (f32::MAX, f32::MIN);
            for (a, b) in points.iter().map(along).zip(points[1..].iter().map(along)) {
                let edge = (width + 1.0) * f;
                if a.0.max(b.0) * f + edge > start as f32 && a.0.min(b.0) * f - edge < stop as f32 {
                    (least, most) = (least.min(a.1.min(b.1) * f - edge), most.max(a.1.max(b.1) * f + edge));
                }
            }
            let (low, high) = (least.floor() as i32, most.ceil() as i32);
            let piece = if lies {
                [start, low.max(top), stop, high.min(end)]
            } else {
                [low.max(left), start, high.min(right), stop]
            };
            self.write(op.art, piece);
            start = stop;
        }
    }

    /// The size in pixels.
    pub fn size(&self) -> (i32, i32) {
        ((self.w as f32 * self.fine).ceil() as i32, (self.h as f32 * self.fine).ceil() as i32)
    }

    /// A smooth shape. Its places are in units.
    pub fn fill(&mut self, shape: &Shape, paint: impl Into<Paint>) {
        let (mut paint, f, (wide, high)) = (paint.into(), self.fine, self.size());
        if let Some(colour) = self.flat {
            let (Paint::Flat(c) | Paint::Down(_, c, ..) | Paint::Across(_, c, ..)) = paint;
            if c >> 24 < 0xF0 {
                return;
            }
            paint = Paint::Flat(colour);
        }
        let most = |v: fn(&(f32, f32)) -> f32| {
            shape.points.iter().map(v).fold((f32::MAX, f32::MIN), |m, v| (m.0.min(v), m.1.max(v)))
        };
        let ((left, right), (top, end)) = (most(|p| p.0), most(|p| p.1));
        let from = |v: f32, most: i32| ((v * f) as i32).clamp(0, most);
        let place = [from(left, wide), from(top, high), from(right + 1.0 / f, wide), from(end + 1.0 / f, high)];
        if place[0] >= place[2] || place[1] >= place[3] {
            return;
        }
        if !self.writes {
            self.whole = true;
            return self.raster(&shape.points, &shape.ends, paint, place);
        }
        let list = &mut self.list;
        let (a, c) = (list.points.len(), list.ends.len());
        list.points.extend(&shape.points);
        list.ends.extend(&shape.ends);
        let shape = [a, list.points.len(), c, list.ends.len()];
        self.write(Art::Fill(shape, paint), place);
    }

    /// Paint outlines, but only in this part of the picture.
    fn raster(&mut self, points: &[(f32, f32)], ends: &[usize], paint: Paint, [from_x, top, to_x, end]: Place) {
        // A large shape goes in bands: what `desk` needs then stays small, near the processor.
        let high = (1 << 14) / (to_x - from_x) + 1;
        // Four pixels in one go: the last ones can be after the end of the picture.
        let all = self.px.len();
        self.px.reserve_exact(3);
        self.px.resize(all + 3, 0);
        for top in (top..end).step_by(high as usize) {
            self.band(points, ends, paint, [from_x, top, to_x, end.min(top + high)]);
        }
        self.px.truncate(all);
    }

    fn band(&mut self, points: &[(f32, f32)], ends: &[usize], paint: Paint, [from_x, top, to_x, end]: Place) {
        // Each row of the desk starts at a multiple of four pixels, and has room for two more at its end.
        let (f, zero) = (self.fine, from_x & !3);
        let long = (to_x - zero) as usize + 4;
        let Desk { rows, sides } = &mut self.desk;
        rows.resize(rows.len().max(long * (end - top) as usize), 0);
        sides.clear();
        sides.resize((end - top) as usize, [to_x, from_x]);
        // Each edge covers all that is at its right, as far as it goes down in a row, and a part of the
        // pixels that it goes through. An edge that goes up takes that away again. `rows` has the
        // differences between two pixels next to each other.
        for (a, b) in edges(points, ends) {
            let (a, b, way) = if a.1 < b.1 { (a, b, FULL as f32) } else { (b, a, -FULL as f32) };
            let (start, stop) = (a.1 * f, b.1 * f);
            if !(a.1 < b.1 && stop > top as f32 && start < end as f32) {
                continue;
            }
            let (x, aside) = (a.0 * f, (b.0 - a.0) / (b.1 - a.1));
            let first = (start as i32).max(top);
            let mut from = start.max(first as f32);
            let mut old = x + (from - start) * aside;
            let (mut n, mut low) = ((first - top) as usize, first as f32);
            while n < sides.len() && from < stop {
                let (row, side) = (&mut rows[n * long..][..long], &mut sides[n]);
                n += 1;
                low += 1.0;
                let to = stop.min(low);
                let new = x + (to - start) * aside;
                let down = (to - from) * way;
                let (a, b) = if old < new { (old, new) } else { (new, old) };
                (from, old) = (to, new);
                let (first, last) = (a.floor() as i32, b.floor() as i32);
                if first >= to_x {
                    side[1] = to_x;
                    continue;
                }
                let start = first.max(from_x);
                *side = [side[0].min(start), side[1].max((last + 1).min(to_x))];
                // How much is at the right of the edge up to `x`, for one pixel.
                let whole = |x: f32| x - (a + b) * 0.5;
                let until =
                    |x: f32| std::hint::select_unpredictable(x < b, (x - a) * (x - a) / (2.0 * (b - a)), whole(x));
                let all = down.round() as i32;
                if start == first && last <= first + 1 {
                    // Mostly it goes through one or two pixels. For these there is no question that the
                    // processor cannot guess.
                    let one = until(first as f32 + 1.0);
                    let two = (down * (whole(first as f32 + 2.0) - one)).round() as i32;
                    let (one, two) =
                        ((down * one).round() as i32, std::hint::select_unpredictable(first == last, all, two));
                    let at = &mut row[(first - zero) as usize..][..3];
                    at[0] += one;
                    at[1] += two - one;
                    at[2] += all - two;
                    continue;
                }
                let (mut before, mut left) = (0, if start == first { 0.0 } else { until(start as f32) });
                for x in start..=last.min(to_x - 1) {
                    let right = until(x as f32 + 1.0);
                    let part = (down * (right - left)).round() as i32;
                    row[(x - zero) as usize] += part - before;
                    (before, left) = (part, right);
                }
                row[((last + 1).clamp(from_x, to_x) - zero) as usize] += all - before;
            }
        }
        let light = self.light.as_ref().filter(|_| self.lit);
        if let Some(light) = light
            && self.dim_of.as_ref().is_none_or(|of| !Rc::ptr_eq(of, light))
        {
            self.dim = Default::default();
            self.dim_of = Some(light.clone());
        }
        let (wide, soft, place) = ((self.w as f32 * f).ceil() as usize, self.soft as usize, [from_x, top, to_x]);
        let (long, halved) = light.map_or((0, 0), |l| (l.long(), l.halved));
        if let Some(light) = light {
            light.make(&mut self.dim[soft], self.soft, top..end);
        }
        let dim = |y: i32| &self.dim[soft][(y as usize >> halved) * long..][..long];
        let down = |y: i32| [paint.at(0.0, (y as f32 + 0.5) / f); 4];
        // The two that come most have their own loop.
        match (paint, light) {
            (Paint::Flat(_) | Paint::Down(..), None) => self.desk.paint(&mut self.px, wide, place, |y| {
                let c = down(y);
                move |_| [c, PLAIN]
            }),
            (Paint::Flat(_) | Paint::Down(..), Some(_)) if halved == 1 => {
                self.desk.paint(&mut self.px, wide, place, |y| {
                    let (c, dim) = (down(y), dim(y).as_chunks::<2>().0);
                    move |x| [c, [dim[x][0], dim[x][0], dim[x][1], dim[x][1]]]
                });
            }
            _ => self.desk.paint(&mut self.px, wide, place, |y| {
                move |x| {
                    // Two pixels next to each other have the same colour.
                    let [a, b] = [1, 3].map(|n| paint.at((x * 4 + n) as f32 / f, (y as f32 + 0.5) / f));
                    let light = light.map_or(PLAIN, |_| std::array::from_fn(|n| dim(y)[(x * 4 + n) >> halved]));
                    [[a, a, b, b], light]
                }
            }),
        }
    }

    /// A shadow or a light without a hard edge: a box with round corners `r` that fades out over
    /// `soft` units around its edge.
    pub fn haze(&mut self, at: Box4, r: f32, soft: f32, c: Rgb) {
        if self.flat.is_some() {
            return;
        }
        let place = self.around((at.0 - soft, at.1 - soft, at.2 + soft * 2.0, at.3 + soft * 2.0));
        if !self.write(Art::Haze(at, r, soft, c), place) {
            self.fog(at, r, soft, c, place);
        }
    }

    fn fog(&mut self, (x, y, w, h): Box4, r: f32, soft: f32, c: Rgb, place: Place) {
        let f = self.fine;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let r = r.min(w / 2.0).min(h / 2.0);
        let row = |y: i32| ((y as f32 + 0.5) / f - cy).abs() - (h / 2.0 - r);
        self.fours(place, row, |dy, x, under| {
            std::array::from_fn(|n| {
                let dx = (((x + n as i32) as f32 + 0.5) / f - cx).abs() - (w / 2.0 - r);
                let out = (dx.max(0.0) * dx.max(0.0) + dy.max(0.0) * dy.max(0.0)).sqrt() + dx.max(dy).min(0.0) - r;
                let t = (0.5 - out / (2.0 * soft)).clamp(0.0, 1.0);
                blend(under[n], c, ((c >> 24) as f32 * t * t * (3.0 - 2.0 * t)) as u32)
            })
        });
    }

    /// Fill a box with a part of a picture that is slow to paint. There is no copy of it: when something in
    /// front of it changes, only that part is painted again. The key says all that the picture depends on.
    pub fn backdrop(&mut self, key: std::fmt::Arguments, (x, y, w, h): Box4, far: Far) {
        let key = self::key(key);
        let (f, (wide, high)) = (self.fine, self.size());
        let to = |v: f32, most: i32| ((v * f) as i32).clamp(0, most);
        let place = [to(x, wide), to(y, high), to(x + w, wide), to(y + h, high)];
        self.far = Some(far);
        if !self.write(Art::Backdrop(key), place) {
            self.horizon(place);
        }
    }

    fn horizon(&mut self, [left, top, right, end]: Place) {
        let (Some(far), f, wide) = (self.far.clone(), self.fine, self.size().0 as usize) else { return };
        let row = |y: i32, line: &mut [u32]| {
            for (x, at) in (left..right).zip(&mut line[left as usize..right as usize]) {
                *at = far((x as f32 + 0.5) / f, (y as f32 + 0.5) / f, (x * 7 + y * 131) as u32);
            }
        };
        let lines = &mut self.px[top as usize * wide..end as usize * wide];
        // The whole picture takes all cores for a moment, some times per hour.
        let threads = if lines.len() < 1 << 17 { 1 } else { 8 };
        let part = (end - top).max(1).div_euclid(threads) + 1;
        std::thread::scope(|s| {
            for (n, lines) in lines.chunks_mut(part as usize * wide).enumerate() {
                let mut work =
                    move || (0..).zip(lines.chunks_mut(wide)).for_each(|(i, l)| row(top + n as i32 * part + i, l));
                if threads == 1 { work() } else { _ = s.spawn(work) }
            }
        });
    }

    /// A little grain over all, as of a print. It hides the steps in slow changes too.
    pub fn grain(&mut self) {
        let (wide, high) = self.size();
        if !self.write(Art::Grain, [0, 0, wide, high]) {
            self.paper([0, 0, wide, high]);
        }
    }

    fn paper(&mut self, place: Place) {
        for (y, row) in self.rows(place) {
            for (x, px) in (place[0]..).zip(row) {
                let n = (x as u32).wrapping_mul(0x85EB_CA6B) ^ (y as u32).wrapping_mul(0x9E37_79B9);
                let n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
                let n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
                let d = (n >> 16 & 255) as i32 % 3 + (n >> 24) as i32 % 3 - 2;
                let ch = |s: u32| (((*px >> s & 255) as i32 + d).clamp(0, 255) as u32) << s;
                *px = 0xFF000000 | ch(16) | ch(8) | ch(0);
            }
        }
    }

    /// The rows of a part, with their heights.
    fn rows(&mut self, [left, top, right, end]: Place) -> impl Iterator<Item = (i32, &mut [u32])> {
        let wide = self.size().0 as usize;
        let rows = self.px.chunks_exact_mut(wide.max(1)).enumerate().take(end as usize).skip(top as usize);
        rows.map(move |(y, row)| (y as i32, &mut row[left as usize..right as usize]))
    }

    /// Paint behind something: this box looks the same afterwards.
    pub fn behind(&mut self, place: (i32, i32, i32, i32), paint: impl FnOnce(&mut Self)) {
        let place = self.inside(place);
        let kept = (!self.write(Art::Keep, place)).then(|| self.cut(place));
        paint(self);
        match kept {
            Some(sprite) => self.put_back(&sprite),
            None => _ = self.write(Art::PutBack, place),
        }
    }

    /// Somebody who comes or goes: what this paints in the box is seen only for a part, from 0 to 1.
    pub fn fade(&mut self, place: (i32, i32, i32, i32), seen: f32, paint: impl FnOnce(&mut Self)) {
        let (place, seen) = (self.inside(place), (seen * 255.0) as u8);
        if seen == 255 {
            return paint(self);
        }
        let kept = (!self.write(Art::Keep, place)).then(|| self.cut(place));
        paint(self);
        match kept {
            Some(sprite) => self.fade_in(&sprite, seen),
            None => _ = self.write(Art::Fade(seen), place),
        }
    }

    /// The pixels of a box in units.
    fn inside(&self, (x, y, w, h): (i32, i32, i32, i32)) -> Place {
        let (wide, high) = self.size();
        let at = |v: i32, most: i32| ((v as f32 * self.fine) as i32).clamp(0, most);
        let (left, top) = (at(x, wide), at(y, high));
        [left, top, at(x + w, wide).max(left), at(y + h, high).max(top)]
    }

    fn fade_in(&mut self, s: &Sprite, seen: u8) {
        let ([left, top, right, _], wide) = (s.place, self.size().0);
        for (n, row) in s.px.chunks_exact((right - left).max(1) as usize).enumerate() {
            let at = ((top + n as i32) * wide + left) as usize;
            for (now, before) in self.px[at..at + row.len()].iter_mut().zip(row) {
                *now = mix(*before, *now, seen as f32 / 255.0);
            }
        }
    }

    fn cut(&self, place: Place) -> Sprite {
        let ([left, top, right, end], wide) = (place, self.size().0);
        let rows = (top..end).map(|y| &self.px[(y * wide + left) as usize..(y * wide + right) as usize]);
        Sprite { place, px: rows.collect::<Vec<_>>().concat() }
    }

    fn put_back(&mut self, s: &Sprite) {
        let ([left, top, right, _], wide) = (s.place, self.size().0);
        for (n, row) in s.px.chunks_exact((right - left).max(1) as usize).enumerate() {
            let at = ((top + n as i32) * wide + left) as usize;
            self.px[at..at + row.len()].copy_from_slice(row);
        }
    }

    /// The first pixel of a unit.
    #[cfg(test)]
    pub fn pixel(&self, x: i32, y: i32) -> Rgb {
        let at = |v: i32| (v as f32 * self.fine) as i32;
        self.px[(at(y) * self.size().0 + at(x)) as usize]
    }

    /// Show a picture that somebody else painted, with this size. Says if it is another one.
    pub fn show(&mut self, size: (i32, i32, f32), px: &[u32]) -> bool {
        let same = (self.w, self.h, self.fine) == size && self.whole;
        (self.w, self.h, self.fine) = size;
        let (wide, high) = self.size();
        // The next call of `again` must paint all of it.
        (self.whole, self.list, self.light) = (true, List::default(), None);
        (self.dim, self.dim_of) = Default::default();
        self.px.resize((wide * high) as usize, INK);
        let across = |from: i32, to: i32, fine: f32| (((to as f32 + 0.5) / fine) as i32).min(from - 1) as usize;
        let mut part = if same { [wide, high, 0, 0] } else { [0, 0, wide, high] };
        for (y, row) in self.px.chunks_exact_mut(wide as usize).enumerate() {
            let from = across(size.1, y as i32, size.2) * size.0 as usize;
            if size.2 == 1.0 && *row == px[from..from + size.0 as usize] {
                continue;
            }
            for (x, to) in row.iter_mut().enumerate() {
                let new = px[from + across(size.0, x as i32, size.2)];
                if *to != new {
                    let (x, y) = (x as i32, y as i32);
                    part = [part[0].min(x), part[1].min(y), part[2].max(x + 1), part[3].max(y + 1)];
                    *to = new;
                }
            }
        }
        let changed = part[0] < part[2];
        if changed {
            self.news = vec![part];
        }
        changed
    }
}

/// What a card is painted on. Each style has its own letters and its own panel.
pub trait Slate {
    /// Between the edge of a card and its text.
    const PAD: i32;
    /// For who needs you, and for what is wrong.
    const CALL: Rgb;
    const RED: Rgb;

    /// How wide and how high it is.
    fn units(&self) -> (i32, i32);

    /// How wide this text is, in whole units.
    fn text_w(s: &str) -> i32;

    /// A line of text with its left top on (x, y): nine units with the tail of a g.
    fn text(&mut self, s: &str, x: i32, y: i32, c: Rgb);

    /// The card of something under the mouse.
    fn panel(&mut self, x: i32, y: i32, w: i32, h: i32);

    /// The colour of an account next to its name, in the line of text at `y`.
    fn swatch(&mut self, x: i32, y: i32, c: Rgb);

    /// Behind the line of text at `y`, in a card that is `w` wide: the mouse is on this one.
    fn row(&mut self, x: i32, y: i32, w: i32, c: Rgb);

    /// Break text into at most `lines` lines of `width` units; the last one ends in ".." when cut.
    fn wrap(s: &str, width: i32, lines: usize) -> Vec<String> {
        let text: String = plain(s).map(char::from).collect();
        let mut out: Vec<String> = vec![String::new()];
        let mut words = text.split_whitespace().peekable();
        while let Some(word) = words.next() {
            let count = out.len();
            let line = out.last_mut().expect("one line");
            let joined = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if Self::text_w(&joined) <= width {
                *line = joined;
            } else if count < lines && !line.is_empty() && Self::text_w(word) <= width {
                out.push(word.to_string());
            } else {
                *line = Self::cut(&joined, width, true);
                if count == lines || words.peek().is_none() {
                    break;
                }
                out.push(String::new());
            }
        }
        out.retain(|l| !l.is_empty());
        out
    }

    /// As much of the text as fits, with ".." after it when it does not fit or when `always`.
    fn cut(s: &str, width: i32, always: bool) -> String {
        if !always && Self::text_w(s) <= width {
            return s.to_string();
        }
        let mut t: String = plain(s).map(char::from).collect();
        while !t.is_empty() && Self::text_w(&format!("{t}..")) > width {
            t.pop();
        }
        format!("{}..", t.trim_end())
    }
}

impl Slate for Canvas {
    const PAD: i32 = 6;
    const CALL: Rgb = 0xFFFFC45A;
    const RED: Rgb = 0xFFF09A88;

    fn units(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    fn text_w(s: &str) -> i32 {
        plain(s).map(|c| glyph(c, |_, wide| wide)).sum::<f32>().ceil() as i32
    }

    fn text(&mut self, s: &str, x: i32, y: i32, c: Rgb) {
        let mut x = x as f32;
        for ch in plain(s) {
            x += glyph(ch, |shape, wide| {
                self.fill(&shape.clone().map(|dx, dy| (x + dx, y as f32 + dy)), c);
                wide
            });
        }
    }

    fn panel(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        self.haze((x + 2.0, y + 2.5, w - 4.0, h - 2.0), 3.0, 3.4, 0x90060A14);
        self.fill(&Shape::round(x, y, w, h, 3.0), 0xFF46525F);
        self.fill(
            &Shape::round(x + 0.3, y + 0.3, w - 0.6, h - 0.6, 2.8),
            Paint::Down(y, 0xFF25303C, y + h, 0xFF1C2530),
        );
    }

    fn swatch(&mut self, x: i32, y: i32, c: Rgb) {
        self.fill(&Shape::disc(x as f32 + 3.0, y as f32 + 3.9, 2.8, 2.8), tone(c));
    }

    fn row(&mut self, x: i32, y: i32, w: i32, _: Rgb) {
        self.fill(&Shape::round(x as f32 + 2.5, y as f32 - 1.8, w as f32 - 5.0, 11.0, 1.6), 0xFF36434F);
    }
}

/// A smooth line through four points: the place at `t`, from 0 at the second to 1 at the third.
fn between([a, b, c, d]: [(f32, f32); 4], t: f32) -> (f32, f32) {
    let on = |a: f32, b: f32, c: f32, d: f32| {
        0.5 * (2.0 * b
            + (c - a) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
            + (3.0 * b - a - 3.0 * c + d) * t * t * t)
    };
    (on(a.0, b.0, c.0, d.0), on(a.1, b.1, c.1, d.1))
}

/// Outlines in units, for `Canvas::fill`. All of them turn the same way, so parts that overlap are one shape.
#[derive(Clone, Default)]
pub struct Shape {
    points: Vec<(f32, f32)>,
    /// Where each outline ends in `points`, but not the last one: mostly there is only one.
    ends: Vec<usize>,
}

thread_local! {
    /// The memory of shapes that are gone. Each picture has hundreds of them, for a moment, and macOS looks
    /// at the clock when it gets such a piece of memory back.
    static SPARE: RefCell<Vec<Vec<(f32, f32)>>> = const { RefCell::new(vec![]) };
    /// The same for the lines in `Shape::limb`.
    static LINE: RefCell<[Vec<(f32, f32, f32)>; 2]> = const { RefCell::new([vec![], vec![]]) };
}

impl Drop for Shape {
    fn drop(&mut self) {
        let mut points = std::mem::take(&mut self.points);
        points.clear();
        // At the end of a thread the letters can go after this.
        let _ = SPARE.try_with(|all| {
            let mut all = all.borrow_mut();
            if all.len() < 16 {
                all.push(points);
            }
        });
    }
}

impl Shape {
    /// One outline through these points.
    fn new(points: impl IntoIterator<Item = (f32, f32)>) -> Self {
        let mut all = SPARE.with_borrow_mut(Vec::pop).unwrap_or_default();
        all.extend(points);
        Self { points: all, ends: vec![] }
    }

    pub fn poly(points: &[(f32, f32)]) -> Self {
        let turn: f32 = (0..points.len())
            .map(|i| (points[i], points[(i + 1) % points.len()]))
            .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
            .sum();
        let mut shape = Self::new(points.iter().copied());
        if turn < 0.0 {
            shape.points.reverse();
        }
        shape
    }

    /// Outlines as they are: one that turns the other way is a hole.
    #[cfg(target_os = "macos")]
    pub fn outlines(all: Vec<Vec<(f32, f32)>>) -> Self {
        let mut shape = Self::default();
        for line in all {
            shape = shape.and(Self::new(line));
        }
        shape
    }

    pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
    }

    pub fn round(x: f32, y: f32, w: f32, h: f32, r: f32) -> Self {
        Self::corners(x, y, w, h, [r; 4])
    }

    /// A box with its own radius for each corner: left top, right top, right bottom, left bottom.
    pub fn corners(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Self {
        let most = w.min(h) / 2.0;
        let all = [(x, y, 1.0, 1.0), (x + w, y, -1.0, 1.0), (x + w, y + h, -1.0, -1.0), (x, y + h, 1.0, -1.0)];
        // Seven points on each corner.
        static TURN: LazyLock<[(f32, f32); 28]> = LazyLock::new(|| {
            std::array::from_fn(|i| {
                let turn = ((i / 7) as f32 + (i % 7) as f32 / 6.0) * std::f32::consts::FRAC_PI_2;
                (turn.cos(), turn.sin())
            })
        });
        let turn: &[_; 28] = &TURN;
        Self::poly(&std::array::from_fn::<_, 28, _>(|i| {
            let ((cx, cy, sx, sy), r, (cos, sin)) = (all[i / 7], r[i / 7].min(most), turn[i]);
            (cx + sx * r - r * cos, cy + sy * r - r * sin)
        }))
    }

    pub fn disc(cx: f32, cy: f32, rx: f32, ry: f32) -> Self {
        Self::new(arc(rx.max(ry), 1).map(|(c, s)| (cx + rx * c, cy + ry * s)))
    }

    /// A line of this width through the points, with round ends and joints.
    pub fn line(points: &[(f32, f32)], width: f32) -> Self {
        LINE.with_borrow_mut(|desk| Self::along(points.iter().map(|p| (p.0, p.1, width)), desk))
    }

    /// A line that has its own width at each point (x, y, width), such as an arm.
    pub fn limb(points: &[(f32, f32, f32)]) -> Self {
        LINE.with_borrow_mut(|desk| Self::along(points.iter().copied(), desk))
    }

    fn along(points: impl Iterator<Item = (f32, f32, f32)>, [line, across]: &mut [Vec<(f32, f32, f32)>; 2]) -> Self {
        let mut all = Self::new([]);
        line.clear();
        for (x, y, w) in points {
            if line.last().is_none_or(|l| (l.0 - x).abs() + (l.1 - y).abs() > 0.01) {
                line.push((x, y, w / 2.0));
            }
        }
        let way = |i: usize| {
            let ((ax, ay, _), (bx, by, _)) = (line[i], line[i + 1]);
            let long = (bx - ax).hypot(by - ay);
            ((bx - ax) / long, (by - ay) / long, long)
        };
        if line.len() < 2 {
            return line.first().map_or(all, |&(x, y, r)| Self::disc(x, y, r, r));
        }
        // One outline as long as the line bends a little. A sharp bend starts another one, and the round
        // end of the first makes the joint.
        let mut from = 0;
        while from + 1 < line.len() {
            let mut to = from + 1;
            // Where the two sides go, for each point.
            across.clear();
            across.push(way(from));
            while to + 1 < line.len() {
                let (a, b) = (way(to - 1), way(to));
                let (dot, turn) = (a.0 * b.0 + a.1 * b.1, (a.0 * b.1 - a.1 * b.0).abs());
                if dot < 0.7 || line[to].2 * turn > a.2.min(b.2) * 0.9 {
                    break;
                }
                let much = 1.0 / (1.0 + dot);
                across.push(((a.0 + b.0) * much, (a.1 + b.1) * much, 0.0));
                to += 1;
            }
            across.push(way(to - 1));
            let side = |n: usize, m: f32| {
                let ((x, y, r), (dx, dy, _)) = (line[from + n], across[n]);
                (x - m * dy * r, y + m * dx * r)
            };
            let last = to - from;
            if from > 0 {
                all.ends.push(all.points.len());
            }
            all.points.extend((0..=last).rev().map(|n| side(n, 1.0)));
            for (n, m) in [(0, -1.0), (last, 1.0)] {
                if n == last {
                    all.points.extend((0..=last).map(|n| side(n, -1.0)));
                }
                if n == 0 && from > 0 {
                    continue; // The round end of the last outline is the joint.
                }
                let ((x, y, r), (dx, dy, _)) = (line[from + n], across[n]);
                let (dx, dy) = (dx * m, dy * m);
                all.points
                    .extend(arc(r, 2).skip(1).map(|(c, s)| (x + r * (dy * c + dx * s), y + r * (-dx * c + dy * s))));
            }
            from = to;
        }
        all
    }

    /// A smooth closed outline that goes through all these points.
    pub fn blob(points: &[(f32, f32)]) -> Self {
        let n = points.len();
        let mut out = Self::new([]);
        for i in 0..n {
            let [a, b, c, d] = [points[(i + n - 1) % n], points[i], points[(i + 1) % n], points[(i + 2) % n]];
            let steps = bends(b, c);
            for step in 0..steps {
                out.points.push(between([a, b, c, d], step as f32 / steps as f32));
            }
        }
        Self::poly(&out.points)
    }

    /// The same shape with each of its points somewhere else: to mirror, turn or move it.
    pub fn map(mut self, to: impl Fn(f32, f32) -> (f32, f32)) -> Self {
        self.points.iter_mut().for_each(|p| *p = to(p.0, p.1));
        let [o, x, y] = [to(0.0, 0.0), to(1.0, 0.0), to(0.0, 1.0)];
        if (x.0 - o.0) * (y.1 - o.1) < (x.1 - o.1) * (y.0 - o.0) {
            // A mirror. Turn each outline back, so that it still goes the same way as others.
            let mut from = 0;
            for end in self.ends.iter().copied().chain([self.points.len()]) {
                self.points[from..end].reverse();
                from = end;
            }
        }
        self
    }

    /// An open smooth line through these points.
    pub fn curve(points: &[(f32, f32)], width: f32) -> Self {
        let n = points.len();
        let at = |i: i32| points[i.clamp(0, n as i32 - 1) as usize];
        let mut out = Self::new([points[0]]);
        for i in 0..n as i32 - 1 {
            let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
            let steps = bends(b, c);
            for step in 1..=steps {
                out.points.push(between([a, b, c, d], step as f32 / steps as f32));
            }
        }
        Self::line(&out.points, width)
    }

    pub fn and(mut self, other: Self) -> Self {
        let from = self.points.len();
        self.points.extend(&other.points);
        self.ends.push(from);
        self.ends.extend(other.ends.iter().map(|e| e + from));
        self
    }
}

/// In how many straight pieces a smooth line goes from one point to the next: more when that is far, and
/// never so few that you see it.
fn bends(a: (f32, f32), b: (f32, f32)) -> usize {
    ((1.5 + (b.0 - a.0).hypot(b.1 - a.1) * 0.55).round() as usize).clamp(2, 6)
}

/// Points on a circle, or on one half of it, in the direction of all outlines: more for a large one.
fn arc(r: f32, part: usize) -> impl Iterator<Item = (f32, f32)> {
    static TURN: LazyLock<[(f32, f32); 28]> =
        LazyLock::new(|| std::array::from_fn(|i| (i as f32 / 28.0 * std::f32::consts::TAU).sin_cos()));
    let step = if r < 0.8 {
        28 / 7
    } else if r < 2.4 {
        2
    } else {
        1
    };
    TURN.iter().take(28 / part).step_by(step).map(|&(s, c)| (c, s))
}

fn edges<'a>(points: &'a [(f32, f32)], ends: &'a [usize]) -> impl Iterator<Item = ((f32, f32), (f32, f32))> + 'a {
    let mut from = 0;
    ends.iter().copied().chain([points.len()]).flat_map(move |end| {
        let line = &points[std::mem::replace(&mut from, end)..end];
        let mut last = line.last().copied().unwrap_or_default();
        line.iter().map(move |&p| (std::mem::replace(&mut last, p), p))
    })
}

impl Art {
    fn key(&self, list: &List) -> u64 {
        let mut key = Key(0);
        match *self {
            Art::Fill([a, b, c, d], paint) => {
                key.add(1, 0);
                list.points[a..b].iter().for_each(|p| key.add(p.0.to_bits(), p.1.to_bits()));
                list.ends[c..d].iter().for_each(|e| key.add(*e as u32, 0));
                match paint {
                    Paint::Flat(c) => key.add(c, 0),
                    Paint::Down(a, from, b, to) => key.all(&[1, a.to_bits(), from, b.to_bits(), to]),
                    Paint::Across(a, from, b, to) => key.all(&[2, a.to_bits(), from, b.to_bits(), to]),
                }
            }
            Art::Haze((x, y, w, h), r, soft, c) => {
                let [x, y, w, h, r, soft] = [x, y, w, h, r, soft].map(f32::to_bits);
                key.all(&[2, x, y, w, h, r, soft, c]);
            }
            Art::Shine(at, size, c, s) => {
                let [x, y, w, h, s] = [at.0, at.1, size.0, size.1, s].map(f32::to_bits);
                key.all(&[3, x, y, w, h, s, c]);
            }
            Art::Beam(x, top, end, c, s) => {
                let [x, y, w, h, l, s] = [x, top.0, top.1, end.0, end.1, s].map(f32::to_bits);
                key.all(&[4, x, y, w, h, l, s, c]);
            }
            Art::Keep => key.add(5, 0),
            Art::PutBack => key.add(6, 0),
            Art::Fade(seen) => key.add(9, seen as u32),
            Art::Grain => key.add(7, 0),
            Art::Backdrop(n) => key.all(&[8, n as u32, (n >> 32) as u32]),
        }
        key.0
    }
}

/// A fast hash: it counts all points of a picture, many times per second.
struct Key(u64);

impl Key {
    fn add(&mut self, a: u32, b: u32) {
        self.0 = (self.0.rotate_left(5) ^ ((a as u64) << 32 | b as u64)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 29;
    }

    fn all(&mut self, parts: &[u32]) {
        parts.iter().for_each(|&p| self.add(p, 0));
    }
}

impl std::fmt::Write for Key {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for eight in s.as_bytes().chunks(8) {
            let mut all = [0; 8];
            all[..eight.len()].copy_from_slice(eight);
            let n = u64::from_le_bytes(all);
            self.add(n as u32, (n >> 32) as u32);
        }
        Ok(())
    }
}

/// A number for all that something depends on.
pub fn key(all: std::fmt::Arguments) -> u64 {
    let mut key = Key(0);
    let _ = std::fmt::write(&mut key, all);
    key.0
}

impl List {
    fn clear(&mut self) {
        self.ops.clear();
        self.points.clear();
        self.ends.clear();
        self.sets.clear();
    }

    fn mark(&self) -> Mark {
        [self.ops.len(), self.points.len(), self.ends.len()]
    }

    /// Add where this picture differs from the last one. Everywhere else, the same shapes are painted in
    /// the same order, so the pixels are the same too. False when the order changed.
    fn changes(&self, last: &List, parts: &mut Vec<Place>) -> bool {
        let same = |(a, b): (&Op, &Op)| a.key == b.key;
        let end = self.ops.iter().rev().zip(last.ops.iter().rev()).take_while(|p| same(*p)).count();
        let (mut now, mut then) = (&self.ops[..self.ops.len() - end], &last.ops[..last.ops.len() - end]);
        // Mostly the changes are other shapes in the same places of the list: go to the next that is the same.
        while let Some(n) = now.iter().zip(then).position(same) {
            now[..n].iter().zip(&then[..n]).for_each(|(a, b)| [a, b].iter().for_each(|op| join(parts, op.place)));
            let n = n + now[n..].iter().zip(&then[n..]).take_while(|p| same(*p)).count();
            (now, then) = (&now[n..], &then[n..]);
        }
        let sorted = |ops: &[Op]| {
            let mut keys: Vec<u64> = ops.iter().map(|op| op.key).collect();
            keys.sort_unstable();
            keys
        };
        // For the rest, where shapes came or went: the keys that the other list has too.
        let mut stay = |ops: &[Op], other: &[u64]| -> Vec<u64> {
            let has = |op: &&Op| {
                other.binary_search(&op.key).is_ok() || {
                    join(parts, op.place);
                    false
                }
            };
            ops.iter().filter(has).map(|op| op.key).collect()
        };
        stay(now, &sorted(then)) == stay(then, &sorted(now))
    }
}

impl Light {
    /// How long a row is in what `make` makes: with room for four pixels after its end, because they go in fours.
    fn long(&self) -> usize {
        self.wide + 4
    }

    /// Put the light of these rows of pixels in `all`, as `soft` makes it, when it is not there yet.
    fn make(&self, all: &mut Vec<u32>, soft: Soft, rows: std::ops::Range<i32>) {
        if all.is_empty() {
            *all = vec![0; self.map.len() / self.wide * self.long()];
        }
        for y in rows.start as usize >> self.halved..=(rows.end as usize - 1) >> self.halved {
            let (row, of) = (&mut all[y * self.long()..][..self.long()], &self.map[y * self.wide..][..self.wide]);
            if row[0] == 0 {
                // The first bits say that it is there.
                row.fill(soft.of(of[self.wide - 1]) | 0x80 << 24);
                row.iter_mut().zip(of).for_each(|(to, l)| *to = soft.of(*l) | 0x80 << 24);
            }
        }
    }

    /// The parts of the picture where the light is not the same.
    fn changes(&self, new: &Light) -> impl Iterator<Item = Place> {
        const SIDE: usize = 32;
        let same_size = self.wide == new.wide && self.map.len() == new.map.len();
        let high = if same_size { new.map.len() / new.wide.max(1) } else { 0 };
        let tiles = (0..high).step_by(SIDE).flat_map(move |y| (0..new.wide).step_by(SIDE).map(move |x| (x, y)));
        let differs = move |&(x, y): &(usize, usize)| {
            let end = (x + SIDE).min(new.wide);
            (y..(y + SIDE).min(high))
                .map(|y| y * new.wide)
                .any(|at| self.map[at + x..at + end] != new.map[at + x..at + end])
        };
        let to = |v: usize| (v << new.halved) as i32;
        tiles.filter(differs).map(move |(x, y)| [to(x), to(y), to(x + SIDE), to(y + SIDE)])
    }
}

/// Add a part. Two parts become one when that is less work: a part more costs about as much as some pixels.
/// Parts can share pixels: each of them is painted from nothing.
pub fn join(parts: &mut Vec<Place>, mut place: Place) {
    const PART: i64 = 500;
    let size = |[left, top, right, end]: Place| (right - left) as i64 * (end - top) as i64;
    // Mostly it is in the last part, with the other shapes of the same person.
    if parts.last().is_some_and(|p| both(*p, place) == *p) {
        return;
    }
    if place[0] < place[2] && place[1] < place[3] {
        while let Some(n) = parts.iter().rposition(|p| size(both(*p, place)) <= size(*p) + size(place) + PART) {
            place = both(parts.swap_remove(n), place);
        }
        parts.push(place);
    }
}

/// The box around two places.
fn both(a: Place, b: Place) -> Place {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// The part that two places share.
fn common(a: Place, b: Place) -> Option<Place> {
    let [left, top, right, end] = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (left < right && top < end).then_some([left, top, right, end])
}

/// One colour, or a slow change from one to another between two heights or two sides.
#[derive(Clone, Copy)]
pub enum Paint {
    Flat(Rgb),
    Down(f32, Rgb, f32, Rgb),
    Across(f32, Rgb, f32, Rgb),
}

impl From<Rgb> for Paint {
    fn from(c: Rgb) -> Self {
        Paint::Flat(c)
    }
}

impl Paint {
    #[inline(always)]
    fn at(&self, x: f32, y: f32) -> Rgb {
        let (v, a, from, b, to) = match *self {
            Paint::Flat(c) => return c,
            Paint::Down(a, from, b, to) => (y, a, from, b, to),
            Paint::Across(a, from, b, to) => (x, a, from, b, to),
        };
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        let alpha = (from >> 24) as f32 * (1.0 - t) + (to >> 24) as f32 * t;
        mix(from, to, t) & 0xFFFFFF | (alpha as u32) << 24
    }
}

/// A colour in this light.
#[cfg(any(test, not(target_arch = "aarch64")))]
fn shade(c: Rgb, light: u32) -> Rgb {
    let ch = |s: u32| (((c >> s & 255) * (light >> s & 255)) >> 7).min(255) << s;
    c & 0xFF000000 | ch(16) | ch(8) | ch(0)
}

pub fn alpha(c: Rgb, a: f32) -> Rgb {
    c & 0xFFFFFF | ((a.clamp(0.0, 1.0) * 255.0) as u32) << 24
}

/// More light on a colour, and less.
pub fn hi(c: Rgb, t: f32) -> Rgb {
    mix(c, 0xFFFFEEDC, t)
}
pub fn lo(c: Rgb, t: f32) -> Rgb {
    mix(c, 0xFF10182A, t)
}

/// The colour of an account in the office: for shirts, interns and batteries.
pub fn tone(c: Rgb) -> Rgb {
    let [r, g, b] = [16, 8, 0].map(|s| c >> s & 255);
    let grey = (r * 77 + g * 150 + b * 29) >> 8;
    // Yellow keeps more of its colour: with less it is the wood of the floor.
    let yellow = r.min(g).saturating_sub(b) as f32 / 255.0;
    mix(mix(c, 0xFF000000 | (grey * 0x10101), 0.48 - 0.26 * yellow), 0xFF1E2430, 0.12)
}

/// Shapes with their own place, size and turn: to paint a person or a thing around (0, 0).
pub struct Pen<'a> {
    pub c: &'a mut Canvas,
    to: [f32; 6],
}

impl<'a> Pen<'a> {
    pub fn new(c: &'a mut Canvas, x: f32, y: f32) -> Self {
        Self { c, to: [1.0, 0.0, x, 0.0, 1.0, y] }
    }

    fn with(&mut self, [a, b, e, c, d, f]: [f32; 6]) -> Pen<'_> {
        let [p, q, x, r, s, y] = self.to;
        let to = [p * a + q * c, p * b + q * d, p * e + q * f + x, r * a + s * c, r * b + s * d, r * e + s * f + y];
        Pen { c: self.c, to }
    }

    pub fn scale(&mut self, x: f32, y: f32) -> Pen<'_> {
        self.with([x, 0.0, 0.0, 0.0, y, 0.0])
    }

    /// Turn around this place, clockwise for a positive angle.
    pub fn turn(&mut self, (x, y): (f32, f32), angle: f32) -> Pen<'_> {
        let (s, c) = angle.sin_cos();
        self.with([c, -s, x - c * x + s * y, s, c, y - s * x - c * y])
    }

    pub fn shift(&mut self, x: f32, y: f32) -> Pen<'_> {
        self.with([1.0, 0.0, x, 0.0, 1.0, y])
    }

    /// Longer by this factor, with `y` in its place.
    pub fn taller(mut self, y: f32, by: f32) -> Pen<'a> {
        let [_, q, x, _, s, down] = self.to;
        let to = y * (1.0 - by);
        self.to = [self.to[0], q * by, x + q * to, self.to[3], s * by, down + s * to];
        self
    }

    pub fn spot(&self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, e, c, d, f] = self.to;
        (a * x + b * y + e, c * x + d * y + f)
    }

    pub fn fill(&mut self, shape: Shape, paint: impl Into<Paint>) {
        let paint = match paint.into() {
            Paint::Flat(c) => Paint::Flat(c),
            Paint::Down(a, from, b, to) => Paint::Down(self.spot(0.0, a).1, from, self.spot(0.0, b).1, to),
            Paint::Across(a, from, b, to) => {
                let (l, r) = (self.spot(a, 0.0).0, self.spot(b, 0.0).0);
                if l < r { Paint::Across(l, from, r, to) } else { Paint::Across(r, to, l, from) }
            }
        };
        let to = self.to;
        let shape = shape.map(|x, y| (to[0] * x + to[1] * y + to[2], to[3] * x + to[4] * y + to[5]));
        self.c.fill(&shape, paint);
    }
}

/// A pixel that is covered. In whole numbers a part of the picture is exactly the same as all of it.
const FULL: i32 = 1 << 16;

/// The light that leaves four colours as they are.
const PLAIN: [u32; 4] = [0x8080_8080; 4];

/// Four pixels in one go: the colours `c` in their light over what is there. `more` says how much more of a
/// pixel is covered than of the one before, and `sum` is what was covered of the last one.
#[cfg(any(test, not(target_arch = "aarch64")))]
fn plain_four(under: [Rgb; 4], [c, light]: [[u32; 4]; 2], sum: &mut i32, more: [i32; 4]) -> [Rgb; 4] {
    std::array::from_fn(|n| {
        *sum += more[n];
        let cover = sum.unsigned_abs().min(FULL as u32);
        blend(under[n], shade(c[n], light[n]), ((c[n] >> 24) * cover + FULL as u32 / 2) >> 16)
    })
}

#[cfg(not(target_arch = "aarch64"))]
use plain_four as four;

/// The same in the instructions of an Apple chip. Most of the work of a picture is here.
#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn four(under: [Rgb; 4], [c, light]: [[u32; 4]; 2], sum: &mut i32, more: [i32; 4]) -> [Rgb; 4] {
    use std::arch::aarch64::*;
    // All of these are 16 bytes, and an Apple chip always has these instructions.
    unsafe {
        let (under, light) = (vld1q_u8(under.as_ptr().cast()), vld1q_u8(light.as_ptr().cast()));
        let (c, more, zero) = (vld1q_u32(c.as_ptr()), vld1q_s32(more.as_ptr()), vdupq_n_s32(0));
        let two = vaddq_s32(more, vextq_s32::<3>(zero, more));
        let all = vaddq_s32(vaddq_s32(two, vextq_s32::<2>(zero, two)), vdupq_n_s32(*sum));
        *sum = vgetq_lane_s32::<3>(all);
        let cover = vminq_u32(vreinterpretq_u32_s32(vabsq_s32(all)), vdupq_n_u32(FULL as u32));
        // From 0 to 256, two times in each pixel.
        let a = vrshrq_n_u32::<16>(vmulq_u32(vshrq_n_u32::<24>(c), cover));
        let a = vsraq_n_u32::<7>(a, a);
        let a = vsliq_n_u32::<16>(a, a);
        let c = vreinterpretq_u8_u32(c);
        let low = vqshrn_n_u16::<7>(vmull_u8(vget_low_u8(c), vget_low_u8(light)));
        let c = vqshrn_high_n_u16::<7>(low, vmull_high_u8(c, light));
        // `under * 256 + (c - under) * a` always fits, also when a step on the way does not.
        let (low, high) = (vget_low_u8(under), vget_high_u8(under));
        let a = [vzip1q_u32(a, a), vzip2q_u32(a, a)].map(|a| vreinterpretq_u16_u32(a));
        let low = vmlaq_u16(vshll_n_u8::<8>(low), vsubl_u8(vget_low_u8(c), low), a[0]);
        let high = vmlaq_u16(vshll_n_u8::<8>(high), vsubl_u8(vget_high_u8(c), high), a[1]);
        let out = vuzp2q_u8(vreinterpretq_u8_u16(low), vreinterpretq_u8_u16(high));
        let mut to = [0; 4];
        vst1q_u32(to.as_mut_ptr(), vorrq_u32(vreinterpretq_u32_u8(out), vdupq_n_u32(0xFF << 24)));
        to
    }
}

/// `c` over `under`, with `a` from 0 to 255. Two channels in one go.
pub fn blend(under: Rgb, c: Rgb, a: u32) -> Rgb {
    let a = a + (a >> 7);
    let of = |mask: u32| ((under & mask) * (256 - a) + (c & mask) * a) >> 8 & mask;
    0xFF000000 | of(0xFF00FF) | of(0x00FF00)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let ch = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    0xFF000000 | ch(16) | ch(8) | ch(0)
}

// ── Text ────────────────────────────────────────────────────────

/// Text in the letters that the font has: accents go, emoji go.
pub fn plain(s: &str) -> impl Iterator<Item = u8> + '_ {
    let two = |a, b| [Some(a), Some(b)];
    s.chars()
        .flat_map(move |c| {
            let one = match c {
                ' '..='~' => c as u8,
                'à'..='å' => b'a',
                'ç' => b'c',
                'Ç' => b'C',
                'Ñ' => b'N',
                'Ì'..='Ï' => b'I',
                'ý' | 'ÿ' => b'y',
                'Ý' => b'Y',
                'è'..='ë' => b'e',
                'ì'..='ï' => b'i',
                'ñ' => b'n',
                'ò'..='ö' | 'ø' => b'o',
                'ù'..='ü' => b'u',
                'À'..='Å' => b'A',
                'È'..='Ë' => b'E',
                'Ò'..='Ö' | 'Ø' => b'O',
                'Ù'..='Ü' => b'U',
                '‘' | '’' | '′' => b'\'',
                '“' | '”' => b'"',
                '–' | '—' | '−' | '‑' | '·' | '•' => b'-',
                '×' => b'x',
                '→' | '›' | '»' => b'>',
                '←' | '‹' | '«' => b'<',
                '…' => return two(b'.', b'.'),
                'ß' => return two(b's', b's'),
                'æ' => return two(b'a', b'e'),
                'œ' => return two(b'o', b'e'),
                '\u{a0}' | '\n' | '\t' => b' ',
                _ => return [None; 2],
            };
            [Some(one), None]
        })
        .flatten()
}

pub fn hash(s: &str) -> u64 {
    // FNV-1a, then a mix so that the high bits differ for similar ids too.
    let h = s.bytes().fold(0xcbf29ce484222325, |h: u64, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    (h ^ h >> 32).wrapping_mul(0x9E3779B97F4A7C15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_pixels_in_one_go_are_the_same_as_one_by_one() {
        let mut key = Key(7);
        let mut next = || {
            key.add(1, 2);
            key.0 as u32
        };
        for n in 0..200_000 {
            let mut any = || std::array::from_fn(|_| next());
            let (under, mut c, light, more): ([u32; 4], [u32; 4], [u32; 4], [u32; 4]) = (any(), any(), any(), any());
            if n % 2 == 0 {
                c = c.map(|c| c | 0xFF << 24);
            }
            // From nothing to more than a whole pixel, up and down.
            let more =
                more.map(|m| (m % (3 * FULL as u32)) as i32 >> (n % 17)).map(|m| if m % 2 == 0 { m } else { -m });
            let (mut a, mut b) = (more[0] / 2, more[0] / 2);
            assert_eq!(four(under, [c, light], &mut a, more), plain_four(under, [c, light], &mut b, more));
            assert_eq!(a, b);
        }
    }

    #[test]
    fn wrapped_text_stays_inside_its_width() {
        let title = "Fix the café menu: één list for all of the prices 🎈 with averyveryverylongwordthatneverfits";
        for width in [40, 94, 200] {
            let lines = Canvas::wrap(title, width, 2);
            assert!(lines.len() <= 2);
            assert!(lines.iter().all(|l| Canvas::text_w(l) <= width), "{lines:?}");
        }
        assert_eq!(Canvas::wrap("Short title", 94, 2), ["Short title"]);
        assert!(Canvas::wrap(title, 94, 2)[1].ends_with(".."));
        assert!(Canvas::wrap("", 94, 2).is_empty());
        assert!(Canvas::wrap("🎈🎈", 94, 2).is_empty());
        assert_eq!(Canvas::wrap("Größe → 3×4…", 94, 2), ["Grosse > 3x4.."]);
    }
}
