#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{OrdinaryTwoLayerQuery,RawWorktreePrepareQuery,WorktreeDisposition,PreviewLineKind};

fn selected(s:&gitdock_core::pb::StagedList,path:&str)->RawWorktreePrepareQuery{
    RawWorktreePrepareQuery{tree_id:s.tree_id.clone(),staged_snapshot_id:s.snapshot_id.clone(),path_key:path.as_bytes().to_vec()}
}
fn prepare(c:&mut Client,q:&RawWorktreePrepareQuery)->u64{
    let Reply::RawWorktreePlan(p)=c.call(Action::RawWorktreePrepare(q.clone()))else{panic!("two-layer prepare")};
    assert_eq!(p.selection.as_ref(),Some(q));assert_eq!(p.plan_id,c.id);assert!(p.raw_only);p.plan_id
}
fn read(q:&RawWorktreePrepareQuery,plan_id:u64,epoch:u64,confirm_raw_read:bool)->Action{
    Action::OrdinaryTwoLayer(OrdinaryTwoLayerQuery{selection:Some(q.clone()),plan_id,selection_epoch:epoch,confirm_raw_read})
}
#[test]
fn ordinary_two_layer_actual_head_index_and_live_are_distinct_both_formats(){
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let dir=source.path();let path="selected with spaces.txt";
        std::fs::write(dir.join(path),b"head version\nkeep\n").unwrap();
        std::fs::write(dir.join("other"),b"other base\n").unwrap();
        std::fs::write(dir.join("key"),b"-----BEGIN PRIVATE KEY-----\nKEYBODY_GD021_A\n").unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);
        std::fs::write(dir.join(path),b"index version\nkeep\ntoken=GD021_SECRET_SENTINEL\n").unwrap();
        std::fs::write(dir.join("key"),b"KEYBODY_GD021_B\n").unwrap();
        git(dir,&["add","--",path,"key"]);
        std::fs::write(dir.join(path),b"live version\nkeep\ntoken=GD021_SECRET_LIVE\n").unwrap();
        std::fs::write(dir.join("key"),b"KEYBODY_GD021_C\n").unwrap();
        std::fs::write(dir.join("other"),b"other live\n").unwrap();
        let native_head=String::from_utf8(git(dir,&["rev-parse",&format!("HEAD:{path}")])).unwrap().trim().to_owned();
        let native_index=String::from_utf8(git(dir,&["rev-parse",&format!(":{path}")])).unwrap().trim().to_owned();
        let before=snapshot(dir);let cache=TempDir::new().unwrap();let (mut c,s)=open_workspace(dir,cache.path());let q=selected(&s,path);
        let id=prepare(&mut c,&q);assert!(matches!(c.call(read(&q,id,42,false)),Reply::Failure(f)if f.code==ErrorCode::TrustRequired as i32));
        assert!(matches!(c.call(read(&q,id,42,true)),Reply::Failure(_)));
        let id=prepare(&mut c,&q);assert!(matches!(c.call(read(&q,id,0,true)),Reply::Failure(_)));
        let id=prepare(&mut c,&q);let Reply::OrdinaryTwoLayer(v)=c.call(read(&q,id,42,true))else{panic!("actual two-layer comparison")};
        assert_eq!(v.selection.as_ref(),Some(&q));assert_eq!(v.selection_epoch,42);assert_eq!(v.plan_id,id);assert!(v.raw_only);
        assert_eq!(v.head_oid,s.head_oid);assert_eq!(v.head_blob_oid,native_head);assert_eq!(v.index_blob_oid,native_index);assert_ne!(v.head_blob_oid,v.index_blob_oid);
        let left=v.head_to_index.as_ref().unwrap();let right=v.index_to_worktree.as_ref().unwrap();
        assert_eq!(left.disposition(),WorktreeDisposition::WorktreeText);assert_eq!(right.disposition(),WorktreeDisposition::WorktreeText);
        assert!(left.lines.iter().any(|r|!r.added&&r.display_text=="head version"));
        assert!(left.lines.iter().any(|r|r.added&&r.display_text=="index version"));
        assert!(!left.lines.iter().any(|r|r.display_text=="live version"));
        assert!(right.lines.iter().any(|r|!r.added&&r.display_text=="index version"));
        assert!(right.lines.iter().any(|r|r.added&&r.display_text=="live version"));
        assert!(!right.lines.iter().any(|r|r.display_text=="head version"));
        assert!(!format!("{v:?}").contains("GD021_SECRET_"));assert!(!format!("{v:?}").contains("other live"));
        assert!(matches!(c.call(read(&q,id,42,true)),Reply::Failure(_)));
        let other=selected(&s,"other");let id=prepare(&mut c,&other);
        let Reply::OrdinaryTwoLayer(v)=c.call(read(&other,id,43,true))else{panic!("unchanged staged path")};
        assert_eq!(v.head_blob_oid,v.index_blob_oid);assert_eq!(v.head_to_index.unwrap().disposition(),WorktreeDisposition::WorktreeEqualBytes);
        assert_eq!(v.index_to_worktree.unwrap().disposition(),WorktreeDisposition::WorktreeText);
        let key=selected(&s,"key");let id=prepare(&mut c,&key);
        let Reply::OrdinaryTwoLayer(v)=c.call(read(&key,id,44,true))else{panic!("cross-layer private key masking")};
        assert!(!format!("{v:?}").contains("KEYBODY_GD021_"));
        for l in [v.head_to_index.unwrap(),v.index_to_worktree.unwrap()]{assert!(!l.lines.is_empty());assert!(l.lines.iter().all(|r|r.kind()==PreviewLineKind::PreviewMasked&&r.display_text.is_empty()));}
        let id=prepare(&mut c,&q);assert!(matches!(c.call(read(&other,id,45,true)),Reply::Failure(_)));
        assert!(matches!(c.call(read(&q,id,45,true)),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));c.close_cleanly();assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(),0);
    }
}
#[test]
fn ordinary_two_layer_rejects_changed_index_and_historical_attributes(){
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let dir=source.path();
        std::fs::write(dir.join("target"),b"base\n").unwrap();git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);
        std::fs::write(dir.join("target"),b"live\n").unwrap();
        let cache=TempDir::new().unwrap();let (mut c,s)=open_workspace(dir,cache.path());let q=selected(&s,"target");let id=prepare(&mut c,&q);
        git(dir,&["add","target"]);let before=snapshot(dir);
        assert!(matches!(c.call(read(&q,id,1,true)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));c.close_cleanly();
        std::fs::write(dir.join(".gitattributes"),b"target -text\n").unwrap();git(dir,&["add",".gitattributes"]);git(dir,&["commit","-qm","attrs"]);
        git(dir,&["rm","--",".gitattributes"]);std::fs::write(dir.join("target"),b"changed\n").unwrap();git(dir,&["add","target"]);
        let (mut c,s)=open_workspace(dir,cache.path());let q=selected(&s,"target");let before=snapshot(dir);
        match c.call(Action::RawWorktreePrepare(q.clone())){
            Reply::RawWorktreePlan(p)=>assert!(matches!(c.call(read(&q,p.plan_id,2,true)),Reply::Failure(_))),
            Reply::Failure(_)=>(),
            other=>panic!("unexpected prepare: {other:?}"),
        }
        assert_eq!(before,snapshot(dir));c.close_cleanly();
    }
}
