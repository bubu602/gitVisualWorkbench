use super::*;
use gitdock_core::pb::{IndexConflictQuery,IndexInspectQuery,IndexObjectQuery};

fn oid_at(dir:&Path,expr:&str)->String{String::from_utf8(git(dir,&["rev-parse",expr])).unwrap().trim().into()}
fn fixture_merge(dir:&Path){
    let mut command=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(k);}}
    let out=command.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .args(["merge","--no-ff","--no-commit","right"]).output().unwrap();assert_eq!(out.status.code(),Some(1),"{:?}",out.stderr);
}
#[cfg(unix)]
fn same_bytes_new_index(dir:&Path){
    let original=dir.join(".git/index");let changed=dir.join(".git/fixture-replacement");
    std::fs::write(&changed,std::fs::read(&original).unwrap()).unwrap();std::fs::rename(changed,original).unwrap();
}

#[test]
fn index_mode_gd097_actual_missing_stage_distinct_from_existing_empty_blob_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();std::fs::write(p.join("deleted.txt"),b"base\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);let base=oid(p);
        git(p,&["switch","-qc","left"]);git(p,&["rm","deleted.txt"]);std::fs::write(p.join("added.txt"),b"left\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","left"]);let left=oid(p);
        git(p,&["switch","-qc","right",&base]);std::fs::write(p.join("deleted.txt"),b"").unwrap();std::fs::write(p.join("added.txt"),b"right addition\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","right"]);let right=oid(p);
        git(p,&["switch","left"]);fixture_merge(p);
        let base_deleted=oid_at(p,&format!("{base}:deleted.txt"));let left_added=oid_at(p,&format!("{left}:added.txt"));let right_added=oid_at(p,&format!("{right}:added.txt"));let empty=oid_at(p,&format!("{right}:deleted.txt"));
        let native=git(p,&["ls-files","--stage","-z"]);
        let native_expected=[format!("100644 {left_added} 2\tadded.txt"),format!("100644 {right_added} 3\tadded.txt"),format!("100644 {base_deleted} 1\tdeleted.txt"),format!("100644 {empty} 3\tdeleted.txt")].join("\0")+"\0";
        assert_eq!(native,native_expected.into_bytes());
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open actual conflict")};let before=snapshot(p);
        let query=IndexInspectQuery{tree_id:r.tree_id.clone(),path_prefix:vec![],conflicts_only:true};
        let Reply::IndexInspect(v)=c.call(Action::IndexInspect(query.clone()))else{panic!("actual native index")};assert_eq!(v.rows.len(),2);assert_eq!(v.snapshot_id.len(),64);assert_eq!(v.index_identity.len(),64);
        for (path,missing,existing) in [(b"added.txt".as_slice(),1u32,vec![(2,left_added.as_str()),(3,right_added.as_str())]),(b"deleted.txt",2u32,vec![(1,base_deleted.as_str()),(3,empty.as_str())]) ]{
            let row=v.rows.iter().find(|r|r.path_key==path).unwrap();
            assert_eq!(row.stages.iter().map(|s|(s.stage,s.oid.as_str())).collect::<Vec<_>>(),existing);
            let q=IndexConflictQuery{tree_id:r.tree_id.clone(),snapshot_id:v.snapshot_id.clone(),expected_index_identity:v.index_identity.clone(),path_key:path.to_vec(),..Default::default()};
            let Reply::IndexConflict(x)=c.call(Action::IndexConflict(q.clone()))else{panic!("actual conflict sides")};
            assert_eq!(x.query,Some(q));assert_eq!(x.sequence,"merge");let none=&x.sides[(missing-1)as usize];assert_eq!(none.stage,missing);assert_eq!(none.status,"missing");assert!(none.oid.is_empty()&&none.mode==0&&none.byte_length==0&&none.total_lines==0&&none.lines.is_empty());
            if missing==2{let present=&x.sides[2];assert_eq!(present.status,"text");assert_eq!(present.oid,empty);assert_eq!(present.mode,0o100644);assert_eq!(present.byte_length,0);assert!(present.lines.is_empty());}
            assert_unchanged(&before,p);
        }
        #[cfg(unix)]{
            let old=IndexConflictQuery{tree_id:r.tree_id.clone(),snapshot_id:v.snapshot_id.clone(),expected_index_identity:v.index_identity.clone(),path_key:b"deleted.txt".to_vec(),..Default::default()};
            same_bytes_new_index(p);
            assert!(matches!(c.call(Action::IndexConflict(old.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
            let Reply::IndexInspect(new)=c.call(Action::IndexInspect(query))else{panic!("fresh identical bytes, new physical index")};
            assert_eq!(new.snapshot_id,v.snapshot_id);assert_ne!(new.index_identity,v.index_identity);
            assert!(matches!(c.call(Action::IndexConflict(IndexConflictQuery{expected_index_identity:new.index_identity,..old})),Reply::IndexConflict(_)));
        }
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}

#[cfg(target_os="linux")]
#[test]
fn index_mode_gd098_selected_actual_live_differs_and_mode_only_fresh_snapshot_both_formats(){
    use std::os::unix::fs::PermissionsExt;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();let name="focus.txt";
        std::fs::write(p.join(name),b"head\n").unwrap();std::fs::write(p.join("other.txt"),b"other\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","base"]);
        std::fs::write(p.join(name),b"index\n").unwrap();git(p,&["add",name]);let staged=oid_at(p,":focus.txt");
        let live=b"live raw\r\nTOKEN=FIXTURE_NEVER_RETURN\n";std::fs::write(p.join(name),live).unwrap();
        let live_oid=String::from_utf8(git(p,&["hash-object","--no-filters","--",name])).unwrap().trim().to_owned();
        let mode=std::fs::metadata(p.join(name)).unwrap().permissions().mode();
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let inspect=IndexInspectQuery{tree_id:r.tree_id.clone(),path_prefix:name.as_bytes().to_vec(),conflicts_only:false};
        let Reply::IndexInspect(v)=c.call(Action::IndexInspect(inspect.clone()))else{panic!("actual selected index")};
        let q=IndexObjectQuery{tree_id:r.tree_id.clone(),mode:"chmod".into(),path_key:name.as_bytes().to_vec(),executable:true,expected_snapshot:v.snapshot_id.clone(),expected_index_identity:v.index_identity.clone(),explicitly_verify_live:true,..Default::default()};
        let Reply::IndexObject(x)=c.call(Action::IndexObject(q.clone()))else{panic!("actual live difference")};
        assert_eq!(x.selection,Some(q.clone()));assert_eq!(x.status,"mode_blocked_live_differs");assert!(x.private_only&&x.live_raw_verified&&!x.private_mode_candidate_verified);
        assert_eq!(x.content_oid,staged);assert_eq!(x.live_oid,live_oid);assert_eq!(x.live_bytes,live.len() as u64);assert_eq!((x.old_mode,x.new_mode),(0o100644,0o100755));
        let selected=x.rows.iter().find(|r|r.path_key==name.as_bytes()).unwrap();assert_eq!(selected.stages[0].mode,0o100644);assert_eq!(selected.stages[0].oid,staged);
        assert!(!x.encode_to_vec().windows(b"FIXTURE_NEVER_RETURN".len()).any(|w|w==b"FIXTURE_NEVER_RETURN"));
        let other=x.rows.iter().find(|r|r.path_key==b"other.txt").unwrap().clone();assert_unchanged(&before,p);
        let Reply::IndexObject(legacy)=c.call(Action::IndexObject(IndexObjectQuery{explicitly_verify_live:false,expected_index_identity:String::new(),..q.clone()}))else{panic!("legacy private simulation")};assert_eq!(legacy.status,"mode_simulated_live_unverified");assert!(legacy.live_oid.is_empty()&&!legacy.live_raw_verified);
        assert!(matches!(c.call(Action::IndexObject(IndexObjectQuery{expected_snapshot:String::new(),..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::IndexObject(IndexObjectQuery{expected_index_identity:String::new(),..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::IndexObject(IndexObjectQuery{production_write:true,..q.clone()})),Reply::Failure(_)));
        std::fs::write(p.join(name),b"index\n").unwrap();
        let before=snapshot(p);
        let Reply::IndexInspect(fresh)=c.call(Action::IndexInspect(inspect.clone()))else{panic!("fresh chosen index")};
        let q=IndexObjectQuery{expected_snapshot:fresh.snapshot_id.clone(),expected_index_identity:fresh.index_identity.clone(),..q};
        let Reply::IndexObject(x)=c.call(Action::IndexObject(q.clone()))else{panic!("actual same raw content mode")};
        assert_eq!(x.status,"mode_simulated_live_verified");assert!(x.live_raw_verified&&x.private_mode_candidate_verified&&x.private_only);assert_eq!(x.live_oid,staged);
        let selected=x.rows.iter().find(|r|r.path_key==name.as_bytes()).unwrap();assert_eq!(selected.stages[0].mode,0o100755);assert_eq!(selected.stages[0].oid,staged);
        assert_eq!(x.rows.iter().find(|r|r.path_key==b"other.txt").unwrap(),&other);assert_eq!(std::fs::metadata(p.join(name)).unwrap().permissions().mode(),mode);assert_unchanged(&before,p);
        // Same bytes in a physically replaced file do not preserve the old
        // selection. A fresh explicit index review restores permission.
        same_bytes_new_index(p);
        assert!(matches!(c.call(Action::IndexObject(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::IndexInspect(replaced)=c.call(Action::IndexInspect(inspect.clone()))else{panic!("fresh replaced raw index")};assert_eq!(replaced.snapshot_id,fresh.snapshot_id);assert_ne!(replaced.index_identity,fresh.index_identity);
        let q=IndexObjectQuery{expected_index_identity:replaced.index_identity,..q};
        assert!(matches!(c.call(Action::IndexObject(q.clone())),Reply::IndexObject(x) if x.private_mode_candidate_verified));
        std::fs::write(p.join(name),b"newly staged\n").unwrap();git(p,&["add",name]);let after_external=snapshot(p);
        assert!(matches!(c.call(Action::IndexObject(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&after_external,p);
        c.close_cleanly();assert_unchanged(&after_external,p);
    }
}
