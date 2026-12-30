// Receiver-only immutable material publication under the generated,
// explicitly enrolled Linux controlled-local capability. No receiver ref
// write or ordinary source write exists in this module.
const RI_MAGIC:&[u8]=b"GITDOCK-ORDINARY-RECEIVER-IMPORT-V1\0";
const RI_ENROLL:&[u8]=b"GITDOCK-ORDINARY-RECEIVER-IMPORT-ENROLL-V1\0";
struct ReceiverImportAnchor{root:Dir,objects:Dir,pack:Dir,heads:Dir,root_id:Key,objects_id:Key,pack_id:Key,heads_id:Key}
impl ReceiverImportAnchor{
    fn open(s:&Session,c:&Cancel)->Result<Self>{
        let path=s.native.path(Repo::Receiver);private(&path)?;if dir_id(&path)?!=s.receipt.receiver_id{return Err(stale());}
        let root=Dir::open_ambient_dir(&path,ambient_authority()).map_err(|_|denied())?;
        let objects=anchored_child(&root,"objects")?.ok_or_else(stale)?;let pack=anchored_child(&objects,"pack")?.ok_or_else(stale)?;
        let heads=anchored_child(&anchored_child(&root,"refs")?.ok_or_else(stale)?,"heads")?.ok_or_else(stale)?;
        let a=Self{root_id:dkey(&root)?,objects_id:dkey(&objects)?,pack_id:dkey(&pack)?,heads_id:dkey(&heads)?,root,objects,pack,heads};a.check(s,c)?;Ok(a)
    }
    fn check(&self,s:&Session,c:&Cancel)->Result<()>{
        check(c)?;s.native.attest()?;let path=s.native.path(Repo::Receiver);
        private(&path)?;if dir_id(&path)?!=s.receipt.receiver_id||dir_id(&path.join("objects"))?!=s.receipt.receiver_objects||dir_id(&path.join("refs/heads"))?!=s.receipt.receiver_heads{return Err(stale());}
        let current=Dir::open_ambient_dir(&path,ambient_authority()).map_err(|_|denied())?;
        if dkey(&current)?!=self.root_id||dkey(&self.root)?!=self.root_id{return Err(stale());}
        let obj=anchored_child(&current,"objects")?.ok_or_else(stale)?;
        let p=anchored_child(&obj,"pack")?.ok_or_else(stale)?;
        let h=anchored_child(&anchored_child(&current,"refs")?.ok_or_else(stale)?,"heads")?.ok_or_else(stale)?;
        if dkey(&obj)?!=self.objects_id||dkey(&p)?!=self.pack_id||dkey(&h)?!=self.heads_id||dkey(&self.objects)?!=self.objects_id||dkey(&self.pack)?!=self.pack_id||dkey(&self.heads)?!=self.heads_id{return Err(stale());}
        Ok(())
    }
    fn main_absent(&self)->bool{
        ["main","main.lock"].iter().all(|n|matches!(self.heads.symlink_metadata(n),Err(e) if e.kind()==std::io::ErrorKind::NotFound))
    }
    fn complete_pack_pairs(&self,s:&Session,excluded:&[&str],c:&Cancel)->Result<()>{
        self.check(s,c)?;let len=s.receipt.candidate.len();let mut pairs=std::collections::BTreeMap::<String,u8>::new();
        for name in sorted_names(&self.pack,512)?{
            if excluded.contains(&name.as_str()){continue;}
            let (stem,bit)=if let Some(v)=name.strip_suffix(".pack"){(v,1)}else if let Some(v)=name.strip_suffix(".idx"){(v,2)}else if let Some(v)=name.strip_suffix(".rev"){(v,4)}else{return Err(denied());};
            let id=stem.strip_prefix("pack-").filter(|s|lower_hex(s,len)).ok_or_else(denied)?;
            let slot=pairs.entry(id.into()).or_default();if *slot&bit!=0{return Err(stale());}*slot|=bit;
            // Validate each named object as the exact current regular owner
            // single-link same-mount file, never a symlink or special artifact.
            named_file_metadata(&self.pack,&name)?;
        }
        if pairs.values().any(|v|!matches!(*v,3|7)){return Err(failure(pb::ErrorCode::Unsupported,"受控接收器存在不完整 pack/idx；仅只读核验，禁止建立引用或自动清理"));}
        self.check(s,c)
    }
    // Full exact bounded receiver catalog, with only the two exact planned
    // immutable names excluded. Anchored metadata AND byte seals of every
    // other file; directories include identities, not link-induced mtime.
    fn rest(&self,s:&Session,pack:&str,index:&str,c:&Cancel)->Result<Key>{
        fn scan(dir:&Dir,prefix:&str,pack:&str,index:&str,h:&mut Sha256,budget:&mut(usize,usize),depth:usize,c:&Cancel)->Result<()>{
            check(c)?;if depth>20{return Err(stale());}
            let names=sorted_names(dir,2049)?;
            for name in &names{
                check(c)?;budget.0+=1;if budget.0>2048{return Err(stale());}
                let rel=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};
                if rel==pack||rel==index{continue;}
                if name.ends_with(".lock")||name.starts_with("tmp_pack_")||name.starts_with("tmp_idx_"){return Err(busy());}
                let m=dir.symlink_metadata(name).map_err(|_|stale())?;
                field(h,rel.as_bytes());
                if m.is_dir(){let child=anchored_child(dir,name)?.ok_or_else(stale)?;field(h,b"dir");h.update(dkey(&child)?.0);scan(&child,&rel,pack,index,h,budget,depth+1,c)?;}
                else if m.is_file(){let (bytes,meta)=anchored_read_meta(dir,name,MAX_PACK)?.ok_or_else(stale)?;budget.1=budget.1.checked_add(bytes.len()).ok_or_else(stale)?;if budget.1>MAX_TREE{return Err(stale());}
                    field(h,b"file");hash_object_file(h,name,&meta);field(h,&key(&bytes).0);}
                else{return Err(denied());}
            }
            let filtered=|v:Vec<String>|v.into_iter().filter(|n|{let rel=if prefix.is_empty(){n.clone()}else{format!("{prefix}/{n}")};rel!=pack&&rel!=index}).collect::<Vec<_>>();
            if filtered(sorted_names(dir,2049)?)!=filtered(names){return Err(stale());}Ok(())
        }
        // Only these exact current planned names can be excluded during
        // material publication. All other packs must be complete.
        self.complete_pack_pairs(s,&[pack,index],c)?;
        let mut h=Sha256::new();field(&mut h,b"gitdock/receiver-import-remaining-catalog/v1");
        for k in [self.root_id,self.objects_id,self.pack_id,self.heads_id]{h.update(k.0);}
        scan(&self.root,"",&format!("objects/pack/{pack}"),&format!("objects/pack/{index}"),&mut h,&mut(0,0),0,c)?;
        self.complete_pack_pairs(s,&[pack,index],c)?;Ok(Key(h.finalize().into()))
    }
}
fn receiver_complete_pack_pairs(s:&Session,c:&Cancel)->Result<()>{
    ReceiverImportAnchor::open(s,c)?.complete_pack_pairs(s,&[],c)
}
#[derive(Clone)]
struct ReceiverImportReceipt{base:Key,source:Key,source_seal:Key,receiver_rest:Key,root_id:Key,objects_id:Key,pack_id:Key,heads_id:Key,nonce:Key,pack_digest:Key,index_digest:Key,pack_len:u64,index_len:u64,remote:String,candidate:String,material_oid:String}
impl ReceiverImportReceipt{
    fn names(&self,format:&str)->Result<(String,String)>{material_names(&self.material_oid,format)}
    fn encode(&self)->Vec<u8>{let mut b=RI_MAGIC.to_vec();for k in [self.base,self.source,self.source_seal,self.receiver_rest,self.root_id,self.objects_id,self.pack_id,self.heads_id,self.nonce,self.pack_digest,self.index_digest]{b.extend(k.0);}
        b.extend(self.pack_len.to_be_bytes());b.extend(self.index_len.to_be_bytes());b.push(self.remote.len() as u8);b.extend(self.remote.as_bytes());b.extend(self.candidate.as_bytes());b.extend(self.material_oid.as_bytes());b}
    fn decode(raw:&[u8],base:&Receipt)->Result<Self>{
        let b=raw.strip_prefix(RI_MAGIC).ok_or_else(stale)?;let len=base.candidate.len();
        if b.len()<370+2*len{return Err(stale());}let n=b[368] as usize;if n==0||n>64||b.len()!=369+n+2*len{return Err(stale());}
        let k=|i:usize|b[i..i+32].try_into().map(Key).map_err(|_|stale());let text=|v:&[u8]|->Result<String>{Ok(std::str::from_utf8(v).map_err(|_|stale())?.into())};
        let r=Self{base:k(0)?,source:k(32)?,source_seal:k(64)?,receiver_rest:k(96)?,root_id:k(128)?,objects_id:k(160)?,pack_id:k(192)?,heads_id:k(224)?,nonce:k(256)?,pack_digest:k(288)?,index_digest:k(320)?,pack_len:u64::from_be_bytes(b[352..360].try_into().map_err(|_|stale())?),index_len:u64::from_be_bytes(b[360..368].try_into().map_err(|_|stale())?),remote:text(&b[369..369+n])?,candidate:text(&b[369+n..369+n+len])?,material_oid:text(&b[369+n+len..])?};
        if r.base!=base.plan()||!ordinary_remote_name(&r.remote)||!oid(&r.candidate,&base.format)||!oid(&r.material_oid,&base.format)||r.pack_len==0||r.index_len==0||r.pack_len>MAX_PACK as u64||r.index_len>MAX_PACK as u64||r.encode()!=raw{return Err(stale());}Ok(r)
    }
    fn plan(&self)->Key{domain(b"gitdock/ordinary-receiver-import-plan/v1",&self.encode())}
    fn record(&self)->RecordSpec{let b=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn pack_spec(&self)->RecordSpec{RecordSpec{kind:Kind::Backup,id:domain(b"gitdock/receiver-import-pack/v1",&self.plan().0),len:self.pack_len,digest:self.pack_digest}}
    fn index_spec(&self)->RecordSpec{RecordSpec{kind:Kind::Backup,id:domain(b"gitdock/receiver-import-index/v1",&self.plan().0),len:self.index_len,digest:self.index_digest}}
    fn backup_bytes(&self)->Vec<u8>{format!("GITDOCK-RECEIVER-INTENDED-ABSENT-V1\nrefs/heads/main\nobjects/pack/pack-{}.pack\nobjects/pack/pack-{}.idx\n",self.material_oid,self.material_oid).into_bytes()}
    fn backup(&self)->RecordSpec{let b=self.backup_bytes();RecordSpec{kind:Kind::Backup,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn confirmation(&self,base:&Receipt)->Confirmation{
        let mut dedup=self.base.0.to_vec();dedup.extend(self.source.0);dedup.extend(self.candidate.as_bytes());
        Confirmation{plan:self.plan(),dedup:domain(b"gitdock/receiver-import-once/v1",&dedup),fingerprint:key(&self.encode()),repository:self.source,intent:Intent::Push,resources:vec![self.source,base.receiver_id]}
    }
    fn filename(plan:&[u8])->Result<String>{if plan.len()!=32{return Err(invalid());}Ok(format!("ordinary-receiver-import-{}.enrollment",plan.iter().map(|b|format!("{b:02x}")).collect::<String>()))}
    fn save(&self,root:&Path)->Result<()>{let spec=self.record();let mut b=RI_ENROLL.to_vec();b.extend(spec.id.0);b.extend(spec.digest.0);b.extend(spec.len.to_be_bytes());
        let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(root.join(Self::filename(&spec.id.0)?)).map_err(|_|stale())?;
        f.write_all(&b).and_then(|_|f.sync_all()).map_err(|_|stale())?;fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|stale())}
    fn load(s:&Session,id:&[u8],c:&Cancel)->Result<Self>{
        let path=s.root.join(Self::filename(id)?);if fs::symlink_metadata(&path).map_err(|_|stale())?.mode()&0o777!=0o600{return Err(stale());}
        let raw=regular(&path,512)?;let b=raw.strip_prefix(RI_ENROLL).ok_or_else(stale)?;if b.len()!=72||b[..32]!=*id{return Err(stale());}
        let spec=RecordSpec{kind:Kind::Receipt,id:Key(b[..32].try_into().map_err(|_|stale())?),digest:Key(b[32..64].try_into().map_err(|_|stale())?),len:u64::from_be_bytes(b[64..].try_into().map_err(|_|stale())?)};
        if spec.len==0||spec.len>1024{return Err(stale());}let store=s.store.as_ref().ok_or_else(stale)?;let mut raw=vec![];
        store.read(spec,||*c.borrow()).map_err(store_err)?.read_to_end(&mut raw).map_err(|_|stale())?;let r=Self::decode(&raw,&s.receipt)?;
        if r.plan()!=spec.id||r.record().digest!=spec.digest{return Err(stale());}let mut backup=vec![];
        store.read(r.backup(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut backup).map_err(|_|stale())?;if backup!=r.backup_bytes(){return Err(stale());}Ok(r)
    }
    fn material(&self,s:&Session,c:&Cancel)->Result<PackMaterial>{
        let store=s.store.as_ref().ok_or_else(stale)?;let mut pack=vec![];let mut index=vec![];
        store.read(self.pack_spec(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut pack).map_err(|_|stale())?;
        store.read(self.index_spec(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut index).map_err(|_|stale())?;
        if pack.len() as u64!=self.pack_len||index.len() as u64!=self.index_len||key(&pack)!=self.pack_digest||key(&index)!=self.index_digest{return Err(stale());}Ok(PackMaterial{oid:self.material_oid.clone(),pack,index})
    }
    fn anchor(&self,s:&Session,a:&ReceiverImportAnchor,c:&Cancel)->Result<()>{
        a.check(s,c)?;if (a.root_id,a.objects_id,a.pack_id,a.heads_id)!=(self.root_id,self.objects_id,self.pack_id,self.heads_id){return Err(stale());}Ok(())
    }
    fn state(&self,s:&Session,a:&ReceiverImportAnchor,c:&Cancel)->Result<MaterialState>{
        self.anchor(s,a,c)?;let(p,i)=self.names(&s.receipt.format)?;
        let(pack,fp)=exact_material(&a.pack,&p,self.pack_len,self.pack_digest)?;let(index,fi)=exact_material(&a.pack,&i,self.index_len,self.index_digest)?;
        self.anchor(s,a,c)?;Ok(MaterialState{pack,index,foreign:fp||fi})
    }
    fn rest(&self,s:&Session,a:&ReceiverImportAnchor,c:&Cancel)->Result<bool>{self.anchor(s,a,c)?;let(p,i)=self.names(&s.receipt.format)?;Ok(a.rest(s,&p,&i,c)?==self.receiver_rest)}
}
fn receiver_import_material(exe:&Path,format:&str,candidate:&str,pack:&[u8],c:&Cancel)->Result<PackMaterial>{
    verify_ordinary_pack(exe,format,candidate,None,pack,c)?;
    let root=tempfile::Builder::new().prefix("gitdock-receiver-material-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
    let mut n=Native::install(root.path(),exe,build_pin()?)?;n.no_external=true;n.init(Repo::Receiver,format,c)?;
    let response=line(n.run(Repo::Receiver,&["-c","pack.writeReverseIndex=false","index-pack","--stdin","--strict"],Some(pack),c)?)?;
    let id=response.strip_prefix("pack\t").filter(|s|oid(s,format)).ok_or_else(stale)?.to_owned();let (p,i)=material_names(&id,format)?;let path=n.path(Repo::Receiver).join("objects/pack");
    let material=PackMaterial{oid:id,pack:regular(&path.join(p),MAX_PACK)?,index:regular(&path.join(i),MAX_PACK)?};
    if material.pack!=pack{return Err(stale());}verify_import_material(exe,format,candidate,None,&material,c)?;Ok(material)
}
fn receiver_import_source(s:&Session,a:&OrdinaryAnchor,r:&ReceiverImportReceipt,c:&Cancel)->Result<()>{
    if a.id!=r.source||a.remote!=r.remote||local_publish_source_seal(a,&s.receipt.format,&r.candidate,c)?.0!=r.source_seal{return Err(stale());}
    let pack=import_source_query(s,a,&r.candidate,true,c)?;verify_ordinary_pack(&s.native.exe,&s.receipt.format,&r.candidate,None,&pack,c)?;
    if local_publish_source_seal(a,&s.receipt.format,&r.candidate,c)?.0!=r.source_seal{return Err(stale());}Ok(())
}
fn receiver_import_absent(s:&Session,c:&Cancel)->Result<()>{
    if local_publish_receiver(s,c)?.1.is_some(){return Err(denied());}Ok(())
}
fn receiver_import_missing(s:&Session,candidate:&str,c:&Cancel)->Result<()>{
    let row=s.native.run(Repo::Receiver,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(format!("{candidate}\n").as_bytes()),c)?;
    if row!=format!("{candidate} missing\n").as_bytes(){return Err(failure(pb::ErrorCode::Unsupported,"候选已在受控接收器中或无法确定缺失；不导入或覆盖"));}Ok(())
}
fn receiver_import_scene(s:&Session,a:&ReceiverImportAnchor,r:&ReceiverImportReceipt,c:&Cancel)->Result<MaterialState>{
    if !r.rest(s,a,c)?||!a.main_absent(){return Err(stale());}
    let state=r.state(s,a,c)?;if state.foreign{return Err(stale());}Ok(state)
}
fn receiver_import_closure(s:&Session,a:&ReceiverImportAnchor,r:&ReceiverImportReceipt,c:&Cancel)->Result<()>{
    let state=receiver_import_scene(s,a,r,c)?;if !state.pack||!state.index{return Err(stale());}
    let (p,_)=r.names(&s.receipt.format)?;
    s.native.run(Repo::Receiver,&["index-pack","--verify","--strict",&format!("objects/pack/{p}")],None,c)?;
    if s.native.run(Repo::Receiver,&["cat-file","-t",&r.candidate],None,c)?!=b"commit\n"{return Err(stale());}
    let pack=s.native.run(Repo::Receiver,&["pack-objects","--stdout","--revs"],Some(format!("{}\n",r.candidate).as_bytes()),c)?;
    verify_ordinary_pack(&s.native.exe,&s.receipt.format,&r.candidate,None,&pack,c)?;
    receiver_import_absent(s,c)?;
    let state=receiver_import_scene(s,a,r,c)?;if !state.pack||!state.index{return Err(stale());}Ok(())
}
fn receiver_import_observation(s:&Session,source:&OrdinaryAnchor,a:&ReceiverImportAnchor,r:&ReceiverImportReceipt,t:Task,tree:String,c:&Cancel)->pb::OrdinaryReceiverImportObservation{
    let source_verified=receiver_import_source(s,source,r,c).is_ok();
    let state=r.state(s,a,c).unwrap_or_default();let remaining=r.rest(s,a,c).unwrap_or(false);
    let absent=r.anchor(s,a,c).is_ok()&&a.main_absent();
    let closure=remaining&&absent&&state.pack&&state.index&&!state.foreign&&receiver_import_closure(s,a,r,c).is_ok();
    let source_verified=source_verified&&local_publish_source_seal(source,&s.receipt.format,&r.candidate,c).is_ok_and(|v|v.0==r.source_seal);
    let completed=t.state==State::Completed&&closure&&source_verified;
    let (pack,index)=r.names(&s.receipt.format).unwrap_or_default();
    pb::OrdinaryReceiverImportObservation{tree_id:tree,remote_name:r.remote.clone(),workspace_id:s.id.clone(),plan_id:r.plan().0.to_vec(),candidate_oid:r.candidate.clone(),pack_filename:pack,index_filename:index,task_id:t.id,sequence:t.sequence,pack_present_verified:state.pack,index_present_verified:state.index,foreign_material_observed:state.foreign,receiver_remaining_catalog_verified:remaining,receiver_closure_verified:closure,receiver_main_absent:absent,source_verified,completed,unknown:!completed,source_write_performed:false,network_used:false,reference_written:false,replay_performed:false}
}
pub(crate) async fn ordinary_receiver_import_prepare(exe:PathBuf,source:String,workspace:String,remote:String,candidate:String,config:[u8;32],index:[u8;32],pack:Vec<u8>,c:Cancel)->Result<pb::OrdinaryReceiverImportPlan>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&remote,&c)?;let s=ordinary_vault(&exe,&a,&workspace,&c)?;
        let (source_seal,cfg,ix)=local_publish_source_seal(&a,&s.receipt.format,&candidate,&c)?;if cfg!=Key(config)||ix!=Key(index)||!oid(&candidate,&s.receipt.format){return Err(stale());}
        receiver_import_absent(&s,&c)?;receiver_import_missing(&s,&candidate,&c)?;
        let material=receiver_import_material(&exe,&s.receipt.format,&candidate,&pack,&c)?;
        let anchor=ReceiverImportAnchor::open(&s,&c)?;let(p,i)=material_names(&material.oid,&s.receipt.format)?;
        let rest=anchor.rest(&s,&p,&i,&c)?;let mut nonce=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut nonce)).map_err(|_|denied())?;
        let r=ReceiverImportReceipt{base:s.receipt.plan(),source:a.id,source_seal,receiver_rest:rest,root_id:anchor.root_id,objects_id:anchor.objects_id,pack_id:anchor.pack_id,heads_id:anchor.heads_id,nonce:Key(nonce),pack_digest:key(&material.pack),index_digest:key(&material.index),pack_len:material.pack.len() as u64,index_len:material.index.len() as u64,remote,candidate,material_oid:material.oid};
        let state=receiver_import_scene(&s,&anchor,&r,&c)?;if state.pack||state.index{return Err(stale());}
        receiver_import_source(&s,&a,&r,&c)?;receiver_import_missing(&s,&r.candidate,&c)?;
        let store=s.store.as_ref().ok_or_else(stale)?;store.publish(r.backup(),Cursor::new(r.backup_bytes()),||*c.borrow()).map_err(store_err)?;
        store.publish(r.pack_spec(),Cursor::new(material.pack),||*c.borrow()).map_err(store_err)?;store.publish(r.index_spec(),Cursor::new(material.index),||*c.borrow()).map_err(store_err)?;
        store.publish(r.record(),Cursor::new(r.encode()),||*c.borrow()).map_err(store_err)?;r.save(&s.root)?;
        let state=receiver_import_scene(&s,&anchor,&r,&c)?;if state.pack||state.index||local_publish_source_seal(&a,&s.receipt.format,&r.candidate,&c)?.0!=r.source_seal{return Err(stale());}
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        Ok(pb::OrdinaryReceiverImportPlan{workspace_id:workspace,remote_name:r.remote.clone(),plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),challenge:challenge.to_vec(),candidate_oid:r.candidate.clone(),pack_filename:p,index_filename:i,pack_bytes:r.pack_len,index_bytes:r.index_len,actual_candidate_missing:true,durable_material_and_absence_verified:true,receiver_main_absent:true,source_index_verified:true,..Default::default()})
    }).await.map_err(|_|stale())?
}
pub(crate) async fn ordinary_receiver_import_confirm(exe:PathBuf,source:String,q:pb::OrdinaryReceiverImportConfirm,c:Cancel)->Result<pb::OrdinaryReceiverImportObservation>{
    tokio::task::spawn_blocking(move||{
        if !q.explicitly_confirmed{return Err(invalid());}
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;
        let r=ReceiverImportReceipt::load(&s,&q.plan_id,&c)?;if q.receipt_digest.as_slice()!=r.record().digest.0.as_slice(){return Err(stale());}
        let anchor=ReceiverImportAnchor::open(&s,&c)?;let before=receiver_import_scene(&s,&anchor,&r,&c)?;if before.pack||before.index{return Err(stale());}
        receiver_import_source(&s,&a,&r,&c)?;receiver_import_absent(&s,&c)?;receiver_import_missing(&s,&r.candidate,&c)?;
        let material=r.material(&s,&c)?;verify_import_material(&exe,&s.receipt.format,&r.candidate,None,&material,&c)?;
        let pack_stage=stage_anonymous(&anchor.pack,&material.pack,r.pack_digest,&c)?;let index_stage=stage_anonymous(&anchor.pack,&material.index,r.index_digest,&c)?;
        let cf=r.confirmation(&s.receipt);let ledger=s.ledger.as_mut().ok_or_else(stale)?;let submitted=ledger.submit(&cf).map_err(ledger_err)?;
        let Some(ticket)=submitted.ticket else{return Err(stale());};let running=ledger.claim(ticket).map_err(ledger_err)?;
        let result=(||{
            let before=receiver_import_scene(&s,&anchor,&r,&c)?;if before.pack||before.index||local_publish_source_seal(&a,&s.receipt.format,&r.candidate,&c)?.0!=r.source_seal{return Err(stale());}
            let (p,i)=r.names(&s.receipt.format)?;
            link_anonymous(&pack_stage,&anchor.pack,&p,&c)?;
            // From the first successful link, any partial outcome is
            // durable Unknown. Never unlink, replay or write a receiver ref.
            check(&c)?;let partial=receiver_import_scene(&s,&anchor,&r,&c)?;if !partial.pack||partial.index||local_publish_source_seal(&a,&s.receipt.format,&r.candidate,&c)?.0!=r.source_seal{return Err(stale());}
            link_anonymous(&index_stage,&anchor.pack,&i,&c)?;
            receiver_import_closure(&s,&anchor,&r,&c)?;receiver_import_source(&s,&a,&r,&c)?;
            let done=receiver_import_scene(&s,&anchor,&r,&c)?;if !done.pack||!done.index{return Err(stale());}Ok(())
        })();
        let outcome=if result.is_ok(){Outcome::Completed(domain(b"gitdock/receiver-import-observed/v1",&r.encode()))}else{Outcome::Unknown};
        let task=s.ledger.as_mut().ok_or_else(stale)?.record_outcome(running,outcome).map_err(ledger_err)?;
        let (_sender,terminal)=tokio::sync::watch::channel(false);
        Ok(receiver_import_observation(&s,&a,&anchor,&r,task,q.tree_id,&terminal))
    }).await.map_err(|_|stale())?
}
pub(crate) async fn ordinary_receiver_import_recheck(exe:PathBuf,source:String,q:pb::OrdinaryReceiverImportRecheck,c:Cancel)->Result<pb::OrdinaryReceiverImportObservation>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;let r=ReceiverImportReceipt::load(&s,&q.plan_id,&c)?;
        if a.id!=r.source||a.remote!=r.remote{return Err(denied());}
        let anchor=ReceiverImportAnchor::open(&s,&c)?;let ledger=s.ledger.as_ref().ok_or_else(stale)?;let t=ledger.lookup_plan(r.source,r.plan()).map_err(ledger_err)?.ok_or_else(stale)?;let task=ledger.verify_identity(t.id,&r.confirmation(&s.receipt)).map_err(ledger_err)?;
        let material=r.material(&s,&c)?;verify_import_material(&exe,&s.receipt.format,&r.candidate,None,&material,&c)?;
        let mut obs=receiver_import_observation(&s,&a,&anchor,&r,task,q.tree_id,&c);
        check(&c)?;
        if obs.receiver_closure_verified&&obs.source_verified&&matches!(task.state,State::Running|State::Unknown|State::CancelRequested|State::Partial|State::Paused){
            let t=s.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(domain(b"gitdock/receiver-import-observed/v1",&r.encode()))).map_err(ledger_err)?;
            obs.sequence=t.sequence;obs.completed=t.state==State::Completed;obs.unknown=!obs.completed;
        }else if matches!(task.state,State::Running|State::CancelRequested|State::Partial|State::Paused){
            // Existing exclusive durable Store lease fences the old process.
            // Persist the unresolved interrupted result, never create a ticket.
            let t=s.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Unknown).map_err(ledger_err)?;
            obs.sequence=t.sequence;obs.completed=false;obs.unknown=true;
        }Ok(obs)
    }).await.map_err(|_|stale())?
}
