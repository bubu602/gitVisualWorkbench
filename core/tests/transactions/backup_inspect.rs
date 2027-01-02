//! Export and independently reconstruct a real disposable archive, then
//! exercise installed read-only backup/target checks over its typed pipe.
use super::*;
use gitdock_core::pb::{self,request::Action,response::Result as Reply,Request,Response};
use prost::Message;
use std::{io::Read,process::Child};
struct Client{child:Child,id:u64}
impl Client{
    fn new()->Self{Self{child:Command::new(env!("CARGO_BIN_EXE_gitdock-core")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap(),id:0}}
    fn call(&mut self,action:Action)->Reply{
        self.id+=1;let q=Request{request_id:self.id,generation:self.id,action:Some(action)}.encode_to_vec();
        let input=self.child.stdin.as_mut().unwrap();input.write_all(&(q.len() as u32).to_be_bytes()).unwrap();input.write_all(&q).unwrap();input.flush().unwrap();
        let output=self.child.stdout.as_mut().unwrap();let mut header=[0;4];output.read_exact(&mut header).unwrap();
        let n=u32::from_be_bytes(header) as usize;assert!((1..=1024*1024).contains(&n));let mut bytes=vec![0;n];output.read_exact(&mut bytes).unwrap();
        let r=Response::decode(bytes.as_slice()).unwrap();assert_eq!((r.request_id,r.generation),(self.id,self.id));r.result.unwrap()
    }
}
impl Drop for Client{fn drop(&mut self){self.child.stdin.take();let _=self.child.kill();let _=self.child.wait();}}
fn exe()->PathBuf{std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"})).find(|p|p.is_file()).unwrap().canonicalize().unwrap()}
#[test]
fn exported_backup_readonly_inspection_and_independent_restore(){
    for format in ["sha1","sha256"]{
        let f=Fixture::new(format);let original=observe(&f.source);
        let source_index=fs::read(f.source.join(".git/index")).unwrap();
        let review=f.review(&original,Intent::Stage,1);let mut archive=f.backup(&review,&original);let report=archive.initial_report();
        let path=f.archive_path(review.plan_key()).canonicalize().unwrap();
        let mut client=Client::new();
        assert!(matches!(client.call(Action::Hello(pb::Hello{major:1,git_executable:exe().to_str().unwrap().into()})),Reply::Hello(h) if h.read_only));
        let Reply::Repository(repo)=client.call(Action::Open(pb::Open{directory:f.source.canonicalize().unwrap().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("fixture open")};
        let q=pb::BackupInspectQuery{tree_id:repo.tree_id.clone(),archive_path:path.to_str().unwrap().into(),explicitly_selected:true,..Default::default()};
        let mut denied=q.clone();denied.explicitly_selected=false;
        assert!(matches!(client.call(Action::BackupInspect(denied)),Reply::Failure(_)));
        let Reply::BackupInspect(check)=client.call(Action::BackupInspect(q.clone()))else{panic!("archive check")};
        assert_eq!(check.manifest_digest,report.manifest_digest);
        assert_eq!(check.object_format,format);assert_eq!(check.index_count,original.index.len() as u32);assert_eq!(check.worktree_count,original.files.len() as u32);
        assert!(check.history_bundle_present&&!check.independent_restore_proven&&!check.source_match_proven);
        #[cfg(unix)]{
            use std::os::unix::fs::MetadataExt;
            let identity=|path:&Path|{let m=fs::metadata(path).unwrap();format!("{}:{}:{}:{}:{}:{}:{}:{}:",m.dev(),m.ino(),m.len(),m.mode(),m.mtime() as u64,m.mtime_nsec() as u64,m.ctime() as u64,m.ctime_nsec() as u64).into_bytes()};
            let chain=|path:&Path|{let mut dirs:Vec<_>=path.parent().unwrap().ancestors().collect();dirs.reverse();dirs.iter().map(|d|{let m=fs::metadata(d).unwrap();format!("{}:{}:{}:",m.dev(),m.ino(),m.mode())}).collect::<String>().into_bytes()};
            let original_archive=fs::read(&path).unwrap();
            let mut bound=q.clone();bound.expected_archive_identity=identity(&path);bound.expected_archive_parent_identity=chain(&path);bound.expected_manifest_digest=check.manifest_digest.clone();
            assert!(matches!(client.call(Action::BackupInspect(bound.clone())),Reply::BackupInspect(v) if v==check));
            let mut wrong=bound.clone();wrong.expected_archive_identity[0]^=1;
            assert!(matches!(client.call(Action::BackupInspect(wrong)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            let mut wrong=bound.clone();wrong.expected_archive_parent_identity[0]^=1;
            assert!(matches!(client.call(Action::BackupInspect(wrong)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            let mut wrong=bound.clone();wrong.expected_manifest_digest[0]^=1;
            assert!(matches!(client.call(Action::BackupInspect(wrong)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            let mut partial=bound.clone();partial.expected_manifest_digest.clear();
            assert!(matches!(client.call(Action::BackupInspect(partial)),Reply::Failure(f) if f.code==pb::ErrorCode::InvalidRequest as i32));
            // Same exact bytes at another physical file are not the original
            // selection; an independently selected fresh identity can read it.
            let copied=f.vault.join("same-selected-bytes.gda");fs::write(&copied,&original_archive).unwrap();
            // Bind every identity to the same canonical path sent over IPC.
            let copied=copied.canonicalize().unwrap();
            let mut fresh=bound.clone();fresh.archive_path=copied.to_str().unwrap().into();
            fresh.expected_archive_parent_identity=chain(&copied);
            let copied_identity=identity(&copied);assert_ne!(copied_identity,bound.expected_archive_identity);
            assert!(matches!(client.call(Action::BackupInspect(fresh.clone())),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            fresh.expected_archive_identity=copied_identity;
            // Reproduce the alias-chain shape independently even on hosts
            // whose default temp root is already canonical. The copied file
            // is identical, but the spelling adds an unrelated ancestor.
            let alias_root=copied.parent().unwrap().parent().unwrap().join("selected-parent-alias");fs::create_dir(&alias_root).unwrap();
            let alias=alias_root.join("vault");std::os::unix::fs::symlink(copied.parent().unwrap(),&alias).unwrap();
            let alias_file=alias.join(copied.file_name().unwrap());assert_eq!(alias_file.canonicalize().unwrap(),copied);
            assert_eq!(identity(&alias_file),fresh.expected_archive_identity);
            let mut wrong=fresh.clone();wrong.expected_archive_parent_identity=chain(&alias_file);
            assert_ne!(wrong.expected_archive_parent_identity,fresh.expected_archive_parent_identity);
            assert!(matches!(client.call(Action::BackupInspect(wrong)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            fs::remove_file(&alias).unwrap();fs::remove_dir(&alias_root).unwrap();
            match client.call(Action::BackupInspect(fresh)){
                Reply::BackupInspect(v)=>assert!(v==check,"fresh bound backup report differs"),
                Reply::Failure(f)=>panic!("fresh bound backup read failed, code={}",f.code),
                _=>panic!("fresh bound backup read returned unexpected reply"),
            }
            assert_eq!(fs::read(&path).unwrap(),original_archive);assert_eq!(fs::read(&copied).unwrap(),original_archive);
        }
        let mut p=pb::BackupRestorePrecheckQuery{backup:Some(q.clone()),expected_manifest_digest:check.manifest_digest,
            target_parent:f.vault.canonicalize().unwrap().to_str().unwrap().into(),target_leaf:"destination".into(),branch_name:"restore/review".into(),
            explicitly_selected:true,tree_id:repo.tree_id.clone()};
        let Reply::BackupRestorePrecheck(pre)=client.call(Action::BackupRestorePrecheck(p.clone()))else{panic!("precheck")};
        assert_eq!(pre.target_state,pb::BackupTargetState::AvailableObservation as i32);
        assert!(pre.branch_name_eligible&&!pre.branch_collision_in_archive&&!pre.execution_allowed);
        assert!(!f.vault.join("destination").exists());
        fs::create_dir(f.vault.join("Destination")).unwrap();
        let Reply::BackupRestorePrecheck(pre)=client.call(Action::BackupRestorePrecheck(p.clone()))else{panic!("collision")};
        assert_eq!(pre.target_state,pb::BackupTargetState::Occupied as i32);assert!(!pre.execution_allowed);
        p.branch_name="main".into();
        let Reply::BackupRestorePrecheck(pre)=client.call(Action::BackupRestorePrecheck(p.clone()))else{panic!("branch collision")};
        assert!(pre.branch_collision_in_archive);
        p.target_parent=f.source.parent().unwrap().canonicalize().unwrap().to_str().unwrap().into();
        p.target_leaf=f.source.file_name().unwrap().to_str().unwrap().into();
        let Reply::BackupRestorePrecheck(pre)=client.call(Action::BackupRestorePrecheck(p.clone()))else{panic!("overlap")};
        assert_eq!(pre.target_state,pb::BackupTargetState::Overlap as i32);
        p.expected_manifest_digest[0]^=1;
        assert!(matches!(client.call(Action::BackupRestorePrecheck(p)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
        let corrupted=f.vault.join("corrupt.gda");let mut damaged=fs::read(&path).unwrap();*damaged.last_mut().unwrap()^=1;fs::write(&corrupted,damaged).unwrap();
        let mut broken=q.clone();broken.archive_path=corrupted.canonicalize().unwrap().to_str().unwrap().into();
        assert!(matches!(client.call(Action::BackupInspect(broken)),Reply::Failure(_)));
        #[cfg(unix)]{
            let alias=f.vault.join("alias.gda");std::os::unix::fs::symlink(&path,&alias).unwrap();
            let mut q=q.clone();q.archive_path=alias.to_str().unwrap().into();
            assert!(matches!(client.call(Action::BackupInspect(q)),Reply::Failure(_)));
        }
        // Actual independent reconstruction from the archive, not from the
        // original checkout. Production IPC did not perform these writes.
        let restored_dir=f.vault.join("independent");
        let restored=Fixture::restore(&mut archive,&restored_dir);
        assert_ne!(restored.image().repository,original.repository);
        assert_eq!(restored.image().head_oid,original.head_oid);assert_eq!(restored.image().index,original.index);assert_eq!(restored.image().files,original.files);
        assert_eq!(git(&restored_dir,&["show","HEAD:focus.txt"]),ORIGINAL);
        assert_eq!(git(&restored_dir,&["show",":focus.txt"]),STAGED);
        assert_eq!(fs::read(restored_dir.join(FILE)).unwrap(),LIVE);
        assert_eq!(fs::read(restored_dir.join("loose")).unwrap(),b"untracked\0bytes");
        assert_eq!(archive.verify(||false).unwrap(),report);assert_eq!(fs::read(f.source.join(".git/index")).unwrap(),source_index);
        assert_eq!(f.publications.get(),0);assert_eq!(observe(&f.source).files,original.files);
    }
}

// A durable readback receipt is a comparison record, not a fresh restore or
// a right to reset. The source and restored directory remain separate.
#[cfg(unix)]
#[test]
fn durable_restoration_receipt_reopens_and_reports_layer_divergence(){
    use gitdock_core::{restore_receipt::{Receipt,Observation},task_store::{Store,RecordSpec,Kind}};
    fn seal(root:&Path)->Key{
        let mut h=Sha256::new();for p in [root.to_owned(),root.join(".git"),root.join(".git/objects")]{h.update(directory_seal(&p).unwrap());}
        Key(h.finalize().into())
    }
    for format in ["sha1","sha256"]{
        let f=Fixture::new(format);let source=observe(&f.source);let review=f.review(&source,Intent::Stage,1);
        let source_index=fs::read(f.source.join(".git/index")).unwrap();
        let mut archive=f.backup(&review,&source);
        let target=f.vault.join("independent");
        let restored=Fixture::restore(&mut archive,&target);
        let target_seal=seal(&target);
        fs::write(target.join(FILE),b"changed before receipt").unwrap();
        let stale=Observation::born(&observe(&target),target_seal);
        assert!(matches!(Receipt::from_born(&mut archive,&restored,&stale,||false),Err(Error::Unverified)));
        fs::write(target.join(FILE),LIVE).unwrap();
        let fresh=Observation::born(&observe(&target),target_seal);
        let receipt=Receipt::from_born(&mut archive,&restored,&fresh,||false).unwrap();
        let store=Store::create(&f.vault,&[&f.source,&target]).unwrap();
        let bytes=fs::read(f.archive_path(review.plan_key())).unwrap();
        let backup=RecordSpec{kind:Kind::Backup,id:review.plan_key(),len:bytes.len() as u64,digest:digest(&bytes)};
        store.publish(backup,Cursor::new(bytes),||false).unwrap();
        let spec=receipt.persist(&store,||false).unwrap();
        assert!(receipt.persist(&store,||false).is_err());
        let registration=store.registration();drop(store);drop(receipt);drop(archive);drop(restored);
        let store=Store::open(&f.vault,&[&f.source,&target],registration).unwrap();
        let receipt=Receipt::reopen(&store,spec,||false).unwrap();
        let mut archive=Archive::open(store.read(backup,||false).unwrap(),||false).unwrap();
        let compare=|archive:&mut Archive<File>|{
            let observed=observe(&target);
            receipt.compare(archive,&Observation::born(&observed,seal(&target)),||false).unwrap()
        };
        assert!(compare(&mut archive).exact());
        let original=Observation::born(&source,seal(&f.source));assert!(!receipt.compare(&mut archive,&original,||false).unwrap().identity_matches);
        let mut bad=spec;bad.digest.0[0]^=1;assert!(Receipt::reopen(&store,bad,||false).is_err());
        fs::write(target.join(FILE),b"subsequent worktree change").unwrap();
        let worktree=compare(&mut archive);assert!(worktree.identity_matches&&worktree.index_matches&&worktree.refs_match&&!worktree.worktree_matches&&!worktree.exact());
        fs::write(target.join(FILE),LIVE).unwrap();git(&target,&["add","--",FILE]);
        let index=compare(&mut archive);assert!(index.worktree_matches&&index.head_matches&&!index.index_matches&&!index.exact());
        let current=observe(&target);
        let wrong_seal=Observation::born(&current,Key([77;32]));
        assert!(!receipt.compare(&mut archive,&wrong_seal,||false).unwrap().identity_matches);
        // No reconciliation code restores a dirty destination or touches the
        // original layers, and the original archive remains valid.
        assert_eq!(fs::read(f.source.join(".git/index")).unwrap(),source_index);
        assert_eq!(observe(&f.source).files,source.files);assert_eq!(f.publications.get(),0);
        assert_eq!(archive.verify(||false).unwrap().manifest_digest,archive.initial_report().manifest_digest);
    }
}
