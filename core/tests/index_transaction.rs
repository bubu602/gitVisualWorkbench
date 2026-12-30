//! Only this test executable implements index publication. It allocates its
//! own repositories, backup store, restore directory and ledger under TempDir.
//! No user-selected directory, executable, patch, hook or network endpoint.
mod support;
#[path = "transactions/backup_inspect.rs"]
mod backup_inspect;
#[path = "transactions/born.rs"]
mod born;
use support::TempDir;
use gitdock_core::{
    backup_archive::{write_archive, Archive},
    backup_manifest::{ContentRef, EntryKind, IndexEntry, ObjectFormat, Platform, RefState, WorktreeEntry},
    index_transaction::{restore_independent, Active, CheckedBackup, Error, Image, IndependentImage,
        LockedIndex, Prepared, Publication, Receipt, RecoveryGuard, RestoreTarget, Result, Review},
    selection::{Binding, Blob, Intent, Plan, Snapshot},
    task_ledger::{self, Key, Ledger, State, Task},
};
use sha2::{Digest, Sha256};
use std::{cell::Cell, collections::BTreeMap, fs::{self, File, OpenOptions}, io::{Cursor, Write}, path::{Path, PathBuf},
    process::{Command, Stdio}, rc::Rc};

const FILE: &str = "focus.txt";
const ORIGINAL: &[u8] = b"head first\nmiddle\nhead last\n";
const STAGED: &[u8] = b"index first\nmiddle\nindex last\n";
const LIVE: &[u8] = b"worktree first\nmiddle\nworktree last\n";
const MODE: u32 = 0o100644;
fn blob(bytes: Vec<u8>) -> Blob { Blob::Regular { mode: MODE, bytes } }
fn bytes(value: &Blob) -> &[u8] {
    let Blob::Regular { bytes, .. } = value else { panic!("ordinary fixture file") };
    bytes
}
fn digest(data: &[u8]) -> Key { Key(Sha256::digest(data).into()) }
fn content(data: &[u8]) -> ContentRef {
    ContentRef { digest: digest(data).0.to_vec(), length: data.len() as u64 }
}
fn hex(data: &[u8]) -> String { data.iter().map(|b| format!("{b:02x}")).collect() }
fn line(bytes: Vec<u8>) -> Vec<u8> { bytes.strip_suffix(b"\n").unwrap().to_vec() }
fn persist(path: &Path, data: &[u8]) {
    let mut file = OpenOptions::new().create_new(true).write(true).open(path).unwrap();
    file.write_all(data).unwrap();
    file.sync_all().unwrap();
    #[cfg(unix)]
    File::open(path.parent().unwrap()).unwrap().sync_all().unwrap();
}

fn run(root: &Path, args: &[&str], input: Option<&[u8]>, index: Option<&Path>) -> Vec<u8> {
    let out = git_output(root, args, input, index);
    assert_eq!(out.status.code(), Some(if args[0] == "diff" { 1 } else { 0 }),
        "fixture command {:?}: {}", args, String::from_utf8_lossy(&out.stderr));
    out.stdout
}
fn git_output(root: &Path, args: &[&str], input: Option<&[u8]>, index: Option<&Path>) -> std::process::Output {
    let mut cmd = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") { cmd.env_remove(name); }
    }
    if let Some(path) = index { cmd.env("GIT_INDEX_FILE", path); }
    cmd.current_dir(root).env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap())
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_OPTIONAL_LOCKS", "0").env("GIT_ALLOW_PROTOCOL", "").env("GIT_TERMINAL_PROMPT", "0")
        .args(["--no-pager", "-c", "core.autocrlf=false", "-c", "core.filemode=false",
            "-c", "core.fsmonitor=false", "-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args).stdout(Stdio::piped()).stderr(Stdio::piped())
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn().unwrap();
    if let Some(data) = input { child.stdin.take().unwrap().write_all(data).unwrap(); }
    child.wait_with_output().unwrap()
}
fn git(root: &Path, args: &[&str]) -> Vec<u8> { run(root, args, None, None) }
fn init(root: &Path, format: &str) {
    fs::create_dir(root).unwrap();
    git(root, &["init", "--template=", "-q", "-b", "main", &format!("--object-format={format}")]);
}
fn hash(root: &Path, data: &[u8], write: bool) -> Vec<u8> {
    let mut args = vec!["hash-object", "--stdin"];
    if write { args.push("-w"); }
    line(run(root, &args, Some(data), None))
}
fn physical_mode(path: &Path) -> u32 {
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; fs::metadata(path).unwrap().permissions().mode() & 0o777 }
    #[cfg(not(unix))]
    { let _ = path; 0o644 }
}

// Closed fixture profile: flat tree, fixed local branch names, ordinary regular files,
// no hooks, filters, optional locks, linked worktrees or sparse/split index.
fn observe(root: &Path) -> Image {
    let repo = digest(root.as_os_str().as_encoded_bytes());
    let head_oid = line(git(root, &["rev-parse", "HEAD"]));
    let head_ref = line(git(root, &["symbolic-ref", "HEAD"]));
    let mut index = Vec::new();
    let mut selected = None;
    let output = git(root, &["ls-files", "--stage", "-z"]);
    for record in output.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let (header, path) = std::str::from_utf8(record).unwrap().split_once('\t').unwrap();
        let fields: Vec<_> = header.split(' ').collect();
        assert_eq!((fields[0], fields[2]), ("100644", "0"));
        let data = git(root, &["cat-file", "blob", fields[1]]);
        assert_eq!(hash(root, &data, false), fields[1].as_bytes());
        index.push(IndexEntry { path_key: path.as_bytes().to_vec(), mode: MODE,
            oid: fields[1].as_bytes().to_vec(), blob: Some(content(&data)) });
        if path == FILE { selected = Some(blob(data)); }
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == ".git" { continue; }
        assert!(entry.file_type().unwrap().is_file());
        files.push(WorktreeEntry {
            path_key: entry.file_name().to_str().unwrap().as_bytes().to_vec(), kind: EntryKind::Regular as i32,
            mode: physical_mode(&entry.path()), content: Some(content(&fs::read(entry.path()).unwrap())),
        });
    }
    files.sort_by(|a, b| a.path_key.cmp(&b.path_key));
    let refs = String::from_utf8(git(root, &["for-each-ref", "--sort=refname", "--format=%(refname) %(objectname)", "refs/heads/"])).unwrap()
        .lines().map(|row| { let (name, oid) = row.split_once(' ').unwrap();
            RefState { name: name.as_bytes().to_vec(), oid: oid.as_bytes().to_vec() }
        }).collect();
    Image {
        repository: repo, tree: Image::tree_key(repo, root.to_str().unwrap()),
        safeguards: digest(&fs::read(root.join(".git/config")).unwrap()),
        index_image: digest(&fs::read(root.join(".git/index")).unwrap()),
        format: if head_oid.len() == 40 { ObjectFormat::Sha1 } else { ObjectFormat::Sha256 },
        platform: if cfg!(windows) { Platform::Windows } else { Platform::Unix },
        refs,
        head_ref, head_oid, index, files, path: FILE.as_bytes().to_vec(),
        head_blob: blob(git(root, &["show", "HEAD:focus.txt"])), index_blob: selected.unwrap(),
        live_blob: blob(fs::read(root.join(FILE)).unwrap()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SwapAfter { Import, Index, Worktree, ReadBack }

#[derive(Default)]
struct RestoreTrace {
    import: Cell<u32>,
    index: Cell<u32>,
    worktree: Cell<u32>,
    read_back: Cell<u32>,
}

struct NewRepository {
    root: PathBuf,
    bundle: Option<tempfile::NamedTempFile>,
    fail_path: Option<&'static [u8]>,
    diverge: bool,
    seal: [u8; 32],
    swap_after: Option<SwapAfter>,
    trace: std::rc::Rc<RestoreTrace>,
}

fn directory_seal(path: &Path) -> Result<[u8; 32]> {
    let meta = fs::symlink_metadata(path).map_err(|_| Error::Unverified)?;
    if meta.file_type().is_symlink() || !meta.is_dir() { return Err(Error::Unverified); }
    let mut digest = Sha256::new();
    digest.update(path.as_os_str().as_encoded_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        digest.update(meta.dev().to_le_bytes());
        digest.update(meta.ino().to_le_bytes());
    }
    #[cfg(windows)]
    {
        // Production identity uses cap-std dev/ino; std by-handle IDs are unstable.
        use cap_fs_ext::MetadataExt;
        use cap_std::fs::Dir;
        use std::os::windows::fs::MetadataExt as WinMetadataExt;
        if meta.file_attributes() & 0x400 != 0 { return Err(Error::Unverified); }
        let dir = Dir::open_ambient_dir(path, cap_std::ambient_authority()).map_err(|_| Error::Unverified)?;
        let opened = dir.dir_metadata().map_err(|_| Error::Unverified)?;
        if !opened.is_dir() { return Err(Error::Unverified); }
        digest.update(opened.dev().to_le_bytes());
        digest.update(opened.ino().to_le_bytes());
    }
    Ok(digest.finalize().into())
}

fn replace_destination(root: &Path) {
    let displaced = root.with_extension("replaced");
    fs::rename(root, &displaced).unwrap();
    fs::create_dir(root).unwrap();
}

impl NewRepository {
    fn create(root: &Path, format: ObjectFormat, platform: Platform) -> Result<Self> {
        if root.try_exists().map_err(|_| Error::Unverified)? { return Err(Error::Busy); }
        if platform != if cfg!(windows) { Platform::Windows } else { Platform::Unix } {
            return Err(Error::Unsupported);
        }
        init(root, if format == ObjectFormat::Sha1 { "sha1" } else { "sha256" });
        Ok(Self {
            root: root.to_owned(), bundle: None, fail_path: None, diverge: false,
            seal: directory_seal(root)?, swap_after: None, trace: std::rc::Rc::new(RestoreTrace::default()),
        })
    }

    fn maybe_swap(&self, stage: SwapAfter) {
        if self.swap_after == Some(stage) { replace_destination(&self.root); }
    }
}

impl RestoreTarget for NewRepository {
    fn identity(&self) -> Result<(Key, Key)> {
        if directory_seal(&self.root)? != self.seal { return Err(Error::Unverified); }
        let repo = digest(self.root.as_os_str().as_encoded_bytes());
        Ok((repo, Image::tree_key(repo, self.root.to_str().unwrap())))
    }

    fn bundle_sink(&mut self) -> Result<&mut dyn Write> {
        if self.bundle.is_some() { return Err(Error::Invalid); }
        Ok(self.bundle.insert(tempfile::NamedTempFile::new().unwrap()))
    }

    fn import_history(&mut self, head_ref: &[u8], head_oid: &[u8], refs: &[RefState]) -> Result<()> {
        if head_ref != b"refs/heads/main" || !refs.iter().any(|r| r.name == head_ref && r.oid == head_oid) ||
            refs.iter().any(|r| r.name != head_ref && r.name != b"refs/heads/old") { return Err(Error::Unsupported); }
        let file = self.bundle.take().ok_or(Error::Invalid)?;
        file.as_file().sync_all().unwrap();
        let path = file.into_temp_path();
        git(&self.root, &["bundle", "unbundle", path.to_str().unwrap()]);
        for r in refs {
            git(&self.root, &["update-ref", std::str::from_utf8(&r.name).unwrap(), std::str::from_utf8(&r.oid).unwrap(), ""]);
        }
        self.trace.import.set(self.trace.import.get() + 1);
        self.maybe_swap(SwapAfter::Import);
        Ok(())
    }

    fn add_index(&mut self, entry: &IndexEntry, data: &[u8]) -> Result<()> {
        let name = std::str::from_utf8(&entry.path_key).unwrap();
        if !matches!(name, FILE | "other") || entry.mode != MODE { return Err(Error::Unsupported); }
        if hash(&self.root, data, true) != entry.oid { return Err(Error::Unverified); }
        let oid = std::str::from_utf8(&entry.oid).unwrap();
        git(&self.root, &["update-index", "--add", "--cacheinfo", &format!("100644,{oid},{name}")]);
        self.trace.index.set(self.trace.index.get() + 1);
        self.maybe_swap(SwapAfter::Index);
        Ok(())
    }

    fn create_worktree(&mut self, entry: &WorktreeEntry, data: Option<&[u8]>) -> Result<()> {
        if self.fail_path == Some(entry.path_key.as_slice()) { return Err(Error::Unverified); }
        let name = std::str::from_utf8(&entry.path_key).unwrap();
        if !matches!(name, FILE | "other" | "loose" | "empty") { return Err(Error::Unsupported); }
        persist(&self.root.join(name), data.ok_or(Error::Unsupported)?);
        self.trace.worktree.set(self.trace.worktree.get() + 1);
        self.maybe_swap(SwapAfter::Worktree);
        Ok(())
    }

    fn read_back(self) -> Result<Image> {
        self.trace.read_back.set(self.trace.read_back.get() + 1);
        if directory_seal(&self.root)? != self.seal { return Err(Error::Unverified); }
        if self.diverge { fs::write(self.root.join("loose"), b"late change").unwrap(); }
        let image = observe(&self.root);
        if self.swap_after == Some(SwapAfter::ReadBack) {
            replace_destination(&self.root);
            return Err(Error::Unverified);
        }
        if directory_seal(&self.root)? != self.seal { return Err(Error::Unverified); }
        Ok(image)
    }
}

struct Fixture {
    _temp: TempDir,
    source: PathBuf,
    vault: PathBuf,
    database: PathBuf,
    publications: Cell<usize>,
}
impl Fixture {
    fn new(format: &str) -> Self {
        let temp = TempDir::new().unwrap();
        let source = temp.path().join("repo");
        let vault = temp.path().join("vault");
        fs::create_dir(&vault).unwrap();
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&vault, fs::Permissions::from_mode(0o700)).unwrap(); }
        init(&source, format);
        fs::write(source.join(FILE), ORIGINAL).unwrap();
        fs::write(source.join("other"), b"outside head\n").unwrap();
        git(&source, &["add", "--", "."]);
        git(&source, &["-c", "user.name=Fixture", "-c", "user.email=f@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "-qm", "base"]);
        fs::write(source.join(FILE), STAGED).unwrap();
        fs::write(source.join("other"), b"outside index\n").unwrap();
        git(&source, &["add", "--", "."]);
        fs::write(source.join(FILE), LIVE).unwrap();
        fs::write(source.join("other"), b"outside worktree\n").unwrap();
        fs::write(source.join("loose"), b"untracked\0bytes").unwrap();
        fs::write(source.join("empty"), b"").unwrap();
        let database = vault.join("tasks.sqlite");
        Ledger::create_private(&database).unwrap();
        Self { _temp: temp, source, vault, database, publications: Cell::new(0) }
    }

    fn ledger(&self) -> Ledger { Ledger::open_private(&self.database).unwrap() }
    fn archive_path(&self, plan: Key) -> PathBuf {
        self.vault.join(format!("{}.gda", hex(&plan.0)))
    }
    fn receipt_path(&self, plan: Key) -> PathBuf {
        self.vault.join(format!("{}.receipt", hex(&plan.0)))
    }
    fn unresolved(&self, ledger: &Ledger) -> task_ledger::Unresolved {
        let repository = digest(self.source.as_os_str().as_encoded_bytes());
        let pending = ledger.unresolved(repository, 0, 100).unwrap();
        assert_eq!(pending.len(), 1);
        pending[0]
    }
    fn backup(&self, review: &Review, source: &Image) -> Archive<File> {
        self.backup_with(review.plan_key(), |bundle| review.manifest(source, bundle).unwrap())
    }
    fn backup_with(&self, plan: Key, make_manifest: impl FnOnce(ContentRef) -> gitdock_core::backup_manifest::Manifest) -> Archive<File> {
        let scratch = tempfile::tempdir_in(&self.vault).unwrap();
        let path = scratch.path().join("history.bundle");
        git(&self.source, &["bundle", "create", path.to_str().unwrap(), "--all"]);
        let history = fs::read(&path).unwrap();
        let bundle = content(&history);
        let mut objects = BTreeMap::from([(bundle.digest.clone(), history)]);
        let manifest = make_manifest(bundle);
        for entry in &manifest.index {
            let data = git(&self.source, &["cat-file", "blob", std::str::from_utf8(&entry.oid).unwrap()]);
            assert_eq!(entry.blob.as_ref(), Some(&content(&data)));
            objects.insert(content(&data).digest, data);
        }
        for entry in &manifest.worktree {
            let data = fs::read(self.source.join(std::str::from_utf8(&entry.path_key).unwrap())).unwrap();
            assert_eq!(entry.content.as_ref(), Some(&content(&data)));
            objects.insert(content(&data).digest, data);
        }
        let archive = self.archive_path(plan);
        let mut file = OpenOptions::new().create_new(true).write(true).open(&archive).unwrap();
        let report = write_archive(&mut file, &manifest, |reference|
            Ok(Cursor::new(objects.remove(&reference.digest).unwrap())), || false).unwrap();
        assert!(objects.is_empty());
        file.sync_all().unwrap();
        drop(file);
        #[cfg(unix)]
        File::open(&self.vault).unwrap().sync_all().unwrap();
        drop(scratch);
        let reopened = Archive::open(File::open(&archive).unwrap(), || false).unwrap();
        assert_eq!(reopened.initial_report(), report);
        reopened
    }

    fn restore(archive: &mut Archive<File>, root: &Path) -> IndependentImage {
        let digest = archive.initial_report().manifest_digest;
        restore_independent(archive, digest, |format, platform| NewRepository::create(root, format, platform),
            || false).unwrap()
    }

    fn review(&self, before: &Image, intent: Intent, generation: u64) -> Review {
        let binding = Binding { repository: self.source.to_str().unwrap().to_string(), intent,
            snapshot: hex(&before.index_image.0), generation, path_key: before.path.clone() };
        let target = if intent == Intent::Stage { &before.live_blob } else { &before.head_blob };
        let scratch = tempfile::tempdir_in(&self.vault).unwrap();
        fs::write(scratch.path().join("old"), bytes(&before.index_blob)).unwrap();
        fs::write(scratch.path().join("new"), bytes(target)).unwrap();
        let patch = git(scratch.path(), &["diff", "--no-index", "--no-ext-diff", "--no-textconv",
            "--no-color", "--unified=0", "--src-prefix=a/", "--dst-prefix=b/", "--", "old", "new"]);
        let snapshot = Snapshot::parse(binding.clone(), before.index_blob.clone(), target.clone(), &patch).unwrap();
        let ids: Vec<_> = snapshot.edit_ids().filter(|id| id.hunk == 0).collect();
        assert_eq!(ids.len(), 2);
        Review::prepare(&snapshot, &binding, &ids, before, |data| Ok(hash(&self.source, data, false))).unwrap()
    }

    fn plan(&self, intent: Intent) -> (Prepared, Vec<u8>) {
        let before = observe(&self.source);
        let review = self.review(&before, intent, 1);
        let mut archive = self.backup(&review, &before);
        let restored = Self::restore(&mut archive, &self.vault.join("independent"));
        let prepared = review.verify(&before, &restored, &mut archive, || false).unwrap();
        let receipt = self.receipt_path(prepared.receipt().plan_key());
        persist(&receipt, &prepared.receipt().encode());
        (prepared, fs::read(receipt).unwrap())
    }

    fn activate(&self, ledger: &mut Ledger, intent: Intent) -> (Active, Vec<u8>) {
        let (prepared, receipt) = self.plan(intent);
        let (_, pending) = prepared.confirm(ledger, &receipt).unwrap();
        (pending.unwrap().claim(ledger).unwrap(), receipt)
    }

    fn check_backup(&self, receipt: &Receipt) -> Result<CheckedBackup> {
        let file = File::open(self.archive_path(receipt.plan_key())).map_err(|_| Error::Unverified)?;
        let stored = fs::read(self.receipt_path(receipt.plan_key())).map_err(|_| Error::Unverified)?;
        if receipt.encode() != stored { return Err(Error::Unverified); }
        receipt.recheck_backup(file, || false)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault { None, EditFile, ReplaceIndex, BreakBackup, Cancel, LoseReply, Diverge, Crash, DamageLock }

struct Lock<'a> {
    fixture: &'a Fixture,
    path: PathBuf,
    handle: Option<File>,
    fault: Fault,
    object: Option<(Vec<u8>, Vec<u8>)>,
    prepared_image: Option<Key>,
}

impl<'a> Lock<'a> {
    fn acquire(fixture: &'a Fixture, fault: Fault) -> Result<Self> {
        let path = fixture.source.join(".git/index.lock");
        let handle = OpenOptions::new().create_new(true).read(true).write(true).open(&path)
            .map_err(|_| Error::Busy)?;
        Ok(Self { fixture, path, handle: Some(handle), fault, object: None, prepared_image: None })
    }
    fn ours(&self) -> bool {
        use cap_fs_ext::MetadataExt;
        use cap_std::fs::{Dir, File as CapFile};
        let Some(handle) = self.handle.as_ref() else { return false; };
        let opened = CapFile::from_std(handle.try_clone().unwrap()).metadata().unwrap();
        let dir = Dir::open_ambient_dir(self.path.parent().unwrap(), cap_std::ambient_authority()).unwrap();
        let Ok(current) = dir.symlink_metadata("index.lock") else { return false; };
        current.is_file() && current.nlink() == 1 && current.dev() == opened.dev() && current.ino() == opened.ino()
    }
}
impl Drop for Lock<'_> {
    fn drop(&mut self) {
        if self.ours() {
            drop(self.handle.take());
            // This guard exists only in the allocated disposable fixture.
            fs::remove_file(&self.path).unwrap();
        }
    }
}
impl LockedIndex for Lock<'_> {
    fn observe(&self) -> Result<Image> {
        if !self.ours() { return Err(Error::Stale); }
        if self.prepared_image.is_some_and(|image| digest(&fs::read(&self.path).unwrap()) != image) {
            return Err(Error::Stale);
        }
        Ok(observe(&self.fixture.source))
    }
    fn verify_backup(&self, receipt: &Receipt) -> Result<CheckedBackup> {
        self.fixture.check_backup(receipt)
    }
    fn prepare(&mut self, plan: &Plan) -> Result<()> {
        let f = self.fixture;
        assert_eq!(plan.binding.path_key, FILE.as_bytes());
        let private = f.vault.join("private-index");
        let index = f.source.join(".git/index");
        let data = bytes(&plan.result);
        let oid = hash(&f.source, data, false);
        let command = format!("100644,{},{FILE}", std::str::from_utf8(&oid).unwrap());
        fs::copy(&index, &private).unwrap();
        run(&f.source, &["update-index", "--cacheinfo", &command], None, Some(&private));
        let replacement = fs::read(&private).unwrap();
        let handle = self.handle.as_mut().unwrap();
        handle.write_all(&replacement).unwrap();
        handle.sync_all().unwrap();
        self.prepared_image = Some(digest(&replacement));
        self.object = Some((data.to_vec(), oid));
        match self.fault {
            Fault::EditFile => fs::write(f.source.join(FILE), b"external edit\n").unwrap(),
            Fault::ReplaceIndex => {
                // Same visible blobs, different raw index. Emulate a writer
                // ignoring the real lock, without executing in a user repo.
                fs::copy(&index, &private).unwrap();
                run(&f.source, &["update-index", "--assume-unchanged", "other"], None, Some(&private));
                fs::copy(&private, &index).unwrap();
            }
            Fault::BreakBackup => fs::write(f.archive_path(f.unresolved(&f.ledger()).plan), b"broken").unwrap(),
            Fault::DamageLock => fs::write(&self.path, b"broken candidate").unwrap(),
            Fault::Cancel => {
                let mut ledger = f.ledger();
                let task = f.unresolved(&ledger).task;
                ledger.request_cancel(task.id).unwrap();
            }
            _ => {}
        }
        Ok(())
    }
    fn publish(mut self) -> Publication {
        if !self.ours() { return Publication::Rejected; }
        let (data, expected) = self.object.take().unwrap();
        let f = self.fixture;
        let actual = hash(&f.source, &data, true);
        if actual != expected || !self.ours() ||
            self.prepared_image != Some(digest(&fs::read(&self.path).unwrap())) { return Publication::Unknown; }
        fs::rename(&self.path, f.source.join(".git/index")).unwrap();
        drop(self.handle.take());
        f.publications.set(f.publications.get() + 1);
        match self.fault {
            Fault::LoseReply => return Publication::Unknown,
            Fault::Diverge => fs::write(f.source.join("other"), b"late edit\n").unwrap(),
            Fault::Crash => std::process::exit(73),
            _ => {}
        }
        Publication::Published
    }
}

// Synchronous adapter, after all Git subprocesses were waited for and the
// writer dropped. A surviving lock prevents a recovery observation.
impl RecoveryGuard for Fixture {
    fn observe_after_stop(&self, _: Task) -> Result<Image> {
        if self.source.join(".git/index.lock").exists() { return Err(Error::Busy); }
        Ok(observe(&self.source))
    }
    fn verify_backup(&self, receipt: &Receipt) -> Result<CheckedBackup> {
        self.check_backup(receipt)
    }
}

fn execute(f: &Fixture, ledger: &mut Ledger, active: Active, fault: Fault) -> Result<Task> {
    active.execute(ledger, || Lock::acquire(f, fault), || Ok(observe(&f.source)))
}

#[test]
fn a_single_archive_rebuilds_all_layers_without_the_source_or_collection_directory() {
    for format in ["sha1", "sha256"] {
        let isolated = TempDir::new().unwrap();
        let copy = isolated.path().join("only.gda");
        let (source, expected, seal) = {
            let f = Fixture::new(format);
            let before = observe(&f.source);
            let review = f.review(&before, Intent::Stage, 1);
            let archive = f.backup(&review, &before);
            let seal = archive.initial_report().manifest_digest;
            persist(&copy, &fs::read(f.archive_path(review.plan_key())).unwrap());
            (f._temp.path().to_owned(), before, seal)
        };
        assert!(!source.exists(), "the fixture must be gone before reconstruction");
        assert_eq!(fs::read_dir(isolated.path()).unwrap().count(), 1);
        let mut archive = Archive::open(File::open(&copy).unwrap(), || false).unwrap();
        let root = isolated.path().join("recovered");
        let actual = restore_independent(&mut archive, seal,
            |format, platform| NewRepository::create(&root, format, platform), || false).unwrap();
        let image = actual.image();
        assert_ne!(image.repository, expected.repository);
        assert_eq!(image.refs, expected.refs);
        assert_eq!(image.head_ref, expected.head_ref);
        assert_eq!(image.head_oid, expected.head_oid);
        assert_eq!(image.index, expected.index);
        assert_eq!(image.files, expected.files);
        assert_eq!(git(&root, &["show", "HEAD:focus.txt"]), ORIGINAL);
        assert_eq!(git(&root, &["show", ":focus.txt"]), STAGED);
        assert_eq!(fs::read(root.join(FILE)).unwrap(), LIVE);
        assert_eq!(fs::read(root.join("loose")).unwrap(), b"untracked\0bytes");
        assert!(!root.join(".git/objects/info/alternates").exists());
        git(&root, &["fsck", "--full", "--strict"]);
    }
}

#[test]
fn failed_or_divergent_reconstruction_never_issues_a_ticket_and_preserves_the_archive() {
    let f = Fixture::new("sha1");
    let before = observe(&f.source);
    let review = f.review(&before, Intent::Unstage, 4);
    let mut archive = f.backup(&review, &before);
    let seal = archive.initial_report().manifest_digest;
    let original = fs::read(f.archive_path(review.plan_key())).unwrap();
    let partial = f.vault.join("partial");
    let mut wrong = seal;
    wrong[0] ^= 1;
    assert!(matches!(restore_independent(&mut archive, wrong,
        |fmt, os| NewRepository::create(&partial, fmt, os), || false), Err(Error::Unverified)));
    assert!(!partial.exists());
    assert!(matches!(restore_independent(&mut archive, seal,
        |fmt, os| NewRepository::create(&partial, fmt, os), || true), Err(Error::Canceled)));
    assert!(!partial.exists());
    assert!(matches!(restore_independent(&mut archive, seal, |fmt, os| {
        let mut target = NewRepository::create(&partial, fmt, os)?;
        target.fail_path = Some(b"loose");
        Ok(target)
    }, || false), Err(Error::Unverified)));
    assert_eq!(fs::read(partial.join(FILE)).unwrap(), LIVE);
    assert!(!partial.join("loose").exists());
    assert!(matches!(restore_independent(&mut archive, seal,
        |fmt, os| NewRepository::create(&partial, fmt, os), || false), Err(Error::Busy)));
    assert!(matches!(restore_independent(&mut archive, seal, |fmt, os| {
        let mut target = NewRepository::create(&f.vault.join("diverged"), fmt, os)?;
        target.diverge = true;
        Ok(target)
    }, || false), Err(Error::Unverified)));
    assert_eq!(fs::read(f.archive_path(review.plan_key())).unwrap(), original);
    assert!(f.ledger().unresolved(before.repository, 0, 100).unwrap().is_empty());
    assert_eq!(f.publications.get(), 0);
    assert_eq!(observe(&f.source).index_image, before.index_image);
    // A fresh target can still recover. A bad persisted receipt cannot be
    // confirmed, even when the independent reconstruction itself succeeded.
    let restored = Fixture::restore(&mut archive, &f.vault.join("fresh"));
    let prepared = review.verify(&before, &restored, &mut archive, || false).unwrap();
    let mut damaged = prepared.receipt().encode();
    damaged.pop();
    assert!(matches!(prepared.confirm(&mut f.ledger(), &damaged), Err(Error::Unverified)));
    assert!(f.ledger().unresolved(before.repository, 0, 100).unwrap().is_empty());
}

#[test]
fn stage_and_unstage_only_the_reviewed_hunk_with_an_independent_restore() {
    for format in ["sha1", "sha256"] {
        for intent in [Intent::Stage, Intent::Unstage] {
            let f = Fixture::new(format);
            let mut db = f.ledger();
            let (active, _) = f.activate(&mut db, intent);
            let task = execute(&f, &mut db, active, Fault::None).unwrap();
            assert_eq!(task.state, State::Completed);
            assert_eq!(db.events(task.id).unwrap(), [(1, State::Queued), (2, State::Running), (3, State::Completed)]);
            assert_eq!(f.publications.get(), 1);
            let expected = if intent == Intent::Stage { b"worktree first\nmiddle\nindex last\n".as_slice() }
                else { b"head first\nmiddle\nindex last\n" };
            assert_eq!(git(&f.source, &["show", ":focus.txt"]), expected);
            assert_eq!(git(&f.source, &["show", ":other"]), b"outside index\n");
            assert_eq!(fs::read(f.source.join(FILE)).unwrap(), LIVE);
            assert_eq!(fs::read(f.source.join("loose")).unwrap(), b"untracked\0bytes");
            assert_eq!(git(&f.vault.join("independent"), &["show", ":focus.txt"]), STAGED);
            assert!(!f.source.join(".git/index.lock").exists());
        }
    }
}

#[test]
fn late_edits_corruption_and_cancel_do_not_publish_a_prepared_index() {
    for fault in [Fault::EditFile, Fault::ReplaceIndex, Fault::BreakBackup, Fault::Cancel, Fault::DamageLock] {
        let f = Fixture::new("sha1");
        let mut db = f.ledger();
        let (active, _) = f.activate(&mut db, Intent::Stage);
        let before = fs::read(f.source.join(".git/index")).unwrap();
        let id = active.task_id();
        let error = execute(&f, &mut db, active, fault).unwrap_err();
        match fault {
            Fault::BreakBackup => assert!(matches!(error, Error::Backup(_))),
            Fault::Cancel => assert_eq!(error, Error::Canceled),
            _ => assert_eq!(error, Error::Stale),
        }
        assert_eq!(f.publications.get(), 0);
        assert_eq!(db.get(id).unwrap().state, if fault == Fault::Cancel { State::Canceled } else { State::Failed });
        assert_eq!(git(&f.source, &["show", ":focus.txt"]), STAGED);
        let after = fs::read(f.source.join(".git/index")).unwrap();
        assert_eq!(before != after, fault == Fault::ReplaceIndex);
        assert!(!f.source.join(".git/index.lock").exists());
    }
}

#[test]
fn foreign_lock_survives_and_duplicate_confirmation_has_no_ticket() {
    let f = Fixture::new("sha256");
    let mut db = f.ledger();
    let (active, stored) = f.activate(&mut db, Intent::Unstage);
    let before = observe(&f.source);
    let review = f.review(&before, Intent::Unstage, 1);
    let mut archive = Archive::open(File::open(f.archive_path(review.plan_key())).unwrap(), || false).unwrap();
    let second = Fixture::restore(&mut archive, &f.vault.join("second"));
    let duplicate = review.verify(&before, &second, &mut archive, || false).unwrap();
    let (same, ticket) = duplicate.confirm(&mut f.ledger(), &stored).unwrap();
    assert_eq!(same.id, active.task_id());
    assert!(ticket.is_none());
    let lock = f.source.join(".git/index.lock");
    persist(&lock, b"external");
    assert_eq!(execute(&f, &mut db, active, Fault::None), Err(Error::Busy));
    assert_eq!(fs::read(&lock).unwrap(), b"external");
    assert_eq!(db.get(same.id).unwrap().state, State::Failed);
    assert_eq!(f.publications.get(), 0);
}

#[test]
fn lost_acknowledgement_or_late_divergence_reopens_for_verification_only() {
    for fault in [Fault::LoseReply, Fault::Diverge] {
        let f = Fixture::new("sha256");
        let mut db = f.ledger();
        let (active, stored) = f.activate(&mut db, Intent::Stage);
        let id = active.task_id();
        execute(&f, &mut db, active, fault).unwrap();
        drop(db);
        let mut db = f.ledger();
        let state = match fault {
            Fault::Diverge => State::Partial,
            _ => State::Unknown,
        };
        assert_eq!(db.get(id).unwrap().state, state);
        let mut tampered = stored.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(matches!(Receipt::decode(&tampered).unwrap().reconcile(&mut db, id, &f),
            Err(Error::Ledger(task_ledger::Error::Conflict))));
        assert!(Receipt::decode(&stored[1..]).is_err());
        let entry = f.unresolved(&db);
        let receipt = Receipt::load_unresolved(&db, &entry, &fs::read(f.receipt_path(entry.plan)).unwrap()).unwrap();
        assert!(receipt.reconcile(&mut db, id + 1, &f).is_err());
        assert!(db.get(id + 1).is_err());
        let checked = receipt.reconcile(&mut db, id, &f).unwrap();
        if fault == Fault::Diverge {
            assert_eq!(checked.state, State::Partial);
            assert_eq!(fs::read(f.source.join("other")).unwrap(), b"late edit\n");
        } else {
            assert_eq!(checked.state, State::Completed);
            assert_eq!(receipt.reconcile(&mut db, id, &f), Err(Error::Stale));
            assert!(matches!(Receipt::load_unresolved(&db, &entry, &stored), Err(Error::Stale)));
        }
        assert_eq!(f.publications.get(), 1);
        assert_eq!(git(&f.source, &["show", ":focus.txt"]), b"worktree first\nmiddle\nindex last\n");
    }
}

#[test]
fn process_exit_after_index_rename_is_recovered_without_republication() {
    const FLAG: &str = "GITDOCK_TEST_INDEX_EXIT";
    if std::env::var_os(FLAG).as_deref() == Some(std::ffi::OsStr::new("after-rename")) {
        // The child can only operate on a fresh TempDir it allocates itself.
        let f = Fixture::new("sha1");
        let mut db = f.ledger();
        let (active, _) = f.activate(&mut db, Intent::Unstage);
        execute(&f, &mut db, active, Fault::Crash).unwrap();
        panic!("child should exit before recording an outcome");
    }
    let temp = TempDir::new().unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "process_exit_after_index_rename_is_recovered_without_republication"])
        .env(FLAG, "after-rename").env("TMPDIR", temp.path()).env("TMP", temp.path()).env("TEMP", temp.path())
        .stdin(Stdio::null()).status().unwrap();
    assert_eq!(child.code(), Some(73));
    let roots: Vec<_> = fs::read_dir(temp.path()).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.join("vault/tasks.sqlite").is_file()).collect();
    assert_eq!(roots.len(), 1);
    let source = roots[0].join("repo");
    let vault = roots[0].join("vault");
    let database = vault.join("tasks.sqlite");
    let f = Fixture { _temp: temp, source, vault, database, publications: Cell::new(0) };
    let mut db = f.ledger();
    let entry = f.unresolved(&db);
    let receipt = Receipt::load_unresolved(&db, &entry, &fs::read(f.receipt_path(entry.plan)).unwrap()).unwrap();
    assert_eq!(entry.task.state, State::Running);
    let index = fs::read(f.source.join(".git/index")).unwrap();
    assert_eq!(git(&f.source, &["show", ":focus.txt"]), b"head first\nmiddle\nindex last\n");
    assert_eq!(receipt.reconcile(&mut db, entry.task.id, &f).unwrap().state, State::Completed);
    assert!(db.unresolved(digest(f.source.as_os_str().as_encoded_bytes()), 0, 100).unwrap().is_empty());
    assert_eq!(db.events(entry.task.id).unwrap(), [(1, State::Queued), (2, State::Running), (3, State::Completed)]);
    assert_eq!(fs::read(f.source.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read(f.source.join(FILE)).unwrap(), LIVE);
    assert_eq!(f.publications.get(), 0);
}

#[test]
fn destination_identity_change_stops_later_restore_writes() {
    for format in ["sha1", "sha256"] {
        let f = Fixture::new(format);
        let before = observe(&f.source);
        assert!(before.files.iter().any(|entry| entry.path_key == b"empty" &&
            entry.content.as_ref().is_some_and(|content| content.length == 0)));
        assert_eq!(fs::read(f.source.join(FILE)).unwrap(), LIVE);
        assert_eq!(git(&f.source, &["show", ":focus.txt"]), STAGED);
        let review = f.review(&before, Intent::Stage, 7);
        let mut archive = f.backup(&review, &before);
        let seal = archive.initial_report().manifest_digest;
        let original = fs::read(f.archive_path(review.plan_key())).unwrap();
        let source_index = fs::read(f.source.join(".git/index")).unwrap();

        for (stage, name) in [
            (SwapAfter::Import, "import"),
            (SwapAfter::Index, "index"),
            (SwapAfter::Worktree, "worktree"),
            (SwapAfter::ReadBack, "readback"),
        ] {
            let root = f.vault.join(format!("swap-{name}"));
            let trace = Rc::new(RestoreTrace::default());
            let result = restore_independent(&mut archive, seal, |fmt, os| {
                let mut target = NewRepository::create(&root, fmt, os)?;
                target.swap_after = Some(stage);
                target.trace = Rc::clone(&trace);
                Ok(target)
            }, || false);
            assert!(matches!(result, Err(Error::Unverified)), "{format} {name}");
            assert_eq!(trace.import.get(), 1, "{format} {name}");
            match stage {
                SwapAfter::Import => {
                    assert_eq!((trace.index.get(), trace.worktree.get(), trace.read_back.get()), (0, 0, 0));
                }
                SwapAfter::Index => {
                    assert!(trace.index.get() >= 1);
                    assert_eq!((trace.worktree.get(), trace.read_back.get()), (0, 0));
                }
                SwapAfter::Worktree => {
                    assert!(trace.worktree.get() >= 1);
                    assert_eq!(trace.read_back.get(), 0);
                }
                SwapAfter::ReadBack => {
                    assert_eq!(trace.read_back.get(), 1);
                }
            }
            assert!(matches!(restore_independent(&mut archive, seal,
                |fmt, os| NewRepository::create(&root, fmt, os), || false), Err(Error::Busy)));
        }

        let missing = f.vault.join("missing-id");
        assert!(matches!(restore_independent(&mut archive, seal, |fmt, os| {
            let target = NewRepository::create(&missing, fmt, os)?;
            fs::remove_dir_all(&missing).unwrap();
            Ok(target)
        }, || false), Err(Error::Unverified)));

        assert_eq!(fs::read(f.archive_path(review.plan_key())).unwrap(), original);
        assert_eq!(fs::read(f.source.join(".git/index")).unwrap(), source_index);
        assert_eq!(observe(&f.source).index_image, before.index_image);
        assert!(f.ledger().unresolved(before.repository, 0, 100).unwrap().is_empty());
        assert_eq!(f.publications.get(), 0);

        let fresh = f.vault.join("fresh-after-swap");
        let restored = Fixture::restore(&mut archive, &fresh);
        assert_eq!(restored.image().files, before.files);
        assert_eq!(fs::read(fresh.join("empty")).unwrap(), b"");
        assert_eq!(fs::read(fresh.join(FILE)).unwrap(), LIVE);
        git(&fresh, &["fsck", "--full", "--strict"]);
    }
}
