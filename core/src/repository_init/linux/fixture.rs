// Tests own every directory. No external path, IPC, or production caller.
use super::*;
use std::{fs,path::PathBuf,process::{Command,Output},os::fd::FromRawFd};
use tempfile::TempDir;
use tokio::sync::watch;

// Private, test-owned Git output only. Flush every generated normal file
// and its containing directories before publication, then both rename parents.
fn sync_generated(path:&Path)->Result<()>{
    let meta=fs::symlink_metadata(path).map_err(|_|io_failed())?;
    if meta.is_dir(){
        for e in fs::read_dir(path).map_err(|_|io_failed())?{
            sync_generated(&e.map_err(|_|io_failed())?.path())?;
        }
    }else if !meta.is_file()||StdMetadataExt::nlink(&meta)!=1{return Err(blocked());}
    let f=fs::File::open(path).map_err(|_|io_failed())?;
    f.sync_all().map_err(|_|io_failed())
}
fn sync_dir_fd(fd:&fs::File)->Result<()>{
    let raw=unsafe{libc::openat(fd.as_raw_fd(),c".".as_ptr(),libc::O_RDONLY|libc::O_DIRECTORY|libc::O_CLOEXEC)};
    if raw<0{return Err(io_failed());}
    let f=unsafe{fs::File::from_raw_fd(raw)};
    f.sync_all().map_err(|_|io_failed())
}

struct Fixture{_root:TempDir,target:PathBuf,git:PathBuf}
struct Plan{before:Seal,branch:String,format:String}
struct Pending{plan:Plan}
impl Plan {
    fn confirm(self)->Pending{Pending{plan:self}}
}
impl Fixture{
    fn new()->Self{
        let root=tempfile::tempdir().unwrap();
        let target=root.path().join("existing source");
        fs::create_dir(&target).unwrap();
        fs::create_dir(target.join("src")).unwrap();
        fs::write(target.join("src/main.txt"),b"existing content\n").unwrap();
        let git=std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|p|p.join("git")).find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        Self{_root:root,target,git}
    }
    fn git(&self,cwd:&Path,args:&[&str])->Output{
        Command::new(&self.git).current_dir(cwd).env_clear().env("PATH",std::env::var_os("PATH").unwrap())
            .env("HOME",self._root.path()).env("XDG_CONFIG_HOME",self._root.path())
            .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","")
            .env("LC_ALL","C").args(args).output().unwrap()
    }
    fn plan(&self,branch:&str,format:&str,c:&Cancel)->Result<Plan>{
        let q=InitPreflightQuery{directory:self.target.to_str().unwrap().into(),branch:branch.into(),
            object_format:format.into(),bare:false,trusted:true,previous_snapshot_id:String::new()};
        validate(&q)?;
        if !self.git(self._root.path(),&["check-ref-format",&format!("refs/heads/{branch}")]).status.success(){return Err(invalid());}
        let before=observe(&self.target,c,false)?;
        Ok(Plan{before,branch:branch.into(),format:format.into()})
    }
    fn verify(&self,path:&Path,p:&Plan)->bool{
        let good=|args:&[&str],expected:&str|{let r=self.git(path,args);r.status.success()&&r.stdout==format!("{expected}\n").as_bytes()};
        good(&["symbolic-ref","HEAD"],&format!("refs/heads/{}",p.branch))&&
        good(&["rev-parse","--show-object-format"],&p.format)&&
        good(&["rev-parse","--is-bare-repository"],"false")&&
        good(&["rev-parse","--show-toplevel"],path.to_str().unwrap())&&
        good(&["rev-parse","--absolute-git-dir"],path.join(".git").to_str().unwrap())&&
        {let r=self.git(path,&["for-each-ref"]);r.status.success()&&r.stdout.is_empty()}&&
        !path.join(".git/index").exists()&&
        !self.git(path,&["rev-parse","--verify","HEAD"]).status.success()
    }
    fn execute(&self,p:Pending,c:&Cancel,after_prepare:impl FnOnce())->Result<()>{
        self.execute_with_hooks(p,c,after_prepare,||{},||{})
    }
    fn execute_with_hooks(&self,p:Pending,c:&Cancel,after_prepare:impl FnOnce(),before_publish:impl FnOnce(),after_publish:impl FnOnce())->Result<()>{
        let p=p.plan;
        if observe(&self.target,c,false)?!=p.before{return Err(stale());}
        let prep=tempfile::tempdir_in(self._root.path()).map_err(|_|io_failed())?;
        let run=self.git(prep.path(),&["init","--quiet","--template=",
            &format!("--initial-branch={}",p.branch),&format!("--object-format={}",p.format)]);
        if !run.status.success()||!self.verify(prep.path(),&p){return Err(io_failed());}
        sync_generated(prep.path())?;
        after_prepare();
        if observe(&self.target,c,false)?!=p.before{return Err(stale());}
        let (dst,chain)=open_chain(&self.target,c,&mut 0)?;
        let chain:[u8;32]=chain.finalize().into();
        if chain!=p.before.chain||id(&dst.dir_metadata().map_err(|_|io_failed())?)!=p.before.root{return Err(stale());}
        let src=Dir::open_ambient_dir(prep.path(),ambient_authority()).map_err(|_|io_failed())?;
        if mount(&src.try_clone().map_err(|_|io_failed())?.into_std_file())?!=mount(&dst.try_clone().map_err(|_|io_failed())?.into_std_file())?{return Err(blocked());}
        check(c)?;
        let from=src.into_std_file();let to=dst.into_std_file();
        before_publish();
        // ONLY Git-generated complete metadata, same filesystem, no overwrite.
        if unsafe{libc::renameat2(from.as_raw_fd(),c".git".as_ptr(),to.as_raw_fd(),c".git".as_ptr(),libc::RENAME_NOREPLACE)}!=0{return Err(stale());}
        after_publish();
        // Never delete or retry after publication. Failed readback is unknown.
        if sync_dir_fd(&from).is_err()||sync_dir_fd(&to).is_err()||!self.verify(&self.target,&p)||observe(&self.target,c,true).map_or(true,|v|v!=p.before){
            return Err(git::failure(ErrorCode::StaleContext,"初始化发布后结果未知；必须核对现场，不自动重试"));
        }
        Ok(())
    }
}

#[test]
fn real_init_dual_format_preserves_source_and_blocks_reinit(){
    let (_tx,c)=watch::channel(false);
    for format in ["sha1","sha256"]{
        let f=Fixture::new();
        let p=f.plan("main",format,&c).unwrap();
        assert!(!f.target.join(".git").exists());
        assert_eq!(p.before.files,1);
        f.execute(p.confirm(),&c,||{}).unwrap();
        assert_eq!(fs::read(f.target.join("src/main.txt")).unwrap(),b"existing content\n");
        let head=fs::read(f.target.join(".git/HEAD")).unwrap();
        assert!(f.plan("new",format,&c).is_err());
        assert_eq!(fs::read(f.target.join(".git/HEAD")).unwrap(),head);
    }
}

#[test]
fn stale_content_occupied_target_and_symlink_fail_closed(){
    let (_tx,c)=watch::channel(false);
    for format in ["sha1","sha256"]{
        let f=Fixture::new();let p=f.plan("main",format,&c).unwrap();
        let changed=||fs::write(f.target.join("src/main.txt"),b"changed externally\n").unwrap();
        assert!(f.execute(p.confirm(),&c,changed).is_err());
        assert!(!f.target.join(".git").exists());
        assert_eq!(fs::read(f.target.join("src/main.txt")).unwrap(),b"changed externally\n");
        let p=f.plan("main",format,&c).unwrap();
        assert!(f.execute(p.confirm(),&c,||fs::write(f.target.join(".git"),b"occupied").unwrap()).is_err());
        assert_eq!(fs::read(f.target.join(".git")).unwrap(),b"occupied");
        fs::remove_file(f.target.join(".git")).unwrap();
        fs::write(f.target.join(".Git"),b"case alias").unwrap();
        assert!(f.plan("main",format,&c).is_err());
        fs::remove_file(f.target.join(".Git")).unwrap();
        std::os::unix::fs::symlink(f.target.join("src/main.txt"),f.target.join("alias")).unwrap();
        assert!(f.plan("main",format,&c).is_err());
    }
}

#[test]
fn replaced_directory_and_ancestor_repo_are_rejected(){
    let (_tx,c)=watch::channel(false);
    let f=Fixture::new();let p=f.plan("main","sha1",&c).unwrap();
    let moved=f._root.path().join("moved");
    assert!(f.execute(p.confirm(),&c,||{
        fs::rename(&f.target,&moved).unwrap();
        fs::create_dir(&f.target).unwrap();
    }).is_err());
    assert!(!f.target.join(".git").exists()&&!moved.join(".git").exists());
    assert!(f.git(f._root.path(),&["init","--quiet","--template=","--initial-branch=ancestor"]).status.success());
    assert!(f.plan("main","sha1",&c).is_err());
}

#[tokio::test]
async fn production_preflight_validates_git_branch_and_never_creates(){
    let (_tx,c)=watch::channel(false);
    let f=Fixture::new();
    let git=crate::git::Git::probe(f.git.to_str().unwrap(),c.clone()).await.unwrap();
    for format in ["default","sha1","sha256"]{
        let mut q=InitPreflightQuery{directory:f.target.to_str().unwrap().into(),branch:"main".into(),
            object_format:format.into(),bare:false,trusted:true,previous_snapshot_id:String::new()};
        let result=git.init_preflight(&q,c.clone()).await.unwrap();
        assert!(result.read_only&&!result.production_create_available);
        assert_eq!((result.files,result.directories,result.total_bytes),(1,1,17));
        assert_eq!(result.entries.len(),1);assert_eq!(result.entries[0].display_name,"src");assert!(result.entries[0].directory&&!result.preview_truncated);
        assert!(!f.target.join(".git").exists());
        q.branch="bad..name".into();assert!(git.init_preflight(&q,c.clone()).await.is_err());
        q.branch="main".into();q.bare=true;assert!(git.init_preflight(&q,c.clone()).await.is_err());
        q.bare=false;q.trusted=false;assert!(git.init_preflight(&q,c.clone()).await.is_err());
    }
}

#[test]
fn actual_nooverwrite_race_and_unknown_readback_do_not_replay(){
    for format in ["sha1","sha256"]{
        let (tx,c)=watch::channel(false);let f=Fixture::new();
        let p=f.plan("main",format,&c).unwrap();
        // A competing writer occupies the final name after the last check.
        assert!(f.execute_with_hooks(p.confirm(),&c,||{},||{
            fs::write(f.target.join(".git"),b"late competing marker").unwrap();
        },||panic!("publication should be blocked")).is_err());
        assert_eq!(fs::read(f.target.join(".git")).unwrap(),b"late competing marker");
        fs::remove_file(f.target.join(".git")).unwrap();
        let p=f.plan("main",format,&c).unwrap();
        // A lost/canceled readback leaves an initialized repository; no cleanup
        // or second init can happen merely because the result is unknown.
        let err=f.execute_with_hooks(p.confirm(),&c,||{},||{},||{tx.send(true).unwrap();}).unwrap_err();
        assert!(err.message.contains("结果未知"));
        let (_new_tx,new_c)=watch::channel(false);
        assert!(f.plan("retry",format,&new_c).is_err());
        assert_eq!(fs::read(f.target.join(".git/HEAD")).unwrap(),b"ref: refs/heads/main\n");
        assert_eq!(fs::read(f.target.join("src/main.txt")).unwrap(),b"existing content\n");
    }
}
