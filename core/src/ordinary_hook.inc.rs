// Fixed audited commit-msg policy only. The source script is never executed.
// Its exact recognized body is materialized in a private empty native repo;
// the shebang is relocated to a verified private copy of the build-pinned shell.
// This is NOT a general hook sandbox or arbitrary script runner.
use crate::enrollment_preflight::AUDITED_COMMIT_MSG;
const HOOK_PIN:&str=match option_env!("GITDOCK_OWNED_HOOK_SH_SHA256"){Some(v)=>v,None=>""};
const HOOK_REJECT:&[u8]=b"summary-prefix-required\n";
#[derive(Clone,PartialEq,Eq)]
struct HookSeal{dir:Key,leaf:(u64,u64),shell_path:PathBuf,shell_id:(u64,u64),shell_digest:Key}
impl HookSeal{
    fn capture(g:&Path,c:&Cancel)->Result<Self>{
        use crate::worktree_capture::{Reader,Body};
        if HOOK_PIN.len()!=64||*c.borrow(){return Err(od());}
        // A system-wide loader preload would run additional code despite
        // env_clear and the exact shell digest. Refuse this audited policy
        // when such a file exists (including a symlink or unreadable path).
        // Dynamic loader and ordinary platform libraries remain part of the
        // trusted OS installation, as for the pinned native Git binary.
        absent(Path::new("/etc/ld.so.preload"))?;
        let h=g.join("hooks");let d=fs::symlink_metadata(&h).map_err(|_|bad())?;let gm=fs::symlink_metadata(g).map_err(|_|bad())?;
        if !d.is_dir()||d.uid()!=unsafe{libc::geteuid()}||d.mode()&0o022!=0||d.dev()!=gm.dev()||mount(&h,true)?!=mount(g,true)?{return Err(od());}
        let mut files=fs::read_dir(&h).map_err(|_|bad())?;if files.next().ok_or_else(od)?.map_err(|_|bad())?.file_name()!="commit-msg"||files.next().is_some(){return Err(od());}
        let r=Reader::fixed_metadata_root(g)?;let o=r.capture(b"hooks/commit-msg",c)?;r.recheck(b"hooks/commit-msg",&o,c)?;
        let leaf=match o.body{Body::Regular{bytes,mode:Some(0o700),identity,..} if bytes==AUDITED_COMMIT_MSG=>identity,_=>return Err(od())};
        let m=fs::symlink_metadata(h.join("commit-msg")).map_err(|_|bad())?;if (m.dev(),m.ino())!=leaf||m.uid()!=unsafe{libc::geteuid()}||m.nlink()!=1{return Err(od());}
        // Canonicalize the fixed, locally installed interpreter. Its source
        // identity and bytes are rechecked; only a private byte-identical copy
        // is executed, so a mutable /bin/sh symlink is not a runtime path.
        let shell_path=Path::new("/bin/sh").canonicalize().map_err(|_|od())?;
        let sm=fs::symlink_metadata(&shell_path).map_err(|_|od())?;
        if !sm.is_file()||sm.nlink()!=1||sm.mode()&0o022!=0||sm.mode()&0o111==0{return Err(od());}
        let shell_digest=key(&regular(&shell_path,64*1024*1024)?);if hex(&shell_digest.0)!=HOOK_PIN{return Err(od());}
        let now=fs::symlink_metadata(&shell_path).map_err(|_|bad())?;if (now.dev(),now.ino())!=(sm.dev(),sm.ino())||Path::new("/bin/sh").canonicalize().map_err(|_|bad())?!=shell_path{return Err(bad());}
        Ok(Self{dir:dir_key(&h)?,leaf,shell_path,shell_id:(sm.dev(),sm.ino()),shell_digest})
    }
    fn binding(&self)->Vec<u8>{let mut out=b"GDAUDITEDHOOK\x01".to_vec();out.extend(self.dir.0);out.extend(self.leaf.0.to_be_bytes());out.extend(self.leaf.1.to_be_bytes());out.extend(key(self.shell_path.as_os_str().as_encoded_bytes()).0);out.extend(self.shell_id.0.to_be_bytes());out.extend(self.shell_id.1.to_be_bytes());out.extend(self.shell_digest.0);out.extend(key(AUDITED_COMMIT_MSG).0);out}
    fn same(&self,g:&Path,c:&Cancel)->Result<()>{if Self::capture(g,c)?!=*self{return Err(bad());}Ok(())}
}
fn fixed_hook_file(p:&Path,bytes:&[u8],executable:bool)->Result<(u64,u64)>{
    write_new_sync(p,bytes)?;fs::set_permissions(p,fs::Permissions::from_mode(if executable{0o500}else{0o400})).map_err(|_|bad())?;
    let m=fs::symlink_metadata(p).map_err(|_|bad())?;let id=(m.dev(),m.ino());verify_hook_file(p,bytes,id,executable)?;Ok(id)
}
fn verify_hook_file(p:&Path,bytes:&[u8],id:(u64,u64),executable:bool)->Result<()>{
    let m=fs::symlink_metadata(p).map_err(|_|bad())?;
    if !m.is_file()||m.nlink()!=1||m.uid()!=unsafe{libc::geteuid()}||(m.dev(),m.ino())!=id||m.mode()&0o7777!=(if executable{0o500}else{0o400})||regular(p,64*1024*1024)?!=bytes{return Err(bad());}Ok(())
}
fn run_audited_hook(n:&Native,source:&OrdinarySource,message:&str,c:&Cancel)->Result<i32>{
    let seal=source.hook.as_ref().ok_or_else(od)?;seal.same(&source.root.join(".git"),c)?;n.attest()?;
    let r=tempfile::Builder::new().prefix("gitdock-audited-hook-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_dir()?).map_err(|_|bad())?;
    let root=r.path().canonicalize().map_err(|_|bad())?;private_dir(&root)?;if root.starts_with(&source.root)||source.root.starts_with(&root){return Err(od());}
    let root_id=dir_key(&root)?;let repo=root.join("repo");n.init(&repo,source.format,c)?;let git=repo.join(".git");let hooks=git.join("hooks");make_dir(&hooks)?;let hook=hooks.join("commit-msg");
    let shell=root.join("hook-shell");let shell_bytes=regular(&seal.shell_path,64*1024*1024)?;if key(&shell_bytes)!=seal.shell_digest{return Err(bad());}
    let shell_id=fixed_hook_file(&shell,&shell_bytes,true)?;let name=shell.to_str().ok_or_else(od)?;if name.bytes().any(|b|!b.is_ascii_alphanumeric()&&!b"/._-".contains(&b))||name.len()>200{return Err(od());}
    let mut script=format!("#!{name}\n").into_bytes();script.extend_from_slice(AUDITED_COMMIT_MSG.strip_prefix(b"#!/bin/sh\n").ok_or_else(bad)?);
    let hook_id=fixed_hook_file(&hook,&script,true)?;let msg=root.join("message");let msg_id=fixed_hook_file(&msg,message.as_bytes(),false)?;
    let verify=||->Result<()>{if dir_key(&root)?!=root_id{return Err(bad());}private_dir(&root)?;verify_hook_file(&shell,&shell_bytes,shell_id,true)?;verify_hook_file(&hook,&script,hook_id,true)?;verify_hook_file(&msg,message.as_bytes(),msg_id,false)?;seal.same(&source.root.join(".git"),c)?;n.attest()};verify()?;
    // No shell command string. Only the exact private native Git, fixed hook
    // name and privately created message pathname reach the command line.
    let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|bad())?;
    let out=rt.block_on(async{
        let mut cmd=tokio::process::Command::new(&n.exe);cmd.current_dir(&repo).env_clear().env("HOME",&n.home).env("XDG_CONFIG_HOME",&n.home).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","").env("GIT_OPTIONAL_LOCKS","0").env("GIT_TERMINAL_PROMPT","0").env("LC_ALL","C").args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","hook","run","commit-msg","--"]).arg(&msg).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let(mut child,mut isolation)=process_isolation::spawn(cmd).await.map_err(|_|bad())?;let mut stdout=child.stdout.take().ok_or_else(bad)?;let mut stderr=child.stderr.take().ok_or_else(bad)?;
        let work=async{let mut out=Vec::new();let mut err=Vec::new();let(a,b,status)=tokio::join!(async{(&mut stdout).take(1025).read_to_end(&mut out).await},async{(&mut stderr).take(1025).read_to_end(&mut err).await},isolation.wait(&mut child));a.map_err(|_|bad())?;b.map_err(|_|bad())?;let status=status.map_err(|_|bad())?;if !out.is_empty(){return Err(bad());}match status.code(){Some(0) if err.is_empty()=>Ok(0),Some(1) if err==HOOK_REJECT=>Ok(1),_=>Err(bad())}};
        let mut cancel=c.clone();tokio::select!{v=tokio::time::timeout(std::time::Duration::from_secs(10),work)=>v.map_err(|_|bad())?,_=cancel.changed()=>Err(bad())}
    })?;
    verify()?;if git.join("refs/heads/main").exists()||git.join("index").exists()||git.join("logs").exists(){return Err(bad());}Ok(out)
}
fn hook_record(plan:Key,hook:&HookSeal,message:Key,exit:i32)->(RecordSpec,Vec<u8>){
    let mut data=b"GDAUDITEDRUN\x01".to_vec();data.extend(plan.0);data.extend(key(&hook.binding()).0);data.extend(message.0);data.extend(exit.to_be_bytes());let mut id=b"gitdock-audited-commit-msg-result\0".to_vec();id.extend(plan.0);(spec(Kind::Receipt,key(&id),&data),data)
}
fn verify_hook_record(store:&Store,plan:Key,hook:&HookSeal,message:Key,exit:i32,c:&Cancel)->Result<()>{
    let (record,wanted)=hook_record(plan,hook,message,exit);let mut actual=Vec::new();store.read(record,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut actual).map_err(|_|bad())?;if actual!=wanted{return Err(bad());}Ok(())
}
impl OrdinaryFirstSession{
    pub async fn confirm_hook(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstHookConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OrdinaryFirstHookResult>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let r=s.confirm_hook_sync(repo,identity,q,generation,c);(r,s)}).await.expect("audited hook worker stopped; no replay")
    }
    fn confirm_hook_sync(&mut self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstHookConfirmRequest,generation:u64,c:Cancel)->Result<pb::OrdinaryFirstHookResult>{
        if !q.explicitly_run_audited_commit_msg{return Err(od());}let q=q.confirmation.ok_or_else(od)?;
        let hook=self.source.hook.as_ref().ok_or_else(od)?.clone();let message=self.hook_message.as_ref().ok_or_else(bad)?.clone();let before=self.hook_before.ok_or_else(bad)?;
        if generation!=self.generation||q.tree_id!=repo.tree_id||identity!=self.source.identity||Path::new(&repo.root)!=self.source.root||Path::new(&repo.git_dir)!=self.source.root.join(".git")||q.vault_id!=self.id||q.plan_id!=self.receipt.plan_key().0||q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge||!q.explicitly_confirmed{return Err(od());}
        let plan=self.receipt.plan_key();let digest=key(message.as_bytes());
        let base=|exit,unchanged,attempted,unknown,result|pb::OrdinaryFirstHookResult{tree_id:q.tree_id.clone(),plan_id:q.plan_id.clone(),hook_executed:true,hook_exit_code:exit,source_unchanged:unchanged,publication_attempted:attempted,publication_unknown:unknown,safe_reason:if exit==1{"summary-prefix-required".into()}else{String::new()},result};
        if self.hook_attempted{
            // No second interpreter invocation, even when publication was
            // uncertain. A successful completed task is only read back.
            let exit=self.hook_outcome.ok_or_else(bad)?;verify_hook_record(&self.store,plan,&hook,digest,exit,&c)?;
            if exit==1{if ordinary_observe(&self.n,&self.source,false,&c)?.0.fingerprint().map_err(map)?!=before{return Err(bad());}return Ok(base(1,true,false,false,None));}
            if self.task.is_none(){return Ok(base(0,false,true,true,None));}
            return match self.confirm_sync(repo,identity,q.clone(),generation,true,true,true,c){Ok(v)=>Ok(base(0,false,true,v.state==pb::FirstCommitTaskState::Unknown as i32,Some(v))),Err(_)=>Ok(base(0,false,true,true,None))};
        }
        self.hook_attempted=true; // one-shot even if source stale or hook launch/capture fails
        let prepared=self.prepared.take().ok_or_else(bad)?;
        if ordinary_observe(&self.n,&self.source,false,&c)?.0.fingerprint().map_err(map)?!=before{return Err(bad());}
        verify_raw(&self.store,self.raw_record,&self.source,&c).map_err(map)?;self.receipt.recheck_backup(self.store.read(self.records.backup,||*c.borrow()).map_err(|_|bad())?,||*c.borrow()).map_err(map)?;
        let exit=run_audited_hook(&self.n,&self.source,&message,&c)?;
        if ordinary_observe(&self.n,&self.source,false,&c)?.0.fingerprint().map_err(map)?!=before{return Err(bad());}
        let (record,bytes)=hook_record(plan,&hook,digest,exit);self.store.publish(record,Cursor::new(bytes),||*c.borrow()).map_err(|_|bad())?;verify_hook_record(&self.store,plan,&hook,digest,exit,&c)?;
        self.hook_outcome=Some(exit);
        if exit==1{return Ok(base(1,true,false,false,None));}
        // Now and only now return the consumed candidate to the existing
        // native absent-ref publication path. It consumes again immediately;
        // interruption after this point never reruns the hook or publishes twice.
        self.prepared=Some(prepared);
        match self.confirm_sync(repo,identity,q.clone(),generation,true,true,true,c){Ok(v)=>Ok(base(0,false,true,v.state==pb::FirstCommitTaskState::Unknown as i32,Some(v))),Err(_)=>Ok(base(0,false,true,true,None))}
    }
    pub async fn recover_hook(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{tokio::task::spawn_blocking(move||recover_ordinary(repo,identity,q,true,true,true,c)).await.map_err(|_|bad())?}
}
