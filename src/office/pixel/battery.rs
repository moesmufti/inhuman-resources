//! The charging docks. Their places and their cards are those of `crate::battery`.

use super::draw::Canvas;
use crate::battery::Dock;
use crate::draw::{INK, Rgb, WHITE, mix};
use crate::feed::{Limit, Pace, Period};

const BASE: i32 = 19;

fn height(period: Period) -> i32 {
    match period {
        Period::Session => 8,
        Period::Weekly | Period::Fable => 12,
        Period::Monthly => 14,
    }
}

pub fn paint(dock: &Dock, c: &mut Canvas, limits: &[(Limit, Rgb)]) {
    let (x, y, w) = (dock.x, dock.y + BASE, dock.width());
    let colour = limits[dock.first].1;
    c.pill(x, y, w, 5, INK);
    c.rect(x + 1, y + 1, w - 2, 1, 0xFF81889F);
    c.rect(x + 1, y + 2, w - 2, 2, 0xFF414860);
    c.rect(x + 3, y + 2, w - 6, 1, colour);
    for (i, x) in dock.cells() {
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
pub fn marks(dock: &Dock, c: &mut Canvas, limits: &[(Limit, Rgb)], unix: i64) {
    for (i, x) in dock.cells() {
        let limit = &limits[i].0;
        let Some((target, pace)) = limit.pace(unix) else { continue };
        let y = dock.y + BASE - 1 - (i32::from(target) * height(limit.period) + 50) / 100;
        c.rect(x + 7, y - 1, 2, 3, INK);
        let tint = if pace == Pace::Fast { 0xFFEEA469 } else { 0xFFD8D5BD };
        c.rect(x + 6, y, 3, 1, tint);
    }
}
