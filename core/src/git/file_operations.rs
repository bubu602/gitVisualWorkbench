//! Bounded generated-only file/stash operations with actual Git dry-runs,
//! independent snapshot backup and exact post-operation observation.
use super::*;
use crate::pb::{FileOperationPlanQuery,FileOperationReadQuery,FileOperationBackupQuery,FileOperationExecuteQuery,
    FileOperationCleanRecheckQuery,FileOperationState,FileOperationPath,FileOperationBackup,FileOperationCleanRecheck,
    FileOperationKind as K,FileOperationPhase as P};
use super::recovery_lab::{read,nofollow,sha};
use std::{collections::{BTreeMap,BTreeSet},io::Write,sync::atomic::{AtomicU8,Ordering}};
const FILES:[&str;10]=["fixture.txt","other.txt","staged.txt","new.txt","renamed/fixture.txt","untracked.txt","scratch/leaf.txt","ignored.tmp","late.txt",".gitignore"];
const META:[&str;5]=[".git/index",".git/HEAD",".git/refs/heads/main",".git/refs/stash",".git/logs/refs/stash"];
const CAP:usize=256*1024;
pub(super) struct FileLab{
    cache:cache_lease::Cache,id:String,options:FileOperationPlanQuery,base:String,
    blocked:bool,reason:String,initial:FileOperationState,phase:AtomicU8,
}
impl FileLab{fn root(&self)->PathBuf{self.cache.path().join("repo")}}
fn write(root:&Path,name:&str,data:&[u8])->Result<()>{
    if !FILES.contains(&name)||data.len()>4096||root.canonicalize().map_err(|_|failed())?!=root{return Err(invalid());}
    let p=root.join(name);let parent=p.parent().ok_or_else(failed)?;
    if !parent.is_dir(){std::fs::create_dir_all(parent).map_err(|_|failed())?;}
    if parent.canonicalize().map_err(|_|failed())?!=parent{return Err(unsupported());}
    let mut options=std::fs::OpenOptions::new();options.write(true).create(true);nofollow(&mut options);
    let mut f=options.open(p).map_err(|_|failed())?;let meta=f.metadata().map_err(|_|failed())?;
    if !meta.is_file()||meta.file_type().is_symlink(){return Err(unsupported());}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return Err(unsupported());}}
    f.set_len(0).map_err(|_|failed())?;f.write_all(data).map_err(|_|failed())
}
fn capture(root:&Path)->Result<(Vec<u8>,u32)>{
    let mut raw=b"GITDOCK-FILE-LAB-v1\0".to_vec();let mut files=0;
    for name in FILES.into_iter().chain(META){
        let data=read(&root.join(name),CAP)?;
        raw.extend_from_slice(&(name.len() as u32).to_be_bytes());raw.extend_from_slice(name.as_bytes());
        match data{None=>raw.push(0),Some(data)=>{files+=1;raw.push(1);raw.extend_from_slice(&(data.len() as u32).to_be_bytes());raw.extend(data);}}
        if raw.len()>CAP{return Err(limited());}
    }Ok((raw,files))
}
fn backup_id(snapshot:&str,raw:&[u8])->String{
    let mut h=Sha256::new();h.update(snapshot.as_bytes());h.update(raw);format!("{:x}",h.finalize())
}
fn count_backups(lab:&FileLab)->Result<u32>{
    let mut count=0;for v in std::fs::read_dir(lab.cache.path()).map_err(|_|failed())?{
        let entry=v.map_err(|_|failed())?;if let Some(id)=entry.file_name().to_string_lossy().strip_prefix("backup-"){
            if !is_oid(id,64)||!entry.file_type().map_err(|_|failed())?.is_file(){return Err(failed());}count+=1;
        }
    }if count>8{return Err(limited());}Ok(count)
}
fn path_state<'a>(state:&'a FileOperationState,name:&str)->Result<&'a FileOperationPath>{
    state.paths.iter().find(|p|p.path==name).ok_or_else(failed)
}
fn unchanged_except(before:&FileOperationState,after:&FileOperationState,changed:&[&str])->bool{
    before.paths.iter().filter(|p|!changed.contains(&p.path.as_str()))
        .all(|p|after.paths.iter().find(|v|v.path==p.path)==Some(p))
}
fn index_rows(raw:&[u8],len:usize)->Result<BTreeMap<String,String>>{
    let mut index=BTreeMap::new();
    for row in raw.split(|b|*b==0).filter(|b|!b.is_empty()){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let path=std::str::from_utf8(&row[tab+1..]).map_err(|_|failed())?;
        if !FILES.contains(&path){return Err(failed());}
        let meta=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?.split_ascii_whitespace().collect::<Vec<_>>();
        if meta.len()!=3||!is_oid(meta[1],len)||!matches!(meta[2],"0"|"1"|"2"|"3"){return Err(failed());}
        if meta[2]=="0"{if index.insert(path.into(),meta[1].into()).is_some(){return Err(failed());}}
        else{index.entry(path.into()).or_insert_with(String::new);}
    }Ok(index)
}
fn clean_rows(raw:&[u8])->Result<Vec<String>>{
    let mut rows=BTreeSet::new();
    for line in std::str::from_utf8(raw).map_err(|_|failed())?.lines(){
        let path=line.strip_prefix("Would remove ").ok_or_else(failed)?;
        if !FILES.contains(&path)&&path!="scratch/"&&path!="renamed/"{return Err(failed());}
        if !rows.insert(path.to_owned()){return Err(failed());}
    }Ok(rows.into_iter().collect())
}
impl Git{
    fn file_lab<'a>(&self,ctx:&'a Context,tree:&str,session:&str)->Result<&'a FileLab>{
        super::config_overview::direct_context(ctx,tree)?;
        let lab=ctx.file_operation.as_deref().ok_or_else(||failure(ErrorCode::StaleContext,"私有文件练习已关闭"))?;
        if session!=lab.id{return Err(failure(ErrorCode::StaleContext,"私有文件练习已切换"));}Ok(lab)
    }
    async fn file_stash_oid(&self,path:&Path,len:usize,cancel:&Cancel)->Result<String>{
        let (code,raw)=self.lab_run(path,&["rev-parse","--verify","--quiet","refs/stash"],cancel).await?;
        match code{Some(0)=>{let v=line(&raw)?;if !is_oid(&v,len){return Err(failed());}Ok(v)},Some(1)=>Ok(String::new()),_=>Err(failed())}
    }
    async fn file_clean_candidates(&self,lab:&FileLab,cancel:&Cancel)->Result<Vec<String>>{
        let mut args=vec!["clean","-n"];if lab.options.include_dirs{args.push("-d");}if lab.options.include_ignored{args.push("-x");}
        clean_rows(&self.lab_git(&lab.root(),&args,cancel).await?)
    }
    async fn file_state(&self,ctx:&Context,lab:&FileLab,cancel:&Cancel)->Result<FileOperationState>{
        let path=lab.root();let before=capture(&path)?.0;
        let head=line(&self.lab_git(&path,&["rev-parse","--verify","HEAD^{commit}"],cancel).await?)?;
        if !is_oid(&head,ctx.oid_len){return Err(failed());}
        let raw=self.lab_git(&path,&["ls-files","--stage","-z"],cancel).await?;
        let index=index_rows(&raw,ctx.oid_len)?;
        let unmerged=self.lab_git(&path,&["ls-files","--unmerged","-z"],cancel).await?;
        let conflicts=super::recovery_live::conflicts(&unmerged,ctx.oid_len)?.into_iter().map(|v|v.display_path).collect::<Vec<_>>();
        let mut paths=Vec::new();
        for f in FILES{
            let data=read(&path.join(f),4096)?;
            paths.push(FileOperationPath{path:f.into(),exists:data.is_some(),sha256:data.as_deref().map(sha).unwrap_or_default(),
                tracked:index.contains_key(f),index_oid:index.get(f).cloned().unwrap_or_default()});
        }
        let stash_oid=self.file_stash_oid(&path,ctx.oid_len,cancel).await?;
        let clean_candidates=if lab.options.kind==K::Clean as i32{self.file_clean_candidates(lab,cancel).await?}else{Vec::new()};
        if before!=capture(&path)?.0{return Err(failure(ErrorCode::StaleContext,"私有现场已变化，请重新读取"));}
        let mut d=Sha256::new();d.update(lab.id.as_bytes());d.update(&before);d.update(head.as_bytes());d.update(&raw);d.update(stash_oid.as_bytes());
        let snapshot=format!("{:x}",d.finalize());let phase=lab.phase.load(Ordering::Acquire) as i32;
        let original_stash=lab.initial.stash_oid.clone();
        Ok(FileOperationState{tree_id:ctx.repo.tree_id.clone(),session_id:lab.id.clone(),snapshot,kind:lab.options.kind,phase,
            hazard_fixture:lab.options.hazard_fixture,blocked:lab.blocked,missing_deletion:lab.options.kind==K::Restore as i32&&lab.options.hazard_fixture,
            reason:lab.reason.clone(),paths,head,index_digest:sha(&raw),stash_oid:stash_oid.clone(),clean_candidates,conflicts,backup_count:count_backups(lab)?,
            new_stash:phase==P::Verified as i32&&lab.options.kind==K::StashCreate as i32&&!stash_oid.is_empty()&&stash_oid!=original_stash,
            original_stash,keep_index:lab.options.keep_index,include_untracked:lab.options.include_untracked})
    }
    pub async fn file_operation_plan(&self,ctx:&mut Context,q:&FileOperationPlanQuery,cancel:Cancel)->Result<FileOperationState>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let kind=K::try_from(q.kind).map_err(|_|invalid())?;
        if kind==K::Unspecified||kind!=K::StashCreate&&(q.keep_index||q.include_untracked)||kind!=K::Clean&&(q.include_dirs||q.include_ignored){return Err(invalid());}
        let cache=Self::private_git_cache(ctx,None)?;let root=cache.path().join("repo");std::fs::create_dir(&root).map_err(|_|failed())?;
        let format=format!("--object-format={}",ctx.repo.object_format);
        self.lab_git(&root,&["init","-q","--template=","-b","main",&format],&cancel).await?;
        for (key,value) in [("user.name","GitDock Fixture"),("user.email","fixture@example.invalid"),("core.autocrlf","false"),("commit.gpgsign","false"),("rerere.enabled","false")]{
            self.lab_git(&root,&["config","--local",key,value],&cancel).await?;
        }
        for (name,data) in [("fixture.txt",b"base fixture\n".as_slice()),("other.txt",b"untouched\n"),("staged.txt",b"base staged\n"),(".gitignore",b"ignored.tmp\n")]{write(&root,name,data)?;}
        self.lab_git(&root,&["add","--","fixture.txt","other.txt","staged.txt",".gitignore"],&cancel).await?;
        self.lab_git(&root,&["commit","-qm","base generated file fixture"],&cancel).await?;
        let base=line(&self.lab_git(&root,&["rev-parse","HEAD"],&cancel).await?)?;
        let mut blocked=false;let reason;
        match kind{
            K::Restore if q.hazard_fixture=>{
                write(&root,"new.txt",b"tracked new\n")?;self.lab_git(&root,&["add","--","new.txt"],&cancel).await?;
                self.lab_git(&root,&["commit","-qm","fixture added after source"],&cancel).await?;
                write(&root,"new.txt",b"dirty new\n")?;reason="来源提交中无 new.txt；仅工作区将删除该合成路径，需要额外确认。".into();
            },
            K::Restore=>{
                write(&root,"fixture.txt",b"index fixture\n")?;self.lab_git(&root,&["add","--","fixture.txt"],&cancel).await?;
                write(&root,"fixture.txt",b"unstaged fixture\n")?;reason="从私有索引恢复单个合成文件，索引及其他路径保持。".into();
            },
            K::Move=>{
                std::fs::create_dir(root.join("renamed")).map_err(|_|failed())?;
                if q.hazard_fixture{write(&root,"renamed/fixture.txt",b"target collision\n")?;}
                let (code,_)=self.lab_run(&root,&["mv","-n","--","fixture.txt","renamed/fixture.txt"],&cancel).await?;
                blocked=code!=Some(0);if blocked!=q.hazard_fixture{return Err(failed());}
                reason=if blocked{"真实 Git dry-run 拒绝已存在目标；禁止覆盖。".into()}else{"真实 Git dry-run 通过；目标合成路径不存在。".into()};
            },
            K::Untrack=>{
                if q.hazard_fixture{write(&root,"fixture.txt",b"index-only fixture\n")?;self.lab_git(&root,&["add","--","fixture.txt"],&cancel).await?;}
                write(&root,"fixture.txt",b"local retained fixture\n")?;
                let (code,_)=self.lab_run(&root,&["rm","--cached","-n","--","fixture.txt"],&cancel).await?;
                blocked=code!=Some(0);if blocked!=q.hazard_fixture{return Err(failed());}
                reason=if blocked{"真实 Git dry-run 拒绝索引独立修改；不使用强制参数。".into()}else{"仅移除私有索引跟踪，保留合成本地文件。".into()};
            },
            K::Clean=>{
                write(&root,"untracked.txt",b"untracked fixture\n")?;write(&root,"scratch/leaf.txt",b"directory fixture\n")?;write(&root,"ignored.tmp",b"ignored fixture\n")?;
                reason="仅实际 clean -n 候选；没有删除操作。".into();
            },
            K::StashCreate=>{
                if q.hazard_fixture{
                    write(&root,"fixture.txt",b"prior stash fixture\n")?;self.lab_git(&root,&["stash","push","-m","prior fixture"],&cancel).await?;
                    reason="当前合成工作区干净；旧贮藏不能冒充新记录。".into();
                }else{
                    write(&root,"staged.txt",b"staged fixture\n")?;self.lab_git(&root,&["add","--","staged.txt"],&cancel).await?;
                    write(&root,"fixture.txt",b"unstaged fixture\n")?;write(&root,"untracked.txt",b"untracked fixture\n")?;
                    reason="按明确选项贮藏合成修改，读取实际新记录及剩余索引。".into();
                }
            },
            K::StashApply=>{
                write(&root,"fixture.txt",b"stash fixture\n")?;self.lab_git(&root,&["stash","push","-m","apply fixture"],&cancel).await?;
                if q.hazard_fixture{write(&root,"fixture.txt",b"conflicting target fixture\n")?;self.lab_git(&root,&["commit","-qam","fixture conflict target"],&cancel).await?;}
                reason="使用真实 stash apply 保留原合成贮藏；冲突按实际索引读回。".into();
            },_=>return Err(invalid())
        }
        let id=sha(cache.path().as_os_str().to_string_lossy().as_bytes());
        let mut lab=FileLab{cache,id,options:q.clone(),base,blocked,reason,initial:FileOperationState::default(),phase:AtomicU8::new(P::Prepared as u8)};
        let initial=Box::pin(self.file_state(ctx,&lab,&cancel)).await?;
        lab.initial=initial.clone();
        // This explicit synthetic scenario actually introduces a new candidate
        // after the prior clean preview; never mutates a user's worktree.
        if kind==K::Clean&&q.hazard_fixture{write(&lab.root(),"late.txt",b"added after private preview\n")?;}
        let mut initial=initial;initial.original_stash=initial.stash_oid.clone();ctx.file_operation=Some(Arc::new(lab));Ok(initial)
    }
    pub async fn file_operation_read(&self,ctx:&Context,q:&FileOperationReadQuery,cancel:Cancel)->Result<FileOperationState>{
        let lab=self.file_lab(ctx,&q.tree_id,&q.session_id)?;Box::pin(self.file_state(ctx,lab,&cancel)).await
    }
    pub async fn file_operation_backup(&self,ctx:&Context,q:&FileOperationBackupQuery,cancel:Cancel)->Result<FileOperationBackup>{
        let lab=self.file_lab(ctx,&q.tree_id,&q.session_id)?;let state=Box::pin(self.file_state(ctx,lab,&cancel)).await?;
        if state.snapshot!=q.snapshot||state.snapshot!=lab.initial.snapshot||state.phase!=P::Prepared as i32||state.blocked||state.kind==K::Clean as i32{return Err(failure(ErrorCode::StaleContext,"私有计划已变化或不可执行"));}
        let (raw,files)=capture(&lab.root())?;let id=backup_id(&state.snapshot,&raw);let path=lab.cache.path().join(format!("backup-{id}"));
        if let Some(existing)=read(&path,CAP)?{if raw!=existing{return Err(failed());}}
        else{
            if count_backups(lab)? >=8{return Err(limited());}if *cancel.borrow(){return Err(canceled());}
            let mut options=std::fs::OpenOptions::new();options.create_new(true).write(true);nofollow(&mut options);
            let mut f=options.open(&path).map_err(|_|failed())?;f.write_all(&raw).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())?;
        }
        if read(&path,CAP)?.as_deref()!=Some(raw.as_slice())||Box::pin(self.file_state(ctx,lab,&cancel)).await?.snapshot!=state.snapshot{return Err(failed());}
        Ok(FileOperationBackup{tree_id:q.tree_id.clone(),session_id:q.session_id.clone(),snapshot:q.snapshot.clone(),backup_id:id,sha256:sha(&raw),files,verified:true})
    }
    pub async fn file_operation_execute(&self,ctx:&Context,q:&FileOperationExecuteQuery,cancel:Cancel)->Result<FileOperationState>{
        let lab=self.file_lab(ctx,&q.tree_id,&q.session_id)?;let before=Box::pin(self.file_state(ctx,lab,&cancel)).await?;
        if before.snapshot!=q.snapshot||before.snapshot!=lab.initial.snapshot||before.phase!=P::Prepared as i32||before.blocked||before.kind==K::Clean as i32||
            before.missing_deletion!=q.confirm_missing_deletion{return Err(failure(ErrorCode::StaleContext,"私有计划不可执行、已变更、已执行或缺少删除确认"));}
        let root=lab.root();let raw=capture(&root)?.0;
        if !is_oid(&q.backup_id,64)||q.backup_id!=backup_id(&before.snapshot,&raw)||read(&lab.cache.path().join(format!("backup-{}",q.backup_id)),CAP)?.as_deref()!=Some(raw.as_slice()){
            return Err(failure(ErrorCode::InvalidRequest,"需要当前私有快照的独立验证备份"));
        }
        if lab.phase.compare_exchange(P::Prepared as u8,P::Executing as u8,Ordering::AcqRel,Ordering::Acquire).is_err(){return Err(failure(ErrorCode::Busy,"私有操作已经受理"));}
        let kind=K::try_from(before.kind).map_err(|_|invalid())?;
        let mut args=match kind{
            K::Restore if before.missing_deletion=>vec!["restore","--worktree","--source",&lab.base,"--","new.txt"],
            K::Restore=>vec!["restore","--worktree","--","fixture.txt"],
            K::Move=>vec!["mv","--","fixture.txt","renamed/fixture.txt"],
            K::Untrack=>vec!["rm","--cached","--","fixture.txt"],
            K::StashCreate=>vec!["stash","push"],
            K::StashApply=>vec!["stash","apply",&before.stash_oid],
            _=>return Err(invalid())
        };
        if kind==K::StashCreate{if lab.options.keep_index{args.push("--keep-index");}if lab.options.include_untracked{args.push("--include-untracked");}args.extend(["-m","GitDock synthetic fixture"]);}
        let result=self.lab_run(&root,&args,&cancel).await;
        let (code,_)=match result{Ok(v)=>v,Err(e)=>{lab.phase.store(P::Unknown as u8,Ordering::Release);return Err(e);}};
        let after=match Box::pin(self.file_state(ctx,lab,&cancel)).await{Ok(v)=>v,Err(e)=>{lab.phase.store(P::Unknown as u8,Ordering::Release);return Err(e);}};
        let a=path_state(&after,"fixture.txt")?;let b=path_state(&before,"fixture.txt")?;
        let other_same=path_state(&before,"other.txt")?==path_state(&after,"other.txt")?;
        let same_head=before.head==after.head;
        let verified=same_head&&other_same&&match kind{
            K::Restore if before.missing_deletion=>code==Some(0)&&!path_state(&after,"new.txt")?.exists&&path_state(&before,"new.txt")?.tracked&&path_state(&after,"new.txt")?.tracked&&before.index_digest==after.index_digest&&unchanged_except(&before,&after,&["new.txt"]),
            K::Restore=>code==Some(0)&&a.exists&&a.sha256==sha(b"index fixture\n")&&before.index_digest==after.index_digest&&unchanged_except(&before,&after,&["fixture.txt"]),
            K::Move=>code==Some(0)&&!a.exists&&!a.tracked&&path_state(&after,"renamed/fixture.txt")?.sha256==b.sha256&&path_state(&after,"renamed/fixture.txt")?.index_oid==b.index_oid&&unchanged_except(&before,&after,&["fixture.txt","renamed/fixture.txt"]),
            K::Untrack=>code==Some(0)&&a.exists&&!a.tracked&&a.sha256==b.sha256&&unchanged_except(&before,&after,&["fixture.txt"]),
            K::StashCreate if before.hazard_fixture=>code==Some(0)&&!before.stash_oid.is_empty()&&before.stash_oid==after.stash_oid&&before.index_digest==after.index_digest&&a==b,
            K::StashCreate=>code==Some(0)&&!after.stash_oid.is_empty()&&after.stash_oid!=before.stash_oid&&a.sha256==sha(b"base fixture\n")&&
                (!lab.options.keep_index||path_state(&before,"staged.txt")?==path_state(&after,"staged.txt")?)&&
                (path_state(&after,"untracked.txt")?.exists!=lab.options.include_untracked),
            K::StashApply if before.hazard_fixture=>code==Some(1)&&!after.conflicts.is_empty()&&after.stash_oid==before.stash_oid,
            K::StashApply=>code==Some(0)&&after.conflicts.is_empty()&&after.stash_oid==before.stash_oid&&a.sha256==sha(b"stash fixture\n"),
            _=>false
        };
        lab.phase.store(if verified{P::Verified as u8}else{P::Unknown as u8},Ordering::Release);
        if !verified{return Err(failure(ErrorCode::GitFailed,"私有操作未达到预期可核对状态；请重新读取，禁止自动重试"));}
        Box::pin(self.file_state(ctx,lab,&cancel)).await
    }
    pub async fn file_operation_clean_recheck(&self,ctx:&Context,q:&FileOperationCleanRecheckQuery,cancel:Cancel)->Result<FileOperationCleanRecheck>{
        let lab=self.file_lab(ctx,&q.tree_id,&q.session_id)?;
        if lab.options.kind!=K::Clean as i32||q.snapshot!=lab.initial.snapshot{return Err(invalid());}
        let now=Box::pin(self.file_state(ctx,lab,&cancel)).await?;
        let old: BTreeSet<_>=lab.initial.clean_candidates.iter().cloned().collect();let new:BTreeSet<_>=now.clean_candidates.iter().cloned().collect();
        Ok(FileOperationCleanRecheck{tree_id:q.tree_id.clone(),session_id:q.session_id.clone(),snapshot:q.snapshot.clone(),unchanged:now.snapshot==q.snapshot,
            candidates:now.clean_candidates,added:new.difference(&old).cloned().collect(),removed:old.difference(&new).cloned().collect()})
    }
}

impl FileLab{
    /// Only backups in this protected generated session, not ordinary project
    /// archives. Recompute the original snapshot-bound identifier independently.
    pub(super) fn undo_evidence(&self)->Result<Vec<crate::pb::UndoBackupEvidence>>{
        let mut rows=Vec::new();
        for item in std::fs::read_dir(self.cache.path()).map_err(|_|failed())?{
            let entry=item.map_err(|_|failed())?;let name=entry.file_name();let Some(name)=name.to_str()else{return Err(failed())};
            if let Some(id)=name.strip_prefix("backup-"){
                if !is_oid(id,64)||rows.len()>=8{return Err(unsupported());}
                let raw=read(&entry.path(),CAP)?.ok_or_else(failed)?;
                rows.push(crate::pb::UndoBackupEvidence{scope:"generated-file-lab".into(),id:id.into(),sha256:sha(&raw),bytes:raw.len() as u32,
                    verified:backup_id(&self.initial.snapshot,&raw)==id});
            }
        }
        rows.sort_by(|a,b|a.id.cmp(&b.id));Ok(rows)
    }
}
