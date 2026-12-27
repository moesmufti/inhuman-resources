//! How many tokens the work took: in the last 24 hours, and since the first day.
//!
//! T3 Code counts them when you open its Usage page, and keeps that count in files next to its
//! state: a time and some numbers for each answer, without any text. This adds them up as that page
//! does. After the last visit to the page, it adds the turns that ended since then, from the state
//! file. Older turns do not count from there: T3 Code before December 2026 gave some of them the
//! total of all turns before it. The linked machines count for themselves, and `far` reads what the
//! app got from them: a number for each day.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::Result;

use crate::draw::hash;
use crate::feed::Db;

const DAY: i64 = 86400;
/// The board is for a glance: twice per minute is enough.
const REST: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tokens {
    /// In the last 24 hours.
    pub day: u64,
    pub all: u64,
    /// The time of the first ones, in Unix seconds.
    pub since: i64,
}

/// Tokens of a linked machine, and the time in which it spent them.
#[derive(Clone, PartialEq, Debug)]
pub struct Spent {
    pub from: i64,
    pub to: i64,
    pub tokens: u64,
}

impl Spent {
    /// The part of them after this moment. It does not know more than the time of all of them.
    fn after(&self, start: i64) -> u64 {
        match self.to - self.from {
            _ if self.to <= start => 0,
            long if self.from < start && long > 0 => {
                (self.tokens as f64 * (self.to - start) as f64 / long as f64) as u64
            }
            _ => self.tokens,
        }
    }
}

/// A number as somebody writes it on a board: three digits and a letter.
pub fn short(n: u64) -> String {
    let (mut value, mut units) = (n as f64, ["K", "M", "B", "T"].into_iter());
    let mut unit = "";
    while value >= 999.5
        && let Some(next) = units.next()
    {
        (value, unit) = (value / 1000.0, next);
    }
    match value {
        _ if unit.is_empty() => n.to_string(),
        ..9.995 => format!("{value:.2}{unit}"),
        ..99.95 => format!("{value:.1}{unit}"),
        _ => format!("{value:.0}{unit}"),
    }
}

/// What T3 Code counted, up to its last look.
#[derive(Default, Debug)]
struct Count {
    all: u64,
    since: i64,
    until: i64,
    /// Time and number of the ones in the last 24 hours.
    recent: Vec<(i64, u64)>,
}

pub struct Counter {
    home: PathBuf,
    files: Files,
    count: Option<Count>,
    last: Option<Tokens>,
    read_at: Option<Instant>,
}

impl Counter {
    pub fn new(home: &Path) -> Self {
        Self { home: home.into(), files: Files::default(), count: None, last: None, read_at: None }
    }

    /// Read the count again when T3 Code changed it. This can take a third of a second, so do it
    /// while the state file is closed.
    pub fn look(&mut self, now: i64) {
        if self.read_at.is_some_and(|t| t.elapsed() < REST) {
            return;
        }
        self.read_at = None;
        let files = Files::of(&self.home);
        if files != self.files {
            self.count = files.count(now);
            self.files = files;
        }
    }

    /// The count, the turns after it, and what the linked machines spent. None until T3 Code counted
    /// for the first time.
    pub fn read(&mut self, db: &Db, now: i64, far: &[Spent]) -> Option<Tokens> {
        if self.read_at.is_none() {
            // A turn that it cannot read costs the board, not the office.
            self.last = self.count.as_ref().and_then(|c| total(c, db, now).ok());
            for spent in far {
                let Some(tokens) = &mut self.last else { break };
                tokens.all += spent.tokens;
                tokens.day += spent.after(now - DAY);
                tokens.since = tokens.since.min(spent.from);
            }
            self.read_at = Some(Instant::now());
        }
        self.last
    }
}

/// A file with a count: its size and time change when T3 Code writes it.
type Stamp = Option<(PathBuf, u64, SystemTime)>;

/// The newest format of each, when there are more.
#[derive(Default, PartialEq)]
struct Files {
    /// The count of the transcripts.
    scan: Stamp,
    /// What changed since T3 Code wrote that large file.
    changes: Stamp,
    /// The count of the Cursor account.
    cursor: Stamp,
}

impl Files {
    fn of(home: &Path) -> Self {
        let names = std::fs::read_dir(home).into_iter().flatten().flatten();
        let names: Vec<String> = names.filter_map(|f| f.file_name().into_string().ok()).collect();
        let about = |name: String| {
            let file = home.join(name);
            let about = std::fs::metadata(&file).ok()?;
            Some((file, about.len(), about.modified().ok()?))
        };
        let newest = |kind: &str| {
            let version = |name: &String| name.strip_prefix(kind)?.strip_suffix(".json")?.parse::<u32>().ok();
            names.iter().filter_map(version).max().map(|v| format!("{kind}{v}.json"))
        };
        let scan = newest("usage-scan-cache-v");
        Self {
            changes: scan.as_ref().and_then(|name| about(format!("{name}.changes"))),
            scan: scan.and_then(about),
            cursor: newest("usage-cursor-account-cache-v").and_then(about),
        }
    }

    fn count(&self, now: i64) -> Option<Count> {
        let scan = self.scan.as_ref()?;
        // Changes from before the large file are in it.
        let changes = self.changes.as_ref().filter(|f| f.2 >= scan.2);
        let until = changes.unwrap_or(scan).2.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
        let mut sum = Sum { count: Count { until, since: i64::MAX, ..Count::default() }, now, ..Sum::default() };
        // One answer is about 160 bytes. To make room at once takes less memory than to grow.
        sum.seen.reserve(scan.1 as usize / 200);
        for (file, ..) in changes.into_iter().chain([scan]).chain(&self.cursor) {
            Json { input: BufReader::with_capacity(1 << 16, File::open(file).ok()?), text: vec![] }.usage(&mut sum)?;
        }
        (sum.count.all > 0).then_some(sum.count)
    }
}

#[derive(Default)]
struct Sum {
    count: Count,
    now: i64,
    /// An answer can be in more than one transcript, for example when you continue a session.
    seen: HashSet<u64>,
    /// The transcripts so far: the changes come first, and win from the large file.
    paths: HashSet<u64>,
}

impl Sum {
    /// One answer: its time in milliseconds, its id, and the tokens in, from the cache, to the cache, out.
    fn add(&mut self, r: &Answer) {
        let id = r.id.unwrap_or_else(|| hash(&format!("{:?}", (r.at, r.tokens, r.thought))));
        if !self.seen.insert(id) {
            return;
        }
        let (at, tokens) = (r.at / 1000, r.tokens.iter().sum());
        self.count.all += tokens;
        self.count.since = self.count.since.min(at);
        if at > self.now - DAY {
            self.count.recent.push((at, tokens));
        }
    }
}

fn total(count: &Count, db: &Db, now: i64) -> Result<Tokens> {
    let day = count.recent.iter().filter(|r| r.0 > now - DAY).map(|r| r.1).sum();
    let mut tokens = Tokens { day, all: count.all, since: count.since };
    let mut turns = db.prepare(
        "SELECT coalesce(unixepoch(p.started_at), 0), unixepoch(p.completed_at),
                coalesce(json_extract(p.payload_json, '$.turnTokenUsage.inputTokens'), 0)
                + coalesce(json_extract(p.payload_json, '$.turnTokenUsage.outputTokens'), 0)
                -- The interns that the provider started itself.
                + coalesce(json_extract(p.payload_json, '$.turnTokenUsage.otherUsage.inputTokens'), 0)
                + coalesce(json_extract(p.payload_json, '$.turnTokenUsage.otherUsage.outputTokens'), 0)
         FROM orchestration_v2_projection_threads t
         CROSS JOIN orchestration_v2_projection_provider_turns p ON p.thread_id = t.thread_id
         -- An index has this time, but not the rest. So this does not read all threads.
         WHERE t.rowid IN (SELECT rowid FROM orchestration_v2_projection_threads
             WHERE updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', ?1, 'unixepoch'))
           AND p.completed_at > strftime('%Y-%m-%dT%H:%M:%fZ', ?1, 'unixepoch')
           -- T3 Code counts these in files of their own, at other moments. Cursor is in the count already.
           AND coalesce(json_extract(p.payload_json, '$.nativeTurnRef.driver'), '')
             NOT IN ('cursor', 'opencode', 'antigravity')",
    )?;
    let mut rows = turns.query([count.until])?;
    while let Some(r) = rows.next()? {
        let turn = Spent { from: r.get(0)?, to: r.get(1)?, tokens: r.get::<_, i64>(2)?.max(0) as u64 };
        // T3 Code counted the first part of a turn that ran at that moment, so take the part after it.
        tokens.all += turn.after(count.until);
        tokens.day += turn.after(count.until.max(now - DAY));
    }
    Ok(tokens)
}

// ── The files of T3 Code ────────────────────────────────────

#[derive(Default)]
struct Answer {
    at: i64,
    id: Option<u64>,
    tokens: [u64; 4],
    thought: u64,
}

/// Reads JSON from front to back, and keeps nothing: the file can be larger than 100 MB.
struct Json<R> {
    input: R,
    /// The last text or number.
    text: Vec<u8>,
}

impl<R: BufRead> Json<R> {
    /// All answers in the count of T3 Code: in "r" and "t" for each transcript, and in "records" for
    /// each Cursor account. None when it is not such a file.
    fn usage(&mut self, sum: &mut Sum) -> Option<()> {
        self.object(|j| match &j.text[..] {
            b"files" => j.object(|j| {
                let new = sum.paths.insert(hash(&String::from_utf8_lossy(&j.text)));
                if new { j.answers(sum) } else { j.skip() }
            }),
            b"accounts" => j.object(|j| j.answers(sum)),
            _ => j.skip(),
        })
    }

    fn answers(&mut self, sum: &mut Sum) -> Option<()> {
        self.object(|j| match &j.text[..] {
            b"r" | b"t" | b"records" => j.list(|j, _| {
                let (mut answer, mut copies) = (Answer::default(), false);
                j.list(|j, column| {
                    let kind = j.peek()?;
                    j.skip()?;
                    let number = || std::str::from_utf8(&j.text).ok()?.parse::<f64>().ok();
                    match column {
                        // A fork of a session: the transcript that has these answers, and their places in it.
                        0 if kind == b'"' => copies = true,
                        0 => answer.at = number()? as i64,
                        3..7 => answer.tokens[column - 3] = number()? as u64,
                        // For Cursor this is the price, which can be empty.
                        7 => answer.thought = number().unwrap_or(0.0) as u64,
                        8 if kind == b'"' => answer.id = Some(hash(&String::from_utf8_lossy(&j.text))),
                        _ => {}
                    }
                    Some(())
                })?;
                if !copies {
                    sum.add(&answer);
                }
                Some(())
            }),
            _ => j.skip(),
        })
    }

    /// The next byte that is not a space. It stays there.
    fn peek(&mut self) -> Option<u8> {
        loop {
            let byte = *self.input.fill_buf().ok()?.first()?;
            if !byte.is_ascii_whitespace() {
                return Some(byte);
            }
            self.input.consume(1);
        }
    }

    fn take(&mut self, byte: u8) -> Option<()> {
        (self.peek()? == byte).then(|| self.input.consume(1))
    }

    /// `each` reads the value of one key, which is in `text`.
    fn object(&mut self, mut each: impl FnMut(&mut Self) -> Option<()>) -> Option<()> {
        self.items(b'{', b'}', |j, _| {
            j.string()?;
            j.take(b':')?;
            each(j)
        })
    }

    fn list(&mut self, each: impl FnMut(&mut Self, usize) -> Option<()>) -> Option<()> {
        self.items(b'[', b']', each)
    }

    fn items(&mut self, open: u8, close: u8, mut each: impl FnMut(&mut Self, usize) -> Option<()>) -> Option<()> {
        self.take(open)?;
        for n in 0.. {
            if self.peek()? == close {
                break;
            }
            if n > 0 {
                self.take(b',')?;
            }
            each(self, n)?;
        }
        self.take(close)
    }

    /// Go past a value. A text or a number stays in `text`.
    fn skip(&mut self) -> Option<()> {
        let mut deep = 0;
        loop {
            match self.peek()? {
                b'"' => self.string()?,
                b'{' | b'[' => {
                    self.input.consume(1);
                    deep += 1;
                }
                b'}' | b']' if deep > 0 => {
                    self.input.consume(1);
                    deep -= 1;
                }
                b',' | b':' if deep > 0 => {
                    self.input.consume(1);
                    continue;
                }
                b'-' | b'+' | b'0'..=b'9' | b'a'..=b'z' => {
                    self.text.clear();
                    while let Some(&b) = self.input.fill_buf().ok()?.first()
                        && (b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.'))
                    {
                        self.text.push(b);
                        self.input.consume(1);
                    }
                }
                _ => return None,
            }
            if deep == 0 {
                return Some(());
            }
        }
    }

    /// A text between quotes, with its escapes as they are.
    fn string(&mut self) -> Option<()> {
        self.take(b'"')?;
        self.text.clear();
        let mut escaped = false;
        loop {
            let byte = *self.input.fill_buf().ok()?.first()?;
            self.input.consume(1);
            match byte {
                b'"' if !escaped => return Some(()),
                _ => escaped = byte == b'\\' && !escaped,
            }
            self.text.push(byte);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_gets_three_digits_and_a_letter() {
        let all =
            [0, 999, 1000, 9_994, 9_996, 99_949, 99_960, 999_499, 999_500, 1_234_567_890, 86_900_000_000, u64::MAX];
        let text =
            ["0", "999", "1.00K", "9.99K", "10.0K", "99.9K", "100K", "999K", "1.00M", "1.23B", "86.9B", "18446744T"];
        assert_eq!(all.map(short), text);
    }

    const NOW: i64 = 1_800_000_000;

    /// A folder with the files of T3 Code. `until` is the time of the last count.
    fn home(name: &str, until: i64, files: &[(&str, &str)]) -> PathBuf {
        let home = std::env::temp_dir().join(format!("inhuman-resources-cursor-scan-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        for (file, text) in files {
            std::fs::write(home.join(file), text).unwrap();
            let time = UNIX_EPOCH + Duration::from_secs(until as u64);
            File::options().write(true).open(home.join(file)).unwrap().set_modified(time).unwrap();
        }
        home
    }

    fn turns(turns: &[(i64, i64, &str)]) -> Db {
        let db: Db = rusqlite::Connection::open_in_memory().unwrap().into();
        db.execute_batch(
            "CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT PRIMARY KEY, updated_at TEXT);
             CREATE TABLE orchestration_v2_projection_provider_turns (thread_id TEXT, started_at TEXT, completed_at TEXT,
               payload_json TEXT);
             INSERT INTO orchestration_v2_projection_threads VALUES ('t', '2999-01-01T00:00:00.000Z');",
        )
        .unwrap();
        for (from, to, usage) in turns {
            let sql = "INSERT INTO orchestration_v2_projection_provider_turns VALUES ('t',
                         strftime('%Y-%m-%dT%H:%M:%fZ', ?1, 'unixepoch'), strftime('%Y-%m-%dT%H:%M:%fZ', nullif(?2, 0), 'unixepoch'), ?3)";
            db.execute(sql, (from, to, format!(r#"{{"turnTokenUsage":{usage}}}"#))).unwrap();
        }
        db
    }

    /// An answer with this id, so many seconds ago.
    fn answer(ago: i64, id: &str, tokens: [u64; 4]) -> String {
        let [a, b, c, d] = tokens;
        format!("[{},0,0,{a},{b},{c},{d},5,{id},null,0,null]", (NOW - ago) * 1000)
    }

    fn file(path: &str, answers: &[String]) -> String {
        format!(
            r#""{path}":{{"s":-1,"p":"claude","r":[{}],"t":[],"mr":0,"cs":{{"r":"\\\"]}}","n":[1.5e3,null]}}}}"#,
            answers.join(",")
        )
    }

    #[test]
    fn it_counts_each_answer_one_time() {
        let old = answer(3 * DAY, "\"a\"", [1, 2, 3, 4]);
        let nameless = answer(9 * DAY, "null", [0, 0, 0, 100]);
        let files = [
            file("one", &[old.clone(), answer(60, "\"b\"", [1000, 0, 0, 0]), nameless.clone()]),
            file("two", &[old, nameless, answer(DAY + 1, "\"c\"", [0, 20_000, 0, 0])]),
            file("three", &[answer(60, "\"old\"", [7_777_777, 0, 0, 0])]),
        ];
        let scan = format!(r#"{{"files":{{{}}},"version":21,"models":["r"]}}"#, files.join(","));
        // T3 Code read the third file again after it wrote the large file.
        let changes = format!(r#"{{"files":{{{}}}}}"#, file("three", &[answer(30, "\"d\"", [0, 0, 300_000, 0])]));
        let price = answer(10, "\"e\"", [0, 0, 0, 5_000_000]).replace(",5,", ",null,");
        let cursor =
            format!(r#"{{"version":2,"strings":["x"],"accounts":{{"k":{{"sinceMs":0,"records":[{price}]}}}}}}"#);
        let home = home(
            "count",
            NOW - 5,
            &[
                ("usage-scan-cache-v9.json", "an old format"),
                ("usage-scan-cache-v21.json", &scan),
                ("usage-scan-cache-v21.json.changes", &changes),
                ("usage-cursor-account-cache-v2.json", &cursor),
            ],
        );
        let mut counter = Counter::new(&home);
        counter.look(NOW);
        let tokens = counter.read(&turns(&[]), NOW, &[]);
        assert_eq!(tokens, Some(Tokens { day: 5_301_000, all: 5_321_110, since: NOW - 9 * DAY }));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_fork_names_the_answers_that_it_shares() {
        let first = [answer(60, "\"a\"", [1, 2, 3, 4]), answer(50, "\"b\"", [100, 0, 0, 0])];
        // The place of the answers in the other transcript, and then one of its own.
        let fork = [r#"["one",0,2]"#.to_owned(), answer(40, "\"c\"", [1000, 0, 0, 0])];
        let fork = file("two", &fork).replace(r#""t":[]"#, r#""session":0,"t":[]"#);
        let scan = format!(r#"{{"files":{{{},{fork}}},"version":23}}"#, file("one", &first));
        let home = home("fork", NOW, &[("usage-scan-cache-v23.json", &scan)]);
        let mut counter = Counter::new(&home);
        counter.look(NOW);
        let tokens = counter.read(&turns(&[]), NOW, &[]);
        assert_eq!(tokens, Some(Tokens { day: 1110, all: 1110, since: NOW - 60 }));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn turns_after_the_last_count_come_on_top() {
        let scan = format!(r#"{{"files":{{{}}}}}"#, file("one", &[answer(2 * DAY, "\"a\"", [1, 0, 0, 0])]));
        let home = home("turns", NOW - DAY - 100, &[("usage-scan-cache-v21.json", &scan)]);
        let usage = |n: i64| format!(r#"{{"inputTokens":{n},"cachedInputTokens":{n},"outputTokens":0}}"#);
        let db = turns(&[
            (
                NOW - 500,
                NOW - 400,
                r#"{"inputTokens":10,"outputTokens":20,"otherUsage":{"inputTokens":300,"outputTokens":400}}"#,
            ),
            (NOW - 300, NOW - 200, "null"),
            (NOW - 100, 0, &usage(1)),                          // It still runs.
            (NOW - 3 * DAY, NOW - 2 * DAY, &usage(1_000_000)),  // It is in the count.
            (NOW - DAY - 200, NOW - DAY + 200, &usage(40_000)), // Three quarters after the count, one half in this day.
        ]);
        let mut counter = Counter::new(&home);
        let tokens = Some(Tokens { day: 20_730, all: 30_731, since: NOW - 2 * DAY });
        db.execute("INSERT INTO orchestration_v2_projection_provider_turns SELECT thread_id, started_at, completed_at,
                      json_set(payload_json, '$.nativeTurnRef.driver', 'cursor') FROM orchestration_v2_projection_provider_turns", []).unwrap();
        counter.look(NOW);
        assert_eq!(counter.read(&db, NOW, &[]), tokens);
        db.execute_batch("DELETE FROM orchestration_v2_projection_provider_turns").unwrap();
        assert_eq!(counter.read(&db, NOW, &[]), tokens, "not again within half a minute");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn the_linked_machines_come_on_top() {
        let scan = format!(r#"{{"files":{{{}}}}}"#, file("one", &[answer(60, "\"a\"", [1, 0, 0, 0])]));
        let home = home("far", NOW, &[("usage-scan-cache-v21.json", &scan)]);
        let spent = |from: i64, to: i64, tokens| Spent { from: NOW - from, to: NOW - to, tokens };
        // An old day, a day of which a quarter is in the last 24 hours, and the part of today until the count.
        let far =
            [spent(9 * DAY, 8 * DAY, 1_000_000), spent(DAY * 7 / 4, DAY * 3 / 4, 40_000), spent(DAY * 3 / 4, 0, 500)];
        let mut counter = Counter::new(&home);
        counter.look(NOW);
        let tokens = counter.read(&turns(&[]), NOW, &far);
        assert_eq!(tokens, Some(Tokens { day: 10_501, all: 1_040_501, since: NOW - 9 * DAY }));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn no_board_without_a_count_that_it_can_read() {
        for (name, files) in [
            ("none", &[][..]),
            ("bad", &[("usage-scan-cache-v21.json", r#"{"files":{"one":{"r":[[1,2"#)][..]),
            ("empty", &[("usage-scan-cache-v21.json", r#"{"files":{}}"#)][..]),
        ] {
            let home = home(name, NOW, files);
            let mut counter = Counter::new(&home);
            counter.look(NOW);
            assert_eq!(counter.read(&turns(&[]), NOW, &[]), None, "{name}");
            std::fs::remove_dir_all(home).unwrap();
        }
    }
}
