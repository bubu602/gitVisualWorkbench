// Actual pinned normal binary, fresh disposable ordinary born repositories only.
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
fn git(exe:&Path,root:&Path,args:&[&str])->Vec<u8>{let o=Command::new(exe).current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","").env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).output().unwrap();assert!(o.status.success(),"{args:?}");o.stdout}
fn snapshot(root:&Path)->std::collections::BTreeMap<PathBuf,Vec<u8>>{fn walk(root:&Path,p:&Path,out:&mut std::collections::BTreeMap<PathBuf,Vec<u8>>){for e in fs::read_dir(p).unwrap(){let e=e.unwrap();if e.file_type().unwrap().is_dir(){out.insert(e.path().strip_prefix(root).unwrap().to_owned(),vec![]);walk(root,&e.path(),out);}else{out.insert(e.path().strip_prefix(root).unwrap().to_owned(),fs::read(e.path()).unwrap());}}}let mut map=std::collections::BTreeMap::new();walk(root,root,&mut map);map}
fn assert_snapshot(root:&Path,expected:&std::collections::BTreeMap<PathBuf,Vec<u8>>){
    let actual=snapshot(root);let changed=expected.keys().chain(actual.keys()).filter(|p|expected.get(*p)!=actual.get(*p)).collect::<std::collections::BTreeSet<_>>();
    assert!(changed.is_empty(),"fixture repository paths changed: {changed:?}");
}
const STAGED:&[u8]=b"alpha=1\nbeta=2\ngamma=3\ndelta=4\n";
const LIVE:&[u8]=b"alpha=1\nbeta=2\ngamma=3\ndelta=4\nepsilon=5\nzeta=6\neta=7\n";
fn fixture(exe:&Path,root:&Path,fmt:&str)->String{
    git(exe,root,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    fs::write(root.join("README.md"),b"# Born fixture\n").unwrap();
    fs::write(root.join(".gitignore"),b"*.tmp\n").unwrap();
    fs::write(root.join("config.ini"),b"old=0\n").unwrap();
    git(exe,root,&["add","--","README.md",".gitignore","config.ini"]);
    git(exe,root,&["-c","user.name=Initial Fixture","-c","user.email=initial@example.invalid","commit","-qm","initial"]);
    let old=String::from_utf8(git(exe,root,&["rev-parse","HEAD"])).unwrap().trim().to_owned();
    fs::write(root.join("config.ini"),STAGED).unwrap();git(exe,root,&["add","--","config.ini"]);fs::write(root.join("config.ini"),LIVE).unwrap();
    old
}
fn request(r:pb::Repository,old:&str)->pb::OrdinaryBornPlanRequest{
    pb::OrdinaryBornPlanRequest{tree_id:r.tree_id,expected_old_oid:old.into(),changed_path_keys:vec![b"config.ini".to_vec()],
        author_name:"Born Author".into(),author_email:"born@example.invalid".into(),message:"second staged content".into(),
        explicitly_all_staged_changes:true,explicitly_private_backup:true,explicitly_preserve_live:true}
}
fn confirm(q:&pb::OrdinaryBornPlanRequest,p:&pb::OrdinaryBornPlan)->pb::OrdinaryBornConfirmRequest{
    pb::OrdinaryBornConfirmRequest{tree_id:q.tree_id.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),
        challenge:p.challenge.clone(),expected_old_oid:q.expected_old_oid.clone(),explicitly_confirmed:true}
}
#[test]
fn ordinary_born_native_expected_old_commit_preserves_all_live_and_index_both_formats(){
    let exe=exe();if !pinned(&exe){return;}
    for fmt in ["sha1","sha256"]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();let old=fixture(&exe,&root,fmt);
        let raw=fs::read(root.join(".git/index")).unwrap();let before=snapshot(&root);
        let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("born open")};
        assert_eq!(r.head_oid,old);let q=request(r,&old);
        let mut wrong=q.clone();wrong.changed_path_keys=vec![b"README.md".to_vec()];assert!(matches!(c.call(3,Action::OrdinaryBornPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.changed_path_keys.push(b".gitignore".to_vec());assert!(matches!(c.call(3,Action::OrdinaryBornPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.expected_old_oid.replace_range(0..1,if old.starts_with('a'){"b"}else{"a"});assert!(matches!(c.call(3,Action::OrdinaryBornPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.explicitly_preserve_live=false;assert!(matches!(c.call(3,Action::OrdinaryBornPlan(wrong)),Reply::Failure(_)));
        let hook=root.join(".git/hooks/pre-commit");fs::create_dir_all(hook.parent().unwrap()).unwrap();fs::write(&hook,b"#!/bin/sh\nprintf hook > HOOK_RAN\n").unwrap();
        use std::os::unix::fs::PermissionsExt;fs::set_permissions(&hook,fs::Permissions::from_mode(0o700)).unwrap();
        assert!(matches!(c.call(3,Action::OrdinaryBornPlan(q.clone())),Reply::Failure(_)));assert!(!root.join("HOOK_RAN").exists());
        fs::remove_file(&hook).unwrap();if !before.contains_key(Path::new(".git/hooks")){fs::remove_dir(hook.parent().unwrap()).unwrap();}
        assert_snapshot(&root,&before);
        let reply=c.call(3,Action::OrdinaryBornPlan(q.clone()));let Reply::OrdinaryBornPlan(p)=reply else{panic!("born plan {reply:?}")};
        assert!(p.independently_restored&&p.source_unchanged&&p.publication_authorized);assert_eq!(p.expected_old_oid,old);assert_eq!(p.members.len(),3);
        assert_eq!(p.changed_path_keys,vec![b"config.ini".to_vec()]);assert_eq!(p.raw_index_digest,Sha256::digest(&raw).to_vec());
        let changed=p.members.iter().find(|m|m.path_key==b"config.ini").unwrap();assert!(changed.live_differs);assert_eq!(changed.staged_bytes,STAGED.len() as u64);assert_eq!(changed.live_bytes,LIVE.len() as u64);
        assert!(p.members.iter().filter(|m|m.path_key!=b"config.ini").all(|m|!m.live_differs));
        let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-born-{}",p.vault_id));
        assert_eq!(git(&exe,&vault.join("candidate"),&["rev-parse",&format!("{}^",p.candidate_oid)]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&vault.join("candidate"),&["show",&format!("{}:config.ini",p.candidate_oid)]),STAGED);
        assert_eq!(git(&exe,&vault.join("independent-restore"),&["rev-parse","HEAD"]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&vault.join("independent-restore"),&["show","HEAD:config.ini"]),b"old=0\n");
        assert_eq!(git(&exe,&vault.join("independent-restore"),&["show",":config.ini"]),STAGED);
        assert_eq!(fs::read(vault.join("independent-restore/config.ini")).unwrap(),LIVE);
        assert!(fs::read_dir(vault.join("vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).filter(|e|e.file_name().to_string_lossy().starts_with("backup-")).any(|e|fs::read(e.path()).unwrap()==raw));
        assert_snapshot(&root,&before);
        let confirm=confirm(&q,&p);let mut wrong=confirm.clone();wrong.challenge[0]^=1;assert!(matches!(c.call(3,Action::OrdinaryBornConfirm(wrong)),Reply::Failure(_)));
        assert!(matches!(c.call(4,Action::OrdinaryBornConfirm(confirm.clone())),Reply::Failure(_)));
        let reply=c.call(3,Action::OrdinaryBornConfirm(confirm.clone()));let Reply::OrdinaryBornConfirm(done)=reply else{panic!("born confirm {reply:?}")};
        assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,p.candidate_oid);
        assert_eq!(git(&exe,&root,&["rev-list","--count","HEAD"]),b"2\n");assert_eq!(git(&exe,&root,&["rev-parse","HEAD^"]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&root,&["show","HEAD:config.ini"]),STAGED);assert_eq!(git(&exe,&root,&["show","HEAD:README.md"]),b"# Born fixture\n");
        assert_eq!(git(&exe,&root,&["show","HEAD:.gitignore"]),b"*.tmp\n");assert_eq!(fs::read(root.join("config.ini")).unwrap(),LIVE);
        assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);assert_eq!(fs::read(root.join("README.md")).unwrap(),b"# Born fixture\n");assert_eq!(fs::read(root.join(".gitignore")).unwrap(),b"*.tmp\n");
        let log=fs::read_to_string(root.join(".git/logs/refs/heads/main")).unwrap();assert!(log.lines().last().unwrap().contains("Born Author <born@example.invalid> "));
        let after=snapshot(&root);assert!(matches!(c.call(3,Action::OrdinaryBornConfirm(confirm)),Reply::OrdinaryBornConfirm(s)if s.task_id==done.task_id));assert_snapshot(&root,&after);
        drop(c);let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("reopen")};
        let recover=pb::OrdinaryBornRecoverRequest{tree_id:r.tree_id,vault_id:p.vault_id.clone()};let reply=c.call(5,Action::OrdinaryBornRecover(recover.clone()));let Reply::OrdinaryBornRecover(rec)=reply else{panic!("born recover {reply:?}")};
        assert_eq!(rec.task_id,done.task_id);assert_eq!(rec.verified_commit_oid,p.candidate_oid);assert_snapshot(&root,&after);
        let raw_record=fs::read_dir(vault.join("vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).find(|e|e.file_name().to_string_lossy().starts_with("backup-")&&fs::read(e.path()).unwrap()==raw).unwrap().path();
        fs::set_permissions(&raw_record,fs::Permissions::from_mode(0o600)).unwrap();let mut damaged=raw.clone();damaged[4]^=1;fs::write(&raw_record,damaged).unwrap();
        assert!(matches!(c.call(6,Action::OrdinaryBornRecover(recover)),Reply::Failure(_)));assert_snapshot(&root,&after);
        fs::remove_dir_all(vault).unwrap();
    }
}
#[test]
fn ordinary_born_stale_live_raw_index_and_external_ref_winner_refused(){
    let exe=exe();if !pinned(&exe){return;}
    for case in ["lock","inode","live","winner"]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();let old=fixture(&exe,&root,"sha1");
        let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("open")};
        let q=request(r,&old);let reply=c.call(3,Action::OrdinaryBornPlan(q.clone()));let Reply::OrdinaryBornPlan(p)=reply else{panic!("{case} plan {reply:?}")};
        let confirm=confirm(&q,&p);
        match case{
            "lock"=>fs::write(root.join(".git/index.lock"),b"external lock").unwrap(),
            "inode"=>{let raw=fs::read(root.join(".git/index")).unwrap();fs::write(root.join(".git/index.new"),raw).unwrap();fs::rename(root.join(".git/index.new"),root.join(".git/index")).unwrap();},
            "live"=>fs::write(root.join("config.ini"),b"later live bytes\n").unwrap(),
            "winner"=>{git(&exe,&root,&["-c","user.name=External Fixture","-c","user.email=winner@example.invalid","commit","-m","external winner"]);},
            _=>unreachable!()
        }
        let changed=snapshot(&root);assert!(matches!(c.call(3,Action::OrdinaryBornConfirm(confirm.clone())),Reply::Failure(_)),"{case}");assert_snapshot(&root,&changed);
        match c.call(3,Action::OrdinaryBornConfirm(confirm)){Reply::Failure(_)=>(),Reply::OrdinaryBornConfirm(s)=>assert_ne!(s.state,pb::FirstCommitTaskState::Completed as i32),other=>panic!("unexpected {other:?}")};assert_snapshot(&root,&changed);
        if case!="winner"{assert_eq!(git(&exe,&root,&["rev-parse","HEAD"]),format!("{old}\n").as_bytes());}
        drop(c);let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-born-{}",p.vault_id));fs::remove_dir_all(vault).unwrap();
    }
}
#[test]
fn ordinary_amend_exact_original_tree_and_parents_keep_staged_and_live_both_formats(){
    let exe=exe();if !pinned(&exe){return;}
    for fmt in ["sha1","sha256"]{for parents in [0,1]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();let initial=fixture(&exe,&root,fmt);
        // For the one-parent case, create a second commit with unchanged
        // original tree using the native fixture setup only, then restage.
        if parents==1{
            git(&exe,&root,&["restore","--staged","--","config.ini"]);
            git(&exe,&root,&["-c","user.name=Initial Fixture","-c","user.email=initial@example.invalid","commit","--allow-empty","--date=1700000000 +0530","-qm","second"]);
            fs::write(root.join("config.ini"),STAGED).unwrap();git(&exe,&root,&["add","--","config.ini"]);fs::write(root.join("config.ini"),LIVE).unwrap();
        }
        let old=String::from_utf8(git(&exe,&root,&["rev-parse","HEAD"])).unwrap().trim().to_owned();
        let old_tree=String::from_utf8(git(&exe,&root,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let old_raw=git(&exe,&root,&["cat-file","commit",&old]);let old_author=std::str::from_utf8(&old_raw).unwrap().lines().find(|l|l.starts_with("author ")).unwrap();
        let raw=fs::read(root.join(".git/index")).unwrap();let before=snapshot(&root);
        let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("amend open")};
        let q=pb::OrdinaryAmendPlanRequest{tree_id:r.tree_id,expected_old_oid:old.clone(),author_name:"Amend Author".into(),
            author_email:"amend@example.invalid".into(),message:"corrected message only".into(),explicitly_rewrite_message:true,
            explicitly_private_backup:true,explicitly_preserve_live:true,explicitly_preserve_index:true,explicitly_not_shared:true};
        let mut wrong=q.clone();wrong.explicitly_not_shared=false;assert!(matches!(c.call(3,Action::OrdinaryAmendPlan(wrong)),Reply::Failure(_)));
        let mut wrong=q.clone();wrong.explicitly_preserve_index=false;assert!(matches!(c.call(3,Action::OrdinaryAmendPlan(wrong)),Reply::Failure(_)));
        let reply=c.call(3,Action::OrdinaryAmendPlan(q.clone()));let Reply::OrdinaryAmendPlan(p)=reply else{panic!("amend plan {reply:?}")};
        assert_eq!(p.tree_oid,old_tree);assert_eq!(p.amend_original_tree_oid,old_tree);assert!(p.amend_preserves_index);assert_eq!(p.amend_preserved_author_header,old_author);
        assert!(p.changed_path_keys.is_empty()&&p.independently_restored&&p.source_unchanged);
        assert_eq!(p.amend_preserved_parent_oids,if parents==1{vec![initial.clone()]}else{vec![]});
        assert_eq!(p.raw_index_digest,Sha256::digest(&raw).to_vec());assert_snapshot(&root,&before);
        let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-amend-{}",p.vault_id));
        assert_eq!(git(&exe,&vault.join("candidate"),&["show",&format!("{}:config.ini",p.candidate_oid)]),b"old=0\n");
        assert_eq!(git(&exe,&vault.join("independent-restore"),&["rev-parse","HEAD"]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&vault.join("independent-restore"),&["show",":config.ini"]),STAGED);
        assert_eq!(fs::read(vault.join("independent-restore/config.ini")).unwrap(),LIVE);
        let confirm=pb::OrdinaryBornConfirmRequest{tree_id:q.tree_id.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),expected_old_oid:old.clone(),explicitly_confirmed:true};
        let mut wrong=confirm.clone();wrong.explicitly_confirmed=false;assert!(matches!(c.call(3,Action::OrdinaryAmendConfirm(wrong)),Reply::Failure(_)));
        assert_snapshot(&root,&before);
        let reply=c.call(3,Action::OrdinaryAmendConfirm(confirm.clone()));let Reply::OrdinaryAmendConfirm(done)=reply else{panic!("amend confirm {reply:?}")};
        assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);
        assert_eq!(git(&exe,&root,&["rev-parse","HEAD"]),format!("{}\n",p.candidate_oid).as_bytes());
        assert_eq!(git(&exe,&root,&["rev-parse","HEAD^{tree}"]),format!("{old_tree}\n").as_bytes());
        let amended_raw=git(&exe,&root,&["cat-file","commit","HEAD"]);let amended_text=std::str::from_utf8(&amended_raw).unwrap();
        assert_eq!(amended_text.lines().find(|l|l.starts_with("author ")),Some(old_author));
        assert!(amended_text.lines().any(|l|l.starts_with("committer Amend Author <amend@example.invalid> ")));
        assert_eq!(amended_text.split_once("\n\n").unwrap().1,q.message);
        assert_eq!(git(&exe,&root,&["rev-list","--count","HEAD"]),format!("{}\n",parents+1).as_bytes());
        if parents==1{assert_eq!(git(&exe,&root,&["rev-parse","HEAD^"]),format!("{initial}\n").as_bytes());}
        assert_eq!(git(&exe,&root,&["show","HEAD:config.ini"]),b"old=0\n");assert_eq!(git(&exe,&root,&["show",":config.ini"]),STAGED);
        assert_eq!(fs::read(root.join("config.ini")).unwrap(),LIVE);assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);
        let after=snapshot(&root);assert!(matches!(c.call(3,Action::OrdinaryAmendConfirm(confirm)),Reply::OrdinaryAmendConfirm(t)if t.task_id==done.task_id));assert_snapshot(&root,&after);
        drop(c);let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("amend reopen")};
        let recover=pb::OrdinaryBornRecoverRequest{tree_id:r.tree_id,vault_id:p.vault_id};
        assert!(matches!(c.call(4,Action::OrdinaryBornRecover(recover.clone())),Reply::Failure(_)));
        assert!(matches!(c.call(5,Action::OrdinaryAmendRecover(recover)),Reply::OrdinaryAmendRecover(t)if t.task_id==done.task_id&&t.verified_commit_oid==p.candidate_oid));assert_snapshot(&root,&after);
        fs::remove_dir_all(vault).unwrap();
    }}
}

#[test]
fn ordinary_amend_unshared_remote_and_stale_external_winner_refused_both_formats(){
    let exe=exe();if !pinned(&exe){return;}
    for fmt in ["sha1","sha256"]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();let old=fixture(&exe,&root,fmt);
        let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("amend open")};
        let q=pb::OrdinaryAmendPlanRequest{tree_id:r.tree_id,expected_old_oid:old.clone(),author_name:"Amend Committer".into(),author_email:"new@example.invalid".into(),message:"new description".into(),explicitly_rewrite_message:true,explicitly_private_backup:true,explicitly_preserve_live:true,explicitly_preserve_index:true,explicitly_not_shared:true};
        git(&exe,&root,&["config","remote.origin.url","https://invalid.example.invalid/disposable"]);
        git(&exe,&root,&["config","branch.main.remote","origin"]);git(&exe,&root,&["config","branch.main.merge","refs/heads/main"]);
        let remote=snapshot(&root);assert!(matches!(c.call(3,Action::OrdinaryAmendPlan(q.clone())),Reply::Failure(_)));assert_snapshot(&root,&remote);
        git(&exe,&root,&["config","--remove-section","branch.main"]);git(&exe,&root,&["config","--remove-section","remote.origin"]);
        let Reply::Repository(r)=c.call(4,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("amend re-open")};
        let mut q=q;q.tree_id=r.tree_id;
        let reply=c.call(5,Action::OrdinaryAmendPlan(q.clone()));let Reply::OrdinaryAmendPlan(p)=reply else{panic!("amend plan {reply:?}")};
        let tree=String::from_utf8(git(&exe,&root,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let winner=String::from_utf8(git(&exe,&root,&["-c","user.name=External Fixture","-c","user.email=external@example.invalid","commit-tree",&tree,"-m","external winner"])).unwrap().trim().to_owned();
        git(&exe,&root,&["update-ref","refs/heads/main",&winner,&old]);
        let after=snapshot(&root);
        let confirm=pb::OrdinaryBornConfirmRequest{tree_id:q.tree_id,vault_id:p.vault_id.clone(),plan_id:p.plan_id,receipt_digest:p.receipt_digest,challenge:p.challenge,expected_old_oid:old,explicitly_confirmed:true};
        for _ in 0..2{assert!(matches!(c.call(5,Action::OrdinaryAmendConfirm(confirm.clone())),Reply::Failure(_)));assert_snapshot(&root,&after);}
        fs::remove_dir_all(Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-amend-{}",p.vault_id))).unwrap();
    }
}

#[test]
fn ordinary_first_stash_keep_index_native_two_parent_both_formats_and_refusal(){
    let exe=exe();if !pinned(&exe){return;}
    for fmt in ["sha1","sha256"]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();let old=fixture(&exe,&root,fmt);
        let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("stash open")};
        let q=pb::OrdinaryStashKeepPlanRequest{tree_id:r.tree_id,expected_old_oid:old.clone(),author_name:"Stash Author".into(),author_email:"stash@example.invalid".into(),
            message:"keep staged content".into(),explicitly_keep_index:true,explicitly_private_backup:true,explicitly_first_stash:true,explicitly_staged_only:true,include_untracked:false};
        // A real unstaged difference must never trigger cleanup.
        let before=snapshot(&root);assert!(matches!(c.call(3,Action::OrdinaryStashKeepPlan(q.clone())),Reply::Failure(_)));assert_snapshot(&root,&before);
        fs::write(root.join("config.ini"),b"old=0\n").unwrap();git(&exe,&root,&["add","--","config.ini"]);
        let clean=snapshot(&root);let result=c.call(3,Action::OrdinaryStashKeepPlan(q.clone()));
        assert!(matches!(result,Reply::Failure(f) if f.message.contains("没有可保存的已暂存修改")));assert_snapshot(&root,&clean);
        fs::write(root.join("config.ini"),STAGED).unwrap();git(&exe,&root,&["add","--","config.ini"]);
        let raw=fs::read(root.join(".git/index")).unwrap();
        let mut wrong=q.clone();wrong.include_untracked=true;
        let before=snapshot(&root);assert!(matches!(c.call(3,Action::OrdinaryStashKeepPlan(wrong)),Reply::Failure(_)));assert_snapshot(&root,&before);
        let mut wrong=q.clone();wrong.message="two  spaces".into();assert!(matches!(c.call(3,Action::OrdinaryStashKeepPlan(wrong)),Reply::Failure(f) if f.message.contains("连续空格")));assert_snapshot(&root,&before);
        fs::write(root.join("extra.tmp"),b"ignored file").unwrap();let with_extra=snapshot(&root);
        assert!(matches!(c.call(3,Action::OrdinaryStashKeepPlan(q.clone())),Reply::Failure(_)));assert_snapshot(&root,&with_extra);fs::remove_file(root.join("extra.tmp")).unwrap();
        assert_snapshot(&root,&before);
        let reply=c.call(3,Action::OrdinaryStashKeepPlan(q.clone()));let Reply::OrdinaryStashKeepPlan(p)=reply else{panic!("stash plan {reply:?}")};
        assert!(p.stash_keeps_index&&p.independently_restored&&p.source_unchanged&&p.publication_authorized);
        assert_eq!(p.changed_path_keys,vec![b"config.ini".to_vec()]);assert!(p.members.iter().all(|m|!m.live_differs));
        let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-stash-{}",p.vault_id));
        assert_eq!(git(&exe,&vault.join("candidate"),&["rev-parse",&format!("{}^1",p.candidate_oid)]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&vault.join("candidate"),&["rev-parse",&format!("{}^2",p.candidate_oid)]),format!("{}\n",p.stash_index_oid).as_bytes());
        assert_eq!(git(&exe,&vault.join("candidate"),&["show",&format!("{}:config.ini",p.candidate_oid)]),STAGED);
        assert_eq!(git(&exe,&vault.join("independent-restore"),&["rev-parse","HEAD"]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&vault.join("independent-restore"),&["show",":config.ini"]),STAGED);
        assert_eq!(fs::read(vault.join("independent-restore/config.ini")).unwrap(),STAGED);
        assert_snapshot(&root,&before);
        let confirm=pb::OrdinaryBornConfirmRequest{tree_id:q.tree_id.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),expected_old_oid:old.clone(),explicitly_confirmed:true};
        let mut wrong=confirm.clone();wrong.explicitly_confirmed=false;assert!(matches!(c.call(3,Action::OrdinaryStashKeepConfirm(wrong)),Reply::Failure(_)));assert_snapshot(&root,&before);
        let reply=c.call(3,Action::OrdinaryStashKeepConfirm(confirm.clone()));let Reply::OrdinaryStashKeepConfirm(done)=reply else{panic!("stash confirm {reply:?}")};
        assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,p.candidate_oid);
        assert_eq!(git(&exe,&root,&["rev-parse","HEAD"]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&root,&["rev-parse","refs/stash"]),format!("{}\n",p.candidate_oid).as_bytes());
        assert_eq!(git(&exe,&root,&["stash","list","--format=%H"]),format!("{}\n",p.candidate_oid).as_bytes());
        assert_eq!(git(&exe,&root,&["rev-parse","refs/stash^1"]),format!("{old}\n").as_bytes());
        assert_eq!(git(&exe,&root,&["rev-parse","refs/stash^2"]),format!("{}\n",p.stash_index_oid).as_bytes());
        assert_eq!(git(&exe,&root,&["show","refs/stash:config.ini"]),STAGED);assert_eq!(git(&exe,&root,&["show","refs/stash^2:config.ini"]),STAGED);
        assert_eq!(git(&exe,&root,&["show","HEAD:config.ini"]),b"old=0\n");assert_eq!(git(&exe,&root,&["show",":config.ini"]),STAGED);
        assert_eq!(fs::read(root.join("config.ini")).unwrap(),STAGED);assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);
        let log=fs::read_to_string(root.join(".git/logs/refs/stash")).unwrap();assert_eq!(log.lines().count(),1);assert!(log.ends_with("\tOn main: keep staged content\n"));
        let after=snapshot(&root);
        for key in [".git/HEAD",".git/refs/heads/main",".git/logs/HEAD",".git/logs/refs/heads/main","README.md",".gitignore","config.ini",".git/index"]{assert_eq!(after.get(Path::new(key)),before.get(Path::new(key)));}
        assert!(matches!(c.call(3,Action::OrdinaryStashKeepConfirm(confirm)),Reply::OrdinaryStashKeepConfirm(t)if t.task_id==done.task_id));assert_snapshot(&root,&after);
        drop(c);let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("stash reopen")};
        let recover=pb::OrdinaryBornRecoverRequest{tree_id:r.tree_id,vault_id:p.vault_id};
        assert!(matches!(c.call(4,Action::OrdinaryBornRecover(recover.clone())),Reply::Failure(_)));
        assert!(matches!(c.call(5,Action::OrdinaryStashKeepRecover(recover.clone())),Reply::OrdinaryStashKeepRecover(t)if t.task_id==done.task_id&&t.verified_commit_oid==p.candidate_oid));assert_snapshot(&root,&after);
        assert!(matches!(c.call(6,Action::OrdinaryStashKeepPlan(q)),Reply::Failure(_)));assert_snapshot(&root,&after);
        // Recovery cannot promote a verified stash when either unrelated
        // branch/HEAD reflog has subsequently diverged.
        let head_log=root.join(".git/logs/HEAD");let original_head_log=fs::read(&head_log).unwrap();
        let mut changed_head_log=original_head_log.clone();changed_head_log.extend_from_slice(b"external change\n");fs::write(&head_log,changed_head_log).unwrap();let changed=snapshot(&root);
        assert!(matches!(c.call(7,Action::OrdinaryStashKeepRecover(recover.clone())),Reply::Failure(_)));assert_snapshot(&root,&changed);
        fs::write(&head_log,original_head_log).unwrap();assert_snapshot(&root,&after);
        // A later reflog divergence must not produce a completed receipt.
        fs::write(root.join(".git/logs/refs/stash"),log.replace("keep staged content","different message")).unwrap();let damaged=snapshot(&root);
        assert!(matches!(c.call(8,Action::OrdinaryStashKeepRecover(recover)),Reply::Failure(_)));assert_snapshot(&root,&damaged);
        fs::remove_dir_all(vault).unwrap();
    }
}

#[test]
fn ordinary_first_stash_external_winner_and_existing_reflog_refused(){
    let exe=exe();if !pinned(&exe){return;}
    let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();let old=fixture(&exe,&root,"sha1");
    fs::write(root.join("config.ini"),STAGED).unwrap();
    let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(2,Action::Open(pb::Open{directory:root.to_string_lossy().into_owned(),trusted:true, terminal_return:None}))else{panic!("stash open")};
    let q=pb::OrdinaryStashKeepPlanRequest{tree_id:r.tree_id,expected_old_oid:old.clone(),author_name:"Stash Author".into(),author_email:"stash@example.invalid".into(),message:"keep staged content".into(),
        explicitly_keep_index:true,explicitly_private_backup:true,explicitly_first_stash:true,explicitly_staged_only:true,include_untracked:false};
    let log=root.join(".git/logs/refs/stash");fs::write(&log,b"orphan prior reflog\n").unwrap();let blocked=snapshot(&root);
    assert!(matches!(c.call(3,Action::OrdinaryStashKeepPlan(q.clone())),Reply::Failure(_)));assert_snapshot(&root,&blocked);fs::remove_file(&log).unwrap();
    let reply=c.call(3,Action::OrdinaryStashKeepPlan(q.clone()));let Reply::OrdinaryStashKeepPlan(p)=reply else{panic!("stash plan {reply:?}")};
    // External native writer publishes a different stash in the disposable
    // fixture after review. The original absent-ref authorization is stale.
    let winner=String::from_utf8(git(&exe,&root,&["-c","user.name=External","-c","user.email=external@example.invalid","stash","create","external winner"])).unwrap().trim().to_owned();
    git(&exe,&root,&["-c","user.name=External","-c","user.email=external@example.invalid","update-ref","--create-reflog","-m","On main: external winner","refs/stash",&winner,""]);
    let after=snapshot(&root);let confirm=pb::OrdinaryBornConfirmRequest{tree_id:q.tree_id,vault_id:p.vault_id.clone(),plan_id:p.plan_id,receipt_digest:p.receipt_digest,challenge:p.challenge,expected_old_oid:old,explicitly_confirmed:true};
    match c.call(3,Action::OrdinaryStashKeepConfirm(confirm)){Reply::Failure(_)=>(),Reply::OrdinaryStashKeepConfirm(t)=>assert_ne!(t.state,pb::FirstCommitTaskState::Completed as i32),other=>panic!("unexpected {other:?}")}
    assert_snapshot(&root,&after);assert_eq!(git(&exe,&root,&["rev-parse","refs/stash"]),format!("{winner}\n").as_bytes());
    let vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-stash-{}",p.vault_id));fs::remove_dir_all(vault).unwrap();
}

}
