use super::*;
use gitdock_core::pb::{MailmapQuery,PatchExportQuery,PatchReceiverState as State};

#[test]
fn mailmap_request_gd083_unmatched_native_baseline_exact_original_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();git(p,&["commit","--allow-empty","-qm","base"]);let base=oid(p);
        let fixed=b"Mapped <mapped@example.invalid> Match <old@example.invalid>\n";
        std::fs::write(p.join(".mailmap"),fixed).unwrap();git(p,&["add",".mailmap"]);git(p,&["commit","-qm","map"]);let tip=oid(p);
        let map=String::from_utf8(git(p,&["rev-parse","HEAD:.mailmap"])).unwrap().trim().to_owned();
        let native=tempfile::tempdir().unwrap();git(native.path(),&["init","--bare","-q",&format!("--object-format={fmt}")]);
        std::fs::write(native.path().join("fixed.mailmap"),fixed).unwrap();
        let original="Unmatched   <CaseSensitive@example.invalid>";
        let global=native.path().join("empty-global");std::fs::write(&global,b"").unwrap();
        let output=|map:bool|{
            let mut command=Command::new(executable());for(key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(key);}}
            let mut child=command.current_dir(native.path()).env("GIT_CONFIG_GLOBAL",&global).env("GIT_CONFIG_NOSYSTEM","1").args(if map{vec!["-c","mailmap.file=fixed.mailmap","-c","mailmap.blob=","check-mailmap","--stdin"]}else{vec!["-c","mailmap.blob=","check-mailmap","--stdin"]}).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all(format!("{original}\n").as_bytes()).unwrap();let r=child.wait_with_output().unwrap();assert!(r.status.success());r.stdout
        };
        let baseline=output(false);assert_eq!(baseline,output(true));assert_ne!(baseline,format!("{original}\n").as_bytes());
        // Live / configured maps would alter this exact identity, but the
        // selected immutable source cannot consult either.
        std::fs::write(p.join(".mailmap"),b"Wrong <wrong@example.invalid> <CaseSensitive@example.invalid>\n").unwrap();
        git(p,&["config","mailmap.file",&p.join(".mailmap").to_string_lossy()]);
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=MailmapQuery{tree_id:r.tree_id.clone(),oid:tip,identity:original.into()};
        let Reply::Mailmap(v)=c.call(Action::Mailmap(q.clone()))else{panic!("actual unmatched")};
        assert_eq!(v.query,Some(q.clone()));assert!(!v.mapped);assert_eq!(v.normalized,original);assert_eq!(v.mailmap_blob,map);
        let Reply::Mailmap(v)=c.call(Action::Mailmap(MailmapQuery{oid:base,..q.clone()}))else{panic!("absent source")};assert!(!v.mapped&&v.mailmap_blob.is_empty());assert_eq!(v.normalized,original);
        let Reply::Mailmap(v)=c.call(Action::Mailmap(MailmapQuery{identity:"Match <old@example.invalid>".into(),..q.clone()}))else{panic!("actual matched")};assert!(v.mapped);assert_eq!(v.normalized,"Mapped <mapped@example.invalid>");
        assert!(matches!(c.call(Action::Mailmap(MailmapQuery{tree_id:"other".into(),..q})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}

#[test]
fn mailmap_request_gd088_external_or_unsupported_receiver_unknown_never_network_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();std::fs::write(p.join("f"),b"base\n").unwrap();git(p,&["add","f"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        std::fs::write(p.join("f"),b"next\n").unwrap();git(p,&["commit","-qam","next"]);let tip=oid(p);
        git(p,&["remote","add","origin","https://secret:credential@example.invalid/repo"]);
        git(p,&["update-ref","refs/remotes/origin/main",&tip]);
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=PatchExportQuery{tree_id:r.tree_id.clone(),base_oid:base,tip_oid:tip,request_summary:true,remote_ref:"refs/remotes/origin/main".into(),explicitly_read_local_receiver:true,..Default::default()};
        let Reply::PatchExport(v)=c.call(Action::PatchExport(q))else{panic!("unsupported target must remain unknown")};
        assert_eq!(v.receiver_state,State::PatchReceiverUnknown as i32);assert_eq!(v.receiver_observed_unix_ms,0);assert!(v.receiver_main_oid.is_empty()&&v.local_tracking_matches&&v.files.is_empty());
        assert!(v.summary.contains("UNKNOWN: receiver not verified")&&v.summary.contains("DRAFT ONLY:")&&!v.summary.contains("credential")&&!v.summary.contains("example.invalid"));
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}
