//! Ordinary selected same-tip noncurrent ref rename. Two-ref backup is a new
//! durable GDA derived only from an exact independently verified existing
//! current-head GDA plus actual source old ref, never an invented ref.
use super::*;
use crate::{backup_archive::write_archive,backup_destination::Destination,backup_manifest::RefState,pb::{OrdinaryRenameBackupQuery,OrdinaryRenameBackupResult,OrdinaryRenamePrepare,OrdinaryRenamePlan,OrdinaryRenameConfirm,OrdinaryRenameResult}};
use std::io::Cursor;
fn valid(ctx:&Context,tree:&str,old:&str,new:&str,target:&str)->Result<()> {if tree!=ctx.repo.tree_id||target!=ctx.repo.head_oid||!valid_name(old)||!valid_name(new)||old.eq_ignore_ascii_case(new)||!is_oid(target,ctx.oid_len){return Err(invalid());}Ok(())}
fn seed(q:&OrdinaryRenameBackupQuery)->OrdinaryBranchPrepare{OrdinaryBranchPrepare{tree_id:q.tree_id.clone(),name:q.new_name.clone(),target_oid:q.target_oid.clone(),backup_path:q.seed_path.clone(),manifest_digest:q.seed_manifest_digest.clone(),archive_sha256:q.seed_archive_sha256.clone(),..Default::default()}}
fn input(q:&OrdinaryRenamePrepare)->OrdinaryBranchPrepare{OrdinaryBranchPrepare{tree_id:q.tree_id.clone(),name:q.new_name.clone(),target_oid:q.target_oid.clone(),backup_path:q.backup_path.clone(),manifest_digest:q.manifest_digest.clone(),archive_sha256:q.archive_sha256.clone(),vault_path:q.vault_path.clone(),explicit_backup_and_vault:q.explicit_backup_and_vault,create_only:false}}
fn match_source(ctx:&Context,i:&Image,m:&Manifest,old:&str,new:&str,augmented:bool)->Result<()> {source_matches_refs(ctx,i,m,new,Some(old),augmented)}
fn two_refs(m:&Manifest,old:&str)->Manifest{let mut result=m.clone();result.refs.push(RefState{name:format!("refs/heads/{old}").into_bytes(),oid:m.head_oid.clone()});result.refs.sort_by(|a,b|a.name.cmp(&b.name));result}
pub(super) struct TwoRefBackup{pub(super) status:String,pub(super) manifest_digest:String,pub(super) archive_sha256:String,pub(super) archive_bytes:u64,pub(super) independent_two_ref_restore:bool,pub(super) source_match_verified:bool}
pub(super) async fn two_ref_backup(g:&Git,ctx:&Context,s:OrdinaryBranchPrepare,old:&str,new:Option<&str>,destination:&str,c:Cancel)->Result<TwoRefBackup>{
    if s.tree_id!=ctx.repo.tree_id||s.target_oid!=ctx.repo.head_oid||!valid_name(old)||new.is_some_and(|n|!valid_name(n)||old.eq_ignore_ascii_case(n))||!is_oid(&s.target_oid,ctx.oid_len)||!is_oid(&s.manifest_digest,64)||!is_oid(&s.archive_sha256,64){return Err(invalid());}
    preflight(ctx,&c)?;let no=BTreeSet::new();let before=stable_image(ctx,&no,&c)?;let seed_path=canonical(Path::new(&s.backup_path))?;
    if seed_path.starts_with(&ctx.cwd){return Err(denied());}let source=open_dir(&ctx.cwd)?;let seed_parent=open_dir(seed_path.parent().ok_or_else(denied)?)?;let sm=source.dir_metadata().map_err(|_|denied())?;let pm=seed_parent.dir_metadata().map_err(|_|denied())?;if (sm.dev(),sm.ino())==(pm.dev(),pm.ino())||sm.dev()==pm.dev()&&dir_mount(&source)?!=dir_mount(&seed_parent)?||pm.uid()!=unsafe{libc::geteuid()}||pm.mode()&0o022!=0{return Err(denied());}let roots=vec![ctx.cwd.clone(),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir).join("objects")];let dest=Destination::prepare(destination,&roots,&c)?;
    let bytes=selected_bytes(&s,&c)?;let mut a=Archive::open(Cursor::new(&bytes),||*c.borrow()).map_err(|_|denied())?;source_matches_op(ctx,&before,a.manifest(),new,Some(old),false)?;
    let (_private,native)=private_git(g,ctx)?;Box::pin(verify_actual_objects(&native,ctx,&before,a.manifest(),&c)).await?;
    let temp=private_temp(ctx)?;let output=temp.path().join("two-refs.gda");let mut f=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&output).map_err(|_|failed())?;let m=two_refs(a.manifest(),old);source_matches_op(ctx,&before,&m,new,Some(old),true)?;
    let report=write_archive(&mut f,&m,|r|{let mut b=Vec::new();a.copy_to(r,&mut b,||*c.borrow()).map_err(|_|std::io::Error::other("unverified seed content"))?;Ok(Cursor::new(b))},||*c.borrow()).map_err(|_|denied())?;f.sync_all().map_err(|_|failed())?;drop(f);a.verify(||*c.borrow()).map_err(|_|denied())?;
    let mut proof=Archive::open(fs::File::open(&output).map_err(|_|failed())?,||*c.borrow()).map_err(|_|denied())?;if proof.initial_report()!=report||!Box::pin(native.restore_rehearsal_refs(&temp.path().join("before-publication"),&mut proof,Some(old),&c)).await?{return Err(denied());}
    preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=before||key(&selected_bytes(&s,&c)?)!=key(&bytes)||attest(&native).is_err(){return Err(stale());}let pubd=dest.publish(&output,report,&c)?;
    // Once new file exists, retain it regardless of late source/reopen result.
    let mut verified=false;let mut source_verified=false;
    if pubd.verified{let checked=async{let mut published=Selected::open(destination,&c)?;if published.recheck(&c)?!=report||published.archive.manifest()!=&m{return Err(stale());}if !Box::pin(native.restore_rehearsal_refs(&temp.path().join("after-publication"),&mut published.archive,Some(old),&c)).await?||published.recheck(&c)?!=report{return Err(stale());}let published_bytes=OrdinaryBranchPrepare{backup_path:destination.into(),manifest_digest:hex(&report.manifest_digest),archive_sha256:pubd.sha256.clone(),..Default::default()};if selected_bytes(&published_bytes,&c)?.len() as u64!=pubd.bytes{return Err(stale());}attest(&native)?;Ok::<_,Failure>(())}.await;verified=checked.is_ok();source_verified=verified&&preflight(ctx,&c).is_ok()&&stable_image(ctx,&no,&c).ok().as_ref()==Some(&before);}
    Ok(TwoRefBackup{status:if verified&&source_verified{"published_verified"}else{"published_unverified"}.into(),manifest_digest:hex(&report.manifest_digest),archive_sha256:pubd.sha256,archive_bytes:pubd.bytes,independent_two_ref_restore:verified,source_match_verified:source_verified})
}
pub(in crate::git) async fn backup(g:&Git,ctx:&Context,q:OrdinaryRenameBackupQuery,c:Cancel)->Result<OrdinaryRenameBackupResult>{
    valid(ctx,&q.tree_id,&q.old_name,&q.new_name,&q.target_oid)?;if !q.explicitly_selected{return Err(invalid());}let r=Box::pin(two_ref_backup(g,ctx,seed(&q),&q.old_name,Some(&q.new_name),&q.destination_path,c)).await?;
    Ok(OrdinaryRenameBackupResult{query:Some(q),status:r.status,manifest_digest:r.manifest_digest,archive_sha256:r.archive_sha256,archive_bytes:r.archive_bytes,independent_two_ref_restore:r.independent_two_ref_restore,source_match_verified:r.source_match_verified})
}
pub(in crate::git) struct RenamePlan{pub(in crate::git) report:OrdinaryRenamePlan,query:OrdinaryRenamePrepare,generation:u64,image:Image,registration:Key,backup:RecordSpec,receipt:RecordSpec,record:Vec<u8>,plan:Key}
fn verify_stored_rename(p:&RenamePlan,store:&Store,c:&Cancel)->Result<()>{if read(store,p.receipt,c)?!=p.record||read(store,p.backup,c)?.len() as u64!=p.backup.len{return Err(stale());}Ok(())}
pub(in crate::git) async fn prepare(g:&Git,ctx:&Context,q:OrdinaryRenamePrepare,generation:u64,c:Cancel)->Result<RenamePlan>{
    valid(ctx,&q.tree_id,&q.old_name,&q.new_name,&q.target_oid)?;if generation==0||!q.explicit_backup_and_vault||!q.ref_only||!is_oid(&q.manifest_digest,64)||!is_oid(&q.archive_sha256,64){return Err(invalid());}
    preflight(ctx,&c)?;let no=BTreeSet::new();let before=stable_image(ctx,&no,&c)?;let s=input(&q);let v=vault(&s,ctx,true)?;let bytes=selected_bytes(&s,&c)?;let selected=Archive::open(Cursor::new(&bytes),||*c.borrow()).map_err(|_|denied())?;match_source(ctx,&before,selected.manifest(),&q.old_name,&q.new_name,true)?;drop(selected);let (_private,native)=private_git(g,ctx)?;
    let store=Store::create(&v,&[&ctx.cwd]).map_err(|_|denied())?;let mut challenge=[0u8;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
    let mut record=b"ordinary-rename-v1\0".to_vec();record.extend(q.encode_to_vec());record.extend(challenge);record.extend(digest_image(&before).0);record.extend(key(&bytes).0);let plan=key(&record);let backup=spec(Kind::Backup,plan,&bytes);store.publish(backup,bytes.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let mut archive=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|failed())?,||*c.borrow()).map_err(|_|denied())?;match_source(ctx,&before,archive.manifest(),&q.old_name,&q.new_name,true)?;Box::pin(verify_actual_objects(&native,ctx,&before,archive.manifest(),&c)).await?;
    let restore=private_temp(ctx)?;if !Box::pin(native.restore_rehearsal_refs(&restore.path().join("independent"),&mut archive,Some(&q.old_name),&c)).await?{return Err(denied());}attest(&native)?;
    preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=before||key(&selected_bytes(&s,&c)?)!=backup.digest{return Err(stale());}
    let receipt=spec(Kind::Receipt,plan,&record);store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;let _ledger=Ledger::create_private(&v.join("tasks.sqlite")).map_err(|_|failed())?;
    let report=OrdinaryRenamePlan{query:Some(q.clone()),plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),independent_two_ref_restore:true,source_match_verified:true};let p=RenamePlan{report,query:q,generation,image:before,registration:store.registration(),backup,receipt,record,plan};verify_stored_rename(&p,&store,&c)?;Ok(p)
}
pub(in crate::git) async fn confirm(g:&Git,ctx:&Context,p:&RenamePlan,q:OrdinaryRenameConfirm,generation:u64,c:Cancel)->Result<OrdinaryRenameResult>{
    if q.explicitly_confirmed==q.explicitly_declined||q.tree_id!=p.query.tree_id||q.old_name!=p.query.old_name||q.new_name!=p.query.new_name||q.target_oid!=p.query.target_oid||q.plan_id!=p.plan.0||q.receipt_digest!=p.report.receipt_digest||q.challenge!=p.report.challenge||p.generation.checked_add(1)!=Some(generation){return Err(invalid());}
    if q.explicitly_declined{
        // The dispatcher already retired the original session plan before
        // starting this worker. No task submission, native Git execution,
        // source locks or ref/index/worktree writes can occur on this branch.
        let s=input(&p.query);let v=vault(&s,ctx,false)?;let store=Store::open(&v,&[&ctx.cwd],p.registration).map_err(|_|stale())?;
        verify_stored_rename(p,&store,&c)?;
        // The exact immutable bytes were independently restored by prepare.
        // Verify both the selected GDA and its durable stored copy are still
        // exactly those bytes, not a regenerated or unrelated backup.
        let selected=selected_bytes(&s,&c)?;
        if key(&selected)!=p.backup.digest{return Err(stale());}
        let mut archive=Archive::open(Cursor::new(&selected),||*c.borrow()).map_err(|_|stale())?;
        archive.verify(||*c.borrow()).map_err(|_|stale())?;
        let mut record=b"ordinary-rename-declined-v1\0".to_vec();
        record.extend(p.plan.0);record.extend(p.receipt.digest.0);record.extend(p.backup.digest.0);
        let receipt=spec(Kind::Receipt,key(&record),&record);
        store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;
        if read(&store,receipt,&c)?!=record||key(&selected_bytes(&s,&c)?)!=p.backup.digest{return Err(stale());}
        verify_stored_rename(p,&store,&c)?;
        return Ok(OrdinaryRenameResult{query:Some(q),state:"declined".into(),declined_before_execution:true,retained_backup_verified:true,decline_receipt_digest:receipt.digest.0.to_vec(),..Default::default()});
    }
    let no=BTreeSet::new();preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=p.image{return Err(stale());}let s=input(&p.query);let v=vault(&s,ctx,false)?;let store=Store::open(&v,&[&ctx.cwd],p.registration).map_err(|_|stale())?;verify_stored_rename(p,&store,&c)?;if key(&selected_bytes(&s,&c)?)!=p.backup.digest{return Err(stale());}let (_private,native)=private_git(g,ctx)?;
    let mut ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|stale())?;let repository=key(ctx.repo.tree_id.as_bytes());let submission=ledger.submit(&Confirmation{plan:p.plan,dedup:p.plan,fingerprint:digest_image(&p.image),repository,intent:Intent::Branch,resources:vec![repository]}).map_err(|_|stale())?;let ticket=submission.ticket.ok_or_else(stale)?;let running=ledger.claim(ticket).map_err(|_|stale())?;
    let publication=async{if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&no,&c).ok().as_ref()!=Some(&p.image){return Publication::Unknown;}
        let Ok(lease)=IndexLease::acquire(&ctx.cwd)else{return Publication::Unknown;};let mut locks=BTreeSet::from([".git/index.lock".to_owned()]);if stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image){return Publication::Unknown;}
        let oid=&p.query.target_oid;let Ok(prepared)=PreparedBranchRefs::pin(&ctx.cwd,&native.exe,oid,Some(&p.query.old_name),&p.query.new_name,oid,&lease).await else{return Publication::Unknown;};
        locks.extend([".git/HEAD.lock".to_owned(),".git/refs/heads/main.lock".to_owned(),".git/packed-refs.lock".to_owned(),format!(".git/refs/heads/{}.lock",p.query.old_name),format!(".git/refs/heads/{}.lock",p.query.new_name)]);
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image){prepared.abort().await;return Publication::Unknown;}prepared.commit().await}.await;
    let mut verified=None;if matches!(publication,Publication::Published)&&attest(&native).is_ok(){let never=watch::channel(false).1;if let Ok(mut after)=stable_image(ctx,&no,&never){let old=format!(".git/refs/heads/{}",p.query.old_name);let new=format!(".git/refs/heads/{}",p.query.new_name);let mut expected=p.image.clone();let original=expected.remove(&old);let actual=after.remove(&new);
        if let (Some(a),Some(b))=(original,actual){if !a.dir&&!b.dir&&a.size==b.size&&a.digest==b.digest&&b.digest==key(format!("{}\n",p.query.target_oid).as_bytes())&&after==expected{let mut evidence=p.plan.0.to_vec();evidence.extend(digest_image(&after).0);evidence.extend(a.digest.0);evidence.extend(b.digest.0);evidence.extend(a.id.0.to_be_bytes());evidence.extend(a.id.1.to_be_bytes());evidence.extend(b.id.0.to_be_bytes());evidence.extend(b.id.1.to_be_bytes());let id=key(&evidence);let spec=spec(Kind::Receipt,id,&evidence);if store.publish(spec,evidence.as_slice(),||false).is_ok()&&read(&store,spec,&never).ok().as_deref()==Some(evidence.as_slice()){verified=Some(id);}}}}}
    let task=ledger.record_outcome(running,verified.map(Outcome::Completed).unwrap_or(Outcome::Unknown)).map_err(|_|stale())?;let done=task.state==State::Completed;Ok(OrdinaryRenameResult{query:Some(q),task_id:task.id,state:if done{"completed"}else{"unknown"}.into(),confirmed_renamed:done,verified_new_ref:if done{format!("refs/heads/{}",p.query.new_name)}else{String::new()},verified_oid:if done{p.query.target_oid.clone()}else{String::new()},verified_old_absent:done,index_head_worktree_unchanged:done,..Default::default()})
}
