// Included exclusively in the controlled Linux generated-receiver module.
// Ordinary source is read-only. Exactly one absent receiver ref can be
// created, ONLY if the full candidate object closure already exists there.
// Never import source objects into the receiver or invoke receive helpers.
const LOCAL_PUBLISH_MAGIC:&[u8]=b"GITDOCK-ORDINARY-LOCAL-REF-PUBLISH-V1\0";
const LOCAL_PUBLISH_ENROLL:&[u8]=b"GITDOCK-ORDINARY-LOCAL-REF-ENROLL-V1\0";
#[derive(Clone)]
struct LocalPublishReceipt{base:Key,source:Key,source_seal:Key,receiver_without_ref:Key,nonce:Key,remote:String,candidate:String}
impl LocalPublishReceipt{
    fn encode(&self)->Vec<u8>{let mut b=LOCAL_PUBLISH_MAGIC.to_vec();for k in [self.base,self.source,self.source_seal,self.receiver_without_ref,self.nonce]{b.extend(k.0);}b.push(self.remote.len() as u8);b.extend(self.remote.as_bytes());b.extend(self.candidate.as_bytes());b}
    fn decode(raw:&[u8],base:&Receipt)->Result<Self>{
        let b=raw.strip_prefix(LOCAL_PUBLISH_MAGIC).ok_or_else(stale)?;let len=base.candidate.len();
        if b.len()<162+len{return Err(stale());}let n=b[160] as usize;if n==0||n>64||b.len()!=161+n+len{return Err(stale());}
        let k=|i|b[i..i+32].try_into().map(Key).map_err(|_|stale());let r=Self{base:k(0)?,source:k(32)?,source_seal:k(64)?,receiver_without_ref:k(96)?,nonce:k(128)?,remote:std::str::from_utf8(&b[161..161+n]).map_err(|_|stale())?.into(),candidate:std::str::from_utf8(&b[161+n..]).map_err(|_|stale())?.into()};
        if r.base!=base.plan()||!ordinary_remote_name(&r.remote)||!oid(&r.candidate,&base.format)||r.encode()!=raw{return Err(stale());}Ok(r)
    }
    fn plan(&self)->Key{domain(b"gitdock/ordinary-local-ref-publish-plan/v1",&self.encode())}
    fn record(&self)->RecordSpec{let b=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn backup_bytes(&self)->Vec<u8>{format!("GITDOCK-ORDINARY-LOCAL-REF-ABSENCE-V1\nrefs/heads/main\nexpected=absent\n").into_bytes()}
    fn backup(&self)->RecordSpec{let b=self.backup_bytes();RecordSpec{kind:Kind::Backup,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn confirmation(&self,base:&Receipt)->Confirmation{
        // Deduplicate this exact candidate, physical source and receiver, not
        // the fresh review nonce. Same completed/unknown task never replays.
        let mut dedup=self.base.0.to_vec();dedup.extend(self.source.0);
        dedup.extend(self.candidate.as_bytes());dedup.extend(b"\0refs/heads/main");
        Confirmation{plan:self.plan(),dedup:domain(b"gitdock/ordinary-local-ref-once/v1",&dedup),fingerprint:key(&self.encode()),repository:self.source,intent:Intent::Push,resources:vec![self.source,base.receiver_id]}
    }
    fn filename(plan:&[u8])->Result<String>{if plan.len()!=32{return Err(invalid());}Ok(format!("ordinary-local-publish-{}.enrollment",plan.iter().map(|b|format!("{b:02x}")).collect::<String>()))}
    fn save(&self,root:&Path)->Result<()>{
        let spec=self.record();let mut b=LOCAL_PUBLISH_ENROLL.to_vec();b.extend(spec.id.0);b.extend(spec.digest.0);b.extend(spec.len.to_be_bytes());
        let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(root.join(Self::filename(&spec.id.0)?)).map_err(|_|stale())?;
        f.write_all(&b).and_then(|_|f.sync_all()).map_err(|_|stale())?;fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|stale())
    }
    fn load(s:&Session,id:&[u8],c:&Cancel)->Result<Self>{
        let path=s.root.join(Self::filename(id)?);if fs::symlink_metadata(&path).map_err(|_|stale())?.mode()&0o777!=0o600{return Err(stale());}
        let bytes=regular(&path,512)?;let b=bytes.strip_prefix(LOCAL_PUBLISH_ENROLL).ok_or_else(stale)?;if b.len()!=72||b[..32]!=*id{return Err(stale());}
        let spec=RecordSpec{kind:Kind::Receipt,id:Key(b[..32].try_into().map_err(|_|stale())?),digest:Key(b[32..64].try_into().map_err(|_|stale())?),len:u64::from_be_bytes(b[64..].try_into().map_err(|_|stale())?)};
        if spec.len==0||spec.len>512{return Err(stale());}let store=s.store.as_ref().ok_or_else(stale)?;
        let mut raw=Vec::new();store.read(spec,||*c.borrow()).map_err(store_err)?.read_to_end(&mut raw).map_err(|_|stale())?;
        let r=Self::decode(&raw,&s.receipt)?;if r.plan()!=spec.id||r.record().digest!=spec.digest{return Err(stale());}
        let mut backup=Vec::new();store.read(r.backup(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut backup).map_err(|_|stale())?;
        if backup!=r.backup_bytes(){return Err(stale());}Ok(r)
    }
}
fn local_publish_source_seal(a:&OrdinaryAnchor,format:&str,candidate:&str,c:&Cancel)->Result<(Key,Key,Key)>{
    a.check(c)?;if a.head(format)?!=candidate{return Err(stale());}anchored_absent(&a.git,&["index.lock"])?;
    let heads=anchored_child(&a.refs,"heads")?.ok_or_else(stale)?;let mut h=Sha256::new();field(&mut h,b"gitdock/ordinary-local-publish-source/v1");h.update(a.id.0);h.update(dkey(&heads)?.0);
    let mut observe=|d:&Dir,name:&str,cap:usize|->Result<Key>{
        let (b,m)=anchored_read_meta(d,name,cap)?.ok_or_else(stale)?;let digest=key(&b);if m.mode()&0o7000!=0{return Err(stale());}
        field(&mut h,name.as_bytes());h.update(digest.0);for x in [m.dev(),m.ino(),m.len(),m.mode() as u64,m.mtime() as u64,m.mtime_nsec() as u64,m.ctime() as u64,m.ctime_nsec() as u64]{h.update(x.to_be_bytes());}Ok(digest)
    };
    let config=observe(&a.git,"config",64*1024)?;observe(&a.git,"HEAD",128)?;observe(&heads,"main",128)?;let index=observe(&a.git,"index",32*1024*1024)?;
    // Source config/index/HEAD and object layout only; never read unrelated
    // live worktree file bytes. This adapter has no source write call.
    h.update(ordinary_object_seal(a,format,c)?.0);h.update(a.namespace()?.0);
    if let Some(old)=a.old_ref(format)?{field(&mut h,old.oid.as_bytes());h.update(old.seal.0);}else{field(&mut h,b"tracking-absent");}
    anchored_absent(&a.git,&["index.lock"])?;a.check(c)?;if a.head(format)?!=candidate{return Err(stale());}
    Ok((Key(h.finalize().into()),config,index))
}
fn local_publish_source(s:&Session,a:&OrdinaryAnchor,r:&LocalPublishReceipt,c:&Cancel)->Result<()>{
    if a.id!=r.source||a.remote!=r.remote||local_publish_source_seal(a,&s.receipt.format,&r.candidate,c)?.0!=r.source_seal{return Err(stale());}
    let pack=import_source_query(s,a,&r.candidate,true,c)?;
    verify_ordinary_pack(&s.native.exe,&s.receipt.format,&r.candidate,None,&pack,c)?;
    if local_publish_source_seal(a,&s.receipt.format,&r.candidate,c)?.0!=r.source_seal{return Err(stale());}Ok(())
}
fn local_publish_receiver(s:&Session,c:&Cancel)->Result<(Key,Option<String>)>{
    let receiver=s.native.path(Repo::Receiver);s.native.safe_layout(Repo::Receiver,c)?;
    if dir_id(&receiver)?!=s.receipt.receiver_id||dir_id(&receiver.join("objects"))?!=s.receipt.receiver_objects||dir_id(&receiver.join("refs/heads"))?!=s.receipt.receiver_heads||snapshot(&receiver,true,c)?!=s.receipt.receiver_meta{return Err(stale());}
    // Native fsck alone may ignore an unrelated orphan pack. The existing
    // ref-only writer must refuse every incomplete material pair, even
    // where its chosen candidate happens to be present in another pack.
    receiver_complete_pack_pairs(s,c)?;
    let without=snapshot_mode(&receiver,4,c)?;
    let tip=s.native.read_ref(Repo::Receiver,&s.receipt.format,c)?;
    let ad=s.native.run(Repo::Receiver,&["upload-pack","--stateless-rpc","--advertise-refs","."],None,c)?;
    if parse_live_advertisement(&ad,&s.receipt.format)?!=tip{return Err(stale());}
    s.native.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;
    receiver_complete_pack_pairs(s,c)?;
    if s.native.read_ref(Repo::Receiver,&s.receipt.format,c)?!=tip||snapshot_mode(&receiver,4,c)?!=without{return Err(stale());}
    Ok((without,tip))
}
fn local_publish_receiver_closure(s:&Session,r:&LocalPublishReceipt,c:&Cancel)->Result<()>{
    // Candidate must already exist. No index-pack is ever invoked in the
    // real receiver. Strict closure proof is independently private.
    if s.native.run(Repo::Receiver,&["cat-file","-t",&r.candidate],None,c)?!=b"commit\n"{return Err(denied());}
    let pack=s.native.run(Repo::Receiver,&["pack-objects","--stdout","--revs"],Some(format!("{}\n",r.candidate).as_bytes()),c)?;
    verify_ordinary_pack(&s.native.exe,&s.receipt.format,&r.candidate,None,&pack,c)
}
fn local_publish_preflight(s:&Session,a:&OrdinaryAnchor,r:&LocalPublishReceipt,c:&Cancel)->Result<()>{
    local_publish_source(s,a,r,c)?;if local_publish_receiver(s,c)?!=(r.receiver_without_ref,None){return Err(stale());}
    local_publish_receiver_closure(s,r,c)?;if local_publish_receiver(s,c)?!=(r.receiver_without_ref,None){return Err(stale());}
    if local_publish_source_seal(a,&s.receipt.format,&r.candidate,c)?.0!=r.source_seal{return Err(stale());}Ok(())
}
fn local_publish_observation(s:&Session,a:&OrdinaryAnchor,r:&LocalPublishReceipt,t:Task,tree:String,c:&Cancel)->pb::OrdinaryLocalPublishObservation{
    use pb::OrdinaryLocalPublishResult as R;
    let source_verified=local_publish_source(s,a,r,c).is_ok();
    let read=local_publish_receiver(s,c);let (state,actual,verified)=match read{
        Ok((seal,Some(v))) if v==r.candidate&&seal==r.receiver_without_ref&&local_publish_receiver_closure(s,r,c).is_ok()&&local_publish_receiver(s,c).is_ok_and(|(again,tip)|again==seal&&tip.as_deref()==Some(v.as_str()))=>(R::Match,v,true),
        Ok((_,Some(v))) if v!=r.candidate=>(R::Changed,v,true),Ok((_,None))=>(R::Absent,String::new(),true),_=>(R::Unknown,String::new(),false),
    };
    let source_verified=source_verified&&local_publish_source_seal(a,&s.receipt.format,&r.candidate,c).is_ok_and(|v|v.0==r.source_seal);
    let completed=t.state==State::Completed&&state==R::Match&&source_verified;
    pb::OrdinaryLocalPublishObservation{tree_id:tree,remote_name:r.remote.clone(),workspace_id:s.id.clone(),plan_id:r.plan().0.to_vec(),candidate_oid:r.candidate.clone(),target_ref:REF.into(),actual_remote_oid:actual,task_id:t.id,sequence:t.sequence,state:state as i32,native_receiver_verified:verified,source_verified,completed,unknown:!completed,source_write_performed:false,network_used:false,object_import_performed:false,replay_performed:false}
}
pub(crate) async fn ordinary_local_publish_prepare(exe:PathBuf,source:String,workspace:String,remote:String,candidate:String,config:[u8;32],index:[u8;32],pack:Vec<u8>,c:Cancel)->Result<pb::OrdinaryLocalPublishPlan>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&remote,&c)?;let s=ordinary_vault(&exe,&a,&workspace,&c)?;
        if !oid(&candidate,&s.receipt.format){return Err(stale());}
        let (seal,cfg,idx)=local_publish_source_seal(&a,&s.receipt.format,&candidate,&c)?;
        if cfg!=Key(config)||idx!=Key(index){return Err(stale());}
        verify_ordinary_pack(&exe,&s.receipt.format,&candidate,None,&pack,&c)?;
        let (receiver_without_ref,tip)=local_publish_receiver(&s,&c)?;if tip.is_some(){return Err(denied());}
        let mut nonce=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut nonce)).map_err(|_|denied())?;
        let r=LocalPublishReceipt{base:s.receipt.plan(),source:a.id,source_seal:seal,receiver_without_ref,nonce:Key(nonce),remote,candidate};
        local_publish_preflight(&s,&a,&r,&c)?;
        let store=s.store.as_ref().ok_or_else(stale)?;
        store.publish(r.backup(),Cursor::new(r.backup_bytes()),||*c.borrow()).map_err(store_err)?;
        store.publish(r.record(),Cursor::new(r.encode()),||*c.borrow()).map_err(store_err)?;r.save(&s.root)?;
        if local_publish_source_seal(&a,&s.receipt.format,&r.candidate,&c)?.0!=r.source_seal||local_publish_receiver(&s,&c)?!=(r.receiver_without_ref,None){return Err(stale());}
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        Ok(pb::OrdinaryLocalPublishPlan{workspace_id:workspace,remote_name:r.remote.clone(),plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),challenge:challenge.to_vec(),candidate_oid:r.candidate.clone(),target_ref:REF.into(),receiver_absence_verified:true,receiver_objects_already_verified:true,source_index_verified:true,durable_absence_backed_up:true,..Default::default()})
    }).await.map_err(|_|stale())?
}
pub(crate) async fn ordinary_local_publish_confirm(exe:PathBuf,source:String,q:pb::OrdinaryLocalPublishConfirm,c:Cancel)->Result<pb::OrdinaryLocalPublishObservation>{
    tokio::task::spawn_blocking(move||{
        if !q.explicitly_confirmed{return Err(invalid());}
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;
        let r=LocalPublishReceipt::load(&s,&q.plan_id,&c)?;if q.receipt_digest.as_slice()!=r.record().digest.0.as_slice(){return Err(stale());}
        local_publish_preflight(&s,&a,&r,&c)?;
        let cf=r.confirmation(&s.receipt);let ledger=s.ledger.as_mut().ok_or_else(stale)?;let submitted=ledger.submit(&cf).map_err(ledger_err)?;
        let Some(ticket)=submitted.ticket else{return Err(stale());};let running=ledger.claim(ticket).map_err(ledger_err)?;
        let result=(||{
            // The full immutable source and receiver closure proofs were
            // independently established immediately before claim. Repeat
            // exact source/receiver seals after claim, not a new candidate.
            if local_publish_source_seal(&a,&s.receipt.format,&r.candidate,&c)?.0!=r.source_seal||local_publish_receiver(&s,&c)?!=(r.receiver_without_ref,None){return Err(stale());}
            // Exactly one generated receiver target, absent-only native CAS,
            // no dereference, no object transfer, no refs deletion/force.
            let zero="0".repeat(r.candidate.len());
            s.native.run(Repo::Receiver,&["update-ref","--no-deref",REF,&r.candidate,&zero],None,&c)?;
            local_publish_source(&s,&a,&r,&c)?;local_publish_receiver_closure(&s,&r,&c)?;
            if local_publish_receiver(&s,&c)?!=(r.receiver_without_ref,Some(r.candidate.clone())){return Err(stale());}Ok(())
        })();
        let outcome=if result.is_ok(){Outcome::Completed(domain(b"gitdock/ordinary-local-publish-observed/v1",&r.encode()))}else{Outcome::Unknown};
        let task=s.ledger.as_mut().ok_or_else(stale)?.record_outcome(running,outcome).map_err(ledger_err)?;
        let (_sender,terminal)=tokio::sync::watch::channel(false);
        Ok(local_publish_observation(&s,&a,&r,task,q.tree_id,&terminal))
    }).await.map_err(|_|stale())?
}
pub(crate) async fn ordinary_local_publish_recheck(exe:PathBuf,source:String,q:pb::OrdinaryLocalPublishRecheck,c:Cancel)->Result<pb::OrdinaryLocalPublishObservation>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;let r=LocalPublishReceipt::load(&s,&q.plan_id,&c)?;
        if a.id!=r.source||a.remote!=r.remote{return Err(denied());}
        let ledger=s.ledger.as_ref().ok_or_else(stale)?;let t=ledger.lookup_plan(r.source,r.plan()).map_err(ledger_err)?.ok_or_else(stale)?;let task=ledger.verify_identity(t.id,&r.confirmation(&s.receipt)).map_err(ledger_err)?;
        let mut obs=local_publish_observation(&s,&a,&r,task,q.tree_id,&c);
        if obs.state==pb::OrdinaryLocalPublishResult::Match as i32&&obs.native_receiver_verified&&obs.source_verified&&matches!(task.state,State::Running|State::Unknown|State::CancelRequested|State::Partial|State::Paused){
            // Matching result proves the destination's actual outcome, not
            // which actor created the same OID. Never executes an old ticket.
            let t=s.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(domain(b"gitdock/ordinary-local-publish-observed/v1",&r.encode()))).map_err(ledger_err)?;
            obs.sequence=t.sequence;obs.completed=t.state==State::Completed;obs.unknown=!obs.completed;
        }Ok(obs)
    }).await.map_err(|_|stale())?
}
