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
    let h=run(repo,&["rev-parse","--verify","--quiet","HEAD^{commit}"],None);assert!(!h.status.success());
    let refs=run(repo,&["show-ref"],None);assert_eq!(refs.status.code(),Some(1));assert!(refs.stdout.is_empty());
    let head_ref=text_line(git(repo,&["symbolic-ref","HEAD"])).into_bytes();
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
    (Manifest{version:UNBORN_VERSION,object_format:format as i32,platform:platform() as i32,head_ref,index,worktree,..Default::default()},objects)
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
