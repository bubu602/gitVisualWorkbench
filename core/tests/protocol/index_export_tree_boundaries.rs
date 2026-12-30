use super::*;
use gitdock_core::pb::{IndexObjectQuery,PrivateExportQuery,IndexConflictQuery,IndexPreflightBlockerReason as Reason,CommitConstructQuery};
use sha2::{Digest,Sha256};

fn fixed_oid(p:&Path,expr:&str)->String{String::from_utf8(git(p,&["rev-parse",expr])).unwrap().trim().into()}
fn native_failure(p:&Path,args:&[&str])->std::process::Output{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    cmd.current_dir(p).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).args(args).output().unwrap()
}

#[test]
fn index_export_tree_gd099_gd101_actual_unmerged_batch_and_conflict_handoff_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        std::fs::create_dir(p.join("nested")).unwrap();std::fs::write(p.join("nested/good.txt"),b"HEAD good\n").unwrap();
        std::fs::write(p.join("conflict.txt"),b"base conflict\n").unwrap();std::fs::write(p.join("deleted.txt"),b"base deleted\n").unwrap();
        git(p,&["add","."]);git(p,&["commit","-qm","base"]);let base=oid(p);let base_tree=fixed_oid(p,"HEAD^{tree}");
        git(p,&["switch","-qc","left"]);std::fs::write(p.join("conflict.txt"),b"left conflict\n").unwrap();git(p,&["rm","deleted.txt"]);git(p,&["commit","-qam","left"]);let left=oid(p);
        git(p,&["switch","-qc","right",&base]);std::fs::write(p.join("conflict.txt"),b"right conflict\n").unwrap();std::fs::write(p.join("deleted.txt"),b"right modified\n").unwrap();git(p,&["commit","-qam","right"]);let right=oid(p);
        git(p,&["switch","left"]);let merge=native_failure(p,&["merge","--no-ff","--no-commit","right"]);assert_eq!(merge.status.code(),Some(1));
        std::fs::write(p.join("nested/good.txt"),b"staged good\n").unwrap();git(p,&["add","nested/good.txt"]);let good=fixed_oid(p,":nested/good.txt");std::fs::write(p.join("nested/good.txt"),b"dirty good\n").unwrap();
        let c1=fixed_oid(p,&format!("{base}:conflict.txt"));let c2=fixed_oid(p,&format!("{left}:conflict.txt"));let c3=fixed_oid(p,&format!("{right}:conflict.txt"));
        let d1=fixed_oid(p,&format!("{base}:deleted.txt"));let d3=fixed_oid(p,&format!("{right}:deleted.txt"));
        let raw=git(p,&["ls-files","--stage","-z"]);let native=[format!("100644 {c1} 1\tconflict.txt"),format!("100644 {c2} 2\tconflict.txt"),format!("100644 {c3} 3\tconflict.txt"),format!("100644 {d1} 1\tdeleted.txt"),format!("100644 {d3} 3\tdeleted.txt"),format!("100644 {good} 0\tnested/good.txt")].join("\0")+"\0";assert_eq!(raw,native.into_bytes());
        // Independent actual write-tree rejection in this disposable fixture.
        // Do it before the source invariance snapshot for the product calls.
        let failed=native_failure(p,&["write-tree"]);assert!(!failed.status.success());assert!(String::from_utf8_lossy(&failed.stderr).contains("unmerged"));
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open actual merge")};let before=snapshot(p);
        let query=PrivateExportQuery{tree_id:r.tree_id.clone(),mode:"index".into(),confirm_private:true,paths:vec![b"nested/good.txt".to_vec(),b"conflict.txt".to_vec()],..Default::default()};
        let Reply::PrivateExport(ex)=c.call(Action::PrivateExport(query.clone()))else{panic!("actual mixed export blocked")};
        assert_eq!(ex.status,"blocked_special_or_conflict");assert!(ex.private_only&&!ex.private_output_verified&&ex.output_path.is_empty()&&ex.rows.is_empty());assert_eq!(ex.conflicts,["conflict.txt"]);assert_eq!(ex.blockers.len(),1);assert_eq!(ex.index_identity.len(),64);
        let b=&ex.blockers[0];assert_eq!(b.reason,Reason::IndexPreflightUnmerged as i32);let row=b.row.as_ref().unwrap();assert_eq!(row.path_key,b"conflict.txt");assert_eq!(row.stages.iter().map(|s|(s.stage,s.oid.as_str())).collect::<Vec<_>>(),vec![(1,c1.as_str()),(2,c2.as_str()),(3,c3.as_str())]);assert_unchanged(&before,p);
        let Reply::PrivateExport(all)=c.call(Action::PrivateExport(PrivateExportQuery{all:true,paths:vec![],expected_snapshot:ex.snapshot_id.clone(),expected_index_identity:ex.index_identity.clone(),..query.clone()}))else{panic!("all actual conflicts")};
        assert_eq!(all.conflicts,["conflict.txt","deleted.txt"]);assert_eq!(all.blockers.len(),2);assert!(all.rows.is_empty()&&all.output_path.is_empty());
        assert_eq!(all.blockers[1].row.as_ref().unwrap().stages.iter().map(|s|(s.stage,s.oid.as_str())).collect::<Vec<_>>(),vec![(1,d1.as_str()),(3,d3.as_str())]);
        // A selected normal path can independently be exported from the
        // actual index, ignoring its dirty working file, to app-owned cache.
        let Reply::PrivateExport(one)=c.call(Action::PrivateExport(PrivateExportQuery{paths:vec![b"nested/good.txt".to_vec()],expected_snapshot:ex.snapshot_id.clone(),expected_index_identity:ex.index_identity.clone(),..query.clone()}))else{panic!("actual selected good output")};
        assert_eq!(one.status,"private_exported");assert!(one.private_output_verified&&one.blockers.is_empty());assert_eq!(one.rows.len(),1);let row=&one.rows[0];assert_eq!(row.path_key,b"nested/good.txt");assert_eq!(row.oid,good);assert!(row.readback_verified);assert_eq!(row.sha256,format!("{:x}",Sha256::digest(b"staged good\n")));
        let private=PathBuf::from(one.output_path);assert_eq!(std::fs::read(private.join("nested/good.txt")).unwrap(),b"staged good\n");assert!(!private.starts_with(p));assert_unchanged(&before,p);
        assert!(matches!(c.call(Action::PrivateExport(PrivateExportQuery{external_destination:true,..query.clone()})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        let Reply::IndexObject(tree)=c.call(Action::IndexObject(IndexObjectQuery{tree_id:r.tree_id.clone(),mode:"write_tree".into(),..Default::default()}))else{panic!("actual write tree block")};
        assert_eq!(tree.status,"conflict");assert!(tree.private_only&&tree.tree_oid.is_empty());assert_eq!(tree.snapshot_id,ex.snapshot_id);assert_eq!(tree.index_identity,ex.index_identity);assert_eq!(tree.blockers,all.blockers);
        assert!(matches!(c.call(Action::CommitConstruct(CommitConstructQuery{tree_id:r.tree_id.clone(),mode:"commit".into(),tree_oid:base_tree,parents:vec![left.clone()],message:"must not create".into(),from_private_index:true,expected_index_snapshot:tree.snapshot_id.clone(),..Default::default()})),Reply::Failure(_)));
        let conflict=IndexConflictQuery{tree_id:r.tree_id.clone(),snapshot_id:tree.snapshot_id.clone(),expected_index_identity:tree.index_identity.clone(),path_key:b"deleted.txt".to_vec(),..Default::default()};
        let Reply::IndexConflict(v)=c.call(Action::IndexConflict(conflict.clone()))else{panic!("actual selected blocker handoff")};assert_eq!(v.sequence,"merge");assert_eq!(v.sides[0].oid,d1);assert_eq!(v.sides[1].status,"missing");assert_eq!(v.sides[2].oid,d3);
        assert!(matches!(c.call(Action::IndexConflict(IndexConflictQuery{path_key:b"nested/good.txt".to_vec(),..conflict.clone()})),Reply::Failure(_)));assert_unchanged(&before,p);
        // Disposable external actor replaces the index with new selected bytes.
        std::fs::write(p.join("nested/good.txt"),b"new staged bytes\n").unwrap();git(p,&["add","nested/good.txt"]);let after_external=snapshot(p);
        assert!(matches!(c.call(Action::IndexConflict(conflict)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::PrivateExport(PrivateExportQuery{expected_snapshot:ex.snapshot_id,expected_index_identity:ex.index_identity,..query})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&after_external,p);c.close_cleanly();assert!(!private.exists());assert_unchanged(&after_external,p);
    }
}
