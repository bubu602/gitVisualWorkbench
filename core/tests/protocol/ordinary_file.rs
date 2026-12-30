use super::*;
use gitdock_core::pb::{OrdinaryFileKeysQuery,OrdinaryFilePlanQuery,OrdinaryFileRecheckQuery,OrdinaryStashQuery,
    OrdinaryFileKind as K,OrdinaryEntryKind as E,OrdinaryRawEvidence as R};

#[test]
fn ordinary_file_actual_selected_restore_move_untrack_clean_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["config","core.ignorecase","false"]);
        std::fs::write(dir.join("focus.txt"),b"base fixture\n").unwrap();std::fs::write(dir.join("other.txt"),b"untouched\n").unwrap();
        git(dir,&["add","focus.txt","other.txt"]);git(dir,&["commit","-qm","base"]);let base=oid(dir);
        std::fs::write(dir.join("new.txt"),b"new tracked\n").unwrap();git(dir,&["add","new.txt"]);git(dir,&["commit","-qm","new path"]);
        std::fs::write(dir.join("focus.txt"),b"staged fixture\n").unwrap();git(dir,&["add","focus.txt"]);
        std::fs::write(dir.join("focus.txt"),b"WORKTREE-PRIVATE-FIXTURE\n").unwrap();std::fs::write(dir.join("target.txt"),b"collision").unwrap();
        std::fs::write(dir.join("untracked.txt"),b"UNTRACKED-PRIVATE-FIXTURE").unwrap();std::fs::create_dir(dir.join("folder")).unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);
        let Reply::OrdinaryFileKeys(keys)=c.call(Action::OrdinaryFileKeys(OrdinaryFileKeysQuery{tree_id:repo.tree_id.clone()}))else{panic!("keys")};
        assert_eq!(keys.keys.len(),3);assert!(keys.keys.iter().any(|k|k.path_key==b"focus.txt"));
        let q=|kind:K,keys:Vec<&[u8]>|OrdinaryFilePlanQuery{tree_id:repo.tree_id.clone(),kind:kind as i32,selected_keys:keys.into_iter().map(|v|v.to_vec()).collect(),..Default::default()};
        let mut restore=q(K::Restore,vec![b"new.txt"]);restore.source_oid=base.clone();
        let Reply::OrdinaryFilePlan(p)=c.call(Action::OrdinaryFilePlan(restore.clone()))else{panic!("restore missing")};
        assert!(!p.execution_allowed&&!p.semantic_status_known&&p.backup_required&&p.index_verified&&p.local_config_verified);
        assert!(p.rows[0].regular_index_member&&p.rows[0].source_checked&&!p.rows[0].source_present&&p.rows[0].possible_deletion);
        assert_eq!(p.rows[0].raw_evidence,R::NotRequested as i32);
        let Reply::OrdinaryFileRecheck(_)=c.call(Action::OrdinaryFileRecheck(OrdinaryFileRecheckQuery{input:Some(restore),plan_id:p.plan_id}))else{panic!("recheck")};
        let mut untrack=q(K::Untrack,vec![b"focus.txt"]);untrack.explicit_raw_consent=true;
        let Reply::OrdinaryFilePlan(p)=c.call(Action::OrdinaryFilePlan(untrack.clone()))else{panic!("untrack")};
        assert!(p.rows[0].staged_delta&&p.rows[0].regular_index_member);
        assert_eq!(p.rows[0].raw_evidence,R::Different as i32);
        assert!(!format!("{p:?}").contains("WORKTREE-PRIVATE-FIXTURE"));
        assert_unchanged(&before,dir);
        let mut rename=q(K::Move,vec![b"focus.txt"]);rename.target_key=b"target.txt".to_vec();
        let Reply::OrdinaryFilePlan(p)=c.call(Action::OrdinaryFilePlan(rename.clone()))else{panic!("rename")};
        let target=p.target.unwrap();assert_eq!(target.entry_kind,E::Regular as i32);assert!(!target.selected_in_scope&&!p.execution_allowed);
        std::fs::write(dir.join("target.txt"),b"external collision replacement larger").unwrap();
        let after=snapshot(dir);
        assert!(matches!(c.call(Action::OrdinaryFileRecheck(OrdinaryFileRecheckQuery{input:Some(rename),plan_id:p.plan_id})),Reply::Failure(_)));
        assert_unchanged(&after,dir);
        let mut clean=q(K::Clean,vec![b"untracked.txt",b"folder"]);clean.explicit_raw_consent=true;
        let Reply::OrdinaryFilePlan(p)=c.call(Action::OrdinaryFilePlan(clean.clone()))else{panic!("clean")};
        assert!(p.rows[0].selected_in_scope&&!p.rows[0].index_occupied&&p.rows[0].entry_kind==E::Regular as i32&&p.rows[0].raw_evidence==R::Unavailable as i32);
        assert!(!p.rows[1].selected_in_scope&&p.rows[1].entry_kind==E::Directory as i32);
        assert!(!format!("{p:?}").contains("UNTRACKED-PRIVATE-FIXTURE"));assert_unchanged(&after,dir);
        // Actual fixed lock refuses even a read-only plan; never delete on behalf.
        std::fs::write(dir.join(".git/index.lock"),b"fixture lock").unwrap();
        let lock_before=snapshot(dir);assert!(matches!(c.call(Action::OrdinaryFilePlan(clean)),Reply::Failure(_)));assert_unchanged(&lock_before,dir);
        std::fs::remove_file(dir.join(".git/index.lock")).unwrap();
        // A real live attribute source blocks the raw read, but metadata-only
        // preflight remains explicit; no filter or raw status bypass.
        std::fs::write(dir.join(".gitattributes"),b"focus.txt filter=fixture\n").unwrap();
        let after=snapshot(dir);
        let Reply::OrdinaryFilePlan(p)=c.call(Action::OrdinaryFilePlan(untrack))else{panic!("metadata fallback")};
        assert_eq!(p.rows[0].raw_evidence,R::Unavailable as i32);assert_unchanged(&after,dir);
    }
}

#[test]
fn ordinary_file_stash_actual_record_scope_and_index_stale_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["config","core.ignorecase","false"]);
        std::fs::write(dir.join("focus.txt"),b"base\n").unwrap();git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);
        std::fs::write(dir.join("focus.txt"),b"stash fixture\n").unwrap();std::fs::write(dir.join("extra.txt"),b"untracked stash\n").unwrap();
        git(dir,&["stash","push","--include-untracked","-m","fixture"]);let stash=String::from_utf8(git(dir,&["rev-parse","refs/stash"])).unwrap().trim().to_owned();
        std::fs::write(dir.join("focus.txt"),b"staged later\n").unwrap();git(dir,&["add","focus.txt"]);
        std::fs::write(dir.join("untracked.txt"),b"not selected unless chosen").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let Reply::OrdinaryStashChoices(choices)=c.call(Action::OrdinaryStashChoices(OrdinaryStashQuery{tree_id:repo.tree_id.clone()}))else{panic!("choices")};
        assert_eq!(choices.choices.len(),1);assert_eq!(choices.choices[0].oid,stash);assert_eq!(choices.choices[0].parents.len(),3);
        let apply=OrdinaryFilePlanQuery{tree_id:repo.tree_id.clone(),kind:K::StashApply as i32,stash_oid:stash.clone(),selected_keys:vec![b"focus.txt".to_vec()],..Default::default()};
        let Reply::OrdinaryFilePlan(v)=c.call(Action::OrdinaryFilePlan(apply.clone()))else{panic!("apply")};
        assert_eq!(v.stash_oid,stash);assert_eq!(v.stash_parents.len(),3);
        assert!(!v.stash_paths_complete&&v.stash_paths.iter().any(|p|p.path_key==b"focus.txt")&&!v.execution_allowed);
        assert_unchanged(&before,dir);
        let create=OrdinaryFilePlanQuery{tree_id:repo.tree_id.clone(),kind:K::StashCreate as i32,selected_keys:vec![b"focus.txt".to_vec(),b"untracked.txt".to_vec()],keep_index:true,..Default::default()};
        let Reply::OrdinaryFilePlan(v)=c.call(Action::OrdinaryFilePlan(create.clone()))else{panic!("create")};
        assert!(v.rows[0].staged_delta&&v.rows[0].selected_in_scope&&!v.rows[1].selected_in_scope&&!v.execution_allowed);
        assert_unchanged(&before,dir);
        git(dir,&["add","untracked.txt"]);let after=snapshot(dir);
        assert!(matches!(c.call(Action::OrdinaryFileRecheck(OrdinaryFileRecheckQuery{input:Some(create),plan_id:v.plan_id})),Reply::Failure(_)));
        assert_unchanged(&after,dir);
        let Reply::OrdinaryFilePlan(v)=c.call(Action::OrdinaryFilePlan(apply.clone()))else{panic!("apply refresh")};
        git(dir,&["stash","drop","stash@{0}"]);let after=snapshot(dir);
        assert!(matches!(c.call(Action::OrdinaryFileRecheck(OrdinaryFileRecheckQuery{input:Some(apply),plan_id:v.plan_id})),Reply::Failure(_)));
        assert_unchanged(&after,dir);
    }
}

#[cfg(unix)]
#[test]
fn ordinary_file_metadata_no_follow_symlink_or_hardlink(){
    use std::os::unix::fs::symlink;
    let d=workspace_fixture("sha1");let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
    let outside=tempfile::TempDir::new().unwrap();let path=outside.path().join("fixture");std::fs::write(&path,b"OUTSIDE-PRIVATE-FIXTURE").unwrap();
    symlink(&path,dir.join("link.txt")).unwrap();std::fs::hard_link(&path,dir.join("hard.txt")).unwrap();
    let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let Reply::OrdinaryFilePlan(v)=c.call(Action::OrdinaryFilePlan(OrdinaryFilePlanQuery{tree_id:repo.tree_id,kind:K::Clean as i32,
        selected_keys:vec![b"link.txt".to_vec(),b"hard.txt".to_vec()],explicit_raw_consent:true,..Default::default()}))else{panic!("metadata")};
    assert!(v.rows.iter().all(|r|r.entry_kind==E::Unsafe as i32&&!r.selected_in_scope&&r.raw_evidence==R::Unavailable as i32));
    assert!(!format!("{v:?}").contains("OUTSIDE-PRIVATE-FIXTURE"));
    assert_eq!(std::fs::read(path).unwrap(),b"OUTSIDE-PRIVATE-FIXTURE");
}

#[test]
fn actual_move_target_compare_retires_old_plan_without_overwrite_both_formats(){
    use gitdock_core::pb::{OrdinaryMoveConflictReadQuery,OrdinaryMoveConflictState};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["config","core.ignorecase","false"]);
        std::fs::write(dir.join("focus.txt"),b"tracked source").unwrap();git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);
        std::fs::create_dir(dir.join("folder")).unwrap();std::fs::write(dir.join("folder/collision"),b"existing target").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=|target:&[u8]|OrdinaryFilePlanQuery{tree_id:repo.tree_id.clone(),kind:K::Move as i32,selected_keys:vec![b"focus.txt".to_vec()],target_key:target.to_vec(),..Default::default()};
        let input=query(b"folder/collision");let before=snapshot(dir);
        let Reply::OrdinaryFilePlan(p)=c.call(Action::OrdinaryFilePlan(input.clone()))else{panic!("actual occupied target")};
        assert_eq!(p.target.as_ref().unwrap().entry_kind,E::Regular as i32);assert!(!p.target.as_ref().unwrap().selected_in_scope&&!p.execution_allowed);
        let q=OrdinaryMoveConflictReadQuery{input:Some(input),plan_id:p.plan_id.clone(),explicitly_compare_target:true};
        assert!(matches!(c.call(Action::OrdinaryMoveConflictRead(OrdinaryMoveConflictReadQuery{plan_id:"not-original".into(),..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryMoveConflictRead(OrdinaryMoveConflictReadQuery{explicitly_compare_target:false,..q.clone()})),Reply::Failure(_)));
        let Reply::OrdinaryMoveConflictRead(same)=c.call(Action::OrdinaryMoveConflictRead(q.clone()))else{panic!("actual unchanged collision")};
        assert_eq!(same.state,OrdinaryMoveConflictState::OrdinaryMoveConflictUnchanged as i32);assert!(same.original_retired&&!same.execution_allowed&&!same.target_changed&&!same.other_scope_changed);
        assert_eq!(same.previous_target,same.current_target);assert_eq!(same.source_display,"focus.txt");assert_unchanged(&before,dir);
        assert!(matches!(c.call(Action::OrdinaryMoveConflictRead(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let input=query(b"folder/appeared");let Reply::OrdinaryFilePlan(p)=c.call(Action::OrdinaryFilePlan(input.clone()))else{panic!("actual absent target")};
        assert_eq!(p.target.as_ref().unwrap().entry_kind,E::Missing as i32);
        std::fs::write(dir.join("folder/appeared"),b"private-external-actor-target").unwrap();let appeared=snapshot(dir);
        let q=OrdinaryMoveConflictReadQuery{input:Some(input),plan_id:p.plan_id,explicitly_compare_target:true};
        let Reply::OrdinaryMoveConflictRead(conflict)=c.call(Action::OrdinaryMoveConflictRead(q.clone()))else{panic!("actual appeared conflict")};
        assert_eq!(conflict.state,OrdinaryMoveConflictState::OrdinaryMoveConflictChanged as i32);assert!(conflict.target_changed&&conflict.original_retired&&!conflict.execution_allowed);
        let old=conflict.previous_target.as_ref().unwrap();let current=conflict.current_target.as_ref().unwrap();
        assert_eq!(old.path_key,b"folder/appeared");assert_eq!(current.path_key,old.path_key);assert_eq!(old.entry_kind,E::Missing as i32);assert_eq!(current.entry_kind,E::Regular as i32);
        assert_eq!(current.observed_size,b"private-external-actor-target".len() as u64);assert!(!current.selected_in_scope);
        assert!(!conflict.encode_to_vec().windows(b"private-external-actor-target".len()).any(|b|b==b"private-external-actor-target"));
        assert_unchanged(&appeared,dir);assert!(matches!(c.call(Action::OrdinaryMoveConflictRead(q)),Reply::Failure(_)));c.close_cleanly();
    }
}
