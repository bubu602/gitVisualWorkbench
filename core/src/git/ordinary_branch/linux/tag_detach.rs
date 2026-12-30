//! GD038 actual ordinary same-commit lightweight tag detach: sole HEAD bytes
//! may change. Existing current-main GDA plus separate exact immutable
//! tag-ref sidecar restore both references independently, without widening GDA.
use super::*;
use crate::pb::{OrdinaryTagDetachPrepare,OrdinaryTagDetachPlan,OrdinaryTagDetachConfirm,OrdinaryTagDetachResult};
use std::io::Cursor;

fn valid(ctx:&Context,tree:&str,tag:&str,oid:&str)->Result<()>{
    if tree!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"||oid!=ctx.repo.head_oid||!is_oid(oid,ctx.oid_len)||!valid_name(tag)||
       ctx.repo.branches_truncated||ctx.repo.branches.len()!=1||ctx.repo.branches[0].name!="refs/heads/main"||ctx.repo.branches[0].oid!=oid{return Err(invalid());}Ok(())
}
fn input(q:&OrdinaryTagDetachPrepare)->OrdinaryBranchPrepare{OrdinaryBranchPrepare{tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),backup_path:q.backup_path.clone(),manifest_digest:q.manifest_digest.clone(),archive_sha256:q.archive_sha256.clone(),vault_path:q.vault_path.clone(),explicit_backup_and_vault:q.explicit_backup_and_vault,..Default::default()}}
fn tag_path(tag:&str)->String{format!(".git/refs/tags/{tag}")}
fn tag_bytes(oid:&str)->Vec<u8>{format!("{oid}\n").into_bytes()}
fn sidecar(q:&OrdinaryTagDetachPrepare)->Vec<u8>{format!("GDTAG-DETACH-V1\nrefs/tags/{}\n{}\n",q.tag_name,q.target_oid).into_bytes()}
fn match_source(ctx:&Context,i:&Image,m:&Manifest,q:&OrdinaryTagDetachPrepare)->Result<()>{
    let mut only_main=i.clone();
    let tag=only_main.remove(&tag_path(&q.tag_name)).ok_or_else(denied)?;
    let raw=tag_bytes(&q.target_oid);
    if tag.dir||tag.size!=raw.len() as u64||tag.digest!=key(&raw)||i.iter().any(|(p,r)|!r.dir&&p.to_ascii_lowercase().starts_with(".git/logs/"))||
       i.keys().any(|p|p.to_ascii_lowercase().starts_with(".git/refs/tags/")&&p!=&tag_path(&q.tag_name)){return Err(failure(ErrorCode::Unsupported,"仅允许无日志的唯一直接轻量标签，完整对象与当前 main 相同；不检出不同对象"));}
    source_matches_op(ctx,&only_main,m,None,None,false)
}
async fn restore_tag(g:&Git,ctx:&Context,archive:&mut Archive<fs::File>,side:&[u8],q:&OrdinaryTagDetachPrepare,probe:bool,c:&Cancel)->Result<()> {
    if side!=sidecar(q).as_slice(){return Err(stale());}
    let t=private_temp(ctx)?;let dir=t.path().join("main-and-tag-restore");
    if !Box::pin(g.restore_rehearsal(&dir,archive,c)).await?{return Err(denied());}
    let reference=format!("refs/tags/{}",q.tag_name);let main=&q.target_oid;
    if g.query(&dir,&["cat-file","-t",main],c).await?!=b"commit\n"{return Err(stale());}
    g.query(&dir,&["-c","core.hooksPath=/dev/null","-c","core.logAllRefUpdates=false","update-ref","--no-deref",&reference,main,""],c).await?;
    let refs=format!("refs/heads/main {main}\n{reference} {main}\n");
    if g.query(&dir,&["for-each-ref","--sort=refname","--format=%(refname) %(objectname)"],c).await?!=refs.as_bytes()||
        g.query(&dir,&["rev-parse","--verify",&format!("{reference}^{{commit}}")],c).await?!=tag_bytes(main)||
        fs::read(dir.join(tag_path(&q.tag_name))).map_err(|_|stale())?!=tag_bytes(main)||
        fs::read(dir.join(".git/HEAD")).map_err(|_|stale())?!=b"ref: refs/heads/main\n"{return Err(stale());}
    if probe{
        let cmd=format!("start\noption no-deref\nverify {reference} {main}\noption no-deref\nupdate HEAD {main} {main}\nprepare\nabort\n");
        let(code,out)=g.run_input(Some(&dir),&["-c".into(),"core.logAllRefUpdates=false".into(),"-c".into(),"core.hooksPath=/dev/null".into(),"update-ref".into(),"--stdin".into()],Some(cmd.into_bytes()),c.clone()).await?;
        if code!=Some(0)||out!=b"start: ok\nprepare: ok\nabort: ok\n"||
            fs::read(dir.join(".git/HEAD")).map_err(|_|stale())?!=b"ref: refs/heads/main\n"||
            fs::read(dir.join(".git/refs/heads/main")).map_err(|_|stale())?!=tag_bytes(main)||
            fs::read(dir.join(tag_path(&q.tag_name))).map_err(|_|stale())?!=tag_bytes(main){return Err(denied());}
    }Ok(())
}
pub(in crate::git) struct TagDetachPlan{
    pub(in crate::git) report:OrdinaryTagDetachPlan,query:OrdinaryTagDetachPrepare,generation:u64,image:Image,
    registration:Key,backup:RecordSpec,tag_backup:RecordSpec,receipt:RecordSpec,record:Vec<u8>,plan:Key
}
fn verify_stored(p:&TagDetachPlan,store:&Store,c:&Cancel)->Result<()>{
    if read(store,p.receipt,c)?!=p.record||read(store,p.tag_backup,c)?!=sidecar(&p.query)||read(store,p.backup,c)?.len() as u64!=p.backup.len{return Err(stale());}Ok(())
}
pub(in crate::git) async fn prepare(g:&Git,ctx:&Context,q:OrdinaryTagDetachPrepare,generation:u64,c:Cancel)->Result<TagDetachPlan>{
    valid(ctx,&q.tree_id,&q.tag_name,&q.target_oid)?;
    if generation==0||!q.explicitly_same_commit_detach||!q.explicit_backup_and_vault||!is_oid(&q.manifest_digest,64)||!is_oid(&q.archive_sha256,64){return Err(invalid());}
    preflight(ctx,&c)?;let no=BTreeSet::new();let before=stable_image(ctx,&no,&c)?;
    let s=input(&q);let v=vault(&s,ctx,true)?;let bytes=selected_bytes(&s,&c)?;
    let a=Archive::open(Cursor::new(&bytes),||*c.borrow()).map_err(|_|denied())?;match_source(ctx,&before,a.manifest(),&q)?;drop(a);
    let (_private,native)=private_git(g,ctx)?;
    let side=sidecar(&q);let store=Store::create(&v,&[&ctx.cwd]).map_err(|_|denied())?;
    let mut challenge=[0u8;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
    let mut record=b"ordinary-current-lightweight-tag-detach-v1\0".to_vec();record.extend(q.encode_to_vec());record.extend(challenge);record.extend(digest_image(&before).0);record.extend(key(&bytes).0);record.extend(key(&side).0);
    let plan=key(&record);let backup=spec(Kind::Backup,plan,&bytes);let tag_backup=spec(Kind::Backup,key(&[plan.0.as_slice(),b"exact-tag-ref"].concat()),&side);
    store.publish(backup,bytes.as_slice(),||*c.borrow()).map_err(|_|failed())?;store.publish(tag_backup,side.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let mut archive=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|failed())?,||*c.borrow()).map_err(|_|denied())?;
    match_source(ctx,&before,archive.manifest(),&q)?;Box::pin(verify_actual_objects(&native,ctx,&before,archive.manifest(),&c)).await?;
    let retained=read(&store,tag_backup,&c)?;
    Box::pin(restore_tag(&native,ctx,&mut archive,&retained,&q,true,&c)).await?;attest(&native)?;
    preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=before||key(&selected_bytes(&s,&c)?)!=backup.digest{return Err(stale());}
    let receipt=spec(Kind::Receipt,plan,&record);store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let _ledger=Ledger::create_private(&v.join("tasks.sqlite")).map_err(|_|failed())?;
    let report=OrdinaryTagDetachPlan{query:Some(q.clone()),plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),tag_backup_digest:tag_backup.digest.0.to_vec(),independent_main_tag_restore:true,source_match_verified:true,native_prepare_abort_verified:true};
    let p=TagDetachPlan{report,query:q,generation,image:before,registration:store.registration(),backup,tag_backup,receipt,record,plan};verify_stored(&p,&store,&c)?;Ok(p)
}
fn exact_after(p:&TagDetachPlan,actual:&Image)->bool{
    let mut expected=p.image.clone();let mut after=actual.clone();
    match(expected.remove(".git/HEAD"),after.remove(".git/HEAD")){
        (Some(a),Some(b))=>!a.dir&&!b.dir&&a.digest==key(b"ref: refs/heads/main\n")&&b.digest==key(&tag_bytes(&p.query.target_oid))&&expected==after,_=>false
    }
}
pub(in crate::git) async fn confirm(g:&Git,ctx:&Context,p:&TagDetachPlan,q:OrdinaryTagDetachConfirm,generation:u64,c:Cancel)->Result<OrdinaryTagDetachResult>{
    if !q.explicitly_confirmed||!q.explicitly_same_commit_detach||q.tree_id!=p.query.tree_id||q.tag_name!=p.query.tag_name||q.target_oid!=p.query.target_oid||
       q.plan_id!=p.plan.0||q.receipt_digest!=p.report.receipt_digest||q.challenge!=p.report.challenge||q.tag_backup_digest!=p.report.tag_backup_digest||p.generation.checked_add(1)!=Some(generation){return Err(invalid());}
    let no=BTreeSet::new();preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=p.image{return Err(stale());}
    let s=input(&p.query);let v=vault(&s,ctx,false)?;let store=Store::open(&v,&[&ctx.cwd],p.registration).map_err(|_|stale())?;verify_stored(p,&store,&c)?;
    if key(&selected_bytes(&s,&c)?)!=p.backup.digest{return Err(stale());}
    let (_private,native)=private_git(g,ctx)?;
    let mut ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|stale())?;let repository=key(ctx.repo.tree_id.as_bytes());
    let sub=ledger.submit(&Confirmation{plan:p.plan,dedup:p.plan,fingerprint:digest_image(&p.image),repository,intent:Intent::Checkout,resources:vec![repository]}).map_err(|_|stale())?;
    let running=ledger.claim(sub.ticket.ok_or_else(stale)?).map_err(|_|stale())?;
    let publication=async{
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&no,&c).ok().as_ref()!=Some(&p.image){return Publication::Unknown;}
        let Ok(lease)=IndexLease::acquire(&ctx.cwd)else{return Publication::Unknown;};let mut locks=BTreeSet::from([".git/index.lock".to_owned()]);
        if stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image){return Publication::Unknown;}
        let Ok(prepared)=PreparedNavigation::detach_current_tag(&ctx.cwd,&native.exe,&p.query.target_oid,&p.query.tag_name,&lease).await else{return Publication::Unknown;};
        locks.extend([".git/HEAD.lock".to_owned(),format!("{}.lock",tag_path(&p.query.tag_name))]);
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image){prepared.abort().await;return Publication::Unknown;}
        prepared.commit().await
    }.await;
    let mut verified=None;
    if matches!(publication,Publication::Published)&&attest(&native).is_ok(){
        let (_never_tx,never)=watch::channel(false);
        if let Ok(after)=stable_image(ctx,&no,&never){if exact_after(p,&after)&&verify_stored(p,&store,&never).is_ok(){
            let archive=store.read(p.backup,||false).ok().and_then(|f|Archive::open(f,||false).ok());let side=read(&store,p.tag_backup,&never).ok();
            if let (Some(mut archive),Some(side))=(archive,side){
                let restored=Box::pin(restore_tag(&native,ctx,&mut archive,&side,&p.query,false,&never)).await.is_ok();
                if restored&&attest(&native).is_ok()&&stable_image(ctx,&no,&never).ok().as_ref()==Some(&after)&&verify_stored(p,&store,&never).is_ok(){
                    let mut evidence=p.plan.0.to_vec();evidence.extend(digest_image(&after).0);evidence.extend(p.backup.digest.0);evidence.extend(p.tag_backup.digest.0);
                    let id=key(&evidence);let r=spec(Kind::Receipt,id,&evidence);if store.publish(r,evidence.as_slice(),||false).is_ok()&&read(&store,r,&never).ok().as_deref()==Some(evidence.as_slice()){verified=Some(id);}
                }
            }
        }}
    }
    // Publication may already have occurred. Losing the terminal ledger
    // acknowledgement must never turn this into a known failure or a retry.
    let task_id=running.task_id();let expected_completed=verified.is_some();
    let terminal=ledger.record_outcome(running,verified.map(Outcome::Completed).unwrap_or(Outcome::Unknown));
    Ok(typed_terminal(q,task_id,expected_completed,terminal))
}
fn typed_terminal(q:OrdinaryTagDetachConfirm,task_id:i64,expected_completed:bool,terminal:std::result::Result<crate::task_ledger::Task,crate::task_ledger::Error>)->OrdinaryTagDetachResult{
    let expected=if expected_completed{State::Completed}else{State::Unknown};
    let outcome_recorded=terminal.is_ok_and(|task|task.id==task_id&&task.state==expected);
    let done=outcome_recorded&&expected_completed;
    OrdinaryTagDetachResult{verified_detached_oid:if done{q.target_oid.clone()}else{String::new()},query:Some(q),task_id,state:if done{"completed"}else{"unknown"}.into(),confirmed_detached:done,main_tag_index_worktree_objects_unchanged:done,post_detach_independent_restore:done,outcome_recorded}
}
#[cfg(test)]
mod terminal_tests{
    use super::*;
    #[test]
    fn outcome_storage_loss_is_typed_unknown_without_false_persistence(){
        let q=OrdinaryTagDetachConfirm{target_oid:"a".repeat(40),..Default::default()};
        let lost=typed_terminal(q.clone(),7,true,Err(crate::task_ledger::Error::Storage(5)));
        assert_eq!(lost.task_id,7);assert_eq!(lost.state,"unknown");assert!(!lost.outcome_recorded&&!lost.confirmed_detached&&!lost.main_tag_index_worktree_objects_unchanged&&!lost.post_detach_independent_restore);assert!(lost.verified_detached_oid.is_empty());assert_eq!(lost.query,Some(q.clone()));
        let unknown=typed_terminal(q.clone(),7,false,Ok(crate::task_ledger::Task{id:7,state:State::Unknown,sequence:3}));
        assert!(unknown.outcome_recorded&&!unknown.confirmed_detached);assert_eq!(unknown.state,"unknown");
        let completed=typed_terminal(q.clone(),7,true,Ok(crate::task_ledger::Task{id:7,state:State::Completed,sequence:3}));
        assert!(completed.outcome_recorded&&completed.confirmed_detached);assert_eq!(completed.verified_detached_oid,q.target_oid);assert_eq!(completed.state,"completed");
        let mismatch=typed_terminal(q,7,true,Ok(crate::task_ledger::Task{id:8,state:State::Completed,sequence:3}));assert_eq!(mismatch.state,"unknown");assert!(!mismatch.outcome_recorded);
    }
}
