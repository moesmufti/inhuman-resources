//! A small charging dock for each account. The marks beside the batteries track time.

use crate::draw::{Canvas, INK, Rgb, WHITE, cut, mix, text_w};
use crate::feed::{Limit, Pace, Period};

const STEP: i32 = 10;
pub const HEIGHT: i32 = 24;
const BASE: i32 = HEIGHT - 5;
const SOFT: Rgb = 0xFFB9C0D4;

#[derive(Clone, Debug, PartialEq)]
pub struct Dock {
    pub x: i32,
    pub y: i32,
    pub first: usize,
    pub count: usize,
}

fn height(period: Period) -> i32 {
    match period {
        Period::Session => 8,
        Period::Weekly | Period::Fable => 12,
        Period::Monthly => 14,
    }
}

impl Dock {
    pub fn width(&self) -> i32 {
        self.count as i32 * STEP + 4
    }

    fn cells(&self) -> impl Iterator<Item = (usize, i32)> {
        (0..self.count).map(|i| (self.first + i, self.x + 2 + i as i32 * STEP))
    }

    pub fn paint(&self, c: &mut Canvas, limits: &[(Limit, Rgb)]) {
        let (x, y, w) = (self.x, self.y + BASE, self.width());
        let colour = limits[self.first].1;
        c.pill(x, y, w, 5, INK);
        c.rect(x + 1, y + 1, w - 2, 1, 0xFF81889F);
        c.rect(x + 1, y + 2, w - 2, 2, 0xFF414860);
        c.rect(x + 3, y + 2, w - 6, 1, colour);
        for (i, x) in self.cells() {
            let (limit, _) = &limits[i];
            let h = height(limit.period);
            let top = y - h - 1;
            c.rect(x + 2, top - 4, 4, 3, INK);
            c.rect(x + 3, top - 3, 2, 1, 0xFFBBBFD0);
            c.pill(x, top - 2, 8, h + 4, INK);
            c.rect(x + 1, top - 1, 6, h + 2, 0xFF788097);
            c.rect(x + 2, top, 4, h, 0xFF303449);
            let left = i32::from(limit.left());
            let depth = ((left * h + 50) / 100).max(i32::from(left > 0));
            if depth > 0 {
                c.rect(x + 2, top + h - depth, 4, depth, mix(colour, WHITE, 0.18));
                c.rect(x + 2, top + h - depth, 4, 1, mix(colour, WHITE, 0.42));
            }
            if limit.period == Period::Fable {
                c.rect(x + 1, top - 1, 6, 1, 0xFFDBAC60);
                c.rect(x + 2, top - 3, 4, 1, 0xFFDBAC60);
            }
        }
    }

    /// The target moves with the clock even if the account is idle.
    pub fn marks(&self, c: &mut Canvas, limits: &[(Limit, Rgb)], unix: i64) {
        for (i, x) in self.cells() {
            let limit = &limits[i].0;
            let Some((target, pace)) = limit.pace(unix) else { continue };
            let y = self.y + BASE - 1 - (i32::from(target) * height(limit.period) + 50) / 100;
            c.rect(x + 7, y - 1, 2, 3, INK);
            let tint = if pace == Pace::Fast { 0xFFEEA469 } else { 0xFFD8D5BD };
            c.rect(x + 6, y, 3, 1, tint);
        }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if !(self.x..self.x + self.width()).contains(&x) || !(self.y..self.y + HEIGHT).contains(&y) {
            return None;
        }
        Some(((x - self.x - 2).max(0) / STEP).min(self.count as i32 - 1) as usize)
    }

    /// One card per account. The row under the pointer follows the order of the batteries.
    pub fn card(&self, c: &mut Canvas, limits: &[(Limit, Rgb)], name: &str, selected: usize, unix: i64) {
        let entries = &limits[self.first..self.first + self.count];
        let colour = entries[0].1;
        let has_reset = entries.iter().any(|(l, _)| l.reset.is_some());
        let has_pace = entries.iter().any(|(l, _)| l.pace(unix).is_some());
        let wide = has_pace && c.w >= 232;
        let w = if wide {
            226
        } else if has_pace {
            190
        } else if has_reset {
            154
        } else {
            94
        };
        let w = w.max((text_w(name) + 24).min(c.w - 6));
        let h = 30 + self.count as i32 * 12;
        let x = (self.x + self.width() / 2 - w / 2).clamp(2, c.w - w - 2);
        let y = if self.y > h + 5 { self.y - h - 4 } else { self.y + HEIGHT + 3 };
        c.pill(x + 1, y + 2, w, h, 0x60000000);
        c.pill(x - 1, y - 1, w + 2, h + 2, INK);
        c.pill(x, y, w, h, 0xFF262B42);
        c.pill(x + 6, y + 5, 7, 7, colour);
        c.text(&cut(name, w - 24, false), x + 17, y + 5, WHITE);
        let right = x + w - 6;
        let pace = if wide { x + 123 } else { x + 82 };
        let right_text = |c: &mut Canvas, text: &str, edge, y, colour| c.text(text, edge - text_w(text), y, colour);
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
                c.rect(x + 3, row - 2, w - 6, 11, 0xFF373F5A);
                c.rect(x + 2, row - 2, 2, 11, colour);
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

    #[test]
    fn the_mark_moves_with_time_and_disappears_at_reset() {
        let dock = Dock { x: 0, y: 0, first: 0, count: 1 };
        let limit = Limit {
            account: "test".into(),
            period: Period::Weekly,
            used: 50.0,
            reset: Some(604800),
            minutes: Some(10080),
        };
        let limits = [(limit, WHITE)];
        let marks = |now| {
            let mut c = Canvas::new(dock.width(), HEIGHT);
            dock.marks(&mut c, &limits, now);
            c.px.chunks_exact(c.w as usize).position(|row| row.iter().any(|&p| p != INK))
        };
        assert_eq!(marks(0), Some(6));
        assert_eq!(marks(302400), Some(12));
        assert_eq!(marks(604800), None);
    }

    #[test]
    fn all_periods_fit_the_dock_and_the_smallest_office() {
        let dock = Dock { x: 2, y: 115, first: 0, count: 4 };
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
