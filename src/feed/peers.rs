//! Which machines work together: this Mac, and all that are linked with it through T3 Code.
//!
//! No file says that a machine is away. But the T3 Code app saves what it gets from each machine, so there
//! is always a last moment with news. A machine that was silent for a while when others were not is quiet:
//! it is off, it sleeps, or nobody can reach it. A link between two other machines is not in a file here
//! either. But a thread says which machine sent it, and that proves the link.

use std::collections::HashMap;

use rusqlite::Result;

/// What a machine looks like.
#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub enum Kind {
    Laptop,
    /// A small box: a Mac mini or a Mac Studio.
    Small,
    Tower,
}

impl Kind {
    /// By what T3 Code says about the machine, or else by its name.
    fn of(says: &str, name: &str) -> Self {
        let name = name.to_lowercase();
        match says {
            "laptop" => Self::Laptop,
            "mac-mini" | "mac-studio" => Self::Small,
            "server" | "cloud" | "linux" | "desktop" => Self::Tower,
            _ if name.contains("book") || name.contains("laptop") => Self::Laptop,
            _ if name.contains("mini") || name.contains("studio") => Self::Small,
            _ => Self::Tower,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub enum Line {
    Open,
    /// No news since this moment, in Unix seconds.
    Quiet(i64),
    /// The link itself ended.
    Cut,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Machine {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub line: Line,
}

/// What the T3 Code app knows about a machine.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Seen {
    pub id: String,
    pub name: String,
    /// The kind, as T3 Code calls it.
    pub kind: String,
    /// The last moment with news, in Unix seconds; 0 when nobody knows.
    pub news: i64,
    /// The machines that sent it a thread, or got one from it.
    pub peers: Vec<String>,
}

/// A machine that this Mac itself knows.
#[derive(Clone, PartialEq, Debug)]
pub struct Peer {
    id: String,
    name: String,
    /// The link is too old.
    ended: bool,
    /// The last try failed, and this was the last contact. That is no end: a machine that sleeps does it too.
    lost: Option<i64>,
}

/// So long after the others: the checks of T3 Code come each 5 minutes, or each 15 on a battery.
const QUIET: i64 = 30 * 60;
/// A link lives for 30 days. What is older proves nothing.
const OLD: i64 = 30 * 86400;

/// The machines and the links between two of the others. This Mac comes first, and the others all have a
/// link with it. Nothing when it is alone. `fresh`: the T3 Code app runs, so it gets the news.
pub fn together(here: &str, seen: &[Seen], fresh: bool, own: &[Peer], now: i64) -> (Vec<Machine>, Vec<[String; 2]>) {
    // All are silent when you do not use T3 Code. So the clock only counts when the app is closed.
    let last = seen.iter().map(|s| s.news).max().filter(|_| fresh).unwrap_or(now);
    let machine = |s: &Seen, line| Machine {
        id: s.id.clone(),
        name: if s.name.is_empty() { "A machine without a name".into() } else { s.name.clone() },
        kind: Kind::of(&s.kind, &s.name),
        line,
    };
    let mut others: Vec<Machine> = vec![];
    for s in seen.iter().filter(|s| s.id != here && (s.news == 0 || now - s.news < OLD)) {
        let ended = own.iter().any(|p| p.id == s.id && p.ended);
        let line = match s.news {
            news if news == 0 || last - news < QUIET => Line::Open,
            _ if ended => Line::Cut,
            news => Line::Quiet(news),
        };
        others.push(machine(s, line));
    }
    for p in own.iter().filter(|p| p.id != here) {
        if seen.iter().all(|s| s.id != p.id) {
            let s = Seen { id: p.id.clone(), name: p.name.clone(), ..Seen::default() };
            let line = if p.ended { Line::Cut } else { p.lost.map_or(Line::Open, Line::Quiet) };
            others.push(machine(&s, line));
        }
    }
    if others.is_empty() {
        return Default::default();
    }
    others.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    let known = |id: &String| others.iter().any(|m| m.id == *id);
    let mut links: Vec<[String; 2]> = vec![];
    for (s, peer) in seen.iter().flat_map(|s| s.peers.iter().map(move |p| (s, p))) {
        if s.id != *peer && known(&s.id) && known(peer) {
            let mut link = [s.id.clone(), peer.clone()];
            link.sort();
            links.push(link);
        }
    }
    links.sort();
    links.dedup();
    let me = seen.iter().find(|s| s.id == here);
    let me = Machine {
        id: here.into(),
        name: me.map(|s| s.name.clone()).filter(|n| !n.is_empty()).unwrap_or("This Mac".into()),
        kind: me.map_or(Kind::Laptop, |s| Kind::of(&s.kind, &s.name)),
        line: Line::Open,
    };
    ([vec![me], others].concat(), links)
}

/// What the state file of this Mac says about other machines.
#[derive(Default)]
pub struct Own {
    /// The moment of the last look.
    at: i64,
    /// The machines that sent a thread to this Mac: the name, and when it came.
    senders: HashMap<String, (String, i64)>,
    pub peers: Vec<Peer>,
}

impl Own {
    /// Each half minute it looks at the links, and at the threads that changed since the last look. So only
    /// the first look goes through more than some threads. It does not read the key or the address of a link,
    /// or the text of an error. T3 Code calls a link without `fenced` expired: it comes from an old version.
    pub fn look(&mut self, db: &super::Db, now: i64) -> Result<()> {
        if (self.at..self.at + 30).contains(&now) {
            return Ok(());
        }
        let mut links = db.prepare(
            "SELECT environment_id, label, unixepoch(expires_at) <= ?1 OR fenced <> 1,
                    iif(last_error IS NULL, NULL, unixepoch(coalesce(last_reached_at, linked_at)))
             FROM peer_environment_links",
        )?;
        let links = links.query_map([now], |r| {
            let ended = r.get::<_, Option<bool>>(2)?.unwrap_or(false);
            Ok(Peer { id: r.get(0)?, name: r.get(1)?, ended, lost: r.get(3)? })
        })?;
        let peers: Vec<Peer> = links.collect::<Result<_>>()?;
        let since = if self.at == 0 { now - OLD } else { self.at - 120 };
        let mut threads = db.prepare(
            "SELECT json_extract(payload_json, '$.delegatedFrom.environmentId'),
                    coalesce(json_extract(payload_json, '$.linkOrigin.label'), ''), coalesce(unixepoch(created_at), 0)
             FROM orchestration_v2_projection_threads
             WHERE deleted_at IS NULL AND archived_at IS NULL
               AND updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', ?1, 'unixepoch')
               AND json_extract(payload_json, '$.delegatedFrom.environmentId') IS NOT NULL",
        )?;
        let mut found = threads.query([since])?;
        while let Some(r) = found.next()? {
            let (id, name, came): (String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let old = self.senders.entry(id).or_default();
            if old.1 <= came {
                *old = (name, came);
            }
        }
        self.senders.retain(|_, s| now - s.1 < OLD);
        self.peers = peers;
        for (id, (name, _)) in &self.senders {
            if self.peers.iter().all(|p| p.id != *id) {
                self.peers.push(Peer { id: id.clone(), name: name.clone(), ended: false, lost: None });
            }
        }
        self.at = now;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn seen(id: &str, name: &str, kind: &str, ago: i64, peers: &[&str]) -> Seen {
        let peers = peers.iter().map(|p| p.to_string()).collect();
        Seen { id: id.into(), name: name.into(), kind: kind.into(), news: NOW - ago, peers }
    }

    fn peer(id: &str, ended: bool) -> Peer {
        Peer { id: id.into(), name: format!("The {id}"), ended, lost: None }
    }

    #[test]
    fn a_mac_alone_has_no_machines() {
        assert_eq!(together("me", &[], true, &[], NOW), (vec![], vec![]));
        assert_eq!(together("me", &[seen("me", "Mini", "mac-mini", 60, &[])], true, &[], NOW), (vec![], vec![]));
    }

    #[test]
    fn who_is_silent_while_others_speak_is_quiet() {
        let all = [
            seen("me", "MacBook", "laptop", 4000, &[]),
            seen("a", "Mini", "mac-mini", 4200, &[]),
            seen("b", "Old MacBook", "", 9000, &[]),
            seen("c", "Gone", "server", OLD + 1, &[]),
        ];
        let lines = |fresh, own: &[Peer]| {
            let (all, _) = together("me", &all, fresh, own, NOW);
            all.iter().map(|m| (m.id.clone(), m.kind, m.line)).collect::<Vec<_>>()
        };
        let line = |id: &str, kind, line| (id.to_string(), kind, line);
        // Nobody used T3 Code in the last hour: that says nothing about the machines.
        let (me, a) = (line("me", Kind::Laptop, Line::Open), line("a", Kind::Small, Line::Open));
        let quiet = line("b", Kind::Laptop, Line::Quiet(NOW - 9000));
        assert_eq!(lines(true, &[]), [me.clone(), a.clone(), quiet.clone()]);
        // Only a link that ended and no news together are an end.
        let cut = line("b", Kind::Laptop, Line::Cut);
        assert_eq!(lines(true, &[peer("a", true), peer("b", true)]), [me.clone(), a, cut]);
        // The app is closed, so there is no news at all.
        assert_eq!(lines(false, &[]), [me, line("a", Kind::Small, Line::Quiet(NOW - 4200)), quiet]);
        // The app never saw these: only the links of this Mac say something.
        let lost = Peer { lost: Some(NOW - 500), ..peer("lost", false) };
        let (all, _) = together("me", &[], false, &[peer("ended", true), lost, peer("open", false)], NOW);
        let lines: Vec<_> = all.iter().map(|m| m.line).collect();
        assert_eq!(lines, [Line::Open, Line::Cut, Line::Quiet(NOW - 500), Line::Open]);
    }

    #[test]
    fn a_thread_proves_a_link_between_two_others() {
        let all = [
            seen("me", "MacBook", "laptop", 10, &["mini"]),
            seen("mini", "Mini", "mac-mini", 10, &["me", "nobody", "mini"]),
            seen("old", "Old", "laptop", 10, &["mini", "me", "mini"]),
        ];
        let (machines, links) = together("me", &all, true, &[], NOW);
        assert_eq!(machines.iter().map(|m| &m.id[..]).collect::<Vec<_>>(), ["me", "mini", "old"]);
        assert_eq!(links, [["mini".to_string(), "old".to_string()]]);
    }

    #[test]
    fn the_state_file_knows_who_sent_a_thread_and_its_own_links() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT, created_at TEXT, updated_at TEXT,
               archived_at TEXT, deleted_at TEXT, payload_json TEXT);
             CREATE TABLE peer_environment_links (environment_id TEXT, label TEXT, linked_at TEXT, expires_at TEXT,
               last_reached_at TEXT, last_error TEXT, fenced INTEGER);",
        )
        .unwrap();
        let db: super::super::Db = db.into();
        let time = |ago: i64| -> String {
            db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?, 'unixepoch')", [NOW - ago], |r| r.get(0)).unwrap()
        };
        let thread = |from: &str, name: &str, ago: i64| {
            let text = format!(r#"{{"delegatedFrom":{{"environmentId":"{from}"}},"linkOrigin":{{"label":"{name}"}}}}"#);
            let sql = "INSERT INTO orchestration_v2_projection_threads VALUES ('t', ?1, ?1, NULL, NULL, ?2)";
            db.execute(sql, [time(ago), text]).unwrap();
        };
        let link = |id: &str, ends: i64, reached: Option<i64>, error: Option<&str>, fenced: bool| {
            let sql = "INSERT INTO peer_environment_links VALUES (?1, 'The ' || ?1, ?2, ?3, ?4, ?5, ?6)";
            db.execute(sql, (id, time(8000), time(-ends), reached.map(time), error, fenced)).unwrap();
        };
        db.execute("INSERT INTO orchestration_v2_projection_threads VALUES ('u', ?1, ?1, NULL, NULL, '{}')", [time(5)])
            .unwrap();
        thread("day", "An old name", 9000);
        thread("day", "MacBook", 60);
        thread("last year", "Gone", OLD + 60);
        link("good", 86400, Some(70), None, true);
        link("late", -5, Some(70), None, true);
        link("old", 86400, Some(70), None, false);
        link("asleep", 86400, Some(700), Some("no answer"), true);
        link("never", 86400, None, Some("no answer"), true);
        let mut own = Own::default();
        own.look(&db, NOW).unwrap();
        let day = Peer { name: "MacBook".into(), ..peer("day", false) };
        let lost = |id, ago| Peer { lost: Some(NOW - ago), ..peer(id, false) };
        let links = [peer("good", false), peer("late", true), peer("old", true)];
        assert_eq!(own.peers, [&links[..], &[lost("asleep", 700), lost("never", 8000), day]].concat());
        // One that comes later.
        thread("new", "Server", 1);
        own.look(&db, NOW + 20).unwrap();
        assert_eq!(own.peers.len(), 6, "too soon for another look");
        own.look(&db, NOW + 30).unwrap();
        assert!(own.peers.iter().any(|p| p.name == "Server"));
    }
}
