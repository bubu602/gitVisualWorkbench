use super::*;
use gitdock_core::pb::{MergeConflictQuery,MergeConflictSideState as Side,MergePreviewQuery,MergePreviewStatus as Status};

fn conflict_fixture(format:&str)->(TempDir,String,String,String){
    let d=workspace_fixture(format);let p=d.path();
    std::fs::write(p.join("binary.bin"),b"base\0bytes").unwrap();
    std::fs::write(p.join("ordinary.txt"),b"base\n").unwrap();
    git(p,&["add","--","."]);git(p,&["commit","-qm","base"]);let base=oid(p);
    git(p,&["switch","-qc","left"]);
    std::fs::write(p.join("added.txt"),b"left addition\n").unwrap();
    std::fs::write(p.join("binary.bin"),b"left\0bytes").unwrap();
    std::fs::write(p.join("ordinary.txt"),b"left\n").unwrap();
    git(p,&["add","--","."]);git(p,&["commit","-qm","left"]);let left=oid(p);
    git(p,&["switch","-qc","right",&base]);
    std::fs::write(p.join("added.txt"),b"right addition\n").unwrap();
    std::fs::write(p.join("binary.bin"),b"right\0bytes").unwrap();
    std::fs::write(p.join("ordinary.txt"),b"right\n").unwrap();
    git(p,&["add","--","."]);git(p,&["commit","-qm","right"]);let right=oid(p);
    std::fs::write(p.join("ordinary.txt"),b"local worktree only\n").unwrap();
    (d,base,left,right)
}

#[test]
fn merge_review_gd075_missing_base_binary_refuse_text_merge_both_formats(){
    for fmt in ["sha1","sha256"]{
        let (d,base,left,right)=conflict_fixture(fmt);let p=d.path();
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("actual open")};
        let before=snapshot(p);
        let preview=MergePreviewQuery{tree_id:r.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),..Default::default()};
        let Reply::MergePreview(v)=c.call(Action::MergePreview(preview.clone()))else{panic!("actual conflicts")};
        assert_eq!(v.status,Status::MergePreviewConflict as i32);assert_eq!(v.total,3);assert_eq!(v.base_oid,base);
        assert!(v.result_tree_oid.is_empty());
        for (path,missing) in [(b"added.txt".as_slice(),true),(b"binary.bin",false)]{
            let q=MergeConflictQuery{tree_id:r.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),base_oid:base.clone(),path_key:path.to_vec(),..Default::default()};
            let Reply::MergeConflict(s)=c.call(Action::MergeConflict(q.clone()))else{panic!("actual observed sides")};
            assert_eq!(s.sides.iter().map(|v|v.commit_oid.as_str()).collect::<Vec<_>>(),vec![base.as_str(),left.as_str(),right.as_str()]);
            if missing{
                assert_eq!(s.sides[0].state,Side::ConflictSideMissing as i32);assert!(s.sides[0].object_oid.is_empty());
                assert_eq!(s.sides[1].lines[0].text,"left addition");assert_eq!(s.sides[2].lines[0].text,"right addition");
            }else{
                assert!(s.sides.iter().all(|v|v.state==Side::ConflictSideMetadataOnly as i32&&v.lines.is_empty()&&v.object_oid.len()==left.len()));
                assert_eq!(s.sides[0].byte_length,10);assert_eq!(s.sides[1].byte_length,10);assert_eq!(s.sides[2].byte_length,11);
            }
            let q=MergeConflictQuery{expected_base_blob:s.sides[0].object_oid.clone(),expected_left_blob:s.sides[1].object_oid.clone(),expected_right_blob:s.sides[2].object_oid.clone(),..q};
            for (pref,reuse) in [(0,false),(0,true),(1,false),(2,false)]{
                let reply=c.call(Action::ThreeWayFile(MergeConflictQuery{preference:pref,include_reuse:reuse,..q.clone()}));
                assert!(matches!(reply,Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32 && f.message.contains("缺失基准")), "nonmergeable sides must never yield a text result");
            }
            assert_unchanged(&before,p);
        }
        let q=MergeConflictQuery{tree_id:r.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),base_oid:base.clone(),path_key:b"ordinary.txt".to_vec(),..Default::default()};
        let Reply::MergeConflict(s)=c.call(Action::MergeConflict(q.clone()))else{panic!("actual valid alternative")};
        let Reply::ThreeWayFile(v)=c.call(Action::ThreeWayFile(MergeConflictQuery{expected_base_blob:s.sides[0].object_oid.clone(),expected_left_blob:s.sides[1].object_oid.clone(),expected_right_blob:s.sides[2].object_oid.clone(),..q}))else{panic!("valid three-side preview")};
        assert_eq!(v.conflicts,1);assert!(v.lines.iter().any(|l|l.text=="base"));
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}

// Boundary adapter runs actual native Git merge-tree, records its full output,
// preserves exit 1, and withholds only path records. No fake IPC reply or
// manufactured result tree. Other native commands use the same Git unchanged.
#[cfg(unix)]
#[test]
fn merge_review_gd074_actual_native_conflict_without_path_records_both_formats(){
    use std::os::unix::fs::PermissionsExt;
    fn quote(s:&str)->String{format!("'{}'",s.replace('\'',"'\\''"))}
    for fmt in ["sha1","sha256"]{
        let (d,base,left,right)=conflict_fixture(fmt);let p=d.path();let provider=TempDir::new().unwrap();
        let wrapper=provider.path().join("fixture-git");let trace=provider.path().join("actual-native-output");
        let actual=quote(executable().to_str().unwrap());let trace_arg=quote(trace.to_str().unwrap());let n=left.len()+1;
        let script=format!("#!/bin/sh\nfor arg do\n if [ \"$arg\" = merge-tree ]; then\n  {actual} \"$@\" > {trace_arg}\n  status=$?\n  if [ \"$status\" -eq 1 ]; then\n   dd if={trace_arg} bs=1 count={n} 2>/dev/null\n   exit 1\n  fi\n  cat {trace_arg}\n  exit \"$status\"\n fi\ndone\nexec {actual} \"$@\"\n");
        std::fs::write(&wrapper,script).unwrap();std::fs::set_permissions(&wrapper,std::fs::Permissions::from_mode(0o700)).unwrap();
        let before=snapshot(p);let mut c=Client::new();
        assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:wrapper.to_str().unwrap().into()})),Reply::Hello(h) if h.read_only));
        let Reply::Repository(r)=c.open(p,true)else{panic!("actual open")};
        let q=MergePreviewQuery{tree_id:r.tree_id.clone(),left_oid:left.clone(),right_oid:right.clone(),..Default::default()};
        let reply=c.call(Action::MergePreview(q));let Reply::MergePreview(v)=reply else{panic!("actual conflict boundary: {reply:?}")};
        let raw=std::fs::read(&trace).unwrap();let records=raw.split(|b|*b==0).collect::<Vec<_>>();
        assert_eq!(records[0].len(),left.len());assert!(records.contains(&b"added.txt".as_slice())&&records.contains(&b"binary.bin".as_slice())&&records.contains(&b"ordinary.txt".as_slice()));
        assert_eq!(v.status,Status::MergePreviewConflict as i32);assert_eq!(v.base_oid,base);assert_eq!(v.total,0);
        assert!(v.entries.is_empty()&&!v.truncated&&v.result_tree_oid.is_empty());
        assert!(matches!(c.call(Action::MergeConflict(MergeConflictQuery{tree_id:r.tree_id,left_oid:left,right_oid:right,base_oid:base,path_key:b"added.txt".to_vec(),..Default::default()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}

#[test]
fn merge_gd183_bound_direction_retires_exact_source_and_target_tip_both_formats(){
    use gitdock_core::pb::{MergeDirectionBinding,ConflictPreference};
    for fmt in ["sha1","sha256"]{
        let (d,base,source,target)=conflict_fixture(fmt);let p=d.path();
        let current=|c:&mut Client,l:&str,r:&str|{
            let Reply::Repository(repo)=c.open(p,true)else{panic!("reopen selected repo")};
            let q=MergePreviewQuery{tree_id:repo.tree_id.clone(),left_oid:l.into(),right_oid:r.into(),direction:Some(MergeDirectionBinding{target_ref:"refs/heads/right".into(),source_ref:"refs/heads/left".into(),native_observation:vec![]})};
            let Reply::MergePreview(v)=c.call(Action::MergePreview(q.clone()))else{panic!("actual direction")};
            assert_eq!(v.status,Status::MergePreviewConflict as i32);
            let direction=v.direction.unwrap();assert_eq!(direction.native_observation.len(),32);
            let q=MergeConflictQuery{tree_id:repo.tree_id,left_oid:l.into(),right_oid:r.into(),base_oid:base.clone(),path_key:b"ordinary.txt".to_vec(),direction:Some(direction),..Default::default()};
            let Reply::MergeConflict(s)=c.call(Action::MergeConflict(q.clone()))else{panic!("actual conflict")};
            assert_eq!(s.direction,q.direction);
            MergeConflictQuery{expected_base_blob:s.sides[0].object_oid.clone(),expected_left_blob:s.sides[1].object_oid.clone(),expected_right_blob:s.sides[2].object_oid.clone(),preference:ConflictPreference::Source as i32,..q}
        };
        let mut c=Client::new();c.hello();let before=snapshot(p);let mut q=current(&mut c,&target,&source);
        let Reply::ThreeWayFile(first)=c.call(Action::ThreeWayFile(q.clone()))else{panic!("actual preferred source")};
        assert_eq!(first.original_conflicts,1);assert_eq!(first.conflicts,0);assert_eq!(first.lines[0].text,"left");assert_unchanged(&before,p);
        // Exact old physical scope remains untouched. A downgrade attempt
        // must retire even the original authentic query, not merely fail itself.
        let mut downgrade=q.clone();downgrade.direction=None;
        assert!(matches!(c.call(Action::ThreeWayFile(downgrade)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::ThreeWayFile(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,p);
        q=current(&mut c,&target,&source);
        let mut malformed=q.direction.clone().unwrap();malformed.native_observation[0]^=1;
        let bad=MergePreviewQuery{tree_id:q.tree_id.clone(),left_oid:target.clone(),right_oid:source.clone(),direction:Some(malformed)};
        assert!(matches!(c.call(Action::MergePreview(bad)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::ThreeWayFile(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,p);
        q=current(&mut c,&target,&source);
        assert!(matches!(c.call(Action::ThreeWayFile(q.clone())),Reply::ThreeWayFile(v) if v.original_conflicts==1&&v.conflicts==0));
        assert_unchanged(&before,p);
        // Intentional disposable fixture actor advances the exact same source
        // ref but keeps its original object reachable. No product write.
        let tree=String::from_utf8(git(p,&["rev-parse",&format!("{source}^{{tree}}")])).unwrap().trim().to_owned();
        let source_next=String::from_utf8(git(p,&["commit-tree",&tree,"-p",&source,"-m","source changed"])).unwrap().trim().to_owned();
        git(p,&["update-ref","refs/heads/left",&source_next,&source]);let moved=snapshot(p);
        assert!(matches!(c.call(Action::ThreeWayFile(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&moved,p);
        // Returning the ref to the old object after a known stale refusal
        // cannot resurrect a retained direction; a fresh preview is required.
        git(p,&["update-ref","refs/heads/left",&source,&source_next]);let returned=snapshot(p);
        assert!(matches!(c.call(Action::ThreeWayFile(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&returned,p);
        git(p,&["update-ref","refs/heads/left",&source_next,&source]);let moved=snapshot(p);
        let q2=current(&mut c,&target,&source_next);
        let Reply::ThreeWayFile(second)=c.call(Action::ThreeWayFile(q2.clone()))else{panic!("fresh current source")};
        assert_ne!(q.direction,q2.direction);assert_eq!(second.lines[0].text,"left");assert_unchanged(&moved,p);
        let tree=String::from_utf8(git(p,&["rev-parse",&format!("{target}^{{tree}}")])).unwrap().trim().to_owned();
        let next=String::from_utf8(git(p,&["commit-tree",&tree,"-p",&target,"-m","target changed"])).unwrap().trim().to_owned();
        git(p,&["update-ref","refs/heads/right",&next,&target]);let moved=snapshot(p);
        assert!(matches!(c.call(Action::ThreeWayFile(q2)),Reply::Failure(_)));assert_unchanged(&moved,p);
        let q3=current(&mut c,&next,&source_next);
        let Reply::ThreeWayFile(third)=c.call(Action::ThreeWayFile(q3))else{panic!("fresh current target")};
        assert_eq!(third.lines[0].text,"left");assert_unchanged(&moved,p);c.close_cleanly();assert_unchanged(&moved,p);
    }
}
