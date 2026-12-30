#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{SelectedLiveHashPrepare,SelectedLiveHashRead,FileHashQuery};
#[test]
fn selected_live_hash_actual_dual_format_scoped_consent_and_stale_snapshot(){
    for format in ["sha1","sha256"]{
        let source=workspace_fixture(format);let dir=source.path();let name="tracked raw.txt";
        std::fs::write(dir.join(name),b"head\n").unwrap();std::fs::write(dir.join("other.txt"),b"other\n").unwrap();git(dir,&["add","--",name,"other.txt"]);git(dir,&["commit","-qm","base"]);
        std::fs::write(dir.join(name),b"index\n").unwrap();git(dir,&["add","--",name]);
        let live=b"actual raw\r\nTOKEN=FIXTURE_NEVER_RETURN\r\n";std::fs::write(dir.join(name),live).unwrap();
        std::fs::write(dir.join("untracked-secret"),b"never read or return").unwrap();std::fs::write(dir.join("staged-only"),b"not in HEAD").unwrap();git(dir,&["add","staged-only"]);
        // A live attribute is deliberately different. The selected digest
        // uses actual raw bytes; neither filters nor attribute contents are read.
        std::fs::write(dir.join(".gitattributes"),b"* text eol=lf\n").unwrap();
        let expected=String::from_utf8(git(dir,&["hash-object","--no-filters","--",name])).unwrap().trim().to_owned();
        let head_blob=String::from_utf8(git(dir,&["rev-parse",&format!("HEAD:{name}")])).unwrap().trim().to_owned();
        let index_blob=String::from_utf8(git(dir,&["rev-parse",&format!(":{name}")])).unwrap().trim().to_owned();
        let cache=TempDir::new().unwrap();let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(mut repo)=c.open(dir,true)else{panic!("open ordinary")};
        let prepare=|c:&mut Client,r:&gitdock_core::pb::Repository,path:&str|{let result=c.call(Action::SelectedLiveHashPrepare(SelectedLiveHashPrepare{tree_id:r.tree_id.clone(),path_key:path.as_bytes().to_vec()}));let Reply::SelectedLiveHashPlan(p)=result else{panic!("selected membership: {result:?}")};p};
        let read=|p:&gitdock_core::pb::SelectedLiveHashPlan,consent|Action::SelectedLiveHashRead(SelectedLiveHashRead{tree_id:p.tree_id.clone(),path_key:p.path_key.clone(),receipt_id:p.receipt_id.clone(),explicitly_read_raw:consent});
        let before=snapshot(dir);
        for excluded in ["untracked-secret","staged-only",".git/config","../tracked raw.txt"]{assert!(matches!(c.call(Action::SelectedLiveHashPrepare(SelectedLiveHashPrepare{tree_id:repo.tree_id.clone(),path_key:excluded.as_bytes().to_vec()})),Reply::Failure(_)));}
        let p=prepare(&mut c,&repo,name);assert_eq!(p.head_blob_oid,head_blob);assert_eq!(p.index_oid,index_blob);assert_eq!(p.head_oid,repo.head_oid);assert_eq!(p.receipt_id.len(),32);assert_eq!(p.max_bytes,4*1024*1024);assert_eq!(p.object_format,format);
        assert_eq!(snapshot(dir),before);let q=read(&p,true);let result=c.call(q.clone());let Reply::SelectedLiveHashObservation(v)=result else{panic!("actual live raw hash: {result:?}")};
        assert_eq!(v.oid,expected);assert_ne!(v.oid,head_blob);assert_ne!(v.oid,index_blob);assert_eq!(v.size,live.len() as u64);assert!(v.no_filters&&v.source_rechecked&&v.receipt_consumed&&!v.source_write_performed);assert_eq!(v.index_snapshot,p.index_snapshot);
        assert!(!format!("{v:?}").contains("FIXTURE_NEVER_RETURN"));assert_eq!(snapshot(dir),before);assert!(matches!(c.call(q),Reply::Failure(_)));
        assert!(matches!(c.call(Action::FileHash(FileHashQuery{tree_id:repo.tree_id.clone(),path_key:name.as_bytes().to_vec(),confirm_raw:true,..Default::default()})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        let p=prepare(&mut c,&repo,name);assert!(matches!(c.call(read(&p,false)),Reply::Failure(_)));assert!(matches!(c.call(read(&p,true)),Reply::Failure(_)));
        // Cancel a completed prepare by its exact request ID: unlike an
        // in-flight Cancel, this deliberately retires only its idle receipt.
        let p=prepare(&mut c,&repo,name);let prepared_id=c.id;
        assert!(matches!(c.call(Action::Cancel(Cancel{target_request_id:prepared_id})),Reply::Cancel(v) if v.target_request_id==prepared_id&&v.accepted));
        assert!(matches!(c.call(read(&p,true)),Reply::Failure(_)));
        // A newer selection while an actual native prepare is running must
        // retire the old worker, even when the newer service request is Busy.
        let preparing=c.send(Action::SelectedLiveHashPrepare(SelectedLiveHashPrepare{tree_id:repo.tree_id.clone(),path_key:name.as_bytes().to_vec()}));
        let newer_query=c.send(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()}));let(mut canceled_old,mut busy_new)=(false,false);
        for _ in 0..2 {let reply=c.receive();if reply.request_id==preparing{canceled_old=matches!(reply.result,Some(Reply::Failure(f)) if f.code==ErrorCode::Canceled as i32);}else if reply.request_id==newer_query{busy_new=matches!(reply.result,Some(Reply::Failure(f)) if f.code==ErrorCode::Busy as i32);}else{panic!("unrelated reply");}}
        assert!(canceled_old&&busy_new);

        let p=prepare(&mut c,&repo,name);let newer=prepare(&mut c,&repo,"other.txt");assert_ne!(p.receipt_id,newer.receipt_id);
        assert!(matches!(c.call(read(&p,true)),Reply::Failure(_)));assert!(matches!(c.call(read(&newer,true)),Reply::Failure(_)));
        let p=prepare(&mut c,&repo,name);assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()})),Reply::Staged(_)));assert!(matches!(c.call(read(&p,true)),Reply::Failure(_)));
        let p=prepare(&mut c,&repo,name);let req=read(&p,true);let id=c.send(req.clone());let cancel=c.send(Action::Cancel(Cancel{target_request_id:id}));let(mut canceled,mut accepted)=(false,false);
        for _ in 0..2{let r=c.receive();if r.request_id==id{canceled=matches!(r.result,Some(Reply::Failure(f)) if f.code==ErrorCode::Canceled as i32);}else if r.request_id==cancel{accepted=matches!(r.result,Some(Reply::Cancel(v)) if v.target_request_id==id&&v.accepted);}else{panic!("unrelated response");}}
        assert!(canceled&&accepted);assert!(matches!(c.call(req),Reply::Failure(_)));assert_eq!(snapshot(dir),before);
        let p=prepare(&mut c,&repo,name);git(dir,&["add","--",name]);let changed=snapshot(dir);assert!(matches!(c.call(read(&p,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_eq!(snapshot(dir),changed);
        git(dir,&["update-index","--assume-unchanged","--",name]);assert!(matches!(c.call(Action::SelectedLiveHashPrepare(SelectedLiveHashPrepare{tree_id:repo.tree_id.clone(),path_key:name.as_bytes().to_vec()})),Reply::Failure(_)));git(dir,&["update-index","--no-assume-unchanged","--",name]);
        git(dir,&["update-index","--skip-worktree","--",name]);assert!(matches!(c.call(Action::SelectedLiveHashPrepare(SelectedLiveHashPrepare{tree_id:repo.tree_id.clone(),path_key:name.as_bytes().to_vec()})),Reply::Failure(_)));git(dir,&["update-index","--no-skip-worktree","--",name]);
        let p=prepare(&mut c,&repo,name);git(dir,&["config","user.name","Changed fixture"]);let changed=snapshot(dir);assert!(matches!(c.call(read(&p,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_eq!(snapshot(dir),changed);
        let p=prepare(&mut c,&repo,name);git(dir,&["commit","-qm","external HEAD change"]);let changed=snapshot(dir);assert!(matches!(c.call(read(&p,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_eq!(snapshot(dir),changed);
        let Reply::Repository(reopened)=c.open(dir,true)else{panic!("reopen")};repo=reopened;
        // Prepare proves index/HEAD membership only. Unsafe live link
        // targets are never followed, even after explicit consent.
        let p=prepare(&mut c,&repo,name);std::fs::remove_file(dir.join(name)).unwrap();std::os::unix::fs::symlink("untracked-secret",dir.join(name)).unwrap();
        assert!(matches!(c.call(read(&p,true)),Reply::Failure(_)));assert_eq!(std::fs::read_link(dir.join(name)).unwrap(),PathBuf::from("untracked-secret"));std::fs::remove_file(dir.join(name)).unwrap();
        let p=prepare(&mut c,&repo,name);std::fs::hard_link(dir.join("untracked-secret"),dir.join(name)).unwrap();assert!(matches!(c.call(read(&p,true)),Reply::Failure(_)));assert_eq!(std::fs::read(dir.join("untracked-secret")).unwrap(),b"never read or return");std::fs::remove_file(dir.join(name)).unwrap();
        let p=prepare(&mut c,&repo,name);std::fs::write(dir.join(name),vec![b'x';4*1024*1024+1]).unwrap();let before=snapshot(dir);assert!(matches!(c.call(read(&p,true)),Reply::Failure(_)));assert_eq!(snapshot(dir),before);c.close_cleanly();
    }
}
