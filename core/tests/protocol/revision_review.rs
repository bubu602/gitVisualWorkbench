use super::*;
#[test]
fn exact_revision_resolution_range_and_symbolic_real_protocol_both_formats(){
    use gitdock_core::pb::{RevisionResolveQuery,RevisionRangeQuery,SymbolicQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        git(dir,&["checkout","-qb","side"]);git(dir,&["commit","--allow-empty","-qm","side"]);
        git(dir,&["checkout","-q","main"]);git(dir,&["commit","--allow-empty","-qm","main parent"]);let parent=oid(dir);
        git(dir,&["merge","--no-ff","side","-m","merge"]);let head=oid(dir);
        git(dir,&["branch","same"]);git(dir,&["tag","same",&base]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let resolve=|expr:&str,expected:&str|Action::RevisionResolve(RevisionResolveQuery{tree_id:repo.tree_id.clone(),expression:expr.into(),expected_type:expected.into()});
        let symbol=|name:&str,recursive|Action::SymbolicQuery(SymbolicQuery{tree_id:repo.tree_id.clone(),name:name.into(),recursive});
        let range=|start:&str,end:&str,merges_only,limit|RevisionRangeQuery{tree_id:repo.tree_id.clone(),start:start.into(),end:end.into(),merges_only,limit,..Default::default()};
        let tree=String::from_utf8(git(dir,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let unrelated=String::from_utf8(git(dir,&["commit-tree",&tree,"-m","unrelated fixture"])).unwrap().trim().to_owned();
        std::fs::write(dir.join(".git/refs/heads").join(&head),format!("{base}\n")).unwrap();
        let before=snapshot(dir);
        let Reply::RevisionResolve(v)=c.call(resolve(&head,"commit"))else{panic!("exact full ID")};assert_eq!(v.oid,head);
        let Reply::RevisionResolve(v)=c.call(resolve("HEAD~1","commit"))else{panic!("parent")};assert_eq!(v.oid,parent);assert_eq!(v.base_oid,head);
        let Reply::RevisionResolve(v)=c.call(resolve("same","commit"))else{panic!("ambiguous")};assert_eq!(v.status,"ambiguous");assert_eq!(v.candidates.len(),2);assert!(v.oid.is_empty());
        let Reply::RevisionResolve(v)=c.call(resolve("HEAD","blob"))else{panic!("type")};assert_eq!(v.status,"type_mismatch");assert!(v.oid.is_empty());
        let Reply::RevisionResolve(v)=c.call(resolve(&head[..12],"commit"))else{panic!("short")};assert_eq!(v.oid,head);
        for bad in ["--all","HEAD:path","HEAD@{1}","HEAD~999999","HEAD^{}x"]{assert!(matches!(c.call(resolve(bad,"commit")),Reply::Failure(_)));}
        let Reply::SymbolicQuery(v)=c.call(symbol("HEAD",true))else{panic!("symbolic")};assert_eq!(v.status,"resolved");assert_eq!(v.short_name,"main");assert_eq!(v.steps[0].target,"refs/heads/main");assert_eq!(v.oid,head);
        let Reply::SymbolicQuery(v)=c.call(symbol("HEAD",false))else{panic!("one step")};assert_eq!(v.status,"symbolic");assert!(v.oid.is_empty());
        let Reply::RevisionRange(v)=c.call(Action::RevisionRange(range(&base,"HEAD",true,10)))else{panic!("merge range")};
        assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].oid,head);assert_eq!(v.rows[0].parents.len(),2);
        let Reply::RevisionRange(v)=c.call(Action::RevisionRange(range(&head,&head,false,10)))else{panic!("empty")};assert_eq!(v.status,"empty");assert!(v.rows.is_empty());
        let Reply::RevisionRange(v)=c.call(Action::RevisionRange(range(&head,&unrelated,false,10)))else{panic!("unrelated")};assert_eq!(v.status,"unrelated");assert!(v.rows.is_empty());
        let Reply::RevisionRange(v)=c.call(Action::RevisionRange(range("--all","HEAD",false,10)))else{panic!("bad boundary")};assert_eq!(v.status,"invalid_start");assert!(v.rows.is_empty());
        let Reply::RevisionRange(v)=c.call(Action::RevisionRange(range(&base,"HEAD",false,1)))else{panic!("page")};assert!(v.more);assert_eq!(v.rows[0].oid,head);
        let mut page=range(&base,"HEAD",false,1);page.offset=v.next_offset;page.pinned_start=v.start_oid;page.pinned_end=v.end_oid;
        let Reply::RevisionRange(v)=c.call(Action::RevisionRange(page.clone()))else{panic!("next page")};assert_ne!(v.rows[0].oid,head);assert_eq!(before,snapshot(dir));
        git(dir,&["commit","--allow-empty","-qm","moved"]);assert!(matches!(c.call(Action::RevisionRange(page)),Reply::Failure(_)));
        git(dir,&["checkout","--detach",&base]);let Reply::SymbolicQuery(v)=c.call(symbol("HEAD",true))else{panic!("detached")};assert_eq!(v.status,"detached");assert_eq!(v.oid,base);
        std::fs::write(dir.join(".git/refs/heads/a"),b"ref: refs/heads/b\n").unwrap();std::fs::write(dir.join(".git/refs/heads/b"),b"ref: refs/heads/a\n").unwrap();
        let Reply::SymbolicQuery(v)=c.call(symbol("refs/heads/a",true))else{panic!("cycle")};assert_eq!(v.status,"cycle");assert!(v.oid.is_empty());
    }
}
#[test]
fn reference_update_review_is_read_only_and_fixture_compare_swap_both_formats(){
    use gitdock_core::pb::RefUpdateQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);let old=oid(dir);
        git(dir,&["branch","review"]);git(dir,&["commit","--allow-empty","-qm","new"]);let new=oid(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|name:&str,expected:&str,target:&str|Action::RefUpdateReview(RefUpdateQuery{tree_id:repo.tree_id.clone(),name:name.into(),expected_old:expected.into(),target_oid:target.into()});
        let before=snapshot(dir);
        let Reply::RefUpdateReview(v)=c.call(req("refs/heads/review",&old,&new))else{panic!("review")};
        assert_eq!(v.status,"review_ready");assert!(v.old_matches&&v.target_commit&&v.occupancy_known&&!v.checked_out&&!v.write_enabled);
        let Reply::RefUpdateReview(v)=c.call(req("refs/heads/main",&new,&old))else{panic!("occupied")};assert_eq!(v.status,"checked_out");assert!(!v.write_enabled);
        assert_eq!(before,snapshot(dir));
        std::fs::create_dir(dir.join(".git/worktrees")).unwrap();
        let Reply::RefUpdateReview(v)=c.call(req("refs/heads/review",&old,&new))else{panic!("unknown occupancy")};assert_eq!(v.status,"occupancy_unknown");assert!(!v.write_enabled);
        std::fs::remove_dir(dir.join(".git/worktrees")).unwrap();
        // The only actual compare-and-swap below is Git fixture creation
        // logic. There is no production protocol execution action.
        git(dir,&["update-ref","--no-deref","refs/heads/review",&new,&old]);
        let Reply::RefUpdateReview(v)=c.call(req("refs/heads/review",&old,&new))else{panic!("stale")};
        assert_eq!(v.status,"stale_old");assert_eq!(v.current_oid,new);assert!(!v.old_matches&&!v.write_enabled);
        let before=snapshot(dir);
        let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
        let status=cmd.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
            .args(["update-ref","--no-deref","refs/heads/review",&old,&old]).output().unwrap().status;
        assert!(!status.success());assert_eq!(before,snapshot(dir));
        git(dir,&["symbolic-ref","refs/heads/alias","refs/heads/review"]);
        let Reply::RefUpdateReview(v)=c.call(req("refs/heads/alias",&new,&old))else{panic!("symbolic review")};assert_eq!(v.status,"not_direct");assert!(!v.write_enabled);
    }
}

#[test]
fn revision_gd115_gd116_old_and_new_exact_selected_receipts_both_formats(){
    use gitdock_core::pb::{RevisionRangeQuery,RevisionResolveQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        git(dir,&["checkout","-qb","side"]);git(dir,&["commit","--allow-empty","-qm","side"]);let side=oid(dir);
        git(dir,&["checkout","-q","main"]);git(dir,&["commit","--allow-empty","-qm","main"]);let parent=oid(dir);
        git(dir,&["merge","--no-ff","side","-m","merge"]);let tip=oid(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let range=|start:&str,merges_only|RevisionRangeQuery{tree_id:repo.tree_id.clone(),start:start.into(),end:tip.clone(),merges_only,limit:100,..Default::default()};
        let resolve=|expression:&str|RevisionResolveQuery{tree_id:repo.tree_id.clone(),expression:expression.into(),expected_type:"commit".into()};
        let old=range(&base,false);let new=range(&parent,true);
        let Reply::RevisionRange(a)=c.call(Action::RevisionRange(old.clone()))else{panic!("original range")};
        assert_eq!(a.selection,Some(old));assert_eq!(a.status,"ok");assert_eq!(a.rows.len(),3);assert_eq!(a.rows[0].oid,tip);
        let Reply::RevisionRange(b)=c.call(Action::RevisionRange(new.clone()))else{panic!("fresh range")};
        assert_eq!(b.selection,Some(new));assert_eq!(b.status,"ok");assert_eq!(b.rows.len(),1);assert_eq!(b.start_oid,parent);assert_eq!(b.end_oid,tip);
        assert_eq!(b.rows[0].oid,tip);assert_eq!(b.rows[0].parents,vec![parent.clone(),side.clone()]);
        let old=resolve("HEAD^1");let new=resolve("HEAD^2");
        let Reply::RevisionResolve(a)=c.call(Action::RevisionResolve(old.clone()))else{panic!("first parent")};
        let Reply::RevisionResolve(b)=c.call(Action::RevisionResolve(new.clone()))else{panic!("second parent")};
        assert_eq!(a.selection,Some(old));assert_eq!(b.selection,Some(new));assert_eq!(a.status,"resolved");assert_eq!(b.status,"resolved");
        assert_eq!(a.base_oid,tip);assert_eq!(b.base_oid,tip);assert_eq!(a.oid,parent);assert_eq!(b.oid,side);assert_ne!(a.oid,b.oid);
        assert_unchanged(&before,dir);c.close_cleanly();
    }
}

#[test]
fn symbolic_gd114_selected_chain_mode_and_unknown_receipts_both_formats(){
    use gitdock_core::pb::SymbolicQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","older"]);let older=oid(dir);
        git(dir,&["branch","previous"]);git(dir,&["commit","--allow-empty","-qm","head"]);let tip=oid(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        git(dir,&["symbolic-ref","refs/heads/review","refs/heads/previous"]);
        git(dir,&["symbolic-ref","refs/heads/dangling-review","refs/heads/not-there"]);
        let before=snapshot(dir);
        let q=|name:&str,recursive|SymbolicQuery{tree_id:repo.tree_id.clone(),name:name.into(),recursive};
        let old=q("HEAD",true);let Reply::SymbolicQuery(a)=c.call(Action::SymbolicQuery(old.clone()))else{panic!("HEAD")};
        assert_eq!(a.selection,Some(old));assert_eq!(a.status,"resolved");assert_eq!(a.oid,tip);assert_eq!(a.steps[0].target,"refs/heads/main");
        let selected=q("refs/heads/review",true);let Reply::SymbolicQuery(b)=c.call(Action::SymbolicQuery(selected.clone()))else{panic!("selected chain")};
        assert_eq!(b.selection,Some(selected));assert_eq!(b.status,"resolved");assert_eq!(b.object_type,"commit");assert_eq!(b.oid,older);
        assert_eq!(b.steps.len(),2);assert_eq!(b.steps[0].name,"refs/heads/review");assert_eq!(b.steps[0].target,"refs/heads/previous");assert_eq!(b.steps[1].target,older);
        let direct=q("refs/heads/review",false);let Reply::SymbolicQuery(c1)=c.call(Action::SymbolicQuery(direct.clone()))else{panic!("single step")};
        assert_eq!(c1.selection,Some(direct));assert_eq!(c1.status,"symbolic");assert!(c1.oid.is_empty()&&c1.object_type.is_empty());assert_eq!(c1.steps.len(),1);
        let missing=q("refs/heads/dangling-review",true);let Reply::SymbolicQuery(c2)=c.call(Action::SymbolicQuery(missing.clone()))else{panic!("dangling")};
        assert_eq!(c2.selection,Some(missing));assert_eq!(c2.status,"dangling");assert!(c2.oid.is_empty()&&c2.object_type.is_empty());assert_eq!(c2.steps.len(),1);assert_eq!(c2.steps[0].target,"refs/heads/not-there");
        let unlisted=q("refs/heads/not-there",true);let Reply::SymbolicQuery(c3)=c.call(Action::SymbolicQuery(unlisted.clone()))else{panic!("missing selected ref")};
        assert_eq!(c3.selection,Some(unlisted));assert_eq!(c3.status,"missing");assert!(c3.oid.is_empty()&&c3.steps.is_empty());
        assert!(matches!(c.call(Action::SymbolicQuery(q("previous",true))),Reply::Failure(_)));
        assert_unchanged(&before,dir);c.close_cleanly();
    }
}
