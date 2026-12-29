//! Private task receipt/backup publication foundation. The caller must already
//! hold trusted enrollment of an application parent outside source repos.
//! No user path in a record name, no IPC, Git execution, or production
//! permission. Unix fsync/link evidence is not a guarantee against hostile
//! same-user processes, disk/controller failure or every power-loss mode.
//! Windows intentionally refuses until directory durability is established.
use crate::task_ledger::Key;
use std::{io::Read,path::Path,fs::File};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error{Invalid,Unverified,Busy,Exists,Incomplete,Canceled,Limit,Unsupported,Io}
type Result<T>=std::result::Result<T,Error>;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind{Receipt,Backup}
#[derive(Clone,Copy)]
pub struct RecordSpec{pub kind:Kind,pub id:Key,pub len:u64,pub digest:Key}
#[cfg(unix)]
impl RecordSpec{
    fn max(self)->u64{match self.kind{Kind::Receipt=>4*1024,Kind::Backup=>384*1024*1024}}
    fn validate(self)->Result<()>{
        if self.len==0{return Err(Error::Invalid);}
        if self.len>self.max(){return Err(Error::Limit);}Ok(())
    }
    fn name(self)->String{
        let mut s=match self.kind{Kind::Receipt=>"receipt-".to_owned(),Kind::Backup=>"backup-".to_owned()};
        const HEX:&[u8]=b"0123456789abcdef";
        for byte in self.id.0{s.push(HEX[(byte>>4) as usize] as char);s.push(HEX[(byte&15) as usize] as char);}
        s.push_str(".bin");s
    }
}

#[cfg(unix)]
mod unix{
    use super::*;
    use cap_fs_ext::{DirExt,FollowSymlinks,MetadataExt as CapMetadataExt,OpenOptionsFollowExt};
    use cap_std::{ambient_authority,fs::{Dir,DirBuilder,DirBuilderExt,Metadata,OpenOptions,OpenOptionsExt}};
    use fs2::FileExt;
    use sha2::{Digest,Sha256};
    use std::{cell::Cell,io::{self,Seek,SeekFrom,Write},os::unix::fs::{FileExt as PositionalIo,MetadataExt},path::PathBuf};

    const ROOT:&str="gitdock-task-store-v1";
    const LOCK:&str="session.lock";
    const MAGIC:&[u8]=b"GITDOCK-TASK-STORE-V1\n";
    const LOCK_BYTES:usize=MAGIC.len()+32;
    const MAX_RECORDS:usize=20_000;
    #[derive(Clone,Copy,PartialEq,Eq)]
    struct Id{dev:u64,ino:u64}
    fn id(md:&Metadata)->Id{Id{dev:CapMetadataExt::dev(md),ino:CapMetadataExt::ino(md)}}
    fn std_id(md:&std::fs::Metadata)->Id{Id{dev:MetadataExt::dev(md),ino:MetadataExt::ino(md)}}
    fn error(e:io::Error)->Error{
        match e.kind(){io::ErrorKind::AlreadyExists=>Error::Exists,io::ErrorKind::WouldBlock=>Error::Busy,_=>Error::Io}
    }
    fn dir_owner(dir:&Dir)->Result<Id>{
        let file=dir.try_clone().map_err(error)?.into_std_file();let md=file.metadata().map_err(error)?;
        if !md.is_dir()||md.uid()!=unsafe{libc::geteuid()}||md.mode()&0o777!=0o700{return Err(Error::Unverified);}
        let observed=id(&dir.dir_metadata().map_err(error)?);
        if std_id(&md)!=observed{return Err(Error::Unverified);}Ok(observed)
    }
    fn file_id(file:&File,links:u64,device:u64)->Result<Id>{
        let md=file.metadata().map_err(error)?;
        if !md.is_file()||md.uid()!=unsafe{libc::geteuid()}||md.mode()&0o777!=0o600||MetadataExt::nlink(&md)!=links||MetadataExt::dev(&md)!=device{
            return Err(Error::Unverified);
        }
        Ok(std_id(&md))
    }
    fn observed_file(dir:&Dir,name:&str,expected:Id,links:u64)->Result<u64>{
        let md=dir.symlink_metadata(name).map_err(error)?;
        if !md.is_file()||CapMetadataExt::nlink(&md)!=links||id(&md)!=expected{return Err(Error::Unverified);}
        Ok(md.len())
    }
    fn sync_dir(dir:&Dir)->Result<()>{
        // Capability directory handles may be O_PATH on Linux; obtain a
        // readable directory descriptor relative to the same anchored object,
        // verify its physical identity, then require directory fsync.
        let mut options=OpenOptions::new();options.read(true).follow(FollowSymlinks::No)
            .custom_flags(libc::O_DIRECTORY|libc::O_NONBLOCK|libc::O_NOCTTY);
        let file=dir.open_with(".",&options).map_err(error)?.into_std();
        let md=file.metadata().map_err(error)?;
        if !md.is_dir()||std_id(&md)!=dir_owner(dir)?{return Err(Error::Unverified);}
        file.sync_all().map_err(error)
    }
    fn child(parent:&Dir,device:u64)->Result<(Dir,Id)>{
        let md=parent.symlink_metadata(ROOT).map_err(error)?;
        if !md.is_dir()||id(&md).dev!=device{return Err(Error::Unverified);}
        let root=parent.open_dir_nofollow(ROOT).map_err(error)?;let actual=dir_owner(&root)?;
        if actual!=id(&md){return Err(Error::Unverified);}Ok((root,actual))
    }
    fn parent(approved:&Path,excluded:&[&Path])->Result<(PathBuf,Dir,Id)>{
        if !approved.is_absolute()||excluded.is_empty(){return Err(Error::Invalid);}
        let approved=approved.canonicalize().map_err(error)?;
        let target=approved.join(ROOT);
        for source in excluded{
            if !source.is_absolute(){return Err(Error::Invalid);}
            let source=source.canonicalize().map_err(error)?;
            if !source.is_dir()||target.starts_with(&source)||source.starts_with(&target){return Err(Error::Unverified);}
        }
        let dir=Dir::open_ambient_dir(&approved,ambient_authority()).map_err(error)?;
        let identity=dir_owner(&dir)?;
        let md=std::fs::symlink_metadata(&approved).map_err(error)?;
        if !md.is_dir()||std_id(&md)!=identity{return Err(Error::Unverified);}
        Ok((approved,dir,identity))
    }
    fn registration(parent:Id,root:Id,nonce:&[u8;32])->Key{
        let mut hash=Sha256::new();hash.update(b"gitdock/task-store-registration/v1");
        for value in [parent.dev,parent.ino,root.dev,root.ino,u64::from(unsafe{libc::geteuid()})]{hash.update(value.to_be_bytes());}
        hash.update(nonce);Key(hash.finalize().into())
    }
    fn open_new(root:&Dir,name:&str)->Result<File>{
        let mut opts=OpenOptions::new();opts.read(true).write(true).create_new(true).follow(FollowSymlinks::No)
            .mode(0o600).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
        Ok(root.open_with(name,&opts).map_err(error)?.into_std())
    }
    fn open_existing(root:&Dir,name:&str,write:bool,device:u64)->Result<(File,Id)>{
        let md=root.symlink_metadata(name).map_err(error)?;
        if !md.is_file()||id(&md).dev!=device||CapMetadataExt::nlink(&md)!=1{return Err(Error::Unverified);}
        let mut opts=OpenOptions::new();opts.read(true).write(write).follow(FollowSymlinks::No)
            .custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
        let file=root.open_with(name,&opts).map_err(error)?.into_std();
        let actual=file_id(&file,1,device)?;
        if actual!=id(&md)||observed_file(root,name,actual,1)?!=md.len(){return Err(Error::Unverified);}
        Ok((file,actual))
    }
    fn good_record_name(name:&str)->bool{
        let body=name.strip_prefix("receipt-").or_else(||name.strip_prefix("backup-"))
            .and_then(|s|s.strip_suffix(".bin"));
        body.is_some_and(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))
    }
    fn read_lock(file:&File)->Result<[u8;32]> {
        let mut bytes=[0;LOCK_BYTES];
        if file.metadata().map_err(error)?.len()!=LOCK_BYTES as u64||
            PositionalIo::read_exact_at(file,&mut bytes,0).is_err()||!bytes.starts_with(MAGIC){return Err(Error::Incomplete);}
        bytes[MAGIC.len()..].try_into().map_err(|_|Error::Incomplete)
    }
    fn digest_stream(mut stream:impl Read,mut output:impl Write,spec:RecordSpec,mut canceled:impl FnMut()->bool)->Result<()>{
        let mut left=spec.len;let mut digest=Sha256::new();let mut data=[0u8;64*1024];
        while left>0{
            if canceled(){return Err(Error::Canceled);}
            let limit=left.min(data.len() as u64) as usize;
            let count=stream.read(&mut data[..limit]).map_err(error)?;
            if count==0{return Err(Error::Unverified);}
            digest.update(&data[..count]);output.write_all(&data[..count]).map_err(error)?;left-=count as u64;
        }
        if canceled(){return Err(Error::Canceled);}
        if stream.read(&mut data[..1]).map_err(error)?!=0||Key(digest.finalize().into())!=spec.digest{return Err(Error::Unverified);}
        Ok(())
    }

    /// The anchored capability plus persistent exclusive coordination lock.
    /// Registration must be saved by a trusted caller outside this store.
    /// A partial store is preserved, never recreated under an existing name.
    pub struct Store{
        approved:PathBuf,parent:Dir,parent_id:Id,root:Dir,root_id:Id,lock:File,lock_id:Id,
        identity:Key,nonce:[u8;32],tainted:Cell<bool>,
    }
    impl Drop for Store{
        fn drop(&mut self){
            // Release only this held advisory lease, not its persistent name.
            // Closing alone can leave a shared open description briefly alive
            // during a concurrent process spawn, delaying a normal reopen.
            let _=FileExt::unlock(&self.lock);
        }
    }
    #[cfg(test)]
    fn boundary(point:&str){
        if std::env::var("GITDOCK_TASK_STORE_CHILD").as_deref()==Ok(point){
            let root=std::path::PathBuf::from(std::env::var_os("GITDOCK_TASK_STORE_FIXTURE").unwrap());
            std::fs::write(root.join("ready"),point).unwrap();
            loop{std::thread::park();}
        }
    }
    impl Store{
        pub fn create(approved:&Path,excluded:&[&Path])->Result<Self>{
            let (approved,parent,parent_id)=parent(approved,excluded)?;
            parent.create_dir_with(ROOT,DirBuilder::new().mode(0o700)).map_err(error)?;
            sync_dir(&parent)?;
            let (root,root_id)=child(&parent,parent_id.dev)?;
            let mut lock=open_new(&root,LOCK)?;let lock_id=file_id(&lock,1,root_id.dev)?;
            FileExt::try_lock_exclusive(&lock).map_err(error)?;
            // Fresh registration nonce prevents accidental identity reuse
            // after deletion/recreation of a directory with recycled inode.
            let mut nonce=[0;32];File::open("/dev/urandom").map_err(error)?.read_exact(&mut nonce).map_err(error)?;
            lock.write_all(MAGIC).map_err(error)?;lock.write_all(&nonce).map_err(error)?;lock.sync_all().map_err(error)?;sync_dir(&root)?;
            let identity=registration(parent_id,root_id,&nonce);
            let store=Self{approved,parent,parent_id,root,root_id,lock,lock_id,identity,nonce,tainted:Cell::new(false)};
            store.check()?;store.scan()?;Ok(store)
        }
        pub fn open(approved:&Path,excluded:&[&Path],expected:Key)->Result<Self>{
            let (approved,parent,parent_id)=parent(approved,excluded)?;
            let (root,root_id)=child(&parent,parent_id.dev)?;
            let (lock,lock_id)=open_existing(&root,LOCK,true,root_id.dev)?;
            FileExt::try_lock_exclusive(&lock).map_err(error)?;
            let nonce=read_lock(&lock)?;
            if registration(parent_id,root_id,&nonce)!=expected{return Err(Error::Unverified);}
            let store=Self{approved,parent,parent_id,root,root_id,lock,lock_id,identity:expected,nonce,tainted:Cell::new(false)};
            store.check()?;store.scan()?;
            // Re-establish directory durability before accepting any record
            // after an interruption, even if publication reached its final
            // name just before a previous sync error.
            sync_dir(&store.parent)?;sync_dir(&store.root)?;store.check()?;Ok(store)
        }
        pub fn registration(&self)->Key{self.identity}
        fn check(&self)->Result<()>{
            if self.tainted.get(){return Err(Error::Incomplete);}
            let md=std::fs::symlink_metadata(&self.approved).map_err(error)?;
            if !md.is_dir()||std_id(&md)!=self.parent_id||dir_owner(&self.parent)?!=self.parent_id||
                dir_owner(&self.root)?!=self.root_id{return Err(Error::Unverified);}
            let (_,named)=child(&self.parent,self.parent_id.dev)?;
            if named!=self.root_id||file_id(&self.lock,1,self.root_id.dev)?!=self.lock_id||
                observed_file(&self.root,LOCK,self.lock_id,1)?!=LOCK_BYTES as u64{return Err(Error::Unverified);}
            if read_lock(&self.lock)?!=self.nonce{return Err(Error::Unverified);}Ok(())
        }
        fn scan(&self)->Result<usize>{
            let mut count=0usize;
            for e in self.root.entries().map_err(error)?{
                let name=e.map_err(error)?.file_name().into_string().map_err(|_|Error::Unverified)?;
                if name==LOCK{continue;}
                count+=1;if count>MAX_RECORDS{return Err(Error::Limit);}
                if name.starts_with("pending-"){return Err(Error::Incomplete);}
                if !good_record_name(&name){return Err(Error::Unverified);}
                let md=self.root.symlink_metadata(&name).map_err(error)?;
                if !md.is_file()||id(&md).dev!=self.root_id.dev||CapMetadataExt::nlink(&md)!=1{return Err(Error::Unverified);}
            }
            Ok(count)
        }
        /// Publish one new exact record. The pending name is deliberately
        /// deterministic; after interruption no retry/truncation is permitted.
        /// link() is no-overwrite; final length/hash/identity are reverified
        /// after file sync and directory sync, before returning success.
        pub fn publish(&self,spec:RecordSpec,source:impl Read,mut canceled:impl FnMut()->bool)->Result<()>{
            spec.validate()?;self.check()?;
            if self.scan()?>=MAX_RECORDS{return Err(Error::Limit);}
            if canceled(){return Err(Error::Canceled);}
            let name=spec.name();let pending=format!("pending-{name}");
            match self.root.symlink_metadata(&name){
                Ok(_)=>return Err(Error::Exists),Err(e) if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(error(e)),
            }
            let mut file=open_new(&self.root,&pending)?;
            let outcome=(||{
                let origin=file_id(&file,1,self.root_id.dev)?;
                if observed_file(&self.root,&pending,origin,1)?!=0{return Err(Error::Unverified);}
                // Persist the fail-closed name before consuming any source bytes.
                sync_dir(&self.root)?;
                #[cfg(test)] boundary("empty");
                digest_stream(source,&mut file,spec,&mut canceled)?;
                file.sync_all().map_err(error)?;
                #[cfg(test)] boundary("flushed");
                if canceled(){return Err(Error::Canceled);}
                self.check()?;
                if file_id(&file,1,self.root_id.dev)?!=origin||observed_file(&self.root,&pending,origin,1)?!=spec.len{return Err(Error::Unverified);}
                self.root.hard_link(&pending,&self.root,&name).map_err(error)?;
                self.check()?;
                if file_id(&file,2,self.root_id.dev)?!=origin||observed_file(&self.root,&name,origin,2)?!=spec.len||
                    observed_file(&self.root,&pending,origin,2)?!=spec.len{return Err(Error::Unverified);}
                #[cfg(test)] boundary("linked");
                // Do not retire the pending evidence until the final name is durable.
                sync_dir(&self.root)?;
                #[cfg(test)] boundary("linked-durable");
                // Remove only the just-created, still matching pending link.
                self.root.remove_file(&pending).map_err(error)?;
                #[cfg(test)] boundary("retired");
                sync_dir(&self.root)?;
                #[cfg(test)] boundary("published");
                if file_id(&file,1,self.root_id.dev)?!=origin||observed_file(&self.root,&name,origin,1)?!=spec.len{return Err(Error::Unverified);}
                // Read back from the final name, not the pre-publication file.
                self.read(spec,&mut canceled)?;
                Ok(())
            })();
            if outcome.is_err(){self.tainted.set(true);}outcome
        }
        /// A fresh verified read, never an execution ticket. Any caller using
        /// the file must still revalidate it at its own use/authority boundary.
        pub fn read(&self,spec:RecordSpec,mut canceled:impl FnMut()->bool)->Result<File>{
            spec.validate()?;self.check()?;self.scan()?;let name=spec.name();
            if canceled(){return Err(Error::Canceled);}
            let (mut file,origin)=open_existing(&self.root,&name,false,self.root_id.dev)?;
            if observed_file(&self.root,&name,origin,1)?!=spec.len{return Err(Error::Unverified);}
            digest_stream(&mut file,io::sink(),spec,&mut canceled)?;
            if canceled(){return Err(Error::Canceled);}
            self.check()?;
            if file_id(&file,1,self.root_id.dev)?!=origin||observed_file(&self.root,&name,origin,1)?!=spec.len{return Err(Error::Unverified);}
            file.seek(SeekFrom::Start(0)).map_err(error)?;Ok(file)
        }
    }
}
#[cfg(unix)]
pub use unix::Store;

// An explicit platform gate rather than pretending file flush implies
// persistent directory entry publication on Windows.
#[cfg(not(unix))]
pub struct Store{_private:()}
#[cfg(not(unix))]
impl Store{
    pub fn create(_: &Path,_:&[&Path])->Result<Self>{Err(Error::Unsupported)}
    pub fn open(_: &Path,_:&[&Path],_:Key)->Result<Self>{Err(Error::Unsupported)}
    pub fn registration(&self)->Key{unreachable!("unsupported platform cannot construct a store")}
    pub fn publish(&self,_:RecordSpec,_:impl Read,_:impl FnMut()->bool)->Result<()>{Err(Error::Unsupported)}
    pub fn read(&self,_:RecordSpec,_:impl FnMut()->bool)->Result<File>{Err(Error::Unsupported)}
}

#[cfg(all(test,unix))]
mod tests{
    use super::*;
    use sha2::{Digest,Sha256};
    use std::{fs,io::{Cursor,Read},os::unix::fs::PermissionsExt,path::PathBuf,process::{Command,Stdio},time::{Duration,Instant}};
    const ROOT:&str="gitdock-task-store-v1";
    struct Fixture{_root:tempfile::TempDir,approved:PathBuf,source:PathBuf}
    fn directory(path:&Path){fs::create_dir(path).unwrap();fs::set_permissions(path,fs::Permissions::from_mode(0o700)).unwrap();}
    impl Fixture{
        fn new()->Self{
            let mut builder=tempfile::Builder::new();builder.prefix("gitdock-store-process-").permissions(fs::Permissions::from_mode(0o700));
            let root=builder.tempdir().unwrap();let approved=root.path().join("app");let source=root.path().join("source");
            directory(&approved);directory(&source);fs::write(source.join("fixture.txt"),b"source fixture").unwrap();
            fs::write(root.path().join("test-fixture"),b"GITDOCK-STORE-PROCESS-TEST").unwrap();
            Self{_root:root,approved,source}
        }
        fn create(&self)->Store{Store::create(&self.approved,&[&self.source]).unwrap()}
        fn path(&self)->PathBuf{self.approved.join(ROOT)}
        fn open(&self,identity:Key)->Result<Store>{Store::open(&self.approved,&[&self.source],identity)}
        fn unchanged(&self){assert_eq!(fs::read(self.source.join("fixture.txt")).unwrap(),b"source fixture");assert_eq!(fs::read_dir(&self.source).unwrap().count(),1);}
    }
    fn spec(kind:Kind,id:u8,bytes:&[u8])->RecordSpec{RecordSpec{kind,id:Key([id;32]),len:bytes.len() as u64,digest:Key(Sha256::digest(bytes).into())}}
    fn read_all(mut file:File)->Vec<u8>{let mut out=Vec::new();file.read_to_end(&mut out).unwrap();out}

    #[test]
    fn private_store_publishes_exact_archive_and_receipt_once_and_reopens_registered_identity(){
        use crate::{backup_archive::{Archive,write_archive},backup_manifest::{Manifest,ObjectFormat,Platform,UNBORN_VERSION}};
        let fixture=Fixture::new();let store=fixture.create();let identity=store.registration();
        let receipt=b"fixture opaque receipt";let receipt_spec=spec(Kind::Receipt,9,receipt);
        store.publish(receipt_spec,receipt.as_slice(),||false).unwrap();assert_eq!(read_all(store.read(receipt_spec,||false).unwrap()),receipt);
        let mut out=Cursor::new(Vec::new());
        let manifest=Manifest{version:UNBORN_VERSION,object_format:ObjectFormat::Sha1 as i32,platform:Platform::Unix as i32,
            repository_key:vec![1;32],plan_key:vec![2;32],fingerprint:vec![3;32],head_ref:b"refs/heads/main".to_vec(),..Default::default()};
        let report=write_archive(&mut out,&manifest,|_|Ok(Cursor::new(Vec::<u8>::new())),||false).unwrap();
        let bytes=out.into_inner();let backup=spec(Kind::Backup,9,&bytes);store.publish(backup,bytes.as_slice(),||false).unwrap();
        assert_eq!(Archive::open(store.read(backup,||false).unwrap(),||false).unwrap().initial_report().manifest_digest,report.manifest_digest);
        assert!(matches!(store.publish(receipt_spec,b"not replacement".as_slice(),||false),Err(Error::Exists)));
        assert!(matches!(fixture.open(identity),Err(Error::Busy)));fixture.unchanged();drop(store);
        assert!(matches!(fixture.open(Key([0;32])),Err(Error::Unverified)));
        let reopened=fixture.open(identity).unwrap();assert_eq!(read_all(reopened.read(receipt_spec,||false).unwrap()),receipt);
        assert_eq!(read_all(reopened.read(backup,||false).unwrap()),bytes);fixture.unchanged();
    }

    #[test]
    fn private_store_rejects_overlap_aliases_corruption_and_replaced_identity(){
        let fixture=Fixture::new();
        assert!(matches!(Store::create(&fixture.source,&[&fixture.source]),Err(Error::Unverified)));
        assert!(!fixture.source.join(ROOT).exists());
        let store=fixture.create();let original=b"receipt bytes";let record=spec(Kind::Receipt,1,original);
        store.publish(record,original.as_slice(),||false).unwrap();
        let real=fixture.path().join(record.name());let alias=fixture._root.path().join("extra-link");
        fs::hard_link(&real,&alias).unwrap();assert!(matches!(store.read(record,||false),Err(Error::Unverified)));fs::remove_file(&alias).unwrap();
        fs::write(&real,b"changed bytes").unwrap();assert!(matches!(store.read(record,||false),Err(Error::Unverified)));
        assert_eq!(fs::read(&real).unwrap(),b"changed bytes");
        fs::rename(fixture.path(),fixture.approved.join("old-store")).unwrap();
        std::os::unix::fs::symlink("old-store",fixture.path()).unwrap();
        assert!(matches!(store.publish(spec(Kind::Receipt,2,b"never"),b"never".as_slice(),||false),Err(Error::Unverified)));
        fs::remove_file(fixture.path()).unwrap();directory(&fixture.path());
        assert!(matches!(store.publish(spec(Kind::Receipt,2,b"never"),b"never".as_slice(),||false),Err(Error::Unverified)));
        assert!(fs::read_dir(fixture.path()).unwrap().next().is_none());assert!(fixture.approved.join("old-store").join(record.name()).is_file());fixture.unchanged();
    }
    #[test]
    fn private_store_pending_failures_are_retained_and_never_recreated(){
        for scenario in ["digest","cancel","trailing"]{
            let fixture=Fixture::new();let store=fixture.create();let identity=store.registration();
            let data=vec![b'x';128*1024];let mut record=spec(Kind::Backup,2,&data);
            if scenario=="digest"{record.digest=Key([0;32]);}
            if scenario=="trailing"{record.len-=1;}
            let ticks=std::cell::Cell::new(0);
            let result=store.publish(record,data.as_slice(),||{ticks.set(ticks.get()+1);scenario=="cancel"&&ticks.get()>2});
            assert!(matches!(result,Err(Error::Unverified|Error::Canceled)));
            let pending=fixture.path().join(format!("pending-{}",record.name()));
            assert!(pending.is_file());assert!(!fixture.path().join(record.name()).exists());
            assert!(matches!(store.read(record,||false),Err(Error::Incomplete)));drop(store);
            match fixture.open(identity){Err(Error::Incomplete)=>{},Err(other)=>panic!("{scenario}: unexpected reopen error {other:?}"),Ok(_)=>panic!("{scenario}: incomplete store reopened")}
            assert!(pending.is_file());fixture.unchanged();
        }
    }
    #[test]
    fn private_store_refuses_symlink_record_and_interrupted_link_publication(){
        let fixture=Fixture::new();let store=fixture.create();let identity=store.registration();
        let spec=spec(Kind::Receipt,4,b"sensitive fixture");store.publish(spec,b"sensitive fixture".as_slice(),||false).unwrap();
        let path=fixture.path().join(spec.name());fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(fixture.source.join("fixture.txt"),&path).unwrap();
        assert!(matches!(store.read(spec,||false),Err(Error::Unverified)));drop(store);
        assert!(matches!(fixture.open(identity),Err(Error::Unverified)));fixture.unchanged();
        fs::remove_file(&path).unwrap();
        // A process dying between atomic no-overwrite link and unlink can
        // leave both names. Do not treat either as a certified publication or
        // remove the extra link on startup.
        let pending=fixture.path().join(format!("pending-{}",spec.name()));
        fs::write(&pending,b"sensitive fixture").unwrap();fs::set_permissions(&pending,fs::Permissions::from_mode(0o600)).unwrap();
        fs::hard_link(&pending,&path).unwrap();
        assert!(matches!(fixture.open(identity),Err(Error::Incomplete|Error::Unverified)));
        assert!(pending.is_file()&&path.is_file());fixture.unchanged();
    }
    #[test]
    fn task_store_process_helper(){
        let Ok(mode)=std::env::var("GITDOCK_TASK_STORE_CHILD") else{return;};
        let root=PathBuf::from(std::env::var_os("GITDOCK_TASK_STORE_FIXTURE").unwrap());
        assert!(root.file_name().unwrap().to_string_lossy().starts_with("gitdock-store-process-"));
        assert_eq!(fs::read(root.join("test-fixture")).unwrap(),b"GITDOCK-STORE-PROCESS-TEST");
        let approved=root.join("app");let source=root.join("source");
        let identity=Key(fs::read(root.join("registration")).unwrap().try_into().unwrap());
        let store=Store::open(&approved,&[&source],identity).unwrap();
        if mode=="hold"{fs::write(root.join("ready"),b"locked").unwrap();loop{std::thread::sleep(Duration::from_secs(60));}}
        if mode!="pending"{
            let data=vec![b'x';128*1024];store.publish(spec(Kind::Backup,6,&data),data.as_slice(),||false).unwrap();
            panic!("expected boundary");
        }
        struct InterruptedReader{ready:PathBuf,first:bool}
        impl Read for InterruptedReader{
            fn read(&mut self,buf:&mut [u8])->std::io::Result<usize>{
                if self.first{self.first=false;buf.fill(b'x');return Ok(buf.len());}
                fs::write(&self.ready,b"partial").unwrap();loop{std::thread::sleep(Duration::from_secs(60));}
            }
        }
        let data=vec![b'x';128*1024];let record=spec(Kind::Backup,6,&data);
        let _=store.publish(record,InterruptedReader{ready:root.join("ready"),first:true},||false);
        panic!("fixture process should be killed while writing");
    }
    #[test]
    fn process_death_releases_exclusive_lease_but_preserves_incomplete_record(){
        for mode in ["hold","empty","pending","flushed","linked","linked-durable","retired","published"]{
            let fixture=Fixture::new();let store=fixture.create();let identity=store.registration();
            let data=b"before process";let record=spec(Kind::Receipt,5,data);store.publish(record,data.as_slice(),||false).unwrap();drop(store);
            fs::write(fixture._root.path().join("registration"),identity.0).unwrap();
            let mut child=Command::new(std::env::current_exe().unwrap()).args(["--exact","task_store::tests::task_store_process_helper","--nocapture"])
                .env("GITDOCK_TASK_STORE_CHILD",mode).env("GITDOCK_TASK_STORE_FIXTURE",fixture._root.path()).stdout(Stdio::null()).spawn().unwrap();
            let started=Instant::now();let ready=fixture._root.path().join("ready");
            while !ready.exists()&&started.elapsed()<Duration::from_secs(10)&&child.try_wait().unwrap().is_none(){std::thread::sleep(Duration::from_millis(20));}
            let was_ready=ready.exists();let busy=was_ready&&matches!(fixture.open(identity),Err(Error::Busy));
            let _=child.kill();let _=child.wait();assert!(was_ready&&busy);
            if mode=="hold"{let reopened=fixture.open(identity).unwrap();assert_eq!(read_all(reopened.read(record,||false).unwrap()),data);}
            else if matches!(mode,"retired"|"published"){
                let data=vec![b'x';128*1024];let reopened=fixture.open(identity).unwrap();
                assert_eq!(read_all(reopened.read(spec(Kind::Backup,6,&data),||false).unwrap()),data);
            } else{
                let pending_spec=spec(Kind::Backup,6,&vec![b'x';128*1024]);
                // Directory iteration is unordered: a dual-linked final entry can
                // be rejected before the scanner reaches the pending marker.
                let error=fixture.open(identity).err();
                if matches!(mode,"linked"|"linked-durable"){
                    assert!(matches!(error,Some(Error::Incomplete|Error::Unverified)),"{mode}: {error:?}");
                }else{assert_eq!(error,Some(Error::Incomplete),"{mode}");}
                assert!(fixture.path().join(format!("pending-{}",pending_spec.name())).is_file());assert_eq!(fixture.path().join(pending_spec.name()).exists(), matches!(mode,"linked"|"linked-durable"));
                assert_eq!(fs::read(fixture.path().join(record.name())).unwrap(),data);
            }
            fixture.unchanged();
        }
    }
}

#[cfg(all(test,not(unix)))]
mod unsupported_tests{
    use super::*;
    #[test]
    fn unsupported_directory_durability_refuses_before_writing(){
        let parent=tempfile::tempdir().unwrap();let source=tempfile::tempdir().unwrap();
        assert!(matches!(Store::create(parent.path(),&[source.path()]),Err(Error::Unsupported)));
        assert!(matches!(Store::open(parent.path(),&[source.path()],Key([1;32])),Err(Error::Unsupported)));
        assert!(std::fs::read_dir(parent.path()).unwrap().next().is_none());
    }
}
