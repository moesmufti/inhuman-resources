//! Who works on what: a read-only view of the state that T3 Code keeps on this Mac. The threads
//! of linked machines come from `far`.
//!
//! T3 Code has no public live feed, so this reads its SQLite file. Each read opens the file
//! read-only, takes about a millisecond, and closes it again: T3 Code cannot compact its file
//! while a different program has it open. `door` keeps what SQLite knows from one read to the next.
//! The queries take titles, states and kinds of activity, not the text of prompts, commands and
//! answers.

mod door;
pub mod peers;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{ErrorCode, Result};

pub use door::Db;
pub use peers::{Kind, Line, Machine};

use crate::far::{self, Far};
use crate::tokens::{Counter, Tokens};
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
    /// When this state began, in Unix seconds; 0 when nobody knows.
    pub since: i64,
    /// The id that T3 Code gave the machine of this thread, for the link that opens it.
    pub machine: String,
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
    /// When it started, or when it asked you something.
    pub since: i64,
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
    /// How many tokens the work took, when T3 Code counted them.
    pub tokens: Option<Tokens>,
    /// How many threads you snoozed. Their people are at home.
    pub asleep: usize,
    /// This Mac and the machines that are linked with it, and the links between two of the others. None
    /// when this Mac is alone.
    pub machines: Vec<Machine>,
    pub links: Vec<[String; 2]>,
    /// When the last routine of this Mac started, in Unix seconds; 0 when nobody knows.
    pub routine: i64,
    /// There is a newer version of this program.
    pub newer: bool,
    pub problem: Option<String>,
}

/// Finished threads stay this long when you do not settle them.
pub const LINGER: &str = "-4 hours";
/// The card shows three lines of a title.
pub const TITLE: usize = 200;
const LIVE: &str = "('preparing', 'starting', 'running', 'waiting')";
/// A failed read is no news in this time: T3 Code can have its file for itself for a moment.
#[cfg(target_os = "macos")]
const PATIENCE: Duration = Duration::from_secs(5);
/// The last run `x` of a thread, without the messages that wait or that never started. A held message
/// can run after a later one.
const LAST: &str = "x.status <> 'queued'
    AND NOT (x.status = 'cancelled' AND json_extract(x.payload_json, '$.startedAt') IS NULL)
    ORDER BY (x.completed_at IS NULL) DESC, x.completed_at DESC, x.ordinal DESC LIMIT 1";
const ENDED: &str = "('completed', 'failed', 'cancelled', 'interrupted', 'rolled_back')";

/// Read again and again, and send each change. Runs until the receiver is gone.
#[cfg(target_os = "macos")]
pub fn watch(home: PathBuf, hidden: Arc<AtomicBool>, out: Sender<Snapshot>) {
    let mut source = Source::new(&home);
    let mut last = None;
    let mut trouble = None;
    loop {
        // Nobody looks: wait until the window wakes this thread.
        while hidden.load(Ordering::Relaxed) {
            std::thread::park();
        }
        let next = match source.poll() {
            Ok(next) => {
                trouble = None;
                next
            }
            Err(_) if last.is_some() && trouble.get_or_insert_with(Instant::now).elapsed() < PATIENCE => None,
            Err(e) => {
                let problem = match source.state.exists() {
                    true => format!("Cannot read T3 Code: {e}"),
                    false => "T3 Code has no data on this Mac".into(),
                };
                Some(Snapshot { problem: Some(problem), ..Default::default() })
            }
        };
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

fn stamp(file: &Path) -> Stamp {
    std::fs::metadata(file).and_then(|m| Ok((m.len(), m.modified()?))).ok()
}

pub struct Source {
    state: PathBuf,
    log: PathBuf,
    settings: PathBuf,
    /// What the settings said at that moment.
    accounts: (Stamp, Vec<Account>),
    far: Far,
    counter: Counter,
    /// When the last routine started. T3 Code deletes a routine for one time when it is done.
    routine: i64,
    known: Known,
    own: peers::Own,
    /// The connection of the last look. Its files are closed.
    db: Option<Db>,
    stamps: ([Stamp; 2], far::Stamp),
    read_at: Option<Instant>,
}

impl Source {
    pub fn new(home: &Path) -> Self {
        Self {
            state: home.join("statev2.sqlite"),
            log: home.join("statev2.sqlite-wal"),
            settings: home.join("settings.json"),
            accounts: Default::default(),
            far: Far::new(home),
            counter: Counter::new(home),
            routine: 0,
            known: Known::default(),
            own: peers::Own::default(),
            db: None,
            stamps: Default::default(),
            read_at: None,
        }
    }

    /// The new state, or none when nothing was written since the last call. Time alone changes
    /// the state too (people go home), so it reads at least twice per minute.
    pub fn poll(&mut self) -> Result<Option<Snapshot>> {
        let stamps = [&self.state, &self.log].map(|f| stamp(f));
        let stamps = (stamps, self.far.stamp());
        let fresh = self.read_at.is_some_and(|t| t.elapsed() < Duration::from_secs(30));
        if stamps == self.stamps && fresh {
            return Ok(None);
        }
        self.read_at = None;
        self.counter.look(crate::unix_now());
        let (people, accounts, limits, asleep) = self.far.read(&stamps.1);
        // The first look, the one after an error, or T3 Code has a new file: then the connection is new.
        let old = self.db.take().and_then(|db| db.again(&self.state));
        let look = old.map_or_else(|| Db::open(&self.state), Ok).and_then(|db| Ok((self.look(&db)?, db)));
        let (mut snapshot, db) = match look {
            Ok(look) => look,
            // T3 Code has its file for itself: the next look is soon.
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => return Err(e),
            // Only the usual connection says what is a problem: it can also repair the shared memory.
            Err(_) => {
                let db = Db::usual(&self.state)?;
                (self.look(&db)?, db)
            }
        };
        self.db = db.shut();
        snapshot.asleep += asleep;
        snapshot.limits = limits;
        snapshot.people.extend(people);
        snapshot.accounts.extend(accounts);
        snapshot.newer = update::ready();
        let Far { here, machines, runs, .. } = &self.far;
        (snapshot.machines, snapshot.links) =
            peers::together(here, machines, *runs, &self.own.peers, crate::unix_now());
        (self.stamps, self.read_at) = (stamps, Some(Instant::now()));
        Ok(Some(snapshot))
    }

    /// All that comes from the state file.
    fn look(&mut self, db: &Db) -> Result<Snapshot> {
        // One transaction, so that all queries see the same moment. The first query opens it, so an error
        // of the file comes from there.
        let _moment = db.unchecked_transaction()?;
        let now = crate::unix_now();
        if !(self.known.at..self.known.at + 30).contains(&now) {
            self.known = Known { at: now, ..Known::default() };
        }
        let mut snapshot = read(db, &mut self.known)?;
        snapshot.people.iter_mut().for_each(|p| p.machine = self.far.here.clone());
        // Settings that it cannot read cost the names and the colours, not the office.
        let settings = stamp(&self.settings);
        if settings.is_none() || settings != self.accounts.0 {
            let found = std::fs::read_to_string(&self.settings).ok().and_then(|text| accounts(db, &text).ok());
            self.accounts = (settings.filter(|_| found.is_some()), found.unwrap_or_default());
        }
        snapshot.accounts.clone_from(&self.accounts.1);
        // These two only light a window and move a bird: without them the office goes on.
        snapshot.asleep = asleep(db, &snapshot.people, &mut self.known).unwrap_or(0);
        self.routine = self.routine.max(routine(db).unwrap_or(0));
        snapshot.routine = self.routine;
        // An error here only hides a machine.
        let _ = self.own.look(db, now);
        snapshot.tokens = self.counter.read(db, crate::unix_now(), &self.far.spent);
        Ok(snapshot)
    }
}

/// What the last look at all threads found. T3 Code gives a thread a new time with each change of it or
/// of its subagents. So for half a minute it is enough to look at these, and at the threads that
/// changed in the last two minutes. Lists in JSON; none asks for a look at all.
#[derive(Default)]
struct Known {
    /// In Unix seconds, because the other clock stops while the Mac sleeps.
    at: i64,
    /// The subagents that did not end.
    interns: Option<String>,
    /// The threads that you snoozed.
    asleep: Option<String>,
}

const CHANGED: &str = "t.deleted_at IS NULL AND t.archived_at IS NULL
    AND t.updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-2 minutes')";

fn list<'a>(ids: impl Iterator<Item = &'a String>) -> String {
    format!("[{}]", ids.map(|id| format!("{id:?}")).collect::<Vec<_>>().join(","))
}

fn read(db: &Db, known: &mut Known) -> Result<Snapshot> {
    // Threads with a question for you: a question, a card for a secret, a card to link something.
    // A run does not wait for a link card. The card is old when you asked for a run after it.
    // T3 Code has an index for each of the three, when the conditions have the same form as in the
    // index: without it this reads all messages of all threads.
    // T3 Code keeps a thread asleep when the question came before you snoozed it, but only for a
    // plain question: a secret, a link or a permission always wakes it.
    struct Ask {
        at: String,
        since: i64,
        wakes: bool,
    }
    let mut asks: HashMap<String, Vec<Ask>> = HashMap::new();
    let mut open = db.prepare(&format!(
        "SELECT thread_id, created_at, unixepoch(created_at), kind <> 'user_input'
               FROM orchestration_v2_projection_runtime_requests WHERE status = 'pending'
             UNION ALL SELECT i.thread_id, json_extract(i.payload_json, '$.startedAt'),
                 unixepoch(json_extract(i.payload_json, '$.startedAt')), 1
               FROM orchestration_v2_projection_turn_items i
               JOIN orchestration_v2_projection_runs r ON r.run_id = i.run_id
               WHERE i.status IN ('pending', 'running', 'waiting') AND i.status = 'waiting'
                 AND i.type = 'secret_request' AND r.status IN {LIVE}
             UNION ALL SELECT i.thread_id, json_extract(i.payload_json, '$.startedAt'),
                 unixepoch(json_extract(i.payload_json, '$.startedAt')), 1
               FROM orchestration_v2_projection_turn_items i
               WHERE i.type = 'link_request' AND i.status = 'waiting' AND NOT EXISTS (
                 SELECT 1 FROM orchestration_v2_projection_runs x
                 WHERE x.thread_id = i.thread_id AND x.status = 'completed'
                   AND x.requested_at > json_extract(i.payload_json, '$.startedAt'))"
    ))?;
    let mut found = open.query([])?;
    while let Some(r) = found.next()? {
        let ask = Ask {
            at: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            since: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
            wakes: r.get(3)?,
        };
        asks.entry(r.get(0)?).or_default().push(ask);
    }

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
    let live = match known.interns {
        Some(_) => "SELECT rowid FROM orchestration_v2_projection_subagents
                    WHERE subagent_id IN (SELECT value FROM json_each(?1))"
            .into(),
        // Most of them are completed: the first check is only faster. And ?1 has to be there.
        None => format!(
            "SELECT rowid FROM orchestration_v2_projection_subagents
             WHERE status <> 'completed' AND status NOT IN {ENDED} AND ?1 IS NULL"
        ),
    };
    let rows: Vec<Row> = db
        .prepare(&format!(
            "SELECT subagent_id, thread_id, child_thread_id, substr(json_extract(payload_json, '$.title'), 1, {TITLE}),
                        coalesce(provider_instance_id, provider), status, parent_node_id,
                        coalesce(unixepoch(started_at), 0)
                 FROM orchestration_v2_projection_subagents
                 -- The same as: not ended, or changed in the last 20 seconds. But without a look at all rows.
                 WHERE rowid IN ({live}
                   UNION ALL SELECT s.rowid FROM orchestration_v2_projection_threads t
                     JOIN orchestration_v2_projection_subagents s
                       ON s.thread_id = t.thread_id OR s.child_thread_id = t.thread_id
                     WHERE {CHANGED})
                   AND (status NOT IN {ENDED} OR updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-20 seconds'))
                 ORDER BY started_at, subagent_id"
        ))?
        .query_map([&known.interns], |r| {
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
                    since: r.get(7)?,
                    ended,
                },
            })
        })?
        .collect::<Result<_>>()?;
    known.interns = Some(list(rows.iter().filter(|r| r.intern.ended.is_none()).map(|r| &r.intern.id)));
    let mut above = db.prepare(
        "SELECT json_extract(payload_json, '$.lineage.parentThreadId') FROM orchestration_v2_projection_threads
             WHERE thread_id = ? AND json_extract(payload_json, '$.lineage.relationshipToParent') = 'subagent'",
    )?;
    let mut interns: HashMap<String, Vec<Intern>> = HashMap::new();
    for row in &rows {
        let mut intern = row.intern.clone();
        if let Some(child) = &row.child {
            intern.act = activity(child)?;
            if let Some(asks) = asks.get(child).filter(|_| intern.ended.is_none()) {
                intern.needs_you = true;
                intern.since = asks.iter().map(|a| a.since).min().unwrap_or(0);
            }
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
                     AND updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{LINGER}')
                     -- Both are in the index, so this does not read the many threads that do not count.
                     AND {} IS NULL AND coalesce({}, '') <> 'subagent')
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
                      AND q.status = 'queued' AND NOT coalesce(json_extract(q.payload_json, '$.queueHeld'), 0)),
                    coalesce(unixepoch(r.requested_at), 0),
                    -- You snoozed it, and it did not fail after that.
                    coalesce(unixepoch(json_extract(t.payload_json, '$.snoozedUntil')) > unixepoch(), 0)
                      AND NOT coalesce(r.status = 'failed'
                        AND r.completed_at > coalesce(json_extract(t.payload_json, '$.snoozedAt'), ''), 0),
                    coalesce(json_extract(t.payload_json, '$.snoozedAt'), '')
             FROM wanted CROSS JOIN orchestration_v2_projection_threads t ON t.thread_id = wanted.thread_id
             LEFT JOIN orchestration_v2_projection_runs r ON r.run_id = (
               SELECT run_id FROM orchestration_v2_projection_runs x
               WHERE x.thread_id = t.thread_id AND {LAST})
             WHERE t.deleted_at IS NULL AND t.archived_at IS NULL
               AND coalesce(json_extract(t.payload_json, '$.lineage.relationshipToParent'), '') <> 'subagent'
             ORDER BY t.created_at, t.thread_id",
            indexed("settledAt"),
            indexed("lineage.relationshipToParent")
        ))?;
    let wanted = list(interns.keys().chain(asks.keys()));
    let mut people = vec![];
    let mut found = threads.query([wanted])?;
    while let Some(r) = found.next()? {
        let id: String = r.get(0)?;
        let interns = interns.remove(&id).unwrap_or_default();
        let (status, running, unread): (String, bool, bool) = (r.get(3)?, r.get(4)?, r.get(6)?);
        let (settled, recent, job): (bool, bool, bool) = (r.get(7)?, r.get(8)?, r.get(9)?);
        let (nap, in_line): (Option<String>, bool) = (r.get(10)?, r.get(11)?);
        let (ended, begun): (i64, i64) = (r.get(5)?, r.get(12)?);
        let (snoozed, snoozed_at): (bool, String) = (r.get(13)?, r.get(14)?);
        let asks = asks.get(&id).map_or(&[][..], |a| a);
        let asked = asks.iter().map(|a| a.since).min();
        let snoozed = snoozed && !asks.iter().any(|a| a.wakes || a.at > snoozed_at);
        let facts = Facts { status: &status, asked, running, settled, snoozed, recent, unread, job, in_line, nap };
        let since = if running { begun } else { ended };
        if let Some((state, since)) = state(facts, since, &interns, || activity(&id))? {
            let machine = String::new(); // `poll` knows it.
            people.push(Person { id, title: r.get(1)?, account: r.get(2)?, state, since, machine, interns });
        }
    }
    Ok(Snapshot { people, ..Default::default() })
}

/// A part of the payload of a thread, in the form that the index of T3 Code has.
fn indexed(path: &str) -> String {
    format!("CASE WHEN json_valid(payload_json) THEN json_extract(payload_json, '$.{path}') END")
}

/// How many threads you snoozed, without the ones that are in the office again. The conditions have
/// the form of an index of T3 Code that holds all of them, so this reads only the threads that you
/// snoozed. As in `read`, a failure after that wakes a thread.
fn asleep(db: &Db, people: &[Person], known: &mut Known) -> Result<usize> {
    let snoozed = format!("{} > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')", indexed("snoozedUntil"));
    let among = match known.asleep {
        Some(_) => format!(
            "thread_id IN (SELECT value FROM json_each(?1)
               UNION ALL SELECT thread_id FROM orchestration_v2_projection_threads t WHERE {CHANGED} AND {snoozed})"
        ),
        None => "?1 IS NULL".into(),
    };
    let mut threads = db.prepare(&format!(
        "SELECT thread_id, {} IS NULL AND coalesce({}, '') <> 'subagent'
           AND NOT coalesce((
             SELECT x.status = 'failed' AND x.completed_at > coalesce(json_extract(t.payload_json, '$.snoozedAt'), '')
             FROM orchestration_v2_projection_runs x WHERE x.thread_id = t.thread_id AND {LAST}), 0)
         FROM orchestration_v2_projection_threads t
         WHERE {among} AND deleted_at IS NULL AND archived_at IS NULL AND {snoozed}",
        indexed("settledAt"),
        indexed("lineage.relationshipToParent")
    ))?;
    let found = threads.query_map([known.asleep.take()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))?;
    let found = found.collect::<Result<Vec<_>>>()?;
    known.asleep = Some(list(found.iter().map(|f| &f.0)));
    Ok(found.iter().filter(|(id, asleep)| *asleep && people.iter().all(|p| p.id != *id)).count())
}

/// When the last routine started. T3 Code has some tens of them at most.
fn routine(db: &Db) -> Result<i64> {
    let mut last = db.prepare("SELECT coalesce(unixepoch(max(last_run_at)), 0) FROM scheduled_tasks")?;
    last.query_row([], |r| r.get(0))
}

/// What T3 Code says about a thread, on this Mac or on a linked machine.
pub struct Facts<'a> {
    /// How its last run ended.
    pub status: &'a str,
    /// It has a question for you, since this time.
    pub asked: Option<i64>,
    pub running: bool,
    pub settled: bool,
    /// You sent it to sleep in T3 Code, and nothing woke it up.
    pub snoozed: bool,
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

/// The state of a thread and when it began, or none when it has no place in the office. `since` is
/// the time of its run, and `act` says what a running thread does.
pub fn state(
    facts: Facts,
    since: i64,
    interns: &[Intern],
    act: impl FnOnce() -> Result<Act>,
) -> Result<Option<(State, i64)>> {
    let Facts { status, asked, running, settled, snoozed, recent, unread, job, in_line, nap } = facts;
    let own = asked.filter(|_| !snoozed && (running || !settled));
    if let Some(asked) = own.into_iter().chain(interns.iter().filter(|i| i.needs_you).map(|i| i.since)).min() {
        return Ok(Some((State::NeedsYou, asked)));
    }
    let team = interns.iter().any(|i| i.ended.is_none());
    if snoozed && status == "waiting" && !team {
        return Ok(None); // It waits for an answer, and you said: later.
    }
    let state = if running {
        State::Working(act()?)
    } else if team {
        State::Working(Act::Meet)
    } else if job {
        State::Working(Act::Wait)
    } else if let Some(until) = nap.filter(|_| !settled && !snoozed) {
        State::Napping(until)
    } else if in_line {
        State::Working(Act::Wait)
    } else if settled || snoozed || !recent {
        return Ok(None);
    } else {
        match status {
            "completed" => State::Done { unread },
            "failed" => State::Failed,
            _ => return Ok(None), // You stopped it: no need to tell you.
        }
    };
    Ok(Some((state, since)))
}

/// Names and colours of the accounts, as set in T3 Code. Nothing else in its settings is used.
fn accounts(db: &Db, settings: &str) -> Result<Vec<Account>> {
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
    use rusqlite::Connection;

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

    /// The columns that the queries use, with the names that T3 Code 0.1.17 gives them.
    const TABLES: &str = "
        CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT PRIMARY KEY, title TEXT, default_provider TEXT,
          provider_instance_id TEXT, created_at TEXT, updated_at TEXT, archived_at TEXT, deleted_at TEXT, payload_json TEXT);
        CREATE TABLE orchestration_v2_projection_runs (run_id TEXT PRIMARY KEY, thread_id TEXT, ordinal INTEGER,
          status TEXT, requested_at TEXT, completed_at TEXT, payload_json TEXT);
        CREATE TABLE orchestration_v2_projection_subagents (subagent_id TEXT PRIMARY KEY, thread_id TEXT, parent_node_id TEXT,
          provider TEXT, child_thread_id TEXT, status TEXT, started_at TEXT, updated_at TEXT, payload_json TEXT,
          provider_instance_id TEXT);
        CREATE TABLE orchestration_v2_projection_runtime_requests (thread_id TEXT, status TEXT,
          kind TEXT, created_at TEXT);
        CREATE TABLE orchestration_v2_projection_provider_threads (thread_id TEXT, payload_json TEXT);
        CREATE TABLE orchestration_v2_projection_turn_items (thread_id TEXT, run_id TEXT, ordinal INTEGER, type TEXT,
          status TEXT, payload_json TEXT);
        CREATE TABLE scheduled_tasks (last_run_at TEXT);";

    struct Desk(Db);

    impl Desk {
        fn new() -> Self {
            let db = Connection::open_in_memory().unwrap();
            db.execute_batch(TABLES).unwrap();
            Self(db.into())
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
            self.ask_for(thread, status, "user_input", "-1 seconds");
        }

        fn ask_for(&self, thread: &str, status: &str, kind: &str, ago: &str) {
            let sql = "INSERT INTO orchestration_v2_projection_runtime_requests VALUES (?, ?, ?, ?)";
            self.0.execute(sql, [thread, status, kind, &self.time(ago)]).unwrap();
        }

        fn jobs(&self, thread: &str, jobs: &str) {
            let payload = format!(r#"{{"pendingBackgroundTasks":{jobs}}}"#);
            self.0
                .execute("INSERT INTO orchestration_v2_projection_provider_threads VALUES (?, ?)", [thread, &payload])
                .unwrap();
        }

        fn person(&self, id: &str) -> Option<Person> {
            read(&self.0, &mut Known::default()).unwrap().people.into_iter().find(|p| p.id == id)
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
    fn who_is_snoozed_goes_home_until_something_new_happens() {
        let d = Desk::new();
        let nap = |until: &str| {
            format!(r#"{{"snoozedAt":"{}","snoozedUntil":"{until}-01-01T00:00:00.000Z"}}"#, d.time("-10 minutes"))
        };
        let (asleep, over) = (nap("2999"), nap("2001"));
        d.thread("done", "completed", "-5 minutes", &asleep);
        d.thread("failed before", "failed", "-15 minutes", &asleep);
        d.thread("asked before", "waiting", "-20 minutes", &asleep);
        d.ask_for("asked before", "pending", "user_input", "-20 minutes");
        for id in ["done", "failed before", "asked before"] {
            assert_eq!(d.state(id), None, "{id}");
        }
        d.thread("works", "running", "-1 seconds", &asleep);
        assert_eq!(d.state("works"), Some(State::Working(Act::Think)));
        d.thread("failed after", "failed", "-5 minutes", &asleep);
        assert_eq!(d.state("failed after"), Some(State::Failed));
        d.thread("asked after", "waiting", "-20 minutes", &asleep);
        d.ask_for("asked after", "pending", "user_input", "-5 minutes");
        d.thread("permission", "waiting", "-20 minutes", &asleep);
        d.ask_for("permission", "pending", "command", "-20 minutes");
        for id in ["asked after", "permission"] {
            assert_eq!(d.state(id), Some(State::NeedsYou), "{id}");
        }
        d.thread("awake", "completed", "-5 minutes", &over);
        assert_eq!(d.state("awake"), Some(State::Done { unread: true }));
        // At home: the first three, and not a thread that is settled, or an intern.
        d.thread("settled", "completed", "-5 minutes", &asleep.replace('{', r#"{"settledAt":"x","#));
        let intern = asleep.replace('{', r#"{"lineage":{"relationshipToParent":"subagent"},"#);
        d.thread("intern", "completed", "-5 minutes", &intern);
        // It failed after you snoozed it, so it is awake, but that is so long ago that nobody is here.
        let long = format!(r#"{{"snoozedAt":"{}","snoozedUntil":"2999-01-01T00:00:00.000Z"}}"#, d.time("-9 hours"));
        d.thread("failed long ago", "failed", "-5 hours", &long);
        assert_eq!(d.state("failed long ago"), None);
        assert_eq!(
            super::asleep(&d.0, &read(&d.0, &mut Known::default()).unwrap().people, &mut Known::default()),
            Ok(3)
        );
    }

    #[test]
    fn a_short_look_finds_the_same_as_a_look_at_all() {
        let d = Desk::new();
        let mut known = Known::default();
        let mut look = |what: &str| {
            let [short, all] = [&mut known, &mut Known::default()].map(|known| {
                let snapshot = read(&d.0, known).unwrap();
                (super::asleep(&d.0, &snapshot.people, known).unwrap(), snapshot.people)
            });
            assert_eq!(short, all, "{what}");
            (short.0, short.1.iter().flat_map(|p| &p.interns).count())
        };
        let nap = r#"{"snoozedAt":"2026-12-07T00:00:00.000Z","snoozedUntil":"2999-01-01T00:00:00.000Z"}"#;
        let set = |thread: &str, what: &str| {
            let sql =
                format!("UPDATE orchestration_v2_projection_threads SET {what}, updated_at = ?2 WHERE thread_id = ?1");
            d.0.execute(&sql, [thread, &d.time("-0 seconds")]).unwrap();
        };
        d.thread("boss", "completed", "-3 hours", "{}");
        d.intern("quiet", "boss", "root", "running", "-1 hours");
        d.thread("home", "completed", "-9 hours", nap);
        assert_eq!(look("the first look"), (1, 1));
        assert_eq!(look("no change"), (1, 1));
        d.intern("new", "boss", "root", "running", "-1 seconds");
        d.thread("later", "completed", "-9 hours", "{}");
        set("later", &format!("payload_json = '{nap}'"));
        assert_eq!(look("one more of both"), (2, 2));
        d.0.execute(
            "UPDATE orchestration_v2_projection_subagents SET status = 'completed' WHERE subagent_id = 'quiet'",
            [],
        )
        .unwrap();
        set("home", "payload_json = '{}'");
        set("later", "archived_at = 'x'");
        assert_eq!(look("back to one"), (0, 1));
        let soon = d.time("+0.5 seconds");
        d.thread("nap", "completed", "-9 hours", &nap.replace("2999-01-01T00:00:00.000Z", &soon));
        set("nap", "title = 'Short'");
        assert_eq!(look("a short nap"), (1, 1));
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(look("no change, but it is over"), (0, 1));
    }

    #[test]
    fn the_last_routine_counts() {
        let d = Desk::new();
        assert_eq!(routine(&d.0), Ok(0), "no routines");
        let add = "INSERT INTO scheduled_tasks VALUES (?)";
        d.0.execute(add, [None::<String>]).unwrap();
        assert_eq!(routine(&d.0), Ok(0), "it never ran");
        for ago in ["-9 minutes", "-2 minutes", "-5 hours"] {
            d.0.execute(add, [d.time(ago)]).unwrap();
        }
        assert!((119..=121).contains(&(crate::unix_now() - routine(&d.0).unwrap())));
    }

    #[test]
    fn a_state_knows_when_it_began() {
        let d = Desk::new();
        let now = crate::unix_now();
        let ago = |id: &str| (now - d.person(id).unwrap().since + 30) / 60;
        d.thread("busy", "running", "-5 minutes", "{}");
        d.thread("done", "completed", "-7 minutes", "{}");
        d.thread("asks", "running", "-9 minutes", "{}");
        d.ask_for("asks", "pending", "user_input", "-3 minutes");
        assert_eq!((ago("busy"), ago("done"), ago("asks")), (6, 7, 3), "a run starts one minute before");
        d.thread("boss", "running", "-9 minutes", "{}");
        d.intern("a", "boss", "root", "running", "-1 minutes");
        d.ask_for("child-a", "pending", "user_input", "-2 minutes");
        assert_eq!(ago("boss"), 2, "the question of its intern");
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
        t3.execute_batch(
            "INSERT INTO orchestration_v2_projection_runtime_requests VALUES ('x', 'pending', 'user_input', '')",
        )
        .unwrap();
        assert!(source.poll().unwrap().is_some());
        // What T3 Code does to compact its file: this fails when somebody has the file open.
        t3.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE; VACUUM").unwrap();
        let mode: String = t3.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "delete");
        assert!(source.poll().unwrap().is_some(), "it opens the new file");
        std::fs::remove_dir_all(home).unwrap();
    }
}
