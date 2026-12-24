//! The time of the year. It decides what hangs along the windows, what falls past the windows, what stands in
//! the lounge (see `room`), and what the cat wears.

use crate::draw::{Paint, Pen, Rgb, Shape, WHITE, hi, lo};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Season {
    Winter,
    Spring,
    Summer,
    Autumn,
    NewYear,
    Valentine,
    Easter,
    KingsDay,
    Halloween,
    Sinterklaas,
    Christmas,
}

use Season::*;

const RED: Rgb = 0xFFB4483C;
const ORANGE: Rgb = 0xFFD07A38;
const GOLD: Rgb = 0xFFD2A855;
const PAPER: Rgb = 0xFFE9E4D8;

/// Its top is at 0, and it is 5 wide.
fn heart(p: &mut Pen, c: Rgb) {
    let half = [(0.0, 0.9), (1.2, 0.0), (2.5, 0.9), (2.0, 2.6), (0.0, 4.6)];
    let mut all = half.to_vec();
    all.extend(half[1..4].iter().rev().map(|(x, y)| (-x, *y)));
    p.fill(Shape::blob(&all), Paint::Down(0.0, hi(c, 0.12), 4.6, lo(c, 0.2)));
}

impl Season {
    /// For a local time in Unix seconds. A feast goes before the season that it is in.
    pub fn at(local: i64) -> Self {
        let today = local.div_euclid(86400);
        let (year, month, day) = date(today);
        let saturday = today.rem_euclid(7) == 2;
        let sunday = today.rem_euclid(7) == 3;
        match (month, day) {
            (12, 31) | (1, 1) => NewYear,
            (12, 5) => Sinterklaas,
            (12, _) => Christmas,
            (2, 14) => Valentine,
            // It is one day earlier when the 27th is a Sunday.
            (4, 27) if !sunday => KingsDay,
            (4, 26) if saturday => KingsDay,
            // From Palm Sunday to Easter Monday.
            (3 | 4, _) if (-7..=1).contains(&((month - 3) * 31 + day - easter(year))) => Easter,
            (10, 24..) => Halloween,
            (1 | 2, _) => Winter,
            (3..=5, _) => Spring,
            (6..=8, _) => Summer,
            _ => Autumn,
        }
    }

    pub fn snows(self) -> bool {
        self == Winter || self == Valentine || self.lights()
    }

    /// The tree and the small lights of December.
    pub fn lights(self) -> bool {
        matches!(self, Sinterklaas | Christmas | NewYear)
    }

    /// The colours of what falls past the windows: snow, blossom or leaves.
    pub fn falls(self) -> &'static [Rgb] {
        match self {
            Summer => &[],
            Spring | Easter | KingsDay => &[0xFFE0B2BC, 0xFFEBD8DA],
            Autumn | Halloween => &[0xFFC27F3E, 0xFFA45B3A, 0xFFC9A352],
            Winter | Valentine | Sinterklaas | Christmas | NewYear => &[WHITE, 0xA0F2F0E6],
        }
    }

    /// Does something hang on a wire along the windows, next to the lights of December?
    pub fn hangs(self) -> bool {
        matches!(self, Valentine | Easter | KingsDay | Halloween)
    }

    /// Thing number `n` on that wire. It hangs from (0, 0).
    pub fn garland(self, p: &mut Pen, n: usize) {
        match self {
            Valentine => heart(&mut p.scale(1.2, 1.2), [RED, 0xFFC98A86][n % 2]),
            Easter => {
                let c = [0xFFB9A3BC, 0xFF93AFBE, 0xFFD3BC82][n % 3];
                let egg = [(0.0, 0.0), (1.9, 2.0), (2.4, 4.4), (0.0, 6.4), (-2.4, 4.4), (-1.9, 2.0)];
                p.fill(Shape::blob(&egg), Paint::Across(-2.4, hi(c, 0.2), 2.4, lo(c, 0.24)));
                p.fill(Shape::curve(&[(-2.1, 3.6), (0.0, 4.3), (2.1, 3.6)], 0.7), PAPER);
            }
            KingsDay => {
                let flag = |y: f32| [(-3.6 + y * 0.5, y), (3.6 - y * 0.5, y)];
                if n.is_multiple_of(2) {
                    p.fill(
                        Shape::poly(&[(-3.6, 0.0), (3.6, 0.0), (0.0, 7.2)]),
                        Paint::Down(0.0, ORANGE, 7.0, lo(ORANGE, 0.2)),
                    );
                } else {
                    for (from, to, c) in [(0.0, 2.0, RED), (2.0, 4.0, PAPER), (4.0, 7.2, 0xFF41597E)] {
                        let ([a, b], [d, e]) = (flag(from), flag(to));
                        p.fill(Shape::poly(&[a, b, e, d]), c);
                    }
                }
            }
            Halloween if n.is_multiple_of(2) => {
                p.fill(Shape::line(&[(0.0, 0.0), (0.4, 1.6)], 0.8), 0xFF5F6B4C);
                for (x, dark) in [(-1.7, 0.05), (1.7, 0.25), (0.0, 0.0)] {
                    p.fill(Shape::disc(x, 3.8, 1.9, 2.4), lo(ORANGE, dark));
                }
                for x in [-1.3, 1.3] {
                    p.fill(Shape::poly(&[(x - 0.7, 3.6), (x + 0.7, 3.6), (x, 2.5)]), 0xFF3A2418);
                }
                p.fill(Shape::poly(&[(-1.9, 4.5), (1.9, 4.5), (0.0, 5.5)]), 0xFF3A2418);
            }
            Halloween => {
                // A bat of black paper.
                let half =
                    [(0.0, 1.6), (0.7, 0.8), (1.0, 1.8), (3.2, 0.9), (5.0, 2.6), (3.6, 2.8), (2.6, 4.0), (1.4, 3.3)];
                let mut all = half.to_vec();
                all.push((0.0, 5.0));
                all.extend(half[1..].iter().rev().map(|(x, y)| (-x, *y)));
                p.fill(Shape::poly(&all), 0xFF1D2028);
            }
            _ => {}
        }
    }

    /// What the cat has on its head: the middle of its lower edge is on (0, 0).
    pub fn hat(self, p: &mut Pen) {
        match self {
            Winter => {
                let wool = 0xFF5E7F96;
                p.fill(Shape::disc(0.0, -3.4, 1.0, 1.0), PAPER);
                p.fill(
                    Shape::corners(-2.5, -3.0, 5.0, 3.0, [2.3, 2.3, 0.0, 0.0]),
                    Paint::Across(-2.5, hi(wool, 0.15), 2.5, lo(wool, 0.2)),
                );
                p.fill(Shape::round(-2.8, -0.9, 5.6, 1.3, 0.5), PAPER);
            }
            Summer => {
                let straw = 0xFFD9C08C;
                p.fill(Shape::corners(-2.1, -2.8, 4.2, 2.8, [1.4, 1.4, 0.0, 0.0]), straw);
                p.fill(Shape::rect(-2.1, -1.1, 4.2, 0.8), RED);
                p.fill(Shape::disc(0.0, 0.0, 4.4, 0.9), Paint::Down(-0.8, hi(straw, 0.2), 0.8, lo(straw, 0.2)));
            }
            NewYear => {
                p.fill(
                    Shape::poly(&[(-2.2, 0.2), (0.0, -5.6), (2.2, 0.2)]),
                    Paint::Across(-2.0, 0xFF5D7FA0, 2.0, 0xFF34506C),
                );
                p.fill(
                    Shape::line(&[(-1.6, -1.2), (1.0, -2.4)], 0.6).and(Shape::line(&[(-0.8, -3.2), (0.4, -3.9)], 0.6)),
                    GOLD,
                );
                p.fill(Shape::disc(0.0, -5.7, 0.8, 0.8), GOLD);
            }
            // A bow below its chin.
            Valentine => {
                for m in [-1.0, 1.0] {
                    p.scale(m, 1.0).fill(Shape::blob(&[(0.0, 5.0), (2.6, 3.7), (3.0, 5.2), (2.4, 6.5)]), lo(RED, 0.1));
                }
                p.fill(Shape::disc(0.0, 5.1, 0.8, 0.8), RED);
            }
            Easter => {
                for x in [-1.2, 1.2] {
                    let p = &mut p.turn((x, 0.0), x * 0.12);
                    p.fill(Shape::disc(x, -2.6, 0.95, 3.0), PAPER);
                    p.fill(Shape::disc(x, -2.4, 0.45, 2.2), 0xFFD0A09A);
                }
            }
            KingsDay => {
                let crown =
                    [(-2.4, 0.2), (-2.8, -3.0), (-1.3, -1.6), (0.0, -3.6), (1.3, -1.6), (2.8, -3.0), (2.4, 0.2)];
                p.fill(Shape::poly(&crown), Paint::Down(-3.6, hi(GOLD, 0.25), 0.2, lo(GOLD, 0.1)));
                p.fill(Shape::rect(-2.4, -0.7, 4.8, 0.9), ORANGE);
            }
            Halloween => {
                let felt = 0xFF5C5270;
                p.fill(
                    Shape::poly(&[(-2.1, 0.0), (-0.3, -4.2), (1.5, -5.8), (0.9, -4.0), (2.1, 0.0)]),
                    Paint::Across(-2.0, hi(felt, 0.12), 2.0, felt),
                );
                p.fill(Shape::poly(&[(-2.0, -0.2), (-1.7, -1.1), (1.8, -1.1), (2.0, -0.2)]), ORANGE);
                p.fill(Shape::disc(0.0, 0.0, 4.2, 0.8), hi(felt, 0.06));
            }
            // A mitre.
            Sinterklaas => {
                p.fill(
                    Shape::poly(&[(-2.2, 0.2), (-2.6, -2.8), (0.0, -6.0), (2.6, -2.8), (2.2, 0.2)]),
                    Paint::Across(-2.4, hi(RED, 0.1), 2.4, lo(RED, 0.2)),
                );
                p.fill(
                    Shape::line(&[(0.0, -4.8), (0.0, -0.4)], 0.7).and(Shape::line(&[(-1.4, -2.8), (1.4, -2.8)], 0.7)),
                    GOLD,
                );
                p.fill(Shape::rect(-2.2, -0.5, 4.4, 0.8), GOLD);
            }
            Christmas => {
                let cap = [(-2.3, 0.0), (-1.6, -2.8), (0.6, -4.2), (3.4, -2.6), (2.6, -2.0), (2.3, 0.0)];
                p.fill(Shape::poly(&cap), Paint::Across(-2.3, hi(RED, 0.1), 3.0, lo(RED, 0.22)));
                p.fill(Shape::disc(3.4, -2.0, 0.9, 0.9), PAPER);
                p.fill(Shape::round(-2.9, -0.8, 5.8, 1.3, 0.6), PAPER);
            }
            Spring | Autumn => {}
        }
    }
}

/// On Friday there are drinks from four o'clock. For a local time in Unix seconds.
pub fn drinks(local: i64) -> bool {
    local.div_euclid(86400).rem_euclid(7) == 1 && local.rem_euclid(86400) >= 16 * 3600
}

/// Year, month and day for a count of days since 1970.
pub fn date(days: i64) -> (i64, i64, i64) {
    // Years start in March here, so that the leap day is the last one.
    let days = days + 719468;
    let (era, d) = (days.div_euclid(146097), days.rem_euclid(146097));
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let d = d - (365 * y + y / 4 - y / 100);
    let m = (5 * d + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (era * 400 + y + (month < 3) as i64, month, d - (153 * m + 2) / 5 + 1)
}

/// The date of Easter, in days of March: 32 is the first of April.
fn easter(year: i64) -> i64 {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    h + l - 7 * ((a + 11 * h + 22 * l) / 451) + 22
}

/// The count of days since 1970 for a date such as 2027-03-28.
pub fn day(text: &str) -> Option<i64> {
    let parts: Vec<i64> = text.split('-').map(str::parse).collect::<Result<_, _>>().ok()?;
    (0..50_000).find(|d| <[i64; 3]>::from(date(*d)) == parts[..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_feast_is_on_its_day() {
        let on = |text: &str| Season::at(day(text).expect(text) * 86400 + 43200);
        for (text, season) in [
            ("2026-11-30", Autumn),
            ("2026-12-01", Christmas),
            ("2026-12-04", Christmas),
            ("2026-12-05", Sinterklaas),
            ("2026-12-06", Christmas),
            ("2026-12-30", Christmas),
            ("2026-12-31", NewYear),
            ("2027-01-01", NewYear),
            ("2027-01-02", Winter),
            ("2027-02-14", Valentine),
            ("2028-02-29", Winter),
            ("2028-03-01", Spring),
            // Easter is on 28 March 2027, 16 April 2028 and 25 April 2038.
            ("2027-03-20", Spring),
            ("2027-03-21", Easter),
            ("2027-03-29", Easter),
            ("2027-03-30", Spring),
            ("2028-04-16", Easter),
            ("2028-04-18", Spring),
            ("2038-04-26", Easter),
            // 27 April 2031 is a Sunday.
            ("2027-04-27", KingsDay),
            ("2031-04-26", KingsDay),
            ("2031-04-27", Spring),
            ("2027-06-01", Summer),
            ("2027-09-01", Autumn),
            ("2027-10-23", Autumn),
            ("2027-10-24", Halloween),
            ("2027-10-31", Halloween),
            ("2027-11-01", Autumn),
        ] {
            assert_eq!(on(text), season, "{text}");
        }
        assert_eq!(day("2027-02-30"), None);
    }

    #[test]
    fn the_drinks_are_on_friday_from_four() {
        let at = |text: &str, hour: i64| drinks(day(text).unwrap() * 86400 + hour * 3600);
        // 11 June 2027 is a Friday.
        assert!(at("2027-06-11", 16) && at("2027-06-11", 23));
        assert!(!at("2027-06-11", 15) && !at("2027-06-10", 17) && !at("2027-06-12", 0));
    }
}
