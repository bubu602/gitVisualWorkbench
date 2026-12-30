//! Generated disposable recovery lab. Neither source objects, configuration,
//! index nor files are copied to this worktree. Every mutation uses a fixed
//! synthetic path and operation, with live Git state and an exact digest.
use super::*;
use crate::pb::{RecoveryLabStart,RecoveryLabQuery,RecoveryLabResolve,RecoveryLabBackup,RecoveryLabAction,
    RecoveryLabOutcomeQuery,RecoveryLabState,RecoveryLabConflict,RecoveryLabSide,RecoveryLabBackupResult,RecoveryLabOutcome,
    RecoveryLabFile as F,RecoveryLabChoice as C,RecoveryLabOperation as O};
use std::io::{Read,Write};
const FIXED_FILES:[&str;3]=["fixture.txt","fixture.bin","second.txt"];
const CAPTURE:[&str;14]=["fixture.txt","fixture.bin","second.txt",".git/index",".git/HEAD",".git/ORIG_HEAD",
 ".git/rebase-merge/msgnum",".git/rebase-merge/end",".git/rebase-merge/stopped-sha",".git/rebase-merge/orig-head",
 ".git/rebase-merge/onto",".git/rebase-merge/head-name",".git/rebase-merge/git-rebase-todo",".git/rebase-merge/done"];
const MAX_FIXTURE:usize=256*1024;
const MAX_BACKUPS:usize=8;

pub(super) struct Lab{cache:cache_lease::Cache,id:String,ancestor:String,original:String,onto:String}
impl Lab{fn root(&self)->PathBuf{self.cache.path().join("repo")}}
pub(super) fn sha(data:&[u8])->String{format!("{:x}",Sha256::digest(data))}
fn fixed_file(f:F)->Result<&'static str>{match f{F::Text=>Ok(FIXED_FILES[0]),F::Binary=>Ok(FIXED_FILES[1]),F::Second=>Ok(FIXED_FILES[2]),_=>Err(invalid())}}
fn fixed_kind(name:&str)->Result<F>{match name{"fixture.txt"=>Ok(F::Text),"fixture.bin"=>Ok(F::Binary),"second.txt"=>Ok(F::Second),_=>Err(unsupported())}}
fn plain(m:&std::fs::Metadata)->bool{
    if !m.is_file()||m.file_type().is_symlink(){return false;}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return false;}}
    true
}
pub(super) fn nofollow(options:&mut std::fs::OpenOptions){
    #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK|libc::O_NOCTTY);}
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;options.custom_flags(0x00200000);}
}
pub(super) fn read(path:&Path,cap:usize)->Result<Option<Vec<u8>>>{
    let m=match std::fs::symlink_metadata(path){Ok(m)=>m,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(_)=>return Err(failed())};
    if !plain(&m)||m.len()>cap as u64{return Err(unsupported());}
    let mut options=std::fs::OpenOptions::new();options.read(true);nofollow(&mut options);
    let mut f=options.open(path).map_err(|_|failed())?;let opened=f.metadata().map_err(|_|failed())?;
    if !plain(&opened)||opened.len()!=m.len(){return Err(failed());}
    let mut data=Vec::new();(&mut f).take(cap as u64+1).read_to_end(&mut data).map_err(|_|failed())?;
    if data.len()>cap||data.len() as u64!=m.len(){return Err(failed());}Ok(Some(data))
}
fn write(root:&Path,name:&str,bytes:&[u8])->Result<()>{
    if !FIXED_FILES.contains(&name)||bytes.len()>4096{return Err(invalid());}
    let p=root.join(name);
    if let Some(b)=read(&p,4096)?{if b.len()>4096{return Err(limited());}}
    if root.canonicalize().map_err(|_|failed())?!=root{return Err(unsupported());}
    let mut options=std::fs::OpenOptions::new();options.write(true).create(true);nofollow(&mut options);
    let mut f=options.open(&p).map_err(|_|failed())?;
    if !plain(&f.metadata().map_err(|_|failed())?){return Err(unsupported());}
    f.set_len(0).map_err(|_|failed())?;f.write_all(bytes).map_err(|_|failed())

}
fn capture(root:&Path)->Result<(Vec<u8>,u32)>{
    let mut raw=b"GITDOCK-PRIVATE-REBASE-FIXTURE-v1\0".to_vec();let mut count=0;
    for name in CAPTURE{
        let data=read(&root.join(name),MAX_FIXTURE)?;
        raw.extend_from_slice(&(name.len() as u32).to_be_bytes());raw.extend_from_slice(name.as_bytes());
        match data{None=>raw.push(0),Some(data)=>{count+=1;raw.push(1);raw.extend_from_slice(&(data.len() as u32).to_be_bytes());raw.extend(data);}}
        if raw.len()>MAX_FIXTURE{return Err(limited());}
    }Ok((raw,count))
}
fn read_num(root:&Path,name:&str)->Result<u32>{
    let b=read(&root.join(".git/rebase-merge").join(name),64)?.ok_or_else(failed)?;
    std::str::from_utf8(&b).map_err(|_|failed())?.trim().parse::<u32>().map_err(|_|failed())
}
fn read_oid(root:&Path,name:&str,len:usize)->Result<String>{
    let b=read(&root.join(".git/rebase-merge").join(name),128)?.ok_or_else(failed)?;let oid=line(&b)?;
    if !is_oid(&oid,len){return Err(failed());}Ok(oid)
}
fn backup_count(lab:&Lab)->Result<u32>{
    let mut n=0;
    for item in std::fs::read_dir(lab.cache.path()).map_err(|_|failed())?{
        let entry=item.map_err(|_|failed())?;let name=entry.file_name();let Some(name)=name.to_str()else{return Err(failed())};
        if let Some(id)=name.strip_prefix("backup-"){if !is_oid(id,64)||!entry.file_type().map_err(|_|failed())?.is_file(){return Err(failed());}n+=1;}
    }
    if n>MAX_BACKUPS{return Err(limited());}Ok(n as u32)
}
fn backup_id(snapshot:&str,raw:&[u8])->String{
    let mut d=Sha256::new();d.update(snapshot.as_bytes());d.update(raw);format!("{:x}",d.finalize())
}
fn check_manual(bytes:&[u8])->Result<()>{
    let text=std::str::from_utf8(bytes).map_err(|_|invalid())?;
    if bytes.is_empty()||bytes.len()>4096||bytes.contains(&0)||text.lines().any(|l|l.starts_with("<<<<<<<")||l.starts_with("=======")||l.starts_with(">>>>>>>")){return Err(invalid());}Ok(())
}

impl Git{
    pub(super) async fn lab_run(&self,path:&Path,args:&[&str],cancel:&Cancel)->Result<(Option<i32>,Vec<u8>)>{
        let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(path),&args);
        // Git treats ":" as a no-op editor itself; no editor program launch.
        command.env("GIT_EDITOR",":").env("GIT_SEQUENCE_EDITOR",":");
        let (code,out,_)=self.run_child_diagnostic(command,None,cancel.clone(),Duration::from_secs(15),true,Some(path),MAX_FIXTURE,true).await?;
        Ok((code,out))
    }
    pub(super) async fn lab_git(&self,path:&Path,args:&[&str],cancel:&Cancel)->Result<Vec<u8>>{
        let (code,out)=self.lab_run(path,args,cancel).await?;if code!=Some(0){return Err(failed());}Ok(out)
    }
    async fn lab_head(&self,path:&Path,cancel:&Cancel)->Result<String>{line(&self.lab_git(path,&["rev-parse","--verify","HEAD^{commit}"],cancel).await?)}
    fn lab<'a>(&self,ctx:&'a Context,tree:&str,session:&str)->Result<&'a Lab>{
        super::config_overview::direct_context(ctx,tree)?;
        let lab=ctx.recovery_lab.as_deref().ok_or_else(||failure(ErrorCode::StaleContext,"私有练习已关闭；不会重新启动旧序列"))?;
        if session!=lab.id{return Err(failure(ErrorCode::StaleContext,"私有练习会话已切换"));}Ok(lab)
    }
    async fn lab_state(&self,ctx:&Context,lab:&Lab,cancel:&Cancel)->Result<RecoveryLabState>{
        if *cancel.borrow(){return Err(canceled());}
        let path=lab.root();let before=capture(&path)?.0;
        let head=self.lab_head(&path,cancel).await?;
        if !is_oid(&head,ctx.oid_len){return Err(failed());}
        let (code,branch)=self.lab_run(&path,&["symbolic-ref","-q","--short","HEAD"],cancel).await?;
        let branch=match code{Some(0)=>line(&branch)?,Some(1)=>String::new(),_=>return Err(failed())};
        if !branch.is_empty()&&branch!="replay"{return Err(failed());}
        let active=path.join(".git/rebase-merge").is_dir();
        let (step,total,current_oid)=if active{
            let step=read_num(&path,"msgnum")?;let total=read_num(&path,"end")?;
            if step==0||step>total||total!=2{return Err(failed());}
            (step,total,read_oid(&path,"stopped-sha",ctx.oid_len)?)
        }else{(0,0,String::new())};
        let raw=self.lab_git(&path,&["ls-files","--unmerged","-z"],cancel).await?;
        let groups=super::recovery_live::conflicts(&raw,ctx.oid_len)?;
        let mut conflicts=Vec::new();
        for g in groups{
            let kind=fixed_kind(&g.display_path)?;let binary=kind==F::Binary;
            let mut sides=Vec::new();
            for s in g.stages{
                if s.mode!=0o100644{return Err(unsupported());}
                let data=self.lab_git(&path,&["cat-file","blob",&s.oid],cancel).await?;
                if data.len()>4096{return Err(limited());}
                if !binary&&(data.contains(&0)||std::str::from_utf8(&data).is_err()){return Err(unsupported());}
                sides.push(RecoveryLabSide{stage:s.stage,oid:s.oid,size:data.len() as u32,sha256:sha(&data),text:if binary{Vec::new()}else{data}});
            }
            conflicts.push(RecoveryLabConflict{file:kind as i32,display_path:g.display_path,binary,sides});
        }
        let status=self.lab_git(&path,&["status","--porcelain=v1","-z","--untracked-files=no"],cancel).await?;
        let clean=status.is_empty();
        if before!=capture(&path)?.0{return Err(failure(ErrorCode::StaleContext,"私有练习现场已变化，请刷新"));}
        let mut digest=Sha256::new();digest.update(lab.id.as_bytes());digest.update(head.as_bytes());digest.update(&raw);digest.update(&status);digest.update(&before);
        let snapshot=format!("{:x}",digest.finalize());
        let aborted=!active&&clean&&branch=="replay"&&head==lab.original;
        let completed=!active&&clean&&branch=="replay"&&head!=lab.original;
        if !active&&!conflicts.is_empty(){return Err(failed());}
        Ok(RecoveryLabState{tree_id:ctx.repo.tree_id.clone(),session_id:lab.id.clone(),snapshot,head,original:lab.original.clone(),onto:lab.onto.clone(),active,step,total,current_oid,conflicts,clean,completed,aborted,branch,backup_count:backup_count(lab)?})
    }
    pub async fn recovery_lab_start(&self,ctx:&mut Context,q:&RecoveryLabStart,cancel:Cancel)->Result<RecoveryLabState>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        // Re-open existing lab instead of silently discarding its actual state.
        if let Some(lab)=ctx.recovery_lab.as_deref(){
            let state=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
            if state.active{return Ok(state);}
        }
        let cache=Self::private_git_cache(ctx,None)?;let root=cache.path().join("repo");
        std::fs::create_dir(&root).map_err(|_|failed())?;let format=format!("--object-format={}",ctx.repo.object_format);
        self.lab_git(&root,&["init","-q","--template=","-b","main",&format],&cancel).await?;
        for (k,v) in [("user.name","GitDock Fixture"),("user.email","fixture@example.invalid"),("core.autocrlf","false"),("commit.gpgsign","false"),("rerere.enabled","false"),("rebase.autostash","false")]{
            self.lab_git(&root,&["config","--local",k,v],&cancel).await?;
        }
        write(&root,"fixture.txt",b"base text\n")?;write(&root,"fixture.bin",b"base\0binary")?;write(&root,"second.txt",b"base second\n")?;
        self.lab_git(&root,&["add","--","fixture.txt","fixture.bin","second.txt"],&cancel).await?;
        self.lab_git(&root,&["commit","-qm","fixture ancestor"],&cancel).await?;let ancestor=self.lab_head(&root,&cancel).await?;
        self.lab_git(&root,&["switch","-q","-c","replay"],&cancel).await?;
        write(&root,"fixture.txt",b"replay text\n")?;write(&root,"fixture.bin",b"replay\0binary")?;
        self.lab_git(&root,&["add","--","fixture.txt","fixture.bin"],&cancel).await?;
        self.lab_git(&root,&["commit","-qm","fixture replay first"],&cancel).await?;
        write(&root,"second.txt",b"replay second\n")?;self.lab_git(&root,&["add","--","second.txt"],&cancel).await?;
        self.lab_git(&root,&["commit","-qm","fixture replay second"],&cancel).await?;let original=self.lab_head(&root,&cancel).await?;
        self.lab_git(&root,&["switch","-q","main"],&cancel).await?;
        write(&root,"fixture.txt",b"target text\n")?;write(&root,"fixture.bin",b"target\0binary")?;write(&root,"second.txt",b"target second\n")?;
        self.lab_git(&root,&["add","--","fixture.txt","fixture.bin","second.txt"],&cancel).await?;
        self.lab_git(&root,&["commit","-qm","fixture target"],&cancel).await?;let onto=self.lab_head(&root,&cancel).await?;
        self.lab_git(&root,&["switch","-q","replay"],&cancel).await?;
        let (code,_)=self.lab_run(&root,&["rebase","--merge","main"],&cancel).await?;
        if code!=Some(1){return Err(failed());}
        let id=sha(cache.path().as_os_str().to_string_lossy().as_bytes());
        let lab=Arc::new(Lab{cache,id,ancestor,original,onto});
        let state=Box::pin(self.lab_state(ctx,&lab,&cancel)).await?;
        if !state.active||state.step!=1||state.total!=2||state.conflicts.len()!=2{return Err(failed());}
        ctx.recovery_lab=Some(lab);Ok(state)
    }
    pub async fn recovery_lab_query(&self,ctx:&Context,q:&RecoveryLabQuery,cancel:Cancel)->Result<RecoveryLabState>{
        let lab=self.lab(ctx,&q.tree_id,&q.session_id)?;Box::pin(self.lab_state(ctx,lab,&cancel)).await
    }
    pub async fn recovery_lab_resolve(&self,ctx:&Context,q:&RecoveryLabResolve,cancel:Cancel)->Result<RecoveryLabState>{
        let lab=self.lab(ctx,&q.tree_id,&q.session_id)?;let state=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
        if !state.active||state.snapshot!=q.snapshot{return Err(failure(ErrorCode::StaleContext,"私有冲突快照已过期"));}
        let file=F::try_from(q.file).map_err(|_|invalid())?;let path=fixed_file(file)?;let choice=C::try_from(q.choice).map_err(|_|invalid())?;
        let conflict=state.conflicts.iter().find(|c|c.file==q.file).ok_or_else(invalid)?;
        let root=lab.root();
        let data=match choice{
            C::ManualText if !conflict.binary=>{check_manual(&q.manual_text)?;q.manual_text.clone()},
            C::Base|C::Replay if q.manual_text.is_empty()=>{
                let stage=if choice==C::Base{2}else{3};let side=conflict.sides.iter().find(|s|s.stage==stage).ok_or_else(unsupported)?;
                let data=self.lab_git(&root,&["cat-file","blob",&side.oid],&cancel).await?;
                if sha(&data)!=side.sha256||data.len()!=side.size as usize{return Err(failed());}data
            },_=>return Err(invalid())
        };
        if *cancel.borrow(){return Err(canceled());}
        write(&root,path,&data)?;
        self.lab_git(&root,&["add","--",path],&cancel).await?;
        let actual=self.lab_git(&root,&["show",&format!(":{path}")],&cancel).await?;
        if actual!=data{return Err(failed());}
        let next=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
        if !next.active||next.conflicts.len()+1!=state.conflicts.len()||next.conflicts.iter().any(|c|c.file==q.file){return Err(failed());}
        Ok(next)
    }
    pub async fn recovery_lab_backup(&self,ctx:&Context,q:&RecoveryLabBackup,cancel:Cancel)->Result<RecoveryLabBackupResult>{
        let lab=self.lab(ctx,&q.tree_id,&q.session_id)?;let state=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
        if !state.active||state.snapshot!=q.snapshot{return Err(failure(ErrorCode::StaleContext,"备份时私有现场已变化"));}
        let (raw,files)=capture(&lab.root())?;let id=backup_id(&state.snapshot,&raw);let path=lab.cache.path().join(format!("backup-{id}"));
        if let Some(existing)=read(&path,MAX_FIXTURE)?{if existing!=raw{return Err(failed());}}
        else{
            if backup_count(lab)? as usize>=MAX_BACKUPS{return Err(limited());}
            if *cancel.borrow(){return Err(canceled());}
            let mut options=std::fs::OpenOptions::new();options.write(true).create_new(true);nofollow(&mut options);
            let mut f=options.open(&path).map_err(|_|failed())?;
            f.write_all(&raw).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())?;
        }
        if read(&path,MAX_FIXTURE)?.as_deref()!=Some(raw.as_slice()){return Err(failed());}
        let again=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
        if again.snapshot!=state.snapshot{return Err(failure(ErrorCode::StaleContext,"备份后私有现场变化，请重新检查"));}
        Ok(RecoveryLabBackupResult{tree_id:q.tree_id.clone(),session_id:q.session_id.clone(),snapshot:q.snapshot.clone(),backup_id:id,sha256:sha(&raw),files,verified:true})
    }
    pub async fn recovery_lab_action(&self,ctx:&Context,q:&RecoveryLabAction,cancel:Cancel)->Result<RecoveryLabState>{
        let lab=self.lab(ctx,&q.tree_id,&q.session_id)?;let state=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
        if !state.active||state.snapshot!=q.snapshot{return Err(failure(ErrorCode::StaleContext,"操作前私有现场已变化"));}
        let op=O::try_from(q.operation).map_err(|_|invalid())?;let root=lab.root();
        let arg=match op{
            O::Continue if state.conflicts.is_empty()&&q.backup_id.is_empty()=>"--continue",
            O::Skip|O::Abort=>{
                let raw=capture(&root)?.0;
                if !is_oid(&q.backup_id,64)||backup_id(&state.snapshot,&raw)!=q.backup_id||
                    read(&lab.cache.path().join(format!("backup-{}",q.backup_id)),MAX_FIXTURE)?.as_deref()!=Some(raw.as_slice()){
                    return Err(failure(ErrorCode::InvalidRequest,"跳过/中止需要当前快照已验证的独立备份"));
                }
                if op==O::Skip{"--skip"}else{"--abort"}
            },_=>return Err(invalid())
        };
        let (code,_)=self.lab_run(&root,&["rebase",arg],&cancel).await?;
        let next=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
        if code==Some(0)&&!next.active&&(next.completed||next.aborted)||
            code==Some(1)&&next.active&&!next.conflicts.is_empty()&&op!=O::Abort{return Ok(next);}
        Err(failure(ErrorCode::GitFailed,"私有回放没有到达可核对状态；重新读取现场，不自动重试"))
    }
    pub async fn recovery_lab_outcome(&self,ctx:&Context,q:&RecoveryLabOutcomeQuery,cancel:Cancel)->Result<RecoveryLabOutcome>{
        let lab=self.lab(ctx,&q.tree_id,&q.session_id)?;let state=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;
        if state.active||state.snapshot!=q.snapshot||!(state.completed||state.aborted){return Err(failure(ErrorCode::StaleContext,"没有当前可核对终态"));}
        let mut v=RecoveryLabOutcome{tree_id:q.tree_id.clone(),session_id:q.session_id.clone(),snapshot:q.snapshot.clone(),original:lab.original.clone(),new_tip:state.head.clone(),completed:state.completed,aborted:state.aborted,backup_count:state.backup_count,..Default::default()};
        if state.completed{
            let old=format!("{}..{}",lab.ancestor,lab.original);let new=format!("{}..{}",lab.onto,state.head);
            if state.head!=lab.onto{
                let raw=self.lab_git(&lab.root(),&["range-diff","--no-color",&old,&new],&cancel).await?;
                if raw.len()>64*1024{return Err(limited());}
                v.range_diff=String::from_utf8(raw).map_err(|_|failed())?;v.comparison_available=true;
            }else{
                // All commits were skipped. Git cannot infer an empty new
                // range for range-diff; report the known terminal tip without
                // pretending to have a comparison.
                v.comparison_available=false;
            }
        }
        let again=Box::pin(self.lab_state(ctx,lab,&cancel)).await?;if again.snapshot!=state.snapshot{return Err(failure(ErrorCode::StaleContext,"结果核对期间私有现场变化"));}
        Ok(v)
    }
}

impl Lab{
    /// Readability/digest observation only: earlier practice backups may have
    /// been created against different snapshots, and this session does not
    /// persist the original snapshot alongside every backup.
    pub(super) fn undo_evidence(&self)->Result<Vec<crate::pb::UndoBackupEvidence>>{
        let mut rows=Vec::new();
        for item in std::fs::read_dir(self.cache.path()).map_err(|_|failed())?{
            let entry=item.map_err(|_|failed())?;let name=entry.file_name();let Some(name)=name.to_str()else{return Err(failed())};
            if let Some(id)=name.strip_prefix("backup-"){
                if !is_oid(id,64)||rows.len()>=MAX_BACKUPS{return Err(unsupported());}
                let raw=read(&entry.path(),MAX_FIXTURE)?.ok_or_else(failed)?;
                rows.push(crate::pb::UndoBackupEvidence{scope:"generated-rebase-lab-readable".into(),id:id.into(),sha256:sha(&raw),bytes:raw.len() as u32,
                    verified:false});
            }
        }
        rows.sort_by(|a,b|a.id.cmp(&b.id));Ok(rows)
    }
}
