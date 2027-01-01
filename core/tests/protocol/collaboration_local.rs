use super::*;
use gitdock_core::pb::{CollaborationLocalQuery,MissingObjectObservationState,SnapshotExportQuery,WorktreeAddReviewQuery,WorktreeOpenQuery,WorktreeListQuery};
fn input_git(dir:&Path,args:&[&str],input:&[u8])->Vec<u8>{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let mut p=cmd.current_dir(dir).args(args).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(input).unwrap();let out=p.wait_with_output().unwrap();assert!(out.status.success());out.stdout
}
// The app returns a native filesystem path for file reads; an independent
// Git CLI assertion uses Git for Windows' conventional path spelling.
fn fixture_git_path(path:&Path)->String{
    let text=path.to_str().unwrap();
    #[cfg(windows)]
    {if let Some(rest)=text.strip_prefix(r"\\?\UNC\"){return format!("//{}",rest.replace('\\',"/"));}
     return text.strip_prefix(r"\\?\").unwrap_or(text).replace('\\',"/");}
    #[cfg(not(windows))]
    text.to_owned()
}
#[test]
fn private_bundle_zip_and_worktree_registration_actual_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();
        std::fs::write(root.join("a"),b"committed").unwrap();git(root,&["add","a"]);git(root,&["commit","-qm","base"]);
        let initial=oid(root);std::fs::write(root.join("a"),b"second").unwrap();git(root,&["add","a"]);git(root,&["commit","-qm","second"]);let head=oid(root);
        git(root,&["tag","v1"]);git(root,&["branch","other"]);std::fs::write(root.join("a"),b"live unrelated").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};
        let before=snapshot(root);
        let target=TempDir::new().unwrap();let target_root=target.path().canonicalize().unwrap();
        // The product deliberately refuses an alias of the target parent.
        // Normalize the generated temp fixture, including Windows 8.3 paths.
        let absent=target_root.join("new-worktree");
        let request=|path:&Path|Action::WorktreeAddReview(WorktreeAddReviewQuery{tree_id:repo.tree_id.clone(),revision:"HEAD".into(),branch:"candidate/preflight".into(),new_branch:true,confirm_private:true,target_directory:path.to_str().unwrap().into(),inspect_target:true,..Default::default()});
        let v=match c.call(request(&absent)){Reply::WorktreeAddReview(v)=>v,Reply::Failure(f)=>panic!("target absent code={} {}",f.code,f.message),_=>panic!("target absent unexpected reply")};assert_eq!(v.target_state,"absent");assert_eq!(v.status,"private_registered_no_checkout");assert!(!absent.exists());
        let empty=target_root.join("empty");std::fs::create_dir(&empty).unwrap();
        let Reply::WorktreeAddReview(v)=c.call(request(&empty))else{panic!("target empty")};assert_eq!(v.target_state,"empty");assert_eq!(v.status,"private_registered_no_checkout");assert!(std::fs::read_dir(&empty).unwrap().next().is_none());
        std::fs::write(empty.join("do-not-touch"),b"keep").unwrap();let Reply::WorktreeAddReview(v)=c.call(request(&empty))else{panic!("target occupied")};assert_eq!(v.target_state,"blocked_nonempty");assert_eq!(v.status,"target_blocked");assert_eq!(std::fs::read(empty.join("do-not-touch")).unwrap(),b"keep");
        let file=target_root.join("file");std::fs::write(&file,b"unchanged").unwrap();let Reply::WorktreeAddReview(v)=c.call(request(&file))else{panic!("target file")};assert_eq!(v.target_state,"blocked_not_plain_directory");assert_eq!(std::fs::read(&file).unwrap(),b"unchanged");
        assert!(matches!(c.call(request(&root.join("overlap"))),Reply::Failure(_)));
        #[cfg(unix)] {
            let link=target_root.join("alias");std::os::unix::fs::symlink(&empty,&link).unwrap();let Reply::WorktreeAddReview(v)=c.call(request(&link))else{panic!("target symlink")};assert_eq!(v.status,"target_blocked");
            let parent_alias=target_root.join("parent-alias");std::os::unix::fs::symlink(&target_root,&parent_alias).unwrap();
            assert!(matches!(c.call(request(&parent_alias.join("refused"))),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        }
        let wt=|branch:&str,new_branch|Action::WorktreeAddReview(WorktreeAddReviewQuery{tree_id:repo.tree_id.clone(),revision:if new_branch{"HEAD".into()}else{String::new()},branch:branch.into(),new_branch,lock_after:true,confirm_private:true,..Default::default()});
        let Reply::WorktreeAddReview(v)=c.call(wt("candidate/new",true))else{panic!("private worktree")};
        assert_eq!(v.status,"private_registered_no_checkout");assert_eq!(v.oid,head);assert!(v.locked&&v.private_only);
        let Reply::WorktreeAddReview(v)=c.call(wt("main",false))else{panic!("occupied")};assert_eq!(v.status,"current_branch_occupied");
        let Reply::WorktreeAddReview(v)=c.call(wt("other",true))else{panic!("exists")};assert_eq!(v.status,"branch_exists");
        let cap=c.call(Action::StorageCapability(gitdock_core::pb::StorageCapabilityQuery{tree_id:repo.tree_id.clone(),kind:gitdock_core::pb::StorageComponentKind::UploadArchive as i32,listener_port:0}));
        let Reply::StorageCapability(cap)=cap else{panic!("actual local-only archive capability diagnostic")};
        assert_eq!(cap.tree_id,repo.tree_id);assert_eq!(cap.command,"upload-archive");assert!(cap.checked&&!cap.history_collected);assert_eq!(cap.listener_port,0);assert!(!cap.ipv4_observed&&!cap.ipv6_observed);assert_eq!((cap.ipv4_listening,cap.ipv6_listening),(0,0));assert_eq!(before,snapshot(root));
        let export=|mode:&str,name:&str|SnapshotExportQuery{tree_id:repo.tree_id.clone(),mode:mode.into(),file_name:name.into(),confirm_private:true,..Default::default()};
        let Reply::SnapshotExport(v)=c.call(Action::SnapshotExport(SnapshotExportQuery{revision:"refs/tags/v1".into(),prefix:"export/".into(),..export("zip","out.zip")}))else{panic!("private ZIP")};
        assert!(v.verified&&v.private_only);assert_eq!(v.resolved_oid,head);assert_eq!(v.archive_paths,["export/","export/a"]);
        let zip=PathBuf::from(v.output_path);let data=std::fs::read(&zip).unwrap();assert!(data.windows(6).any(|w|w==b"second"));assert!(!data.windows(14).any(|w|w==b"live unrelated"));
        let Reply::SnapshotExport(v)=c.call(Action::SnapshotExport(SnapshotExportQuery{all_refs:true,..export("bundle","all.bundle")}))else{panic!("full bundle")};
        assert!(v.verified);assert!(v.refs.contains(&"refs/heads/main".into())&&v.refs.contains(&"refs/tags/v1".into()));
        let bundle=PathBuf::from(v.output_path);
        let arg=fixture_git_path(&bundle);let verify=git(root,&["bundle","list-heads",&arg]);assert!(String::from_utf8(verify).unwrap().contains(&head));
        let Reply::SnapshotExport(v)=c.call(Action::SnapshotExport(SnapshotExportQuery{revision:"refs/heads/main".into(),from_revision:initial.clone(),..export("bundle","incremental.bundle")}))else{panic!("incremental bundle")};
        assert!(v.verified);assert!(v.prerequisites.contains(&initial));let inc=PathBuf::from(v.output_path);
        assert!(matches!(c.call(Action::SnapshotExport(SnapshotExportQuery{external_destination:true,all_refs:true,..export("bundle","all.bundle")})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::SnapshotExport(SnapshotExportQuery{revision:"HEAD".into(),prefix:"../".into(),..export("zip","bad.zip")})),Reply::Failure(_)));
        assert_eq!(before,snapshot(root));c.close_cleanly();assert!(!zip.exists()&&!bundle.exists()&&!inc.exists());
    }
}
#[cfg(target_os="linux")]
#[test]
fn selected_recursive_embedded_gitlink_local_preflight_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();let module=root.join("selected");let nested=module.join("nested");
        fn init_module(path:&Path,fmt:&str){
            std::fs::create_dir(path).unwrap();git(path,&["init","-q","--template=","--ref-format=files","-b","main",&format!("--object-format={fmt}")]);
            git(path,&["config","user.name","Fixture"]);git(path,&["config","user.email","fixture@example.invalid"]);git(path,&["config","core.autocrlf","false"]);git(path,&["config","commit.gpgsign","false"]);
        }
        init_module(&module,fmt);init_module(&nested,fmt);
        std::fs::write(nested.join("leaf.txt"),b"committed leaf\n").unwrap();git(&nested,&["add","--","leaf.txt"]);git(&nested,&["commit","-qm","nested base"]);let nested_head=oid(&nested);
        std::fs::write(module.join("module.txt"),b"committed module\n").unwrap();std::fs::write(module.join(".gitmodules"),b"[submodule \"nested\"]\npath = nested\nurl = ./fixture-only\n").unwrap();
        git(&module,&["add","--","module.txt",".gitmodules"]);input_git(&module,&["update-index","--index-info"],format!("160000 {nested_head}\tnested\n").as_bytes());git(&module,&["commit","-qm","module base"]);let module_head=oid(&module);
        std::fs::write(root.join(".gitmodules"),b"[submodule \"selected\"]\npath = selected\nurl = ./fixture-only\n[submodule \"unselected\"]\npath = unselected\nurl = ./not-used\n").unwrap();
        git(root,&["add","--",".gitmodules"]);input_git(root,&["update-index","--index-info"],format!("160000 {module_head}\tselected\n160000 {module_head}\tunselected\n").as_bytes());git(root,&["commit","-qm","parent records"]);let parent_head=oid(root);
        assert!(String::from_utf8(git(root,&["ls-tree","HEAD","selected"])).unwrap().contains(&module_head));assert!(String::from_utf8(git(&module,&["ls-tree","HEAD","nested"])).unwrap().contains(&nested_head));
        // Independent fixture writes only. Source starts with staged and
        // live differences and an unrelated parent edit.
        std::fs::write(module.join("module.txt"),b"staged module edit\n").unwrap();git(&module,&["add","--","module.txt"]);
        std::fs::write(nested.join("leaf.txt"),b"uncommitted leaf edit\n").unwrap();std::fs::write(root.join("unrelated.txt"),b"unrelated source edit\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open parent")};let before=snapshot(root);
        let make=|observe|CollaborationLocalQuery{tree_id:repo.tree_id.clone(),screen:54,revision:"HEAD".into(),path_key:b"selected".to_vec(),recursive:true,observe_recursive_local:observe,..Default::default()};
        let call=|c:&mut Client,q|match c.call(Action::CollaborationLocal(q)){Reply::CollaborationLocal(v)=>v,Reply::Failure(f)=>panic!("recursive local code={} {}",f.code,f.message),_=>panic!("unexpected recursive local reply")};
        let old=call(&mut c,make(false));assert_eq!(old.status,"recorded_gitlink_only");assert!(!old.recursive_local_observed&&old.rows.len()==1&&old.rows[0].local_head_oid.is_empty());
        let actual=call(&mut c,make(true));assert!(actual.recursive_local_observed&&!actual.truncated);assert_eq!(actual.status,"recursive_local_preflight");assert_eq!(actual.resolved_oid,parent_head);assert_eq!(actual.total,2);
        let a=&actual.rows[0];let b=&actual.rows[1];assert_eq!(a.path_key,b"selected");assert_eq!(b.path_key,b"selected/nested");
        assert_eq!((a.oid.as_str(),a.local_head_oid.as_str()),(module_head.as_str(),module_head.as_str()));assert_eq!((b.oid.as_str(),b.local_head_oid.as_str()),(nested_head.as_str(),nested_head.as_str()));
        assert_eq!(a.local_observation,"head_matches_recorded");assert_eq!(a.staged_observation,"index_inventory_differs_head");assert_eq!(b.local_observation,"head_matches_recorded");assert_eq!(b.staged_observation,"index_inventory_matches_head");assert_eq!(b.working_observation,"tracked_raw_difference");assert_unchanged(&before,root);
        let mut denied=make(true);denied.initialize=true;assert!(matches!(c.call(Action::CollaborationLocal(denied)),Reply::Failure(_)));assert_unchanged(&before,root);
        let parked=d.path().join("nested-fixture-parked");std::fs::rename(&nested,&parked).unwrap();let outside=TempDir::new().unwrap();let external=outside.path().join("canary");std::fs::write(&external,b"unrelated canary").unwrap();std::os::unix::fs::symlink(&external,&nested).unwrap();
        let symlink_before=snapshot(root);let refused=call(&mut c,make(true));assert_eq!(refused.rows.len(),2);assert_eq!(refused.rows[1].local_observation,"unavailable_or_unsafe");assert!(refused.rows[1].local_head_oid.is_empty()&&refused.rows[1].working_observation=="unknown");assert_eq!(std::fs::read_link(&nested).unwrap(),external);assert_eq!(std::fs::read(&external).unwrap(),b"unrelated canary");assert_unchanged(&symlink_before,root);
        std::fs::remove_file(&nested).unwrap();std::fs::rename(&parked,&nested).unwrap();assert_unchanged(&before,root);
        use std::os::unix::fs::PermissionsExt;
        let head_file=nested.join(".git/HEAD");let original_mode=std::fs::metadata(&head_file).unwrap().permissions();
        std::fs::set_permissions(&head_file,std::fs::Permissions::from_mode(0o666)).unwrap();let shared=snapshot(root);
        let refused=call(&mut c,make(true));assert_eq!(refused.rows.len(),2);assert_eq!(refused.rows[1].local_observation,"unavailable_or_unsafe");assert!(refused.rows[1].local_head_oid.is_empty());
        assert_eq!(std::fs::metadata(&head_file).unwrap().permissions().mode()&0o777,0o666);assert_unchanged(&shared,root);std::fs::set_permissions(&head_file,original_mode).unwrap();assert_unchanged(&before,root);
        // A tiny compressed but oversized decoded orphan is refused before
        // native fsck. Only the independent disposable fixture adds/removes it.
        let big=String::from_utf8(input_git(&nested,&["hash-object","-w","--stdin"],&vec![b'a';600*1024])).unwrap().trim().to_owned();
        let fanout=nested.join(".git/objects").join(&big[..2]);let object=fanout.join(&big[2..]);assert!(!before.contains_key(object.strip_prefix(root).unwrap()));assert!(std::fs::metadata(&object).unwrap().len()<64*1024);
        let oversized=snapshot(root);assert!(matches!(c.call(Action::CollaborationLocal(make(true))),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));assert_unchanged(&oversized,root);
        std::fs::remove_file(&object).unwrap();if !before.contains_key(fanout.strip_prefix(root).unwrap()){std::fs::remove_dir(&fanout).unwrap();}assert_unchanged(&before,root);
        git(&nested,&["commit","--allow-empty","-qm","independent new nested HEAD"]);let advanced=oid(&nested);assert_ne!(advanced,nested_head);let changed=snapshot(root);
        let actual=call(&mut c,make(true));assert_eq!(actual.rows[1].oid,nested_head);assert_eq!(actual.rows[1].local_head_oid,advanced);assert_eq!(actual.rows[1].local_observation,"head_differs_recorded");assert_unchanged(&changed,root);
        git(&nested,&["rm","--cached","-q","--","leaf.txt"]);git(&nested,&["commit","-qm","no tracked regular files"]);assert_eq!(std::fs::read(nested.join("leaf.txt")).unwrap(),b"uncommitted leaf edit\n");let empty_head=oid(&nested);let changed=snapshot(root);
        let actual=call(&mut c,make(true));assert_eq!(actual.rows[1].local_head_oid,empty_head);assert_eq!(actual.rows[1].staged_observation,"index_inventory_matches_head");assert_eq!(actual.rows[1].working_observation,"unknown");assert_unchanged(&changed,root);
        git(root,&["commit","--allow-empty","-qm","independent stale parent HEAD"]);let changed=snapshot(root);assert!(matches!(c.call(Action::CollaborationLocal(make(true))),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,root);
    }
}

#[test]
fn local_sparse_gitlink_lfs_and_missing_estimate_actual_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();
        for dir in ["src","docs","other"]{std::fs::create_dir(root.join(dir)).unwrap();std::fs::write(root.join(dir).join("f"),dir.as_bytes()).unwrap();}
        std::fs::write(root.join("root.txt"),b"root").unwrap();git(root,&["add","."]);git(root,&["commit","-qm","base"]);let prior=oid(root);
        let hash="a".repeat(64);let literal=format!("version https://git-lfs.github.com/spec/v1\noid sha256:{hash}\nsize 6\n").into_bytes();std::fs::write(root.join("pointer"),&literal).unwrap();
        std::fs::write(root.join(".gitmodules"),b"[submodule \"focus\"]\n path = libs/focus\n url = https://user:secret@example.invalid/proj\n").unwrap();
        std::fs::write(root.join(".gitattributes"),b"pointer filter=lfs
root.txt filter=private-hidden-value
").unwrap();
        // Build the intended immutable literal pointer, not the output of
        // any machine's Git LFS/clean/text conversion. Native write and read
        // here occur only in the disposable test fixture.
        let blob=String::from_utf8(git(root,&["hash-object","--no-filters","-w","--","pointer"])).unwrap().trim().to_owned();
        assert_eq!(git(root,&["cat-file","blob",&blob]),literal,"native fixture literal blob readback {fmt}");
        git(root,&["add","--",".gitmodules",".gitattributes"]);input_git(root,&["update-index","--index-info"],format!("100644 {blob}\tpointer\n160000 {prior}\tlibs/focus\n").as_bytes());git(root,&["commit","-qm","pointers"]);
        let tip=oid(root);assert_eq!(String::from_utf8(git(root,&["rev-parse","HEAD:pointer"])).unwrap().trim(),blob);assert_eq!(git(root,&["cat-file","blob","HEAD:pointer"]),literal);
        let source=format!("--source={tip}");assert_eq!(git(root,&["check-attr",&source,"-z","filter","--","pointer"]),b"pointer\0filter\0lfs\0","native committed attribute oracle {fmt}");
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};
        let q=|screen|CollaborationLocalQuery{tree_id:repo.tree_id.clone(),screen,revision:"HEAD".into(),..Default::default()};
        // A working copy attribute override must not affect fixed commit.
        std::fs::write(root.join(".gitattributes"),b"pointer -filter
").unwrap();
        let before=snapshot(root);
        let Reply::CollaborationLocal(v)=c.call(Action::CollaborationLocal(CollaborationLocalQuery{path_key:b"libs/focus".to_vec(),recursive:true,initialize:true,..q(54)}))else{panic!("module")};
        assert_eq!(v.status,"recorded_gitlink_only");assert_eq!(v.rows[0].oid,prior);assert_eq!(v.transport,"https");
        let Reply::CollaborationLocal(v)=c.call(Action::CollaborationLocal(CollaborationLocalQuery{rules:vec!["src".into(),"docs".into()],cone:true,..q(55)}))else{panic!("sparse")};
        assert_eq!(v.status,"immutable_rule_preview");assert_eq!(v.rows.iter().find(|r|r.path_key==b"src/f").unwrap().state,"included");assert_eq!(v.rows.iter().find(|r|r.path_key==b"root.txt").unwrap().state,"included");assert_eq!(v.rows.iter().find(|r|r.path_key==b"other/f").unwrap().state,"excluded_not_deleted");
        let v=match c.call(Action::CollaborationLocal(CollaborationLocalQuery{path_key:b"pointer".to_vec(),..q(57)})){Reply::CollaborationLocal(v)=>v,Reply::Failure(f)=>panic!("pointer {fmt}: code={} {}",f.code,f.message),_=>panic!("pointer {fmt}: unexpected reply")};
        assert_eq!(v.status,"pointer");assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].oid,blob);assert_eq!(v.pointer_hash,hash);assert!(!v.lfs_catalog_listed||v.lfs_catalog_known);assert_eq!(v.pointer_size,6);assert_eq!(v.local_object_state,"missing");assert_eq!(v.committed_filter,"lfs");
        let other=match c.call(Action::CollaborationLocal(CollaborationLocalQuery{path_key:b"root.txt".to_vec(),..q(57)})){Reply::CollaborationLocal(v)=>v,Reply::Failure(f)=>panic!("other committed attr {fmt}: code={} {}",f.code,f.message),_=>panic!("other attr unexpected reply")};assert_eq!(other.committed_filter,"other_hidden");assert!(!format!("{other:?}").contains("private-hidden-value"));
        let Reply::CollaborationLocal(v)=c.call(Action::CollaborationLocal(CollaborationLocalQuery{batch_size:500,..q(56)}))else{panic!("missing estimate")};
        assert_eq!(v.status,"not_confirmed_partial_clone");assert_eq!(v.total,0);assert!(v.previous_missing_observations.is_empty());
        assert!(matches!(c.call(Action::CollaborationLocal(CollaborationLocalQuery{rules:vec!["../bad".into()],cone:true,..q(55)})),Reply::Failure(_)));
        assert_eq!(before,snapshot(root));
        let lfs=root.join(".git/lfs/objects/aa/aa");std::fs::create_dir_all(&lfs).unwrap();std::fs::write(lfs.join(&hash),b"abcdef").unwrap();
        let v=match c.call(Action::CollaborationLocal(CollaborationLocalQuery{path_key:b"pointer".to_vec(),..q(57)})){Reply::CollaborationLocal(v)=>v,Reply::Failure(f)=>panic!("pointer available {fmt}: code={} {}",f.code,f.message),_=>panic!("pointer available unexpected reply")};assert_eq!(v.local_object_state,"present_size_only");assert_eq!(v.rows[0].oid,blob);
        let object=String::from_utf8(git(root,&["rev-parse","HEAD:other/f"])).unwrap().trim().to_owned();
        let loose=root.join(".git/objects").join(&object[..2]).join(&object[2..]);let saved=std::fs::read(&loose).unwrap();let saved_mode=std::fs::metadata(&loose).unwrap().permissions();std::fs::remove_file(&loose).unwrap();
        let outside=String::from_utf8(input_git(root,&["hash-object","-w","--stdin"],b"unreachable GD056 header observation fixture\n")).unwrap().trim().to_owned();
        assert_ne!(outside,object);
        git(root,&["config","remote.origin.promisor","true"]);
        let before=snapshot(root);let Reply::CollaborationLocal(v)=c.call(Action::CollaborationLocal(CollaborationLocalQuery{batch_size:500,..q(56)}))else{panic!("missing object")};
        assert_eq!(v.status,"local_missing_estimate");assert_eq!(v.total,1);assert_eq!(v.rows[0].oid,object);assert!(v.previous_missing_observations.is_empty());assert_eq!(before,snapshot(root));
        // GD056 controlled local observation only. The disposable fixture
        // independently removes another loose object and restores just the
        // first original byte-identical object; the product never writes.
        let second=String::from_utf8(git(root,&["rev-parse","HEAD:docs/f"])).unwrap().trim().to_owned();
        assert_ne!(second,object);assert_ne!(second,outside);
        let loose_second=root.join(".git/objects").join(&second[..2]).join(&second[2..]);assert!(loose_second.is_file());std::fs::remove_file(&loose_second).unwrap();
        let fixed=CollaborationLocalQuery{revision:tip.clone(),batch_size:500,..q(56)};
        let mut both=vec![object.clone(),second.clone()];both.sort();
        let absent=snapshot(root);let Reply::CollaborationLocal(first)=c.call(Action::CollaborationLocal(fixed.clone()))else{panic!("two missing objects")};
        assert_eq!(first.status,"local_missing_estimate");assert_eq!(first.total,2);assert!(!first.truncated&&first.previous_missing_observations.is_empty());
        assert_eq!(first.rows.iter().map(|r|r.oid.clone()).collect::<Vec<_>>(),both);assert_unchanged(&absent,root);
        {let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(&loose).unwrap();f.write_all(&saved).unwrap();}
        std::fs::set_permissions(&loose,saved_mode).unwrap();assert_eq!(std::fs::read(&loose).unwrap(),saved);
        let mut expected=absent.clone();expected.insert(loose.strip_prefix(root).unwrap().to_owned(),Some(saved));assert_unchanged(&expected,root);
        // Independent native read-only oracle rejects all transport; the
        // outside-graph ID really is local but must not enter the app probe.
        let check=|args:&[&str]|{let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
            let o=cmd.current_dir(root).args(["--no-replace-objects","-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_ALLOW_PROTOCOL","").env("GIT_NO_LAZY_FETCH","1").env("GIT_OPTIONAL_LOCKS","0").env("GIT_TERMINAL_PROMPT","0").output().unwrap();assert!(o.status.success()&&o.stderr.is_empty());o.stdout};
        assert_eq!(check(&["cat-file","-t",&object]),b"blob\n");assert_eq!(check(&["cat-file","-t",&outside]),b"blob\n");
        let graph=String::from_utf8(check(&["rev-list","--objects","--no-object-names","--missing=print",&tip])).unwrap();
        assert!(graph.lines().any(|id|id==object)&&graph.lines().any(|id|id==format!("?{second}"))&&!graph.lines().any(|id|id==outside||id==format!("?{outside}")));
        let prior_ids={let mut ids=both.clone();ids.push(outside.clone());ids.sort();ids};
        let query=CollaborationLocalQuery{previous_missing_oids:prior_ids.clone(),..fixed.clone()};
        let Reply::CollaborationLocal(v)=c.call(Action::CollaborationLocal(query.clone()))else{panic!("GD056 actual prior local observation")};
        assert_eq!(v.status,"local_missing_estimate");assert_eq!(v.resolved_oid,tip);assert_eq!(v.total,1);assert!(!v.truncated&&v.rows.len()==1);assert_eq!(v.rows[0].oid,second);assert_eq!(v.previous_missing_observations.len(),3);
        for(sample,id)in v.previous_missing_observations.iter().zip(&prior_ids){
            assert_eq!(&sample.oid,id);
            let expected_state=if *id==object{MissingObjectObservationState::LocalHeaderPresent}else if *id==second{MissingObjectObservationState::MissingLocal}else{assert_eq!(*id,outside);MissingObjectObservationState::NotObserved};
            assert_eq!(sample.state,expected_state as i32);
        }
        assert_unchanged(&expected,root);assert_eq!(check(&["rev-parse","--verify","HEAD"]).strip_suffix(b"\n").unwrap(),tip.as_bytes());
        for invalid_ids in [vec![object.clone(),object.clone()],{let mut v=both.clone();v.reverse();v},vec!["0".repeat(object.len())],vec!["a".repeat(object.len()-1)],vec!["A".repeat(object.len())],vec![object.clone();201]]{
            assert!(matches!(c.call(Action::CollaborationLocal(CollaborationLocalQuery{previous_missing_oids:invalid_ids,..fixed.clone()})),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
            assert_unchanged(&expected,root);
        }
        for invalid_scope in [CollaborationLocalQuery{screen:55,..query.clone()},CollaborationLocalQuery{revision:"HEAD".into(),..query.clone()},CollaborationLocalQuery{from_revision:prior.clone(),..query.clone()},CollaborationLocalQuery{boundary:true,..query.clone()},CollaborationLocalQuery{sparse_only:true,..query.clone()},CollaborationLocalQuery{batch_size:1,..query.clone()}]{
            assert!(matches!(c.call(Action::CollaborationLocal(invalid_scope)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));assert_unchanged(&expected,root);
        }
        // Only this disposable fixture edits direct config bytes. A
        // contradictory marker and ambiguous or changed object format must
        // fail without touching refs, objects, index or dirty source.
        let config_path=root.join(".git/config");let config_bytes=std::fs::read(&config_path).unwrap();
        let mut contradictory=config_bytes.clone();contradictory.extend_from_slice(b"\n[remote \"origin\"]\n\tpromisor = false\n");
        std::fs::write(&config_path,contradictory).unwrap();let conflict=snapshot(root);
        assert!(matches!(c.call(Action::CollaborationLocal(query.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));assert_unchanged(&conflict,root);
        std::fs::write(&config_path,&config_bytes).unwrap();assert_unchanged(&expected,root);
        let mut duplicate_format=config_bytes.clone();duplicate_format.extend_from_slice(format!("\n[core]\n\trepositoryformatversion = {}\n",if fmt=="sha1"{0}else{1}).as_bytes());
        std::fs::write(&config_path,duplicate_format).unwrap();let ambiguous=snapshot(root);
        assert!(matches!(c.call(Action::CollaborationLocal(query.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&ambiguous,root);
        std::fs::write(&config_path,&config_bytes).unwrap();assert_unchanged(&expected,root);
        let other_format=if fmt=="sha1"{"sha256"}else{"sha1"};
        let format_drift=format!("[core]\n\trepositoryformatversion = 1\n\tbare = false\n[extensions]\n\tobjectformat = {other_format}\n[remote \"origin\"]\n\tpromisor = true\n");
        std::fs::write(&config_path,format_drift).unwrap();let changed_format=snapshot(root);
        assert!(matches!(c.call(Action::CollaborationLocal(query.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed_format,root);
        std::fs::write(&config_path,&config_bytes).unwrap();assert_unchanged(&expected,root);
        check(&["config","remote.origin.promisor","false"]);let no_promisor=snapshot(root);
        assert!(matches!(c.call(Action::CollaborationLocal(query.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));assert_unchanged(&no_promisor,root);
        check(&["config","remote.origin.promisor","true"]);
        // Exact previous-opened HEAD is no longer current. Only this
        // independent disposable fixture changes the reference.
        check(&["update-ref","refs/heads/main",&prior,&tip]);let drift=snapshot(root);
        assert!(matches!(c.call(Action::CollaborationLocal(query)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&drift,root);
        assert_eq!(std::fs::read(root.join(".gitattributes")).unwrap(),b"pointer -filter\n");
        assert_eq!(check(&["rev-parse","--verify","HEAD"]).strip_suffix(b"\n").unwrap(),prior.as_bytes());
    }
}
#[test]
fn exact_registered_worktree_switch_preserves_independent_indexes_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();let other=TempDir::new().unwrap();let path=other.path().join("linked");
        std::fs::write(root.join("f"),b"base").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
        git(root,&["worktree","add","-b","linked",path.to_str().unwrap(),"HEAD"]);
        std::fs::write(root.join("f"),b"main index").unwrap();git(root,&["add","f"]);
        std::fs::write(path.join("f"),b"linked index").unwrap();git(&path,&["add","f"]);
        let main_index=std::fs::read(root.join(".git/index")).unwrap();let linked_snapshot=snapshot(&path);let before=snapshot(root);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};
        let Reply::WorktreeList(list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:repo.tree_id.clone(),..Default::default()}))else{panic!("list")};
        let linked=list.entries.iter().find(|e|!e.current_path).unwrap();
        let mut q=WorktreeOpenQuery{tree_id:repo.tree_id.clone(),path_key:linked.path_key.clone(),trusted:false,..Default::default()};
        assert!(matches!(c.call(Action::WorktreeOpen(q.clone())),Reply::Failure(_)));q.trusted=true;
        git(root,&["worktree","lock",path.to_str().unwrap()]);
        assert!(matches!(c.call(Action::WorktreeOpen(q.clone())),Reply::Failure(_)));
        git(root,&["worktree","unlock",path.to_str().unwrap()]);
        let Reply::Repository(new)=c.call(Action::WorktreeOpen(q))else{panic!("linked switch")};
        assert_ne!(new.tree_id,repo.tree_id);assert_eq!(new.common_dir,repo.common_dir);assert_eq!(new.head_ref,"refs/heads/linked");
        assert_eq!(main_index,std::fs::read(root.join(".git/index")).unwrap());assert_eq!(linked_snapshot,snapshot(&path));assert_eq!(before,snapshot(root));
    }
}

#[cfg(unix)]
#[test]
fn target_occupancy_change_during_actual_private_worktree_is_rejected(){
    use std::os::unix::fs::PermissionsExt;
    let source=workspace_fixture("sha256");let root=source.path();
    std::fs::write(root.join("f"),b"base").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
    let controls=TempDir::new().unwrap();
    // The actual target proof rejects alias parents (macOS temp_dir may
    // spell /var/... although the physical directory is /private/var/...).
    // Pick the canonical generated fixture, as normal UI directory selection
    // does, so the test reaches the real native worktree-add race window.
    let controls_root=controls.path().canonicalize().unwrap();
    let marker=controls_root.join("started");let resume=controls_root.join("resume");
    let target=controls_root.join("target");std::fs::create_dir(&target).unwrap();
    let wrapper=controls_root.join("git-fixture");
    let script=format!(r#"#!/bin/sh
prev=""
for arg in "$@"; do
  if [ "$prev" = "worktree" ] && [ "$arg" = "add" ]; then
    : > '{}'
    n=0
    while [ ! -f '{}' ]; do
      n=$((n+1)); [ "$n" -lt 1000 ] || exit 77
      sleep 0.01
    done
    break
  fi
  prev="$arg"
done
exec "$DOCK_TEST_REAL_GIT" "$@"
"#,marker.display(),resume.display());
    std::fs::write(&wrapper,script).unwrap();std::fs::set_permissions(&wrapper,std::fs::Permissions::from_mode(0o700)).unwrap();
    let cache=TempDir::new().unwrap();let mut c=Client::in_temp(cache.path());
    assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:wrapper.to_str().unwrap().into()})),Reply::Hello(_)));
    let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};let before=snapshot(root);
    let id=c.send(Action::WorktreeAddReview(WorktreeAddReviewQuery{tree_id:repo.tree_id,revision:"HEAD".into(),branch:"new-worktree".into(),new_branch:true,confirm_private:true,target_directory:target.to_str().unwrap().into(),inspect_target:true,..Default::default()}));
    let start=std::time::Instant::now();while !marker.exists(){assert!(start.elapsed()<std::time::Duration::from_secs(10),"private native add not reached");std::thread::sleep(std::time::Duration::from_millis(10));}
    std::fs::write(target.join("external-file"),b"retain").unwrap();std::fs::write(&resume,b"go").unwrap();
    let response=c.receive();assert_eq!(response.request_id,id);
    assert!(matches!(response.result,Some(Reply::Failure(f))if f.code==ErrorCode::StaleContext as i32));
    assert_eq!(std::fs::read(target.join("external-file")).unwrap(),b"retain");assert_eq!(before,snapshot(root));
}

#[test]
fn sparse_explicit_staged_rule_exception_scope_is_bounded_both_formats(){
    use gitdock_core::pb::{SparseIndexMembership,StagedChangeKind};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();
        for folder in ["src","docs"]{std::fs::create_dir(root.join(folder)).unwrap();}
        for path in ["src/keep","docs/change","docs/dirty"]{std::fs::write(root.join(path),b"base").unwrap();}
        git(root,&["add","--","src","docs"]);git(root,&["commit","-qm","fixed"]);
        for path in ["src/keep","docs/change","docs/new","docs/dirty","docs/untracked"]{std::fs::write(root.join(path),b"change").unwrap();}
        git(root,&["add","--","src/keep","docs/change","docs/new"]);
        let head=oid(root);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};
        let q=CollaborationLocalQuery{screen:55,tree_id:repo.tree_id.clone(),revision:head.clone(),rules:vec!["src".into()],cone:true,observe_sparse_index:true,..Default::default()};
        let rules=TempDir::new().unwrap();let rule_file=rules.path().join("rules");std::fs::write(&rule_file,b"src\n").unwrap();
        let rule_arg=format!("--rules-file={}",fixture_git_path(&rule_file));
        let before=snapshot(root);
        assert_eq!(git(root,&["diff","--cached","--name-status","-z","--no-renames","HEAD","--"]),b"M\0docs/change\0A\0docs/new\0M\0src/keep\0");
        assert_eq!(input_git(root,&["sparse-checkout","check-rules","-z","--cone",&rule_arg],b"docs/change\0docs/new\0src/keep\0"),b"src/keep\0");
        let observed=|c:&mut Client,q:CollaborationLocalQuery|match c.call(Action::CollaborationLocal(q)){Reply::CollaborationLocal(v)=>v,Reply::Failure(f)=>panic!("sparse {fmt}: {} {}",f.code,f.message),_=>panic!("sparse reply")};
        let v=observed(&mut c,q.clone());assert_eq!(v.status,"immutable_rule_preview");assert!(!v.truncated);let review=v.sparse_index_review.unwrap();assert_eq!(review.selection,Some(q.clone()));assert_eq!(review.changes.len(),3);
        for (path,kind,membership) in [(b"docs/change".as_slice(),StagedChangeKind::StagedModified,SparseIndexMembership::SparseIndexExcluded),(b"docs/new".as_slice(),StagedChangeKind::StagedAdded,SparseIndexMembership::SparseIndexExcluded),(b"src/keep".as_slice(),StagedChangeKind::StagedModified,SparseIndexMembership::SparseIndexIncluded)]{
            let row=review.changes.iter().find(|r|r.path_key==path).unwrap();assert_eq!(row.kind,kind as i32);assert_eq!(row.membership,membership as i32);
        }
        assert_eq!(before,snapshot(root));
        for invalid in [CollaborationLocalQuery{revision:"HEAD".into(),..q.clone()},CollaborationLocalQuery{screen:56,..q.clone()},CollaborationLocalQuery{recursive:true,..q.clone()}]{
            assert!(matches!(c.call(Action::CollaborationLocal(invalid)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        let lock=root.join(".git/index.lock");std::fs::write(&lock,b"fixture lock").unwrap();let locked=snapshot(root);
        assert!(matches!(c.call(Action::CollaborationLocal(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        let committed=observed(&mut c,CollaborationLocalQuery{observe_sparse_index:false,..q.clone()});assert!(committed.sparse_index_review.is_none());assert!(committed.rows.iter().all(|r|r.path_key!=b"docs/new"));
        assert_eq!(locked,snapshot(root));std::fs::remove_file(lock).unwrap();assert_eq!(before,snapshot(root));
        git(root,&["add","--","docs/dirty"]);let changed=snapshot(root);
        let fresh=observed(&mut c,q.clone()).sparse_index_review.unwrap();assert_ne!(fresh.physical_snapshot_id,review.physical_snapshot_id);assert_eq!(fresh.changes.len(),4);assert!(fresh.changes.iter().any(|r|r.path_key==b"docs/dirty"));assert_eq!(changed,snapshot(root));
        git(root,&["commit","-qm","external actor advances selected HEAD"]);let advanced=snapshot(root);
        assert!(matches!(c.call(Action::CollaborationLocal(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_eq!(advanced,snapshot(root));
    }
}
