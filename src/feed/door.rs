//! Keeps what SQLite knows of the state file, while the file itself is closed.
//!
//! To open the file is cheap. But after that, SQLite reads the names of some hundred tables and indexes
//! and makes each query again: more work than all answers together. So the connection stays, and only
//! its files are closed between two looks, with all their locks: T3 Code has its file for itself.
//!
//! SQLite reads and locks files with functions that a program can replace, a "VFS". The ones here give
//! the work to the usual ones, for a file that they can close and open again. They also keep the pages of
//! the last look, because the next one needs nearly the same.
//!
//! The file is precious, and what SQLite kept can be old. So a connection that stays cannot write, also
//! not by mistake: macOS opens the state file, its log and its shared memory only to read, and the
//! functions that write, delete or lock others out do nothing but fail. `Db::usual` is the normal
//! connection of SQLite, for one look.
//!
//! `Db::again` gives nothing when the files are different ones, or when SQLite could miss a change. Then a
//! new connection is the answer, as in the first look.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ops::{Deref, DerefMut};
use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
use std::path::Path;
use std::ptr::{copy_nonoverlapping, null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use rusqlite::ffi::*;
use rusqlite::{Connection, OpenFlags, Result, Statement};

// ── The connection ──────────────────────────────────────────

/// A connection with its queries.
pub struct Db {
    // The queries go first, because they point to the connection. The box keeps that in its place.
    queries: RefCell<HashMap<String, Statement<'static>>>,
    db: Box<Connection>,
    /// The files that it has. None when it cannot stay.
    ids: Option<Ids>,
}

/// The state file, its log and its shared memory on the disk. A new file gets a new number.
type Ids = [(u64, u64); 3];

fn ids(path: &Path) -> Option<Ids> {
    let mut ids = Ids::default();
    for (id, end) in ids.iter_mut().zip(["", "-wal", "-shm"]) {
        let mut path = path.as_os_str().to_owned();
        path.push(end);
        *id = std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))?;
    }
    Some(ids)
}

impl Deref for Db {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.db
    }
}

impl From<Connection> for Db {
    fn from(db: Connection) -> Self {
        Self { queries: RefCell::default(), db: Box::new(db), ids: None }
    }
}

const FLAGS: OpenFlags = OpenFlags::SQLITE_OPEN_READ_ONLY.union(OpenFlags::SQLITE_OPEN_NO_MUTEX);

impl Db {
    /// A connection that can stay. Sometimes only the usual one can read the file, for example when the
    /// shared memory needs a repair: this one changes nothing.
    pub fn open(path: &Path) -> Result<Self> {
        register();
        let before = ids(path);
        // With this, SQLite opens the shared memory only to read. It takes the option only in a URI.
        let name: String = path.as_os_str().as_bytes().iter().map(|b| format!("%{b:02X}")).collect();
        let (name, flags) = (format!("file:{name}?readonly_shm=1"), FLAGS | OpenFlags::SQLITE_OPEN_URI);
        let mut db = Self::set(Connection::open_with_flags_and_vfs(name, flags, NAME)?)?;
        // The same before and after, so these are the files that it opened.
        db.ids = before.filter(|b| ids(path).as_ref() == Some(b));
        Ok(db)
    }

    /// A connection for one look, with the usual functions of SQLite.
    pub fn usual(path: &Path) -> Result<Self> {
        Self::set(Connection::open_with_flags(path, FLAGS)?)
    }

    fn set(db: Connection) -> Result<Self> {
        // As a statement: the call for this needs a newer SQLite than the other calls. Few pages count two
        // times, so a small cache is enough: to use its memory again costs less than to get more of it.
        db.execute_batch("PRAGMA busy_timeout = 250; PRAGMA cache_size = 50")?;
        Ok(db.into())
    }

    /// A query that was used before does not have to be made again.
    pub fn prepare(&self, sql: &str) -> Result<Query<'_>> {
        let old = self.queries.borrow_mut().remove_entry(sql);
        let (sql, query) = match old {
            Some(old) => old,
            None => {
                let query = self.db.prepare(sql)?;
                // SAFETY: the connection stays in its box until all queries are gone.
                (sql.into(), unsafe { std::mem::transmute::<Statement<'_>, Statement<'static>>(query) })
            }
        };
        Ok(Query { db: self, query: Some((sql, query)) })
    }

    /// The state file and its log.
    fn files(&mut self) -> Option<[&mut File; 2]> {
        let file = |what| {
            let mut file: *mut File = null_mut();
            let rc = unsafe { sqlite3_file_control(self.handle(), c"main".as_ptr(), what, (&raw mut file).cast()) };
            // SAFETY: a file that SQLite has open begins with its functions. These are two different files.
            unsafe { file.as_mut().filter(|f| rc == SQLITE_OK && std::ptr::eq(f.usual.pMethods, &METHODS)) }
        };
        Some([file(SQLITE_FCNTL_FILE_POINTER)?, file(SQLITE_FCNTL_JOURNAL_POINTER)?])
    }

    /// Close the files until `again`. None when this connection cannot stay.
    pub fn shut(mut self) -> Option<Self> {
        // An open transaction would still need the files.
        let stays = self.ids.is_some() && self.is_autocommit();
        let [state, log] = self.files()?;
        // Without shared memory, T3 Code does not run, and SQLite made its own from the log.
        if !stays || state.shared.is_empty() {
            return None;
        }
        log.shut();
        state.shut();
        Some(self)
    }

    /// Open the files again. None when that is not possible, or when these are not the same files.
    pub fn again(mut self, path: &Path) -> Option<Self> {
        let old = self.ids;
        let [state, log] = self.files()?;
        // With the lock on the state file, T3 Code cannot take its log away. The shared memory brings the lock
        // that keeps it as it is. The last part, because then the ones before it are there too.
        let (last, mut place) = (state.shared.len() as c_int - 1, null_mut());
        let same = unsafe {
            state.open()
                && call!(state, xLock, SQLITE_LOCK_SHARED) == SQLITE_OK
                && log.open()
                && old == ids(path)
                && call!(state, xShmMap, last, PART, 0, &mut place) == SQLITE_READONLY
                && !place.is_null()
                && state.salt() != 0
        };
        same.then_some(self)
    }
}

/// Goes back to its connection after use.
pub struct Query<'a> {
    db: &'a Db,
    query: Option<(String, Statement<'static>)>,
}

impl Deref for Query<'_> {
    type Target = Statement<'static>;
    fn deref(&self) -> &Statement<'static> {
        &self.query.as_ref().unwrap().1
    }
}

impl DerefMut for Query<'_> {
    fn deref_mut(&mut self) -> &mut Statement<'static> {
        &mut self.query.as_mut().unwrap().1
    }
}

impl Drop for Query<'_> {
    fn drop(&mut self) {
        self.clear_bindings();
        self.db.queries.borrow_mut().extend(self.query.take());
    }
}

// ── The files ───────────────────────────────────────────────

const NAME: &CStr = c"inhuman-resources";
const PAGE: usize = 4096;
/// The shared memory comes in parts of this size.
const PART: c_int = 32768;

/// SQLite takes a lock before it reads. Each lock can be a new moment, with different files.
static MOMENT: AtomicU64 = AtomicU64::new(1);

/// A file of SQLite. The one of the usual functions comes after it in memory.
#[repr(C)]
struct File {
    usual: sqlite3_file,
    name: *const c_char,
    flags: c_int,
    /// Where SQLite sees each part of the memory that T3 Code shares with its readers. The usual functions
    /// put it in a new place each time, but SQLite asks for the place only once.
    shared: Vec<Part>,
    /// The pages of the last look by their place, and if this look used them.
    pages: HashMap<i64, (bool, Box<[u8; PAGE]>)>,
    /// The pages are from the time that the file said this.
    age: Option<[i64; 4]>,
    /// The `MOMENT` of the last look at the age.
    checked: u64,
}

/// The usual functions of SQLite.
fn usual() -> *mut sqlite3_vfs {
    static USUAL: OnceLock<usize> = OnceLock::new();
    *USUAL.get_or_init(|| unsafe { sqlite3_vfs_find(null()) as usize }) as *mut _
}

/// Tell SQLite about the functions here.
fn register() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| unsafe {
        let usual = &*usual();
        let size = size_of::<File>() as c_int + usual.szOsFile;
        let (open, delete) = (Some(open as _), Some(delete as _));
        let ours = sqlite3_vfs {
            zName: NAME.as_ptr(),
            szOsFile: size,
            xOpen: open,
            xDelete: delete,
            pNext: null_mut(),
            ..*usual
        };
        sqlite3_vfs_register(Box::into_raw(Box::new(ours)), 0);
    });
}

/// Call a usual function for this file. A closed file has none.
macro_rules! call {
    ($file:expr, $name:ident $(, $value:expr)*) => {{
        let file = $file.real();
        match (*file).pMethods.as_ref() {
            Some(usual) => usual.$name.unwrap()(file $(, $value)*),
            None => SQLITE_IOERR,
        }
    }};
}
use call;

impl File {
    fn real(&mut self) -> *mut sqlite3_file {
        unsafe { (&raw mut *self).add(1).cast() }
    }

    unsafe fn open(&mut self) -> bool {
        unsafe { (*usual()).xOpen.unwrap()(usual(), self.name, self.real(), self.flags, null_mut()) == SQLITE_OK }
    }

    fn shut(&mut self) {
        // SAFETY: a call to a closed file does nothing.
        unsafe {
            call!(self, xShmUnmap, 0);
            call!(self, xClose);
            (*self.real()).pMethods = null();
        }
        self.checked = 0;
        self.pages.retain(|_, page| std::mem::take(&mut page.0));
    }

    /// The number of this log, from the shared memory. It is random, so SQLite can see that something
    /// changed. But when T3 Code started again and did not write yet, it is always 0.
    unsafe fn salt(&self) -> u64 {
        unsafe { self.shared[0].0.cast::<u64>().add(4).read_volatile() }
    }

    /// How much of the log is in the state file.
    unsafe fn moved(&self) -> u64 {
        unsafe { u64::from(self.shared[0].0.cast::<u32>().add(24).read_volatile()) }
    }

    /// What says that the pages are still the same. The log gets other numbers in its first bytes when T3
    /// Code starts it again, and until then a page in it stays. The state file gets a new time.
    fn now(&mut self) -> Option<[i64; 4]> {
        if self.flags & SQLITE_OPEN_WAL != 0 {
            let mut now = [0; 4];
            let rc = unsafe { call!(self, xRead, now.as_mut_ptr().cast(), 32, 0) };
            return (rc == SQLITE_OK).then_some(now);
        }
        let name = unsafe { CStr::from_ptr(self.name) };
        let about = std::fs::metadata(std::ffi::OsStr::from_bytes(name.to_bytes())).ok()?;
        // Not each disk has an exact time, so this also has the log and how much of it is in the file.
        // T3 Code does not run without shared memory: then nothing stays.
        self.shared.first()?;
        let part = unsafe { self.salt() ^ self.moved() } as i64;
        Some([about.mtime(), about.mtime_nsec(), about.size() as i64, part])
    }
}

/// A second place for a part of the shared memory. It stays when the first one goes.
struct Part(*mut c_void);

impl Part {
    /// None when this program could write there, now or later.
    #[cfg(target_os = "macos")]
    unsafe fn of(place: *mut c_void) -> Option<Self> {
        unsafe extern "C" {
            static mach_task_self_: u32;
            fn mach_vm_remap(
                to: u32,
                place: *mut u64,
                size: u64,
                mask: u64,
                flags: c_int,
                from: u32,
                old: u64,
                copy: c_int,
                now: *mut c_int,
                most: *mut c_int,
                inherit: u32,
            ) -> c_int;
        }
        const ANYWHERE: c_int = 1;
        const WRITE: c_int = 2;
        // A copy of this program does not get it. With the usual value, macOS prepares for such a copy.
        const ALONE: u32 = 2;
        // What the program may do there now, and the most that it can ask for.
        let (mut new, mut now, mut most) = (0, 0, 0);
        let (me, size, old) = (unsafe { mach_task_self_ }, PART as u64, place as u64);
        let rc = unsafe { mach_vm_remap(me, &mut new, size, 0, ANYWHERE, me, old, 0, &mut now, &mut most, ALONE) };
        let part = (rc == 0).then_some(Self(new as *mut c_void))?;
        ((now | most) & WRITE == 0).then_some(part)
    }

    /// Without it, each look has a new connection.
    #[cfg(not(target_os = "macos"))]
    unsafe fn of(_: *mut c_void) -> Option<Self> {
        None
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        unsafe extern "C" {
            fn munmap(place: *mut c_void, size: usize) -> c_int;
        }
        unsafe { munmap(self.0, PART as usize) };
    }
}

unsafe extern "C" fn open(
    _: *mut sqlite3_vfs,
    name: *const c_char,
    file: *mut sqlite3_file,
    mut flags: c_int,
    out: *mut c_int,
) -> c_int {
    // SQLite asks for the log to write too. Only what it keeps for itself for a moment has no name.
    if !name.is_null() {
        flags = flags & !(SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE) | SQLITE_OPEN_READONLY;
    }
    if flags & (SQLITE_OPEN_MAIN_DB | SQLITE_OPEN_WAL) == 0 {
        return unsafe { (*usual()).xOpen.unwrap()(usual(), name, file, flags, out) };
    }
    let usual = sqlite3_file { pMethods: null() };
    let new = File { usual, name, flags, shared: vec![], pages: HashMap::new(), age: None, checked: 0 };
    unsafe {
        let file = file.cast::<File>();
        file.write(new);
        if !(*file).open() {
            file.drop_in_place();
            return SQLITE_CANTOPEN;
        }
        (*file).usual.pMethods = &METHODS;
        // Now SQLite does not try to write either.
        if let Some(out) = out.as_mut() {
            *out = flags;
        }
    }
    SQLITE_OK
}

unsafe extern "C" fn close(file: *mut sqlite3_file) -> c_int {
    unsafe {
        let file = file.cast::<File>();
        (*file).shut();
        file.drop_in_place();
    }
    SQLITE_OK
}

unsafe extern "C" fn read(file: *mut sqlite3_file, to: *mut c_void, size: c_int, at: i64) -> c_int {
    let file = unsafe { &mut *file.cast::<File>() };
    let keeps = size as usize == PAGE;
    let moment = MOMENT.load(Relaxed);
    if keeps && file.checked != moment {
        // SQLite has its lock now, so what it needs does not change any more.
        let now = file.now();
        if now.is_none() || now != file.age {
            file.pages.clear();
        }
        (file.age, file.checked) = (now, moment);
    }
    if keeps && let Some((used, page)) = file.pages.get_mut(&at) {
        *used = true;
        unsafe { copy_nonoverlapping(page.as_ptr(), to.cast(), PAGE) };
        return SQLITE_OK;
    }
    let rc = unsafe { call!(file, xRead, to, size, at) };
    if keeps && rc == SQLITE_OK && file.age.is_some() {
        file.pages.insert(at, (true, Box::new(unsafe { *to.cast() })));
    }
    rc
}

/// SQLite asks for a part of the shared memory. It gets the place that stays.
unsafe extern "C" fn share(file: *mut sqlite3_file, part: c_int, _: c_int, _: c_int, to: *mut *mut c_void) -> c_int {
    let file = unsafe { &mut *file.cast::<File>() };
    unsafe { *to = null_mut() };
    for part in file.shared.len() as c_int..=part {
        let mut place = null_mut();
        match unsafe { call!(file, xShmMap, part, PART, 0, &mut place) } {
            // Only to read. It is not there yet when T3 Code did not need it.
            SQLITE_READONLY if place.is_null() => return SQLITE_READONLY,
            SQLITE_READONLY => {}
            // It is open to write, so this is not for us.
            SQLITE_OK => return SQLITE_PERM,
            rc => return rc,
        }
        let Some(second) = (unsafe { Part::of(place) }) else { return SQLITE_PERM };
        file.shared.push(second);
    }
    unsafe { *to = file.shared[part as usize].0 };
    SQLITE_READONLY
}

unsafe extern "C" fn unshare(file: *mut sqlite3_file, _: c_int) -> c_int {
    let file = unsafe { &mut *file.cast::<File>() };
    file.shared.clear();
    unsafe { call!(file, xShmUnmap, 0) }
}

/// A lock on a part of the shared memory.
unsafe extern "C" fn hold(file: *mut sqlite3_file, at: c_int, count: c_int, flags: c_int) -> c_int {
    MOMENT.fetch_add(1, Relaxed);
    let file = unsafe { &mut *file.cast::<File>() };
    if flags & SQLITE_SHM_EXCLUSIVE != 0 { SQLITE_READONLY } else { unsafe { call!(file, xShmLock, at, count, flags) } }
}

/// A lock on the state file. When SQLite throws a connection away it asks for all of it, to clean the log.
unsafe extern "C" fn lock(file: *mut sqlite3_file, kind: c_int) -> c_int {
    MOMENT.fetch_add(1, Relaxed);
    let file = unsafe { &mut *file.cast::<File>() };
    if kind > SQLITE_LOCK_SHARED { SQLITE_READONLY } else { unsafe { call!(file, xLock, kind) } }
}

/// Functions that only call the usual one.
macro_rules! pass {
    ($($ours:ident = $name:ident($($value:ident: $kind:ty),*);)*) => {
        $(unsafe extern "C" fn $ours(file: *mut sqlite3_file $(, $value: $kind)*) -> c_int {
            let file = unsafe { &mut *file.cast::<File>() };
            unsafe { call!(file, $name $(, $value)*) }
        })*
    };
}

pass! {
    size = xFileSize(to: *mut i64);
    unlock = xUnlock(kind: c_int);
    reserved = xCheckReservedLock(to: *mut c_int);
}

unsafe extern "C" fn barrier(_: *mut sqlite3_file) {
    std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
}

// What writes or deletes. The usual functions are not behind these.

unsafe extern "C" fn write(_: *mut sqlite3_file, _: *const c_void, _: c_int, _: i64) -> c_int {
    SQLITE_READONLY
}

unsafe extern "C" fn truncate(_: *mut sqlite3_file, _: i64) -> c_int {
    SQLITE_READONLY
}

unsafe extern "C" fn sync(_: *mut sqlite3_file, _: c_int) -> c_int {
    SQLITE_READONLY
}

unsafe extern "C" fn delete(_: *mut sqlite3_vfs, _: *const c_char, _: c_int) -> c_int {
    SQLITE_READONLY
}

unsafe extern "C" fn control(_: *mut sqlite3_file, _: c_int, _: *mut c_void) -> c_int {
    SQLITE_NOTFOUND
}

/// Only who writes asks for this.
unsafe extern "C" fn device(_: *mut sqlite3_file) -> c_int {
    0
}

static METHODS: sqlite3_io_methods = sqlite3_io_methods {
    iVersion: 2,
    xClose: Some(close),
    xRead: Some(read),
    xWrite: Some(write),
    xTruncate: Some(truncate),
    xSync: Some(sync),
    xFileSize: Some(size),
    xLock: Some(lock),
    xUnlock: Some(unlock),
    xCheckReservedLock: Some(reserved),
    xFileControl: Some(control),
    xSectorSize: None,
    xDeviceCharacteristics: Some(device),
    xShmMap: Some(share),
    xShmLock: Some(hold),
    xShmBarrier: Some(barrier),
    xShmUnmap: Some(unshare),
    xFetch: None,
    xUnfetch: None,
};

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};

    use super::*;

    /// T3 Code: a different program, because SQLite shares its files with all of the same program.
    struct T3 {
        file: PathBuf,
        shell: Child,
    }

    impl T3 {
        fn new(name: &str) -> Self {
            let file = std::env::temp_dir().join(format!("inhuman resources%{name}?{}", std::process::id()));
            Self { shell: Self::start(&file), file }
        }

        fn start(file: &Path) -> Child {
            let mut shell = Command::new("/usr/bin/sqlite3");
            shell.args(["-batch", "-bail"]).arg(file).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap()
        }

        /// This waits until it is done, and an error is the end.
        fn run(&mut self, sql: &str) {
            writeln!(self.shell.stdin.as_mut().unwrap(), "{sql};\n.print done").unwrap();
            let mut said = BufReader::with_capacity(1, self.shell.stdout.as_mut().unwrap()).lines();
            assert!(said.any(|line| line.unwrap() == "done"), "{sql}");
        }

        /// It stops, and it starts again with a part of its files.
        fn again(&mut self, killed: bool, gone: &[&str]) {
            if killed {
                self.run("BEGIN; UPDATE things SET text = 'no' || text");
                self.shell.kill().unwrap();
            }
            drop(self.shell.stdin.take());
            self.shell.wait().unwrap();
            for end in gone {
                _ = std::fs::remove_file(format!("{}{end}", self.file.display()));
            }
            self.shell = Self::start(&self.file);
            self.ready();
        }

        fn ready(&mut self) {
            self.run(
                "PRAGMA busy_timeout = 0; PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 40;
                 CREATE TABLE IF NOT EXISTS things (id INTEGER PRIMARY KEY, text TEXT)",
            );
        }
    }

    impl Drop for T3 {
        fn drop(&mut self) {
            _ = self.shell.kill();
            _ = self.shell.wait();
            for end in ["", "-wal", "-shm"] {
                _ = std::fs::remove_file(format!("{}{end}", self.file.display()));
            }
        }
    }

    /// All that is in the file, for who asks for it now.
    fn all(db: &Db) -> Result<Vec<(i64, i64)>> {
        let mut rows = db.prepare("SELECT id, length(text) + unicode(text) FROM things ORDER BY id")?;
        rows.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    }

    /// How many files of T3 Code this program has open. It must not be able to write in one of them.
    fn open_files(t3: &T3) -> usize {
        unsafe extern "C" {
            fn fcntl(file: c_int, what: c_int, ...) -> c_int;
        }
        const FLAGS: c_int = 3;
        const PATH: c_int = 50;
        let name = t3.file.file_name().unwrap().as_bytes();
        let open = (0..256).filter(|&file| {
            let mut path = [0u8; 1024];
            let known = unsafe { fcntl(file, PATH, path.as_mut_ptr()) } == 0;
            let ours = known && path.windows(name.len()).any(|part| part == name);
            assert!(!ours || unsafe { fcntl(file, FLAGS) } & 3 == 0, "it can write in {file}");
            ours
        });
        open.count()
    }

    #[test]
    fn who_comes_back_sees_the_same_as_who_is_new() {
        let mut t3 = T3::new("door");
        t3.ready();
        let (mut kept, mut stayed) = (None::<Db>, 0);
        let mut dice = 7u64;
        for round in 0..1500 {
            let mut roll = |sides: u64| {
                dice = dice.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
                (dice >> 33) % sides
            };
            for _ in 0..roll(4) {
                let (id, long, letter) = (roll(60), roll(9000), 65 + roll(26));
                let sql = match roll(80) {
                    0..60 => format!("REPLACE INTO things VALUES ({id}, printf('%.*c', {long} + 1, char({letter})))"),
                    60..70 => format!("DELETE FROM things WHERE id < {id} / 2"),
                    // Pages in the log that nobody may see.
                    70..73 => "PRAGMA cache_size = 5; BEGIN; UPDATE things SET text = 'no' || text; ROLLBACK".into(),
                    73 => "PRAGMA wal_checkpoint(PASSIVE)".into(),
                    74 => "PRAGMA wal_checkpoint(TRUNCATE)".into(),
                    75 => format!("CREATE INDEX IF NOT EXISTS i{} ON things (text)", roll(3)),
                    76 => format!("DROP INDEX IF EXISTS i{}", roll(3)),
                    // This fails when somebody has the file open.
                    77 => "PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT; PRAGMA journal_mode = DELETE;
                           VACUUM; PRAGMA locking_mode = NORMAL; PRAGMA journal_mode = WAL"
                        .into(),
                    78 => "VACUUM".into(),
                    _ => {
                        // Sometimes it starts with an other file. Its SQLite takes the log away when it
                        // stops, and the one of macOS lets it stay.
                        let gone = [&["-wal", "-shm"][..], &["", "-wal", "-shm"], &[]][roll(3) as usize];
                        t3.again(roll(2) == 0, gone);
                        continue;
                    }
                };
                t3.run(&sql);
            }
            assert_eq!(open_files(&t3), 0, "{round}");
            // A disk can have a clock that is not exact.
            _ = std::fs::File::open(&t3.file).and_then(|f| f.set_modified(std::time::UNIX_EPOCH));
            let old = kept.take().and_then(|db| db.again(&t3.file));
            stayed += old.is_some() as i32;
            let Ok(db) = old.map_or_else(|| Db::open(&t3.file), Ok) else {
                // Before the first write there is no log, and then nobody who only reads can open the file.
                assert!(Db::usual(&t3.file).is_err(), "{round}");
                continue;
            };
            let now = all(&db);
            assert_eq!(open_files(&t3), 3, "{round}");
            assert_eq!(now, all(&Db::usual(&t3.file).unwrap()), "{round}");
            if roll(8) == 0 {
                // T3 Code writes between two queries of one look.
                t3.run("UPDATE things SET text = text || 'x'; PRAGMA wal_checkpoint");
                assert_eq!(all(&db), all(&Db::usual(&t3.file).unwrap()), "{round}, second query");
            }
            kept = db.shut();
        }
        assert!(stayed > 1200, "it came back only {stayed} times");
    }

    #[test]
    fn nobody_stays_with_a_file_that_is_gone() {
        let mut t3 = T3::new("gone");
        t3.ready();
        t3.run("INSERT INTO things VALUES (1, 'a')");
        let db = Db::open(&t3.file).unwrap();
        // T3 Code gets a different file during the look.
        t3.again(true, &["", "-wal", "-shm"]);
        t3.run("INSERT INTO things VALUES (2, 'b')");
        _ = all(&db); // This can be an error.
        assert!(db.shut().and_then(|db| db.again(&t3.file)).is_none());
        // T3 Code does not run: SQLite makes its own index of the log, and that is for one look.
        t3.shell.kill().unwrap();
        t3.shell.wait().unwrap();
        let db = Db::open(&t3.file).unwrap();
        assert_eq!(all(&db).unwrap().first().map(|row| row.0), Some(2));
        assert!(db.shut().is_none());
    }
}
