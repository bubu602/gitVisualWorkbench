#![cfg(target_os = "linux")]
use super::*;
use gitdock_core::{
    backup_archive::Archive,
    pb::{
        BackupInspectQuery, DurableBackupExportQuery, DurableBackupExportResult,
        DurableBackupRestoreQuery, DurableRestoreTargetQuery, Repository, ResetReadbackPrepare,
        ResetReadbackQuery, ResetRehearsalQuery, ResetRiskQuery, WorktreeListQuery,
        WorktreeOpenQuery,
    },
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

fn hex(data: &[u8]) -> String {
    data.iter().map(|v| format!("{v:02x}")).collect()
}

fn digest(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

// Full disposable source/destination observation: all paths, bytes, type,
// permissions, link count and physical identity. Atime is deliberately not a
// mutation observation, because actual native readback is allowed.
type Physical = BTreeMap<PathBuf, (u64, u64, u64, u32, Option<Vec<u8>>)>;
fn physical(root: &Path) -> Physical {
    fn visit(root: &Path, p: &Path, result: &mut Physical) {
        let md = fs::symlink_metadata(p).unwrap();
        assert!(!md.file_type().is_symlink());
        let file = if md.is_dir() {
            None
        } else {
            assert!(md.is_file());
            Some(fs::read(p).unwrap())
        };
        assert!(result
            .insert(
                p.strip_prefix(root).unwrap().to_owned(),
                (md.dev(), md.ino(), md.nlink(), md.mode(), file),
            )
            .is_none());
        if md.is_dir() {
            for entry in fs::read_dir(p).unwrap() {
                visit(root, &entry.unwrap().path(), result);
            }
        }
    }
    let mut result = BTreeMap::new();
    visit(root, root, &mut result);
    result
}

type RootFiles = BTreeMap<String, (u32, Vec<u8>)>;
fn root_files(p: &Path) -> RootFiles {
    fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_name() != ".git")
        .map(|e| {
            let md = fs::symlink_metadata(e.path()).unwrap();
            assert!(md.is_file() && md.nlink() == 1);
            (
                e.file_name().into_string().unwrap(),
                (md.mode() & 0o777, fs::read(e.path()).unwrap()),
            )
        })
        .collect()
}

fn put(p: &Path, name: &str, bytes: &[u8], mode: u32) {
    let path = p.join(name);
    fs::write(&path, bytes).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
}

fn text(p: &Path, args: &[&str]) -> String {
    String::from_utf8(git(p, args)).unwrap().trim().to_owned()
}

fn archive_capture(
    c: &mut Client,
    repo: &Repository,
    head: &str,
    target: &str,
    path: &Path,
) -> (ResetReadbackPrepare, DurableBackupExportResult) {
    let before = physical(Path::new(&repo.root));
    let capture = ResetRehearsalQuery {
        tree_id: repo.tree_id.clone(),
        head_oid: head.into(),
        target_oid: target.into(),
        ..Default::default()
    };
    let response = c.call(Action::ResetRehearsal(capture.clone()));
    let Reply::ResetRehearsal(rehearsal) = response else {
        panic!("actual GD210 archive capture: {response:?}")
    };
    assert_eq!(rehearsal.query.as_ref(), Some(&capture));
    assert!(rehearsal.archive_verified && rehearsal.independent_restore_verified);
    assert!(!rehearsal.private_reset_verified);
    let export = DurableBackupExportQuery {
        tree_id: repo.tree_id.clone(),
        head_oid: head.into(),
        target_oid: target.into(),
        expected_lease: rehearsal.lease.clone(),
        destination_path: path.to_str().unwrap().into(),
        explicitly_selected: true,
    };
    assert!(!path.exists());
    let response = c.call(Action::DurableBackupExport(export.clone()));
    let Reply::DurableBackupExport(saved) = response else {
        panic!("actual GD210 durable new-only archive: {response:?}")
    };
    assert_eq!(saved.query.as_ref(), Some(&export));
    assert_eq!(saved.status, "published_verified");
    assert!(saved.raw_index_verified && saved.logical_restore_verified && saved.source_match_at_readback);
    let md = fs::symlink_metadata(path).unwrap();
    assert!(md.is_file() && md.nlink() == 1);
    assert_eq!(md.mode() & 0o777, 0o600);
    let bytes = fs::read(path).unwrap();
    assert_eq!(saved.archive_bytes, bytes.len() as u64);
    assert_eq!(saved.archive_sha256, digest(&bytes));
    // Repeat export cannot overwrite the actual retained archive.
    assert!(matches!(c.call(Action::DurableBackupExport(export)), Reply::Failure(_)));
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(physical(Path::new(&repo.root)), before);
    (
        ResetReadbackPrepare {
            tree_id: repo.tree_id.clone(),
            head_oid: head.into(),
            target_oid: target.into(),
            archive_path: path.to_str().unwrap().into(),
            manifest_digest: saved.manifest_digest.clone(),
            expected_lease: rehearsal.lease,
            explicitly_observe: true,
        },
        saved,
    )
}

fn inspect_archive(
    path: &Path,
    saved: &DurableBackupExportResult,
    old_head: &str,
    target: &str,
    raw_index: &[u8],
    files: &RootFiles,
) {
    let mut archive = Archive::open(fs::File::open(path).unwrap(), || false).unwrap();
    let manifest = archive.manifest().clone();
    let report = archive.verify(|| false).unwrap();
    assert_eq!(saved.manifest_digest, hex(&report.manifest_digest));
    assert_eq!(manifest.head_oid, old_head.as_bytes());
    assert_eq!(manifest.head_ref, b"refs/heads/main");
    assert_eq!(manifest.target_oid, target.as_bytes());
    let raw = manifest.raw_index.as_ref().unwrap();
    let mut bytes = vec![];
    archive.copy_to(raw, &mut bytes, || false).unwrap();
    assert_eq!(bytes, raw_index);
    assert_eq!(saved.raw_index_digest, digest(raw_index));
    let observed = manifest
        .worktree
        .iter()
        .map(|entry| {
            let mut bytes = vec![];
            archive
                .copy_to(entry.content.as_ref().unwrap(), &mut bytes, || false)
                .unwrap();
            (
                String::from_utf8(entry.path_key.clone()).unwrap(),
                (entry.mode, bytes),
            )
        })
        .collect::<RootFiles>();
    assert_eq!(&observed, files);
    assert!(manifest.index.iter().any(|v| v.path_key == b"staged.txt"));
    assert!(manifest.index.iter().any(|v| v.path_key == b"live.txt"));
    assert!(!manifest.index.iter().any(|v| v.path_key == b"collision.txt" || v.path_key == b"late.txt"));
}

// One actual ordinary source across GD043 -> 210 -> 211 -> 212 -> 213 ->
// 214 -> 052, SHA1 and SHA256. There is NO app source-reset operation. The sole
// destructive reset below is explicitly the independent synthetic fixture actor.
#[test]
fn flow07_external_reset_after_archive_and_independent_restore_both_formats() {
    for format in ["sha1", "sha256"] {
        let fixture = workspace_fixture(format);
        let p = fixture.path();
        git(p, &["config", "core.ignorecase", "false"]);
        git(p, &["config", "core.filemode", "true"]);
        put(p, "staged.txt", b"target staged\n", 0o644);
        put(p, "live.txt", b"target live\n", 0o644);
        put(p, "collision.txt", b"target collision\n", 0o644);
        put(p, "late.txt", b"target late\n", 0o644);
        put(p, "script.sh", b"target executable\n", 0o755);
        git(p, &["add", "."]);
        git(p, &["commit", "-qm", "target"]);
        let target = oid(p);
        let target_index = git(p, &["ls-files", "--stage", "-z"]);
        git(p, &["rm", "collision.txt", "late.txt"]);
        put(p, "staged.txt", b"old HEAD staged\n", 0o644);
        put(p, "live.txt", b"old HEAD live\n", 0o644);
        put(p, "script.sh", b"old HEAD script\n", 0o644);
        put(p, "removed.txt", b"old-only tracked\n", 0o644);
        git(p, &["add", "."]);
        git(p, &["commit", "-qm", "old head"]);
        let head = oid(p);
        // Actual distinct staged-only, unstaged-only, staged+live executable
        // and same-name untracked collision, and unrelated untracked sentinel.
        put(p, "staged.txt", b"staged only\n", 0o644);
        put(p, "script.sh", b"staged executable\n", 0o755);
        git(p, &["add", "staged.txt", "script.sh"]);
        put(p, "live.txt", b"unstaged only\n", 0o640);
        put(p, "script.sh", b"unstaged executable\n", 0o740);
        put(p, "collision.txt", b"untracked colliding bytes\n", 0o600);
        put(p, "loose.txt", b"unrelated untracked stays\n", 0o640);

        let raw_index = fs::read(p.join(".git/index")).unwrap();
        let logical_index = git(p, &["ls-files", "--stage", "-z"]);
        let initial_files = root_files(p);
        let initial_source = physical(p);
        let backups = TempDir::new().unwrap();
        let backup_root = backups.path().canonicalize().unwrap();
        let first_file = backup_root.join("before-stale.gda");
        let archive_file = backup_root.join("before-confirmed.gda");

        let mut c = Client::new();
        c.hello();
        let Reply::Repository(repo) = c.open(p, true) else { panic!("ordinary source open") };
        assert_eq!(repo.head_ref, "refs/heads/main");
        assert_eq!(repo.head_oid, head);
        assert_eq!(repo.object_format, format);
        // GD043 is an immutable HEAD/target delta; it isn't a working-tree
        // inspection or write authorization. Verify actual overlap precisely.
        let risk = ResetRiskQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:target.clone()};
        let Reply::ResetRisk(risk_result) = c.call(Action::ResetRisk(risk.clone())) else { panic!("GD043 actual risk") };
        assert_eq!(risk_result.head_oid, head);
        assert_eq!(risk_result.target_oid, target);
        assert_eq!(risk_result.paths.len(), 6);
        assert_eq!(risk_result.staged_count, 2);
        assert_eq!(risk_result.overlap_count, 2);
        assert!(!risk_result.worktree_inspected);
        for name in [b"staged.txt".as_slice(), b"script.sh"] {
            assert!(risk_result.paths.iter().any(|row|row.path_key==name && row.staged_overlap));
        }
        assert_eq!(physical(p), initial_source);

        let (stale, first_saved) = archive_capture(&mut c, &repo, &head, &target, &first_file);
        inspect_archive(&first_file, &first_saved, &head, &target, &raw_index, &initial_files);
        let first_bytes = fs::read(&first_file).unwrap();
        // FLOW-07 exceptional case: after durable backup, the fixture actor
        // adds a file at a target-covered path absent from the first capture.
        // Old confirmation must be stale and NO external reset is invoked.
        put(p, "late.txt", b"added after archive; would be covered\n", 0o600);
        let stale_source = physical(p);
        let result = c.call(Action::ResetReadbackPrepare(stale.clone()));
        assert!(matches!(result, Reply::Failure(f) if f.code == ErrorCode::StaleContext as i32), "stale backup must refuse");
        assert_eq!(physical(p), stale_source);
        assert_eq!(oid(p), head);
        assert_eq!(fs::read(&first_file).unwrap(), first_bytes);
        // New independently verified archive, never overwrite old backup.
        let confirmed_files = root_files(p);
        let (confirmed, saved) = archive_capture(&mut c, &repo, &head, &target, &archive_file);
        assert_ne!(confirmed.expected_lease, stale.expected_lease);
        assert_ne!(confirmed.manifest_digest, stale.manifest_digest);
        inspect_archive(&archive_file, &saved, &head, &target, &raw_index, &confirmed_files);
        let archived = fs::read(&archive_file).unwrap();
        let before_confirmed = physical(p);
        let response = c.call(Action::ResetReadbackPrepare(confirmed.clone()));
        let Reply::ResetReadbackPrepare(plan) = response else {panic!("GD211 real observation preparation: {response:?}")};
        assert_eq!(plan.selection.as_ref(), Some(&confirmed));
        assert_eq!(plan.plan_id, c.id);
        assert!(plan.archive_independently_verified && plan.source_before_verified);
        assert!(!plan.app_source_reset_executed);
        assert_eq!(physical(p), before_confirmed);
        // Explicit independent actor confirms exact current branch and old
        // tip, exact durable backup, and unchanged actual source immediately
        // before invoking reset. Do NOT represent this as app/UI confirmation.
        assert_eq!(text(p, &["symbolic-ref", "HEAD"]), "refs/heads/main");
        assert_eq!(oid(p), head);
        assert_eq!(fs::read(&archive_file).unwrap(), archived);
        assert_eq!(physical(p), before_confirmed);
        git(p, &["reset", "--hard", &target]); // ONLY generated fixture
        assert_eq!(oid(p), target);
        assert_eq!(text(p, &["symbolic-ref", "HEAD"]), "refs/heads/main");
        assert_eq!(git(p, &["ls-files", "--stage", "-z"]), target_index);
        for (name, bytes) in [
            ("staged.txt", b"target staged\n".as_slice()),
            ("live.txt", b"target live\n"),
            ("script.sh", b"target executable\n"),
            ("collision.txt", b"target collision\n"),
            ("late.txt", b"target late\n"),
            ("loose.txt", b"unrelated untracked stays\n"),
        ] {
            assert_eq!(fs::read(p.join(name)).unwrap(),bytes);
        }
        assert!(!p.join("removed.txt").exists());
        assert_ne!(fs::metadata(p.join("script.sh")).unwrap().mode() & 0o111,0);
        let after_reset=physical(p);
        // GD212 actual same-scope terminal readback must consume the existing
        // plan directly; no intervening product IPC or reopen can bless it.
        let next=ResetReadbackQuery{tree_id:repo.tree_id.clone(),plan_id:plan.plan_id,explicitly_observe:true};
        let response=c.call(Action::ResetReadback(next.clone()));
        let Reply::ResetReadback(readback)=response else {panic!("GD212 real readback: {response:?}")};
        assert_eq!(readback.query.as_ref(),Some(&next));
        assert_eq!(readback.status,"observed_matching_transition");
        assert_eq!(readback.head_before,head);
        assert_eq!(readback.expected_head,target);
        assert_eq!(readback.actual_head,target);
        assert_eq!(readback.manifest_digest,saved.manifest_digest);
        assert!(readback.archive_unchanged&&readback.ref_log_matched&&readback.index_matches&&readback.worktree_matches);
        assert!(!readback.app_source_reset_executed);
        assert_eq!(readback.paths.len(),confirmed_files.len());
        for (name,(_,bytes)) in &confirmed_files {
            let row=readback.paths.iter().find(|r|r.path_key==name.as_bytes()).unwrap();
            assert_eq!(row.before_worktree_digest,digest(bytes));
            if name=="removed.txt" {assert!(row.actual_worktree_digest.is_empty());}
            else {assert_eq!(row.actual_worktree_digest,digest(&fs::read(p.join(name)).unwrap()));}
            if name=="collision.txt"||name=="late.txt" {assert!(row.before_index_oid.is_empty()&&!row.actual_index_oid.is_empty());}
            if name=="loose.txt" {assert!(row.actual_index_oid.is_empty()&&row.actual_worktree_digest==row.before_worktree_digest);}
        }
        assert_eq!(physical(p),after_reset);
        assert!(matches!(c.call(Action::ResetReadback(next)),Reply::Failure(_)));
        c.close_cleanly();

        // GD213: new process and explicit fresh trusted current-tip source open.
        // The durable GDA reconstructs old layers independently of any earlier
        // core session, old source tip or in-memory readback plan.
        let mut c=Client::new();c.hello();
        let Reply::Repository(current)=c.open(p,true)else{panic!("fresh target source open")};
        assert_eq!(current.tree_id,repo.tree_id);
        assert_eq!(current.head_oid,target);
        let inspect=BackupInspectQuery{tree_id:current.tree_id.clone(),archive_path:archive_file.to_str().unwrap().into(),explicitly_selected:true,..Default::default()};
        let Reply::BackupInspect(inspection)=c.call(Action::BackupInspect(inspect.clone()))else{panic!("durable archive inspect")};
        assert_eq!(hex(&inspection.manifest_digest),saved.manifest_digest);
        assert!(inspection.raw_index_present && inspection.history_bundle_present);
        let Reply::DurableBackupRestore(independent)=c.call(Action::DurableBackupRestore(DurableBackupRestoreQuery{backup:Some(inspect.clone()),expected_manifest_digest:inspection.manifest_digest.clone()}))else{panic!("fresh independent archive reconstruction")};
        assert!(independent.raw_index_verified&&independent.logical_restore_verified);
        assert_eq!(independent.head_oid,head);
        assert_eq!(independent.raw_index_digest,digest(&raw_index));
        let targets=TempDir::new().unwrap();let parent=targets.path().canonicalize().unwrap();
        let occupied=parent.join("occupied");let restored=parent.join("restored");
        let review=DurableRestoreTargetQuery{backup:Some(inspect.clone()),expected_manifest_digest:inspection.manifest_digest,target_parent:parent.to_str().unwrap().into(),target_leaf:"occupied".into(),branch_name:"recovered".into(),explicitly_selected:true,..Default::default()};
        let Reply::DurableRestoreTarget(pre)=c.call(Action::DurableRestoreTarget(review.clone()))else{panic!("GD213 actual target precheck")};
        assert_eq!(pre.status,"ready");
        assert!(pre.raw_index_verified&&pre.logical_verified&&!pre.destination_created);
        assert!(!occupied.exists());
        // External actor occupies target after review. No deletion, no
        // overwrite and no claim of successful/canceled mid-publish restore.
        fs::create_dir(&occupied).unwrap();put(&occupied,"foreign.txt",b"keep foreign destination\n",0o600);
        let occupied_before=physical(&occupied);
        assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,expected_lease:pre.lease,..review.clone()})),Reply::Failure(_)));
        assert_eq!(physical(&occupied),occupied_before);
        assert_eq!(physical(p),after_reset);
        assert_eq!(fs::read(&archive_file).unwrap(),archived);
        let review=DurableRestoreTargetQuery{target_leaf:"restored".into(),..review};
        let Reply::DurableRestoreTarget(pre)=c.call(Action::DurableRestoreTarget(review.clone()))else{panic!("fresh independent target review")};
        assert_eq!(pre.status,"ready");assert!(!restored.exists());
        let Reply::DurableRestoreTarget(published)=c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,expected_lease:pre.lease,..review.clone()}))else{panic!("GD213 actual independent directory publication")};
        assert_eq!(published.status,"published_verified");
        assert!(published.destination_created&&published.destination_verified&&published.archive_unchanged);
        assert!(published.logical_verified&&published.raw_index_verified);
        assert_eq!(published.head_oid,head);
        assert_eq!(published.manifest_digest,saved.manifest_digest);
        assert_eq!(published.raw_index_digest,digest(&raw_index));
        assert_eq!(Path::new(&published.target_path),restored);
        // GD214 independent actual native readback of old base, staged
        // boundary, unstaged/untracked bytes and physical modes. The raw
        // index sidecar is exact; logical index is separately reconstructed.
        assert_eq!(oid(&restored),head);
        assert_eq!(text(&restored,&["symbolic-ref","HEAD"]),"refs/heads/recovered");
        assert_eq!(text(&restored,&["rev-parse","refs/heads/main"]),head);
        assert_eq!(git(&restored,&["ls-files","--stage","-z"]),logical_index);
        assert_eq!(git(&restored,&["show",":staged.txt"]),b"staged only\n");
        assert_eq!(git(&restored,&["show",":live.txt"]),b"old HEAD live\n");
        assert_eq!(git(&restored,&["show",":script.sh"]),b"staged executable\n");
        assert_eq!(root_files(&restored),confirmed_files);
        assert_eq!(fs::read(restored.join(".git/raw-index-archive")).unwrap(),raw_index);
        assert!(!restored.join(".git/objects/info/alternates").exists());
        assert_eq!(physical(p),after_reset);
        let restored_after=physical(&restored);

        // GD052: separate standalone repository is NOT a registered linked
        // worktree of the reset source. List and compare actual contexts,
        // refuse foreign scope even with trusted=true; use explicit fresh Open.
        let Reply::WorktreeList(source_list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:current.tree_id.clone(),..Default::default()}))else{panic!("GD052 source worktree list")};
        assert_eq!(source_list.total,1);assert!(!source_list.truncated);
        assert!(source_list.entries[0].current_path);
        assert_eq!(source_list.entries[0].head_oid,target);
        assert_eq!(source_list.entries[0].branch,"refs/heads/main");
        assert!(matches!(c.call(Action::WorktreeOpen(WorktreeOpenQuery{tree_id:current.tree_id.clone(),path_key:restored.to_str().unwrap().as_bytes().to_vec(),trusted:true,..Default::default()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Repository(reopened)=c.open(&restored,true)else{panic!("explicit independent restored open")};
        assert_ne!(reopened.tree_id,current.tree_id);
        assert_ne!(reopened.repo_id,current.repo_id);
        assert_ne!(reopened.common_dir,current.common_dir);
        assert_eq!(reopened.head_ref,"refs/heads/recovered");
        assert_eq!(reopened.head_oid,head);
        let Reply::WorktreeList(restored_list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:reopened.tree_id.clone(),..Default::default()}))else{panic!("GD052 restored worktree list")};
        assert_eq!(restored_list.total,1);assert!(!restored_list.truncated);
        assert!(restored_list.entries[0].current_path);
        assert_eq!(restored_list.entries[0].head_oid,head);
        assert_eq!(restored_list.entries[0].branch,"refs/heads/recovered");
        assert!(matches!(c.call(Action::WorktreeOpen(WorktreeOpenQuery{tree_id:reopened.tree_id.clone(),path_key:restored_list.entries[0].path_key.clone(),trusted:false,..Default::default()})),Reply::Failure(f) if f.code==ErrorCode::TrustRequired as i32));
        assert_eq!(physical(p),after_reset);
        assert_eq!(physical(&restored),restored_after);
        assert_eq!(physical(&occupied),occupied_before);
        assert_eq!(fs::read(&first_file).unwrap(),first_bytes);
        assert_eq!(fs::read(&archive_file).unwrap(),archived);
        c.close_cleanly();
    }
}
