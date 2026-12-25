//! A small charging dock for each account. The marks beside the batteries track time.

use crate::draw::{Canvas, Paint, Rgb, Shape, Slate, WHITE, alpha, hi, lo, tone};
use crate::feed::{Limit, Pace, Period};
use crate::office::Style;

pub const BASE: i32 = 22;
const SOFT: Rgb = 0xFFB9C0D4;
/// How wide a battery is.
pub const CELL: f32 = 6.8;

#[derive(Clone, Debug, PartialEq)]
pub struct Dock {
    pub x: i32,
    pub y: i32,
    pub first: usize,
    pub count: usize,
    pub style: Style,
}

fn height(period: Period) -> i32 {
    match period {
        Period::Session => 10,
        Period::Weekly | Period::Fable => 16,
        Period::Monthly => 18,
    }
}

/// One low sideboard below all docks of a row.
pub fn shelves(c: &mut Canvas, docks: &[Dock]) {
    for row in docks.chunk_by(|a, b| a.y == b.y) {
        let ends = row.iter().map(|d| (d.x, d.x + d.width()));
        let (x, end) = ends.fold((i32::MAX, 0), |(a, b), (from, to)| (a.min(from), b.max(to)));
        let (x, y, w) = (x as f32, (row[0].y + BASE) as f32, (end - x) as f32);
        c.haze((x + 1.0, y + 3.6, w - 2.0, 1.8), 0.9, 2.2, 0x80060A14);
        c.in_light(|c| {
            for foot in [x + 3.0, x + w - 5.0] {
                c.fill(&Shape::rect(foot, y + 2.6, 2.0, 2.6), 0xFF2E2320);
            }
            c.fill(&Shape::round(x, y, w, 3.4, 0.6), Paint::Down(y, 0xFF8A6248, y + 3.4, 0xFF4A352C));
            c.fill(&Shape::rect(x + 0.6, y, w - 1.2, 0.5), 0xFFB08A68);
        });
    }
}

/// The top and the end of the part with the charge, for a dock at `y`.
pub fn window(y: i32, period: Period) -> (f32, f32) {
    let end = (y + BASE) as f32 - 2.0;
    (end - height(period) as f32 + 1.6, end)
}

impl Dock {
    pub fn width(&self) -> i32 {
        self.count as i32 * self.step() + if self.style == Style::Pixel { 4 } else { 7 }
    }

    pub fn height(&self) -> i32 {
        Self::high(self.style)
    }

    pub fn high(style: Style) -> i32 {
        if style == Style::Pixel { 24 } else { 27 }
    }

    /// From one battery to the next.
    fn step(&self) -> i32 {
        if self.style == Style::Pixel { 10 } else { 11 }
    }

    /// Each battery, and its left edge.
    pub fn cells(&self) -> impl Iterator<Item = (usize, i32)> {
        (0..self.count).map(|i| (self.first + i, self.x + 2 + i as i32 * self.step()))
    }

    /// One battery for each limit, on a plate in the colour of the account: you also know an empty one.
    pub fn paint(&self, c: &mut Canvas, limits: &[(Limit, Rgb)]) {
        let (y, w) = ((self.y + BASE) as f32, self.width() as f32);
        let colour = tone(limits[self.first].1);
        let plate = Shape::round(self.x as f32 + 1.6, y - 1.1, w - 5.2, 1.4, 0.5);
        c.fill(&plate, Paint::Down(y - 1.1, hi(colour, 0.12), y + 0.3, lo(colour, 0.2)));
        for (i, x) in self.cells() {
            let limit = &limits[i].0;
            let (h, x) = (height(limit.period) as f32, x as f32 + 0.9);
            let (y, wide) = (y - 1.1, CELL);
            let top = y - h - 1.0;
            let metal = if limit.period == Period::Fable { 0xFFBF9F63 } else { 0xFF8795A1 };
            let round = |from: Rgb| Paint::Across(x, hi(from, 0.22), x + wide, lo(from, 0.45));
            c.fill(&Shape::round(x + wide / 2.0 - 1.3, top - 1.5, 2.6, 2.0, 0.4), round(metal));
            c.fill(&Shape::round(x, top, wide, h + 1.0, 0.8), round(metal));
            // The window with the charge, from edge to edge.
            let (from, end) = window(self.y, limit.period);
            c.fill(&Shape::rect(x + 0.5, from, wide - 1.0, end - from), 0xFF18212B);
            let left = f32::from(limit.left()) / 100.0;
            if left > 0.0 {
                let deep = (left * (end - from)).max(1.0);
                c.shine((x + wide / 2.0, end - deep / 2.0), (8.0, deep / 2.0 + 5.0), colour, 0.12);
                c.fill(
                    &Shape::rect(x + 0.5, end - deep, wide - 1.0, deep),
                    Paint::Across(x, hi(colour, 0.16), x + wide, lo(colour, 0.26)),
                );
            }
            c.fill(&Shape::rect(x + 1.2, from, 0.7, end - from), alpha(0xFFE8F0F2, 0.20));
        }
    }

    /// The target moves with the clock even if the account is idle: a notch on the edge of the battery.
    pub fn marks(&self, c: &mut Canvas, limits: &[(Limit, Rgb)], unix: i64) {
        for (i, x) in self.cells() {
            let limit = &limits[i].0;
            let Some((target, pace)) = limit.pace(unix) else { continue };
            let (from, end) = window(self.y, limit.period);
            let tint = if pace == Pace::Fast { 0xFFC27468 } else { 0xFFC4CAC8 };
            let (x, y) = (x as f32 + 0.9 + CELL, end - f32::from(target) / 100.0 * (end - from));
            c.fill(&Shape::poly(&[(x - 1.5, y), (x + 0.9, y - 1.3), (x + 0.9, y + 1.3)]), tint);
        }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if !(self.x..self.x + self.width()).contains(&x) || !(self.y..self.y + self.height()).contains(&y) {
            return None;
        }
        Some(((x - self.x - 2).max(0) / self.step()).min(self.count as i32 - 1) as usize)
    }

    /// One card per account. The row under the pointer follows the order of the batteries.
    pub fn card<S: Slate>(&self, c: &mut S, limits: &[(Limit, Rgb)], name: &str, selected: usize, unix: i64) {
        let most = c.units().0;
        let entries = &limits[self.first..self.first + self.count];
        let colour = entries[0].1;
        let has_reset = entries.iter().any(|(l, _)| l.reset.is_some());
        let has_pace = entries.iter().any(|(l, _)| l.pace(unix).is_some());
        let wide = has_pace && most >= 232;
        let w = if wide {
            226
        } else if has_pace {
            190
        } else if has_reset {
            154
        } else {
            94
        };
        let w = w.max((S::text_w(name) + 24).min(most - 6));
        let h = 30 + self.count as i32 * 12;
        let x = (self.x + self.width() / 2 - w / 2).clamp(2, most - w - 2);
        let y = if self.y > h + 5 { self.y - h - 4 } else { self.y + self.height() + 3 };
        c.panel(x, y, w, h);
        c.swatch(x + 6, y + 5, colour);
        c.text(&S::cut(name, w - 24, false), x + 16, y + 5, WHITE);
        let right = x + w - 6;
        let pace = if wide { x + 123 } else { x + 82 };
        let right_text = |c: &mut S, text: &str, edge, y, colour| c.text(text, edge - S::text_w(text), y, colour);
        c.text("Limit", x + 6, y + 17, SOFT);
        right_text(c, "Left", x + 72, y + 17, SOFT);
        if wide {
            right_text(c, "Target", x + 114, y + 17, SOFT);
        }
        if has_pace {
            c.text("Pace", pace, y + 17, SOFT);
        }
        if has_reset {
            right_text(c, "Resets", right, y + 17, SOFT);
        }
        for (i, (limit, _)) in entries.iter().enumerate() {
            let row = y + 29 + i as i32 * 12;
            if i == selected {
                c.row(x, row, w, colour);
            }
            let label = match limit.period {
                Period::Session => "5 hours",
                Period::Weekly => "Weekly",
                Period::Fable => "Fable",
                Period::Monthly => "Monthly",
            };
            c.text(label, x + 6, row, WHITE);
            right_text(c, &format!("{}%", limit.left()), x + 72, row, WHITE);
            if let Some((target, status)) = limit.pace(unix) {
                if wide {
                    right_text(c, &format!("{target}%"), x + 114, row, SOFT);
                }
                let (label, tint) = match status {
                    Pace::Fast => ("Fast", 0xFFF0B584),
                    Pace::Even => ("Even", SOFT),
                    Pace::Slow => ("Slow", 0xFF99D1BC),
                };
                c.text(label, pace, row, tint);
            }
            if let Some(at) = limit.reset {
                let local = crate::local(at);
                let (_, m, d) = crate::season::date(local.div_euclid(86400));
                let time = format!("{d:02}/{m:02} {:02}:{:02}", local / 3600 % 24, local / 60 % 60);
                right_text(c, &time, right, row, SOFT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::INK;

    #[test]
    fn the_mark_moves_with_time_and_disappears_at_reset() {
        let dock = Dock { x: 0, y: 0, first: 0, count: 1, style: Style::Studio };
        let limit = Limit {
            account: "test".into(),
            period: Period::Weekly,
            used: 50.0,
            reset: Some(604800),
            minutes: Some(10080),
        };
        let limits = [(limit, WHITE)];
        let marks = |now| {
            let mut c = Canvas::new(dock.width(), dock.height());
            dock.marks(&mut c, &limits, now);
            c.px.chunks_exact(c.w as usize).position(|row| row.iter().any(|&p| p != INK))
        };
        assert_eq!(marks(0), Some(4));
        assert_eq!(marks(302400), Some(11));
        assert_eq!(marks(604800), None);
    }

    #[test]
    fn all_periods_fit_the_dock_and_the_smallest_office() {
        let dock = Dock { x: 30, y: 115, first: 0, count: 4, style: Style::Studio };
        let limits = [Period::Session, Period::Weekly, Period::Fable, Period::Monthly].map(|period| {
            (Limit { account: "test".into(), period, used: 0.0, reset: Some(604800), minutes: Some(10080) }, WHITE)
        });
        let mut c = Canvas::new(198, 146);
        dock.paint(&mut c, &limits);
        dock.marks(&mut c, &limits, 0);
        for (i, x) in dock.cells() {
            assert_eq!(dock.hit(x, dock.y + 15), Some(i));
        }
        assert_eq!(dock.hit(dock.x + dock.width(), dock.y), None);
        dock.card(&mut c, &limits, "a very long account name on a linked machine", 3, 0);
        for row in c.px.chunks_exact(c.w as usize) {
            assert_eq!((row[0], row[row.len() - 1]), (INK, INK));
        }
    }
}
