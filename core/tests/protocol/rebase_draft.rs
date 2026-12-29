use super::*;
use gitdock_core::pb::{RebasePlanQuery,RebaseReviewQuery,RebaseStep};
fn commit(dir:&Path,name:&str)->String{
    git(dir,&["commit","-q","--allow-empty","-m",name]);oid(dir)
}
fn opened(dir:&Path,cache:&Path)->(Client,String){
    let mut c=Client::in_temp(cache);c.hello();
    let Reply::Repository(repo)=c.open(dir,true) else {panic!("open")};(c,repo.tree_id)
}
fn plan(tree:&str,target:&str,source:&str)->Action {
    Action::RebasePlan(RebasePlanQuery{tree_id:tree.into(),target_oid:target.into(),source_oid:source.into()})
}
fn step(oid:&str,action:i32,message:&str)->RebaseStep{
    RebaseStep{oid:oid.into(),action,message:message.into()}
}
#[test]
fn rebase_draft_exact_permutation_digest_and_no_writes(){
    for fmt in ["sha1","sha256"]{
        let repo=workspace_fixture(fmt);let dir=repo.path();let cache=TempDir::new().unwrap();
        let base=commit(dir,"base");git(dir,&["branch","source"]);let left=commit(dir,"target");
        git(dir,&["switch","-q","source"]);let a=commit(dir,"first");let b=commit(dir,"second");
        let tip=commit(dir,"third");let frozen=snapshot(dir);
        let(mut c,tree)=opened(dir,cache.path());
        let Reply::RebasePlan(p)=c.call(plan(&tree,&left,&tip)) else {panic!("plan")};
        assert_eq!(p.base_oid,base);assert_eq!(p.commits.iter().map(|x|&x.oid).collect::<Vec<_>>(),vec![&a,&b,&tip]);
        let review=|steps|Action::RebaseReview(RebaseReviewQuery{tree_id:tree.clone(),plan_digest:p.digest.clone(),steps});
        let valid=vec![step(&tip,3,"new subject\n\nbody"),step(&a,2,""),step(&b,5,"")];
        let Reply::RebaseReview(first)=c.call(review(valid.clone())) else {panic!("review")};
        assert_eq!((first.groups,first.dropped),(1,1));
        let mut second=valid.clone();second[2].action=4;
        let Reply::RebaseReview(next)=c.call(review(second)) else {panic!("squash")};assert_ne!(next.digest,first.digest);
        for bad in [vec![step(&a,4,""),step(&b,1,""),step(&tip,1,"")],vec![step(&a,1,""),step(&a,1,""),step(&tip,1,"")],
                    vec![step(&a,1,"")],vec![step(&a,1,"bad"),step(&b,1,""),step(&tip,1,"")],vec![step(&a,3," "),step(&b,1,""),step(&tip,1,"")],
                    vec![step(&a,99,""),step(&b,1,""),step(&tip,1,"")]]{
            assert!(matches!(c.call(review(bad)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        }
        assert!(matches!(c.call(plan(&tree,&tip,&tip)),Reply::Failure(_)));
        assert!(matches!(c.call(review(valid)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),frozen);
    }
}
#[test]
fn rebase_draft_refuses_merge_over_budget_and_shallow(){
    let repo=workspace_fixture("sha1");let dir=repo.path();let cache=TempDir::new().unwrap();
    let base=commit(dir,"base");git(dir,&["branch","target"]);
    git(dir,&["switch","-qc","side"]);commit(dir,"side");
    git(dir,&["switch","-q","main"]);commit(dir,"main");git(dir,&["merge","-q","--no-ff","-m","merge","side"]);let merge=oid(dir);
    let(mut c,tree)=opened(dir,cache.path());
    assert!(matches!(c.call(plan(&tree,&base,&merge)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    git(dir,&["switch","-qc","long","target"]);
    for i in 0..100{git(dir,&["commit","-q","--allow-empty","-m",&format!("step {i}")]);}
    let tip=oid(dir);let(mut c,tree)=opened(dir,cache.path());
    assert!(matches!(c.call(plan(&tree,&base,&tip)),Reply::RebasePlan(p) if p.commits.len()==100));
    let tip=commit(dir,"over cap");let(mut c,tree)=opened(dir,cache.path());
    assert!(matches!(c.call(plan(&tree,&base,&tip)),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
    std::fs::write(dir.join(".git/shallow"),format!("{base}\n")).unwrap();let(mut c,tree)=opened(dir,cache.path());
    assert!(matches!(c.call(plan(&tree,&base,&tip)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
}

#[test]
fn rebase_draft_refuses_unrelated_and_crisscross_histories(){
    let repo=workspace_fixture("sha1");let dir=repo.path();let cache=TempDir::new().unwrap();
    commit(dir,"base");git(dir,&["branch","side"]);let a=commit(dir,"left");
    git(dir,&["switch","-q","side"]);let b=commit(dir,"right");
    git(dir,&["merge","-q","--no-ff","-m","right merge",&a]);let right=oid(dir);
    git(dir,&["switch","-q","main"]);git(dir,&["merge","-q","--no-ff","-m","left merge",&b]);let left=oid(dir);
    let(mut c,tree)=opened(dir,cache.path());
    assert!(matches!(c.call(plan(&tree,&left,&right)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    git(dir,&["switch","--orphan","unrelated"]);let foreign=commit(dir,"independent");
    let(mut c,tree)=opened(dir,cache.path());
    assert!(matches!(c.call(plan(&tree,&left,&foreign)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    assert!(matches!(c.call(plan(&tree,&a,&foreign)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
}
