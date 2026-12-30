//! GD227 narrow ordinary selected association readiness. This does not grant
//! config.lock writing authority or expose a save API. Exact candidate bytes
//! are independently interpreted only in a disposable private native view.
use super::*;
use crate::pb::{OrdinaryAssociationPrepare,OrdinaryAssociationRead,OrdinaryAssociationPlan,
    OrdinaryAssociationObservation,OrdinaryAssociationResultState as State,LocalConfigQuery};
use crate::worktree_capture::{LocalConfigObservation,Reader,Observation,Body};
use super::config_overview::{direct_context,records,review_remote_name,live_endpoint,live_challenge,ordinary_profile};

pub(super) struct AssociationReceipt {
    plan:OrdinaryAssociationPlan, config:LocalConfigObservation, reader:Reader,
    head:Observation, branch:Observation, tracking:Observation, target:crate::owned_remote::LiveTarget,
}
impl Context{pub fn discard_ordinary_association(&mut self){self.ordinary_association=None;}}
fn stale_association()->Failure{failure(ErrorCode::StaleContext,"本机配置或三方引用已变化；旧核验作废，未保存")}
fn scope(ctx:&Context,tree:&str)->Result<()>{
    direct_context(ctx,tree)?;
    if ctx.repo.bare||ctx.repo.shallow||ctx.head_ref_raw!="refs/heads/main"||!is_oid(&ctx.repo.head_oid,ctx.oid_len)||
        ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(unsupported());}
    super::fixed_graph::graph_layout(ctx)
}
fn value(o:&Observation)->Option<&[u8]>{match &o.body{Body::Regular{bytes,..}=>Some(bytes),Body::Missing=>None}}
fn tip(o:&Observation,len:usize)->Option<String>{let t=std::str::from_utf8(value(o)?).ok()?.strip_suffix('\n')?;if is_oid(t,len)&&!t.bytes().all(|b|b==b'0'){Some(t.into())}else{None}}
impl AssociationReceipt{
    fn check(&self,ctx:&Context,c:&Cancel)->Result<()>{
        scope(ctx,&self.plan.tree_id)?;self.config.recheck(c)?;
        self.reader.recheck(b"HEAD",&self.head,c)?;self.reader.recheck(b"refs/heads/main",&self.branch,c)?;
        self.reader.recheck(self.plan.tracking_ref.as_bytes(),&self.tracking,c)?;
        scope(ctx,&self.plan.tree_id)?;if *c.borrow(){return Err(canceled());}Ok(())
    }
}
impl Git{
    async fn association_native_tips(&self,ctx:&Context,p:&OrdinaryAssociationPlan,c:&Cancel)->Result<()>{
        let head=self.query(&ctx.cwd,&["rev-parse","--verify","HEAD^{commit}"],c).await?;
        let track=self.query(&ctx.cwd,&["rev-parse","--verify",&format!("{}^{{commit}}",p.tracking_ref)],c).await?;
        if head!=format!("{}\n",p.local_oid).as_bytes()||track!=format!("{}\n",p.tracking_oid).as_bytes(){return Err(stale_association());}
        Ok(())
    }
    pub async fn ordinary_association_prepare(&self,ctx:&mut Context,q:&OrdinaryAssociationPrepare,cancel:Cancel)->Result<OrdinaryAssociationPlan>{
        ctx.discard_ordinary_association();scope(ctx,&q.tree_id)?;
        if !review_remote_name(&q.remote_name){return Err(invalid());}
        let config=LocalConfigObservation::capture(Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir),&cancel)?;
        let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
        // Existing complete or partial/ambiguous association must never be
        // silently replaced. This readiness lane is for two absent keys only.
        let absent=!records(&raw)?.iter().any(|(k,_)|matches!(*k,b"branch.main.remote"|b"branch.main.merge"));
        let mut plan=OrdinaryAssociationPlan{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),local_branch:ctx.head_ref_raw.clone(),
            local_oid:ctx.repo.head_oid.clone(),tracking_ref:format!("refs/remotes/{}/main",q.remote_name),association_absent:absent,..Default::default()};
        config.recheck(&cancel)?;if !absent{return Ok(plan);}
        let url=live_endpoint(&raw,&q.remote_name)?;
        let target=crate::owned_remote::LiveTarget::prepare(self.exe.clone(),url,cancel.clone()).await?;
        ordinary_profile(&raw,&q.remote_name,target.workspace_id(),&ctx.repo.object_format)?;
        let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
        let head=reader.capture(b"HEAD",&cancel)?;let branch=reader.capture(b"refs/heads/main",&cancel)?;
        let tracking=reader.capture(plan.tracking_ref.as_bytes(),&cancel)?;
        if value(&head)!=Some(b"ref: refs/heads/main\n")||tip(&branch,ctx.oid_len).as_deref()!=Some(plan.local_oid.as_str()){return Err(stale_association());}
        let Some(tracking_oid)=tip(&tracking,ctx.oid_len)else{return Err(unsupported());};plan.tracking_oid=tracking_oid;
        plan.profile_verified=true;plan.receipt_id=live_challenge()?.to_vec();
        let receipt=AssociationReceipt{plan:plan.clone(),config,reader,head,branch,tracking,target};
        receipt.check(ctx,&cancel)?;Box::pin(self.association_native_tips(ctx,&plan,&cancel)).await?;receipt.check(ctx,&cancel)?;
        ctx.ordinary_association=Some(Arc::new(receipt));Ok(plan)
    }
    async fn association_candidate(&self,ctx:&Context,r:&AssociationReceipt,c:&Cancel)->Result<()>{
        let original=r.config.bytes()?;
        // Require a conventional terminated local config. Never truncate or
        // edit old keys. The candidate is an exact append with two fixed keys.
        if !original.ends_with(b"\n")||original.contains(&0){return Err(unsupported());}
        let mut candidate=original.to_vec();candidate.extend_from_slice(format!("[branch \"main\"]\n\tremote = {}\n\tmerge = refs/heads/main\n",r.plan.remote_name).as_bytes());
        let view=Box::pin(self.private_object_view(ctx,c)).await?;let path=view.path();
        let read=|name:&str|vec!["config".to_owned(),"--file".into(),name.into(),"--no-includes".into(),"--null".into(),"--list".into()];
        std::fs::write(path.join("original-config"),original).map_err(|_|failed())?;
        std::fs::write(path.join("candidate-config"),&candidate).map_err(|_|failed())?;
        let (code,old)=self.run_status(Some(path),&read("original-config"),c.clone()).await?;if code!=Some(0){return Err(unsupported());}
        let (code,new)=self.run_status(Some(path),&read("candidate-config"),c.clone()).await?;if code!=Some(0){return Err(unsupported());}
        let mut expected=records(&old)?;expected.push((b"branch.main.remote",r.plan.remote_name.as_bytes()));expected.push((b"branch.main.merge",b"refs/heads/main"));
        if records(&new)?!=expected{return Err(stale_association());}
        ordinary_profile(&new,&r.plan.remote_name,r.target.workspace_id(),&ctx.repo.object_format)?;
        // Private Git directories and refs; the alternate is used read-only.
        // Candidate config is written ONLY inside the disposable view.
        std::fs::write(path.join("config"),&candidate).map_err(|_|failed())?;
        std::fs::write(path.join("HEAD"),b"ref: refs/heads/main\n").map_err(|_|failed())?;
        std::fs::create_dir_all(path.join("refs/heads")).map_err(|_|failed())?;
        std::fs::create_dir_all(path.join(format!("refs/remotes/{}",r.plan.remote_name))).map_err(|_|failed())?;
        std::fs::write(path.join("refs/heads/main"),format!("{}\n",r.plan.local_oid)).map_err(|_|failed())?;
        std::fs::write(path.join(&r.plan.tracking_ref),format!("{}\n",r.plan.tracking_oid)).map_err(|_|failed())?;
        for (args,expected) in [
            (vec!["rev-parse","--symbolic-full-name","@{u}"],r.plan.tracking_ref.as_str()),
            (vec!["rev-parse","--verify","@{u}^{commit}"],r.plan.tracking_oid.as_str()),
        ]{
            let args=args.into_iter().map(str::to_owned).collect::<Vec<_>>();let mut cmd=self.command(Some(path),&args);cmd.env("GIT_DIR",path);
            let(code,out)=self.run_child(cmd,None,c.clone(),Duration::from_secs(15),true,None,4096).await?;
            if code!=Some(0)||out!=format!("{expected}\n").as_bytes(){return Err(stale_association());}
        }Ok(())
    }
    pub async fn ordinary_association_read(&self,ctx:&mut Context,q:&OrdinaryAssociationRead,cancel:Cancel)->Result<OrdinaryAssociationObservation>{
        let receipt=ctx.ordinary_association.take().ok_or_else(stale_association)?;let p=&receipt.plan;
        if !q.explicitly_read_local_remote||q.tree_id!=p.tree_id||q.remote_name!=p.remote_name||q.receipt_id.len()!=32||q.receipt_id!=p.receipt_id{return Err(stale_association());}
        receipt.check(ctx,&cancel)?;Box::pin(self.association_native_tips(ctx,p,&cancel)).await?;receipt.check(ctx,&cancel)?;
        let live=receipt.target.read(self.exe.clone(),cancel.clone()).await;
        if *cancel.borrow(){return Err(canceled());}
        let (verified,actual)=match live{Ok((fmt,tip)) if fmt==ctx.repo.object_format=>(true,tip),Ok(_)=>return Err(stale_association()),Err(_)=>(false,None)};
        receipt.check(ctx,&cancel)?;
        let state=if !verified{State::RemoteUnknown}else if actual.is_none(){State::RemoteAbsent}else if actual.as_deref()!=Some(p.local_oid.as_str())||p.local_oid!=p.tracking_oid{State::Diverged}else{State::Match};
        let candidate_verified=if state==State::Match{Box::pin(self.association_candidate(ctx,&receipt,&cancel)).await?;true}else{false};
        if verified&&receipt.target.read(self.exe.clone(),cancel.clone()).await?!=(ctx.repo.object_format.clone(),actual.clone()){return Err(stale_association());}
        receipt.check(ctx,&cancel)?;Box::pin(self.association_native_tips(ctx,p,&cancel)).await?;receipt.check(ctx,&cancel)?;
        Ok(OrdinaryAssociationObservation{tree_id:p.tree_id.clone(),remote_name:p.remote_name.clone(),local_branch:p.local_branch.clone(),
            local_oid:p.local_oid.clone(),tracking_ref:p.tracking_ref.clone(),tracking_oid:p.tracking_oid.clone(),actual_remote_oid:actual.unwrap_or_default(),receipt_id:p.receipt_id.clone(),
            state:state as i32,native_candidate_verified:candidate_verified,exact_old_config_unchanged:true,native_remote_verified:verified,
            setting_available:false,source_write_performed:false,network_used:false,receipt_consumed:true})
    }
}
