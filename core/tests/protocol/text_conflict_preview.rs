use super::*;
use gitdock_core::pb::{TextConflictQuery,TextConflictChoice as C,RecoveryLiveQuery};
use sha2::{Digest,Sha256};

#[test]
fn text_conflict_preview_actual_markers_manual_stage_and_external_changes_both_formats(){
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let p=d.path();
        std::fs::write(p.join("config.yml"),b"batch: 200\nother: keep\n").unwrap();
        std::fs::write(p.join("second.txt"),b"base\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);
        git(p,&["switch","-c","replay"]);std::fs::write(p.join("config.yml"),b"batch: 1000\nother: keep\n").unwrap();
        std::fs::write(p.join("second.txt"),b"replay\n").unwrap();std::fs::write(p.join("automatic"),b"automatic\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","replay"]);
        git(p,&["switch","main"]);std::fs::write(p.join("config.yml"),b"batch: 500\nother: keep\n").unwrap();std::fs::write(p.join("second.txt"),b"target\n").unwrap();git(p,&["commit","-qam","target"]);
        git(p,&["switch","replay"]);let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
        cmd.current_dir(p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_OPTIONAL_LOCKS","0")
            .args(["-c","maintenance.auto=false","-c","gc.auto=0","-c","merge.conflictStyle=diff3","rebase","--merge","main"]);
        assert!(!cmd.output().unwrap().status.success());
        let status=git(p,&["status","--porcelain=v1","-z"]);let before=snapshot(p);let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let Reply::RecoveryLive(live)=c.call(Action::RecoveryLive(RecoveryLiveQuery{tree_id:repo.tree_id.clone()}))else{panic!("live")};
        assert!(live.active&&live.conflicts.len()==2);
        let q=TextConflictQuery{tree_id:repo.tree_id,snapshot_id:live.index_snapshot_id,path_key:b"config.yml".to_vec(),choice:C::TextConflictObserve as i32,explicitly_read_selected:true,expected_binding:vec![],draft:vec![]};
        #[cfg(windows)]
        {
            // NTFS does not provide the exact executable mode used by this
            // deliberately strict raw-text profile. Exercise actual refusal,
            // not a silently skipped success case.
            assert!(matches!(c.call(Action::TextConflict(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));assert_unchanged(&before,p);continue;
        }
        let read=|c:&mut Client,q:TextConflictQuery|{let reply=c.call(Action::TextConflict(q));let Reply::TextConflict(v)=reply else{panic!("private text: {reply:?}")};assert!(v.source_working_rechecked&&!v.execution_allowed);v};
        let first=read(&mut c,q.clone());assert!(first.manual_allowed);assert_eq!(first.blocks.len(),1);assert!(first.blocks[0].base_line>0);assert_eq!(first.live_sha256,Sha256::digest(std::fs::read(p.join("config.yml")).unwrap()).to_vec());
        assert_eq!(first.text_sides[0].lines[0].text,"batch: 200");assert_eq!(first.text_sides[1].lines[0].text,"batch: 500");assert_eq!(first.text_sides[2].lines[0].text,"batch: 1000");
        let candidate=b"batch: 800\nother: keep\n";
        let manual=TextConflictQuery{choice:C::TextConflictManual as i32,expected_binding:first.binding.clone(),draft:candidate.to_vec(),..q.clone()};
        let v=read(&mut c,manual.clone());let proof=v.proof.unwrap();assert!(proof.candidate_verified&&proof.other_paths_unchanged&&!proof.execution_allowed);assert_eq!((proof.before_conflicts,proof.after_conflicts),(2,1));assert_eq!(proof.candidate_sha256,Sha256::digest(candidate).to_vec());
        let adopted=read(&mut c,TextConflictQuery{choice:C::TextConflictStage3 as i32,expected_binding:first.binding.clone(),..q.clone()});assert_eq!(adopted.proof.unwrap().candidate_oid,String::from_utf8(git(p,&["rev-parse",":3:config.yml"])).unwrap().trim());
        assert!(matches!(c.call(Action::TextConflict(TextConflictQuery{draft:b"<<<<<<< marker\n".to_vec(),..manual.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::TextConflict(TextConflictQuery{draft:b"batch: 800".to_vec(),..manual.clone()})),Reply::Failure(_)));
        assert_unchanged(&before,p);assert_eq!(git(p,&["status","--porcelain=v1","-z"]),status);
        // External working-file change still has valid markers but invalidates
        // the old exact working binding without touching the old index.
        let original=std::fs::read(p.join("config.yml")).unwrap();let mut edited=original.clone();edited.extend(b"# external\n");
        std::fs::write(p.join("config.yml"),&edited).unwrap();let changed=snapshot(p);
        assert!(matches!(c.call(Action::TextConflict(manual.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,p);
        std::fs::write(p.join("config.yml"),&original).unwrap();let fresh=read(&mut c,q.clone());
        git(p,&["add","second.txt"]);let changed=snapshot(p);
        assert!(matches!(c.call(Action::TextConflict(TextConflictQuery{expected_binding:fresh.binding,..manual})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,p);
    }
}
