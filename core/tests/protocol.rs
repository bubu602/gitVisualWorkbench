#[path = "protocol/connection_security.rs"]
mod connection_security;
#[path = "protocol/environment.rs"]
mod environment;
#[path = "protocol/maintenance.rs"]
mod maintenance;
// Real core subprocess, real local disposable Git repositories, no network.
#[path = "protocol/fixed_graph.rs"]
mod fixed_graph;
use gitdock_core::pb::{request::Action, response::Result as Reply, Cancel, Detail, ErrorCode,
    Hello, History, Open, PrepareHistoryIndex, Request, Response, StagedQuery, StagedChangeKind};
use prost::Message;
use std::{io::{Read, Write}, path::{Path, PathBuf}, process::{Child, Command, Stdio}};
mod support;
#[path = "protocol/large_files.rs"]
mod large_files;
#[path = "protocol/commit_note.rs"]
mod commit_note;
#[path = "protocol/ref_check.rs"]
mod ref_check;
#[path = "protocol/file_hash.rs"]
mod file_hash;
#[path = "protocol/selected_live_hash.rs"]
mod selected_live_hash;
#[path = "protocol/object_diagnostics.rs"]
mod object_diagnostics;
#[path = "protocol/ref_diagnostics.rs"]
mod ref_diagnostics;
#[path = "protocol/revision_review.rs"]
mod revision_review;
#[path = "protocol/presentation_review.rs"]
mod presentation_review;
#[path = "protocol/advanced_log.rs"]
mod advanced_log;
#[path = "protocol/collaboration_local.rs"]
mod collaboration_local;
#[path = "protocol/internal_components.rs"]
mod internal_components;
#[path = "protocol/private_objects.rs"]
mod private_objects;
#[path="protocol/flow13.rs"]
mod flow13;
#[path = "protocol/replacements.rs"]
mod replacements;
#[path = "protocol/branch_selection.rs"]
mod branch_selection;
#[path = "protocol/attr_object.rs"]
mod attr_object;
#[path = "protocol/bisect.rs"]
mod bisect;
use support::TempDir;

#[path = "protocol/commit_replay.rs"]
mod commit_replay;

#[path = "protocol/amend_draft.rs"]
mod amend_draft;

#[path = "protocol/rebase_draft.rs"]
mod rebase_draft;
#[path = "protocol/native_history_preview.rs"]
mod native_history_preview;

#[path = "protocol/unstage.rs"]
mod unstage;
#[path="protocol/ordinary_stage.rs"]
mod ordinary_stage;
#[path = "protocol/ordinary_raw.rs"]
mod ordinary_raw;
#[path = "protocol/workspace.rs"]
mod workspace;

#[path = "protocol/ordinary_file.rs"]
mod ordinary_file;
#[path = "protocol/flow10_stash_preview.rs"]
mod flow10_stash_preview;
#[path = "protocol/flow11_merge_revert.rs"]
mod flow11_merge_revert;
#[path = "protocol/flow08_review.rs"]
mod flow08_review;
#[path = "protocol/linked_stage_flow.rs"]
mod linked_stage_flow;
#[path = "protocol/repository_structure_receipt.rs"]
mod repository_structure_receipt;
#[path = "protocol/repository_structure_catalog.rs"]
mod repository_structure_catalog;
#[path = "protocol/ordinary_unstage_lines.rs"]
mod ordinary_unstage_lines;
#[path = "protocol/ordinary_unstage.rs"]
mod ordinary_unstage;
#[path = "protocol/ordinary_untrack.rs"]
mod ordinary_untrack;

fn workspace_fixture(format: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    git(dir.path(), &["init", "-q", "--template=", "-b", "main", &format!("--object-format={format}")]);
    for (key, value) in [("user.name", "Fixture"), ("user.email", "fixture@example.invalid"),
        ("core.autocrlf", "false"), ("commit.gpgsign", "false")] {
        git(dir.path(), &["config", key, value]);
    }
    dir
}

fn open_workspace(dir: &Path, cache: &Path) -> (Client, gitdock_core::pb::StagedList) {
    let mut c = Client::in_temp(cache);
    c.hello();
    let Reply::Repository(repo) = c.open(dir, true) else { panic!("open") };
    let Reply::Staged(list) = c.call(Action::Staged(StagedQuery { tree_id: repo.tree_id }))
        else { panic!("staged summary") };
    (c, list)
}

fn executable() -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d| d.join(
        if cfg!(windows) { "git.exe" } else { "git" }
    )).find(|p| p.is_file()).expect("Git must be installed").canonicalize().unwrap()
}
fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
    let mut command = Command::new(executable());
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") { command.env_remove(key); }
    }
    let output = command.current_dir(dir)
        .args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", if cfg!(windows) {"NUL"} else {"/dev/null"})
        .env("GIT_OPTIONAL_LOCKS", "0").output().unwrap();
    assert!(output.status.success(), "fixture Git operation failed");
    output.stdout
}
fn oid(dir: &Path) -> String { String::from_utf8(git(dir, &["rev-parse", "HEAD"])).unwrap().trim().into() }
fn fixture() -> TempDir {
    let d = TempDir::new().unwrap();
    git(d.path(), &["init", "-q", "-b", "main"]);
    git(d.path(), &["config", "user.name", "Fixture"]);
    git(d.path(), &["config", "user.email", "fixture@example.invalid"]);
    git(d.path(), &["config", "commit.gpgsign", "false"]);
    git(d.path(), &["config", "core.autocrlf", "false"]);
    d
}
struct Client { child: Child, id: u64 }
impl Client {
    fn new() -> Self { Self::spawn(None) }
    fn in_temp(root: &Path) -> Self { Self::spawn(Some(root)) }
    fn spawn(root: Option<&Path>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gitdock-core"));
        if let Some(root) = root {
            command.env("TMPDIR", root).env("TMP", root).env("TEMP", root)
                .env("DOCK_TEST_REAL_GIT", executable());
        }
        let child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        Self { child, id: 0 }
    }
    fn close_cleanly(&mut self) {
        self.child.stdin.take();
        let start=std::time::Instant::now();
        loop {
            if let Some(status)=self.child.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            assert!(start.elapsed()<std::time::Duration::from_secs(10), "core did not exit after EOF");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    fn send(&mut self, action: Action) -> u64 {
        self.id += 1;
        let r = Request { request_id: self.id, generation: self.id, action: Some(action) };
        let bytes = r.encode_to_vec();
        let w = self.child.stdin.as_mut().unwrap();
        w.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();
        w.write_all(&bytes).unwrap();
        w.flush().unwrap();
        self.id
    }
    fn receive(&mut self) -> Response {
        let mut len = [0;4];
        let r = self.child.stdout.as_mut().unwrap();
        r.read_exact(&mut len).unwrap();
        let len = u32::from_be_bytes(len) as usize;
        assert!(len > 0 && len <= 1024*1024);
        let mut bytes = vec![0;len];
        r.read_exact(&mut bytes).unwrap();
        Response::decode(bytes.as_slice()).unwrap()
    }
    fn call(&mut self, action: Action) -> Reply {
        let id = self.send(action);
        let r = self.receive();
        assert_eq!(r.request_id, id);
        assert_eq!(r.generation, id);
        r.result.unwrap()
    }
    fn hello(&mut self) {
        assert!(matches!(self.call(Action::Hello(Hello { major: 1, git_executable: executable().to_str().unwrap().into() })), Reply::Hello(h) if h.read_only));
    }
    fn open(&mut self, path: &Path, trusted: bool) -> Reply {
        self.call(Action::Open(Open { directory: path.to_str().unwrap().into(), trusted , terminal_return:None}))
    }
}
impl Drop for Client { fn drop(&mut self) { self.child.stdin.take(); let _=self.child.kill(); let _=self.child.wait(); } }

#[test]
fn literal_message_search_is_bounded_pinned_and_read_only() {
    use gitdock_core::pb::HistorySearch;
    for format in ["sha1", "sha256"] {
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","initial [literal] 中文"]);
        let first=oid(dir);
        git(dir,&["commit","--allow-empty","-qm","ordinary"]);
        git(dir,&["switch","-qc","side"]);
        git(dir,&["commit","--allow-empty","-qm","side [literal] 中文"]);
        let side=oid(dir);git(dir,&["switch","-q","main"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("open")};
        git(dir,&["commit","--allow-empty","-qm","later [literal] 中文"]);
        std::fs::write(dir.join("untracked.txt"),b"preserve me").unwrap();
        let before=snapshot(dir);
        let query=|tree:&str,scope:&str,literal:&str|Action::HistorySearch(HistorySearch{
            tree_id:tree.into(),scope:scope.into(),literal:literal.into()});
        let Reply::HistorySearch(main)=c.call(query(&repo.tree_id,"","[LITERAL] 中文")) else {panic!("search")};
        assert_eq!(main.revisions.iter().map(|r|r.oid.as_str()).collect::<Vec<_>>(),vec![first.as_str()]);
        assert!(!main.has_more);assert_eq!(main.scope,"");assert_eq!(main.tree_id,repo.tree_id);
        let Reply::HistorySearch(all)=c.call(query(&repo.tree_id,"*","[literal]")) else {panic!("all")};
        let ids=all.revisions.iter().map(|r|r.oid.as_str()).collect::<std::collections::HashSet<_>>();
        assert_eq!(ids,std::collections::HashSet::from([first.as_str(),side.as_str()]));
        let Reply::HistorySearch(zeros)=c.call(query(&repo.tree_id,"",".*")) else {panic!("literal metacharacters")};
        assert!(zeros.revisions.is_empty());
        let Reply::HistorySearch(flags)=c.call(query(&repo.tree_id,"","--all")) else {panic!("literal flag")};
        assert!(flags.revisions.is_empty());
        for bad in ["", " ", "a\0b", "a\nb"] {
            assert!(matches!(c.call(query(&repo.tree_id,"",bad)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        assert!(matches!(c.call(query(&repo.tree_id,"",&"a".repeat(257))),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(query("wrong","","literal")),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(query(&repo.tree_id,"--all","literal")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert_eq!(snapshot(dir),before);
        c.close_cleanly();

        // Exceed the response cap without depending on large repo fixtures.
        for _ in 0..101 {git(dir,&["commit","--allow-empty","-qm","cap-check"]);}
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("reopen")};
        let before=snapshot(dir);
        let Reply::HistorySearch(capped)=c.call(query(&repo.tree_id,"","cap-check")) else {panic!("cap")};
        assert_eq!(capped.revisions.len(),100);assert!(capped.has_more);
        assert_eq!(capped.revisions[0].oid,repo.head_oid);
        assert_eq!(snapshot(dir),before);
        c.close_cleanly();
    }
}

#[test]
fn commit_review_unborn_sensitive_stale_and_lock_are_read_only() {
    use gitdock_core::pb::{CommitReviewQuery,CommitReviewIssueKind as ReviewKind};
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let dir=d.path();
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("open unborn")};
        let staged=||Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()});
        let review=|snapshot_id:&str,message:&str|Action::CommitReview(CommitReviewQuery{
            tree_id:repo.tree_id.clone(),staged_snapshot_id:snapshot_id.into(),message:message.into()});
        let Reply::Staged(empty)=c.call(staged()) else {panic!("empty staged")};
        let before=snapshot(dir);
        let Reply::CommitReview(result)=c.call(review(&empty.snapshot_id,"first")) else {panic!("empty review")};
        assert!(result.first_commit);assert_eq!(result.file_count,0);
        assert!(result.issues.iter().any(|i|i.kind==ReviewKind::CommitReviewEmpty as i32&&i.file_index==0));
        assert_eq!(snapshot(dir),before);
        std::fs::write(dir.join(".env"),b"TEST=fixture-only\n").unwrap();
        std::fs::write(dir.join("normal.txt"),b"token=fixture-only-marker\n").unwrap();
        std::fs::write(dir.join("binary.bin"),b"a\0b").unwrap();
        std::fs::write(dir.join("oversize.txt"),vec![b'x';128*1024+1]).unwrap();
        git(dir,&["add","--",".env","normal.txt","binary.bin","oversize.txt"]);
        let Reply::Staged(list)=c.call(staged()) else {panic!("files")};
        let before=snapshot(dir);
        assert!(matches!(c.call(review(&empty.snapshot_id,"stale")),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(review(&list.snapshot_id," ")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        let Reply::CommitReview(r)=c.call(review(&list.snapshot_id,"do not echo this draft")) else {panic!("review files")};
        assert_eq!(r.file_count,4);assert_eq!(r.content_scanned,2);assert_eq!(r.content_unchecked,2);assert!(r.first_commit);assert_eq!(r.staged_snapshot_id,list.snapshot_id);assert_eq!(r.draft_digest.len(),64);
        let hints=r.issues.iter().filter(|i|i.kind==ReviewKind::CommitReviewSensitiveName as i32).collect::<Vec<_>>();
        assert_eq!(hints.len(),1);assert_eq!(list.files[hints[0].file_index as usize-1].path_key,b".env");
        assert!(!r.encode_to_vec().windows(b"do not echo this draft".len()).any(|x|x==b"do not echo this draft"));
        assert!(!r.encode_to_vec().windows(b"fixture-only-marker".len()).any(|x|x==b"fixture-only-marker"));
        let content=r.issues.iter().filter(|i|i.kind==ReviewKind::CommitReviewSensitiveContent as i32).collect::<Vec<_>>();
        assert_eq!(content.len(),1);assert_eq!(list.files[content[0].file_index as usize-1].path_key,b"normal.txt");
        let unchecked=r.issues.iter().filter(|i|i.kind==ReviewKind::CommitReviewContentUnchecked as i32)
            .map(|i|list.files[i.file_index as usize-1].path_key.clone()).collect::<std::collections::HashSet<_>>();
        assert_eq!(unchecked,std::collections::HashSet::from([b"binary.bin".to_vec(),b"oversize.txt".to_vec()]));
        let Reply::CommitReview(r2)=c.call(review(&list.snapshot_id,"different draft")) else {panic!("review message")};
        assert_ne!(r.draft_digest,r2.draft_digest);
        assert_eq!(snapshot(dir),before);
        std::fs::create_dir(dir.join(".git/sequencer")).unwrap();let sequence=snapshot(dir);
        let Reply::CommitReview(seq)=c.call(review(&list.snapshot_id,"different draft")) else {panic!("sequence review")};
        assert!(seq.issues.iter().any(|i|i.kind==ReviewKind::CommitReviewSequence as i32));
        assert_ne!(seq.draft_digest,r2.draft_digest);assert_eq!(snapshot(dir),sequence);
        std::fs::remove_dir(dir.join(".git/sequencer")).unwrap();
        std::fs::write(dir.join(".git/index.lock"),b"external test lock").unwrap();let locked=snapshot(dir);
        assert!(matches!(c.call(review(&list.snapshot_id,"first")),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        assert_eq!(snapshot(dir),locked);std::fs::remove_file(dir.join(".git/index.lock")).unwrap();
        assert!(oid_unborn(dir));c.close_cleanly();
    }
}

#[test]
fn commit_review_content_budget_counts_unchecked_without_raw_data(){
    use gitdock_core::pb::CommitReviewQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        for i in 0..10{let mut bytes=vec![b'x';128*1024];bytes[0]=b'a'+i;std::fs::write(dir.join(format!("large-{i}.txt")),bytes).unwrap();}
        git(dir,&["add","--","."]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};
        let Reply::Staged(list)=c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()})) else{panic!("staged")};
        let before=snapshot(dir);
        let Reply::CommitReview(r)=c.call(Action::CommitReview(CommitReviewQuery{tree_id:repo.tree_id,staged_snapshot_id:list.snapshot_id,message:"fixture".into()})) else{panic!("review")};
        assert_eq!(r.file_count,10);assert!(r.content_scanned<=8);assert_eq!(r.content_scanned+r.content_unchecked,10);
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn commit_review_checks_direct_local_configuration_without_values(){
    use gitdock_core::pb::{CommitReviewQuery,LocalIdentityHint as Identity,LocalSigningHint as Signing};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::write(dir.join("fixture.txt"),b"staged text\n").unwrap();git(dir,&["add","--","."]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};
        let Reply::Staged(list)=c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()})) else{panic!("staged")};
        let query=||Action::CommitReview(CommitReviewQuery{tree_id:repo.tree_id.clone(),staged_snapshot_id:list.snapshot_id.clone(),message:"draft".into()});
        let before=snapshot(dir);let Reply::CommitReview(first)=c.call(query()) else{panic!("review config")};
        assert_eq!(first.local_identity,Identity::LocalIdentityBothSet as i32);assert_eq!(first.local_signing,Signing::LocalSigningDisabled as i32);assert_eq!(snapshot(dir),before);
        git(dir,&["config","--unset-all","user.email"]);
        let before=snapshot(dir);let Reply::CommitReview(missing)=c.call(query()) else{panic!("missing identity")};
        assert_eq!(missing.local_identity,Identity::LocalIdentityMissing as i32);assert_ne!(first.draft_digest,missing.draft_digest);assert_eq!(snapshot(dir),before);
        git(dir,&["config","--add","user.name","second-fixture"]);git(dir,&["config","user.email","fixture@example.invalid"]);
        git(dir,&["config","commit.gpgsign","true"]);git(dir,&["config","core.hooksPath","nonexistent-fixture-hooks"]);
        git(dir,&["config","include.path","nonexistent-fixture-include"]);
        let before=snapshot(dir);let Reply::CommitReview(hints)=c.call(query()) else{panic!("hints")};
        assert_eq!(hints.local_identity,Identity::LocalIdentityAmbiguous as i32);assert_eq!(hints.local_signing,Signing::LocalSigningEnabled as i32);
        assert!(hints.local_hooks_path_set&&hints.local_include_or_worktree_config);assert_eq!(snapshot(dir),before);
        for secret in [b"fixture@example.invalid".as_slice(),b"second-fixture",b"nonexistent-fixture-hooks",b"nonexistent-fixture-include"]{
            assert!(!hints.encode_to_vec().windows(secret.len()).any(|x|x==secret));
        }
        c.close_cleanly();
    }
}

fn oid_unborn(dir:&Path)->bool {
    // All tests here use the fixture's isolated Git config and an unborn main.
    !dir.join(".git/refs/heads/main").exists()
}

#[test]
fn local_reference_browser_distinguishes_tags_and_tracking_without_writes(){
    use gitdock_core::pb::{RefListQuery,RefListKind};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","tagged"]);let commit=oid(dir);
        git(dir,&["tag","light"]);git(dir,&["tag","-a","annotated","-m","annotation"]);
        git(dir,&["tag","tree","HEAD^{tree}"]);
        git(dir,&["update-ref","refs/remotes/origin/main",&commit]);
        git(dir,&["symbolic-ref","refs/remotes/origin/HEAD","refs/remotes/origin/main"]);
        // The configured URL is deliberately never contacted or returned.
        git(dir,&["remote","add","origin","https://example.invalid/fixture-only"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};
        let before=snapshot(dir);
        let query=|kind:RefListKind|Action::RefList(RefListQuery{tree_id:repo.tree_id.clone(),kind:kind as i32});
        let Reply::RefList(tags)=c.call(query(RefListKind::RefListTags)) else{panic!("tags")};
        assert_eq!(tags.refs.len(),3);assert!(!tags.truncated);
        let get=|name:&str|tags.refs.iter().find(|r|r.display_name==name).unwrap();
        assert_eq!(get("light").object_type,"commit");assert_eq!(get("light").commit_oid,commit);
        assert_eq!(get("annotated").object_type,"tag");assert_eq!(get("annotated").commit_oid,commit);
        assert_eq!(get("tree").object_type,"tree");assert!(get("tree").commit_oid.is_empty());
        let Reply::RefList(remote)=c.call(query(RefListKind::RefListRemoteTracking)) else{panic!("remote")};
        assert_eq!(remote.refs.len(),2);assert!(!remote.truncated);
        let alias=remote.refs.iter().find(|r|r.display_name=="origin/HEAD").unwrap();
        assert_eq!(alias.symbolic_target,"refs/remotes/origin/main");assert_eq!(alias.commit_oid,commit);
        assert!(!remote.encode_to_vec().windows(b"example.invalid".len()).any(|x|x==b"example.invalid"));
        assert!(matches!(c.call(Action::RefList(RefListQuery{tree_id:repo.tree_id.clone(),kind:999})),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(Action::RefList(RefListQuery{tree_id:"stale".into(),kind:RefListKind::RefListTags as i32})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),before);
        for i in 0..200{git(dir,&["update-ref",&format!("refs/tags/cap-{i:03}"),&commit]);}
        let before=snapshot(dir);
        let Reply::RefList(capped)=c.call(query(RefListKind::RefListTags)) else{panic!("bounded tags")};
        assert_eq!(capped.refs.len(),200);assert!(capped.truncated);assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn branch_divergence_and_head_reflog_use_local_exact_objects(){
    use gitdock_core::pb::{BranchComparisonQuery,RefListQuery,RefListKind};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        let mut c=Client::new();c.hello();let Reply::Repository(empty)=c.open(dir,true) else{panic!("open unborn")};
        let Reply::RefList(log)=c.call(Action::RefList(RefListQuery{tree_id:empty.tree_id,kind:RefListKind::RefListHeadReflog as i32})) else{panic!("empty log")};
        assert!(log.refs.is_empty());
        git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        git(dir,&["branch","side"]);git(dir,&["commit","--allow-empty","-qm","left one"]);git(dir,&["commit","--allow-empty","-qm","left two"]);let left=oid(dir);
        git(dir,&["switch","-q","side"]);git(dir,&["commit","--allow-empty","-qm","right one"]);let right=oid(dir);
        git(dir,&["switch","--orphan","unrelated"]);git(dir,&["commit","--allow-empty","-qm","different root"]);let unrelated=oid(dir);
        git(dir,&["switch","-q","main"]);
        let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};
        // The reflog is current and local; branch comparison uses fixed tips.
        git(dir,&["commit","--allow-empty","-qm","token=fixture-only-marker"]);let live=oid(dir);
        let before=snapshot(dir);
        let compare=|l:&str,r:&str|Action::BranchComparison(BranchComparisonQuery{tree_id:repo.tree_id.clone(),left_oid:l.into(),right_oid:r.into(),head_reflog_row:0});
        let Reply::BranchComparison(result)=c.call(compare(&left,&right)) else{panic!("compare")};
        assert_eq!((result.left_only,result.right_only),(2,1));assert_eq!(result.merge_bases,vec![base.clone()]);assert!(!result.shallow);
        assert_eq!(result.membership.len(),4);assert!(result.membership.iter().any(|r|r.oid==base&&r.left&&r.right));assert!(result.membership.iter().any(|r|r.oid==left&&r.left&&!r.right));
        let Reply::BranchComparison(reverse)=c.call(compare(&right,&left)) else{panic!("reverse")};
        assert_eq!((reverse.left_only,reverse.right_only),(1,2));assert!(reverse.membership.iter().any(|r|r.oid==left&&!r.left&&r.right));
        let Reply::BranchComparison(same)=c.call(compare(&left,&left)) else{panic!("same")};
        assert_eq!((same.left_only,same.right_only),(0,0));assert_eq!(same.merge_bases,vec![left.clone()]);
        let Reply::BranchComparison(disjoint)=c.call(compare(&left,&unrelated)) else{panic!("disjoint")};
        assert_eq!((disjoint.left_only,disjoint.right_only),(3,1));assert!(disjoint.merge_bases.is_empty());
        assert!(matches!(c.call(compare(&live,&right)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        let Reply::RefList(log)=c.call(Action::RefList(RefListQuery{tree_id:repo.tree_id.clone(),kind:RefListKind::RefListHeadReflog as i32})) else{panic!("reflog")};
        assert_eq!(log.refs.first().unwrap().oid,live);assert_eq!(log.refs[0].commit_oid,live);
        assert!(log.refs[0].reflog_message.contains("隐藏"));assert!(log.refs.iter().any(|r|r.oid==base));
        assert!(!log.encode_to_vec().windows(b"fixture-only-marker".len()).any(|x|x==b"fixture-only-marker"));
        assert_eq!(snapshot(dir),before);
        // Changing the shallow boundary invalidates the prior comparison.
        std::fs::write(dir.join(".git/shallow"),format!("{live}\n")).unwrap();let changed=snapshot(dir);
        assert!(matches!(c.call(compare(&left,&right)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),changed);c.close_cleanly();
    }
}

#[test]
fn selected_head_reflog_comparison_requires_exact_current_row_both_formats(){
    use gitdock_core::pb::{BranchComparisonQuery,RefListQuery,RefListKind};
    for format in ["sha1","sha256"] {
        let fixture=workspace_fixture(format);let dir=fixture.path();
        git(dir,&["commit","--allow-empty","-qm","old"]);let old=oid(dir);
        git(dir,&["commit","--allow-empty","-qm","new"]);let tip=oid(dir);
        // An existing commit object that has never been a HEAD reflog row.
        let tree=String::from_utf8(git(dir,&["rev-parse","HEAD^{tree}"])).unwrap();
        let absent=String::from_utf8(git(dir,&["commit-tree",tree.trim(),"-m","unlisted fixture"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};
        let logs=Action::RefList(RefListQuery{tree_id:repo.tree_id.clone(),kind:RefListKind::RefListHeadReflog as i32});
        let Reply::RefList(log)=c.call(logs) else{panic!("actual HEAD reflog")};
        let row=(log.refs.iter().position(|r|r.commit_oid==old).unwrap()+1) as u32;
        assert!(row>1);assert!(!log.refs.iter().any(|r|r.commit_oid==absent));
        let before=snapshot(dir);
        let compare=|l:&str,r:&str,n|Action::BranchComparison(BranchComparisonQuery{tree_id:repo.tree_id.clone(),left_oid:l.into(),right_oid:r.into(),head_reflog_row:n});
        assert!(matches!(c.call(compare(&tip,&old,0)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(compare(&old,&absent,row)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(compare(&tip,&old,201)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(compare(&tip,&absent,row)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(compare(&tip,&old,1)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::BranchComparison(result)=c.call(compare(&tip,&old,row)) else{panic!("actual historical comparison")};
        assert_eq!(result.head_reflog_row,row);assert_eq!((result.left_only,result.right_only),(1,0));
        assert_eq!(result.left_oid,tip);assert_eq!(result.right_oid,old);assert_eq!(result.merge_bases,vec![old.clone()]);
        let Reply::BranchComparison(reverse)=c.call(compare(&old,&tip,row)) else{panic!("actual historical reverse")};
        assert_eq!(reverse.head_reflog_row,row);assert_eq!((reverse.left_only,reverse.right_only),(0,1));
        assert_eq!(reverse.merge_bases,vec![old.clone()]);assert_eq!(snapshot(dir),before);
        // A later genuine native append shifts the selected row, even though
        // the old object still exists and is still listed. Never guess a row.
        git(dir,&["commit","--allow-empty","-qm","external append"]);
        let fresh=snapshot(dir);
        assert!(matches!(c.call(compare(&tip,&old,row)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),fresh);c.close_cleanly();
    }
}

#[test]
fn recovery_branch_draft_checks_exact_and_hierarchy_without_creating_refs(){
    use gitdock_core::pb::{BranchDraftQuery,BranchDraftStatus};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);let target=oid(dir);
        git(dir,&["branch","existing"]);git(dir,&["branch","nested/child"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let query=|name:&str,oid:&str|Action::BranchDraft(BranchDraftQuery{tree_id:repo.tree_id.clone(),target_oid:oid.into(),name:name.into()});
        for (name,status) in [("recovery/中文",BranchDraftStatus::BranchDraftNoKnownCollision),("existing",BranchDraftStatus::BranchDraftExactExists),
            ("existing/child",BranchDraftStatus::BranchDraftAncestorExists),("nested",BranchDraftStatus::BranchDraftDescendantExists)]{
            let Reply::BranchDraft(result)=c.call(query(name,&target)) else{panic!("branch draft {name}")};
            assert_eq!(result.name,name);assert_eq!(result.target_oid,target);assert_eq!(result.status,status as i32);
        }
        for invalid in ["","--force","@{-1}","refs/heads/foo","x.lock","a b","a\nb","a\u{202e}"]{
            assert!(matches!(c.call(query(invalid,&target)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        assert!(matches!(c.call(query("new","HEAD")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn immutable_commit_content_search_and_exact_line_context_do_not_touch_worktree(){
    use gitdock_core::pb::{CommitContentSearchQuery,CommitFileContextQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let name="中文 - space.txt";
        std::fs::write(dir.join(name),b"one\r\nmarker two\r\nthree\nMARKER four").unwrap();
        std::fs::write(dir.join("private.txt"),b"token=fixture-marker-secret\nsecond line\n").unwrap();
        std::fs::write(dir.join("binary.bin"),b"marker\0binary").unwrap();
        #[cfg(unix)] std::fs::write(dir.join("line\nbreak.txt"),b"marker path\n").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","content fixture"]);let target=oid(dir);
        std::fs::write(dir.join(name),b"only live marker exists here\n").unwrap();git(dir,&["add","--",name]);
        std::fs::write(dir.join("live.txt"),b"live-only-unique\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let search=|literal:&str,oid:&str|Action::CommitContentSearch(CommitContentSearchQuery{tree_id:repo.tree_id.clone(),oid:oid.into(),literal:literal.into(),..Default::default()});
        let Reply::CommitContentSearch(result)=c.call(search("MARKER",&target)) else{panic!("search")};
        assert_eq!(result.hits.len(),if cfg!(unix){4}else{3});assert!(!result.truncated);
        let lines=result.hits.iter().filter(|h|h.path_key==name.as_bytes()).map(|h|h.line).collect::<Vec<_>>();assert_eq!(lines,vec![2,4]);
        let secret=result.hits.iter().find(|h|h.path_key==b"private.txt").unwrap();assert!(secret.snippet.contains("隐藏"));
        assert!(!result.encode_to_vec().windows(b"fixture-marker-secret".len()).any(|x|x==b"fixture-marker-secret"));
        assert!(matches!(c.call(search("live-only-unique",&target)),Reply::CommitContentSearch(r) if r.hits.is_empty()));
        assert!(matches!(c.call(search(".*",&target)),Reply::CommitContentSearch(r) if r.hits.is_empty()));
        let re=CommitContentSearchQuery{tree_id:repo.tree_id.clone(),oid:target.clone(),literal:"MARKER [a-z]+".into(),regex:true,case_sensitive:true,path:name.as_bytes().to_vec()};
        let Reply::CommitContentSearch(r)=c.call(Action::CommitContentSearch(re.clone()))else{panic!("regex")};assert_eq!(r.hits.len(),1);assert_eq!(r.hits[0].line,4);
        assert!(matches!(c.call(Action::CommitContentSearch(CommitContentSearchQuery{literal:"[".into(),..re})),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(search("--no-index",&target)),Reply::CommitContentSearch(r) if r.hits.is_empty()));
        assert!(matches!(c.call(search("x\ny",&target)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        let context=|key:&[u8],line:u32|Action::CommitFileContext(CommitFileContextQuery{tree_id:repo.tree_id.clone(),oid:target.clone(),path_key:key.to_vec(),center_line:line,radius:2});
        let Reply::CommitFileContext(page)=c.call(context(name.as_bytes(),2)) else{panic!("context")};
        assert_eq!(page.total_lines,4);assert_eq!(page.center_line,2);assert_eq!(page.lines[1].text,"marker two");assert_eq!(page.lines[3].text,"MARKER four");
        let Reply::CommitFileContext(masked)=c.call(context(b"private.txt",1)) else{panic!("masked context")};
        assert!(masked.lines.iter().all(|l|l.masked));assert!(!masked.encode_to_vec().windows(b"fixture-marker-secret".len()).any(|x|x==b"fixture-marker-secret"));
        assert!(matches!(c.call(context(b"../outside",1)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(context(name.as_bytes(),100)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        #[cfg(unix)] {let Reply::CommitFileContext(newline)=c.call(context(b"line\nbreak.txt",1)) else{panic!("newline path")};assert_eq!(newline.lines[0].text,"marker path");}
        assert_eq!(snapshot(dir),before);
        std::fs::write(dir.join("cap.txt"),"capmarker\n".repeat(110)).unwrap();git(dir,&["add","--","cap.txt"]);git(dir,&["commit","-qm","cap"]);let cap=oid(dir);
        let before=snapshot(dir);let Reply::CommitContentSearch(capped)=c.call(search("capmarker",&cap)) else{panic!("cap")};
        assert_eq!(capped.hits.len(),100);assert!(capped.truncated);assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn pinned_commit_tree_paginates_navigates_and_never_follows_links_or_live_files(){
    use gitdock_core::pb::{CommitTreeQuery,CommitFileContextQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","-qm","base fixture","--allow-empty"]);
        std::fs::create_dir_all(dir.join("- folder [literal]/nested")).unwrap();
        std::fs::write(dir.join("- folder [literal]/nested/中文.txt"),"original\nsecond\n").unwrap();
        std::fs::write(dir.join("- folder [literal]/empty.txt"),b"").unwrap();
        std::fs::write(dir.join("- folder [literal]/binary.bin"),b"x\0y").unwrap();
        for i in 0..105{std::fs::write(dir.join(format!("row-{i:03}.txt")),b"entry").unwrap();}
        #[cfg(unix)] std::os::unix::fs::symlink("nested/中文.txt",dir.join("- folder [literal]/link")).unwrap();
        git(dir,&["add","--","."]);let prior=oid(dir);
        git(dir,&["update-index","--add","--cacheinfo",&format!("160000,{prior},- folder [literal]/child-repo")]);
        git(dir,&["commit","-qm","tree fixture"]);let target=oid(dir);
        std::fs::write(dir.join("- folder [literal]/nested/中文.txt"),"live changes").unwrap();
        std::fs::write(dir.join("worktree-only.txt"),"not committed").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let query=|key:&[u8],offset|Action::CommitTree(CommitTreeQuery{tree_id:repo.tree_id.clone(),oid:target.clone(),directory:key.to_vec(),offset,..Default::default()});
        let Reply::CommitTree(root)=c.call(query(b"",0)) else{panic!("root tree")};
        assert_eq!(root.entries.len(),100);assert!(root.total>105);assert_eq!(root.offset,0);
        assert!(root.entries.iter().any(|x|x.path_key==b"- folder [literal]"&&x.mode==0o040000));
        let Reply::CommitTree(last)=c.call(query(b"",100)) else{panic!("last tree")};
        assert_eq!(last.total,root.total);assert_eq!(last.entries.len()+100,root.total as usize);
        assert!(root.entries.iter().chain(last.entries.iter()).all(|x|x.path_key!=b"worktree-only.txt"));
        assert!(root.entries.iter().all(|x|last.entries.iter().all(|y|x.path_key!=y.path_key)));
        let Reply::CommitTree(folder)=c.call(query(b"- folder [literal]",0)) else{panic!("literal tree")};
        assert_eq!(folder.entries.len(),if cfg!(unix){5}else{4});
        assert!(folder.entries.iter().any(|x|x.path_key==b"- folder [literal]/child-repo"&&x.mode==0o160000));
        #[cfg(unix)]assert!(folder.entries.iter().any(|x|x.path_key==b"- folder [literal]/link"&&x.mode==0o120000));
        let Reply::CommitTree(nested)=c.call(query(b"- folder [literal]/nested",0)) else{panic!("nested tree")};
        let key="- folder [literal]/nested/中文.txt".as_bytes();assert_eq!(nested.entries[0].path_key,key);assert_eq!(nested.entries.len(),1);
        let context=|key:&[u8]|Action::CommitFileContext(CommitFileContextQuery{tree_id:repo.tree_id.clone(),oid:target.clone(),path_key:key.to_vec(),center_line:1,radius:50});
        let Reply::CommitFileContext(text)=c.call(context(key)) else{panic!("text")};assert_eq!(text.lines[0].text,"original");
        let Reply::CommitFileContext(empty)=c.call(context(b"- folder [literal]/empty.txt")) else{panic!("empty")};
        assert_eq!(empty.total_lines,0);assert!(empty.lines.is_empty());
        assert!(matches!(c.call(context(b"- folder [literal]/binary.bin")),Reply::Failure(_)));
        assert!(matches!(c.call(context(b"- folder [literal]/child-repo")),Reply::Failure(_)));
        #[cfg(unix)]assert!(matches!(c.call(context(b"- folder [literal]/link")),Reply::Failure(_)));
        for path in [b"- folder [literal]/empty.txt".as_slice(),b"- folder [literal]/child-repo",b"missing"]{
            assert!(matches!(c.call(query(path,0)),Reply::Failure(_)));
        }
        for path in [b"../outside".as_slice(),b"/root",b"bad\0path"]{assert!(matches!(c.call(query(path,0)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));}
        for offset in [1,10000,200]{assert!(matches!(c.call(query(b"",offset)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));}
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn commit_tree_gd009_selected_missing_directory_is_not_empty_both_formats(){
    use gitdock_core::pb::CommitTreeQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        std::fs::create_dir_all(dir.join("other")).unwrap();
        std::fs::write(dir.join("folder/exact.txt"),b"unique selected tree\n").unwrap();
        std::fs::write(dir.join("other/different.txt"),b"other tree\n").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","selected tree fixture"]);
        let tip=oid(dir);let native=|path:&str|String::from_utf8(git(dir,&["rev-parse",&format!("HEAD:{path}")])).unwrap().trim().to_owned();
        let selected=native("folder");let other=native("other");assert_ne!(selected,other);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=|path:&[u8],expected:&str,offset|Action::CommitTree(CommitTreeQuery{tree_id:repo.tree_id.clone(),oid:tip.clone(),directory:path.to_vec(),offset,expected_directory_oid:expected.into()});
        let Reply::CommitTree(parent)=c.call(query(b"","",0))else{panic!("root")};
        assert!(parent.entries.iter().any(|e|e.path_key==b"folder"&&e.oid==selected&&e.mode==0o040000));
        let Reply::CommitTree(present)=c.call(query(b"folder",&selected,0))else{panic!("selected present")};
        assert_eq!(present.directory_oid,selected);assert!(!present.missing_directory);assert_eq!(present.total,1);
        assert_eq!(present.entries[0].path_key,b"folder/exact.txt");
        let loose=dir.join(".git/objects").join(&selected[..2]).join(&selected[2..]);
        let retained=TempDir::new().unwrap();let retained_path=retained.path().join("tree");
        let original=std::fs::read(&loose).unwrap();std::fs::rename(&loose,&retained_path).unwrap();
        let before=snapshot(dir);
        assert!(matches!(c.call(query(b"folder",&other,0)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(query(b"absent",&selected,0)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(query(b"",&selected,0)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        let Reply::CommitTree(missing)=c.call(query(b"folder",&selected,0))else{panic!("typed missing directory")};
        assert_eq!(missing.tree_id,repo.tree_id);assert_eq!(missing.oid,tip);assert_eq!(missing.directory,b"folder");
        assert_eq!(missing.directory_oid,selected);assert!(missing.missing_directory);assert!(missing.entries.is_empty());assert_eq!(missing.total,0);
        assert!(matches!(c.call(query(b"folder",&selected,100)),Reply::Failure(_)));
        let Reply::CommitTree(fresh)=c.call(query(b"other",&other,0))else{panic!("fresh directory selection")};
        assert!(!fresh.missing_directory);assert_eq!(fresh.directory_oid,other);assert_eq!(fresh.entries[0].path_key,b"other/different.txt");
        assert_unchanged(&before,dir);assert_eq!(std::fs::read(retained_path).unwrap(),original);c.close_cleanly();
    }
}

#[test]
fn immutable_blame_attributes_pinned_lines_across_rename_and_never_returns_email_or_live_content(){
    use gitdock_core::pb::CommitBlameQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let old="- old [fixture].txt";let name="- 中文 [fixture].txt";
        std::fs::write(dir.join(old),b"long original line one\nlong original line two\nlong original line three\nlong original line four\n").unwrap();
        std::fs::write(dir.join("binary.bin"),b"not\0text").unwrap();std::fs::write(dir.join("empty.txt"),b"").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","first fixture"]);let first=oid(dir);
        git(dir,&["mv","--",old,name]);std::fs::write(dir.join(name),b"long original line one\nreplacement line two\nlong original line three\nlong original line four\n").unwrap();
        git(dir,&["add","--",name]);git(dir,&["config","user.name","Second Author"]);git(dir,&["config","user.email","private-fixture@example.invalid"]);
        git(dir,&["commit","-qm","token=fixture-private-summary"]);let target=oid(dir);
        std::fs::write(dir.join(name),b"current live file, not committed\n").unwrap();git(dir,&["add","--",name]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let query=|path:&[u8],start:u32,end:u32|Action::CommitBlame(CommitBlameQuery{tree_id:repo.tree_id.clone(),oid:target.clone(),path_key:path.to_vec(),start_line:start,end_line:end,..Default::default()});
        let Reply::CommitBlame(blame)=c.call(query(name.as_bytes(),1,4)) else{panic!("blame")};
        assert_eq!(blame.blocks.iter().map(|x|(x.first_line,x.line_count,x.original_line,x.origin_oid.clone())).collect::<Vec<_>>(),
            vec![(1,1,1,first.clone()),(2,1,2,target.clone()),(3,2,3,first.clone())]);
        assert_eq!(blame.blocks[1].origin_path_key,name.as_bytes());assert_eq!(blame.blocks[1].previous.as_ref().unwrap().path_key,old.as_bytes());assert_eq!(blame.blocks[1].previous.as_ref().unwrap().oid,first);assert!(blame.blocks[1].previous.as_ref().unwrap().lines.iter().any(|v|v.text.contains("original line two")));
        assert_eq!(blame.blocks[0].author,"Fixture");assert_eq!(blame.blocks[1].author,"Second Author");assert!(blame.blocks[1].summary.contains("隐藏"));
        assert_eq!(blame.source_lines.iter().map(|x|(x.line,x.text.as_str())).collect::<Vec<_>>(),vec![(1,"long original line one"),(2,"replacement line two"),(3,"long original line three"),(4,"long original line four")]);
        let bytes=blame.encode_to_vec();for private in [b"private-fixture@example.invalid".as_slice(),b"fixture-private-summary",b"current live file"]{
            assert!(!bytes.windows(private.len()).any(|x|x==private));
        }
        let Reply::CommitBlame(second)=c.call(query(name.as_bytes(),2,2)) else{panic!("one line")};assert_eq!(second.blocks.len(),1);assert_eq!(second.blocks[0].origin_oid,target);
        for (start,end) in [(0,1),(3,2),(1,102),(1,65537)]{assert!(matches!(c.call(query(name.as_bytes(),start,end)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));}
        assert!(matches!(c.call(query(name.as_bytes(),5,5)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(query(b"../outside",1,1)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        for path in [b"binary.bin".as_slice(),b"empty.txt"]{assert!(matches!(c.call(query(path,1,1)),Reply::Failure(_)));}
        assert_eq!(snapshot(dir),before);
        // Explicit boundary fixture: shallow history cannot claim complete attribution.
        std::fs::write(dir.join(".git/shallow"),format!("{target}\n")).unwrap();
        let Reply::Repository(shallow)=c.open(dir,true) else{panic!("open shallow")};assert!(shallow.shallow);
        let before=snapshot(dir);
        assert!(matches!(c.call(Action::CommitBlame(CommitBlameQuery{tree_id:shallow.tree_id,oid:target,path_key:name.as_bytes().to_vec(),start_line:1,end_line:1,..Default::default()})),
            Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn isolated_merge_preview_distinguishes_conflict_clean_fast_forward_and_refuses_unsupported(){
    use gitdock_core::pb::{MergePreviewQuery,MergePreviewStatus as Status,MergePreviewChange as Change};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::write(dir.join(".gitattributes"),b"conflict.txt merge=fixture\n").unwrap();
        std::fs::write(dir.join("conflict.txt"),b"common base\n").unwrap();std::fs::write(dir.join("delete.txt"),b"remove later\n").unwrap();std::fs::write(dir.join("modify.txt"),b"old metadata\n").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","base"]);let base=oid(dir);
        git(dir,&["switch","-qc","left"]);std::fs::write(dir.join("conflict.txt"),b"left change\n").unwrap();git(dir,&["commit","-qam","left"]);let left=oid(dir);
        git(dir,&["switch","-qc","right",&base]);std::fs::write(dir.join("conflict.txt"),b"right change\n").unwrap();git(dir,&["commit","-qam","right"]);let right=oid(dir);
        git(dir,&["switch","-qc","clean",&base]);std::fs::write(dir.join("- clean [中文].txt"),b"new fixture\n").unwrap();
        std::fs::write(dir.join("modify.txt"),b"new metadata\n").unwrap();git(dir,&["add","--","- clean [中文].txt","modify.txt"]);git(dir,&["rm","--","delete.txt"]);git(dir,&["commit","-qm","clean"]);let clean=oid(dir);
        git(dir,&["switch","-qc","oversized",&base]);std::fs::write(dir.join("large.bin"),vec![b'x';2*1024*1024+1]).unwrap();
        git(dir,&["add","--","large.bin"]);git(dir,&["commit","-qm","large"]);let large=oid(dir);
        git(dir,&["switch","-qc","special",&base]);git(dir,&["update-index","--add","--cacheinfo",&format!("160000,{base},child")]);
        git(dir,&["commit","-qm","gitlink"]);let special=oid(dir);
        git(dir,&["switch","-q","main"]);let tree=String::from_utf8(git(dir,&["write-tree"])).unwrap();let tree=tree.trim();
        let unrelated=String::from_utf8(git(dir,&["commit-tree",tree,"-m","unrelated"])).unwrap();let unrelated=unrelated.trim().to_owned();
        git(dir,&["branch","unrelated",&unrelated]);
        // The source driver is a deliberately benign fixture sentinel. It
        // would run only in a real merge interpreting this source config.
        let marker=dir.join("merge-driver-ran");let shell_path=marker.to_string_lossy().replace(char::from(92),"/").replace(char::from(39),r#"'"'"'"#);
        git(dir,&["config","merge.fixture.driver",&format!("echo fixture > '{shell_path}'")]);
        std::fs::write(dir.join("delete.txt"),b"staged local fixture\n").unwrap();git(dir,&["add","--","delete.txt"]);
        std::fs::write(dir.join("delete.txt"),b"dirty local fixture\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        // Independent empty bare store copies all actual disposable source
        // object bytes, no source config, alternates or source output writes.
        fn copy_objects(from:&Path,to:&Path){std::fs::create_dir_all(to).unwrap();for item in std::fs::read_dir(from).unwrap(){let item=item.unwrap();let dest=to.join(item.file_name());if item.file_type().unwrap().is_dir(){copy_objects(&item.path(),&dest);}else{assert!(item.file_type().unwrap().is_file());std::fs::copy(item.path(),dest).unwrap();}}}
        let oracle=TempDir::new().unwrap();let private=oracle.path();git(private,&["init","-q","--bare","--template=",&format!("--object-format={format}")]);copy_objects(&dir.join(".git/objects"),&private.join("objects"));
        let raw=git(private,&["merge-tree","--write-tree","--name-only","--no-messages","-z",&left,&clean]);let expected_tree=std::str::from_utf8(raw.strip_suffix(&[0]).unwrap()).unwrap();
        let tree_bytes=git(private,&["cat-file","tree",expected_tree]);std::fs::write(private.join("tree.raw"),tree_bytes).unwrap();assert_eq!(String::from_utf8(git(private,&["hash-object","-t","tree","tree.raw"])).unwrap().trim(),expected_tree);
        let oracle_changes=git(private,&["diff-tree","--no-commit-id","--name-status","-r","-z","--no-renames",&left,expected_tree,"--"]);
        let object_path=dir.join(".git/objects").join(&expected_tree[..2]).join(&expected_tree[2..]);assert!(!object_path.exists());
        let catalog=|tree:&str|{let raw=git(private,&["ls-tree","-r","-l","-z",tree,"--"]);let mut rows=std::collections::BTreeMap::new();for row in raw.strip_suffix(&[0]).unwrap().split(|b|*b==0){let tab=row.iter().position(|b|*b==b'\t').unwrap();let fields=std::str::from_utf8(&row[..tab]).unwrap().split_whitespace().collect::<Vec<_>>();rows.insert(row[tab+1..].to_vec(),(fields[2].to_owned(),u32::from_str_radix(fields[0],8).unwrap(),fields[3].parse::<u64>().unwrap()));}rows};
        let left_catalog=catalog(&left);let result_catalog=catalog(expected_tree);
        let query=|left:&str,right:&str|Action::MergePreview(MergePreviewQuery{tree_id:repo.tree_id.clone(),left_oid:left.into(),right_oid:right.into(),..Default::default()});
        let Reply::MergePreview(conflict)=c.call(query(&left,&right)) else{panic!("conflict merge")};
        assert_eq!(conflict.status,Status::MergePreviewConflict as i32);assert_eq!(conflict.base_oid,base);
        assert!(conflict.result_tree_oid.is_empty()&&!conflict.result_tree_hash_verified&&!conflict.relative_changes_verified&&conflict.file_proofs.is_empty());assert_eq!(conflict.total,1);assert_eq!(conflict.entries[0].path_key,b"conflict.txt");
        assert_eq!(conflict.entries[0].kind,Change::MergeChangeConflict as i32);
        let Reply::MergePreview(result)=c.call(query(&left,&clean)) else{panic!("clean merge")};
        assert_eq!(result.status,Status::MergePreviewClean as i32);assert_eq!(result.total,3);assert_eq!(result.result_tree_oid,expected_tree);assert!(result.result_tree_hash_verified&&result.relative_changes_verified);assert_eq!(result.file_proofs.len(),3);
        assert!(result.entries.iter().any(|e|e.path_key=="- clean [中文].txt".as_bytes()&&e.kind==Change::MergeChangeAdded as i32));
        assert!(result.entries.iter().any(|e|e.path_key==b"delete.txt"&&e.kind==Change::MergeChangeDeleted as i32));
        assert!(result.entries.iter().any(|e|e.path_key==b"modify.txt"&&e.kind==Change::MergeChangeModified as i32));
        let mut expected=Vec::new();for entry in &result.entries{let marker=match Change::try_from(entry.kind).unwrap(){Change::MergeChangeAdded=>b'A',Change::MergeChangeDeleted=>b'D',Change::MergeChangeModified=>b'M',_=>panic!("unexpected kind")};expected.push(marker);expected.push(0);expected.extend(&entry.path_key);expected.push(0);}assert_eq!(expected,oracle_changes);
        for (entry,proof) in result.entries.iter().zip(&result.file_proofs){assert_eq!(entry.path_key,proof.path_key);let absent=(String::new(),0,0);assert_eq!((&proof.left_blob_oid,proof.left_mode,proof.left_bytes),{let t=left_catalog.get(&proof.path_key).unwrap_or(&absent);(&t.0,t.1,t.2)});assert_eq!((&proof.result_blob_oid,proof.result_mode,proof.result_bytes),{let t=result_catalog.get(&proof.path_key).unwrap_or(&absent);(&t.0,t.1,t.2)});}
        assert_eq!(result.result_tree_oid.len(),left.len());assert!(!result.truncated&&!object_path.exists());
        let Reply::MergePreview(fast)=c.call(query(&base,&right)) else{panic!("fast forward")};assert_eq!(fast.status,Status::MergePreviewFastForward as i32);
        assert!(fast.result_tree_hash_verified&&fast.relative_changes_verified&&fast.file_proofs.len()==1);assert_eq!(fast.total,1);assert_eq!(fast.entries[0].kind,Change::MergeChangeModified as i32);
        let Reply::MergePreview(contained)=c.call(query(&left,&base)) else{panic!("contained")};assert_eq!(contained.status,Status::MergePreviewAlreadyContained as i32);assert_eq!(contained.total,0);assert!(contained.result_tree_hash_verified&&contained.relative_changes_verified&&contained.file_proofs.is_empty());
        assert!(matches!(c.call(query("HEAD",&right)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(query(&left,&large)),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
        assert!(matches!(c.call(query(&left,&special)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert!(matches!(c.call(query(&left,&unrelated)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert!(!marker.exists());assert_eq!(snapshot(dir),before);c.close_cleanly();
        // Positive control after the user's-app invariant has been checked:
        // directly invoking Git with the source config in this disposable
        // fixture really would run the configured merge driver.
        git(dir,&["merge-tree","--write-tree",&left,&right]);assert!(marker.exists());
    }
}

#[test]
fn local_stash_and_worktree_inventory_preserve_all_registered_resources(){
    use gitdock_core::pb::{RefListQuery,RefListKind,WorktreeListQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::write(dir.join("file.txt"),b"base\n").unwrap();git(dir,&["add","--","file.txt"]);git(dir,&["commit","-qm","base"]);let base=oid(dir);
        std::fs::write(dir.join("file.txt"),b"index\n").unwrap();git(dir,&["add","--","file.txt"]);
        std::fs::write(dir.join("file.txt"),b"dirty\n").unwrap();std::fs::write(dir.join("untracked.txt"),b"loose\n").unwrap();
        git(dir,&["stash","push","--include-untracked","-qm","token=fixture-hidden-stash"]);
        let first=String::from_utf8(git(dir,&["rev-parse","refs/stash"])).unwrap().trim().to_owned();
        let first_index=String::from_utf8(git(dir,&["rev-parse","refs/stash^2"])).unwrap().trim().to_owned();
        let first_untracked=String::from_utf8(git(dir,&["rev-parse","refs/stash^3"])).unwrap().trim().to_owned();
        std::fs::write(dir.join("file.txt"),b"new worktree\n").unwrap();git(dir,&["stash","push","-qm","second fixture"]);
        let second=String::from_utf8(git(dir,&["rev-parse","refs/stash"])).unwrap().trim().to_owned();
        let other=TempDir::new().unwrap();let linked=other.path().join("linked 中文");let detached=other.path().join("detached");let pruned=other.path().join("gone");
        git(dir,&["worktree","add","-qb","linked",linked.to_str().unwrap(),&base]);
        git(dir,&["worktree","lock","--reason","token=fixture-private-lock",linked.to_str().unwrap()]);
        git(dir,&["worktree","add","-q","--detach",detached.to_str().unwrap(),&base]);
        git(dir,&["worktree","add","-qb","gone",pruned.to_str().unwrap(),&base]);
        // Simulate only a missing disposable worktree, not actual pruning.
        std::fs::remove_dir_all(&pruned).unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};
        let before=snapshot(dir);let linked_before=snapshot(&linked);let detached_before=snapshot(&detached);
        let Reply::RefList(stash)=c.call(Action::RefList(RefListQuery{tree_id:repo.tree_id.clone(),kind:RefListKind::RefListStash as i32})) else{panic!("stash list")};
        assert_eq!(stash.refs.len(),2);assert_eq!(stash.refs[0].oid,second);assert_eq!(stash.refs[0].stash_parents.len(),2);
        assert_eq!(stash.refs[1].oid,first);assert_eq!(stash.refs[1].stash_parents,vec![base.clone(),first_index,first_untracked]);
        assert!(stash.refs[1].reflog_message.contains("隐藏"));let bytes=stash.encode_to_vec();
        assert!(!bytes.windows(b"fixture-hidden-stash".len()).any(|x|x==b"fixture-hidden-stash"));
        let Reply::WorktreeList(list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:repo.tree_id.clone(),..Default::default()})) else{panic!("worktree list")};
        assert_eq!(list.total,4);assert_eq!(list.entries.len(),4);assert!(!list.truncated);
        assert!(list.entries.iter().filter(|x|x.current_path).count()<=1);
        #[cfg(unix)]assert!(list.entries.iter().any(|x|x.current_path&&x.branch=="refs/heads/main"));
        let linked_entry=list.entries.iter().find(|x|x.branch=="refs/heads/linked").unwrap();
        assert_eq!(linked_entry.head_oid,base);assert!(linked_entry.locked);assert!(linked_entry.lock_reason.contains("隐藏"));
        assert!(list.entries.iter().any(|x|x.detached&&x.head_oid==base&&x.branch.is_empty()));
        assert!(list.entries.iter().any(|x|x.branch=="refs/heads/gone"&&x.prunable));
        let bytes=list.encode_to_vec();assert!(!bytes.windows(b"fixture-private-lock".len()).any(|x|x==b"fixture-private-lock"));
        assert_eq!(snapshot(dir),before);assert_eq!(snapshot(&linked),linked_before);assert_eq!(snapshot(&detached),detached_before);assert!(!pruned.exists());
        let unborn=workspace_fixture(format);let Reply::Repository(other)=c.open(unborn.path(),true) else{panic!("open unborn")};
        let Reply::RefList(empty)=c.call(Action::RefList(RefListQuery{tree_id:other.tree_id.clone(),kind:RefListKind::RefListStash as i32})) else{panic!("empty stash")};assert!(empty.refs.is_empty());
        let Reply::WorktreeList(unborn_list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:other.tree_id,..Default::default()})) else{panic!("unborn list")};
        assert_eq!(unborn_list.entries.len(),1);assert!(unborn_list.entries[0].unborn);assert!(unborn_list.entries[0].head_oid.is_empty());
        let bare=TempDir::new().unwrap();git(bare.path(),&["init","-q","--bare","--template=",&format!("--object-format={format}")]);
        let Reply::Repository(bare_repo)=c.open(bare.path(),true) else{panic!("open bare")};
        let Reply::WorktreeList(bare_list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:bare_repo.tree_id,..Default::default()})) else{panic!("bare list")};
        assert_eq!(bare_list.entries.len(),1);assert!(bare_list.entries[0].bare);assert!(bare_list.entries[0].head_oid.is_empty());
        c.close_cleanly();
    }
}

#[test]
fn committed_gitlinks_and_file_history_use_literal_pinned_objects_not_submodule_configuration(){
    use gitdock_core::pb::{SubmoduleListQuery,FileHistoryQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let old="- old [fixture].txt";let name="- 中文 [fixture].txt";
        std::fs::write(dir.join(old),b"long original one\nlong original two\nlong original three\nlong original four\n").unwrap();
        std::fs::write(dir.join("binary.bin"),b"x\0y").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","first file"]);let first=oid(dir);
        git(dir,&["mv","--",old,name]);std::fs::write(dir.join(name),b"long original one\nreplacement two\nlong original three\nlong original four\n").unwrap();
        std::fs::write(dir.join(".gitmodules"),b"[submodule \"fixture\"]\n    path = modules/child\n    url = https://fixture-secret@example.invalid/child\n").unwrap();
        git(dir,&["add","--",name,".gitmodules"]);git(dir,&["update-index","--add","--cacheinfo",&format!("160000,{first},modules/child")]);
        git(dir,&["commit","-qm","rename file and record gitlink"]);let head=oid(dir);
        std::fs::write(dir.join(name),b"uncommitted source only\n").unwrap();git(dir,&["add","--",name]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let query=|key:&[u8],oid:&str|Action::FileHistory(FileHistoryQuery{tree_id:repo.tree_id.clone(),oid:oid.into(),path_key:key.to_vec()});
        let Reply::SubmoduleList(links)=c.call(Action::SubmoduleList(SubmoduleListQuery{tree_id:repo.tree_id.clone(),oid:head.clone()})) else{panic!("gitlinks")};
        assert_eq!(links.total,1);assert_eq!(links.entries[0].path_key,b"modules/child");assert_eq!(links.entries[0].recorded_oid,first);
        let bytes=links.encode_to_vec();assert!(!bytes.windows(b"fixture-secret".len()).any(|x|x==b"fixture-secret"));
        assert!(matches!(c.call(Action::SubmoduleList(SubmoduleListQuery{tree_id:repo.tree_id.clone(),oid:first.clone()})),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        let Reply::FileHistory(history)=c.call(query(name.as_bytes(),&head)) else{panic!("file history")};
        assert_eq!(history.revisions.iter().map(|r|r.oid.clone()).collect::<Vec<_>>(),vec![head.clone(),first.clone()]);assert!(!history.truncated);
        let Reply::FileHistory(binary)=c.call(query(b"binary.bin",&head)) else{panic!("binary history")};assert_eq!(binary.revisions.len(),1);
        assert_eq!(binary.revisions[0].oid,first);
        for invalid in [b"../outside".as_slice(),b"modules/child",b"modules",b"missing"]{assert!(matches!(c.call(query(invalid,&head)),Reply::Failure(_)));}
        assert!(matches!(c.call(query(name.as_bytes(),"HEAD")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert_eq!(snapshot(dir),before);
        git(dir,&["commit","-qm","new live tip"]);let before=snapshot(dir);
        let Reply::FileHistory(still_pinned)=c.call(query(name.as_bytes(),&head)) else{panic!("pinned file history")};
        assert_eq!(still_pinned.revisions.iter().map(|r|r.oid.clone()).collect::<Vec<_>>(),vec![head,first]);
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn file_history_limit_is_explicit_on_long_single_path(){
    use gitdock_core::pb::FileHistoryQuery;
    let d=workspace_fixture("sha1");let dir=d.path();
    std::fs::write(dir.join("path.txt"),b"version 0").unwrap();git(dir,&["add","--","path.txt"]);git(dir,&["commit","-qm","initial"]);
    for i in 1..105{std::fs::write(dir.join("path.txt"),format!("version {i}")).unwrap();git(dir,&["commit","-qam",&format!("update {i}")]);}
    let head=oid(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
    let Reply::FileHistory(history)=c.call(Action::FileHistory(FileHistoryQuery{tree_id:repo.tree_id,oid:head.clone(),path_key:b"path.txt".to_vec()})) else{panic!("file history")};
    assert_eq!(history.revisions.len(),100);assert!(history.truncated);assert_eq!(history.revisions[0].oid,head);assert_eq!(snapshot(dir),before);c.close_cleanly();
}

#[test]
fn merge_conflict_context_reads_actual_three_committed_sides_with_paging_and_metadata_only(){
    use gitdock_core::pb::{MergeConflictQuery,MergeConflictSideState as Side,MergePreviewQuery,MergePreviewStatus as Status};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        let tail=(2..=105).map(|n|format!("stable line {n}\n")).collect::<String>();
        std::fs::write(dir.join("text.txt"),format!("base line\n{tail}")).unwrap();
        std::fs::write(dir.join("deleted.txt"),b"base deletion\n").unwrap();std::fs::write(dir.join("binary.bin"),b"base\0binary").unwrap();
        let long=vec![b'a';128*1024+1];std::fs::write(dir.join("large.txt"),&long).unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","base"]);let base=oid(dir);
        git(dir,&["switch","-qc","left"]);std::fs::write(dir.join("text.txt"),format!("left line\n{tail}")).unwrap();
        git(dir,&["rm","--","deleted.txt"]);std::fs::write(dir.join("binary.bin"),b"left\0binary").unwrap();
        std::fs::write(dir.join("added.txt"),b"token=fixture-conflict-private\n").unwrap();
        let mut left_large=long.clone();left_large[0]=b'l';std::fs::write(dir.join("large.txt"),&left_large).unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","left"]);let left=oid(dir);
        git(dir,&["switch","-qc","right",&base]);std::fs::write(dir.join("text.txt"),format!("right line\n{tail}")).unwrap();
        std::fs::write(dir.join("deleted.txt"),b"right changed\n").unwrap();std::fs::write(dir.join("binary.bin"),b"right\0binary").unwrap();
        std::fs::write(dir.join("added.txt"),b"right added\n").unwrap();let mut right_large=long;right_large[0]=b'r';std::fs::write(dir.join("large.txt"),&right_large).unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","right"]);let right=oid(dir);
        std::fs::write(dir.join("text.txt"),b"dirty local fixture\n").unwrap();git(dir,&["add","--","text.txt"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let Reply::MergePreview(preview)=c.call(Action::MergePreview(MergePreviewQuery{tree_id:repo.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),..Default::default()})) else{panic!("merge preview")};
        assert_eq!(preview.status,Status::MergePreviewConflict as i32);assert_eq!(preview.total,5);
        let query=|key:&[u8],offset:u32,base:&str|Action::MergeConflict(MergeConflictQuery{tree_id:repo.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),base_oid:base.into(),path_key:key.to_vec(),offset,..Default::default()});
        let Reply::MergeConflict(first)=c.call(query(b"text.txt",0,&base)) else{panic!("three side")};
        assert_eq!(first.sides.len(),3);assert_eq!(first.sides.iter().map(|s|s.commit_oid.clone()).collect::<Vec<_>>(),vec![base.clone(),left.clone(),right.clone()]);
        assert!(first.sides.iter().all(|s|s.state==Side::ConflictSideText as i32&&s.lines.len()==80&&s.total_lines==105));
        assert_eq!(first.sides.iter().map(|s|s.lines[0].text.as_str()).collect::<Vec<_>>(),vec!["base line","left line","right line"]);assert!(first.has_more);
        let Reply::MergeConflict(next)=c.call(query(b"text.txt",80,&base)) else{panic!("next page")};
        assert!(!next.has_more);assert!(next.sides.iter().all(|s|s.lines.len()==25&&s.lines[0].line==81));
        let Reply::MergeConflict(deleted)=c.call(query(b"deleted.txt",0,&base)) else{panic!("deleted")};
        assert_eq!(deleted.sides[1].state,Side::ConflictSideMissing as i32);assert_eq!(deleted.sides[2].lines[0].text,"right changed");
        let Reply::MergeConflict(added)=c.call(query(b"added.txt",0,&base)) else{panic!("added")};
        assert_eq!(added.sides[0].state,Side::ConflictSideMissing as i32);assert!(added.sides[1].lines[0].masked);
        assert!(!added.encode_to_vec().windows(b"fixture-conflict-private".len()).any(|x|x==b"fixture-conflict-private"));
        for path in [b"binary.bin".as_slice(),b"large.txt"]{
            let Reply::MergeConflict(metadata)=c.call(query(path,0,&base)) else{panic!("metadata")};
            assert!(metadata.sides.iter().all(|s|s.state==Side::ConflictSideMetadataOnly as i32&&s.lines.is_empty()&&s.byte_length>0));
        }
        assert!(matches!(c.call(query(b"not-conflict.txt",0,&base)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(query(b"text.txt",0,&left)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(query(b"text.txt",1,&base)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(query(b"text.txt",160,&base)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(Action::History(History{tree_id:repo.tree_id.clone(),scope:String::new(),offset:0,limit:1,index_id:0})),Reply::History(_)));
        assert!(matches!(c.call(query(b"text.txt",0,&base)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn history_detail_and_stale_context_preserve_repo() {
    let d = fixture();
    let dir = d.path();
    let file = dir.join("中文 - space.txt");
    std::fs::write(&file, "a\n").unwrap();
    git(dir, &["add", "--", "."]);git(dir, &["commit", "-qm", "first"]);
    let first=oid(dir);
    std::fs::write(&file, "a\nb\n").unwrap();
    git(dir, &["commit", "-qam", "second"]);
    let second=oid(dir);
    std::fs::write(&file, "a\nb\nnot staged\n").unwrap();
    let before_index=std::fs::read(dir.join(".git/index")).unwrap();
    let before_status=git(dir,&["status","--porcelain=v1","-z"]);
    let before_refs=git(dir,&["show-ref"]);
    let mut c=Client::new();
    c.hello();
    assert!(matches!(c.open(dir,false),Reply::Failure(f) if f.code == ErrorCode::TrustRequired as i32));
    let Reply::Repository(repo)=c.open(dir,true) else { panic!("open failed") };
    assert_eq!(repo.head_oid,second);
    let query=|offset| Action::History(History { tree_id:repo.tree_id.clone(),scope:String::new(),offset,limit:1,index_id:0 });
    let Reply::History(a)=c.call(query(0)) else {panic!("history failed")};
    assert_eq!(a.revisions[0].oid,second);assert!(a.has_more);
    let Reply::History(b)=c.call(query(a.next_offset)) else {panic!("second batch failed")};
    assert_eq!(b.revisions[0].oid,first);assert!(!b.has_more);
    let detail=|oid:&str,base:&str| Action::Detail(Detail {tree_id:repo.tree_id.clone(),oid:oid.into(),base_oid:base.into()});
    let Reply::Detail(forward)=c.call(detail(&second,&first)) else {panic!("detail failed")};
    assert!(forward.stats_available);assert_eq!(forward.files[0].added,1);assert_eq!(forward.files[0].deleted,0);
    assert_eq!(forward.files[0].path_key,"中文 - space.txt".as_bytes());
    let Reply::Detail(reverse)=c.call(detail(&first,&second)) else {panic!("reverse failed")};
    assert_eq!(reverse.files[0].deleted,1);assert_eq!(reverse.files[0].added,0);
    let Reply::Detail(root)=c.call(detail(&first,"")) else {panic!("root failed")};
    assert!(root.base_oid.is_empty());assert_eq!(root.files[0].added,1);
    assert!(matches!(c.call(detail("--all","")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
    let new_repo=fixture();assert!(matches!(c.open(new_repo.path(),true),Reply::Repository(_)));
    assert!(matches!(c.call(query(0)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
    assert_eq!(before_index,std::fs::read(dir.join(".git/index")).unwrap());
    assert_eq!(before_status,git(dir,&["status","--porcelain=v1","-z"]));
    assert_eq!(before_refs,git(dir,&["show-ref"]));
    assert_eq!(second,oid(dir));assert_eq!(std::fs::read_to_string(file).unwrap(),"a\nb\nnot staged\n");
}

#[test]
fn ordinary_unborn_guide_inputs_and_external_first_commit_orphan_both_formats(){
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::write(dir.join("README.md"),b"actual documentation\n").unwrap();
        std::fs::write(dir.join("application.yml"),b"number: 17\n").unwrap();
        std::fs::write(dir.join("local.properties"),b"untracked fixture\n").unwrap();
        git(dir,&["add","--","README.md","application.yml"]);
        let before=snapshot(dir);let mut c=Client::new();c.hello();
        let Reply::Repository(unborn)=c.open(dir,true)else{panic!("ordinary unborn Open")};
        assert!(!unborn.bare&&!unborn.shallow&&!unborn.branches_truncated&&unborn.sequence.is_empty());
        assert_eq!(unborn.head_ref,"refs/heads/main");assert!(unborn.head_oid.is_empty()&&unborn.branches.is_empty());assert_eq!(unborn.git_dir,unborn.common_dir);assert_eq!(unborn.object_format,format);
        let history=|tree:&str,scope:&str|Action::History(History{tree_id:tree.into(),scope:scope.into(),offset:0,limit:30,index_id:0});
        let staged=|tree:&str|Action::Staged(StagedQuery{tree_id:tree.into()});
        let Reply::History(h)=c.call(history(&unborn.tree_id,""))else{panic!("actual unborn history")};assert!(h.revisions.is_empty()&&!h.has_more);assert_eq!(h.next_offset,0);assert_eq!(h.tree_id,unborn.tree_id);
        let Reply::Staged(v)=c.call(staged(&unborn.tree_id))else{panic!("actual unborn staged")};
        assert!(v.head_oid.is_empty()&&v.snapshot_id.len()==64);assert_eq!(v.files.len(),2);assert!(v.files.iter().any(|f|f.path_key==b"README.md")&&v.files.iter().any(|f|f.path_key==b"application.yml"));assert_unchanged(&before,dir);
        // External fixture first commit, old selected staged scope must
        // reject rather than present another unborn proof.
        git(dir,&["commit","-qm","external first"]);let tip=oid(dir);let external=snapshot(dir);
        assert!(matches!(c.call(staged(&unborn.tree_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Repository(born)=c.open(dir,true)else{panic!("fresh actual born Open")};assert_eq!(born.head_oid,tip);
        let Reply::History(h)=c.call(history(&born.tree_id,""))else{panic!("actual born history")};assert_eq!(h.revisions.len(),1);assert_eq!(h.revisions[0].oid,tip);assert_unchanged(&external,dir);
        // HEAD may instead be unborn while another local branch already
        // retains history. Actual Open exposes the distinction explicitly.
        git(dir,&["switch","--orphan","fresh"]);let orphan_source=snapshot(dir);
        let Reply::Repository(orphan)=c.open(dir,true)else{panic!("actual orphan Open")};
        assert!(orphan.head_oid.is_empty()&&!orphan.branches.is_empty());assert_eq!(orphan.head_ref,"refs/heads/fresh");assert!(orphan.branches.iter().any(|b|b.name=="refs/heads/main"&&b.oid==tip));
        let Reply::History(current)=c.call(history(&orphan.tree_id,""))else{panic!("orphan HEAD history")};assert!(current.revisions.is_empty()&&!current.has_more);
        let Reply::History(all)=c.call(history(&orphan.tree_id,"*"))else{panic!("actual other branch history")};assert_eq!(all.revisions.len(),1);assert_eq!(all.revisions[0].oid,tip);assert_unchanged(&orphan_source,dir);c.close_cleanly();
    }
}

#[test]
fn unborn_and_large_blob_degrade() {
    let d=fixture();let dir=d.path();let mut c=Client::new();c.hello();
    let Reply::Repository(empty)=c.open(dir,true) else {panic!("open unborn failed")};
    assert!(empty.head_oid.is_empty());
    let Reply::History(empty_page)=c.call(Action::History(History{tree_id:empty.tree_id,scope:String::new(),offset:0,limit:30,index_id:0})) else {panic!("unborn history failed")};
    assert!(empty_page.revisions.is_empty());
    std::fs::write(dir.join("large.bin"),vec![0u8;5*1024*1024]).unwrap();
    git(dir,&["add","--","."]);git(dir,&["commit","-qm","large"]);
    let Reply::Repository(repo)=c.open(dir,true) else {panic!("open failed")};
    let Reply::Detail(detail)=c.call(Action::Detail(Detail{tree_id:repo.tree_id,oid:repo.head_oid,base_oid:String::new()})) else {panic!("large detail failed")};
    assert!(!detail.stats_available);assert_eq!(detail.files[0].path_key,b"large.bin");
}
#[test]
fn protocol_version_and_frame_limit() {
    let mut c=Client::new();
    assert!(matches!(c.call(Action::Hello(Hello{major:99,git_executable:String::new()})),Reply::Failure(f) if f.code==ErrorCode::Incompatible as i32));
    c.child.stdin.as_mut().unwrap().write_all(&(1024u32*1024+1).to_be_bytes()).unwrap();
    c.child.stdin.take();
    assert!(c.child.wait().unwrap().success());
}
#[cfg(unix)]
#[test]
fn cancellation_receipt_and_output_limit() {
    use std::os::unix::fs::PermissionsExt;
    let d=TempDir::new().unwrap();let fake=d.path().join("fake-git");
    std::fs::write(&fake,"#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&fake,std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut c=Client::new();
    let id=c.send(Action::Hello(Hello{major:1,git_executable:fake.to_str().unwrap().into()}));
    c.send(Action::Cancel(Cancel{target_request_id:id}));
    let replies=[c.receive(),c.receive()];
    assert!(replies.iter().any(|r| matches!(&r.result,Some(Reply::Cancel(a)) if a.accepted)));
    assert!(replies.iter().any(|r| matches!(&r.result,Some(Reply::Failure(f)) if f.code==ErrorCode::Canceled as i32)));
    std::fs::write(&fake,"#!/bin/sh\nexec yes flood\n").unwrap();
    assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:fake.to_str().unwrap().into()})),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
}

fn snapshot(root: &Path) -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(root: &Path, dir: &Path, files: &mut std::collections::BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for item in std::fs::read_dir(dir).unwrap() {
            let item=item.unwrap();
            let path=item.path();
            let key=path.strip_prefix(root).unwrap().to_path_buf();
            if item.file_type().unwrap().is_dir() {
                files.insert(key,None);
                walk(root,&path,files);
            } else {
                files.insert(key,Some(std::fs::read(path).unwrap()));
            }
        }
    }
    let mut files=std::collections::BTreeMap::new();
    walk(root,root,&mut files);
    files
}
fn assert_unchanged(before: &std::collections::BTreeMap<PathBuf, Option<Vec<u8>>>, root: &Path) {
    let after=snapshot(root);
    let changed: std::collections::BTreeSet<_>=before.keys().chain(after.keys())
        .filter(|p| before.get(*p)!=after.get(*p)).collect();
    assert!(changed.is_empty(),"repository paths changed: {changed:?}");
}
#[test]
fn private_index_linear_sha1_sha256_and_invalidation() {
    for format in ["sha1","sha256"] {
        let d=TempDir::new().unwrap();let dir=d.path();
        git(dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
        git(dir,&["config","user.name","Fixture"]);git(dir,&["config","user.email","fixture@example.invalid"]);
        for i in 0..12 {
            git(dir,&["commit","--allow-empty","-qm",&format!("commit {i}")]);
        }
        std::fs::write(dir.join("dirty.txt"),"untracked").unwrap();
        let before=snapshot(dir);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("open failed")};
        let query=|scope:&str,offset:u32,limit:u32,index_id:u64| Action::History(History{
            tree_id:repo.tree_id.clone(),scope:scope.into(),offset,limit,index_id});
        let build=|| Action::PrepareHistoryIndex(PrepareHistoryIndex{tree_id:repo.tree_id.clone(),scope:String::new()});
        let direct=match c.call(query("",0,12,0)) {Reply::History(h)=>h, r=>panic!("direct history failed: {r:?}")};
        let info=match c.call(build()) {Reply::HistoryIndex(i)=>i,r=>panic!("private index failed: {r:?}")};
        assert_eq!(info.index_id,c.id);
        assert_eq!(info.commit_count,12);
        assert!(info.cache_bytes>0 && info.cache_bytes<=128*1024*1024);
        let Reply::History(first)=c.call(query("",0,5,info.index_id)) else {panic!("indexed page 1")};
        let Reply::History(second)=c.call(query("",5,7,info.index_id)) else {panic!("indexed page 2")};
        assert_eq!(first.index_id,info.index_id);assert_eq!(second.index_id,info.index_id);
        for page in [&direct,&first,&second] {
            let t=page.timing.as_ref().expect("history phase timing");
            let sum=t.context_before_us+t.index_verify_before_us+t.lease_begin_us+t.git_query_us+
                t.index_verify_after_us+t.context_after_us+t.lease_finish_us+t.decode_us;
            assert!(t.total_us>=sum);
        }
        assert_eq!(first.revisions.into_iter().chain(second.revisions).collect::<Vec<_>>(),direct.revisions);
        assert!(matches!(c.call(query("*",0,5,info.index_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,dir);
        // Changing local config invalidates the private graph even with identical refs.
        git(dir,&["config","core.commitGraph","false"]);
        assert!(matches!(c.call(query("",0,5,info.index_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.open(dir,true),Reply::Repository(_)));
        assert!(matches!(c.call(query("",0,5,info.index_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        // Alternate and include semantics are deliberately excluded.
        git(dir,&["config","include.path","missing.inc"]);
        assert!(matches!(c.call(build()),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        let rejected=snapshot(dir);
        assert!(matches!(c.call(query("",0,5,0)),Reply::History(_)));
        assert_unchanged(&rejected,dir);
        c.child.stdin.take();
        assert!(c.child.wait().unwrap().success());
    }
}
#[test]
fn private_index_merge_scope_and_cancel() {
    let d=fixture();let dir=d.path();
    git(dir,&["commit","--allow-empty","-qm","root"]);
    git(dir,&["checkout","-qb","topic"]);
    git(dir,&["commit","--allow-empty","-qm","topic"]);
    git(dir,&["checkout","-q","main"]);
    git(dir,&["commit","--allow-empty","-qm","main"]);
    git(dir,&["merge","--no-ff","-qm","merge","topic"]);
    let before=snapshot(dir);
    let temp=TempDir::new().unwrap();
    let mut c=Client::in_temp(temp.path());c.hello();
    let Reply::Repository(repo)=c.open(dir,true) else {panic!("open failed")};
    let build=|| Action::PrepareHistoryIndex(PrepareHistoryIndex{tree_id:repo.tree_id.clone(),scope:"*".into()});
    let query=|offset:u32,limit:u32,index_id:u64| Action::History(History{
        tree_id:repo.tree_id.clone(),scope:"*".into(),offset,limit,index_id});
    let Reply::History(direct)=c.call(query(0,4,0)) else {panic!("direct merge history")};
    // Cancellation either wins or the build already finished; an accepted cancel must not publish.
    let target=c.send(build());c.send(Action::Cancel(Cancel{target_request_id:target}));
    let replies=[c.receive(),c.receive()];
    let accepted=replies.iter().any(|r| matches!(&r.result,Some(Reply::Cancel(a)) if a.accepted));
    if accepted {
        assert!(replies.iter().any(|r|matches!(&r.result,Some(Reply::Failure(f)) if f.code==ErrorCode::Canceled as i32)));
        assert!(matches!(c.call(query(0,2,target)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(),0);
    }
    let info=match c.call(build()) {Reply::HistoryIndex(i)=>i,r=>panic!("merge index failed: {r:?}")};
    assert_eq!(info.commit_count,4);
    let Reply::History(a)=c.call(query(0,2,info.index_id)) else {panic!("page one")};
    let Reply::History(b)=c.call(query(2,2,info.index_id)) else {panic!("page two")};
    let Reply::History(all)=c.call(query(0,4,info.index_id)) else {panic!("all history")};
    let actual=a.revisions.into_iter().chain(b.revisions).collect::<Vec<_>>();
    assert_eq!(actual,all.revisions);
    let keyed=|v: Vec<gitdock_core::pb::Revision>| v.into_iter().map(|r|(r.oid.clone(),r)).collect::<std::collections::BTreeMap<_,_>>();
    assert_eq!(keyed(actual),keyed(direct.revisions));
    assert_eq!(all.revisions[0].parents.len(),2);
    assert_unchanged(&before,dir);
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(),1);
    c.close_cleanly();
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(),0);
}

#[test]
fn private_index_rejects_alternate_and_shallow_storage() {
    let d=fixture();let dir=d.path();
    git(dir,&["commit","--allow-empty","-qm","root"]);
    git(dir,&["commit","--allow-empty","-qm","tip"]);
    let mut c=Client::new();c.hello();
    let Reply::Repository(repo)=c.open(dir,true) else {panic!("open failed")};
    let build=|| Action::PrepareHistoryIndex(PrepareHistoryIndex{tree_id:repo.tree_id.clone(),scope:String::new()});
    let alternate=dir.join(".git/objects/info/alternates");
    std::fs::write(&alternate,b"").unwrap();
    let before=snapshot(dir);
    assert!(matches!(c.call(build()),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    assert_unchanged(&before,dir);
    std::fs::remove_file(alternate).unwrap();
    std::fs::write(dir.join(".git/shallow"),format!("{}\n",oid(dir))).unwrap();
    let Reply::Repository(shallow)=c.open(dir,true) else {panic!("shallow open failed")};
    assert!(shallow.shallow);
    let before=snapshot(dir);
    assert!(matches!(c.call(build()),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    assert_unchanged(&before,dir);
}


// Fault injection is confined to disposable Unix fixtures. The trusted test
// executable forwards normal read-only Git calls, then stalls only after a
// private index directory has actually been created.
#[cfg(unix)]
#[test]
fn cancel_and_eof_during_private_index_remove_partial_cache() {
    use std::{os::unix::fs::PermissionsExt, time::{Duration, Instant}};
    let d=fixture();
    git(d.path(), &["commit","--allow-empty","-qm","root"]);
    let before=snapshot(d.path());
    let wrapper=TempDir::new().unwrap();
    let fake=wrapper.path().join("fixture-git");
    std::fs::write(&fake, r#"#!/bin/sh
case "$PWD" in
    */gitdock-private-index-*) : > "$PWD/started"; exec sleep 60 ;;
esac
exec "$DOCK_TEST_REAL_GIT" "$@"
"#).unwrap();
    std::fs::set_permissions(&fake,std::fs::Permissions::from_mode(0o700)).unwrap();
    for eof in [false,true] {
        let temp=TempDir::new().unwrap();
        let mut c=Client::in_temp(temp.path());
        assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:fake.to_str().unwrap().into()})),Reply::Hello(_)));
        let Reply::Repository(repo)=c.open(d.path(),true) else {panic!("open failed")};
        let target=c.send(Action::PrepareHistoryIndex(PrepareHistoryIndex{tree_id:repo.tree_id,scope:String::new()}));
        let began=Instant::now();
        loop {
            if std::fs::read_dir(temp.path()).unwrap().flatten().any(|e|e.path().join("started").is_file()) {break;}
            assert!(began.elapsed()<Duration::from_secs(20),"index never reached fault injection");
            std::thread::sleep(Duration::from_millis(10));
        }
        if !eof {
            c.send(Action::Cancel(Cancel{target_request_id:target}));
            let replies=[c.receive(),c.receive()];
            assert!(replies.iter().any(|r|matches!(&r.result,Some(Reply::Cancel(a)) if a.accepted)));
            assert!(replies.iter().any(|r|matches!(&r.result,Some(Reply::Failure(f)) if f.code==ErrorCode::Canceled as i32)));
            assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(),0);
        }
        c.close_cleanly();
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(),0);
        assert_unchanged(&before,d.path());
    }
}

// Actual core process crash after a successful index build and one indexed
// page. Age only the disposable lease, then make a new explicit build.
#[test]
fn expired_idle_cache_recovered_after_real_core_crash() {
    use std::time::{Duration, SystemTime};
    let d=fixture();
    git(d.path(), &["commit","--allow-empty","-qm","root"]);
    let before=snapshot(d.path());
    let temp=TempDir::new().unwrap();
    let mut c=Client::in_temp(temp.path()); c.hello();
    let Reply::Repository(repo)=c.open(d.path(),true) else {panic!("open failed")};
    let build=|tree_id:String| Action::PrepareHistoryIndex(PrepareHistoryIndex{tree_id,scope:String::new()});
    let Reply::HistoryIndex(index)=c.call(build(repo.tree_id.clone())) else {panic!("build failed")};
    assert!(matches!(c.call(Action::History(History{tree_id:repo.tree_id, scope:String::new(),
        offset:0,limit:1,index_id:index.index_id})),Reply::History(_)));
    let cache=std::fs::read_dir(temp.path()).unwrap().next().unwrap().unwrap().path();
    let lease=cache.join(".gitdock-cache-lease-v2");
    // Continuous paging stays BUSY. The real core must become idle through
    // its quiet-period worker. Do not read the still-locked lease through a
    // second handle (Windows mandatory locks); check only after termination.
    std::thread::sleep(Duration::from_secs(2));
    assert!(c.child.try_wait().unwrap().is_none(),"core exited before crash fixture");
    c.child.kill().unwrap(); c.child.wait().unwrap();
    assert_eq!(std::fs::read(&lease).unwrap()[0],b'I',"expected certified idle lease");
    let file=std::fs::OpenOptions::new().write(true).open(&lease).unwrap();
    file.set_times(std::fs::FileTimes::new().set_modified(SystemTime::now()-Duration::from_secs(25*3600))).unwrap();
    drop(file);
    let mut next=Client::in_temp(temp.path()); next.hello();
    let Reply::Repository(repo)=next.open(d.path(),true) else {panic!("reopen failed")};
    assert!(matches!(next.call(build(repo.tree_id)),Reply::HistoryIndex(_)));
    assert!(!cache.exists(),"expired idle cache remains after explicit index request");
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(),1);
    next.close_cleanly();
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(),0);
    assert_unchanged(&before,d.path());
}

#[test]
fn staged_summary_unborn_sha1_sha256_and_stale_head_are_read_only() {
    for format in ["sha1","sha256"] {
        let d=TempDir::new().unwrap();
        let dir=d.path();
        git(dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
        git(dir,&["config","user.name","Fixture"]);
        git(dir,&["config","user.email","fixture@example.invalid"]);
        git(dir,&["config","commit.gpgsign","false"]);
        git(dir,&["config","core.autocrlf","false"]);
        let path="中文 - space.txt";
        std::fs::write(dir.join(path),b"staged\r\n").unwrap();
        git(dir,&["add","--",path]);
        // Different worktree bytes and an untracked file must not be presented
        // as part of index-vs-HEAD. A configured worktree clean filter must
        // never execute for this purely cached raw query.
        std::fs::write(dir.join(path),b"dirty worktree without LF").unwrap();
        std::fs::write(dir.join("untracked.txt"),b"not staged").unwrap();
        std::fs::write(dir.join("intent.txt"),b"intent only").unwrap();
        git(dir,&["add","-N","--","intent.txt"]);
        std::fs::write(dir.join(".gitattributes"),b"*.txt filter=forbidden\n").unwrap();
        git(dir,&["config","filter.forbidden.clean","echo unexpected > forbidden-filter-ran"]);
        git(dir,&["config","filter.forbidden.required","true"]);
        let before=snapshot(dir);
        let mut c=Client::new(); c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("unborn open")};
        let query=||Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()});
        let Reply::Staged(first)=c.call(query()) else {panic!("staged list failed")};
        let len=if format=="sha1"{40}else{64};
        assert!(first.head_oid.is_empty());
        assert_eq!(first.files.len(),1);
        assert_eq!(first.files[0].path_key,path.as_bytes());
        assert_eq!(first.files[0].kind,StagedChangeKind::StagedAdded as i32);
        assert_eq!(first.files[0].old_mode,0); assert_eq!(first.files[0].new_mode,0o100644);
        assert_eq!(first.files[0].new_oid.len(),len);
        assert_eq!(first.snapshot_id.len(),64);
        let Reply::Staged(repeated)=c.call(query()) else {panic!("repeat staged list failed")};
        assert_eq!(first,repeated);
        assert!(!dir.join("forbidden-filter-ran").exists());
        assert_unchanged(&before,dir);
        let lock=dir.join(".git/index.lock");
        std::fs::write(&lock,b"external fixture lock").unwrap();
        let locked=snapshot(dir);
        assert!(matches!(c.call(query()),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        assert_unchanged(&locked,dir);
        std::fs::remove_file(lock).unwrap();
        assert_unchanged(&before,dir);
        // Fixture write commands can perform their own worktree stat/filter
        // checks, so remove the test filter before any such operation.
        git(dir,&["config","--unset","filter.forbidden.clean"]);
        git(dir,&["config","--unset","filter.forbidden.required"]);
        // Commit the staged layer, not the dirty worktree.
        git(dir,&["commit","-qm","first"]);
        assert!(matches!(c.call(query()),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Repository(now)=c.open(dir,true) else {panic!("born open")};
        let Reply::Staged(empty)=c.call(Action::Staged(StagedQuery{tree_id:now.tree_id.clone()})) else {panic!("born list")};
        assert!(empty.files.is_empty());
        assert_eq!(empty.head_oid,now.head_oid);
        assert!(!dir.join("forbidden-filter-ran").exists());
        // New staged binary is independent of worktree filter *.txt.
        std::fs::write(dir.join("staged.bin"),b"binary\0").unwrap();
        git(dir,&["add","--","staged.bin"]);
        // Remove original tracked file from index without changing dirty worktree.
        git(dir,&["rm","--cached","--",path]);
        let before=snapshot(dir);
        let Reply::Staged(changed)=c.call(Action::Staged(StagedQuery{tree_id:now.tree_id})) else {panic!("changed index list")};
        assert_ne!(changed.snapshot_id,empty.snapshot_id);
        assert_eq!(changed.files.len(),2);
        assert!(changed.files.iter().any(|f| f.path_key==b"staged.bin" && f.kind==StagedChangeKind::StagedAdded as i32));
        assert!(changed.files.iter().any(|f| f.path_key==path.as_bytes() && f.kind==StagedChangeKind::StagedDeleted as i32));
        assert_unchanged(&before,dir);
        assert!(!dir.join("forbidden-filter-ran").exists());
    }
}
#[test]
fn staged_summary_is_bounded_and_rejects_other_tree() {
    let d=fixture(); let dir=d.path();
    for i in 0..1001 {std::fs::write(dir.join(format!("f{i:04}")),b"x").unwrap();}
    git(dir,&["add","--","."]);
    let before=snapshot(dir);
    let mut c=Client::new(); c.hello();
    let Reply::Repository(repo)=c.open(dir,true) else {panic!("open large fixture")};
    assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:"unrelated".into()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
    assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id})),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
    assert_unchanged(&before,dir);
}

#[test]
fn staged_summary_never_freshens_source_split_index() {
    use std::time::{Duration,SystemTime};
    for format in ["sha1","sha256"] {
        let d=TempDir::new().unwrap();let dir=d.path();
        git(dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
        git(dir,&["config","user.name","Fixture"]);git(dir,&["config","user.email","fixture@example.invalid"]);
        git(dir,&["config","core.autocrlf","false"]);git(dir,&["config","commit.gpgsign","false"]);
        std::fs::write(dir.join("file"),b"base\n").unwrap();
        git(dir,&["add","file"]);git(dir,&["commit","-qm","base"]);
        std::fs::write(dir.join("file"),b"staged\n").unwrap();git(dir,&["add","file"]);
        git(dir,&["update-index","--split-index"]);
        let mut shared=Vec::new();
        for entry in std::fs::read_dir(dir.join(".git")).unwrap() {
            let path=entry.unwrap().path();
            if path.file_name().unwrap().to_string_lossy().starts_with("sharedindex.") {
                let f=std::fs::OpenOptions::new().write(true).open(&path).unwrap();
                f.set_times(std::fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH+Duration::from_secs(1_600_000_000))).unwrap();
                shared.push((path.clone(),std::fs::metadata(&path).unwrap().modified().unwrap()));
            }
        }
        assert!(!shared.is_empty());
        let before=snapshot(dir);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("split open")};
        assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        for (p,modified) in shared {
            assert_eq!(std::fs::metadata(p).unwrap().modified().unwrap(),modified,"source shared index was freshened");
        }
        assert_unchanged(&before,dir);
    }
}

#[test]
fn commit_detail_isolated_from_split_index_and_worktree_attributes() {
    use std::time::{Duration,SystemTime};
    for format in ["sha1","sha256"] {
        let d=TempDir::new().unwrap();let dir=d.path();
        git(dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
        git(dir,&["config","user.name","Fixture"]);git(dir,&["config","user.email","fixture@example.invalid"]);
        git(dir,&["config","core.autocrlf","false"]);git(dir,&["config","commit.gpgsign","false"]);
        std::fs::write(dir.join("attrs.txt"),b"old\n").unwrap();
        git(dir,&["add","attrs.txt"]);git(dir,&["commit","-qm","first"]);
        let first=oid(dir);
        std::fs::write(dir.join("attrs.txt"),b"new\n").unwrap();
        std::fs::write(dir.join(".gitattributes"),b"attrs.txt -diff\n").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","second"]);
        let second=oid(dir);
        // The live worktree attributes disagree with both the committed target
        // and the split index. Only the requested destination commit matters.
        std::fs::write(dir.join(".gitattributes"),b"attrs.txt diff\n").unwrap();
        git(dir,&["update-index","--split-index"]);
        let mut shared=Vec::new();
        for entry in std::fs::read_dir(dir.join(".git")).unwrap() {
            let path=entry.unwrap().path();
            if path.file_name().unwrap().to_string_lossy().starts_with("sharedindex.") {
                let f=std::fs::OpenOptions::new().write(true).open(&path).unwrap();
                f.set_times(std::fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH+Duration::from_secs(1_600_000_000))).unwrap();
                shared.push((path.clone(),std::fs::metadata(&path).unwrap().modified().unwrap()));
            }
        }
        assert!(!shared.is_empty());
        let before=snapshot(dir);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("split open failed")};
        let query=|to:&str,from:&str|Action::Detail(Detail{tree_id:repo.tree_id.clone(),oid:to.into(),base_oid:from.into()});
        let Reply::Detail(forward)=c.call(query(&second,&first)) else {panic!("isolated forward detail failed")};
        assert!(forward.stats_available);
        assert!(forward.files.iter().find(|p|p.path_key==b"attrs.txt").unwrap().binary);
        let Reply::Detail(reverse)=c.call(query(&first,&second)) else {panic!("isolated reverse detail failed")};
        assert!(reverse.stats_available);
        let stats=reverse.files.iter().find(|p|p.path_key==b"attrs.txt").unwrap();
        assert!(!stats.binary);assert_eq!((stats.added,stats.deleted),(1,1));
        for (p,modified) in shared {
            assert_eq!(std::fs::metadata(p).unwrap().modified().unwrap(),modified,"commit detail freshened a source shared index");
        }
        assert_unchanged(&before,dir);
    }
}

#[test]
fn commit_file_preview_is_paged_bound_read_only_and_attribute_safe() {
    use gitdock_core::pb::{FilePreviewQuery, PreviewLineKind, PreviewLineEnding};
    for format in ["sha1","sha256"] {
        let d=TempDir::new().unwrap(); let path=d.path().join("repo");std::fs::create_dir(&path).unwrap();let dir=path.as_path();
        git(dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
        git(dir,&["config","user.name","Fixture"]);git(dir,&["config","user.email","fixture@example.invalid"]);
        git(dir,&["config","commit.gpgsign","false"]);git(dir,&["config","core.autocrlf","false"]);
        let name="中文 - [literal].txt";
        std::fs::write(dir.join(name),b"old\r\nkeep\npassword=old-value\nlast").unwrap();
        std::fs::write(dir.join("binary.txt"),b"old\n").unwrap();
        std::fs::write(dir.join("driver.txt"),b"old\n").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","first"]);let first=oid(dir);
        std::fs::write(dir.join(name),b"new\r\nkeep\npassword=new-value\nlast+").unwrap();
        std::fs::write(dir.join("binary.txt"),b"new\n").unwrap();
        std::fs::write(dir.join("driver.txt"),b"new\n").unwrap();
        std::fs::write(dir.join(".gitattributes"),b"binary.txt -diff\ndriver.txt diff=custom\n").unwrap();
        std::fs::write(dir.join("added.txt"),b"addition\n").unwrap();
        std::fs::write(dir.join("empty.txt"),b"").unwrap();
        std::fs::write(dir.join("large.txt"),vec![b'x';4*1024*1024+1]).unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","second"]);let second=oid(dir);
        // This live worktree must not supply the contents or attributes.
        std::fs::write(dir.join(name),b"LIVE WORKTREE SECRET\n").unwrap();
        std::fs::write(dir.join(".gitattributes"),b"binary.txt diff\n").unwrap();
        git(dir,&["config","diff.custom.textconv","false"]);
        git(dir,&["update-index","--split-index"]);
        let before=snapshot(dir);
        let mut c=Client::new(); c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else {panic!("preview open")};
        let q=|path:&[u8],offset:u32,limit:u32,snapshot:&str|Action::FilePreview(FilePreviewQuery{
            tree_id:repo.tree_id.clone(),oid:second.clone(),base_oid:first.clone(),path_key:path.to_vec(),
            offset,limit,snapshot_id:snapshot.into()});
        let Reply::FilePreview(p)=c.call(q(name.as_bytes(),0,1,"")) else {panic!("preview first page")};
        assert!(!p.metadata_only&&!p.cached_page);assert_eq!(p.total_edits,6);assert_eq!(p.next_offset,1);
        assert_eq!(p.change.as_ref().unwrap().path_key,name.as_bytes()); assert_eq!(p.oid,second); assert_eq!(p.base_oid,first);
        assert_eq!(p.lines[0].display_text,"old");assert_eq!(p.lines[0].ending,PreviewLineEnding::PreviewCrlf as i32);
        assert!(!p.lines[0].added);assert_eq!(p.lines[0].source_line,1);
        let Reply::FilePreview(next)=c.call(q(name.as_bytes(),1,200,&p.snapshot_id)) else {panic!("preview next page")};
        assert!(next.cached_page);assert_eq!(next.snapshot_id,p.snapshot_id); assert_eq!(next.next_offset,6); assert_eq!(next.lines.len(),5);
        assert!(next.lines[0].added);assert_eq!(next.lines[0].display_text,"new");
        let masked:Vec<_>=next.lines.iter().filter(|l|l.kind==PreviewLineKind::PreviewMasked as i32).collect();
        assert_eq!(masked.len(),2);assert!(masked.iter().all(|l|l.display_text.is_empty()));
        assert_eq!(next.lines.last().unwrap().ending,PreviewLineEnding::PreviewNoFinalNewline as i32);
        assert!(matches!(c.call(q(name.as_bytes(),1,200,"")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(q(name.as_bytes(),1,200,&"0".repeat(64))),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(q(b"../.git/config",0,200,"")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(q(name.as_bytes(),0,201,"")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(q(b"added.txt",0,200,&p.snapshot_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let reread=match c.call(q(name.as_bytes(),0,200,"")){Reply::FilePreview(v)=>v,_=>panic!("preview reread")};
        assert!(!reread.cached_page);assert_ne!(reread.snapshot_id,p.snapshot_id);
        assert!(matches!(c.call(q(name.as_bytes(),1,200,&p.snapshot_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let cached=match c.call(q(name.as_bytes(),1,200,&reread.snapshot_id)){Reply::FilePreview(v)=>v,_=>panic!("preview cache")};
        assert!(cached.cached_page);assert_eq!(cached.lines,next.lines);
        assert!(matches!(c.call(Action::Detail(Detail{tree_id:repo.tree_id.clone(),oid:second.clone(),base_oid:first.clone()})),Reply::Detail(_)));
        assert!(matches!(c.call(q(name.as_bytes(),1,200,&reread.snapshot_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        for path in [b"binary.txt".as_slice(),b"driver.txt",b"empty.txt",b"large.txt"] {
            let Reply::FilePreview(m)=c.call(q(path,0,200,"")) else {panic!("metadata fallback")};
            assert!(m.metadata_only && m.lines.is_empty() && !m.notice.is_empty());
        }
        let Reply::FilePreview(added)=c.call(q(b"added.txt",0,200,"")) else {panic!("added preview")};
        assert!(!added.metadata_only);assert_eq!(added.lines.len(),1);
        assert!(added.lines[0].added);assert_eq!(added.lines[0].display_text,"addition");
        let Reply::FilePreview(root)=c.call(Action::FilePreview(FilePreviewQuery{tree_id:repo.tree_id.clone(),
            oid:first.clone(),base_oid:String::new(),path_key:name.as_bytes().to_vec(),offset:0,limit:200,snapshot_id:String::new()}))
            else {panic!("root preview")};
        assert!(!root.metadata_only);assert!(root.base_oid.is_empty());assert_eq!(root.total_edits,4);
        assert_unchanged(&before,dir);
        std::fs::rename(dir,d.path().join("moved")).unwrap();std::fs::create_dir(dir).unwrap();
        git(dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
        assert!(matches!(c.call(Action::FilePreview(FilePreviewQuery{tree_id:repo.tree_id.clone(),oid:first.clone(),
             base_oid:String::new(),path_key:name.as_bytes().to_vec(),offset:1,limit:200,snapshot_id:root.snapshot_id.clone()})),
             Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
    }
}

#[test]
fn staged_file_preview_requires_exact_index_snapshot_and_never_reads_live_bytes() {
    use gitdock_core::pb::StagedPreviewQuery;
    for format in ["sha1","sha256"] {
        let d=TempDir::new().unwrap();let dir=d.path();
        git(dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        git(dir,&["config","user.name","Fixture"]);git(dir,&["config","user.email","fixture@example.invalid"]);
        git(dir,&["config","commit.gpgsign","false"]);git(dir,&["config","core.autocrlf","false"]);
        let name="中文 - [literal].txt";
        std::fs::write(dir.join(name),b"head line\n").unwrap();
        std::fs::write(dir.join("binary.txt"),b"head binary\n").unwrap();
        std::fs::write(dir.join("driver.txt"),b"head driver\n").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","first"]);
        std::fs::write(dir.join(name),b"staged line\n").unwrap();
        std::fs::write(dir.join("binary.txt"),b"staged binary\n").unwrap();
        std::fs::write(dir.join("driver.txt"),b"staged driver\n").unwrap();
        std::fs::write(dir.join(".gitattributes"),b"binary.txt -diff\ndriver.txt diff=fixture\n").unwrap();
        std::fs::write(dir.join("empty.txt"),b"").unwrap();
        std::fs::write(dir.join("added.txt"),b"new file\n").unwrap();
        git(dir,&["add","--","."]);
        // Prepare both index states before installing the hostile live filter.
        // Even fixture-side update-index may invoke a clean filter on some Git versions.
        let source_index=dir.join(".git/index");
        let original_index=std::fs::read(&source_index).unwrap();
        git(dir,&["update-index","--force-remove","--",name]);
        let changed_index=std::fs::read(&source_index).unwrap();
        assert_ne!(original_index,changed_index);
        std::fs::write(&source_index,&original_index).unwrap();
        // The live worktree and its attrs are intentionally different.
        // Never add/status/diff them after introducing a filter config.
        std::fs::write(dir.join(name),b"LIVE WORKTREE SECRET\n").unwrap();
        std::fs::write(dir.join(".gitattributes"),b"* diff filter=fixture\n").unwrap();
        git(dir,&["config","filter.fixture.clean","echo unexpected > filter-ran"]);
        git(dir,&["config","filter.fixture.required","true"]);
        git(dir,&["config","diff.fixture.textconv","false"]);
        let before=snapshot(dir);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true) else{panic!("staged preview open")};
        let summary=|c:&mut Client| match c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()})){
            Reply::Staged(list)=>list,_=>panic!("staged summary")};
        let list=summary(&mut c);
        let q=|key:&[u8],offset:u32,limit:u32,staged:&str,preview:&str|Action::StagedPreview(StagedPreviewQuery{
            tree_id:repo.tree_id.clone(),staged_snapshot_id:staged.into(),path_key:key.to_vec(),
            offset,limit,snapshot_id:preview.into()});
        let token=&list.snapshot_id;
        let Reply::StagedPreview(p)=c.call(q(name.as_bytes(),0,1,token,"")) else{panic!("staged first")};
        assert_eq!(&p.staged_snapshot_id,token);let page=p.page.unwrap();
        assert!(!page.metadata_only&&!page.cached_page);assert_eq!(page.base_oid,repo.head_oid);
        assert!(page.oid.is_empty());assert_eq!(page.total_edits,2);assert_eq!(page.next_offset,1);
        assert_eq!(page.change.as_ref().unwrap().path_key,name.as_bytes());assert_eq!(page.lines[0].display_text,"head line");
        assert!(!page.lines[0].added);
        let Reply::StagedPreview(p)=c.call(q(name.as_bytes(),1,1,token,&page.snapshot_id)) else{panic!("staged second")};
        let p=p.page.unwrap();assert_eq!(p.snapshot_id,page.snapshot_id);assert_eq!(p.next_offset,2);
        assert!(!p.cached_page&&p.lines[0].added);assert_eq!(p.lines[0].display_text,"staged line");
        assert!(matches!(c.call(q(name.as_bytes(),1,1,token,"")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(q(name.as_bytes(),0,1,&"0".repeat(64),"")),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(q(name.as_bytes(),0,1,token,&"0".repeat(64))),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(q(b"../.git/config",0,1,token,"")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(q(b"added.txt",0,1,token,&page.snapshot_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        for key in [b"binary.txt".as_slice(),b"driver.txt",b"empty.txt"]{
            let Reply::StagedPreview(r)=c.call(q(key,0,200,token,"")) else{panic!("staged metadata")};
            let p=r.page.unwrap();assert!(p.metadata_only&&p.lines.is_empty()&&!p.notice.is_empty());
        }
        let Reply::StagedPreview(r)=c.call(q(b"added.txt",0,200,token,"")) else{panic!("staged added")};
        let p=r.page.unwrap();assert_eq!(p.lines[0].display_text,"new file");assert!(p.lines[0].added);
        assert_unchanged(&before,dir);assert!(!dir.join("filter-ran").exists());

        // Never remove a user's lock, or evaluate info/attributes.
        let lock=dir.join(".git/index.lock");std::fs::write(&lock,b"fixture lock").unwrap();
        assert!(matches!(c.call(q(name.as_bytes(),0,1,token,"")),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        assert_eq!(std::fs::read(&lock).unwrap(),b"fixture lock");std::fs::remove_file(lock).unwrap();
        let info=dir.join(".git/info");std::fs::create_dir_all(&info).unwrap();
        std::fs::write(info.join("attributes"),b"* -diff\n").unwrap();
        let observed=snapshot(dir);
        assert!(matches!(c.call(q(name.as_bytes(),0,1,token,"")),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_unchanged(&observed,dir);std::fs::remove_file(info.join("attributes")).unwrap();

        // Replace only this disposable fixture's index with the prebuilt state.
        // No fixture-side Git process may run under the hostile filter.
        assert!(!dir.join("filter-ran").exists());
        std::fs::write(&source_index,&changed_index).unwrap();
        assert!(!dir.join("filter-ran").exists());
        let modified=snapshot(dir);
        assert!(matches!(c.call(q(name.as_bytes(),1,1,token,&page.snapshot_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let refreshed=summary(&mut c);assert_ne!(refreshed.snapshot_id,list.snapshot_id);
        let Reply::StagedPreview(r)=c.call(q(name.as_bytes(),0,1,&refreshed.snapshot_id,"")) else{panic!("staged delete")};
        let p=r.page.unwrap();assert_eq!(p.lines[0].display_text,"head line");assert!(!p.lines[0].added);
        assert_unchanged(&modified,dir);assert!(!dir.join("filter-ran").exists());
        c.close_cleanly();
    }
}

#[test]
fn staged_file_preview_supports_unborn_head_without_using_worktree(){
    use gitdock_core::pb::StagedPreviewQuery;
    let d=fixture();let dir=d.path();
    std::fs::write(dir.join("new.txt"),b"new index blob\n").unwrap();
    git(dir,&["add","--","new.txt"]);
    std::fs::write(dir.join("new.txt"),b"dirty\n").unwrap();
    let before=snapshot(dir);
    let mut c=Client::new();c.hello();
    let Reply::Repository(repo)=c.open(dir,true) else {panic!("unborn open")};
    assert!(repo.head_oid.is_empty());
    let Reply::Staged(list)=c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()})) else{panic!("unborn staged")};
    let Reply::StagedPreview(r)=c.call(Action::StagedPreview(StagedPreviewQuery{
        tree_id:repo.tree_id.clone(),staged_snapshot_id:list.snapshot_id,path_key:b"new.txt".to_vec(),
        offset:0,limit:200,snapshot_id:String::new()})) else{panic!("unborn preview")};
    let p=r.page.unwrap();assert!(p.oid.is_empty()&&p.base_oid.is_empty());
    assert!(!p.metadata_only&&p.lines[0].added);assert_eq!(p.lines[0].display_text,"new index blob");
    assert_unchanged(&before,dir);c.close_cleanly();
}

#[test]
fn reset_risk_compares_pinned_head_to_target_and_refuses_uncertain_contexts() {
    use gitdock_core::pb::ResetRiskQuery;
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format); let dir=d.path(); let cache=TempDir::new().unwrap();
        std::fs::write(dir.join("old only"),b"old").unwrap();
        git(dir,&["add","."]); git(dir,&["commit","-qm","old"]);let target=oid(dir);
        git(dir,&["rm","old only"]);std::fs::write(dir.join("new only"),b"new").unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","new"]);let head=oid(dir);
        std::fs::write(dir.join("new only"),b"staged").unwrap();std::fs::write(dir.join("extra"),b"also staged").unwrap();
        git(dir,&["add","."]);std::fs::write(dir.join("live-only"),b"not inspected").unwrap();
        let mut c=Client::in_temp(cache.path()); c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};
        let query=|h:&str,t:&str|Action::ResetRisk(ResetRiskQuery{tree_id:repo.tree_id.clone(),head_oid:h.into(),target_oid:t.into()});
        let before=snapshot(dir);
        let Reply::ResetRisk(r)=c.call(query(&head,&target)) else{panic!("reset risk")};
        assert_eq!((r.head_oid,r.target_oid,r.paths.len(),r.staged_count,r.overlap_count,r.worktree_inspected),(head.clone(),target.clone(),2,2,1,false));
        assert!(r.paths.iter().any(|p|p.path_key==b"old only"&&p.change==StagedChangeKind::StagedAdded as i32&&!p.staged_overlap));
        assert!(r.paths.iter().any(|p|p.path_key==b"new only"&&p.change==StagedChangeKind::StagedDeleted as i32&&p.staged_overlap));
        assert!(matches!(c.call(query(&head,&head)),Reply::ResetRisk(r) if r.paths.is_empty()&&r.staged_count==2));
        assert!(matches!(c.call(query(&head,"HEAD~1")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(query(&target,&head)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&before,dir);
        for (marker,code) in [("index.lock",ErrorCode::Busy),("MERGE_HEAD",ErrorCode::Busy),("shallow",ErrorCode::Unsupported)]{
            let p=dir.join(".git").join(marker);std::fs::write(&p,format!("{head}\n")).unwrap();let before=snapshot(dir);
            assert!(matches!(c.call(query(&head,&target)),Reply::Failure(f) if f.code==code as i32));assert_unchanged(&before,dir);
            std::fs::remove_file(p).unwrap();
        }
        git(dir,&["commit","-qm","moved"]);let before=snapshot(dir);
        assert!(matches!(c.call(query(&head,&target)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,dir);c.close_cleanly();
    }
}

#[test]
fn patch_identity_and_equivalence_fixed_commits() {
    use gitdock_core::pb::{PatchEquivalenceQuery,PatchIdentityQuery};
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::write(dir.join("base"),"base\n").unwrap();git(dir,&["add","base"]);git(dir,&["commit","-qm","root"]);let root=oid(dir);
        git(dir,&["checkout","-qb","left"]);std::fs::write(dir.join("file"),"a b\n").unwrap();
        git(dir,&["add","file"]);git(dir,&["commit","-qm","left"]);let left=oid(dir);
        git(dir,&["checkout","-qb","right",&root]);std::fs::write(dir.join("file"),"a  b\n").unwrap();
        git(dir,&["add","file"]);git(dir,&["commit","-qm","right"]);let right=oid(dir);
        git(dir,&["commit","--allow-empty","-qm","empty"]);let empty=oid(dir);
        git(dir,&["merge","--no-ff","-s","ours","-m","merge","left"]);let merge=oid(dir);
        std::fs::write(dir.join("oversized"),vec![b'x';4*1024*1024+1]).unwrap();
        git(dir,&["add","oversized"]);git(dir,&["commit","-qm","budget"]);let large=oid(dir);
        // Independent reference: only test fixtures may run Git directly on a source index.
        let root_patch=git(dir,&["diff-tree","--root","-r","-p","--no-commit-id","--no-renames","--binary","--full-index",&root,"--"]);
        let mut reference=Command::new(executable()).current_dir(dir).args(["patch-id","--stable"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        reference.stdin.take().unwrap().write_all(&root_patch).unwrap();
        let output=reference.wait_with_output().unwrap();assert!(output.status.success());
        let expected=String::from_utf8(output.stdout).unwrap().split_whitespace().next().unwrap().to_owned();
        git(dir,&["config","diff.external","nonexistent-external-diff-program"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let identity=|oid:&str|Action::PatchIdentity(PatchIdentityQuery{tree_id:repo.tree_id.clone(),oid:oid.into()});
        let cmp=|a:&str,b:&str|Action::PatchEquivalence(PatchEquivalenceQuery{tree_id:repo.tree_id.clone(),left_oid:a.into(),right_oid:b.into()});
        let Reply::PatchIdentity(base)=c.call(identity(&root)) else{panic!("root patch")};assert_eq!(base.parent_oid,"");assert_eq!(base.stable_id,expected);assert_eq!(base.stable_id.len(),root.len());
        let reply=c.call(cmp(&left,&right));let Reply::PatchEquivalence(result)=reply else{panic!("compare: {reply:?}")};
        assert!(result.equivalent);let l=result.left.unwrap();let r=result.right.unwrap();assert_eq!(l.oid,left);assert_eq!(r.oid,right);assert_eq!(l.parent_oid,root);assert_eq!(l.stable_id,r.stable_id);
        assert!(matches!(c.call(cmp(&root,&left)),Reply::PatchEquivalence(v) if !v.equivalent));
        for id in [&merge,&empty] {assert!(matches!(c.call(identity(id)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));}
        assert!(matches!(c.call(identity("HEAD")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(identity(&large)),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
        assert!(matches!(c.call(Action::PatchIdentity(PatchIdentityQuery{tree_id:"stale".into(),oid:root.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn history_insights_pinned_sample_raw_authors_and_local_describe() {
    use gitdock_core::pb::{ContributorQuery,VersionQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        let mut c=Client::new();c.hello();
        let Reply::Repository(empty)=c.open(dir,true) else{panic!("open empty")};
        let stats=|tree:&str,scope:&str,limit|Action::Contributors(ContributorQuery{tree_id:tree.into(),scope:scope.into(),sample_limit:limit,..Default::default()});
        let describe=|tree:&str,id:&str|Action::VersionDescription(VersionQuery{tree_id:tree.into(),oid:id.into(),..Default::default()});
        let Reply::Contributors(zero)=c.call(stats(&empty.tree_id,"",3))else{panic!("empty")};
        assert!(zero.groups.is_empty()&&!zero.truncated);assert_eq!(zero.sampled,0);
        git(dir,&["commit","--allow-empty","-qm","first"]);let first=oid(dir);
        git(dir,&["config","user.name","Second"]);
        git(dir,&["commit","--allow-empty","-qm","second"]);let second=oid(dir);
        git(dir,&["commit","--allow-empty","-qm","third"]);let third=oid(dir);
        let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let tree=&repo.tree_id;
        let Reply::VersionDescription(none)=c.call(describe(tree,&third))else{panic!("untagged")};
        assert!(none.description.is_empty()&&third.starts_with(&none.abbreviation)&&none.abbreviation.len()>=12);
        git(dir,&["tag","v1.0",&second]);git(dir,&["tag","-a","-m","hex-tag",&first[..12],&first]);git(dir,&["commit","--allow-empty","-qm","not in pinned scope"]);
        std::fs::write(dir.join(".mailmap"),b"Mapped <different@example.invalid> <fixture@example.invalid>\n").unwrap();
        git(dir,&["config","mailmap.file",".mailmap"]);
        git(dir,&["config","log.mailmap","true"]);
        let before=snapshot(dir);
        let Reply::Contributors(all)=c.call(stats(tree,"",3))else{panic!("stats")};
        assert_eq!(all.sampled,3);assert!(!all.truncated);assert_eq!(all.groups.len(),2);
        assert_eq!(all.groups[0].display_author,"Second");assert_eq!(all.groups[0].commit_oids,[third.clone(),second.clone()]);
        assert_eq!(all.groups[1].display_author,"Fixture");assert_eq!(all.groups[1].commit_oids,[first.clone()]);
        let encoded=all.encode_to_vec();
        for secret in [b"fixture@example.invalid".as_slice(),b"different@example.invalid",b"Mapped"]{
            assert!(!encoded.windows(secret.len()).any(|w|w==secret));
        }
        let fixed=ContributorQuery{tree_id:tree.clone(),scope:String::new(),sample_limit:100,base_oid:first.clone(),tip_oid:third.clone(),committer:true,..Default::default()};
        let Reply::Contributors(range)=c.call(Action::Contributors(fixed.clone()))else{panic!("fixed range")};assert_eq!(range.sampled,2);assert_eq!(range.groups[0].commit_oids,[third.clone(),second.clone()]);
        let Reply::Contributors(empty)=c.call(Action::Contributors(ContributorQuery{base_oid:third.clone(),..fixed}))else{panic!("empty fixed range")};assert_eq!(empty.sampled,0);assert!(empty.groups.is_empty());
        let Reply::VersionDescription(long)=c.call(Action::VersionDescription(VersionQuery{tree_id:tree.clone(),oid:second.clone(),force_long:true,..Default::default()}))else{panic!("long")};assert_eq!(long.description,format!("v1.0-0-g{}",long.abbreviation));assert_eq!(long.tag,"v1.0");
        let Reply::VersionDescription(annotated)=c.call(Action::VersionDescription(VersionQuery{tree_id:tree.clone(),oid:second.clone(),annotated_only:true,force_long:true}))else{panic!("annotated")};assert_eq!(annotated.tag,first[..12]);assert_eq!(annotated.distance,1);
        let Reply::Contributors(part)=c.call(stats(tree,"",1))else{panic!("sample")};
        assert!(part.truncated);assert_eq!(part.sampled,1);assert_eq!(part.groups[0].commit_oids,[third.clone()]);
        let Reply::VersionDescription(hex)=c.call(describe(tree,&first))else{panic!("hex tag")};
        assert_eq!(hex.description,&first[..12]);
        let Reply::VersionDescription(exact)=c.call(describe(tree,&second))else{panic!("tagged")};
        assert_eq!(exact.description,"v1.0");
        let Reply::VersionDescription(later)=c.call(describe(tree,&third))else{panic!("descendant")};
        assert_eq!(later.description,format!("v1.0-1-g{}",later.abbreviation));
        for bad in [stats(tree,"HEAD",3),stats(tree,"",101),stats("expired","",3),describe(tree,"--dirty"),describe("expired",&third)]{
            assert!(matches!(c.call(bad),Reply::Failure(_)));
        }
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn exact_local_refs_and_unverified_signature_metadata_both_formats(){
    use gitdock_core::pb::{ExactRefQuery,SignatureMetadataQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        git(dir,&["branch","same"]);git(dir,&["tag","same"]);git(dir,&["tag","-a","-m","unsigned fixture","annotated"]);
        let annotated=String::from_utf8(git(dir,&["rev-parse","refs/tags/annotated"])).unwrap().trim().to_owned();
        let tree=String::from_utf8(git(dir,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        // Construct synthetic armor markers, not actual signed objects.
        let raw=format!("tree {tree}\nparent {base}\nauthor Fixture <private@example.invalid> 1 +0000\ncommitter Fixture <private@example.invalid> 1 +0000\ngpgsig -----BEGIN SSH SIGNATURE-----\n synthetic-private-marker\n -----END SSH SIGNATURE-----\n\nmessage\n");
        std::fs::write(dir.join("commit-object"),raw).unwrap();
        let signed=String::from_utf8(git(dir,&["hash-object","-w","-t","commit","commit-object"])).unwrap().trim().to_owned();
        let raw=format!("object {signed}\ntype commit\ntag signed-tag\ntagger Fixture <private@example.invalid> 1 +0000\n\nfixture\n-----BEGIN PGP SIGNATURE-----\nsynthetic-private-marker\n-----END PGP SIGNATURE-----\n");
        std::fs::write(dir.join("tag-object"),raw).unwrap();
        let signed_tag=String::from_utf8(git(dir,&["hash-object","-w","-t","tag","tag-object"])).unwrap().trim().to_owned();
        git(dir,&["update-ref","refs/tags/signed-tag",&signed_tag]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let resolve=|names:&[&str]|Action::ExactRefs(ExactRefQuery{tree_id:repo.tree_id.clone(),inputs:names.iter().map(|x|x.to_string()).collect(),..Default::default()});
        let sig=|oid:&str|Action::SignatureMetadata(SignatureMetadataQuery{tree_id:repo.tree_id.clone(),oid:oid.into()});
        let before=snapshot(dir);
        let Reply::ExactRefs(result)=c.call(resolve(&["same","refs/heads/same","annotated","signed-tag","missing",&base]))else{panic!("resolve")};
        assert_eq!(result.rows.len(),6);assert!(result.rows[0].ambiguous&&result.rows[0].oid.is_empty());
        assert_eq!(result.rows[1].oid,base);assert_eq!(result.rows[2].oid,annotated);assert_eq!(result.rows[2].commit_oid,base);
        assert_eq!(result.rows[3].oid,signed_tag);assert_eq!(result.rows[3].commit_oid,signed);
        assert!(result.rows[4].oid.is_empty());assert!(result.rows[5].names.contains(&"refs/heads/same".into()));
        for input in ["HEAD~1","--all","refs/remotes/origin/main","same^{commit}","same@{1}"]{
            assert!(matches!(c.call(resolve(&[input])),Reply::Failure(_)));
        }
        let Reply::SignatureMetadata(u)=c.call(sig(&base))else{panic!("unsigned commit")};assert!(!u.present);assert!(u.object_hash_verified&&!u.helper_executed);assert_eq!(u.verification_state,"unsigned");
        let Reply::SignatureMetadata(u)=c.call(sig(&annotated))else{panic!("unsigned tag")};assert!(!u.present);assert_eq!(u.target_oid,base);
        let Reply::SignatureMetadata(s)=c.call(sig(&signed))else{panic!("signed marker")};assert!(s.present&&s.object_hash_verified&&s.envelope_complete&&!s.helper_executed);assert_eq!(s.verification_state,"unverified");assert_eq!(s.format_hint,"ssh");
        let Reply::SignatureMetadata(t)=c.call(sig(&signed_tag))else{panic!("tag marker")};assert!(t.present&&t.object_hash_verified&&t.envelope_complete&&!t.helper_executed);assert_eq!(t.target_type,"commit");assert_eq!(t.format_hint,"openpgp");assert_eq!(t.target_oid,signed);
        for data in [s.encode_to_vec(),t.encode_to_vec()]{assert!(!data.windows(b"synthetic-private-marker".len()).any(|w|w==b"synthetic-private-marker"));assert!(!data.windows(b"private@example.invalid".len()).any(|w|w==b"private@example.invalid"));}
        assert!(matches!(c.call(sig("HEAD")),Reply::Failure(_)));assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn tag_draft_fixed_commit_and_collision_checks_are_read_only(){
    use gitdock_core::pb::{TagDraftQuery,TagDraftStatus as S};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let cache=TempDir::new().unwrap();
        git(dir,&["commit","--allow-empty","-qm","target"]);let target=oid(dir);
        git(dir,&["tag","v1"]);git(dir,&["tag","-a","-m","fixture","nested/child"]);
        git(dir,&["config","tag.gpgSign","true"]);
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|name:&str,oid:&str,annotated:bool,msg:&str|Action::TagDraft(TagDraftQuery{tree_id:repo.tree_id.clone(),name:name.into(),target_oid:oid.into(),annotated,message:msg.into()});
        let before=snapshot(dir);
        for (name,status) in [("fresh",S::TagDraftNoKnownCollision),("v1",S::TagDraftExactExists),("V1",S::TagDraftCaseCollision),("nested",S::TagDraftHierarchyExists),("v1/sub",S::TagDraftHierarchyExists)] {
            let Reply::TagDraft(r)=c.call(q(name,&target,true,"release notes")) else{panic!("draft {name}")};
            assert_eq!(r.status,status as i32);assert_eq!(r.target_oid,target);assert!(r.annotated&&r.signing_hint);
            assert_eq!(r.existing_oid.is_empty(),status==S::TagDraftNoKnownCollision);
        }
        assert!(matches!(c.call(q("fresh",&target,false,"")),Reply::TagDraft(r) if !r.annotated));
        for (name,oid,ann,message) in [("--force",target.as_str(),false,""),("bad name",target.as_str(),false,""),("fresh","HEAD",false,""),("fresh",target.as_str(),false,"bad"),("fresh",target.as_str(),true,"")]{
            assert!(matches!(c.call(q(name,oid,ann,message)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        assert_unchanged(&before,dir);c.close_cleanly();
    }
}

#[test]
fn direct_local_config_metadata_never_returns_values_or_expands_includes(){
    use gitdock_core::pb::LocalConfigQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["config","--add","user.name","private-identity-name"]);
        git(dir,&["config","user.email","private-email@example.invalid"]);
        git(dir,&["config","commit.gpgsign","true"]);
        git(dir,&["config","user.signingkey","private-signing-key"]);
        git(dir,&["config","gpg.program","private-signer-path"]);
        git(dir,&["config","core.hooksPath","private-hook-path"]);
        git(dir,&["config","--add","remote.Origin.url","https://user:private-fetch-token@example.invalid/repo"]);
        git(dir,&["config","--add","remote.Origin.url","ssh://private-host.invalid/repo"]);
        git(dir,&["config","--add","remote.Origin.pushurl","https://private-push-token@example.invalid/repo"]);
        git(dir,&["config","--add","remote.Origin.fetch","+refs/heads/*:refs/remotes/Origin/*"]);
        git(dir,&["config","remote.lower.url","/private-local-path"]);
        git(dir,&["config","remote.Origin.push","private-push-refspec:private-other-refspec"]);
        std::fs::write(dir.join(".git/credential-fixture-include"),b"[user]\nname = included-private-name\n[remote \"hidden\"]\nurl = https://included-private-token@example.invalid/repo\n").unwrap();
        git(dir,&["config","--add","include.path","credential-fixture-include"]);
        git(dir,&["config","--add","includeIf.gitdir:/private-condition/.path","credential-fixture-include"]);
        git(dir,&["config","url.https://private-rewrite-token@example.invalid/.insteadOf","https://other.invalid"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=||LocalConfigQuery{tree_id:repo.tree_id.clone()};let before=snapshot(dir);
        let Reply::LocalConfig(meta)=c.call(Action::LocalConfig(q()))else{panic!("local metadata")};
        assert_eq!((meta.name_count,meta.email_count),(2,1));assert!(meta.name_nonempty&&meta.email_nonempty);
        assert_eq!((meta.signing_count,meta.signing_key_count,meta.signer_program_count,meta.hooks_path_count,meta.include_count),(1,1,1,1,2));
        let Reply::RemoteConfig(remote)=c.call(Action::RemoteConfig(gitdock_core::pb::RemoteConfigQuery{tree_id:repo.tree_id.clone(),first_commit:None}))else{panic!("remote metadata")};
        assert_eq!(remote.remotes.len(),2);assert_eq!(remote.include_count,2);assert!(remote.rewrite_rules_present);
        let origin=&remote.remotes[0];assert_eq!(origin.display_name,"Origin");
        assert_eq!((origin.fetch_url_count,origin.push_url_count,origin.fetch_refspec_count,origin.push_refspec_count),(2,1,1,1));
        assert_eq!(origin.fetch_transports,["https","ssh"]);assert_eq!(origin.push_transports,["https"]);
        assert_eq!(remote.remotes[1].display_name,"lower");assert_eq!(remote.remotes[1].fetch_transports,["local"]);assert_eq!(remote.remotes[1].push_url_count,0);
        for data in [meta.encode_to_vec(),remote.encode_to_vec()]{
            for secret in ["private-", "included-", "credential-fixture", "example.invalid", "refs/heads"]{
                assert!(!data.windows(secret.len()).any(|w|w==secret.as_bytes()));
            }
        }
        assert!(matches!(c.call(Action::LocalConfig(LocalConfigQuery{tree_id:"wrong".into()})),Reply::Failure(_)));
        assert_eq!(snapshot(dir),before);
        std::fs::write(dir.join(".git/config.lock"),b"fixture lock").unwrap();
        let before=snapshot(dir);
        assert!(matches!(c.call(Action::RemoteConfig(gitdock_core::pb::RemoteConfigQuery{tree_id:repo.tree_id.clone(),first_commit:None})),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn direct_external_diff_tool_metadata_is_bounded_and_never_executes(){
    use gitdock_core::pb::LocalConfigQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["config","diff.tool","meld"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=||Action::LocalConfig(LocalConfigQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);let Reply::LocalConfig(first)=c.call(query())else{panic!("direct tool")};
        assert_eq!((first.direct_diff_tool_count,first.direct_known_diff_tool.as_str(),first.direct_diff_tool_override_present),(1,"meld",false));
        assert_eq!(snapshot(dir),before);
        // External fixture changes only direct records. The query must not
        // execute, resolve, echo or treat an arbitrary command as a tool.
        git(dir,&["config","difftool.meld.cmd","private-diff-command-canary"]);
        git(dir,&["config","--add","diff.tool","private-diff-name-canary"]);
        let before=snapshot(dir);let Reply::LocalConfig(ambiguous)=c.call(query())else{panic!("ambiguous tool")};
        assert_eq!(ambiguous.direct_diff_tool_count,2);assert!(ambiguous.direct_known_diff_tool.is_empty()&&ambiguous.direct_diff_tool_override_present);
        let encoded=ambiguous.encode_to_vec();assert!(!encoded.windows(b"private-diff".len()).any(|w|w==b"private-diff"));
        assert_eq!(snapshot(dir),before);
        git(dir,&["config","--unset-all","diff.tool"]);git(dir,&["config","diff.tool","private-diff-name-canary"]);
        let before=snapshot(dir);let Reply::LocalConfig(unknown)=c.call(query())else{panic!("unknown tool")};
        assert_eq!(unknown.direct_diff_tool_count,1);assert!(unknown.direct_known_diff_tool.is_empty()&&unknown.direct_diff_tool_override_present);
        assert!(!unknown.encode_to_vec().windows(b"private-diff".len()).any(|w|w==b"private-diff"));assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn patch_ranges_preserve_order_and_do_not_force_matches(){
    use gitdock_core::pb::PatchRangeQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        let add=|name:&str,data:&str| {std::fs::write(dir.join(name),data).unwrap();git(dir,&["add","--",name]);git(dir,&["commit","-qm",name]);oid(dir)};
        git(dir,&["checkout","-qb","old"]);let first=add("a","a b\n");let old=add("b","old\n");
        git(dir,&["checkout","-qb","new",&base]);let newfirst=add("a","a  b\n");let new=add("c","new\n");
        for i in 0..9 {add(&format!("extra{i}"),"more\n");}let over=oid(dir);
        git(dir,&["merge","--no-ff","-s","ours","-m","merge","old"]);let merge=oid(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let query=|lb:&str,lt:&str,rb:&str,rt:&str| Action::PatchRange(PatchRangeQuery{tree_id:repo.tree_id.clone(),left_base:lb.into(),left_tip:lt.into(),right_base:rb.into(),right_tip:rt.into()});
        let Reply::PatchRange(r)=c.call(query(&base,&old,&base,&new)) else{panic!("range")};
        assert_eq!(r.left.iter().map(|p|p.oid.as_str()).collect::<Vec<_>>(),[first.as_str(),old.as_str()]);
        assert_eq!(r.right.iter().map(|p|p.oid.as_str()).collect::<Vec<_>>(),[newfirst.as_str(),new.as_str()]);
        assert_eq!(r.left[0].stable_id,r.right[0].stable_id);assert_ne!(r.left[1].stable_id,r.right[1].stable_id);
        assert!(r.pairs.iter().any(|p|p.relation=="<"&&p.left_oid==old));assert!(r.pairs.iter().any(|p|p.relation==">"&&p.right_oid==new));
        assert!(matches!(c.call(query(&base,&base,&new,&new)),Reply::PatchRange(r) if r.left.is_empty()&&r.right.is_empty()));
        assert!(matches!(c.call(query(&new,&old,&base,&new)),Reply::Failure(_)));
        assert!(matches!(c.call(query("HEAD",&old,&base,&new)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(query(&new,&over,&base,&new)),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
        assert!(matches!(c.call(query(&over,&merge,&base,&new)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn switch_risk_pinned_detached_and_branch_with_staged_prefix_and_occupancy(){
    use gitdock_core::pb::SwitchRiskQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let cache=TempDir::new().unwrap();let linked=TempDir::new().unwrap();
        std::fs::write(dir.join("node"),b"old").unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","target"]);let target=oid(dir);
        git(dir,&["branch","target"]);git(dir,&["worktree","add",linked.path().to_str().unwrap(),"target"]);
        git(dir,&["rm","node"]);git(dir,&["commit","-qm","new"]);let head=oid(dir);
        std::fs::create_dir(dir.join("node")).unwrap();std::fs::write(dir.join("node/item"),b"staged").unwrap();
        git(dir,&["add","."]);std::fs::write(dir.join("node/item"),b"live unseen").unwrap();
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|name:&str,oid:&str|Action::SwitchRisk(SwitchRiskQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:oid.into(),local_branch:name.into()});
        let before=snapshot(dir);let linked_before=snapshot(linked.path());
        for (name,occupied) in [("",false),("target",true)]{
            let Reply::SwitchRisk(r)=c.call(q(name,&target))else{panic!("switch risk {name}")};
            assert_eq!(r.local_branch,name);assert_eq!(r.other_worktree_uses_branch,occupied);assert!(r.staged_path_prefix_overlap);
            let impact=r.impact.unwrap();assert_eq!(impact.paths.len(),1);assert_eq!(impact.overlap_count,0);assert!(!impact.worktree_inspected);
        }
        assert!(matches!(c.call(q("target","HEAD")),Reply::Failure(_)));assert!(matches!(c.call(q("refs/heads/target",&target)),Reply::Failure(_)));
        assert_unchanged(&before,dir);assert_unchanged(&linked_before,linked.path());
        git(dir,&["commit","-qm","moved"]);let before=snapshot(dir);
        assert!(matches!(c.call(q("",&target)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&before,dir);
        c.close_cleanly();
    }
}

#[test]
fn switch_risk_gd038_detached_branch_containment_both_formats(){
    use gitdock_core::pb::SwitchRiskQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let cache=TempDir::new().unwrap();
        std::fs::write(dir.join("focus"),b"base").unwrap();git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);
        let base=oid(dir);git(dir,&["checkout","--detach",&base]);git(dir,&["commit","--allow-empty","-qm","detached one"]);
        git(dir,&["commit","--allow-empty","-qm","detached two"]);let tip=oid(dir);
        std::fs::write(dir.join("focus"),b"staged").unwrap();git(dir,&["add","focus"]);std::fs::write(dir.join("focus"),b"dirty").unwrap();
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open detached")};
        let query=||Action::SwitchRisk(SwitchRiskQuery{tree_id:repo.tree_id.clone(),head_oid:tip.clone(),target_oid:base.clone(),local_branch:"main".into()});
        let before=snapshot(dir);
        let Reply::SwitchRisk(r)=c.call(query())else{panic!("uncontained")};
        assert!(r.leaving_detached_head&&r.detached_branch_reachability_verified&&!r.detached_count_truncated);
        assert_eq!(r.detached_uncontained_count,2);assert_unchanged(&before,dir);
        // Real canonical packed refs preserve the same uncontained result.
        git(dir,&["pack-refs","--all"]);let before=snapshot(dir);
        let Reply::SwitchRisk(r)=c.call(query())else{panic!("packed uncontained")};
        assert!(r.detached_branch_reachability_verified&&!r.detached_count_truncated);
        assert_eq!(r.detached_uncontained_count,2);assert_unchanged(&before,dir);
        // A later actual direct local branch contains the tip; fresh query
        // must not keep the older uncontained result even with same HEAD.
        git(dir,&["branch","kept",&tip]);let before=snapshot(dir);
        let Reply::SwitchRisk(r)=c.call(query())else{panic!("contained")};
        assert!(r.leaving_detached_head&&r.detached_branch_reachability_verified&&!r.detached_count_truncated);
        assert_eq!(r.detached_uncontained_count,0);assert_unchanged(&before,dir);
        git(dir,&["pack-refs","--all"]);let before=snapshot(dir);
        let Reply::SwitchRisk(r)=c.call(query())else{panic!("packed contained")};
        assert!(r.detached_branch_reachability_verified&&!r.detached_count_truncated);
        assert_eq!(r.detached_uncontained_count,0);assert_unchanged(&before,dir);
        let refuse=|c:&mut Client|{
            let before=snapshot(dir);
            match c.call(query()){
                Reply::SwitchRisk(v)=>assert!(!v.detached_branch_reachability_verified&&v.detached_uncontained_count==0&&!v.detached_count_truncated),
                Reply::Failure(_)=>(), // safe native rejection of malformed refs
                _=>panic!("uncertain branch observation"),
            }
            assert_unchanged(&before,dir);
        };
        let packed=dir.join(".git/packed-refs");let canonical=std::fs::read(&packed).unwrap();
        assert!(canonical.ends_with(b"\n"));std::fs::write(&packed,&canonical[..canonical.len()-1]).unwrap();
        refuse(&mut c);std::fs::write(&packed,&canonical).unwrap();
        git(dir,&["branch","loose",&tip]);let loose=dir.join(".git/refs/heads/loose");
        std::fs::write(&loose,tip.as_bytes()).unwrap();refuse(&mut c);
        std::fs::write(&loose,format!("{tip}\n")).unwrap();git(dir,&["branch","-D","loose"]);
        std::fs::create_dir_all(dir.join(".git/refs/heads")).unwrap();
        let lock=dir.join(".git/refs/heads/fixture.LOCK");
        std::fs::write(&lock,format!("{tip}\n")).unwrap();refuse(&mut c);std::fs::remove_file(&lock).unwrap();
        #[cfg(target_os="linux")]{
            let collision=dir.join(".git/refs/heads/KEPT");std::fs::write(&collision,format!("{tip}\n")).unwrap();
            refuse(&mut c);std::fs::remove_file(&collision).unwrap();
        }
        git(dir,&["config","remote.origin.promisor","true"]);refuse(&mut c);git(dir,&["config","--unset","remote.origin.promisor"]);
        let marker=dir.join(".git/objects/pack/fixture.promisor");std::fs::write(&marker,b"").unwrap();
        refuse(&mut c);std::fs::remove_file(&marker).unwrap();
        // A symbolic local alias is unsupported for this proof; no guessed
        // zero or nonzero count. No source data changes during observation.
        git(dir,&["symbolic-ref","refs/heads/alias","refs/heads/kept"]);let before=snapshot(dir);
        let Reply::SwitchRisk(r)=c.call(query())else{panic!("unknown alias")};
        assert!(r.leaving_detached_head&&!r.detached_branch_reachability_verified&&!r.detached_count_truncated);
        assert_eq!(r.detached_uncontained_count,0);assert_unchanged(&before,dir);
        c.close_cleanly();
    }
}

#[test]
fn config_overview_does_not_discover_source_includes_and_refuses_unsafe_config(){
    use gitdock_core::pb::LocalConfigQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["config","include.path","broken-include"]);
        std::fs::write(dir.join(".git/broken-include"),b"[user]\nname = harmless\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=||Action::LocalConfig(LocalConfigQuery{tree_id:repo.tree_id.clone()});
        // After opening, source Git discovery would now read and reject this.
        std::fs::write(dir.join(".git/broken-include"),b"this is invalid config syntax\n").unwrap();
        let before=snapshot(dir);
        let Reply::LocalConfig(meta)=c.call(query())else{panic!("must not discover includes")};
        assert_eq!(meta.name_count,1);assert_eq!(meta.include_count,1);assert_eq!(snapshot(dir),before);
        let config=dir.join(".git/config");let original=std::fs::read(&config).unwrap();
        for (bytes,code) in [(vec![b'x';64*1024+1],ErrorCode::ResourceLimit),(b"[user]\nname = a\0b\n".to_vec(),ErrorCode::Unsupported),
            (b"invalid syntax\n".to_vec(),ErrorCode::Unsupported)]{
            std::fs::write(&config,bytes).unwrap();let before=snapshot(dir);
            assert!(matches!(c.call(query()),Reply::Failure(f) if f.code==code as i32));
            assert_eq!(snapshot(dir),before);
        }
        std::fs::write(&config,&original).unwrap();
        #[cfg(unix)]{
            let target=dir.join("symlink-target");std::fs::rename(&config,&target).unwrap();
            std::os::unix::fs::symlink(&target,&config).unwrap();
            let before=snapshot(dir);assert!(matches!(c.call(query()),Reply::Failure(_)));assert_eq!(snapshot(dir),before);
            std::fs::remove_file(&config).unwrap();std::fs::rename(target,&config).unwrap();
        }
        c.close_cleanly();
    }
}

#[test]
fn signature_metadata_does_not_confuse_tag_prose_or_incomplete_markers(){
    use gitdock_core::pb::SignatureMetadataQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        let base=oid(dir);let mut tags=Vec::new();
        for message in ["-----BEGIN PGP SIGNATURE-----embedded text\n", "-----BEGIN SSH SIGNATURE-----\npartial\n",
            "-----BEGIN PGP SIGNATURE-----\nfake\n-----END SSH SIGNATURE-----\n","-----BEGIN SSH SIGNATURE-----\nfake\n-----END SSH SIGNATURE-----\nextra text\n"]{
            let raw=format!("object {base}\ntype commit\ntag prose\ntagger Fixture <private@example.invalid> 1 +0000\n\n{message}");
            std::fs::write(dir.join("tag-object"),raw).unwrap();
            tags.push(String::from_utf8(git(dir,&["hash-object","-w","-t","tag","tag-object"])).unwrap().trim().to_owned());
        }
        let tree=String::from_utf8(git(dir,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let raw=format!("tree {tree}\nparent {base}\nauthor Fixture <fixture@example.invalid> 1 +0000\ncommitter Fixture <fixture@example.invalid> 1 +0000\ngpgsig -----BEGIN SSH SIGNATURE-----\n incomplete\n\nfixture\n");
        std::fs::write(dir.join("commit-object"),raw).unwrap();
        let incomplete=String::from_utf8(git(dir,&["hash-object","-w","-t","commit","commit-object"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        for oid in tags{
            let Reply::SignatureMetadata(meta)=c.call(Action::SignatureMetadata(SignatureMetadataQuery{tree_id:repo.tree_id.clone(),oid}))else{panic!("tag metadata")};
            assert!(!meta.present&&meta.format_hint.is_empty());assert_eq!(meta.target_oid,base);
        }
        let Reply::SignatureMetadata(bad)=c.call(Action::SignatureMetadata(SignatureMetadataQuery{tree_id:repo.tree_id.clone(),oid:incomplete}))else{panic!("malformed commit envelope")};assert!(bad.present&&bad.object_hash_verified&&!bad.envelope_complete&&!bad.helper_executed);assert_eq!(bad.verification_state,"malformed_envelope");
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn patch_identity_rejects_forged_objects_and_gitlinks_and_handles_binary(){
    use gitdock_core::pb::{PatchEquivalenceQuery,PatchIdentityQuery,PatchRangeQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::write(dir.join(".gitattributes"),"image.bin -diff\ntext.txt diff=forbidden\n").unwrap();
        git(dir,&["add",".gitattributes"]);git(dir,&["commit","-qm","base"]);let base=oid(dir);
        let add=|binary: &[u8],text:&str| {
            std::fs::write(dir.join("image.bin"),binary).unwrap();
            std::fs::write(dir.join("text.txt"),text).unwrap();
            git(dir,&["add","image.bin","text.txt"]);git(dir,&["commit","-qm","change"]);oid(dir)
        };
        git(dir,&["checkout","-qb","left"]);let left=add(b"a\0b","hello world\n");
        git(dir,&["checkout","-qb","right",&base]);let right=add(b"a\0c","hello world\n");
        git(dir,&["checkout","-qb","same",&base]);let same=add(b"a\0b","hello   world\n");
        git(dir,&["checkout","-qb","text",&base]);let changed_text=add(b"a\0b","different text\n");
        git(dir,&["config","diff.forbidden.command","nonexistent-command"]);
        git(dir,&["config","diff.forbidden.textconv","nonexistent-textconv"]);
        git(dir,&["tag","-a","annotated","-m","tag",&left]);
        let tag=String::from_utf8(git(dir,&["rev-parse","annotated"])).unwrap().trim().to_owned();
        let blob=String::from_utf8(git(dir,&["rev-parse",&format!("{same}:image.bin")])).unwrap().trim().to_owned();
        git(dir,&["update-index","--add","--cacheinfo",&format!("160000,{blob},gitlink")]);
        git(dir,&["commit","-qm","gitlink"]);let link=oid(dir);
        // Valid compressed commit object bytes stored under the WRONG object name.
        // Git's ordinary reads need not rehash the object; patch queries must.
        let fake="1".repeat(left.len());
        let source=dir.join(".git/objects").join(&left[..2]).join(&left[2..]);
        let target=dir.join(".git/objects").join(&fake[..2]).join(&fake[2..]);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();std::fs::copy(source,target).unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let identity=|oid:&str|Action::PatchIdentity(PatchIdentityQuery{tree_id:repo.tree_id.clone(),oid:oid.into()});
        let cmp=|a:&str,b:&str|Action::PatchEquivalence(PatchEquivalenceQuery{tree_id:repo.tree_id.clone(),left_oid:a.into(),right_oid:b.into()});
        assert!(matches!(c.call(cmp(&left,&right)),Reply::PatchEquivalence(r) if !r.equivalent));
        assert!(matches!(c.call(cmp(&left,&same)),Reply::PatchEquivalence(r) if r.equivalent));
        assert!(matches!(c.call(cmp(&left,&changed_text)),Reply::PatchEquivalence(r) if !r.equivalent));
        assert!(matches!(c.call(identity(&tag)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(identity(&blob)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(identity(&fake)),Reply::Failure(_)));
        assert!(matches!(c.call(identity(&link)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        let range=|end:&str|Action::PatchRange(PatchRangeQuery{tree_id:repo.tree_id.clone(),left_base:end.into(),left_tip:end.into(),right_base:base.clone(),right_tip:base.clone()});
        assert!(matches!(c.call(range(&fake)),Reply::Failure(_)));
        let request=c.send(cmp(&left,&right));let cancel=c.send(Action::Cancel(Cancel{target_request_id:request}));
        let replies=[c.receive(),c.receive()];
        let ack=replies.iter().find(|r|r.request_id==cancel).expect("cancel acknowledgement");
        let Some(Reply::Cancel(ack))=&ack.result else{panic!("wrong cancellation acknowledgement")};
        assert_eq!(ack.target_request_id,request);
        let result=replies.iter().find(|r|r.request_id==request).expect("query result");
        if ack.accepted {assert!(matches!(&result.result,Some(Reply::Failure(f)) if f.code==ErrorCode::Canceled as i32));}
        else {assert!(matches!(&result.result,Some(Reply::PatchEquivalence(r)) if !r.equivalent));}
        assert!(matches!(c.call(identity(&left)),Reply::PatchIdentity(_)));
        assert_eq!(snapshot(dir),before);
        // A valid compressed blob under an incorrect loose object name
        // also must fail, including if it happens to have the same byte size.
        let other=String::from_utf8(git(dir,&["rev-parse",&format!("{right}:image.bin")])).unwrap().trim().to_owned();
        let object=|id:&str|dir.join(".git/objects").join(&id[..2]).join(&id[2..]);
        support::remove_fixture_loose(&d,&blob).unwrap();std::fs::copy(object(&other),object(&blob)).unwrap();
        let damaged=snapshot(dir);
        assert!(matches!(c.call(identity(&left)),Reply::Failure(_)));
        assert_eq!(snapshot(dir),damaged);c.close_cleanly();
    }
}

#[test]
fn draft_edge_guards_reject_dangling_refs_aliases_bad_tree_types_and_external_config(){
    use gitdock_core::pb::{TagDraftQuery,ResetRiskQuery,SwitchRiskQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let cache=TempDir::new().unwrap();
        git(dir,&["commit","--allow-empty","-qm","base"]);let head=oid(dir);
        git(dir,&["symbolic-ref","refs/tags/dangling","refs/tags/missing"]);
        git(dir,&["symbolic-ref","refs/tags/nested/broken","refs/tags/missing"]);
        git(dir,&["symbolic-ref","refs/heads/alias","refs/heads/main"]);
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let tag=|name:&str|Action::TagDraft(TagDraftQuery{tree_id:repo.tree_id.clone(),target_oid:head.clone(),name:name.into(),annotated:false,message:String::new()});
        let before=snapshot(dir);
        for name in ["dangling","nested","dangling/child"]{
            assert!(matches!(c.call(tag(name)),Reply::Failure(_)),"unsafe free name: {name}");
        }
        assert!(matches!(c.call(Action::SwitchRisk(SwitchRiskQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:head.clone(),local_branch:"alias".into()})),Reply::Failure(_)));
        assert_unchanged(&before,dir);
        // Construct an invalid tree in the disposable fixture: regular mode
        // claims a blob but references a commit object. No source user repo.
        let mut bytes=b"100644 invalid\0".to_vec();
        for i in (0..head.len()).step_by(2){bytes.push(u8::from_str_radix(&head[i..i+2],16).unwrap());}
        let mut child=Command::new(executable()).current_dir(dir).args(["hash-object","--literally","-t","tree","-w","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        let out=child.wait_with_output().unwrap();assert!(out.status.success());
        let tree=String::from_utf8(out.stdout).unwrap().trim().to_string();
        let bad=String::from_utf8(git(dir,&["commit-tree",&tree,"-m","bad tree fixture"])).unwrap().trim().to_string();
        let reset=|target:&str|Action::ResetRisk(ResetRiskQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:target.into()});
        let before=snapshot(dir);assert!(matches!(c.call(reset(&bad)),Reply::Failure(_)));assert_unchanged(&before,dir);
        // After open, add an include directive; drafts reject before source Git
        // is invoked, rather than parsing the malformed external config.
        std::fs::write(dir.join("bad-config"),b"this is not valid git configuration\n").unwrap();
        git(dir,&["config","--local","include.path","../bad-config"]);
        let before=snapshot(dir);
        assert!(matches!(c.call(tag("fresh")),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert!(matches!(c.call(reset(&head)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert!(matches!(c.call(Action::SwitchRisk(SwitchRiskQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:head.clone(),local_branch:String::new()})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_unchanged(&before,dir);c.close_cleanly();
    }
}

#[test]
fn direct_alias_metadata_never_executes_or_discloses_values(){
    use gitdock_core::pb::LocalConfigQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["config","--add","alias.inspect","!echo private-command > forbidden-alias-ran"]);
        git(dir,&["config","--add","alias.inspect",""]);
        git(dir,&["config","--add","alias.inspect","status -- private-path"]);
        git(dir,&["config","alias.private-uri/meta.x","private-value"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let mut cfg=std::fs::read(dir.join(".git/config")).unwrap();
        cfg.extend_from_slice(b"\n[include]\npath = invalid-include\n");
        std::fs::write(dir.join(".git/config"),cfg).unwrap();
        std::fs::write(dir.join(".git/invalid-include"),b"[bad\n").unwrap();
        let before=snapshot(dir);let query=||Action::AliasConfig(LocalConfigQuery{tree_id:repo.tree_id.clone()});
        let Reply::AliasConfig(meta)=c.call(query())else{panic!("alias metadata")};
        assert_eq!((meta.aliases.len(),meta.include_count),(2,1));
        let row=&meta.aliases[0];assert_eq!((&*row.display_name,row.definitions,row.empty_count,row.shell_like_count),("inspect",3,1,1));
        assert_eq!(meta.aliases[1].display_name,"[名称已隐藏]");
        assert!(!meta.encode_to_vec().windows(8).any(|s|s==b"private-"));
        assert!(!dir.join("forbidden-alias-ran").exists());assert_eq!(snapshot(dir),before);
        std::fs::write(dir.join(".git/config.lock"),b"fixture lock").unwrap();
        let before=snapshot(dir);assert!(matches!(c.call(query()),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn last_modified_directory_uses_fixed_commit_history(){
    use gitdock_core::pb::LastModifiedQuery;
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();
        std::fs::create_dir_all(p.join("src/nested")).unwrap();
        std::fs::write(p.join("src/a.txt"),"one").unwrap();std::fs::write(p.join("src/nested/b.txt"),"two").unwrap();
        git(p,&["add","."]);git(p,&["commit","-qm","one"]);let first=oid(p);
        std::fs::write(p.join("src/a.txt"),"three").unwrap();git(p,&["commit","-qam","two"]);let second=oid(p);
        std::fs::write(p.join("src/nested/b.txt"),"live").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let before=snapshot(p);
        let q=LastModifiedQuery{tree_id:repo.tree_id,oid:second.clone(),directory:b"src".to_vec(),recursive:true,directories:false};
        let Reply::LastModified(res)=c.call(Action::LastModified(q.clone()))else{panic!("last modified")};
        assert_eq!(res.rows.len(),2);
        assert!(res.rows.iter().any(|x|x.path_key==b"src/a.txt"&&x.revision.as_ref().unwrap().oid==second));
        assert!(res.rows.iter().any(|x|x.path_key==b"src/nested/b.txt"&&x.revision.as_ref().unwrap().oid==first));
        let Reply::LastModified(res)=c.call(Action::LastModified(LastModifiedQuery{recursive:false,..q.clone()}))else{panic!("direct")};assert_eq!(res.rows.len(),1);
        let Reply::LastModified(res)=c.call(Action::LastModified(LastModifiedQuery{directory:b"absent".to_vec(),..q}))else{panic!("absent")};assert!(res.path_missing);
        assert_unchanged(&before,p);
    }
}

#[test]
fn historical_changes_filters_deletions_and_preserves_parent(){
    use gitdock_core::pb::HistoricalChangesQuery;
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();std::fs::write(p.join("deleted"),"before").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","one"]);let parent=oid(p);
        git(p,&["rm","deleted"]);std::fs::write(p.join("added"),"after").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","two"]);let tip=oid(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=HistoricalChangesQuery{tree_id:repo.tree_id,oid:tip.clone(),path:vec![],limit:2,deletions_only:true};
        let Reply::HistoricalChanges(r)=c.call(Action::HistoricalChanges(q.clone()))else{panic!("deleted history")};
        assert_eq!(r.rows.len(),1);assert_eq!(r.rows[0].parent_oid,parent);assert_eq!(r.rows[0].commit_oid,tip);assert_eq!(r.rows[0].path_key,b"deleted");
        let Reply::HistoricalChanges(r)=c.call(Action::HistoricalChanges(HistoricalChangesQuery{deletions_only:false,..q}))else{panic!("full history")};assert_eq!(r.rows.len(),3);
        assert_unchanged(&before,p);
    }
}

#[test]
fn direct_maintenance_registration_metadata_is_bounded_and_redacted(){
    use gitdock_core::pb::LocalConfigQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);
        for value in ["private-directory with space","private-directory with space",""]{
            git(dir,&["config","--local","--add","maintenance.repo",value]);
        }
        git(dir,&["config","--local","maintenance.auto","false"]);
        git(dir,&["config","--local","maintenance.strategy","private-strategy"]);
        git(dir,&["config","--local","maintenance.commit-graph.enabled","true"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);let q=||Action::MaintenanceConfig(LocalConfigQuery{tree_id:repo.tree_id.clone()});
        let Reply::MaintenanceConfig(m)=c.call(q())else{panic!("maintenance metadata")};
        assert_eq!((m.registration_count,m.empty_registration_count,m.duplicate_registration_count,m.auto_count,m.strategy_count,m.task_setting_count),(3,1,1,1,1,1));
        assert!(!m.encode_to_vec().windows(8).any(|s|s==b"private-"));
        assert_eq!(snapshot(dir),before);
        std::fs::write(dir.join(".git/config.lock"),b"fixture").unwrap();
        let before=snapshot(dir);assert!(matches!(c.call(q()),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn cherry_review_marks_equivalent_and_unapplied_in_real_branch_order(){
    use gitdock_core::pb::CherryReviewQuery;
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let p=r.path();
        git(p,&["commit","--allow-empty","-qm","base"]);git(p,&["branch","feature"]);
        std::fs::write(p.join("same"),"same patch").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","upstream applied"]);let upstream=oid(p);
        git(p,&["switch","-q","feature"]);std::fs::write(p.join("same"),"same patch").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","equivalent different ID"]);let eq=oid(p);assert_ne!(eq,upstream);
        std::fs::write(p.join("new"),"new patch").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","new feature"]);let target=oid(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=CherryReviewQuery{tree_id:repo.tree_id,upstream_oid:upstream.clone(),target_oid:target.clone()};
        let Reply::CherryReview(r)=c.call(Action::CherryReview(q.clone()))else{panic!("cherry")};assert_eq!(r.rows.len(),2);
        assert_eq!((&r.rows[0].oid,r.rows[0].equivalent),(&eq,true));assert_eq!((&r.rows[1].oid,r.rows[1].equivalent),(&target,false));
        let Reply::CherryReview(r)=c.call(Action::CherryReview(CherryReviewQuery{upstream_oid:target,..q}))else{panic!("empty")};assert!(r.rows.is_empty());
        assert_unchanged(&before,p);
    }
}

#[test]
fn reachable_name_preserves_objects_order_tag_filter_and_unreachable(){
    use gitdock_core::pb::ExactRefQuery;
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let p=r.path();git(p,&["commit","--allow-empty","-qm","base"]);let base=oid(p);
        git(p,&["commit","--allow-empty","-qm","tip"]);let tip=oid(p);git(p,&["tag","v-tip"]);
        // An unreferenced root object has no reachable ref name.
        let tree=String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let orphan=String::from_utf8(git(p,&["commit-tree",&tree,"-m","orphan"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=ExactRefQuery{tree_id:repo.tree_id,inputs:vec![base.clone(),orphan.clone(),tip.clone()],reachable:true,tags_only:true};
        let Reply::ExactRefs(r)=c.call(Action::ExactRefs(q))else{panic!("name-rev")};
        assert_eq!(r.rows.len(),3);assert_eq!(r.rows[0].input,base);assert!(r.rows[0].reachable_name.contains("v-tip"));assert_eq!(r.rows[0].distance,1);
        assert_eq!(r.rows[1].input,orphan);assert_eq!(r.rows[1].reachable_name,"");
        assert_eq!(r.rows[2].input,tip);assert!(r.rows[2].reachable_name.contains("v-tip"));assert_eq!(r.rows[2].distance,0);
        assert_unchanged(&before,p);
    }
}

#[test]
fn range_diff_returns_changed_pair_and_bounded_interdiff(){
    use gitdock_core::pb::PatchRangeQuery;
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let p=r.path();git(p,&["commit","--allow-empty","-qm","base"]);let base=oid(p);git(p,&["branch","new"]);
        let old_text=(0..25).map(|i|format!("shared line {i}\n")).collect::<String>();
        std::fs::write(p.join("file"),&old_text).unwrap();git(p,&["add","."]);git(p,&["commit","-qm","same subject"]);let left=oid(p);
        git(p,&["switch","-q","new"]);std::fs::write(p.join("file"),old_text.replace("shared line 12","updated line 12")).unwrap();
        git(p,&["add","."]);git(p,&["commit","-qm","same subject"]);let right=oid(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=PatchRangeQuery{tree_id:repo.tree_id,left_base:base.clone(),left_tip:left.clone(),right_base:base,right_tip:right.clone()};
        let Reply::PatchRange(r)=c.call(Action::PatchRange(q))else{panic!("range diff")};
        assert_eq!(r.pairs.len(),1);let row=&r.pairs[0];assert_eq!(row.relation,"!");assert_eq!(row.left_oid,left);assert_eq!(row.right_oid,right);
        assert!(row.difference.iter().any(|s|s.contains("updated line 12")));
        assert_unchanged(&before,p);
    }
}

#[test]
fn config_draft_validates_local_scope_metadata_without_writes_or_alias_execution(){
    use gitdock_core::pb::ConfigDraftQuery;
    // Test actual fixture values; the permitted tree_id can contain /private
    // on macOS, so generic path words are not secret sentinels.
    const EMAIL_MARKER:&str="gdprivacy-config-email-x7m4";
    const COMMAND_MARKER:&str="gdprivacy-config-command-x7m4";
    let assert_redacted=|m:&gitdock_core::pb::ConfigDraftPreview,marker:&str|{
        assert!(!m.encode_to_vec().windows(marker.len()).any(|b|b==marker.as_bytes()),"config draft echoed sensitive fixture marker");
    };
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["config","--add","pull.rebase","false"]);git(dir,&["config","--add","pull.rebase","true"]);
        git(dir,&["config","alias.loop","future"]);git(dir,&["config","alias.external",&format!("!echo {COMMAND_MARKER} > forbidden-config-ran")]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|target,alias:&str,candidate:&str,remove|Action::ConfigDraft(ConfigDraftQuery{tree_id:repo.tree_id.clone(),target,alias_name:alias.into(),candidate:candidate.into(),remove,explicitly_compare_direct_boolean:false,previous_observation_request_id:0});
        let before=snapshot(dir);
        let Reply::ConfigDraft(m)=c.call(q(1,"","false",false))else{panic!("config draft")};
        assert_eq!((m.current_count,m.current_empty_count,m.planned_count),(2,0,1));
        let Reply::ConfigDraft(m)=c.call(q(1,"","",true))else{panic!("remove draft")};assert_eq!(m.planned_count,0);
        for action in [q(1,"","not-bool",false),q(2,"","bad\nname",false),q(3,"","no-email",false),q(5,"bad.key","status",false),q(1,"","false",true)]{
            assert!(matches!(c.call(action),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        let Reply::ConfigDraft(m)=c.call(q(3,"",&format!("{EMAIL_MARKER}@example.invalid"),false))else{panic!("email draft")};
        assert_redacted(&m,EMAIL_MARKER);
        let Reply::ConfigDraft(m)=c.call(q(5,"future","loop --oneline",false))else{panic!("cycle")};assert!(m.alias_cycle_possible);
        let Reply::ConfigDraft(m)=c.call(q(5,"newalias","external",false))else{panic!("shell")};assert!(m.alias_shell_like);assert_redacted(&m,COMMAND_MARKER);
        let Reply::ConfigDraft(m)=c.call(q(5,"newalias",&format!("!echo {COMMAND_MARKER}"),false))else{panic!("shell")};assert!(m.alias_shell_like);
        assert_redacted(&m,COMMAND_MARKER);assert!(!dir.join("forbidden-config-ran").exists());
        assert_eq!(snapshot(dir),before);
        git(dir,&["config","--unset-all","pull.rebase"]);
        let changed=snapshot(dir);let Reply::ConfigDraft(m)=c.call(q(1,"","true",false))else{panic!("changed count")};assert_eq!(m.current_count,0);assert_eq!(snapshot(dir),changed);
        std::fs::write(dir.join(".git/config.lock"),b"fixture").unwrap();let before=snapshot(dir);
        assert!(matches!(c.call(q(1,"","true",false)),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn detail_merge_parent_switch_keeps_selected_commit_and_exact_status(){
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let p=r.path();std::fs::write(p.join("base"),"base\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);let root=oid(p);
        git(p,&["branch","side"]);std::fs::write(p.join("left"),"left\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","left"]);let left=oid(p);
        git(p,&["switch","-q","side"]);std::fs::write(p.join("right"),"right\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","right"]);let right=oid(p);
        git(p,&["switch","-q","main"]);git(p,&["merge","--no-ff","-qm","merge","side"]);let tip=oid(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        for (base,path) in [(&left,b"right".as_slice()),(&right,b"left".as_slice())]{
            let Reply::Detail(v)=c.call(Action::Detail(Detail{tree_id:repo.tree_id.clone(),oid:tip.clone(),base_oid:base.clone()}))else{panic!("detail")};
            assert_eq!(v.revision.unwrap().oid,tip);assert_eq!(v.base_oid,*base);assert_eq!(v.files.len(),1);assert_eq!(v.files[0].path_key,path);assert_eq!(v.files[0].status,"A");assert_eq!(v.files[0].added,1);
        }
        let Reply::Detail(v)=c.call(Action::Detail(Detail{tree_id:repo.tree_id,oid:root,base_oid:String::new()}))else{panic!("root detail")};
        assert!(v.base_oid.is_empty());assert_eq!(v.files[0].status,"A");assert_unchanged(&before,p);
    }
}

#[test]
fn repository_structure_real_dispatch_keeps_worker_alive_and_context_unchanged(){
    use gitdock_core::pb::RepositoryStructureQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let linked=TempDir::new().unwrap();
        std::fs::write(d.path().join("source.txt"),b"fixture\n").unwrap();
        git(d.path(),&["add","--","source.txt"]);git(d.path(),&["commit","-qm","base"]);
        git(d.path(),&["worktree","add","-qb","structure-linked",linked.path().to_str().unwrap(),"HEAD"]);
        let before=snapshot(d.path());let linked_before=snapshot(linked.path());
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(d.path(),true)else{panic!("open")};
        let mut q=RepositoryStructureQuery{tree_id:repo.tree_id.clone(),include_worktrees:true,selected_path_key:Vec::new(),trust_selected:false,capture_probe_receipt:false,..Default::default()};
        let Reply::RepositoryStructure(first)=c.call(Action::RepositoryStructure(q.clone()))else{panic!("structure")};
        let rows=first.associated.as_ref().unwrap();q.selected_path_key=rows.entries.iter().find(|e|e.branch=="refs/heads/structure-linked").unwrap().path_key.clone();
        q.trust_selected=true;
        let Reply::RepositoryStructure(second)=c.call(Action::RepositoryStructure(q))else{panic!("linked structure")};
        assert!(second.linked&&second.observed_tree_id!=first.observed_tree_id&&second.index_path!=first.index_path);
        assert_eq!(second.common_dir,first.common_dir);assert_eq!(second.object_dir,first.object_dir);
        let Reply::History(history)=c.call(Action::History(History{tree_id:repo.tree_id.clone(),scope:String::new(),offset:0,limit:10,index_id:0}))else{panic!("current context lost")};
        assert_eq!(history.tree_id,repo.tree_id);assert_eq!(snapshot(d.path()),before);assert_eq!(snapshot(linked.path()),linked_before);
        c.close_cleanly();
    }
}

#[test]
fn remote_review_observes_real_local_remote_fetch_prune_divergence_and_staleness(){
    use gitdock_core::pb::RemoteReviewQuery;
    const REMOTE_MARKER:&str="gdprivacy-local-remote-v6k9";
    let assert_redacted=|m:&gitdock_core::pb::RemoteReview|{
        assert!(!m.encode_to_vec().windows(REMOTE_MARKER.len()).any(|b|b==REMOTE_MARKER.as_bytes()),"remote review echoed private fixture address");
    };
    for format in ["sha1","sha256"]{
        // Network-free integration fixture: all mutation is confined to these
        // independently created disposable repositories; product IPC only reads.
        let source=workspace_fixture(format);let dir=source.path();
        let peer=workspace_fixture(format);let p=peer.path();
        let bare_home=TempDir::new().unwrap();let bare=bare_home.path().join(format!("{REMOTE_MARKER} local remote.git"));
        std::fs::create_dir(&bare).unwrap();
        git(&bare,&["init","-q","--template=","--bare","-b","main",&format!("--object-format={format}")]);
        git(&bare,&["config","maintenance.auto","false"]);git(&bare,&["config","gc.auto","0"]);git(&bare,&["config","receive.autogc","false"]);
        let location=bare.to_str().unwrap();
        git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["remote","add","origin",location]);git(dir,&["-c","protocol.file.allow=always","push","--set-upstream","origin","main"]);
        git(p,&["remote","add","origin",location]);git(p,&["-c","protocol.file.allow=always","fetch","origin"]);
        git(p,&["checkout","-q","-B","main","refs/remotes/origin/main"]);
        for _ in 0..2 {git(dir,&["commit","--allow-empty","-qm","local"]); }
        for _ in 0..3 {git(p,&["commit","--allow-empty","-qm","peer"]); }
        git(p,&["-c","protocol.file.allow=always","push","origin","main"]);
        git(p,&["-c","protocol.file.allow=always","push","origin","HEAD:refs/heads/temporary"]);
        git(dir,&["-c","protocol.file.allow=always","fetch","origin"]);
        // Real non-fast-forward rejection, not a simulated response.
        let mut reject=Command::new(executable());
        for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){reject.env_remove(key);}}
        let rejected=reject.current_dir(dir).args(["-c","protocol.file.allow=always","-c","maintenance.auto=false","-c","gc.auto=0","push","origin","main"])
            .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("LC_ALL","C").output().unwrap();
        assert!(!rejected.status.success());
        let reason=String::from_utf8_lossy(&rejected.stderr);assert!(reason.contains("non-fast-forward")||reason.contains("fetch first"),"expected a real non-fast-forward rejection");
        std::fs::write(dir.join("untracked-local.txt"),b"do not touch").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=|prior:&str|Action::RemoteReview(RemoteReviewQuery{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:prior.into()});
        let before=snapshot(dir);let remote_before=snapshot(&bare);
        let Reply::RemoteReview(first)=c.call(query(""))else{panic!("first remote review")};
        assert!(first.refs_known&&first.conventional_fetch_mapping&&first.graph_known&&!first.snapshot_changed);
        assert_eq!((first.ahead,first.behind),(2,3));assert_eq!(first.configured_dependency_count,1);
        assert_eq!(first.local_branch_dependencies,["refs/heads/main"]);assert_eq!(first.upstream_ref,"refs/remotes/origin/main");
        assert!(first.tips.iter().any(|t|t.display_ref=="refs/remotes/origin/temporary"));
        assert_redacted(&first);
        assert_eq!(snapshot(dir),before);assert_eq!(snapshot(&bare),remote_before);
        git(p,&["commit","--allow-empty","-qm","peer advanced"]);
        git(p,&["-c","protocol.file.allow=always","push","origin","main",":refs/heads/temporary"]);
        let remote_before=snapshot(&bare);let before=snapshot(dir);
        let Reply::RemoteReview(still_local)=c.call(query(&first.observed_upstream_oid))else{panic!("still local")};
        assert_redacted(&still_local);assert!(!still_local.snapshot_changed);assert_eq!(still_local.observed_upstream_oid,first.observed_upstream_oid);
        assert_eq!(snapshot(dir),before);assert_eq!(snapshot(&bare),remote_before);
        // A test-authorized local fetch updates only local tracking refs; the
        // existing IPC context must detect the new snapshot without rewriting it.
        git(dir,&["-c","protocol.file.allow=always","fetch","--prune","origin"]);
        assert_eq!(std::fs::read(dir.join("untracked-local.txt")).unwrap(),b"do not touch");
        let before=snapshot(dir);let remote_before=snapshot(&bare);
        let Reply::RemoteReview(next)=c.call(query(&first.observed_upstream_oid))else{panic!("next review")};
        assert_redacted(&next);assert!(next.graph_known&&next.snapshot_changed);assert_eq!((next.ahead,next.behind),(2,4));
        assert!(!next.tips.iter().any(|t|t.display_ref=="refs/remotes/origin/temporary"));
        assert_eq!(next.head_oid,first.head_oid);assert_eq!(snapshot(dir),before);assert_eq!(snapshot(&bare),remote_before);
        git(dir,&["config","--add","remote.origin.fetch","+refs/tags/*:refs/tags/*"]);
        let before=snapshot(dir);let Reply::RemoteReview(ambiguous)=c.call(query(&next.observed_upstream_oid))else{panic!("mapping review")};
        assert_redacted(&ambiguous);assert!(!ambiguous.conventional_fetch_mapping&&!ambiguous.graph_known&&ambiguous.snapshot_changed);
        assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn private_diff3_reuses_only_exact_observed_record_and_generates_merge_draft(){
    use gitdock_core::pb::{MergeConflictQuery,MergePreviewQuery,MergeMessageQuery,MergePreviewStatus};
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let p=r.path();
        std::fs::write(p.join("f"),"base\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);let base=oid(p);
        git(p,&["branch","source"]);std::fs::write(p.join("f"),"target\n").unwrap();git(p,&["commit","-qam","target"]);let left=oid(p);
        git(p,&["switch","-q","source"]);std::fs::write(p.join("f"),"source\n").unwrap();git(p,&["commit","-qam","source"]);let right=oid(p);
        git(p,&["switch","-q","main"]);git(p,&["config","rerere.enabled","true"]);
        // Test-only actual conflict in the disposable repository. Use an
        // ordinary empty config file (not a Windows device name) and prove
        // all three native conflict stages before recording a resolution.
        let isolated=TempDir::new().unwrap();let global=isolated.path().join("empty-global");std::fs::write(&global,b"").unwrap();
        let mut cmd=Command::new(executable());
        for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(key);}}
        let status=cmd.current_dir(p).args(["-c","maintenance.auto=false","-c","gc.auto=0","merge","--no-ff","source"])
            .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",&global).output().unwrap();
        assert_eq!(status.status.code(),Some(1),"{fmt} native fixture merge did not report conflict");
        let expected_stages=[&base,&left,&right].into_iter().enumerate().flat_map(|(i,commit)|{
            let member=String::from_utf8(git(p,&["rev-parse",&format!("{commit}:f")])).unwrap();
            format!("100644 {} {}\tf\0",member.trim(),i+1).into_bytes()
        }).collect::<Vec<_>>();
        assert_eq!(git(p,&["ls-files","--unmerged","-z","--","f"]),expected_stages,"{fmt} actual fixture conflict stages differ");
        std::fs::write(p.join("f"),"verified historic resolution\n").unwrap();git(p,&["rerere"]);git(p,&["merge","--abort"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let preview=MergePreviewQuery{tree_id:repo.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),..Default::default()};
        let reply=c.call(Action::MergePreview(preview.clone()));
        let Reply::MergePreview(observed)=reply else{panic!("{fmt} actual native merge preview refused: {reply:?}")};
        assert_eq!(observed.status,MergePreviewStatus::MergePreviewConflict as i32,"{fmt} actual preview not conflict: {observed:?}");
        assert_eq!(observed.base_oid,base,"{fmt} actual base differs");
        assert!(observed.entries.iter().any(|entry|entry.path_key==b"f"),"{fmt} native conflict preview lacks expected exact path: {observed:?}");
        let q=MergeConflictQuery{tree_id:repo.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),base_oid:base.clone(),path_key:b"f".to_vec(),..Default::default()};
        let reply=c.call(Action::MergeConflict(q.clone()));
        let Reply::MergeConflict(sides)=reply else{panic!("{fmt} exact conflict-side query refused after verified preview: {reply:?}")};
        let q=MergeConflictQuery{expected_base_blob:sides.sides[0].object_oid.clone(),expected_left_blob:sides.sides[1].object_oid.clone(),expected_right_blob:sides.sides[2].object_oid.clone(),..q};
        let Reply::ThreeWayFile(sim)=c.call(Action::ThreeWayFile(q.clone()))else{panic!("diff3")};
        assert_eq!(sim.conflicts,1);assert!(sim.reuse.is_none());assert!(sim.lines.iter().any(|v|v.text.contains("TARGET")));assert!(sim.lines.iter().any(|v|v.text=="source"));
        let Reply::ThreeWayFile(sim)=c.call(Action::ThreeWayFile(MergeConflictQuery{include_reuse:true,..q.clone()}))else{panic!("reuse")};
        let hit=sim.reuse.unwrap();assert_eq!(hit.status,"matched");assert!(hit.lines.iter().any(|v|v.text=="verified historic resolution"));
        for (preference,text) in [(gitdock_core::pb::ConflictPreference::Target,"target"),(gitdock_core::pb::ConflictPreference::Source,"source")]{
            let Reply::ThreeWayFile(v)=c.call(Action::ThreeWayFile(MergeConflictQuery{preference:preference as i32,..q.clone()}))else{panic!("favored")};
            assert_eq!(v.conflicts,0);assert_eq!(v.original_conflicts,1);assert_eq!(v.lines[0].text,text);
        }
        let bad=MergeConflictQuery{expected_base_blob:"0".repeat(base.len()),..q};assert!(matches!(c.call(Action::ThreeWayFile(bad)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::MergeMessage(draft)=c.call(Action::MergeMessage(MergeMessageQuery{tree_id:repo.tree_id,left_oid:left,right_oid:right.clone(),base_oid:base,..Default::default()}))else{panic!("draft")};assert_eq!(draft.sources.len(),1);assert_eq!(draft.sources[0].oid,right);assert!(draft.text.contains("source"));
        assert_unchanged(&before,p);
    }
}

#[test]
fn remote_endpoint_drafts_validate_direction_and_never_echo_or_change_addresses(){
    use gitdock_core::pb::RemoteEndpointDraftQuery;
    const ENDPOINT_MARKER:&str="gdprivacy-endpoint-y8n5";
    let assert_redacted=|m:&gitdock_core::pb::RemoteEndpointDraft|{
        assert!(!m.encode_to_vec().windows(ENDPOINT_MARKER.len()).any(|b|b==ENDPOINT_MARKER.as_bytes()),"remote endpoint draft echoed private fixture address");
    };
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["remote","add","origin",&format!("https://{ENDPOINT_MARKER}-existing.example.invalid/repo")]);
        git(dir,&["config","--add","remote.origin.url",&format!("https://{ENDPOINT_MARKER}-second.example.invalid/repo")]);
        git(dir,&["config","branch.main.remote","origin"]);git(dir,&["config","branch.main.merge","refs/heads/main"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|remote:&str,operation,candidate:&str|Action::RemoteEndpointDraft(RemoteEndpointDraftQuery{tree_id:repo.tree_id.clone(),remote_name:remote.into(),operation,candidate:candidate.into(),verify_private_candidate:true});
        let before=snapshot(dir);
        let Reply::RemoteEndpointDraft(push)=c.call(q("origin",2,&format!("https://{ENDPOINT_MARKER}-proposed.example.invalid/repo")))else{panic!("push draft")};
        assert_eq!((push.direct_fetch_count,push.direct_push_count,push.planned_fetch_count,push.planned_push_count),(2,0,2,1));
        assert_eq!(push.candidate_transport,"https");assert_eq!(push.configured_branch_dependencies,1);assert!(push.native_direct_candidate_verified);assert_eq!(push.direct_fetch_dependency_refs,["refs/heads/main"]);
        assert_redacted(&push);
        let proposed=dir.join(format!("{ENDPOINT_MARKER} path with spaces"));
        let Reply::RemoteEndpointDraft(fetch)=c.call(q("origin",1,proposed.to_str().unwrap()))else{panic!("fetch draft")};
        assert_redacted(&fetch);assert_eq!((fetch.planned_fetch_count,fetch.planned_push_count),(1,0));assert_eq!(fetch.candidate_transport,"local");
        let Reply::RemoteEndpointDraft(remove)=c.call(q("origin",4,""))else{panic!("remote removal draft")};
        assert_redacted(&remove);assert_eq!((remove.planned_fetch_count,remove.planned_push_count,remove.configured_branch_dependencies),(0,0,1));
        assert_eq!(remove.direct_remote_keys,3);assert!(remove.native_direct_candidate_verified);assert_eq!(remove.direct_fetch_dependency_refs,["refs/heads/main"]);
        for candidate in ["https://user:secret@example.invalid/repo","https://example.invalid/repo?secret=private","ext::echo forbidden","file://remotehost/repo","https://-invalid.example/repo","https://example.invalid:0/repo","https://example.invalid/repo\nmore","../relative-repo"]{
            assert!(matches!(c.call(q("origin",2,candidate)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        assert!(matches!(c.call(q("origin",3,"https://example.invalid/repo")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(q("missing",4,"")),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),before);
        git(dir,&["config","--add","remote.origin.pushurl",&format!("https://{ENDPOINT_MARKER}-push.example.invalid/repo")]);
        let before=snapshot(dir);let Reply::RemoteEndpointDraft(remove_push)=c.call(q("origin",3,""))else{panic!("push override removal")};
        assert_redacted(&remove_push);assert_eq!((remove_push.direct_push_count,remove_push.planned_fetch_count,remove_push.planned_push_count),(1,2,0));assert_eq!(snapshot(dir),before);
        git(dir,&["config","branch.other.pushRemote","origin"]);git(dir,&["config","remote.pushDefault","origin"]);
        let before=snapshot(dir);let Reply::RemoteEndpointDraft(impact)=c.call(q("origin",4,""))else{panic!("native dependency candidate")};assert_eq!(impact.direct_push_dependency_refs,["refs/heads/other"]);assert!(impact.direct_push_default_dependency&&impact.native_direct_candidate_verified);assert_eq!(snapshot(dir),before);
        git(dir,&["config","remote.origin.other.url","https://unrelated.example.invalid/r"]);let before=snapshot(dir);assert!(matches!(c.call(q("origin",4,"")),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));assert_eq!(snapshot(dir),before);git(dir,&["config","--remove-section","remote.origin.other"]);
        git(dir,&["config","include.path","never-read"]);let before=snapshot(dir);assert!(matches!(c.call(q("origin",4,"")),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));assert_eq!(snapshot(dir),before);git(dir,&["config","--unset-all","include.path"]);
        std::fs::write(dir.join(".git/config.lock"),b"fixture").unwrap();let before=snapshot(dir);
        assert!(matches!(c.call(q("origin",4,"")),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}

#[test]
fn gd091_actual_damaged_mail_preserves_recovered_parts_and_halts_import_both_formats(){
    use gitdock_core::pb::{PatchInputQuery,PatchInputMode,MailParseReason as Why,MailTransferCheck as Transfer};
    use std::io::Write;
    fn encode_base64(raw:&[u8])->Vec<u8>{const ALPHABET:&[u8]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";let mut out=Vec::new();for chunk in raw.chunks(3){let a=chunk[0]as usize;let b=chunk.get(1).copied().unwrap_or(0)as usize;let c=chunk.get(2).copied().unwrap_or(0)as usize;out.extend_from_slice(&[ALPHABET[a>>2],ALPHABET[(a&3)*16+(b>>4)],if chunk.len()>1{ALPHABET[(b&15)*4+(c>>6)]}else{b'='},if chunk.len()>2{ALPHABET[c&63]}else{b'='}]);}out}
    fn native_mail(raw:&[u8])->(Vec<u8>,Vec<u8>){
        let d=TempDir::new().unwrap();let mut cmd=Command::new(executable());cmd.current_dir(d.path()).args(["mailinfo","message.output","patch.output"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
        cmd.env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",d.path().join("empty-global"));std::fs::write(d.path().join("empty-global"),b"").unwrap();
        let mut child=cmd.spawn().unwrap();child.stdin.take().unwrap().write_all(raw).unwrap();let out=child.wait_with_output().unwrap();assert!(out.status.success(),"actual native mailinfo fixture exit: {:?}",out.status);
        (std::fs::read(d.path().join("message.output")).unwrap(),std::fs::read(d.path().join("patch.output")).unwrap())
    }
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();std::fs::write(p.join("file"),b"base\n").unwrap();git(p,&["add","file"]);git(p,&["commit","-qm","base"]);let base=oid(p);let before=snapshot(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let query=|mode:PatchInputMode,oid:&str,input:Vec<u8>|Action::PatchInput(PatchInputQuery{tree_id:repo.tree_id.clone(),mode:mode as i32,oid:oid.into(),input,strip_comments:false,..Default::default()});
        let head=b"From: Fixture Author <fixture@example.invalid>\nSubject: [PATCH] damaged fixture\nMIME-Version: 1.0\nContent-Type: text/plain; charset=UTF-8\nContent-Transfer-Encoding: base64\n\n";
        let body=b"Actual recoverable explanation\n\n---\ndiff --git a/file b/file\n--- a/file\n+++ b/file\n@@ -1 +1 @@\n-base\n+changed\n";
        let encoded=encode_base64(body);let valid=[head.as_slice(),encoded.as_slice(),b"\n"].concat();let broken=[head.as_slice(),&encoded[..encoded.len()-3],b"\n"].concat();
        let original_file=TempDir::new().unwrap();let path=original_file.path().join("damaged.eml");std::fs::write(&path,&broken).unwrap();
        let exact_valid=native_mail(&valid);let exact_broken=native_mail(&broken);assert_eq!(exact_valid.0,exact_broken.0);assert!(exact_broken.1.len()<exact_valid.1.len());
        let Reply::PatchInput(good)=c.call(query(PatchInputMode::PatchMailParse,"",valid.clone()))else{panic!("valid mail")};let good_diag=good.mail_parse.as_ref().unwrap();assert_eq!(good.status,"parsed");assert!(!good_diag.partial&&good_diag.native_exit_known&&good_diag.native_exit_code==0);assert_eq!(good_diag.transfer_check,Transfer::TopLevelBase64 as i32);assert_eq!(good.files[0].data,exact_valid.0);assert_eq!(good.files[1].data,exact_valid.1);
        let Reply::PatchInput(bad)=c.call(query(PatchInputMode::PatchMailParse,"",std::fs::read(&path).unwrap()))else{panic!("actual partial mail")};let diag=bad.mail_parse.as_ref().unwrap();
        assert_eq!(bad.status,"parsed_partial");assert!(diag.partial&&diag.native_exit_known&&diag.native_exit_code==0&&diag.message_present&&diag.patch_present&&!bad.applicable);assert_eq!(diag.reason,Why::Base64Malformed as i32);assert_eq!(diag.transfer_check,Transfer::TopLevelBase64 as i32);assert_eq!((diag.range_start,diag.range_end_exclusive),(broken.len()as u64-2,broken.len()as u64-1));assert_eq!(diag.recognized_author,"Fixture Author");assert_eq!(diag.recognized_subject,"damaged fixture");assert_eq!(bad.files[0].data,exact_broken.0);assert_eq!(bad.files[1].data,exact_broken.1);assert!(bad.files.iter().all(|f|f.status=="partial_unverified"));assert_eq!(std::fs::read(&path).unwrap(),broken);
        let qp_head=String::from_utf8(head.to_vec()).unwrap().replace("base64","quoted-printable");let qp=[qp_head.as_bytes(),b"Recoverable explanation\nBad =GG escape\n"].concat();let at=qp.windows(3).position(|v|v==b"=GG").unwrap();let exact_qp=native_mail(&qp);
        let Reply::PatchInput(bad_qp)=c.call(query(PatchInputMode::PatchMailParse,"",qp))else{panic!("actual malformed quoted printable")};let qd=bad_qp.mail_parse.unwrap();assert!(qd.partial&&qd.native_exit_code==0);assert_eq!((qd.reason,qd.range_start,qd.range_end_exclusive),(Why::QuotedPrintableMalformed as i32,at as u64,(at+3)as u64));assert_eq!(bad_qp.files[0].data,exact_qp.0);
        let envelope=b"From 0123456789012345678901234567890123456789 Mon Sep 17 00:00:00 2001\n";
        let mailbox=[envelope.as_slice(),broken.as_slice(),b"\n",envelope.as_slice(),valid.as_slice()].concat();let Reply::PatchInput(paused)=c.call(query(PatchInputMode::PatchMailImportCheck,&base,mailbox))else{panic!("actual damaged mail import halt")};
        assert_eq!(paused.status,"paused_private_preview");assert_eq!(paused.files.iter().map(|f|f.status.as_str()).collect::<Vec<_>>(),["parse_failed","pending"]);let tree=String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap();assert_eq!(paused.ephemeral_tree_oid,tree.trim());assert_unchanged(&before,p);
    }
}

#[test]
fn local_patch_series_bytes_mail_parse_split_and_private_application_both_formats(){
    use gitdock_core::pb::{PatchExportQuery,PatchInputQuery,PatchInputMode};
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let p=r.path();std::fs::write(p.join("file"),"base\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);let base=oid(p);
        std::fs::write(p.join("file"),"first\n").unwrap();git(p,&["commit","-qam","first patch"]);let first=oid(p);
        std::fs::write(p.join("new"),"second\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","second patch"]);let tip=oid(p);
        git(p,&["update-ref","refs/remotes/origin/topic",&first]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let before=snapshot(p);let q=PatchExportQuery{tree_id:repo.tree_id.clone(),base_oid:base.clone(),tip_oid:tip.clone(),cover_letter:true,..Default::default()};
        let export=match c.call(Action::PatchExport(q.clone())){Reply::PatchExport(v)=>v,Reply::Failure(f)=>panic!("format patch code={} {}",f.code,f.message),_=>panic!("format patch unexpected reply")};
        assert_eq!(export.files.len(),3);assert!(export.files[0].cover);assert_eq!(export.files[1].name,"0001.patch");
        assert!(String::from_utf8_lossy(&export.files[1].data).contains("diff --git a/file b/file"));
        let bytes=export.files.iter().flat_map(|f|f.data.iter().copied()).collect::<Vec<_>>();
        let input=|mode:PatchInputMode,oid:&str,data:Vec<u8>|Action::PatchInput(PatchInputQuery{tree_id:repo.tree_id.clone(),mode:mode as i32,oid:oid.into(),input:data,strip_comments:true,..Default::default()});
        let Reply::PatchInput(split)=c.call(input(PatchInputMode::PatchMailSplit,"",bytes.clone()))else{panic!("split")};assert_eq!(split.files.len(),3);
        let Reply::PatchInput(parsed)=c.call(input(PatchInputMode::PatchMailParse,"",export.files[1].data.clone()))else{panic!("parse")};assert_eq!(parsed.files.len(),2);
        assert!(String::from_utf8_lossy(&parsed.files[1].data).contains("diff --git a/file b/file"));
        let Reply::PatchInput(check)=c.call(input(PatchInputMode::PatchApplyCheck,&base,parsed.files[1].data.clone()))else{panic!("check")};assert!(check.applicable);assert_eq!(check.rows.len(),1);
        let unsafe_patch=b"diff --git a/unsafe b/unsafe\nnew file mode 120000\n--- /dev/null\n+++ b/unsafe\n@@ -0,0 +1 @@\n+../outside\n".to_vec();
        assert!(matches!(c.call(input(PatchInputMode::PatchApplyCheck,&base,unsafe_patch)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        let traversal=b"diff --git a/../outside b/../outside\n--- a/../outside\n+++ b/../outside\n@@ -1 +1 @@\n-base\n+changed\n".to_vec();
        assert!(match c.call(input(PatchInputMode::PatchApplyCheck,&base,traversal)){Reply::Failure(_)=>true,Reply::PatchInput(r)=>!r.applicable,_=>false});
        let Reply::PatchInput(check)=c.call(input(PatchInputMode::PatchApplyCheck,&first,parsed.files[1].data.clone()))else{panic!("bad apply")};assert!(!check.applicable);
        let Reply::PatchInput(paused)=c.call(input(PatchInputMode::PatchMailImportCheck,&first,bytes.clone()))else{panic!("paused import")};assert_eq!(paused.status,"paused_private_preview");assert_eq!(paused.files[1].status,"rejected");assert_eq!(paused.files[2].status,"pending");
        let Reply::PatchInput(import)=c.call(input(PatchInputMode::PatchMailImportCheck,&base,bytes))else{panic!("private import")};
        assert_eq!(import.status,"private_preview_complete");assert_eq!(import.files.iter().map(|v|v.status.as_str()).collect::<Vec<_>>(),vec!["no_patch","applied_private_index","applied_private_index"]);
        let tree=String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();assert_eq!(import.ephemeral_tree_oid,tree);
        assert!(matches!(c.call(input(PatchInputMode::PatchMailParse,"",b"not an e-mail".to_vec())),Reply::Failure(_)));
        let Reply::PatchInput(empty)=c.call(input(PatchInputMode::PatchIdInput,"",b"not a diff\n".to_vec()))else{panic!("empty patch id")};assert_eq!(empty.status,"not_computable");assert!(empty.preview_text.is_empty());
        let Reply::PatchInput(trailers)=c.call(input(PatchInputMode::PatchTrailers,"",b"body: not a trailer\n\nSigned-off-by: Fixture <fixture@example.invalid>\n".to_vec()))else{panic!("trailers")};assert!(trailers.preview_text.contains("Signed-off-by:"));assert!(!trailers.preview_text.contains("body:"));
        let Reply::PatchInput(strip)=c.call(input(PatchInputMode::PatchStripspace,"",b"# comment\n\n   \nmessage  \n\n".to_vec()))else{panic!("strip")};assert_eq!(strip.preview_text,"message\n");
        let Reply::PatchExport(summary)=c.call(Action::PatchExport(PatchExportQuery{request_summary:true,cover_letter:false,remote_ref:"refs/remotes/origin/topic".into(),..q}))else{panic!("summary")};assert!(summary.summary.contains("first patch")&&summary.summary.contains("second patch"));assert!(!summary.local_tracking_matches);assert_eq!(summary.observed_remote_oid,first);
        assert_unchanged(&before,p);
    }
}

#[test]
fn fixed_mailmap_ignores_live_and_configured_sources(){
    use gitdock_core::pb::MailmapQuery;
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();git(p,&["commit","--allow-empty","-qm","initial"]);let old=oid(p);
        std::fs::write(p.join(".mailmap"),"Normalized <new@example.invalid> Original <old@example.invalid>\n").unwrap();
        git(p,&["add",".mailmap"]);git(p,&["commit","-qm","fixed map"]);let tip=oid(p);
        std::fs::write(p.join(".mailmap"),"Live <live@example.invalid> <old@example.invalid>\n").unwrap();
        git(p,&["config","mailmap.file","/nonexistent/external-fixture-map"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=MailmapQuery{tree_id:repo.tree_id,oid:tip,identity:"Original <old@example.invalid>".into()};
        let Reply::Mailmap(v)=c.call(Action::Mailmap(q.clone()))else{panic!("map")};
        assert_eq!(v.normalized,"Normalized <new@example.invalid>");assert!(v.mapped);assert!(!v.mailmap_blob.is_empty());assert_eq!(v.query,Some(q.clone()));
        let Reply::Mailmap(v)=c.call(Action::Mailmap(MailmapQuery{identity:"Other <untouched@example.invalid>".into(),..q.clone()}))else{panic!("unmatched")};assert!(!v.mapped);assert_eq!(v.normalized,"Other <untouched@example.invalid>");
        let Reply::Mailmap(v)=c.call(Action::Mailmap(MailmapQuery{identity:"Other   <untouched@example.invalid>".into(),..q.clone()}))else{panic!("unmatched formatting")};assert!(!v.mapped);assert_eq!(v.normalized,"Other   <untouched@example.invalid>");
        let Reply::Mailmap(v)=c.call(Action::Mailmap(MailmapQuery{oid:old,..q.clone()}))else{panic!("absent")};assert!(!v.mapped);assert!(v.mailmap_blob.is_empty());
        assert!(matches!(c.call(Action::Mailmap(MailmapQuery{identity:"Bad\nOther <x@x>".into(),..q})),Reply::Failure(_)));assert_unchanged(&before,p);
    }
}

#[test]
fn favored_conflict_blocks_retain_nonconflicting_edits(){
    use gitdock_core::pb::{MergeConflictQuery,MergePreviewQuery,ConflictPreference};
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();
        let base_text="start\na\nb\nc\nd\ncenter\ne\nf\ng\nh\nend\n";
        std::fs::write(p.join("f"),base_text).unwrap();git(p,&["add","f"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        git(p,&["branch","source"]);std::fs::write(p.join("f"),base_text.replace("start","left safe").replace("center","left conflict")).unwrap();git(p,&["commit","-qam","left"]);let left=oid(p);
        git(p,&["switch","-q","source"]);std::fs::write(p.join("f"),base_text.replace("center","right conflict").replace("end","right safe")).unwrap();git(p,&["commit","-qam","right"]);let right=oid(p);git(p,&["switch","-q","main"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let pv=MergePreviewQuery{tree_id:repo.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),..Default::default()};assert!(matches!(c.call(Action::MergePreview(pv)),Reply::MergePreview(_)));
        let q=MergeConflictQuery{tree_id:repo.tree_id,left_oid:left,right_oid:right,base_oid:base,path_key:b"f".to_vec(),..Default::default()};
        let Reply::MergeConflict(s)=c.call(Action::MergeConflict(q.clone()))else{panic!("sides")};
        let q=MergeConflictQuery{expected_base_blob:s.sides[0].object_oid.clone(),expected_left_blob:s.sides[1].object_oid.clone(),expected_right_blob:s.sides[2].object_oid.clone(),..q};
        for (preference,chosen,rejected) in [(ConflictPreference::Target,"left conflict","right conflict"),(ConflictPreference::Source,"right conflict","left conflict")] {
            let Reply::ThreeWayFile(v)=c.call(Action::ThreeWayFile(MergeConflictQuery{preference:preference as i32,..q.clone()}))else{panic!("preferred")};
            assert_eq!(v.original_conflicts,1);assert_eq!(v.conflicts,0);
            let lines=v.lines.iter().map(|x|x.text.as_str()).collect::<Vec<_>>();
            assert!(lines.contains(&chosen)&&!lines.contains(&rejected)&&lines.contains(&"left safe")&&lines.contains(&"right safe"));
        }
        assert_unchanged(&before,p);
    }
}

#[test]
fn normal_runtime_denies_unenrolled_owned_remote_transfer(){
    use gitdock_core::pb::OwnedRemotePrepare;
    let mut c=Client::new();c.hello();
    assert!(matches!(c.call(Action::OwnedRemotePrepare(OwnedRemotePrepare{object_format:"sha1".into(),..Default::default()})),Reply::Failure(_)));
    c.close_cleanly();
}

#[test]
fn fixed_conflict_index_review_candidate_hash_and_external_resolution(){
    use gitdock_core::pb::{IndexInspectQuery,IndexConflictQuery};
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();
        std::fs::write(p.join("f"),"base\n").unwrap();git(p,&["add","f"]);git(p,&["commit","-qm","base"]);git(p,&["branch","source"]);
        std::fs::write(p.join("f"),"target\n").unwrap();git(p,&["commit","-qam","target"]);git(p,&["switch","-q","source"]);std::fs::write(p.join("f"),"source\n").unwrap();git(p,&["commit","-qam","source"]);git(p,&["switch","-q","main"]);
        let mut cmd=Command::new(executable());for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(key);}}
        assert!(!cmd.current_dir(p).args(["-c","maintenance.auto=false","-c","gc.auto=0","merge","--no-ff","source"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap().status.success());
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let iq=IndexInspectQuery{tree_id:repo.tree_id.clone(),path_prefix:vec![],conflicts_only:true};
        let Reply::IndexInspect(v)=c.call(Action::IndexInspect(iq.clone()))else{panic!("index")};assert_eq!(v.rows.len(),1);
        let q=IndexConflictQuery{tree_id:repo.tree_id,snapshot_id:v.snapshot_id,path_key:b"f".to_vec(),..Default::default()};
        let Reply::IndexConflict(v)=c.call(Action::IndexConflict(q.clone()))else{panic!("conflict")};assert_eq!(v.sequence,"merge");assert!(v.can_edit);assert_eq!(v.sides[0].lines[0].text,"base");assert_eq!(v.sides[1].lines[0].text,"target");assert_eq!(v.sides[2].lines[0].text,"source");
        let Reply::IndexConflict(v)=c.call(Action::IndexConflict(IndexConflictQuery{check_draft:true,draft:b"manual\n".to_vec(),..q.clone()}))else{panic!("candidate")};
        assert_eq!(v.candidate_oid.len(),if format=="sha1"{40}else{64});assert!(!p.join(".git/objects").join(&v.candidate_oid[..2]).join(&v.candidate_oid[2..]).exists());
        assert!(matches!(c.call(Action::IndexConflict(IndexConflictQuery{check_draft:true,draft:b"<<<<<<< target\n".to_vec(),..q.clone()})),Reply::Failure(_)));assert_unchanged(&before,p);
        // External resolution in disposable fixture must retire old observation.
        std::fs::write(p.join("f"),"external resolution\n").unwrap();git(p,&["add","f"]);let before=snapshot(p);
        assert!(matches!(c.call(Action::IndexConflict(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&before,p);
    }
}

#[test]
fn private_strategies_keep_tree_order_sources_stop_conflict_and_explicit_subtree(){
    use gitdock_core::pb::{MergeStrategyQuery,MergeStrategyMode as M};
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();
        std::fs::write(p.join("f"),"base\n").unwrap();git(p,&["add","f"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        git(p,&["branch","one"]);git(p,&["branch","two"]);git(p,&["branch","conflict"]);git(p,&["branch","subtree"]);
        std::fs::write(p.join("f"),"target\n").unwrap();git(p,&["commit","-qam","target"]);let target=oid(p);let target_tree=String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_string();
        git(p,&["switch","-q","one"]);std::fs::write(p.join("one"),"one\n").unwrap();git(p,&["add","one"]);git(p,&["commit","-qm","one"]);let one=oid(p);
        git(p,&["switch","-q","two"]);std::fs::write(p.join("two"),"two\n").unwrap();git(p,&["add","two"]);git(p,&["commit","-qm","two"]);let two=oid(p);
        git(p,&["switch","-q","conflict"]);std::fs::write(p.join("f"),"other\n").unwrap();git(p,&["commit","-qam","conflict"]);let conflict=oid(p);
        git(p,&["switch","-q","subtree"]);std::fs::create_dir(p.join("sub")).unwrap();git(p,&["mv","f","sub/f"]);git(p,&["commit","-qm","subtree"]);let subtree=oid(p);git(p,&["switch","-q","main"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=MergeStrategyQuery{tree_id:repo.tree_id,target_oid:target.clone(),source_oids:vec![one.clone()],mode:M::MergeStrategyKeepTargetTree as i32,subtree_prefix:String::new()};
        let Reply::MergeStrategy(v)=c.call(Action::MergeStrategy(q.clone()))else{panic!("keep tree")};
        assert!(v.complete);assert_eq!(v.steps[0].result_tree_oid,target_tree);assert_eq!(v.steps[0].parents,vec![target.clone(),one.clone()]);assert_eq!(v.steps[0].total,0);
        let Reply::MergeStrategy(v)=c.call(Action::MergeStrategy(MergeStrategyQuery{mode:M::MergeStrategyOrt as i32,..q.clone()}))else{panic!("ort")};assert!(v.complete);assert_eq!(v.steps[0].entries[0].path_key,b"one");
        let Reply::MergeStrategy(v)=c.call(Action::MergeStrategy(MergeStrategyQuery{mode:M::MergeStrategyOrderedTwoHead as i32,source_oids:vec![one.clone(),two.clone()],..q.clone()}))else{panic!("ordered")};
        assert!(v.complete);assert_eq!(v.steps.len(),2);assert_eq!(v.steps[1].parents,vec![v.steps[0].private_commit_oid.clone(),two.clone()]);let order_tree=v.steps[1].result_tree_oid.clone();
        let Reply::MergeStrategy(v)=c.call(Action::MergeStrategy(MergeStrategyQuery{mode:M::MergeStrategyOrderedTwoHead as i32,source_oids:vec![conflict,two.clone()],..q.clone()}))else{panic!("pause")};assert!(!v.complete);assert_eq!(v.steps.len(),1);assert_eq!(v.steps[0].status,"conflict_stop");assert!(v.steps[0].private_commit_oid.is_empty());
        let Reply::MergeStrategy(v)=c.call(Action::MergeStrategy(MergeStrategyQuery{mode:M::MergeStrategyRecursiveCompatibility as i32,..q.clone()}))else{panic!("recursive")};assert!(!v.complete);assert!(v.steps.is_empty());assert!(v.policy.starts_with("recursive_name_"));
        let Reply::MergeStrategy(v)=c.call(Action::MergeStrategy(MergeStrategyQuery{target_oid:subtree.clone(),source_oids:vec![target.clone()],mode:M::MergeStrategySubtreeExplicit as i32,subtree_prefix:"sub".into(),..q.clone()}))else{panic!("subtree")};assert!(v.complete);assert_eq!(v.steps[0].entries[0].path_key,b"sub/f");assert_eq!(v.steps[0].base_oid,base);
        assert!(matches!(c.call(Action::MergeStrategy(MergeStrategyQuery{target_oid:subtree,source_oids:vec![target],mode:M::MergeStrategySubtreeExplicit as i32,subtree_prefix:"absent".into(),..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::MergeStrategy(MergeStrategyQuery{tree_id:"stale-fixture".into(),..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::MergeStrategy(MergeStrategyQuery{source_oids:vec![one,two],..q})),Reply::Failure(_)));
        assert_unchanged(&before,p);
        // Actual test-only native merges in disposable fixture verify ordered tree.
        git(p,&["merge","--no-ff","--no-edit","one"]);git(p,&["merge","--no-ff","--no-edit","two"]);assert_eq!(String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap().trim(),order_tree);
    }
}

#[test]
fn branch_protection_private_rehearsal_blocks_occupied_unmerged_and_changed_lease(){
    use gitdock_core::pb::BranchProtectionQuery;
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();git(p,&["commit","--allow-empty","-qm","initial"]);let base=oid(p);
        git(p,&["branch","merged"]);git(p,&["branch","occupied"]);git(p,&["branch","unmerged"]);
        std::fs::write(p.join("f"),"main\n").unwrap();git(p,&["add","f"]);git(p,&["commit","-qm","main"]);let main=oid(p);
        git(p,&["switch","-q","unmerged"]);std::fs::write(p.join("other"),"branch\n").unwrap();git(p,&["add","other"]);git(p,&["commit","-qm","branch"]);let unmerged=oid(p);git(p,&["switch","-q","main"]);
        git(p,&["update-ref","refs/remotes/origin/main",&main]);git(p,&["symbolic-ref","refs/remotes/origin/HEAD","refs/remotes/origin/main"]);
        let linked=tempfile::tempdir().unwrap();let work=linked.path().join("occupied");
        git(p,&["worktree","add","-q",work.to_str().unwrap(),"occupied"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=BranchProtectionQuery{tree_id:repo.tree_id.clone(),branch_name:"merged".into(),expected_head_oid:main.clone(),expected_tip_oid:base.clone(),..Default::default()};
        let Reply::BranchProtection(v)=c.call(Action::BranchProtection(q.clone()))else{panic!("ready")};assert!(v.merged);assert_eq!(v.status,"ready");
        let lease=v.lease;let Reply::BranchProtection(v)=c.call(Action::BranchProtection(BranchProtectionQuery{rehearse:true,expected_lease:lease.clone(),..q.clone()}))else{panic!("private delete")};
        assert!(v.private_ref_readback);assert_eq!(v.remote_refs_preserved,2);assert_eq!(v.status,"rehearsed");
        let Reply::BranchProtection(v)=c.call(Action::BranchProtection(BranchProtectionQuery{branch_name:"occupied".into(),..q.clone()}))else{panic!("occupied")};assert_eq!(v.status,"occupied");assert_eq!(v.occupied_paths.len(),1);
        let Reply::BranchProtection(v)=c.call(Action::BranchProtection(BranchProtectionQuery{branch_name:"unmerged".into(),expected_tip_oid:unmerged,..q.clone()}))else{panic!("unmerged")};assert_eq!(v.status,"unmerged");assert!(!v.merged);
        assert_unchanged(&before,p);git(p,&["branch","external"]);
        let before=snapshot(p);assert!(matches!(c.call(Action::BranchProtection(BranchProtectionQuery{rehearse:true,expected_lease:lease,..q})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&before,p);
        git(p,&["switch","--detach","-q",&main]);let Reply::Repository(repo)=c.open(p,true)else{panic!("detached open")};
        let q=BranchProtectionQuery{tree_id:repo.tree_id,branch_name:"preserved".into(),expected_head_oid:main.clone(),expected_tip_oid:main.clone(),preserve_detached:true,..Default::default()};let before=snapshot(p);
        let Reply::BranchProtection(v)=c.call(Action::BranchProtection(q.clone()))else{panic!("detached")};assert_eq!(v.status,"ready");
        let Reply::BranchProtection(v)=c.call(Action::BranchProtection(BranchProtectionQuery{rehearse:true,expected_lease:v.lease,..q.clone()}))else{panic!("private preserve")};assert!(v.private_ref_readback);assert_eq!(v.observed_tip_oid,main);
        let Reply::BranchProtection(v)=c.call(Action::BranchProtection(BranchProtectionQuery{branch_name:"external".into(),..q}))else{panic!("collision")};assert_eq!(v.status,"name_collision");assert_unchanged(&before,p);
    }
}

#[cfg(unix)]
#[test]
fn private_reset_backup_restores_staged_live_and_untracked_collision_and_rejects_stale(){
    use gitdock_core::pb::ResetRehearsalQuery;
    use sha2::{Digest,Sha256};
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();
        std::fs::write(p.join("focus.txt"),"target\n").unwrap();std::fs::write(p.join("cover.txt"),"covered target\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","target"]);let target=oid(p);
        git(p,&["rm","cover.txt"]);std::fs::write(p.join("focus.txt"),"head\n").unwrap();git(p,&["add","focus.txt"]);git(p,&["commit","-qm","head"]);let head=oid(p);
        std::fs::write(p.join("focus.txt"),"staged\n").unwrap();git(p,&["add","focus.txt"]);std::fs::write(p.join("focus.txt"),"live\n").unwrap();
        std::fs::write(p.join("cover.txt"),"untracked collision\n").unwrap();std::fs::write(p.join("loose"),"untracked unrelated\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=ResetRehearsalQuery{tree_id:repo.tree_id,head_oid:head,target_oid:target,..Default::default()};
        let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(q.clone()))else{panic!("backup rehearsal")};
        assert!(v.archive_verified&&v.independent_restore_verified&&!v.private_reset_verified);assert_eq!(v.paths.len(),3);assert_eq!(v.index_entries,1);assert_eq!(v.worktree_entries,3);
        let lease=v.lease;let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{rehearse:true,expected_lease:lease.clone(),..q.clone()}))else{panic!("private reset and restore")};
        assert!(v.archive_verified&&v.independent_restore_verified&&v.private_reset_verified&&v.second_restore_verified);
        let cover=v.paths.iter().find(|r|r.path_key==b"cover.txt").unwrap();assert!(cover.before_index_oid.is_empty());assert_eq!(cover.before_worktree_digest,format!("{:x}",Sha256::digest(b"untracked collision\n")));assert_eq!(cover.after_worktree_digest,format!("{:x}",Sha256::digest(b"covered target\n")));
        let focus=v.paths.iter().find(|r|r.path_key==b"focus.txt").unwrap();assert_ne!(focus.before_index_oid,focus.target_index_oid);assert_eq!(focus.before_worktree_digest,format!("{:x}",Sha256::digest(b"live\n")));assert_eq!(focus.after_worktree_digest,format!("{:x}",Sha256::digest(b"target\n")));
        let loose=v.paths.iter().find(|r|r.path_key==b"loose").unwrap();assert_eq!(loose.before_worktree_digest,loose.after_worktree_digest);
        assert_unchanged(&before,p);std::fs::write(p.join("cover.txt"),"externally changed\n").unwrap();let before=snapshot(p);
        assert!(matches!(c.call(Action::ResetRehearsal(ResetRehearsalQuery{rehearse:true,expected_lease:lease,..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&before,p);
        std::fs::write(p.join("ita"),"intent to add").unwrap();git(p,&["add","-N","ita"]);let before=snapshot(p);
        assert!(matches!(c.call(Action::ResetRehearsal(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));assert_unchanged(&before,p);git(p,&["reset","--","ita"]);
        std::fs::create_dir(p.join("nested")).unwrap();std::fs::write(p.join("nested/x"),"nested unsupported profile").unwrap();let before=snapshot(p);
        assert!(matches!(c.call(Action::ResetRehearsal(q)),Reply::Failure(_)));assert_unchanged(&before,p);
    }
}
#[path="protocol/private_clone.rs"]
mod private_clone;

#[path="protocol/private_auth.rs"]
mod private_auth;

#[cfg(unix)]
#[test]
fn durable_backup_new_only_raw_index_publication_and_independent_reopen(){
    use gitdock_core::{pb::{ResetRehearsalQuery,DurableBackupExportQuery,DurableBackupRestoreQuery,BackupInspectQuery},backup_archive::Archive};
    use sha2::{Digest,Sha256};
    use std::os::unix::fs::{PermissionsExt,MetadataExt};
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();
        std::fs::write(p.join("focus.txt"),"target\n").unwrap();git(p,&["add","focus.txt"]);git(p,&["commit","-qm","target"]);let target=oid(p);
        std::fs::write(p.join("focus.txt"),"head\n").unwrap();git(p,&["commit","-qam","head"]);let head=oid(p);
        std::fs::write(p.join("focus.txt"),"staged\n").unwrap();git(p,&["add","focus.txt"]);std::fs::write(p.join("focus.txt"),"live\n").unwrap();std::fs::write(p.join("loose"),"untracked\n").unwrap();
        let destination=tempfile::tempdir().unwrap();let parent=destination.path().canonicalize().unwrap();let path=parent.join("backup.gda");let occupied=parent.join("occupied.gda");std::fs::write(&occupied,b"never overwrite").unwrap();
        let raw=std::fs::read(p.join(".git/index")).unwrap();let before=snapshot(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let capture=ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:target.clone(),..Default::default()};
        let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(capture.clone()))else{panic!("preview")};
        let q=DurableBackupExportQuery{tree_id:repo.tree_id,head_oid:head.clone(),target_oid:target,expected_lease:v.lease,destination_path:path.to_str().unwrap().into(),explicitly_selected:true};
        assert!(matches!(c.call(Action::DurableBackupExport(DurableBackupExportQuery{explicitly_selected:false,..q.clone()})),Reply::Failure(_)));
        let overlap=p.join("forbidden.gda");assert!(matches!(c.call(Action::DurableBackupExport(DurableBackupExportQuery{destination_path:overlap.to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));assert!(!overlap.exists());
        assert!(matches!(c.call(Action::DurableBackupExport(DurableBackupExportQuery{destination_path:occupied.to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));assert_eq!(std::fs::read(&occupied).unwrap(),b"never overwrite");
        std::fs::write(parent.join("Copy.GDA"),b"case sentinel").unwrap();
        let names=||std::fs::read_dir(&parent).unwrap().map(|e|e.unwrap().file_name()).collect::<std::collections::BTreeSet<_>>();
        let before_case=names();
        assert!(matches!(c.call(Action::DurableBackupExport(DurableBackupExportQuery{destination_path:parent.join("copy.gda").to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));
        // Case-insensitive APFS/HFS may resolve copy.gda to the existing
        // Copy.GDA; actual entry spelling and contents must stay intact.
        assert_eq!(names(),before_case);
        assert_eq!(std::fs::read(parent.join("Copy.GDA")).unwrap(),b"case sentinel");
        std::os::unix::fs::symlink(&occupied,parent.join("linked.gda")).unwrap();
        assert!(matches!(c.call(Action::DurableBackupExport(DurableBackupExportQuery{destination_path:parent.join("linked.gda").to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));
        let Reply::DurableBackupExport(result)=c.call(Action::DurableBackupExport(q.clone()))else{panic!("publish")};
        assert_eq!(result.status,"published_verified");assert!(result.raw_index_verified&&result.logical_restore_verified&&result.source_match_at_readback);
        let md=std::fs::metadata(&path).unwrap();assert_eq!(md.permissions().mode()&0o777,0o600);assert_eq!(md.nlink(),1);
        let bytes=std::fs::read(&path).unwrap();assert_eq!(result.archive_bytes,bytes.len() as u64);assert_eq!(result.archive_sha256,format!("{:x}",Sha256::digest(&bytes)));
        assert!(!std::fs::read_dir(&parent).unwrap().any(|e|e.unwrap().file_name().to_string_lossy().starts_with(".gitdock-pending-")));
        let mut a=Archive::open(std::fs::File::open(&path).unwrap(),||false).unwrap();
        let r=a.manifest().raw_index.clone().unwrap();let mut stored=vec![];a.copy_to(&r,&mut stored,||false).unwrap();assert_eq!(stored,raw);assert_eq!(result.raw_index_digest,format!("{:x}",Sha256::digest(&raw)));
        assert!(matches!(c.call(Action::DurableBackupExport(q.clone())),Reply::Failure(_)));assert_eq!(std::fs::read(&path).unwrap(),bytes);assert_unchanged(&before,p);
        c.close_cleanly();
        // Reopen in a fresh process: proof comes from durable archive bytes,
        // not an in-memory capture/lease or the source repository objects.
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("reopen")};
        let inspect=BackupInspectQuery{tree_id:repo.tree_id,archive_path:path.to_str().unwrap().into(),explicitly_selected:true,..Default::default()};
        let Reply::BackupInspect(v)=c.call(Action::BackupInspect(inspect.clone()))else{panic!("inspect")};assert!(v.raw_index_present);assert!(!v.independent_restore_proven);
        let restore=DurableBackupRestoreQuery{backup:Some(inspect.clone()),expected_manifest_digest:v.manifest_digest};
        let Reply::DurableBackupRestore(restored)=c.call(Action::DurableBackupRestore(restore.clone()))else{panic!("independent durable reopen")};
        assert!(restored.raw_index_verified&&restored.logical_restore_verified);assert_eq!(restored.head_oid,head);assert_eq!(restored.raw_index_digest,result.raw_index_digest);assert_eq!(restored.manifest_digest,result.manifest_digest);
        assert!(matches!(c.call(Action::DurableBackupRestore(DurableBackupRestoreQuery{expected_manifest_digest:vec![0;32],..restore.clone()})),Reply::Failure(_)));
        let corrupt=parent.join("corrupt.gda");let mut bad=bytes.clone();let pos=bad.len()/2;bad[pos]^=1;std::fs::write(&corrupt,bad).unwrap();
        assert!(matches!(c.call(Action::DurableBackupRestore(DurableBackupRestoreQuery{backup:Some(BackupInspectQuery{archive_path:corrupt.to_str().unwrap().into(),..inspect}),..restore})),Reply::Failure(_)));
        assert_eq!(std::fs::read(&path).unwrap(),bytes);assert_unchanged(&before,p);
        std::fs::write(p.join("loose"),"external edit\n").unwrap();let before=snapshot(p);let stale=parent.join("stale.gda");
        assert!(matches!(c.call(Action::DurableBackupExport(DurableBackupExportQuery{destination_path:stale.to_str().unwrap().into(),..q})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(!stale.exists());assert_unchanged(&before,p);assert_eq!(std::fs::read(&path).unwrap(),bytes);
    }
}

#[cfg(target_os="linux")]
#[test]
fn durable_restore_new_directory_is_independent_no_overwrite_and_rejects_changed_lease(){
    use gitdock_core::pb::{ResetRehearsalQuery,DurableBackupExportQuery,DurableRestoreTargetQuery,BackupInspectQuery};
    use std::os::unix::fs::PermissionsExt;
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let p=r.path();
        std::fs::write(p.join("focus.txt"),"target\n").unwrap();git(p,&["add","focus.txt"]);git(p,&["commit","-qm","target"]);let target=oid(p);
        std::fs::write(p.join("focus.txt"),"head\n").unwrap();git(p,&["commit","-qam","head"]);let head=oid(p);
        std::fs::write(p.join("focus.txt"),"staged\n").unwrap();git(p,&["add","focus.txt"]);std::fs::write(p.join("focus.txt"),"live\n").unwrap();std::fs::write(p.join("loose"),"untracked\n").unwrap();
        let original_index=std::fs::read(p.join(".git/index")).unwrap();let original=snapshot(p);
        let backups=tempfile::tempdir().unwrap();let archive_path=backups.path().canonicalize().unwrap().join("restore.gda");
        let targets=tempfile::tempdir().unwrap();let parent=targets.path().canonicalize().unwrap();let final_path=parent.join("restored");
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let cap=ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:target.clone(),..Default::default()};
        let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(cap))else{panic!("capture")};
        let Reply::DurableBackupExport(v)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:target,expected_lease:v.lease,destination_path:archive_path.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("export")};
        assert_eq!(v.status,"published_verified");let archive_bytes=std::fs::read(&archive_path).unwrap();
        let b=BackupInspectQuery{tree_id:repo.tree_id,archive_path:archive_path.to_str().unwrap().into(),explicitly_selected:true,..Default::default()};
        let Reply::BackupInspect(v)=c.call(Action::BackupInspect(b.clone()))else{panic!("inspect")};
        let q=DurableRestoreTargetQuery{backup:Some(b.clone()),expected_manifest_digest:v.manifest_digest,target_parent:parent.to_str().unwrap().into(),target_leaf:"restored".into(),branch_name:"recovered".into(),explicitly_selected:true,..Default::default()};
        assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{explicitly_selected:false,..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{branch_name:"main".into(),..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{target_parent:p.to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));
        let Reply::DurableRestoreTarget(pre)=c.call(Action::DurableRestoreTarget(q.clone()))else{panic!("ready")};
        assert_eq!(pre.status,"ready");assert!(pre.logical_verified&&pre.raw_index_verified&&!pre.destination_created);assert!(!final_path.exists());
        std::fs::create_dir(&final_path).unwrap();std::fs::write(final_path.join("sentinel"),b"external").unwrap();
        assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,expected_lease:pre.lease.clone(),..q.clone()})),Reply::Failure(_)));
        assert_eq!(std::fs::read(final_path.join("sentinel")).unwrap(),b"external");
        // Only this disposable test removes its own generated competing fixture.
        std::fs::remove_dir_all(&final_path).unwrap();
        std::fs::write(parent.join("other"),b"parent changed").unwrap();
        assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,expected_lease:pre.lease,..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert!(!final_path.exists());
        let Reply::DurableRestoreTarget(pre)=c.call(Action::DurableRestoreTarget(q.clone()))else{panic!("new lease")};
        let Reply::DurableRestoreTarget(done)=c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,expected_lease:pre.lease,..q.clone()}))else{panic!("actual restore")};
        assert_eq!(done.status,"published_verified");assert!(done.destination_created&&done.destination_verified&&done.archive_unchanged);
        assert_eq!(std::fs::metadata(&final_path).unwrap().permissions().mode()&0o777,0o700);
        assert_eq!(String::from_utf8(git(&final_path,&["symbolic-ref","HEAD"])).unwrap().trim(),"refs/heads/recovered");
        assert_eq!(oid(&final_path),head);assert_eq!(String::from_utf8(git(&final_path,&["rev-parse","refs/heads/main"])).unwrap().trim(),head);
        assert_eq!(git(&final_path,&["show",":focus.txt"]),b"staged\n");assert_eq!(std::fs::read(final_path.join("focus.txt")).unwrap(),b"live\n");assert_eq!(std::fs::read(final_path.join("loose")).unwrap(),b"untracked\n");
        assert_eq!(std::fs::read(final_path.join(".git/raw-index-archive")).unwrap(),original_index);assert!(!final_path.join(".git/objects/info/alternates").exists());
        let destination_before=snapshot(&final_path);assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,expected_lease:done.lease,..q.clone()})),Reply::Failure(_)));assert_unchanged(&destination_before,&final_path);
        assert_eq!(std::fs::read(&archive_path).unwrap(),archive_bytes);assert_unchanged(&original,p);
        let q2=DurableRestoreTargetQuery{target_leaf:"archive-stale".into(),..q};
        let Reply::DurableRestoreTarget(pre)=c.call(Action::DurableRestoreTarget(q2.clone()))else{panic!("archive lease")};
        let saved=archive_path.with_file_name("original-retained.gda");std::fs::rename(&archive_path,&saved).unwrap();std::fs::write(&archive_path,&archive_bytes).unwrap();
        assert!(matches!(c.call(Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,expected_lease:pre.lease,..q2})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(!parent.join("archive-stale").exists());assert_eq!(std::fs::read(saved).unwrap(),archive_bytes);assert_unchanged(&original,p);
    }
}
#[cfg(target_os="linux")]
#[path="protocol/ordinary_branch.rs"]
mod ordinary_branch;
// Preserve actual normal IPC denial on platforms that do not implement the
// build-pinned direct Linux native branch transaction. Never pretend a
// portable positive test or remove the platform's refusal coverage.
#[cfg(not(target_os="linux"))]
#[test]
fn ordinary_branch_unsupported_platform_preserves_source_both_formats(){
    for format in ["sha1","sha256"]{
        let repo=workspace_fixture(format);let root=repo.path();
        std::fs::write(root.join("file.txt"),b"base\n").unwrap();git(root,&["add","file.txt"]);git(root,&["commit","-qm","base"]);
        let mut c=Client::new();c.hello();let Reply::Repository(v)=c.open(root,true)else{panic!("ordinary open")};
        let before=snapshot(root);let vault=TempDir::new().unwrap();
        let q=gitdock_core::pb::OrdinaryBranchPrepare{tree_id:v.tree_id.clone(),name:"topic".into(),target_oid:v.head_oid.clone(),backup_path:vault.path().join("absent.gda").to_string_lossy().into_owned(),vault_path:vault.path().to_string_lossy().into_owned(),explicit_backup_and_vault:true,create_only:true,..Default::default()};
        let Reply::Failure(f)=c.call(Action::OrdinaryBranchPrepare(q))else{panic!("unsupported platform must refuse")};
        assert_eq!(f.code,ErrorCode::Unsupported as i32);assert_unchanged(&before,root);assert_eq!(std::fs::read_dir(vault.path()).unwrap().count(),0);
    }
}


#[path = "protocol/ordinary_restore.rs"]
mod ordinary_restore;

#[path="protocol/ordinary_stage_publication.rs"]
mod ordinary_stage_publication;
#[cfg(target_os="linux")]
#[path="protocol/ordinary_rename.rs"]
mod ordinary_rename;

#[path="protocol/ordinary_clean.rs"]
mod ordinary_clean;
#[cfg(target_os="linux")]
#[path="protocol/ordinary_delete.rs"]
mod ordinary_delete;

#[cfg(target_os="linux")]
#[path="protocol/ordinary_detached.rs"]
mod ordinary_detached;
#[path="protocol/ordinary_file_delete.rs"]
mod ordinary_file_delete;

#[cfg(target_os="linux")]
#[path="protocol/ordinary_same_tip_switch.rs"]
mod ordinary_same_tip_switch;
#[path="protocol/ordinary_batch_status.rs"]
mod ordinary_batch_status;
#[path="protocol/maintenance_registration.rs"]
mod maintenance_registration;
#[path="protocol/ordinary_two_layer.rs"]
mod ordinary_two_layer;
#[cfg(target_os="linux")]
#[path="protocol/ordinary_ignore_create.rs"]
mod ordinary_ignore_create;

#[path="protocol/binary_conflict_preview.rs"]
mod binary_conflict_preview;

#[path="protocol/text_conflict_preview.rs"]
mod text_conflict_preview;
#[path="protocol/reset_readback.rs"]
mod reset_readback;
#[cfg(target_os="linux")]
#[path="protocol/flow07_reset_restore.rs"]
mod flow07_reset_restore;
#[cfg(unix)]
#[path="protocol/rebase_completion.rs"]
mod rebase_completion;
#[path = "protocol/ordinary_rebase_action.rs"]
mod ordinary_rebase_action;
#[cfg(unix)]
#[path="protocol/rebase_abort.rs"]
mod rebase_abort;

#[cfg(target_os="linux")]
#[path="protocol/ordinary_conflict_index.rs"]
mod ordinary_conflict_index;
#[cfg(target_os="linux")]
#[path="protocol/manual_conflict_publish.rs"]
mod manual_conflict_publish;

#[path="protocol/flow14_local_preflight.rs"]
mod flow14_local_preflight;

#[path="protocol/unborn_stage.rs"]
mod unborn_stage;

#[cfg(target_os="linux")]
#[path="protocol/migration_target_readiness.rs"]
mod migration_target_readiness;

#[cfg(not(target_os="linux"))]
#[test]
fn selected_migration_local_unsupported_platform_no_false_empty(){
    use gitdock_core::pb::{MigrationTargetReviewQuery,MigrationBridgeKind,MigrationSourceKind};
    let repo=workspace_fixture("sha1");let root=repo.path();
    std::fs::write(root.join("f"),b"source fixture").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
    let selected=TempDir::new().unwrap();let path=selected.path().canonicalize().unwrap().join("target");std::fs::create_dir(&path).unwrap();
    let mut c=Client::new();c.hello();let Reply::Repository(open)=c.open(root,true)else{panic!("open")};
    let before=snapshot(root);
    let response=c.call(Action::MigrationTargetReview(MigrationTargetReviewQuery{tree_id:open.tree_id,kind:MigrationBridgeKind::P4 as i32,mode:1,source:MigrationSourceKind::Depot as i32,
        target_directory:path.to_str().unwrap().into(),explicitly_selected:true,input_id:"a".repeat(32),..Default::default()}));
    assert!(matches!(response,Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    assert!(std::fs::read_dir(path).unwrap().next().is_none());assert_unchanged(&before,root);c.close_cleanly();
}

#[path="protocol/flow05.rs"]
mod flow05;

#[cfg(target_os="linux")]
#[path="protocol/flow03_auth_protection.rs"]
mod flow03_auth_protection;

#[path = "protocol/history_c_scope.rs"]
mod history_c_scope;

#[path = "protocol/commit_line_scope.rs"]
mod commit_line_scope;

#[path = "protocol/history_fallback_boundaries.rs"]
mod history_fallback_boundaries;

#[path = "protocol/tag_signature_scope.rs"]
mod tag_signature_scope;

#[path = "protocol/merge_review_boundaries.rs"]
mod merge_review_boundaries;

#[path = "protocol/patch_trailer_boundaries.rs"]
mod patch_trailer_boundaries;

#[path = "protocol/mailmap_request_boundaries.rs"]
mod mailmap_request_boundaries;

#[cfg(target_os="linux")]
#[test]
fn init_existing_marker_and_exact_source_recheck_both_formats(){
    use gitdock_core::pb::{InitPreflightQuery,InitExistingOpenQuery,InitPreflightState};
    for format in ["sha1","sha256"]{
        let d=TempDir::new().unwrap();let dir=d.path().canonicalize().unwrap();let path=dir.to_str().unwrap().to_owned();
        std::fs::write(dir.join("existing.txt"),b"before").unwrap();
        let mut c=Client::new();c.hello();
        let q=InitPreflightQuery{directory:path.clone(),branch:"main".into(),object_format:format.into(),bare:false,trusted:true,previous_snapshot_id:String::new()};
        let before=snapshot(&dir);
        let Reply::InitPreflight(fresh)=c.call(Action::InitPreflight(q.clone()))else{panic!("actual source preview")};
        assert_eq!(fresh.state,InitPreflightState::InitPreflightSourceObserved as i32);assert_eq!(fresh.snapshot_id.len(),64);
        assert!(fresh.read_only&&!fresh.production_create_available);assert_eq!(fresh.files,1);assert_unchanged(&before,&dir);
        let recheck=InitPreflightQuery{previous_snapshot_id:fresh.snapshot_id.clone(),..q.clone()};
        let Reply::InitPreflight(same)=c.call(Action::InitPreflight(recheck.clone()))else{panic!("same source recheck")};
        assert_eq!(same.state,fresh.state);assert_eq!(same.snapshot_id,fresh.snapshot_id);
        std::fs::write(dir.join("existing.txt"),b"change").unwrap();let changed=snapshot(&dir);
        let Reply::InitPreflight(conflict)=c.call(Action::InitPreflight(recheck.clone()))else{panic!("changed source conflict")};
        assert_eq!(conflict.state,InitPreflightState::InitPreflightTargetConflict as i32);
        assert_eq!(conflict.directory,path);assert_eq!(conflict.previous_snapshot_id,fresh.snapshot_id);assert!(conflict.snapshot_id.is_empty()&&!conflict.production_create_available);
        assert_unchanged(&changed,&dir);assert!(!dir.join(".git").exists());
        git(&dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        git(&dir,&["add","existing.txt"]);git(&dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","existing"]);
        let existing_before=snapshot(&dir);
        let Reply::InitPreflight(occupied)=c.call(Action::InitPreflight(recheck))else{panic!("new repository collision")};
        assert_eq!(occupied.state,InitPreflightState::InitPreflightTargetConflict as i32);assert!(occupied.snapshot_id.is_empty());
        let Reply::InitPreflight(existing)=c.call(Action::InitPreflight(q.clone()))else{panic!("direct marker observation")};
        assert_eq!(existing.state,InitPreflightState::InitPreflightExistingDirectMarker as i32);assert_eq!(existing.observed_head,"ref: refs/heads/main");
        assert_eq!(existing.snapshot_id.len(),64);assert!(existing.read_only&&!existing.production_create_available&&existing.entries.is_empty());
        let open=InitExistingOpenQuery{directory:path.clone(),marker_snapshot_id:existing.snapshot_id.clone(),trusted:true};
        assert!(matches!(c.call(Action::InitExistingOpen(InitExistingOpenQuery{trusted:false,..open.clone()})),Reply::Failure(_)));
        let Reply::Repository(repo)=c.call(Action::InitExistingOpen(open.clone()))else{panic!("separately trusted exact direct existing repository")};
        assert_eq!(repo.root,path);assert_eq!(repo.object_format,format);assert_eq!(repo.head_ref,"refs/heads/main");assert_unchanged(&existing_before,&dir);
        git(&dir,&["symbolic-ref","HEAD","refs/heads/different"]);let changed_head=snapshot(&dir);
        assert!(matches!(c.call(Action::InitExistingOpen(open)),Reply::Failure(_)));assert_unchanged(&changed_head,&dir);
        c.close_cleanly();
    }
}
#[path = "protocol/mail_split_stripspace.rs"]
mod mail_split_stripspace;

#[test]
fn config_explicit_boolean_observation_detects_same_count_and_comment_changes_both_formats(){
    use gitdock_core::pb::{ConfigDraftQuery,DirectBooleanValue,LocalConfigQuery};
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["config","--local","pull.rebase","false"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=ConfigDraftQuery{tree_id:repo.tree_id.clone(),target:1,remove:false,alias_name:String::new(),candidate:"false".into(),explicitly_compare_direct_boolean:true,previous_observation_request_id:0};
        let before=snapshot(dir);
        let Reply::ConfigDraft(first)=c.call(Action::ConfigDraft(q.clone()))else{panic!("direct boolean baseline")};
        assert!(first.explicitly_compare_direct_boolean&&!first.observation_changed);assert_ne!(first.observation_request_id,0);
        assert_eq!(first.current_boolean_values,vec![DirectBooleanValue::DirectBooleanFalse as i32]);assert!(first.previous_boolean_values.is_empty());assert_unchanged(&before,dir);
        git(dir,&["config","--local","--replace-all","pull.rebase","true"]);let changed=snapshot(dir);
        let Reply::ConfigDraft(second)=c.call(Action::ConfigDraft(ConfigDraftQuery{previous_observation_request_id:first.observation_request_id,..q.clone()}))else{panic!("same-count external change")};
        assert!(second.observation_changed);assert_eq!(second.current_count,first.current_count);
        assert_eq!(second.previous_boolean_values,vec![DirectBooleanValue::DirectBooleanFalse as i32]);assert_eq!(second.current_boolean_values,vec![DirectBooleanValue::DirectBooleanTrue as i32]);
        assert_eq!(second.previous_observation_request_id,first.observation_request_id);assert_unchanged(&changed,dir);
        let mut config=std::fs::read(dir.join(".git/config")).unwrap();config.extend_from_slice(b"\n# external comment only\n");std::fs::write(dir.join(".git/config"),config).unwrap();
        let comment=snapshot(dir);
        let Reply::ConfigDraft(third)=c.call(Action::ConfigDraft(ConfigDraftQuery{previous_observation_request_id:second.observation_request_id,..q.clone()}))else{panic!("same parsed values but changed file")};
        assert!(third.observation_changed);assert_eq!(third.current_boolean_values,third.previous_boolean_values);assert_unchanged(&comment,dir);
        let Reply::ConfigDraft(same)=c.call(Action::ConfigDraft(ConfigDraftQuery{previous_observation_request_id:third.observation_request_id,..q.clone()}))else{panic!("unchanged actual recheck")};
        assert!(!same.observation_changed);assert_eq!(same.current_count,1);assert_eq!(same.current_boolean_values,same.previous_boolean_values);assert_unchanged(&comment,dir);
        let Reply::LocalConfig(_)=c.call(Action::LocalConfig(LocalConfigQuery{tree_id:repo.tree_id}))else{panic!("new selection")};
        assert!(matches!(c.call(Action::ConfigDraft(ConfigDraftQuery{previous_observation_request_id:same.observation_request_id,..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        git(dir,&["config","--local","--replace-all","pull.rebase","private-fixture-value"]);let hidden=snapshot(dir);
        let Reply::ConfigDraft(masked)=c.call(Action::ConfigDraft(q))else{panic!("unknown local literal")};
        assert_eq!(masked.current_boolean_values,vec![DirectBooleanValue::DirectBooleanOtherHidden as i32]);
        assert!(!masked.encode_to_vec().windows(b"private-fixture-value".len()).any(|v|v==b"private-fixture-value"));assert_unchanged(&hidden,dir);c.close_cleanly();
    }
}
#[path = "protocol/patch_apply_boundaries.rs"]
mod patch_apply_boundaries;

#[test]
fn selected_native_builtin_help_no_repository_or_alias_execution_both_formats(){
    use gitdock_core::pb::{NativeHelpQuery,NativeHelpState};
    // Independent native oracle, with the same fixed no-repository environment
    // but no production child runner/parser or IPC. This is a test-only native
    // invocation of the exact executable selected by the Hello fixture.
    let native_usage=|topic:&str|{
        let temp=std::env::temp_dir().canonicalize().unwrap();
        assert!(temp.ancestors().all(|p|!p.join(".git").exists()&&!(p.join("HEAD").exists()&&p.join("objects").exists()&&p.join("refs").exists())));
        let d=tempfile::Builder::new().prefix("gitdock-native-help-").tempdir_in(&temp).unwrap();
        let config=d.path().join("empty-global");std::fs::OpenOptions::new().write(true).create_new(true).open(&config).unwrap();
        let absent=d.path().join("no-repository");
        let mut cmd=Command::new(executable());
        for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(key);}}
        let o=cmd.current_dir(d.path()).stdin(Stdio::null())
            .env("LC_ALL","C").env("LANG","C").env("LANGUAGE","C")
            .env("GIT_OPTIONAL_LOCKS","0").env("GIT_TERMINAL_PROMPT","0")
            .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",&config)
            .env("GIT_ATTR_NOSYSTEM","1").env("GIT_ALLOW_PROTOCOL","").env("GIT_PROTOCOL_FROM_USER","0").env("GIT_NO_LAZY_FETCH","1")
            .env("GIT_DIR",&absent).env("HOME",d.path()).env("USERPROFILE",d.path()).env("XDG_CONFIG_HOME",d.path())
            .args(["--no-pager","--no-replace-objects","-c",if cfg!(windows){"core.attributesFile=NUL"}else{"core.attributesFile=/dev/null"}])
            .args(["-c","core.fsmonitor=false","-c","protocol.allow=never","-c","maintenance.auto=false","-c","gc.auto=0","-c","log.showSignature=false","-c","core.quotePath=true",topic,"-h"])
            .output().expect("actual independent native short-help oracle");
        assert!(!absent.exists());assert!(o.stdout.len()<=32*1024&&o.stderr.len()<=32*1024);
        o
    };
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);git(dir,&["config","alias.hiddenhelp","!echo forbidden > native-help-ran"]);
        let before=snapshot(dir);
        let q=|topic:&str,explicit|Action::NativeHelp(NativeHelpQuery{topic:topic.into(),explicitly_read_builtin_usage:explicit,..Default::default()});
        let mut context=Client::new();context.hello();let Reply::Repository(_)=context.open(dir,true)else{panic!("actual source open")};
        assert!(matches!(context.call(q("restore",true)),Reply::Failure(_)));context.close_cleanly();
        let mut c=Client::new();c.hello();
        for topic in ["restore","status"]{
            let Reply::NativeHelp(v)=c.call(q(topic,true))else{panic!("actual native concise usage for {topic}")};
            assert_eq!(v.topic,topic);assert!(v.builtin_listed&&!v.viewer_invoked&&!v.full_manual_verified&&!v.git_version.is_empty());
            let oracle=native_usage(topic);let code=oracle.status.code();
            let raw=if oracle.stderr.is_empty(){&oracle.stdout}else{&oracle.stderr};
            let prefix=format!("usage: git {topic}");
            let reason=if !matches!(code,Some(0|129)){"unexpected_exit"}
                else if !oracle.stdout.is_empty()&&!oracle.stderr.is_empty(){"mixed_output_streams"}
                else if raw.is_empty(){"empty_output"}
                else if let Ok(text)=std::str::from_utf8(raw){
                    let lines:Vec<_>=text.lines().collect();
                    if !lines.first().is_some_and(|line|*line==prefix||line.strip_prefix(&prefix).is_some_and(|rest|rest.starts_with(' '))){"wrong_usage_header"}
                    else if lines.len()>400||lines.iter().any(|line|line.len()>512){"output_bound"}
                    else if lines.iter().any(|line|line.bytes().any(|b|b!=b'\t'&&!(32..=126).contains(&b))){"invalid_usage_character"}
                    else {""}
                }else{"invalid_utf8"};
            // Emit only machine summary; native text may contain paths.
            writeln!(std::io::stderr().lock(),"native help oracle format={format} topic={topic} exit={code:?} stdout_bytes={} stderr_bytes={} expected_reason={reason:?}; IPC exit_observed={} exit={} stdout_bytes={} stderr_bytes={} reason={:?}",oracle.stdout.len(),oracle.stderr.len(),v.exit_status_observed,v.exit_status,v.stdout_bytes,v.stderr_bytes,v.unavailable_reason).unwrap();
            assert_eq!(v.exit_status_observed,code.is_some());assert_eq!(v.exit_status,code.unwrap_or_default());
            assert_eq!(v.unavailable_reason,reason,"actual selected native observation must agree with independent oracle");
            if reason.is_empty(){
                assert_eq!(v.state,NativeHelpState::NativeHelpBuiltinUsageObserved as i32);
                let expected=std::str::from_utf8(raw).unwrap().lines().map(|line|{
                    let l=line.to_ascii_lowercase();
                    if ["password=","token=","authorization:","private key","secret=","https://"].iter().any(|p|l.contains(p)){"[敏感内容已隐藏]".to_owned()}
                    else{let expanded=line.replace('\t',"    ");let mut result:String=expanded.chars().take(512).collect();if expanded.chars().count()>512{result.push('…');}result}
                }).collect::<Vec<_>>().join("\n");
                assert_eq!(v.usage,expected);assert!(v.usage.starts_with(&format!("usage: git {topic} ")));assert!(v.usage.contains("--"));
                assert_eq!(v.stdout_bytes as usize,oracle.stdout.len());assert_eq!(v.stderr_bytes as usize,oracle.stderr.len());
            }else{
                assert_eq!(v.state,NativeHelpState::NativeHelpUsageUnavailable as i32);
                assert!(v.usage.is_empty());
            }
            assert!(!v.usage.contains("native-help-ran")&&!v.usage.contains("forbidden"));
        }
        for (topic,explicit) in [("hiddenhelp",true),("restore -h",true),("help",true),("restore",false),("restore;echo",true)]{
            assert!(matches!(c.call(q(topic,explicit)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        assert_unchanged(&before,dir);assert!(!dir.join("native-help-ran").exists());c.close_cleanly();
    }
}
#[path = "protocol/native_manual_viewer.rs"]
mod native_manual_viewer;
#[path = "protocol/index_mode_boundaries.rs"]
mod index_mode_boundaries;

#[test]
fn actual_selected_alias_risk_chain_and_unique_literal_are_display_only_both_formats(){
    use gitdock_core::pb::LocalConfigQuery;
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        for (key,value) in [
            ("alias.external","!echo gd-private-shell-marker > forbidden-alias-ran"),
            ("alias.indirect","external --opaque-argument"),("alias.loopa","loopb"),("alias.loopb","loopa"),
            ("alias.recent","log -5 --oneline"),("alias.secret","log -- gd-private-secret-path"),
            ("alias.duplicate","status"),("alias.duplicate","external"),("alias.empty",""),
            ("alias.leading","  !echo gd-private-shell-marker"),("alias.quoted","'external'"),
        ]{git(dir,&["config","--local","--add",key,value]);}
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);let Reply::AliasConfig(v)=c.call(Action::AliasConfig(LocalConfigQuery{tree_id:repo.tree_id.clone()}))else{panic!("actual alias metadata")};
        assert!(v.direct_source_observed);assert_eq!(v.tree_id,repo.tree_id);
        let row=|name:&str|v.aliases.iter().find(|r|r.display_name==name).unwrap();
        assert!(row("external").external_possible&&row("external").shell_like_count==1&&row("external").safe_literal_preview.is_empty());
        assert!(row("indirect").external_possible&&row("indirect").shell_like_count==0&&row("indirect").expansion_unknown&&row("indirect").safe_literal_preview.is_empty());
        assert!(row("loopa").cycle_possible&&row("loopa").safe_literal_preview.is_empty());
        assert!(row("loopb").cycle_possible);
        assert_eq!(row("recent").safe_literal_preview,"log -5 --oneline");assert!(!row("recent").external_possible&&!row("recent").cycle_possible);
        assert!(row("secret").safe_literal_preview.is_empty()&&row("secret").expansion_unknown);
        assert_eq!(row("duplicate").definitions,2);assert!(row("duplicate").external_possible&&row("duplicate").expansion_unknown&&row("duplicate").safe_literal_preview.is_empty());
        assert_eq!(row("empty").empty_count,1);assert!(row("empty").safe_literal_preview.is_empty());
        assert!(row("leading").external_possible&&row("leading").safe_literal_preview.is_empty());
        assert!(row("quoted").expansion_unknown&&row("quoted").safe_literal_preview.is_empty());
        let bytes=v.encode_to_vec();for marker in ["gd-private-shell-marker","gd-private-secret-path","--opaque-argument","forbidden-alias-ran"]{
            assert!(!bytes.windows(marker.len()).any(|s|s==marker.as_bytes()));
        }
        assert_unchanged(&before,dir);assert!(!dir.join("forbidden-alias-ran").exists());c.close_cleanly();
    }
}
#[path = "protocol/index_export_tree_boundaries.rs"]
mod index_export_tree_boundaries;

#[test]
fn explicit_selected_direct_identity_pair_and_separate_native_author_committer_both_formats(){
    use gitdock_core::pb::{IdentityLocalDraftReadQuery,DirectIdentityField,DirectIdentitySigning,IdentityVariableQuery};
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["config","--local","user.name","Fixture Original"]);
        git(dir,&["config","--local","user.email","fixture-original@example.invalid"]);
        git(dir,&["config","--local","commit.gpgsign","false"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=||Action::IdentityLocalDraftRead(IdentityLocalDraftReadQuery{tree_id:repo.tree_id.clone(),explicitly_read_direct_identity:true});
        let before=snapshot(dir);
        assert!(matches!(c.call(Action::IdentityLocalDraftRead(IdentityLocalDraftReadQuery{tree_id:repo.tree_id.clone(),explicitly_read_direct_identity:false})),Reply::Failure(f) if f.code==ErrorCode::TrustRequired as i32));
        let Reply::IdentityVariable(redacted)=c.call(Action::IdentityVariable(IdentityVariableQuery{tree_id:repo.tree_id.clone(),role:String::new()}))else{panic!("legacy redacted identity")};
        assert!(!redacted.encode_to_vec().windows(b"fixture-original@example.invalid".len()).any(|v|v==b"fixture-original@example.invalid"));
        let Reply::IdentityLocalDraftRead(v)=c.call(q())else{panic!("explicit actual local pair")};
        assert_eq!(v.tree_id,repo.tree_id);assert!(v.direct_scope_observed&&!v.effective_available);
        assert_eq!(v.name_state,DirectIdentityField::DirectIdentityValid as i32);assert_eq!(v.email_state,DirectIdentityField::DirectIdentityValid as i32);
        assert_eq!((v.name_count,v.email_count),(1,1));assert_eq!(v.local_name,"Fixture Original");assert_eq!(v.local_email,"fixture-original@example.invalid");
        assert_eq!(v.signing_state,DirectIdentitySigning::False as i32);
        assert!(v.native_check_attempted&&v.native_author_verified&&v.native_committer_verified,
            "isolated literal identity native stages ({format}): {:?}",v.native_observations);
        assert_eq!(v.native_observations.iter().map(|o|o.stage.as_str()).collect::<Vec<_>>(),["init","author","committer"]);
        assert!(v.native_observations.iter().all(|o|o.exit_observed&&o.exit_status==0&&o.stderr_bytes==0));
        assert_eq!(v.native_observations[0].stdout_bytes,0);assert!(v.native_observations[1..].iter().all(|o|o.stdout_bytes>0));
        assert_unchanged(&before,dir);
        let Reply::IdentityLocalDraftRead(again)=c.call(q())else{panic!("fresh actual direct pair")};assert_eq!(again,v);assert_unchanged(&before,dir);
        // This actual fixture include points to another identity. The
        // selected direct source must not expand it, or report effective
        // author/committer identity from the isolated native check.
        let hidden=dir.join(".git").join("identity-external-fixture");
        std::fs::write(&hidden,b"[user]\n name = Hidden Include Fixture\n email = hidden-include@example.invalid\n").unwrap();
        git(dir,&["config","--local","--add","include.path","identity-external-fixture"]);
        let include_before=snapshot(dir);
        let Reply::IdentityLocalDraftRead(include)=c.call(q())else{panic!("actual direct selected identity with unexpanded include")};
        assert_eq!(include.include_count,1);assert_eq!(include.local_name,v.local_name);assert_eq!(include.local_email,v.local_email);assert!(include.native_author_verified&&include.native_committer_verified&&!include.effective_available);
        assert!(!include.encode_to_vec().windows(b"Hidden Include Fixture".len()).any(|bytes|bytes==b"Hidden Include Fixture"));
        assert!(!include.encode_to_vec().windows(b"hidden-include@example.invalid".len()).any(|bytes|bytes==b"hidden-include@example.invalid"));
        assert_unchanged(&include_before,dir);
        git(dir,&["config","--local","--unset-all","include.path"]);
        git(dir,&["config","--local","--add","user.email","private-duplicate@example.invalid"]);
        let duplicate=snapshot(dir);let Reply::IdentityLocalDraftRead(ambiguous)=c.call(q())else{panic!("ambiguous actual direct email")};
        assert_eq!(ambiguous.email_state,DirectIdentityField::DirectIdentityAmbiguous as i32);assert_eq!(ambiguous.email_count,2);assert!(ambiguous.local_email.is_empty()&&!ambiguous.native_check_attempted&&!ambiguous.native_author_verified&&!ambiguous.native_committer_verified&&ambiguous.native_observations.is_empty());
        assert_eq!(ambiguous.name_state,DirectIdentityField::DirectIdentityValid as i32);assert_eq!(ambiguous.local_name,"Fixture Original");assert!(!ambiguous.effective_available);
        assert!(!ambiguous.encode_to_vec().windows(b"fixture-original@example.invalid".len()).any(|bytes|bytes==b"fixture-original@example.invalid"));
        assert!(!ambiguous.encode_to_vec().windows(b"private-duplicate@example.invalid".len()).any(|v|v==b"private-duplicate@example.invalid"));assert_unchanged(&duplicate,dir);
        git(dir,&["config","--local","--unset-all","user.email"]);
        let missing_before=snapshot(dir);let Reply::IdentityLocalDraftRead(missing)=c.call(q())else{panic!("actual missing email")};
        assert_eq!(missing.email_state,DirectIdentityField::DirectIdentityMissing as i32);assert!(missing.local_email.is_empty()&&!missing.native_check_attempted&&!missing.effective_available);assert_unchanged(&missing_before,dir);
        git(dir,&["config","--local","user.email","fixture-original@example.invalid"]);
        git(dir,&["config","--local","user.name","bad\nprivate-invalid"]);
        let invalid_before=snapshot(dir);let Reply::IdentityLocalDraftRead(invalid)=c.call(q())else{panic!("actual invalid literal name")};
        assert_eq!(invalid.name_state,DirectIdentityField::DirectIdentityInvalid as i32);assert!(invalid.local_name.is_empty()&&!invalid.native_check_attempted);assert_unchanged(&invalid_before,dir);
        assert!(!invalid.encode_to_vec().windows(b"private-invalid".len()).any(|v|v==b"private-invalid"));
        c.close_cleanly();
    }
}

#[path = "protocol/preview_metadata_scope.rs"]
mod preview_metadata_scope;

#[path = "protocol/contributor_expansion.rs"]
mod contributor_expansion;

#[test]
fn merge_message_actual_source_changed_missing_and_fresh_readback_both_formats(){
    use gitdock_core::pb::MergeMessageQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let p=d.path();
        std::fs::write(p.join("base"),b"base\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);let base=oid(p);
        git(p,&["switch","-c","source"]);std::fs::write(p.join("incoming"),b"source\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","incoming first"]);let right=oid(p);
        git(p,&["branch","source-alias"]);git(p,&["switch","main"]);std::fs::write(p.join("target"),b"target\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","target"]);let left=oid(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let q=MergeMessageQuery{tree_id:repo.tree_id,left_oid:left.clone(),right_oid:right.clone(),base_oid:base.clone(),..Default::default()};
        let read=|c:&mut Client,q:MergeMessageQuery|{let r=c.call(Action::MergeMessage(q));let Reply::MergeMessage(v)=r else{panic!("actual source summary: {r:?}")};assert!(v.source_rechecked);assert_eq!(v.source_binding.len(),32);v};
        let before=snapshot(p);let v=read(&mut c,q.clone());assert_eq!(v.target_refs,vec!["refs/heads/main"]);assert_eq!(v.source_refs,vec!["refs/heads/source","refs/heads/source-alias"]);assert_eq!(v.sources.len(),1);assert_eq!(v.sources[0].oid,right);assert_eq!(v.sources[0].subject,"incoming first");
        let oracle=git(p,&["log","--format=%H%x00%s","--reverse",&format!("{left}..{right}")]);assert_eq!(oracle,format!("{right}\0incoming first\n").as_bytes());
        let confirm=MergeMessageQuery{expected_source_binding:v.source_binding.clone(),..q.clone()};
        let again=read(&mut c,confirm.clone());assert_eq!(again.source_binding,v.source_binding);assert_eq!(again.text,v.text);assert_eq!(again.sources,v.sources);assert_unchanged(&before,p);
        assert!(matches!(c.call(Action::MergeMessage(MergeMessageQuery{expected_source_binding:vec![0;32],..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        git(p,&["update-ref","refs/heads/source",&left,&right]);let changed=snapshot(p);
        assert!(matches!(c.call(Action::MergeMessage(confirm.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::MergeMessage(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,p);
        git(p,&["update-ref","-d","refs/heads/source",&left]);let missing=snapshot(p);
        assert!(matches!(c.call(Action::MergeMessage(confirm)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::MergeMessage(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&missing,p);
        let Reply::Repository(repo)=c.open(p,true)else{panic!("reopen")};
        let fresh=read(&mut c,MergeMessageQuery{tree_id:repo.tree_id,..q});assert_eq!(fresh.source_refs,vec!["refs/heads/source-alias"]);assert_ne!(fresh.source_binding,v.source_binding);
        assert_unchanged(&missing,p);
    }
}

#[cfg(target_os="linux")]
#[test]
fn first_commit_bound_remote_config_exact_physical_read_no_legacy_change(){
    use gitdock_core::pb::{FirstCommitRemoteConfigScope,LocalConfigQuery,RemoteConfigQuery};
    use sha2::{Digest,Sha256};use std::os::unix::fs::MetadataExt;
    for format in ["sha1","sha256"]{
        let temp=workspace_fixture(format);let root=temp.path().canonicalize().unwrap();let meta=root.join(".git");let config=meta.join("config");
        std::fs::write(root.join("draft.txt"),b"first
").unwrap();git(&root,&["add","draft.txt"]);git(&root,&["commit","-qm","native first"]);
        let head=oid(&root);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(&root,true)else{panic!("first commit open")};
        assert_eq!(repo.head_oid,head);let legacy=RemoteConfigQuery{tree_id:repo.tree_id.clone(),first_commit:None};
        assert_eq!(legacy.encode_to_vec(),LocalConfigQuery{tree_id:repo.tree_id.clone()}.encode_to_vec());
        let scope=||{let r=std::fs::metadata(&root).unwrap();let g=std::fs::metadata(&meta).unwrap();let f=std::fs::metadata(&config).unwrap();
            FirstCommitRemoteConfigScope{expected_head_oid:head.clone(),expected_config_sha256:Sha256::digest(std::fs::read(&config).unwrap()).to_vec(),
                root_device:r.dev(),root_inode:r.ino(),git_device:g.dev(),git_inode:g.ino(),config_device:f.dev(),config_inode:f.ino()}};
        let bound=|scope|RemoteConfigQuery{tree_id:repo.tree_id.clone(),first_commit:Some(scope)};
        let first=scope();let before=snapshot(&root);
        let Reply::RemoteConfig(v)=c.call(Action::RemoteConfig(bound(first.clone())))else{panic!("actual bound remote read")};
        assert!(v.remotes.is_empty()&&v.bound_first_commit_oid==head);assert_eq!(snapshot(&root),before);
        let Reply::RemoteConfig(unbound)=c.call(Action::RemoteConfig(legacy.clone()))else{panic!("legacy read")};assert!(unbound.bound_first_commit_oid.is_empty()&&unbound.remotes.is_empty());
        let mut wrong=first.clone();wrong.root_inode^=1;assert!(matches!(c.call(Action::RemoteConfig(bound(wrong))),Reply::Failure(_)));
        let mut wrong=first.clone();wrong.git_inode^=1;assert!(matches!(c.call(Action::RemoteConfig(bound(wrong))),Reply::Failure(_)));
        let mut wrong=first.clone();wrong.config_inode^=1;assert!(matches!(c.call(Action::RemoteConfig(bound(wrong))),Reply::Failure(_)));
        let mut wrong=first.clone();wrong.expected_config_sha256[0]^=1;assert!(matches!(c.call(Action::RemoteConfig(bound(wrong))),Reply::Failure(_)));
        assert_eq!(snapshot(&root),before);
        // Actual first object is a loose object. Corrupt/trailing bytes and
        // missing local object must fail rather than traversing alternates.
        let object=meta.join("objects").join(&head[..2]).join(&head[2..]);let object_bytes=std::fs::read(&object).unwrap();
        let object_mode=std::fs::metadata(&object).unwrap().permissions();
        let parked=object.with_extension("actor-parked");
        for broken in [vec![0u8;object_bytes.len()],{let mut v=object_bytes.clone();v.push(0);v}]{
            std::fs::rename(&object,&parked).unwrap();std::fs::write(&object,broken).unwrap();
            let corrupt=snapshot(&root);assert!(matches!(c.call(Action::RemoteConfig(bound(first.clone()))),Reply::Failure(_)));
            assert_eq!(snapshot(&root),corrupt);std::fs::remove_file(&object).unwrap();std::fs::rename(&parked,&object).unwrap();
        }
        let alt=TempDir::new().unwrap();let alternate=alt.path().canonicalize().unwrap();
        let alt_leaf=alternate.join(&head[..2]).join(&head[2..]);std::fs::create_dir_all(alt_leaf.parent().unwrap()).unwrap();std::fs::copy(&object,&alt_leaf).unwrap();
        std::fs::rename(&object,&parked).unwrap();let alternate_file=meta.join("objects/info/alternates");
        std::fs::write(&alternate_file,format!("{}\n",alternate.display())).unwrap();assert_eq!(git(&root,&["cat-file","-t",&head]),b"commit\n");
        let alternate_source=snapshot(&root);assert!(matches!(c.call(Action::RemoteConfig(bound(first.clone()))),Reply::Failure(_)));assert_eq!(snapshot(&root),alternate_source);
        std::fs::remove_file(alternate_file).unwrap();std::fs::rename(&parked,&object).unwrap();
        assert_eq!(snapshot(&root),before);
        // Actual native packed-only candidate is not part of the bounded
        // loose-object scope, even though ordinary Git can still read it.
        git(&root,&["repack","-ad"]);git(&root,&["prune-packed"]);assert!(!object.exists());assert_eq!(git(&root,&["cat-file","-t",&head]),b"commit\n");
        let packed=snapshot(&root);assert!(matches!(c.call(Action::RemoteConfig(bound(first.clone()))),Reply::Failure(_)));assert_eq!(snapshot(&root),packed);
        std::fs::create_dir_all(object.parent().unwrap()).unwrap();std::fs::write(&object,&object_bytes).unwrap();std::fs::set_permissions(&object,object_mode).unwrap();
        let restored=snapshot(&root);assert!(matches!(c.call(Action::RemoteConfig(bound(first.clone()))),Reply::RemoteConfig(v) if v.bound_first_commit_oid==head));assert_eq!(snapshot(&root),restored);
        // Independent disposable actor replaces the direct config inode at
        // identical spelling/bytes; old scope fails, explicit fresh works.
        let original=std::fs::read(&config).unwrap();let replacement=meta.join("config.actor");
        std::fs::write(&replacement,&original).unwrap();std::fs::rename(&replacement,&config).unwrap();
        assert_ne!(scope().config_inode,first.config_inode);let same_bytes=snapshot(&root);
        assert!(matches!(c.call(Action::RemoteConfig(bound(first))),Reply::Failure(_)));let fresh=scope();
        assert!(matches!(c.call(Action::RemoteConfig(bound(fresh.clone()))),Reply::RemoteConfig(v) if v.bound_first_commit_oid==head&&v.remotes.is_empty()));
        assert_eq!(snapshot(&root),same_bytes);
        git(&root,&["config","remote.review-mirror.url","https://example.invalid/GD223_PRIVATE_CANARY"]);
        let configured=snapshot(&root);assert!(matches!(c.call(Action::RemoteConfig(bound(fresh))),Reply::Failure(_)));
        let current=scope();let Reply::RemoteConfig(v)=c.call(Action::RemoteConfig(bound(current.clone())))else{panic!("fresh configured scope")};
        assert_eq!(v.bound_first_commit_oid,head);assert_eq!(v.remotes.len(),1);assert_eq!(v.remotes[0].display_name,"review-mirror");
        assert!(!v.encode_to_vec().windows(b"GD223_PRIVATE_CANARY".len()).any(|w|w==b"GD223_PRIVATE_CANARY"));assert_eq!(snapshot(&root),configured);
        git(&root,&["commit","--allow-empty","-qm","fixture actor advanced"]);let changed=snapshot(&root);
        assert!(matches!(c.call(Action::RemoteConfig(bound(current))),Reply::Failure(_)));
        // Existing unbound GD047 behavior is unchanged even after HEAD drift.
        assert!(matches!(c.call(Action::RemoteConfig(legacy)),Reply::RemoteConfig(v) if v.bound_first_commit_oid.is_empty()&&v.remotes.len()==1));
        let Reply::Repository(reopened)=c.open(&root,true)else{panic!("actor reopen")};
        let mut not_first=scope();not_first.expected_head_oid=reopened.head_oid;assert!(matches!(c.call(Action::RemoteConfig(bound(not_first))),Reply::Failure(_)));
        assert_eq!(snapshot(&root),changed);c.close_cleanly();
    }
}
