use super::*;
use gitdock_core::pb::{PatchInputQuery,PatchInputMode,PatchApplyObservation as Obs};
use sha2::{Digest,Sha256};

fn actual_check(dir:&Path,patch:&[u8])->std::process::Output{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let mut child=cmd.current_dir(dir).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1")
        .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).args(["apply","--check","--cached","--whitespace=nowarn","-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(patch).unwrap();child.wait_with_output().unwrap()
}

#[test]
fn patch_apply_gd085_actual_failed_hunk_location_and_unknown_rows_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        let mut lines=(1..=20).map(|n|format!("line {n}")).collect::<Vec<_>>();lines[11]="secret=fixture-private".into();
        let body=|ls:&[String]|format!("{}\n",ls.join("\n"));
        std::fs::write(p.join("f.txt"),b"head\nkeep\n").unwrap();
        std::fs::write(p.join("spaced file.txt"),body(&lines)).unwrap();std::fs::write(p.join("bracket [fixture].txt"),b"start\n").unwrap();
        git(p,&["add","."]);git(p,&["commit","-qm","base"]);let base=oid(p);
        git(p,&["switch","-qc","intended"]);
        std::fs::write(p.join("f.txt"),b"changed\nkeep\n").unwrap();let mut edited=lines.clone();edited[11]="expected patch".into();
        std::fs::write(p.join("spaced file.txt"),body(&edited)).unwrap();std::fs::write(p.join("bracket [fixture].txt"),b"intended\n").unwrap();
        git(p,&["commit","-qam","intended"]);let tip=oid(p);
        let patch=git(p,&["--literal-pathspecs","diff-tree","-r","-p","--no-commit-id","--full-index",&base,&tip,"--","f.txt","spaced file.txt"]);
        let ambiguous=git(p,&["--literal-pathspecs","diff-tree","-r","-p","--no-commit-id","--full-index",&base,&tip,"--","spaced file.txt","bracket [fixture].txt"]);
        assert!(patch.windows(b"secret=fixture-private".len()).any(|v|v==b"secret=fixture-private"));
        git(p,&["switch","main"]);let mut target=lines.clone();target[11]="target differs".into();
        std::fs::write(p.join("spaced file.txt"),body(&target)).unwrap();std::fs::write(p.join("bracket [fixture].txt"),b"target differs\n").unwrap();
        git(p,&["commit","-qam","target"]);let mismatch=oid(p);
        let native=actual_check(p,&patch);assert_eq!(native.status.code(),Some(1));
        assert_eq!(String::from_utf8(native.stderr).unwrap().replace("\r\n","\n"),"error: patch failed: spaced file.txt:9\nerror: spaced file.txt: patch does not apply\n");
        let native=actual_check(p,&ambiguous);assert_eq!(native.status.code(),Some(1));
        git(p,&["rm","--","spaced file.txt"]);git(p,&["commit","-qm","missing target"]);let missing=oid(p);
        let native=actual_check(p,&patch);assert_eq!(native.status.code(),Some(1));
        assert!(String::from_utf8_lossy(&native.stderr).contains("spaced file.txt: does not exist in index"));
        // Live source index and worktree differ from every selected commit;
        // product uses immutable selected commit, not either live layer.
        std::fs::write(p.join("f.txt"),b"local staged\n").unwrap();git(p,&["add","f.txt"]);std::fs::write(p.join("f.txt"),b"local unstaged\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let query=|oid:&str,bytes:&[u8]|PatchInputQuery{tree_id:r.tree_id.clone(),mode:PatchInputMode::PatchApplyCheck as i32,oid:oid.into(),input:bytes.to_vec(),..Default::default()};
        let Reply::PatchInput(v)=c.call(Action::PatchInput(query(&mismatch,&patch)))else{panic!("actual failed hunk")};
        let ev=v.apply_check.as_ref().expect("actual private check evidence");assert_eq!(ev.native_exit_code,1);assert!(ev.private_index_unchanged);
        assert_eq!(v.status,"rejected");assert!(!v.applicable);assert_eq!(v.oid,mismatch);assert_eq!(v.input_digest,format!("{:x}",Sha256::digest(&patch)));assert_eq!(v.rows.len(),2);
        let failed=v.rows.iter().find(|f|f.path_key==b"spaced file.txt").unwrap();assert_eq!(failed.observation,Obs::PatchApplyContextFailed as i32);assert_eq!(failed.failed_old_lines,[9]);assert!(!failed.checked);
        let other=v.rows.iter().find(|f|f.path_key==b"f.txt").unwrap();assert_eq!(other.observation,Obs::PatchApplyUnlocated as i32);assert!(other.failed_old_lines.is_empty()&&!other.checked);
        assert!(!v.encode_to_vec().windows(b"secret=fixture-private".len()).any(|v|v==b"secret=fixture-private"));
        let Reply::PatchInput(v)=c.call(Action::PatchInput(query(&base,&patch)))else{panic!("actual selected base check")};assert!(v.applicable);assert_eq!(v.status,"applicable");
        assert!(v.rows.iter().all(|f|f.checked&&f.observation==Obs::PatchApplyPassed as i32&&f.failed_old_lines.is_empty()));assert_eq!(v.apply_check.unwrap().native_exit_code,0);
        let Reply::PatchInput(v)=c.call(Action::PatchInput(query(&missing,&patch)))else{panic!("actual missing file")};
        let f=v.rows.iter().find(|f|f.path_key==b"spaced file.txt").unwrap();assert_eq!(f.observation,Obs::PatchApplyTargetMissing as i32);assert!(f.failed_old_lines.is_empty());assert!(!v.applicable);
        let Reply::PatchInput(v)=c.call(Action::PatchInput(query(&mismatch,&ambiguous)))else{panic!("actual unsupported diagnostic path")};
        assert!(!v.applicable&&v.rows.iter().all(|f|f.observation==Obs::PatchApplyUnlocated as i32&&f.failed_old_lines.is_empty()&&!f.checked));
        assert!(matches!(c.call(Action::PatchInput(PatchInputQuery{tree_id:"other".into(),..query(&mismatch,&patch)})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let unsafe_input=b"diff --git a/../outside b/../outside\n--- a/../outside\n+++ b/../outside\n@@ -1 +1 @@\n-old\n+new\n";
        assert!(matches!(c.call(Action::PatchInput(query(&base,unsafe_input))),Reply::Failure(_)));
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}
