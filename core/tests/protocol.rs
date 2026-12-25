// Real core subprocess, real local disposable Git repositories, no network.
use gitdock_core::pb::{request::Action, response::Result as Reply, Cancel, Detail, ErrorCode,
    Hello, History, Open, Request, Response};
use prost::Message;
use std::{io::{Read, Write}, path::{Path, PathBuf}, process::{Child, Command, Stdio}};
use tempfile::TempDir;

fn executable() -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d| d.join(
        if cfg!(windows) { "git.exe" } else { "git" }
    )).find(|p| p.is_file()).expect("Git must be installed").canonicalize().unwrap()
}
fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new(executable()).current_dir(dir).args(args)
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
    fn new() -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_gitdock-core"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        Self { child, id: 0 }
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
        self.call(Action::Open(Open { directory: path.to_str().unwrap().into(), trusted }))
    }
}
impl Drop for Client { fn drop(&mut self) { self.child.stdin.take(); let _=self.child.kill(); let _=self.child.wait(); } }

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
    let query=|offset| Action::History(History { tree_id:repo.tree_id.clone(),scope:String::new(),offset,limit:1 });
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
fn unborn_and_large_blob_degrade() {
    let d=fixture();let dir=d.path();let mut c=Client::new();c.hello();
    let Reply::Repository(empty)=c.open(dir,true) else {panic!("open unborn failed")};
    assert!(empty.head_oid.is_empty());
    let Reply::History(empty_page)=c.call(Action::History(History{tree_id:empty.tree_id,scope:String::new(),offset:0,limit:30})) else {panic!("unborn history failed")};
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
