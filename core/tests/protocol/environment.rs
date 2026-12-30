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
    let dir=workspace_fixture("sha1");
    assert!(matches!(c.open(dir.path(),true),Reply::Repository(_)));
    assert!(matches!(c.call(Action::Environment(gitdock_core::pb::EnvironmentQuery{build_options:true})),Reply::Failure(_)));
}
