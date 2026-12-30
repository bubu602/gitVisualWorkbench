//! Name-only inventory for the verified Linux profile. Never open untracked
//! content, recurse through a link, or ask Git to scan an uncontrolled tree.
//! Only explicitly requested, fixed repository ignore sources may be read.
mod ignore;
pub(crate) use ignore::Rules as CleanRules;
use super::*;
use std::collections::{BTreeMap, HashSet};

const MAX_ENTRIES: usize = 4096;
const MAX_DIRECTORIES: usize = 512;
const MAX_NAMES: usize = 1000;
const MAX_KEY_BYTES: usize = 512 * 1024;
const MAX_DEPTH: usize = 16;

fn exclusions() -> Failure {
    git::failure(ErrorCode::Unsupported, "无法确认所有忽略规则，未返回未跟踪路径。")
}

#[derive(PartialEq, Eq)]
struct Entry {
    identity: Identity,
    directory: bool,
    ignored: bool,
    modified: cap_std::time::SystemTime,
}

#[derive(Default, PartialEq, Eq)]
struct Scan {
    entries: BTreeMap<Vec<u8>, Entry>,
    sources: BTreeMap<Vec<u8>, ObservationSeal>,
    directories: usize,
    key_bytes: usize,
}

struct Walk<'a> {
    reader: &'a Reader,
    tracked: &'a HashSet<Vec<u8>>,
    rules: Option<ignore::Rules>,
    cancel: &'a Cancel,
}

// Directory handles are checked again on descent. Check leaf mount IDs
// without opening the files themselves, including same-device bind mounts.
#[cfg(target_os = "linux")]
fn check_mount(dir: &Dir, name: &OsStr, expected: u64) -> Result<()> {
    use std::os::unix::{ffi::OsStrExt, io::AsRawFd};
    let name = std::ffi::CString::new(name.as_bytes()).map_err(|_| unsupported())?;
    let mut data = std::mem::MaybeUninit::<libc::statx>::zeroed();
    let rc = unsafe {
        libc::statx(dir.as_raw_fd(), name.as_ptr(), libc::AT_SYMLINK_NOFOLLOW | libc::AT_NO_AUTOMOUNT,
                    libc::STATX_MNT_ID, data.as_mut_ptr())
    };
    if rc != 0 { return Err(unsupported()); }
    let data = unsafe { data.assume_init() };
    if data.stx_mask & libc::STATX_MNT_ID == 0 || data.stx_mnt_id != expected {
        return Err(unsupported());
    }
    Ok(())
}

impl Scan {
    fn walk(&mut self, walk: &mut Walk<'_>, dir: &Dir, prefix: &[u8], depth: usize) -> Result<()> {
        let reader = walk.reader;
        let cancel = walk.cancel;
        check_cancel(cancel)?;
        self.directories += 1;
        if self.directories > MAX_DIRECTORIES || depth >= MAX_DEPTH { return Err(limited()); }
        let mut ignore_key = prefix.to_vec();
        if !ignore_key.is_empty() { ignore_key.push(b'/'); }
        ignore_key.extend_from_slice(b".gitignore");
        let checkpoint = walk.rules.as_ref().map(ignore::Rules::checkpoint);
        let mut expect_ignore = false;
        match dir.symlink_metadata(".gitignore") {
            Ok(meta) => {
                if !walk.tracked.contains(&ignore_key) || !regular(&meta, reader.root_id) {
                    return Err(exclusions());
                }
                let rules = walk.rules.as_mut().ok_or_else(exclusions)?;
                let seal = rules.capture(reader, &ignore_key, prefix, cancel)?;
                if seal.regular.as_ref().map(|s| s.3) != Some(id(&meta)) { return Err(stale()); }
                self.sources.insert(ignore_key.clone(), seal);
                expect_ignore = true;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(exclusions()),
        }
        let mut found_metadata = false;
        for item in dir.entries().map_err(|_| failed())? {
            check_cancel(cancel)?;
            let name = item.map_err(|_| failed())?.file_name();
            let bytes = name.as_encoded_bytes();
            if bytes.eq_ignore_ascii_case(b".gitignore") {
                if bytes != b".gitignore" || !expect_ignore { return Err(exclusions()); }
                expect_ignore = false;
            }
            let meta = dir.symlink_metadata(&name).map_err(|_| stale())?;
            let identity = id(&meta);
            if depth == 0 && bytes == b".git" {
                if found_metadata || !meta.is_dir() || !reader.is_protected(identity) {
                    return Err(unsupported());
                }
                found_metadata = true;
                continue;
            }
            if self.entries.len() >= MAX_ENTRIES { return Err(limited()); }
            let mut key = prefix.to_vec();
            if !key.is_empty() { key.push(b'/'); }
            key.extend_from_slice(bytes);
            self.key_bytes += key.len();
            if self.key_bytes > MAX_KEY_BYTES { return Err(limited()); }
            // Includes rejection of nested .git, aliases and unsafe components.
            components(&key)?;
            if reader.is_protected(identity) || identity.0 != reader.root_id.0 {
                return Err(unsupported());
            }
            #[cfg(target_os = "linux")]
            check_mount(dir, &name, reader.mount)?;
            let ignored = match &mut walk.rules {
                Some(rules) => rules.ignored(&key, meta.is_dir())?,
                None => false,
            };
            let entry = Entry {
                identity, directory: meta.is_dir(), ignored, modified: meta.modified().map_err(|_| failed())?,
            };
            if self.entries.insert(key.clone(), entry).is_some() { return Err(stale()); }
            if meta.is_dir() {
                if ignored { continue; }
                let child = dir.open_dir_nofollow(&name).map_err(|_| unsupported())?;
                let actual = child.dir_metadata().map_err(|_| stale())?;
                if !actual.is_dir() || id(&actual) != identity || dir_mount(&child)? != reader.mount {
                    return Err(stale());
                }
                self.walk(walk, &child, &key, depth + 1)?;
            } else if !regular(&meta, reader.root_id) {
                return Err(unsupported());
            }
        }
        if expect_ignore || (depth == 0 && !found_metadata) { return Err(stale()); }
        if let Some(rules) = &mut walk.rules {
            if let Some(seal) = self.sources.get(&ignore_key) {
                let observed = reader.capture_with_limit(&ignore_key, MAX_LOCAL_CONFIG_BYTES, cancel)?;
                if observed.seal() != *seal { return Err(stale()); }
            }
            rules.leave(checkpoint.ok_or_else(stale)?);
        }
        Ok(())
    }
}

fn absent_sources(metadata: &Reader, home: &Reader, use_ignores: bool, cancel: &Cancel) -> Result<Vec<Observation>> {
    let mut scan = 0;
    let mut observations = Vec::new();
    for (source, key) in [(metadata, b"info/exclude".as_slice()),
        (metadata, b"info/sparse-checkout"), (home, b".config/git/ignore")] {
        if use_ignores && key == b"info/exclude" { continue; }
        observations.push(source.read_once(key, &components(key)?, 0, true, &mut scan, cancel)
            .map_err(|e| if e.code == ErrorCode::Unsupported as i32 { exclusions() } else { e })?);
    }
    Ok(observations)
}

fn collect(reader: &Reader, metadata: &Reader, home: &Reader, tracked: &HashSet<Vec<u8>>,
    use_ignores: bool, cancel: &Cancel) -> Result<Vec<Vec<u8>>> {
    if reader.root.join(".git") != metadata.root || !reader.is_protected(metadata.root_id) {
        return Err(unsupported());
    }
    let sources = absent_sources(metadata, home, use_ignores, cancel)?;
    let pass = || {
        let mut scan = Scan::default();
        let mut walk = Walk { reader, tracked, rules: use_ignores.then(ignore::Rules::new), cancel };
        let exclude = b"info/exclude";
        if let Some(rules) = &mut walk.rules {
            scan.sources.insert(exclude.to_vec(), rules.capture(metadata, exclude, &[], cancel)?);
        }
        scan.walk(&mut walk, &reader.root_checked()?, &[], 0)?;
        reader.root_checked()?;
        if let Some(seal) = scan.sources.get(exclude.as_slice()) {
            if metadata.capture_with_limit(exclude, MAX_LOCAL_CONFIG_BYTES, cancel)?.seal() != *seal {
                return Err(stale());
            }
        }
        if absent_sources(metadata, home, use_ignores, cancel)? != sources { return Err(stale()); }
        Ok(scan)
    };
    let first = pass()?;
    if pass()? != first { return Err(stale()); }
    let mut names = Vec::new();
    for (key, item) in first.entries {
        check_cancel(cancel)?;
        if tracked.contains(&key) {
            if item.directory { return Err(unsupported()); }
        } else if !item.directory && !item.ignored {
            if names.len() == MAX_NAMES { return Err(limited()); }
            names.push(key);
        }
    }
    Ok(names)
}

#[cfg(target_os = "linux")]
pub(crate) fn observe(root: &Path, identity: [Identity; 3], local: &LocalConfigObservation,
    ambient: &AmbientSourceAbsence, tracked: &HashSet<Vec<u8>>, use_ignores: bool,
    cancel: &Cancel) -> Result<Vec<Vec<u8>>> {
    let metadata = &local.reader;
    local.recheck(cancel)?;
    let reader = Reader::open(root, &metadata.root, &metadata.root)?;
    reader.require_bound_identity(identity)?;
    let names = collect(&reader, metadata, &ambient.user.reader, tracked, use_ignores, cancel)?;
    reader.require_bound_identity(identity)?;
    local.recheck(cancel)?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory(root: PathBuf) -> Reader {
        let dir = open_root(&root).unwrap();
        Reader { root, root_id: id(&dir.dir_metadata().unwrap()), mount: dir_mount(&dir).unwrap(),
                 protected: Vec::new() }
    }

    fn snapshot(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)> {
        fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)>) {
            for item in fs::read_dir(dir).unwrap() {
                let path = item.unwrap().path();
                let meta = fs::symlink_metadata(&path).unwrap();
                if meta.is_dir() { walk(&path, out); }
                else if meta.is_file() {
                    out.insert(path.clone(), (fs::read(&path).unwrap(), meta.modified().unwrap()));
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(root, &mut out);
        out
    }

    fn write_name(root: &Path, key: &[u8]) {
        let mut path = root.to_path_buf();
        for part in key.split(|b| *b == b'/') {
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                path.push(OsStr::from_bytes(part));
            }
            #[cfg(not(unix))]
            {
                path.push(std::str::from_utf8(part).unwrap());
            }
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"never open")
            .unwrap_or_else(|err| panic!("cannot create fixture {:?}: {err}", String::from_utf8_lossy(key)));
    }

    #[test]
    fn explicit_repository_ignores_match_git_without_opening_untracked_files() {
        for object_format in ["sha1", "sha256"] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("repo");
            let home = tmp.path().join("home");
            fs::create_dir_all(&root).unwrap();
            fs::create_dir_all(&home).unwrap();
            let root = root.canonicalize().unwrap();
            let home = directory(home.canonicalize().unwrap());
            let git = |args: &[&str]| {
                let mut cmd = std::process::Command::new("git");
                for (key, _) in std::env::vars_os() {
                    if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") { cmd.env_remove(key); }
                }
                let out = cmd.current_dir(&root)
                    .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_ATTR_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
                    .env("HOME", &home.root).env("XDG_CONFIG_HOME", home.root.join(".config"))
                    .args(["-c", "core.ignorecase=false", "-c", "core.autocrlf=false"])
                    .args(args).output().unwrap();
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                out.stdout
            };
            git(&["init", "-q", "--template=", "-b", "main", &format!("--object-format={object_format}")]);
            fs::create_dir_all(root.join(".git/info")).unwrap();
            fs::create_dir_all(root.join("src")).unwrap();
            let meta = directory(root.join(".git"));
            let reader = Reader::open(&root, &meta.root, &meta.root).unwrap();
            let (_, cancel) = tokio::sync::watch::channel(false);
            fs::write(meta.root.join("info/exclude"), b"# ignored\n*.local\n*.skip\nfoo\\ bar\n").unwrap();
            fs::write(root.join(".gitignore"),
                concat!(
                    "!allow.local\n/target/\nlogs/**/tmp?\n*.log\n!keep.log\n\\#secret\nprivate/**\n!private/keep\n",
                    "\\*.txt\n\\?.x\nfoo\\\\bar\nliteral\\*star\nkeep\\ \ntrail   \n\\!bang\n\\[ab\\]\n中文\\ 名\nmy\\ dir/\n/anchored\\ space\n",
                    "\\*.esc\n!keep\\*.esc\n",
                )).unwrap();
            fs::write(root.join("src/.gitignore"),
                b"!/keep.skip\n!/keep\\ space.skip\n*.txt\n!readme.txt\n!keep\\*.esc\nfoo\\ bar\nescaped\\ space\n").unwrap();
            git(&["add", "--", ".gitignore", "src/.gitignore"]);
            let tracked = HashSet::from([b".gitignore".to_vec(), b"src/.gitignore".to_vec()]);
            let keys: &[&[u8]] = &[
                b"allow.local", b"private/keep", b"private/no", b"private/inner/item", b"hide.local",
                b"target/ignored", b"src/target/visible", b"logs/tmp1", b"logs/a/b/tmp2", b"logs/a/tmp",
                b"src/keep.skip", b"src/sub/keep.skip", b"src/other.skip", b"src/main.txt", b"src/readme.txt",
                "src/中文.log".as_bytes(), b"keep.log", b"docs/keep.log", "docs/中文.txt".as_bytes(), b"#secret",
                b"visible", b"foo bar", b"src/foo bar", b"star.txt", b"q.x", b"literalXstar",
                b"keep", b"trail", b"!bang", b"[ab]", "中文 名".as_bytes(), "中文名".as_bytes(),
                b"my dir/nested", b"anchored space", b"src/anchored space", b"src/escaped space",
                b"src/visible.txt", b"src/keep space.skip", b"src/hide space.skip",
            ];
            for key in keys {
                write_name(&root, key);
            }
            // Win32 rejects '*' and '?' and can alias trailing spaces. The byte-level
            // matcher tests in ignore.rs exercise those literals on every platform.
            #[cfg(unix)]
            for key in [b"*.txt".as_slice(), b"?.x", b"literal*star", b"keep ", b"trail ",
                        b"*.esc", b"keep*.esc", b"src/keep*.esc"] {
                write_name(&root, key);
            }
            let before = snapshot(&root);
            let expected = git(&["ls-files", "--others", "--exclude-standard", "-z"]);
            let mut names: Vec<_> = expected.split(|b| *b == 0).filter(|s| !s.is_empty()).map(<[u8]>::to_vec).collect();
            names.sort();
            let visible = |key: &[u8]| names.iter().any(|name| name == key);
            assert!(visible(b"src/keep.skip"));
            assert!(!visible(b"private/no"));
            assert!(visible(b"src/keep space.skip"));
            assert!(!visible(b"src/hide space.skip"));
            assert!(!visible(b"foo bar"));
            assert!(visible(b"star.txt") && visible(b"q.x") && visible(b"literalXstar"));
            assert!(!visible(b"trail"));
            assert!(visible(b"keep"));
            #[cfg(unix)]
            {
                assert!(!visible(b"*.txt") && !visible(b"?.x") && !visible(b"literal*star"));
                assert!(visible(b"keep*.esc") && visible(b"src/keep*.esc"));
                assert!(!visible(b"*.esc"));
                assert!(visible(b"trail "));
                assert!(!visible(b"keep "));
            }
            let run = || collect(&reader, &meta, &home, &tracked, true, &cancel);
            assert_eq!(run().unwrap(), names, "{object_format}");
            assert_eq!(snapshot(&root), before);
            assert!(collect(&reader, &meta, &home, &tracked, false, &cancel).is_err());
            fs::File::create(root.join("docs/.gitignore")).unwrap().set_len(MAX_BYTES + 1).unwrap();
            assert!(matches!(run(), Err(e) if e.code == ErrorCode::Unsupported as i32));
            fs::remove_file(root.join("docs/.gitignore")).unwrap();
            fs::write(root.join("src/.gitignore"), b"[a-z]*").unwrap();
            assert!(matches!(run(), Err(e) if e.code == ErrorCode::Unsupported as i32));
            fs::write(root.join("src/.gitignore"), b"foo\\\n").unwrap();
            assert!(matches!(run(), Err(e) if e.code == ErrorCode::Unsupported as i32));
            fs::write(root.join("src/.gitignore"), b"# only comment\n").unwrap();
            fs::create_dir_all(home.root.join(".config/git")).unwrap();
            fs::write(home.root.join(".config/git/ignore"), b"visible").unwrap();
            assert!(matches!(run(), Err(e) if e.code == ErrorCode::Unsupported as i32));
        }
    }

    #[test]
    fn only_regular_names_with_no_unresolved_ignore_sources() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        let home = tmp.path().join("home");
        fs::create_dir_all(root.join(".git/info")).unwrap();
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::create_dir_all(home.join(".config/git")).unwrap();
        let root = root.canonicalize().unwrap();
        let home = directory(home.canonicalize().unwrap());
        let meta = directory(root.join(".git"));
        let reader = Reader::open(&root, &meta.root, &meta.root).unwrap();
        let (_, cancel) = tokio::sync::watch::channel(false);
        fs::write(root.join("tracked"), b"ignored content").unwrap();
        fs::write(meta.root.join("private"), b"never listed").unwrap();
        let name = "nested/中文 [literal]";
        let file = root.join(name);
        // Larger than the allowed live byte read. Name-only inspection does
        // not access its contents, and does not need the blob byte budget.
        fs::File::create(&file).unwrap().set_len(MAX_BYTES + 1).unwrap();
        let tracked = HashSet::from([b"tracked".to_vec()]);
        let run = || collect(&reader, &meta, &home, &tracked, false, &cancel);
        assert_eq!(run().unwrap(), [name.as_bytes()]);
        for blocked in [
            root.join(".gitignore"), root.join("nested/.gitignore"), root.join("nested/.git"),
            meta.root.join("info/exclude"), meta.root.join("info/sparse-checkout"),
            home.root.join(".config/git/ignore"),
        ] {
            fs::write(&blocked, b"some rule").unwrap();
            assert!(matches!(run(), Err(f) if f.code == ErrorCode::Unsupported as i32));
            fs::remove_file(blocked).unwrap();
        }
        let alias = root.join("alias");
        fs::hard_link(&file, &alias).unwrap();
        assert!(matches!(run(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        fs::remove_file(&alias).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&home.root, &alias).unwrap();
            assert!(matches!(run(), Err(f) if f.code == ErrorCode::Unsupported as i32));
            fs::remove_file(alias).unwrap();
        }
        let (_, canceled) = tokio::sync::watch::channel(true);
        assert!(matches!(collect(&reader, &meta, &home, &tracked, false, &canceled),
            Err(f) if f.code == ErrorCode::Canceled as i32));
        let deep = (0..MAX_DEPTH).fold(root.clone(), |path, _| path.join("d"));
        fs::create_dir_all(deep).unwrap();
        assert!(matches!(run(), Err(f) if f.code == ErrorCode::ResourceLimit as i32));
    }
}
