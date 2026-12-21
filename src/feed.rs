//! Who works on what: a read-only view of the state that T3 Code keeps on this Mac. The threads
//! of linked machines come from `far`.
//!
//! T3 Code has no public live feed, so this reads its SQLite file. Each read opens the file
//! read-only, takes a few milliseconds, and closes it again: T3 Code cannot compact its file
//! while a different program has it open. The queries take titles, states and kinds of activity,
//! not the text of prompts, commands and answers.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{Connection, OpenFlags, Result};

use crate::far::{self, Far};
use crate::update;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Shell,
    Edit,
    Files,
    Web,
    Tool,
    Write,
    Think,
    /// Makes the context smaller.
    Clean,
    /// Has interns.
    Meet,
    /// Waits for a background job or for its turn.
    Wait,
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Working(Act),
    NeedsYou,
    Done {
        unread: bool,
    },
    Failed,
    /// The account hit its usage limit. With the time that it ends.
    Napping(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Person {
    pub id: String,
    pub title: String,
    pub account: String,
    pub state: State,
    /// When the last run ended, in Unix seconds.
    pub ended: i64,
    pub interns: Vec<Intern>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Intern {
    pub id: String,
    /// The intern that this one works for; none when it works for the thread itself.
    pub boss: Option<String>,
    pub title: String,
    pub account: String,
    pub act: Act,
    pub needs_you: bool,
    /// Set for a short time after the end: did it go well?
    pub ended: Option<bool>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub colour: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Session,
    Weekly,
    Fable,
    Monthly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Fast,
    Even,
    Slow,
}

/// One spending window reported by T3 Code. Reset times are Unix seconds.
#[derive(Clone, PartialEq, Debug)]
pub struct Limit {
    pub account: String,
    pub period: Period,
    pub used: f64,
    pub reset: Option<i64>,
    pub minutes: Option<i64>,
}

impl Limit {
    /// Only show zero when the allowance is exhausted.
    pub fn left(&self) -> u8 {
        if self.used >= 100.0 { 0 } else { (100.0 - self.used).round().max(1.0) as u8 }
    }

    /// The percentage left at an even pace and how actual use compares.
    /// T3 Code allows five percentage points either way before rounding.
    pub fn pace(&self, unix: i64) -> Option<(u8, Pace)> {
        let seconds = self.reset?.checked_sub(unix)?;
        let minutes = self.minutes?;
        if seconds <= 0 || minutes <= 0 {
            return None;
        }
        let target = (100.0 * seconds as f64 / (60.0 * minutes as f64)).min(100.0);
        let difference = self.used - (100.0 - target);
        let pace = if difference > 5.0 {
            Pace::Fast
        } else if difference < -5.0 {
            Pace::Slow
        } else {
            Pace::Even
        };
        Some((target.round() as u8, pace))
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Snapshot {
    pub people: Vec<Person>,
    pub accounts: Vec<Account>,
    pub limits: Vec<Limit>,
    /// There is a newer version of this program.
    pub newer: bool,
    pub problem: Option<String>,
}

/// Finished threads stay this long when you do not settle them.
pub const LINGER: &str = "-4 hours";
/// The card shows three lines of a title.
pub const TITLE: usize = 200;
const LIVE: &str = "('preparing', 'starting', 'running', 'waiting')";
const ENDED: &str = "('completed', 'failed', 'cancelled', 'interrupted', 'rolled_back')";

/// Read again and again, and send each change. Runs until the receiver is gone.
#[cfg(target_os = "macos")]
pub fn watch(home: PathBuf, hidden: Arc<AtomicBool>, out: Sender<Snapshot>) {
    let mut source = Source::new(&home);
    let mut last = None;
    loop {
        // Nobody looks: wait until the window wakes this thread.
        while hidden.load(Ordering::Relaxed) {
            std::thread::park();
        }
        let next = source.poll().unwrap_or_else(|e| {
            let problem = match source.state.exists() {
                true => format!("Cannot read T3 Code: {e}"),
                false => "T3 Code has no data on this Mac".into(),
            };
            Some(Snapshot { problem: Some(problem), ..Default::default() })
        });
        if let Some(next) = next.filter(|n| last.as_ref() != Some(n)) {
            last = Some(next.clone());
            if out.send(next).is_err() {
                return;
            }
        }
        std::thread::park_timeout(Duration::from_secs(1));
    }
}

/// Size and time of a file: they change when T3 Code writes.
type Stamp = Option<(u64, SystemTime)>;

pub struct Source {
    state: PathBuf,
    settings: PathBuf,
    far: Far,
    stamps: ([Stamp; 2], far::Stamp),
    read_at: Option<Instant>,
}

impl Source {
    pub fn new(home: &Path) -> Self {
        Self {
            state: home.join("statev2.sqlite"),
            settings: home.join("settings.json"),
            far: Far::new(home),
            stamps: Default::default(),
            read_at: None,
        }
    }

    /// The new state, or none when nothing was written since the last call. Time alone changes
    /// the state too (people go home), so it reads at least twice per minute.
    pub fn poll(&mut self) -> Result<Option<Snapshot>> {
        let stamps = [self.state.clone(), self.state.with_extension("sqlite-wal")]
            .map(|f| std::fs::metadata(f).and_then(|m| Ok((m.len(), m.modified()?))).ok());
        let stamps = (stamps, self.far.stamp());
        let fresh = self.read_at.is_some_and(|t| t.elapsed() < Duration::from_secs(30));
        if stamps == self.stamps && fresh {
            return Ok(None);
        }
        self.read_at = None;
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(&self.state, flags)?;
        // As a statement: the call for this needs a newer SQLite than the other calls.
        db.execute_batch("PRAGMA busy_timeout = 250")?;
        let mut snapshot = read(&db)?;
        // Settings that it cannot read cost the names and the colours, not the office.
        let settings = std::fs::read_to_string(&self.settings).unwrap_or_default();
        snapshot.accounts = accounts(&db, &settings).unwrap_or_default();
        let (people, accounts, limits) = self.far.read();
        snapshot.limits = limits;
        snapshot.people.extend(people);
        snapshot.accounts.extend(accounts);
        snapshot.newer = update::ready();
        (self.stamps, self.read_at) = (stamps, Some(Instant::now()));
        Ok(Some(snapshot))
    }
}

fn read(db: &Connection) -> Result<Snapshot> {
    // One transaction, so that all queries see the same moment.
    let db = db.unchecked_transaction()?;
    // Threads with a question for you: a question, a card for a secret, a card to link something.
    // A run does not wait for a link card. The card is old when you asked for a run after it.
    // T3 Code has an index for each of the three, when the conditions have the same form as in the
    // index: without it this reads all messages of all threads.
    let asks: HashSet<String> = db
        .prepare(&format!(
            "SELECT thread_id FROM orchestration_v2_projection_runtime_requests WHERE status = 'pending'
             UNION ALL SELECT i.thread_id FROM orchestration_v2_projection_turn_items i
               JOIN orchestration_v2_projection_runs r ON r.run_id = i.run_id
               WHERE i.status IN ('pending', 'running', 'waiting') AND i.status = 'waiting'
                 AND i.type = 'secret_request' AND r.status IN {LIVE}
             UNION ALL SELECT i.thread_id FROM orchestration_v2_projection_turn_items i
               WHERE i.type = 'link_request' AND i.status = 'waiting' AND NOT EXISTS (
                 SELECT 1 FROM orchestration_v2_projection_runs x
                 WHERE x.thread_id = i.thread_id AND x.status = 'completed'
                   AND x.requested_at > json_extract(i.payload_json, '$.startedAt'))"
        ))?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_>>()?;

    let mut kind = db.prepare(
        "SELECT type FROM orchestration_v2_projection_turn_items
             WHERE thread_id = ? ORDER BY ordinal DESC LIMIT 1",
    )?;
    let mut activity = |thread: &str| -> Result<Act> {
        let mut rows = kind.query([thread])?;
        let kind: Option<String> = rows.next()?.map(|r| r.get(0)).transpose()?;
        Ok(match kind.as_deref().unwrap_or("") {
            "command_execution" => Act::Shell,
            "file_change" => Act::Edit,
            "file_search" => Act::Files,
            "web_search" => Act::Web,
            "dynamic_tool" => Act::Tool,
            "assistant_message" => Act::Write,
            "subagent" => Act::Meet,
            "compaction" => Act::Clean,
            _ => Act::Think,
        })
    };

    // Interns, grouped by the main thread. T3 Code has two kinds of interns of interns: the row
    // names the other intern as its parent, or it belongs to the thread of the other intern.
    struct Row {
        thread: String,
        child: Option<String>,
        parent: String,
        intern: Intern,
    }
    let rows: Vec<Row> = db
        .prepare(&format!(
            "SELECT subagent_id, thread_id, child_thread_id, substr(json_extract(payload_json, '$.title'), 1, {TITLE}),
                        coalesce(provider_instance_id, provider), status, parent_node_id
                 FROM orchestration_v2_projection_subagents
                 -- The same as: not ended, or changed in the last 20 seconds. But without a look at all rows.
                 WHERE rowid IN (
                   SELECT rowid FROM orchestration_v2_projection_subagents WHERE status NOT IN {ENDED}
                   UNION ALL SELECT s.rowid FROM orchestration_v2_projection_threads t
                     JOIN orchestration_v2_projection_subagents s
                       ON s.thread_id = t.thread_id OR s.child_thread_id = t.thread_id
                     WHERE t.deleted_at IS NULL AND t.archived_at IS NULL
                       AND t.updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{LINGER}')
                       AND s.updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-20 seconds'))
                 ORDER BY started_at, subagent_id"
        ))?
        .query_map([], |r| {
            let status: String = r.get(5)?;
            let ended = match status.as_str() {
                "completed" => Some(true),
                "failed" | "cancelled" | "interrupted" | "rolled_back" => Some(false),
                _ => None,
            };
            Ok(Row {
                thread: r.get(1)?,
                child: r.get(2)?,
                parent: r.get(6)?,
                intern: Intern {
                    id: r.get(0)?,
                    boss: None,
                    title: r.get::<_, Option<String>>(3)?.unwrap_or_else(|| "Intern".into()),
                    account: r.get(4)?,
                    act: Act::Think,
                    needs_you: false,
                    ended,
                },
            })
        })?
        .collect::<Result<_>>()?;
    let mut above = db.prepare(
        "SELECT json_extract(payload_json, '$.lineage.parentThreadId') FROM orchestration_v2_projection_threads
             WHERE thread_id = ? AND json_extract(payload_json, '$.lineage.relationshipToParent') = 'subagent'",
    )?;
    let mut interns: HashMap<String, Vec<Intern>> = HashMap::new();
    for row in &rows {
        let mut intern = row.intern.clone();
        if let Some(child) = &row.child {
            intern.act = activity(child)?;
            intern.needs_you = intern.ended.is_none() && asks.contains(child);
        }
        let boss = rows.iter().find(|b| b.intern.id == row.parent);
        let boss = boss.or_else(|| rows.iter().find(|b| b.child.as_ref() == Some(&row.thread)));
        intern.boss = boss.map(|b| b.intern.id.clone());
        let mut root = row.thread.clone();
        for _ in 0..8 {
            match above.query([&root])?.next()? {
                Some(r) => root = r.get::<_, Option<String>>(0)?.unwrap_or(root),
                None => break,
            }
        }
        interns.entry(root).or_default().push(intern);
    }

    let mut threads = db.prepare(&format!(
            "WITH jobs AS MATERIALIZED (
               SELECT thread_id FROM orchestration_v2_projection_provider_threads
               WHERE CASE WHEN json_valid(payload_json)
                 THEN json_array_length(payload_json, '$.pendingBackgroundTasks') > 0 ELSE 0 END
                 -- Only jobs that the thread waits for: a dev server can run for days.
                 AND EXISTS (SELECT 1 FROM json_each(payload_json, '$.pendingBackgroundTasks')
                             WHERE json_extract(value, '$.awaited') OR json_extract(value, '$.kind') = 'background_task')
             ), wanted AS MATERIALIZED (
               SELECT DISTINCT thread_id FROM (
                 SELECT thread_id FROM orchestration_v2_projection_runs
                   WHERE status IN ('queued', 'preparing', 'starting', 'running', 'waiting')
                 UNION ALL SELECT value FROM json_each(?)
                 UNION ALL SELECT thread_id FROM jobs
                 UNION ALL SELECT thread_id FROM orchestration_v2_projection_threads
                   WHERE deleted_at IS NULL AND archived_at IS NULL
                     AND updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{LINGER}'))
             )
             SELECT t.thread_id, substr(t.title, 1, {TITLE}), coalesce(t.provider_instance_id, t.default_provider),
                    coalesce(r.status, ''), coalesce(r.status IN {LIVE}, 0), coalesce(unixepoch(r.completed_at), 0),
                    coalesce(r.completed_at > coalesce(json_extract(t.payload_json, '$.lastVisitedAt'), ''), 0),
                    json_extract(t.payload_json, '$.settledAt') IS NOT NULL,
                    coalesce(r.completed_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{LINGER}'), 0),
                    t.thread_id IN jobs,
                    CASE WHEN unixepoch(json_extract(t.payload_json, '$.limitRecovery.resetAt')) > unixepoch()
                      AND json_extract(t.payload_json, '$.limitRecovery.runId') = r.run_id
                      THEN strftime('%H:%M', json_extract(t.payload_json, '$.limitRecovery.resetAt'), 'localtime') END,
                    EXISTS (SELECT 1 FROM orchestration_v2_projection_runs q WHERE q.thread_id = t.thread_id
                      AND q.status = 'queued' AND NOT coalesce(json_extract(q.payload_json, '$.queueHeld'), 0))
             FROM wanted CROSS JOIN orchestration_v2_projection_threads t ON t.thread_id = wanted.thread_id
             LEFT JOIN orchestration_v2_projection_runs r ON r.run_id = (
               SELECT run_id FROM orchestration_v2_projection_runs x
               WHERE x.thread_id = t.thread_id AND x.status <> 'queued'
                 AND NOT (x.status = 'cancelled' AND json_extract(x.payload_json, '$.startedAt') IS NULL)
               -- A held message can run after a later one.
               ORDER BY (x.completed_at IS NULL) DESC, x.completed_at DESC, x.ordinal DESC LIMIT 1)
             WHERE t.deleted_at IS NULL AND t.archived_at IS NULL
               AND coalesce(json_extract(t.payload_json, '$.lineage.relationshipToParent'), '') <> 'subagent'
             ORDER BY t.created_at, t.thread_id"
        ))?;
    let wanted = interns.keys().chain(&asks).map(|id| format!("{id:?}")).collect::<Vec<_>>().join(",");
    let mut people = vec![];
    let mut found = threads.query([format!("[{wanted}]")])?;
    while let Some(r) = found.next()? {
        let id: String = r.get(0)?;
        let interns = interns.remove(&id).unwrap_or_default();
        let (status, running, unread): (String, bool, bool) = (r.get(3)?, r.get(4)?, r.get(6)?);
        let (settled, recent, job): (bool, bool, bool) = (r.get(7)?, r.get(8)?, r.get(9)?);
        let (nap, in_line): (Option<String>, bool) = (r.get(10)?, r.get(11)?);
        let asked = asks.contains(&id);
        let facts = Facts { status: &status, asked, running, settled, recent, unread, job, in_line, nap };
        if let Some(state) = state(facts, &interns, || activity(&id))? {
            people.push(Person { id, title: r.get(1)?, account: r.get(2)?, state, ended: r.get(5)?, interns });
        }
    }
    Ok(Snapshot { people, ..Default::default() })
}

/// What T3 Code says about a thread, on this Mac or on a linked machine.
pub struct Facts<'a> {
    /// How its last run ended.
    pub status: &'a str,
    /// It has a question for you.
    pub asked: bool,
    pub running: bool,
    pub settled: bool,
    /// Its last run ended a short time ago.
    pub recent: bool,
    pub unread: bool,
    /// It waits for a background job.
    pub job: bool,
    /// It has a message in the queue.
    pub in_line: bool,
    /// Its account hit the usage limit, until this time.
    pub nap: Option<String>,
}

/// The state of a thread, or none when it has no place in the office. `act` says what a running
/// thread does.
pub fn state(facts: Facts, interns: &[Intern], act: impl FnOnce() -> Result<Act>) -> Result<Option<State>> {
    let Facts { status, asked, running, settled, recent, unread, job, in_line, nap } = facts;
    Ok(Some(if (asked && (running || !settled)) || interns.iter().any(|i| i.needs_you) {
        State::NeedsYou
    } else if running {
        State::Working(act()?)
    } else if interns.iter().any(|i| i.ended.is_none()) {
        State::Working(Act::Meet)
    } else if job {
        State::Working(Act::Wait)
    } else if let Some(until) = nap.filter(|_| !settled) {
        State::Napping(until)
    } else if in_line {
        State::Working(Act::Wait)
    } else if settled || !recent {
        return Ok(None);
    } else {
        match status {
            "completed" => State::Done { unread },
            "failed" => State::Failed,
            _ => return Ok(None), // You stopped it: no need to tell you.
        }
    }))
}

/// Names and colours of the accounts, as set in T3 Code. Nothing else in its settings is used.
fn accounts(db: &Connection, settings: &str) -> Result<Vec<Account>> {
    db.prepare(
        "SELECT key, coalesce(json_extract(value, '$.displayName'), json_extract(value, '$.driver'), key),
                json_extract(value, '$.accentColor')
         FROM json_each(CASE WHEN json_valid(?1) THEN ?1 ELSE '{}' END, '$.providerInstances')",
    )?
    .query_map([settings], |r| {
        let id: String = r.get(0)?;
        let colour = r.get::<_, Option<String>>(2)?.and_then(|c| hex(&c));
        Ok(Account { colour: colour.unwrap_or_else(|| spare_colour(&id)), name: r.get(1)?, id })
    })?
    .collect()
}

pub fn hex(s: &str) -> Option<u32> {
    let digits = s.strip_prefix('#').filter(|d| d.len() == 6)?;
    u32::from_str_radix(digits, 16).ok().map(|c| 0xFF000000 | c)
}

/// The colour of an account that has none in T3 Code.
pub fn spare_colour(id: &str) -> u32 {
    const SPARE: [u32; 5] = [0xFFF59E0B, 0xFFA78BFA, 0xFF14B8A6, 0xFFD4D4D8, 0xFFF472B6];
    SPARE[(crate::draw::hash(id) >> 20) as usize % SPARE.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pace_uses_unrounded_percentages_on_both_sides() {
        let limit = |used| Limit {
            account: "a".into(),
            period: Period::Session,
            used,
            reset: Some(18_000),
            minutes: Some(300),
        };
        assert_eq!(limit(99.8).left(), 1);
        assert_eq!(limit(100.0).left(), 0);
        assert_eq!(limit(55.0).pace(9000), Some((50, Pace::Even)));
        assert_eq!(limit(45.0).pace(9000), Some((50, Pace::Even)));
        assert_eq!(limit(55.1).pace(9000), Some((50, Pace::Fast)));
        assert_eq!(limit(44.9).pace(9000), Some((50, Pace::Slow)));
        assert_eq!(limit(55.0).pace(8999), Some((50, Pace::Fast)));
        assert_eq!(limit(45.0).pace(9001), Some((50, Pace::Slow)));
        assert_eq!(limit(0.0).pace(-60), Some((100, Pace::Even)));
    }

    #[test]
    fn pace_needs_a_current_reset_and_a_known_duration() {
        let mut limit =
            Limit { account: "a".into(), period: Period::Monthly, used: 50.0, reset: Some(600), minutes: None };
        assert_eq!(limit.pace(0), None);
        limit.minutes = Some(0);
        assert_eq!(limit.pace(0), None);
        limit.minutes = Some(20);
        assert_eq!(limit.pace(0), Some((50, Pace::Even)));
        assert_eq!(limit.pace(600), None);
        assert_eq!(limit.pace(601), None);
        limit.reset = None;
        assert_eq!(limit.pace(0), None);
    }

    /// The columns that the queries use, with the names that T3 Code 0.1.15 gives them.
    const TABLES: &str = "
        CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT PRIMARY KEY, title TEXT, default_provider TEXT,
          provider_instance_id TEXT, created_at TEXT, updated_at TEXT, archived_at TEXT, deleted_at TEXT, payload_json TEXT);
        CREATE TABLE orchestration_v2_projection_runs (run_id TEXT PRIMARY KEY, thread_id TEXT, ordinal INTEGER,
          status TEXT, requested_at TEXT, completed_at TEXT, payload_json TEXT);
        CREATE TABLE orchestration_v2_projection_subagents (subagent_id TEXT PRIMARY KEY, thread_id TEXT, parent_node_id TEXT,
          provider TEXT, child_thread_id TEXT, status TEXT, started_at TEXT, updated_at TEXT, payload_json TEXT,
          provider_instance_id TEXT);
        CREATE TABLE orchestration_v2_projection_runtime_requests (thread_id TEXT, status TEXT);
        CREATE TABLE orchestration_v2_projection_provider_threads (thread_id TEXT, payload_json TEXT);
        CREATE TABLE orchestration_v2_projection_turn_items (thread_id TEXT, run_id TEXT, ordinal INTEGER, type TEXT,
          status TEXT, payload_json TEXT);";

    struct Desk(Connection);

    impl Desk {
        fn new() -> Self {
            let db = Connection::open_in_memory().unwrap();
            db.execute_batch(TABLES).unwrap();
            Self(db)
        }

        fn time(&self, ago: &str) -> String {
            self.0.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)", [ago], |r| r.get(0)).unwrap()
        }

        /// A thread with one run. `ago` is the time of its last change, and of the end of the run.
        fn thread(&self, id: &str, status: &str, ago: &str, payload: &str) {
            let sql = "INSERT INTO orchestration_v2_projection_threads VALUES (?1, 'T', 'claudeAgent', NULL, ?2, ?2, NULL, NULL, ?3)";
            self.0.execute(sql, [id, &self.time(ago), payload]).unwrap();
            self.run(id, 1, status, ago, "{}");
        }

        /// A run that you asked for one minute before its last change.
        fn run(&self, thread: &str, ordinal: i64, status: &str, ago: &str, payload: &str) {
            let ended = (!["running", "queued", "waiting"].contains(&status)).then(|| self.time(ago));
            let sql = "INSERT INTO orchestration_v2_projection_runs VALUES (?1 || ?2, ?1, ?2, ?3,
                       strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?6, '-1 minutes'), ?4, ?5)";
            let ago = if ago.is_empty() { "-0 seconds" } else { ago };
            self.0.execute(sql, (thread, ordinal, status, ended, payload, ago)).unwrap();
        }

        /// A subagent. Its own thread is "child-" and its id.
        fn intern(&self, id: &str, thread: &str, parent: &str, status: &str, ago: &str) {
            let sql = "INSERT INTO orchestration_v2_projection_subagents
                       VALUES (?1, ?2, ?3, 'codex', 'child-' || ?1, ?4, ?1, ?5, '{\"title\":\"Check it\"}', NULL)";
            self.0.execute(sql, [id, thread, parent, status, &self.time(ago)]).unwrap();
            let lineage = format!(r#"{{"lineage":{{"relationshipToParent":"subagent","parentThreadId":"{thread}"}}}}"#);
            self.thread(&format!("child-{id}"), status, ago, &lineage);
        }

        fn item(&self, thread: &str, ordinal: i64, kind: &str, status: &str, ago: &str) {
            let sql = "INSERT INTO orchestration_v2_projection_turn_items VALUES (?1, ?1 || 1, ?2, ?3, ?4,
                       json_object('startedAt', ?5))";
            self.0.execute(sql, (thread, ordinal, kind, status, self.time(ago))).unwrap();
        }

        fn ask(&self, thread: &str, status: &str) {
            self.0
                .execute("INSERT INTO orchestration_v2_projection_runtime_requests VALUES (?, ?)", [thread, status])
                .unwrap();
        }

        fn jobs(&self, thread: &str, jobs: &str) {
            let payload = format!(r#"{{"pendingBackgroundTasks":{jobs}}}"#);
            self.0
                .execute("INSERT INTO orchestration_v2_projection_provider_threads VALUES (?, ?)", [thread, &payload])
                .unwrap();
        }

        fn person(&self, id: &str) -> Option<Person> {
            read(&self.0).unwrap().people.into_iter().find(|p| p.id == id)
        }

        fn state(&self, id: &str) -> Option<State> {
            self.person(id).map(|p| p.state)
        }
    }

    const SETTLED: &str = r#"{"settledAt":"2026-12-07T00:00:00.000Z"}"#;
    const WAITS: Option<State> = Some(State::Working(Act::Wait));

    #[test]
    fn states_follow_the_threads() {
        let d = Desk::new();
        d.thread("busy", "running", "-1 seconds", "{}");
        d.item("busy", 1, "reasoning", "completed", "-9 seconds");
        d.item("busy", 2, "file_change", "running", "-1 seconds");
        d.thread("unread", "completed", "-5 minutes", "{}");
        d.thread("read", "completed", "-5 minutes", r#"{"lastVisitedAt":"2999-01-01T00:00:00.000Z"}"#);
        d.thread("failed", "failed", "-5 minutes", "{}");
        assert_eq!(d.state("busy"), Some(State::Working(Act::Edit)));
        assert_eq!(d.state("unread"), Some(State::Done { unread: true }));
        assert_eq!(d.state("read"), Some(State::Done { unread: false }));
        assert_eq!(d.state("failed"), Some(State::Failed));
        d.thread("settled", "completed", "-5 minutes", SETTLED);
        d.thread("old", "completed", "-5 hours", "{}");
        d.thread("stopped", "interrupted", "-5 minutes", "{}");
        d.thread("child", "running", "-1 seconds", r#"{"lineage":{"relationshipToParent":"subagent"}}"#);
        for gone in ["settled", "old", "stopped", "child"] {
            assert_eq!(d.state(gone), None, "{gone}");
        }
    }

    #[test]
    fn every_kind_of_question_calls_you() {
        let d = Desk::new();
        d.thread("question", "running", "-1 seconds", "{}");
        d.ask("question", "pending");
        d.thread("left open for days", "completed", "-70 hours", "{}");
        d.ask("left open for days", "pending");
        d.thread("secret", "running", "-1 seconds", "{}");
        d.item("secret", 1, "secret_request", "waiting", "-1 seconds");
        // The run does not wait for a card to link something: it ends some seconds after the card.
        d.thread("link", "completed", "-70 hours", "{}");
        d.item("link", 1, "link_request", "waiting", "-252005 seconds");
        for id in ["question", "left open for days", "secret", "link"] {
            assert_eq!(d.state(id), Some(State::NeedsYou), "{id}");
        }
        d.thread("answered", "running", "-1 seconds", "{}");
        d.ask("answered", "resolved");
        d.thread("old link", "completed", "-9 minutes", "{}");
        d.item("old link", 1, "link_request", "waiting", "-9 minutes");
        d.run("old link", 2, "completed", "-5 minutes", "{}"); // You went on without it.
        d.thread("settled", "completed", "-5 minutes", SETTLED);
        d.ask("settled", "pending");
        for id in ["answered", "old link", "settled"] {
            assert_ne!(d.state(id), Some(State::NeedsYou), "{id}");
        }
    }

    #[test]
    fn jobs_limits_and_queues() {
        let d = Desk::new();
        d.thread("job", "completed", "-5 hours", "{}");
        d.jobs("job", r#"[{"awaited":true}]"#);
        d.thread("server", "completed", "-5 hours", "{}");
        d.jobs("server", r#"[{"kind":"command"}]"#);
        assert_eq!((d.state("job"), d.state("server")), (WAITS, None));

        let limit = r#"{"limitRecovery":{"runId":"limit1","resetAt":"2999-01-01T00:00:00.000Z"}}"#;
        d.thread("limit", "failed", "-5 minutes", limit);
        d.run("limit", 2, "queued", "", "{}");
        assert!(matches!(d.state("limit"), Some(State::Napping(_))), "also with a message in the queue");

        d.thread("new", "queued", "-1 seconds", "{}");
        d.thread("held", "interrupted", "-5 minutes", "{}");
        d.run("held", 2, "queued", "", r#"{"queueHeld":true}"#);
        assert_eq!((d.state("new"), d.state("held")), (WAITS, None));

        d.thread("busy", "running", "-1 seconds", "{}");
        d.run("busy", 2, "queued", "", "{}");
        assert_eq!(d.state("busy"), Some(State::Working(Act::Think)));
        d.thread("out of order", "running", "-1 seconds", "{}");
        d.run("out of order", 2, "completed", "-5 minutes", "{}");
        assert_eq!(d.state("out of order"), Some(State::Working(Act::Think)), "a held message can run last");
        d.thread("withdrawn", "completed", "-5 minutes", "{}");
        d.run("withdrawn", 2, "cancelled", "-4 minutes", "{}");
        assert_eq!(d.state("withdrawn"), Some(State::Done { unread: true }), "the next message never started");
    }

    #[test]
    fn interns_belong_to_their_boss() {
        let d = Desk::new();
        // The thread itself is done since long, but its interns still work.
        d.thread("main", "completed", "-5 hours", "{}");
        d.intern("a", "main", "root", "running", "-1 minutes");
        d.intern("b", "child-a", "root", "running", "-1 minutes"); // Started by T3 Code for a.
        d.intern("c", "main", "a", "running", "-1 minutes"); // Started by the provider for a.
        d.intern("d", "main", "root", "failed", "-2 seconds");
        d.intern("e", "main", "root", "completed", "-2 seconds");
        d.intern("gone", "main", "root", "completed", "-1 minutes");
        d.intern("f", "child-gone", "root", "running", "-1 minutes"); // Its own boss is gone.
        d.intern("g", "child-a", "b", "running", "-1 minutes"); // Started by the provider for b.
        d.item("child-a", 1, "web_search", "running", "-1 seconds");
        let main = d.person("main").unwrap();
        assert_eq!(main.state, State::Working(Act::Meet));
        let seen: Vec<_> = main.interns.iter().map(|i| (i.id.as_str(), i.boss.as_deref(), i.ended)).collect();
        let (a, yes, no) = (Some("a"), Some(true), Some(false));
        let top = [("a", None, None), ("b", a, None), ("c", a, None), ("d", None, no), ("e", None, yes)];
        assert_eq!(seen, [&top[..], &[("f", None, None), ("g", Some("b"), None)]].concat());
        assert_eq!(main.interns[0].act, Act::Web);
        d.ask("child-f", "pending");
        assert_eq!(d.state("main"), Some(State::NeedsYou), "a question from an intern is for you too");
    }

    #[test]
    fn the_file_is_closed_between_reads() {
        let home = std::env::temp_dir().join(format!("inhuman-resources-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let mut source = Source::new(&home);
        assert!(source.poll().is_err(), "no file yet");
        let t3 = Connection::open(home.join("statev2.sqlite")).unwrap();
        t3.execute_batch(&format!("PRAGMA journal_mode = WAL; {TABLES}")).unwrap();
        let settings = r##"{"providerInstances":{"a":{"displayName":"Claude Home","accentColor":"#2563eb"},"b":{"driver":"grok"}}}"##;
        std::fs::write(home.join("settings.json"), settings).unwrap();
        let first = source.poll().unwrap().unwrap();
        assert_eq!(first.accounts[0], Account { id: "a".into(), name: "Claude Home".into(), colour: 0xFF2563EB });
        assert_eq!(first.accounts[1].name, "grok");
        assert!(source.poll().unwrap().is_none(), "no write, so no new state");
        t3.execute_batch("INSERT INTO orchestration_v2_projection_runtime_requests VALUES ('x', 'pending')").unwrap();
        assert!(source.poll().unwrap().is_some());
        // What T3 Code does to compact its file: this fails when somebody has the file open.
        t3.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE; VACUUM").unwrap();
        let mode: String = t3.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "delete");
        std::fs::remove_dir_all(home).unwrap();
    }
}
