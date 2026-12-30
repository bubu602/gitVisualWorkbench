// Included in the Linux owned-local module. Fixed ordinary ref-only authority.
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::{ambient_authority,fs::{Dir,OpenOptions as CapOpen,OpenOptionsExt as CapOpenExt}};

fn cid(m:&cap_std::fs::Metadata)->(u64,u64){(cap_fs_ext::MetadataExt::dev(m),cap_fs_ext::MetadataExt::ino(m))}
fn cnlink(m:&cap_std::fs::Metadata)->u64{cap_fs_ext::MetadataExt::nlink(m)}
fn ordinary_remote_name(name:&str)->bool{
    !name.is_empty()&&name.len()<=64&&name.as_bytes()[0].is_ascii_alphanumeric()&&name.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-'))&&!name.contains("..")&&!name.ends_with('.')&&!name.ends_with(".lock")
}
fn dmeta(d:&Dir)->Result<fs::Metadata>{
    let m=d.try_clone().map_err(|_|stale())?.into_std_file().metadata().map_err(|_|stale())?;
    if !m.is_dir()||!owner_md(&m)||m.mode()&0o022!=0{return Err(denied());}Ok(m)
}
fn anchored_child(d:&Dir,name:&str)->Result<Option<Dir>>{
    let m=match d.symlink_metadata(name){Ok(m)=>m,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(_)=>return Err(stale())};
    if !m.is_dir(){return Err(denied());}
    let child=d.open_dir_nofollow(name).map_err(|_|denied())?;
    let md=dmeta(&child)?;
    if cid(&m)!=(md.dev(),md.ino()){return Err(stale());}
    crate::worktree_capture::same_volume_directory(d,&child)?;
    Ok(Some(child))
}
fn anchored_read_meta(d:&Dir,name:&str,cap:usize)->Result<Option<(Vec<u8>,fs::Metadata)>>{
    let m=match d.symlink_metadata(name){Ok(m)=>m,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(_)=>return Err(stale())};
    if !m.is_file()||cnlink(&m)!=1||m.len()>cap as u64{return Err(denied());}
    let mut opts=CapOpen::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let file=d.open_with(name,&opts).map_err(|_|denied())?;
    crate::worktree_capture::same_volume_regular_file(d,&file)?;
    let mut f=file.into_std();let actual=f.metadata().map_err(|_|stale())?;
    if !owner_md(&actual)||actual.mode()&0o022!=0||(actual.dev(),actual.ino())!=cid(&m)||actual.len()!=m.len(){return Err(stale());}
    let mut bytes=vec![];(&mut f).take(cap as u64+1).read_to_end(&mut bytes).map_err(|_|stale())?;
    let after=d.symlink_metadata(name).map_err(|_|stale())?;let actual_after=f.metadata().map_err(|_|stale())?;
    if (actual.mtime(),actual.mtime_nsec(),actual.ctime(),actual.ctime_nsec())!=(actual_after.mtime(),actual_after.mtime_nsec(),actual_after.ctime(),actual_after.ctime_nsec())||m.modified().ok()!=after.modified().ok()||!after.is_file()||cnlink(&after)!=1||cid(&after)!=(actual.dev(),actual.ino())||after.len()!=actual.len()||bytes.len()!=actual.len() as usize{return Err(stale());}
    Ok(Some((bytes,actual)))
}
fn anchored_read(d:&Dir,name:&str,cap:usize)->Result<Option<Vec<u8>>>{Ok(anchored_read_meta(d,name,cap)?.map(|p|p.0))}
fn anchored_absent(d:&Dir,parts:&[&str])->Result<()>{
    if parts.len()==1{return match d.symlink_metadata(parts[0]){Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),_=>Err(denied())};}
    match anchored_child(d,parts[0])?{Some(child)=>anchored_absent(&child,&parts[1..]),None=>Ok(())}
}
fn d_sync(d:&Dir)->Result<()>{
    let mut opts=CapOpen::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_DIRECTORY|libc::O_NONBLOCK);
    let f=d.open_with(".",&opts).map_err(|_|stale())?.into_std();let m=f.metadata().map_err(|_|stale())?;
    let actual=dmeta(d)?;if (m.dev(),m.ino())!=(actual.dev(),actual.ino()){return Err(stale());}f.sync_all().map_err(|_|stale())
}
fn dkey(d:&Dir)->Result<Key>{
    let m=dmeta(d)?;let mut h=Sha256::new();field(&mut h,b"gitdock/ordinary-anchor/v1");h.update(m.dev().to_be_bytes());h.update(m.ino().to_be_bytes());h.update(crate::worktree_capture::dir_mount(d)?.to_be_bytes());Ok(Key(h.finalize().into()))
}
#[derive(Clone,PartialEq,Eq)]
struct OldRef{oid:String,seal:Key,mode:u32}
fn expected_ref(dir:&Dir,format:&str)->Result<Option<OldRef>>{
    let Some((raw,m))=anchored_read_meta(dir,"main",128)?else{return Ok(None);};
    let id=line(raw.clone())?;if !oid(&id,format)||m.mode()&0o7000!=0{return Err(stale());}
    let mut h=Sha256::new();field(&mut h,b"gitdock/ordinary-old-ref/v2");field(&mut h,&raw);
    h.update(m.dev().to_be_bytes());h.update(m.ino().to_be_bytes());h.update(m.mode().to_be_bytes());
    h.update(m.mtime().to_be_bytes());h.update(m.mtime_nsec().to_be_bytes());h.update(m.ctime().to_be_bytes());h.update(m.ctime_nsec().to_be_bytes());
    Ok(Some(OldRef{oid:id,seal:Key(h.finalize().into()),mode:m.mode()&0o777}))
}
struct OrdinaryAnchor{path:PathBuf,root:Dir,git:Dir,refs:Dir,remote:String,id:Key}
impl OrdinaryAnchor{
    fn open(path:&Path,remote:&str,c:&Cancel)->Result<Self>{
        check(c)?;if !ordinary_remote_name(remote)||!path.is_absolute()||path.canonicalize().map_err(|_|denied())?!=path{return Err(denied());}
        let root=Dir::open_ambient_dir(path,ambient_authority()).map_err(|_|denied())?;
        let git=anchored_child(&root,".git")?.ok_or_else(denied)?;
        let refs=anchored_child(&git,"refs")?.ok_or_else(denied)?;
        let mut h=Sha256::new();field(&mut h,b"gitdock/ordinary-source/v1");field(&mut h,path.as_os_str().as_encoded_bytes());
        for d in [&root,&git,&refs]{h.update(dkey(d)?.0);}
        let s=Self{path:path.into(),root,git,refs,remote:remote.into(),id:Key(h.finalize().into())};s.check(c)?;Ok(s)
    }
    fn check(&self,c:&Cancel)->Result<()>{
        check(c)?;let m=dmeta(&self.root)?;let named=fs::symlink_metadata(&self.path).map_err(|_|stale())?;
        if !named.is_dir()||(m.dev(),m.ino())!=(named.dev(),named.ino())||self.path.canonicalize().map_err(|_|stale())?!=self.path{return Err(stale());}
        let git=anchored_child(&self.root,".git")?.ok_or_else(stale)?;let refs=anchored_child(&git,"refs")?.ok_or_else(stale)?;
        if dkey(&git)?!=dkey(&self.git)?||dkey(&refs)?!=dkey(&self.refs)?{return Err(stale());}
        for p in ["packed-refs","reftable","commondir","worktrees","shallow","config.worktree","config.lock","MERGE_HEAD","REBASE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","rebase-merge","rebase-apply"]{anchored_absent(&self.git,&[p])?;}
        for p in [&["objects","info","alternates"][..],&["objects","info","http-alternates"][..],&["refs","replace"][..],&["logs","refs","remotes",&self.remote,"main"][..]]{anchored_absent(&self.git,p)?;}
        if anchored_read(&self.git,"HEAD",128)?.as_deref()!=Some(b"ref: refs/heads/main\n"){return Err(denied());}
        Ok(())
    }
    fn config(&self)->Result<Vec<u8>>{anchored_read(&self.git,"config",64*1024)?.ok_or_else(stale)}
    fn head(&self,format:&str)->Result<String>{
        let heads=anchored_child(&self.refs,"heads")?.ok_or_else(stale)?;
        let h=line(anchored_read(&heads,"main",128)?.ok_or_else(stale)?)?;
        if !oid(&h,format){return Err(stale());}Ok(h)
    }
    fn tracking(&self,create:bool)->Result<Option<Dir>>{
        fn child(d:&Dir,name:&str,create:bool)->Result<Option<Dir>>{
            if let Some(x)=anchored_child(d,name)?{return Ok(Some(x));}
            if !create{return Ok(None);}
            d.create_dir(name).map_err(|_|stale())?;d_sync(d)?;Ok(Some(anchored_child(d,name)?.ok_or_else(stale)?))
        }
        let Some(remotes)=child(&self.refs,"remotes",create)? else{return Ok(None);};child(&remotes,&self.remote,create)
    }
    fn namespace(&self)->Result<Key>{
        let mut h=Sha256::new();field(&mut h,b"gitdock/ordinary-namespace/v1");
        if let Some(remotes)=anchored_child(&self.refs,"remotes")?{
            h.update(dkey(&remotes)?.0);
            if let Some(d)=anchored_child(&remotes,&self.remote)?{h.update(dkey(&d)?.0);}
        }
        Ok(Key(h.finalize().into()))
    }
    fn old_ref(&self,format:&str)->Result<Option<OldRef>>{
        let Some(d)=self.tracking(false)?else{return Ok(None);};
        if !matches!(d.symlink_metadata("main.lock"),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(busy());}
        expected_ref(&d,format)
    }
    fn tip(&self,format:&str)->Result<Option<String>>{Ok(self.old_ref(format)?.map(|p|p.oid))}
    fn publish_expected(&self,r:&OrdinaryReceipt,format:&str,c:&Cancel)->Result<()>{self.publish_expected_head(r,r.head(),format,c)}
    fn publish_expected_head(&self,r:&OrdinaryReceipt,expected_head:&str,format:&str,c:&Cancel)->Result<()>{
        self.publish_expected_head_checked(r,expected_head,format,c,||Ok(()))
    }
    fn publish_expected_head_checked(&self,r:&OrdinaryReceipt,expected_head:&str,format:&str,c:&Cancel,validate:impl FnOnce()->Result<()>)->Result<()>{
        self.check(c)?;if self.id!=r.source||key(&self.config()?)!=r.config||self.head(format)?!=expected_head||self.namespace()?!=r.namespace||self.old_ref(format)?!=r.old{return Err(stale());}
        let dir=self.tracking(r.old.is_none())?.ok_or_else(stale)?;
        let dir_key=dkey(&dir)?;
        let mode=r.old.as_ref().map(|x|x.mode).unwrap_or(0o644);
        let mut opts=CapOpen::new();opts.write(true).create_new(true).follow(FollowSymlinks::No).mode(mode).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
        let file=dir.open_with("main.lock",&opts).map_err(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{busy()}else{stale()})?;
        let mut f=file.into_std();let md=f.metadata().map_err(|_|stale())?;
        if !owner_md(&md)||!md.is_file()||md.nlink()!=1{return Err(stale());}
        struct Guard<'a>{d:&'a Dir,id:(u64,u64),linked:bool}
        impl Drop for Guard<'_>{fn drop(&mut self){if !self.linked&&self.d.symlink_metadata("main.lock").is_ok_and(|m|m.is_file()&&cnlink(&m)==1&&cid(&m)==self.id){let _=self.d.remove_file("main.lock");}}}
        let mut guard=Guard{d:&dir,id:(md.dev(),md.ino()),linked:false};
        f.write_all(format!("{}\n",r.candidate).as_bytes()).and_then(|_|f.set_permissions(fs::Permissions::from_mode(mode))).and_then(|_|f.sync_all()).map_err(|_|stale())?;
        self.check(c)?;
        if self.id!=r.source||key(&self.config()?)!=r.config||self.head(format)?!=expected_head||dkey(&self.tracking(false)?.ok_or_else(stale)?)?!=dir_key{return Err(stale());}
        let lock=dir.symlink_metadata("main.lock").map_err(|_|stale())?;
        if !lock.is_file()||cnlink(&lock)!=1||cid(&lock)!=guard.id{return Err(stale());}
        // While holding the exact native Git lock, re-read old bytes, inode,
        // mode and timestamps. No force and no deletion operation exists.
        if expected_ref(&dir,format)?!=r.old{return Err(stale());}
        if let Some((_,seal))=&r.present{if ordinary_object_seal(self,format,c)?!=*seal{return Err(stale());}}
        validate()?;
        // The checked import callback may read the exact material. Repeat
        // cancellation, source anchors, HEAD/config/old ref and lock identity
        // immediately before the irreversible native lockfile publication.
        self.check(c)?;
        if self.id!=r.source||key(&self.config()?)!=r.config||self.head(format)?!=expected_head||dkey(&self.tracking(false)?.ok_or_else(stale)?)?!=dir_key||expected_ref(&dir,format)?!=r.old{return Err(stale());}
        let lock=dir.symlink_metadata("main.lock").map_err(|_|stale())?;
        if !lock.is_file()||cnlink(&lock)!=1||cid(&lock)!=guard.id{return Err(stale());}
        if r.old.is_some(){
            // Same atomic lockfile replacement used by a cooperative native
            // Git ref writer. Existing value is eligible only after independent
            // ancestry verification and exact expected-old observation.
            dir.rename("main.lock",&dir,"main").map_err(|_|stale())?;
            guard.linked=true;d_sync(&dir)?;
            let installed=dir.symlink_metadata("main").map_err(|_|stale())?;
            if !installed.is_file()||cnlink(&installed)!=1||cid(&installed)!=guard.id{return Err(stale());}
        }else{
            // Stronger absent-only no-replace publication.
            dir.hard_link("main.lock",&dir,"main").map_err(|_|stale())?;guard.linked=true;d_sync(&dir)?;
            let linked=dir.symlink_metadata("main").map_err(|_|stale())?;let lock=dir.symlink_metadata("main.lock").map_err(|_|stale())?;
            if !linked.is_file()||cnlink(&linked)!=2||cid(&linked)!=guard.id||cid(&lock)!=guard.id{return Err(stale());}
            dir.remove_file("main.lock").map_err(|_|stale())?;d_sync(&dir)?;
        }
        self.check(c)?;if self.tip(format)?.as_deref()!=Some(r.candidate.as_str()){return Err(stale());}Ok(())
    }
}
const ORD_MAGIC:&[u8]=b"GITDOCK-ORDINARY-TRACKING-RECEIPT-V1\0";
const ORD_FF_MAGIC:&[u8]=b"GITDOCK-ORDINARY-TRACKING-RECEIPT-V2\0";
const ORD_V3_MAGIC:&[u8]=b"GITDOCK-ORDINARY-TRACKING-RECEIPT-V3\0";
const ORD_ENROLL:&[u8]=b"GITDOCK-ORDINARY-TRACKING-ENROLLMENT-V1\0";
#[derive(Clone)]
struct OrdinaryReceipt{base:Key,source:Key,config:Key,namespace:Key,receiver:Key,remote:String,candidate:String,old:Option<OldRef>,present:Option<(String,Key)>}
impl OrdinaryReceipt{
    fn head(&self)->&str{self.present.as_ref().map(|p|p.0.as_str()).unwrap_or(&self.candidate)}
    fn encode(&self)->Vec<u8>{
        let mut b=if self.present.is_some(){ORD_V3_MAGIC.to_vec()}else if self.old.is_some(){ORD_FF_MAGIC.to_vec()}else{ORD_MAGIC.to_vec()};for k in [self.base,self.source,self.config,self.namespace,self.receiver]{b.extend(k.0);}
        b.push(self.remote.len() as u8);b.extend(self.remote.as_bytes());b.extend(self.candidate.as_bytes());
        if let Some((head,seal))=&self.present{b.push(u8::from(self.old.is_some()));b.extend(head.as_bytes());b.extend(seal.0);}
        if let Some(old)=&self.old{b.extend(old.oid.as_bytes());b.extend(old.seal.0);b.extend(old.mode.to_be_bytes());}b
    }
    fn decode(b:&[u8],base:&Receipt)->Result<Self>{
        let (raw,mut ff,v3)=if let Some(x)=b.strip_prefix(ORD_V3_MAGIC){(x,false,true)}else if let Some(x)=b.strip_prefix(ORD_FF_MAGIC){(x,true,false)}else{(b.strip_prefix(ORD_MAGIC).ok_or_else(stale)?,false,false)};
        let oid_len=base.candidate.len();if raw.len()<162+oid_len{return Err(stale());}
        let k=|i:usize|raw[i..i+32].try_into().map(Key).map_err(|_|stale());
        let n=raw[160] as usize;let candidate_end=161+n+oid_len;
        if n==0||n>64||raw.len()<candidate_end{return Err(stale());}
        let (end,present)=if v3{
            let end=candidate_end+1+oid_len+32;if raw.len()<end||raw[candidate_end]>1{return Err(stale());}
            ff=raw[candidate_end]==1;
            let head=std::str::from_utf8(&raw[candidate_end+1..candidate_end+1+oid_len]).map_err(|_|stale())?.to_owned();
            if !oid(&head,&base.format){return Err(stale());}
            (end,Some((head,k(candidate_end+1+oid_len)?)))
        }else{(candidate_end,None)};
        if raw.len()!=end+if ff{oid_len+36}else{0}{return Err(stale());}
        let old=if ff{
            let value=std::str::from_utf8(&raw[end..end+oid_len]).map_err(|_|stale())?.to_owned();
            let seal=k(end+oid_len)?;let mode=u32::from_be_bytes(raw[end+oid_len+32..].try_into().map_err(|_|stale())?);
            if !oid(&value,&base.format)||mode>0o777||mode&0o022!=0{return Err(stale());}Some(OldRef{oid:value,seal,mode})
        }else{None};
        let r=Self{base:k(0)?,source:k(32)?,config:k(64)?,namespace:k(96)?,receiver:k(128)?,remote:std::str::from_utf8(&raw[161..161+n]).map_err(|_|stale())?.into(),candidate:std::str::from_utf8(&raw[161+n..candidate_end]).map_err(|_|stale())?.into(),old,present};
        if !ordinary_remote_name(&r.remote)||r.base!=base.plan()||!oid(&r.candidate,&base.format)||!v3&&!ff&&r.candidate!=base.candidate||r.present.as_ref().is_some_and(|p|p.0==r.candidate)||r.old.as_ref().is_some_and(|p|p.oid==r.candidate)||r.encode()!=b{return Err(stale());}Ok(r)
    }
    fn plan(&self)->Key{domain(b"gitdock/ordinary-tracking-plan/v1",&self.encode())}
    fn record(&self)->RecordSpec{let b=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn backup_bytes(&self)->Vec<u8>{
        if let Some(old)=&self.old{format!("GITDOCK-ORDINARY-REF-BACKUP-V2\nrefs/remotes/{}/main\nmode={:03o}\nexact-old-ref-bytes:\n{}\n",self.remote,old.mode,old.oid).into_bytes()}
        else{format!("GITDOCK-ORDINARY-REF-BACKUP-V1\nrefs/remotes/{}/main\nexpected=absent\n",self.remote).into_bytes()}
    }
    fn backup(&self)->RecordSpec{let b=self.backup_bytes();RecordSpec{kind:Kind::Backup,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn confirmation(&self,base:&Receipt)->Confirmation{Confirmation{plan:self.plan(),dedup:domain(b"gitdock/ordinary-tracking-once/v1",&self.plan().0),fingerprint:key(&self.encode()),repository:self.source,intent:Intent::Branch,resources:vec![self.source,base.receiver_id]}}
    fn filename(plan:&[u8])->Result<String>{if plan.len()!=32{return Err(invalid());}Ok(format!("ordinary-tracking-{}.enrollment",plan.iter().map(|b|format!("{b:02x}")).collect::<String>()))}
    fn save(&self,root:&Path)->Result<()>{
        let spec=self.record();let mut b=ORD_ENROLL.to_vec();for k in [spec.id,spec.digest]{b.extend(k.0);}b.extend(spec.len.to_be_bytes());
        let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(root.join(Self::filename(&spec.id.0)?)).map_err(|_|stale())?;
        f.write_all(&b).and_then(|_|f.sync_all()).map_err(|_|stale())?;fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|stale())
    }
    fn load(s:&Session,plan:&[u8],c:&Cancel)->Result<Self>{
        let path=s.root.join(Self::filename(plan)?);if fs::symlink_metadata(&path).map_err(|_|stale())?.mode()&0o777!=0o600{return Err(stale());}
        let bytes=regular(&path,512)?;let b=bytes.strip_prefix(ORD_ENROLL).ok_or_else(stale)?;
        if b.len()!=72||b[..32]!=*plan{return Err(stale());}
        let spec=RecordSpec{kind:Kind::Receipt,id:Key(b[..32].try_into().map_err(|_|stale())?),digest:Key(b[32..64].try_into().map_err(|_|stale())?),len:u64::from_be_bytes(b[64..].try_into().map_err(|_|stale())?)};
        if spec.len==0||spec.len>640{return Err(stale());}
        let store=s.store.as_ref().ok_or_else(stale)?;let mut raw=Vec::new();store.read(spec,||*c.borrow()).map_err(store_err)?.read_to_end(&mut raw).map_err(|_|stale())?;
        let r=Self::decode(&raw,&s.receipt)?;if r.plan()!=spec.id||r.record().digest!=spec.digest{return Err(stale());}
        let mut backup=Vec::new();store.read(r.backup(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut backup).map_err(|_|stale())?;
        if backup!=r.backup_bytes(){return Err(stale());}Ok(r)
    }
}
fn ordinary_vault(exe:&Path,source:&OrdinaryAnchor,workspace:&str,c:&Cancel)->Result<Session>{
    if !valid_id(workspace){return Err(invalid());}
    let root=root_parent()?.join(format!("{PREFIX}{workspace}"));
    if root.starts_with(&source.path)||source.path.starts_with(&root){return Err(denied());}
    let a=dmeta(&source.root)?;
    for p in [&root, &root.join("source"), &root.join("receiver.git"), &root.join("independent.git")]{
        let m=fs::symlink_metadata(p).map_err(|_|stale())?;if (a.dev(),a.ino())==(m.dev(),m.ino()){return Err(denied());}
    }
    let e=Enrollment::open(&root)?;
    let mut s=Session::open_recovery_with_excluded(exe,&pb::OwnedRemoteRecheck{workspace_id:workspace.into(),plan_id:e.record.id.0.to_vec()},c,Some(&source.path))?;
    s.native.no_external=true;
    let base=s.ledger.as_ref().ok_or_else(stale)?.verify_identity(s.task.ok_or_else(stale)?,&s.receipt.confirmation()).map_err(ledger_err)?;
    if base.state!=State::Completed{return Err(stale());}Ok(s)
}
fn verify_ordinary_pack(exe:&Path,format:&str,candidate:&str,old:Option<&OldRef>,pack:&[u8],c:&Cancel)->Result<()>{
    if pack.is_empty()||pack.len()>MAX_PACK||!pack.starts_with(b"PACK"){return Err(stale());}
    let root=tempfile::Builder::new().prefix("gitdock-ordinary-pack-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
    let mut n=Native::install(root.path(),exe,build_pin()?)?;n.no_external=true;n.init(Repo::Receiver,format,c)?;
    n.run(Repo::Receiver,&["index-pack","--stdin","--strict"],Some(pack),c)?;
    let zero="0".repeat(candidate.len());n.run(Repo::Receiver,&["update-ref","--no-deref",REF,candidate,&zero],None,c)?;
    n.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;
    if n.read_ref(Repo::Receiver,format,c)?.as_deref()!=Some(candidate){return Err(stale());}
    if let Some(old)=old{
        let refused=||failure(pb::ErrorCode::Unsupported,"现有本地跟踪尖端不属于远端候选的明确快进祖先；不写入、不强制覆盖");
        if old.oid==candidate{return Err(refused());}
        let base=n.run(Repo::Receiver,&["merge-base",&old.oid,candidate],None,c).map_err(|_|refused())?;
        if line(base).map_err(|_|refused())?!=old.oid{return Err(refused());}
        let range=format!("{}...{candidate}",old.oid);let counts=line(n.run(Repo::Receiver,&["rev-list","--left-right","--count",&range,"--"],None,c).map_err(|_|refused())?).map_err(|_|refused())?;
        let Some((left,right))=counts.split_once('\t')else{return Err(refused());};
        if left!="0"||right.parse::<u32>().ok().is_none_or(|n|n==0||n>100000){return Err(refused());}
    }Ok(())
}
fn ordinary_scene(s:&Session,a:&OrdinaryAnchor,r:&OrdinaryReceipt,c:&Cancel)->Result<Option<String>>{
    a.check(c)?;
    if a.id!=r.source||a.remote!=r.remote||key(&a.config()?)!=r.config||a.head(&s.receipt.format)?!=r.head(){return Err(stale());}
    let receiver=s.native.path(Repo::Receiver);s.native.safe_layout(Repo::Receiver,c)?;
    if dir_id(&receiver)?!=s.receipt.receiver_id||snapshot(&receiver,false,c)?!=r.receiver||snapshot(&receiver,true,c)?!=s.receipt.receiver_meta||s.native.read_ref(Repo::Receiver,&s.receipt.format,c)?.as_deref()!=Some(r.candidate.as_str()){return Err(stale());}
    s.native.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;
    if snapshot(&receiver,false,c)?!=r.receiver{return Err(stale());}
    let tip=a.tip(&s.receipt.format)?;
    if tip.as_deref()!=Some(r.candidate.as_str())&&tip.as_deref()!=r.old.as_ref().map(|x|x.oid.as_str()){return Err(stale());}
    a.check(c)?;if key(&a.config()?)!=r.config||a.head(&s.receipt.format)?!=r.head()||a.tip(&s.receipt.format)?!=tip{return Err(stale());}
    if let Some((_,seal))=&r.present{
        if ordinary_object_seal(a,&s.receipt.format,c)?!=*seal{return Err(stale());}
    }
    Ok(tip)
}
fn ordinary_object_seal(a:&OrdinaryAnchor,format:&str,c:&Cancel)->Result<Key>{
    let layout=object_layout(a,format,"",c)?;
    let mut h=Sha256::new();field(&mut h,b"gitdock/ordinary-existing-object-layout/v3");
    for k in [layout.objects_id,layout.pack_id,layout.others]{h.update(k.0);}Ok(Key(h.finalize().into()))
}
fn verify_existing_source(s:&Session,a:&OrdinaryAnchor,r:&OrdinaryReceipt,c:&Cancel)->Result<()>{
    if let Some((_,seal))=&r.present{
        if ordinary_object_seal(a,&s.receipt.format,c)?!=*seal||key(&a.config()?)!=r.config||a.head(&s.receipt.format)?!=r.head(){return Err(stale());}
        if import_source_query(s,a,&r.candidate,false,c)?!=format!("{} commit\n",r.candidate).as_bytes(){return Err(stale());}
        let pack=import_source_query(s,a,&r.candidate,true,c)?;
        verify_ordinary_pack(&s.native.exe,&s.receipt.format,&r.candidate,r.old.as_ref(),&pack,c)?;
        if ordinary_object_seal(a,&s.receipt.format,c)?!=*seal||key(&a.config()?)!=r.config||a.head(&s.receipt.format)?!=r.head(){return Err(stale());}
    }Ok(())
}
fn ordinary_git_readback(s:&Session,a:&OrdinaryAnchor,r:&OrdinaryReceipt,expected:&str,c:&Cancel)->Result<()>{
    s.native.attest()?;a.check(c)?;
    let refname=format!("refs/remotes/{}/main",r.remote);let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|stale())?;
    let observed=rt.block_on(async{
        let mut cmd=Command::new(&s.native.exe);
        cmd.current_dir(&a.path).env_clear().env("HOME",&s.native.home).env("XDG_CONFIG_HOME",&s.native.home).env("PATH",&s.native.home).env("GIT_EXEC_PATH",&s.native.home)
            .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","").env("GIT_OPTIONAL_LOCKS","0").env("GIT_TERMINAL_PROMPT","0").env("LC_ALL","C")
            .args(["--no-pager","--no-replace-objects","--git-dir=.git","-c","core.fsmonitor=false","-c","core.hooksPath=/dev/null","show-ref","--verify","--hash",&refname]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        let (mut child,mut isolation)=process_isolation::spawn(cmd).await.map_err(|_|stale())?;let mut pipe=child.stdout.take().ok_or_else(stale)?;let mut watch=c.clone();
        let result=tokio::select!{biased;_=watch.changed()=>Err(canceled()),v=tokio::time::timeout(Duration::from_secs(10),async{
            let mut out=vec![];(&mut pipe).take(129).read_to_end(&mut out).await.map_err(|_|stale())?;
            if out.len()>128||!isolation.wait(&mut child).await.map_err(|_|stale())?.success(){return Err(stale());}line(out)
        })=>v.unwrap_or_else(|_|Err(stale()))};if result.is_err(){let _=isolation.stop();let _=child.start_kill();let _=child.wait().await;}result
    })?;
    if observed!=expected{return Err(stale());}s.native.attest()?;a.check(c)?;Ok(())
}
fn ordinary_status(s:&Session,r:&OrdinaryReceipt,tree:String,t:Task,obs:Result<Option<String>>)->pb::OrdinaryTrackingPublication{
    let verified=obs.is_ok();let tip=obs.ok().flatten().unwrap_or_default();let completed=t.state==State::Completed&&verified&&tip==r.candidate;
    pb::OrdinaryTrackingPublication{tree_id:tree,workspace_id:s.id.clone(),remote_name:r.remote.clone(),plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),candidate_oid:r.candidate.clone(),source_head_oid:r.head().into(),tracking_ref:format!("refs/remotes/{}/main",r.remote),
        absence_backed_up:r.old.is_none(),exact_old_ref_backed_up:true,expected_old_oid:r.old.as_ref().map(|x|x.oid.clone()).unwrap_or_default(),fast_forward_verified:r.old.is_some(),task_id:t.id,sequence:t.sequence,observed_tracking_oid:tip,completed,unknown:!completed,source_config_head_verified:verified,receiver_unchanged:verified,only_tracking_written_by_core:true,..Default::default()}
}
pub(crate) async fn ordinary_tracking_prepare(exe:PathBuf,source:String,workspace:String,remote:String,source_head:String,candidate:String,config_digest:[u8;32],pack:Vec<u8>,c:Cancel)->Result<pb::OrdinaryTrackingPublication>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&remote,&c)?;let s=ordinary_vault(&exe,&a,&workspace,&c)?;
        let old=a.old_ref(&s.receipt.format)?;
        if !oid(&candidate,&s.receipt.format)||source_head==candidate&&old.is_none()&&candidate!=s.receipt.candidate||key(&a.config()?)!=Key(config_digest)||a.head(&s.receipt.format)?!=source_head{return Err(stale());}
        verify_ordinary_pack(&exe,&s.receipt.format,&candidate,old.as_ref(),&pack,&c)?;
        let present=if source_head!=candidate{Some((source_head,ordinary_object_seal(&a,&s.receipt.format,&c)?))}else{None};
        let r=OrdinaryReceipt{base:s.receipt.plan(),source:a.id,config:key(&a.config()?),namespace:a.namespace()?,receiver:snapshot(&s.native.path(Repo::Receiver),false,&c)?,remote,candidate,old,present};
        if r.config!=Key(config_digest)||a.old_ref(&s.receipt.format)?!=r.old{return Err(stale());}
        if ordinary_scene(&s,&a,&r,&c)?.as_deref()!=r.old.as_ref().map(|x|x.oid.as_str()){return Err(stale());}
        verify_existing_source(&s,&a,&r,&c)?;
        let store=s.store.as_ref().ok_or_else(stale)?;
        store.publish(r.backup(),Cursor::new(r.backup_bytes()),||*c.borrow()).map_err(store_err)?;
        store.publish(r.record(),Cursor::new(r.encode()),||*c.borrow()).map_err(store_err)?;r.save(&s.root)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        Ok(pb::OrdinaryTrackingPublication{workspace_id:workspace,remote_name:r.remote.clone(),plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),challenge:challenge.to_vec(),candidate_oid:r.candidate.clone(),source_head_oid:r.head().into(),tracking_ref:format!("refs/remotes/{}/main",r.remote),absence_backed_up:r.old.is_none(),exact_old_ref_backed_up:true,expected_old_oid:r.old.as_ref().map(|x|x.oid.clone()).unwrap_or_default(),fast_forward_verified:r.old.is_some(),plan_ready:true,..Default::default()})
    }).await.map_err(|_|stale())?
}
pub(crate) async fn ordinary_tracking_confirm(exe:PathBuf,source:String,q:pb::OrdinaryTrackingConfirm,pack:Vec<u8>,c:Cancel)->Result<pb::OrdinaryTrackingPublication>{
    tokio::task::spawn_blocking(move||{
        if !q.explicitly_confirmed{return Err(invalid());}
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;
        let r=OrdinaryReceipt::load(&s,&q.plan_id,&c)?;
        if q.receipt_digest!=r.record().digest.0||a.namespace()?!=r.namespace||a.old_ref(&s.receipt.format)?!=r.old||ordinary_scene(&s,&a,&r,&c)?.as_deref()!=r.old.as_ref().map(|x|x.oid.as_str()){return Err(stale());}
        verify_ordinary_pack(&exe,&s.receipt.format,&r.candidate,r.old.as_ref(),&pack,&c)?;
        if a.namespace()?!=r.namespace||a.old_ref(&s.receipt.format)?!=r.old||ordinary_scene(&s,&a,&r,&c)?.as_deref()!=r.old.as_ref().map(|x|x.oid.as_str()){return Err(stale());}
        verify_existing_source(&s,&a,&r,&c)?;
        let cf=r.confirmation(&s.receipt);let ledger=s.ledger.as_mut().ok_or_else(stale)?;let submitted=ledger.submit(&cf).map_err(ledger_err)?;
        let Some(ticket)=submitted.ticket else{return Err(stale());};let running=ledger.claim(ticket).map_err(ledger_err)?;
        let result=(||{verify_existing_source(&s,&a,&r,&c)?;a.publish_expected(&r,&s.receipt.format,&c)?;ordinary_git_readback(&s,&a,&r,&r.candidate,&c)?;verify_existing_source(&s,&a,&r,&c)?;ordinary_scene(&s,&a,&r,&c)})();
        let success=result.as_ref().is_ok_and(|tip|tip.as_deref()==Some(r.candidate.as_str()));
        let observed=if result.is_ok(){result}else{let (_sender,terminal)=tokio::sync::watch::channel(false);ordinary_scene(&s,&a,&r,&terminal).and_then(|tip|{verify_existing_source(&s,&a,&r,&terminal)?;Ok(tip)})};
        let outcome=if success{Outcome::Completed(domain(b"gitdock/ordinary-observed/v1",&r.encode()))}else{Outcome::Unknown};
        let task=s.ledger.as_mut().ok_or_else(stale)?.record_outcome(running,outcome).map_err(ledger_err)?;Ok(ordinary_status(&s,&r,q.tree_id,task,observed))
    }).await.map_err(|_|stale())?
}
pub(crate) async fn ordinary_tracking_recheck(exe:PathBuf,source:String,q:pb::OrdinaryTrackingRecheck,c:Cancel)->Result<pb::OrdinaryTrackingPublication>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;
        let r=OrdinaryReceipt::load(&s,&q.plan_id,&c)?;
        // Reject unrelated source even if supplied a genuine plan from another.
        if a.id!=r.source||a.remote!=r.remote{return Err(denied());}
        let ledger=s.ledger.as_ref().ok_or_else(stale)?;
        let task=ledger.lookup_plan(r.source,r.plan()).map_err(ledger_err)?.ok_or_else(stale)?;
        let task=ledger.verify_identity(task.id,&r.confirmation(&s.receipt)).map_err(ledger_err)?;
        let observed=ordinary_scene(&s,&a,&r,&c).and_then(|tip|{
            verify_existing_source(&s,&a,&r,&c)?;
            if let Some(id)=tip.as_deref(){ordinary_git_readback(&s,&a,&r,id,&c)?;}
            let final_tip=ordinary_scene(&s,&a,&r,&c)?;
            if final_tip!=tip{return Err(stale());}Ok(final_tip)
        });
        let task=if observed.as_ref().is_ok_and(|tip|tip.as_deref()==Some(r.candidate.as_str()))&&matches!(task.state,State::Unknown|State::Running|State::CancelRequested|State::Partial|State::Paused){
            s.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(domain(b"gitdock/ordinary-observed/v1",&r.encode()))).map_err(ledger_err)?
        }else{task};
        Ok(ordinary_status(&s,&r,q.tree_id,task,observed))
    }).await.map_err(|_|stale())?
}

#[cfg(test)]
mod ordinary_anchor_tests{
    use super::*;
    #[test]
    fn existing_tracking_and_foreign_native_lock_are_never_replaced(){
        let dir=tempfile::tempdir().unwrap();let path=dir.path().canonicalize().unwrap();
        let git=path.join(".git");fs::create_dir_all(git.join("refs/heads")).unwrap();fs::create_dir_all(git.join("refs/remotes/origin")).unwrap();
        fs::create_dir_all(git.join("objects/info")).unwrap();
        let candidate="1".repeat(40);fs::write(git.join("HEAD"),b"ref: refs/heads/main\n").unwrap();fs::write(git.join("refs/heads/main"),format!("{candidate}\n")).unwrap();
        fs::write(git.join("config"),b"[core]\n\tbare = false\n").unwrap();
        let (_tx,c)=tokio::sync::watch::channel(false);
        let a=OrdinaryAnchor::open(&path,"origin",&c).unwrap();
        let r=OrdinaryReceipt{base:key(b"test base"),source:a.id,config:key(&a.config().unwrap()),namespace:a.namespace().unwrap(),receiver:key(b"test receiver"),remote:"origin".into(),candidate:candidate.clone(),old:None,present:None};
        let refdir=git.join("refs/remotes/origin");let lock=refdir.join("main.lock");let target=refdir.join("main");
        fs::write(&lock,b"another Git process lock").unwrap();assert!(a.publish_expected(&r,"sha1",&c).is_err());assert_eq!(fs::read(&lock).unwrap(),b"another Git process lock");assert!(!target.exists());
        fs::remove_file(&lock).unwrap();
        // A changed object namespace under the exact native tracking lock
        // must fail before any tracking publication. This unit exercises the
        // layout/CAS guard, independent native pack closure has runtime tests.
        let pack_dir=git.join("objects/pack");fs::create_dir(&pack_dir).unwrap();
        let name=format!("pack-{}", "3".repeat(40));
        let pack=pack_dir.join(format!("{name}.pack"));let idx=pack_dir.join(format!("{name}.idx"));
        fs::write(&pack,b"generated old pack marker").unwrap();fs::write(&idx,b"generated index marker").unwrap();
        let seal=ordinary_object_seal(&a,"sha1",&c).unwrap();
        assert!(a.publish_expected_head_checked(&r,&candidate,"sha1",&c,||{
            assert!(lock.exists());fs::write(&idx,b"changed foreign index marker").unwrap();
            if ordinary_object_seal(&a,"sha1",&c)?!=seal{return Err(stale());}Ok(())
        }).is_err());
        assert!(!target.exists()&&!lock.exists());
        assert_eq!(fs::read(&idx).unwrap(),b"changed foreign index marker");

        let other="2".repeat(40);fs::write(&target,format!("{other}\n")).unwrap();
        assert!(a.publish_expected(&r,"sha1",&c).is_err());assert_eq!(fs::read_to_string(&target).unwrap().trim(),other);
        fs::remove_file(&target).unwrap();a.publish_expected(&r,"sha1",&c).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap().trim(),candidate);assert!(!lock.exists());
    }
    #[test]
    fn existing_ref_atomic_guard_preserves_mode_and_rejects_foreign_lock_or_changed_old(){
        let temp=tempfile::tempdir().unwrap();let path=temp.path().canonicalize().unwrap();let git=path.join(".git");
        fs::create_dir_all(git.join("refs/heads")).unwrap();fs::create_dir_all(git.join("refs/remotes/origin")).unwrap();fs::create_dir_all(git.join("objects/info")).unwrap();
        let candidate="2".repeat(40);let old="1".repeat(40);fs::write(git.join("HEAD"),b"ref: refs/heads/main\n").unwrap();fs::write(git.join("refs/heads/main"),format!("{candidate}\n")).unwrap();fs::write(git.join("config"),b"[core]\n\tbare = false\n").unwrap();
        let target=git.join("refs/remotes/origin/main");let lock=git.join("refs/remotes/origin/main.lock");
        fs::write(&target,format!("{old}\n")).unwrap();fs::set_permissions(&target,fs::Permissions::from_mode(0o600)).unwrap();
        let (_tx,c)=tokio::sync::watch::channel(false);let a=OrdinaryAnchor::open(&path,"origin",&c).unwrap();
        let receipt=||OrdinaryReceipt{base:key(b"base"),source:a.id,config:key(&a.config().unwrap()),namespace:a.namespace().unwrap(),receiver:key(b"receiver"),remote:"origin".into(),candidate:candidate.clone(),old:a.old_ref("sha1").unwrap(),present:None};
        let r=receipt();fs::write(&lock,b"foreign lock").unwrap();assert!(a.publish_expected(&r,"sha1",&c).is_err());assert_eq!(fs::read(&lock).unwrap(),b"foreign lock");assert_eq!(fs::read_to_string(&target).unwrap().trim(),old);
        fs::remove_file(&lock).unwrap();let changed="3".repeat(40);fs::write(&target,format!("{changed}\n")).unwrap();assert!(a.publish_expected(&r,"sha1",&c).is_err());assert_eq!(fs::read_to_string(&target).unwrap().trim(),changed);
        fs::write(&target,format!("{old}\n")).unwrap();let refreshed=receipt();
        // This unit exercises only the fixed anchoring/lock primitive; actual
        // ancestry is separately required/observed by normal IPC integration.
        a.publish_expected(&refreshed,"sha1",&c).unwrap();assert_eq!(fs::read_to_string(&target).unwrap().trim(),candidate);assert_eq!(fs::metadata(&target).unwrap().mode()&0o777,0o600);assert!(!lock.exists());
    }

}
