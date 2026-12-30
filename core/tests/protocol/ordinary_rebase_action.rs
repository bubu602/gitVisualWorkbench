use super::*;
use gitdock_core::pb::{OrdinaryRebaseActionQuery,RecoveryLiveQuery,ErrorCode};
fn fixture(fmt:&str)->(TempDir,String,String){fixture_named(fmt,None)}
fn fixture_named(fmt:&str,extra:Option<&str>)->(TempDir,String,String){
    let d=TempDir::new().unwrap();let r=d.path();git(r,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    git(r,&["config","user.name","Fixture"]);git(r,&["config","user.email","fixture@example.invalid"]);git(r,&["config","core.autocrlf","false"]);git(r,&["config","core.ignorecase","false"]);git(r,&["config","core.precomposeunicode","true"]);
    std::fs::write(r.join("conflict.txt"),b"base\n").unwrap();std::fs::write(r.join("clean.txt"),b"base clean\n").unwrap();if let Some(name)=extra{std::fs::write(r.join(name),b"unchanged independent path\n").unwrap();}git(r,&["add","."]);git(r,&["commit","-qm","base"]);git(r,&["branch","topic"]);
    std::fs::write(r.join("conflict.txt"),b"onto\n").unwrap();git(r,&["commit","-qam","onto"]);let onto=oid(r);
    git(r,&["switch","-q","topic"]);std::fs::write(r.join("conflict.txt"),b"topic\n").unwrap();std::fs::write(r.join("clean.txt"),b"automatically merged\n").unwrap();git(r,&["commit","-qam","topic"]);let original=oid(r);
    let mut cmd=Command::new(executable());for (k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let status=cmd.current_dir(r).args(["-c","maintenance.auto=false","-c","gc.auto=0","rebase","--merge","main"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap();
    assert_eq!(status.status.code(),Some(1));assert_eq!(oid(r),onto);assert!(r.join(".git/rebase-merge").is_dir());(d,original,onto)
}
fn request(repo:&gitdock_core::pb::Repository,orig:&str,onto:&str,operation:&str)->OrdinaryRebaseActionQuery{OrdinaryRebaseActionQuery{tree_id:repo.tree_id.clone(),expected_current_oid:orig.into(),expected_original_oid:orig.into(),expected_onto_oid:onto.into(),operation:operation.into(),confirm_private_review:true,expected_snapshot:String::new()}}
#[test]
fn ordinary_rebase_action_actual_skip_and_continue_both_formats(){
    for fmt in ["sha1","sha256"]{
        let(d,orig,onto)=fixture(fmt);let r=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(r,true)else{panic!("open");};
        let Reply::RecoveryLive(l)=c.call(Action::RecoveryLive(RecoveryLiveQuery{tree_id:repo.tree_id.clone()}))else{panic!("live")};assert!(l.active&&l.total==1&&l.step==1&&l.conflicts.len()==1);
        let before=snapshot(r);let mut q=request(&repo,&orig,&onto,"skip");let response=c.call(Action::OrdinaryRebaseAction(q.clone()));let Reply::OrdinaryRebaseAction(v)=response else{panic!("prepare skip {fmt}: {response:?}")};assert!(!v.private_completed&&v.affected_paths==vec!["clean.txt","conflict.txt"]&&v.source_unmerged==1&&v.source_staged_paths==1&&v.source_metadata_rechecked&&!v.execution_allowed);assert_unchanged(&before,r);
        q.expected_snapshot=v.snapshot;let response=c.call(Action::OrdinaryRebaseAction(q.clone()));let Reply::OrdinaryRebaseAction(v)=response else{panic!("skip {response:?}")};assert!(v.private_completed&&v.source_worktree_not_read&&v.source_metadata_rechecked&&!v.execution_allowed);assert_eq!(v.private_head_oid,onto);assert_unchanged(&before,r);
        // Native external fixture actor stages its resolution; old skip seal and old scope no longer apply.
        std::fs::write(r.join("conflict.txt"),b"resolved independently\n").unwrap();git(r,&["add","conflict.txt"]);let resolved=snapshot(r);assert!(matches!(c.call(Action::OrdinaryRebaseAction(q)),Reply::Failure(_)));assert_unchanged(&resolved,r);
        let mut q=request(&repo,&orig,&onto,"continue");let response=c.call(Action::OrdinaryRebaseAction(q.clone()));let Reply::OrdinaryRebaseAction(v)=response else{panic!("continue prepare {response:?}")};assert_eq!(v.source_unmerged,0);assert_eq!(v.source_staged_paths,2);assert!(!v.private_completed);
        q.expected_snapshot=v.snapshot;let response=c.call(Action::OrdinaryRebaseAction(q.clone()));let Reply::OrdinaryRebaseAction(v)=response else{panic!("continue {response:?}")};assert!(v.private_completed&&v.source_metadata_rechecked&&!v.execution_allowed);assert_ne!(v.private_head_oid,onto);assert_eq!(v.private_tree_oid.len(),onto.len());assert_unchanged(&resolved,r);
        // A source edit to staged resolution invalidates the prepared action; never revert external data.
        std::fs::write(r.join("conflict.txt"),b"changed again\n").unwrap();git(r,&["add","conflict.txt"]);let changed=snapshot(r);assert!(matches!(c.call(Action::OrdinaryRebaseAction(q)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,r);
    }
}
#[test]
fn ordinary_rebase_action_refuses_unknown_sequence_and_consent(){
    let(d,orig,onto)=fixture("sha256");let r=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(r,true)else{panic!("open");};let mut q=request(&repo,&orig,&onto,"skip");q.confirm_private_review=false;let before=snapshot(r);
    assert!(matches!(c.call(Action::OrdinaryRebaseAction(q.clone())),Reply::Failure(f)if f.code==ErrorCode::TrustRequired as i32));assert_unchanged(&before,r);
    q.confirm_private_review=true;std::fs::write(r.join(".git/rebase-merge/git-rebase-todo"),b"exec false\n").unwrap();let before=snapshot(r);assert!(matches!(c.call(Action::OrdinaryRebaseAction(q)),Reply::Failure(f)if f.code==ErrorCode::Unsupported as i32));assert_unchanged(&before,r);
}

#[test]
fn ordinary_rebase_action_precompose_refuses_even_unchanged_non_ascii_path_both_formats(){
    for fmt in ["sha1","sha256"]{
        let(d,orig,onto)=fixture_named(fmt,Some("不变.txt"));let r=d.path();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(r,true)else{panic!("open {fmt}")};
        let before=snapshot(r);let q=request(&repo,&orig,&onto,"skip");
        let response=c.call(Action::OrdinaryRebaseAction(q));assert!(matches!(&response,Reply::Failure(f)if f.code==ErrorCode::Unsupported as i32&&f.message.contains("ASCII")),"{fmt}: {response:?}");
        assert_unchanged(&before,r);
    }
}
