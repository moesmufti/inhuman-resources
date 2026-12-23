//! The time of the year. It decides what hangs on the wall, what falls past the windows, what stands in
//! the lounge (see `room`), and what the cat wears.

use crate::draw::{Rgb, WHITE};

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

type Art = &'static [&'static str];

const HEART: Art = &[".r.r.", "rrrrr", ".rrr.", "..r.."];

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
            Spring | Easter | KingsDay => &[0xFFF2B5C4, 0xFFF8DDE4],
            Autumn | Halloween => &[0xFFD9822B, 0xFFB5522A, 0xFFE0B040],
            Winter | Valentine | Sinterklaas | Christmas | NewYear => &[WHITE, 0xA0F2F0E6],
        }
    }

    /// What hangs on a wire along the wall, next to the lights of December.
    pub fn garland(self) -> &'static [Art] {
        match self {
            Valentine => &[HEART, &[".p.p.", "ppppp", ".ppp.", "..p.."]],
            Easter => &[
                &[".pp.", "pppp", "wwww", "pppp", ".pp."],
                &[".bb.", "bbbb", "wwww", "bbbb", ".bb."],
                &[".yy.", "yyyy", "wwww", "yyyy", ".yy."],
            ],
            KingsDay => &[&["ooooo", ".ooo.", "..o.."], &["rrrrr", ".www.", "..b.."]],
            Halloween => {
                &[&["..g..", ".ooo.", "okoko", "ooooo", ".ooo."], &[".www.", "wkwkw", "wwwww", "wwwww", "w.w.w"]]
            }
            _ => &[],
        }
    }

    /// What the cat has on its head.
    pub fn hat(self) -> Option<Art> {
        Some(match self {
            Winter => &["..w..", ".bbb.", "bbbbb", "wwwww"],
            Summer => &["..ttt..", "..rrr..", "ttttttt"],
            NewYear => &["..y..", "..v..", ".vyv.", "vyvyv"],
            Valentine => HEART,
            Easter => &["w..w", "p..p", "p..p", "w..w"],
            KingsDay => &["y.y.y", "yyyyy", "yryby"],
            Halloween => &["...v...", "..vvv..", "..ooo..", "vvvvvvv"],
            // A mitre.
            Sinterklaas => &["..r..", ".ryr.", "ryyyr", "rryrr", "yyyyy"],
            Christmas => &["..w..", "..r..", ".rrr.", "wwwww"],
            Spring | Autumn => return None,
        })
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
