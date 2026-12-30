use super::*;
use gitdock_core::pb::{MigrationBridgeKind,MigrationBridgeQuery,MigrationPortState,MigrationSourceKind,MigrationWebQuery,
    PatchExportQuery,PatchInputMode,PatchInputQuery,StorageStreamInput,StorageStreamQuery};
use sha2::{Digest,Sha256};

// One real ordinary source and exact scope across the available read-only/private
// FLOW-14 surfaces. Saving and the recipient draft are distinct actual desktop
// fixture actions, not claimed as core file output or a network/mail operation.
#[test]
fn flow14_fixed_patch_mail_private_stream_and_occupied_preview_both_formats(){
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let p=d.path();
        std::fs::write(p.join("focus.txt"),b"base\n").unwrap();git(p,&["add","focus.txt"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        std::fs::write(p.join("focus.txt"),b"changed\n").unwrap();git(p,&["commit","-qam","first patch"]);
        std::fs::write(p.join("new.txt"),b"second\n").unwrap();git(p,&["add","new.txt"]);git(p,&["commit","-qm","second patch"]);let tip=oid(p);
        let tree=String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("ordinary open")};
        let before=snapshot(p);
        let export=PatchExportQuery{tree_id:repo.tree_id.clone(),base_oid:base.clone(),tip_oid:tip.clone(),cover_letter:true,..Default::default()};
        let Reply::PatchExport(v)=c.call(Action::PatchExport(export.clone()))else{panic!("fixed patch export")};
        assert_eq!(v.query.as_ref().unwrap().base_oid,base);assert_eq!(v.query.as_ref().unwrap().tip_oid,tip);
        assert_eq!(v.files.len(),3);assert!(v.files[0].cover);assert_eq!(v.files[1].name,"0001.patch");assert_eq!(v.files[2].name,"0002.patch");
        assert!(v.files[1].data.windows(b"diff --git a/focus.txt b/focus.txt".len()).any(|s|s==b"diff --git a/focus.txt b/focus.txt"));
        let mbox=v.files.iter().flat_map(|f|f.data.iter().copied()).collect::<Vec<_>>();
        assert_unchanged(&before,p);
        let patch_input=|mode:PatchInputMode,oid:&str,input:Vec<u8>|Action::PatchInput(PatchInputQuery{tree_id:repo.tree_id.clone(),mode:mode as i32,oid:oid.into(),input,strip_comments:false,..Default::default()});
        let Reply::PatchInput(split)=c.call(patch_input(PatchInputMode::PatchMailSplit,"",mbox.clone()))else{panic!("actual split")};
        assert_eq!(split.files.len(),3);assert_eq!(split.input_digest,format!("{:x}",Sha256::digest(&mbox)));
        let Reply::PatchInput(parsed)=c.call(patch_input(PatchInputMode::PatchMailParse,"",v.files[1].data.clone()))else{panic!("actual parse")};
        assert_eq!(parsed.files.len(),2);assert_unchanged(&before,p);
        let Reply::PatchInput(mail)=c.call(patch_input(PatchInputMode::PatchMailImportCheck,&base,mbox))else{panic!("private mail import check")};
        assert_eq!(mail.status,"private_preview_complete");assert_eq!(mail.ephemeral_tree_oid,tree);assert_unchanged(&before,p);
        // Actual native export bytes passed directly into the restricted private
        // import preflight. Neither operation creates a stream file in source.
        let Reply::StorageStream(stream)=c.call(Action::StorageStream(StorageStreamQuery{tree_id:repo.tree_id.clone(),commit_oid:tip.clone(),anonymize:false}))else{panic!("private stream")};
        assert!(stream.commits>=3&&stream.private_tip==tip);assert_eq!(stream.sha256,format!("{:x}",Sha256::digest(&stream.stream)));
        let Reply::StorageStreamImport(import)=c.call(Action::StorageStreamImport(StorageStreamInput{tree_id:repo.tree_id.clone(),stream:stream.stream.clone()}))else{panic!("stream import")};
        assert!(import.verified&&import.private_tip==tip&&import.sha256==stream.sha256);assert_unchanged(&before,p);
        let mut prohibited=b"feature done\nfeature export-marks=forbidden-flow14\n".to_vec();prohibited.extend_from_slice(&stream.stream[13..]);
        assert!(matches!(c.call(Action::StorageStreamImport(StorageStreamInput{tree_id:repo.tree_id.clone(),stream:prohibited})),Reply::Failure(_)));
        assert!(!p.join("forbidden-flow14").exists());assert_unchanged(&before,p);
        // Read-only Subversion command availability is compared with the
        // actual installed Git command inventory, without contacting any server.
        let commands=String::from_utf8(git(p,&["--list-cmds=builtins,main,others"])).unwrap();
        let Reply::MigrationBridge(bridge)=c.call(Action::MigrationBridge(MigrationBridgeQuery{tree_id:repo.tree_id.clone(),kind:MigrationBridgeKind::Svn as i32,source:MigrationSourceKind::Network as i32,mode:1,authors:vec![]}))else{panic!("migration capability")};
        assert_eq!(bridge.command_present,commands.split_ascii_whitespace().any(|s|s=="svn"));assert_eq!(bridge.dependency,"svn");assert_unchanged(&before,p);
        // Existing real local listener belongs to the independent fixture actor.
        // Preflight must never stop it or start a new service after release.
        let listener=std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,0)).unwrap();let port=listener.local_addr().unwrap().port();
        let web=||Action::MigrationWeb(MigrationWebQuery{tree_id:repo.tree_id.clone(),port:u32::from(port)});
        let Reply::MigrationWeb(occupied)=c.call(web())else{panic!("occupied web preflight")};assert_eq!(occupied.port_state,MigrationPortState::Occupied as i32);
        assert!(std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port)).is_err());drop(listener);
        let Reply::MigrationWeb(available)=c.call(web())else{panic!("available web preflight")};assert_eq!(available.port_state,MigrationPortState::Available as i32);
        let independent=std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port)).unwrap();drop(independent);
        assert_unchanged(&before,p);c.close_cleanly();
    }
}
