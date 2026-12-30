use super::*;
#[test]
fn environment_isolated_diagnostics_bind_hello_without_repository(){
    let mut c=Client::new();c.hello();
    let Reply::Environment(r)=c.call(Action::Environment(gitdock_core::pb::EnvironmentQuery{build_options:true})) else {panic!("actual diagnostics")};
    assert!(r.git_version.starts_with("git version "));
    assert!(r.build_options_observed,"{}",r.git_version);
    assert!(r.redacted_build_output.starts_with(&r.git_version));
    assert!(r.capabilities.iter().any(|c|c.command=="log"&&c.state=="builtin"));
    assert!(r.capabilities.iter().any(|c|c.command=="lfs"&&c.state=="unknown_external"));
    let Reply::Environment(r)=c.call(Action::Environment(gitdock_core::pb::EnvironmentQuery{build_options:false})) else {panic!("capabilities")};
    assert!(!r.build_options_observed&&r.redacted_build_output.is_empty());
    for format in ["sha1","sha256"] {
        let dir=workspace_fixture(format);
        std::fs::write(dir.path().join("focus.txt"),b"committed focus\n").unwrap();
        git(dir.path(), &["add","--","focus.txt"]);
        git(dir.path(), &["commit","-qm","environment fixture"]);
        let index=std::fs::read(dir.path().join(".git/index")).unwrap();
        let head=std::fs::read(dir.path().join(".git/HEAD")).unwrap();
        let config=std::fs::read(dir.path().join(".git/config")).unwrap();
        let mut scoped=Client::new();scoped.hello();
        assert!(matches!(scoped.open(dir.path(),true),Reply::Repository(_)));
        assert!(matches!(scoped.call(Action::Environment(gitdock_core::pb::EnvironmentQuery{build_options:true})),Reply::Failure(_)));
        assert_eq!(std::fs::read(dir.path().join(".git/index")).unwrap(),index);
        assert_eq!(std::fs::read(dir.path().join(".git/HEAD")).unwrap(),head);
        assert_eq!(std::fs::read(dir.path().join(".git/config")).unwrap(),config);
    }
}
