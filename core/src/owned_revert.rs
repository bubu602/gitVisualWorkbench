// Bounded inverse commit for the exact completed owned born child, before
// branch/tag/navigation. No arbitrary revision, checkout, amend/reset or
// live working-file write. Native Git builds the parent's exact inverse
// staged content and then a new single-parent commit; independently backed
// stage and commit are separately confirmed, never compensated/replayed.
use super::*;
use super::branch::born_anchor;
struct Inverse{old:String,parent:String,tree:String,blob:String,bytes:Vec<u8>}
fn inverse(n:&Native,s:&Source,i:&Image,c:&Cancel)->Result<Inverse>{
    let current=i.commit.as_ref().ok_or_else(unverified)?;if current.parents!=1||i.catalog.refs.len()!=1{return Err(unverified());}
    let old=String::from_utf8(current.oid.clone()).map_err(|_|unverified())?;
    let raw=n.run(&s.root,&["cat-file","commit",&old],None,c)?;if key(&raw)!=current.payload_digest{return Err(unverified());}
    let split=raw.windows(2).position(|x|x==b"\n\n").ok_or_else(unverified)?;
    let headers=raw[..split].split(|b|*b==b'\n').collect::<Vec<_>>();
    let mut parents=headers.iter().filter_map(|l|l.strip_prefix(b"parent "));
    let parent=String::from_utf8(parents.next().ok_or_else(unverified)?.to_vec()).map_err(|_|unverified())?;
    let len=old.len();if parents.next().is_some()||parent.len()!=len||!parent.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(unverified());}
    let auth=format!("author {AUTHOR} ");let comm=format!("committer {AUTHOR} ");
    if !headers.iter().any(|l|l.starts_with(auth.as_bytes()))||!headers.iter().any(|l|l.starts_with(comm.as_bytes())){return Err(unverified());}
    let prior=stamp(n,&s.root,&parent,c)?;if prior.parents!=0||prior.tree_oid==current.tree_oid{return Err(unverified());}
    let parent_raw=n.run(&s.root,&["cat-file","commit",&parent],None,c)?;
    let split=parent_raw.windows(2).position(|x|x==b"\n\n").ok_or_else(unverified)?;let h=parent_raw[..split].split(|b|*b==b'\n').collect::<Vec<_>>();
    if key(&parent_raw)!=prior.payload_digest||!h.iter().any(|l|l.starts_with(auth.as_bytes()))||!h.iter().any(|l|l.starts_with(comm.as_bytes())){return Err(unverified());}
    let tree=String::from_utf8(prior.tree_oid).map_err(|_|unverified())?;
    let entry=n.run(&s.root,&["ls-tree","-r","-z",&tree],None,c)?;
    let l=std::str::from_utf8(entry.strip_suffix(b"\0").ok_or_else(unverified)?).map_err(|_|unverified())?;
    let f=l.split_whitespace().collect::<Vec<_>>();
    if f.len()!=4||f[0]!="100644"||f[1]!="blob"||f[3]!=FILE||f[2].len()!=len||!f[2].bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(unverified());}
    let blob=f[2].to_owned();let bytes=n.run(&s.root,&["cat-file","blob",&blob],None,c)?;
    if bytes.is_empty()||bytes.len()>MAX_TEXT||bytes.contains(&0)||std::str::from_utf8(&bytes).is_err(){return Err(unverified());}
    Ok(Inverse{old,parent,tree,blob,bytes})
}
pub(super) fn prior_anchors(root:&Path,e:&Enrollment,c:&Cancel)->Result<(Vec<Store>,bc::Receipt)>{
    let (stage,_)=stage_anchor(root,e,c)?;let (born,r)=born_anchor(root,e,c)?;Ok((vec![stage,born],r))
}
pub(super) fn revert_stage_anchor(root:&Path,e:&Enrollment,c:&Cancel)->Result<(Store,bs::Receipt)>{
    let rec=StageRecords::open(root,e,"revert-stage-enrollment")?;let v=root.join("revert-stage-vault");
    let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
    let l=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;
    let mut b=Vec::new();store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
    let (r,t)=bs::Receipt::load_record(&l,&b).map_err(map)?;if t.state!=State::Completed{return Err(unverified());}
    r.verify_raw_index(&read_raw(&store,rec.raw,c).map_err(map)?).map_err(map)?;
    r.recheck_backup(store.read(rec.records.backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(map)?;Ok((store,r))
}
pub struct RevertSession{inner:Mode}
enum Mode{Stage(StageSession),Commit(CommitSession)}
impl RevertSession{
    pub async fn prepare(q:pb::OwnedRevertPlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedRevertPlan,Self)>{
        tokio::task::spawn_blocking(move||{
            Native::check_pin()?;if !q.explicitly_inverse||!name_valid(&q.workspace_id)||generation==0||!q.commit&&!q.reason.is_empty(){return Err(invalid());}
            if q.commit{let (p,s)=prepare_commit(q,generation,c)?;Ok((p,Self{inner:Mode::Commit(s)}))}
            else{let (p,s)=prepare_stage(q,generation,c)?;Ok((p,Self{inner:Mode::Stage(s)}))}
        }).await.map_err(|_|unverified())?
    }
    pub async fn confirm(self,q:pb::OwnedRevertConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedChangeStatus>,Self){
        let q=pb::OwnedChangeConfirmRequest{workspace_id:q.workspace_id,commit:q.commit,plan_id:q.plan_id,receipt_digest:q.receipt_digest,challenge:q.challenge,explicitly_confirmed:q.explicitly_confirmed,recover_only:false};
        match self.inner{
            Mode::Stage(s)=>{let (p,s)=s.confirm(q,generation,c).await;(p,Self{inner:Mode::Stage(s)})},
            Mode::Commit(mut s)=>tokio::task::spawn_blocking(move||{let p=s.confirm_sync(q,generation,c);(p,Self{inner:Mode::Commit(s)})}).await.expect("owned revert stopped; no replay"),
        }
    }
    pub async fn recover(q:pb::OwnedRevertRecoverRequest,c:Cancel)->Result<pb::OwnedChangeStatus>{
        tokio::task::spawn_blocking(move||{
            Native::check_pin()?;if !name_valid(&q.workspace_id){return Err(invalid());}
            let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,_first,_,_)=first_anchor(&root,&c)?;
            let (_prior,_)=prior_anchors(&root,&e,&c)?;
            if q.commit{
                let (_stage,_)=revert_stage_anchor(&root,&e,&c)?;
                let rec=StageRecords::open(&root,&e,"revert-born-enrollment")?;let v=root.join("revert-born-vault");
                let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
                let mut l=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;let mut b=Vec::new();
                store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
                let (r,mut t)=bc::Receipt::load_record(&l,&b).map_err(map)?;
                if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){t=r.reconcile(&mut l,t.id,&CommitRecovery{source:&e.source,native:&n,store:&store,record:rec.records.backup,raw:rec.raw,cancel:c.clone()}).map_err(map)?;}
                commit_status(q.workspace_id,&r,t,&n,&e.source,&store,rec.records.backup,rec.raw,&c)
            }else{
                let rec=StageRecords::open(&root,&e,"revert-stage-enrollment")?;let v=root.join("revert-stage-vault");
                let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
                let mut l=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;let mut b=Vec::new();
                store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
                let (r,mut t)=bs::Receipt::load_record(&l,&b).map_err(map)?;
                if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){t=r.reconcile(&mut l,t.id,&StageRecovery{source:&e.source,native:&n,store:&store,record:rec.records.backup,raw:rec.raw,cancel:c.clone()}).map_err(map)?;}
                stage_status(q.workspace_id,&r,t,&n,&e.source,&store,rec.records.backup,rec.raw,&c)
            }
        }).await.map_err(|_|unverified())?
    }
}
fn prepare_stage(q:pb::OwnedRevertPlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedRevertPlan,StageSession)>{
    let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,first,_,_)=first_anchor(&root,&c)?;
    let (mut anchors,born)=prior_anchors(&root,&e,&c)?;anchors.push(first);
    let (initial,mut contents)=observe(&n,&e.source,&c)?;if !born.matches_completed(&initial).map_err(map)?{return Err(unverified());}
    let inverse=inverse(&n,&e.source,&initial,&c)?;
    let original=contents.get(&initial.catalog.index[0].blob.as_ref().ok_or_else(unverified)?.digest).ok_or_else(unverified)?.clone();
    let binding=bs::Review::binding(&initial,generation).map_err(map)?;let old=Blob::Regular{mode:0o100644,bytes:original};
    let proposed=Blob::Regular{mode:0o100644,bytes:inverse.bytes.clone()};
    let snap=Snapshot::from_raw(binding.clone(),old.clone(),proposed.clone(),||*c.borrow()).map_err(|e|map(Error::Selection(e)))?;
    let preview=snap.preview(&binding,0,128).map_err(|e|map(Error::Selection(e)))?;
    if preview.total_edits==0||preview.total_edits>128{return Err(invalid());}
    let selected=preview.lines.iter().map(|p|p.id).collect::<Vec<_>>();
    let vault=root.join("revert-stage-vault");make_dir(&vault)?;let cand=root.join("revert-stage-candidate");let restored=root.join("revert-stage-restored");
    n.init(&cand,e.source.format,&c)?;let mut built=None;
    let review=bs::Review::prepare(&initial,binding,old,proposed,&selected,|p|{
        let Blob::Regular{mode:0o100644,bytes}=&p.result else{return Err(Error::Unsupported);};
        if bytes!=&inverse.bytes{return Err(Error::Unverified);}
        let oid=tx(line(tx(n.run(&cand,&["hash-object","-w","--stdin"],Some(bytes),&c))?))?;
        if oid!=inverse.blob{return Err(Error::Unverified);}
        tx(n.run(&cand,&["update-index","--add","--cacheinfo",&format!("100644,{oid},{FILE}")],None,&c))?;
        let actual=tx(n.run(&cand,&["ls-files","--stage","-z"],None,&c))?;
        if actual!=format!("100644 {oid} 0\t{FILE}\0").as_bytes(){return Err(Error::Unverified);}
        let index=tx(regular(&cand.join(".git/index"),1024*1024))?;
        let candidate=bs::Candidate{oid:oid.as_bytes().to_vec(),index_image:key(&index)};built=Some((candidate.clone(),index,bytes.clone()));Ok(candidate)
    },||*c.borrow()).map_err(map)?;
    let (candidate,index,bytes)=built.ok_or_else(unverified)?;
    let bp=vault.join("source.bundle");let p=bp.to_str().ok_or_else(unverified)?;
    n.run(&e.source.root,&["bundle","create",p,"refs/heads/main"],None,&c)?;
    let bundle=regular(&bp,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
    let manifest=review.manifest(&initial,content(&bundle)).map_err(map)?;let plan=review.plan_key();
    let mut archive=Cursor::new(Vec::new());let report=write_archive(&mut archive,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing")),||*c.borrow()).map_err(|e|map(e.into()))?;
    let store=Store::create(&vault,&[&e.source.root,&cand]).map_err(|_|unverified())?;let archive=archive.into_inner();
    let backup=spec(Kind::Backup,plan,&archive);store.publish(backup,Cursor::new(archive),||*c.borrow()).map_err(|_|unverified())?;
    let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(|e|map(e.into()))?;
    let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
        tx(n.init(&restored,fmt,&c))?;let path=vault.join("restore.bundle");
        let bundle=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
        Ok(BornDestination{inner:Destination{source:tx(Source::enroll(restored.clone(),fmt))?,native:&n,cancel:c.clone()},bundle,bundle_path:path})
    },||*c.borrow()).map_err(map)?;
    let restored_stamp=stamp(&n,&restored,&inverse.old,&c)?;
    let prepared=review.verify(&initial,&proof,&restored_stamp,&mut a,||*c.borrow()).map_err(map)?;
    let r=prepared.receipt().clone();let raw_record=publish_raw(&store,plan,&e.source,&initial,&c)?;r.verify_raw_index(&read_raw(&store,raw_record,&c).map_err(map)?).map_err(map)?;
    let b=r.encode();let receipt=spec(Kind::Receipt,plan,&b);store.publish(receipt,Cursor::new(b),||*c.borrow()).map_err(|_|unverified())?;
    let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;let records=Records{backup,receipt};
    StageRecords{registration:store.registration(),records,raw:raw_record}.save(&root,&e,"revert-stage-enrollment")?;
    let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|unverified())?;
    if observe(&n,&e.source,&c)?.0.fingerprint().map_err(map)?!=initial.fingerprint().map_err(map)?{return Err(unverified());}
    let p=pb::OwnedChangePlan{workspace_id:q.workspace_id.clone(),plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),
        candidate_oid:inverse.blob.clone(),independently_restored:true,worktree_unchanged:true,selected_edits:selected.len() as u32,..Default::default()};
    let response=pb::OwnedRevertPlan{candidate:Some(p),original_commit_oid:inverse.old,parent_commit_oid:inverse.parent,inverse_tree_oid:inverse.tree,message:String::new(),fixed_author:AUTHOR.into()};
    Ok((response,StageSession{id:q.workspace_id,native:n,source:e.source,_anchor:anchors,store,ledger:Some(ledger),records,raw_record,
        receipt:r,prepared:Some(prepared),candidate,index,bytes,challenge,generation,task:None}))
}

fn prepare_commit(q:pb::OwnedRevertPlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedRevertPlan,CommitSession)>{
        let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,first,_,_)=first_anchor(&root,&c)?;
        let (anchors,_)=prior_anchors(&root,&e,&c)?;let (stage,stage_receipt)=revert_stage_anchor(&root,&e,&c)?;
        let (initial,mut contents)=observe(&n,&e.source,&c)?;if !stage_receipt.matches_completed(&initial).map_err(map)?{return Err(unverified());}
        let inverse=inverse(&n,&e.source,&initial,&c)?;
        if initial.catalog.index[0].oid!=inverse.blob.as_bytes(){return Err(unverified());}
        let mut message=format!("Revert {}",inverse.old);if !q.reason.trim().is_empty(){message.push_str("\n\n");message.push_str(&q.reason);}
        crate::commit_review::validate_message(&message)?;
        let old=initial.commit.clone().ok_or_else(unverified)?;
        let old_oid=String::from_utf8(old.oid.clone()).map_err(|_|unverified())?;
        let vault=root.join("revert-born-vault");make_dir(&vault)?;let cand=root.join("revert-born-candidate");let restored=root.join("revert-born-restored");
        let bundle_path=vault.join("source.bundle");let bp=bundle_path.to_str().ok_or_else(unverified)?;
        n.run(&e.source.root,&["bundle","create",bp,"refs/heads/main"],None,&c)?;
        let bundle=regular(&bundle_path,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
        n.init(&cand,e.source.format,&c)?;n.run(&cand,&["bundle","verify",bp],None,&c)?;
        if n.run(&cand,&["bundle","unbundle",bp],None,&c)?!=format!("{old_oid} refs/heads/main\n").as_bytes(){return Err(unverified());}
        n.run(&cand,&["update-ref","refs/heads/main",&old_oid,""],None,&c)?;
        if stamp(&n,&cand,&old_oid,&c)?!=old{return Err(unverified());}
        let entry=&initial.catalog.index[0];let data=contents.get(&entry.blob.as_ref().ok_or_else(unverified)?.digest).ok_or_else(unverified)?;
        let oid=line(n.run(&cand,&["hash-object","-w","--stdin"],Some(data),&c)?)?;if oid.as_bytes()!=entry.oid{return Err(unverified());}
        n.run(&cand,&["update-index","--add","--cacheinfo",&format!("100644,{oid},{FILE}")],None,&c)?;
        let tree=line(n.run(&cand,&["write-tree"],None,&c)?)?;if tree.as_bytes()==old.tree_oid||tree!=inverse.tree{return Err(unverified());}
        let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|unverified())?.as_secs();
        let raw=format!("tree {tree}\nparent {old_oid}\nauthor {AUTHOR} {time} +0000\ncommitter {AUTHOR} {time} +0000\n\n{}",message).into_bytes();
        let next=line(n.run(&cand,&["hash-object","-w","-t","commit","--stdin"],Some(&raw),&c)?)?;
        let candidate=stamp(&n,&cand,&next,&c)?;let pack=n.run(&cand,&["pack-objects","--stdout","--revs"],Some(format!("{next}\n").as_bytes()),&c)?;
        let review=bc::Review::prepare(&initial,&message,tree.as_bytes(),candidate.clone(),&raw).map_err(map)?;
        let manifest=review.manifest(&initial,content(&bundle)).map_err(map)?;let plan=review.plan_key();
        let mut a=Cursor::new(Vec::new());let report=write_archive(&mut a,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let store=Store::create(&vault,&[&e.source.root,&cand]).map_err(|_|unverified())?;let a=a.into_inner();
        let backup=spec(Kind::Backup,plan,&a);store.publish(backup,Cursor::new(a),||*c.borrow()).map_err(|_|unverified())?;
        let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
            tx(n.init(&restored,fmt,&c))?;let path=vault.join("restore.bundle");
            let b=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
            Ok(BornDestination{inner:Destination{source:tx(Source::enroll(restored.clone(),fmt))?,native:&n,cancel:c.clone()},bundle:b,bundle_path:path})
        },||*c.borrow()).map_err(map)?;
        let restored_stamp=stamp(&n,&restored,&old_oid,&c)?;let restored_tree=line(n.run(&restored,&["write-tree"],None,&c)?)?;
        let prepared=review.verify(&initial,&proof,&restored_stamp,restored_tree.as_bytes(),&mut a,||*c.borrow()).map_err(map)?;
        let r=prepared.receipt().clone();let raw_record=publish_raw(&store,plan,&e.source,&initial,&c)?;r.verify_raw_index(&read_raw(&store,raw_record,&c).map_err(map)?).map_err(map)?;let bytes=r.encode();let receipt=spec(Kind::Receipt,plan,&bytes);
        store.publish(receipt,Cursor::new(bytes),||*c.borrow()).map_err(|_|unverified())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;let records=Records{backup,receipt};
        StageRecords{registration:store.registration(),records,raw:raw_record}.save(&root,&e,"revert-born-enrollment")?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|unverified())?;
        if observe(&n,&e.source,&c)?.0.fingerprint().map_err(map)?!=initial.fingerprint().map_err(map)?{return Err(unverified());}
        let p=pb::OwnedChangePlan{workspace_id:q.workspace_id.clone(),worktree_unchanged:true,plan_id:plan.0.to_vec(),
            receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),candidate_oid:next,independently_restored:true,
            expected_old_oid:old_oid,tree_oid:tree,commit:true,..Default::default()};
        let response=pb::OwnedRevertPlan{candidate:Some(p),original_commit_oid:inverse.old,parent_commit_oid:inverse.parent,inverse_tree_oid:inverse.tree,message,fixed_author:AUTHOR.into()};
        Ok((response,CommitSession{id:q.workspace_id,native:n,source:e.source,_first_anchor:first,_stage_anchor:stage,_additional_anchors:anchors,store,ledger:Some(ledger),records,raw_record,
            receipt:r,prepared:Some(prepared),old,candidate,raw,pack,challenge,generation,task:None}))
    }
