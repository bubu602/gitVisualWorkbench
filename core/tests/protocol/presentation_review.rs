use super::*;
fn blob(dir:&Path,bytes:&[u8])->String{
    let mut command=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(k);}}
    let mut child=command.current_dir(dir).args(["hash-object","-w","--stdin"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();let out=child.wait_with_output().unwrap();assert!(out.status.success());String::from_utf8(out.stdout).unwrap().trim().into()
}
#[test]
fn revision_format_order_invalid_record_and_archive_header_real_protocol_both_formats(){
    use gitdock_core::pb::{RevisionFormatQuery,ArchiveOriginQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("f"),b"fixture").unwrap();git(dir,&["add","f"]);git(dir,&["commit","-qm","base preview"]);let base=oid(dir);
        git(dir,&["commit","--allow-empty","-qm","token=hide-fixture"]);let head=oid(dir);
        let tar=git(dir,&["archive","--format=tar","HEAD"]);let archive=blob(dir,&tar);
        let unknown=blob(dir,b"not a tar");
        let no_comment=blob(dir,&git(dir,&["archive","--format=tar","HEAD^{tree}"]));
        let payload=tar.windows(head.len()).position(|w|w==head.as_bytes()).expect("archive commit comment");
        let mut forged=tar.clone();forged[payload..payload+head.len()].copy_from_slice("1".repeat(head.len()).as_bytes());let missing_source=blob(dir,&forged);
        let wrong_oid=String::from_utf8(git(dir,&["rev-parse","HEAD:f"])).unwrap().trim().to_owned();
        forged[payload..payload+head.len()].copy_from_slice(wrong_oid.as_bytes());let wrong_source=blob(dir,&forged);
        let records=blob(dir,format!("{base}\0{head}\0{base}\0").as_bytes());
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|revisions:Vec<String>,input_blob_oid:String,nul_input|Action::RevisionFormat(RevisionFormatQuery{tree_id:repo.tree_id.clone(),revisions,input_blob_oid,nul_input,full_oid:true});
        let before=snapshot(dir);
        let mut native=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){native.env_remove(k);}}
        let help=native.current_dir(dir).args(["format-rev","-h"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap();
        let native_supported=help.stdout.windows(b"git format-rev".len()).chain(help.stderr.windows(b"git format-rev".len())).any(|p|p==b"git format-rev");
        let Reply::RevisionFormat(v)=c.call(req(vec![base.clone(),"HEAD".into(),base.clone()],String::new(),false))else{panic!("format")};
        assert_eq!(v.status=="ok",native_supported);
        if v.status=="ok"{
            assert_eq!(v.rows.iter().map(|r|r.oid.as_str()).collect::<Vec<_>>(),[base.as_str(),head.as_str(),base.as_str()]);
            assert_eq!(v.rows[1].line,2);assert!(!v.rows[1].subject.contains("hide-fixture"));assert!(v.rows[1].subject.contains("敏感"));
            let Reply::RevisionFormat(v)=c.call(req(vec![],records,true))else{panic!("nul")};assert_eq!(v.status,"ok");assert_eq!(v.rows.len(),3);
        }else{assert_eq!(v.status,"native_unavailable_or_failed");assert!(v.rows.is_empty());}
        let Reply::RevisionFormat(v)=c.call(req(vec!["HEAD".into(),"--all".into(),base.clone()],String::new(),false))else{panic!("invalid record")};
        assert_eq!(v.status,"invalid_record");assert_eq!(v.failed_line,2);assert_eq!(v.unprocessed,2);assert!(v.rows.is_empty());
        let archive_req=|oid:&str,live_file|Action::ArchiveOrigin(ArchiveOriginQuery{tree_id:repo.tree_id.clone(),blob_oid:oid.into(),live_file});
        let Reply::ArchiveOrigin(v)=c.call(archive_req(&archive,false))else{panic!("tar")};assert_eq!(v.status,"local_commit");assert!(v.local_commit);assert_eq!(v.commit_oid,head);
        for oid in [&unknown,&no_comment]{let Reply::ArchiveOrigin(v)=c.call(archive_req(oid,false))else{panic!("unknown archive")};assert_eq!(v.status,"unknown");assert!(!v.local_commit&&v.commit_oid.is_empty());}
        for (oid,state) in [(&missing_source,"source_missing"),(&wrong_source,"wrong_type")]{let Reply::ArchiveOrigin(v)=c.call(archive_req(oid,false))else{panic!("forged header")};assert_eq!(v.status,state);assert!(!v.local_commit);}
        assert!(matches!(c.call(archive_req(&archive,true)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
    }
}
#[test]
fn local_identity_url_privacy_and_native_columns_real_protocol_both_formats(){
    use gitdock_core::pb::{IdentityVariableQuery,TextPresentationQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let identity=||Action::IdentityVariable(IdentityVariableQuery{tree_id:repo.tree_id.clone(),role:String::new()});
        let req=|mode:&str,text:&str,width,column_major|Action::TextPresentation(TextPresentationQuery{tree_id:repo.tree_id.clone(),mode:mode.into(),text:text.into(),width,column_major,compact:false,input_blob_oid:String::new()});
        let column_blob=blob(dir,b"first\nsecond\nthird\n");let secret_blob=blob(dir,b"password=hidden-fixture\n");
        let before=snapshot(dir);
        let Reply::IdentityVariable(v)=c.call(identity())else{panic!("identity")};assert_eq!(v.status,"local_pair_verified");assert!(v.native_local_check&&v.email_configured&&!v.effective_available);assert_eq!(v.display_name,"Fixture");
        assert!(!format!("{v:?}").contains("fixture@example.invalid"));
        assert_eq!(v.role,"author");
        let selected_role=|role:&str|Action::IdentityVariable(IdentityVariableQuery{tree_id:repo.tree_id.clone(),role:role.into()});
        let Reply::IdentityVariable(committer)=c.call(selected_role("committer"))else{panic!("actual selected committer")};
        assert_eq!(committer.role,"committer");assert_eq!(committer.status,"local_pair_verified");assert!(committer.native_local_check&&!committer.effective_available&&committer.email_configured);
        assert!(!format!("{committer:?}").contains("fixture@example.invalid"));assert_eq!(before,snapshot(dir));
        assert!(matches!(c.call(selected_role("GIT_EDITOR")),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        let mut native=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){native.env_remove(k);}}
        let help=native.current_dir(dir).args(["url-parse","-h"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap();
        let native_supported=help.stdout.windows(b"git url-parse".len()).chain(help.stderr.windows(b"git url-parse".len())).any(|p|p==b"git url-parse");
        let Reply::TextPresentation(v)=c.call(req("url","https://user:fixture-secret@Git.Example.com:8443/team/repo?token=hidden",0,false))else{panic!("url")};assert_eq!(v.native_confirmed,native_supported);
        assert_eq!(v.host,"git.example.com");assert_eq!(v.port,"8443");assert!(v.credentials_hidden&&!v.local);assert!(!format!("{v:?}").contains("fixture-secret"));assert!(!format!("{v:?}").contains("token=hidden"));
        let Reply::TextPresentation(v)=c.call(req("url","/tmp/local/archive",0,false))else{panic!("local")};assert!(v.local&&v.host.is_empty()&&v.scheme.is_empty());
        let Reply::TextPresentation(v)=c.call(req("url","git.example.com:team/repo",0,false))else{panic!("scp")};assert_eq!(v.host,"git.example.com");assert_eq!(v.scheme,"ssh");
        let text="main\nfeature\nrelease\n";
        let Reply::TextPresentation(row)=c.call(req("column",text,40,false))else{panic!("row")};assert!(row.native_confirmed&&row.output.contains("main")&&row.output.contains("feature")&&row.output.contains("release"));assert_eq!(row.column_source_text,text);assert_eq!(row.column_width,40);assert!(!row.column_major&&!row.column_compact&&row.column_input_blob_oid.is_empty());
        let long="a long value longer than the configured width";
        let Reply::TextPresentation(col)=c.call(req("column",&format!("fixture\n{long}\n"),20,true))else{panic!("column")};assert!(col.output.contains(long));assert_eq!(col.column_source_text,format!("fixture\n{long}\n"));assert_eq!(col.column_width,20);assert!(col.column_major);
        let Reply::TextPresentation(v)=c.call(Action::TextPresentation(TextPresentationQuery{tree_id:repo.tree_id.clone(),mode:"column".into(),width:60,input_blob_oid:column_blob.clone(),..Default::default()}))else{panic!("blob columns")};
        assert!(v.output.contains("first")&&v.output.contains("third"));assert_eq!(v.column_input_blob_oid,column_blob);assert_eq!(v.column_source_text,"first\nsecond\nthird\n");
        let Reply::TextPresentation(v)=c.call(Action::TextPresentation(TextPresentationQuery{tree_id:repo.tree_id.clone(),mode:"column".into(),width:60,input_blob_oid:secret_blob,..Default::default()}))else{panic!("secret blob")};assert_eq!(v.status,"sensitive_hidden");assert!(v.output.is_empty()&&v.column_source_text.is_empty()&&!v.native_confirmed);assert_eq!(v.column_width,60);
        assert_eq!(before,snapshot(dir));git(dir,&["config","--unset-all","user.email"]);
        let Reply::IdentityVariable(v)=c.call(selected_role("committer"))else{panic!("missing identity")};assert_eq!(v.role,"committer");assert_eq!(v.status,"missing");assert!(!v.effective_available&&!v.email_configured&&!v.native_local_check);
    }
}
