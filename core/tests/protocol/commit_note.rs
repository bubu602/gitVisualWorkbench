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
