use super::*;
use gitdock_core::pb::{OrdinaryUnstageLinesPreviewQuery,OrdinaryUnstageLinesPreview,OrdinaryUnstageLinesBuildQuery,OrdinaryUnstageBackupQuery,
    OrdinaryUnstageConfirmQuery,OrdinaryUnstageStatusQuery,OrdinaryUnstagePhase as P,UnstageEdit,unstage_edit::Side};
const HEAD:&[u8]=b"first head\nkeep middle\nsecond head\n";
const INDEX:&[u8]=b"first staged\nkeep middle\nsecond staged\n";
const RESULT:&[u8]=b"first head\nkeep middle\nsecond staged\n";
const LIVE:&[u8]=b"independent work\nkeep middle\nsecond live\n";
fn fixture(fmt:&str,seed:bool)->TempDir{
    let d=TempDir::new().unwrap();let r=d.path();
    git(r,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    for (k,v) in [("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(r,&["config",k,v]);}
    std::fs::write(r.join("selected.txt"),HEAD).unwrap();std::fs::write(r.join("other.txt"),b"other head\n").unwrap();
    git(r,&["add","."]);git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","base"]);
    std::fs::write(r.join("selected.txt"),INDEX).unwrap();std::fs::write(r.join("other.txt"),b"other staged\n").unwrap();git(r,&["add","."]);
    std::fs::write(r.join("selected.txt"),LIVE).unwrap();
    if seed{std::fs::write(r.join("candidate-seed"),RESULT).unwrap();git(r,&["hash-object","-w","candidate-seed"]);std::fs::remove_file(r.join("candidate-seed")).unwrap();}
    d
}
fn vault()->TempDir{
    let d=TempDir::new().unwrap();
    #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(d.path(),std::fs::Permissions::from_mode(0o700)).unwrap();}
    d
}
fn preview(tree:&str)->Action{Action::OrdinaryUnstageLinesPreview(OrdinaryUnstageLinesPreviewQuery{tree_id:tree.into(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true})}
fn ids(p:&OrdinaryUnstageLinesPreview,all:bool)->Vec<UnstageEdit>{
    p.lines.iter().filter(|r|all||r.source_line==1).map(|r|UnstageEdit{hunk:r.hunk,ordinal:r.ordinal,side:if r.added{Side::RestoreHead as i32}else{Side::RemoveIndex as i32}}).collect()
}
fn build(p:&OrdinaryUnstageLinesPreview,selected:Vec<UnstageEdit>)->Action{
    Action::OrdinaryUnstageLinesBuild(OrdinaryUnstageLinesBuildQuery{tree_id:p.tree_id.clone(),preview_id:p.preview_id.clone(),
        total_rows:p.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:false})
}
#[test]
fn ordinary_unstage_lines_pinned_selected_partial_both_formats(){
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1"){assert_eq!(pin.len(),64);}
    for fmt in ["sha1","sha256"]{
        let d=fixture(fmt,true);let dir=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);let response=c.call(preview(&repo.tree_id));
        if pin.is_empty()||!cfg!(target_os="linux"){assert!(matches!(response,Reply::Failure(_)));assert_unchanged(&before,dir);continue;}
        let Reply::OrdinaryUnstageLinesPreview(p)=response else{panic!("preview {response:?}")};
        assert!(p.raw_only&&!p.execution_allowed&&p.total_rows==4&&p.lines.len()==4);
        let chosen=ids(&p,false);assert_eq!(chosen.len(),2);assert!(chosen.iter().any(|e|e.side()==Side::RemoveIndex)&&chosen.iter().any(|e|e.side()==Side::RestoreHead));
        assert_unchanged(&before,dir);let response=c.call(build(&p,chosen.clone()));
        let Reply::OrdinaryUnstageLinesBuild(v)=response else{panic!("build {response:?}")};
        assert!(v.candidate_verified&&v.source_candidate_exists&&v.working_file_retained&&v.selected_rows==2&&v.unselected_rows==2);
        assert_ne!(v.candidate_oid,p.head_blob_oid);assert_ne!(v.candidate_oid,p.old_index_oid);assert_unchanged(&before,dir);
        assert!(matches!(c.call(build(&p,chosen)),Reply::Failure(_)));assert_unchanged(&before,dir);
        let vault=vault();let path=vault.path().canonicalize().unwrap();
        // Whole-file route cannot use a selected-line plan or receipt.
        let bq=OrdinaryUnstageBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),
            explicitly_create_backup:true,explicitly_recheck_selected:true};
        assert!(matches!(c.call(Action::OrdinaryUnstageBackup(bq.clone())),Reply::Failure(_)));assert_unchanged(&before,dir);
        let response=c.call(Action::OrdinaryUnstageLinesBackup(bq));let Reply::OrdinaryUnstageLinesBackup(b)=response else{panic!("backup {response:?}")};
        assert!(b.independently_verified);let bytes=std::fs::read(path.join(&b.backup_relative_path)).unwrap();
        assert!(bytes.starts_with(b"GDULBACK\x01")&&bytes.windows(INDEX.len()).any(|w|w==INDEX)&&bytes.windows(LIVE.len()).any(|w|w==LIVE));
        assert!(bytes.windows(HEAD.len()).any(|w|w==HEAD)&&bytes.windows(RESULT.len()).any(|w|w==RESULT));
        let raw=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();assert!(bytes.windows(raw.len()).any(|w|w==raw.as_slice()));assert_unchanged(&before,dir);
        let make=|yes|OrdinaryUnstageConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),
            explicitly_confirmed:yes,explicitly_recheck_selected:true};
        assert!(matches!(c.call(Action::OrdinaryUnstageLinesConfirm(make(false))),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryUnstageConfirm(make(true))),Reply::Failure(_)));assert_unchanged(&before,dir);
        let response=c.call(Action::OrdinaryUnstageLinesConfirm(make(true)));let Reply::OrdinaryUnstageLinesConfirm(s)=response else{panic!("confirm {response:?}")};
        assert_eq!(s.phase,P::Completed as i32,"{s:?}");assert_eq!(s.verified_candidate_oid,v.candidate_oid);assert!(s.readback_verified&&s.durable_backup_verified&&s.working_file_retained&&s.index_only);
        let after=snapshot(dir);assert_ne!(before,after);assert!(before.keys().chain(after.keys()).filter(|p|before.get(*p)!=after.get(*p)).all(|p|p==Path::new(".git/index")));
        assert_eq!(git(dir,&["show",":selected.txt"]),RESULT);assert_eq!(git(dir,&["show",":other.txt"]),b"other staged\n");assert_eq!(std::fs::read(dir.join("selected.txt")).unwrap(),LIVE);
        assert!(matches!(c.call(Action::OrdinaryUnstageLinesConfirm(make(true))),Reply::Failure(_)));assert_unchanged(&after,dir);
        let Reply::OrdinaryUnstageLinesStatus(s)=c.call(Action::OrdinaryUnstageLinesStatus(OrdinaryUnstageStatusQuery{tree_id:repo.tree_id,plan_id:v.plan_id}))else{panic!("status")};
        assert_eq!(s.phase,P::Completed as i32);assert!(s.readback_verified);assert_unchanged(&after,dir);
    }
}
#[cfg(target_os="linux")]
#[test]
fn ordinary_unstage_lines_pinned_no_fallback_flags_stale_replay(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    let d=fixture("sha1",false);let dir=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let before=snapshot(dir);let Reply::OrdinaryUnstageLinesPreview(p)=c.call(preview(&repo.tree_id))else{panic!("preview")};
    assert!(matches!(c.call(build(&p,ids(&p,false))),Reply::Failure(_)));assert_unchanged(&before,dir);
    // No candidate creation, whole-file fallback, or reuse following missing blob.
    assert!(matches!(c.call(build(&p,ids(&p,false))),Reply::Failure(_)));
    std::fs::write(dir.join("candidate-seed"),RESULT).unwrap();git(dir,&["hash-object","-w","candidate-seed"]);std::fs::remove_file(dir.join("candidate-seed")).unwrap();
    let Reply::OrdinaryUnstageLinesPreview(p)=c.call(preview(&repo.tree_id))else{panic!("preview all")};
    let before=snapshot(dir);assert!(matches!(c.call(build(&p,ids(&p,true))),Reply::Failure(_)));assert_unchanged(&before,dir);
    let Reply::OrdinaryUnstageLinesPreview(p)=c.call(preview(&repo.tree_id))else{panic!("preview dup")};
    let mut chosen=ids(&p,false);chosen[1]=chosen[0].clone();assert!(matches!(c.call(build(&p,chosen)),Reply::Failure(_)));assert_unchanged(&before,dir);
    git(dir,&["update-index","--assume-unchanged","other.txt"]);let before=snapshot(dir);
    assert!(matches!(c.call(preview(&repo.tree_id)),Reply::Failure(_)));assert_unchanged(&before,dir);git(dir,&["update-index","--no-assume-unchanged","other.txt"]);
    let Reply::OrdinaryUnstageLinesPreview(p)=c.call(preview(&repo.tree_id))else{panic!("preview stale")};
    std::fs::write(dir.join("other.txt"),b"new other staged\n").unwrap();git(dir,&["add","other.txt"]);let before=snapshot(dir);
    assert!(matches!(c.call(build(&p,ids(&p,false))),Reply::Failure(_)));assert_unchanged(&before,dir);
    let Reply::OrdinaryUnstageLinesPreview(p)=c.call(preview(&repo.tree_id))else{panic!("fresh preview")};
    let response=c.call(build(&p,ids(&p,false)));let Reply::OrdinaryUnstageLinesBuild(v)=response else{panic!("build {response:?}")};
    let vault=vault();let path=vault.path().canonicalize().unwrap();
    let Reply::OrdinaryUnstageLinesBackup(b)=c.call(Action::OrdinaryUnstageLinesBackup(OrdinaryUnstageBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
        vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("backup")};
    let q=OrdinaryUnstageConfirmQuery{tree_id:repo.tree_id,plan_id:v.plan_id,receipt_digest:b.receipt_digest,challenge:b.challenge,explicitly_confirmed:true,explicitly_recheck_selected:true};
    std::fs::write(dir.join("selected.txt"),b"later live edit\n").unwrap();let before=snapshot(dir);
    assert!(matches!(c.call(Action::OrdinaryUnstageLinesConfirm(q.clone())),Reply::Failure(_)));assert_unchanged(&before,dir);
    assert!(matches!(c.call(Action::OrdinaryUnstageLinesConfirm(q)),Reply::Failure(_)));assert_unchanged(&before,dir);
    assert!(path.join(b.backup_relative_path).is_file());
}
