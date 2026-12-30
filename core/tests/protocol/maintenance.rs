use super::*;
use gitdock_core::pb::{MaintenanceSpaceQuery,MaintenancePackQuery};
#[test]
fn maintenance_real_protocol_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","maintenance fixture"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let space=||Action::MaintenanceSpace(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);
        let Reply::MaintenanceSpace(l)=c.call(space())else{panic!("loose")};
        assert!(l.loose_count>0&&l.loose_bytes>0&&l.pack_count==0);
        assert_eq!(before,snapshot(dir));
        git(dir,&["repack","-ad"]);
        let before=snapshot(dir);
        let Reply::MaintenanceSpace(p)=c.call(space())else{panic!("pack")};
        assert!(p.pack_count==1&&p.pack_bytes>0&&p.packed_count>0);
        let id=&p.pack_ids[0];
        let pack=|id:&str|Action::MaintenancePack(MaintenancePackQuery{tree_id:repo.tree_id.clone(),pack_id:id.into()});
        let Reply::MaintenancePack(v)=c.call(pack(id))else{panic!("verify")};
        assert!(v.verified&&!v.rows.is_empty()&&v.rows.iter().all(|r|r.offset>0));
        let index=|id:&str|Action::MaintenanceIndex(MaintenancePackQuery{tree_id:repo.tree_id.clone(),pack_id:id.into()});
        let Reply::MaintenanceIndex(ix)=c.call(index(id))else{panic!("index")};
        assert!(ix.verified&&!ix.rows.is_empty()&&ix.rows.len()==v.rows.len());
        for row in &ix.rows{assert!(row.crc32.len()==8&&v.rows.iter().any(|r|r.oid==row.oid&&r.offset==row.offset&&r.object_type==row.object_type));}
        assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(index("../outside")),Reply::Failure(_)));
        assert!(matches!(c.call(pack("../outside")),Reply::Failure(_)));
        assert!(matches!(c.call(Action::MaintenanceSpace(MaintenanceSpaceQuery{tree_id:"old".into()})),Reply::Failure(_)));
        let idx=dir.join(".git/objects/pack").join(format!("pack-{id}.idx"));
        let index_bytes=std::fs::read(&idx).unwrap();
        let mut perms=std::fs::metadata(&idx).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)] perms.set_readonly(false);
        std::fs::set_permissions(&idx,perms).unwrap();
        std::fs::write(&idx,&index_bytes[..index_bytes.len()/2]).unwrap();
        let Reply::MaintenanceIndex(ix)=c.call(index(id))else{panic!("truncated index")};
        assert!(!ix.verified&&ix.rows.is_empty());
        std::fs::write(&idx,&index_bytes).unwrap();
        let file=dir.join(".git/objects/pack").join(format!("pack-{id}.pack"));
        let bytes=std::fs::read(&file).unwrap();
        // Git deliberately installs pack files read-only. The test fixture
        // alone authorizes making its disposable copy writable to corrupt it.
        let mut permissions=std::fs::metadata(&file).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;permissions.set_mode(0o600);}
        #[cfg(windows)] permissions.set_readonly(false);
        std::fs::set_permissions(&file,permissions).unwrap();
        std::fs::write(&file,&bytes[..bytes.len()/2]).unwrap();
        let Reply::MaintenancePack(v)=c.call(pack(id))else{panic!("corrupt")};
        assert!(!v.verified&&v.rows.is_empty());
        std::fs::remove_file(&file).unwrap();
        let Reply::MaintenancePack(v)=c.call(pack(id))else{panic!("missing")};
        assert!(!v.verified&&v.missing_pair);
        let Reply::MaintenanceIndex(ix)=c.call(index(id))else{panic!("missing pack index")};
        assert!(!ix.verified&&ix.missing_pair&&ix.rows.is_empty());
        std::fs::rename(dir.join(".git/objects"),dir.join(".git/objects-away")).unwrap();
        assert!(matches!(c.call(space()),Reply::Failure(f) if f.code==ErrorCode::GitFailed as i32));
        std::fs::rename(dir.join(".git/objects-away"),dir.join(".git/objects")).unwrap();
    }
}
#[test]
fn maintenance_prune_packed_preview_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","duplicate fixture"]);
        // No -d: retain loose objects after the pack is created.
        git(dir,&["repack","-a"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=||Action::MaintenancePrunePacked(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);
        let Reply::MaintenancePrunePacked(v)=c.call(q())else{panic!("preview")};
        assert!(v.verified&&v.candidate_count>0);
        assert_eq!(v.rows.iter().filter(|row|row.candidate).count(),v.candidate_count as usize);
        for row in v.rows.iter().filter(|row|row.candidate){
            assert!(!row.verified_pack_id.is_empty());
            assert!(dir.join(".git/objects").join(&row.oid[..2]).join(&row.oid[2..]).is_file());
        }
        assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(Action::MaintenancePrunePacked(MaintenanceSpaceQuery{tree_id:"stale".into()})),Reply::Failure(_)));
        let id=&v.rows.iter().find(|row|row.candidate).unwrap().verified_pack_id;
        let file=dir.join(".git/objects/pack").join(format!("pack-{id}.pack"));
        let data=std::fs::read(&file).unwrap();let mut perms=std::fs::metadata(&file).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)] perms.set_readonly(false);
        std::fs::set_permissions(&file,perms).unwrap();
        std::fs::write(&file,&data[..data.len()/2]).unwrap();
        let corrupted=snapshot(dir);
        assert!(matches!(c.call(q()),Reply::Failure(_)));
        assert_eq!(corrupted,snapshot(dir));
    }
}
#[test]
fn maintenance_derived_indexes_real_protocol_both_formats(){
    use gitdock_core::pb::{MaintenanceGraphQuery,MaintenanceIndexCheck};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","first"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let g=|top_only|Action::MaintenanceGraph(MaintenanceGraphQuery{tree_id:repo.tree_id.clone(),top_only});
        let m=||Action::MaintenanceMidx(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);
        let Reply::MaintenanceGraph(empty)=c.call(g(false))else{panic!("missing graph")};
        assert!(!empty.exists&&!empty.verified);
        let Reply::MaintenanceMidx(empty)=c.call(m())else{panic!("missing midx")};
        assert!(!empty.exists&&!empty.verified);assert_eq!(before,snapshot(dir));
        git(dir,&["commit-graph","write","--reachable","--split=no-merge"]);
        git(dir,&["commit","--allow-empty","-qm","second"]);
        git(dir,&["commit-graph","write","--reachable","--split=no-merge"]);
        git(dir,&["repack","-a"]);git(dir,&["multi-pack-index","write"]);
        let before=snapshot(dir);
        let Reply::MaintenanceGraph(v)=c.call(g(false))else{panic!("verify graph")};
        assert!(v.exists&&v.verified&&v.layers.len()==2&&v.layers.iter().all(|r|r.check==MaintenanceIndexCheck::Verified as i32));
        let Reply::MaintenanceGraph(top)=c.call(g(true))else{panic!("top graph")};
        assert!(top.exists&&top.verified&&top.top_only&&top.layers.len()==2);
        assert_eq!(top.layers[0].check,MaintenanceIndexCheck::NotChecked as i32);
        let Reply::MaintenanceMidx(v)=c.call(m())else{panic!("verify midx")};
        assert!(v.exists&&v.verified&&v.pack_count==1&&v.layers.len()==1);
        assert_eq!(before,snapshot(dir));
        // Verify that a forged path-bearing PNAM record is refused before
        // Git receives the bytes, and no partial success is shown.
        let midx=dir.join(".git/objects/pack/multi-pack-index");
        let mut raw=std::fs::read(&midx).unwrap();
        let at=raw.windows(5).position(|w|w==b"pack-").unwrap();raw[at..at+5].copy_from_slice(b"../xx");
        let mut perms=std::fs::metadata(&midx).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)] perms.set_readonly(false);
        std::fs::set_permissions(&midx,perms).unwrap();std::fs::write(&midx,&raw).unwrap();
        let before=snapshot(dir);
        assert!(matches!(c.call(m()),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn maintenance_integrity_real_protocol_both_formats(){
    use gitdock_core::pb::{MaintenanceIntegrityQuery,MaintenanceIntegrityKind as K};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        git(dir,&["commit","--allow-empty","-qm","temporary tip"]);let dangling=oid(dir);
        git(dir,&["update-ref","refs/heads/main",&base]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|ignore_reflogs|Action::MaintenanceIntegrity(MaintenanceIntegrityQuery{tree_id:repo.tree_id.clone(),ignore_reflogs,reachability:true});
        let before=snapshot(dir);
        let Reply::MaintenanceIntegrity(include)=c.call(q(false))else{panic!("include reflog")};
        assert!(include.complete&&!include.rows.iter().any(|r|r.oid==dangling));assert!(include.root_count>=2);
        let Reply::MaintenanceIntegrity(ignore)=c.call(q(true))else{panic!("ignore reflog")};
        assert!(ignore.complete&&ignore.rows.iter().any(|r|r.oid==dangling&&r.kind==K::Dangling as i32));
        assert!(ignore.rows.iter().any(|r|r.oid==dangling&&r.kind==K::Unreachable as i32));assert_eq!(before,snapshot(dir));
        let outside=dir.join(".git/refs/heads/unsafe");
        std::fs::write(&outside,"ref: ../../external\n").unwrap();
        let before=snapshot(dir);assert!(matches!(c.call(q(false)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        std::fs::remove_file(outside).unwrap();
        let missing=dir.join(".git/objects").join(&base[..2]).join(&base[2..]);
        let mut perms=std::fs::metadata(&missing).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)] perms.set_readonly(false);
        std::fs::set_permissions(&missing,perms).unwrap();std::fs::remove_file(missing).unwrap();
        let before=snapshot(dir);
        let Reply::MaintenanceIntegrity(v)=c.call(q(false))else{panic!("missing object")};
        assert!(!v.complete&&v.rows.iter().any(|r|r.kind==K::Damaged as i32||r.kind==K::Missing as i32));
        assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn maintenance_repack_and_refs_simulation_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","old pack root"]);git(dir,&["repack","-a"]);
        git(dir,&["commit","--allow-empty","-qm","new pack root"]);
        git(dir,&["branch","side"]);git(dir,&["tag","local-tag"]);
        git(dir,&["update-ref","refs/remotes/origin/main","HEAD"]);
        git(dir,&["symbolic-ref","refs/remotes/origin/HEAD","refs/remotes/origin/main"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let repack=||Action::MaintenanceRepackPreview(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let refs=||Action::MaintenancePackRefsPreview(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);
        let Reply::MaintenanceRepackPreview(v)=c.call(repack())else{panic!("repack preview")};
        assert!(v.verified&&v.before_bytes>0&&v.after_bytes>=v.before_bytes);
        assert!(v.packs.iter().any(|p|p.existing)&&v.packs.iter().any(|p|!p.existing&&p.objects>0));
        assert_eq!(before,snapshot(dir));
        let Reply::MaintenancePackRefsPreview(r)=c.call(refs())else{panic!("pack refs preview")};
        assert!(r.verified&&r.direct_count>=4);
        assert!(r.rows.iter().any(|row|row.display_name=="refs/remotes/origin/HEAD"&&row.symbolic&&!row.candidate));
        assert!(r.rows.iter().any(|row|row.display_name=="refs/heads/side"&&row.candidate&&row.loose));
        assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(Action::MaintenanceRepackPreview(MaintenanceSpaceQuery{tree_id:"stale".into()})),Reply::Failure(_)));
        let old=v.packs.iter().find(|p|p.existing).unwrap();
        let pack=dir.join(".git/objects/pack").join(format!("pack-{}.pack",old.pack_id));
        let bytes=std::fs::read(&pack).unwrap();let mut perms=std::fs::metadata(&pack).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)] perms.set_readonly(false);
        std::fs::set_permissions(&pack,perms).unwrap();std::fs::write(&pack,&bytes[..bytes.len()/2]).unwrap();
        let before=snapshot(dir);assert!(matches!(c.call(repack()),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
    }
}
