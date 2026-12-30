use super::*;
use gitdock_core::pb::{PatchInputMode as Mode,PatchInputQuery,PatchSplitOutputState as State};
use sha2::{Digest,Sha256};

#[test]
fn mail_split_stripspace_gd094_native_empty_preserves_input_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["config","core.commentChar",";"]);
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};
        let selected=tempfile::tempdir().unwrap();let message=selected.path().join("message.txt");
        let before=snapshot(p);
        for (raw,strip,want) in [(b"# retained draft  \n\n# second\n".as_slice(),true,b"".as_slice()),(b"# retained draft  \n\n# second\n",false,b"# retained draft\n\n# second\n"),(b"  \n\n",true,b""),(b"",true,b"")]{
            std::fs::write(&message,raw).unwrap();
            let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
            let global=selected.path().join("empty-global");std::fs::write(&global,b"").unwrap();
            cmd.current_dir(selected.path()).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",&global).arg("stripspace");
            if strip{cmd.arg("--strip-comments");}
            let mut child=cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();child.stdin.take().unwrap().write_all(raw).unwrap();
            let refout=child.wait_with_output().unwrap();assert!(refout.status.success());assert_eq!(refout.stdout,want);
            let q=PatchInputQuery{tree_id:r.tree_id.clone(),mode:Mode::PatchStripspace as i32,input:std::fs::read(&message).unwrap(),strip_comments:strip,..Default::default()};
            let Reply::PatchInput(v)=c.call(Action::PatchInput(q))else{panic!("actual stripspace")};
            assert_eq!(v.status,if want.is_empty(){"empty_normalized"}else{"ready"});assert_eq!(v.preview_text.as_bytes(),want);assert_eq!(v.input_digest,format!("{:x}",Sha256::digest(raw)));
            assert!(!v.applicable&&v.files.is_empty()&&v.rows.is_empty()&&v.split_publication.is_none());assert_eq!(std::fs::read(&message).unwrap(),raw);assert_unchanged(&before,p);
        }
        c.close_cleanly();assert_unchanged(&before,p);
    }
}

// Linux uses the existing protected destination capability. A normal
// source is never a destination, including an unrelated synthetic .git
// ancestor. Actual native split bytes, not handbuilt response payloads,
// are independently compared before and after publication.
#[cfg(target_os="linux")]
#[test]
fn mail_split_stripspace_gd092_actual_native_split_collision_protected_publish_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        std::fs::write(p.join("f"),b"base\n").unwrap();git(p,&["add","f"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        std::fs::write(p.join("f"),b"first\n").unwrap();git(p,&["commit","-qam","first mail"]);
        std::fs::write(p.join("g"),b"second\n").unwrap();git(p,&["add","g"]);git(p,&["commit","-qm","second mail"]);let tip=oid(p);
        let mailbox=git(p,&["format-patch","--stdout","--no-signature","--no-thread",&format!("{base}..{tip}")]);
        let native=tempfile::tempdir().unwrap();let mut child=Command::new(executable()).current_dir(native.path()).args(["mailsplit","--mboxrd","-o."]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(&mailbox).unwrap();let out=child.wait_with_output().unwrap();assert!(out.status.success());assert_eq!(out.stdout,b"2\n");
        let expected=(1..=2).map(|i|std::fs::read(native.path().join(format!("{i:04}"))).unwrap()).collect::<Vec<_>>();
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=PatchInputQuery{tree_id:r.tree_id.clone(),mode:Mode::PatchMailSplit as i32,input:mailbox,..Default::default()};
        let Reply::PatchInput(v)=c.call(Action::PatchInput(q.clone()))else{panic!("actual split")};assert_eq!(v.status,"split");assert_eq!(v.files.len(),2);
        for (i,f) in v.files.iter().enumerate(){assert_eq!(f.name,format!("{:04}.eml",i+1));assert_eq!(f.data,expected[i]);}
        let q=PatchInputQuery{explicitly_publish_split:true,expected_split_sha256:expected.iter().map(|b|format!("{:x}",Sha256::digest(b))).collect(),..q};
        let output=tempfile::tempdir().unwrap();let collision=output.path().join("0002.eml");std::fs::write(&collision,b"old protected numbered file").unwrap();
        let with_dir=|dir:&Path|PatchInputQuery{destination_directory:dir.canonicalize().unwrap().to_str().unwrap().into(),..q.clone()};
        let Reply::PatchInput(v)=c.call(Action::PatchInput(with_dir(output.path())))else{panic!("actual collision receipt")};let publication=v.split_publication.unwrap();
        assert_eq!(v.status,"split_publication");assert!(publication.source_rechecked);assert_eq!(publication.members[0].state,State::PatchSplitNotWritten as i32);assert_eq!(publication.members[1].state,State::PatchSplitBlocked as i32);assert!(!output.path().join("0001.eml").exists());assert_eq!(std::fs::read(&collision).unwrap(),b"old protected numbered file");
        // An unrelated checkout marker, not merely the opened source's path.
        let foreign=tempfile::tempdir().unwrap();std::fs::create_dir(foreign.path().join(".git")).unwrap();let nested=foreign.path().join("nested");std::fs::create_dir(&nested).unwrap();
        let Reply::PatchInput(v)=c.call(Action::PatchInput(with_dir(&nested)))else{panic!("protected ancestor receipt")};
        assert!(v.split_publication.unwrap().members.iter().all(|m|m.state==State::PatchSplitBlocked as i32));assert_eq!(std::fs::read_dir(&nested).unwrap().count(),0);
        let fresh=tempfile::tempdir().unwrap();let mut wrong=with_dir(fresh.path());wrong.expected_split_sha256[1]="1".repeat(64);
        assert!(matches!(c.call(Action::PatchInput(wrong)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_eq!(std::fs::read_dir(fresh.path()).unwrap().count(),0);
        let Reply::PatchInput(v)=c.call(Action::PatchInput(with_dir(fresh.path())))else{panic!("actual new-only split")};let p1=v.split_publication.unwrap();assert!(p1.source_rechecked);
        for (i,m) in p1.members.iter().enumerate(){assert_eq!(m.state,State::PatchSplitPublishedVerified as i32);assert_eq!(m.bytes,expected[i].len() as u64);assert_eq!(m.sha256,format!("{:x}",Sha256::digest(&expected[i])));assert_eq!(std::fs::read(fresh.path().join(&m.file_name)).unwrap(),expected[i]);}
        let Reply::PatchInput(v)=c.call(Action::PatchInput(with_dir(fresh.path())))else{panic!("no replace replay")};assert!(v.split_publication.unwrap().members.iter().all(|m|m.state==State::PatchSplitBlocked as i32));assert_eq!(std::fs::read_dir(fresh.path()).unwrap().count(),2);
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}
