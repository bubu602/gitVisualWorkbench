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
        assert!(matches!(c.call(Action::Open(pb::Open{directory:root.to_str().unwrap().into(),trusted:true})),Reply::Repository(_)));
        let plan=vec![1;32];let q=pb::FirstCommitTaskRequest{plan_id:plan.clone()};
        for a in [
            Action::FirstCommitReview(pb::FirstCommitReviewRequest{}),
            Action::FirstCommitConfirm(pb::FirstCommitConfirmRequest{plan_id:plan,receipt_digest:vec![2;32],challenge:vec![3;32],explicitly_confirmed:true}),
            Action::FirstCommitStatus(q.clone()),Action::FirstCommitReconcile(q)
        ]{
            assert!(matches!(c.call(a),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
        }
        assert_eq!(std::fs::read(root.join(".git/index")).unwrap(),before);
        assert_eq!(git(&exe,root,&["for-each-ref"]),refs);
        assert!(!root.join(".git/index.lock").exists());
    }
}
