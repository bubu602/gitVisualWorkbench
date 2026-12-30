use super::*;
fn object(dir:&Path,args:&[&str],input:&[u8])->String{
    let mut child=Command::new(executable()).args(args).current_dir(dir)
        .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_CONFIG_NOSYSTEM","1")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out=child.wait_with_output().unwrap();assert!(out.status.success());String::from_utf8(out.stdout).unwrap().trim().into()
}
#[test]
fn fixed_default_commit_note_real_protocol_both_formats(){
    use gitdock_core::pb::CommitNoteQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);let head=oid(dir);
        git(dir,&["notes","--ref=other","add","-m","other only",&head]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|id:&str|Action::CommitNote(CommitNoteQuery{tree_id:repo.tree_id.clone(),oid:id.into()});
        let before=snapshot(dir);
        let Reply::CommitNote(n)=c.call(req(&head))else{panic!("absent")};assert!(n.notes_tip.is_empty()&&n.blob_oid.is_empty());
        assert!(matches!(c.call(req("HEAD")),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        let notesdir=dir.join(".git/refs/notes");
        std::fs::write(notesdir.join("Commits"),format!("{head}\n")).unwrap();
        if notesdir.join("commits").exists(){assert!(matches!(c.call(req(&head)),Reply::Failure(_)));}
        else{let Reply::CommitNote(n)=c.call(req(&head))else{panic!("unrelated case spelling")};assert!(n.notes_tip.is_empty());}
        std::fs::remove_file(notesdir.join("Commits")).unwrap();
        #[cfg(unix)]{
            std::os::unix::fs::symlink("other",notesdir.join("commits")).unwrap();
            assert!(matches!(c.call(req(&head)),Reply::Failure(_)));std::fs::remove_file(notesdir.join("commits")).unwrap();
        }
        let fixture=|text:&[u8],fanout:bool,duplicate:bool|{
            let blob=object(dir,&["hash-object","-w","--stdin"],text);
            let tree=if fanout{
                let subtree=object(dir,&["mktree"],format!("100644 blob {blob}\t{}\n",&head[2..]).as_bytes());
                let mut records=format!("040000 tree {subtree}\t{}\n",&head[..2]);
                if duplicate{records+=&format!("100644 blob {blob}\t{head}\n");}
                object(dir,&["mktree"],records.as_bytes())
            }else{object(dir,&["mktree"],format!("100644 blob {blob}\t{head}\n").as_bytes())};
            let tip=object(dir,&["commit-tree",&tree,"-m","note fixture"],b"");
            git(dir,&["update-ref","refs/notes/commits",&tip]);(tip,blob)
        };
        for fanout in [false,true]{
            let (tip,blob)=fixture("第一行\nnext\n".as_bytes(),fanout,false);
            if fanout{git(dir,&["pack-refs","--all"]);}
            let before=snapshot(dir);let Reply::CommitNote(n)=c.call(req(&head))else{panic!("plain note")};
            assert_eq!((n.notes_tip,n.blob_oid,n.text,n.masked),(tip,blob,"第一行\nnext\n".into(),false));assert_eq!(before,snapshot(dir));
        }
        for sensitive in [b"safe line\ntoken=fixture-value".as_slice(),br#"{"refresh_token": "fixture"}"#]{
            fixture(sensitive,false,false);let Reply::CommitNote(n)=c.call(req(&head))else{panic!("masked")};
            assert!(n.masked&&n.text.is_empty());
        }
        for text in [b"nul\0data".to_vec(),vec![255],vec![b'x';65537]]{
            fixture(&text,false,false);assert!(matches!(c.call(req(&head)),Reply::Failure(_)));
        }
        fixture(b"alias",true,true);assert!(matches!(c.call(req(&head)),Reply::Failure(_)));
        let (tip,_)=fixture(b"plain",false,false);
        git(dir,&["symbolic-ref","refs/notes/commits","refs/notes/missing"]);
        assert!(matches!(c.call(req(&head)),Reply::Failure(_)));
        std::fs::write(dir.join(".git/refs/notes/commits"),format!("{tip}\n")).unwrap();
        git(dir,&["config","include.path","nonexistent-external"]);
        let before=snapshot(dir);assert!(matches!(c.call(req(&head)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
    }
}

#[test]
fn existing_default_note_exact_original_draft_comparison_never_overwrites_both_formats(){
    use gitdock_core::pb::{CommitNoteQuery,ExistingNoteCompareQuery};
    use sha2::{Digest,Sha256};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();let cache=TempDir::new().unwrap();
        std::fs::write(dir.join("file"),b"old\n").unwrap();git(dir,&["add","file"]);git(dir,&["commit","-qm","base"]);let head=oid(dir);
        std::fs::write(dir.join("file"),b"staged\n").unwrap();git(dir,&["add","file"]);std::fs::write(dir.join("file"),b"live\n").unwrap();
        git(dir,&["notes","--ref=commits","add","--no-stripspace","-m","first original\n  keep spaces",&head]);
        git(dir,&["notes","--ref=other","add","-m","other note",&head]);
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let get=||Action::CommitNote(CommitNoteQuery{tree_id:repo.tree_id.clone(),oid:head.clone()});
        let Reply::CommitNote(n)=c.call(get())else{panic!("old note")};
        let original=git(dir,&["notes","--ref=commits","show",&head]);
        let q=ExistingNoteCompareQuery{tree_id:repo.tree_id.clone(),target_oid:head.clone(),expected_notes_tip:n.notes_tip.clone(),expected_blob_oid:n.blob_oid.clone(),draft:b"new draft\n  spaces".to_vec(),explicitly_compare_only:true};
        let before=snapshot(dir);
        let reply=c.call(Action::ExistingNoteCompare(q.clone()));let Reply::ExistingNoteCompare(v)=reply else{panic!("existing compare {reply:?}")};
        assert!(v.native_original_verified&&v.source_unchanged&&v.comparison_available&&!v.identical&&!v.original_masked&&!v.overwrite_allowed);
        assert_eq!((v.target_oid.as_str(),v.notes_tip.as_str(),v.blob_oid.as_str()),(head.as_str(),n.notes_tip.as_str(),n.blob_oid.as_str()));
        assert_eq!(v.original_text.as_bytes(),original);assert_eq!(v.draft_sha256,Sha256::digest(&q.draft).to_vec());assert_eq!(before,snapshot(dir));
        let Reply::ExistingNoteCompare(repeat)=c.call(Action::ExistingNoteCompare(q.clone()))else{panic!("repeat read")};assert_eq!(repeat,v);assert_eq!(before,snapshot(dir));
        let mut same=q.clone();same.draft=original.clone();
        let Reply::ExistingNoteCompare(same)=c.call(Action::ExistingNoteCompare(same))else{panic!("identical draft")};assert!(same.identical&&same.comparison_available&&!same.overwrite_allowed);assert_eq!(before,snapshot(dir));
        for wrong in [
            ExistingNoteCompareQuery{explicitly_compare_only:false,..q.clone()},
            ExistingNoteCompareQuery{expected_blob_oid:head.clone(),..q.clone()},
            ExistingNoteCompareQuery{expected_notes_tip:head.clone(),..q.clone()},
            ExistingNoteCompareQuery{tree_id:"wrong".into(),..q.clone()},
            ExistingNoteCompareQuery{draft:b"token=do-not-disclose".to_vec(),..q.clone()}]{
            assert!(matches!(c.call(Action::ExistingNoteCompare(wrong)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        }
        git(dir,&["pack-refs","--all"]);let packed=snapshot(dir);
        let Reply::ExistingNoteCompare(p)=c.call(Action::ExistingNoteCompare(q.clone()))else{panic!("packed current note")};assert!(p.native_original_verified&&p.source_unchanged&&!p.overwrite_allowed);assert_eq!(p.original_text.as_bytes(),original);assert_eq!(packed,snapshot(dir));
        // External disposable repo writer creates a new note revision after
        // the old expected tip/blob were observed. No retry or overwrite.
        git(dir,&["notes","--ref=commits","add","-f","-m","external winner",&head]);let winner=snapshot(dir);
        for _ in 0..2{assert!(matches!(c.call(Action::ExistingNoteCompare(q.clone())),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert_eq!(winner,snapshot(dir));}
        let Reply::CommitNote(n)=c.call(get())else{panic!("winner note")};
        let q2=ExistingNoteCompareQuery{expected_notes_tip:n.notes_tip,expected_blob_oid:n.blob_oid,..q.clone()};
        let Reply::ExistingNoteCompare(v)=c.call(Action::ExistingNoteCompare(q2.clone()))else{panic!("fresh query")};assert_eq!(v.original_text,"external winner\n");assert_eq!(v.draft_sha256,Sha256::digest(&q.draft).to_vec());assert_eq!(winner,snapshot(dir));
        std::fs::write(dir.join(".git/refs/notes/commits.lock"),b"someone else").unwrap();let locked=snapshot(dir);assert!(matches!(c.call(Action::ExistingNoteCompare(q2)),Reply::Failure(_)));assert_eq!(locked,snapshot(dir));std::fs::remove_file(dir.join(".git/refs/notes/commits.lock")).unwrap();
        git(dir,&["notes","--ref=commits","add","-f","-m","token=fixture-value",&head]);let masked=snapshot(dir);
        let Reply::CommitNote(n)=c.call(get())else{panic!("masked old")};assert!(n.masked);
        let q3=ExistingNoteCompareQuery{expected_notes_tip:n.notes_tip,expected_blob_oid:n.blob_oid,..q};
        let Reply::ExistingNoteCompare(v)=c.call(Action::ExistingNoteCompare(q3))else{panic!("masked comparison")};assert!(v.native_original_verified&&v.source_unchanged&&v.original_masked&&!v.comparison_available&&!v.identical&&!v.overwrite_allowed&&v.original_text.is_empty());assert_eq!(masked,snapshot(dir));
    }
}
