// Controlled pack-only import; included in Linux owned-local implementation.
// No file supplied by a caller is used as a destination name.
use std::os::fd::{AsRawFd,FromRawFd};
const IMP_MAGIC:&[u8]=b"GITDOCK-CONTROLLED-IMPORT-V1\0";
const IMP_ENROLL:&[u8]=b"GITDOCK-CONTROLLED-IMPORT-ENROLLMENT-V1\0";
fn lower_hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))}
fn material_names(id:&str,format:&str)->Result<(String,String)>{
    if !oid(id,format){return Err(stale());}Ok((format!("pack-{id}.pack"),format!("pack-{id}.idx")))
}
fn named_file_metadata(d:&Dir,name:&str)->Result<fs::Metadata>{
    let before=d.symlink_metadata(name).map_err(|_|stale())?;
    if !before.is_file()||cnlink(&before)!=1{return Err(denied());}
    let mut opts=CapOpen::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let f=d.open_with(name,&opts).map_err(|_|denied())?;crate::worktree_capture::same_volume_regular_file(d,&f)?;
    let m=f.into_std().metadata().map_err(|_|stale())?;
    if !owner_md(&m)||m.mode()&0o022!=0||(m.dev(),m.ino())!=cid(&before)||m.len()!=before.len(){return Err(denied());}Ok(m)
}
fn hash_object_file(h:&mut Sha256,name:&str,m:&fs::Metadata){
    field(h,name.as_bytes());h.update(m.dev().to_be_bytes());h.update(m.ino().to_be_bytes());h.update(m.mode().to_be_bytes());h.update(m.len().to_be_bytes());
    h.update(m.mtime().to_be_bytes());h.update(m.mtime_nsec().to_be_bytes());h.update(m.ctime().to_be_bytes());h.update(m.ctime_nsec().to_be_bytes());
}
fn sorted_names(d:&Dir,cap:usize)->Result<Vec<String>>{
    let mut names=vec![];for entry in d.entries().map_err(|_|stale())?{
        if names.len()>=cap{return Err(failure(pb::ErrorCode::ResourceLimit,"对象目录超出受控导入预算"));}
        names.push(entry.map_err(|_|stale())?.file_name().into_string().map_err(|_|denied())?);
    }names.sort();Ok(names)
}
struct ObjectLayout{pack_dir:Dir,objects_id:Key,pack_id:Key,others:Key}
fn object_layout(a:&OrdinaryAnchor,format:&str,material_id:&str,c:&Cancel)->Result<ObjectLayout>{
    a.check(c)?;let (pack_name,index_name)=if material_id.is_empty(){(String::new(),String::new())}else{material_names(material_id,format)?};
    let oid_len=if format=="sha256"{64}else{40};
    let objects=anchored_child(&a.git,"objects")?.ok_or_else(denied)?;
    let pack_dir=anchored_child(&objects,"pack")?.ok_or_else(denied)?;
    let objects_id=dkey(&objects)?;let pack_id=dkey(&pack_dir)?;
    let mut h=Sha256::new();field(&mut h,b"gitdock/import-object-layout/v1");
    let mut total=0usize;
    for name in sorted_names(&objects,259)?{
        check(c)?;
        let d=anchored_child(&objects,&name)?.ok_or_else(stale)?;
        field(&mut h,name.as_bytes());h.update(dkey(&d)?.0);
        if name=="info"{if !sorted_names(&d,1)?.is_empty(){return Err(denied());}}
        else if name=="pack"{
            let names=sorted_names(&d,512)?;let mut pairs=std::collections::BTreeMap::<String,u8>::new();
            for n in names{
                if n==pack_name||n==index_name{continue;}
                let (body,bit)=if let Some(x)=n.strip_suffix(".pack"){(x,1)}else if let Some(x)=n.strip_suffix(".idx"){(x,2)}else if let Some(x)=n.strip_suffix(".rev"){(x,4)}else{return Err(denied());};
                let id=body.strip_prefix("pack-").filter(|x|lower_hex(x,oid_len)).ok_or_else(denied)?;
                let entry=pairs.entry(id.into()).or_default();if *entry&bit!=0{return Err(stale());}*entry|=bit;
                let m=named_file_metadata(&d,&n)?;hash_object_file(&mut h,&n,&m);
            }
            if pairs.values().any(|v|!matches!(*v,3|7)){return Err(denied());}
        }else{
            if !lower_hex(&name,2){return Err(denied());}
            for n in sorted_names(&d,12000)?{
                total+=1;if total>12000||!lower_hex(&n,oid_len-2){return Err(denied());}
                let m=named_file_metadata(&d,&n)?;hash_object_file(&mut h,&n,&m);
            }
        }
    }
    let current=anchored_child(&a.git,"objects")?.ok_or_else(stale)?;
    if dkey(&current)?!=objects_id||dkey(&anchored_child(&current,"pack")?.ok_or_else(stale)?)?!=pack_id{return Err(stale());}
    Ok(ObjectLayout{pack_dir,objects_id,pack_id,others:Key(h.finalize().into())})
}
#[derive(Default,Clone,Copy)]
struct MaterialState{pack:bool,index:bool,foreign:bool}
fn exact_material(dir:&Dir,name:&str,len:u64,digest:Key)->Result<(bool,bool)>{
    let exists=match dir.symlink_metadata(name){Ok(_)=>true,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>false,Err(_)=>return Err(stale())};
    if !exists{return Ok((false,false));}
    match anchored_read_meta(dir,name,MAX_PACK){
        Ok(Some((bytes,m))) if bytes.len() as u64==len&&key(&bytes)==digest&&m.mode()&0o777==0o444=>Ok((true,false)),
        _=>Ok((false,true)),
    }
}
// Anonymous staged file, no named temp artifact in the selected repository.
// If the platform/filesystem cannot support this exact no-replace primitive,
// the capability fails closed before any persistent source object is linked.
struct AnonymousObject{file:fs::File,id:(u64,u64)}
fn stage_anonymous(dir:&Dir,bytes:&[u8],digest:Key,c:&Cancel)->Result<AnonymousObject>{
    check(c)?;
    let fd=dir.try_clone().map_err(|_|stale())?.into_std_file();
    let raw=unsafe{libc::openat(fd.as_raw_fd(),b".\0".as_ptr().cast(),libc::O_TMPFILE|libc::O_RDWR|libc::O_CLOEXEC,0o600)};
    if raw<0{return Err(failure(pb::ErrorCode::Unsupported,"当前对象目录不支持安全匿名临时文件；不会导入对象"));}
    let mut file=unsafe{fs::File::from_raw_fd(raw)};
    let m=file.metadata().map_err(|_|stale())?;let d=dmeta(dir)?;
    if !m.is_file()||!owner_md(&m)||m.nlink()!=0||m.dev()!=d.dev()||crate::worktree_capture::mount_id(&file)?!=crate::worktree_capture::dir_mount(dir)?{return Err(denied());}
    file.write_all(bytes).and_then(|_|file.set_permissions(fs::Permissions::from_mode(0o444))).and_then(|_|file.sync_all()).map_err(|_|stale())?;
    use std::io::{Seek,SeekFrom};file.seek(SeekFrom::Start(0)).map_err(|_|stale())?;
    let mut actual=vec![];(&mut file).take(MAX_PACK as u64+1).read_to_end(&mut actual).map_err(|_|stale())?;
    if actual!=bytes||key(&actual)!=digest{return Err(stale());}
    check(c)?;Ok(AnonymousObject{file,id:(m.dev(),m.ino())})
}
fn link_anonymous(staged:&AnonymousObject,dir:&Dir,name:&str,c:&Cancel)->Result<()>{
    check(c)?;
    if !matches!(dir.symlink_metadata(name),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
    let target=std::ffi::CString::new(name).map_err(|_|invalid())?;
    let d=dir.try_clone().map_err(|_|stale())?.into_std_file();
    let m=staged.file.metadata().map_err(|_|stale())?;
    if (m.dev(),m.ino())!=staged.id||m.nlink()!=0||m.mode()&0o777!=0o444||crate::worktree_capture::mount_id(&staged.file)?!=crate::worktree_capture::dir_mount(dir)?{return Err(stale());}
    let mut rc=unsafe{libc::linkat(staged.file.as_raw_fd(),b"\0".as_ptr().cast(),d.as_raw_fd(),target.as_ptr(),libc::AT_EMPTY_PATH)};
    if rc!=0&&matches!(std::io::Error::last_os_error().raw_os_error(),Some(libc::EPERM|libc::ENOENT)){
        // Linux unprivileged O_TMPFILE linking via the exact live descriptor.
        let descriptor=std::ffi::CString::new(format!("/proc/self/fd/{}",staged.file.as_raw_fd())).map_err(|_|stale())?;
        rc=unsafe{libc::linkat(libc::AT_FDCWD,descriptor.as_ptr(),d.as_raw_fd(),target.as_ptr(),libc::AT_SYMLINK_FOLLOW)};
    }
    if rc!=0{return Err(stale());}
    // Irreversible point: from here never unlink/rollback the intended object.
    d_sync(dir)?;
    let named=dir.symlink_metadata(name).map_err(|_|stale())?;
    if !named.is_file()||cnlink(&named)!=1||cid(&named)!=staged.id{return Err(stale());}
    Ok(())
}
#[derive(Clone)]
struct ImportReceipt{
    track:OrdinaryReceipt,source_head:String,objects_id:Key,pack_id:Key,object_seal:Key,
    material_oid:String,pack_digest:Key,index_digest:Key,pack_len:u64,index_len:u64,
}
impl ImportReceipt{
    fn encode(&self)->Vec<u8>{
        // Ordinary receipt fields repeated in a distinct domain, not decoded as
        // a prior ordinary-ref-only operation (local HEAD may differ).
        let r=&self.track;let mut b=IMP_MAGIC.to_vec();
        for k in [r.base,r.source,r.config,r.namespace,r.receiver,self.objects_id,self.pack_id,self.object_seal,self.pack_digest,self.index_digest]{b.extend(k.0);}
        b.extend(self.pack_len.to_be_bytes());b.extend(self.index_len.to_be_bytes());
        b.push(r.remote.len() as u8);b.extend(r.remote.as_bytes());b.extend(r.candidate.as_bytes());b.extend(self.source_head.as_bytes());b.extend(self.material_oid.as_bytes());
        if let Some(old)=&r.old{b.push(1);b.extend(old.oid.as_bytes());b.extend(old.seal.0);b.extend(old.mode.to_be_bytes());}else{b.push(0);}b
    }
    fn decode(bytes:&[u8],base:&Receipt)->Result<Self>{
        let b=bytes.strip_prefix(IMP_MAGIC).ok_or_else(stale)?;let len=base.candidate.len();
        if b.len()<338+3*len{return Err(stale());}
        let k=|i:usize|b[i..i+32].try_into().map(Key).map_err(|_|stale());
        let pack_len=u64::from_be_bytes(b[320..328].try_into().map_err(|_|stale())?);let index_len=u64::from_be_bytes(b[328..336].try_into().map_err(|_|stale())?);
        if pack_len==0||index_len==0||pack_len>MAX_PACK as u64||index_len>MAX_PACK as u64{return Err(stale());}
        let n=b[336] as usize;let start=337+n;let end=start+3*len;
        if n==0||n>64||b.len()<=end{return Err(stale());}
        let text=|v:&[u8]|->Result<String>{Ok(std::str::from_utf8(v).map_err(|_|stale())?.into())};
        let remote=text(&b[337..start])?;let candidate=text(&b[start..start+len])?;let source_head=text(&b[start+len..start+2*len])?;let material_oid=text(&b[start+2*len..end])?;
        let old=match b[end]{
            0 if b.len()==end+1=>None,
            1 if b.len()==end+1+len+36=>{
                let old_id=text(&b[end+1..end+1+len])?;let seal=k(end+1+len)?;let mode=u32::from_be_bytes(b[end+1+len+32..].try_into().map_err(|_|stale())?);
                if !oid(&old_id,&base.format)||old_id==candidate||mode>0o777||mode&0o022!=0{return Err(stale());}Some(OldRef{oid:old_id,seal,mode})
            },_=>return Err(stale())
        };
        let track=OrdinaryReceipt{base:k(0)?,source:k(32)?,config:k(64)?,namespace:k(96)?,receiver:k(128)?,remote,candidate,old,present:None};
        let r=Self{track,source_head,objects_id:k(160)?,pack_id:k(192)?,object_seal:k(224)?,material_oid,pack_digest:k(256)?,index_digest:k(288)?,pack_len,index_len};
        if r.track.base!=base.plan()||!ordinary_remote_name(&r.track.remote)||!oid(&r.track.candidate,&base.format)||!oid(&r.source_head,&base.format)||!oid(&r.material_oid,&base.format)||r.track.candidate==r.source_head||r.encode()!=bytes{return Err(stale());}
        Ok(r)
    }
    fn plan(&self)->Key{domain(b"gitdock/controlled-import-plan/v1",&self.encode())}
    fn record(&self)->RecordSpec{let b=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn pack_spec(&self)->RecordSpec{RecordSpec{kind:Kind::Backup,id:domain(b"gitdock/import-pack/v1",&self.plan().0),len:self.pack_len,digest:self.pack_digest}}
    fn index_spec(&self)->RecordSpec{RecordSpec{kind:Kind::Backup,id:domain(b"gitdock/import-index/v1",&self.plan().0),len:self.index_len,digest:self.index_digest}}
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=self.track.backup_bytes();b.extend(format!("GITDOCK-IMPORT-INTENDED-ABSENT-V1\npack-{}.pack\npack-{}.idx\n",self.material_oid,self.material_oid).as_bytes());b
    }
    fn backup(&self)->RecordSpec{let b=self.backup_bytes();RecordSpec{kind:Kind::Backup,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn confirmation(&self,base:&Receipt)->Confirmation{Confirmation{plan:self.plan(),dedup:domain(b"gitdock/controlled-import-once/v1",&self.plan().0),fingerprint:key(&self.encode()),repository:self.track.source,intent:Intent::Branch,resources:vec![self.track.source,base.receiver_id]}}
    fn filename(plan:&[u8])->Result<String>{if plan.len()!=32{return Err(invalid());}Ok(format!("controlled-import-{}.enrollment",plan.iter().map(|b|format!("{b:02x}")).collect::<String>()))}
    fn save(&self,root:&Path)->Result<()>{
        let spec=self.record();let mut b=IMP_ENROLL.to_vec();for k in [spec.id,spec.digest]{b.extend(k.0);}b.extend(spec.len.to_be_bytes());
        let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(root.join(Self::filename(&spec.id.0)?)).map_err(|_|stale())?;
        f.write_all(&b).and_then(|_|f.sync_all()).map_err(|_|stale())?;fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|stale())
    }
    fn load(s:&Session,plan:&[u8],c:&Cancel)->Result<Self>{
        let path=s.root.join(Self::filename(plan)?);if fs::symlink_metadata(&path).map_err(|_|stale())?.mode()&0o777!=0o600{return Err(stale());}
        let raw=regular(&path,512)?;let b=raw.strip_prefix(IMP_ENROLL).ok_or_else(stale)?;if b.len()!=72||b[..32]!=*plan{return Err(stale());}
        let spec=RecordSpec{kind:Kind::Receipt,id:Key(b[..32].try_into().map_err(|_|stale())?),digest:Key(b[32..64].try_into().map_err(|_|stale())?),len:u64::from_be_bytes(b[64..].try_into().map_err(|_|stale())?)};
        if spec.len==0||spec.len>1024{return Err(stale());}let store=s.store.as_ref().ok_or_else(stale)?;let mut raw=vec![];
        store.read(spec,||*c.borrow()).map_err(store_err)?.read_to_end(&mut raw).map_err(|_|stale())?;
        let r=Self::decode(&raw,&s.receipt)?;if r.plan()!=spec.id||r.record().digest!=spec.digest{return Err(stale());}
        let mut backup=vec![];store.read(r.backup(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut backup).map_err(|_|stale())?;
        if backup!=r.backup_bytes(){return Err(stale());}
        // Recheck material evidence on every reopen, not just before write.
        let _=r.material(s,c)?;Ok(r)
    }
    fn material(&self,s:&Session,c:&Cancel)->Result<PackMaterial>{
        let store=s.store.as_ref().ok_or_else(stale)?;let mut pack=vec![];let mut index=vec![];
        store.read(self.pack_spec(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut pack).map_err(|_|stale())?;
        store.read(self.index_spec(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut index).map_err(|_|stale())?;
        if pack.len() as u64!=self.pack_len||index.len() as u64!=self.index_len||key(&pack)!=self.pack_digest||key(&index)!=self.index_digest{return Err(stale());}
        Ok(PackMaterial{oid:self.material_oid.clone(),pack,index})
    }
    fn layout(&self,a:&OrdinaryAnchor,format:&str,c:&Cancel)->Result<ObjectLayout>{
        let l=object_layout(a,format,&self.material_oid,c)?;
        if l.objects_id!=self.objects_id||l.pack_id!=self.pack_id||l.others!=self.object_seal{return Err(stale());}Ok(l)
    }
    fn state(&self,l:&ObjectLayout,format:&str)->Result<MaterialState>{
        let (p,i)=material_names(&self.material_oid,format)?;
        let (pack,fp)=exact_material(&l.pack_dir,&p,self.pack_len,self.pack_digest)?;
        let (index,fi)=exact_material(&l.pack_dir,&i,self.index_len,self.index_digest)?;
        Ok(MaterialState{pack,index,foreign:fp||fi})
    }
}
// Reproduce the exact private native pack/index independently and verify
// candidate closure and optional old-tip ancestry. No alternate objects.
fn verify_import_material(exe:&Path,format:&str,candidate:&str,old:Option<&OldRef>,material:&PackMaterial,c:&Cancel)->Result<()>{
    if material.pack.len()>MAX_PACK||material.index.len()>MAX_PACK||material.index.is_empty(){return Err(stale());}
    verify_ordinary_pack(exe,format,candidate,old,&material.pack,c).map_err(|e|import_step(e,"候选闭包"))?;
    let root=tempfile::Builder::new().prefix("gitdock-import-check-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
    let mut n=Native::install(root.path(),exe,build_pin()?)?;n.no_external=true;n.init(Repo::Receiver,format,c)?;
    let response=line(n.run(Repo::Receiver,&["-c","pack.writeReverseIndex=false","index-pack","--stdin","--strict"],Some(&material.pack),c)?)?;
    if response!=format!("pack\t{}",material.oid){return Err(import_step(stale(),"独立 pack ID"));}
    let (p,i)=material_names(&material.oid,format)?;let d=n.path(Repo::Receiver).join("objects/pack");
    if regular(&d.join(&p),MAX_PACK)?!=material.pack||regular(&d.join(&i),MAX_PACK)?!=material.index{return Err(import_step(stale(),"独立 pack/idx 字节"));}
    n.run(Repo::Receiver,&["index-pack","--verify","--strict",&format!("objects/pack/{p}")],None,c).map_err(|e|import_step(e,"原生 index-pack verify"))?;
    let zero="0".repeat(candidate.len());n.run(Repo::Receiver,&["update-ref","--no-deref",REF,candidate,&zero],None,c)?;
    n.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;
    if n.read_ref(Repo::Receiver,format,c)?.as_deref()!=Some(candidate){return Err(stale());}Ok(())
}
// Fixed read-only native source companion; no user-provided argv or helper
// paths. Source config/HEAD/identity are independently checked by caller.
fn import_source_query(s:&Session,a:&OrdinaryAnchor,candidate:&str,pack:bool,c:&Cancel)->Result<Vec<u8>>{
    s.native.attest()?;a.check(c)?;if !oid(candidate,&s.receipt.format){return Err(invalid());}
    let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|stale())?;
    let result=rt.block_on(async{
        let mut cmd=Command::new(&s.native.exe);cmd.current_dir(&a.path).env_clear().env("HOME",&s.native.home).env("XDG_CONFIG_HOME",&s.native.home).env("PATH",&s.native.home).env("GIT_EXEC_PATH",&s.native.home)
          .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","").env("GIT_NO_LAZY_FETCH","1").env("GIT_OPTIONAL_LOCKS","0").env("GIT_TERMINAL_PROMPT","0").env("LC_ALL","C")
          .args(["--no-pager","--no-replace-objects","--git-dir=.git","-c","core.fsmonitor=false","-c","core.hooksPath=/dev/null","-c","core.commitGraph=false","-c","core.multiPackIndex=false","-c","maintenance.auto=false","-c","gc.auto=0"])
          .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        if pack{cmd.args(["pack-objects","--stdout","--revs"]);}else{cmd.args(["cat-file","--batch-check=%(objectname) %(objecttype)"]);}
        let (mut child,mut isolation)=process_isolation::spawn(cmd).await.map_err(|_|stale())?;
        let mut input=child.stdin.take().ok_or_else(stale)?;let mut output=child.stdout.take().ok_or_else(stale)?;let mut watch=c.clone();
        let request=format!("{candidate}\n");let cap=if pack{MAX_PACK}else{128};
        let result=tokio::select!{biased;_=watch.changed()=>Err(canceled()),v=tokio::time::timeout(Duration::from_secs(20),async{
            let (w,r)=tokio::join!(async move{input.write_all(request.as_bytes()).await.map_err(|_|stale())?;input.shutdown().await.map_err(|_|stale())?;drop(input);Ok::<_,pb::Failure>(())},async{let mut b=Vec::new();(&mut output).take(cap as u64+1).read_to_end(&mut b).await.map_err(|_|stale())?;Ok::<_,pb::Failure>(b)});
            w?;let b=r?;if b.len()>cap||!isolation.wait(&mut child).await.map_err(|_|stale())?.success(){return Err(stale());}Ok(b)
        })=>v.unwrap_or_else(|_|Err(stale()))};
        if result.is_err(){let _=isolation.stop();let _=child.start_kill();let _=child.wait().await;}result
    })?;
    s.native.attest()?;a.check(c)?;Ok(result)
}
fn assert_source_missing(s:&Session,a:&OrdinaryAnchor,candidate:&str,c:&Cancel)->Result<()>{
    if import_source_query(s,a,candidate,false,c)?!=format!("{candidate} missing\n").as_bytes(){
        return Err(failure(pb::ErrorCode::Unsupported,"候选对象已经存在或无法明确核对缺失；不会覆盖源对象文件"));
    }Ok(())
}
#[derive(Default)]
struct ImportObservation{state:MaterialState,tip:Option<String>,closure:bool}
fn import_scene(s:&Session,a:&OrdinaryAnchor,r:&ImportReceipt,c:&Cancel)->Result<ImportObservation>{
    a.check(c)?;
    if a.id!=r.track.source||a.remote!=r.track.remote||key(&a.config()?)!=r.track.config||a.head(&s.receipt.format)?!=r.source_head{return Err(stale());}
    let receiver=s.native.path(Repo::Receiver);s.native.safe_layout(Repo::Receiver,c)?;
    if dir_id(&receiver)?!=s.receipt.receiver_id||snapshot(&receiver,false,c)?!=r.track.receiver||snapshot(&receiver,true,c)?!=s.receipt.receiver_meta||
      s.native.read_ref(Repo::Receiver,&s.receipt.format,c)?.as_deref()!=Some(r.track.candidate.as_str()){return Err(stale());}
    let layout=r.layout(a,&s.receipt.format,c)?;let state=r.state(&layout,&s.receipt.format)?;
    let tip=a.tip(&s.receipt.format)?;
    if tip.as_deref()!=Some(r.track.candidate.as_str())&&tip.as_deref()!=r.track.old.as_ref().map(|x|x.oid.as_str()){return Err(stale());}
    a.check(c)?;if key(&a.config()?)!=r.track.config||a.head(&s.receipt.format)?!=r.source_head||a.tip(&s.receipt.format)?!=tip{return Err(stale());}
    Ok(ImportObservation{state,tip,closure:false})
}
// After exact immutable objects exist, independently verify their source-native
// closure, then repeat the scene and full object layout before accepting any
// completed evidence. A concurrent repack or changed tracking tip is Unknown.
fn verified_import_observation(exe:&Path,s:&Session,a:&OrdinaryAnchor,r:&ImportReceipt,c:&Cancel)->Result<ImportObservation>{
    let initial=import_scene(s,a,r,c)?;
    if !initial.state.pack||!initial.state.index||initial.state.foreign{return Ok(initial);}
    let seal=ordinary_object_seal(a,&s.receipt.format,c)?;
    let pack=import_source_query(s,a,&r.track.candidate,true,c)?;
    verify_ordinary_pack(exe,&s.receipt.format,&r.track.candidate,r.track.old.as_ref(),&pack,c)?;
    if initial.tip.as_deref()==Some(r.track.candidate.as_str()){ordinary_git_readback(s,a,&r.track,&r.track.candidate,c)?;}
    let mut final_obs=import_scene(s,a,r,c)?;
    if !final_obs.state.pack||!final_obs.state.index||final_obs.state.foreign||final_obs.tip!=initial.tip||
       ordinary_object_seal(a,&s.receipt.format,c)?!=seal{return Err(stale());}
    final_obs.closure=true;Ok(final_obs)
}
fn import_status(s:&Session,r:&ImportReceipt,tree:String,t:Task,obs:Result<ImportObservation>)->pb::ControlledImportPublication{
    let verified=obs.is_ok();let o=obs.unwrap_or_default();let completed=t.state==State::Completed&&verified&&o.state.pack&&o.state.index&&!o.state.foreign&&o.closure&&o.tip.as_deref()==Some(r.track.candidate.as_str());
    pb::ControlledImportPublication{tree_id:tree,workspace_id:s.id.clone(),remote_name:r.track.remote.clone(),plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),
      source_head_oid:r.source_head.clone(),candidate_oid:r.track.candidate.clone(),expected_old_oid:r.track.old.as_ref().map(|v|v.oid.clone()).unwrap_or_default(),tracking_ref:format!("refs/remotes/{}/main",r.track.remote),
      pack_filename:format!("pack-{}.pack",r.material_oid),index_filename:format!("pack-{}.idx",r.material_oid),pack_bytes:r.pack_len,index_bytes:r.index_len,exact_backup_and_material:true,
      task_id:t.id,sequence:t.sequence,pack_present_verified:o.state.pack,index_present_verified:o.state.index,observed_tracking_oid:o.tip.unwrap_or_default(),completed,unknown:!completed,source_config_head_verified:verified,receiver_unchanged:verified,source_object_closure_verified:o.closure,fast_forward_verified:r.track.old.is_some(),..Default::default()}
}
fn import_step(mut e:pb::Failure,step:&str)->pb::Failure{e.message=format!("{}（{}）",e.message,step);e}
pub(crate) async fn controlled_import_prepare(exe:PathBuf,source:String,workspace:String,remote:String,source_head:String,candidate:String,config_digest:[u8;32],material:PackMaterial,c:Cancel)->Result<pb::ControlledImportPublication>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&remote,&c).map_err(|e|import_step(e,"源锚定"))?;let s=ordinary_vault(&exe,&a,&workspace,&c).map_err(|e|import_step(e,"批准的 vault"))?;
        if !oid(&candidate,&s.receipt.format)||candidate==source_head||key(&a.config()?)!=Key(config_digest)||a.head(&s.receipt.format)?!=source_head{return Err(import_step(stale(),"源配置/HEAD"));}
        let old=a.old_ref(&s.receipt.format)?;
        assert_source_missing(&s,&a,&candidate,&c).map_err(|e|import_step(e,"原生候选缺失"))?;
        verify_import_material(&exe,&s.receipt.format,&candidate,old.as_ref(),&material,&c).map_err(|e|import_step(e,"独立 pack / idx"))?;
        let layout=object_layout(&a,&s.receipt.format,&material.oid,&c).map_err(|e|import_step(e,"对象布局"))?;
        let r=ImportReceipt{track:OrdinaryReceipt{base:s.receipt.plan(),source:a.id,config:key(&a.config()?),namespace:a.namespace()?,receiver:snapshot(&s.native.path(Repo::Receiver),false,&c)?,remote,candidate,old,present:None},source_head,
           objects_id:layout.objects_id,pack_id:layout.pack_id,object_seal:layout.others,material_oid:material.oid.clone(),pack_digest:key(&material.pack),index_digest:key(&material.index),pack_len:material.pack.len() as u64,index_len:material.index.len() as u64};
        if r.track.config!=Key(config_digest)||a.old_ref(&s.receipt.format)?!=r.track.old{return Err(import_step(stale(),"原始配置/跟踪值"));}
        let o=import_scene(&s,&a,&r,&c).map_err(|e|import_step(e,"场景读回"))?;if o.state.pack||o.state.index||o.state.foreign||o.tip.as_deref()!=r.track.old.as_ref().map(|x|x.oid.as_str()){return Err(import_step(stale(),"目标路径已存在或跟踪已变"));}
        // Explicit vault approval was enforced before this function. Exact
        // immutable material+backup are durable before any source file is linked.
        let store=s.store.as_ref().ok_or_else(stale)?;
        store.publish(r.backup(),Cursor::new(r.backup_bytes()),||*c.borrow()).map_err(store_err)?;
        store.publish(r.pack_spec(),Cursor::new(material.pack),||*c.borrow()).map_err(store_err)?;
        store.publish(r.index_spec(),Cursor::new(material.index),||*c.borrow()).map_err(store_err)?;
        store.publish(r.record(),Cursor::new(r.encode()),||*c.borrow()).map_err(store_err)?;r.save(&s.root)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        Ok(pb::ControlledImportPublication{workspace_id:workspace,remote_name:r.track.remote.clone(),plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),challenge:challenge.to_vec(),source_head_oid:r.source_head.clone(),candidate_oid:r.track.candidate.clone(),expected_old_oid:r.track.old.as_ref().map(|v|v.oid.clone()).unwrap_or_default(),tracking_ref:format!("refs/remotes/{}/main",r.track.remote),
          pack_filename:format!("pack-{}.pack",r.material_oid),index_filename:format!("pack-{}.idx",r.material_oid),pack_bytes:r.pack_len,index_bytes:r.index_len,exact_backup_and_material:true,plan_ready:true,fast_forward_verified:r.track.old.is_some(),..Default::default()})
    }).await.map_err(|_|stale())?
}
pub(crate) async fn controlled_import_confirm(exe:PathBuf,source:String,q:pb::ControlledImportConfirm,c:Cancel)->Result<pb::ControlledImportPublication>{
    tokio::task::spawn_blocking(move||{
        if !q.explicitly_confirmed{return Err(invalid());}
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;
        let r=ImportReceipt::load(&s,&q.plan_id,&c)?;
        if q.receipt_digest!=r.record().digest.0||a.namespace()?!=r.track.namespace||a.old_ref(&s.receipt.format)?!=r.track.old{return Err(stale());}
        let pre=import_scene(&s,&a,&r,&c)?;if pre.state.pack||pre.state.index||pre.state.foreign{return Err(stale());}
        assert_source_missing(&s,&a,&r.track.candidate,&c)?;
        let material=r.material(&s,&c)?;verify_import_material(&exe,&s.receipt.format,&r.track.candidate,r.track.old.as_ref(),&material,&c)?;
        let layout=r.layout(&a,&s.receipt.format,&c)?;let initial=r.state(&layout,&s.receipt.format)?;
        if initial.pack||initial.index||initial.foreign{return Err(stale());}
        // Both anonymous staging files and fsync must succeed before claim.
        let pack_stage=stage_anonymous(&layout.pack_dir,&material.pack,r.pack_digest,&c)?;
        let idx_stage=stage_anonymous(&layout.pack_dir,&material.index,r.index_digest,&c)?;
        let cf=r.confirmation(&s.receipt);let ledger=s.ledger.as_mut().ok_or_else(stale)?;let submitted=ledger.submit(&cf).map_err(ledger_err)?;
        let Some(ticket)=submitted.ticket else{return Err(stale());};let running=ledger.claim(ticket).map_err(ledger_err)?;
        let result=(||{
            let pre=import_scene(&s,&a,&r,&c)?;if pre.state.pack||pre.state.index||pre.state.foreign||a.old_ref(&s.receipt.format)?!=r.track.old||a.namespace()?!=r.track.namespace{return Err(stale());}
            assert_source_missing(&s,&a,&r.track.candidate,&c)?;
            let current=r.layout(&a,&s.receipt.format,&c)?;if dkey(&current.pack_dir)?!=dkey(&layout.pack_dir)?{return Err(stale());}
            let (p,i)=material_names(&r.material_oid,&s.receipt.format)?;
            link_anonymous(&pack_stage,&layout.pack_dir,&p,&c)?;
            // From this point a partial result is durable Unknown on any
            // failure; do not unlink a published pack, even if idx fails.
            check(&c)?;
            let partial=import_scene(&s,&a,&r,&c)?;if !partial.state.pack||partial.state.index||partial.state.foreign{return Err(stale());}
            link_anonymous(&idx_stage,&layout.pack_dir,&i,&c)?;
            let complete=import_scene(&s,&a,&r,&c)?;if !complete.state.pack||!complete.state.index||complete.state.foreign{return Err(stale());}
            // Real source-native candidate closure; independently strict verify
            // before expected-old tracking CAS. Source HEAD remains pinned old.
            let post_import_seal=ordinary_object_seal(&a,&s.receipt.format,&c)?;
            let sourced=import_source_query(&s,&a,&r.track.candidate,true,&c)?;
            verify_ordinary_pack(&exe,&s.receipt.format,&r.track.candidate,r.track.old.as_ref(),&sourced,&c)?;
            a.publish_expected_head_checked(&r.track,&r.source_head,&s.receipt.format,&c,||{
                let current=r.layout(&a,&s.receipt.format,&c)?;
                let actual=r.state(&current,&s.receipt.format)?;
                if !actual.pack||!actual.index||actual.foreign||
                   ordinary_object_seal(&a,&s.receipt.format,&c)?!=post_import_seal{return Err(stale());}Ok(())
            })?;
            let final_obs=verified_import_observation(&exe,&s,&a,&r,&c)?;
            if !final_obs.state.pack||!final_obs.state.index||final_obs.state.foreign||!final_obs.closure||
               final_obs.tip.as_deref()!=Some(r.track.candidate.as_str())||ordinary_object_seal(&a,&s.receipt.format,&c)?!=post_import_seal{return Err(stale());}
            Ok(final_obs)
        })();
        let success=result.is_ok();
        // A claimed operation must return its actual terminal evidence even
        // when the work cancellation token has fired. Read-only bounded
        // observation with a fresh token cannot link, retry, or clean up.
        let observed=if success{result}else{
            let (_sender,terminal)=tokio::sync::watch::channel(false);
            import_scene(&s,&a,&r,&terminal)
        };
        let outcome=if success{Outcome::Completed(domain(b"gitdock/import-observed/v1",&r.encode()))}else{Outcome::Unknown};
        let task=s.ledger.as_mut().ok_or_else(stale)?.record_outcome(running,outcome).map_err(ledger_err)?;
        Ok(import_status(&s,&r,q.tree_id,task,observed))
    }).await.map_err(|_|stale())?
}
pub(crate) async fn controlled_import_recheck(exe:PathBuf,source:String,q:pb::ControlledImportRecheck,c:Cancel)->Result<pb::ControlledImportPublication>{
    tokio::task::spawn_blocking(move||{
        let a=OrdinaryAnchor::open(Path::new(&source),&q.remote_name,&c)?;let mut s=ordinary_vault(&exe,&a,&q.workspace_id,&c)?;
        let r=ImportReceipt::load(&s,&q.plan_id,&c)?;if a.id!=r.track.source||a.remote!=r.track.remote{return Err(denied());}
        let ledger=s.ledger.as_ref().ok_or_else(stale)?;let task=ledger.lookup_plan(r.track.source,r.plan()).map_err(ledger_err)?.ok_or_else(stale)?;
        let task=ledger.verify_identity(task.id,&r.confirmation(&s.receipt)).map_err(ledger_err)?;
        let observed=verified_import_observation(&exe,&s,&a,&r,&c);
        // Never complete a tracking update from object-only state. Reconcile
        // only if actual source already has both exact files and candidate ref.
        let done=observed.as_ref().is_ok_and(|o|o.state.pack&&o.state.index&&!o.state.foreign&&o.closure&&o.tip.as_deref()==Some(r.track.candidate.as_str()));
        let task=if done&&matches!(task.state,State::Unknown|State::Running|State::CancelRequested|State::Partial|State::Paused){
            s.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(domain(b"gitdock/import-observed/v1",&r.encode()))).map_err(ledger_err)?
        }else{task};
        Ok(import_status(&s,&r,q.tree_id,task,observed))
    }).await.map_err(|_|stale())?
}

#[cfg(test)]
mod controlled_import_tests{
    use super::*;
    #[test]
    fn anonymous_pack_link_never_overwrites_matching_or_foreign_named_file(){
        let root=tempfile::tempdir().unwrap();let path=root.path().canonicalize().unwrap();let d=Dir::open_ambient_dir(&path,ambient_authority()).unwrap();
        let (_tx,c)=tokio::sync::watch::channel(false);let bytes=b"generated immutable object file";let digest=key(bytes);let name="pack-1111111111111111111111111111111111111111.pack";
        let staged=stage_anonymous(&d,bytes,digest,&c).unwrap();
        let target=path.join(name);fs::write(&target,bytes).unwrap();fs::set_permissions(&target,fs::Permissions::from_mode(0o444)).unwrap();
        let original=fs::metadata(&target).unwrap();assert!(link_anonymous(&staged,&d,name,&c).is_err());
        assert_eq!(fs::metadata(&target).unwrap().ino(),original.ino());assert_eq!(fs::read(&target).unwrap(),bytes);
        fs::remove_file(&target).unwrap();fs::write(&target,b"foreign pack").unwrap();
        let foreign=fs::metadata(&target).unwrap();assert!(link_anonymous(&staged,&d,name,&c).is_err());assert_eq!(fs::metadata(&target).unwrap().ino(),foreign.ino());assert_eq!(fs::read(&target).unwrap(),b"foreign pack");
        fs::remove_file(&target).unwrap();link_anonymous(&staged,&d,name,&c).unwrap();
        let m=fs::metadata(&target).unwrap();assert_eq!(m.ino(),staged.id.1);assert_eq!(m.nlink(),1);assert_eq!(m.mode()&0o777,0o444);assert_eq!(fs::read(&target).unwrap(),bytes);
    }
}
