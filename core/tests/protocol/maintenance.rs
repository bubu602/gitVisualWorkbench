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
        assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(pack("../outside")),Reply::Failure(_)));
        assert!(matches!(c.call(Action::MaintenanceSpace(MaintenanceSpaceQuery{tree_id:"old".into()})),Reply::Failure(_)));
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
        std::fs::rename(dir.join(".git/objects"),dir.join(".git/objects-away")).unwrap();
        assert!(matches!(c.call(space()),Reply::Failure(f) if f.code==ErrorCode::GitFailed as i32));
        std::fs::rename(dir.join(".git/objects-away"),dir.join(".git/objects")).unwrap();
    }
}
