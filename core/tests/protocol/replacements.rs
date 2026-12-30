use super::*;
use sha2::{Digest,Sha256};
#[test]
fn replacements_observe_packed_loose_missing_and_type_mismatch_both_formats(){
    use gitdock_core::pb::ReplacementQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();std::fs::write(dir.join("a"),b"old\n").unwrap();
        git(dir,&["add","a"]);git(dir,&["commit","-qm","initial"]);let src=oid(dir);
        let blob=String::from_utf8(git(dir,&["rev-parse","HEAD:a"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=||Action::Replacements(ReplacementQuery{tree_id:repo.tree_id.clone()});
        let Reply::Replacements(v)=c.call(req())else{panic!("empty")};assert_eq!(v.total,0);
        let reference=format!("refs/replace/{src}");git(dir,&["update-ref",&reference,&blob]);git(dir,&["--no-replace-objects","pack-refs","--all"]);
        let before=snapshot(dir);let Reply::Replacements(v)=c.call(req())else{panic!("packed")};
        assert_eq!(v.total,1);let row=&v.rows[0];assert_eq!((&row.original,&row.replacement),(&src,&blob));
        assert_eq!((&*row.original_type,&*row.replacement_type),("commit","blob"));assert_eq!(before,snapshot(dir));
        let rep=dir.join(".git/refs/replace");std::fs::create_dir_all(&rep).unwrap();let unknown="1".repeat(src.len());let missing="2".repeat(src.len());
        std::fs::write(rep.join(&src),format!("{unknown}\n")).unwrap();std::fs::write(rep.join(&missing),format!("{blob}\n")).unwrap();
        let before=snapshot(dir);let Reply::Replacements(v)=c.call(req())else{panic!("loose")};assert_eq!(v.total,2);
        assert!(v.rows.iter().any(|r|r.original==src&&r.original_type=="commit"&&r.replacement==unknown&&r.replacement_type.is_empty()));
        assert!(v.rows.iter().any(|r|r.original==missing&&r.original_type.is_empty()&&r.replacement_type=="blob"));
        assert_eq!(before,snapshot(dir));
        for i in 1..=101{let key=format!("{i:0width$x}",width=src.len());std::fs::write(rep.join(key),format!("{blob}\n")).unwrap();}
        let Reply::Replacements(v)=c.call(req())else{panic!("capped page")};assert_eq!((v.total,v.rows.len()),(103,100));assert!(v.rows.windows(2).all(|pair|pair[0].original<pair[1].original));
        std::fs::write(rep.join(&src),b"ref: refs/heads/main\n").unwrap();assert!(matches!(c.call(req()),Reply::Failure(_)));
        std::fs::write(rep.join(&src),format!("{unknown}\n")).unwrap();
        std::fs::write(dir.join(".git/objects/info/alternates"),b"\n").unwrap();
        assert!(matches!(c.call(req()),Reply::Failure(_)));std::fs::remove_file(dir.join(".git/objects/info/alternates")).unwrap();
        git(dir,&["config","includeIf.gitdir:x.path","outside"]);assert!(matches!(c.call(req()),Reply::Failure(_)));
    }
}

#[test]
fn actual_first_replacement_private_ref_readback_raw_objects_source_unchanged_both_formats(){
    use gitdock_core::pb::ReplacementPrivateQuery;
    let pinned=cfg!(target_os="linux")&&option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(executable()).unwrap())).as_str());
    if cfg!(target_os="linux")&&!pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();let cache=TempDir::new().unwrap();
        std::fs::write(dir.join("a"),b"old\n").unwrap();git(dir,&["add","a"]);git(dir,&["commit","-qm","initial"]);let old=oid(dir);
        std::fs::write(dir.join("a"),b"new\n").unwrap();git(dir,&["add","a"]);git(dir,&["commit","-qm","second"]);let new=oid(dir);
        let blob=String::from_utf8(git(dir,&["rev-parse","HEAD:a"])).unwrap().trim().to_owned();
        std::fs::write(dir.join("a"),b"live distinct\n").unwrap();
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let request=|a:&str,b:&str,approve|Action::ReplacementPrivate(ReplacementPrivateQuery{tree_id:repo.tree_id.clone(),original_oid:a.into(),replacement_oid:b.into(),explicitly_private_only:approve});
        let before=snapshot(dir);
        assert!(matches!(c.call(request(&old,&new,false)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(request(&old[..7],&new,true)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        let reply=c.call(request(&old,&new,true));
        if !pinned{assert!(matches!(reply,Reply::Failure(_)));assert_eq!(before,snapshot(dir));continue;}
        let Reply::ReplacementPrivate(v)=reply else{panic!("native private replacement {reply:?}")};
        assert_eq!(v.status,"private_only");assert!(v.source_unchanged&&v.original_objects_verified&&v.private_native_ref_verified&&!v.source_execution_allowed&&!v.cycle_risk);
        assert_eq!((&*v.original_type,&*v.replacement_type),("commit","commit"));assert_eq!(v.private_ref,format!("refs/replace/{old}"));assert_eq!(v.private_ref_target,new);
        for (id,digest,size) in [(&old,&v.original_raw_sha256,v.original_bytes),(&new,&v.replacement_raw_sha256,v.replacement_bytes)]{
            let bytes=git(dir,&["--no-replace-objects","cat-file","commit",id]);assert_eq!(*digest,format!("{:x}",Sha256::digest(&bytes)));assert_eq!(size,bytes.len() as u64);
        }
        assert_eq!(before,snapshot(dir));assert_eq!(v.source_snapshot_sha256.len(),64);
        // Duplicate preview can safely allocate an independent private cache;
        // neither repetition ever publishes a source task or reference.
        let Reply::ReplacementPrivate(repeat)=c.call(request(&old,&new,true))else{panic!("repeat private")};assert_eq!(repeat,v);assert_eq!(before,snapshot(dir));
        let Reply::ReplacementPrivate(mismatch)=c.call(request(&old,&blob,true))else{panic!("type mismatch")};
        assert_eq!(mismatch.status,"type_mismatch");assert_eq!((&*mismatch.original_type,&*mismatch.replacement_type),("commit","blob"));assert!(mismatch.original_objects_verified&&!mismatch.private_native_ref_verified&&!mismatch.source_execution_allowed);assert_eq!(before,snapshot(dir));
        let Reply::ReplacementPrivate(missing)=c.call(request(&old,&"1".repeat(old.len()),true))else{panic!("missing")};assert_eq!(missing.status,"missing");assert!(!missing.original_objects_verified&&!missing.private_native_ref_verified);assert_eq!(before,snapshot(dir));
        let Reply::ReplacementPrivate(cycle)=c.call(request(&old,&old,true))else{panic!("self cycle")};assert_eq!(cycle.status,"cycle");assert!(cycle.cycle_risk&&!cycle.private_native_ref_verified);assert_eq!(before,snapshot(dir));
        // Actual occupied/cyclic mapping is inserted by external fixture CLI
        // only. Dot must not overwrite or apply it to normal source reads.
        git(dir,&["--no-replace-objects","update-ref",&format!("refs/replace/{old}"),&new]);let occupied=snapshot(dir);
        let Reply::ReplacementPrivate(v)=c.call(request(&old,&new,true))else{panic!("occupied")};assert_eq!(v.status,"occupied");assert_eq!(v.existing_mapping_count,1);assert_eq!(v.occupied_target_oid,new);assert!(!v.private_native_ref_verified&&!v.source_execution_allowed);
        let Reply::ReplacementPrivate(reverse)=c.call(request(&new,&old,true))else{panic!("reverse cycle")};assert_eq!(reverse.status,"cycle");assert!(reverse.cycle_risk&&!reverse.private_native_ref_verified);assert_eq!(occupied,snapshot(dir));
        let Reply::Replacements(inv)=c.call(Action::Replacements(gitdock_core::pb::ReplacementQuery{tree_id:repo.tree_id.clone()}))else{panic!("existing inventory")};assert_eq!(inv.total,1);assert_eq!((&inv.rows[0].original,&inv.rows[0].replacement),(&old,&new));assert_eq!(occupied,snapshot(dir));
    }
}
