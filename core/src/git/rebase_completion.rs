//! GD209 read-only terminal observation of an externally completed ordinary
//! merge-backend rebase. No source Git process, operation, lock, replay or
//! artificial mapping. One opaque in-core receipt follows the physical tree.
use super::*;
use crate::pb::{RebaseCompletionCaptureQuery,RebaseCompletionReceipt,RebaseCompletionReviewQuery,RebaseCompletionReview,RebaseCompletionPairFiles,PatchRangeQuery};
use crate::worktree_capture::{Reader,Observation,ObservationSeal,Body};
use std::collections::BTreeSet;
use std::io::Read;
mod abort;
mod staged_continue;
type Id=[(u64,u64);3];
fn stale()->Failure{failure(ErrorCode::StaleContext,"变基现场、引用或回执已变化；不能证明完成")}
fn refuse()->Failure{failure(ErrorCode::Unsupported,"仅支持同一普通工作树的实际 merge 变基完成回读；不会执行变基")}
fn identity(ctx:&Context,tree:&str)->Result<Id>{super::config_overview::direct_context(ctx,tree)?;if ctx.repo.bare||ctx.repo.shallow{return Err(refuse());}let id=ctx.opened_identity.ok_or_else(stale)?;if id[1]!=id[2]||preview_context_identity(ctx)?!=id{return Err(stale());}Ok(id)}
fn plain_dir(p:&Path)->Result<bool>{match std::fs::symlink_metadata(p){Ok(m) if m.is_dir()&&!m.file_type().is_symlink()=>Ok(true),Ok(_)=>Err(refuse()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(_)=>Err(stale())}}
fn bytes(o:&Observation)->Result<&[u8]>{match &o.body{Body::Regular{bytes,..}=>Ok(bytes),_=>Err(stale())}}
fn field(r:&Reader,p:&str,c:&Cancel)->Result<Observation>{r.capture(p.as_bytes(),c)}
fn text(o:&Observation)->Result<String>{line(bytes(o)?)}
fn oid(o:&Observation,n:usize)->Result<String>{let s=text(o)?;if !is_oid(&s,n)||s.bytes().all(|b|b==b'0'){return Err(refuse());}Ok(s)}
fn leaf(s:&str)->bool{s.strip_prefix("refs/heads/").is_some_and(|v|!v.is_empty()&&v.len()<=80&&!v.starts_with(['.','-'])&&!v.ends_with('.')&&!v.contains("..")&&!v.to_ascii_lowercase().ends_with(".lock")&&v.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)))}
fn marker(ctx:&Context,c:&Cancel)->Result<Markers>{
    let d=Path::new(&ctx.repo.git_dir);let r=Reader::fixed_metadata_root(d)?;
    let active=plain_dir(&d.join("rebase-merge"))?;if plain_dir(&d.join("rebase-apply"))?{return Err(refuse());}
    let fixed=["rebase-merge/head-name","rebase-merge/orig-head","rebase-merge/onto","rebase-merge/stopped-sha","rebase-merge/msgnum","rebase-merge/end","ORIG_HEAD","REBASE_HEAD","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD"];
    let rows=fixed.iter().map(|p|field(&r,p,c)).collect::<Result<Vec<_>>>()?;
    if rows[8..].iter().any(|v|!matches!(v.body,Body::Missing)){return Err(refuse());}
    if !active&&rows[..6].iter().any(|v|!matches!(v.body,Body::Missing)){return Err(stale());}
    if plain_dir(&d.join("sequencer"))?{return Err(refuse());}
    Ok(Markers{active,rows})
}
#[derive(Clone,PartialEq,Eq)]
struct Markers{active:bool,rows:Vec<Observation>}
#[derive(PartialEq,Eq)]
struct Snapshot{refs:super::ref_diagnostics::Snapshot,markers:Markers,config:ObservationSeal,head_log:Observation,branch_log:Observation,index:[u8;32]}
fn sample(ctx:&Context,tree:&str,branch:&str,c:&Cancel)->Result<Snapshot>{
    identity(ctx,tree)?;if !leaf(branch){return Err(refuse());}Git::staged_lock_free(ctx)?;
    let(gd,_)=super::commit_note::paths(ctx,tree)?;let refs=super::ref_diagnostics::capture(&gd,c)?;
    if refs.keys().any(|n|n.starts_with("refs/replace/")){return Err(refuse());}
    let r=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
    let config=field(&r,"config",c)?;bytes(&config)?;let config=config.seal();
    let head_log=field(&r,"logs/HEAD",c)?;let branch_log=field(&r,&format!("logs/{branch}"),c)?;
    // No raw reflog identities/subjects are ever exposed.
    bytes(&head_log)?;bytes(&branch_log)?;
    let index=staged_index::capture(Path::new(&ctx.repo.git_dir),None,c)?.ok_or_else(refuse)?;
    let markers=marker(ctx,c)?;Git::staged_lock_free(ctx)?;identity(ctx,tree)?;
    Ok(Snapshot{refs,markers,config,head_log,branch_log,index})
}
fn stable(ctx:&Context,tree:&str,branch:&str,c:&Cancel)->Result<Snapshot>{let a=sample(ctx,tree,branch,c)?;if sample(ctx,tree,branch,c)?!=a{return Err(stale());}Ok(a)}
fn ref_oid(s:&Snapshot,branch:&str,n:usize)->Result<String>{
    let raw=s.refs.get(branch).ok_or_else(refuse)?;let v=line(raw)?;if !is_oid(&v,n)||v.bytes().all(|b|b==b'0'){return Err(refuse());}Ok(v)
}
fn detached(s:&Snapshot,n:usize)->Result<String>{ref_oid(s,"HEAD",n)}
fn attached(s:&Snapshot,branch:&str,n:usize)->Result<String>{if s.refs.get("HEAD").map(Vec::as_slice)!=Some(format!("ref: {branch}\n").as_bytes()){return Err(stale());}ref_oid(s,branch,n)}
fn equal_other_refs(a:&super::ref_diagnostics::Snapshot,b:&Snapshot,branch:&str)->bool{
    let mut l=a.clone();let mut r=b.refs.clone();
    for k in ["HEAD",branch]{l.remove(k);r.remove(k);}l==r
}
struct LogPrefix{len:usize,digest:[u8;32]}
fn log_prefix(raw:&[u8])->Result<LogPrefix>{if raw.is_empty()||!raw.ends_with(b"\n"){return Err(stale());}Ok(LogPrefix{len:raw.len(),digest:Sha256::digest(raw).into()})}
fn log_rows<'a>(old:&LogPrefix,new:&'a[u8])->Result<Vec<(&'a str,&'a str,&'a [u8])>>{
    let prefix=new.get(..old.len).ok_or_else(stale)?;if Sha256::digest(prefix).as_slice()!=old.digest{return Err(stale());}
    let suffix=&new[old.len..];if suffix.is_empty()||!suffix.ends_with(b"\n"){return Err(stale());}
    let mut out=Vec::new();for raw in suffix[..suffix.len()-1].split(|b|*b==b'\n'){
        let tab=raw.iter().position(|b|*b==b'\t').ok_or_else(stale)?;let info=std::str::from_utf8(&raw[..tab]).map_err(|_|stale())?;let mut p=info.split_ascii_whitespace();let a=p.next().ok_or_else(stale)?;let b=p.next().ok_or_else(stale)?;
        out.push((a,b,&raw[tab+1..]));if out.len()>128{return Err(refuse());}
    }Ok(out)
}
fn finish_logs(p:&Receipt,after:&Snapshot,new:&str,n:usize)->Result<()>{
    let rows=log_rows(&p.branch_log,bytes(&after.branch_log)?)?;
    let expected=format!("rebase (finish): {} onto {}",p.report.branch,p.report.onto_oid);
    if rows.as_slice()!=[(p.report.original_oid.as_str(),new,expected.as_bytes())]{return Err(stale());}
    let head=log_rows(&p.head_log,bytes(&after.head_log)?)?;
    let end=format!("rebase (finish): returning to {}",p.report.branch);
    let mut last=p.report.observed_detached_oid.as_str();
    for (i,(a,b,msg)) in head.iter().enumerate(){if *a!=last||!is_oid(a,n)||!is_oid(b,n){return Err(stale());}
        if i+1==head.len(){if *a!=new||*b!=new||*msg!=end.as_bytes(){return Err(stale());}}
        else if ![b"rebase (continue): ".as_slice(),b"rebase (pick): ",b"rebase (squash): ",b"rebase (fixup): ",b"rebase (skip): "].iter().any(|p|msg.starts_with(p)){return Err(stale());}
        last=b;
    }if last!=new{return Err(stale());}Ok(())
}
pub(super) struct Receipt{report:RebaseCompletionReceipt,id:Id,refs:super::ref_diagnostics::Snapshot,config:ObservationSeal,head_log:LogPrefix,branch_log:LogPrefix,stopped:String,pre_index:[u8;32],pre_markers:Markers,abort:Option<abort::AbortPreimage>}
async fn ancestor(g:&Git,dir:&Path,base:&str,tip:&str,c:&Cancel)->Result<()>{
    let (code,raw)=g.run_status(Some(dir),&["merge-base","--is-ancestor",base,tip].map(str::to_owned),c.clone()).await?;if code!=Some(0)||!raw.is_empty(){return Err(stale());}Ok(())
}
async fn exact_commit(g:&Git,dir:&Path,oid:&str,c:&Cancel)->Result<()> {
    if g.query(dir,&["cat-file","-t",oid],c).await?!=b"commit\n"{return Err(stale());}
    let raw=g.query(dir,&["cat-file","commit",oid],c).await?;let(code,out)=g.run_input(Some(dir),&["hash-object","-t","commit","--stdin"].map(str::to_owned),Some(raw),c.clone()).await?;
    if code!=Some(0)||line(&out)?!=oid{return Err(stale());}Ok(())
}
async fn index_check(g:&Git,ctx:&Context,view:&Path,expected:[u8;32],tip:&str,c:&Cancel,terminal:bool)->Result<()> {
    let dst=view.join("index");if staged_index::capture(Path::new(&ctx.repo.git_dir),Some(&dst),c)?!=Some(expected){return Err(stale());}
    let raw=g.query(view,&["ls-files","--unmerged","-z"],c).await?;
    if terminal{
        if !raw.is_empty(){return Err(stale());}let(code,out)=g.run_status(Some(view),&["diff-index","--cached","--quiet",tip,"--"].map(str::to_owned),c.clone()).await?;
        if code!=Some(0)||!out.is_empty(){return Err(stale());}
    }else{super::recovery_live::conflicts(&raw,ctx.oid_len)?;}
    if Sha256::digest(std::fs::read(dst).map_err(|_|stale())?).as_slice()!=expected{return Err(stale());}Ok(())
}
async fn affected(g:&Git,view:&Path,oid:&str,c:&Cancel)->Result<Vec<String>>{
    let raw=g.query(view,&["diff-tree","-r","--no-commit-id","--name-only","--no-renames","-z",oid,"--"],c).await?;
    let mut result=Vec::new();let mut seen=BTreeSet::new();
    for p in raw.split(|b|*b==0).filter(|p|!p.is_empty()){if p.len()>4096||!seen.insert(p.to_vec())||result.len()>=80{return Err(limited());}result.push(path_display(p));}Ok(result)
}
impl Git{
    pub async fn rebase_completion_capture(&self,ctx:&Context,q:RebaseCompletionCaptureQuery,c:Cancel)->Result<RebaseCompletionReceipt>{
        Box::pin(self.capture_rebase(ctx,q,false,c)).await
    }
    async fn capture_rebase(&self,ctx:&Context,q:RebaseCompletionCaptureQuery,abort_risk:bool,c:Cancel)->Result<RebaseCompletionReceipt>{
        // A new capture is a new observation boundary, not a reusable action.
        *self.rebase_completion.lock().map_err(|_|failed())?=None;
        let id=identity(ctx,&q.tree_id)?;let m=marker(ctx,&c)?;if !m.active{return Err(refuse());}
        let branch=text(&m.rows[0])?;if !leaf(&branch){return Err(refuse());}
        let old=oid(&m.rows[1],ctx.oid_len)?;let onto=oid(&m.rows[2],ctx.oid_len)?;let stopped=oid(&m.rows[3],ctx.oid_len)?;if oid(&m.rows[7],ctx.oid_len)?!=stopped{return Err(stale());}
        let progress=text(&m.rows[4])?.parse::<u32>().map_err(|_|refuse())?;let end=text(&m.rows[5])?.parse::<u32>().map_err(|_|refuse())?;if progress==0||progress>end||end>100{return Err(refuse());}
        let pre=stable(ctx,&q.tree_id,&branch,&c)?;if pre.markers!=m||ref_oid(&pre,&branch,ctx.oid_len)?!=old||oid(&m.rows[6],ctx.oid_len)?!=old{return Err(stale());}
        let observed=detached(&pre,ctx.oid_len)?;if observed!=ctx.repo.head_oid||!ctx.head_ref_raw.is_empty(){return Err(stale());}
        let files=super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;let view=self.maintenance_copy(ctx,&q.tree_id,&files,&c).await?;
        for oid in [&old,&onto,&stopped,&observed]{exact_commit(self,view.path(),oid,&c).await?;}
        ancestor(self,view.path(),&stopped,&old,&c).await?;ancestor(self,view.path(),&onto,&observed,&c).await?;
        let base=line(&self.query(view.path(),&["merge-base","--all",&old,&onto],&c).await?)?;
        if !is_oid(&base,ctx.oid_len)||base==old||base==onto{return Err(refuse());}exact_commit(self,view.path(),&base,&c).await?;
        index_check(self,ctx,view.path(),pre.index,&observed,&c,false).await?;
        let abort=if abort_risk{Some(Box::pin(abort::capture(self,ctx,view.path(),&old,&c)).await?)}else{None};
        if stable(ctx,&q.tree_id,&branch,&c)?!=pre||super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=files||*c.borrow(){return Err(stale());}
        if let Some(a)=&abort{abort::recheck_pre(ctx,a,&c)?;}
        let mut token=[0u8;32];#[cfg(unix)]{std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut token)).map_err(|_|failed())?;}#[cfg(not(unix))]{return Err(refuse());}
        let report=RebaseCompletionReceipt{query:Some(q),receipt_id:token.to_vec(),branch,original_oid:old,onto_oid:onto,old_base_oid:base,observed_detached_oid:observed,active_merge_backend:true,private_graph_verified:true,write_allowed:false};
        *self.rebase_completion.lock().map_err(|_|failed())?=Some(Arc::new(Receipt{report:report.clone(),id,refs:pre.refs,config:pre.config,head_log:log_prefix(bytes(&pre.head_log)?)?,branch_log:log_prefix(bytes(&pre.branch_log)?)?,stopped,pre_index:pre.index,pre_markers:pre.markers,abort}));Ok(report)
    }
    pub async fn rebase_completion_review(&self,ctx:&Context,q:RebaseCompletionReviewQuery,c:Cancel)->Result<RebaseCompletionReview>{
        let p=self.rebase_completion.lock().map_err(|_|failed())?.clone().ok_or_else(stale)?;
        if q.receipt_id!=p.report.receipt_id||p.report.query.as_ref().map(|v|v.tree_id.as_str())!=Some(q.tree_id.as_str())||identity(ctx,&q.tree_id)?!=p.id{return Err(stale());}
        let mut out=RebaseCompletionReview{query:Some(q.clone()),status:"not_completed".into(),branch:p.report.branch.clone(),original_oid:p.report.original_oid.clone(),onto_oid:p.report.onto_oid.clone(),old_base_oid:p.report.old_base_oid.clone(),write_allowed:false,..Default::default()};
        let after=stable(ctx,&q.tree_id,&p.report.branch,&c)?;
        if after.markers.active{return Ok(out);} // active does not establish completion
        let new=attached(&after,&p.report.branch,ctx.oid_len)?;
        if new==p.report.original_oid{return Ok(out);} // abort/reset cannot be a completed rebase
        // Native Git 2.47/2.56 may retain REBASE_HEAD after successful
        // external continue with optional locks disabled. This is not an
        // active sequence when the rebase directory is gone and exact finish
        // transitions prove reattachment. Accept ONLY the captured stopped
        // OID or true absence; never remove this metadata or guess its value.
        let retained=!matches!(after.markers.rows[7].body,Body::Missing);
        if retained&&oid(&after.markers.rows[7],ctx.oid_len)?!=p.stopped{return Err(stale());}
        if oid(&after.markers.rows[6],ctx.oid_len)?!=p.report.original_oid||!equal_other_refs(&p.refs,&after,&p.report.branch)||after.config!=p.config{return Err(stale());}
        finish_logs(&p,&after,&new,ctx.oid_len)?;
        let files=super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;let view=self.maintenance_copy(ctx,&q.tree_id,&files,&c).await?;
        exact_commit(self,view.path(),&new,&c).await?;exact_commit(self,view.path(),&p.report.onto_oid,&c).await?;ancestor(self,view.path(),&p.report.onto_oid,&new,&c).await?;
        index_check(self,ctx,view.path(),after.index,&new,&c,true).await?;
        out.new_oid=new.clone();out.status="completed_observed".into();out.terminal_verified=true;out.other_refs_unchanged=true;out.index_matches_new_tip=true;out.retained_stopped_oid_marker=retained;
        let range=PatchRangeQuery{tree_id:q.tree_id.clone(),left_base:p.report.old_base_oid.clone(),left_tip:p.report.original_oid.clone(),right_base:p.report.onto_oid.clone(),right_tip:new};
        // Missing old objects or unsupported comparison cannot erase the
        // independently established new tip; never generate a fake mapping.
        match Box::pin(self.range_diff_private(ctx,view.path(),&range,&c)).await{
            Ok(comparison)=>{let mut selected=Vec::new();for pair in &comparison.pairs{if pair.relation=="!"{
                let old=affected(self,view.path(),&pair.left_oid,&c).await;let new=affected(self,view.path(),&pair.right_oid,&c).await;
                if let (Ok(old_paths),Ok(new_paths))=(old,new){selected.push(RebaseCompletionPairFiles{old_oid:pair.left_oid.clone(),new_oid:pair.right_oid.clone(),old_paths,new_paths});}else{selected.clear();break;}
            }}if selected.len()==comparison.pairs.iter().filter(|p|p.relation=="!").count(){out.files=selected;out.comparison=Some(comparison);out.comparison_available=true;}},
            Err(_)=>{}
        }
        if !out.comparison_available{out.comparison_reason="old_range_unavailable_or_unverified".into();}
        if *c.borrow(){return Err(canceled());}
        if stable(ctx,&q.tree_id,&p.report.branch,&c)?!=after||super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=files||self.rebase_completion.lock().map_err(|_|failed())?.as_ref().map(|v|v.report.receipt_id.as_slice())!=Some(q.receipt_id.as_slice()){return Err(stale());}
        Ok(out)
    }
}
