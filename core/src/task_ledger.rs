//! P0-03 durable intent and one-shot claim adapter. NOT a Git executor.
//! No IPC or application startup wiring yet. Production must first provide an
//! independently verified private application directory, canonical resource IDs,
//! an exclusive recovery coordinator and actual process/repository evidence.
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{fs::OpenOptions, path::{Path,PathBuf}, sync::atomic::{AtomicU64, Ordering}, time::Duration};

const SCHEMA: &str = include_str!("task_ledger.sql");
const APP_ID: i64 = 1195656241;
const SCHEMA_VERSION: i64 = 1;
const DB_MAX: i64 = 16 * 1024 * 1024;
const TASK_MAX: i64 = 10_000;
const RESOURCE_MAX: usize = 8;
static INSTANCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Invalid, Conflict, Busy, Limit, Storage(i32), UnknownSchema, NoPermit, Stale, Invariant }
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode as Code;
        match error {
            rusqlite::Error::SqliteFailure(err, _) if matches!(err.code, Code::DatabaseBusy | Code::DatabaseLocked) => Self::Busy,
            rusqlite::Error::SqliteFailure(err, _) if err.code == Code::DiskFull => Self::Limit,
            rusqlite::Error::SqliteFailure(err, _) => Self::Storage(err.extended_code),
            _ => Self::Storage(-1), // Never include SQL, filenames, tokens or raw DB errors in task output.
        }
    }
}
type Result<T> = std::result::Result<T, Error>;

/// Opaque 256-bit identity or evidence reference, not a raw path, remote URL,
/// command, secret or repository content. Derivation belongs to the trusted
/// core; this adapter does not validate that a digest describes reality.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Key(pub [u8;32]);
impl Key {
    fn parse(value: &str) -> Result<Self> {
        if value.len() != 64 || !value.as_bytes().iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) {
            return Err(Error::Invariant);
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16).map_err(|_| Error::Invariant)?;
        }
        Ok(Self(bytes))
    }
    fn hex(self) -> String {
        const DIGITS: &[u8] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for byte in self.0 { out.push(DIGITS[(byte >> 4) as usize] as char); out.push(DIGITS[(byte & 15) as usize] as char); }
        out
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Intent { Stage, Unstage, Commit, Branch, Checkout, Merge, Rebase, Reset, Push }
impl Intent {
    fn parse(value: &str) -> Result<Self> {
        [Self::Stage, Self::Unstage, Self::Commit, Self::Branch, Self::Checkout,
            Self::Merge, Self::Rebase, Self::Reset, Self::Push].into_iter()
            .find(|intent| intent.name() == value).ok_or(Error::Invariant)
    }
    fn name(self) -> &'static str {
        match self {
            Self::Stage => "stage", Self::Unstage => "unstage", Self::Commit => "commit",
            Self::Branch => "branch", Self::Checkout => "checkout", Self::Merge => "merge",
            Self::Rebase => "rebase", Self::Reset => "reset", Self::Push => "push",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Confirmation {
    pub plan: Key,
    pub dedup: Key,
    pub fingerprint: Key,
    pub repository: Key,
    pub intent: Intent,
    pub resources: Vec<Key>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State { Queued, Running, CancelRequested, Paused, Partial, Unknown, Completed, Failed, Canceled, Abandoned }
impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued", Self::Running => "running", Self::CancelRequested => "cancel_requested",
            Self::Paused => "paused", Self::Partial => "partial", Self::Unknown => "unknown",
            Self::Completed => "completed", Self::Failed => "failed", Self::Canceled => "canceled",
            Self::Abandoned => "abandoned",
        }
    }
    fn parse(name: &str) -> Result<Self> {
        for state in [Self::Queued,Self::Running,Self::CancelRequested,Self::Paused,Self::Partial,Self::Unknown,
            Self::Completed,Self::Failed,Self::Canceled,Self::Abandoned] {
            if state.name() == name { return Ok(state); }
        }
        Err(Error::Invariant)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Task { pub id: i64, pub state: State, pub sequence: i64 }

/// A lookup hint for an independently stored receipt. No resource lease,
/// confirmation, running capability or permission to retry is returned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Unresolved { pub task: Task, pub plan: Key, pub intent: Intent }

/// Not Clone, not Serialize, private fields. Fresh only after commit succeeds.
/// Dropping it intentionally strands the queued record; never reconstruct from DB.
#[must_use]
pub struct Ticket { instance: u64, task_id: i64 }
pub struct Submission { pub task: Task, pub ticket: Option<Ticket> }

/// Also one-shot and not persisted. Only a future trusted executor can map this
/// to one Git invocation. Do not use as proof a Git process actually started.
#[must_use]
pub struct Running { instance: u64, task_id: i64 }
impl Running { pub fn task_id(&self) -> i64 { self.task_id } }

/// The supplied evidence ref is a link to actual observations, not proof by
/// itself. Caller must verify process ended and read back the real resources
/// before reporting verified terminal state; UNKNOWN never releases anything.
pub enum Outcome {
    Unknown,
    Paused(Key),
    Partial(Key),
    Completed(Key),
    Failed(Key),
    Canceled(Key),
}
impl Outcome {
    fn fields(self) -> (State, Option<String>) {
        match self {
            Self::Unknown => (State::Unknown, None),
            Self::Paused(k) => (State::Paused, Some(k.hex())),
            Self::Partial(k) => (State::Partial, Some(k.hex())),
            Self::Completed(k) => (State::Completed, Some(k.hex())),
            Self::Failed(k) => (State::Failed, Some(k.hex())),
            Self::Canceled(k) => (State::Canceled, Some(k.hex())),
        }
    }
}
type FileId=(u64,u64);
struct Guard { path:PathBuf, parent:FileId, database:FileId }
pub struct Ledger { db: Connection, instance: u64, guard: Guard,
    #[cfg(test)] postcommit_hook:Option<Box<dyn FnOnce()+Send>> }
fn ioerr(e:std::io::Error)->Error {Error::Storage(e.raw_os_error().unwrap_or(-2))}
impl Guard {
    fn inspect(path:&Path)->Result<(FileId,FileId)>{
        use cap_fs_ext::MetadataExt as Cap;
        let checked=private_db_path(path)?;
        if checked!=path{return Err(Error::UnknownSchema);}
        let dir=cap_std::fs::Dir::open_ambient_dir(path.parent().ok_or(Error::Invalid)?,cap_std::ambient_authority()).map_err(ioerr)?;
        let md=dir.dir_metadata().map_err(ioerr)?;
        let parent=(Cap::dev(&md),Cap::ino(&md));
        let name=path.file_name().ok_or(Error::Invalid)?;
        let mut db=None;
        for suffix in ["","-journal","-wal","-shm"]{
            let mut entry=name.to_os_string();entry.push(suffix);
            let md=match dir.symlink_metadata(&entry){
                Ok(md)=>md,Err(e) if !suffix.is_empty() && e.kind()==std::io::ErrorKind::NotFound=>continue,
                Err(e)=>return Err(ioerr(e))
            };
            if !md.is_file() || Cap::nlink(&md)!=1 || Cap::dev(&md)!=parent.0 {return Err(Error::UnknownSchema);}
            #[cfg(unix)] {
                use cap_std::fs::MetadataExt;
                if md.uid()!=unsafe{libc::geteuid()} || md.mode()&0o077!=0 {return Err(Error::UnknownSchema);}
            }
            #[cfg(windows)] {
                use cap_std::fs::MetadataExt;
                if md.file_attributes()&0x400!=0 {return Err(Error::UnknownSchema);}
            }
            if suffix.is_empty(){db=Some((Cap::dev(&md),Cap::ino(&md)));}
        }
        Ok((parent,db.ok_or(Error::UnknownSchema)?))
    }
    fn check(&self)->Result<()>{
        if Self::inspect(&self.path)?!=(self.parent,self.database){return Err(Error::UnknownSchema);}
        Ok(())
    }
}


fn scalar(db: &Connection, sql: &str) -> Result<i64> {
    Ok(db.query_row(sql, [], |r| r.get(0))?)
}
fn schema_objects(db: &Connection) -> Result<Vec<(String,String,String,Option<String>)>> {
    let mut stmt = db.prepare("SELECT type,name,tbl_name,sql FROM sqlite_schema ORDER BY type,name LIMIT 64")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
fn task(db: &Connection, id: i64) -> Result<Task> {
    let (state, sequence) = db.query_row("SELECT state,sequence FROM task WHERE id=?1",
        [id], |r| Ok((r.get::<_,String>(0)?, r.get::<_,i64>(1)?)))
        .optional()?.ok_or(Error::Stale)?;
    Ok(Task { id, state: State::parse(&state)?, sequence })
}
fn private_db_path(path:&Path) -> Result<PathBuf> {
    if !path.is_absolute() { return Err(Error::Invalid); }
    let name=path.file_name().ok_or(Error::Invalid)?;
    let parent=path.parent().ok_or(Error::Invalid)?;
    // macOS temporary/app paths may begin with /var, a system alias for
    // /private/var. Resolve only the already-approved PARENT before opening
    // SQLite with NOFOLLOW. Never canonicalize a possibly linked DB file.
    #[cfg(unix)]
    let parent=parent.canonicalize().map_err(|e|Error::Storage(e.raw_os_error().unwrap_or(-2)))?;
    let md=std::fs::symlink_metadata(&parent).map_err(|e|Error::Storage(e.raw_os_error().unwrap_or(-2)))?;
    if !md.file_type().is_dir() { return Err(Error::UnknownSchema); }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if md.uid()!=unsafe{libc::geteuid()} || md.mode()&0o077!=0 { return Err(Error::UnknownSchema); }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if md.file_attributes()&0x400!=0 { return Err(Error::UnknownSchema); }
    }
    Ok(parent.join(name))
}
impl Ledger {
    /// Path must already be bound to a verified private application directory.
    /// Never use a user-supplied repository path. No existing file is truncated,
    /// overwritten, migrated, deleted or treated as a fresh DB.
    pub fn create_private(path: &Path) -> Result<Self> {
        let path=private_db_path(path)?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // If initialization fails, preserve the incomplete file; reopening
        // refuses an unknown schema. No destructive automatic repair.
        drop(options.open(&path).map_err(|e| Error::Storage(e.raw_os_error().unwrap_or(-2)))?);
        Self::open_impl(&path, true)
    }
    /// Reopen an existing DB. Never creates one or recovers by replaying tasks.
    pub fn open_private(path: &Path) -> Result<Self> { Self::open_impl(&private_db_path(path)?, false) }
    fn open_impl(path: &Path, initialize: bool) -> Result<Self> {
        let md = std::fs::symlink_metadata(path).map_err(|e| Error::Storage(e.raw_os_error().unwrap_or(-2)))?;
        if !md.file_type().is_file() || md.len() > DB_MAX as u64 { return Err(Error::UnknownSchema); }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if md.uid() != unsafe { libc::geteuid() } || md.mode() & 0o077 != 0 || md.nlink() != 1 {
                return Err(Error::UnknownSchema);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if md.file_attributes() & 0x400 != 0 { return Err(Error::UnknownSchema); }
        }
        let (parent,database)=Guard::inspect(path)?;
        let guard=Guard{path:path.to_owned(),parent,database};
        let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
        guard.check()?;
        db.busy_timeout(Duration::from_millis(250))?;
        if initialize {
            if md.len() != 0 || scalar(&db,"PRAGMA application_id")? != 0 ||
                scalar(&db,"PRAGMA user_version")? != 0 ||
                scalar(&db,"SELECT count(*) FROM sqlite_schema")? != 0 { return Err(Error::UnknownSchema); }
        } else if scalar(&db,"PRAGMA application_id")? != APP_ID ||
            scalar(&db,"PRAGMA user_version")? != SCHEMA_VERSION {
            return Err(Error::UnknownSchema);
        }
        let journal: String = db.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        if journal != "delete" { return Err(Error::UnknownSchema); }
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA synchronous=EXTRA;")?;
        if scalar(&db,"PRAGMA foreign_keys")? != 1 || scalar(&db,"PRAGMA trusted_schema")? != 0 ||
            scalar(&db,"PRAGMA synchronous")? != 3 { return Err(Error::Invariant); }
        let page_size = scalar(&db,"PRAGMA page_size")?;
        if !(512..=65536).contains(&page_size) || !(page_size as u64).is_power_of_two() { return Err(Error::UnknownSchema); }
        let max_pages = DB_MAX / page_size;
        if scalar(&db,"PRAGMA page_count")? > max_pages { return Err(Error::Limit); }
        if scalar(&db,&format!("PRAGMA max_page_count={max_pages}"))? != max_pages { return Err(Error::Limit); }
        if initialize {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA)?;
            tx.commit()?;
        }
        if scalar(&db,"PRAGMA application_id")? != APP_ID || scalar(&db,"PRAGMA user_version")? != SCHEMA_VERSION {
            return Err(Error::UnknownSchema);
        }
        // A copied DB with the right application_id but missing a trigger or
        // modified schema must not weaken the storage contract.
        let expected = Connection::open_in_memory()?;
        expected.execute_batch(SCHEMA)?;
        if schema_objects(&db)? != schema_objects(&expected)? { return Err(Error::UnknownSchema); }
        // Bounded DB, verify invariants before enabling even a new task. Do
        // not clear reservations or repair missing events on startup.
        let check: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if check != "ok" || db.query_row("PRAGMA foreign_key_check", [], |_| Ok(())).optional()?.is_some() {
            return Err(Error::Invariant);
        }
        if scalar(&db,"SELECT count(*) FROM task")? > TASK_MAX ||
            scalar(&db,"SELECT count(*) FROM task t WHERE
                t.resource_count != (SELECT count(*) FROM task_resource r WHERE r.task_id=t.id)
                OR t.sequence != (SELECT count(*) FROM task_event e WHERE e.task_id=t.id)
                OR NOT EXISTS(SELECT 1 FROM task_event e WHERE e.task_id=t.id AND e.sequence=t.sequence AND e.state=t.state AND e.evidence IS t.evidence)
                OR (t.state IN ('running','cancel_requested','paused','partial','unknown') AND
                    t.resource_count != (SELECT count(*) FROM reservation r WHERE r.task_id=t.id))
                OR (t.state IN ('queued','completed','failed','canceled','abandoned') AND
                    EXISTS(SELECT 1 FROM reservation r WHERE r.task_id=t.id))")? != 0 {
            return Err(Error::Invariant);
        }
        // No privilege can be reconstituted by reopening a DB, even if an
        // earlier connection of this process still holds a live ticket.
        let instance = INSTANCE.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| Error::Limit)?;
        guard.check()?;
        Ok(Self { db, instance, guard, #[cfg(test)] postcommit_hook:None })
    }
    fn postcommit(&mut self)->Result<()>{
        #[cfg(test)] if let Some(f)=self.postcommit_hook.take(){f();}
        self.guard.check()
    }
    pub fn get(&self, id: i64) -> Result<Task> { self.guard.check()?; task(&self.db, id) }
    /// Keyset pagination is scoped to a single repository. Other connections
    /// may finish tasks between pages. Always re-check identity and current
    /// state before reconciliation, even for a just-read entry.
    pub fn unresolved(&self, repository: Key, after_id: i64, limit: usize) -> Result<Vec<Unresolved>> {
        self.guard.check()?;
        if after_id < 0 || !(1..=100).contains(&limit) { return Err(Error::Invalid); }
        let mut statement = self.db.prepare(
            "SELECT id, state, sequence, plan_key, intent FROM task
             WHERE repository_key=?1 AND id>?2
               AND state IN ('queued','running','cancel_requested','paused','partial','unknown')
             ORDER BY id LIMIT ?3")?;
        let mut rows = statement.query(params![repository.hex(), after_id, limit as i64])?;
        let mut result = Vec::with_capacity(limit);
        while let Some(row) = rows.next()? {
            result.push(Unresolved {
                task: Task { id: row.get(0)?, state: State::parse(&row.get::<_, String>(1)?)?, sequence: row.get(2)? },
                plan: Key::parse(&row.get::<_, String>(3)?)?,
                intent: Intent::parse(&row.get::<_, String>(4)?)?,
            });
        }
        Ok(result)
    }
    pub(crate) fn lookup_plan(&self,repository:Key,plan:Key)->Result<Option<Task>>{
        self.guard.check()?;
        let mut q=self.db.prepare("SELECT id,state,sequence FROM task WHERE repository_key=?1 AND plan_key=?2")?;
        let mut rows=q.query(params![repository.hex(),plan.hex()])?;
        if let Some(row)=rows.next()?{Ok(Some(Task{id:row.get(0)?,state:State::parse(&row.get::<_,String>(1)?)?,sequence:row.get(2)?}))}else{Ok(None)}
    }
    pub(crate) fn current_claim(&self, running: &Running) -> Result<Task> {
        if running.instance != self.instance { return Err(Error::NoPermit); }
        self.get(running.task_id)
    }
    /// Check the immutable identity of a persisted task before reconciliation.
    /// In particular, a missing record must never be "looked up" via submit:
    /// that would insert a new task and mint a ticket.
    pub fn verify_identity(&self, id: i64, confirmation: &Confirmation) -> Result<Task> {
        self.guard.check()?;
        let mut keys = confirmation.resources.iter().copied().map(Key::hex).collect::<Vec<_>>();
        if keys.is_empty() || keys.len() > RESOURCE_MAX { return Err(Error::Invalid); }
        keys.sort_unstable();
        let mut query = self.db.prepare(
            "SELECT r.resource_key FROM task t JOIN task_resource r ON t.id=r.task_id
             WHERE t.id=?1 AND t.plan_key=?2 AND t.dedup_key=?3 AND t.fingerprint=?4
             AND t.repository_key=?5 AND t.intent=?6 AND t.resource_count=?7
             ORDER BY r.resource_key LIMIT 9")?;
        let persisted = query.query_map(params![id, confirmation.plan.hex(), confirmation.dedup.hex(),
            confirmation.fingerprint.hex(), confirmation.repository.hex(), confirmation.intent.name(),
            keys.len() as i64], |row| row.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        if persisted != keys { return Err(Error::Conflict); }
        self.get(id)
    }
    pub fn events(&self, id: i64) -> Result<Vec<(i64,State)>> {
        self.guard.check()?;
        let mut statement = self.db.prepare("SELECT sequence,state FROM task_event WHERE task_id=?1 ORDER BY sequence LIMIT 17")?;
        let mut rows = statement.query([id])?;
        let mut events = Vec::new();
        while let Some(row) = rows.next()? {
            if events.len() == 16 { return Err(Error::Invariant); }
            events.push((row.get(0)?, State::parse(&row.get::<_,String>(1)?)?));
        }
        Ok(events)
    }
    /// Persist a confirmed plan exactly once. A retry with either an existing
    /// plan ID or dedup key can only look up the original matching identity.
    pub fn submit(&mut self, confirmation: &Confirmation) -> Result<Submission> {
        let mut resources = confirmation.resources.clone();
        if resources.is_empty() || resources.len() > RESOURCE_MAX { return Err(Error::Invalid); }
        resources.sort_unstable();
        if resources.windows(2).any(|w| w[0]==w[1]) { return Err(Error::Invalid); }
        let mut keys: Vec<String> = resources.into_iter().map(Key::hex).collect();
        keys.sort_unstable();
        let identity = (confirmation.plan.hex(),confirmation.dedup.hex(),confirmation.fingerprint.hex(),
            confirmation.repository.hex(),confirmation.intent.name());
        self.guard.check()?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = {
            let mut stmt = tx.prepare("SELECT id,plan_key,dedup_key,fingerprint,repository_key,intent FROM task WHERE plan_key=?1 OR dedup_key=?2 LIMIT 2")?;
            let mut rows = stmt.query(params![&identity.0,&identity.1])?;
            if let Some(row) = rows.next()? {
                let id: i64 = row.get(0)?;
                if row.get::<_,String>(1)? != identity.0 || row.get::<_,String>(2)? != identity.1 ||
                    row.get::<_,String>(3)? != identity.2 || row.get::<_,String>(4)? != identity.3 ||
                    row.get::<_,String>(5)? != identity.4 || rows.next()?.is_some() { return Err(Error::Conflict); }
                Some(id)
            } else { None }
        };
        if let Some(id) = existing {
            let persisted = {
                let mut stmt = tx.prepare("SELECT resource_key FROM task_resource WHERE task_id=?1 ORDER BY resource_key LIMIT 9")?;
                let mapped = stmt.query_map([id], |r| r.get::<_,String>(0))?;
                mapped.collect::<rusqlite::Result<Vec<_>>>()?
            };
            if persisted != keys { return Err(Error::Conflict); }
            let status = task(&tx, id)?;
            self.guard.check()?; tx.commit()?; self.postcommit()?;
            return Ok(Submission { task: status, ticket: None });
        }
        if scalar(&tx,"SELECT count(*) FROM task")? >= TASK_MAX { return Err(Error::Limit); }
        tx.execute("INSERT INTO task(plan_key,dedup_key,fingerprint,repository_key,intent,resource_count,state,sequence)
            VALUES(?1,?2,?3,?4,?5,?6,'queued',1)",
            params![&identity.0,&identity.1,&identity.2,&identity.3,identity.4,keys.len() as i64])?;
        let id = tx.last_insert_rowid();
        for key in &keys { tx.execute("INSERT INTO task_resource(task_id,resource_key) VALUES(?1,?2)",params![id,key])?; }
        let status = task(&tx,id)?;
        self.guard.check()?; tx.commit()?; self.postcommit()?; // no ticket on commit error or if process died here
        Ok(Submission { task: status, ticket: Some(Ticket { task_id:id, instance:self.instance }) })
    }
    /// Consume a fresh, local ticket. Reservations and running event commit
    /// together before returning. A blocked or failed claim consumes the ticket;
    /// another request cannot reissue it. No work is run by this function.
    pub fn claim(&mut self, ticket: Ticket) -> Result<Running> {
        if ticket.instance != self.instance { return Err(Error::NoPermit); }
        let id = ticket.task_id;
        self.guard.check()?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if task(&tx,id)?.state != State::Queued { return Err(Error::Stale); }
        let overlap: i64 = tx.query_row("SELECT count(*) FROM task_resource r JOIN reservation held ON held.resource_key=r.resource_key WHERE r.task_id=?1",[id],|r|r.get(0))?;
        if overlap != 0 { return Err(Error::Busy); }
        if tx.execute("UPDATE task SET state='running',sequence=sequence+1 WHERE id=?1 AND state='queued'",[id])? != 1 {
            return Err(Error::Stale);
        }
        let (expected, actual): (i64,i64) = tx.query_row("SELECT resource_count,
            (SELECT count(*) FROM reservation WHERE task_id=?1) FROM task WHERE id=?1",[id],
            |r|Ok((r.get(0)?,r.get(1)?)))?;
        if expected != actual { return Err(Error::Invariant); }
        self.guard.check()?; tx.commit()?; self.postcommit()?;
        Ok(Running { instance:self.instance, task_id:id })
    }
    pub fn request_cancel(&mut self, id: i64) -> Result<Task> {
        self.guard.check()?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = task(&tx,id)?;
        if previous.state == State::CancelRequested { self.guard.check()?; tx.commit()?; self.postcommit()?; return Ok(previous); }
        if previous.state != State::Running { return Err(Error::Stale); }
        tx.execute("UPDATE task SET state='cancel_requested',sequence=sequence+1 WHERE id=?1",[id])?;
        let status=task(&tx,id)?;
        self.guard.check()?; tx.commit()?; self.postcommit()?;
        Ok(status)
    }
    /// Explicitly abandon a queued plan that cannot be claimed anymore. It
    /// never launched through this adapter; a replacement requires a new plan.
    pub fn abandon_queued(&mut self, id: i64) -> Result<Task> {
        self.transition(id, None, &[State::Queued], State::Abandoned, None)
    }
    pub fn record_outcome(&mut self, running: Running, outcome: Outcome) -> Result<Task> {
        if running.instance != self.instance { return Err(Error::NoPermit); }
        let (state,evidence) = outcome.fields();
        self.transition(running.task_id,None,&[State::Running,State::CancelRequested],state,evidence)
    }
    /// Call ONLY after a separate coordinator confirms that the original
    /// executor is no longer able to write. UNKNOWN holds all reservations.
    /// No recovery transition can ever return a ticket or Running capability.
    /// Pass the exact task read before the external observation. Re-read it in
    /// the write transaction to fence off late results from another window.
    pub fn reconcile_after_verification(&mut self, observed: Task, outcome: Outcome) -> Result<Task> {
        let (state,evidence) = outcome.fields();
        self.transition(observed.id, Some(observed),
            &[State::Running, State::CancelRequested, State::Paused, State::Unknown, State::Partial], state, evidence)
    }
    fn transition(&mut self,id:i64,observed:Option<Task>,allowed:&[State],next:State,evidence:Option<String>) -> Result<Task> {
        self.guard.check()?;
        let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current=task(&tx,id)?;
        if !allowed.contains(&current.state) || observed.is_some_and(|old| current != old) {
            return Err(Error::Stale);
        }
        tx.execute("UPDATE task SET state=?1,sequence=sequence+1,evidence=?2 WHERE id=?3",
            params![next.name(),evidence,id])?;
        let status=task(&tx,id)?;
        if matches!(next,State::Completed|State::Failed|State::Canceled) &&
            tx.query_row("SELECT count(*) FROM reservation WHERE task_id=?1",[id],|r|r.get::<_,i64>(0))? != 0 {
            return Err(Error::Invariant);
        }
        self.guard.check()?; tx.commit()?; self.postcommit()?;
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn private_tempdir()->tempfile::TempDir {
        let mut builder=tempfile::Builder::new();
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; builder.permissions(std::fs::Permissions::from_mode(0o700)); }
        builder.tempdir().unwrap()
    }
    fn k(n:u8)->Key { Key([n;32]) }
    fn confirmation(n:u8,resources:Vec<Key>)->Confirmation {
        Confirmation { plan:k(n),dedup:k(n+32),fingerprint:k(n+64),repository:k(255),
            intent:Intent::Stage,resources }
    }
    #[test]
    fn unresolved_is_repository_scoped_read_only_and_paginated_by_id() {
        let root = private_tempdir();
        let path = root.path().join("tasks.sqlite");
        let mut db = Ledger::create_private(&path).unwrap();
        let mut other = confirmation(2, vec![k(101)]);
        other.repository = k(254);
        let queued = db.submit(&confirmation(1, vec![k(100)])).unwrap().task;
        let foreign = db.submit(&other).unwrap().task;
        let abandoned = db.submit(&confirmation(3, vec![k(102)])).unwrap().task;
        db.abandon_queued(abandoned.id).unwrap();
        let mut action = confirmation(4, vec![k(103)]);
        action.intent = Intent::Unstage;
        let submission = db.submit(&action).unwrap();
        let running = db.claim(submission.ticket.unwrap()).unwrap();
        let id = running.task_id();
        db.request_cancel(id).unwrap();
        let second = Ledger::open_private(&path).unwrap();
        for (after, limit) in [(-1, 1), (0, 0), (0, 101)] {
            assert_eq!(second.unresolved(k(255), after, limit), Err(Error::Invalid));
        }
        assert_eq!(second.unresolved(k(254), 0, 100).unwrap()[0].task, foreign);
        let first = second.unresolved(k(255), 0, 1).unwrap();
        assert_eq!(first, [Unresolved { task: queued, plan: k(1), intent: Intent::Stage }]);
        db.abandon_queued(queued.id).unwrap();
        let remaining = second.unresolved(k(255), first[0].task.id, 100).unwrap();
        assert_eq!(remaining, [Unresolved { task: db.get(id).unwrap(), plan: k(4), intent: Intent::Unstage }]);
        assert_eq!(remaining[0].task.state, State::CancelRequested);
        assert!(second.unresolved(k(255), id, 1).unwrap().is_empty());
        db.record_outcome(running, Outcome::Unknown).unwrap();
        let current = second.unresolved(k(255), 0, 100).unwrap()[0].task;
        assert_eq!(current.state, State::Unknown);
        let events = db.events(id).unwrap();
        for stale in [remaining[0].task, Task { sequence: current.sequence - 1, ..current }] {
            assert_eq!(db.reconcile_after_verification(stale, Outcome::Completed(k(88))), Err(Error::Stale));
            assert_eq!(db.events(id).unwrap(), events);
            assert_eq!(scalar(&db.db, "SELECT count(*) FROM reservation").unwrap(), 1);
        }
        db.reconcile_after_verification(current, Outcome::Completed(k(88))).unwrap();
        assert!(second.unresolved(k(255), 0, 100).unwrap().is_empty());
        assert!(db.submit(&action).unwrap().ticket.is_none());
    }
    #[test]
    fn duplicate_restart_and_resource_conflict_never_create_second_ticket() {
        let root=private_tempdir(); let path=root.path().join("task.sqlite");
        let mut l=Ledger::create_private(&path).unwrap();
        let a=confirmation(1,vec![k(200)]);
        let first=l.submit(&a).unwrap(); let id=first.task.id;
        let mut other=Ledger::open_private(&path).unwrap();
        assert!(other.submit(&a).unwrap().ticket.is_none());
        let mut changed=a.clone(); changed.fingerprint=k(88);
        assert!(matches!(other.submit(&changed),Err(Error::Conflict)));
        let mut changed=a.clone(); changed.dedup=k(99);
        assert!(matches!(l.submit(&changed),Err(Error::Conflict)));
        let running=l.claim(first.ticket.unwrap()).unwrap();
        let b=confirmation(2,vec![k(200),k(201)]);
        let queued=other.submit(&b).unwrap();
        assert!(matches!(other.claim(queued.ticket.unwrap()),Err(Error::Busy)));
        assert_eq!(other.get(queued.task.id).unwrap().state,State::Queued);
        assert!(other.submit(&b).unwrap().ticket.is_none());
        assert_eq!(scalar(&l.db,"SELECT count(*) FROM reservation").unwrap(),1);
        assert_eq!(l.request_cancel(id).unwrap().state,State::CancelRequested);
        assert_eq!(l.record_outcome(running,Outcome::Unknown).unwrap().state,State::Unknown);
        assert!(l.db.execute("DELETE FROM reservation",[]).is_err());
        drop(l); drop(other);
        let mut reopened=Ledger::open_private(&path).unwrap();
        assert!(reopened.submit(&a).unwrap().ticket.is_none());
        assert_eq!(scalar(&reopened.db,"SELECT count(*) FROM reservation").unwrap(),1);
        let unknown = reopened.get(id).unwrap();
        assert_eq!(reopened.reconcile_after_verification(unknown,Outcome::Completed(k(220))).unwrap().state,State::Completed);
        assert_eq!(scalar(&reopened.db,"SELECT count(*) FROM reservation").unwrap(),0);
        assert_eq!(reopened.events(id).unwrap(),vec![(1,State::Queued),(2,State::Running),(3,State::CancelRequested),(4,State::Unknown),(5,State::Completed)]);
        assert!(reopened.submit(&a).unwrap().ticket.is_none());
    }
    #[cfg(unix)]
    #[test]
    fn canonical_private_parent_allows_system_alias_but_database_link_is_rejected() {
        let root=private_tempdir();
        let aliases=private_tempdir();
        let alias=aliases.path().join("alias");
        std::os::unix::fs::symlink(root.path(),&alias).unwrap();
        let actual=root.path().join("task.sqlite");
        drop(Ledger::create_private(&alias.join("task.sqlite")).unwrap());
        assert!(Ledger::open_private(&actual).is_ok());
        let final_link=root.path().join("linked.sqlite");
        std::os::unix::fs::symlink(&actual,&final_link).unwrap();
        assert!(matches!(Ledger::open_private(&final_link),Err(Error::UnknownSchema)));
    }
    #[test]
    fn refuses_multilink_database_and_journal_family_without_mutating_targets(){
        let root=private_tempdir(); let path=root.path().join("task.sqlite");
        drop(Ledger::create_private(&path).unwrap());
        let decoy=root.path().join("unrelated");std::fs::write(&decoy,b"sentinel").unwrap();
        for suffix in ["-journal","-wal","-shm"]{
            let side=root.path().join(format!("task.sqlite{suffix}"));
            std::fs::hard_link(&decoy,&side).unwrap();
            assert!(matches!(Ledger::open_private(&path),Err(Error::UnknownSchema)));
            assert_eq!(std::fs::read(&decoy).unwrap(),b"sentinel");std::fs::remove_file(side).unwrap();
        }
        std::fs::hard_link(&path,root.path().join("alias")).unwrap();
        assert!(matches!(Ledger::open_private(&path),Err(Error::UnknownSchema)));
    }
    #[cfg(unix)]
    #[test]
    fn hot_journal_child(){
        let Some(root)=std::env::var_os("GITDOCK_LEDGER_DEATH_FIXTURE") else{return;};
        let root=PathBuf::from(root);assert_eq!(std::fs::read(root.join("fixture")).unwrap(),b"GitDock ledger death test");
        let mut l=Ledger::open_private(&root.join("tasks")).unwrap();
        let tx=l.submit(&confirmation(39,vec![k(11)])).unwrap();let _claim=l.claim(tx.ticket.unwrap()).unwrap();
        // Dirty and spill database pages under an uncommitted rollback journal.
        // A dead process cannot run Drop or roll this transaction back itself.
        l.db.execute_batch("PRAGMA cache_size=4; BEGIN IMMEDIATE; CREATE TABLE interrupted(x BLOB);").unwrap();
        for _ in 0..80{l.db.execute("INSERT INTO interrupted VALUES(zeroblob(8000))",[]).unwrap();}
        std::fs::write(root.join("ready"),b"ready").unwrap();
        loop{std::thread::park();}
    }
    #[cfg(unix)]
    #[test]
    fn real_hot_journal_recovery_preserves_committed_claim_without_new_permit(){
        use std::time::Instant;
        let root=private_tempdir();let path=root.path().join("tasks");drop(Ledger::create_private(&path).unwrap());
        std::fs::write(root.path().join("fixture"),b"GitDock ledger death test").unwrap();
        let mut child=std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact","task_ledger::tests::hot_journal_child"])
            .env("GITDOCK_LEDGER_DEATH_FIXTURE",root.path()).stdout(std::process::Stdio::null()).spawn().unwrap();
        let ready=root.path().join("ready");let start=Instant::now();
        while !ready.exists()&&start.elapsed()<Duration::from_secs(15)&&child.try_wait().unwrap().is_none(){std::thread::sleep(Duration::from_millis(10));}
        let _=child.kill();let _=child.wait();assert!(ready.exists());
        let journal=std::fs::read(root.path().join("tasks-journal")).unwrap();
        assert_eq!(&journal[..8],&[0xd9,0xd5,0x05,0xf9,0x20,0xa1,0x63,0xd7]);
        let mut restarted=Ledger::open_private(&path).unwrap();
        let retry=restarted.submit(&confirmation(39,vec![k(11)])).unwrap();assert!(retry.ticket.is_none());
        assert_eq!(retry.task.state,State::Running);
        assert_eq!(scalar(&restarted.db,"SELECT count(*) FROM sqlite_schema WHERE name='interrupted'").unwrap(),0);
    }
    #[cfg(unix)]
    #[test]
    fn committed_claim_on_replaced_database_does_not_return_permit(){
        let root=private_tempdir();let path=root.path().join("task.sqlite");let saved=root.path().join("original");
        let mut ledger=Ledger::create_private(&path).unwrap();let intent=confirmation(19,vec![k(98)]);
        let queued=ledger.submit(&intent).unwrap();let id=queued.task.id;
        let (p,s)=(path.clone(),saved.clone());
        ledger.postcommit_hook=Some(Box::new(move||{
            std::fs::rename(&p,s).unwrap();std::fs::write(&p,b"replacement").unwrap();
        }));
        assert!(matches!(ledger.claim(queued.ticket.unwrap()),Err(Error::UnknownSchema)));
        drop(ledger);assert_eq!(std::fs::read(path).unwrap(),b"replacement");
        let mut reopened=Ledger::open_private(&saved).unwrap();
        assert_eq!(reopened.get(id).unwrap().state,State::Running);
        assert!(reopened.submit(&intent).unwrap().ticket.is_none());
    }
    #[test]
    fn queued_and_running_records_survive_dropped_executor_and_reject_unknown_schema() {
        let root=private_tempdir(); let path=root.path().join("task.sqlite");
        let a=confirmation(3,vec![k(200)]);
        let b=confirmation(4,vec![k(201)]);
        let (queued,running);
        {
            let mut l=Ledger::create_private(&path).unwrap();
            let first=l.submit(&a).unwrap(); queued=first.task.id; drop(first.ticket);
            let second=l.submit(&b).unwrap(); running=second.task.id;
            drop(l.claim(second.ticket.unwrap()).unwrap());
        }
        assert!(Ledger::create_private(&path).is_err());
        let mut l=Ledger::open_private(&path).unwrap();
        assert_eq!(l.get(queued).unwrap().state,State::Queued);
        assert_eq!(l.get(running).unwrap().state,State::Running);
        assert!(l.submit(&a).unwrap().ticket.is_none());
        assert!(l.submit(&b).unwrap().ticket.is_none());
        assert_eq!(l.abandon_queued(queued).unwrap().state,State::Abandoned);
        assert_eq!(scalar(&l.db,"SELECT count(*) FROM reservation").unwrap(),1);
        let unknown=root.path().join("unknown.sqlite");
        let mut options=std::fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
        use std::io::Write;
        options.open(&unknown).unwrap().write_all(b"not a database").unwrap();
        let before=std::fs::read(&unknown).unwrap();
        assert!(Ledger::open_private(&unknown).is_err());
        assert_eq!(std::fs::read(&unknown).unwrap(),before);
        drop(l);
        // A private copy with missing safety triggers is rejected, not repaired.
        let raw=Connection::open(&path).unwrap();
        raw.execute_batch("DROP TRIGGER task_claim_resources").unwrap();
        drop(raw);
        assert!(matches!(Ledger::open_private(&path),Err(Error::UnknownSchema)));
    }
}
