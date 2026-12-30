use super::*;
use gitdock_core::pb::{NativeHistorySplitQuery,NativeReplayQuery};

fn local_git_supports_native()->bool{
    let result=Command::new(executable()).arg("version").output().unwrap();
    cfg!(target_os="linux")&&String::from_utf8_lossy(&result.stdout).starts_with("git version 2.56.")
}
fn open_native(dir:&Path,cache:&Path)->(Client,String){let mut c=Client::in_temp(cache);c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};(c,repo.tree_id)}
fn source_has_object(dir:&Path,id:&str)->bool{
    let mut command=Command::new(executable());for (k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(k);}}
    command.current_dir(dir).args(["--no-replace-objects","cat-file","-e",id]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap().status.success()
}
#[test]
fn actual_native_split_and_replay_private_objects_both_formats_no_source_change(){
    let native=local_git_supports_native();
    for fmt in ["sha1","sha256"]{
        let repo=workspace_fixture(fmt);let dir=repo.path();let cache=TempDir::new().unwrap();git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        std::fs::write(dir.join("one file.txt"),b"one\nupdate HEAD not-a-plan PRIVATE-FIXTURE-REDACTION\n").unwrap();std::fs::write(dir.join("two.txt"),b"two\n").unwrap();git(dir,&["add","--","one file.txt","two.txt"]);git(dir,&["commit","-qm","split fixture"]);let tip=oid(dir);
        let (mut c,tree)=open_native(dir,cache.path());let before=snapshot(dir);
        let req=|paths|Action::NativeHistorySplit(NativeHistorySplitQuery{tree_id:tree.clone(),commit_oid:tip.clone(),selected_paths:paths});
        let result=c.call(req(vec![b"one file.txt".to_vec()]));
        if !native {assert!(matches!(result,Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));assert_eq!(before,snapshot(dir));continue;}
        let Reply::NativeHistorySplit(v)=result else{panic!("native split: {result:?}")};
        assert!(v.source_unchanged&&v.private_refs_unchanged&&v.ephemeral_objects);assert_eq!(v.parent_oid,base);assert_eq!(v.printed_ref,"HEAD");assert_eq!(v.printed_old_oid,tip);assert_eq!(v.printed_new_oid,v.second_oid);assert_eq!(v.observed_source_ref,"refs/heads/main");assert_eq!(v.first_paths,vec![b"one file.txt".to_vec()]);assert_eq!(v.second_paths,vec![b"two.txt".to_vec()]);assert_eq!(v.source_snapshot_sha256.len(),64);assert_ne!(v.first_oid,v.second_oid);assert_eq!(v.first_oid.len(),tip.len());assert_eq!(v.second_oid.len(),tip.len());
        assert!(!source_has_object(dir,&v.first_oid)&&!source_has_object(dir,&v.second_oid));assert!(!format!("{v:?}").contains("PRIVATE-FIXTURE-REDACTION"));assert_eq!(before,snapshot(dir));
        for paths in [vec![b"../outside".to_vec()],vec![b"one file.txt".to_vec(),b"one file.txt".to_vec()],vec![b"one file.txt".to_vec(),b"two.txt".to_vec()],vec![b"--all".to_vec()],vec![vec![0xff]],vec![b"missing.txt".to_vec()]]{assert!(matches!(c.call(req(paths)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));}
        // Source commits and branches below are created only in the test's disposable fixture.
        std::fs::write(dir.join("third.txt"),b"third\n").unwrap();git(dir,&["add","third.txt"]);git(dir,&["commit","-qm","third fixture"]);let end=oid(dir);
        git(dir,&["switch","-qc","onto",&base]);std::fs::write(dir.join("onto.txt"),b"onto\n").unwrap();git(dir,&["add","onto.txt"]);git(dir,&["commit","-qm","onto fixture"]);let onto=oid(dir);git(dir,&["switch","-q","main"]);
        let(mut c,tree)=open_native(dir,cache.path());let before=snapshot(dir);
        let request=|start:&str,end:&str,onto:&str|Action::NativeReplay(NativeReplayQuery{tree_id:tree.clone(),start_oid:start.into(),end_oid:end.into(),onto_oid:onto.into()});
        let result=c.call(request(&base,&end,&onto));let Reply::NativeReplay(v)=result else{panic!("native replay: {result:?}")};
        assert!(v.source_unchanged&&v.private_refs_unchanged&&v.ephemeral_objects);assert_eq!(v.printed_old_oid,end);assert_eq!(v.printed_ref,"refs/heads/gitdock-experimental-preview");assert_eq!(v.observed_source_ref,"refs/heads/main");assert_eq!(v.commits.len(),2);assert_eq!(v.commits[0].original_oid,tip);assert_eq!(v.commits[0].generated_parent_oid,onto);assert_eq!(v.commits[1].original_oid,end);assert_eq!(v.commits[1].generated_parent_oid,v.commits[0].generated_oid);assert_eq!(v.commits[1].generated_oid,v.printed_new_oid);assert!(v.commits.iter().all(|row|!source_has_object(dir,&row.generated_oid)&&row.generated_tree_oid.len()==end.len()));assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(request(&base,&end,&base)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        git(dir,&["merge","--no-ff","-qm","merge fixture","onto"]);let merged=oid(dir);let(mut c,tree)=open_native(dir,cache.path());let before=snapshot(dir);let reply=c.call(Action::NativeReplay(NativeReplayQuery{tree_id:tree.clone(),start_oid:base.clone(),end_oid:merged.clone(),onto_oid:onto.clone()}));
        assert!(matches!(&reply,Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32&&f.message.contains(&merged)),"actual merge rejection: {reply:?}");assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn native_preview_refuses_locked_or_unverified_source_without_automatic_cleanup(){
    let repo=workspace_fixture("sha1");let dir=repo.path();let cache=TempDir::new().unwrap();git(dir,&["commit","--allow-empty","-qm","base"]);
    std::fs::write(dir.join("one"),b"one").unwrap();std::fs::write(dir.join("two"),b"two").unwrap();git(dir,&["add","--","one","two"]);git(dir,&["commit","-qm","two paths"]);let head=oid(dir);let(mut c,tree)=open_native(dir,cache.path());
    let req=||Action::NativeHistorySplit(NativeHistorySplitQuery{tree_id:tree.clone(),commit_oid:head.clone(),selected_paths:vec![b"one".to_vec()]});
    std::fs::write(dir.join(".git/index.lock"),b"other owner").unwrap();let before=snapshot(dir);assert!(matches!(c.call(req()),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
    std::fs::remove_file(dir.join(".git/index.lock")).unwrap();
    #[cfg(unix)]{std::os::unix::fs::symlink("one",dir.join("link")).unwrap();let target=std::fs::read_link(dir.join("link")).unwrap();assert!(matches!(c.call(req()),Reply::Failure(_)));assert_eq!(target,std::fs::read_link(dir.join("link")).unwrap());assert_eq!(std::fs::read(dir.join("one")).unwrap(),b"one");}
}
