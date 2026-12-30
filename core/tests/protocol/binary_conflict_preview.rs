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
