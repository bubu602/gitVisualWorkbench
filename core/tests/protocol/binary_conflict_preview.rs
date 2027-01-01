use super::*;
use gitdock_core::pb::{BinaryConflictQuery,BinaryConflictChoice as C,RecoveryLiveQuery};
use sha2::{Digest,Sha256};

#[test]
fn binary_conflict_preview_actual_rebase_whole_choices_missing_and_stale_both_formats(){
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let p=d.path();
        std::fs::write(p.join("f.bin"),b"base\0bytes").unwrap();
        std::fs::write(p.join("gone.bin"),b"base\0gone").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);
        git(p,&["switch","-c","replay"]);let replay=b"replay\0entire\0file";
        std::fs::write(p.join("f.bin"),replay).unwrap();std::fs::write(p.join("gone.bin"),b"replay\0kept").unwrap();
        std::fs::write(p.join("automatic"),b"independent committed file\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","replay"]);
        git(p,&["switch","main"]);let target=b"target\0whole";
        std::fs::write(p.join("f.bin"),target).unwrap();git(p,&["rm","gone.bin"]);git(p,&["commit","-qam","target"]);
        git(p,&["switch","replay"]);let mut cmd=Command::new(executable());
        for(key,_)in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(key);}}
        cmd.current_dir(p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0","rebase","--merge","main"]);
        assert!(!cmd.output().unwrap().status.success());
        let status=git(p,&["status","--porcelain=v1","-z"]);let before=snapshot(p);let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let Reply::RecoveryLive(live)=c.call(Action::RecoveryLive(RecoveryLiveQuery{tree_id:repo.tree_id.clone()}))else{panic!("recovery live")};
        assert!(live.active);assert_eq!(live.conflicts.len(),2);assert_eq!(live.index_snapshot_id.len(),64);
        let q=BinaryConflictQuery{tree_id:repo.tree_id,snapshot_id:live.index_snapshot_id,path_key:b"f.bin".to_vec(),choice:C::BinaryConflictObserve as i32,explicit_review:true,expected_binding:vec![]};
        let read=|c:&mut Client,q:BinaryConflictQuery|{let reply=c.call(Action::BinaryConflict(q));let Reply::BinaryConflict(v)=reply else{panic!("whole conflict: {reply:?}")};assert!(v.source_index_head_rechecked&&!v.execution_allowed);v};
        let observe=read(&mut c,q.clone());assert_eq!(observe.binding.len(),32);assert_eq!(observe.before_conflicts,2);assert_eq!(observe.after_conflicts,2);
        assert_eq!(observe.sides[1].status,"verified_binary");assert_eq!(observe.sides[2].status,"verified_binary");
        assert_eq!(observe.sides[1].byte_length,target.len() as u64);assert_eq!(observe.sides[2].sha256,Sha256::digest(replay).to_vec());
        assert_eq!(observe.sides[2].oid,String::from_utf8(git(p,&["rev-parse",":3:f.bin"])).unwrap().trim());
        for chosen in [C::BinaryConflictStage2,C::BinaryConflictStage3,C::BinaryConflictDelete]{
            let v=read(&mut c,BinaryConflictQuery{choice:chosen as i32,expected_binding:observe.binding.clone(),..q.clone()});
            assert!(v.candidate_verified&&v.other_paths_unchanged);assert_eq!((v.before_conflicts,v.after_conflicts),(2,1));
            if chosen==C::BinaryConflictDelete{assert!(v.deletion&&v.candidate_oid.is_empty());}
            else{let i=if chosen==C::BinaryConflictStage2{1}else{2};assert!(!v.deletion);assert_eq!(v.candidate_oid,observe.sides[i].oid);assert_eq!(v.candidate_sha256,observe.sides[i].sha256);}
            assert_unchanged(&before,p);assert_eq!(git(p,&["status","--porcelain=v1","-z"]),status);
        }
        let missing_q=BinaryConflictQuery{path_key:b"gone.bin".to_vec(),..q.clone()};
        let missing=read(&mut c,missing_q.clone());assert_eq!(missing.sides[1].status,"missing");assert!(missing.sides[1].oid.is_empty());
        assert!(matches!(c.call(Action::BinaryConflict(BinaryConflictQuery{choice:C::BinaryConflictStage2 as i32,expected_binding:missing.binding.clone(),..missing_q.clone()})),Reply::Failure(_)));
        let v=read(&mut c,BinaryConflictQuery{choice:C::BinaryConflictStage3 as i32,expected_binding:missing.binding,..missing_q});assert!(v.candidate_verified&&v.after_conflicts==1);
        assert!(matches!(c.call(Action::BinaryConflict(BinaryConflictQuery{explicit_review:false,..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::BinaryConflict(BinaryConflictQuery{choice:C::BinaryConflictStage3 as i32,expected_binding:vec![0;32],..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,p);
        git(p,&["add","gone.bin"]);let changed=snapshot(p);
        let request=BinaryConflictQuery{choice:C::BinaryConflictStage3 as i32,expected_binding:observe.binding,..q};
        assert!(matches!(c.call(Action::BinaryConflict(request)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,p);
    }
}

#[test]
fn binary_conflict_preview_actual_merge_binary_delete_modify_whole_choices_both_formats(){
    use gitdock_core::pb::{IndexInspectQuery,IndexConflictQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let p=d.path();
        let binary=b"right\0whole\xff";let kept=b"right\nmodified\n";
        for (path,bytes) in [("both.bin",b"base\0binary".as_slice()),("gone.txt",b"original text\n".as_slice()),("empty.txt",b"original empty candidate\n".as_slice())]{
            std::fs::write(p.join(path),bytes).unwrap();
        }
        git(p,&["add","."]);git(p,&["commit","-qm","base"]);git(p,&["branch","source"]);
        std::fs::write(p.join("both.bin"),b"left\0whole").unwrap();git(p,&["rm","gone.txt","empty.txt"]);git(p,&["commit","-qam","left"]);
        git(p,&["switch","source"]);std::fs::write(p.join("both.bin"),binary).unwrap();std::fs::write(p.join("gone.txt"),kept).unwrap();std::fs::write(p.join("empty.txt"),b"").unwrap();
        git(p,&["commit","-qam","right"]);git(p,&["switch","main"]);
        let mut cmd=Command::new(executable());
        for(key,_)in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(key);}}
        let result=cmd.current_dir(p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0","merge","--no-ff","source"]).output().unwrap();
        assert_eq!(result.status.code(),Some(1));assert!(p.join(".git/MERGE_HEAD").is_file());
        let before=snapshot(p);let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let Reply::IndexInspect(index)=c.call(Action::IndexInspect(IndexInspectQuery{tree_id:repo.tree_id.clone(),path_prefix:vec![],conflicts_only:true}))else{panic!("actual merge index")};
        assert_eq!(index.rows.len(),3);
        let query=|path:&str|BinaryConflictQuery{tree_id:repo.tree_id.clone(),snapshot_id:index.snapshot_id.clone(),path_key:path.as_bytes().to_vec(),choice:C::BinaryConflictObserve as i32,explicit_review:true,expected_binding:vec![]};
        let read=|c:&mut Client,q:BinaryConflictQuery|{let reply=c.call(Action::BinaryConflict(q));let Reply::BinaryConflict(v)=reply else{panic!("actual merge whole review: {reply:?}")};assert_eq!(v.sequence,"merge");assert!(v.source_index_head_rechecked&&!v.execution_allowed);v};
        for (path,bytes,missing) in [("both.bin",binary.as_slice(),false),("gone.txt",kept.as_slice(),true),("empty.txt",b"".as_slice(),true)]{
            let q=query(path);let observe=read(&mut c,q.clone());assert_eq!((observe.before_conflicts,observe.after_conflicts),(3,3));
            let side=&observe.sides[2];
            let native_id=String::from_utf8(git(p,&["rev-parse",&format!(":3:{path}")])).unwrap();assert_eq!(side.oid,native_id.trim());
            assert_eq!(git(p,&["cat-file","blob",&side.oid]),bytes);assert_eq!(side.sha256,Sha256::digest(bytes).to_vec());assert_eq!(side.byte_length,bytes.len() as u64);
            assert_eq!(observe.sides[1].status=="missing",missing);if missing{assert!(observe.sides[1].oid.is_empty());}
            let t=IndexConflictQuery{tree_id:repo.tree_id.clone(),snapshot_id:index.snapshot_id.clone(),path_key:path.as_bytes().to_vec(),expected_index_identity:index.index_identity.clone(),..Default::default()};
            let Reply::IndexConflict(sides)=c.call(Action::IndexConflict(t.clone()))else{panic!("actual text eligibility")};assert!(!sides.can_edit);
            assert!(matches!(c.call(Action::IndexConflict(IndexConflictQuery{check_draft:true,draft:b"manual\n".to_vec(),..t})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            let choose=|choice:C|BinaryConflictQuery{choice:choice as i32,expected_binding:observe.binding.clone(),..q.clone()};
            let v=read(&mut c,choose(C::BinaryConflictStage3));assert!(v.candidate_verified&&v.other_paths_unchanged&&!v.deletion);assert_eq!((v.before_conflicts,v.after_conflicts),(3,2));assert_eq!(v.candidate_oid,side.oid);assert_eq!(v.candidate_sha256,side.sha256);
            let v=read(&mut c,choose(C::BinaryConflictDelete));assert!(v.candidate_verified&&v.other_paths_unchanged&&v.deletion&&v.candidate_oid.is_empty());assert_eq!((v.before_conflicts,v.after_conflicts),(3,2));
            if missing{assert!(matches!(c.call(Action::BinaryConflict(choose(C::BinaryConflictStage2))),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));}
            else{let v=read(&mut c,choose(C::BinaryConflictStage2));assert!(v.candidate_verified&&v.other_paths_unchanged);assert_eq!(v.candidate_oid,observe.sides[1].oid);}
            assert_unchanged(&before,p);
        }
        // Exact same index bytes installed in a new inode do not preserve an
        // already observed candidate binding. No source write by product.
        #[cfg(unix)]{
            let q=query("gone.txt");let v=read(&mut c,q.clone());let raw=std::fs::read(p.join(".git/index")).unwrap();
            std::fs::write(p.join(".git/fixture-index-new"),raw).unwrap();std::fs::rename(p.join(".git/fixture-index-new"),p.join(".git/index")).unwrap();
            let after=snapshot(p);assert_eq!(before,after);
            assert!(matches!(c.call(Action::BinaryConflict(BinaryConflictQuery{choice:C::BinaryConflictStage3 as i32,expected_binding:v.binding,..q})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
            assert_unchanged(&after,p);
        }
    }
}

#[test]
fn binary_conflict_rebase_named_direction_exact_second_pick_and_drift_both_formats(){
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let p=d.path();
        std::fs::write(p.join("focus.txt"),b"base\nkeep\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);
        git(p,&["switch","-c","replay"]);
        std::fs::write(p.join("independent"),b"first replay\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","first replay"]);
        std::fs::write(p.join("focus.txt"),b"second replay\nkeep\n").unwrap();git(p,&["commit","-qam","second replay"]);
        let native=|args:&[&str]|String::from_utf8(git(p,args)).unwrap().trim().to_owned();
        let replay=native(&["rev-parse","HEAD"]);let parent=native(&["rev-parse","HEAD^"]);
        git(p,&["switch","main"]);std::fs::write(p.join("focus.txt"),b"target\nkeep\n").unwrap();git(p,&["commit","-qam","target"]);
        let onto=native(&["rev-parse","HEAD"]);git(p,&["switch","replay"]);
        let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
        let result=cmd.current_dir(p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_OPTIONAL_LOCKS","0")
            .args(["-c","maintenance.auto=false","-c","gc.auto=0","rebase","--merge","main"]).output().unwrap();
        assert_eq!(result.status.code(),Some(1));let head=native(&["rev-parse","HEAD"]);assert_ne!(head,onto);assert_eq!(native(&["rev-parse","REBASE_HEAD"]),replay);
        for (i,commit) in [parent.as_str(),head.as_str(),replay.as_str()].iter().enumerate(){
            assert_eq!(native(&["rev-parse",&format!(":{}:focus.txt",i+1)]),native(&["rev-parse",&format!("{commit}:focus.txt")]));
        }
        let before=snapshot(p);let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let Reply::RecoveryLive(live)=c.call(Action::RecoveryLive(RecoveryLiveQuery{tree_id:repo.tree_id.clone()}))else{panic!("live")};
        assert_eq!((live.step,live.total),(2,2));let q=BinaryConflictQuery{tree_id:repo.tree_id,snapshot_id:live.index_snapshot_id,path_key:b"focus.txt".to_vec(),choice:C::BinaryConflictObserve as i32,explicit_review:true,expected_binding:vec![]};
        let Reply::BinaryConflict(v)=c.call(Action::BinaryConflict(q.clone()))else{panic!("actual conflict")};
        let direction=v.rebase_direction.as_ref().expect("verified same-path direction");
        assert_eq!((&direction.base_head_oid,&direction.replay_oid,&direction.onto_oid,&direction.replay_parent_oid),(&head,&replay,&onto,&parent));
        assert!(v.source_index_head_rechecked&&!v.execution_allowed);assert_unchanged(&before,p);
        // The fixture changes only one existing metadata name. A fresh
        // observation must report Unknown and the old candidate token fails.
        std::fs::write(p.join(".git/rebase-merge/stopped-sha"),format!("{onto}\n")).unwrap();let changed=snapshot(p);
        let Reply::BinaryConflict(u)=c.call(Action::BinaryConflict(q.clone()))else{panic!("raw stages retained")};
        assert!(u.rebase_direction.is_none()&&!u.execution_allowed);assert_eq!(u.sides,v.sides);
        assert!(matches!(c.call(Action::BinaryConflict(BinaryConflictQuery{choice:C::BinaryConflictStage2 as i32,expected_binding:v.binding.clone(),..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&changed,p);
        std::fs::write(p.join(".git/rebase-merge/stopped-sha"),format!("{replay}\n")).unwrap();
        // Actual valid commit object, but not an ancestor of current HEAD.
        std::fs::write(p.join(".git/rebase-merge/onto"),format!("{replay}\n")).unwrap();let wrong_onto=snapshot(p);
        let Reply::BinaryConflict(u)=c.call(Action::BinaryConflict(q.clone()))else{panic!("raw stages retained after unrelated onto")};
        assert!(u.rebase_direction.is_none()&&!u.execution_allowed);assert_eq!(u.sides,v.sides);
        assert!(matches!(c.call(Action::BinaryConflict(BinaryConflictQuery{choice:C::BinaryConflictStage2 as i32,expected_binding:v.binding,..q})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&wrong_onto,p);
    }
}
