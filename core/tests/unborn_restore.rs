//! Real, disposable unborn Git backup/rebuild fixtures in both object formats.
//! Never receives a user repository path; all source/destination data is generated.
use gitdock_core::{backup_archive::{Archive,write_archive},backup_manifest::{self as bm,ContentRef,EntryKind,IndexEntry,Manifest,ObjectFormat,Platform,WorktreeEntry,UNBORN_VERSION},
    index_transaction::{Error,Result},task_ledger::Key,unborn_restore::{UnbornImage,UnbornRestoreTarget,restore_unborn}};
use sha2::{Digest,Sha256};
use std::{cell::Cell,collections::BTreeMap,fs,io::{Cursor,Write},path::{Path,PathBuf},process::{Command,Output,Stdio},rc::Rc};

type Contents=BTreeMap<Vec<u8>,Vec<u8>>;
fn key(path:&Path,domain:&[u8])->Key{
    let mut d=Sha256::new();d.update(domain);d.update(path.canonicalize().unwrap().to_string_lossy().as_bytes());
    let md=fs::metadata(path).unwrap();
    #[cfg(unix)]{use std::os::unix::fs::MetadataExt;d.update(md.dev().to_be_bytes());d.update(md.ino().to_be_bytes());}
    #[cfg(windows)]{use std::os::windows::fs::MetadataExt;d.update(md.creation_time().to_be_bytes());}
    Key(d.finalize().into())
}
fn identity(repo:&Path)->(Key,Key){(key(&repo.join(".git"),b"fixture common"),key(repo,b"fixture worktree"))}
fn platform()->Platform{if cfg!(windows){Platform::Windows}else{Platform::Unix}}
fn format_name(format:ObjectFormat)->&'static str{match format{ObjectFormat::Sha1=>"sha1",ObjectFormat::Sha256=>"sha256",_=>panic!("format")}}
fn run(repo:&Path,args:&[&str],input:Option<&[u8]>)->Output{
    let mut c=Command::new("git");for(name,_) in std::env::vars_os(){if name.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){c.env_remove(name);}}
    c.current_dir(repo).env("HOME",repo).env("XDG_CONFIG_HOME",repo).env("GIT_CONFIG_NOSYSTEM","1")
        .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_OPTIONAL_LOCKS","0")
        .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","")
        .args(["--no-pager","-c","core.autocrlf=false","-c","maintenance.auto=false","-c","gc.auto=0"]).args(args)
        .stdin(if input.is_some(){Stdio::piped()}else{Stdio::null()}).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child=c.spawn().unwrap();if let Some(bytes)=input{child.stdin.take().unwrap().write_all(bytes).unwrap();}child.wait_with_output().unwrap()
}
fn git(repo:&Path,args:&[&str])->Vec<u8>{let r=run(repo,args,None);assert!(r.status.success(),"fixture Git failed: {:?}",args);r.stdout}
fn text_line(data:Vec<u8>)->String{String::from_utf8(data).unwrap().trim_end().into()}
fn init(repo:&Path,format:ObjectFormat,head_ref:&[u8]){
    let full=std::str::from_utf8(head_ref).unwrap();let branch=full.strip_prefix("refs/heads/").unwrap();
    git(repo,&["init","-q","--template=","-b",branch,&format!("--object-format={}",format_name(format))]);
}
fn content(bytes:Vec<u8>,objects:&mut Contents)->ContentRef{
    let digest=Sha256::digest(&bytes).to_vec();let length=bytes.len() as u64;
    if let Some(prior)=objects.insert(digest.clone(),bytes.clone()){assert_eq!(prior,bytes);}
    ContentRef{digest,length}
}
fn mode(path:&Path,dir:bool)->u32{
    #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;let _=dir;fs::metadata(path).unwrap().permissions().mode()&0o777}
    #[cfg(windows)]{let _=path;if dir{0o755}else{0o644}}
}
fn capture_catalog(repo:&Path,format:ObjectFormat)->(Manifest,Contents){
    assert_eq!(text_line(git(repo,&["rev-parse","--show-object-format"])),format_name(format));
    let h=run(repo,&["rev-parse","--verify","--quiet","HEAD^{commit}"],None);
    let head_oid=if h.status.success(){text_line(h.stdout).into_bytes()}else{vec![]};
    let raw_refs=run(repo,&["show-ref"],None);let mut refs=Vec::new();
    if head_oid.is_empty(){assert_eq!(raw_refs.status.code(),Some(1));assert!(raw_refs.stdout.is_empty());}
    else{
        assert!(raw_refs.status.success());
        for row in text_line(raw_refs.stdout).lines(){let (oid,name)=row.split_once(' ').unwrap();
            refs.push(bm::RefState{name:name.as_bytes().to_vec(),oid:oid.as_bytes().to_vec()});}
        refs.sort_by(|a,b|a.name.cmp(&b.name));
    }
    let symbolic=run(repo,&["symbolic-ref","--quiet","HEAD"],None);
    let head_ref=if symbolic.status.success(){text_line(symbolic.stdout).into_bytes()}else{assert_eq!(symbolic.status.code(),Some(1));vec![]};
    let mut objects=Contents::new();let mut index=Vec::new();
    let raw=git(repo,&["ls-files","--stage","-z"]);
    for row in raw.split(|b|*b==0).filter(|r|!r.is_empty()){
        let mut record=row.splitn(2,|b|*b==b'\t');let header=std::str::from_utf8(record.next().unwrap()).unwrap();let path=record.next().unwrap().to_vec();
        let fields=header.split_whitespace().collect::<Vec<_>>();assert_eq!(fields.len(),3);assert_eq!(fields[2],"0");
        let mode=u32::from_str_radix(fields[0],8).unwrap();let oid=fields[1].as_bytes().to_vec();let blob=content(git(repo,&["cat-file","blob",fields[1]]),&mut objects);
        index.push(IndexEntry{path_key:path,mode,oid,blob:Some(blob)});
    }
    index.sort_by(|a,b|a.path_key.cmp(&b.path_key));
    let mut worktree=Vec::new();
    fn walk(root:&Path,dir:&Path,entries:&mut Vec<WorktreeEntry>,objects:&mut Contents){
        for e in fs::read_dir(dir).unwrap(){let e=e.unwrap();let p=e.path();
            if dir==root&&e.file_name()==".git"{continue;}
            let path=p.strip_prefix(root).unwrap().to_str().unwrap().replace('\\',"/").into_bytes();let ft=e.file_type().unwrap();
            if ft.is_dir(){entries.push(WorktreeEntry{path_key:path,kind:EntryKind::Directory as i32,mode:mode(&p,true),content:None});walk(root,&p,entries,objects);}
            else{assert!(ft.is_file());entries.push(WorktreeEntry{path_key:path,kind:EntryKind::Regular as i32,mode:mode(&p,false),content:Some(content(fs::read(p).unwrap(),objects))});}
        }
    }
    walk(repo,repo,&mut worktree,&mut objects);worktree.sort_by(|a,b|a.path_key.cmp(&b.path_key));
    (Manifest{version:if head_oid.is_empty(){UNBORN_VERSION}else{1},object_format:format as i32,platform:platform() as i32,target_oid:head_oid.clone(),head_oid,head_ref,refs,index,worktree,..Default::default()},objects)
}
fn snapshot(root:&Path)->BTreeMap<PathBuf,Option<(Vec<u8>,std::time::SystemTime)>>{
    fn walk(root:&Path,dir:&Path,out:&mut BTreeMap<PathBuf,Option<(Vec<u8>,std::time::SystemTime)>>){for e in fs::read_dir(dir).unwrap(){let e=e.unwrap();let p=e.path();let key=p.strip_prefix(root).unwrap().to_path_buf();
        if e.file_type().unwrap().is_dir(){out.insert(key,None);walk(root,&p,out);}else{out.insert(key,Some((fs::read(&p).unwrap(),fs::metadata(&p).unwrap().modified().unwrap())));}}}
    let mut out=BTreeMap::new();walk(root,root,&mut out);out
}
fn archive_for(repo:&Path,format:ObjectFormat)->(Vec<u8>,[u8;32],Manifest){
    let (mut manifest,objects)=capture_catalog(repo,format);
    manifest.repository_key=identity(repo).0.0.to_vec();manifest.plan_key=vec![2;32];manifest.fingerprint=vec![3;32];
    let mut out=Cursor::new(Vec::new());let report=write_archive(&mut out,&manifest,|r|Ok(Cursor::new(objects.get(&r.digest).unwrap().clone())),||false).unwrap();
    (out.into_inner(),report.manifest_digest,manifest)
}
struct Destination{_root:tempfile::TempDir,repo:PathBuf,format:ObjectFormat,fault:bool,broken:bool,index_calls:Rc<Cell<usize>>,file_calls:Rc<Cell<usize>>}
impl Destination{
    fn new(format:ObjectFormat,head_ref:&[u8],fault:bool,index_calls:Rc<Cell<usize>>,file_calls:Rc<Cell<usize>>)->Self{
        let root=tempfile::tempdir().unwrap();let repo=root.path().join("independent");fs::create_dir(&repo).unwrap();init(&repo,format,head_ref);
        Self{_root:root,repo,format,fault,broken:false,index_calls,file_calls}
    }
}
impl UnbornRestoreTarget for Destination{
    fn identity(&self)->Result<(Key,Key)>{let (r,t)=identity(&self.repo);Ok((r,if self.broken{Key([99;32])}else{t}))}
    fn add_index(&mut self,entry:&IndexEntry,data:&[u8])->Result<()>{
        self.index_calls.set(self.index_calls.get()+1);
        let output=run(&self.repo,&["hash-object","-w","--stdin"],Some(data));assert!(output.status.success());let oid=text_line(output.stdout);assert_eq!(oid.as_bytes(),entry.oid);
        let path=std::str::from_utf8(&entry.path_key).unwrap();let mode=format!("{:o}",entry.mode);
        git(&self.repo,&["update-index","--add","--cacheinfo",&format!("{mode},{oid},{path}")]);
        if self.fault {self.broken=true;}
        Ok(())
    }
    fn create_worktree(&mut self,entry:&WorktreeEntry,data:Option<&[u8]>)->Result<()>{
        self.file_calls.set(self.file_calls.get()+1);let path=self.repo.join(std::str::from_utf8(&entry.path_key).unwrap());assert!(!path.exists());
        match entry.kind(){EntryKind::Directory=>fs::create_dir(&path).unwrap(),EntryKind::Regular=>fs::write(&path,data.unwrap()).unwrap(),_=>return Err(Error::Unsupported)}
        #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;fs::set_permissions(path,fs::Permissions::from_mode(entry.mode)).unwrap();}
        Ok(())
    }
    fn read_back(self)->Result<UnbornImage>{git(&self.repo,&["fsck","--full","--strict"]);let (repository,tree)=identity(&self.repo);
        Ok(UnbornImage{repository,tree,catalog:capture_catalog(&self.repo,self.format).0})}
}

#[test]
fn unborn_archive_restores_staged_dirty_untracked_and_empty_layers_independently(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        let root=tempfile::tempdir().unwrap();let repo=root.path().join("source");fs::create_dir(&repo).unwrap();init(&repo,format,b"refs/heads/main");
        for populate in [false,true]{
            if populate{
                fs::create_dir(repo.join("folder")).unwrap();fs::write(repo.join("folder/staged.txt"),b"staged fixture\r\n").unwrap();
                git(&repo,&["add","--","folder/staged.txt"]);fs::write(repo.join("folder/staged.txt"),b"dirty fixture\n").unwrap();
                fs::write(repo.join("loose.txt"),b"untracked fixture\n").unwrap();fs::create_dir(repo.join("empty")).unwrap();
            }
            let before=snapshot(&repo);let (bytes,digest,manifest)=archive_for(&repo,format);
            let mut archive=Archive::open(Cursor::new(bytes.clone()),||false).unwrap();
            let indexes=Rc::new(Cell::new(0));let files=Rc::new(Cell::new(0));
            let verified=restore_unborn(&mut archive,digest,|f,p,head|{assert_eq!(p,platform());Ok(Destination::new(f,head,false,indexes.clone(),files.clone()))},||false).unwrap();
            assert_eq!(verified.digest(),digest);assert_ne!(verified.image().repository,identity(&repo).0);
            assert_eq!(verified.image().catalog.index,manifest.index);assert_eq!(verified.image().catalog.worktree,manifest.worktree);
            assert!(verified.image().catalog.head_oid.is_empty());assert_eq!(verified.image().catalog.head_ref,b"refs/heads/main");
            assert_eq!(indexes.get(),manifest.index.len());assert_eq!(files.get(),manifest.worktree.len());assert_eq!(snapshot(&repo),before);
            assert_eq!(archive.verify(||false).unwrap().manifest_digest,digest);
            if populate{
                let mut damaged=Archive::open(Cursor::new(bytes),||false).unwrap();let indexes=Rc::new(Cell::new(0));let files=Rc::new(Cell::new(0));
                assert!(matches!(restore_unborn(&mut damaged,digest,|f,_,head|Ok(Destination::new(f,head,true,indexes.clone(),files.clone())),||false),Err(Error::Unverified)));
                assert_eq!(indexes.get(),1);assert_eq!(files.get(),0);assert_eq!(damaged.verify(||false).unwrap().manifest_digest,digest);assert_eq!(snapshot(&repo),before);
                let indexes=Rc::new(Cell::new(0));let files=Rc::new(Cell::new(0));let cancel_after=indexes.clone();
                assert!(matches!(restore_unborn(&mut damaged,digest,|f,_,head|Ok(Destination::new(f,head,false,indexes.clone(),files.clone())),||cancel_after.get()>0),Err(Error::Canceled)));
                assert_eq!(indexes.get(),1);assert_eq!(files.get(),0);assert_eq!(damaged.verify(||false).unwrap().manifest_digest,digest);assert_eq!(snapshot(&repo),before);
            }
        }
    }
}

#[test]
fn unborn_manifest_rejects_ambiguous_or_mixed_history_profiles(){
    let root=tempfile::tempdir().unwrap();let repo=root.path().join("source");fs::create_dir(&repo).unwrap();init(&repo,ObjectFormat::Sha1,b"refs/heads/main");
    let (_,_,manifest)=archive_for(&repo,ObjectFormat::Sha1);assert!(manifest.encode_checked().is_ok());
    let mut wrong=manifest.clone();wrong.version=1;assert!(wrong.encode_checked().is_err());
    let mut wrong=manifest.clone();wrong.head_oid=vec![b'a';40];assert!(wrong.encode_checked().is_err());
    let mut wrong=manifest.clone();wrong.head_ref.clear();assert!(wrong.encode_checked().is_err());
    let mut wrong=manifest.clone();wrong.target_oid=vec![b'a';40];assert!(wrong.encode_checked().is_err());
    let mut wrong=manifest.clone();wrong.refs.push(bm::RefState{name:b"refs/heads/other".to_vec(),oid:vec![b'a';40]});assert!(wrong.encode_checked().is_err());
    let mut wrong=manifest.clone();wrong.bundle=Some(ContentRef{digest:vec![1;32],length:1});assert!(wrong.encode_checked().is_err());
}

#[test]
fn wrong_digest_and_cancellation_refuse_to_create_a_destination(){
    let root=tempfile::tempdir().unwrap();let repo=root.path().join("source");fs::create_dir(&repo).unwrap();init(&repo,ObjectFormat::Sha1,b"refs/heads/main");
    let (bytes,digest,_)=archive_for(&repo,ObjectFormat::Sha1);let mut archive=Archive::open(Cursor::new(bytes),||false).unwrap();
    let mut wrong=digest;wrong[0]^=1;let calls=Cell::new(0usize);
    let create=|_:ObjectFormat,_:Platform,_:&[u8]|->Result<Destination>{calls.set(calls.get()+1);panic!("invalid restore should not allocate")};
    assert!(matches!(restore_unborn(&mut archive,wrong,create,||false),Err(Error::Unverified)));
    assert!(matches!(restore_unborn(&mut archive,digest,create,||true),Err(Error::Canceled)));
    assert_eq!(calls.get(),0);assert_eq!(archive.verify(||false).unwrap().manifest_digest,digest);
}

// Complete first-commit foundation transaction. This adapter is intentionally
// confined to fixtures: pre-generating candidate objects in the disposable
// source is not a production plan, nor does this fixture establish production
// process exclusion, private storage or Windows directory durability.
use gitdock_core::{first_commit as fc,index_transaction::Publication,task_ledger::{Ledger,State,Task}};
const FIRST_MESSAGE:&str="fixture first commit\n";
fn first_stamp(repo:&Path,oid:&str)->fc::CommitStamp{
    let raw=git(repo,&["cat-file","commit",oid]);
    let split=raw.windows(2).position(|b|b==b"\n\n").unwrap();let header=&raw[..split];
    let lines=header.split(|b|*b==b'\n').collect::<Vec<_>>();
    let tree=lines[0].strip_prefix(b"tree ").unwrap().to_vec();
    fc::CommitStamp{oid:oid.as_bytes().to_vec(),tree_oid:tree,payload_digest:Key(Sha256::digest(&raw).into()),
        message_digest:Key(Sha256::digest(&raw[split+2..]).into()),parents:lines.iter().filter(|b|b.starts_with(b"parent ")).count() as u32}
}
fn first_image(repo:&Path,format:ObjectFormat)->fc::Image{
    let (repository,tree)=identity(repo);let (catalog,_)=capture_catalog(repo,format);
    let commit=if catalog.head_oid.is_empty(){None}else{Some(first_stamp(repo,std::str::from_utf8(&catalog.head_oid).unwrap()))};
    fc::Image{repository,tree,safeguards:Key(Sha256::digest(fs::read(repo.join(".git/config")).unwrap()).into()),
        index_image:Key(Sha256::digest(fs::read(repo.join(".git/index")).unwrap()).into()),catalog,commit}
}
fn fixture_staged_tree(repo:&Path,tree:&str)->bool{
    let raw_index=git(repo,&["ls-files","--stage","-z"]);
    let raw_tree=git(repo,&["ls-tree","-r","-z",tree]);
    fn rows(raw:&[u8],is_tree:bool)->BTreeMap<Vec<u8>,(String,String)>{
        let mut out=BTreeMap::new();
        for row in raw.split(|b|*b==0).filter(|r|!r.is_empty()){
            let mut parts=row.splitn(2,|b|*b==b'\t');let fields=std::str::from_utf8(parts.next().unwrap()).unwrap().split_whitespace().collect::<Vec<_>>();
            let path=parts.next().unwrap().to_vec();assert_eq!(fields.len(),3);
            let oid=if is_tree{assert_eq!(fields[1],"blob");fields[2]}else{assert_eq!(fields[2],"0");fields[1]};
            assert!(out.insert(path,(fields[0].into(),oid.into())).is_none());
        }out
    }
    rows(&raw_index,false)==rows(&raw_tree,true)
}
struct FirstScene{
    _root:tempfile::TempDir,repo:PathBuf,archive:PathBuf,receipt:PathBuf,db:PathBuf,format:ObjectFormat,
    stamp:fc::CommitStamp,other:String,attempts:Cell<usize>,
}
impl FirstScene{
    fn new(format:ObjectFormat)->Self{
        let mut b=tempfile::Builder::new();b.prefix("gitdock-first-coordinator-");
        #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;b.permissions(fs::Permissions::from_mode(0o700));}
        let root=b.tempdir().unwrap();let repo=root.path().join("source");fs::create_dir(&repo).unwrap();init(&repo,format,b"refs/heads/main");
        git(&repo,&["config","user.name","Fixture"]);git(&repo,&["config","user.email","fixture@example.invalid"]);git(&repo,&["config","commit.gpgsign","false"]);
        fs::write(repo.join("file.txt"),b"staged fixture\n").unwrap();git(&repo,&["add","--","file.txt"]);
        fs::write(repo.join("file.txt"),b"dirty fixture\n").unwrap();fs::write(repo.join("loose.txt"),b"untracked fixture\n").unwrap();
        // Test only: objects pre-created in disposable source, before review.
        let tree=text_line(git(&repo,&["write-tree"]));let candidate=text_line(git(&repo,&["commit-tree",&tree,"-m",FIRST_MESSAGE]));
        let other=text_line(git(&repo,&["commit-tree",&tree,"-m","external fixture winner"]));assert_ne!(candidate,other);
        let stamp=first_stamp(&repo,&candidate);
        assert_eq!(stamp.message_digest,Key(Sha256::digest(FIRST_MESSAGE.as_bytes()).into()));assert!(fixture_staged_tree(&repo,&tree));
        let archive=root.path().join("backup.bin");let receipt=root.path().join("receipt.bin");let db=root.path().join("ledger.sqlite");drop(Ledger::create_private(&db).unwrap());
        Self{_root:root,repo,archive,receipt,db,format,stamp,other,attempts:Cell::new(0)}
    }
    fn image(&self)->fc::Image{first_image(&self.repo,self.format)}
    fn prepared(&self)->fc::Prepared{
        let image=self.image();let review=fc::Review::prepare(&image,FIRST_MESSAGE,self.stamp.clone()).unwrap();
        let manifest=review.manifest(&image).unwrap();let (_,objects)=capture_catalog(&self.repo,self.format);
        if !self.archive.exists(){
            let mut file=fs::OpenOptions::new().read(true).write(true).create_new(true).open(&self.archive).unwrap();
            write_archive(&mut file,&manifest,|r|Ok(Cursor::new(objects.get(&r.digest).unwrap().clone())),||false).unwrap();
            file.sync_all().unwrap();drop(file);
        }
        let mut archive=Archive::open(fs::File::open(&self.archive).unwrap(),||false).unwrap();
        assert_eq!(archive.manifest(),&manifest);
        let digest=archive.initial_report().manifest_digest;
        let verified=restore_unborn(&mut archive,digest,|f,_,head|Ok(Destination::new(f,head,false,
            Rc::new(Cell::new(0)),Rc::new(Cell::new(0)))),||false).unwrap();
        review.verify(&image,&verified,&mut archive,||false).unwrap()
    }
    fn confirm(&self,prepared:fc::Prepared,ledger:&mut Ledger)->(fc::Receipt,fc::Active){
        let receipt=prepared.receipt().clone();let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&self.receipt).unwrap();
        file.write_all(&receipt.encode()).unwrap();file.sync_all().unwrap();drop(file);
        let (_,pending)=prepared.confirm(ledger,&fs::read(&self.receipt).unwrap()).unwrap();
        (receipt,pending.unwrap().claim(ledger).unwrap())
    }
    fn assert_worktree(&self){
        assert_eq!(fs::read(self.repo.join("file.txt")).unwrap(),b"dirty fixture\n");
        assert_eq!(fs::read(self.repo.join("loose.txt")).unwrap(),b"untracked fixture\n");
    }
}
#[derive(Clone,Copy)]enum Mode{Normal,Lost,ConcurrentWinner,ConcurrentSymbolic,UnknownWithoutCas}
struct FirstLock<'a>{scene:&'a FirstScene,mode:Mode,file:Option<fs::File>,identity:Key,prepared:bool}
impl<'a> FirstLock<'a>{
    fn acquire(scene:&'a FirstScene,mode:Mode)->Result<Self>{
        let path=scene.repo.join(".git/index.lock");
        let file=fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{Error::Busy}else{Error::Unverified})?;
        let identity=key(&path,b"fixture index lock");Ok(Self{scene,mode,file:Some(file),identity,prepared:false})
    }
}
impl Drop for FirstLock<'_>{
    fn drop(&mut self){
        drop(self.file.take());let path=self.scene.repo.join(".git/index.lock");
        if path.is_file()&&key(&path,b"fixture index lock")==self.identity{fs::remove_file(path).unwrap();}
    }
}
impl fc::LockedFirstCommit for FirstLock<'_>{
    fn observe(&self)->Result<fc::Image>{Ok(self.scene.image())}
    fn verify_backup(&self,receipt:&fc::Receipt)->Result<fc::CheckedBackup>{
        receipt.recheck_backup(fs::File::open(&self.scene.archive).map_err(|_|Error::Unverified)?,||false)
    }
    fn prepare(&mut self,candidate:&fc::CommitStamp)->Result<()>{
        // No write-tree on the source under lock. Read the existing actual
        // fixture candidate/tree and compare all index entries literally.
        let oid=std::str::from_utf8(&candidate.oid).unwrap();let tree=std::str::from_utf8(&candidate.tree_oid).unwrap();
        if &first_stamp(&self.scene.repo,oid)!=candidate||!fixture_staged_tree(&self.scene.repo,tree){return Err(Error::Unverified);}
        self.prepared=true;Ok(())
    }
    fn publish(self)->Publication{
        assert!(self.prepared);let scene=self.scene;scene.attempts.set(scene.attempts.get()+1);
        if matches!(self.mode,Mode::UnknownWithoutCas){return Publication::Unknown;}
        let target=std::str::from_utf8(&scene.stamp.oid).unwrap();let zero="0".repeat(target.len());
        if matches!(self.mode,Mode::ConcurrentWinner){git(&scene.repo,&["update-ref","--no-deref","refs/heads/main",&scene.other,&zero]);}
        if matches!(self.mode,Mode::ConcurrentSymbolic){git(&scene.repo,&["symbolic-ref","refs/heads/main","refs/heads/other"]);}
        let result=run(&scene.repo,&["update-ref","--no-deref","refs/heads/main",target,&zero],None);
        if !result.status.success(){assert!(matches!(self.mode,Mode::ConcurrentWinner|Mode::ConcurrentSymbolic));return Publication::Rejected;}
        if matches!(self.mode,Mode::Lost){Publication::Unknown}else{Publication::Published}
    }
}
struct Stopped<'a>(&'a FirstScene);
impl fc::RecoveryGuard for Stopped<'_>{
    fn verify_backup(&self,receipt:&fc::Receipt)->Result<fc::CheckedBackup>{
        receipt.recheck_backup(fs::File::open(&self.0.archive).map_err(|_|Error::Unverified)?,||false)
    }
    fn observe_after_stop(&self,_task:Task)->Result<fc::Image>{
        assert!(!self.0.repo.join(".git/index.lock").exists());Ok(self.0.image())
    }
}

#[test]
fn first_commit_coordinator_requires_independent_backup_and_reconciles_lost_receipt(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        let scene=FirstScene::new(format);let before=scene.image();let snapshot_before=snapshot(&scene.repo);
        let mut invalid=scene.stamp.clone();invalid.parents=1;
        assert!(matches!(fc::Review::prepare(&before,FIRST_MESSAGE,invalid),Err(Error::Unverified)));
        assert!(matches!(fc::Review::prepare(&before,"wrong message",scene.stamp.clone()),Err(Error::Unverified)));
        let prepared=scene.prepared();assert_eq!(snapshot(&scene.repo),snapshot_before);
        let mut ledger=Ledger::open_private(&scene.db).unwrap();let (receipt,active)=scene.confirm(prepared,&mut ledger);
        let duplicate=scene.prepared();
        let (existing,no_ticket)=duplicate.confirm(&mut ledger,&fs::read(&scene.receipt).unwrap()).unwrap();
        assert_eq!(existing.id,active.task_id());assert!(no_ticket.is_none());
        let task=active.execute(&mut ledger,||FirstLock::acquire(&scene,Mode::Lost),||panic!("lost receipt must not claim readback")).unwrap();
        assert_eq!(task.state,State::Unknown);assert_eq!(scene.attempts.get(),1);drop(ledger);
        let mut ledger=Ledger::open_private(&scene.db).unwrap();let entry=ledger.unresolved(before.repository,0,10).unwrap().pop().unwrap();
        assert_eq!(entry.task,task);let stored=fs::read(&scene.receipt).unwrap();
        let loaded=fc::Receipt::load_unresolved(&ledger,&entry,&stored).unwrap();assert_eq!(loaded.plan_key(),receipt.plan_key());
        let mut wrong=stored.clone();*wrong.last_mut().unwrap()^=1;assert!(fc::Receipt::load_unresolved(&ledger,&entry,&wrong).is_err());
        let current=scene.image();assert_eq!(current.catalog.head_oid,scene.stamp.oid);assert_eq!(current.catalog.index,before.catalog.index);
        assert_eq!(current.catalog.worktree,before.catalog.worktree);assert_eq!(current.index_image,before.index_image);scene.assert_worktree();
        let done=loaded.reconcile(&mut ledger,task.id,&Stopped(&scene)).unwrap();assert_eq!(done.state,State::Completed);
        assert!(ledger.unresolved(before.repository,0,10).unwrap().is_empty());assert_eq!(scene.attempts.get(),1);
        assert!(loaded.reconcile(&mut ledger,task.id,&Stopped(&scene)).is_err());
    }
}
#[test]
fn first_commit_coordinator_preflight_refuses_stale_corrupt_cancel_and_foreign_lock(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        for case in ["stale","corrupt","cancel","lock"]{
            let scene=FirstScene::new(format);let before=scene.image();let prepared=scene.prepared();let mut ledger=Ledger::open_private(&scene.db).unwrap();
            let (_,active)=scene.confirm(prepared,&mut ledger);let id=active.task_id();
            match case{
                "stale"=>fs::write(scene.repo.join("loose.txt"),b"external edit\n").unwrap(),
                "corrupt"=>{let mut bytes=fs::read(&scene.archive).unwrap();*bytes.last_mut().unwrap()^=1;fs::write(&scene.archive,bytes).unwrap();},
                "cancel"=>{ledger.request_cancel(id).unwrap();},
                "lock"=>fs::write(scene.repo.join(".git/index.lock"),b"foreign lock").unwrap(),_=>unreachable!()
            }
            assert!(active.execute(&mut ledger,||FirstLock::acquire(&scene,Mode::Normal),||panic!("must not publish")).is_err());
            assert!(scene.image().catalog.head_oid.is_empty());assert_eq!(scene.image().catalog.index,before.catalog.index);assert_eq!(scene.attempts.get(),0);
            assert_eq!(ledger.get(id).unwrap().state,if case=="cancel"{State::Canceled}else{State::Failed});
            if case=="lock"{assert_eq!(fs::read(scene.repo.join(".git/index.lock")).unwrap(),b"foreign lock");}
            else{assert!(!scene.repo.join(".git/index.lock").exists());}
        }
    }
}
#[test]
fn first_commit_coordinator_exact_publication_and_concurrent_winner(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        for mode in [Mode::Normal,Mode::ConcurrentWinner,Mode::ConcurrentSymbolic]{
            let scene=FirstScene::new(format);let before=scene.image();let prepared=scene.prepared();let mut ledger=Ledger::open_private(&scene.db).unwrap();
            let (_,active)=scene.confirm(prepared,&mut ledger);
            let result=active.execute(&mut ledger,||FirstLock::acquire(&scene,mode),||Ok(scene.image())).unwrap();
            let expected=match mode{Mode::Normal=>{assert_eq!(result.state,State::Completed);scene.stamp.oid.clone()},
                Mode::ConcurrentWinner=>{assert_eq!(result.state,State::Failed);scene.other.as_bytes().to_vec()},
                Mode::ConcurrentSymbolic=>{assert_eq!(result.state,State::Failed);assert_eq!(text_line(git(&scene.repo,&["symbolic-ref","refs/heads/main"])),"refs/heads/other");vec![]},
                Mode::Lost|Mode::UnknownWithoutCas=>unreachable!()};
            let after=scene.image();assert_eq!(after.catalog.head_oid,expected);assert_eq!(after.catalog.index,before.catalog.index);
            assert_eq!(after.catalog.worktree,before.catalog.worktree);assert_eq!(scene.attempts.get(),1);assert!(!scene.repo.join(".git/index.lock").exists());
        }
    }
}

#[test]
fn first_commit_coordinator_unknown_and_partial_are_not_verified_success(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        for mode in [Mode::UnknownWithoutCas,Mode::Lost]{
            let scene=FirstScene::new(format);let prepared=scene.prepared();let mut ledger=Ledger::open_private(&scene.db).unwrap();
            let (receipt,active)=scene.confirm(prepared,&mut ledger);
            let unknown=active.execute(&mut ledger,||FirstLock::acquire(&scene,mode),||panic!("unknown must not claim readback")).unwrap();
            assert_eq!(unknown.state,State::Unknown);
            if matches!(mode,Mode::Lost){fs::write(scene.repo.join("loose.txt"),b"external change after publish\n").unwrap();}
            let restored=receipt.reconcile(&mut ledger,unknown.id,&Stopped(&scene)).unwrap();
            assert_eq!(restored.state,if matches!(mode,Mode::Lost){State::Partial}else{State::Unknown});
            assert_eq!(receipt.reconcile(&mut ledger,unknown.id,&Stopped(&scene)).unwrap(),restored);assert_eq!(scene.attempts.get(),1);
            assert_eq!(ledger.unresolved(scene.image().repository,0,10).unwrap().len(),1);
        }
    }
}

// The Unix-only persistent record foundation remains disconnected from the
// app. This fixture supplies a trusted disposable parent and actual restored
// archive, persists both before the ledger issues a one-shot claim, and then
// rechecks the persisted archive while holding the fixture index lock.
#[cfg(unix)]
#[test]
fn first_commit_coordinator_uses_private_published_receipt_and_backup_records(){
    use gitdock_core::task_store::{Store,Kind,RecordSpec};
    use std::io::Read;
    struct StoredLock<'a>{inner:FirstLock<'a>,store:&'a Store,backup:RecordSpec}
    impl fc::LockedFirstCommit for StoredLock<'_>{
        fn observe(&self)->Result<fc::Image>{fc::LockedFirstCommit::observe(&self.inner)}
        fn verify_backup(&self,receipt:&fc::Receipt)->Result<fc::CheckedBackup>{
            receipt.recheck_backup(self.store.read(self.backup,||false).map_err(|_|Error::Unverified)?,||false)
        }
        fn prepare(&mut self,candidate:&fc::CommitStamp)->Result<()>{fc::LockedFirstCommit::prepare(&mut self.inner,candidate)}
        fn publish(self)->Publication{fc::LockedFirstCommit::publish(self.inner)}
    }
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        let scene=FirstScene::new(format);let prepared=scene.prepared();let before=scene.image();
        let receipt=prepared.receipt().clone();let receipt_bytes=receipt.encode();let backup_bytes=fs::read(&scene.archive).unwrap();
        let store=Store::create(scene._root.path(),&[&scene.repo]).unwrap();let registration=store.registration();
        let spec=|kind,bytes:&[u8]|RecordSpec{kind,id:receipt.plan_key(),len:bytes.len() as u64,digest:Key(Sha256::digest(bytes).into())};
        let receipt_spec=spec(Kind::Receipt,&receipt_bytes);let backup_spec=spec(Kind::Backup,&backup_bytes);
        store.publish(backup_spec,backup_bytes.as_slice(),||false).unwrap();store.publish(receipt_spec,receipt_bytes.as_slice(),||false).unwrap();
        receipt.recheck_backup(store.read(backup_spec,||false).unwrap(),||false).unwrap();
        // Remove only the now-redundant disposable fixture archive; the
        // independently restored and durable store copy remains verified.
        fs::remove_file(&scene.archive).unwrap();
        let mut persisted=Vec::new();store.read(receipt_spec,||false).unwrap().read_to_end(&mut persisted).unwrap();
        let mut ledger=Ledger::open_private(&scene.db).unwrap();let (_,pending)=prepared.confirm(&mut ledger,&persisted).unwrap();
        let active=pending.unwrap().claim(&mut ledger).unwrap();
        let task=active.execute(&mut ledger,||Ok(StoredLock{inner:FirstLock::acquire(&scene,Mode::Normal)?,store:&store,backup:backup_spec}),||Ok(scene.image())).unwrap();
        assert_eq!(task.state,State::Completed);assert_eq!(scene.attempts.get(),1);
        let after=scene.image();assert_eq!(after.catalog.index,before.catalog.index);assert_eq!(after.catalog.worktree,before.catalog.worktree);
        scene.assert_worktree();drop(ledger);drop(store);
        let reopened=Store::open(scene._root.path(),&[&scene.repo],registration).unwrap();
        receipt.recheck_backup(reopened.read(backup_spec,||false).unwrap(),||false).unwrap();
        let mut actual=Vec::new();reopened.read(receipt_spec,||false).unwrap().read_to_end(&mut actual).unwrap();assert_eq!(actual,receipt_bytes);
    }
}

// Actual branch CAS in a disposable born fixture, not an application adapter.
use gitdock_core::branch_create as bc;
fn born_scene(format:ObjectFormat)->FirstScene{
    let scene=FirstScene::new(format);let oid=std::str::from_utf8(&scene.stamp.oid).unwrap();let zero="0".repeat(oid.len());
    git(&scene.repo,&["update-ref","--no-deref","refs/heads/main",oid,&zero]);scene
}
fn branch_target(scene:&FirstScene)->fc::CommitStamp{first_stamp(&scene.repo,&scene.other)}
fn branch_observation(scene:&FirstScene)->bc::Observation{bc::Observation{image:scene.image(),target:branch_target(scene)}}
fn branch_confirm(scene:&FirstScene,review:bc::Review,ledger:&mut Ledger)->(bc::Receipt,bc::Active){
    let receipt=review.receipt().clone();let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&scene.receipt).unwrap();
    file.write_all(&receipt.encode()).unwrap();file.sync_all().unwrap();drop(file);
    let (_,pending)=review.confirm(ledger,&fs::read(&scene.receipt).unwrap()).unwrap();(receipt,pending.unwrap().claim(ledger).unwrap())
}
fn fixture_branch_lease(scene:&FirstScene)->Result<fs::File>{
    let file=fs::OpenOptions::new().create(true).read(true).write(true).truncate(false).open(scene._root.path().join("branch-fixture.lock")).map_err(|_|Error::Unverified)?;
    fs2::FileExt::try_lock_exclusive(&file).map_err(|_|Error::Busy)?;Ok(file)
}
struct BranchLock<'a>{scene:&'a FirstScene,mode:Mode,lease:fs::File,plan:Option<(String,fc::CommitStamp)>}
impl<'a> BranchLock<'a>{
    fn acquire(scene:&'a FirstScene,mode:Mode)->Result<Self>{Ok(Self{scene,mode,lease:fixture_branch_lease(scene)?,plan:None})}
}
impl Drop for BranchLock<'_>{fn drop(&mut self){let _=fs2::FileExt::unlock(&self.lease);}}
impl bc::LockedBranch for BranchLock<'_>{
    fn observe(&self)->Result<fc::Image>{Ok(self.scene.image())}
    fn verify_receipt(&self,receipt:&bc::Receipt)->Result<()>{receipt.check_stored(&fs::read(&self.scene.receipt).map_err(|_|Error::Unverified)?)}
    fn verify_target(&self,target:&fc::CommitStamp)->Result<fc::CommitStamp>{Ok(first_stamp(&self.scene.repo,std::str::from_utf8(&target.oid).unwrap()))}
    fn prepare(&mut self,name:&str,target:&fc::CommitStamp)->Result<()>{
        let code=run(&self.scene.repo,&["check-ref-format",name],None);if !code.status.success(){return Err(Error::Invalid);}
        let exists=run(&self.scene.repo,&["show-ref","--exists",name],None);if exists.status.code()!=Some(2){return Err(Error::Stale);}
        self.plan=Some((name.into(),target.clone()));Ok(())
    }
    fn publish(self)->Publication{
        let (name,target)=self.plan.as_ref().unwrap();let scene=self.scene;let target=std::str::from_utf8(&target.oid).unwrap();let zero="0".repeat(target.len());
        scene.attempts.set(scene.attempts.get()+1);
        if matches!(self.mode,Mode::UnknownWithoutCas){return Publication::Unknown;}
        if matches!(self.mode,Mode::ConcurrentWinner){
            git(&scene.repo,&["update-ref","--no-deref",name,std::str::from_utf8(&scene.stamp.oid).unwrap(),&zero]);
        }
        if matches!(self.mode,Mode::ConcurrentSymbolic){git(&scene.repo,&["symbolic-ref",name,"refs/heads/dangling"]);}
        let published=run(&scene.repo,&["update-ref","--no-deref",name,target,&zero],None);
        if !published.status.success(){assert!(matches!(self.mode,Mode::ConcurrentWinner|Mode::ConcurrentSymbolic));return Publication::Rejected;}
        if matches!(self.mode,Mode::Lost){Publication::Unknown}else{Publication::Published}
    }
}
struct BranchRecovery<'a>{scene:&'a FirstScene,lease:fs::File}
impl<'a> BranchRecovery<'a>{fn acquire(scene:&'a FirstScene)->Result<Self>{Ok(Self{scene,lease:fixture_branch_lease(scene)?})}}
impl Drop for BranchRecovery<'_>{fn drop(&mut self){let _=fs2::FileExt::unlock(&self.lease);}}
impl bc::RecoveryGuard for BranchRecovery<'_>{
    fn verify_receipt(&self,receipt:&bc::Receipt)->Result<()>{receipt.check_stored(&fs::read(&self.scene.receipt).map_err(|_|Error::Unverified)?)}
    fn observe_after_stop(&self,_task:Task)->Result<bc::Observation>{Ok(branch_observation(self.scene))}
}

#[test]
fn branch_create_coordinator_recovery_ref_keeps_head_index_and_worktree_unchanged(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        let scene=born_scene(format);
        git(&scene.repo,&["branch","feature/sub","HEAD"]);git(&scene.repo,&["pack-refs","--all"]);
        let before=scene.image();let target=branch_target(&scene);
        for name in ["main","MAIN","main/child","feature","feature/SUB"]{
            assert!(matches!(bc::Review::prepare(&before,name,target.clone()),Err(Error::Stale)));
        }
        for name in ["HEAD","-option","refs/heads/full","a..b",".hidden","a.lock","feature/CON.txt","中文"]{
            assert!(bc::Review::prepare(&before,name,target.clone()).is_err());
        }
        let objects=snapshot(&scene.repo.join(".git/objects"));let original_index=fs::read(scene.repo.join(".git/index")).unwrap();
        let review=bc::Review::prepare(&before,"feature/recover",target.clone()).unwrap();let mut ledger=Ledger::open_private(&scene.db).unwrap();
        let (receipt,active)=branch_confirm(&scene,review,&mut ledger);
        assert_eq!(bc::Receipt::decode(&receipt.encode()).unwrap().plan_key(),receipt.plan_key());
        let result=active.execute(&mut ledger,||BranchLock::acquire(&scene,Mode::Normal),||Ok(branch_observation(&scene))).unwrap();
        assert_eq!(result.state,State::Completed);let after=scene.image();
        assert_eq!(after.catalog.head_ref,before.catalog.head_ref);assert_eq!(after.catalog.head_oid,before.catalog.head_oid);
        assert_eq!(after.catalog.index,before.catalog.index);assert_eq!(after.catalog.worktree,before.catalog.worktree);
        assert_eq!(after.catalog.refs.len(),before.catalog.refs.len()+1);
        assert!(after.catalog.refs.iter().any(|r|r.name==b"refs/heads/feature/recover"&&r.oid==target.oid));
        assert_eq!(snapshot(&scene.repo.join(".git/objects")),objects);assert_eq!(fs::read(scene.repo.join(".git/index")).unwrap(),original_index);
        assert_eq!(scene.attempts.get(),1);scene.assert_worktree();

        let scene=born_scene(format);git(&scene.repo,&["switch","--detach","HEAD"]);let before=scene.image();
        assert!(before.catalog.head_ref.is_empty());let target=branch_target(&scene);
        let review=bc::Review::prepare(&before,"recovery/from-detached",target.clone()).unwrap();let mut ledger=Ledger::open_private(&scene.db).unwrap();
        let (_,active)=branch_confirm(&scene,review,&mut ledger);
        let result=active.execute(&mut ledger,||BranchLock::acquire(&scene,Mode::Normal),||Ok(branch_observation(&scene))).unwrap();
        assert_eq!(result.state,State::Completed);let after=scene.image();assert!(after.catalog.head_ref.is_empty());
        assert_eq!(after.catalog.head_oid,before.catalog.head_oid);assert_eq!(after.catalog.index,before.catalog.index);assert_eq!(after.catalog.worktree,before.catalog.worktree);
        scene.assert_worktree();
    }
}

#[test]
fn branch_create_coordinator_no_replay_and_concurrent_ref_cas(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        for mode in [Mode::Lost,Mode::UnknownWithoutCas,Mode::ConcurrentWinner,Mode::ConcurrentSymbolic]{
            let scene=born_scene(format);let before=scene.image();let target=branch_target(&scene);let name="recovery/fixture";
            let review=bc::Review::prepare(&before,name,target.clone()).unwrap();let duplicate=bc::Review::prepare(&before,name,target.clone()).unwrap();
            let mut ledger=Ledger::open_private(&scene.db).unwrap();let (receipt,active)=branch_confirm(&scene,review,&mut ledger);
            let (same,no_permit)=duplicate.confirm(&mut ledger,&receipt.encode()).unwrap();assert_eq!(same.id,active.task_id());assert!(no_permit.is_none());
            let result=active.execute(&mut ledger,||BranchLock::acquire(&scene,mode),||panic!("unknown/rejected cannot claim readback")).unwrap();
            let reference="refs/heads/recovery/fixture";
            match mode{
                Mode::Lost|Mode::UnknownWithoutCas=>{
                    assert_eq!(result.state,State::Unknown);drop(ledger);
                    let mut ledger=Ledger::open_private(&scene.db).unwrap();let entry=ledger.unresolved(before.repository,0,10).unwrap().pop().unwrap();
                    let loaded=bc::Receipt::load_unresolved(&ledger,&entry,&fs::read(&scene.receipt).unwrap()).unwrap();
                    let guard=BranchRecovery::acquire(&scene).unwrap();let verified=loaded.reconcile(&mut ledger,result.id,&guard).unwrap();
                    if matches!(mode,Mode::Lost){
                        assert_eq!(verified.state,State::Completed);assert_eq!(text_line(git(&scene.repo,&["show-ref","--hash","--verify",reference])).as_bytes(),target.oid);
                    }else{assert_eq!(verified.state,State::Unknown);assert_eq!(run(&scene.repo,&["show-ref","--exists",reference],None).status.code(),Some(2));}
                    assert_eq!(scene.attempts.get(),1);
                },
                Mode::ConcurrentWinner=>{
                    assert_eq!(result.state,State::Failed);assert_eq!(text_line(git(&scene.repo,&["show-ref","--hash","--verify",reference])).as_bytes(),scene.stamp.oid);
                },
                Mode::ConcurrentSymbolic=>{
                    assert_eq!(result.state,State::Failed);assert_eq!(text_line(git(&scene.repo,&["symbolic-ref",reference])),"refs/heads/dangling");
                },Mode::Normal=>unreachable!()
            }
            assert_eq!(scene.attempts.get(),1);assert_eq!(scene.image().catalog.index,before.catalog.index);scene.assert_worktree();
        }
    }
}
#[test]
fn branch_create_coordinator_blocks_stale_receipt_target_and_cancellation(){
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        for case in ["stale","receipt","target","cancel"]{
            let scene=born_scene(format);let before=scene.image();let mut target=branch_target(&scene);
            if case=="target"{target.payload_digest=Key([99;32]);}
            let review=bc::Review::prepare(&before,"recovery/blocked",target).unwrap();let mut ledger=Ledger::open_private(&scene.db).unwrap();
            let (_,active)=branch_confirm(&scene,review,&mut ledger);let id=active.task_id();
            match case{
                "stale"=>fs::write(scene.repo.join("loose.txt"),b"external edit").unwrap(),
                "receipt"=>{let mut bytes=fs::read(&scene.receipt).unwrap();*bytes.last_mut().unwrap()^=1;fs::write(&scene.receipt,bytes).unwrap();},
                "cancel"=>{ledger.request_cancel(id).unwrap();},"target"=>{},_=>unreachable!()
            }
            assert!(active.execute(&mut ledger,||BranchLock::acquire(&scene,Mode::Normal),||panic!("must not write")).is_err());
            assert_eq!(ledger.get(id).unwrap().state,if case=="cancel"{State::Canceled}else{State::Failed});
            assert_eq!(scene.attempts.get(),0);assert_eq!(scene.image().catalog.refs,before.catalog.refs);assert_eq!(scene.image().catalog.head_oid,before.catalog.head_oid);
            assert_eq!(scene.image().catalog.index,before.catalog.index);
        }
    }
}

#[test]
fn branch_create_recovery_never_accepts_unverified_target_or_diverged_source_as_success(){
    struct WrongTarget<'a>(BranchRecovery<'a>);
    impl bc::RecoveryGuard for WrongTarget<'_>{
        fn verify_receipt(&self,receipt:&bc::Receipt)->Result<()>{bc::RecoveryGuard::verify_receipt(&self.0,receipt)}
        fn observe_after_stop(&self,task:Task)->Result<bc::Observation>{
            let mut result=bc::RecoveryGuard::observe_after_stop(&self.0,task)?;result.target.payload_digest=Key([77;32]);Ok(result)
        }
    }
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        let scene=born_scene(format);let review=bc::Review::prepare(&scene.image(),"recovery/partial",branch_target(&scene)).unwrap();
        let mut ledger=Ledger::open_private(&scene.db).unwrap();let (receipt,active)=branch_confirm(&scene,review,&mut ledger);
        let task=active.execute(&mut ledger,||BranchLock::acquire(&scene,Mode::Lost),||panic!("unknown receipt")).unwrap();assert_eq!(task.state,State::Unknown);
        let wrong=WrongTarget(BranchRecovery::acquire(&scene).unwrap());
        assert!(matches!(receipt.reconcile(&mut ledger,task.id,&wrong),Err(Error::Unverified)));assert_eq!(ledger.get(task.id).unwrap(),task);
        drop(wrong);
        fs::write(scene.repo.join("loose.txt"),b"external divergence after creation").unwrap();
        let guard=BranchRecovery::acquire(&scene).unwrap();let partial=receipt.reconcile(&mut ledger,task.id,&guard).unwrap();
        assert_eq!(partial.state,State::Partial);assert_eq!(receipt.reconcile(&mut ledger,task.id,&guard).unwrap(),partial);
        assert_eq!(scene.attempts.get(),1);assert_eq!(ledger.unresolved(scene.image().repository,0,10).unwrap().len(),1);
    }
}

// Durable GD-214 evidence for the independent unborn profile, retaining the
// disposable destination after read-back for a separate fresh observation.
#[cfg(unix)]
#[test]
fn unborn_restoration_receipt_rechecks_real_destination_after_restart(){
    use gitdock_core::{restore_receipt::{Receipt,Observation},task_store::{Store,Kind,RecordSpec}};
    struct Persistent<'a>{repo:&'a Path,format:ObjectFormat,identity:(Key,Key)}
    impl UnbornRestoreTarget for Persistent<'_>{
        fn identity(&self)->Result<(Key,Key)>{
            if identity(self.repo)!=self.identity{return Err(Error::Stale);}Ok(self.identity)
        }
        fn add_index(&mut self,e:&IndexEntry,data:&[u8])->Result<()>{
            if e.path_key!=b"tracked"||e.mode!=0o100644{return Err(Error::Unsupported);}
            let result=run(self.repo,&["hash-object","-w","--stdin"],Some(data));assert!(result.status.success());
            let oid=text_line(result.stdout);assert_eq!(oid.as_bytes(),e.oid);
            git(self.repo,&["update-index","--add","--cacheinfo",&format!("100644,{oid},tracked")]);Ok(())
        }
        fn create_worktree(&mut self,e:&WorktreeEntry,data:Option<&[u8]>)->Result<()>{
            if e.kind()!=EntryKind::Regular||!matches!(e.path_key.as_slice(),b"tracked"|b"loose"){return Err(Error::Unsupported);}
            let path=self.repo.join(std::str::from_utf8(&e.path_key).unwrap());
            let mut file=fs::OpenOptions::new().create_new(true).write(true).open(&path).unwrap();file.write_all(data.unwrap()).unwrap();
            use std::os::unix::fs::PermissionsExt;fs::set_permissions(path,fs::Permissions::from_mode(e.mode)).unwrap();Ok(())
        }
        fn read_back(self)->Result<UnbornImage>{
            let (repository,tree)=self.identity()?;
            git(self.repo,&["fsck","--full","--strict"]);
            Ok(UnbornImage{repository,tree,catalog:capture_catalog(self.repo,self.format).0})
        }
    }
    for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
        let root=tempfile::tempdir().unwrap();let source=root.path().join("source");let target=root.path().join("restore");let vault=root.path().join("vault");
        for dir in [&source,&target,&vault]{fs::create_dir(dir).unwrap();}
        use std::os::unix::fs::PermissionsExt;fs::set_permissions(&vault,fs::Permissions::from_mode(0o700)).unwrap();
        init(&source,format,b"refs/heads/main");fs::write(source.join("tracked"),b"staged").unwrap();git(&source,&["add","--","tracked"]);
        fs::write(source.join("tracked"),b"live").unwrap();fs::write(source.join("loose"),b"untracked").unwrap();
        let original=snapshot(&source);let (bytes,digest,manifest)=archive_for(&source,format);
        let store=Store::create(&vault,&[&source,&target]).unwrap();
        let backup=RecordSpec{kind:Kind::Backup,id:Key(manifest.plan_key.as_slice().try_into().unwrap()),len:bytes.len() as u64,digest:Key(Sha256::digest(&bytes).into())};
        store.publish(backup,Cursor::new(bytes),||false).unwrap();
        let mut archive=Archive::open(store.read(backup,||false).unwrap(),||false).unwrap();
        let restored=restore_unborn(&mut archive,digest,|f,_,head|{
            init(&target,f,head);Ok(Persistent{repo:&target,format:f,identity:identity(&target)})
        },||false).unwrap();
        let observe=||{
            let (repository,tree)=identity(&target);
            let mut h=Sha256::new();h.update(repository.0);h.update(tree.0);h.update(key(&target.join(".git/objects"),b"object seal").0);
            Observation{repository,tree,directory_seal:Key(h.finalize().into()),catalog:capture_catalog(&target,format).0}
        };
        let receipt=Receipt::from_unborn(&mut archive,&restored,&observe(),||false).unwrap();let spec=receipt.persist(&store,||false).unwrap();
        let registration=store.registration();drop(store);drop(archive);drop(receipt);drop(restored);
        let store=Store::open(&vault,&[&source,&target],registration).unwrap();
        let receipt=Receipt::reopen(&store,spec,||false).unwrap();let mut archive=Archive::open(store.read(backup,||false).unwrap(),||false).unwrap();
        assert!(receipt.compare(&mut archive,&observe(),||false).unwrap().exact());
        fs::write(target.join("loose"),b"edited later").unwrap();
        let divergence=receipt.compare(&mut archive,&observe(),||false).unwrap();
        assert!(divergence.head_matches&&divergence.refs_match&&divergence.index_matches&&!divergence.worktree_matches&&!divergence.exact());
        assert_eq!(snapshot(&source),original);
    }
}

// Actual first-worktree selected line staging and partial unstage. All target
// index and object writes below are confined to this owned temporary fixture;
// the product still has no installed write dispatch.
#[cfg(unix)]
mod unborn_stage{
    use super::*;
    use gitdock_core::{selection::{self,Binding,Blob,EditId,Intent,Plan,Side,Snapshot},
        task_store::{Store,RecordSpec,Kind},unborn_index as ui};
    const SEVEN:&[u8]=b"one\ntwo\nsecret=synthetic-fixture\nfour\nfive\nsix\nseven\n";
    const FIVE:&[u8]=b"one\ntwo\nsecret=synthetic-fixture\nfour\nfive\n";
    const FOUR:&[u8]=b"one\ntwo\nfour\nfive\n";
    fn hash(b:&[u8])->Key{Key(Sha256::digest(b).into())}
    fn image(repo:&Path,format:ObjectFormat)->fc::Image{
        let (repository,tree)=identity(repo);let (catalog,_)=capture_catalog(repo,format);
        let index=match fs::read(repo.join(".git/index")){Ok(b)=>hash(&b),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>hash(b"fixture absent index image"),Err(e)=>panic!("{e}")};
        fc::Image{repository,tree,safeguards:hash(&fs::read(repo.join(".git/config")).unwrap()),index_image:index,catalog,commit:None}
    }
    struct Built{oid:String,index:Vec<u8>,result:Blob}
    fn build(repo:&Path,format:ObjectFormat,plan:&Plan)->Built{
        let scratch=tempfile::tempdir().unwrap();let d=scratch.path();init(d,format,b"refs/heads/main");
        // Private scratch gets exactly the prior physical index bytes, when
        // present, and every referenced blob copied by native Git.
        let (cat,objects)=capture_catalog(repo,format);
        if let Ok(index)=fs::read(repo.join(".git/index")){fs::write(d.join(".git/index"),index).unwrap();}
        for entry in &cat.index{
            let bytes=objects.get(&entry.blob.as_ref().unwrap().digest).unwrap();
            let o=run(d,&["hash-object","-w","--stdin"],Some(bytes));assert!(o.status.success());assert_eq!(text_line(o.stdout).as_bytes(),entry.oid);
        }
        let oid=match &plan.result{
            Blob::Regular{mode,bytes}=>{
                let o=run(d,&["hash-object","-w","--stdin"],Some(bytes));assert!(o.status.success());let oid=text_line(o.stdout);
                git(d,&["update-index","--add","--cacheinfo",&format!("{mode:o},{oid},tracked")]);oid
            },
            Blob::Missing=>{git(d,&["update-index","--force-remove","--","tracked"]);String::new()},
        };
        let index=fs::read(d.join(".git/index")).unwrap();
        Built{oid,index,result:plan.result.clone()}
    }
    fn spec(kind:Kind,id:Key,bytes:&[u8])->RecordSpec{RecordSpec{kind,id,len:bytes.len() as u64,digest:hash(bytes)}}
    struct Guard<'a>{repo:&'a Path,format:ObjectFormat,store:&'a Store,backup:RecordSpec}
    impl ui::RecoveryGuard for Guard<'_>{
        fn verify_backup(&self,r:&ui::Receipt)->Result<ui::CheckedBackup>{r.recheck_backup(self.store.read(self.backup,||false).map_err(|_|Error::Unverified)?,||false)}
        fn observe_after_stop(&self,_:Task)->Result<fc::Image>{assert!(!self.repo.join(".git/index.lock").exists());Ok(image(self.repo,self.format))}
    }
    struct Lock<'a>{guard:Guard<'a>,built:&'a Built,file:Option<fs::File>,seal:Key,loss:bool,attempts:&'a Cell<u32>}
    impl<'a> Lock<'a>{
        fn acquire(guard:Guard<'a>,built:&'a Built,loss:bool,attempts:&'a Cell<u32>)->Result<Self>{
            let p=guard.repo.join(".git/index.lock");
            let file=fs::OpenOptions::new().create_new(true).write(true).open(&p).map_err(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{Error::Busy}else{Error::Unverified})?;
            let seal=key(&p,b"owned fixture lock");Ok(Self{guard,built,file:Some(file),seal,loss,attempts})
        }
    }
    impl Drop for Lock<'_>{fn drop(&mut self){
        drop(self.file.take());let p=self.guard.repo.join(".git/index.lock");
        if p.is_file()&&key(&p,b"owned fixture lock")==self.seal{fs::remove_file(p).unwrap();}
    }}
    impl ui::Locked for Lock<'_>{
        fn observe(&self)->Result<fc::Image>{Ok(image(self.guard.repo,self.guard.format))}
        fn verify_backup(&self,r:&ui::Receipt)->Result<ui::CheckedBackup>{ui::RecoveryGuard::verify_backup(&self.guard,r)}
        fn prepare(&mut self,p:&Plan,c:&ui::Candidate)->Result<()>{
            if p.result!=self.built.result||c.oid!=self.built.oid.as_bytes()||c.index_image!=hash(&self.built.index){return Err(Error::Unverified);}
            let file=self.file.as_mut().unwrap();file.write_all(&self.built.index).unwrap();file.sync_all().unwrap();
            if key(&self.guard.repo.join(".git/index.lock"),b"owned fixture lock")!=self.seal{return Err(Error::Stale);}Ok(())
        }
        fn publish(mut self)->Publication{
            let repo=self.guard.repo;let lock=repo.join(".git/index.lock");
            if key(&lock,b"owned fixture lock")!=self.seal||fs::read(&lock).unwrap()!=self.built.index{return Publication::Rejected;}
            self.attempts.set(self.attempts.get()+1);
            if let Blob::Regular{bytes,..}=&self.built.result{
                let o=run(repo,&["hash-object","-w","--stdin"],Some(bytes));if !o.status.success()||text_line(o.stdout)!=self.built.oid{return Publication::Unknown;}
            }
            drop(self.file.take());
            if fs::rename(&lock,repo.join(".git/index")).is_err(){return Publication::Unknown;}
            if fs::File::open(repo.join(".git")).and_then(|f|f.sync_all()).is_err(){return Publication::Unknown;}
            if self.loss{Publication::Unknown}else{Publication::Published}
        }
    }
    fn prepare(repo:&Path,format:ObjectFormat,binding:Binding,old:Blob,selected:&[EditId])->(ui::Prepared,Built,Vec<u8>){
        let source=image(repo,format);let mut built=None;
        let review=ui::Review::prepare(&source,binding,old,Blob::Regular{mode:0o100644,bytes:SEVEN.to_vec()},selected,
            |p|{let b=build(repo,format,p);let c=ui::Candidate{oid:b.oid.as_bytes().to_vec(),index_image:hash(&b.index)};built=Some(b);Ok(c)},||false).unwrap();
        let manifest=review.manifest(&source).unwrap();let (_,objects)=capture_catalog(repo,format);
        let mut out=Cursor::new(Vec::new());let report=write_archive(&mut out,&manifest,|r|Ok(Cursor::new(objects.get(&r.digest).unwrap().clone())),||false).unwrap();
        let bytes=out.into_inner();let mut archive=Archive::open(Cursor::new(bytes.clone()),||false).unwrap();
        let proof=restore_unborn(&mut archive,report.manifest_digest,|f,_,head|Ok(Destination::new(f,head,false,Rc::new(Cell::new(0)),Rc::new(Cell::new(0)))),||false).unwrap();
        let prepared=review.verify(&source,&proof,&mut archive,||false).unwrap();
        (prepared,built.unwrap(),bytes)
    }
    struct CommitCandidate{_scratch:tempfile::TempDir,repo:PathBuf,stamp:fc::CommitStamp,pack:Vec<u8>}
    fn commit_candidate(source:&Path,format:ObjectFormat)->CommitCandidate{
        let scratch=tempfile::tempdir().unwrap();let d=scratch.path().join("independent-candidate");
        fs::create_dir(&d).unwrap();init(&d,format,b"refs/heads/main");
        let (catalog,objects)=capture_catalog(source,format);
        for e in &catalog.index{
            let bytes=objects.get(&e.blob.as_ref().unwrap().digest).unwrap();
            let o=run(&d,&["hash-object","-w","--stdin"],Some(bytes));assert!(o.status.success());
            let oid=text_line(o.stdout);assert_eq!(oid.as_bytes(),e.oid);
            let name=std::str::from_utf8(&e.path_key).unwrap();
            git(&d,&["update-index","--add","--cacheinfo",&format!("{:o},{oid},{name}",e.mode)]);
        }
        let tree=text_line(git(&d,&["write-tree"]));
        let payload=format!("tree {tree}\nauthor Fixture <f@example.invalid> 1600000000 +0000\ncommitter Fixture <f@example.invalid> 1600000000 +0000\n\n{FIRST_MESSAGE}");
        let output=run(&d,&["hash-object","-w","-t","commit","--stdin"],Some(payload.as_bytes()));assert!(output.status.success());
        let oid=text_line(output.stdout);
        let stamp=first_stamp(&d,&oid);assert!(fixture_staged_tree(&d,&tree));
        let output=run(&d,&["pack-objects","--stdout","--revs"],Some(format!("{oid}\n").as_bytes()));assert!(output.status.success());
        CommitCandidate{_scratch:scratch,repo:d,stamp,pack:output.stdout}
    }
    struct CommitGuard<'a>{repo:&'a Path,format:ObjectFormat,store:&'a Store,backup:RecordSpec}
    impl fc::RecoveryGuard for CommitGuard<'_>{
        fn verify_backup(&self,r:&fc::Receipt)->Result<fc::CheckedBackup>{r.recheck_backup(self.store.read(self.backup,||false).map_err(|_|Error::Unverified)?,||false)}
        fn observe_after_stop(&self,_:Task)->Result<fc::Image>{assert!(!self.repo.join(".git/index.lock").exists());Ok(first_image(self.repo,self.format))}
    }
    struct CommitLock<'a>{guard:CommitGuard<'a>,candidate:&'a CommitCandidate,file:Option<fs::File>,seal:Key,index:Vec<u8>,attempts:&'a Cell<u32>}
    impl<'a> CommitLock<'a>{
        fn acquire(guard:CommitGuard<'a>,candidate:&'a CommitCandidate,attempts:&'a Cell<u32>)->Result<Self>{
            let lock=guard.repo.join(".git/index.lock");
            let f=fs::OpenOptions::new().create_new(true).write(true).open(&lock).map_err(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{Error::Busy}else{Error::Unverified})?;
            let seal=key(&lock,b"chain owned index lease");
            let index=fs::read(guard.repo.join(".git/index")).map_err(|_|Error::Unverified)?;
            Ok(Self{guard,candidate,file:Some(f),seal,index,attempts})
        }
    }
    impl Drop for CommitLock<'_>{fn drop(&mut self){
        drop(self.file.take());let p=self.guard.repo.join(".git/index.lock");
        if p.is_file()&&key(&p,b"chain owned index lease")==self.seal{fs::remove_file(p).unwrap();}
    }}
    impl fc::LockedFirstCommit for CommitLock<'_>{
        fn observe(&self)->Result<fc::Image>{Ok(first_image(self.guard.repo,self.guard.format))}
        fn verify_backup(&self,r:&fc::Receipt)->Result<fc::CheckedBackup>{fc::RecoveryGuard::verify_backup(&self.guard,r)}
        fn prepare(&mut self,c:&fc::CommitStamp)->Result<()>{
            let oid=std::str::from_utf8(&c.oid).map_err(|_|Error::Invalid)?;
            let tree=std::str::from_utf8(&c.tree_oid).map_err(|_|Error::Invalid)?;
            if c!=&self.candidate.stamp||first_stamp(&self.candidate.repo,oid)!=*c||!fixture_staged_tree(&self.candidate.repo,tree)||
                git(self.guard.repo,&["ls-files","--stage","-z"])!=git(&self.candidate.repo,&["ls-files","--stage","-z"]){
                return Err(Error::Unverified);
            }Ok(())
        }
        fn publish(self)->Publication{
            // Exact candidate import only after claim and two locked rechecks.
            let repo=self.guard.repo;let candidate=std::str::from_utf8(&self.candidate.stamp.oid).unwrap();
            if !run(repo,&["unpack-objects"],Some(&self.candidate.pack)).status.success(){return Publication::Unknown;}
            self.attempts.set(self.attempts.get()+1);
            // Prepared native files-backend transaction. Fixture-only version
            // of the independently tested bounded first-ref publication gate;
            // verify both Git-owned locks and the exact symbolic HEAD under
            // prepare, before expected-absent publication.
            use std::io::{BufRead,BufReader};
            let mut cmd=Command::new("git");
            for (name,_) in std::env::vars_os(){if name.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(name);}}
            cmd.current_dir(repo).env("HOME",repo).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
                .env("GIT_ALLOW_PROTOCOL","").env("GIT_TERMINAL_PROMPT","0").args(["update-ref","--stdin"])
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
            let mut child=cmd.spawn().unwrap();let mut input=child.stdin.take().unwrap();let mut output=BufReader::new(child.stdout.take().unwrap());
            let command=format!("start\noption no-deref\ncreate refs/heads/main {candidate}\nprepare\n");
            let mut a=String::new();let mut b=String::new();
            let ready=input.write_all(command.as_bytes()).is_ok()&&output.read_line(&mut a).is_ok()&&output.read_line(&mut b).is_ok()&&a=="start: ok\n"&&b=="prepare: ok\n";
            let pinned=ready&&repo.join(".git/HEAD.lock").is_file()&&repo.join(".git/refs/heads/main.lock").is_file()&&
                fs::read(repo.join(".git/HEAD")).unwrap()==b"ref: refs/heads/main\n"&&fs::read(repo.join(".git/index")).unwrap()==self.index&&
                key(&repo.join(".git/index.lock"),b"chain owned index lease")==self.seal;
            if !pinned{let _=input.write_all(b"abort\n");drop(input);let _=child.wait();return Publication::Unknown;}
            if input.write_all(b"commit\n").is_err(){drop(input);let _=child.wait();return Publication::Unknown;}
            let mut reply=String::new();let observed=output.read_line(&mut reply).is_ok()&&reply=="commit: ok\n";
            drop(input);let exit=child.wait().unwrap();
            assert!(observed&&exit.success(),"fixture native prepared commit failed");
            // Deliberately lose the response even after native success.
            Publication::Unknown
        }
    }
    fn first_commit_after_staging(repo:&Path,format:ObjectFormat,store:&Store,ledger:&mut Ledger)->(Key,RecordSpec,RecordSpec){
        let before=first_image(repo,format);let source_index=fs::read(repo.join(".git/index")).unwrap();
        let candidate=commit_candidate(repo,format);
        assert!(!run(repo,&["cat-file","-e",std::str::from_utf8(&candidate.stamp.oid).unwrap()],None).status.success());
        let review=fc::Review::prepare(&before,FIRST_MESSAGE,candidate.stamp.clone()).unwrap();
        let manifest=review.manifest(&before).unwrap();let (_,objects)=capture_catalog(repo,format);
        let mut output=Cursor::new(Vec::new());let report=write_archive(&mut output,&manifest,|r|Ok(Cursor::new(objects.get(&r.digest).unwrap().clone())),||false).unwrap();
        let bytes=output.into_inner();let plan=Key(manifest.plan_key.as_slice().try_into().unwrap());
        let backup=spec(Kind::Backup,plan,&bytes);store.publish(backup,Cursor::new(bytes),||false).unwrap();
        let mut archive=Archive::open(store.read(backup,||false).unwrap(),||false).unwrap();
        let restored=restore_unborn(&mut archive,report.manifest_digest,|f,_,head|Ok(Destination::new(f,head,false,Rc::new(Cell::new(0)),Rc::new(Cell::new(0)))),||false).unwrap();
        let prepared=review.verify(&before,&restored,&mut archive,||false).unwrap();
        let receipt=prepared.receipt().clone();let bytes=receipt.encode();
        let stored=spec(Kind::Receipt,plan,&bytes);store.publish(stored,Cursor::new(&bytes),||false).unwrap();
        let mut exact=Vec::new();use std::io::Read;store.read(stored,||false).unwrap().read_to_end(&mut exact).unwrap();
        let (_,pending)=prepared.confirm(ledger,&exact).unwrap();let running=pending.unwrap().claim(ledger).unwrap();
        let duplicate=fc::Review::prepare(&before,FIRST_MESSAGE,candidate.stamp.clone()).unwrap().verify(&before,&restored,&mut archive,||false).unwrap();
        assert!(duplicate.confirm(ledger,&exact).unwrap().1.is_none());
        let count=Cell::new(0);
        let task=running.execute(ledger,||CommitLock::acquire(CommitGuard{repo,format,store,backup},&candidate,&count),||panic!("lost receipt")).unwrap();
        assert_eq!(task.state,State::Unknown);assert_eq!(count.get(),1);
        let actual=first_image(repo,format);
        assert_eq!(actual.catalog.head_oid,candidate.stamp.oid);assert_eq!(actual.catalog.index,before.catalog.index);assert_eq!(actual.catalog.worktree,before.catalog.worktree);
        assert_eq!(git(repo,&["show","HEAD:tracked"]),FOUR);assert_eq!(fs::read(repo.join("tracked")).unwrap(),SEVEN);
        assert_eq!(fs::read(repo.join(".git/index")).unwrap(),source_index);
        (plan,stored,backup)
    }
    #[test]
    fn select_five_of_seven_remove_masked_line_and_reconcile_lost_index_result(){
        for format in [ObjectFormat::Sha1,ObjectFormat::Sha256]{
            let root=tempfile::tempdir().unwrap();let repo=root.path().join("source");let vault=root.path().join("vault");
            fs::create_dir(&repo).unwrap();fs::create_dir(&vault).unwrap();use std::os::unix::fs::PermissionsExt;fs::set_permissions(&vault,fs::Permissions::from_mode(0o700)).unwrap();
            init(&repo,format,b"refs/heads/main");fs::write(repo.join("tracked"),SEVEN).unwrap();assert!(!repo.join(".git/index").exists());
            let db=vault.join("tasks.sqlite");let store=Store::create(&vault,&[&repo]).unwrap();let registration=store.registration();let mut ledger=Ledger::create_private(&db).unwrap();
            let attempts=Cell::new(0);
            for (generation,old,selected,intent,expected,loss) in [
                (1,Blob::Missing,(0..5).map(|ordinal|EditId{hunk:0,side:Side::Add,ordinal}).collect::<Vec<_>>(),Intent::Stage,FIVE,true),
                (2,Blob::Regular{mode:0o100644,bytes:FIVE.to_vec()},vec![EditId{hunk:0,side:Side::Remove,ordinal:2}],Intent::Unstage,FOUR,false),
            ]{
                let binding=ui::Review::binding(&image(&repo,format),b"tracked".to_vec(),generation,intent).unwrap();
                if intent==Intent::Stage{
                    let snap=Snapshot::from_raw(binding.clone(),old.clone(),Blob::Regular{mode:0o100644,bytes:SEVEN.to_vec()},||false).unwrap();
                    let page=snap.preview(&binding,0,7).unwrap();assert_eq!(page.total_edits,7);
                    assert!(page.lines[2].kind==selection::DisplayKind::Masked&&page.lines[2].display_text.is_none());
                }
                let (prepared,built,bytes)=prepare(&repo,format,binding.clone(),old.clone(),&selected);
                let receipt=prepared.receipt().clone();let backup=spec(Kind::Backup,receipt.plan_key(),&bytes);store.publish(backup,Cursor::new(bytes),||false).unwrap();
                let bytes=receipt.encode();let stored=spec(Kind::Receipt,receipt.plan_key(),&bytes);store.publish(stored,Cursor::new(&bytes),||false).unwrap();
                let mut bytes=Vec::new();use std::io::Read;store.read(stored,||false).unwrap().read_to_end(&mut bytes).unwrap();
                let (_,pending)=prepared.confirm(&mut ledger,&bytes).unwrap();let active=pending.unwrap().claim(&mut ledger).unwrap();
                // Same exact selection and receipt can't obtain a new claim.
                let (duplicate,_,_)=prepare(&repo,format,binding,old,&selected);
                assert!(duplicate.confirm(&mut ledger,&bytes).unwrap().1.is_none());
                let task=active.execute(&mut ledger,||Lock::acquire(Guard{repo:&repo,format,store:&store,backup},&built,loss,&attempts),||Ok(image(&repo,format))).unwrap();
                assert_eq!(task.state,if loss{State::Unknown}else{State::Completed});
                if loss{
                    drop(ledger);let mut opened=Ledger::open_private(&db).unwrap();
                    let entry=opened.unresolved(identity(&repo).0,0,10).unwrap().pop().unwrap();
                    let restored=ui::Receipt::load_unresolved(&opened,&entry,&bytes).unwrap();
                    let done=restored.reconcile(&mut opened,task.id,&Guard{repo:&repo,format,store:&store,backup}).unwrap();
                    assert_eq!(done.state,State::Completed);ledger=opened;
                }
                assert_eq!(git(&repo,&["show",":tracked"]),expected);
                assert_eq!(fs::read(repo.join("tracked")).unwrap(),SEVEN);
                assert!(image(&repo,format).catalog.head_oid.is_empty());
            }
            assert_eq!(attempts.get(),2);
            let (plan,stored,backup)=first_commit_after_staging(&repo,format,&store,&mut ledger);
            // Durable restart using the original exact backup and receipt
            // specifications; observation only, no confirm/replay route.
            let entry=ledger.unresolved(identity(&repo).0,0,10).unwrap().pop().unwrap();
            assert_eq!(entry.plan,plan);let id=entry.task.id;
            drop(ledger);drop(store);
            let reopened=Store::open(&vault,&[&repo],registration).unwrap();
            let mut ledger=Ledger::open_private(&db).unwrap();
            let unresolved=ledger.unresolved(identity(&repo).0,0,10).unwrap().pop().unwrap();
            assert_eq!(unresolved.task.id,id);
            let mut exact=Vec::new();use std::io::Read;reopened.read(stored,||false).unwrap().read_to_end(&mut exact).unwrap();
            let receipt=fc::Receipt::load_unresolved(&ledger,&unresolved,&exact).unwrap();
            let done=receipt.reconcile(&mut ledger,id,&CommitGuard{repo:&repo,format,store:&reopened,backup}).unwrap();
            assert_eq!(done.state,State::Completed);
            assert_eq!(git(&repo,&["rev-list","--count","HEAD"]),b"1\n");
            assert_eq!(git(&repo,&["show","HEAD:tracked"]),FOUR);
            assert_eq!(fs::read(repo.join("tracked")).unwrap(),SEVEN);
        }
    }
}
