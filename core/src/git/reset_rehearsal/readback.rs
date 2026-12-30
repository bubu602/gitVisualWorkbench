//! GD212: observe an independently initiated external transition only.
//! This capability cannot run reset, mutate source refs/index/files, or resume
//! after navigation/restart. A reflog message is evidence, not command attribution.
use super::*;
use crate::pb::{ResetReadbackPrepare,ResetReadbackPrepared,ResetReadbackQuery,ResetReadbackResult,ResetReadbackPath};
use crate::worktree_capture::{AttributeAbsence,LocalConfigObservation,ObservationSeal};

const TTL:Duration=Duration::from_secs(15*60);
const LOG_MAX:usize=512*1024;
type ConfigSeal=(u64,ObservationSeal);
type AttrSeal=(u64,u64,Vec<ObservationSeal>);
#[derive(Clone,PartialEq,Eq)]
struct LogPrefix{length:usize,digest:[u8;32],identity:(u64,u64)}
pub(in crate::git) struct Plan {
    id:u64,started:Instant,selection:ResetReadbackPrepare,
    identity:[(u64,u64);3],archive_identity:String,config:ConfigSeal,attributes:AttrSeal,
    logs:[LogPrefix;2],target:Index,paths:Vec<ResetReadbackPath>,
}
impl Context{pub fn discard_reset_readback(&mut self){self.reset_readback=None;}}
fn unknown()->Failure{failure(ErrorCode::StaleContext,"结果需复核：备份、引用、索引或文件未能完整匹配；保留备份，不自动重置或重试")}
fn log_bytes(reader:&Reader,key:&[u8],c:&Cancel)->Result<(Vec<u8>,LogPrefix)>{
    let obs=reader.capture(key,c)?;
    match obs.body{Body::Regular{bytes,identity,..}if !bytes.is_empty()&&bytes.len()<=LOG_MAX&&bytes.ends_with(b"\n")=>{
        let prefix=LogPrefix{length:bytes.len(),digest:Sha256::digest(&bytes).into(),identity};Ok((bytes,prefix))},_=>Err(unsupported())}
}
fn direct_ref(reader:&Reader,head:&str,c:&Cancel)->Result<()>{
    for key in [b"HEAD.lock".as_slice(),b"index.lock",b"packed-refs.lock",b"refs/heads/main.lock",b"logs/HEAD.lock",b"logs/refs/heads/main.lock",b"ORIG_HEAD.lock"]{
        if reader.observe_entry_metadata(key,c)?.kind!=crate::worktree_capture::EntryKind::Missing{return Err(unknown());}
    }
    let symbolic=reader.capture(b"HEAD",c)?;let tip=reader.capture(b"refs/heads/main",c)?;
    if !matches!(symbolic.body,Body::Regular{bytes,..}if bytes==b"ref: refs/heads/main\n")||
        !matches!(tip.body,Body::Regular{bytes,..}if bytes==format!("{head}\n").as_bytes()){return Err(unknown());}Ok(())
}
fn before_logs(reader:&Reader,head:&str,c:&Cancel)->Result<[LogPrefix;2]>{
    direct_ref(reader,head,c)?;
    let capture=|key:&[u8]|->Result<LogPrefix>{
        let (bytes,p)=log_bytes(reader,key,c)?;
        let last=bytes.strip_suffix(b"\n").ok_or_else(unknown)?.rsplit(|b|*b==b'\n').next().ok_or_else(unknown)?;
        let mut fields=last.split(|b|*b==b' ');let _old=fields.next();if fields.next()!=Some(head.as_bytes()){return Err(unknown());}Ok(p)
    };
    let result=[capture(b"logs/HEAD")?,capture(b"logs/refs/heads/main")?];direct_ref(reader,head,c)?;Ok(result)
}
fn after_logs(reader:&Reader,before:&[LogPrefix;2],old:&str,target:&str,c:&Cancel)->Result<[LogPrefix;2]>{
    direct_ref(reader,target,c)?;
    let capture=|key:&[u8],p:&LogPrefix|->Result<LogPrefix>{
        let (bytes,now)=log_bytes(reader,key,c)?;
        if now.identity!=p.identity||bytes.len()<=p.length||Sha256::digest(&bytes[..p.length]).as_slice()!=p.digest{return Err(unknown());}
        let suffix=&bytes[p.length..];let prefix=format!("{old} {target} ");let message=format!("\treset: moving to {target}\n");
        if suffix.iter().filter(|b|**b==b'\n').count()!=1||!suffix.starts_with(prefix.as_bytes())||!suffix.ends_with(message.as_bytes()){return Err(unknown());}Ok(now)
    };
    let logs=[capture(b"logs/HEAD",&before[0])?,capture(b"logs/refs/heads/main",&before[1])?];
    let orig=reader.capture(b"ORIG_HEAD",c)?;
    if !matches!(orig.body,Body::Regular{bytes,..}if bytes==format!("{old}\n").as_bytes()){return Err(unknown());}direct_ref(reader,target,c)?;Ok(logs)
}
fn scope(ctx:&Context,tree:&str)->Result<[(u64,u64);3]>{
    if !cfg!(target_os="linux")||ctx.repo.bare||ctx.repo.tree_id!=tree||ctx.repo.git_dir!=ctx.repo.common_dir||
        Path::new(&ctx.repo.root).join(".git")!=Path::new(&ctx.repo.git_dir)||ctx.head_ref_raw!="refs/heads/main"{return Err(unsupported());}
    let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(unknown());}super::super::fixed_graph::graph_layout(ctx)?;Ok(identity)
}
fn attrs(ctx:&Context,c:&Cancel)->Result<AttributeAbsence>{
    AttributeAbsence::capture(&ctx.cwd,Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir),b"gd212-fixed-root-file",c)
}
fn config(ctx:&Context,c:&Cancel)->Result<LocalConfigObservation>{LocalConfigObservation::capture(Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir),c)}
fn work_reader(ctx:&Context,identity:[(u64,u64);3])->Result<Reader>{
    let r=Reader::open(&ctx.cwd,Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir))?;r.require_bound_identity(identity)?;Ok(r)
}
fn read_mode(mode:u32,oid_mode:u32)->bool{mode<=0o777&&((mode&0o111!=0)==(oid_mode==0o100755))}
impl Git{
    async fn readback_plain_index(&self,cap:&StagedCapture,len:usize,c:&Cancel)->Result<Index>{
        let index=self.rehearsal_index(cap.scratch.path(),len,c).await?;
        let debug=self.query(cap.scratch.path(),&["ls-files","--debug"],c).await?;
        let debug=std::str::from_utf8(&debug).map_err(|_|unknown())?;
        let flags=debug.lines().filter_map(|row|row.rsplit_once("flags: ").map(|(_,v)|v)).collect::<Vec<_>>();
        if flags.len()!=index.len()||flags.iter().any(|v|*v!="0"){return Err(unknown());}Ok(index)
    }
    pub async fn reset_readback_prepare(&self,ctx:&mut Context,q:&ResetReadbackPrepare,id:u64,c:Cancel)->Result<ResetReadbackPrepared>{
        ctx.discard_reset_readback();
        if !q.explicitly_observe||id==0||q.head_oid!=ctx.repo.head_oid||q.head_oid==q.target_oid||!is_oid(&q.target_oid,ctx.oid_len)||
            !is_oid(&q.expected_lease,64)||!is_oid(&q.manifest_digest,64){return Err(invalid());}
        let identity=scope(ctx,&q.tree_id)?;self.reset_guard(ctx,&c).await?;
        let scratch=Self::private_git_cache(ctx,None)?;
        let policy=Box::pin(self.observe_worktree_local_config(ctx,&scratch,c.clone())).await?;
        if !policy.1.allow_name_inventory||policy.1.filemode!=Some(true){return Err(unsupported());}
        let attributes=attrs(ctx,&c)?;
        let metadata=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
        let logs=before_logs(&metadata,&q.head_oid,&c)?;
        let archive_path=Path::new(&q.archive_path);
        if !archive_path.is_absolute()||archive_path.parent().ok_or_else(unsupported)?.canonicalize().map_err(|_|unknown())?.starts_with(&ctx.cwd){return Err(unsupported());}
        let mut selected=Selected::open(&q.archive_path,&c)?;
        let report=selected.recheck(&c)?;if hex(&report.manifest_digest)!=q.manifest_digest{return Err(unknown());}
        let m=selected.archive.manifest().clone();
        if m.object_format()!=(if ctx.oid_len==40{ObjectFormat::Sha1}else{ObjectFormat::Sha256})||m.repository_key!=Sha256::digest(q.tree_id.as_bytes()).as_slice()||m.plan_key!=Sha256::digest(q.target_oid.as_bytes()).as_slice()||
            hex(&m.fingerprint)!=q.expected_lease||m.head_oid!=q.head_oid.as_bytes()||m.target_oid!=q.target_oid.as_bytes()||m.head_ref!=b"refs/heads/main"||
            m.raw_index.is_none(){return Err(unknown());}
        let restore=scratch.path().join("verified-archive");
        if !Box::pin(self.restore_rehearsal(&restore,&mut selected.archive,&c)).await?{return Err(unknown());}
        // Rehearse the exact fresh source privately under the existing lease,
        // and independently compare the archived physical/logical index and
        // every archived worktree content+mode with the actual source.
        let rehearsal=Box::pin(self.reset_rehearsal(ctx,&ResetRehearsalQuery{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),target_oid:q.target_oid.clone(),rehearse:true,expected_lease:q.expected_lease.clone()},c.clone())).await?;
        if !rehearsal.private_reset_verified||!rehearsal.second_restore_verified{return Err(unknown());}
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,c.clone())).await?;
        let index=self.readback_plain_index(&cap,ctx.oid_len,&c).await?;
        let archived_index=m.index.iter().map(|v|Ok((v.path_key.clone(),(v.mode,std::str::from_utf8(&v.oid).map_err(|_|unknown())?.to_owned())))).collect::<Result<Index>>()?;
        if index!=archived_index||cap.digest.as_ref().map(|v|v.as_slice())!=Some(m.raw_index.as_ref().ok_or_else(unknown)?.digest.as_slice()){return Err(unknown());}
        let target=self.rehearsal_tree(cap.scratch.path(),&q.target_oid,ctx.oid_len,&c).await?;
        let reader=work_reader(ctx,identity)?;let mut paths=vec![];let mut observations=BTreeMap::new();
        if rehearsal.paths.len()>PATHS{return Err(limited());}
        for row in &rehearsal.paths{
            if !path_ok(&row.path_key)||observations.contains_key(&row.path_key){return Err(unknown());}
            let obs=reader.capture(&row.path_key,&c)?;
            let archived=m.worktree.iter().find(|v|v.path_key==row.path_key);
            let (before,mode)=match (&obs.body,archived){
                (Body::Missing,None)=>(String::new(),0),
                (Body::Regular{digest,mode:Some(mode),..},Some(v))if v.mode==*mode&&v.content.as_ref().is_some_and(|x|x.digest.as_slice()==digest)=> (hex(digest),*mode),
                _=>return Err(unknown()),
            };
            if before!=row.before_worktree_digest||index.get(&row.path_key).map(|v|v.1.as_str()).unwrap_or("")!=row.before_index_oid{return Err(unknown());}
            let expected_mode=target.get(&row.path_key).map(|v|v.0).unwrap_or(if row.after_worktree_digest.is_empty(){0}else{mode});
            paths.push(ResetReadbackPath{path_key:row.path_key.clone(),before_index_oid:row.before_index_oid.clone(),before_worktree_digest:before,
                expected_index_oid:row.target_index_oid.clone(),expected_worktree_digest:row.after_worktree_digest.clone(),expected_mode,..Default::default()});
            observations.insert(row.path_key.clone(),obs);
        }
        if m.worktree.iter().any(|v|!observations.contains_key(&v.path_key))||index.keys().chain(target.keys()).any(|v|!observations.contains_key(v)){return Err(unknown());}
        let expected_others=paths.iter().filter(|p|!p.before_worktree_digest.is_empty()&&!index.contains_key(&p.path_key)).map(|p|p.path_key.clone()).collect::<BTreeSet<_>>();
        if self.rehearsal_others(ctx,&c).await?!=expected_others{return Err(unknown());}
        Self::verify_private_index_copy(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;
        for (key,obs) in &observations{reader.recheck(key,obs,&c)?;}
        if scope(ctx,&q.tree_id)?!=identity||before_logs(&metadata,&q.head_oid,&c)?!=logs||selected.recheck(&c)?!=report{return Err(unknown());}
        policy.0.recheck(&c)?;attributes.recheck(&c)?;if *c.borrow(){return Err(canceled());}
        let plan=Plan{id,started:Instant::now(),selection:q.clone(),identity,archive_identity:selected.identity_token(),config:policy.0.seal(),attributes:attributes.seal(),logs,target,paths};
        ctx.reset_readback=Some(Arc::new(plan));
        Ok(ResetReadbackPrepared{selection:Some(q.clone()),plan_id:id,archive_independently_verified:true,source_before_verified:true,app_source_reset_executed:false})
    }
    pub async fn reset_readback(&self,ctx:&mut Context,q:&ResetReadbackQuery,c:Cancel)->Result<ResetReadbackResult>{
        let plan=ctx.reset_readback.take().ok_or_else(unknown)?;
        if !q.explicitly_observe||q.plan_id!=plan.id||q.tree_id!=plan.selection.tree_id {return Err(unknown());}
        let result=Box::pin(self.reset_readback_inner(ctx,q,&plan,c.clone())).await;
        match result{Ok(v)=>Ok(v),Err(e)if e.code==ErrorCode::Canceled as i32=>Err(e),Err(_)=>Ok(ResetReadbackResult{query:Some(q.clone()),status:"unknown".into(),head_before:plan.selection.head_oid.clone(),expected_head:plan.selection.target_oid.clone(),manifest_digest:plan.selection.manifest_digest.clone(),app_source_reset_executed:false,..Default::default()})}
    }
    async fn reset_readback_inner(&self,ctx:&Context,q:&ResetReadbackQuery,p:&Plan,c:Cancel)->Result<ResetReadbackResult>{
        if p.started.elapsed()>=TTL||scope(ctx,&q.tree_id)?!=p.identity{return Err(unknown());}
        let mut selected=Selected::open(&p.selection.archive_path,&c)?;let report=selected.recheck(&c)?;
        if selected.identity_token()!=p.archive_identity||hex(&report.manifest_digest)!=p.selection.manifest_digest{return Err(unknown());}
        let config=config(ctx,&c)?;let attributes=attrs(ctx,&c)?;
        if config.seal()!=p.config||attributes.seal()!=p.attributes{return Err(unknown());}
        let metadata=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
        let logs=after_logs(&metadata,&p.logs,&p.selection.head_oid,&p.selection.target_oid,&c)?;
        // Only the local temporary context changes; the actual opened
        // context remains the old tip and is never silently refreshed.
        let mut current=ctx.clone();current.repo.head_oid=p.selection.target_oid.clone();
        self.verify_private_rehearsal_head(&current.cwd,&current.repo.head_oid,&current.head_ref_raw,&c).await?;
        self.reset_guard(&current,&c).await?;
        let cap=Box::pin(self.capture_staged(&current,&q.tree_id,c.clone())).await?;
        let index=self.readback_plain_index(&cap,current.oid_len,&c).await?;
        if index!=p.target||self.rehearsal_tree(cap.scratch.path(),&current.repo.head_oid,current.oid_len,&c).await?!=p.target{return Err(unknown());}
        let reader=work_reader(&current,p.identity)?;let mut rows=p.paths.clone();let mut observed=BTreeMap::new();let mut total=0usize;
        for row in &mut rows{
            let obs=reader.capture(&row.path_key,&c)?;
            if let Body::Regular{bytes,..}=&obs.body{total=total.checked_add(bytes.len()).ok_or_else(limited)?;if total>BYTES{return Err(limited());}}
            match (&obs.body,p.target.get(&row.path_key)){
                (Body::Missing,None) if row.expected_worktree_digest.is_empty()=>{},
                (Body::Regular{digest,mode:Some(mode),..},Some((expected,oid)))if read_mode(*mode,*expected)&&hex(digest)==row.expected_worktree_digest&&oid==&row.expected_index_oid=>{
                    let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(cap.scratch.path(),*expected,oid,crate::backup_manifest::BLOB_MAX as usize,&c)).await?else{return Err(unknown());};
                    if Sha256::digest(&bytes).as_slice()!=digest{return Err(unknown());}
                    row.actual_worktree_digest=hex(digest);row.actual_index_oid=oid.clone();
                },
                (Body::Regular{digest,mode:Some(mode),..},None)if !row.expected_worktree_digest.is_empty()&&hex(digest)==row.expected_worktree_digest&&*mode==row.expected_mode=>row.actual_worktree_digest=hex(digest),
                _=>return Err(unknown()),
            }
            observed.insert(row.path_key.clone(),obs);
        }
        let others=rows.iter().filter(|r|!r.actual_worktree_digest.is_empty()&&!p.target.contains_key(&r.path_key)).map(|r|r.path_key.clone()).collect::<BTreeSet<_>>();
        if self.rehearsal_others(&current,&c).await?!=others{return Err(unknown());}
        Self::verify_private_index_copy(&cap,&c).await?;self.verify_staged_capture(&current,&cap,&c).await?;
        if scope(&current,&q.tree_id)?!=p.identity||after_logs(&metadata,&p.logs,&p.selection.head_oid,&p.selection.target_oid,&c)?!=logs||selected.recheck(&c)?!=report{return Err(unknown());}
        for (key,obs) in &observed{reader.recheck(key,obs,&c)?;}
        attributes.recheck(&c)?;config.recheck(&c)?;
        if *c.borrow(){return Err(canceled());}if p.started.elapsed()>=TTL{return Err(unknown());}
        Ok(ResetReadbackResult{query:Some(q.clone()),status:"observed_matching_transition".into(),head_before:p.selection.head_oid.clone(),expected_head:p.selection.target_oid.clone(),
            actual_head:current.repo.head_oid,manifest_digest:p.selection.manifest_digest.clone(),archive_unchanged:true,ref_log_matched:true,index_matches:true,worktree_matches:true,app_source_reset_executed:false,paths:rows})
    }
}
