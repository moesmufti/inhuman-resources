//! Who works on the linked machines of T3 Code.
//!
//! Their threads are in the state files of those machines, not on this Mac. But the T3 Code app
//! shows them, and for a fast start it keeps a copy of each list in the store of its window
//! (IndexedDB), at most ten seconds old. This reads that copy as plain files: no network, no
//! lock, no write. The store is a LevelDB folder with Snappy blocks, and a large value is a file
//! of its own. From a list it takes what `feed` takes from the state file, and from the settings
//! of a machine the names and the colours of its accounts. The settings also have the last
//! usage limits that each provider reported, including those on this Mac. The app also keeps what
//! its Usage page got from each machine: the tokens of each day.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use rusqlite::{Connection, Result};

use crate::feed::peers;
use crate::feed::{self, Account, Act, Facts, Intern, LINGER, Limit, Period, Person, TITLE};
use crate::tokens::Spent;

/// Name, size and time of the files of the store: they change when the app writes.
pub type Stamp = Vec<(OsString, u64, Option<SystemTime>)>;
/// A record of the store: its key, its place in the order of the writes, and its value when
/// the app did not delete it.
type Record = (Vec<u8>, u64, Option<Vec<u8>>);
type Newest<'a> = HashMap<&'a [u8], (u64, Option<&'a [u8]>)>;
/// The id of a machine, and the text of a document that the app keeps about it.
type Document = (String, Rc<str>);
/// Also how many threads you snoozed.
type Seen = (Vec<Person>, Vec<Account>, Vec<Limit>, usize);

/// The name of a usage overview in the store, after the id of its machine.
const OVERVIEW: &str = ":v1:[\"environment-data:server:usage-summary\"";

pub struct Far {
    /// The folder of the T3 Code app.
    app: PathBuf,
    /// The id that T3 Code gave this Mac. Its own threads come from the state file.
    pub here: String,
    stamp: Stamp,
    /// The files of the store, and the time of its folder: that changes when a file comes or goes.
    names: (Option<SystemTime>, Vec<OsString>),
    /// A table never changes, so one look at each is enough.
    tables: HashMap<OsString, Vec<Record>>,
    logs: HashMap<OsString, Log>,
    /// The text of the documents, by their key and the places of their records in the order of the writes.
    texts: HashMap<(Vec<u8>, u64, u64), Rc<str>>,
    /// It could read all documents: if not, it tries again after each write of the app.
    complete: bool,
    /// The documents of now, with what they say.
    documents: Vec<(Document, Rc<Page>)>,
    /// The usage overviews that count, by their key and their place in the order of the writes.
    overviews: HashMap<(Vec<u8>, u64), Overview>,
    /// The tokens of the linked machines.
    pub spent: Vec<Spent>,
    /// What it knows about each machine, also about this Mac.
    pub machines: Vec<peers::Seen>,
    /// The T3 Code app runs: what it knows is new.
    pub runs: bool,
    seen: Seen,
}

/// The app only adds to the end of its log, so one look at each record is enough too.
#[derive(Default)]
struct Log {
    /// Where the last complete group of records ends.
    done: u64,
    /// The newest of these records.
    records: HashMap<Vec<u8>, (u64, Option<Vec<u8>>)>,
}

impl Log {
    /// Read what is new. Says if one of the records counts.
    fn read(&mut self, file: &Path) -> std::io::Result<bool> {
        let (mut bytes, mut found) = (vec![], vec![]);
        let mut file = File::open(file)?;
        file.seek(SeekFrom::Start(self.done))?;
        file.read_to_end(&mut bytes)?;
        self.done = records_of_log(&bytes, self.done, |key, at, value| keep(&mut found, key, at, value));
        let news = !found.is_empty();
        for (key, at, value) in found {
            let old = self.records.entry(key).or_default();
            if old.0 <= at {
                *old = (at, value);
            }
        }
        Ok(news)
    }
}

/// Of all records, only these say something about people or tokens.
fn keep(found: &mut Vec<Record>, key: &[u8], at: u64, value: Option<&[u8]>) {
    if wanted(key) || overview_name(key).is_some() {
        found.push((key.to_vec(), at, value.map(<[u8]>::to_vec)));
    }
}

impl Far {
    pub fn new(home: &Path) -> Self {
        let user = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let here = std::fs::read_to_string(home.join("environment-id")).unwrap_or_default();
        Self::at(user.join("Library/Application Support/t3code-v2"), here.trim())
    }

    fn at(app: PathBuf, here: &str) -> Self {
        let (stamp, names, tables, logs, texts, complete, documents) = Default::default();
        let (here, overviews, spent, seen) = (here.into(), HashMap::new(), vec![], Seen::default());
        let (machines, runs) = (vec![], false);
        Self {
            app,
            here,
            stamp,
            names,
            tables,
            logs,
            texts,
            complete,
            documents,
            overviews,
            spent,
            machines,
            runs,
            seen,
        }
    }

    fn store(&self) -> PathBuf {
        self.app.join("IndexedDB/t3code_app_0.indexeddb.leveldb")
    }

    pub fn stamp(&mut self) -> Stamp {
        let store = self.store();
        let time = std::fs::metadata(&store).and_then(|m| m.modified()).ok();
        // To open a folder costs more than to ask about each file in it.
        if time.is_none() || time != self.names.0 {
            let files = std::fs::read_dir(&store).ok().filter(|_| !self.here.is_empty());
            let names = files.into_iter().flatten().flatten().map(|f| f.file_name());
            let known = |name: &OsString| Path::new(name).extension().is_some_and(|e| e == "ldb" || e == "log");
            self.names = (time, names.filter(known).collect());
            self.names.1.sort();
        }
        let about = |name: &OsString| {
            // A table that it read completely does not change any more.
            if let Some(old) = self.stamp.iter().find(|s| s.0 == *name && self.tables.contains_key(name)) {
                return Some(old.clone());
            }
            let about = std::fs::metadata(store.join(name)).ok()?;
            Some((name.clone(), about.len(), about.modified().ok()))
        };
        self.names.1.iter().filter_map(about).collect()
    }

    /// The people and accounts of the linked machines, and limits for all machines.
    /// None of them when the T3 Code app does not run: its copy is old then. But the tokens that
    /// somebody spent stay spent. `stamp` is the one of this moment.
    pub fn read(&mut self, stamp: &Stamp) -> Seen {
        let seen = self.look(stamp);
        self.runs = runs(&self.app);
        if self.runs { seen } else { Seen::default() }
    }

    fn look(&mut self, stamp: &Stamp) -> Seen {
        let mut documents = None;
        if *stamp != self.stamp {
            documents = self.load(stamp);
            self.stamp.clone_from(stamp);
        }
        let documents = documents.unwrap_or_else(|| self.documents.iter().map(|d| d.0.clone()).collect::<Vec<_>>());
        // Most writes of the app are about one document, or about something else. But time alone changes
        // what a document says too.
        let now = crate::unix_now();
        let same = |a: &Document, b: &Document| a.0 == b.0 && (Rc::ptr_eq(&a.1, &b.1) || a.1 == b.1);
        let known = |d: &Document| {
            let old = self.documents.iter().find(|old| same(&old.0, d));
            old.filter(|old| old.1.until > now).cloned()
        };
        let known: Vec<_> = documents.iter().map(known).collect();
        if known.iter().any(Option::is_none) || documents.len() != self.documents.len() {
            let news = documents.iter().zip(&known).filter(|(_, known)| known.is_none()).map(|(d, _)| d);
            // One that it cannot read costs all of them.
            let mut pages = pages(news, &self.here).unwrap_or_default().into_iter();
            let page = |(d, known): (Document, Option<_>)| known.or_else(|| Some((d, Rc::new(pages.next()?))));
            let all: Option<Vec<_>> = documents.into_iter().zip(known).map(page).collect();
            self.complete &= all.is_some();
            self.documents = all.unwrap_or_default();
            self.seen = together(self.documents.iter().map(|d| (&d.0.0[..], &*d.1)), &self.here);
            self.machines = machines(self.documents.iter().map(|d| (&d.0.0[..], &*d.1)));
        }
        self.seen.clone()
    }

    /// The newest documents for each machine, or none when they are the same as before: the app writes
    /// much that is not about people or tokens.
    fn load(&mut self, stamp: &Stamp) -> Option<Vec<Document>> {
        let store = self.store();
        let (mut tables, mut logs) = (std::mem::take(&mut self.tables), std::mem::take(&mut self.logs));
        let count = tables.len() + logs.len();
        tables.retain(|name, _| stamp.iter().any(|s| s.0 == *name));
        logs.retain(|name, _| stamp.iter().any(|s| s.0 == *name));
        let mut news = !self.complete || tables.len() + logs.len() < count;
        // From a table that is not complete yet: the next time it looks there again.
        let mut fresh = vec![];
        for (name, ..) in stamp {
            let file = store.join(name);
            if file.extension().is_some_and(|e| e == "log") {
                news |= logs.entry(name.clone()).or_default().read(&file).unwrap_or(true);
            } else if !tables.contains_key(name) {
                news = true;
                let (bytes, mut found) = (std::fs::read(file).unwrap_or_default(), vec![]);
                match table(&bytes, |key, at, value| keep(&mut found, key, at, value)) {
                    Some(()) => _ = tables.insert(name.clone(), found),
                    None => fresh.extend(found),
                }
            }
        }
        if !news {
            (self.tables, self.logs) = (tables, logs);
            return None;
        }
        let mut newest = Newest::new();
        let old = tables.values().flatten().chain(&fresh).map(|(key, at, value)| (key, at, value));
        for (key, at, value) in old.chain(logs.values().flat_map(|l| &l.records).map(|(key, r)| (key, &r.0, &r.1))) {
            if newest.get(&key[..]).is_none_or(|old| old.0 < *at) {
                newest.insert(key, (*at, value.as_deref()));
            }
        }
        self.complete = true;
        self.count(&newest);
        let mut texts = std::mem::take(&mut self.texts);
        let mut documents = vec![];
        for (&key, &(at, value)) in newest.iter().filter(|(key, _)| wanted(key)) {
            let machine = wide(&key[6..], u16::from_be_bytes);
            // Only the configuration store (4) matters here. Skip the large local thread list.
            let Some(value) = value.filter(|_| key[3] == 1 && (machine != self.here || key[2] == 4)) else {
                continue;
            };
            let id = (key.to_vec(), at, newest.get(&files_of(key)[..]).map_or(0, |f| f.0));
            let read = || self.document(key, value, &newest).map(Rc::from);
            match texts.remove(&id).or_else(read) {
                Some(text) => {
                    self.texts.insert(id, text.clone());
                    documents.push((machine, text));
                }
                None => self.complete = false,
            }
        }
        (self.tables, self.logs) = (tables, logs);
        documents.sort();
        Some(documents)
    }

    /// Add up the usage overviews, as the Usage page does. The app keeps one for each period that
    /// somebody looked at, for 30 days at most. The newest one with a source counts for it, and an
    /// older one only for the days before that. So a source that two machines report, such as a
    /// Cursor account, counts one time.
    fn count(&mut self, newest: &Newest) {
        let all = newest.iter().filter(|(key, _)| key[3] == 1);
        let mut all: Vec<_> = all
            .filter_map(|(key, (at, value))| {
                let name = overview_name(key)?;
                let first = name.split_once(r#""sinceDay":""#)?.1.get(..10)?.to_owned();
                Some((*at, name.split_once(OVERVIEW)?.0.to_owned(), first, *key, (*value)?))
            })
            .collect();
        // This Mac comes first: all its tokens are in the count already.
        all.sort_by_key(|o| (o.1 != self.here, std::cmp::Reverse(o.0)));
        let mut old = std::mem::take(&mut self.overviews);
        // The first day so far of each machine, and of each source.
        let (mut machines, mut sources) = (HashMap::<String, String>::new(), HashMap::<String, String>::new());
        self.spent.clear();
        for (at, machine, first, key, value) in all {
            let here = machine == self.here;
            if machines.get(&machine).is_some_and(|m| !here && *m <= first) {
                continue;
            }
            let id = (key.to_vec(), at);
            // One that is not there yet: look again. But one that says something else stays as it is.
            let mut complete = true;
            let read = || {
                let text = self.document(key, value, newest);
                complete = text.is_some();
                overview(&text?).ok()
            };
            let found = old.remove(&id).or_else(read);
            self.complete &= complete;
            let Some(mut overview) = found else { continue };
            if here {
                overview.days = vec![];
            }
            let first = if here { String::new() } else { first };
            let mut ends: HashMap<&Place, Option<String>> = HashMap::new();
            // T3 Code can have tokens of a source that it could not read completely.
            let bare = overview.days.iter().map(|d| (&d.1, &[][..]));
            for (place, names) in overview.sources.iter().map(|(p, n)| (p, &n[..])).chain(bare) {
                if ends.contains_key(place) {
                    continue;
                }
                // The name of a computer can change, but this is the same folder.
                let own = [machine.as_str(), &place.0, &place.1].join("\0");
                let names = || names.iter().chain([&own]);
                let end = names().filter_map(|n| sources.get(n)).min().cloned();
                let begin = end.clone().map_or(first.clone(), |e| e.min(first.clone()));
                sources.extend(names().map(|n| (n.clone(), begin.clone())));
                ends.insert(place, end);
            }
            for (day, place, midnight, tokens) in &overview.days {
                if ends.get(place).and_then(Option::as_ref).is_none_or(|end| day < end) {
                    let from = 2 * midnight - crate::local(*midnight);
                    self.spent.push(Spent { from, to: overview.at.clamp(from, from + 86400), tokens: *tokens });
                }
            }
            machines.insert(machine, first);
            self.overviews.insert(id, overview);
        }
    }

    /// The text of a value. A large value is in a file, and a record next to it names that file.
    fn document(&self, key: &[u8], value: &[u8], newest: &Newest) -> Option<String> {
        let (database, files) = (key[1], newest.get(&files_of(key)[..]).and_then(|f| f.1));
        let mut value = Bytes(value);
        value.varint()?; // The version of the record.
        if !value.0.starts_with(&[0xFF, 0x11, 1]) {
            return string(value.0);
        }
        let mut files = Bytes(files?);
        files.byte()?;
        let number = files.varint()?;
        let file =
            format!("IndexedDB/t3code_app_0.indexeddb.blob/{database:x}/{:02x}/{number:04x}", number >> 8 & 0xFF);
        string(&std::fs::read(self.app.join(file)).ok()?)
    }
}

/// The key of the list of files that belongs to the key of a value.
fn files_of(key: &[u8]) -> Vec<u8> {
    [&key[..3], &[3], &key[4..]].concat()
}

/// Does the T3 Code app run? While it does, it has a link with its process number in its folder.
fn runs(app: &Path) -> bool {
    unsafe extern "C" {
        fn kill(process: i32, signal: i32) -> i32;
    }
    let link = std::fs::read_link(app.join("SingletonLock")).ok();
    let process = link.as_ref().and_then(|l| l.to_str()?.rsplit('-').next()?.parse::<i32>().ok());
    process.is_some_and(|p| p > 0 && unsafe { kill(p, 0) } == 0)
}

/// The key of a value (1), or of the list of its files (3), in a store that has the id of a
/// machine as its key: 36 letters of two bytes.
fn wanted(key: &[u8]) -> bool {
    key.len() == 78 && key[0] == 0 && matches!(key[3], 1 | 3) && key[4..6] == [1, 36]
}

/// The name in the key of a usage overview: the id of its machine, `OVERVIEW` and the period.
fn overview_name(key: &[u8]) -> Option<String> {
    let mut name = Bytes(key.get(5..).filter(|_| key[0] == 0 && matches!(key[3], 1 | 3) && key[4] == 1)?);
    name.varint()?;
    let kind = OVERVIEW.encode_utf16().flat_map(u16::to_be_bytes);
    let is_one = name.0.get(72..72 + 2 * OVERVIEW.len())?.iter().copied().eq(kind);
    is_one.then(|| wide(name.0, u16::from_be_bytes))
}

// ── The files of the store ──────────────────────────────────

/// Bytes that somebody else wrote: each step can find the end.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    /// A number with the low byte first.
    fn number(&mut self, bytes: usize) -> Option<usize> {
        Some(self.take(bytes)?.iter().rev().fold(0, |n, &b| n << 8 | b as usize))
    }

    /// A number in groups of seven bits, the low group first.
    fn varint(&mut self) -> Option<usize> {
        let mut n = 0;
        for shift in (0..63).step_by(7) {
            let b = self.byte()?;
            n |= (b as usize & 0x7F) << shift;
            if b < 0x80 {
                return Some(n);
            }
        }
        None
    }

    /// A length, and then that many bytes.
    fn part(&mut self) -> Option<&'a [u8]> {
        let length = self.varint()?;
        self.take(length)
    }
}

/// Snappy: a length, and then bytes as they are or copies of bytes that came before.
fn unsnap(packed: &[u8]) -> Option<Vec<u8>> {
    let mut b = Bytes(packed);
    let size = b.varint().filter(|&s| s <= 1 << 28)?;
    let mut out = Vec::with_capacity(size);
    while !b.0.is_empty() {
        let tag = b.byte()? as usize;
        let (length, back) = match tag & 3 {
            0 => {
                let length = if tag >> 2 < 60 { tag >> 2 } else { b.number((tag >> 2) - 59)? };
                out.extend_from_slice(b.take(length + 1)?);
                continue;
            }
            1 => (4 + (tag >> 2 & 7), (tag >> 5) << 8 | b.byte()? as usize),
            2 => ((tag >> 2) + 1, b.number(2)?),
            _ => ((tag >> 2) + 1, b.number(4)?),
        };
        let from = out.len().checked_sub(back).filter(|_| back > 0 && out.len() + length <= size)?;
        for i in from..from + length {
            out.push(out[i]);
        }
    }
    (out.len() == size).then_some(out)
}

const BLOCK: u64 = 32768;

/// The log has the newest writes: blocks of 32 KB with parts of groups of records. These are its bytes
/// from the end of a group at `from`. Says where the last complete group ends.
fn records_of_log(bytes: &[u8], from: u64, mut each: impl FnMut(&[u8], u64, Option<&[u8]>)) -> u64 {
    let (mut group, mut done, mut rest, mut start) = (vec![], from, bytes, from);
    while !rest.is_empty() {
        let (block, later) = rest.split_at(rest.len().min((BLOCK - start % BLOCK) as usize));
        let mut b = Bytes(block);
        while b.take(4).is_some() {
            let (Some(length), Some(kind)) = (b.number(2), b.byte()) else { break };
            let Some(part) = b.take(length).filter(|_| kind != 0) else { break };
            if kind <= 2 {
                group.clear(); // The only part, or the first one.
            }
            group.extend_from_slice(part);
            if kind == 1 || kind == 4 {
                done = start + (block.len() - b.0.len()) as u64;
                let mut g = Bytes(&group);
                let (Some(first), Some(count)) = (g.number(8), g.number(4)) else { continue };
                for at in 0..count {
                    let (Some(kind), Some(key)) = (g.byte(), g.part()) else { break };
                    let value = if kind == 1 { g.part() } else { None };
                    each(key, (first + at) as u64, value);
                }
            }
        }
        start += block.len() as u64;
        rest = later;
    }
    done
}

/// A table has older records: blocks of records, and at the end a block that says where they are.
fn table(file: &[u8], mut each: impl FnMut(&[u8], u64, Option<&[u8]>)) -> Option<()> {
    let mut end = Bytes(file.get(file.len().checked_sub(48)?..)?);
    end.varint()?;
    end.varint()?;
    let index = block(file, end.varint()?, end.varint()?)?;
    records(&index, |_, place| {
        let mut place = Bytes(place);
        let block = block(file, place.varint()?, place.varint()?)?;
        records(&block, |key, value| {
            // The key ends with the place in the order of the writes, and 1 for a value.
            let (key, end) = key.split_at_checked(key.len().checked_sub(8)?)?;
            let end = Bytes(end).number(8)? as u64;
            each(key, end >> 8, (end & 0xFF == 1).then_some(value));
            Some(())
        })
    })
}

fn block(file: &[u8], at: usize, length: usize) -> Option<Cow<'_, [u8]>> {
    let bytes = file.get(at..at.checked_add(length)?)?;
    match file.get(at + length)? {
        0 => Some(Cow::Borrowed(bytes)),
        1 => unsnap(bytes).map(Cow::Owned),
        _ => None,
    }
}

/// The records of a block. A key gives only what is different from the key before it.
fn records(block: &[u8], mut each: impl FnMut(&[u8], &[u8]) -> Option<()>) -> Option<()> {
    let restarts = Bytes(block.get(block.len().checked_sub(4)?..)?).number(4)?;
    let mut b = Bytes(block.get(..block.len().checked_sub(4 + restarts.checked_mul(4)?)?)?);
    let mut key = vec![];
    while !b.0.is_empty() {
        let (same, new, length) = (b.varint()?, b.varint()?, b.varint()?);
        key.truncate(same);
        key.extend_from_slice(b.take(new)?);
        each(&key, b.take(length)?)?;
    }
    Some(())
}

/// The text in a value that the window of the app wrote: some bytes of the browser, and then the
/// text, or a list of names and texts. In such a list, it is the one with the name "payload".
fn string(value: &[u8]) -> Option<String> {
    let plain;
    let value = match value.strip_prefix(&[0xFF, 0x11, 2]) {
        Some(packed) => {
            plain = unsnap(packed)?;
            &plain[..]
        }
        None => value,
    };
    let mut b = Bytes(value);
    b.take(2)?;
    if b.0.first() == Some(&0xFE) {
        b.take(13)?;
    }
    b.take(2)?;
    match kind(&mut b)? {
        b'o' => loop {
            let (name, text) = (letters(&mut b)?, letters(&mut b)?);
            if name == "payload" {
                return Some(text);
            }
        },
        kind => text(kind, &mut b),
    }
}

fn letters(b: &mut Bytes) -> Option<String> {
    let kind = kind(b)?;
    text(kind, b)
}

fn kind(b: &mut Bytes) -> Option<u8> {
    std::iter::from_fn(|| b.byte()).find(|&k| k != 0)
}

/// The length of a text and its letters, for this kind of text.
fn text(kind: u8, b: &mut Bytes) -> Option<String> {
    let letters = b.part()?;
    match kind {
        b'c' => Some(wide(letters, u16::from_le_bytes)),
        b'"' => Some(letters.iter().map(|&l| l as char).collect()),
        b'S' => Some(String::from_utf8_lossy(letters).into_owned()),
        _ => None,
    }
}

/// Text with two bytes per letter.
fn wide(bytes: &[u8], letter: fn([u8; 2]) -> u16) -> String {
    String::from_utf16_lossy(&bytes.as_chunks().0.iter().map(|&pair| letter(pair)).collect::<Vec<_>>())
}

// ── From the overviews to the tokens ────────────────────────

/// What T3 Code counted on one machine.
struct Overview {
    /// The time of the count.
    at: i64,
    /// Each place, and the names of its source. Two sources with the same name are the same one.
    sources: Vec<(Place, Vec<String>)>,
    /// A day, the place that the tokens come from, the start of that day in UTC, and the tokens.
    days: Vec<(String, Place, i64, u64)>,
}

/// A provider and a folder, or an account.
type Place = (String, String);

fn overview(text: &str) -> Result<Overview> {
    let db = Connection::open_in_memory()?;
    // An overview of some models only is not all of it.
    let at = "SELECT unixepoch(json_extract(?1, '$.readAt')) WHERE json_extract(?1, '$.modelFilter') IS NULL";
    let mut sources = db.prepare(
        "SELECT json_extract(f, '$.provider'), json_extract(f, '$.resolvedHomePath'),
                json_extract(f, '$.hostId'), json_extract(f, '$.volumeId'), json_extract(f, '$.physicalSourceId')
         FROM (SELECT json_extract(value, '$.fingerprint') f FROM json_each(?1, '$.sources')
               WHERE json_extract(value, '$.status') IN ('ok', 'partial'))",
    )?;
    let sources = sources.query_map([text], |r| {
        let place: Place = (r.get(0)?, r.get(1)?);
        let text = |n| r.get::<_, Option<String>>(n).map(Option::unwrap_or_default);
        let mut names = vec![[&text(2)?, &place.0, &place.1, &text(3)?].map(String::as_str).join("\0")];
        names.extend(r.get::<_, Option<String>>(4)?.map(|id| format!("{}\0{id}", place.0)));
        Ok((place, names))
    })?;
    let mut days = db.prepare(
        "SELECT json_extract(value, '$.day'), json_extract(value, '$.provider'),
                coalesce(json_extract(value, '$.sourcePath'), ''), unixepoch(json_extract(value, '$.day')),
                sum(json_extract(value, '$.totals.uncachedInputTokens') + json_extract(value, '$.totals.cachedInputTokens')
                  + json_extract(value, '$.totals.cacheCreationTokens') + json_extract(value, '$.totals.outputTokens'))
         FROM json_each(?1, '$.buckets') GROUP BY 1, 2, 3",
    )?;
    let days = days
        .query_map([text], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?), r.get(3)?, r.get::<_, i64>(4)?.max(0) as u64)))?;
    Ok(Overview {
        at: db.query_row(at, [text], |r| r.get(0))?,
        sources: sources.collect::<Result<_>>()?,
        days: days.collect::<Result<_>>()?,
    })
}

// ── From the documents to the people ────────────────────────

/// What the list of a machine says about one thread.
struct Row {
    id: String,
    title: String,
    account: String,
    status: String,
    intern: bool,
    parent: Option<String>,
    asked: Option<i64>,
    settled: bool,
    snoozed: bool,
    /// When its run started; an intern of the provider has no run.
    begun: i64,
    ended: i64,
    unread: bool,
    recent: bool,
    job: bool,
    nap: Option<String>,
    /// How many interns work for it. The list does not always say which.
    interns: usize,
    /// The threads of the interns that it does name.
    named: Vec<String>,
    changed: String,
    /// When it changed, and the machine that sent it or that it went to.
    news: i64,
    peer: Option<String>,
}

fn live(status: &str) -> bool {
    matches!(status, "preparing" | "starting" | "running" | "waiting")
}

fn ended(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "cancelled" | "interrupted" | "rolled_back")
}

// A provider can go quiet between checks. Stop showing the old reading after two hours or
// at its reset, whichever comes first. A missing window says nothing about the amount left.
const LIMITS: &str =
    "WITH p AS MATERIALIZED (SELECT type, value FROM json_each(?1, '$.config.providers'))
     SELECT json_extract(p.value, '$.instanceId'), json_extract(w.value, '$.kind'),
            json_extract(w.value, '$.id'), json_extract(w.value, '$.label'),
            json_extract(w.value, '$.usedPercent'), unixepoch(json_extract(w.value, '$.resetsAt')),
            json_extract(w.value, '$.windowDurationMins'),
            unixepoch(json_extract(p.value, '$.usageLimits.checkedAt')),
            json_extract(p.value, '$.driver') || char(0) || lower(json_extract(p.value, '$.auth.email'))
              || char(0) || coalesce(json_extract(p.value, '$.auth.workspaceId'), ''),
            -- In how many seconds it is a reading, it is too old, and it resets.
            unixepoch(json_extract(p.value, '$.usageLimits.checkedAt')) - unixepoch('now', '+1 minute'),
            unixepoch(json_extract(p.value, '$.usageLimits.checkedAt')) - unixepoch('now', '-2 hours'),
            unixepoch(json_extract(w.value, '$.resetsAt')) - unixepoch()
     FROM p CROSS JOIN json_each(p.value, '$.usageLimits.windows') w
     WHERE p.type = 'object' AND json_extract(p.value, '$.enabled') = 1
       AND unixepoch(json_extract(p.value, '$.usageLimits.checkedAt')) >= unixepoch('now', '-2 hours')
       AND w.type = 'object' AND json_type(w.value, '$.usedPercent') IN ('integer', 'real')
       AND json_extract(w.value, '$.usedPercent') BETWEEN 0 AND 100
       AND (json_extract(w.value, '$.resetsAt') IS NULL OR unixepoch(json_extract(w.value, '$.resetsAt')) > unixepoch())";

/// The limits that one entry in the settings of a machine reported.
struct Reading {
    account: String,
    /// The provider, the address and the workspace: the same on each machine with this account.
    who: Option<String>,
    checked: i64,
    here: bool,
    limits: Vec<Limit>,
}

/// An account has the same limits on each machine where it is signed in, so it gets one dock: with
/// the name that it has on this Mac, and the newest reading. An account that T3 Code cannot name
/// stays apart.
fn once(mut readings: Vec<Reading>) -> Vec<Limit> {
    readings.sort_by_key(|r| !r.here);
    let mut docks: Vec<Reading> = vec![];
    for new in readings {
        match docks.iter_mut().find(|d| d.who.is_some() && d.who == new.who) {
            Some(dock) if new.checked > dock.checked => (dock.checked, dock.limits) = (new.checked, new.limits),
            Some(_) => {}
            None => docks.push(new),
        }
    }
    let named = |d: Reading| d.limits.into_iter().map(move |l| Limit { account: d.account.clone(), ..l });
    docks.into_iter().flat_map(named).collect()
}

/// What one document says about its machine.
#[derive(Default)]
struct Page {
    /// Until this moment the same text says the same, in Unix seconds.
    until: i64,
    limits: Vec<(Limit, i64, Option<String>)>,
    accounts: Vec<Account>,
    /// The accounts of its threads: the settings can miss one.
    used: Vec<String>,
    people: Vec<Person>,
    asleep: usize,
    /// The machine itself, without its id.
    about: peers::Seen,
}

/// The machines. Each has a document with its settings and one with its threads.
fn machines<'a>(pages: impl Iterator<Item = (&'a str, &'a Page)>) -> Vec<peers::Seen> {
    let mut all: Vec<peers::Seen> = vec![];
    for (id, page) in pages {
        let about = &page.about;
        if all.last().is_none_or(|m| m.id != id) {
            all.push(peers::Seen { id: id.into(), ..Default::default() });
        }
        let Some(machine) = all.last_mut() else { continue };
        machine.news = machine.news.max(about.news);
        machine.peers.extend(about.peers.iter().cloned());
        if !about.name.is_empty() {
            (machine.name, machine.kind) = (about.name.clone(), about.kind.clone());
        }
    }
    all
}

/// All documents as one.
fn together<'a>(pages: impl Iterator<Item = (&'a str, &'a Page)>, here: &str) -> Seen {
    let (mut people, mut accounts, mut reported, mut asleep) = (vec![], vec![], Vec::<Reading>::new(), 0);
    for (machine, page) in pages {
        for (limit, checked, who) in page.limits.iter().cloned() {
            match reported.last_mut() {
                Some(last) if last.account == limit.account => last.limits.push(limit),
                _ => {
                    let account = limit.account.clone();
                    reported.push(Reading { account, who, checked, here: machine == here, limits: vec![limit] });
                }
            }
        }
        accounts.extend(page.accounts.iter().cloned());
        // An account that the settings do not have: its id is its name.
        for id in &page.used {
            if !accounts.iter().any(|a: &Account| a.id == *id) {
                let name = &id[machine.len() + 1..];
                accounts.push(Account { id: id.clone(), name: name.into(), colour: feed::spare_colour(name) });
            }
        }
        people.extend(page.people.iter().cloned());
        asleep += page.asleep;
    }
    (people, accounts, once(reported), asleep)
}

fn pages<'a>(documents: impl Iterator<Item = &'a Document>, here: &str) -> Result<Vec<Page>> {
    let db = Connection::open_in_memory()?;
    // MATERIALIZED: without it, SQLite writes the text of a thread again for each part of it.
    let mut threads = db.prepare(&format!(
        "WITH t AS MATERIALIZED (SELECT value FROM json_each(?1, '$.snapshot.threads'))
         SELECT json_extract(t.value, '$.id'), substr(json_extract(t.value, '$.title'), 1, {TITLE}),
                json_extract(t.value, '$.providerInstanceId'),
                -- An intern that the provider started has no run, so its status stays idle.
                coalesce(json_extract(t.value, '$.activityRunStatus'), json_extract(t.value, '$.status')),
                coalesce(json_extract(t.value, '$.lineage.relationshipToParent') = 'subagent', 0),
                json_extract(t.value, '$.lineage.parentThreadId'),
                CASE WHEN json_extract(t.value, '$.pendingRuntimeRequest.id') IS NOT NULL
                  THEN coalesce(unixepoch(json_extract(t.value, '$.pendingRuntimeRequest.createdAt')), 0) END,
                json_extract(t.value, '$.settledAt') IS NOT NULL,
                coalesce(unixepoch(json_extract(t.value, '$.latestRunCompletedAt')), 0),
                coalesce(json_extract(t.value, '$.latestRunCompletedAt')
                  > coalesce(json_extract(t.value, '$.lastVisitedAt'), ''), 0),
                coalesce(json_extract(t.value, '$.latestRunCompletedAt')
                  > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{LINGER}'), 0),
                EXISTS (SELECT 1 FROM json_each(t.value, '$.pendingBackgroundTasks') j
                        WHERE json_extract(j.value, '$.awaited') OR json_extract(j.value, '$.kind') = 'background_task'),
                CASE WHEN unixepoch(json_extract(t.value, '$.limitRecovery.resetAt')) > unixepoch()
                  AND json_extract(t.value, '$.limitRecovery.runId') = json_extract(t.value, '$.latestRunId')
                  THEN strftime('%H:%M', json_extract(t.value, '$.limitRecovery.resetAt'), 'localtime') END,
                max(coalesce(json_extract(t.value, '$.runningSubagentCount'), 0),
                  (SELECT count(*) FROM json_each(t.value, '$.pendingBackgroundTasks') j
                   WHERE json_extract(j.value, '$.kind') = 'subagent')),
                (SELECT group_concat(json_extract(j.value, '$.childThreadId'), char(31))
                 FROM json_each(t.value, '$.pendingBackgroundTasks') j WHERE json_extract(j.value, '$.kind') = 'subagent'),
                coalesce(json_extract(t.value, '$.updatedAt'), ''),
                coalesce(unixepoch(coalesce(json_extract(t.value, '$.activityRunStartedAt'),
                  json_extract(t.value, '$.latestRunRequestedAt'), json_extract(t.value, '$.createdAt'))), 0),
                -- You snoozed it. The same rule as in T3 Code: what is new after that wakes it.
                coalesce(unixepoch(json_extract(t.value, '$.snoozedUntil')) > unixepoch(), 0)
                  AND NOT coalesce(json_extract(t.value, '$.pendingRuntimeRequest.kind') <> 'user_input', 0)
                  AND NOT coalesce(json_extract(t.value, '$.pendingRuntimeRequest.createdAt')
                    > coalesce(json_extract(t.value, '$.snoozedAt'), ''), 0)
                  AND NOT coalesce(json_extract(t.value, '$.status') = 'failed' AND json_extract(t.value, '$.latestRunCompletedAt')
                    > coalesce(json_extract(t.value, '$.snoozedAt'), ''), 0),
                -- In how many seconds time alone changes one of these.
                unixepoch(json_extract(t.value, '$.latestRunCompletedAt')) - unixepoch('now', '{LINGER}'),
                unixepoch(json_extract(t.value, '$.limitRecovery.resetAt')) - unixepoch(),
                unixepoch(json_extract(t.value, '$.snoozedUntil')) - unixepoch(),
                coalesce(unixepoch(json_extract(t.value, '$.updatedAt')), 0),
                -- A link lives for 30 days.
                CASE WHEN unixepoch(json_extract(t.value, '$.createdAt')) > unixepoch('now', '-30 days')
                  THEN coalesce(json_extract(t.value, '$.delegatedFrom.environmentId'),
                    json_extract(t.value, '$.handoff.environmentId')) END
         FROM t WHERE json_extract(t.value, '$.archivedAt') IS NULL AND json_extract(t.value, '$.deletedAt') IS NULL
         ORDER BY json_extract(t.value, '$.createdAt'), 1"
    ))?;
    let mut settings = db.prepare(
        "WITH p AS MATERIALIZED (SELECT value FROM json_each(?1, '$.config.providers'))
         SELECT json_extract(value, '$.instanceId'),
                coalesce(json_extract(value, '$.displayName'), json_extract(value, '$.driver'), ''),
                json_extract(value, '$.accentColor'), coalesce(json_extract(?1, '$.config.environment.label'), '')
         FROM p",
    )?;
    let mut usage = db.prepare(LIMITS)?;
    // What the machine is, and when its providers were checked for the last time.
    let mut about = db.prepare(
        "SELECT coalesce(json_extract(?1, '$.config.environment.label'), ''),
                coalesce(json_extract(?1, '$.config.environment.platform.machine'), ''),
                coalesce((SELECT max(max(coalesce(unixepoch(json_extract(value, '$.checkedAt')), 0),
                                         coalesce(unixepoch(json_extract(value, '$.usageLimits.checkedAt')), 0)))
                          FROM json_each(?1, '$.config.providers') WHERE type = 'object'), 0)",
    )?;
    // The first of these moments counts, and one hour at most: the Mac can go to another time zone.
    let now = crate::unix_now();
    let sooner = |until: &Cell<i64>, r: &rusqlite::Row, column| -> Result<bool> {
        let left = r.get::<_, Option<i64>>(column)?.filter(|&left| left >= 0);
        until.set(until.get().min(now + left.unwrap_or(3600)));
        Ok(left.is_some_and(|left| left > 0))
    };
    let mut pages = vec![];
    for (machine, text) in documents {
        let until = Cell::new(now + 3600);
        let mut page = Page { until: until.get(), ..Page::default() };
        if !db.query_row("SELECT json_valid(?1)", [text], |r| r.get::<_, bool>(0))? {
            pages.push(page);
            continue;
        }
        page.about = about.query_row([text], |r| {
            Ok(peers::Seen { name: r.get(0)?, kind: r.get(1)?, news: r.get(2)?, ..Default::default() })
        })?;
        // The id of the machine goes in front: two machines can have an account with the same id.
        let account = |id: String| if machine == here { id } else { format!("{machine}/{id}") };
        let readings = usage.query_map([text], |r| {
            let early = sooner(&until, r, 9)?;
            sooner(&until, r, 10)?;
            sooner(&until, r, 11)?;
            if early {
                return Ok(None);
            }
            let (kind, id, label): (String, String, String) = (r.get(1)?, r.get(2)?, r.get(3)?);
            // Codex can call a weekly window "primary". Claude has multiple weekly windows.
            let minutes = r.get::<_, i64>(6).ok();
            let period = match (kind.as_str(), id.as_str(), label.as_str()) {
                ("session", "five_hour" | "go_rolling", _) => Period::Session,
                ("session", _, "Session") if minutes == Some(300) => Period::Session,
                ("weekly", "seven_day_fable", _) | ("weekly", _, "Fable") => Period::Fable,
                ("weekly", "seven_day" | "go_weekly", _) | ("weekly", _, "Weekly") => Period::Weekly,
                ("monthly", "totalPercentUsed" | "go_monthly", _) | ("monthly", _, "Monthly") => Period::Monthly,
                _ => return Ok(None),
            };
            let limit = Limit { account: account(r.get(0)?), period, used: r.get(4)?, reset: r.get(5)?, minutes };
            Ok(Some((limit, r.get::<_, i64>(7)?, r.get::<_, Option<String>>(8)?)))
        })?;
        // A malformed usage window must not hide the rest of the office.
        page.limits = readings.filter_map(Result::ok).flatten().collect();
        page.until = until.get();
        if machine == here {
            pages.push(page);
            continue; // feed reads the local people and accounts.
        }
        let found = settings.query_map([text], |r| {
            let (id, name, colour, label): (String, String, Option<String>, String) =
                (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
            let colour = colour.and_then(|c| feed::hex(&c)).unwrap_or_else(|| feed::spare_colour(&id));
            let name = if name.is_empty() { id.clone() } else { name };
            let name = if label.is_empty() { name } else { format!("{name} on {label}") };
            Ok(Account { id: account(id), name, colour })
        })?;
        page.accounts = found.collect::<Result<_>>()?;
        let rows = threads.query_map([text], |r| {
            for column in 18..21 {
                sooner(&until, r, column)?;
            }
            let (status, intern) = (r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get(4)?);
            // As on this Mac: the question of an intern that is done needs no answer.
            let asked = r.get::<_, Option<i64>>(6)?.filter(|_| !(intern && ended(&status)));
            Ok(Row {
                id: r.get(0)?,
                title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                account: account(r.get::<_, Option<String>>(2)?.unwrap_or_default()),
                status,
                intern,
                parent: r.get(5)?,
                asked,
                settled: r.get(7)?,
                ended: r.get(8)?,
                unread: r.get(9)?,
                recent: r.get(10)?,
                job: r.get(11)?,
                nap: r.get(12)?,
                interns: r.get::<_, i64>(13)?.max(0) as usize,
                named: r
                    .get::<_, Option<String>>(14)?
                    .iter()
                    .flat_map(|n| n.split('\x1F'))
                    .map(str::to_owned)
                    .collect(),
                changed: r.get(15)?,
                begun: r.get(16)?,
                snoozed: r.get(17)?,
                news: r.get(21)?,
                peer: r.get(22)?,
            })
        })?;
        let rows = rows.collect::<Result<Vec<_>>>()?;
        page.until = until.get();
        for row in &rows {
            page.about.news = page.about.news.max(row.news);
            page.about
                .peers
                .extend(row.peer.iter().filter(|p| !page.about.peers.contains(p)).cloned().collect::<Vec<_>>());
            if !page.used.contains(&row.account) {
                page.used.push(row.account.clone());
            }
        }
        for row in rows.iter().filter(|r| !r.intern) {
            let mut interns = vec![];
            team(&rows, row, None, 0, &mut interns);
            let facts = Facts {
                status: &row.status,
                asked: row.asked,
                running: live(&row.status),
                settled: row.settled,
                snoozed: row.snoozed,
                recent: row.recent,
                unread: row.unread,
                job: row.job,
                in_line: row.status == "queued",
                nap: row.nap.clone(),
            };
            // The list does not say what a thread does.
            let act = if interns.is_empty() { Act::Think } else { Act::Meet };
            let since = if live(&row.status) { row.begun } else { row.ended };
            if let Some((state, since)) = feed::state(facts, since, &interns, || Ok(act))? {
                let (id, title, account) = (row.id.clone(), row.title.clone(), row.account.clone());
                page.people.push(Person { id, title, account, state, since, machine: machine.clone(), interns });
            } else if row.snoozed && !row.settled {
                page.asleep += 1;
            }
        }
        pages.push(page);
    }
    Ok(pages)
}

/// The interns of `boss` that work, and their interns. The list gives their number, but not for a
/// workflow: the ones that it names, or that have work, a question or interns, come first, and then
/// the ones that changed last.
fn team(rows: &[Row], boss: &Row, above: Option<&str>, deep: u8, out: &mut Vec<Intern>) {
    let mut staff: Vec<&Row> = rows.iter().filter(|r| r.intern && r.parent.as_deref() == Some(&boss.id)).collect();
    let busy = |r: &Row| live(&r.status) || r.asked.is_some() || r.interns > 0 || boss.named.contains(&r.id);
    staff.sort_by(|a, b| (busy(b), &b.changed).cmp(&(busy(a), &a.changed)));
    let count = staff.iter().filter(|r| busy(r)).count().max(boss.interns);
    for row in staff.into_iter().take(count) {
        out.push(Intern {
            id: row.id.clone(),
            boss: above.map(str::to_owned),
            title: row.title.clone(),
            account: row.account.clone(),
            act: Act::Think,
            needs_you: row.asked.is_some(),
            since: row.asked.unwrap_or(row.begun),
            ended: None,
        });
        if deep < 8 {
            team(rows, row, Some(&row.id), deep + 1, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(documents: &[(String, String)], here: &str) -> Result<Seen> {
        let documents: Vec<Document> = documents.iter().map(|(m, text)| (m.clone(), text[..].into())).collect();
        let pages = pages(documents.iter(), here)?;
        Ok(together(documents.iter().map(|d| &d.0[..]).zip(&pages), here))
    }
    use crate::feed::State;
    use crate::season;

    fn look(far: &mut Far) -> Seen {
        let stamp = far.stamp();
        far.look(&stamp)
    }

    fn varint(mut n: usize) -> Vec<u8> {
        let mut out = vec![];
        while n >= 0x80 {
            out.push(n as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
        out
    }

    fn part(bytes: &[u8]) -> Vec<u8> {
        [&varint(bytes.len())[..], bytes].concat()
    }

    /// A value as the window writes it: a version, the bytes of the browser, and the text.
    fn value(text: &str) -> Vec<u8> {
        [&[7, 0xFF, 0x15, 0xFF, 0x10, b'"'], &part(text.as_bytes())[..]].concat()
    }

    /// An overview is one text in a list.
    fn payload(text: &str) -> Vec<u8> {
        let name = |text: &str| [&[b'"'][..], &part(text.as_bytes())].concat();
        let list = [name("environmentId"), name("m"), name("payload"), name(text), name("updatedAt"), vec![b'N']];
        [&[7, 0xFF, 0x15, 0xFF, 0x10, b'o'], &list.concat()[..]].concat()
    }

    fn key(store: u8, kind: u8, machine: &str) -> Vec<u8> {
        let name: Vec<u8> = machine.encode_utf16().flat_map(u16::to_be_bytes).collect();
        [&[0, 1, store, kind, 1, 36], &name[..]].concat()
    }

    /// A block without shared keys, and its end in a table.
    fn block_of(records: &[(&[u8], &[u8])]) -> Vec<u8> {
        let mut b = vec![];
        for (key, value) in records {
            b.extend([&[0][..], &varint(key.len()), &varint(value.len()), key, value].concat());
        }
        [&b[..], &[0; 4], &[1, 0, 0, 0], &[0; 5]].concat()
    }

    const THERE: &str = "aaaaaaaa-1111-2222-3333-444444444444";
    const HERE: &str = "bbbbbbbb-1111-2222-3333-444444444444";

    #[test]
    fn it_reads_what_the_browser_wrote() {
        assert_eq!(unsnap(&[12, 8, b'a', b'b', b'c', 0x15, 3]).unwrap(), b"abcabcabcabc");
        assert_eq!(unsnap(&[12, 8, b'a', b'b', b'c', 0x15, 9]), None, "a copy from before the start");
        assert_eq!(unsnap(&[2, 8, b'a', b'b', b'c']), None, "more than it said");
        assert_eq!(string(&[0xFF, 0x15, 0xFF, 0x10, b'"', 2, b'h', 0xE9]).unwrap(), "hé");
        let wide = [&[0xFF, 0x15, 0xFE][..], &[0; 12], &[0xFF, 0x10, 0, b'c', 4, b'h', 0, 0x61, 0x26]].concat();
        assert_eq!(string(&wide).unwrap(), "h♡");
        let packed = [&[0xFF, 0x11, 2, 8, 28][..], &[0xFF, 0x15, 0xFF, 0x10, b'"', 2, b'h', b'i']].concat();
        assert_eq!(string(&packed).unwrap(), "hi");
        assert_eq!(string(&[0xFF, 0x15, 0xFF, 0x10, b'"', 9, b'h']), None, "shorter than it said");
    }

    #[test]
    fn the_newest_record_of_the_store_counts() {
        let app = std::env::temp_dir().join(format!("inhuman-resources-far-{}", std::process::id()));
        let mut far = Far::at(app.clone(), HERE);
        std::fs::create_dir_all(far.store()).unwrap();
        assert!(look(&mut far).0.is_empty(), "an empty store");

        let list = |status: &str| {
            let thread = format!(r#"{{"id":"t","title":"Far","providerInstanceId":"codex","status":"{status}"}}"#);
            value(&format!(r#"{{"environmentId":"{THERE}","snapshot":{{"threads":[{thread}]}}}}"#))
        };
        // A table: the list of the other machine, and a list with this Mac as its key.
        let (old, mine) = ([&key(2, 1, THERE)[..], &[1, 3, 0, 0, 0, 0, 0, 0]].concat(), key(2, 1, HERE));
        let mine = [&mine[..], &[1, 9, 0, 0, 0, 0, 0, 0]].concat();
        let records = block_of(&[(&old, &list("running")), (&mine, &list("running"))]);
        let place = [varint(0), varint(records.len() - 5)].concat();
        let index = block_of(&[(b"z", &place)]);
        let end = [varint(0), varint(0), varint(records.len()), varint(index.len() - 5)].concat();
        let table = [&records[..], &index, &end, &vec![0; 48 - end.len()]].concat();
        std::fs::write(far.store().join("000005.ldb"), table).unwrap();
        let (people, _, _, _) = look(&mut far);
        assert_eq!(people.len(), 1, "not the list of this Mac");
        assert_eq!((people[0].id.as_str(), &people[0].state), ("t", &State::Working(Act::Think)));

        // The log: a newer list, in two parts, and the settings of that machine.
        let settings = r##"{"config":{"environment":{"label":"box"},"providers":[
            {"instanceId":"codex","displayName":"Codex","accentColor":"#2563eb","enabled":true,
             "usageLimits":{"checkedAt":"NOW","windows":[
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":62}]}}]}}"##;
        let config = value(&settings.replace("NOW", &now()));
        let writes =
            [(key(2, 1, THERE), list("queued")), (key(4, 1, THERE), config.clone()), (key(4, 1, HERE), config)];
        let mut group = [&7u64.to_le_bytes()[..], &(writes.len() as u32).to_le_bytes()].concat();
        for (key, value) in &writes {
            group.extend([&[1][..], &part(key), &part(value)].concat());
        }
        let (first, last) = group.split_at(20);
        let head = |part: &[u8], kind: u8| [&[0; 4][..], &(part.len() as u16).to_le_bytes(), &[kind], part].concat();
        std::fs::write(far.store().join("000006.log"), [head(first, 2), head(last, 4)].concat()).unwrap();
        let (people, accounts, limits, _) = look(&mut far);
        assert_eq!(people[0].state, State::Working(Act::Wait), "the log is newer than the table");
        assert_eq!(people[0].account, format!("{THERE}/codex"));
        assert_eq!(
            accounts,
            [Account { id: people[0].account.clone(), name: "Codex on box".into(), colour: 0xFF2563EB }]
        );
        let weekly = |account| Limit { account, period: Period::Weekly, used: 62.0, reset: None, minutes: None };
        assert_eq!(limits, [weekly("codex".into()), weekly(format!("{THERE}/codex"))], "this Mac comes first");
        std::fs::remove_dir_all(app).unwrap();
    }

    #[test]
    fn a_log_that_grows_gives_the_same_as_a_new_look() {
        let app = std::env::temp_dir().join(format!("inhuman-resources-log-{}", std::process::id()));
        let mut far = Far::at(app.clone(), HERE);
        std::fs::create_dir_all(far.store()).unwrap();
        let mut file: Vec<u8> = vec![];
        for n in 0..60 {
            // Records of all sizes, so that they end everywhere in a block, and also just before its end.
            let list = format!(
                r#"{{"snapshot":{{"threads":[{{"id":"{n}","title":"{}","status":"running"}}]}}}}"#,
                "x".repeat(n * 997 % 40_000)
            );
            let (key, value) =
                (key(2, 1, if n % 3 == 0 { THERE } else { "cccccccc-1111-2222-3333-444444444444" }), value(&list));
            let mut group = [&(n as u64 + 1).to_le_bytes()[..], &[1, 0, 0, 0]].concat();
            group.extend([&[1][..], &part(&key), &part(&value)].concat());
            let (mut rest, mut first) = (&group[..], true);
            while !rest.is_empty() {
                let room = BLOCK as usize - file.len() % BLOCK as usize;
                if room < 7 {
                    file.extend(vec![0; room]);
                    continue;
                }
                let (now, later) = rest.split_at(rest.len().min(room - 7));
                let kind = match (first, later.is_empty()) {
                    (true, true) => 1,
                    (true, false) => 2,
                    (false, false) => 3,
                    (false, true) => 4,
                };
                file.extend([&[0; 4][..], &(now.len() as u16).to_le_bytes(), &[kind], now].concat());
                (rest, first) = (later, false);
                if n % 5 == 0 {
                    // The app is in the middle of a write.
                    std::fs::write(far.store().join("000006.log"), &file).unwrap();
                    look(&mut far);
                }
            }
            std::fs::write(far.store().join("000006.log"), &file).unwrap();
            let mut new = Far::at(app.clone(), HERE);
            assert_eq!(look(&mut far).0, look(&mut new).0, "after {n}");
            assert!(far.seen.0.iter().any(|p| p.id == n.to_string()));
        }
        assert!(far.logs.values().all(|l| l.done == file.len() as u64 && l.records.len() == 2));
        std::fs::remove_dir_all(app).unwrap();
    }

    #[test]
    fn the_overviews_of_the_machines_add_up() {
        let app = std::env::temp_dir().join(format!("inhuman-resources-spent-{}", std::process::id()));
        let mut far = Far::at(app.clone(), HERE);
        std::fs::create_dir_all(far.store()).unwrap();
        const BOX: &str = "cccccccc-1111-2222-3333-444444444444";
        let name = |machine: &str, since: &str| {
            let name = format!(r#"{machine}{OVERVIEW},{{"sinceDay":"{since}"}}]"#);
            let letters: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
            [&[0, 1, 6, 1, 1][..], &varint(name.len()), &letters].concat()
        };
        // Each has a folder of its own, and all have the same Cursor account. The two others share one more.
        let long_ago = "2026-12-01T12:00:00.000Z";
        let text = |machine: &str, at: &str, days: &[(&str, &str, u64)], more: &str| {
            let source = |host: &str, path: &str| {
                format!(
                    r#"{{"status":"ok","fingerprint":{{"provider":"p","hostId":"{host}","resolvedHomePath":"{path}","volumeId":""}}}}"#
                )
            };
            let mut sources = vec![source(machine, "home"), source("cursor.com", "account")];
            sources.push(source(if machine == HERE { HERE } else { "both" }, "shared"));
            if machine != HERE || at == long_ago {
                sources.push(source("cursor.com", "left"));
            }
            let days: Vec<_> = days
                .iter()
                .map(|(day, path, n)| {
                    format!(
                        r#"{{"day":"{day}","provider":"p","sourcePath":"{path}","totals":{{"uncachedInputTokens":{n},
                            "cachedInputTokens":20,"cacheCreationTokens":300,"outputTokens":4000,"reasoningTokens":9}}}}"#
                    )
                })
                .collect();
            payload(&format!(
                r#"{{"readAt":"{at}","buckets":[{}],"sources":[{}]{more}}}"#,
                days.join(","),
                sources.join(",")
            ))
        };
        let (d1, d2, d3) = ("2026-12-01", "2026-12-02", "2026-12-03");
        let late = "2026-12-03T11:00:00.000Z";
        let early = "2026-12-02T12:00:00.000Z";
        let writes = [
            (
                name(THERE, d1),
                text(THERE, early, &[(d1, "home", 1), (d1, "shared", 3), (d1, "bare", 6), (d2, "home", 2)], ""),
            ),
            (name(THERE, d2), text(THERE, late, &[(d2, "home", 5), (d3, "home", 6), (d3, "account", 7)], "")),
            (
                name(BOX, d2),
                text(BOX, late, &[(d3, "home", 8), (d3, "account", 7), (d3, "shared", 4), (d3, "left", 7)], ""),
            ),
            (name(HERE, "2026-11-01"), text(HERE, long_ago, &[], "")),
            (name(HERE, d1), text(HERE, late, &[(d3, "home", 9), (d3, "account", 7)], "")),
            (name(BOX, d1), text(BOX, late, &[(d1, "home", 1)], r#","modelFilter":{"include":[]}"#)),
            (name(BOX, "2026-11-30"), payload("not an overview")),
        ];
        let mut group = [&7u64.to_le_bytes()[..], &(writes.len() as u32).to_le_bytes()].concat();
        for (key, value) in &writes {
            group.extend([&[1][..], &part(key), &part(value)].concat());
        }
        let head = [&[0; 4][..], &(group.len() as u16).to_le_bytes(), &[1]].concat();
        std::fs::write(far.store().join("000006.log"), [head, group].concat()).unwrap();
        // The app did not write all of this table yet.
        let table = far.store().join("000005.ldb");
        std::fs::write(&table, [0; 60]).unwrap();
        look(&mut far);
        assert!(far.tables.is_empty(), "it reads this table again");
        let mut spent: Vec<_> = far.spent.iter().map(|s| (s.tokens, crate::local(s.from), s.to - s.from)).collect();
        spent.sort();
        let start = |day| season::day(day).unwrap() * 86400;
        let part = 11 * 3600 + crate::local(start(d3)) - start(d3);
        let expected = [
            (4321, start(d1), 86400), // The older overview, for the day that the newer one does not have.
            (4323, start(d1), 86400), // The shared one, from before the days of the box.
            (4324, start(d3), part),  // And from the box.
            (4325, start(d2), 86400),
            (4326, start(d1), 86400), // One without a source.
            (4326, start(d3), part),  // Until the count, and the account is in the count of this Mac.
            (4328, start(d3), part),
        ];
        assert_eq!(spent, expected);
        std::fs::remove_dir_all(app).unwrap();
    }

    fn now() -> String {
        Connection::open_in_memory().unwrap().query_row("SELECT datetime('now')", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn only_current_reported_limits_count() {
        let config = r#"{"config":{"providers":[
            {"instanceId":"a","enabled":true,"usageLimits":{"checkedAt":"NOW","windows":[
                {"id":"five_hour","kind":"session","label":"Session","usedPercent":99.8,"windowDurationMins":300},
                {"id":"seven_day","kind":"weekly","label":"Weekly","usedPercent":41.2,"windowDurationMins":10080},
                {"id":"seven_day_fable","kind":"weekly","label":"Fable","usedPercent":100,"windowDurationMins":10080,"resetsAt":"2100-01-01T00:00:00Z"},
                {"id":"seven_day_other","kind":"weekly","label":"Other","usedPercent":100},
                {"id":"monthly_spend","kind":"monthly","label":"Monthly spend","usedPercent":7}]}},
            {"instanceId":"b","enabled":true,"usageLimits":{"checkedAt":"NOW","windows":[
                {"id":"totalPercentUsed","kind":"monthly","label":"Overall","usedPercent":0},
                {"id":"autoPercentUsed","kind":"monthly","label":"Cursor Models","usedPercent":8},
                {"id":"primary","kind":"session","label":"Session","usedPercent":1,"windowDurationMins":60},
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":101},
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":"0"},
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":true},
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":10,"resetsAt":"2000-01-01"},
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":10,"resetsAt":"bad"}]}},
            {"instanceId":"go","enabled":true,"usageLimits":{"checkedAt":"NOW","windows":[
                {"id":"go_rolling","kind":"session","label":"Go session","usedPercent":10},
                {"id":"go_weekly","kind":"weekly","label":"Go weekly","usedPercent":20},
                {"id":"go_monthly","kind":"monthly","label":"Go monthly","usedPercent":30}]}},
            {"instanceId":"c","enabled":false,"usageLimits":{"checkedAt":"NOW","windows":[
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":10}]}},
            {"instanceId":"d","enabled":true,"usageLimits":{"checkedAt":"2000-01-01","windows":[
                {"id":"primary","kind":"weekly","label":"Weekly","usedPercent":10}]}}
        ]}}"#;
        let (people, accounts, limits, _) = people(&[(HERE.into(), config.replace("NOW", &now()))], HERE).unwrap();
        assert!(people.is_empty() && accounts.is_empty());
        let limit = |account: &str, period, used, minutes, reset| Limit {
            account: account.into(),
            period,
            used,
            reset,
            minutes,
        };
        assert_eq!(
            limits,
            [
                limit("a", Period::Session, 99.8, Some(300), None),
                limit("a", Period::Weekly, 41.2, Some(10080), None),
                limit("a", Period::Fable, 100.0, Some(10080), Some(4_102_444_800)),
                limit("b", Period::Monthly, 0.0, None, None),
                limit("go", Period::Session, 10.0, None, None),
                limit("go", Period::Weekly, 20.0, None, None),
                limit("go", Period::Monthly, 30.0, None, None),
            ]
        );
    }

    #[test]
    fn a_document_says_when_time_changes_it() {
        let db = Connection::open_in_memory().unwrap();
        let time = |from_now: &str| -> String {
            db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)", [from_now], |r| r.get(0)).unwrap()
        };
        let left = |document: String| {
            let page = &pages([(THERE.to_owned(), document.into())].iter(), HERE).unwrap()[0];
            (page.until - crate::unix_now(), page.limits.len())
        };
        let thread = |part: &str, at: &str| {
            let part = part.replace("AT", &time(at));
            left(format!(r#"{{"snapshot":{{"threads":[{{"id":"t","title":"T",{part}}}]}}}}"#))
        };
        let near = |(left, limits): (i64, usize), seconds: i64, count| {
            assert!((seconds - 2..=seconds + 1).contains(&left) && limits == count, "{left} {limits}, not {seconds}")
        };
        near(thread(r#""latestRunCompletedAt":"AT""#, "-9 hours"), 3600, 0);
        near(thread(r#""latestRunCompletedAt":"AT""#, "-210 minutes"), 1800, 0);
        near(thread(r#""limitRecovery":{"resetAt":"AT"}"#, "+5 minutes"), 300, 0);
        near(thread(r#""snoozedUntil":"AT""#, "+6 minutes"), 360, 0);
        let limit = |checked: &str, reset: &str| {
            left(format!(
                r#"{{"config":{{"providers":[{{"instanceId":"a","enabled":true,"usageLimits":{{"checkedAt":"{}","windows":[
                   {{"id":"five_hour","kind":"session","label":"Session","usedPercent":9,"resetsAt":"{}"}}]}}}}]}}}}"#,
                time(checked),
                time(reset)
            ))
        };
        near(limit("-1 minutes", "+9 minutes"), 540, 1);
        near(limit("-110 minutes", "+5 hours"), 600, 1);
        near(limit("+11 minutes", "+5 hours"), 600, 0);
    }

    #[test]
    fn an_account_on_more_machines_has_one_dock() {
        let entry = |id: &str, driver: &str, auth: &str, age: u32, used: u8| {
            let at: String = Connection::open_in_memory()
                .unwrap()
                .query_row(&format!("SELECT datetime('now', '-{age} minutes')"), [], |r| r.get(0))
                .unwrap();
            format!(
                r#"{{"instanceId":"{id}","driver":"{driver}","enabled":true,"auth":{{{auth}}},"usageLimits":{{"checkedAt":"{at}",
                "windows":[{{"id":"seven_day","kind":"weekly","label":"Weekly","usedPercent":{used}}}]}}}}"#
            )
        };
        let list = |entries: &[String]| format!(r#"{{"config":{{"providers":[{}]}}}}"#, entries.join(","));
        let (me, team) = (r#""email":"me@x.nl""#, r#""email":"me@x.nl","workspaceId":"team""#);
        let documents = [
            // The first by its name, but not this Mac. It has the account two times.
            (
                "a".into(),
                list(&[entry("old", "claude", r#""email":"ME@x.nl""#, 1, 30), entry("mine", "claude", me, 5, 20)]),
            ),
            ("b".into(), list(&[entry("mine", "claude", me, 90, 1), entry("unknown", "claude", "", 1, 50)])),
            (
                HERE.into(),
                list(&[
                    entry("mine", "claude", me, 9, 10),
                    entry("team", "claude", team, 9, 40),
                    entry("other", "codex", me, 9, 60),
                    entry("unknown", "claude", "", 9, 70),
                ]),
            ),
        ];
        let (_, _, limits, _) = people(&documents, HERE).unwrap();
        let docks: Vec<_> = limits.iter().map(|l| (l.account.as_str(), l.used)).collect();
        assert_eq!(docks, [("mine", 30.0), ("team", 40.0), ("other", 60.0), ("unknown", 70.0), ("b/unknown", 50.0)]);
    }

    #[test]
    fn the_documents_say_what_each_machine_is_and_when_it_had_news() {
        let db = Connection::open_in_memory().unwrap();
        let time = |from_now: &str| -> (String, i64) {
            let sql = "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1), unixepoch('now', ?1)";
            db.query_row(sql, [from_now], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        };
        let ((old, _), (late, news), (last, newest)) = (time("-9 hours"), time("-3 minutes"), time("-1 minutes"));
        let config = format!(
            r#"{{"config":{{"environment":{{"label":"Mini","platform":{{"machine":"mac-mini"}}}},"providers":[
               {{"instanceId":"a","checkedAt":"{old}","usageLimits":{{"checkedAt":"{late}"}}}},{{"instanceId":"b"}}]}}}}"#
        );
        let (this_year, last_year) = (time("-2 days").0, time("-31 days").0);
        let list = format!(
            r#"{{"snapshot":{{"threads":[
               {{"id":"t","title":"T","createdAt":"{this_year}","updatedAt":"{last}","delegatedFrom":{{"environmentId":"x"}}}},
               {{"id":"u","title":"T","createdAt":"{this_year}","updatedAt":"{old}","handoff":{{"environmentId":"y"}}}},
               {{"id":"v","title":"T","createdAt":"{this_year}","delegatedFrom":{{"environmentId":"x"}}}},
               {{"id":"w","title":"T","createdAt":"{last_year}","delegatedFrom":{{"environmentId":"z"}}}}]}}}}"#
        );
        let documents: [Document; 3] =
            [("m".into(), config[..].into()), ("m".into(), list.into()), (HERE.into(), config.into())];
        let pages = pages(documents.iter(), HERE).unwrap();
        let found = machines(documents.iter().map(|d| &d.0[..]).zip(&pages));
        let machine = |id: &str, news, peers: &[&str]| peers::Seen {
            id: id.into(),
            name: "Mini".into(),
            kind: "mac-mini".into(),
            news,
            peers: peers.iter().map(|p| p.to_string()).collect(),
        };
        assert_eq!(found, [machine("m", newest, &["x", "y"]), machine(HERE, news, &[])]);
    }

    #[test]
    fn a_list_gives_people_and_interns() {
        let thread = |id: &str, status: &str, more: &str| {
            format!(r#"{{"id":"{id}","title":"T","status":"{status}","createdAt":"{id}"{more}}}"#)
        };
        let intern = |id: &str, boss: &str, at: u8, more: &str| {
            let lineage = format!(r#""lineage":{{"relationshipToParent":"subagent","parentThreadId":"{boss}"}}"#);
            thread(id, "idle", &format!(r#",{lineage},"updatedAt":"{at}"{more}"#))
        };
        let ended = |year: u16| format!(r#","latestRunCompletedAt":"{year}-01-01T00:00:00.000Z""#);
        let threads = [
            thread("a busy", "running", ""),
            thread("b asked", "running", r#","pendingRuntimeRequest":{"id":"r"}"#),
            thread("c done", "completed", &ended(2999)),
            thread("d settled", "completed", &format!(r#"{},"settledAt":"x""#, ended(2999))),
            thread("e old", "completed", &ended(2001)),
            thread("f job", "idle", r#","pendingBackgroundTasks":[{"kind":"command"},{"awaited":true}]"#),
            thread("g server", "idle", r#","pendingBackgroundTasks":[{"kind":"command"}]"#),
            thread("h boss", "idle", r#","runningSubagentCount":2"#),
            intern("i", "h boss", 1, ""),
            intern("j", "h boss", 3, r#","runningSubagentCount":1"#),
            intern("k", "h boss", 2, ""),
            intern("l", "j", 1, ""),
            thread("m gone", "running", r#","archivedAt":"x""#),
            thread("n names", "idle", r#","pendingBackgroundTasks":[{"kind":"subagent","childThreadId":"o"}]"#),
            intern("o", "n names", 1, ""),
            intern("p", "n names", 9, ""),
            // A workflow: T3 Code counts it as one intern, and says nothing about the number of its agents.
            thread("q flow", "completed", r#","runningSubagentCount":1"#),
            intern("r", "q flow", 1, r#","activityRunStatus":"running""#),
            intern("s", "r", 1, r#","activityRunStatus":"running""#),
            intern("t", "r", 2, r#","activityRunStatus":"starting""#),
            intern("u", "r", 9, ""),
            // The new message is in the queue, but the run before it still works.
            thread("v queue", "queued", r#","activityRunStatus":"running""#),
            thread(
                "w asleep",
                "completed",
                &format!(r#"{},"snoozedUntil":"2999-01-01T00:00:00.000Z","snoozedAt":"3000""#, ended(2999)),
            ),
            // The question of an intern can stay open after its run. Then nobody waits for the answer.
            thread("x settled", "completed", &format!(r#"{},"settledAt":"x""#, ended(2999))),
            intern("y", "x settled", 1, r#","activityRunStatus":"completed","pendingRuntimeRequest":{"id":"r"}"#),
            thread("z asks", "completed", &format!(r#"{},"settledAt":"x""#, ended(2999))),
            intern("zz", "z asks", 1, r#","activityRunStatus":"waiting","pendingRuntimeRequest":{"id":"r"}"#),
        ];
        let list = format!(r#"{{"snapshot":{{"threads":[{}]}}}}"#, threads.join(","));
        let (people, accounts, _, asleep) =
            people(&[("m".into(), list), ("m".into(), "not a document".into())], HERE).unwrap();
        let states: Vec<_> = people.iter().map(|p| (p.id.as_str(), p.state.clone())).collect();
        let works = |act| State::Working(act);
        let expected = [
            ("a busy", works(Act::Think)),
            ("b asked", State::NeedsYou),
            ("c done", State::Done { unread: true }),
            ("f job", works(Act::Wait)),
            ("h boss", works(Act::Meet)),
            ("n names", works(Act::Meet)),
            ("q flow", works(Act::Meet)),
            ("v queue", works(Act::Think)),
            ("z asks", State::NeedsYou),
        ];
        assert_eq!(states, expected);
        let interns: Vec<_> = people[4].interns.iter().map(|i| (i.id.as_str(), i.boss.as_deref())).collect();
        assert_eq!(interns, [("j", None), ("l", Some("j")), ("k", None)], "the two that changed last");
        assert_eq!(people[5].interns.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["o"], "the one with a name");
        let agents: Vec<_> = people[6].interns.iter().map(|i| (i.id.as_str(), i.boss.as_deref())).collect();
        assert_eq!(agents, [("r", None), ("t", Some("r")), ("s", Some("r"))], "a workflow, and not who is done");
        assert_eq!((accounts.len(), asleep), (1, 1));
    }
}
