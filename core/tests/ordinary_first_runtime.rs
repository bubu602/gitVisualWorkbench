// Normal core binary; only fresh disposable ordinary sources. The first
// milestone deliberately returns an immutable private candidate, not a write.
#[cfg(target_os="linux")]
mod linux{
use gitdock_core::pb::{self,request::Action,response::Result as Reply,Request,Response};
use prost::Message;
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write},path::{Path,PathBuf},process::{Child,Command,Stdio}};
fn exe()->PathBuf{std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_file()).unwrap().canonicalize().unwrap()}
fn pinned(git:&Path)->bool{option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(Sha256::digest(fs::read(git).unwrap()).iter().map(|b|format!("{b:02x}")).collect::<String>().as_str())}
struct Client(Child,u64);
impl Client{
fn new(git:&Path)->Self{let mut c=Self(Command::new(env!("CARGO_BIN_EXE_gitdock-core")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap(),0);
    assert!(matches!(c.call(1,Action::Hello(pb::Hello{major:1,git_executable:git.to_string_lossy().into_owned()})),Reply::Hello(h)if h.read_only));c}
fn call(&mut self,g:u64,a:Action)->Reply{self.1+=1;let data=Request{request_id:self.1,generation:g,action:Some(a)}.encode_to_vec();
let i=self.0.stdin.as_mut().unwrap();i.write_all(&(data.len() as u32).to_be_bytes()).unwrap();i.write_all(&data).unwrap();i.flush().unwrap();
let o=self.0.stdout.as_mut().unwrap();let mut l=[0;4];o.read_exact(&mut l).unwrap_or_else(|e|panic!("ordinary fixture reply missing generation {g}: {e}"));let n=u32::from_be_bytes(l) as usize;assert!((1..=1024*1024).contains(&n));let mut b=vec![0;n];o.read_exact(&mut b).unwrap();let r=Response::decode(b.as_slice()).unwrap();assert_eq!((r.request_id,r.generation),(self.1,g));r.result.unwrap()}
}
impl Drop for Client{fn drop(&mut self){self.0.stdin.take();let _=self.0.kill();let _=self.0.wait();}}
fn git(exe:&Path,root:&Path,args:&[&str])->Vec<u8>{let o=Command::new(exe).current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","").args(args).output().unwrap();assert!(o.status.success(),"{args:?}");o.stdout}
fn snapshot(root:&Path)->std::collections::BTreeMap<PathBuf,Vec<u8>>{fn walk(root:&Path,p:&Path,out:&mut std::collections::BTreeMap<PathBuf,Vec<u8>>){for e in fs::read_dir(p).unwrap(){let e=e.unwrap();if e.file_type().unwrap().is_dir(){out.insert(e.path().strip_prefix(root).unwrap().to_owned(),vec![]);walk(root,&e.path(),out);}else{out.insert(e.path().strip_prefix(root).unwrap().to_owned(),fs::read(e.path()).unwrap());}}}let mut map=std::collections::BTreeMap::new();walk(root,root,&mut map);map}
#[test]
fn ordinary_first_candidate_and_native_absent_cas(){
    let exe=exe();if !pinned(&exe){return;}
    for fmt in ["sha1","sha256"]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();
        git(&exe,&root,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        fs::write(root.join("draft.txt"),b"first staged content\n").unwrap();git(&exe,&root,&["add","--","draft.txt"]);
        let before=snapshot(&root);let raw=fs::read(root.join(".git/index")).unwrap();
        let mut c=Client::new(&exe);
        let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("ordinary open")};
        assert!(r.head_oid.is_empty());let q=pb::OrdinaryFirstPlanRequest{tree_id:r.tree_id,path_key:b"draft.txt".to_vec(),author_name:"Fixture Author".into(),author_email:"fixture@example.invalid".into(),message:"first explicit commit".into(),explicitly_review:true,explicitly_private_backup:true};
        let mut wrong=q.clone();wrong.explicitly_private_backup=false;assert!(matches!(c.call(3,Action::OrdinaryFirstPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.author_name="Bad\nName".into();assert!(matches!(c.call(3,Action::OrdinaryFirstPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.path_key=b"../draft.txt".to_vec();assert!(matches!(c.call(3,Action::OrdinaryFirstPlan(wrong)),Reply::Failure(_)));
        let reply=c.call(3,Action::OrdinaryFirstPlan(q.clone()));let Reply::OrdinaryFirstPlan(p)=reply else{panic!("plan {reply:?}")};
        assert!(p.independently_restored&&p.source_unchanged&&p.publication_authorized);assert_eq!(p.raw_index_digest,Sha256::digest(&raw).to_vec());
        assert_eq!(p.author,"Fixture Author <fixture@example.invalid>");assert_eq!(p.message,q.message);
        let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",p.vault_id));
        assert!(vault.join("enrollment").is_file());
        assert_eq!(git(&exe,&vault.join("candidate"),&["cat-file","commit",&p.candidate_oid]).split(|b|*b==b'\n').next().unwrap(),format!("tree {}",p.tree_oid).as_bytes());
        assert_eq!(git(&exe,&vault.join("candidate"),&["show",&format!("{}:draft.txt",p.candidate_oid)]),b"first staged content\n");
        assert!(fs::read_dir(vault.join("vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).filter(|e|e.file_name().to_string_lossy().starts_with("backup-")).any(|e|fs::read(e.path()).unwrap()==raw));
        assert_eq!(before,snapshot(&root));assert!(!root.join(".git/refs/heads/main").exists());
        let confirm=pb::OrdinaryFirstConfirmRequest{tree_id:q.tree_id.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true};
        let mut wrong=confirm.clone();wrong.challenge[0]^=1;assert!(matches!(c.call(3,Action::OrdinaryFirstConfirm(wrong)),Reply::Failure(_)));
        assert!(matches!(c.call(4,Action::OrdinaryFirstConfirm(confirm.clone())),Reply::Failure(_)));
        let reply=c.call(3,Action::OrdinaryFirstConfirm(confirm.clone()));let Reply::OrdinaryFirstConfirm(done)=reply else{panic!("confirm {reply:?}")};
        assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,p.candidate_oid);
        assert_eq!(git(&exe,&root,&["rev-parse","HEAD"]),format!("{}\n",p.candidate_oid).as_bytes());
        assert_eq!(git(&exe,&root,&["rev-list","--count","HEAD"]),b"1\n");
        assert_eq!(git(&exe,&root,&["show","HEAD:draft.txt"]),b"first staged content\n");
        assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);assert_eq!(fs::read(root.join("draft.txt")).unwrap(),b"first staged content\n");
        // Reflog identity must come from the explicit typed confirmation, not ambient OS Git identity.
        let log=fs::read_to_string(root.join(".git/logs/refs/heads/main")).unwrap();
        assert!(log.contains("Fixture Author <fixture@example.invalid> "));
        let after=snapshot(&root);
        assert!(matches!(c.call(3,Action::OrdinaryFirstConfirm(confirm)),Reply::OrdinaryFirstConfirm(s)if s.task_id==done.task_id));
        drop(c);let mut c=Client::new(&exe);
        let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("ordinary reopen")};
        let recover=pb::OrdinaryFirstRecoverRequest{tree_id:r.tree_id,vault_id:p.vault_id.clone()};
        let reply=c.call(5,Action::OrdinaryFirstRecover(recover.clone()));let Reply::OrdinaryFirstRecover(rec)=reply else{panic!("recover {reply:?}")};
        assert_eq!(rec.task_id,done.task_id);assert_eq!(rec.verified_commit_oid,p.candidate_oid);
        assert_eq!(after,snapshot(&root));
        let raw_record=fs::read_dir(vault.join("vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).find(|e|e.file_name().to_string_lossy().starts_with("backup-")&&fs::read(e.path()).unwrap()==raw).unwrap().path();
        use std::os::unix::fs::PermissionsExt;fs::set_permissions(&raw_record,fs::Permissions::from_mode(0o600)).unwrap();
        let mut damaged=raw.clone();damaged[4]^=1;fs::write(&raw_record,damaged).unwrap();
        assert!(matches!(c.call(6,Action::OrdinaryFirstRecover(recover)),Reply::Failure(_)));
        assert_eq!(after,snapshot(&root));
        fs::remove_dir_all(&vault).unwrap();
        assert!(matches!(c.call(7,Action::OrdinaryFirstPlan(q)),Reply::Failure(_)));
    }
}
#[test]
fn ordinary_first_stale_and_foreign_lock_refusal(){
    let exe=exe();if !pinned(&exe){return;}
    let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();
    git(&exe,&root,&["init","-q","--template=","-b","main"]);
    fs::write(root.join("draft.txt"),b"first staged content\n").unwrap();git(&exe,&root,&["add","--","draft.txt"]);
    let mut c=Client::new(&exe);
    let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("ordinary open")};
    let q=pb::OrdinaryFirstPlanRequest{tree_id:r.tree_id,path_key:b"draft.txt".to_vec(),author_name:"Fixture".into(),author_email:"fixture@example.invalid".into(),message:"first".into(),explicitly_review:true,explicitly_private_backup:true};
    // No transient maintenance process may participate in this exact
    // source-byte comparison. Never remove or ignore an unexpected lock.
    let no_maintenance_lock=|| assert!(matches!(fs::symlink_metadata(root.join(".git/objects/maintenance.lock")),Err(e) if e.kind()==std::io::ErrorKind::NotFound),"unexpected fixture maintenance lock");
    no_maintenance_lock();
    let before=snapshot(&root);
    for (generation,case) in [(3,"lock"),(4,"inode"),(5,"dirty"),(6,"winner")]{
        let reply=c.call(generation,Action::OrdinaryFirstPlan(q.clone()));let Reply::OrdinaryFirstPlan(p)=reply else{panic!("plan {case}: {reply:?}")};
        let confirm=pb::OrdinaryFirstConfirmRequest{tree_id:q.tree_id.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id,receipt_digest:p.receipt_digest,challenge:p.challenge,explicitly_confirmed:true};
        match case{
            "lock"=>fs::write(root.join(".git/index.lock"),b"external lock").unwrap(),
            "inode"=>{let raw=fs::read(root.join(".git/index")).unwrap();fs::write(root.join(".git/index.new"),raw).unwrap();fs::rename(root.join(".git/index.new"),root.join(".git/index")).unwrap();},
            "dirty"=>fs::write(root.join("draft.txt"),b"changed unstaged\n").unwrap(),
            "winner"=>{git(&exe,&root,&["-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=External Fixture","-c","user.email=external@example.invalid","commit","-m","external winner"]);},
            _=>unreachable!()
        }
        no_maintenance_lock();
        let changed=snapshot(&root);
        assert!(matches!(c.call(generation,Action::OrdinaryFirstConfirm(confirm.clone())),Reply::Failure(_)),"{case}");
        assert_eq!(changed,snapshot(&root));
        if case=="lock"{assert_eq!(fs::read(root.join(".git/index.lock")).unwrap(),b"external lock");fs::remove_file(root.join(".git/index.lock")).unwrap();}
        if case=="dirty"{fs::write(root.join("draft.txt"),b"first staged content\n").unwrap();}
        if case!="winner"{assert_eq!(before,snapshot(&root));}
        no_maintenance_lock();
        let same=snapshot(&root);assert!(matches!(c.call(generation,Action::OrdinaryFirstConfirm(confirm)),Reply::Failure(_)));assert_eq!(same,snapshot(&root));
        let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",p.vault_id));
        // Drop the retained session/Store before removing disposable vault.
        if case!="winner"{
            drop(c);c=Client::new(&exe);assert!(matches!(c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None})),Reply::Repository(_)));
        }
        fs::remove_dir_all(vault).unwrap();
    }
}
const STAGED_CONFIG:&[u8]=b"alpha=1\nbeta=2\ngamma=3\ndelta=4\n";
const LIVE_CONFIG:&[u8]=b"alpha=1\nbeta=2\ngamma=3\ndelta=4\nepsilon=5\nzeta=6\neta=7\n";
fn multi_fixture(exe:&Path,root:&Path,fmt:&str){
    git(exe,root,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    fs::write(root.join("README.md"),b"# Ordinary fixture\n").unwrap();
    fs::write(root.join(".gitignore"),b"*.tmp\n").unwrap();
    fs::write(root.join("config.ini"),STAGED_CONFIG).unwrap();
    git(exe,root,&["add","--","README.md",".gitignore","config.ini"]);
    fs::write(root.join("config.ini"),LIVE_CONFIG).unwrap();
}
fn multi_q(r:pb::Repository)->pb::OrdinaryFirstMultiPlanRequest{
    pb::OrdinaryFirstMultiPlanRequest{tree_id:r.tree_id,path_keys:vec![b"README.md".to_vec(),b".gitignore".to_vec(),b"config.ini".to_vec()],
        author_name:"Fixture Author".into(),author_email:"fixture@example.invalid".into(),message:"first staged content only".into(),explicitly_all_staged:true,explicitly_private_backup:true,explicitly_preserve_live:true}
}
#[test]
fn ordinary_multi_first_commit_preserves_unstaged_seven_lines_both_formats(){
    let exe=exe();if !pinned(&exe){return;}
    for fmt in ["sha1","sha256"]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();multi_fixture(&exe,&root,fmt);
        let raw=fs::read(root.join(".git/index")).unwrap();let before=snapshot(&root);
        let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("open")};
        let q=multi_q(r);
        let mut wrong=q.clone();wrong.path_keys.pop();assert!(matches!(c.call(3,Action::OrdinaryFirstMultiPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.path_keys.push(b"README.md".to_vec());assert!(matches!(c.call(3,Action::OrdinaryFirstMultiPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.explicitly_preserve_live=false;assert!(matches!(c.call(3,Action::OrdinaryFirstMultiPlan(wrong)),Reply::Failure(_)));
        // Unsupported hook is not run, copied, or silently bypassed.
        let hook=root.join(".git/hooks/pre-commit");fs::create_dir_all(hook.parent().unwrap()).unwrap();fs::write(&hook,b"#!/bin/sh\nprintf hook > HOOK_RAN\n").unwrap();
        use std::os::unix::fs::PermissionsExt;fs::set_permissions(&hook,fs::Permissions::from_mode(0o700)).unwrap();
        assert!(matches!(c.call(3,Action::OrdinaryFirstMultiPlan(q.clone())),Reply::Failure(_)));assert!(!root.join("HOOK_RAN").exists());
        fs::remove_file(&hook).unwrap();if !before.contains_key(Path::new(".git/hooks")){fs::remove_dir(hook.parent().unwrap()).unwrap();}
        assert_eq!(snapshot(&root),before);
        assert!(matches!(c.call(3,Action::OrdinaryFirstPlan(pb::OrdinaryFirstPlanRequest{tree_id:q.tree_id.clone(),path_key:b"README.md".to_vec(),author_name:q.author_name.clone(),author_email:q.author_email.clone(),message:q.message.clone(),explicitly_review:true,explicitly_private_backup:true})),Reply::Failure(_)));
        {
            // The original single/equal-content route must stay fail-closed.
            let reply=c.call(3,Action::OrdinaryFirstMultiPlan(q.clone()));
            let Reply::OrdinaryFirstMultiPlan(p)=reply else{panic!("multi candidate {reply:?}")};
            assert!(p.explicit_multi_scope&&p.publication_authorized&&p.independently_restored&&p.source_unchanged);
            assert_eq!(p.raw_index_digest,Sha256::digest(&raw).to_vec());assert_eq!(p.members.len(),3);
            for m in &p.members{
                if m.path_key==b"config.ini"{assert!(m.live_differs);assert_eq!(m.staged_bytes,STAGED_CONFIG.len() as u64);assert_eq!(m.live_bytes,LIVE_CONFIG.len() as u64);}
                else{assert!(!m.live_differs);}
            }
            assert_eq!(p.members.iter().map(|m|m.path_key.clone()).collect::<Vec<_>>(),vec![b".gitignore".to_vec(),b"README.md".to_vec(),b"config.ini".to_vec()]);
            let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",p.vault_id));
            assert_eq!(git(&exe,&vault.join("candidate"),&["show",&format!("{}:config.ini",p.candidate_oid)]),STAGED_CONFIG);
            assert_eq!(git(&exe,&vault.join("independent-restore"),&["show",":config.ini"]),STAGED_CONFIG);
            assert_eq!(fs::read(vault.join("independent-restore/config.ini")).unwrap(),LIVE_CONFIG);
            assert!(fs::read_dir(vault.join("vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).filter(|e|e.file_name().to_string_lossy().starts_with("backup-")).any(|e|fs::read(e.path()).unwrap()==raw));
            assert_eq!(snapshot(&root),before);
            let confirm=pb::OrdinaryFirstConfirmRequest{tree_id:q.tree_id.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true};
            assert!(matches!(c.call(3,Action::OrdinaryFirstConfirm(confirm.clone())),Reply::Failure(_)));
            let mut wrong=confirm.clone();wrong.challenge[0]^=1;assert!(matches!(c.call(3,Action::OrdinaryFirstMultiConfirm(wrong)),Reply::Failure(_)));
            let reply=c.call(3,Action::OrdinaryFirstMultiConfirm(confirm.clone()));let Reply::OrdinaryFirstMultiConfirm(done)=reply else{panic!("multi confirm {reply:?}")};
            assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,p.candidate_oid);
            assert_eq!(git(&exe,&root,&["rev-list","--count","HEAD"]),b"1\n");assert_eq!(git(&exe,&root,&["show","HEAD:config.ini"]),STAGED_CONFIG);
            assert_eq!(git(&exe,&root,&["show","HEAD:README.md"]),b"# Ordinary fixture\n");assert_eq!(git(&exe,&root,&["show","HEAD:.gitignore"]),b"*.tmp\n");
            assert_eq!(fs::read(root.join("config.ini")).unwrap(),LIVE_CONFIG);assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);
            assert_eq!(fs::read(root.join("README.md")).unwrap(),b"# Ordinary fixture\n");assert_eq!(fs::read(root.join(".gitignore")).unwrap(),b"*.tmp\n");
            let commit=String::from_utf8(git(&exe,&root,&["cat-file","commit","HEAD"])).unwrap();assert!(commit.contains("author Fixture Author <fixture@example.invalid> "));assert!(commit.ends_with("first staged content only"));
            let after=snapshot(&root);assert!(matches!(c.call(3,Action::OrdinaryFirstMultiConfirm(confirm)),Reply::OrdinaryFirstMultiConfirm(s)if s.task_id==done.task_id));assert_eq!(snapshot(&root),after);
            drop(c);let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("reopen")};
            let recover=pb::OrdinaryFirstRecoverRequest{tree_id:r.tree_id,vault_id:p.vault_id.clone()};
            assert!(matches!(c.call(4,Action::OrdinaryFirstRecover(recover.clone())),Reply::Failure(_)));
            let reply=c.call(4,Action::OrdinaryFirstMultiRecover(recover.clone()));let Reply::OrdinaryFirstMultiRecover(rec)=reply else{panic!("multi recover {reply:?}")};
            assert_eq!(rec.task_id,done.task_id);assert_eq!(rec.verified_commit_oid,p.candidate_oid);assert_eq!(snapshot(&root),after);
            let raw_record=fs::read_dir(vault.join("vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).find(|e|e.file_name().to_string_lossy().starts_with("backup-")&&fs::read(e.path()).unwrap()==raw).unwrap().path();
            fs::set_permissions(&raw_record,fs::Permissions::from_mode(0o600)).unwrap();let mut damaged=raw.clone();damaged[4]^=1;fs::write(&raw_record,damaged).unwrap();
            assert!(matches!(c.call(5,Action::OrdinaryFirstMultiRecover(recover)),Reply::Failure(_)));
            assert_eq!(snapshot(&root),after);fs::remove_dir_all(vault).unwrap();
        }
    }
}
#[test]
fn ordinary_multi_first_commit_refuses_new_live_change_after_confirmation_plan(){
    let exe=exe();if !pinned(&exe){return;}
    let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();multi_fixture(&exe,&root,"sha1");
    let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("open")};
    let q=multi_q(r);let reply=c.call(3,Action::OrdinaryFirstMultiPlan(q.clone()));let Reply::OrdinaryFirstMultiPlan(p)=reply else{panic!("multi candidate {reply:?}")};
    let confirm=pb::OrdinaryFirstConfirmRequest{tree_id:q.tree_id,vault_id:p.vault_id.clone(),plan_id:p.plan_id,receipt_digest:p.receipt_digest,challenge:p.challenge,explicitly_confirmed:true};
    fs::write(root.join("config.ini"),b"later different live content\n").unwrap();let changed=snapshot(&root);
    assert!(matches!(c.call(3,Action::OrdinaryFirstMultiConfirm(confirm.clone())),Reply::Failure(_)));
    assert_eq!(snapshot(&root),changed);assert!(!root.join(".git/refs/heads/main").exists());
    match c.call(3,Action::OrdinaryFirstMultiConfirm(confirm)){Reply::Failure(_)=>(),Reply::OrdinaryFirstMultiConfirm(s)=>assert_ne!(s.state,pb::FirstCommitTaskState::Completed as i32),other=>panic!("unexpected repeated result {other:?}")};
    assert_eq!(snapshot(&root),changed);drop(c);
    let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",p.vault_id));fs::remove_dir_all(vault).unwrap();
}

}
