use super::*;
use gitdock_core::pb::{PatchIdentityQuery,PatchEquivalenceQuery,PatchInputMode as Mode,PatchInputQuery};
use sha2::{Digest,Sha256};

fn native_stdin(dir:&Path,args:&[&str],bytes:&[u8])->std::process::Output{
    let mut command=Command::new(executable());
    for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(key);}}
    let mut child=command.current_dir(dir).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();child.wait_with_output().unwrap()
}

#[test]
fn patch_trailer_gd087_no_diff_cannot_be_patch_id_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        std::fs::write(p.join("f"),b"base\n").unwrap();git(p,&["add","f"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        std::fs::write(p.join("f"),b"changed\n").unwrap();git(p,&["commit","-qam","edit"]);let tip=oid(p);
        git(p,&["commit","--allow-empty","-qm","empty"]);let empty=oid(p);
        let valid=git(p,&["diff-tree","-p","--no-commit-id","--binary","--full-index",&base,&tip,"--"]);
        let structural=b"diff --git a/f b/f\nold mode 100644\nnew mode 100755\n";
        let false_header=b"diff --git a/f b/f\nindex 123..456 100644\n";
        // This is the actual danger: installed Git patch-id alone emits a
        // structurally valid-looking ID even though there is no actual diff.
        let false_id=native_stdin(p,&["patch-id","--stable"],false_header);
        assert!(false_id.status.success()&&!false_id.stdout.is_empty());
        let false_stats=native_stdin(p,&["apply","--numstat","-z","--allow-empty","-"],false_header);
        assert!(false_stats.status.success()&&false_stats.stdout==b"0\t0\tf\0");
        let false_summary=native_stdin(p,&["apply","--summary","--allow-empty","-"],false_header);
        assert!(false_summary.status.success()&&false_summary.stdout.is_empty());
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("actual open")};let before=snapshot(p);
        for bytes in [b"".as_slice(),b"prose: no patch\n",b"diff --git a/f b/f\n",false_header,b"diff --git a/f b/f\n--- a/f\n+++ b/f\n",b"diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n"]{
            let q=PatchInputQuery{tree_id:r.tree_id.clone(),mode:Mode::PatchIdInput as i32,input:bytes.to_vec(),..Default::default()};
            let reply=c.call(Action::PatchInput(q));let Reply::PatchInput(v)=reply else{panic!("noncomputable typed result: {reply:?}")};
            assert_eq!(v.status,"not_computable");assert_eq!(v.input_digest,format!("{:x}",Sha256::digest(bytes)));
            assert!(v.preview_text.is_empty()&&!v.applicable&&v.rows.is_empty()&&v.files.is_empty()&&v.ephemeral_tree_oid.is_empty());assert_unchanged(&before,p);
        }
        for bytes in [valid.as_slice(),structural]{
            let actual=native_stdin(p,&["patch-id","--stable"],bytes);assert!(actual.status.success()&&!actual.stdout.is_empty());
            let Reply::PatchInput(v)=c.call(Action::PatchInput(PatchInputQuery{tree_id:r.tree_id.clone(),mode:Mode::PatchIdInput as i32,input:bytes.to_vec(),..Default::default()}))else{panic!("actual valid patch")};
            assert_eq!(v.status,"ready");assert_eq!(v.preview_text.as_bytes(),actual.stdout);assert!(!v.applicable);
        }
        let q=PatchIdentityQuery{tree_id:r.tree_id.clone(),oid:empty.clone()};
        assert!(matches!(c.call(Action::PatchIdentity(q)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        for (a,b) in [(&empty,&empty),(&tip,&empty),(&empty,&tip)]{
            assert!(matches!(c.call(Action::PatchEquivalence(PatchEquivalenceQuery{tree_id:r.tree_id.clone(),left_oid:a.clone(),right_oid:b.clone()})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        }
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}

#[test]
fn patch_trailer_gd093_native_body_colons_empty_and_duplicate_fields_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();git(p,&["commit","--allow-empty","-qm","base"]);
        let inputs=TempDir::new().unwrap();let selected=inputs.path().join("message.txt");
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        for (bytes,expected) in [(b"".as_slice(),b"".as_slice()),(b"Subject: only prose\n",b""),(b"Subject\n\nExplanation: ordinary prose\ncontinues here.\n",b""),(b"Subject\n\nThere is a colon: ordinary prose\n",b""),(b"Subject: prose\n\nThis body: contains a colon.\n\nFixes: one\nFixes: two\n continuation\n",b"Fixes: one\nFixes: two continuation\n") ]{
            std::fs::write(&selected,bytes).unwrap();
            let actual=native_stdin(p,&["interpret-trailers","--parse"],bytes);
            assert!(actual.status.success());assert_eq!(actual.stdout,expected);
            let Reply::PatchInput(v)=c.call(Action::PatchInput(PatchInputQuery{tree_id:r.tree_id.clone(),mode:Mode::PatchTrailers as i32,input:std::fs::read(&selected).unwrap(),..Default::default()}))else{panic!("actual parsed result")};
            assert_eq!(v.status,if expected.is_empty(){"no_trailers"}else{"ready"});assert_eq!(v.preview_text.as_bytes(),expected);
            assert_eq!(v.input_digest,format!("{:x}",Sha256::digest(bytes)));assert!(v.rows.is_empty()&&v.files.is_empty()&&!v.applicable);
            assert_eq!(std::fs::read(&selected).unwrap(),bytes);assert_unchanged(&before,p);
        }
        c.close_cleanly();assert_unchanged(&before,p);
    }
}

#[test]
fn patch_gd087_selected_file_pair_native_stable_equivalence_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();std::fs::write(p.join("focus.txt"),b"base\n").unwrap();git(p,&["add","--","focus.txt"]);git(p,&["commit","-qm","base"]);
        let base=oid(p);std::fs::write(p.join("focus.txt"),b"native selected equivalent patch\n").unwrap();git(p,&["add","--","focus.txt"]);git(p,&["commit","-qm","first source"]);
        let left=oid(p);let tree=String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let right=String::from_utf8(git(p,&["commit-tree",&tree,"-p",&base,"-m","second distinct source"])).unwrap().trim().to_owned();assert_ne!(left,right);
        git(p,&["update-ref","refs/heads/selected-patch-right",&right]);
        let a=git(p,&["format-patch","--stdout","--no-signature","--no-color","-1",&left]);let b=git(p,&["format-patch","--stdout","--no-signature","--no-color","-1",&right]);assert_ne!(a,b);
        let selected=TempDir::new().unwrap();let files=[selected.path().join("left.patch"),selected.path().join("right.patch")];std::fs::write(&files[0],&a).unwrap();std::fs::write(&files[1],&b).unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);let mut stable=Vec::new();
        for (file,expected,source) in [(files[0].as_path(),a.as_slice(),left.as_str()),(files[1].as_path(),b.as_slice(),right.as_str())]{
            let actual=std::fs::read(file).unwrap();assert_eq!(actual,expected);let native=native_stdin(p,&["patch-id","--stable"],&actual);assert!(native.status.success());
            let line=String::from_utf8(native.stdout.clone()).unwrap();let fields=line.trim_end().split(' ').collect::<Vec<_>>();assert_eq!(fields.len(),2);assert_eq!(fields[1],source);stable.push(fields[0].to_owned());
            let Reply::PatchInput(v)=c.call(Action::PatchInput(PatchInputQuery{tree_id:repo.tree_id.clone(),mode:Mode::PatchIdInput as i32,input:actual,..Default::default()}))else{panic!("selected native patch input")};
            assert_eq!(v.status,"ready");assert_eq!(v.preview_text.as_bytes(),native.stdout);assert_eq!(v.input_digest,format!("{:x}",Sha256::digest(expected)));assert!(!v.applicable&&v.rows.is_empty()&&v.files.is_empty()&&v.ephemeral_tree_oid.is_empty());
            assert_eq!(std::fs::read(file).unwrap(),expected);assert_unchanged(&before,p);
        }
        assert_eq!(stable[0],stable[1]);c.close_cleanly();assert_unchanged(&before,p);
    }
}
