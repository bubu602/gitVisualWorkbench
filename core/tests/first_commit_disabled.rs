//! Ordinary installed core must never expose the fixture-only transaction
//! authorization flow, even after explicit trust/open and forged confirmation.
use gitdock_core::pb::{self,request::Action,response::Result as Reply,Request,Response};
use prost::Message;
use std::{io::{Read,Write},process::{Command,Stdio,Child},path::{Path,PathBuf}};
mod support;
fn executable()->PathBuf{
    std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join(if cfg!(windows){"git.exe"}else{"git"}))
        .find(|p|p.is_file()).unwrap().canonicalize().unwrap()
}
fn git(exe:&Path,root:&Path,args:&[&str])->Vec<u8>{
    let mut c=Command::new(exe);
    for (k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){c.env_remove(k);}}
    let o=c.current_dir(root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .env("GIT_OPTIONAL_LOCKS","0").env("GIT_ALLOW_PROTOCOL","").args(args).output().unwrap();
    assert!(o.status.success());o.stdout
}
struct Client(Child,u64);
impl Client{
    fn call(&mut self,action:Action)->Reply{
        self.1+=1;let id=self.1;
        let payload=Request{request_id:id,generation:id,action:Some(action)}.encode_to_vec();
        let out=self.0.stdin.as_mut().unwrap();out.write_all(&(payload.len() as u32).to_be_bytes()).unwrap();out.write_all(&payload).unwrap();out.flush().unwrap();
        let input=self.0.stdout.as_mut().unwrap();let mut size=[0;4];input.read_exact(&mut size).unwrap();
        let size=u32::from_be_bytes(size) as usize;assert!((1..=1024*1024).contains(&size));
        let mut bytes=vec![0;size];input.read_exact(&mut bytes).unwrap();let r=Response::decode(bytes.as_slice()).unwrap();
        assert_eq!((r.request_id,r.generation),(id,id));r.result.unwrap()
    }
}
impl Drop for Client{fn drop(&mut self){self.0.stdin.take();let _=self.0.kill();let _=self.0.wait();}}
#[test]
fn normal_core_refuses_all_first_commit_transaction_protocol_actions(){
    let exe=executable();
    for format in ["sha1","sha256"]{
        let dir=support::TempDir::new().unwrap();let root=dir.path();
        git(&exe,root,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        std::fs::write(root.join("file"),b"staged\n").unwrap();
        git(&exe,root,&["add","--","file"]);
        let before=std::fs::read(root.join(".git/index")).unwrap();
        let refs=git(&exe,root,&["for-each-ref"]);
        let mut c=Client(Command::new(env!("CARGO_BIN_EXE_gitdock-core")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap(),0);
        assert!(matches!(c.call(Action::Hello(pb::Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(h) if h.read_only));
        assert!(matches!(c.call(Action::Open(pb::Open{directory:root.to_str().unwrap().into(),trusted:true, terminal_return:None})),Reply::Repository(_)));
        let plan=vec![1;32];let q=pb::FirstCommitTaskRequest{plan_id:plan.clone()};
        for a in [
            Action::FirstCommitReview(pb::FirstCommitReviewRequest{}),
            Action::FirstCommitConfirm(pb::FirstCommitConfirmRequest{plan_id:plan,receipt_digest:vec![2;32],challenge:vec![3;32],explicitly_confirmed:true}),
            Action::FirstCommitStatus(q.clone()),Action::FirstCommitReconcile(q)
        ]{
            assert!(matches!(c.call(a),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
        }
        assert!(matches!(c.call(Action::StageCandidate(pb::StageCandidateQuery{
            tree_id:"unregistered".into(),selection:None,total_rows:1,selected:vec![pb::StageEdit{hunk:0,added:true,ordinal:0}]
        })),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
        assert!(matches!(c.call(Action::StageConfirm(pb::StageConfirmRequest{
            tree_id:"unregistered".into(),receipt_digest:vec![1;32],challenge:vec![2;32],explicitly_confirmed:true
        })),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
        assert_eq!(std::fs::read(root.join(".git/index")).unwrap(),before);
        assert_eq!(git(&exe,root,&["for-each-ref"]),refs);
        assert!(!root.join(".git/index.lock").exists());
    }
}

#[test]
fn occupancy_probe_scopes_actual_worktree_and_never_removes_lock(){
    let exe=executable();
    for format in ["sha1","sha256"]{
        let dir=support::TempDir::new().unwrap();let root=dir.path();
        git(&exe,root,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        git(&exe,root,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","--allow-empty","-qm","fixture"]);
        let worktrees=support::TempDir::new().unwrap();let other=worktrees.path().join("linked");
        git(&exe,root,&["worktree","add","-qb","linked",other.to_str().unwrap()]);
        let mut c=Client(Command::new(env!("CARGO_BIN_EXE_gitdock-core")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap(),0);
        assert!(matches!(c.call(Action::Hello(pb::Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(h) if h.read_only));
        let Reply::Repository(repo)=c.call(Action::Open(pb::Open{directory:other.to_str().unwrap().into(),trusted:true, terminal_return:None})) else{panic!("linked worktree")};
        let lock=PathBuf::from(&repo.git_dir).join("index.lock");
        assert_ne!(lock,root.join(".git/index.lock"));let q=pb::WriteOccupancyQuery{tree_id:repo.tree_id.clone()};
        assert!(matches!(c.call(Action::WriteOccupancy(q.clone())),Reply::WriteOccupancy(v) if v.state==pb::WriteOccupancyState::Absent as i32 && v.tree_id==repo.tree_id));
        std::fs::write(root.join(".git/index.lock"),b"main foreign").unwrap();
        assert!(matches!(c.call(Action::WriteOccupancy(q.clone())),Reply::WriteOccupancy(v) if v.state==pb::WriteOccupancyState::Absent as i32));
        std::fs::write(&lock,b"foreign").unwrap();
        assert!(matches!(c.call(Action::WriteOccupancy(q.clone())),Reply::WriteOccupancy(v) if v.state==pb::WriteOccupancyState::Present as i32&&v.regular_lock_file));
        assert_eq!(std::fs::read(&lock).unwrap(),b"foreign");
        assert!(matches!(c.call(Action::WriteOccupancy(pb::WriteOccupancyQuery{tree_id:repo.repo_id.clone()})),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
        std::fs::remove_file(&lock).unwrap();
        #[cfg(unix)]{
            use std::os::unix::fs::symlink;
            let target=worktrees.path().join("foreign");std::fs::write(&target,b"private fixture").unwrap();symlink(&target,&lock).unwrap();
            assert!(matches!(c.call(Action::WriteOccupancy(q.clone())),Reply::WriteOccupancy(v) if v.state==pb::WriteOccupancyState::Present as i32&&!v.regular_lock_file));
            assert_eq!(std::fs::read(&target).unwrap(),b"private fixture");assert!(std::fs::symlink_metadata(&lock).unwrap().file_type().is_symlink());
            std::fs::remove_file(&lock).unwrap();
        }
        assert!(matches!(c.call(Action::WriteOccupancy(q)),Reply::WriteOccupancy(v) if v.state==pb::WriteOccupancyState::Absent as i32));
        assert_eq!(std::fs::read(root.join(".git/index.lock")).unwrap(),b"main foreign");
        std::fs::remove_file(root.join(".git/index.lock")).unwrap();
    }
}
