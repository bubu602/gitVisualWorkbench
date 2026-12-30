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
#[test]
fn maintenance_gc_and_legacy_component_readonly_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","gc fixture"]);
        git(dir,&["config","gc.pruneExpire","2.weeks.ago"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let plan=||Action::MaintenanceGcPlan(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let legacy=||Action::MaintenanceRedundant(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);
        let Reply::MaintenanceGcPlan(p)=c.call(plan())else{panic!("gc precheck")};
        assert!(p.check_complete&&!p.busy&&p.space_known&&p.duplicates_known&&p.integrity_complete);
        assert!(p.prune_policy=="2.weeks.ago"&&!p.blocker.is_empty());assert_eq!(before,snapshot(dir));
        let Reply::MaintenanceRedundant(r)=c.call(legacy())else{panic!("legacy capability")};
        let output=Command::new(executable()).arg("--list-cmds=builtins").output().unwrap();assert!(output.status.success());
        let available=String::from_utf8(output.stdout).unwrap().split_ascii_whitespace().any(|v|v=="pack-redundant");
        assert!(r.capability_checked&&!r.history_collected&&r.builtin_present==available);
        assert_eq!(before,snapshot(dir));
        std::fs::write(dir.join("unreferenced.txt"),b"unreferenced fixture").unwrap();git(dir,&["hash-object","-w","unreferenced.txt"]);
        git(dir,&["config","gc.pruneExpire","token=fixture-secret"]);
        let before=snapshot(dir);
        let Reply::MaintenanceGcPlan(p)=c.call(plan())else{panic!("protected roots")};
        assert!(p.requires_protection&&p.unreachable_count>0&&p.prune_policy=="未知（需复核）");assert_eq!(before,snapshot(dir));
        std::fs::write(dir.join(".git/index.lock"),b"fixture owner").unwrap();
        let before=snapshot(dir);
        let Reply::MaintenanceGcPlan(p)=c.call(plan())else{panic!("busy")};
        assert!(p.busy&&!p.check_complete&&!p.space_known);assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn maintenance_expiry_original_mtime_both_formats(){
    use gitdock_core::pb::MaintenanceExpiryQuery;
    use std::time::{Duration,SystemTime};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","retained"]);git(dir,&["repack","-a"]);
        let old_file=dir.join("old.txt");let fresh_file=dir.join("fresh.txt");
        std::fs::write(&old_file,b"old unreachable fixture").unwrap();std::fs::write(&fresh_file,b"fresh unreachable fixture").unwrap();
        let hash=|name:&str|{
            let out=Command::new(executable()).current_dir(dir).args(["hash-object","-w",name])
                .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap();
            assert!(out.status.success());String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        let old=hash("old.txt");let fresh=hash("fresh.txt");
        let old_object=dir.join(".git/objects").join(&old[..2]).join(&old[2..]);
        let mut perms=std::fs::metadata(&old_object).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)] perms.set_readonly(false);
        std::fs::set_permissions(&old_object,perms).unwrap();
        std::fs::OpenOptions::new().write(true).open(&old_object).unwrap().set_times(std::fs::FileTimes::new().set_modified(SystemTime::now()-Duration::from_secs(20*86400))).unwrap();
        let observed=std::fs::metadata(&old_object).unwrap().modified().unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|expire_days|Action::MaintenanceExpiry(MaintenanceExpiryQuery{tree_id:repo.tree_id.clone(),expire_days});
        let before=snapshot(dir);
        let Reply::MaintenanceExpiry(p)=c.call(q(14))else{panic!("expiry preview")};
        assert!(p.candidates.iter().any(|o|o.oid==old&&o.object_type=="blob")&&!p.candidates.iter().any(|o|o.oid==fresh));
        assert!(p.excluded_packed_duplicates>0);
        let Reply::MaintenanceExpiry(long)=c.call(q(30))else{panic!("different cutoff")};
        assert!(long.candidates.is_empty()&&long.cutoff_epoch_seconds<p.cutoff_epoch_seconds);
        assert!(matches!(c.call(q(0)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        assert_eq!(observed,std::fs::metadata(&old_object).unwrap().modified().unwrap());
    }
}
#[test]
fn maintenance_diagnostic_archive_and_issue_draft_both_formats(){
    use sha2::{Digest,Sha256};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","secret-fixture-message"]);
        git(dir,&["config","remote.origin.url","https://fixture-secret@example.invalid/private"]);
        let head=oid(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let archive=||Action::MaintenanceDiagnosticArchive(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let issue=||Action::MaintenanceIssueDraft(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);
        let Reply::MaintenanceDiagnosticArchive(a)=c.call(archive())else{panic!("archive")};
        assert!(a.stats_available&&a.entries.len()==2&&a.data.starts_with(b"PK\x03\x04"));
        assert_eq!(a.sha256,format!("{:x}",Sha256::digest(&a.data)));
        let mut at=0;let mut content=String::new();
        for entry in &a.entries{
            assert_eq!(&a.data[at..at+4],b"PK\x03\x04");
            let size=u32::from_le_bytes(a.data[at+22..at+26].try_into().unwrap()) as usize;
            let len=u16::from_le_bytes(a.data[at+26..at+28].try_into().unwrap()) as usize;
            at+=30;assert_eq!(&a.data[at..at+len],entry.name.as_bytes());at+=len;
            assert_eq!(size,entry.bytes as usize);
            let data=&a.data[at..at+size];assert_eq!(entry.sha256,format!("{:x}",Sha256::digest(data)));
            content.push_str(std::str::from_utf8(data).unwrap());at+=size;
        }
        assert_eq!(&a.data[at..at+4],b"PK\x01\x02");assert!(content.contains("\"stats_available\": true"));
        assert!(!content.contains("fixture-secret")&&!content.contains("secret-fixture-message")&&!content.contains(&head)&&!content.contains(dir.to_str().unwrap()));
        let Reply::MaintenanceIssueDraft(draft)=c.call(issue())else{panic!("draft")};
        assert!(draft.stats_available&&draft.text.contains("Reproduction steps")&&!draft.text.contains("fixture-secret")&&!draft.text.contains(&head)&&!draft.text.contains(dir.to_str().unwrap()));
        assert_eq!(draft.sha256,format!("{:x}",Sha256::digest(draft.text.as_bytes())));assert_eq!(before,snapshot(dir));
        std::fs::write(dir.join(".git/objects/info/alternates"),b"/fixture-private-external-path\n").unwrap();
        let before=snapshot(dir);
        let Reply::MaintenanceDiagnosticArchive(a)=c.call(archive())else{panic!("unavailable stats")};
        assert!(!a.stats_available&&!String::from_utf8_lossy(&a.data).contains("fixture-private-external-path"));
        let Reply::MaintenanceIssueDraft(d)=c.call(issue())else{panic!("unavailable draft")};
        assert!(!d.stats_available&&!d.text.contains("loose_objects")&&!d.text.contains("fixture-private-external-path"));assert_eq!(before,snapshot(dir));
    }
}
