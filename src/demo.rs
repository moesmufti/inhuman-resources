//! A made-up working day, to see every situation without T3 Code.

use crate::feed::Period::{Fable, Session, Weekly};
use crate::feed::{Account, Act, Intern, Kind, Limit, Line, Machine, Person, Snapshot, State};
use crate::tokens::Tokens;

const ACCOUNTS: [(&str, u32); 4] =
    [("Claude Home", 0xFF2563EB), ("Claude Work", 0xFFE03B3B), ("Codex", 0xFF16A34A), ("Grok", 0xFFF59E0B)];

/// The state at `t` seconds after the start.
pub fn at(t: f32, unix: i64) -> Snapshot {
    let intern = |n: &str, title: &str, account: usize, act, from: f32, to: f32, ok: bool| {
        let t = t % 60.0;
        (from..to + 5.0).contains(&t).then(|| Intern {
            id: format!("{n}-{title}"),
            boss: None,
            title: title.into(),
            account: account.to_string(),
            act,
            needs_you: false,
            since: unix - 60 * (title.len() as i64 % 9),
            ended: (t >= to).then_some(ok),
        })
    };
    let person = |id: &str, title: &str, account: usize, state, interns: Vec<Option<Intern>>| Person {
        id: id.into(),
        title: title.into(),
        account: account.to_string(),
        state,
        since: unix - 240,
        machine: match id {
            "gus" | "flo" | "ed" | "kim" => "mini".into(),
            "di" | "lou" | "jo" => "server".into(),
            _ => String::new(), // This Mac.
        },
        interns: interns.into_iter().flatten().collect(),
    };
    use Act::*;
    use State::*;
    let mut helper = intern("b", "Read the old tests", 3, Files, 3.0, 40.0, true);
    if let Some(h) = &mut helper {
        h.boss = Some("b-Review the diff".into());
    }
    let crowd = (0..45).map(|i| {
        intern(
            "f",
            &format!("Check page {i}"),
            i % 4,
            [Edit, Web, Think][i % 3],
            if i < 12 { i as f32 * 0.3 } else { 18.0 },
            if i < 12 { 45.0 + i as f32 } else { 40.0 },
            i != 4,
        )
    });
    let late = if t % 60.0 > 30.0 { Done { unread: true } } else { Working(Write) };
    // One that does a bit of everything.
    let any = [Edit, Shell, Files, Tool, Clean][(t / 6.0) as usize % 5];
    let reset = |hours: i64| unix / 3600 * 3600 + hours * 3600;
    let wake = crate::local(reset(1));
    // One of them waits for you too long after 15 seconds, and a routine starts each minute.
    let mut cy = person("cy", "Stock report", 2, NeedsYou, vec![]);
    cy.since = unix - 585 - t as i64;
    // One that nobody uses. After 20 seconds it is silent, and after 40 its link ends.
    let old = [Line::Open, Line::Quiet(unix - 7500), Line::Cut][(t % 60.0 / 20.0) as usize % 3];
    let machine = |id: &str, name: &str, kind, line| Machine { id: id.into(), name: name.into(), kind, line };
    Snapshot {
        people: vec![
            person("ann", "Login page: fix the redirect after a timeout", 0, Working(any), vec![]),
            person(
                "bo",
                "Invoice export to the new bookkeeping system",
                1,
                Working(Meet),
                vec![
                    intern("b", "Review the diff", 2, Files, 1.0, 50.0, true),
                    intern("b", "Write the tests", 0, Edit, 2.0, 12.0, true),
                    intern("b", "Try the old version", 1, Think, 2.5, 16.0, false),
                    helper,
                ],
            ),
            cy,
            person(
                "di",
                "Why is the nightly backup slow?",
                3,
                Working(Think),
                vec![intern("d", "Read the logs", 3, Files, 4.0, 33.0, true)],
            ),
            person("gus", "Upgrade the database driver", 2, Working(Web), vec![]),
            person("flo", "Holiday planner", 1, late, vec![]),
            person("ed", "Check all pages of the website", 0, Working(Meet), crowd.collect()),
            person("lou", "Move the photos to the new disk", 3, Working(Wait), vec![]),
            person("hal", "Label printer", 0, Done { unread: true }, vec![]),
            person("ivy", "Weekly report", 1, Done { unread: false }, vec![]),
            person("jo", "Import of the price list", 3, Failed, vec![]),
            person(
                "kim",
                "Translate the manual",
                2,
                Napping(format!("{:02}:{:02}", wake / 3600 % 24, wake / 60 % 60)),
                vec![],
            ),
        ],
        accounts: ACCOUNTS
            .iter()
            .enumerate()
            .map(|(i, (name, colour))| Account { id: i.to_string(), name: name.to_string(), colour: *colour })
            .collect(),
        limits: [
            (0, Session, 82, 2),
            (0, Weekly, 61, 72),
            (0, Fable, 34, 72),
            (1, Session, 45, 3),
            (1, Weekly, 38, 48),
            (1, Fable, 0, 48),
            (2, Session, 0, 1),
            (2, Weekly, 53, 96),
        ]
        .into_iter()
        .map(|(id, period, left, hours)| Limit {
            account: id.to_string(),
            period,
            used: f64::from(100 - left),
            reset: Some(reset(hours)),
            minutes: Some(if period == Session { 300 } else { 10080 }),
        })
        .collect(),
        tokens: Some(Tokens {
            day: 1_284_000_000 + t as u64 * 2_000_000,
            all: 48_600_000_000,
            since: unix - 200 * 86400,
        }),
        machines: vec![
            machine("", "MacBook", Kind::Laptop, Line::Open),
            machine("mini", "Mac mini", Kind::Small, Line::Open),
            machine("old", "Old MacBook", Kind::Laptop, old),
            machine("server", "Server", Kind::Tower, Line::Open),
        ],
        links: vec![["mini".into(), "old".into()]],
        asleep: 5,
        routine: unix - (t as i64 % 60 - 30),
        newer: t > 45.0,
        problem: None,
    }
}
