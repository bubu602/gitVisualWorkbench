use super::*;
#[test]
fn ref_name_check_fixed_rules_and_local_collision_both_formats(){
    use gitdock_core::pb::RefNameQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["branch","feature/existing"]);git(p,&["tag","main"]);git(p,&["pack-refs","--all"]);
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};
        let req=|name:&str,branch|Action::RefNameCheck(RefNameQuery{tree_id:r.tree_id.clone(),name:name.into(),branch});
        let before=snapshot(p);
        for (name,branch,canonical,collision) in [("new/export",true,"refs/heads/new/export","none"),("main",true,"refs/heads/main","exact"),
            ("MAIN",true,"refs/heads/MAIN","case"),("feature",true,"refs/heads/feature","hierarchy"),("refs/tags/main",false,"refs/tags/main","exact")]{
            let Reply::RefNameCheck(v)=c.call(req(name,branch))else{panic!("format")};
            assert!(v.valid);assert_eq!(v.canonical,canonical);assert_eq!(v.collision,collision);
        }
        for name in ["@{-1}","HEAD","-x","x..y","a//b","x.lock","a b","x~1","refs/heads/x"]{
            let Reply::RefNameCheck(v)=c.call(req(name,true))else{panic!("invalid result")};assert!(!v.valid&&v.canonical.is_empty());
        }
        assert_eq!(before,snapshot(p));
        git(p,&["config","include.path","outside"]);let before=snapshot(p);
        assert!(matches!(c.call(req("safe",true)),Reply::Failure(_)));assert_eq!(before,snapshot(p));
    }
}
