//! Actual fixed native probe source/IPC evidence with independent Git readback.
//! Sanitizer-only unit inputs live separately; no mocked command or reply here.
use super::*;
use gitdock_core::pb::{RepositoryStructureQuery,RepositoryStructure,WorktreeList,
    StructureProbeKind as Kind,StructureProbePass as Pass,StructureProbeExecution as Execution,
    StructureProbeValue as Value,StructureProbeOutput as Output};
use std::{collections::BTreeMap,fs};

#[derive(Clone,PartialEq,prost::Message)]
struct LegacyQuery{
    #[prost(string,tag="1")] tree_id:String,
    #[prost(bool,tag="2")] include_worktrees:bool,
    #[prost(bytes="vec",tag="3")] selected_path_key:Vec<u8>,
    #[prost(bool,tag="4")] trust_selected:bool,
}
#[derive(Clone,PartialEq,prost::Message)]
struct LegacyStructure{
    #[prost(string,tag="1")] tree_id:String,
    #[prost(string,tag="2")] observed_tree_id:String,
    #[prost(string,tag="3")] root:String,
    #[prost(string,tag="4")] git_dir:String,
    #[prost(string,tag="5")] common_dir:String,
    #[prost(string,tag="6")] index_path:String,
    #[prost(string,tag="7")] object_dir:String,
    #[prost(string,tag="8")] object_format:String,
    #[prost(string,tag="9")] ref_storage:String,
    #[prost(bool,tag="10")] bare:bool,
    #[prost(bool,tag="11")] linked:bool,
    #[prost(bytes="vec",tag="12")] selected_path_key:Vec<u8>,
    #[prost(message,optional,tag="13")] associated:Option<WorktreeList>,
}

#[derive(Debug,PartialEq,Eq)]
enum Entry{Dir(u32),File(u32,Vec<u8>),Link(u32,PathBuf)}
fn seal(root:&Path)->BTreeMap<PathBuf,Entry>{
    fn walk(root:&Path,p:&Path,out:&mut BTreeMap<PathBuf,Entry>){
        let meta=fs::symlink_metadata(p).unwrap();
        #[cfg(unix)] let mode={use std::os::unix::fs::PermissionsExt;meta.permissions().mode()};
        #[cfg(not(unix))] let mode=u32::from(meta.permissions().readonly());
        let entry=if meta.file_type().is_symlink(){Entry::Link(mode,fs::read_link(p).unwrap())}
            else if meta.is_dir(){Entry::Dir(mode)}
            else{assert!(meta.is_file());Entry::File(mode,fs::read(p).unwrap())};
        assert!(out.insert(p.strip_prefix(root).unwrap().to_path_buf(),entry).is_none());
        // Never follow fixture links when sealing.
        if meta.is_dir(){for item in fs::read_dir(p).unwrap(){walk(root,&item.unwrap().path(),out);}}
    }
    let mut out=BTreeMap::new();walk(root,root,&mut out);out
}
fn native(dir:&Path,args:&[&str])->std::process::Output{
    let mut command=Command::new(executable());
    for (key,_) in std::env::vars_os(){
        if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(key);}
    }
    command.current_dir(dir).args(["--no-pager","--no-replace-objects","-c","core.fsmonitor=false",
        "-c","protocol.allow=never","-c","maintenance.auto=false","-c","gc.auto=0"]).args(args)
        .env("LC_ALL","C").env("GIT_OPTIONAL_LOCKS","0").env("GIT_CONFIG_NOSYSTEM","1")
        .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_TERMINAL_PROMPT","0")
        .env("GIT_ALLOW_PROTOCOL","").env("GIT_NO_LAZY_FETCH","1")
        .stdin(Stdio::null()).output().unwrap()
}
fn reply(c:&mut Client,q:RepositoryStructureQuery)->RepositoryStructure{
    let Reply::RepositoryStructure(v)=c.call(Action::RepositoryStructure(q))else{panic!("structure receipt reply")};v
}
fn readback_receipt(v:&RepositoryStructure,target:&Path){
    let receipt=v.probe_receipt.as_ref().expect("opt-in receipt");
    assert_eq!(receipt.version,1);assert_eq!(receipt.observations.len(),16);assert!(receipt.encoded_len()<=2048);
    let fields=[(Kind::Common,&["rev-parse","--path-format=absolute","--git-common-dir"][..],v.common_dir.as_str()),
        (Kind::GitDir,&["rev-parse","--absolute-git-dir"][..],v.git_dir.as_str()),
        (Kind::Bare,&["rev-parse","--is-bare-repository"][..],if v.bare{"true"}else{"false"}),
        (Kind::Root,&["rev-parse","--show-toplevel"][..],v.root.as_str()),
        (Kind::ObjectFormat,&["rev-parse","--show-object-format"][..],v.object_format.as_str()),
        (Kind::Index,&["rev-parse","--path-format=absolute","--git-path","index"][..],v.index_path.as_str()),
        (Kind::Objects,&["rev-parse","--path-format=absolute","--git-path","objects"][..],v.object_dir.as_str()),
        (Kind::RefFormat,&["rev-parse","--show-ref-format"][..],v.ref_storage.as_str())];
    let mut executed=0;
    for (pass,rows) in [Pass::Initial,Pass::Recheck].into_iter().zip(receipt.observations.chunks_exact(8)){
        for ((kind,args,value),row) in fields.iter().copied().zip(rows){
            assert_eq!((row.kind,row.pass),(kind as i32,pass as i32));
            if v.bare&&matches!(kind,Kind::Root|Kind::Index){
                assert_eq!(row.execution,Execution::NotRun as i32);assert!(!row.has_exit_code);
                assert_eq!(row.exit_code,0);assert_eq!(row.output,Output::NotRun as i32);
                assert_eq!(row.value,if kind==Kind::Root{Value::DerivedBareRoot as i32}else{Value::NotApplicable as i32});
                assert!(row.literal_stdout.is_empty());
                if kind==Kind::Root{assert_eq!(value,v.git_dir);}else{assert_eq!(value,"");}
                continue;
            }
            executed+=1;
            let actual=native(target,args);
            assert_eq!(row.has_exit_code,actual.status.code().is_some());
            assert_eq!(row.exit_code,actual.status.code().unwrap_or_default());
            assert_eq!(row.execution,if actual.status.code().is_some(){Execution::Exited as i32}else{Execution::NoExitCode as i32});
            if !actual.status.success(){assert!(matches!(kind,Kind::Index|Kind::Objects|Kind::RefFormat));assert!(value.is_empty());}
            let expected_value=if !actual.status.success(){Value::UnknownNativeExit}
                else if value.is_empty(){Value::UnknownUnverified}else{Value::Validated};
            assert_eq!(row.value,expected_value as i32);
            let path=matches!(kind,Kind::Common|Kind::GitDir|Kind::Root|Kind::Index|Kind::Objects);
            if path{
                assert_eq!(row.output,Output::PathWithheld as i32);assert!(row.literal_stdout.is_empty());
                if !value.is_empty(){
                    let bytes=actual.stdout.strip_suffix(b"\n").unwrap_or(&actual.stdout);
                    let observed=std::str::from_utf8(bytes).unwrap();
                    if kind==Kind::Index{assert_eq!(observed,value);}
                    else{assert_eq!(Path::new(observed).canonicalize().unwrap(),PathBuf::from(value));}
                }
            }else if !value.is_empty(){
                assert!(matches!(value,"true"|"false"|"sha1"|"sha256"|"files"|"reftable"));
                assert_eq!(actual.stdout.strip_suffix(b"\n").unwrap_or(&actual.stdout),value.as_bytes());
                assert_eq!(row.output,Output::Literal as i32);
                assert_eq!(row.literal_stdout,actual.stdout);
            }else{
                assert_eq!(row.output,Output::Unavailable as i32);assert!(row.literal_stdout.is_empty());
            }
        }
    }
    assert_eq!(executed,if v.bare{12}else{16});
}
fn legacy(c:&mut Client,q:&RepositoryStructureQuery)->RepositoryStructure{
    assert!(!q.capture_probe_receipt);
    let old=LegacyQuery{tree_id:q.tree_id.clone(),include_worktrees:q.include_worktrees,
        selected_path_key:q.selected_path_key.clone(),trust_selected:q.trust_selected};
    let wire=old.encode_to_vec();
    assert_eq!(wire,q.encode_to_vec());
    let decoded=RepositoryStructureQuery::decode(wire.as_slice()).unwrap();
    assert_eq!(&decoded,q);
    let v=reply(c,decoded);
    assert!(v.probe_receipt.is_none());
    let wire=v.encode_to_vec();
    assert_eq!(LegacyStructure::decode(wire.as_slice()).unwrap().encode_to_vec(),wire);
    v
}
fn compare_opt_in(c:&mut Client,q:&RepositoryStructureQuery,target:&Path)->RepositoryStructure{
    let legacy_value=legacy(c,q);
    let mut opt=q.clone();opt.capture_probe_receipt=true;
    let mut v=reply(c,opt);
    readback_receipt(&v,target);
    assert_eq!(LegacyStructure::decode(v.encode_to_vec().as_slice()).unwrap().encode_to_vec(),legacy_value.encode_to_vec());
    let receipt=v.probe_receipt.take();assert_eq!(v,legacy_value);
    v.probe_receipt=receipt;v
}
fn query(tree_id:String,include_worktrees:bool)->RepositoryStructureQuery{
    RepositoryStructureQuery{tree_id,include_worktrees,selected_path_key:Vec::new(),trust_selected:false,capture_probe_receipt:false,..Default::default()}
}
fn expect_failure(c:&mut Client,mut q:RepositoryStructureQuery,code:ErrorCode){
    q.capture_probe_receipt=true;
    assert!(matches!(c.call(Action::RepositoryStructure(q)),Reply::Failure(f) if f.code==code as i32));
}
#[test]
fn repository_structure_sanitized_receipt_actual_selected_bare_and_legacy_client(){
    for format in ["sha1","sha256"]{
        let main=workspace_fixture(format);let linked_home=TempDir::new().unwrap();
        let linked=linked_home.path().join("fixture-token=not-a-real-secret selected worktree");
        fs::write(main.path().join("source"),b"base\n").unwrap();git(main.path(),&["add","source"]);
        git(main.path(),&["commit","-qm","base"]);
        git(main.path(),&["worktree","add","-qb","receipt-linked",linked.to_str().unwrap(),"HEAD"]);
        for path in [main.path(),linked.as_path()]{
            fs::write(path.join("source"),b"staged\n").unwrap();git(path,&["add","source"]);
            fs::write(path.join("source"),b"unstaged\n").unwrap();fs::write(path.join("untracked"),b"fixture\n").unwrap();
        }
        let before=seal(main.path());let linked_before=seal(&linked);
        let mut c=Client::new();c.hello();
        assert!(matches!(c.open(main.path(),false),Reply::Failure(f) if f.code==ErrorCode::TrustRequired as i32));
        let Reply::Repository(repo)=c.open(main.path(),true)else{panic!("open fixture")};
        let mut q=query(repo.tree_id.clone(),true);
        let first=compare_opt_in(&mut c,&q,main.path());
        assert_eq!(first.object_format,format);
        let mut stale=q.clone();stale.tree_id.push_str("-stale");expect_failure(&mut c,stale,ErrorCode::StaleContext);
        q.selected_path_key=first.associated.as_ref().unwrap().entries.iter()
            .find(|e|e.branch=="refs/heads/receipt-linked").unwrap().path_key.clone();
        expect_failure(&mut c,q.clone(),ErrorCode::InvalidRequest);
        q.trust_selected=true;
        let selected=compare_opt_in(&mut c,&q,&linked);
        assert!(selected.linked);assert_eq!(selected.tree_id,first.tree_id);
        assert_ne!(selected.observed_tree_id,first.observed_tree_id);assert_ne!(selected.index_path,first.index_path);
        assert_eq!(selected.common_dir,first.common_dir);assert_eq!(selected.object_dir,first.object_dir);
        assert_eq!(selected.ref_storage,first.ref_storage);assert_eq!(selected.selected_path_key,q.selected_path_key);
        let receipt_wire=selected.probe_receipt.as_ref().unwrap().encode_to_vec();
        assert!(!receipt_wire.windows(b"fixture-token".len()).any(|b|b==b"fixture-token"));
        assert!(matches!(c.call(Action::History(History{tree_id:repo.tree_id,scope:String::new(),offset:0,limit:10,index_id:0})),Reply::History(_)));
        c.close_cleanly();assert_eq!(seal(main.path()),before);assert_eq!(seal(&linked),linked_before);
        let bare=TempDir::new().unwrap();
        git(bare.path(),&["init","-q","--template=","--bare","-b","main",&format!("--object-format={format}")]);
        let bare_before=seal(bare.path());
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(bare.path(),true)else{panic!("bare fixture")};
        let v=compare_opt_in(&mut c,&query(repo.tree_id,false),bare.path());
        assert!(v.bare);assert_eq!(v.object_format,format);c.close_cleanly();assert_eq!(seal(bare.path()),bare_before);
    }
}

#[cfg(target_os="linux")]
#[test]
fn repository_structure_receipt_actual_unrepresentable_optional_and_required_native_failure(){
    use std::ffi::OsStr;
    use std::os::unix::{ffi::OsStrExt,fs::symlink};
    for format in ["sha1","sha256"]{
        let main=workspace_fixture(format);let p=main.path();
        fs::write(p.join("source"),b"base\n").unwrap();git(p,&["add","source"]);git(p,&["commit","-qm","base"]);
        let git_dir=p.join(".git");let physical=OsStr::from_bytes(b"fixture-objects-\xff");
        fs::rename(git_dir.join("objects"),git_dir.join(physical)).unwrap();
        symlink(physical,git_dir.join("objects")).unwrap();
        assert_eq!(git_dir.join("objects").canonicalize().unwrap().file_name().unwrap(),physical);
        assert_eq!(git(p,&["cat-file","-t","HEAD"]),b"commit\n");
        let before=seal(p);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(p,true)else{panic!("trusted fixture")};
        let q=query(repo.tree_id,false);
        let v=compare_opt_in(&mut c,&q,p);assert!(v.object_dir.is_empty());
        let object_rows=v.probe_receipt.as_ref().unwrap().observations.iter().filter(|r|r.kind==Kind::Objects as i32).collect::<Vec<_>>();
        assert_eq!(object_rows.len(),2);
        assert!(object_rows.iter().all(|r|r.has_exit_code&&r.exit_code==0&&r.value==Value::UnknownUnverified as i32&&r.literal_stdout.is_empty()));
        assert_eq!(seal(p),before);
        // Only the harness moves its own disposable metadata. The product must
        // return a whole-query error, not a partial successful receipt.
        let parked=p.join(".fixture-detached-git");fs::rename(&git_dir,&parked).unwrap();
        let parked_before=seal(p);assert!(!native(p,&["rev-parse","--absolute-git-dir"]).status.success());
        expect_failure(&mut c,q.clone(),ErrorCode::GitFailed);assert_eq!(seal(p),parked_before);
        fs::rename(&parked,&git_dir).unwrap();
        assert_eq!(compare_opt_in(&mut c,&q,p),v);
        c.close_cleanly();assert_eq!(seal(p),before);
    }
}
