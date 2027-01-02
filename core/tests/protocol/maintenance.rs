use super::*;
use gitdock_core::pb::{MaintenanceSpaceQuery,MaintenancePackQuery,MaintenancePrunePackedQuery};
#[test]
fn maintenance_real_protocol_both_formats(){
    use gitdock_core::pb::{MaintenancePackIndexState as I,MaintenancePackFileState as P};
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
        assert!(v.verified&&!v.rows.is_empty()&&v.rows.iter().all(|r|r.offset>0));assert_eq!(v.state,P::PackFileVerified as i32);assert!(v.pack_checksum_checked&&v.pack_checksum_matches&&v.pack_present&&v.index_present);assert_eq!(v.declared_objects,v.rows.len()as u32);
        let index=|id:&str|Action::MaintenanceIndex(MaintenancePackQuery{tree_id:repo.tree_id.clone(),pack_id:id.into()});
        let Reply::MaintenanceIndex(ix)=c.call(index(id))else{panic!("index")};
        assert!(ix.verified&&!ix.rows.is_empty()&&ix.rows.len()==v.rows.len());assert_eq!(ix.state,I::PackIndexVerified as i32);assert!(ix.v2_checksum_checked&&ix.v2_checksum_matches&&ix.index_present&&ix.pack_present);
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
        let before=snapshot(dir);
        let Reply::MaintenanceIndex(ix)=c.call(index(id))else{panic!("truncated index")};
        assert!(!ix.verified&&ix.rows.is_empty()&&ix.index_present&&ix.pack_present&&!ix.v2_checksum_checked);
        assert_eq!(ix.state,I::PackIndexV2LengthMismatch as i32);let Reply::MaintenancePack(bad_index)=c.call(pack(id))else{panic!("pair index rejected")};assert_eq!(bad_index.state,P::PackFileIndexRejected as i32);assert!(!bad_index.verified&&bad_index.rows.is_empty()&&bad_index.pack_checksum_matches);assert_eq!(ix.observed_index_bytes,(index_bytes.len()/2)as u64);assert!(ix.required_minimum_bytes>ix.observed_index_bytes);assert_eq!(before,snapshot(dir));
        let mut corrupt=index_bytes.clone();*corrupt.last_mut().unwrap()^=1;std::fs::write(&idx,&corrupt).unwrap();
        let before=snapshot(dir);let Reply::MaintenanceIndex(ix)=c.call(index(id))else{panic!("index checksum mismatch")};
        assert_eq!(ix.state,I::PackIndexV2ChecksumMismatch as i32);assert!(!ix.verified&&ix.rows.is_empty()&&ix.v2_checksum_checked&&!ix.v2_checksum_matches&&ix.observed_index_bytes==index_bytes.len()as u64);assert_eq!(before,snapshot(dir));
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
        let before=snapshot(dir);let Reply::MaintenancePack(v)=c.call(pack(id))else{panic!("corrupt")};
        assert!(!v.verified&&v.rows.is_empty()&&v.pack_present&&v.index_present&&v.pack_checksum_checked&&!v.pack_checksum_matches);assert_eq!(v.state,P::PackFileChecksumMismatch as i32);assert_eq!(v.observed_pack_bytes,(bytes.len()/2)as u64);assert_eq!(before,snapshot(dir));
        let mut altered=bytes.clone();*altered.last_mut().unwrap()^=1;std::fs::write(&file,&altered).unwrap();
        let before=snapshot(dir);let Reply::MaintenancePack(v)=c.call(pack(id))else{panic!("same length damaged pack")};assert_eq!(v.state,P::PackFileChecksumMismatch as i32);assert!(!v.verified&&v.rows.is_empty()&&v.observed_pack_bytes==bytes.len()as u64);assert_eq!(before,snapshot(dir));
        std::fs::remove_file(&file).unwrap();
        let Reply::MaintenancePack(v)=c.call(pack(id))else{panic!("missing")};
        assert!(!v.verified&&v.missing_pair&&v.index_present&&!v.pack_present);assert_eq!(v.state,P::PackFilePairMissing as i32);
        let Reply::MaintenanceIndex(ix)=c.call(index(id))else{panic!("missing pack index")};
        assert!(!ix.verified&&ix.missing_pair&&ix.rows.is_empty()&&ix.index_present&&!ix.pack_present);assert_eq!(ix.state,I::PackIndexPairMissing as i32);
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
        let q=||Action::MaintenancePrunePacked(MaintenancePrunePackedQuery{tree_id:repo.tree_id.clone(),..Default::default()});
        let before=snapshot(dir);
        let Reply::MaintenancePrunePacked(v)=c.call(q())else{panic!("preview")};
        assert!(v.verified&&v.candidate_count>0);
        assert_eq!(v.rows.iter().filter(|row|row.candidate).count(),v.candidate_count as usize);
        for row in v.rows.iter().filter(|row|row.candidate){
            assert!(!row.verified_pack_id.is_empty());
            assert!(dir.join(".git/objects").join(&row.oid[..2]).join(&row.oid[2..]).is_file());
        }
        assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(Action::MaintenancePrunePacked(MaintenancePrunePackedQuery{tree_id:"stale".into(),..Default::default()})),Reply::Failure(_)));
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
fn maintenance_prune_packed_bound_observation_stale_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","bound duplicate fixture"]);
        git(dir,&["repack","-a"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=|bind,expected:&str|Action::MaintenancePrunePacked(MaintenancePrunePackedQuery{tree_id:repo.tree_id.clone(),bind_observation:bind,expected_observation_id:expected.into()});
        let before=snapshot(dir);
        let Reply::MaintenancePrunePacked(legacy)=c.call(query(false,""))else{panic!("legacy")};
        assert!(legacy.verified&&legacy.observation_id.is_empty()&&legacy.candidate_count>0);
        let Reply::MaintenancePrunePacked(old)=c.call(query(true,""))else{panic!("bound initial")};
        assert!(old.verified&&old.observation_id.len()==64&&old.candidate_count==legacy.candidate_count&&old.rows==legacy.rows);
        let Reply::MaintenancePrunePacked(same)=c.call(query(true,&old.observation_id))else{panic!("bound unchanged recheck")};
        assert_eq!(same,old);
        assert!(matches!(c.call(query(false,&old.observation_id)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(query(true,"bad")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert_unchanged(&before,dir);
        // Independent generated fixture actor only: remove one confirmed
        // loose duplicate, with the verified pack and all other bytes intact.
        let chosen=old.rows.iter().find(|r|r.candidate).unwrap();
        let relative=PathBuf::from(".git/objects").join(&chosen.oid[..2]).join(&chosen.oid[2..]);
        let path=dir.join(&relative);let saved=std::fs::read(&path).unwrap();let original=std::fs::metadata(&path).unwrap().permissions();
        #[cfg(windows)] {let mut writable=original.clone();writable.set_readonly(false);std::fs::set_permissions(&path,writable).unwrap();}
        std::fs::remove_file(&path).unwrap();
        let mut changed=before.clone();assert_eq!(changed.remove(&relative),Some(Some(saved.clone())));assert_unchanged(&changed,dir);
        assert!(!git(dir,&["cat-file","-t",&chosen.oid]).is_empty());
        assert!(matches!(c.call(query(true,&old.observation_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,dir);
        let Reply::MaintenancePrunePacked(fresh)=c.call(query(true,""))else{panic!("explicit fresh")};
        assert!(fresh.verified&&fresh.observation_id.len()==64&&fresh.observation_id!=old.observation_id&&fresh.candidate_count+1==old.candidate_count);
        assert_eq!(fresh.rows,old.rows.iter().filter(|row|row.oid!=chosen.oid).cloned().collect::<Vec<_>>());
        assert_unchanged(&changed,dir);
        assert!(matches!(c.call(query(true,&old.observation_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        use std::io::Write;
        let mut output=std::fs::OpenOptions::new().write(true).create_new(true).open(&path).unwrap();output.write_all(&saved).unwrap();drop(output);
        std::fs::set_permissions(&path,original.clone()).unwrap();assert_eq!(std::fs::read(&path).unwrap(),saved);
        let restored=std::fs::metadata(&path).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;assert_eq!(restored.mode(),original.mode());}
        #[cfg(windows)] assert_eq!(restored.readonly(),original.readonly());
        assert_unchanged(&before,dir);
        // Independent ref-only actor: exact same tip, no object file touched.
        let alias=PathBuf::from(".git/refs/heads/prune-observation-fixture");
        assert!(!dir.join(&alias).exists());let head=oid(dir);assert_eq!(head.len(),if fmt=="sha1"{40}else{64});let ref_bytes=format!("{head}\n").into_bytes();
        std::fs::write(dir.join(&alias),&ref_bytes).unwrap();
        let with_alias=snapshot(dir);let mut expected=before.clone();expected.insert(alias.clone(),Some(ref_bytes));assert_eq!(with_alias,expected);
        assert!(matches!(c.call(query(true,&old.observation_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&with_alias,dir);
        let Reply::MaintenancePrunePacked(ref_fresh)=c.call(query(true,""))else{panic!("explicit ref-only fresh")};
        assert!(ref_fresh.verified&&ref_fresh.observation_id!=old.observation_id&&ref_fresh.rows==old.rows);assert_unchanged(&with_alias,dir);
        // Symbolic HEAD changes to the same object; the opened context is no
        // longer the same. Even an explicit fresh read must refuse until reopen.
        let head_path=dir.join(".git/HEAD");let raw_head=std::fs::read(&head_path).unwrap();
        std::fs::write(&head_path,b"ref: refs/heads/prune-observation-fixture\n").unwrap();
        let switched=snapshot(dir);let mut expected=with_alias.clone();expected.insert(PathBuf::from(".git/HEAD"),Some(b"ref: refs/heads/prune-observation-fixture\n".to_vec()));assert_eq!(switched,expected);
        assert_eq!(oid(dir),head);
        assert!(matches!(c.call(query(true,&ref_fresh.observation_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&switched,dir);
        assert!(matches!(c.call(query(true,"")),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&switched,dir);
        std::fs::write(&head_path,raw_head).unwrap();std::fs::remove_file(dir.join(alias)).unwrap();assert_unchanged(&before,dir);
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
        assert_eq!(v.verification_state,gitdock_core::pb::MaintenanceRepackVerificationState::MaintenanceRepackVerified as i32);assert!(v.required_objects>0&&v.missing_required_objects==0);
        assert!(v.packs.iter().any(|p|p.existing)&&v.packs.iter().any(|p|!p.existing&&p.objects>0));
        assert_eq!(before,snapshot(dir));
        let Reply::MaintenancePackRefsPreview(r)=c.call(refs())else{panic!("pack refs preview")};
        assert!(r.verified&&r.direct_count>=4);
        assert!(r.rows.iter().any(|row|row.display_name=="refs/remotes/origin/HEAD"&&row.symbolic&&!row.candidate));
        assert!(r.rows.iter().any(|row|row.display_name=="refs/heads/side"&&row.candidate&&row.loose));
        assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(Action::MaintenanceRepackPreview(MaintenanceSpaceQuery{tree_id:"stale".into()})),Reply::Failure(_)));
        // Actual independent fixture actor advances only this generated
        // source HEAD after Open. The old tree path still matches, but the
        // exact opened commit no longer does. No result or private candidate
        // may be reported for the silently changed source scope.
        git(dir,&["commit","--allow-empty","-qm","external new HEAD"]);
        let external_head=oid(dir);assert_ne!(external_head,repo.head_oid);
        let advanced=snapshot(dir);
        assert!(matches!(c.call(repack()),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&advanced,dir);
        let Reply::Repository(fresh)=c.open(dir,true)else{panic!("reopen actual advanced source")};
        assert_eq!(fresh.tree_id,repo.tree_id);assert_eq!(fresh.head_oid,external_head);
        assert_unchanged(&advanced,dir);
        // Corrupt old input in the freshly opened scope, so this independent
        // existing rejection cannot accidentally pass due to a stale HEAD.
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
        // Capability inspection remains non-executing even when maintenance
        // is blocked by an externally held lock. No cleanup or history claim.
        let Reply::MaintenanceRedundant(locked)=c.call(legacy())else{panic!("locked source capability probe")};
        assert_eq!(locked.tree_id,repo.tree_id);assert!(locked.capability_checked&&!locked.history_collected&&locked.builtin_present==available);
        assert_eq!(std::fs::read(dir.join(".git/index.lock")).unwrap(),b"fixture owner");assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(Action::MaintenanceRedundant(MaintenanceSpaceQuery{tree_id:"wrong-tree".into()})),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert_eq!(before,snapshot(dir));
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
        assert_eq!(a.privacy,gitdock_core::pb::MaintenanceDiagnosticPrivacy::DiagnosticMetadataReviewRequired as i32);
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
        assert!(content.contains("无法保证匿名化")&&content.contains("禁止直接分享")&&content.contains("architecture"));
        assert_eq!(content.contains("\"observed_volume_free_bytes\""),a.volume_free_observed);
        assert!(!content.contains("fixture-secret")&&!content.contains("secret-fixture-message")&&!content.contains(&head)&&!content.contains(dir.to_str().unwrap()));
        let Reply::MaintenanceIssueDraft(draft)=c.call(issue())else{panic!("draft")};
        assert!(draft.stats_available&&draft.text.contains("Reproduction steps")&&!draft.text.contains("fixture-secret")&&!draft.text.contains(&head)&&!draft.text.contains(dir.to_str().unwrap()));
        assert_eq!(draft.sha256,format!("{:x}",Sha256::digest(draft.text.as_bytes())));assert_eq!(before,snapshot(dir));
        std::fs::write(dir.join(".git/objects/info/alternates"),b"/fixture-private-external-path\n").unwrap();
        let before=snapshot(dir);
        let Reply::MaintenanceDiagnosticArchive(a)=c.call(archive())else{panic!("unavailable stats")};
        assert!(!a.stats_available&&!String::from_utf8_lossy(&a.data).contains("fixture-private-external-path"));
        assert_eq!(a.privacy,gitdock_core::pb::MaintenanceDiagnosticPrivacy::DiagnosticMetadataReviewRequired as i32);
        let Reply::MaintenanceIssueDraft(d)=c.call(issue())else{panic!("unavailable draft")};
        assert!(!d.stats_available&&!d.text.contains("loose_objects")&&!d.text.contains("fixture-private-external-path"));assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn maintenance_private_task_simulation_both_formats(){
    use gitdock_core::pb::{MaintenanceTaskQuery,MaintenanceTaskKind as K};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","maintenance task fixture"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|kind:K|Action::MaintenanceTask(MaintenanceTaskQuery{tree_id:repo.tree_id.clone(),kind:kind as i32});
        let before=snapshot(dir);
        let Reply::MaintenanceTask(v)=c.call(q(K::GraphSimulation))else{panic!("task simulation")};
        assert!(v.captured&&!v.busy&&v.task_completed&&v.readback_verified&&v.generated_layers>0);assert_eq!(before,snapshot(dir));
        assert!(!dir.join(".git/objects/info/commit-graphs").exists()&&!dir.join(".git/objects/info/commit-graph").exists());
        let Reply::MaintenanceTask(v)=c.call(q(K::MidxVerify))else{panic!("missing midx")};
        assert!(v.captured&&!v.task_completed&&!v.readback_verified);assert_eq!(before,snapshot(dir));
        git(dir,&["repack","-a"]);git(dir,&["multi-pack-index","write"]);
        let before=snapshot(dir);
        let Reply::MaintenanceTask(v)=c.call(q(K::MidxVerify))else{panic!("midx check")};
        assert!(v.captured&&v.task_completed&&v.readback_verified);assert_eq!(before,snapshot(dir));
        std::fs::write(dir.join(".git/index.lock"),b"fixture owner").unwrap();let before=snapshot(dir);
        let Reply::MaintenanceTask(v)=c.call(q(K::GraphSimulation))else{panic!("busy")};
        assert!(v.busy&&!v.captured&&!v.task_completed&&!v.readback_verified);assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn storage_pack_index_unpack_real_protocol_both_formats(){
    use gitdock_core::pb::{StoragePackQuery,StoragePackInput,StoragePackInputState as I,StorageIndexCheckState as S};
    use sha2::{Digest,Sha256};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        std::fs::write(dir.join("fixture.txt"),b"bounded fixture object content\n").unwrap();git(dir,&["add","fixture.txt"]);git(dir,&["commit","-qm","pack fixture"]);
        let head=oid(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);
        let Reply::StoragePack(p)=c.call(Action::StoragePack(StoragePackQuery{tree_id:repo.tree_id.clone(),commit_oids:vec![head.clone()]}))else{panic!("pack")};
        assert!(p.pack.starts_with(b"PACK")&&!p.index.is_empty()&&p.objects>=3&&p.commit_oids==vec![head.clone()]);assert!(p.source_snapshot_rechecked&&p.packing_attempted&&!p.inputs_rejected&&p.input_rows.len()==1);assert_eq!(p.input_rows[0].state,I::PackInputCommit as i32);
        assert_eq!(p.pack_sha256,format!("{:x}",Sha256::digest(&p.pack)));assert_eq!(p.index_sha256,format!("{:x}",Sha256::digest(&p.index)));
        let input=|pack:Vec<u8>|StoragePackInput{tree_id:repo.tree_id.clone(),pack};
        let Reply::StorageIndex(idx)=c.call(Action::StorageIndex(input(p.pack.clone())))else{panic!("index")};
        assert_eq!(idx.state,S::IndexInputVerified as i32);assert!(idx.source_context_rechecked&&idx.checksum_checked&&idx.checksum_matches&&idx.native_strict_attempted&&idx.native_strict_verified);assert_eq!(idx.input_bytes,p.pack.len()as u64);assert_eq!((idx.pack_id,idx.pack_sha256,idx.index,idx.objects),(p.pack_id.clone(),p.pack_sha256.clone(),p.index.clone(),p.objects));
        let Reply::StorageUnpack(u)=c.call(Action::StorageUnpack(input(p.pack.clone())))else{panic!("unpack")};
        assert!(u.verified&&u.pack_id==p.pack_id&&u.objects==p.objects&&u.existing_objects==p.objects&&u.missing_objects==0);assert_eq!(before,snapshot(dir));
        let mut broken=p.pack.clone();*broken.last_mut().unwrap()^=1;
        let Reply::StorageIndex(bad)=c.call(Action::StorageIndex(input(broken.clone())))else{panic!("actual corrupted index refusal")};
        assert_eq!(bad.state,S::IndexInputChecksumMismatch as i32);assert_eq!(bad.pack_sha256,format!("{:x}",Sha256::digest(&broken)));assert_eq!(bad.input_bytes,broken.len()as u64);assert!(bad.checksum_checked&&!bad.checksum_matches&&!bad.native_strict_attempted&&!bad.native_strict_verified&&bad.source_context_rechecked);assert!(bad.index.is_empty()&&bad.index_sha256.is_empty()&&bad.pack_id.is_empty()&&bad.export_plan_id.is_empty()&&bad.objects==0);
        let Reply::StorageIndex(short)=c.call(Action::StorageIndex(input(b"PACK".to_vec())))else{panic!("actual truncated input refusal")};assert_eq!(short.state,S::IndexInputTruncated as i32);assert!(short.index.is_empty()&&short.export_plan_id.is_empty()&&!short.native_strict_attempted&&short.source_context_rechecked);
        assert!(matches!(c.call(Action::StorageUnpack(input(broken))),Reply::Failure(_)));
        let unknown="f".repeat(head.len());
        let tree=String::from_utf8(git(dir,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let selection=vec![head.clone(),unknown.clone(),tree.clone()];
        let q=StoragePackQuery{tree_id:repo.tree_id.clone(),commit_oids:selection.clone()};
        let Reply::StoragePack(refused)=c.call(Action::StoragePack(q))else{panic!("actual mixed input refusal")};
        assert!(refused.inputs_rejected&&refused.source_snapshot_rechecked&&!refused.packing_attempted);
        assert!(refused.pack.is_empty()&&refused.index.is_empty()&&refused.pack_sha256.is_empty()&&refused.index_sha256.is_empty()&&refused.pack_id.is_empty()&&refused.export_plan_id.is_empty()&&refused.objects==0);
        assert_eq!(refused.commit_oids,selection);assert_eq!(refused.input_rows.iter().map(|r|(r.oid.as_str(),r.state,r.object_type.as_str())).collect::<Vec<_>>(),vec![(head.as_str(),I::PackInputCommit as i32,"commit"),(unknown.as_str(),I::PackInputMissing as i32,""),(tree.as_str(),I::PackInputNotCommit as i32,"tree")]);
        for invalid_ids in [vec![head.clone(),head.clone()],vec!["0".repeat(head.len())],vec!["../outside".into()]]{assert!(matches!(c.call(Action::StoragePack(StoragePackQuery{tree_id:repo.tree_id.clone(),commit_oids:invalid_ids})),Reply::Failure(_)));}
        assert_eq!(before,snapshot(dir));
        let empty=workspace_fixture(fmt);let untouched=snapshot(empty.path());
        let Reply::Repository(other)=c.open(empty.path(),true)else{panic!("empty target")};
        let Reply::StorageUnpack(u)=c.call(Action::StorageUnpack(StoragePackInput{tree_id:other.tree_id,pack:p.pack.clone()}))else{panic!("empty target preview")};
        assert!(u.verified&&u.existing_objects==0&&u.missing_objects==p.objects);assert_eq!(untouched,snapshot(empty.path()));
    }
}
// The actual native strict-index error is independently testable from
// supplied immutable pack bytes, without requiring ambient physical-mount
// selection proof for a user-chosen external pack file (GD139).
#[cfg(target_os="linux")]
#[test]
fn gd138_checksum_valid_malformed_pack_native_index_refusal_both_formats(){
    use gitdock_core::pb::{StoragePackQuery,StoragePackInput,StorageIndexCheckState as S};
    use sha2::{Digest,Sha256};
    for fmt in ["sha1","sha256"]{
        let fixture=workspace_fixture(fmt);let dir=fixture.path();
        std::fs::write(dir.join("fixture.txt"),b"real bounded pack contents").unwrap();git(dir,&["add","fixture.txt"]);git(dir,&["commit","-qm","actual pack fixture"]);
        let head=oid(dir);let before=snapshot(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let Reply::StoragePack(pack)=c.call(Action::StoragePack(StoragePackQuery{tree_id:repo.tree_id.clone(),commit_oids:vec![head]}))else{panic!("actual native generated pack")};
        assert!(pack.packing_attempted&&!pack.inputs_rejected&&pack.pack.starts_with(b"PACK")&&pack.objects>0);
        // Retain the actual generated header and declared object count.
        // Replace the object body with a reserved invalid type, then append
        // the independently computed raw checksum in the correct format.
        let width=if fmt=="sha1"{20}else{32};assert!(pack.pack.len()>12+width);
        let mut malformed=pack.pack[..12].to_vec();malformed.push(0);
        let checksum_fixture=TempDir::new().unwrap();let body=checksum_fixture.path().join("only-body");std::fs::write(&body,&malformed).unwrap();
        let output=Command::new(if fmt=="sha1"{"sha1sum"}else{"sha256sum"}).arg(&body).output().unwrap();assert!(output.status.success());
        let text=String::from_utf8(output.stdout).unwrap();let raw_hash=text.split_ascii_whitespace().next().unwrap();assert_eq!(raw_hash.len(),width*2);
        for at in (0..raw_hash.len()).step_by(2){malformed.push(u8::from_str_radix(&raw_hash[at..at+2],16).unwrap());}
        let input=|bytes:Vec<u8>|Action::StorageIndex(StoragePackInput{tree_id:repo.tree_id.clone(),pack:bytes});
        let response=c.call(input(malformed.clone()));let Reply::StorageIndex(rejected)=response else{panic!("actual strict index refusal {response:?}")};
        assert_eq!(rejected.state,S::IndexInputNativeStrictRejected as i32);assert!(rejected.checksum_checked&&rejected.checksum_matches&&rejected.native_strict_attempted&&!rejected.native_strict_verified&&rejected.source_context_rechecked);
        assert_eq!(rejected.pack_sha256,format!("{:x}",Sha256::digest(&malformed)));assert_eq!(rejected.input_bytes,malformed.len()as u64);
        assert!(rejected.index.is_empty()&&rejected.index_sha256.is_empty()&&rejected.pack_id.is_empty()&&rejected.export_plan_id.is_empty()&&rejected.objects==0);
        assert_unchanged(&before,dir);
        // No stale or failed private index is returned on a later genuine
        // valid input. The original generated pack still independently agrees.
        let Reply::StorageIndex(valid)=c.call(input(pack.pack.clone()))else{panic!("fresh valid index after rejection")};
        assert_eq!(valid.state,S::IndexInputVerified as i32);assert!(valid.native_strict_verified&&valid.checksum_matches);assert_eq!(valid.index,pack.index);assert_eq!(valid.pack_id,pack.pack_id);assert_unchanged(&before,dir);
    }
}

#[cfg(target_os="linux")]
#[test]
fn gd139_selected_pack_damage_ranges_and_stale_recheck_both_formats(){
    use gitdock_core::pb::{StoragePackQuery,SelectedPackUnpackQuery,SelectedPackUnpackState as S};use std::os::unix::fs::symlink;
    for fmt in ["sha1","sha256"]{
        let fixture=workspace_fixture(fmt);let source=fixture.path();std::fs::write(source.join("f.txt"),b"real source objects").unwrap();git(source,&["add","f.txt"]);git(source,&["commit","-qm","pack fixture"]);
        let head=oid(source);let original=snapshot(source);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(source,true)else{panic!("open")};
        let Reply::StoragePack(p)=c.call(Action::StoragePack(StoragePackQuery{tree_id:repo.tree_id.clone(),commit_oids:vec![head]}))else{panic!("actual native pack")};
        let external=TempDir::new().unwrap();let base=external.path().canonicalize().unwrap();let path=base.join("selected actual.pack");std::fs::write(&path,&p.pack).unwrap();
        let q=SelectedPackUnpackQuery{tree_id:repo.tree_id.clone(),pack_path:path.to_str().unwrap().into(),explicitly_read_selected:true,expected_observation_id:String::new()};
        let call=|q:&SelectedPackUnpackQuery|Action::SelectedPackUnpack(q.clone());let width=if fmt=="sha1"{20}else{32};let len=p.pack.len();
        let response=c.call(call(&q));let Reply::SelectedPackUnpack(v)=response else{panic!("actual selected pack {response:?}")};
        assert_eq!(v.selection.as_ref(),Some(&q));assert_eq!(v.state,S::Verified as i32);assert!(v.selected_input_rechecked&&v.target_snapshot_rechecked&&v.checksum_checked&&v.checksum_matches&&v.native_strict_attempted&&v.native_strict_verified&&v.private_unpack_verified&&!v.execution_allowed);assert_eq!(v.observation_id.len(),64);assert_eq!(v.input_sha256,p.pack_sha256);assert_eq!(v.pack_id,p.pack_id);assert_eq!(v.existing_objects+v.missing_objects,p.objects);
        let again=SelectedPackUnpackQuery{expected_observation_id:v.observation_id.clone(),..q.clone()};let Reply::SelectedPackUnpack(same)=c.call(call(&again))else{panic!("same selected pack recheck")};assert_eq!(same.observation_id,v.observation_id);
        let mut broken=p.pack.clone();*broken.last_mut().unwrap()^=1;std::fs::write(&path,&broken).unwrap();
        assert!(matches!(c.call(call(&again)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::SelectedPackUnpack(bad)=c.call(call(&q))else{panic!("actual checksum mismatch")};assert_eq!(bad.state,S::ChecksumMismatch as i32);assert!(bad.checksum_checked&&!bad.checksum_matches&&!bad.native_strict_attempted&&!bad.private_unpack_verified&&!bad.execution_allowed&&bad.observation_id.is_empty());assert_eq!((bad.range_start,bad.range_end_exclusive,bad.trailer_start),(0,len as u64,(len-width)as u64));assert_eq!(std::fs::read(&path).unwrap(),broken);
        let mut magic=p.pack.clone();magic[0]=b'X';std::fs::write(&path,&magic).unwrap();let Reply::SelectedPackUnpack(bad)=c.call(call(&q))else{panic!("actual bad magic")};assert_eq!((bad.state,bad.range_start,bad.range_end_exclusive),(S::MagicInvalid as i32,0,4));assert!(!bad.checksum_checked&&!bad.native_strict_attempted);
        std::fs::write(&path,b"PACK").unwrap();let Reply::SelectedPackUnpack(bad)=c.call(call(&q))else{panic!("actual short input")};assert_eq!((bad.state,bad.range_start,bad.range_end_exclusive),(S::Truncated as i32,0,4));assert!(!bad.native_strict_attempted);
        // Real checksum with intentionally invalid reserved pack object type.
        // Independent Linux checksum utility computes raw bytes, never Git
        // object-framed hashing or an invented native rejection.
        let mut malformed=p.pack[..12].to_vec();malformed.push(0u8);let body=base.join("malformed-body");std::fs::write(&body,&malformed).unwrap();
        let output=Command::new(if fmt=="sha1"{"sha1sum"}else{"sha256sum"}).arg(&body).output().unwrap();assert!(output.status.success());
        let text=String::from_utf8(output.stdout).unwrap();let hash=text.split_ascii_whitespace().next().unwrap();assert_eq!(hash.len(),width*2);
        for at in (0..hash.len()).step_by(2){malformed.push(u8::from_str_radix(&hash[at..at+2],16).unwrap());}
        std::fs::write(&path,&malformed).unwrap();let Reply::SelectedPackUnpack(bad)=c.call(call(&q))else{panic!("actual strict native rejection")};assert_eq!(bad.state,S::NativeStrictRejected as i32);assert!(bad.checksum_checked&&bad.checksum_matches&&bad.native_strict_attempted&&!bad.native_strict_verified&&!bad.private_unpack_verified&&bad.observation_id.is_empty());assert_eq!((bad.range_start,bad.range_end_exclusive),(12,13));assert_unchanged(&original,source);
        let Reply::StorageIndex(rejected)=c.call(Action::StorageIndex(gitdock_core::pb::StoragePackInput{tree_id:repo.tree_id.clone(),pack:malformed.clone()}))else{panic!("actual strict native index refusal")};
        assert_eq!(rejected.state,gitdock_core::pb::StorageIndexCheckState::IndexInputNativeStrictRejected as i32);assert!(rejected.checksum_checked&&rejected.checksum_matches&&rejected.native_strict_attempted&&!rejected.native_strict_verified&&rejected.source_context_rechecked);assert!(rejected.index.is_empty()&&rejected.index_sha256.is_empty()&&rejected.pack_id.is_empty()&&rejected.export_plan_id.is_empty());assert_unchanged(&original,source);
        std::fs::write(&path,&p.pack).unwrap();let Reply::SelectedPackUnpack(fresh)=c.call(call(&q))else{panic!("fresh verified input")};let stale=SelectedPackUnpackQuery{expected_observation_id:fresh.observation_id,..q.clone()};
        std::fs::rename(&path,base.join("old.pack")).unwrap();std::fs::write(&path,&p.pack).unwrap();assert!(matches!(c.call(call(&stale)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let alias=base.join("alias.pack");symlink(&path,&alias).unwrap();assert!(matches!(c.call(call(&SelectedPackUnpackQuery{pack_path:alias.to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));
        let hard=base.join("hard.pack");std::fs::hard_link(&path,&hard).unwrap();assert!(matches!(c.call(call(&q)),Reply::Failure(_)));std::fs::remove_file(&hard).unwrap();
        assert!(matches!(c.call(call(&SelectedPackUnpackQuery{explicitly_read_selected:false,..q.clone()})),Reply::Failure(_)));assert_unchanged(&original,source);
        let Reply::SelectedPackUnpack(fresh)=c.call(call(&q))else{panic!("recheck target plan")};git(source,&["commit","--allow-empty","-qm","external target change"]);let changed=snapshot(source);
        assert!(matches!(c.call(call(&SelectedPackUnpackQuery{expected_observation_id:fresh.observation_id,..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        // Fresh input selection is not authority to silently change the
        // opened target HEAD. The external change remains untouched.
        assert!(matches!(c.call(call(&q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Repository(reopened)=c.open(source,true)else{panic!("reopen exact changed target")};assert_eq!(reopened.tree_id,q.tree_id);
        let Reply::SelectedPackUnpack(fresh)=c.call(call(&q))else{panic!("fresh check after explicit target reopen")};assert_eq!(fresh.state,S::Verified as i32);assert!(!fresh.execution_allowed&&fresh.private_unpack_verified);
        assert_unchanged(&changed,source);assert_eq!(std::fs::read(&path).unwrap(),p.pack);
        // Even an actual same-tip branch switch changes the opened raw HEAD
        // spelling. Neither a fresh selected file nor a stale observation
        // authorizes substituting the new target.
        git(source,&["switch","-qc","same-tip-external"]);let switched=snapshot(source);
        assert_eq!(oid(source),reopened.head_oid);
        assert!(matches!(c.call(call(&q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(call(&SelectedPackUnpackQuery{expected_observation_id:fresh.observation_id,..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&switched,source);assert_eq!(std::fs::read(&path).unwrap(),p.pack);
    }
}
#[cfg(target_os="linux")]
#[test]
fn gd137_gd138_protected_pack_index_publication_both_formats(){
    use gitdock_core::pb::{StoragePackQuery,StoragePackInput,StoragePackPublishQuery};use std::os::unix::fs::PermissionsExt;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("fixture.txt"),b"exact pack fixture\\n").unwrap();git(dir,&["add","fixture.txt"]);git(dir,&["commit","-qm","fixture"]);
        let head=oid(dir);let before=snapshot(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=||Action::StoragePack(StoragePackQuery{tree_id:repo.tree_id.clone(),commit_oids:vec![head.clone()]});
        let output=TempDir::new().unwrap();std::fs::set_permissions(output.path(),std::fs::Permissions::from_mode(0o700)).unwrap();let out=output.path().canonicalize().unwrap();
        let request=|p:&gitdock_core::pb::StoragePackResult,id:&str|StoragePackPublishQuery{tree_id:repo.tree_id.clone(),export_plan_id:p.export_plan_id.clone(),pack_id:p.pack_id.clone(),destination_directory:out.to_str().unwrap().into(),file_id:id.into(),explicitly_publish_local:true,publish_pack:true,publish_index:true,expected_pack_sha256:p.pack_sha256.clone(),expected_index_sha256:p.index_sha256.clone(),expected_pack_bytes:p.pack.len()as u64,expected_index_bytes:p.index.len()as u64};
        let Reply::StoragePack(p)=c.call(query())else{panic!("actual pack")};assert_eq!(p.export_plan_id.len(),32);
        let q=request(&p,"fixture");let pack=out.join(format!("gitdock-pack-fixture-{}.pack",p.pack_id));let index=out.join(format!("gitdock-pack-fixture-{}.idx",p.pack_id));
        let response=c.call(Action::StoragePackPublish(q.clone()));let Reply::StoragePackPublish(v)=response else{panic!("actual protected pair: {response:?}; .git ancestor={}",out.ancestors().any(|p|std::fs::symlink_metadata(p.join(".git")).is_ok()))};assert!(v.complete&&v.source_snapshot_rechecked);
        let pr=v.pack.as_ref().unwrap();let ir=v.index.as_ref().unwrap();assert!(pr.created&&pr.verified&&ir.created&&ir.verified);assert_eq!((pr.sha256.as_str(),ir.sha256.as_str()),(p.pack_sha256.as_str(),p.index_sha256.as_str()));
        assert_eq!(std::fs::read(&pack).unwrap(),p.pack);assert_eq!(std::fs::read(&index).unwrap(),p.index);let verification=git(dir,&["verify-pack","-v",index.to_str().unwrap()]);assert!(String::from_utf8_lossy(&verification).contains("ok"));
        assert!(matches!(c.call(Action::StoragePackPublish(q)),Reply::Failure(_)));
        let Reply::StoragePack(fresh)=c.call(query())else{panic!("new plan")};assert!(matches!(c.call(Action::StoragePackPublish(request(&fresh,"fixture"))),Reply::Failure(_)));assert_eq!(std::fs::read(&pack).unwrap(),p.pack);assert_eq!(std::fs::read(&index).unwrap(),p.index);
        let Reply::StoragePack(fresh)=c.call(query())else{panic!("new plan")};let collision=out.join(format!("gitdock-pack-pair-{}.idx",fresh.pack_id));std::fs::write(&collision,b"external collision").unwrap();assert!(matches!(c.call(Action::StoragePackPublish(request(&fresh,"pair"))),Reply::Failure(_)));assert!(!out.join(format!("gitdock-pack-pair-{}.pack",fresh.pack_id)).exists());assert_eq!(std::fs::read(&collision).unwrap(),b"external collision");
        let input=||StoragePackInput{tree_id:repo.tree_id.clone(),pack:p.pack.clone()};let Reply::StorageIndex(idx)=c.call(Action::StorageIndex(input()))else{panic!("independent strict index")};
        let index_q=StoragePackPublishQuery{tree_id:repo.tree_id.clone(),export_plan_id:idx.export_plan_id.clone(),pack_id:idx.pack_id.clone(),destination_directory:out.to_str().unwrap().into(),file_id:"reindex".into(),explicitly_publish_local:true,publish_pack:false,publish_index:true,expected_pack_sha256:idx.pack_sha256.clone(),expected_index_sha256:idx.index_sha256.clone(),expected_pack_bytes:0,expected_index_bytes:idx.index.len()as u64};
        let response=c.call(Action::StoragePackPublish(index_q));let Reply::StoragePackPublish(v)=response else{panic!("actual protected index: {response:?}")};assert!(v.complete&&v.pack.is_none()&&v.index.as_ref().is_some_and(|i|i.created&&i.verified));assert_eq!(std::fs::read(out.join(format!("gitdock-pack-reindex-{}.idx",p.pack_id))).unwrap(),p.index);
        let Reply::StoragePack(fresh)=c.call(query())else{panic!("new plan")};assert!(matches!(c.call(Action::StoragePackPublish(StoragePackPublishQuery{explicitly_publish_local:false,..request(&fresh,"refused")})),Reply::Failure(_)));
        let Reply::StoragePack(fresh)=c.call(query())else{panic!("new plan")};assert!(matches!(c.call(Action::StoragePackPublish(StoragePackPublishQuery{destination_directory:dir.to_str().unwrap().into(),..request(&fresh,"source")})),Reply::Failure(_)));
        let Reply::StoragePack(fresh)=c.call(query())else{panic!("new plan")};assert!(matches!(c.call(Action::StoragePackPublish(StoragePackPublishQuery{expected_index_sha256:"0".repeat(64),..request(&fresh,"wrong")})),Reply::Failure(_)));assert_unchanged(&before,dir);
        let Reply::StoragePack(fresh)=c.call(query())else{panic!("new plan")};git(dir,&["commit","--allow-empty","-qm","external change"]);let changed=snapshot(dir);assert!(matches!(c.call(Action::StoragePackPublish(request(&fresh,"stale"))),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,dir);
        assert!(!std::fs::read_dir(&out).unwrap().any(|e|e.unwrap().file_name().to_string_lossy().starts_with(".gitdock-pending")));
    }
}
#[test]
fn storage_static_and_component_diagnostics_both_formats(){
    use gitdock_core::pb::{StorageCapabilityQuery,StorageComponentKind as K};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","static fixture"]);git(dir,&["branch","side"]);
        git(dir,&["tag","-a","fixture-tag","-m","fixture"]);git(dir,&["repack","-a"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);
        let Reply::StorageStaticInfo(v)=c.call(Action::StorageStaticInfo(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()}))else{panic!("static info")};
        assert!(v.verified&&v.independent_ref_catalog_verified&&v.source_snapshot_rechecked&&v.direct_refs==3&&v.peeled_refs==1&&v.packs==1&&v.info_refs_bytes>0&&v.info_packs_bytes>0&&v.info_refs_sha256.len()==64&&v.info_packs_sha256.len()==64);assert_eq!(before,snapshot(dir));
        let actual=Command::new(executable()).arg("--list-cmds=builtins,main").output().unwrap();assert!(actual.status.success());
        let text=String::from_utf8(actual.stdout).unwrap();
        for (kind,name) in [(K::FetchPack,"fetch-pack"),(K::SendPack,"send-pack"),(K::UploadPack,"upload-pack"),(K::ReceivePack,"receive-pack"),
            (K::UploadArchive,"upload-archive"),(K::Daemon,"daemon"),(K::HttpBackend,"http-backend"),(K::Shell,"shell")]{
            let Reply::StorageCapability(v)=c.call(Action::StorageCapability(StorageCapabilityQuery{tree_id:repo.tree_id.clone(),kind:kind as i32,listener_port:0}))else{panic!("capability")};
            assert!(v.checked&&!v.history_collected&&v.command==name&&v.command_present==text.split_ascii_whitespace().any(|s|s==name));
        }
        assert!(matches!(c.call(Action::StorageCapability(StorageCapabilityQuery{tree_id:repo.tree_id.clone(),kind:99,listener_port:0})),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
    }
}
// The independent fixture creates its own bare repository from the exact
// fixture object files. Real native update-server-info output bytes (not
// core digests or synthetic row counts) are the oracle for both formats.
#[test]
fn gd147_private_metadata_matches_independent_native_catalog_both_formats(){
    use sha2::{Digest,Sha256};
    fn copy_catalog(src:&Path,dst:&Path){
        std::fs::create_dir_all(dst).unwrap();
        for item in std::fs::read_dir(src).unwrap(){
            let item=item.unwrap();let typ=item.file_type().unwrap();
            if typ.is_dir(){copy_catalog(&item.path(),&dst.join(item.file_name()));}
            else{assert!(typ.is_file());std::fs::copy(item.path(),dst.join(item.file_name())).unwrap();}
        }
    }
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        std::fs::write(dir.join("f.txt"),b"first\n").unwrap();git(dir,&["add","f.txt"]);git(dir,&["commit","-qm","first"]);let first=oid(dir);
        git(dir,&["branch","side",&first]);git(dir,&["tag","-a","fixture-tag","-m","annotated",&first]);
        git(dir,&["tag","-a","nested-tag","-m","nested","fixture-tag"]);
        std::fs::write(dir.join("f.txt"),b"second\n").unwrap();git(dir,&["commit","-qam","second"]);let head=oid(dir);
        assert_ne!(first,head);git(dir,&["tag","lightweight",&head]);git(dir,&["symbolic-ref","refs/heads/symbolic","refs/heads/main"]);
        git(dir,&["repack","-ad"]);git(dir,&["pack-refs","--all"]);
        // Existing source server metadata and working state are not the
        // generated product's output, and must survive byte-for-byte.
        std::fs::write(dir.join(".git/info/refs"),b"source refs sentinel\n").unwrap();
        std::fs::write(dir.join(".git/objects/info/packs"),b"source packs sentinel\n").unwrap();
        std::fs::write(dir.join("f.txt"),b"staged\n").unwrap();git(dir,&["add","f.txt"]);std::fs::write(dir.join("f.txt"),b"working\n").unwrap();
        let before=snapshot(dir);
        let oracle=TempDir::new().unwrap();let target=oracle.path();
        git(target,&["init","--bare","-q","--template=","--initial-branch=main",&format!("--object-format={fmt}")]);
        for entry in std::fs::read_dir(dir.join(".git/objects")).unwrap(){
            let entry=entry.unwrap();if entry.file_name()=="info"{continue;}assert!(entry.file_type().unwrap().is_dir());copy_catalog(&entry.path(),&target.join("objects").join(entry.file_name()));
        }
        // Independent native source enumeration: fixed surrogate ordering is
        // based on sorted actual direct refs only. Never copy source names.
        let raw=String::from_utf8(git(dir,&["for-each-ref","--sort=refname","--format=%(refname)%09%(objectname)%09%(symref)"])).unwrap();
        let mut i=0usize;
        for row in raw.lines(){
            let cols=row.split('\t').collect::<Vec<_>>();assert_eq!(cols.len(),3);
            if !cols[2].is_empty(){continue;}
            git(target,&["update-ref",&format!("refs/gitdock-static/{i}"),cols[1]]);i+=1;
        }
        assert_eq!(i,5);
        let native_catalog=String::from_utf8(git(target,&["show-ref","--dereference"])).unwrap();
        let peeled=native_catalog.lines().filter(|l|l.ends_with("^{}")).collect::<Vec<_>>();
        assert_eq!(peeled.len(),2);assert!(peeled.iter().all(|row|row.starts_with(&first)));
        git(target,&["update-server-info"]);
        let refs_bytes=std::fs::read(target.join("info/refs")).unwrap();
        let pack_bytes=std::fs::read(target.join("objects/info/packs")).unwrap();
        let pack_names=std::fs::read_dir(target.join("objects/pack")).unwrap().filter_map(|e|{
            let name=e.unwrap().file_name().into_string().unwrap();name.ends_with(".pack").then_some(name)
        }).collect::<Vec<_>>();
        assert_eq!(pack_names.len(),1);
        assert_eq!(String::from_utf8(pack_bytes.clone()).unwrap().lines().filter(|l|!l.is_empty()).collect::<Vec<_>>(),vec![format!("P {}",pack_names[0]).as_str()]);
        assert_eq!(String::from_utf8(refs_bytes.clone()).unwrap().replace('\t'," "),native_catalog);
        assert_unchanged(&before,dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open actual source")};
        let query=||Action::StorageStaticInfo(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let Reply::StorageStaticInfo(v)=c.call(query())else{panic!("actual GD147")};
        assert!(v.verified&&v.independent_ref_catalog_verified&&v.source_snapshot_rechecked);
        assert_eq!((v.direct_refs,v.peeled_refs,v.packs),(i as u32,2,1));
        assert_eq!(v.info_refs_bytes,refs_bytes.len()as u64);assert_eq!(v.info_packs_bytes,pack_bytes.len()as u64);
        assert_eq!(v.info_refs_sha256,format!("{:x}",Sha256::digest(&refs_bytes)));
        assert_eq!(v.info_packs_sha256,format!("{:x}",Sha256::digest(&pack_bytes)));
        assert_unchanged(&before,dir);
        #[cfg(target_os="linux")]{
            use gitdock_core::pb::StorageStaticExportQuery;
            use std::os::unix::fs::PermissionsExt;
            let out=TempDir::new().unwrap();std::fs::set_permissions(out.path(),std::fs::Permissions::from_mode(0o700)).unwrap();
            // An ordinary production runner's private temporary output root
            // is independent of any checkout. Managed environments with a
            // synthetic .git ancestor must fail explicitly, never bypass it.
            let output=out.path().canonicalize().unwrap();let target=output.join("gitdock-static-actual.zip");
            let make=|p:&gitdock_core::pb::StorageStaticInfo,path:&Path,yes:bool|Action::StorageStaticExport(StorageStaticExportQuery{
                tree_id:repo.tree_id.clone(),export_plan_id:p.export_plan_id.clone(),destination_path:path.to_str().unwrap().into(),
                explicitly_publish_local:yes,expected_zip_sha256:p.export_zip_sha256.clone(),expected_zip_bytes:p.export_zip_bytes
            });
            assert_eq!(v.export_plan_id.len(),32);assert!(!target.exists());
            let publication=c.call(make(&v,&target,true));let Reply::StorageStaticExport(receipt)=publication else{
                let metadata_ancestor=output.ancestors().any(|parent|std::fs::symlink_metadata(parent.join(".git")).is_ok());
                panic!("actual metadata ZIP publication: {publication:?}; .git ancestor present={metadata_ancestor}; no target created={}",!target.exists())
            };
            assert!(receipt.destination_created&&receipt.published_verified&&receipt.source_snapshot_rechecked);
            let bytes=std::fs::read(&target).unwrap();assert_eq!(receipt.zip_bytes,bytes.len()as u64);
            assert_eq!(receipt.zip_sha256,format!("{:x}",Sha256::digest(&bytes)));assert_eq!(receipt.zip_sha256,v.export_zip_sha256);
            let mut off=0usize;
            for (name,payload) in [("info/refs",&refs_bytes),("objects/info/packs",&pack_bytes)]{
                assert_eq!(&bytes[off..off+4],b"PK\x03\x04");
                let len=u16::from_le_bytes(bytes[off+26..off+28].try_into().unwrap())as usize;
                let size=u32::from_le_bytes(bytes[off+22..off+26].try_into().unwrap())as usize;
                assert_eq!(size,payload.len());assert_eq!(&bytes[off+30..off+30+len],name.as_bytes());
                assert_eq!(&bytes[off+30+len..off+30+len+size],payload);off+=30+len+size;
            }
            assert_eq!(&bytes[off..off+4],b"PK\x01\x02");
            let replay=out.path().join("gitdock-static-replay.zip");
            assert!(matches!(c.call(make(&v,&replay,true)),Reply::Failure(_)));assert!(!replay.exists());
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            let foreign=out.path().join("gitdock-static-foreign.zip");std::fs::write(&foreign,b"foreign").unwrap();
            assert!(matches!(c.call(make(&p,&foreign,true)),Reply::Failure(_)));assert_eq!(std::fs::read(&foreign).unwrap(),b"foreign");
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            assert!(matches!(c.call(make(&p,&replay,false)),Reply::Failure(_)));assert!(!replay.exists());
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            let source_target=dir.join("gitdock-static-source.zip");assert!(matches!(c.call(make(&p,&source_target,true)),Reply::Failure(_)));assert!(!source_target.exists());
            let unrelated=TempDir::new().unwrap();git(unrelated.path(),&["init","-q","--template=","--initial-branch=main"]);let nested=unrelated.path().join("empty output");std::fs::create_dir(&nested).unwrap();std::fs::set_permissions(&nested,std::fs::Permissions::from_mode(0o700)).unwrap();let nested_target=nested.join("gitdock-static-refused.zip");
            let foreign_before=snapshot(unrelated.path());
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            assert!(matches!(c.call(make(&p,&nested_target,true)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32&&f.message.contains("仓库或 Git 元数据祖先")));
            assert!(!nested_target.exists());assert_eq!(std::fs::read_dir(&nested).unwrap().count(),0);assert_unchanged(&foreign_before,unrelated.path());assert_unchanged(&before,dir);
            assert!(matches!(c.call(make(&p,&replay,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert!(!replay.exists());
            let read_only=out.path().join("read-only selected");std::fs::create_dir(&read_only).unwrap();std::fs::write(read_only.join("existing.txt"),b"keep exact bytes").unwrap();
            std::fs::set_permissions(&read_only,std::fs::Permissions::from_mode(0o500)).unwrap();
            let read_only_target=read_only.join("gitdock-static-refused.zip");
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            let refusal=c.call(make(&p,&read_only_target,true));
            let denied=matches!(refusal,Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32&&f.message.contains("缺少所有者读写或搜索权限"));
            assert_eq!(std::fs::metadata(&read_only).unwrap().permissions().mode()&0o777,0o500);
            assert!(!read_only_target.exists());assert_eq!(std::fs::read_dir(&read_only).unwrap().count(),1);assert_eq!(std::fs::read(read_only.join("existing.txt")).unwrap(),b"keep exact bytes");
            std::fs::set_permissions(&read_only,std::fs::Permissions::from_mode(0o700)).unwrap();assert!(denied,"exact selected read-only mode must refuse before output staging");
            assert!(matches!(c.call(make(&p,&replay,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert!(!replay.exists());assert_unchanged(&before,dir);
            let unsafe_dir=out.path().join("shared");std::fs::create_dir(&unsafe_dir).unwrap();std::fs::set_permissions(&unsafe_dir,std::fs::Permissions::from_mode(0o777)).unwrap();
            let unsafe_target=unsafe_dir.join("gitdock-static-unsafe.zip");
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            assert!(matches!(c.call(make(&p,&unsafe_target,true)),Reply::Failure(_)));assert!(!unsafe_target.exists());
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            let wrong_digest=match make(&p,&replay,true){Action::StorageStaticExport(mut q)=>{q.expected_zip_sha256="0".repeat(64);Action::StorageStaticExport(q)},_=>unreachable!()};
            assert!(matches!(c.call(wrong_digest),Reply::Failure(_)));assert!(!replay.exists());
            let Reply::StorageStaticInfo(p)=c.call(query())else{panic!("fresh metadata plan")};
            let old_head=std::fs::read(dir.join(".git/HEAD")).unwrap();std::fs::write(dir.join(".git/HEAD"),b"ref: refs/heads/side\n").unwrap();
            let changed=snapshot(dir);assert!(matches!(c.call(make(&p,&replay,true)),Reply::Failure(_)));assert!(!replay.exists());assert_unchanged(&changed,dir);
            std::fs::write(dir.join(".git/HEAD"),old_head).unwrap();assert_unchanged(&before,dir);assert_eq!(std::fs::read(&target).unwrap(),bytes);
        }
        #[cfg(not(target_os="linux"))]assert!(v.export_plan_id.is_empty());
        // Owned test-only foreign lock refuses metadata generation. Existing
        // source lock and the two sentinel files stay exactly unchanged.
        std::fs::write(dir.join(".git/index.lock"),b"foreign fixture lock").unwrap();
        let locked=snapshot(dir);assert!(matches!(c.call(query()),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        assert_unchanged(&locked,dir);std::fs::remove_file(dir.join(".git/index.lock")).unwrap();assert_unchanged(&before,dir);
        // An incomplete catalog is a hard failure, even when a previous
        // successful metadata receipt remains in the user's history.
        let pack=dir.join(".git/objects/pack");let idx=pack.join(pack_names[0].replace(".pack",".idx"));let parked=d.path().join("fixture-parked.idx");
        std::fs::rename(&idx,&parked).unwrap();let incomplete=snapshot(dir);
        assert!(matches!(c.call(query()),Reply::Failure(_)));assert_unchanged(&incomplete,dir);
        std::fs::rename(&parked,&idx).unwrap();assert_unchanged(&before,dir);
        let empty=workspace_fixture(fmt);let empty_before=snapshot(empty.path());
        let Reply::Repository(other)=c.open(empty.path(),true)else{panic!("open unborn fixture")};
        let Reply::StorageStaticInfo(z)=c.call(Action::StorageStaticInfo(MaintenanceSpaceQuery{tree_id:other.tree_id}))else{panic!("actual empty catalog")};
        assert!(z.verified&&z.independent_ref_catalog_verified&&z.source_snapshot_rechecked);assert_eq!((z.direct_refs,z.peeled_refs,z.packs),(0,0,0));
        assert_eq!(z.info_refs_bytes,0);assert_eq!(z.info_refs_sha256,format!("{:x}",Sha256::digest(b"")));assert_unchanged(&empty_before,empty.path());
        c.close_cleanly();
    }
}
#[test]
fn storage_stream_export_import_real_protocol_both_formats(){
    use gitdock_core::pb::{StorageStreamQuery,StorageStreamInput};
    use sha2::{Digest,Sha256};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        // Command-like text inside a blob must be treated only as data.
        std::fs::write(dir.join("fixture.txt"),b"fixture-sensitive-content\nfeature export-marks=/not-a-command\n").unwrap();
        git(dir,&["add","fixture.txt"]);git(dir,&["commit","-qm","first fixture"]);
        std::fs::write(dir.join("fixture.txt"),b"second fixture content\n").unwrap();git(dir,&["commit","-qam","second fixture"]);
        let head=oid(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=|anonymize|Action::StorageStream(StorageStreamQuery{tree_id:repo.tree_id.clone(),commit_oid:head.clone(),anonymize});
        let before=snapshot(dir);
        let Reply::StorageStream(v)=c.call(q(false))else{panic!("stream export")};
        assert!(v.stream.starts_with(b"feature done\n")&&v.commits==2&&v.synthetic_ref=="refs/heads/gitdock-export"&&v.private_tip==head);
        assert!(String::from_utf8_lossy(&v.stream).contains("fixture-sensitive-content"));assert_eq!(v.sha256,format!("{:x}",Sha256::digest(&v.stream)));
        #[cfg(target_os="linux")]
        {
            use gitdock_core::pb::StorageStreamPublishQuery;
            let out=TempDir::new().unwrap();let path=out.path().canonicalize().unwrap().join("gitdock-stream-fixture.stream");
            let request=|v:&gitdock_core::pb::StorageStreamResult|StorageStreamPublishQuery{tree_id:repo.tree_id.clone(),export_plan_id:v.export_plan_id.clone(),destination_path:path.to_str().unwrap().into(),expected_sha256:v.sha256.clone(),expected_bytes:v.stream.len()as u64,explicitly_publish_local:true};
            assert_eq!(v.export_plan_id.len(),32);
            let r=c.call(Action::StorageStreamPublish(request(&v)));let Reply::StorageStreamPublish(receipt)=r else{panic!("protected actual history stream publication: {r:?}")};
            assert!(receipt.destination_created&&receipt.published_verified&&receipt.source_snapshot_rechecked);assert_eq!(receipt.sha256,v.sha256);assert_eq!(std::fs::read(&path).unwrap(),v.stream);
            assert!(matches!(c.call(Action::StorageStreamPublish(request(&v))),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));
            let Reply::StorageStream(latest)=c.call(q(false))else{panic!("new collision candidate")};
            assert!(matches!(c.call(Action::StorageStreamPublish(request(&latest))),Reply::Failure(_)));assert_eq!(std::fs::read(&path).unwrap(),v.stream);
            let Reply::StorageStream(latest)=c.call(q(false))else{panic!("new consent candidate")};
            let absent=out.path().join("gitdock-stream-unconfirmed.stream");let mut denied=request(&latest);denied.destination_path=absent.to_str().unwrap().into();denied.explicitly_publish_local=false;
            assert!(matches!(c.call(Action::StorageStreamPublish(denied)),Reply::Failure(_)));assert!(!absent.exists());
            assert_eq!(std::fs::read_dir(out.path()).unwrap().count(),1);
        }
        let imported=|stream|Action::StorageStreamImport(StorageStreamInput{tree_id:repo.tree_id.clone(),stream});
        let Reply::StorageStreamImport(i)=c.call(imported(v.stream.clone()))else{panic!("private import")};
        assert!(i.verified&&i.commits==v.commits&&i.private_tip==v.private_tip&&i.sha256==v.sha256);
        let Reply::StorageStream(a)=c.call(q(true))else{panic!("anonymous export")};
        assert!(a.anonymize&&a.commits==2&&!String::from_utf8_lossy(&a.stream).contains("fixture-sensitive-content"));
        // Refuse executable fast-import feature directives before any
        // private import command is started; do not follow user paths.
        let outside=dir.join("forbidden-marks");
        let mut malicious=b"feature done\n".to_vec();
        malicious.extend_from_slice(format!("feature export-marks={}\n",outside.display()).as_bytes());
        malicious.extend_from_slice(&v.stream[13..]);
        assert!(matches!(c.call(imported(malicious)),Reply::Failure(_)));assert!(!outside.exists());
        let mut truncated=v.stream.clone();truncated.truncate(truncated.len()-5);
        assert!(matches!(c.call(imported(truncated)),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
    }
}
#[cfg(target_os="linux")]
#[test]
fn gd141_selected_real_stream_and_empty_target_identity_both_formats(){
    use gitdock_core::pb::{StorageStreamQuery,SelectedStreamTargetQuery,MigrationPathState as P};
    use std::os::unix::fs::symlink;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let source=d.path();std::fs::write(source.join("f.txt"),b"source file bytes\n").unwrap();git(source,&["add","f.txt"]);git(source,&["commit","-qm","stream proof"]);
        let head=oid(source);let before=snapshot(source);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(source,true)else{panic!("open")};
        let Reply::StorageStream(v)=c.call(Action::StorageStream(StorageStreamQuery{tree_id:repo.tree_id.clone(),commit_oid:head.clone(),anonymize:false}))else{panic!("actual stream")};
        let external=TempDir::new().unwrap();let base=external.path().canonicalize().unwrap();let src=base.join("selected input.stream");let dst=base.join("selected empty directory");std::fs::write(&src,&v.stream).unwrap();std::fs::create_dir(&dst).unwrap();
        let q=SelectedStreamTargetQuery{tree_id:repo.tree_id.clone(),stream_path:src.to_str().unwrap().into(),target_directory:dst.to_str().unwrap().into(),explicitly_read_selected:true,expected_observation_id:String::new()};
        let request=|q:&SelectedStreamTargetQuery|Action::SelectedStreamTarget(q.clone());
        let r=c.call(request(&q));let Reply::SelectedStreamTarget(ready)=r else{panic!("actual selected target {r:?}")};
        assert_eq!(ready.selection.as_ref(),Some(&q));assert_eq!(ready.target_state,P::Empty as i32);assert!(ready.independently_verified&&ready.selected_target_rechecked&&!ready.execution_allowed);assert_eq!(ready.observation_id.len(),64);assert_eq!(ready.private_tip,head);assert_eq!(ready.stream_sha256,v.sha256);assert_eq!(ready.stream_bytes,v.stream.len()as u64);assert_eq!(ready.synthetic_ref,v.synthetic_ref);assert_eq!(ready.commits,v.commits);assert!(std::fs::read_dir(&dst).unwrap().next().is_none());
        let again=SelectedStreamTargetQuery{expected_observation_id:ready.observation_id.clone(),..q.clone()};let Reply::SelectedStreamTarget(rechecked)=c.call(request(&again))else{panic!("same actual input and target recheck")};assert_eq!(rechecked.observation_id,ready.observation_id);
        // A missing or now unsafe input cannot quietly degrade the old
        // observation to a generic fresh-input error or retain authority.
        let moved=base.join("removed actual.stream");std::fs::rename(&src,&moved).unwrap();
        assert!(matches!(c.call(request(&again)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert!(!src.exists());
        symlink(&moved,&src).unwrap();assert!(matches!(c.call(request(&again)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert!(std::fs::symlink_metadata(&src).unwrap().file_type().is_symlink());assert_eq!(std::fs::read(&moved).unwrap(),v.stream);
        std::fs::remove_file(&src).unwrap();std::fs::rename(&moved,&src).unwrap();
        let Reply::SelectedStreamTarget(ready)=c.call(request(&q))else{panic!("fresh selected input after external replacement")};
        let again=SelectedStreamTargetQuery{expected_observation_id:ready.observation_id.clone(),..q.clone()};
        assert!(std::fs::read_dir(&dst).unwrap().next().is_none());assert_unchanged(&before,source);
        let marker=dst.join("keep existing");std::fs::write(&marker,b"must remain").unwrap();assert!(matches!(c.call(request(&again)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::SelectedStreamTarget(blocked)=c.call(request(&q))else{panic!("actual nonempty target")};assert_eq!(blocked.target_state,P::Nonempty as i32);assert!(!blocked.independently_verified&&!blocked.execution_allowed&&blocked.observation_id.is_empty());assert_eq!(std::fs::read(&marker).unwrap(),b"must remain");std::fs::remove_file(&marker).unwrap();
        let Reply::SelectedStreamTarget(overlap)=c.call(request(&SelectedStreamTargetQuery{target_directory:source.to_str().unwrap().into(),..q.clone()}))else{panic!("actual source overlap")};assert_eq!(overlap.target_state,P::Overlap as i32);assert!(!overlap.independently_verified);
        let Reply::SelectedStreamTarget(fresh)=c.call(request(&q))else{panic!("fresh actual target")};let fresh_again=SelectedStreamTargetQuery{expected_observation_id:fresh.observation_id.clone(),..q.clone()};
        let mut altered=v.stream.clone();altered.extend_from_slice(b"\n");std::fs::write(&src,&altered).unwrap();assert!(matches!(c.call(request(&fresh_again)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_eq!(std::fs::read(&src).unwrap(),altered);assert!(std::fs::read_dir(&dst).unwrap().next().is_none());
        std::fs::write(&src,&v.stream).unwrap();let Reply::SelectedStreamTarget(fresh)=c.call(request(&q))else{panic!("fresh input")};std::fs::rename(&dst,base.join("old empty directory")).unwrap();std::fs::create_dir(&dst).unwrap();assert!(matches!(c.call(request(&SelectedStreamTargetQuery{expected_observation_id:fresh.observation_id,..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let pending=base.join(".gitdock-pending-fixture.incomplete");std::fs::write(&pending,&v.stream).unwrap();assert!(matches!(c.call(request(&SelectedStreamTargetQuery{stream_path:pending.to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));assert_eq!(std::fs::read(&pending).unwrap(),v.stream);
        let alias=base.join("alias.stream");symlink(&src,&alias).unwrap();assert!(matches!(c.call(request(&SelectedStreamTargetQuery{stream_path:alias.to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));
        let linked=base.join("hardlink.stream");std::fs::hard_link(&src,&linked).unwrap();assert!(matches!(c.call(request(&q)),Reply::Failure(_)));std::fs::remove_file(&linked).unwrap();
        let target_link=base.join("target alias");symlink(&dst,&target_link).unwrap();let Reply::SelectedStreamTarget(blocked)=c.call(request(&SelectedStreamTargetQuery{target_directory:target_link.to_str().unwrap().into(),..q.clone()}))else{panic!("unsafe selected directory")};assert_eq!(blocked.target_state,P::Unsafe as i32);assert!(!blocked.independently_verified);
        assert!(matches!(c.call(request(&SelectedStreamTargetQuery{explicitly_read_selected:false,..q})),Reply::Failure(_)));assert!(std::fs::read_dir(&dst).unwrap().next().is_none());assert_eq!(std::fs::read(&src).unwrap(),v.stream);assert_unchanged(&before,source);
    }
}
#[test]
fn gd163_actual_direct_web_address_states_and_no_inferred_remote_both_formats(){
    use gitdock_core::pb::{MigrationToolQuery,MigrationToolKind as T};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","fixture"]);
        git(dir,&["config","--local","remote.origin.url","https://private-user:private-secret@example.invalid/clone"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=||Action::MigrationTool(MigrationToolQuery{tree_id:repo.tree_id.clone(),kind:T::Gitweb as i32});
        let before=snapshot(dir);let Reply::MigrationTool(missing)=c.call(q())else{panic!("not configured")};
        assert!(missing.web_config_observed);assert_eq!(missing.web_address_state,"not_configured");assert!(missing.web_address.is_empty()&&missing.web_host.is_empty());assert_unchanged(&before,dir);
        git(dir,&["config","--local","gitdock.webViewUrl","https://EXAMPLE.invalid:8443/project/summary"]);
        let configured=snapshot(dir);let Reply::MigrationTool(v)=c.call(q())else{panic!("explicit web address")};
        assert!(v.web_config_observed&&!v.history_collected);assert_eq!(v.web_address_state,"configured");assert_eq!(v.web_address,"https://example.invalid:8443/project/summary");assert_eq!(v.web_scheme,"https");assert_eq!(v.web_host,"example.invalid");assert_eq!(v.web_port,"8443");assert_unchanged(&configured,dir);
        git(dir,&["config","--local","gitdock.webViewUrl","https://private-user:private-secret@example.invalid/project?token=do-not-return"]);
        let hidden_before=snapshot(dir);let Reply::MigrationTool(hidden)=c.call(q())else{panic!("hidden address")};
        assert!(hidden.web_config_observed);assert_eq!(hidden.web_address_state,"hidden_or_invalid");assert!(hidden.web_address.is_empty()&&hidden.web_host.is_empty()&&hidden.web_scheme.is_empty()&&hidden.web_port.is_empty());
        let raw=hidden.encode_to_vec();for secret in [b"private-secret".as_slice(),b"do-not-return".as_slice(),b"private-user".as_slice()]{assert!(!raw.windows(secret.len()).any(|w|w==secret));}assert_unchanged(&hidden_before,dir);
        git(dir,&["config","--local","--add","gitdock.webViewUrl","https://another.invalid/project"]);
        let duplicate_before=snapshot(dir);let Reply::MigrationTool(duplicate)=c.call(q())else{panic!("duplicate")};assert!(duplicate.web_config_observed);assert_eq!(duplicate.web_address_state,"ambiguous");assert!(duplicate.web_address.is_empty()&&duplicate.web_host.is_empty());assert_unchanged(&duplicate_before,dir);
        let lock=dir.join(".git/config.lock");std::fs::write(&lock,b"external fixture lock").unwrap();let locked=snapshot(dir);let Reply::MigrationTool(unknown)=c.call(q())else{panic!("unknown locked config")};assert!(!unknown.web_config_observed);assert_eq!(unknown.web_address_state,"unknown");assert!(unknown.web_address.is_empty()&&unknown.web_host.is_empty());assert_unchanged(&locked,dir);
    }
}

#[test]
fn migration_bridge_and_tools_actual_capability_both_formats(){
    use gitdock_core::pb::{MigrationBridgeQuery,MigrationBridgeKind as B,MigrationSourceKind as S,MigrationToolQuery,MigrationToolKind as T};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","fixture"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);let actual=Command::new(executable()).arg("--list-cmds=builtins,main,others").output().unwrap();assert!(actual.status.success());
        let text=String::from_utf8(actual.stdout).unwrap();
        for (kind,source,cmd,dep,mode) in [(B::Svn,S::Network,"svn","svn",1),(B::Svn,S::Local,"svn","svn",2),
            (B::P4,S::Depot,"p4","p4",2),(B::Arch,S::Archive,"archimport","tla",1),(B::Cvs,S::Module,"cvsimport","cvs",1)]{
            let authors=if kind==B::Cvs{b"fixture=Fixture Person <fixture@example.invalid>\nfixture=Other Person <other@example.invalid>\ninvalid".to_vec()}else{Vec::new()};
            let Reply::MigrationBridge(v)=c.call(Action::MigrationBridge(MigrationBridgeQuery{tree_id:repo.tree_id.clone(),kind:kind as i32,source:source as i32,mode,authors}))else{panic!("bridge")};
            assert_eq!((v.command_present,v.dependency.as_str()),(text.split_ascii_whitespace().any(|s|s==cmd),dep));
            if kind==B::Cvs{assert_eq!(v.author_rows,3);assert_eq!(v.duplicate_lines,[1,2]);assert_eq!(v.malformed_lines,[3]);assert!(!format!("{v:?}").contains("example.invalid"));}
        }
        for (kind,name) in [(T::CvsServer,"cvsserver"),(T::FilterBranch,"filter-branch"),(T::Gui,"gui"),(T::Gitk,"gitk"),(T::Citool,"citool"),(T::Gitweb,"gitweb")]{
            let Reply::MigrationTool(v)=c.call(Action::MigrationTool(MigrationToolQuery{tree_id:repo.tree_id.clone(),kind:kind as i32}))else{panic!("tool")};
            assert!(!v.history_collected&&!v.git_version.is_empty()&&v.command==name&&v.command_present==text.split_ascii_whitespace().any(|s|s==name));
        }
        assert!(matches!(c.call(Action::MigrationBridge(MigrationBridgeQuery{tree_id:repo.tree_id.clone(),kind:B::Svn as i32,source:S::Depot as i32,mode:100,authors:vec![]})),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
    }
}
#[cfg(target_os="linux")]
#[test]
fn migration_gui_fixed_candidate_path_metadata_actual_both_formats(){
    use gitdock_core::pb::{MigrationToolQuery,MigrationToolKind as T,MigrationExecutableState as E};
    use std::os::unix::fs::{MetadataExt,PermissionsExt};
    let oracle=|exe_path:&Path,name:&str|{
        let Ok(dir)=exe_path.canonicalize()else{return E::Unknown};
        let Ok(meta)=std::fs::metadata(&dir)else{return E::Unknown};if !meta.is_dir(){return E::Unknown;}
        match std::fs::symlink_metadata(dir.join(name)){
            Err(e)if e.kind()==std::io::ErrorKind::NotFound=>E::Absent,
            Ok(m)if m.is_file()&&m.dev()==meta.dev()=>if m.permissions().mode()&0o111!=0{E::Visible}else{E::NonExecutable},
            _=>E::Unknown,
        }
    };
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();git(root,&["commit","--allow-empty","-qm","fixture"]);
        let path_fixture=TempDir::new().unwrap();let paths=path_fixture.path().canonicalize().unwrap();
        let candidate=paths.join("git-gui");let marker=paths.join("git-gui.executed");let script=b"#!/bin/sh\nprintf 'unexpected' > \"$0.executed\"\n";
        let mut native=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){native.env_remove(k);}}
        let out=native.env("LC_ALL","C").env("PATH",&paths).arg("--exec-path").output().unwrap();assert!(out.status.success());let exec=PathBuf::from(String::from_utf8(out.stdout).unwrap().trim_end_matches('\n'));
        let child=Command::new(env!("CARGO_BIN_EXE_gitdock-core")).env("PATH",&paths).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut c=Client{child,id:0};c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("actual open with private PATH")};let before=snapshot(root);
        let query=|c:&mut Client,kind,name,expected:E,count|{let Reply::MigrationTool(v)=c.call(Action::MigrationTool(MigrationToolQuery{tree_id:repo.tree_id.clone(),kind}))else{panic!("actual GUI capability diagnostic")};
            assert!(v.fixed_gui_filename_observed&&!v.history_collected&&v.gui_path_candidate_state==expected as i32&&v.gui_path_directories_observed==count&&v.path_executable_visible==(expected==E::Visible));
            assert_eq!(v.gui_exec_path_candidate_state,oracle(&exec,name)as i32);
            assert!(!format!("{v:?}").contains(paths.to_str().unwrap())&&!format!("{v:?}").contains("unexpected"));assert!(!marker.exists());assert_unchanged(&before,root);};
        query(&mut c,T::Gui as i32,"git-gui",E::Absent,1);query(&mut c,T::Citool as i32,"git-citool",E::Absent,1);
        std::fs::write(&candidate,script).unwrap();std::fs::set_permissions(&candidate,std::fs::Permissions::from_mode(0o600)).unwrap();
        query(&mut c,T::Gui as i32,"git-gui",E::NonExecutable,1);assert_eq!(std::fs::read(&candidate).unwrap(),script);
        std::fs::set_permissions(&candidate,std::fs::Permissions::from_mode(0o700)).unwrap();query(&mut c,T::Gui as i32,"git-gui",E::Visible,1);
        let parked=paths.join("parked");std::fs::rename(&candidate,&parked).unwrap();std::os::unix::fs::symlink(&parked,&candidate).unwrap();
        query(&mut c,T::Gui as i32,"git-gui",E::Unknown,0);assert_eq!(std::fs::read_link(&candidate).unwrap(),parked);assert_eq!(std::fs::read(&parked).unwrap(),script);
        c.close_cleanly();assert!(!marker.exists());assert_unchanged(&before,root);
    }
}

#[test]
fn cvs_local_modules_and_existing_config_lock_unknown_both_formats(){
    use gitdock_core::pb::{MigrationToolQuery,MigrationToolKind as T,MigrationCvsEnableState as E};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("focus.txt"),b"original\n").unwrap();git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","local module base"]);let base=oid(dir);
        git(dir,&["branch","module-other"]);git(dir,&["commit","--allow-empty","-qm","local module tip"]);let tip=oid(dir);
        git(dir,&["config","gitcvs.enabled","true"]);git(dir,&["config","gitcvs.ext.enabled","false"]);git(dir,&["config","gitcvs.dbpass","CVS_PRIVATE_CANARY"]);
        let before=snapshot(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=||Action::MigrationTool(MigrationToolQuery{tree_id:repo.tree_id.clone(),kind:T::CvsServer as i32});
        let Reply::MigrationTool(v)=c.call(query())else{panic!("actual configured CVS diagnostic")};
        assert!(v.cvs_config_observed&&v.cvs_ref_mapping_observed&&!v.history_collected);assert_eq!(v.cvs_direct_enabled,E::Enabled as i32);assert_eq!(v.cvs_ext_enabled,E::Disabled as i32);assert_eq!(v.cvs_pserver_enabled,E::NotConfigured as i32);
        let rows=v.cvs_local_modules.iter().map(|b|(b.name.as_str(),b.oid.as_str())).collect::<std::collections::BTreeMap<_,_>>();
        assert_eq!(rows,std::collections::BTreeMap::from([("refs/heads/main",tip.as_str()),("refs/heads/module-other",base.as_str())]));assert!(!format!("{v:?}").contains("CVS_PRIVATE_CANARY"));assert_eq!(snapshot(dir),before);
        let lock=dir.join(".git/config.lock");std::fs::write(&lock,b"external fixture lock\n").unwrap();let locked=snapshot(dir);
        let Reply::MigrationTool(v)=c.call(query())else{panic!("actual occupied configuration must yield typed unknown diagnostic")};
        assert!(!v.cvs_config_observed&&!v.cvs_ref_mapping_observed&&v.cvs_local_modules.is_empty()&&!v.history_collected);assert_eq!((v.cvs_direct_enabled,v.cvs_ext_enabled,v.cvs_pserver_enabled,v.cvs_include_count),(E::Unknown as i32,E::Unknown as i32,E::Unknown as i32,0));
        assert_eq!(std::fs::read(&lock).unwrap(),b"external fixture lock\n");assert_eq!(snapshot(dir),locked);
        std::fs::remove_file(lock).unwrap();assert_eq!(snapshot(dir),before);let Reply::MigrationTool(v)=c.call(query())else{panic!("explicit fresh unlocked recheck")};
        assert!(v.cvs_config_observed&&v.cvs_ref_mapping_observed&&v.cvs_local_modules.len()==2);assert_eq!(snapshot(dir),before);
    }
}
#[test]
fn migration_quilt_cvs_web_actual_preflight_both_formats(){
    use gitdock_core::pb::{MigrationQuiltQuery,MigrationQuiltItem,MigrationCvsQuery,MigrationWebQuery,MigrationPortState as P};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("focus.txt"),b"a\n").unwrap();
        git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","fixture base"]);let base=oid(dir);
        std::fs::write(dir.join("focus.txt"),b"c\n").unwrap();git(dir,&["commit","-qam","fixture expected"]);let expected=git(dir,&["rev-parse","HEAD^{tree}"]);
        let head=oid(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);
        let patch=|name:&str,old:&str,new:&str|MigrationQuiltItem{name:name.into(),data:format!("Subject: fixture patch\nFrom: Fixture <fixture@example.invalid>\n\ndiff --git a/focus.txt b/focus.txt\n--- a/focus.txt\n+++ b/focus.txt\n@@ -1 +1 @@\n-{old}\n+{new}\n").into_bytes()};
        let q=|series:&[u8],patches:Vec<MigrationQuiltItem>,skip_empty|Action::MigrationQuilt(MigrationQuiltQuery{tree_id:repo.tree_id.clone(),base_oid:base.clone(),series:series.to_vec(),patches,skip_empty});
        let first=patch("first.patch","a","b");let second=patch("second.patch","b","c");
        let Reply::MigrationQuilt(v)=c.call(q(b"first.patch -p1\nsecond.patch\n",vec![second.clone(),first.clone()],false))else{panic!("quilt")};
        assert!(v.complete&&v.failed_line==0&&v.rows.len()==2&&v.rows.iter().all(|r|r.checked&&r.subject_present&&r.author_present));assert_eq!(v.private_tree_oid,String::from_utf8(expected).unwrap().trim());
        let Reply::MigrationQuilt(v)=c.call(q(b"first.patch\nsecond.patch\n",vec![first.clone(),patch("second.patch","wrong","c")],false))else{panic!("bad sequence")};
        assert!(!v.complete&&v.failed_line==2&&v.private_tree_oid.is_empty()&&v.rows[0].checked&&!v.rows[1].checked);
        assert!(matches!(c.call(q(b"../escape.patch\n",vec![first.clone()],false)),Reply::Failure(_)));
        assert!(matches!(c.call(q(b"first.patch\nsecond.patch\n",vec![first.clone()],false)),Reply::Failure(_)));
        let Reply::MigrationQuilt(v)=c.call(q(b"empty.patch\nfirst.patch\n",vec![MigrationQuiltItem{name:"empty.patch".into(),data:vec![]},first],true))else{panic!("skip")};
        assert!(v.complete&&v.rows[0].skipped&&v.rows[1].checked);
        let Reply::MigrationCvs(v)=c.call(Action::MigrationCvs(MigrationCvsQuery{tree_id:repo.tree_id.clone(),commit_oid:head.clone()}))else{panic!("cvs")};
        assert_eq!(v.commit_oid,head);assert!(v.stats_available&&v.files.len()==1&&v.files[0].display_path=="focus.txt"&&v.files[0].added==1&&v.files[0].deleted==1);
        let socket=std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,0)).unwrap();let port=u32::from(socket.local_addr().unwrap().port());
        let web=|port|Action::MigrationWeb(MigrationWebQuery{tree_id:repo.tree_id.clone(),port});
        let Reply::MigrationWeb(v)=c.call(web(port))else{panic!("occupied")};assert_eq!(v.port_state,P::Occupied as i32);assert_eq!(v.port,port);assert_eq!(v.tree_id,repo.tree_id);
        // A different selected port must use a new actual typed observation;
        // the first fixture listener remains held while the second is released.
        let other=std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,0)).unwrap();let next=u32::from(other.local_addr().unwrap().port());assert_ne!(next,port);drop(other);
        let Reply::MigrationWeb(fresh)=c.call(web(next))else{panic!("changed port observation")};assert_eq!(fresh.tree_id,repo.tree_id);assert_eq!(fresh.port,next);assert_eq!(fresh.port_state,P::Available as i32);
        let independently_reopened=std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,next as u16)).unwrap();drop(independently_reopened);
        let Reply::MigrationWeb(old)=c.call(web(port))else{panic!("original port remains occupied")};assert_eq!(old.port,port);assert_eq!(old.port_state,P::Occupied as i32);
        drop(socket);
        let Reply::MigrationWeb(v)=c.call(web(port))else{panic!("available")};assert_eq!(v.port_state,P::Available as i32);
        let again=std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port as u16)).unwrap();drop(again);
        assert!(matches!(c.call(web(0)),Reply::Failure(_)));assert!(matches!(c.call(web(65536)),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));assert_eq!(std::fs::read(dir.join("focus.txt")).unwrap(),b"c\n");
    }
}
#[test]
fn recovery_live_actual_interrupted_source_both_formats(){
    use gitdock_core::pb::RecoveryLiveQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("focus.txt"),b"base\n").unwrap();
        git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);git(dir,&["switch","-c","replay"]);
        std::fs::write(dir.join("focus.txt"),b"replay\n").unwrap();git(dir,&["commit","-qam","replay"]);let original=oid(dir);
        git(dir,&["switch","main"]);std::fs::write(dir.join("focus.txt"),b"target\n").unwrap();git(dir,&["commit","-qam","target"]);let onto=oid(dir);
        git(dir,&["switch","replay"]);
        let mut cmd=Command::new(executable());
        for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(key);}}
        cmd.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","rebase","--merge","main"]);
        let status=cmd.output().unwrap();assert!(!status.status.success());
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);let query=||Action::RecoveryLive(RecoveryLiveQuery{tree_id:repo.tree_id.clone()});
        let Reply::RecoveryLive(v)=c.call(query())else{panic!("live state")};
        assert!(v.active&&v.progress_known&&v.step==1&&v.total==1&&v.current_oid==original&&v.original_oid==original&&v.onto_oid==onto);
        assert_eq!(v.conflicts.len(),1);assert_eq!(v.conflicts[0].display_path,"focus.txt");assert_eq!(v.conflicts[0].stages.len(),3);
        assert_eq!(before,snapshot(dir));
        git(dir,&["rebase","--abort"]);let after=snapshot(dir);
        let Reply::RecoveryLive(v)=c.call(query())else{panic!("external completion")};
        assert!(!v.active&&v.conflicts.is_empty());assert_eq!(after,snapshot(dir));
    }
}
#[test]
fn recovery_lab_staged_continue_skip_abort_actual_both_formats(){
    use gitdock_core::pb::{RecoveryLabStart,RecoveryLabQuery,RecoveryLabResolve,RecoveryLabBackup,RecoveryLabAction,RecoveryLabOutcomeQuery,
        RecoveryLabFile as F,RecoveryLabChoice as C,RecoveryLabOperation as O};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","unrelated source"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let start=||Action::RecoveryLabStart(RecoveryLabStart{tree_id:repo.tree_id.clone()});
        let query=|v:&gitdock_core::pb::RecoveryLabState|Action::RecoveryLabQuery(RecoveryLabQuery{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone()});
        let resolve=|v:&gitdock_core::pb::RecoveryLabState,file:F,choice:C,manual_text:Vec<u8>|Action::RecoveryLabResolve(RecoveryLabResolve{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone(),snapshot:v.snapshot.clone(),file:file as i32,choice:choice as i32,manual_text});
        let backup=|v:&gitdock_core::pb::RecoveryLabState|Action::RecoveryLabBackup(RecoveryLabBackup{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone(),snapshot:v.snapshot.clone()});
        let action=|v:&gitdock_core::pb::RecoveryLabState,operation:O,backup_id:String|Action::RecoveryLabAction(RecoveryLabAction{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone(),snapshot:v.snapshot.clone(),operation:operation as i32,backup_id});
        let outcome=|v:&gitdock_core::pb::RecoveryLabState|Action::RecoveryLabOutcome(RecoveryLabOutcomeQuery{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone(),snapshot:v.snapshot.clone()});
        let Reply::RecoveryLabStart(first)=c.call(start())else{panic!("lab start")};
        assert!(first.active&&first.step==1&&first.total==2&&first.conflicts.len()==2);
        assert!(first.conflicts.iter().any(|f|f.file==F::Text as i32&&f.sides.len()==3&&f.sides.iter().all(|s|!s.text.is_empty())));
        assert!(first.conflicts.iter().any(|f|f.file==F::Binary as i32&&f.sides.len()==3&&f.sides.iter().all(|s|s.text.is_empty()&&s.sha256.len()==64)));
        let Reply::RecoveryLabStart(same)=c.call(start())else{panic!("lab reopen")};assert_eq!((same.session_id,same.snapshot),(first.session_id.clone(),first.snapshot.clone()));
        assert!(matches!(c.call(action(&first,O::Continue,String::new())),Reply::Failure(_)));
        assert!(matches!(c.call(action(&first,O::Skip,String::new())),Reply::Failure(_)));
        assert!(matches!(c.call(resolve(&first,F::Text,C::ManualText,b"<<<<<<< fixture\n".to_vec())),Reply::Failure(_)));
        let Reply::RecoveryLabResolve(text)=c.call(resolve(&first,F::Text,C::ManualText,b"manual fixture\n".to_vec()))else{panic!("resolve text")};assert_eq!(text.conflicts.len(),1);
        assert!(matches!(c.call(resolve(&first,F::Binary,C::Replay,Vec::new())),Reply::Failure(_)));
        let Reply::RecoveryLabResolve(binary)=c.call(resolve(&text,F::Binary,C::Replay,Vec::new()))else{panic!("resolve binary")};assert!(binary.active&&binary.conflicts.is_empty());
        let Reply::RecoveryLabAction(continued)=c.call(action(&binary,O::Continue,String::new()))else{panic!("continue")};
        assert!(continued.active&&continued.step==2&&continued.conflicts.len()==1&&continued.conflicts[0].file==F::Second as i32);
        let Reply::RecoveryLabBackup(saved)=c.call(backup(&continued))else{panic!("backup")};
        assert!(saved.verified&&saved.files>=8&&saved.sha256.len()==64&&saved.backup_id.len()==64);
        let Reply::RecoveryLabQuery(reopened)=c.call(query(&continued))else{panic!("reopen")};assert_eq!(reopened.backup_count,1);assert_eq!(reopened.snapshot,continued.snapshot);
        let Reply::RecoveryLabAction(skipped)=c.call(action(&continued,O::Skip,saved.backup_id))else{panic!("skip")};
        assert!(!skipped.active&&skipped.completed&&!skipped.aborted&&skipped.clean&&skipped.backup_count==1);
        let Reply::RecoveryLabOutcome(v)=c.call(outcome(&skipped))else{panic!("outcome")};
        assert!(v.completed&&v.comparison_available&&!v.range_diff.is_empty()&&v.original==first.original&&v.new_tip==skipped.head);
        let Reply::RecoveryLabStart(new)=c.call(start())else{panic!("new lab")};assert_ne!(new.session_id,first.session_id);
        let Reply::RecoveryLabBackup(saved)=c.call(backup(&new))else{panic!("backup before abort")};
        let Reply::RecoveryLabAction(aborted)=c.call(action(&new,O::Abort,saved.backup_id))else{panic!("abort")};
        assert!(!aborted.active&&aborted.aborted&&aborted.clean&&aborted.head==new.original&&aborted.backup_count==1);
        let Reply::RecoveryLabOutcome(v)=c.call(outcome(&aborted))else{panic!("abort outcome")};assert!(v.aborted&&!v.comparison_available&&v.new_tip==new.original);
        assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn file_operation_lab_real_private_restore_move_untrack_both_formats(){
    use gitdock_core::pb::{FileOperationPlanQuery,FileOperationBackupQuery,FileOperationExecuteQuery,FileOperationKind as K,FileOperationPhase as P};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","source"]);let before=snapshot(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let plan=|kind:K,hazard_fixture|Action::FileOperationPlan(FileOperationPlanQuery{tree_id:repo.tree_id.clone(),kind:kind as i32,hazard_fixture,..Default::default()});
        let backup=|v:&gitdock_core::pb::FileOperationState|Action::FileOperationBackup(FileOperationBackupQuery{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone(),snapshot:v.snapshot.clone()});
        let execute=|v:&gitdock_core::pb::FileOperationState,backup_id:String,confirm_missing_deletion|Action::FileOperationExecute(FileOperationExecuteQuery{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone(),snapshot:v.snapshot.clone(),backup_id,confirm_missing_deletion});
        for (kind,hazard) in [(K::Restore,false),(K::Restore,true),(K::Move,false),(K::Move,true),(K::Untrack,false),(K::Untrack,true)]{
            let Reply::FileOperationPlan(v)=c.call(plan(kind,hazard))else{panic!("plan {kind:?} {hazard}")};
            assert!(v.phase==P::Prepared as i32&&!v.snapshot.is_empty()&&v.paths.len()==10);
            if hazard&&matches!(kind,K::Move|K::Untrack){assert!(v.blocked);assert!(matches!(c.call(backup(&v)),Reply::Failure(_)));continue;}
            assert!(!v.blocked);assert!(matches!(c.call(execute(&v,String::new(),hazard)),Reply::Failure(_)));
            let Reply::FileOperationBackup(b)=c.call(backup(&v))else{panic!("backup")};assert!(b.verified&&b.files>=5&&b.sha256.len()==64);
            if hazard{assert!(matches!(c.call(execute(&v,b.backup_id.clone(),false)),Reply::Failure(_)));}
            let Reply::FileOperationExecute(after)=c.call(execute(&v,b.backup_id.clone(),hazard))else{panic!("execute {kind:?} {hazard}")};
            assert!(after.phase==P::Verified as i32&&after.backup_count==1&&after.head==v.head);
            let path=|n:&str|after.paths.iter().find(|p|p.path==n).unwrap();
            match kind{
                K::Restore if hazard=>assert!(!path("new.txt").exists&&path("new.txt").tracked&&after.index_digest==v.index_digest),
                K::Restore=>assert!(path("fixture.txt").exists&&path("fixture.txt").tracked&&after.index_digest==v.index_digest),
                K::Move=>assert!(!path("fixture.txt").exists&&path("renamed/fixture.txt").exists&&path("renamed/fixture.txt").tracked),
                K::Untrack=>assert!(path("fixture.txt").exists&&!path("fixture.txt").tracked),_=>unreachable!()
            }
            assert!(matches!(c.call(execute(&v,b.backup_id,hazard)),Reply::Failure(_)));
            assert_eq!(before,snapshot(dir));
        }
    }
}
#[test]
fn file_operation_lab_clean_and_stash_real_protocol_both_formats(){
    use gitdock_core::pb::{FileOperationPlanQuery,FileOperationBackupQuery,FileOperationExecuteQuery,FileOperationCleanRecheckQuery,FileOperationKind as K,FileOperationPhase as P};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","source"]);let before=snapshot(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        for hazard in [false,true]{
            let q=FileOperationPlanQuery{tree_id:repo.tree_id.clone(),kind:K::Clean as i32,hazard_fixture:hazard,include_dirs:true,include_ignored:true,..Default::default()};
            let Reply::FileOperationPlan(v)=c.call(Action::FileOperationPlan(q))else{panic!("clean plan")};
            assert_eq!(v.clean_candidates,["ignored.tmp","scratch/","untracked.txt"]);
            let Reply::FileOperationCleanRecheck(r)=c.call(Action::FileOperationCleanRecheck(FileOperationCleanRecheckQuery{tree_id:repo.tree_id.clone(),session_id:v.session_id,snapshot:v.snapshot}))else{panic!("recheck")};
            assert_eq!(r.unchanged,!hazard);if hazard{assert_eq!(r.added,["late.txt"]);}else{assert!(r.added.is_empty());}
        }
        for (kind,hazard,keep_index,include_untracked) in [(K::StashCreate,false,true,true),(K::StashCreate,false,false,false),(K::StashCreate,true,true,false),(K::StashApply,false,false,false),(K::StashApply,true,false,false)]{
            let q=FileOperationPlanQuery{tree_id:repo.tree_id.clone(),kind:kind as i32,hazard_fixture:hazard,keep_index,include_untracked,..Default::default()};
            let Reply::FileOperationPlan(v)=c.call(Action::FileOperationPlan(q))else{panic!("stash plan")};
            let Reply::FileOperationBackup(b)=c.call(Action::FileOperationBackup(FileOperationBackupQuery{tree_id:repo.tree_id.clone(),session_id:v.session_id.clone(),snapshot:v.snapshot.clone()}))else{panic!("stash backup")};
            let Reply::FileOperationExecute(after)=c.call(Action::FileOperationExecute(FileOperationExecuteQuery{tree_id:repo.tree_id.clone(),session_id:v.session_id,snapshot:v.snapshot,backup_id:b.backup_id,confirm_missing_deletion:false}))else{panic!("stash execute {kind:?} {hazard} {keep_index} {include_untracked}")};
            assert_eq!(after.phase,P::Verified as i32);assert_eq!(after.backup_count,1);
            if kind==K::StashCreate{assert_eq!(after.new_stash,!hazard);}else{assert_eq!(after.stash_oid,v.stash_oid);assert_eq!(!after.conflicts.is_empty(),hazard);}
            assert_eq!(before,snapshot(dir));
        }
    }
}
#[test]
fn commit_ignore_actual_rules_tracked_and_negation_both_formats(){
    use gitdock_core::pb::CommitIgnoreQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::create_dir(dir.join("nested")).unwrap();
        std::fs::write(dir.join(".gitignore"),b"*.tmp\n!keep.tmp\n").unwrap();std::fs::write(dir.join("nested/.gitignore"),b"*.cache\n").unwrap();
        std::fs::write(dir.join("tracked.tmp"),b"tracked ignored fixture").unwrap();
        git(dir,&["add","-f",".gitignore","nested/.gitignore","tracked.tmp"]);git(dir,&["commit","-qm","ignore fixture"]);let head=oid(dir);
        // Changed live rules are intentionally outside immutable query scope.
        std::fs::write(dir.join(".gitignore"),b"*.txt\n").unwrap();
        let before=snapshot(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=|path:&str|Action::CommitIgnore(CommitIgnoreQuery{tree_id:repo.tree_id.clone(),oid:head.clone(),path:path.into()});
        for (path,tracked,ignored,matched,rule,line) in [("tracked.tmp",true,false,false,"",0),("ignored.tmp",false,true,true,".gitignore",1),
            ("keep.tmp",false,false,true,".gitignore",2),("nested/item.cache",false,true,true,"nested/.gitignore",1),("plain.txt",false,false,false,"",0)]{
            let response=c.call(query(path));let Reply::CommitIgnore(v)=response else{panic!("ignore {path}: {response:?}")};
            assert_eq!((v.tracked,v.ignored,v.matched_rule,v.rule_file.as_str(),v.rule_line),(tracked,ignored,matched,rule,line));
        }
        assert!(matches!(c.call(query("../unsafe")),Reply::Failure(_)));assert!(matches!(c.call(query(".git/config")),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn ignore_editor_actual_private_unborn_save_stage_and_stale_both_formats(){
    use gitdock_core::pb::{IgnoreEditorOpenQuery,IgnoreEditorPreviewQuery,IgnoreEditorSaveQuery,IgnoreEditorAdvanceQuery,IgnoreEditorTarget as T};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();let before=snapshot(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let open=||Action::IgnoreEditorOpen(IgnoreEditorOpenQuery{tree_id:repo.tree_id.clone()});
        let Reply::IgnoreEditorOpen(initial)=c.call(open())else{panic!("editor")};
        assert!(initial.unborn&&initial.tracked_paths==["local.properties"]);
        let shared=b"/local.properties\n/target/\n!README.md\n# keep spaces  \n".to_vec();
        let make=|s:&gitdock_core::pb::IgnoreEditorState,target:T,rules:Vec<u8>,stage_shared,stage_readme|IgnoreEditorPreviewQuery{
            tree_id:repo.tree_id.clone(),session_id:s.session_id.clone(),snapshot:s.snapshot.clone(),target:target as i32,rules,stage_shared,stage_readme};
        let q=make(&initial,T::Shared,shared.clone(),true,true);
        let Reply::IgnoreEditorPreview(preview)=c.call(Action::IgnoreEditorPreview(q.clone()))else{panic!("preview")};
        assert!(preview.hits.iter().any(|h|h.path=="local.properties"&&h.tracked&&h.ignored_by_rule&&h.line==1&&h.source==".gitignore"));
        assert!(preview.hits.iter().any(|h|h.path=="target/build.tmp"&&!h.tracked&&h.ignored_by_rule&&h.line==2));
        let Reply::IgnoreEditorAdvance(changed)=c.call(Action::IgnoreEditorAdvance(IgnoreEditorAdvanceQuery{tree_id:repo.tree_id.clone(),session_id:initial.session_id.clone(),snapshot:initial.snapshot.clone()}))else{panic!("external fixture advance")};
        assert!(changed.tracked_paths.contains(&"notes.txt".to_owned())&&changed.snapshot!=initial.snapshot);
        assert!(matches!(c.call(Action::IgnoreEditorSave(IgnoreEditorSaveQuery{input:Some(q),plan_digest:preview.plan_digest})),Reply::Failure(_)));
        let q=make(&changed,T::Shared,shared.clone(),true,true);
        let Reply::IgnoreEditorPreview(preview)=c.call(Action::IgnoreEditorPreview(q.clone()))else{panic!("fresh preview")};
        let Reply::IgnoreEditorSave(saved)=c.call(Action::IgnoreEditorSave(IgnoreEditorSaveQuery{input:Some(q),plan_digest:preview.plan_digest}))else{panic!("save")};
        assert!(saved.saved&&saved.rule_staged&&saved.readme_staged);let state=saved.state.unwrap();
        assert_eq!(state.shared_rules,shared);assert_eq!(state.tracked_paths,[".gitignore","README.md","local.properties","notes.txt"]);
        let local=b"/notes.txt\n".to_vec();
        assert!(matches!(c.call(Action::IgnoreEditorPreview(make(&state,T::Local,local.clone(),true,false))),Reply::Failure(_)));
        let q=make(&state,T::Local,local.clone(),false,false);
        let Reply::IgnoreEditorPreview(preview)=c.call(Action::IgnoreEditorPreview(q.clone()))else{panic!("local preview")};
        assert!(preview.hits.iter().any(|h|h.path=="notes.txt"&&h.tracked&&h.ignored_by_rule&&h.source==".git/info/exclude"));
        let Reply::IgnoreEditorSave(saved)=c.call(Action::IgnoreEditorSave(IgnoreEditorSaveQuery{input:Some(q),plan_digest:preview.plan_digest}))else{panic!("local save")};
        assert!(saved.saved&&!saved.rule_staged&&!saved.readme_staged);let after=saved.state.unwrap();
        assert_eq!(after.local_rules,local);assert_eq!(after.shared_rules,shared);assert_eq!(after.index_digest,state.index_digest);
        assert_eq!(before,snapshot(dir));
        // Actual partial save: an ignored untracked README is not force-staged.
        let mut c=Client::new();c.hello();let Reply::Repository(_)=c.open(dir,true)else{panic!("open second")};
        let Reply::IgnoreEditorOpen(s)=c.call(open())else{panic!("fresh editor")};let q=make(&s,T::Shared,b"/README.md\n".to_vec(),true,true);
        let Reply::IgnoreEditorPreview(p)=c.call(Action::IgnoreEditorPreview(q.clone()))else{panic!("partial preview")};
        let Reply::IgnoreEditorSave(v)=c.call(Action::IgnoreEditorSave(IgnoreEditorSaveQuery{input:Some(q),plan_digest:p.plan_digest}))else{panic!("partial save")};
        assert!(v.saved&&v.rule_staged&&!v.readme_staged&&!v.state.unwrap().tracked_paths.contains(&"README.md".into()));assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn undo_actual_revert_preview_remote_tracking_and_backup_evidence_both_formats(){
    use gitdock_core::pb::{UndoPreflightQuery,UndoSourceKind as K,UndoBackupQuery,FileOperationPlanQuery,FileOperationKind as F,FileOperationBackupQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("focus.txt"),b"base\n").unwrap();git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);let base=oid(dir);
        std::fs::write(dir.join("focus.txt"),b"changed\n").unwrap();git(dir,&["commit","-qam","selected"]);let head=oid(dir);
        git(dir,&["update-ref","refs/remotes/origin/main",&head]);let before=snapshot(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let query=|expected_digest:String|Action::UndoPreflight(UndoPreflightQuery{tree_id:repo.tree_id.clone(),kind:K::Commit as i32,head_oid:head.clone(),commit_oid:head.clone(),expected_digest});
        let Reply::UndoPreflight(v)=c.call(query(String::new()))else{panic!("undo")};
        assert_eq!(v.local_remote_containing_count,1);assert!(!v.publication_verified&&v.preview_available&&v.digest.len()==64);
        let preview=v.preview.unwrap();assert_eq!(preview.commit_oid,head);assert_eq!(preview.parent_oid,base);assert_eq!(preview.total,1);
        assert_eq!(before,snapshot(dir));
        let Reply::UndoPreflight(repeat)=c.call(query(v.digest.clone()))else{panic!("repeat")};assert_eq!(repeat.digest,v.digest);
        git(dir,&["update-ref","refs/remotes/origin/main",&base]);let after=snapshot(dir);
        assert!(matches!(c.call(query(v.digest)),Reply::Failure(_)));
        let Reply::UndoPreflight(fresh)=c.call(query(String::new()))else{panic!("fresh")};assert_eq!(fresh.local_remote_containing_count,0);
        let missing=||Action::UndoPreflight(UndoPreflightQuery{tree_id:repo.tree_id.clone(),kind:K::NoVersion as i32,..Default::default()});
        let Reply::UndoPreflight(no)=c.call(missing())else{panic!("no version")};assert!(!no.preview_available&&no.preview.is_none()&&no.verified_generated_backups==0);
        let Reply::FileOperationPlan(p)=c.call(Action::FileOperationPlan(FileOperationPlanQuery{tree_id:repo.tree_id.clone(),kind:F::Restore as i32,..Default::default()}))else{panic!("file plan")};
        let Reply::FileOperationBackup(b)=c.call(Action::FileOperationBackup(FileOperationBackupQuery{tree_id:repo.tree_id.clone(),session_id:p.session_id,snapshot:p.snapshot}))else{panic!("generated backup")};
        let Reply::UndoBackup(inv)=c.call(Action::UndoBackup(UndoBackupQuery{tree_id:repo.tree_id.clone()}))else{panic!("inventory")};
        assert!(!inv.ordinary_backup_known&&inv.rows.len()==1&&inv.rows[0].verified&&inv.rows[0].id==b.backup_id&&inv.rows[0].sha256==b.sha256);
        let Reply::UndoPreflight(no)=c.call(missing())else{panic!("no version with practice backup")};assert!(!no.preview_available&&no.verified_generated_backups==1);
        assert_eq!(after,snapshot(dir));
    }
}

// FLOW-15 partial: one real direct repository with an actual registered
// linked checkout and shared object store, not a generated maintenance lab.
// A fixture-owned active lock is present during the blocked observations;
// this does not model an arbitrary concurrent writer or authorize cleanup.
#[test]
fn flow15_shared_repository_maintenance_and_redacted_diagnostics_both_formats(){
    use gitdock_core::pb::{MaintenanceTaskQuery,MaintenanceTaskKind as K,MaintenanceExpiryQuery,WorktreeListQuery,WorktreeOpenQuery};
    use sha2::{Digest,Sha256};
    use std::time::{Duration,SystemTime};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();let sites=TempDir::new().unwrap();let linked=sites.path().join("shared-flow15");
        // A deterministic bounded 512 KiB fixture, not private user contents.
        let mut bytes=Vec::with_capacity(512*1024);let mut state=42u32;
        for _ in 0..512*1024{state=state.wrapping_mul(1664525).wrapping_add(1013904223);bytes.push((state>>24)as u8);}
        std::fs::write(dir.join("large.bin"),&bytes).unwrap();git(dir,&["add","large.bin"]);git(dir,&["commit","-qm","FLOW15_PRIVATE_MESSAGE"]);
        git(dir,&["repack","-a"]);git(dir,&["worktree","add","-qb","shared-flow15",linked.to_str().unwrap()]);
        git(dir,&["commit","--allow-empty","-qm","new pack root"]);
        git(dir,&["config","remote.origin.url","https://FLOW15_PRIVATE_TOKEN@example.invalid/private"]);
        git(dir,&["config","gc.pruneExpire","token=FLOW15_PRIVATE_POLICY"]);
        std::fs::write(dir.join("old-unreachable.bin"),b"FLOW15_PRIVATE_OBJECT").unwrap();
        let old=String::from_utf8(git(dir,&["hash-object","-w","old-unreachable.bin"])).unwrap().trim().to_owned();
        let old_object=dir.join(".git/objects").join(&old[..2]).join(&old[2..]);
        let mut permissions=std::fs::metadata(&old_object).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;permissions.set_mode(0o600);}
        #[cfg(windows)] permissions.set_readonly(false);
        std::fs::set_permissions(&old_object,permissions).unwrap();
        std::fs::OpenOptions::new().write(true).open(&old_object).unwrap().set_times(std::fs::FileTimes::new().set_modified(SystemTime::now()-Duration::from_secs(20*86400))).unwrap();
        let mtime=std::fs::metadata(&old_object).unwrap().modified().unwrap();let head=oid(dir);
        let all=||[snapshot(dir),snapshot(&linked)];let initial=all();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open direct repository")};
        let scope=||MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()};
        let task=||Action::MaintenanceTask(MaintenanceTaskQuery{tree_id:repo.tree_id.clone(),kind:K::GraphSimulation as i32});
        let expiry=||Action::MaintenanceExpiry(MaintenanceExpiryQuery{tree_id:repo.tree_id.clone(),expire_days:14});
        let Reply::WorktreeList(list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:repo.tree_id.clone(),..Default::default()}))else{panic!("actual shared worktree inventory")};
        let entry=list.entries.iter().find(|e|e.branch=="refs/heads/shared-flow15").expect("registered linked checkout");
        assert_eq!(Path::new(std::str::from_utf8(&entry.path_key).unwrap()).canonicalize().unwrap(),linked.canonicalize().unwrap());
        let linked_key=entry.path_key.clone();
        // External fixture process holds an actual exclusive lock in the
        // direct index location while the core runs in another process.
        let lock=dir.join(".git/index.lock");let mut owner=std::fs::OpenOptions::new().create_new(true).write(true).open(&lock).unwrap();
        owner.write_all(b"FLOW15_PRIVATE_LOCK").unwrap();owner.sync_all().unwrap();let locked=all();
        let Reply::MaintenanceTask(t)=c.call(task())else{panic!("blocked task")};
        assert!(t.busy&&!t.captured&&!t.task_completed&&!t.readback_verified);
        let Reply::MaintenanceGcPlan(g)=c.call(Action::MaintenanceGcPlan(scope()))else{panic!("blocked gc")};
        assert!(g.busy&&!g.check_complete&&!g.space_known);
        assert!(matches!(c.call(expiry()),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        assert!(matches!(c.call(Action::MaintenanceRepackPreview(scope())),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
        assert_eq!(all(),locked);assert_eq!(std::fs::read(&lock).unwrap(),b"FLOW15_PRIVATE_LOCK");
        // Only this fixture owns and releases the lock. The linked checkout
        // remains registered throughout the entire subsequent review.
        drop(owner);std::fs::remove_file(&lock).unwrap();assert_eq!(all(),initial);
        let Reply::MaintenanceSpace(s)=c.call(Action::MaintenanceSpace(scope()))else{panic!("space")};
        assert!(s.pack_count==1&&s.pack_bytes>=256*1024&&s.loose_count>0);
        let Reply::MaintenanceGcPlan(g)=c.call(Action::MaintenanceGcPlan(scope()))else{panic!("gc plan")};
        assert!(!g.busy&&g.requires_protection&&g.unreachable_count>0&&g.prune_policy=="未知（需复核）");
        let Reply::MaintenanceExpiry(p)=c.call(expiry())else{panic!("expiry preview")};
        assert!(p.excluded_packed_duplicates>0&&p.candidates.iter().any(|r|r.oid==old&&r.object_type=="blob"));
        let Reply::MaintenanceRepackPreview(r)=c.call(Action::MaintenanceRepackPreview(scope()))else{panic!("repack preview")};
        assert!(r.verified&&r.before_bytes>0&&r.after_bytes>=r.before_bytes&&r.packs.iter().any(|p|p.existing)&&r.packs.iter().any(|p|!p.existing));
        let Reply::MaintenanceDiagnosticArchive(a)=c.call(Action::MaintenanceDiagnosticArchive(scope()))else{panic!("statistics archive")};
        assert!(a.stats_available&&a.entries.len()==2&&a.sha256==format!("{:x}",Sha256::digest(&a.data)));
        let mut at=0;let mut names=std::collections::BTreeSet::new();
        for entry in &a.entries{
            assert_eq!(&a.data[at..at+4],b"PK\x03\x04");let size=u32::from_le_bytes(a.data[at+22..at+26].try_into().unwrap()) as usize;
            let n=u16::from_le_bytes(a.data[at+26..at+28].try_into().unwrap()) as usize;at+=30;
            assert_eq!(&a.data[at..at+n],entry.name.as_bytes());at+=n;assert_eq!(size,entry.bytes as usize);
            let data=&a.data[at..at+size];assert_eq!(entry.sha256,format!("{:x}",Sha256::digest(data)));at+=size;
            assert!(names.insert(entry.name.as_str()));if entry.name=="summary.json"{let text=std::str::from_utf8(data).unwrap();assert!(text.contains("statistics-only")&&text.contains("\"stats_available\": true"));}
        }
        assert_eq!(names,std::collections::BTreeSet::from(["README.txt","summary.json"]));assert_eq!(&a.data[at..at+4],b"PK\x01\x02");
        let Reply::MaintenanceIssueDraft(draft)=c.call(Action::MaintenanceIssueDraft(scope()))else{panic!("local draft")};
        assert!(draft.stats_available&&draft.text.contains("Reproduction steps")&&draft.sha256==format!("{:x}",Sha256::digest(draft.text.as_bytes())));
        for text in [String::from_utf8_lossy(&a.data).as_ref(),draft.text.as_str()]{
            for forbidden in ["FLOW15_PRIVATE_","example.invalid","shared-flow15",dir.to_str().unwrap(),linked.to_str().unwrap(),&head,&old]{assert!(!text.contains(forbidden));}
        }
        assert_eq!(all(),initial);assert_eq!(std::fs::metadata(&old_object).unwrap().modified().unwrap(),mtime);
        // Linked checkout is a distinct context sharing the same object
        // store. Existing bounded direct-maintenance gate must still refuse
        // it, not pretend all linked roots were captured or protected.
        let Reply::Repository(other)=c.call(Action::WorktreeOpen(WorktreeOpenQuery{tree_id:repo.tree_id.clone(),path_key:linked_key,trusted:true,..Default::default()}))else{panic!("linked open")};
        assert_eq!(other.repo_id,repo.repo_id);assert_ne!(other.tree_id,repo.tree_id);
        assert!(matches!(c.call(task()),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::MaintenanceGcPlan(MaintenanceSpaceQuery{tree_id:other.tree_id})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_eq!(all(),initial);
    }
}


// A native fixture opens only its own inert local listening socket. The app
// must not bind, connect, launch a daemon or expose endpoint/process details.
#[test]
fn storage_daemon_selected_local_listener_observation_never_connects(){
    use gitdock_core::pb::{StorageCapabilityQuery,StorageComponentKind as K};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        let listener=std::net::TcpListener::bind(("127.0.0.1",0)).unwrap();listener.set_nonblocking(true).unwrap();
        let port=listener.local_addr().unwrap().port()as u32;
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let q=|kind:K,listener_port:u32|Action::StorageCapability(StorageCapabilityQuery{tree_id:repo.tree_id.clone(),kind:kind as i32,listener_port});
        let Reply::StorageCapability(v)=c.call(q(K::Daemon,port))else{panic!("listener observation")};
        assert_eq!(v.listener_port,port);assert!(!v.history_collected);assert_eq!(v.command,"daemon");
        #[cfg(target_os="linux")]{assert!(v.ipv4_observed);assert!(v.ipv4_listening>=1);}
        #[cfg(not(target_os="linux"))]{assert!(!v.ipv4_observed&&!v.ipv6_observed);assert_eq!((v.ipv4_listening,v.ipv6_listening),(0,0));}
        assert_eq!(listener.accept().unwrap_err().kind(),std::io::ErrorKind::WouldBlock);
        assert!(matches!(c.call(q(K::Daemon,65536)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert!(matches!(c.call(q(K::HttpBackend,port)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert_unchanged(&before,dir);c.close_cleanly();
    }
}

#[test]
fn live_ignore_actual_local_rules_and_raw_index_unborn_and_born_both_formats(){
    use sha2::{Digest,Sha256};
    use gitdock_core::pb::LiveIgnoreQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();let cache=TempDir::new().unwrap();
        // Explicitly isolate a supported case-sensitive local profile even
        // on hosts whose default init chooses case folding.
        git(dir,&["config","core.ignorecase","false"]);
        std::fs::create_dir_all(dir.join("build space")).unwrap();
        std::fs::write(dir.join(".gitignore"),b"*.tmp\nmissing/\n").unwrap();
        std::fs::write(dir.join("build space/.gitignore"),b"!keep.tmp\n").unwrap();
        std::fs::create_dir_all(dir.join(".git/info")).unwrap();std::fs::write(dir.join(".git/info/exclude"),b"local.data\n").unwrap();
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("unborn open")};
        let req=|path:&str,ignore_index|Action::LiveIgnore(LiveIgnoreQuery{tree_id:repo.tree_id.clone(),path:path.to_owned(),explicitly_local_rules_only:true,ignore_index});
        let before=snapshot(dir);let reply=c.call(req("build space/report.tmp",false));let Reply::LiveIgnore(v)=reply else{panic!("unborn ignore {reply:?}")};
        assert!(v.unborn&&!v.index_present&&v.raw_index_sha256.is_empty()&&v.ignored&&v.ignored_by_rule&&v.matched_rule&&v.source_unchanged&&v.external_rules_excluded&&!v.target_present);
        assert_eq!((&*v.rule_file,v.rule_line,&*v.pattern),(".gitignore",1,"*.tmp"));assert_eq!(before,snapshot(dir));
        std::fs::write(dir.join("tracked.tmp"),b"tracked content never copied\n").unwrap();git(dir,&["add","-f","--","tracked.tmp"]);
        let before=snapshot(dir);
        let Reply::LiveIgnore(v)=c.call(req("tracked.tmp",false))else{panic!("tracked")};
        assert!(v.unborn&&v.index_present&&v.tracked&&v.ignored_by_rule&&!v.ignored&&v.target_present);
        assert_eq!(v.raw_index_sha256,format!("{:x}",Sha256::digest(std::fs::read(dir.join(".git/index")).unwrap())));
        let Reply::LiveIgnore(v)=c.call(req("tracked.tmp",true))else{panic!("no-index")};assert!(v.tracked&&v.ignored&&v.ignored_by_rule);assert_eq!(before,snapshot(dir));
        for (path,file,line,pattern,ignored) in [
            ("build space/report.tmp",".gitignore",1,"*.tmp",true),
            ("build space/keep.tmp","build space/.gitignore",1,"!keep.tmp",false),
            ("missing/inner/file",".gitignore",2,"missing/",true),
            ("local.data",".git/info/exclude",1,"local.data",true)]{
            let reply=c.call(req(path,false));let Reply::LiveIgnore(v)=reply else{panic!("{path} local rule {reply:?}")};
            assert_eq!((&*v.rule_file,v.rule_line,&*v.pattern,v.ignored),(file,line,pattern,ignored));assert!(!v.tracked&&v.matched_rule&&v.source_unchanged&&v.external_rules_excluded);
            assert_eq!(v.rule_file_sha256,format!("{:x}",Sha256::digest(std::fs::read(dir.join(file)).unwrap())));assert_eq!(before,snapshot(dir));
        }
        let Reply::LiveIgnore(v)=c.call(req("nothing.txt",false))else{panic!("empty")};assert!(!v.tracked&&!v.matched_rule&&!v.ignored&&v.rule_file.is_empty());assert_eq!(before,snapshot(dir));
        for path in ["../outside",".git/config","build space","tracked.tmp/child","build space/../local.data"]{assert!(matches!(c.call(req(path,false)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));}
        let mut wrong=LiveIgnoreQuery{tree_id:"wrong".into(),path:"local.data".into(),explicitly_local_rules_only:true,ignore_index:false};
        assert!(matches!(c.call(Action::LiveIgnore(wrong.clone())),Reply::Failure(_)));wrong.tree_id=repo.tree_id.clone();wrong.explicitly_local_rules_only=false;assert!(matches!(c.call(Action::LiveIgnore(wrong)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        let external=TempDir::new().unwrap();let outside=external.path().join("global-ignore");std::fs::write(&outside,b"outside-only.data\n").unwrap();
        git(dir,&["config","core.excludesfile",outside.to_str().unwrap()]);let scoped=snapshot(dir);
        let Reply::LiveIgnore(v)=c.call(req("outside-only.data",false))else{panic!("external exclusions deliberately out of scope")};
        assert!(!v.ignored&&!v.matched_rule&&v.external_rules_excluded);assert_eq!(scoped,snapshot(dir));assert_eq!(std::fs::read(&outside).unwrap(),b"outside-only.data\n");
        git(dir,&["config","--unset","core.excludesfile"]);
        // New real local rule after prior response must be evaluated afresh.
        std::fs::write(dir.join(".gitignore"),b"*.tmp\nmissing/\n!report.tmp\n").unwrap();let changed=snapshot(dir);
        let Reply::LiveIgnore(v)=c.call(req("build space/report.tmp",false))else{panic!("new rule")};assert!(!v.ignored&&v.matched_rule&&v.rule_line==3);assert_eq!(changed,snapshot(dir));
        std::fs::write(dir.join(".git/index.lock"),b"foreign lock").unwrap();let locked=snapshot(dir);assert!(matches!(c.call(req("local.data",false)),Reply::Failure(_)));assert_eq!(locked,snapshot(dir));std::fs::remove_file(dir.join(".git/index.lock")).unwrap();
        #[cfg(unix)]{
            std::fs::create_dir(dir.join("unsafe")).unwrap();std::os::unix::fs::symlink("../.gitignore",dir.join("unsafe/.gitignore")).unwrap();
            assert!(matches!(c.call(req("unsafe/report.tmp",false)),Reply::Failure(_)));assert_eq!(std::fs::read_link(dir.join("unsafe/.gitignore")).unwrap(),PathBuf::from("../.gitignore"));
            std::fs::remove_file(dir.join("unsafe/.gitignore")).unwrap();std::fs::remove_dir(dir.join("unsafe")).unwrap();
        }
        git(dir,&["commit","-qm","initial"]);let Reply::Repository(repo)=c.open(dir,true)else{panic!("born reopen")};let head=oid(dir);let born=snapshot(dir);
        let Reply::LiveIgnore(v)=c.call(Action::LiveIgnore(LiveIgnoreQuery{tree_id:repo.tree_id,path:"local.data".into(),explicitly_local_rules_only:true,ignore_index:false}))else{panic!("born")};
        assert!(!v.unborn&&v.index_present&&v.head_oid==head&&v.ignored&&v.rule_file==".git/info/exclude"&&v.source_unchanged);assert_eq!(born,snapshot(dir));
    }
}

// A genuinely missing previously observed ref target produces incomplete
// native pack-refs output in the private copy, not a synthetic fault hook.
#[test]
fn maintenance_pack_refs_actual_incomplete_output_not_publishable_both_formats(){
    use gitdock_core::pb::MaintenancePackRefsVerificationState as State;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","healthy selected HEAD"]);
        let head=oid(dir);git(dir,&["branch","side"]);
        std::fs::write(dir.join("withdrawn-object"),b"fixture only withdrawn object\n").unwrap();
        let missing=String::from_utf8(git(dir,&["hash-object","-w","withdrawn-object"])).unwrap().trim().to_owned();
        assert_ne!(head,missing);git(dir,&["update-ref","refs/tags/zz-withdrawn",&missing]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open selected actual repository")};
        let q=||Action::MaintenancePackRefsPreview(MaintenanceSpaceQuery{tree_id:repo.tree_id.clone()});
        let before=snapshot(dir);
        let Reply::MaintenancePackRefsPreview(good)=c.call(q())else{panic!("initial native complete output")};
        assert!(good.verified&&good.direct_count>=3&&good.missing_direct_count==0&&good.verification_state==State::MaintenancePackRefsVerified as i32);
        assert!(good.rows.iter().any(|row|row.display_name=="refs/tags/zz-withdrawn"&&row.oid==missing&&row.candidate));
        assert_unchanged(&before,dir);
        let object=dir.join(".git/objects").join(&missing[..2]).join(&missing[2..]);
        let mut perms=std::fs::metadata(&object).unwrap().permissions();
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)] perms.set_readonly(false);
        std::fs::set_permissions(&object,perms).unwrap();std::fs::remove_file(&object).unwrap();
        let actor=snapshot(dir);
        let Reply::MaintenancePackRefsPreview(refused)=c.call(q())else{panic!("actual native incomplete output receipt")};
        assert_eq!(refused.tree_id,repo.tree_id);assert!(!refused.verified&&refused.rows.is_empty()&&refused.direct_count==0);
        assert_eq!(refused.verification_state,State::MaintenancePackRefsOutputIncomplete as i32);assert_eq!(refused.missing_direct_count,1);
        assert_eq!(head,oid(dir));assert_eq!(std::fs::read(dir.join(".git/refs/tags/zz-withdrawn")).unwrap(),format!("{missing}\n").as_bytes());
        assert_unchanged(&actor,dir);
        let restored=String::from_utf8(git(dir,&["hash-object","-w","withdrawn-object"])).unwrap().trim().to_owned();
        assert_eq!(restored,missing);let after=snapshot(dir);
        let Reply::MaintenancePackRefsPreview(fresh)=c.call(q())else{panic!("actual separately requested complete output")};
        assert!(fresh.verified&&fresh.missing_direct_count==0&&fresh.verification_state==State::MaintenancePackRefsVerified as i32);
        assert_eq!(fresh.rows,good.rows);assert_eq!(fresh.direct_count,good.direct_count);assert_unchanged(&after,dir);c.close_cleanly();
    }
}


#[test]
fn maintenance_task_midx_actual_checksum_rejection_both_formats(){
    use gitdock_core::pb::{MaintenanceTaskQuery,MaintenanceTaskKind as K,MaintenanceVerifierState as S};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","maintenance baseline"]);let prior=oid(dir);git(dir,&["commit","--allow-empty","-qm","selected maintenance tip"]);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=||Action::MaintenanceTask(MaintenanceTaskQuery{tree_id:repo.tree_id.clone(),kind:K::MidxVerify as i32});
        let initial=snapshot(dir);let Reply::MaintenanceTask(v)=c.call(q())else{panic!("missing midx")};
        assert_eq!(v.verification_state,S::NotRun as i32);assert!(v.captured&&v.source_unchanged&&!v.native_verify_attempted&&!v.native_verify_exit_code_known&&!v.private_verifier_inputs_unchanged&&!v.dependent_write_authorized);assert_eq!(initial,snapshot(dir));
        git(dir,&["repack","-a"]);git(dir,&["multi-pack-index","write"]);git(dir,&["multi-pack-index","verify","--no-progress"]);
        let before=snapshot(dir);let Reply::MaintenanceTask(v)=c.call(q())else{panic!("valid midx")};
        assert_eq!(v.verification_state,S::Passed as i32);assert!(v.captured&&v.task_completed&&v.readback_verified&&v.native_verify_attempted&&v.native_verify_exit_code_known&&v.private_verifier_inputs_unchanged&&v.source_unchanged&&!v.dependent_write_authorized);assert_eq!(v.native_verify_exit_code,0);assert_eq!(before,snapshot(dir));
        // Independent protocol negative: the Qt fixture separately corrupts
        // a true OOFF entry while recomputing the correct native-format hash.
        let midx=dir.join(".git/objects/pack/multi-pack-index");let original=std::fs::read(&midx).unwrap();let mut raw=original.clone();*raw.last_mut().unwrap()^=1;
        let mut perms=std::fs::metadata(&midx).unwrap().permissions();#[cfg(unix)]{use std::os::unix::fs::PermissionsExt;perms.set_mode(0o600);}
        #[cfg(windows)]perms.set_readonly(false);
        std::fs::set_permissions(&midx,perms).unwrap();std::fs::write(&midx,&raw).unwrap();
        let corrupt=snapshot(dir);let Reply::MaintenanceTask(v)=c.call(q())else{panic!("native rejection")};
        assert_eq!(v.verification_state,S::NativeRejected as i32);assert!(v.captured&&v.task_completed&&!v.readback_verified&&v.native_verify_attempted&&v.native_verify_exit_code_known&&v.native_verify_exit_code!=0&&v.private_verifier_inputs_unchanged&&v.source_unchanged&&!v.dependent_write_authorized);assert_eq!(corrupt,snapshot(dir));assert_eq!(std::fs::read(&midx).unwrap(),raw);
        // An explicit external fixture actor changes the selected HEAD only
        // after restoring the valid MIDX. The retained old context must refuse.
        std::fs::write(&midx,original).unwrap();git(dir,&["update-ref","refs/heads/main",&prior]);let changed=snapshot(dir);
        let Reply::Failure(e)=c.call(q())else{panic!("old selected HEAD must be refused")};assert_eq!(e.code,gitdock_core::pb::ErrorCode::StaleContext as i32);assert_eq!(changed,snapshot(dir));
    }
}
