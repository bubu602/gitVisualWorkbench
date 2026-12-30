//! Crash recovery for *new* GitDock-created caches. Never follow an alternate,
//! use a path from a manifest, or recursively delete a candidate. Recovery
//! only considers idle, old, unlocked leases and the exact known bare layout.
//! A crash during a Git invocation leaves BUSY; a failed invocation taints
//! the lease for the rest of the session.
use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt as CapMetadataExt, OpenOptionsFollowExt};
use cap_std::{ambient_authority, fs::{Dir, Metadata, OpenOptions}};
use fs2::FileExt;
use std::{fs::File, io::{self, Read, Seek, SeekFrom, Write},
    path::Path, sync::Mutex, time::{Duration, Instant, SystemTime}};

const PREFIX: &str = "gitdock-private-index-v2-";
const LEASE: &str = ".gitdock-cache-lease-v2";
const GRACE: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_MARKER: u64 = 4096;
const MAX_SCAN: usize = 512;
const MAX_CANDIDATES: usize = 8;
const MAX_REMOVALS: usize = 4;
const MAX_SCAN_TIME: Duration = Duration::from_millis(100);
const GRAPH_MAX: u64 = 128 * 1024 * 1024;
const IDLE: u8 = b'I';
const BUSY: u8 = b'B';

fn rejected() -> io::Error { reason("unverified private cache") }
fn step(label: &'static str, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{label}: {error}"))
}
fn reason(message: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }

struct State {
    file: File, certified: bool, active: bool, tainted: bool,
    // True only after a successful BUSY sync and until ANY attempt to publish
    // IDLE. Consecutive pages can reuse that durable barrier.
    durable_busy: bool,
}
pub(crate) struct Cache {
    // Close the lease before dropping TempDir (Windows sharing semantics).
    state: Mutex<State>,
    dir: PrivateDir,
}
impl Cache {
    pub(crate) fn new(temp: &Path) -> io::Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(PREFIX).rand_bytes(16);
        // tempfile directories otherwise inherit 0777 & umask, commonly 0755.
        // Set the private mode at creation, not by chmod after a visible mkdir.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        #[cfg(unix)]
        let dir = PrivateDir::new(builder.tempdir_in(temp)?)?;
        #[cfg(windows)]
        let dir = builder.keep(true).make_in(temp, owner::create_dir)?.into_file();
        let cap = verified_root(dir.path(),dir.identity())?;
        #[cfg(unix)]
        let lease = open_lease(&cap, true)?;
        #[cfg(windows)]
        let lease = owner::create_lease(dir.path())?;
        verify_live_lease(&cap,&lease)?;
        FileExt::try_lock_exclusive(&lease).map_err(|e| step("lock new cache lease", e))?;
        let mut state = State { file: lease, certified: false, active: false, tainted: false, durable_busy: false };
        state.file.write_all(b"B\nGITDOCK-PRIVATE-INDEX-V2\n").map_err(|e| step("write initial cache lease", e))?;
        state.file.sync_all().map_err(|e| step("flush initial cache lease", e))?;
        state.durable_busy = true;
        drop(cap);
        Ok(Self { state: Mutex::new(state), dir })
    }
    pub(crate) fn path(&self) -> &Path { self.dir.path() }

    fn checked_live_root(&self,lease:&File)->io::Result<Dir>{
        let root=verified_root(self.path(),self.dir.identity())?;
        verify_live_lease(&root,lease)?;
        Ok(root)
    }

    /// Only the two fixed native index names in this verified live private
    /// cache. A non-following metadata lookup treats files, directories,
    /// links and lock files alike as occupied; no overwrite or cleanup here.
    pub(crate) fn fixed_index_names_absent(&self)->io::Result<bool>{
        let state=self.state.lock().map_err(|_|rejected())?;
        if !state.active{return Err(rejected());}
        let root=self.checked_live_root(&state.file)?;
        for name in ["index","index.lock"]{
            match root.symlink_metadata(name){
                Ok(_)=>return Ok(false),
                Err(e)if e.kind()==io::ErrorKind::NotFound=>(),
                Err(e)=>return Err(e),
            }
        }
        Ok(true)
    }
    // A second handle cannot read an exclusively locked lease on Windows.
    // Test the entire private fixture, including its marker bytes and mtime,
    // through the original handle without dropping the lock or changing its cursor.
    #[cfg(test)]
    pub(crate) fn fixture_snapshot(&self)
        -> std::collections::BTreeMap<std::path::PathBuf, Option<(Vec<u8>, SystemTime)>> {
        let mut files = std::collections::BTreeMap::new();
        let root = self.path();
        let mut pending = vec![root.to_path_buf()];
        let mut state = self.state.lock().unwrap();
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                let key = path.strip_prefix(root).unwrap().to_path_buf();
                let md = entry.metadata().unwrap();
                if md.is_dir() {
                    pending.push(path);
                    files.insert(key, None);
                    continue;
                }
                assert!(md.is_file());
                let bytes = if key == Path::new(LEASE) {
                    let offset = state.file.stream_position().unwrap();
                    state.file.rewind().unwrap();
                    let mut bytes = Vec::new();
                    state.file.read_to_end(&mut bytes).unwrap();
                    state.file.seek(SeekFrom::Start(offset)).unwrap();
                    bytes
                } else { std::fs::read(path).unwrap() };
                files.insert(key, Some((bytes, md.modified().unwrap())));
            }
        }
        files
    }

    // Only certify at the end of a successful build. An unfamiliar Git init
    // layout/owner is supported for session use, but never for crash recovery.
    pub(crate) fn seal(&self) -> io::Result<()> {
        let mut state = self.state.lock().map_err(|_| rejected())?;
        let result = (|| -> io::Result<()> {
            let root = self.checked_live_root(&state.file)?;
            let name = self.path().file_name().and_then(|n| n.to_str()).ok_or_else(rejected)?;
            let layout = Layout::open(root, &state.file, name)?;
            state.durable_busy = false; // certificate rewrite must reestablish BUSY
            state.file.seek(SeekFrom::Start(0))?;
            state.file.set_len(0)?;
            // Publish the full certificate while BUSY and flush. Defer an
            // IDLE transition until a verified quiescent period.
            state.file.write_all(&[BUSY])?;
            state.file.write_all(&layout.certificate)?;
            state.file.sync_all()?;
            state.durable_busy = true;
            Ok(())
        })();
        state.certified = result.is_ok();
        if !state.certified { state.tainted = true; }
        result
    }

    pub(crate) fn begin(&self) -> io::Result<Use<'_>> {
        let mut state = self.state.lock().map_err(|_| rejected())?;
        if let Err(e)=self.checked_live_root(&state.file){state.tainted=true;return Err(e);}
        if state.active { return Err(rejected()); }
        // Never spawn a Git process until BUSY is durable, even if a failed
        // seal may have written an idle byte before a flush error. Uncertified
        // or tainted leases are never restored to IDLE.
        if !state.durable_busy {
            if let Err(error) = set_state(&mut state.file, BUSY) {
                state.tainted = true;
                return Err(error);
            }
            state.durable_busy = true;
        }
        state.active = true;
        Ok(Use { cache: self, done: false })
    }

    // A quiet period offers recovery of a crash-idle cache without flushing
    // twice for EVERY page in a continuous scroll. No background operation
    // may publish IDLE while any Git use is active or the session is tainted.
    pub(crate) fn mark_idle(&self) -> io::Result<()> {
        let mut state = self.state.lock().map_err(|_| rejected())?;
        if let Err(e)=self.checked_live_root(&state.file){state.tainted=true;return Err(e);}
        if !state.certified || state.active || state.tainted || !state.durable_busy { return Ok(()); }
        // Clear BEFORE attempting a write: if an IDLE byte reached disk but
        // sync failed, the next begin must still establish a new BUSY barrier.
        state.durable_busy = false;
        if let Err(error) = set_state(&mut state.file, IDLE) {
            state.tainted = true;
            return Err(error);
        }
        Ok(())
    }
}

pub(crate) struct Use<'a> { cache: &'a Cache, done: bool }
impl Use<'_> {
    pub(crate) fn finish(mut self) -> io::Result<()> {
        let mut state = self.cache.state.lock().map_err(|_| rejected())?;
        // Leave the durable BUSY marker intact across consecutive uses.
        state.active = false;
        self.done = true;
        Ok(())
    }
}
impl Drop for Use<'_> {
    fn drop(&mut self) {
        if !self.done {
            if let Ok(mut state) = self.cache.state.lock() {
                state.tainted = true;
                state.active = false;
                // Do not restore idle after timeout, cancellation, panic or
                // an uncertain process exit, even if a subsequent query works.
            }
        }
    }
}

fn set_state(file: &mut File, state: u8) -> io::Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&[state])?;
    file.sync_all()
}

fn valid_name(name: &str) -> bool {
    name.strip_prefix(PREFIX).is_some_and(|n| n.len() == 16 &&
        n.bytes().all(|b| b.is_ascii_alphanumeric()))
}
fn open_lease(root: &Dir, create: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(create).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = root.open_with(LEASE, &options)?;
    let md = file.metadata()?;
    if !md.is_file() || CapMetadataExt::nlink(&md) != 1 { return Err(rejected()); }
    let file = file.into_std();
    if !plain(&file.metadata()?) { return Err(rejected()); }
    Ok(file)
}

fn plain(md: &std::fs::Metadata) -> bool {
    if md.file_type().is_symlink() { return false; }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes junctions, mount points and non-symlink reparse tags.
        if md.file_attributes() & 0x400 != 0 { return false; }
    }
    true
}
fn id(md: &Metadata) -> (u64, u64) {
    (CapMetadataExt::dev(md), CapMetadataExt::ino(md))
}
fn checked_dir(parent: &Dir, name: &str, device: u64) -> io::Result<Dir> {
    let observed = parent.symlink_metadata(name)?;
    if !observed.is_dir() { return Err(reason("cache directory type")); }
    let dir = parent.open_dir_nofollow(name)?;
    let actual = dir.dir_metadata()?;
    if id(&actual) != id(&observed) || id(&actual).0 != device ||
        !plain(&dir.try_clone()?.into_std_file().metadata()?) { return Err(reason("cache directory identity")); }
    Ok(dir)
}
fn exact(dir: &Dir, expected: &[&str]) -> io::Result<()> {
    let mut found = Vec::new();
    for entry in dir.entries()? {
        if found.len() >= expected.len() { return Err(reason("cache layout contains extra entries")); }
        let entry = entry?;
        let name = entry.file_name().into_string().map_err(|_| rejected())?;
        if !expected.contains(&name.as_str()) || found.contains(&name) { return Err(reason("unknown cache layout entry")); }
        found.push(name);
    }
    if found.len() != expected.len() { return Err(reason("missing cache layout entry")); }
    Ok(())
}
#[derive(Clone, Copy, Eq, PartialEq)]
struct Stamp { device: u64, inode: u64, bytes: u64 }
fn regular(dir: &Dir, name: &str, device: u64, limit: u64) -> io::Result<Stamp> {
    let observed = dir.symlink_metadata(name)?;
    if !observed.is_file() || observed.len() == 0 || observed.len() > limit ||
        CapMetadataExt::nlink(&observed) != 1 || id(&observed).0 != device {
        return Err(reason("cache file type, size, link count or device"));
    }
    let mut opts = OpenOptions::new();
    opts.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = dir.open_with(name, &opts)?;
    let actual = file.metadata()?;
    if id(&actual) != id(&observed) || !actual.is_file() ||
        actual.len() != observed.len() || CapMetadataExt::nlink(&actual) != 1 ||
        !plain(&file.into_std().metadata()?) { return Err(reason("cache file identity")); }
    Ok(Stamp { device, inode: id(&actual).1, bytes: actual.len() })
}
fn remove_regular(dir: &Dir, name: &str, stamp: Stamp) -> io::Result<()> {
    if regular(dir, name, stamp.device, stamp.bytes)? != stamp { return Err(rejected()); }
    #[cfg(windows)]
    if dir.symlink_metadata(name)?.permissions().readonly() {
        return owner::remove_readonly(dir, name, stamp);
    }
    dir.remove_file(name)
}

struct Layout {
    root: Dir, objects: Dir, info: Dir, pack: Dir, refs: Dir, heads: Dir, tags: Dir,
    root_id: (u64, u64), lease_id: (u64, u64),
    head: Stamp, config: Stamp, graph: Stamp, alternate: Stamp,
    certificate: Vec<u8>,
}
impl Layout {
    fn open(root: Dir, lease: &File, name: &str) -> io::Result<Self> {
        if !valid_name(name) { return Err(reason("cache name")); }
        let root_file = root.try_clone()?.into_std_file();
        // Per-user ownership and (Unix) private mode are checked from handles,
        // not from UID/PID text or a path embedded in a marker.
        if !plain(&root_file.metadata()?) { return Err(reason("cache root reparse")); }
        owner::verify(&root_file, true)?;
        owner::verify(lease, false)?;
        if !plain(&lease.metadata()?) { return Err(reason("cache lease reparse")); }
        let root_id = id(&root.dir_metadata()?);
        let lease_md = Metadata::from_file(lease)?;
        let lease_id = id(&lease_md);
        if !lease_md.is_file() || CapMetadataExt::nlink(&lease_md) != 1 ||
            lease_id.0 != root_id.0 || id(&root.symlink_metadata(LEASE)?) != lease_id {
            return Err(reason("cache lease identity"));
        }
        let dev = root_id.0;
        exact(&root, &[LEASE, "HEAD", "config", "objects", "refs"])?;
        let objects = checked_dir(&root, "objects", dev)?;
        let refs = checked_dir(&root, "refs", dev)?;
        exact(&objects, &["info", "pack"])?;
        exact(&refs, &["heads", "tags"])?;
        let info = checked_dir(&objects, "info", dev)?;
        let pack = checked_dir(&objects, "pack", dev)?;
        let heads = checked_dir(&refs, "heads", dev)?;
        let tags = checked_dir(&refs, "tags", dev)?;
        exact(&info, &["alternates", "commit-graph"])?;
        for dir in [&pack, &heads, &tags] { exact(dir, &[])?; }
        let head = regular(&root, "HEAD", dev, 128)?;
        let config = regular(&root, "config", dev, 4096)?;
        let graph = regular(&info, "commit-graph", dev, GRAPH_MAX)?;
        let alternate = regular(&info, "alternates", dev, 8193)?;
        // Do not ever read, resolve, or traverse the alternate path.
        // The certificate contains only a fixed layout and filesystem IDs.
        let mut certificate = format!("\nGITDOCK-PRIVATE-INDEX-V2\n{name}\n{dev}:{}\nlease:{}\n",
            root_id.1, lease_id.1);
        for d in [&objects, &info, &pack, &refs, &heads, &tags] {
            let (_, inode) = id(&d.dir_metadata()?);
            certificate.push_str(&format!("{inode}\n"));
        }
        for stamp in [head, config, graph, alternate] {
            certificate.push_str(&format!("{}:{}\n", stamp.inode, stamp.bytes));
        }
        Ok(Self { root, objects, info, pack, refs, heads, tags, root_id, lease_id,
            head, config, graph, alternate, certificate: certificate.into_bytes() })
    }
    fn remove(self, top: &Dir, name: &str, lease: File) -> io::Result<()> {
        // Anchored, named leaves only. Unknown contents abort the preflight.
        // If a later syscall fails, preserve the remainder; never fall back
        // to recursive removal. The marker is removed last.
        remove_regular(&self.info, "commit-graph", self.graph)?;
        remove_regular(&self.info, "alternates", self.alternate)?;
        remove_regular(&self.root, "HEAD", self.head)?;
        remove_regular(&self.root, "config", self.config)?;
        drop(self.info); drop(self.pack); drop(self.heads); drop(self.tags);
        self.objects.remove_dir("info")?;
        self.objects.remove_dir("pack")?;
        self.refs.remove_dir("heads")?;
        self.refs.remove_dir("tags")?;
        drop(self.objects); drop(self.refs);
        self.root.remove_dir("objects")?;
        self.root.remove_dir("refs")?;
        if id(&self.root.symlink_metadata(LEASE)?) != self.lease_id { return Err(rejected()); }
        // Once payloads are gone another scanner cannot match the certificate.
        drop(lease);
        self.root.remove_file(LEASE)?;
        let root_id = self.root_id;
        drop(self.root);
        if id(&top.symlink_metadata(name)?) != root_id { return Err(rejected()); }
        top.remove_dir(name)
    }
}

// An opportunistic, bounded scan only on an explicit new index request, in
// the same canonical temp directory already checked against the source repo.
pub(crate) fn reclaim(temp: &Path, protected: &[&Path]) {
    let _ = scan(temp, protected, SystemTime::now(), GRACE);
}

fn scan(temp: &Path, protected: &[&Path], now: SystemTime, grace: Duration) -> io::Result<usize> {
    let top = Dir::open_ambient_dir(temp, ambient_authority())?;
    let mut candidates = 0;
    let mut removed = 0;
    let start = Instant::now();
    for entry in top.entries()?.take(MAX_SCAN) {
        if candidates >= MAX_CANDIDATES || removed >= MAX_REMOVALS || start.elapsed() > MAX_SCAN_TIME { break; }
        let Ok(entry) = entry else { continue; };
        let Ok(name) = entry.file_name().into_string() else { continue; };
        if !valid_name(&name) { continue; }
        let path = temp.join(&name);
        if protected.iter().any(|p| p.starts_with(&path) || path.starts_with(p)) { continue; }
        candidates += 1;
        if try_reclaim(&top, &name, now, grace).is_ok() { removed += 1; }
    }
    Ok(removed)
}

fn try_reclaim(top: &Dir, name: &str, now: SystemTime, grace: Duration) -> io::Result<()> {
    let root = checked_dir(top, name, id(&top.dir_metadata()?).0)?;
    // Before even opening a candidate marker, require a private owned root.
    owner::verify(&root.try_clone()?.into_std_file(), true)?;
    let mut lease = open_lease(&root, false)?;
    FileExt::try_lock_exclusive(&lease)?;
    let md = lease.metadata()?;
    owner::verify(&lease, false)?;
    if md.len() > MAX_MARKER ||
        now.duration_since(md.modified()?).map_err(|_| rejected())? < grace { return Err(rejected()); }
    let mut stored = Vec::new();
    (&mut lease).take(MAX_MARKER + 1).read_to_end(&mut stored)?;
    if stored.first() != Some(&IDLE) || stored.len() as u64 > MAX_MARKER { return Err(rejected()); }
    let layout = Layout::open(root, &lease, name)?;
    if stored[1..] != layout.certificate { return Err(rejected()); }
    layout.remove(top, name, lease)
}

fn verified_root(path:&Path,expected:(u64,u64))->io::Result<Dir>{
    let top=Dir::open_ambient_dir(path.parent().ok_or_else(rejected)?,ambient_authority())?;
    let name=path.file_name().and_then(|s|s.to_str()).ok_or_else(rejected)?;
    let root=checked_dir(&top,name,id(&top.dir_metadata()?).0)?;
    if id(&root.dir_metadata()?)!=expected{return Err(reason("live cache replaced"));}
    owner::verify(&root.try_clone()?.into_std_file(),true)?;
    Ok(root)
}
fn verify_live_lease(root:&Dir,lease:&File)->io::Result<()>{
    let held=Metadata::from_file(lease)?;
    let named=root.symlink_metadata(LEASE)?;
    if !held.is_file() || !named.is_file() || CapMetadataExt::nlink(&held)!=1 ||
        id(&held)!=id(&named) || id(&held).0!=id(&root.dir_metadata()?).0 || !plain(&lease.metadata()?) {return Err(rejected());}
    owner::verify(lease,false)
}

#[cfg(unix)]
struct PrivateDir {path:Option<std::path::PathBuf>,identity:(u64,u64)}
#[cfg(unix)]
impl PrivateDir {
    fn new(dir:tempfile::TempDir)->io::Result<Self>{
        // Disarm pathname-based recursive Drop before performing fallible checks.
        let path=dir.into_path();
        let top=Dir::open_ambient_dir(path.parent().ok_or_else(rejected)?,ambient_authority())?;
        let root=checked_dir(&top,path.file_name().and_then(|s|s.to_str()).ok_or_else(rejected)?,id(&top.dir_metadata()?).0)?;
        owner::verify(&root.try_clone()?.into_std_file(),true)?;
        Ok(Self{path:Some(path),identity:id(&root.dir_metadata()?)})
    }
    fn identity(&self)->(u64,u64){self.identity}
    fn path(&self)->&Path{self.path.as_deref().unwrap()}
    #[cfg(test)] fn into_path(mut self)->std::path::PathBuf{self.path.take().unwrap()}
}
#[cfg(unix)]
impl Drop for PrivateDir {
    fn drop(&mut self){
        if let Some(path)=self.path.take(){
            if let Ok(root)=verified_root(&path,self.identity){let _=root.remove_open_dir_all();}
        }
    }
}

#[cfg(unix)]
mod owner {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    pub(super) fn verify(file: &File, directory: bool) -> io::Result<()> {
        let md = file.metadata()?;
        if md.uid() != unsafe { libc::geteuid() } {
            return Err(reason("cache owner UID differs"));
        }
        if directory && (!md.is_dir() || md.mode() & 0o077 != 0) {
            return Err(reason("cache root permissions"));
        }
        if !directory && (!md.is_file() || md.mode() & 0o077 != 0) {
            return Err(reason("cache lease permissions"));
        }
        Ok(())
    }
}

#[cfg(windows)]
use owner::PrivateDir;

#[cfg(windows)]
mod owner {
    use super::*;
    use std::{ffi::c_void, os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle, OwnedHandle}},
        path::PathBuf, ptr};
    use windows_sys::Win32::{
        Foundation::{HANDLE, INVALID_HANDLE_VALUE, LocalFree, GENERIC_READ, GENERIC_WRITE},
        Security::{Authorization::{GetSecurityInfo, SE_FILE_OBJECT, ConvertSidToStringSidW,
            ConvertStringSecurityDescriptorToSecurityDescriptorW}, EqualSid, IsValidSid, IsWellKnownSid,
            WinLocalSystemSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
            OWNER_SECURITY_INFORMATION, DACL_SECURITY_INFORMATION, SECURITY_ATTRIBUTES, GetAce,
            GetSecurityDescriptorControl, ACCESS_ALLOWED_ACE, ACL, PSID},
        Storage::FileSystem::{CreateDirectoryW, CreateFileW, ReOpenFile, CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_SHARE_DELETE},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    // File-specific access rights and security descriptor control bits.
    const READ_CONTROL: u32 = 0x0002_0000;
    const FILE_ALL_ACCESS: u32 = 0x001f_01ff;
    const PROTECTED_DACL: u16 = 0x1000;
    const INHERIT_CHILDREN: u8 = 0x03; // OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
    const ACCESS_ALLOWED: u8 = 0;

    struct LocalMemory(*mut c_void);
    impl Drop for LocalMemory {
        fn drop(&mut self) { if !self.0.is_null() { unsafe { LocalFree(self.0); } } }
    }
    fn with_user<T>(f: impl FnOnce(PSID) -> io::Result<T>) -> io::Result<T> {
        unsafe {
            let mut token: HANDLE = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let token = OwnedHandle::from_raw_handle(token);
            let mut buffer = [0usize;128];
            let mut used = 0u32;
            if GetTokenInformation(token.as_raw_handle(), TokenUser, buffer.as_mut_ptr().cast(),
                std::mem::size_of_val(&buffer) as u32, &mut used) == 0 {
                return Err(io::Error::last_os_error());
            }
            if used < std::mem::size_of::<TOKEN_USER>() as u32 ||
                used as usize > std::mem::size_of_val(&buffer) { return Err(reason("token user size")); }
            let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
            if user.User.Sid.is_null() || IsValidSid(user.User.Sid) == 0 {
                return Err(reason("token user SID invalid"));
            }
            // SID points into this stack buffer. Do not return or retain it.
            f(user.User.Sid)
        }
    }
    fn descriptor(directory: bool) -> io::Result<LocalMemory> {
        with_user(|user| unsafe {
            let mut sid_string = ptr::null_mut();
            if ConvertSidToStringSidW(user, &mut sid_string) == 0 {
                return Err(io::Error::last_os_error());
            }
            let _sid = LocalMemory(sid_string.cast());
            let mut len = 0;
            while len < 256 && *sid_string.add(len) != 0 { len += 1; }
            if len == 256 { return Err(reason("SID string length")); }
            let sid = String::from_utf16(std::slice::from_raw_parts(sid_string, len))
                .map_err(|_| reason("SID string encoding"))?;
            if !sid.starts_with("S-") || !sid[2..].bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                return Err(reason("SID string format"));
            }
            let flags = if directory { "OICI" } else { "" };
            // Exact owner = token USER, not the token's default OWNER (which
            // may be an Administrators group). Protected DACL; only this user
            // and LocalSystem are granted full access. No parent inheritance.
            let mut sddl = format!("O:{sid}D:P(A;{flags};FA;;;{sid})");
            if IsWellKnownSid(user, WinLocalSystemSid) == 0 {
                sddl.push_str(&format!("(A;{flags};FA;;;SY)"));
            }
            let sddl: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
            let mut sd = ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut sd,
                ptr::null_mut()) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(LocalMemory(sd))
        })
    }
    fn attrs(sd: &LocalMemory) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0, bInheritHandle: 0 }
    }
    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let mut value: Vec<u16> = path.as_os_str().encode_wide().collect();
        if value.contains(&0) { return Err(reason("cache path contains NUL")); }
        value.push(0);
        Ok(value)
    }
    // tempfile's random name/retry helper calls CreateDirectoryW with our ACL
    // atomically. A normal drop can remove this exact freshly created root.
    pub(super) struct PrivateDir { path: Option<PathBuf>, identity: (u64,u64) }
    impl PrivateDir {
        pub(super) fn identity(&self)->(u64,u64){self.identity}
        pub(super) fn path(&self) -> &Path { self.path.as_deref().expect("private directory path") }
        #[cfg(test)]
        pub(super) fn into_path(mut self) -> PathBuf { self.path.take().expect("private directory path") }
    }

    // Git for Windows creates read-only commit graphs and loose objects.
    // Delete the verified file by its own handle without changing attributes
    // (which could otherwise affect another directory entry via a hard link).
    pub(super) fn remove_readonly(dir: &Dir, name: &str, stamp: Stamp) -> io::Result<()> {
        use cap_std::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            SetFileInformationByHandle, FileDispositionInfoEx, FILE_DISPOSITION_INFO_EX,
            FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
            FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, DELETE, FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, SYNCHRONIZE,
        };
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No)
            .access_mode(DELETE | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES | SYNCHRONIZE)
            .share_mode(FILE_SHARE_READ);
        let file = dir.open_with(name, &options).map_err(|e| step("open read-only artifact", e))?;
        let actual = file.metadata()?;
        let file = file.into_std();
        if id(&actual) != (stamp.device, stamp.inode) || !actual.is_file() ||
            actual.len() != stamp.bytes || CapMetadataExt::nlink(&actual) != 1 ||
            !plain(&file.metadata()?) {
            return Err(rejected());
        }
        let disposition = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS |
                FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        };
        // SAFETY: file owns this open handle throughout the synchronous call.
        // The input is a FILE_DISPOSITION_INFO_EX with its exact byte size.
        if unsafe { SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfoEx,
            (&disposition as *const FILE_DISPOSITION_INFO_EX).cast(), std::mem::size_of_val(&disposition) as u32) } == 0 {
            return Err(step("remove read-only artifact", io::Error::last_os_error()));
        }
        Ok(())
    }

    // Use the verified file/directory's DELETE handle for every disposal.
    // Do not turn an open capability back into an absolute recursive delete.
    fn remove_children(root:&Dir,device:u64,depth:usize,budget:&mut usize)->io::Result<()>{
        if depth>32{return Err(rejected());}
        for entry in root.entries()?{
            if *budget==0{return Err(rejected());}
            *budget-=1;
            let entry=entry?;let name=entry.file_name();
            let name=name.to_str().ok_or_else(rejected)?;
            let md=root.symlink_metadata(name)?;
            if id(&md).0!=device{return Err(rejected());}
            if md.is_dir(){
                let child=checked_dir(root,name,device)?;
                let expected=id(&child.dir_metadata()?);
                if expected!=id(&md){return Err(rejected());}
                remove_children(&child,device,depth+1,budget)?;
                drop(child);
                remove_empty(root,name,expected)?;
            }else if md.is_file() && CapMetadataExt::nlink(&md)==1{
                remove_readonly(root,name,Stamp{device,inode:id(&md).1,bytes:md.len()})?;
            }else{return Err(rejected());}
        }
        Ok(())
    }
    fn remove_empty(parent:&Dir,name:&str,expected:(u64,u64))->io::Result<()>{
        use cap_std::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{SetFileInformationByHandle, FileDispositionInfoEx, FILE_DISPOSITION_INFO_EX,
            FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
            DELETE, FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, SYNCHRONIZE};
        let mut opts=OpenOptions::new();
        opts.read(true).follow(FollowSymlinks::No)
            .access_mode(DELETE|FILE_READ_ATTRIBUTES|FILE_WRITE_ATTRIBUTES|SYNCHRONIZE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ|FILE_SHARE_WRITE|FILE_SHARE_DELETE);
        let file=parent.open_with(name,&opts)?;let md=file.metadata()?;let file=file.into_std();
        if !md.is_dir()||id(&md)!=expected||!plain(&file.metadata()?){return Err(rejected());}
        let disposition=FILE_DISPOSITION_INFO_EX{Flags:FILE_DISPOSITION_FLAG_DELETE|FILE_DISPOSITION_FLAG_POSIX_SEMANTICS|FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE};
        if unsafe{SetFileInformationByHandle(file.as_raw_handle(),FileDispositionInfoEx,(&disposition as *const FILE_DISPOSITION_INFO_EX).cast(),std::mem::size_of_val(&disposition) as u32)}==0{
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    impl Drop for PrivateDir {
        fn drop(&mut self) {
            let Some(path) = self.path.take() else { return; };
            let _ = (|| -> io::Result<()> {
                let parent = path.parent().ok_or_else(rejected)?;
                let name = path.file_name().and_then(|v| v.to_str()).ok_or_else(rejected)?;
                let top = Dir::open_ambient_dir(parent, ambient_authority())?;
                let root = checked_dir(&top, name, id(&top.dir_metadata()?).0)?;
                if id(&root.dir_metadata()?) != self.identity { return Err(reason("live cache replaced")); }
                verify(&root.try_clone()?.into_std_file(),true)?;
                remove_children(&root,self.identity.0,0,&mut 20000)?;
                drop(root);
                remove_empty(&top,name,self.identity)
            })();
        }
    }
    pub(super) fn create_dir(path: &Path) -> io::Result<PrivateDir> {
        let sd = descriptor(true).map_err(|e| step("build cache root descriptor", e))?;
        let attr = attrs(&sd);
        let w = wide(path)?;
        if unsafe { CreateDirectoryW(w.as_ptr(), &attr) } == 0 {
            return Err(step("CreateDirectoryW cache root", io::Error::last_os_error()));
        }
        let result = (|| -> io::Result<PrivateDir> {
            let parent = path.parent().ok_or_else(rejected)?;
            let name = path.file_name().and_then(|v| v.to_str()).ok_or_else(rejected)?;
            let top = Dir::open_ambient_dir(parent, ambient_authority()).map_err(|e| step("open cache parent", e))?;
            let dir = checked_dir(&top, name, id(&top.dir_metadata()?).0).map_err(|e| step("open cache root without links", e))?;
            verify(&dir.try_clone()?.into_std_file(), true).map_err(|e| step("verify new cache root", e))?;
            Ok(PrivateDir { path: Some(path.to_owned()), identity: id(&dir.dir_metadata()?) })
        })();
        // Unknown identity on failure: leave the entry in place.
        result
    }
    pub(super) fn create_lease(root: &Path) -> io::Result<File> {
        let sd = descriptor(false).map_err(|e| step("build cache lease descriptor", e))?;
        let attr = attrs(&sd);
        let path = wide(&root.join(LEASE))?;
        let handle = unsafe { CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE, &attr, CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT, ptr::null_mut()) };
        if handle == INVALID_HANDLE_VALUE { return Err(step("CreateFileW cache lease", io::Error::last_os_error())); }
        let file = unsafe { File::from_raw_handle(handle) };
        verify(&file, false).map_err(|e| step("verify new cache lease", e))?;
        Ok(file)
    }
    pub(super) fn verify(file: &File, directory: bool) -> io::Result<()> {
        let md = file.metadata()?;
        if !plain(&md) || md.is_dir() != directory || (!directory && !md.is_file()) {
            return Err(reason("Windows cache object type"));
        }
        with_user(|user| unsafe {
            // Prefer querying this SAME handle. Capability directory handles
            // may not request READ_CONTROL; if so, reopen the same object,
            // not a pathname that could refer to a replacement.
            let mut owner = ptr::null_mut();
            let mut dacl: *mut ACL = ptr::null_mut();
            let mut sd = ptr::null_mut();
            let mut status = GetSecurityInfo(file.as_raw_handle(), SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner, ptr::null_mut(), &mut dacl, ptr::null_mut(), &mut sd);
            if status == 5 { // ERROR_ACCESS_DENIED
                drop(LocalMemory(sd));
                owner = ptr::null_mut(); dacl = ptr::null_mut(); sd = ptr::null_mut();
                let raw = ReOpenFile(file.as_raw_handle(), READ_CONTROL,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, FILE_FLAG_BACKUP_SEMANTICS);
                if raw == INVALID_HANDLE_VALUE {
                    return Err(step("ReOpenFile for READ_CONTROL", io::Error::last_os_error()));
                }
                let security_handle = OwnedHandle::from_raw_handle(raw);
                status = GetSecurityInfo(security_handle.as_raw_handle(), SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    &mut owner, ptr::null_mut(), &mut dacl, ptr::null_mut(), &mut sd);
            }
            let _sd = LocalMemory(sd);
            if status != 0 { return Err(step("GetSecurityInfo owner and DACL", io::Error::from_raw_os_error(status as i32))); }
            if owner.is_null() || EqualSid(owner, user) == 0 {
                return Err(reason("Windows owner is not token user"));
            }
            let mut control = 0u16;
            let mut revision = 0u32;
            if sd.is_null() || GetSecurityDescriptorControl(sd, &mut control, &mut revision) == 0 ||
                control & PROTECTED_DACL == 0 || dacl.is_null() {
                return Err(reason("Windows cache DACL is not protected"));
            }
            let user_is_system = IsWellKnownSid(user, WinLocalSystemSid) != 0;
            let expected = if user_is_system { 1 } else { 2 };
            if (*dacl).AceCount != expected { return Err(reason("Windows cache DACL ACE count")); }
            let mut has_user = false;
            let mut has_system = false;
            for i in 0..u32::from(expected) {
                let mut ace = ptr::null_mut();
                if GetAce(dacl, i, &mut ace) == 0 || ace.is_null() {
                    return Err(reason("Windows cache DACL ACE query"));
                }
                let ace = &*ace.cast::<ACCESS_ALLOWED_ACE>();
                let flags = if directory { INHERIT_CHILDREN } else { 0 };
                if ace.Header.AceType != ACCESS_ALLOWED || ace.Header.AceFlags != flags ||
                    (ace.Header.AceSize as usize) < std::mem::size_of::<ACCESS_ALLOWED_ACE>() ||
                    ace.Mask != FILE_ALL_ACCESS {
                    return Err(reason("Windows cache DACL access differs"));
                }
                let sid = (&ace.SidStart as *const u32).cast_mut().cast::<c_void>();
                if IsValidSid(sid) == 0 { return Err(reason("Windows cache DACL SID invalid")); }
                if EqualSid(sid, user) != 0 && !has_user { has_user = true; }
                else if IsWellKnownSid(sid, WinLocalSystemSid) != 0 && !has_system { has_system = true; }
                else { return Err(reason("Windows cache DACL unknown identity")); }
            }
            if !has_user || (!user_is_system && !has_system) { return Err(reason("Windows cache DACL missing identity")); }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};
    // Synthetic private layouts only; no test enumerates real cache locations.
    fn cache(root: &Path) -> Cache {
        let cache = Cache::new(root).unwrap();
        for name in ["objects/info", "objects/pack", "refs/heads", "refs/tags"] {
            fs::create_dir_all(cache.path().join(name)).unwrap();
        }
        for (name, data) in [("HEAD", b"ref: refs/heads/main\n".as_slice()),
            ("config", b"[core]\n\tbare = true\n".as_slice()),
            ("objects/info/alternates", b"/never/resolved\n".as_slice()),
            ("objects/info/commit-graph", b"synthetic graph".as_slice())] {
            fs::write(cache.path().join(name), data).unwrap();
        }
        cache.seal().expect("test filesystem could not certify its own cache");
        cache.mark_idle().unwrap();
        cache
    }
    fn release_without_cleanup(cache: Cache) -> PathBuf {
        let Cache { state, dir } = cache;
        let lease = state.into_inner().unwrap().file;
        // This helper simulates a completed release. On Unix, an unrelated
        // test thread may have forked before this close; its child keeps the
        // open file description until exec, even with close-on-exec set.
        FileExt::unlock(&lease).expect("test fixture failed to release its lease");
        drop(lease);
        dir.into_path()
    }
    fn future() -> SystemTime { SystemTime::now() + GRACE + Duration::from_secs(1) }
    fn try_one(parent: &Path, child: &Path, now: SystemTime) -> io::Result<()> {
        let top = Dir::open_ambient_dir(parent, ambient_authority())?;
        try_reclaim(&top, child.file_name().unwrap().to_str().unwrap(), now, GRACE)
    }
    #[test]
    fn active_lease_never_reclaimed_and_old_idle_cache_removed() {
        let root = tempfile::tempdir().unwrap();
        let active = cache(root.path());
        let path = active.path().to_owned();
        assert!(try_one(root.path(), &path, future()).is_err());
        assert!(path.join("objects/info/commit-graph").exists());
        let old = release_without_cleanup(active);
        assert!(try_one(root.path(), &old, SystemTime::now()).is_err());
        try_one(root.path(), &old, future()).expect("old idle cache should be reclaimed");
        assert!(!old.exists());
    }

    #[cfg(unix)]
    #[test]
    fn completed_fixture_release_allows_reclaim_with_inherited_description() {
        let root = tempfile::tempdir().unwrap();
        let active = cache(root.path());
        // dup shares the flock-bearing open description, as fork does before
        // exec. Hold it until after reclaim for a deterministic regression.
        let inherited = active.state.lock().unwrap().file.try_clone().unwrap();
        assert_eq!(
            try_one(root.path(), active.path(), future()).unwrap_err().kind(),
            io::ErrorKind::WouldBlock,
        );
        let old = release_without_cleanup(active);
        try_one(root.path(), &old, future()).expect("completed release should allow reclaim");
        assert!(!old.exists());
        drop(inherited);
    }

    #[cfg(windows)]
    #[test]
    fn readonly_git_graph_is_removed_only_from_our_verified_cache() {
        let parent = tempfile::tempdir().unwrap();
        for normal_exit in [false, true] {
            let active = cache(parent.path());
            let path = active.path().to_owned();
            let graph = path.join("objects/info/commit-graph");
            let mut permissions = fs::metadata(&graph).unwrap().permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&graph, permissions).unwrap();
            if normal_exit {
                drop(active);
            } else {
                let old = release_without_cleanup(active);
                try_one(parent.path(), &old, future()).unwrap();
            }
            assert!(!path.exists());
        }
    }

    #[test]
    fn continuous_use_stays_busy_until_quiescent() {
        fn marker(cache: &Cache) -> u8 {
            // Read via the SAME locked handle (Windows mandatory byte locks).
            let mut state = cache.state.lock().unwrap();
            state.file.seek(SeekFrom::Start(0)).unwrap();
            let mut byte = [0u8;1];
            state.file.read_exact(&mut byte).unwrap();
            byte[0]
        }
        let root = tempfile::tempdir().unwrap();
        let cache = cache(root.path());
        assert_eq!(marker(&cache), IDLE);
        let first=cache.begin().unwrap();
        assert_eq!(marker(&cache), BUSY);
        cache.mark_idle().unwrap(); // cannot publish while a Git use is active
        assert_eq!(marker(&cache), BUSY);
        first.finish().unwrap();
        assert_eq!(marker(&cache), BUSY);
        cache.begin().unwrap().finish().unwrap();
        assert_eq!(marker(&cache), BUSY);
        cache.mark_idle().unwrap();
        assert_eq!(marker(&cache), IDLE);
        cache.begin().unwrap().finish().unwrap();
        assert_eq!(marker(&cache), BUSY);
    }

    #[test]
    fn abandoned_use_permanently_taints_lease() {
        let root = tempfile::tempdir().unwrap();
        let cache = cache(root.path());
        drop(cache.begin().unwrap());
        cache.begin().unwrap().finish().unwrap();
        cache.mark_idle().unwrap();
        let path = release_without_cleanup(cache);
        assert_eq!(fs::read(path.join(LEASE)).unwrap()[0], BUSY);
        assert!(try_one(root.path(), &path, future()).is_err());
        assert!(path.join("objects/info/commit-graph").exists());
    }

    #[cfg(unix)]
    #[test]
    fn cache_crash_child(){
        let Some(root)=std::env::var_os("GITDOCK_CACHE_DEATH_FIXTURE") else{return;};
        let root=PathBuf::from(root);
        assert_eq!(fs::read(root.join("fixture")).unwrap(),b"GitDock cache death test");
        let cache=cache(&root);
        let _use=if std::env::var("GITDOCK_CACHE_DEATH_STATE").unwrap()=="busy"{Some(cache.begin().unwrap())}else{None};
        fs::write(root.join("ready"),cache.path().file_name().unwrap().to_str().unwrap()).unwrap();
        loop{std::thread::park();}
    }
    #[cfg(unix)]
    #[test]
    fn killed_cache_owner_leaves_busy_cache_but_idle_certificate_is_reclaimable(){
        for mode in ["busy","idle"]{
            let fixture=tempfile::tempdir().unwrap();let root=fixture.path();
            fs::write(root.join("fixture"),b"GitDock cache death test").unwrap();
            let mut child=std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact","cache_lease::tests::cache_crash_child"])
                .env("GITDOCK_CACHE_DEATH_FIXTURE",root).env("GITDOCK_CACHE_DEATH_STATE",mode)
                .stdout(std::process::Stdio::null()).spawn().unwrap();
            let start=Instant::now();let ready=root.join("ready");
            while !ready.exists()&&start.elapsed()<Duration::from_secs(10)&&child.try_wait().unwrap().is_none(){std::thread::sleep(Duration::from_millis(10));}
            let _=child.kill();let _=child.wait();let path=root.join(fs::read_to_string(ready).unwrap());
            assert_eq!(try_one(root,&path,future()).is_ok(),mode=="idle");
            assert_eq!(path.exists(),mode=="busy");
        }
    }
    #[cfg(unix)]
    #[test]
    fn live_root_replacement_is_neither_used_nor_deleted(){
        let temp=tempfile::tempdir().unwrap();let cache=cache(temp.path());
        let original=cache.path().to_owned();let moved=temp.path().join("moved");
        fs::rename(&original,&moved).unwrap();fs::create_dir(&original).unwrap();
        fs::write(original.join("sentinel"),b"unrelated").unwrap();
        assert!(cache.begin().is_err());assert!(cache.mark_idle().is_err());assert!(cache.seal().is_err());
        drop(cache);assert_eq!(fs::read(original.join("sentinel")).unwrap(),b"unrelated");
        assert!(moved.join(LEASE).is_file());
    }
    #[test]
    fn unknown_contents_identity_changes_and_protected_path_are_not_removed() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path();
        let old = release_without_cleanup(cache(root));
        let guard = old.join("unrecognized.txt");
        fs::write(&guard, b"keep").unwrap();
        assert!(try_one(root, &old, future()).is_err());
        assert_eq!(fs::read(&guard).unwrap(), b"keep");
        assert!(old.join("objects/info/commit-graph").exists());
        fs::remove_file(guard).unwrap();
        // Hold the original inode alive while replacing it with equal bytes.
        let graph = old.join("objects/info/commit-graph");
        let moved = root.join("original-graph");
        fs::rename(&graph, &moved).unwrap();
        fs::copy(&moved, &graph).unwrap();
        assert!(try_one(root, &old, future()).is_err());
        assert!(graph.exists());
        assert_eq!(fs::read(&moved).unwrap(), b"synthetic graph");
        let protected = release_without_cleanup(cache(root));
        let ancestor = protected.join("refs");
        assert_eq!(scan(root, &[&ancestor], future(), GRACE).unwrap(), 0);
        assert!(protected.exists());
    }

    #[test]
    fn hardlinked_payload_and_legacy_name_are_not_removed() {
        let parent = tempfile::tempdir().unwrap();
        let old = release_without_cleanup(cache(parent.path()));
        let graph = old.join("objects/info/commit-graph");
        let sentinel = parent.path().join("external-graph");
        fs::hard_link(&graph, &sentinel).unwrap();
        let legacy = parent.path().join("gitdock-private-index-legacy");
        fs::create_dir(&legacy).unwrap();
        fs::write(legacy.join("unrecognized"), b"keep").unwrap();
        assert_eq!(scan(parent.path(), &[], future(), GRACE).unwrap(), 0);
        assert_eq!(fs::read(sentinel).unwrap(), b"synthetic graph");
        assert!(legacy.join("unrecognized").exists());
        assert!(graph.exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_in_cache_never_touches_target() {
        use std::os::unix::fs::symlink;
        let parent = tempfile::tempdir().unwrap();
        let original = tempfile::tempdir().unwrap();
        let old = release_without_cleanup(cache(parent.path()));
        let info = old.join("objects/info");
        fs::rename(&info, parent.path().join("old-info")).unwrap();
        fs::write(original.path().join("commit-graph"), b"original graph").unwrap();
        fs::write(original.path().join("alternates"), b"original alternate").unwrap();
        symlink(original.path(), &info).unwrap();
        assert!(try_one(parent.path(), &old, future()).is_err());
        assert_eq!(fs::read(original.path().join("commit-graph")).unwrap(), b"original graph");
        assert_eq!(fs::read(original.path().join("alternates")).unwrap(), b"original alternate");
        assert!(info.is_symlink());
        assert!(old.join("HEAD").exists());
    }
}
