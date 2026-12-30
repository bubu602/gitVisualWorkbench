//! FLOW-09 guarded linked read-only index -> worktree selection. No stage
//! transaction, private write plan, receipt, lock acquisition/deletion or
//! automatic replay. Explicit request is always refused before execution.
use super::*;
use crate::pb::{LinkedStagePreviewQuery,LinkedStagePreview,LinkedStageGuardQuery,LinkedStageGuardResult};
use crate::selection::{Binding,Blob,Intent,Snapshot,EditId,Side,DisplayKind};
use crate::worktree_capture::{Reader,Body,EntryKind,LocalConfigObservation};
use std::collections::BTreeSet;
const MAX_ROWS:usize=200;
const TTL:Duration=Duration::from_secs(300);
type Identity=[(u64,u64);3];
pub(super) struct GuardPlan { id:u64,tree:String,key:Vec<u8>,identity:Identity,started:Instant,total:usize,eligible:BTreeSet<EditId>,masked:BTreeSet<EditId>,consumed:bool }
fn stale()->Failure{failure(ErrorCode::StaleContext,"关联工作树选区已失效；请重新读取并选择，不会重放")}
fn denied()->Failure{failure(ErrorCode::Unsupported,"关联工作树写入尚不支持；没有执行暂存")}
fn busy()->Failure{failure(ErrorCode::Busy,"当前工作树索引占用，持有者无法核实；继续阻止写入，不会删除锁。释放后重新读取并选择。")}
#[cfg(target_os="linux")]
fn linked_layout(ctx:&Context,tree:&str)->Result<(Identity,Vec<Vec<u8>>)>{
    use cap_std::{ambient_authority,fs::Dir};use cap_fs_ext::DirExt;
    if ctx.repo.tree_id!=tree||ctx.repo.bare{return Err(stale());}
    let root=Path::new(&ctx.repo.root);let git=Path::new(&ctx.repo.git_dir);let common=Path::new(&ctx.repo.common_dir);
    let registered=common.join("worktrees");
    if git==common||git.parent()!=Some(registered.as_path())||ctx.cwd!=root||
        root.canonicalize().map_err(|_|stale())?!=root||git.canonicalize().map_err(|_|stale())?!=git||
        common.canonicalize().map_err(|_|stale())?!=common||registered.canonicalize().map_err(|_|stale())?!=registered{return Err(denied());}
    let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity)||identity[1]==identity[2]{return Err(stale());}
    let rd=Dir::open_ambient_dir(root,ambient_authority()).map_err(|_|stale())?;
    let gd=Dir::open_ambient_dir(&registered,ambient_authority()).map_err(|_|stale())?.open_dir_nofollow(git.file_name().ok_or_else(stale)?).map_err(|_|stale())?;
    let link=super::commit_note::read_plain(&rd,".git",8192)?.ok_or_else(stale)?;
    let back=super::commit_note::read_plain(&gd,"gitdir",8192)?.ok_or_else(stale)?;
    let cd=super::commit_note::read_plain(&gd,"commondir",8192)?.ok_or_else(stale)?;
    let decode=|raw:&[u8]|->Result<String>{let s=std::str::from_utf8(raw.strip_suffix(b"\n").unwrap_or(raw)).map_err(|_|stale())?;
        if s.is_empty()||s.chars().any(char::is_control){return Err(stale());}Ok(s.into())};
    let raw=decode(link.strip_prefix(b"gitdir: ").ok_or_else(stale)?)?;
    if root.join(raw).canonicalize().map_err(|_|stale())?!=git||git.join(decode(&back)?).canonicalize().map_err(|_|stale())?!=root.join(".git")||
        git.join(decode(&cd)?).canonicalize().map_err(|_|stale())?!=common||preview_context_identity(ctx)?!=identity{return Err(stale());}
    Ok((identity,vec![link,back,cd]))
}
#[cfg(target_os="linux")]
fn attr_keys(key:&[u8])->Vec<Vec<u8>>{
    let mut out=vec![b".gitattributes".to_vec()];let mut prefix=Vec::new();
    let parts=key.split(|b|*b==b'/').collect::<Vec<_>>();
    for part in &parts[..parts.len()-1]{prefix.extend_from_slice(part);prefix.push(b'/');let mut path=prefix.clone();path.extend_from_slice(b".gitattributes");out.push(path);}
    out
}
#[cfg(target_os="linux")]
struct RawGuards{reader:Reader,git:Reader,common:Reader,attrs:Vec<Vec<u8>>,identity:Identity}
#[cfg(target_os="linux")]
impl RawGuards{
    fn new(ctx:&Context,identity:Identity,key:&[u8],c:&Cancel)->Result<Self>{
        let root=Path::new(&ctx.repo.root);let git=Path::new(&ctx.repo.git_dir);let common=Path::new(&ctx.repo.common_dir);
        let reader=Reader::open(root,git,common)?;reader.require_linked_read_identity(identity)?;
        let git=Reader::fixed_metadata_root(git)?;let common=Reader::fixed_metadata_root(common)?;
        let out=Self{reader,git,common,attrs:attr_keys(key),identity};out.recheck(c)?;Ok(out)
    }
    fn absent(reader:&Reader,key:&[u8],c:&Cancel)->Result<()>{
        if reader.observe_entry_metadata(key,c)?.kind!=EntryKind::Missing{return Err(denied());}Ok(())
    }
    fn recheck(&self,c:&Cancel)->Result<()>{
        self.reader.require_linked_read_identity(self.identity)?;
        for key in &self.attrs{Self::absent(&self.reader,key,c)?;}
        for key in [b"config.worktree".as_slice(),b"config.lock",b"info/attributes",b"MERGE_HEAD",b"CHERRY_PICK_HEAD",b"REVERT_HEAD",b"rebase-merge",b"rebase-apply",b"sequencer"]{Self::absent(&self.git,key,c)?;}
        for key in [b"config.lock".as_slice(),b"info/attributes",b"objects/info/alternates",b"refs/replace",b"info/grafts",b"reftable"]{Self::absent(&self.common,key,c)?;}
        self.reader.require_linked_read_identity(self.identity)
    }
}
impl Git{
    #[cfg(not(target_os="linux"))]
    pub async fn linked_stage_preview(&self,_:&mut Context,_:&LinkedStagePreviewQuery,_:u64,_:Cancel)->Result<LinkedStagePreview>{Err(denied())}
    #[cfg(target_os="linux")]
    pub async fn linked_stage_preview(&self,ctx:&mut Context,q:&LinkedStagePreviewQuery,id:u64,c:Cancel)->Result<LinkedStagePreview>{
        // Retire the prior plan even if the new preview later refuses.
        if let Some(plan)=ctx.linked_stage_plan.take(){plan.lock().map_err(|_|failed())?.consumed=true;}
        if !q.explicitly_read_selected||id==0{return Err(failure(ErrorCode::TrustRequired,"请明确授权读取所选文件原始字节"));}
        super::private_index_ops::safe_path(&q.path_key)?;
        let path=std::str::from_utf8(&q.path_key).map_err(|_|denied())?;
        if path.len()>512||path.chars().any(|x|x.is_control()||matches!(x,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||path.split('/').count()>16{return Err(denied());}
        let started=Instant::now();let(identity,links)=linked_layout(ctx,&q.tree_id)?;
        Self::staged_lock_free(ctx)?;
        let guards=RawGuards::new(ctx,identity,&q.path_key,&c)?;
        // Read common fixed local config only; per-worktree config refused.
        // Parser runs in a private cache with no includes; no filter run.
        let config=LocalConfigObservation::capture(Path::new(&ctx.repo.common_dir),Path::new(&ctx.repo.common_dir),&c)?;
        let scratch=Self::private_git_cache(ctx,None)?;
        let config=Box::pin(self.check_observed_local_config(&scratch,config,c.clone())).await?;
        let cap=Box::pin(self.capture_staged_with_cache(ctx,&q.tree_id,Some(scratch),c.clone())).await?;
        if cap.identity!=identity||cap.digest.is_none(){return Err(stale());}
        let member=self.lookup_private_regular_member(ctx,&cap,&q.path_key,c.clone()).await?;
        let oid=String::from_utf8(member.oid).map_err(|_|denied())?;
        let old=self.preview_blob(cap.scratch.path(),member.mode,&oid,&c).await?;
        // Refuse any applicable staged or HEAD attributes, never evaluate a
        // live attribute file or normalize the selected worktree bytes.
        for key in &guards.attrs{
            let name=std::str::from_utf8(key).map_err(|_|denied())?;
            let args=["--literal-pathspecs","ls-files","--stage","-z","--",name].map(str::to_owned);
            let(code,raw)=self.run_status(Some(cap.scratch.path()),&args,c.clone()).await?;
            if code!=Some(0)||!raw.is_empty(){return Err(denied());}
            if !ctx.repo.head_oid.is_empty(){
                let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&ctx.repo.head_oid,"--",name].map(str::to_owned);
                let(code,raw)=self.run_status(Some(cap.scratch.path()),&args,c.clone()).await?;
                if code!=Some(0)||!raw.is_empty(){return Err(denied());}
            }
        }
        guards.recheck(&c)?;config.0.recheck(&c)?;Self::verify_private_index_copy(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;
        // This is the first selected live byte observation, after explicit
        // consent and strict linked metadata/private index membership checks.
        let observed=guards.reader.capture(&q.path_key,&c)?;
        let Body::Regular{bytes,mode:Some(mode),..}=&observed.body else{return Err(denied());};
        if !matches!(*mode,0o644|0o755)||(if *mode==0o755{0o100755}else{0o100644})!=member.mode{return Err(denied());}
        let live=Blob::Regular{mode:member.mode,bytes:bytes.clone()};
        let binding=Binding{repository:q.tree_id.clone(),snapshot:cap.list.snapshot_id.clone(),generation:id,path_key:q.path_key.clone(),intent:Intent::Stage};
        let snap=Snapshot::from_raw(binding.clone(),old,live,||*c.borrow()).map_err(|_|denied())?;
        let page=snap.preview(&binding,0,MAX_ROWS).map_err(|_|denied())?;
        if page.total_edits==0||page.next_offset!=page.total_edits{return Err(limited());}
        guards.reader.recheck(&q.path_key,&observed,&c)?;guards.recheck(&c)?;config.0.recheck(&c)?;
        Self::verify_private_index_copy(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;
        if linked_layout(ctx,&q.tree_id)?!=(identity,links)||started.elapsed()>=TTL{return Err(stale());}
        let eligible=page.lines.iter().filter(|r|!r.truncated&&r.kind!=DisplayKind::NonUtf8).map(|r|r.id).collect();
        let masked=page.lines.iter().filter(|r|r.kind==DisplayKind::Masked).map(|r|r.id).collect();
        let reply=LinkedStagePreview{tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),preview_id:id,index_oid:oid,total_rows:page.total_edits as u32,
            lines:page.lines.into_iter().map(Self::display_row).collect(),raw_only:true,execution_allowed:false};
        if reply.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}
        ctx.linked_stage_plan=Some(Arc::new(std::sync::Mutex::new(GuardPlan{id,tree:q.tree_id.clone(),key:q.path_key.clone(),identity,started,total:page.total_edits,eligible,masked,consumed:false})));
        Ok(reply)
    }
    pub async fn linked_stage_guard(&self,ctx:&Context,q:&LinkedStageGuardQuery,c:Cancel)->Result<LinkedStageGuardResult>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,c);Err(denied())}
        #[cfg(target_os="linux")] {
            let plan=ctx.linked_stage_plan.as_ref().ok_or_else(stale)?;
            {
                let mut p=plan.lock().map_err(|_|failed())?;
                if p.consumed||p.id!=q.preview_id||p.tree!=q.tree_id||p.key!=q.path_key||p.total!=q.total_rows as usize||
                    ctx.repo.tree_id!=q.tree_id||p.started.elapsed()>=TTL||linked_layout(ctx,&q.tree_id)?.0!=p.identity{return Err(stale());}
                // Exact matching request consumed even when blocked. No
                // retries, waiting tasks or old selection after re-open.
                p.consumed=true;
                if !q.explicitly_request_stage||q.selected.is_empty()||q.selected.len()>p.total{return Err(failure(ErrorCode::InvalidRequest,"未选中有效差异行；没有执行"));}
                let mut ids=BTreeSet::new();
                for e in &q.selected{let id=EditId{hunk:e.hunk,side:if e.added{Side::Add}else{Side::Remove},ordinal:e.ordinal};
                    if !ids.insert(id)||!p.eligible.contains(&id)||p.masked.contains(&id)&&!q.confirm_masked_rows{return Err(failure(ErrorCode::InvalidRequest,"所选差异行无效；没有执行"));}}
            }
            // Actual scoped lock metadata observation, never holder content,
            // process identity inference, lock acquisition or cleanup.
            let occupancy=self.write_occupancy(ctx,&crate::pb::WriteOccupancyQuery{tree_id:q.tree_id.clone()},c).await?;
            match occupancy.state(){crate::pb::WriteOccupancyState::Absent=>Err(denied()),_=>Err(busy())}
        }
    }
}
