use super::*;
use gitdock_core::pb::{FilePreviewQuery,ObjectMetadataQuery,PreviewObjectScope};

fn fixed(p:&Path,expr:&str)->String{String::from_utf8(git(p,&["rev-parse",expr])).unwrap().trim().into()}
#[test]
fn preview_metadata_scope_gd025_actual_sides_and_replaced_selection_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        let a_old=b"old\0binary";let a_new=b"new\0binary and bytes";
        let b_old=vec![b'x';4*1024*1024+1];let mut b_new=b_old.clone();b_new[0]=b'y';
        std::fs::write(p.join("a.bin"),a_old).unwrap();std::fs::write(p.join("b.txt"),&b_old).unwrap();git(p,&["add","."]);git(p,&["commit","-qm","old"]);let base=oid(p);
        std::fs::write(p.join("a.bin"),a_new).unwrap();std::fs::write(p.join("b.txt"),&b_new).unwrap();git(p,&["add","."]);git(p,&["commit","-qm","new"]);let target=oid(p);
        let ao=fixed(p,&format!("{base}:a.bin"));let an=fixed(p,&format!("{target}:a.bin"));let bo=fixed(p,&format!("{base}:b.txt"));let bn=fixed(p,&format!("{target}:b.txt"));
        // Raw working bytes differ from both immutable objects.
        std::fs::write(p.join("a.bin"),b"dirty live bytes").unwrap();std::fs::write(p.join("b.txt"),b"unrelated live").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let preview=|path:&[u8]|FilePreviewQuery{tree_id:r.tree_id.clone(),oid:target.clone(),base_oid:base.clone(),path_key:path.to_vec(),limit:200,..Default::default()};
        let metadata=|page:&gitdock_core::pb::FilePreview,newer:bool,oid:&str|ObjectMetadataQuery{tree_id:r.tree_id.clone(),oid:oid.into(),preview:Some(PreviewObjectScope{snapshot_id:page.snapshot_id.clone(),target_oid:page.oid.clone(),base_oid:page.base_oid.clone(),path_key:page.change.as_ref().unwrap().path_key.clone(),newer})};
        let Reply::FilePreview(a)=c.call(Action::FilePreview(preview(b"a.bin")))else{panic!("actual binary")};assert!(a.metadata_only&&a.lines.is_empty()&&a.total_edits==0);
        let a0=metadata(&a,false,&ao);let a1=metadata(&a,true,&an);
        for (q,expected) in [(a0.clone(),a_old.len()),(a1.clone(),a_new.len())]{
            let Reply::ObjectMetadata(v)=c.call(Action::ObjectMetadata(q.clone()))else{panic!("exact selected side")};assert_eq!(v.preview,q.preview);assert_eq!(v.oid,q.oid);assert_eq!(v.object_type,"blob");assert_eq!(v.size,expected as u64);
        }
        let wrong=|f:fn(&mut PreviewObjectScope)|{let mut n=a0.clone();f(n.preview.as_mut().unwrap());n};
        for q in [wrong(|s|s.newer=true),wrong(|s|s.path_key=b"b.txt".to_vec()),wrong(|s|s.base_oid=s.target_oid.clone()),wrong(|s|s.snapshot_id="0".repeat(64)),ObjectMetadataQuery{oid:bo.clone(),..a0.clone()}]{
            assert!(matches!(c.call(Action::ObjectMetadata(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        }
        assert!(matches!(c.call(Action::FilePreview(FilePreviewQuery{snapshot_id:a.snapshot_id.clone(),..preview(b"a.bin")})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::FilePreview(b)=c.call(Action::FilePreview(preview(b"b.txt")))else{panic!("actual oversized")};assert!(b.metadata_only&&b.lines.is_empty()&&b.total_edits==0);assert_ne!(a.snapshot_id,b.snapshot_id);
        assert!(matches!(c.call(Action::ObjectMetadata(a0)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let b1=metadata(&b,true,&bn);let b0=metadata(&b,false,&bo);
        for q in [b0.clone(),b1.clone()]{let Reply::ObjectMetadata(v)=c.call(Action::ObjectMetadata(q.clone()))else{panic!("actual oversized selected side")};assert_eq!(v.preview,q.preview);assert_eq!(v.size,b_old.len() as u64);}
        // Generic unscoped immutable-object access remains separate and retires
        // the selected comparison receipt, as other unrelated queries do.
        let Reply::ObjectMetadata(generic)=c.call(Action::ObjectMetadata(ObjectMetadataQuery{tree_id:r.tree_id.clone(),oid:ao,..Default::default()}))else{panic!("legacy generic metadata")};assert!(generic.preview.is_none());assert_eq!(generic.size,a_old.len()as u64);
        assert!(matches!(c.call(Action::ObjectMetadata(b1)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::FilePreview(fresh)=c.call(Action::FilePreview(preview(b"b.txt")))else{panic!("fresh")};assert_ne!(fresh.snapshot_id,b.snapshot_id);
        assert!(matches!(c.call(Action::ObjectMetadata(b0)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::ObjectMetadata(v)=c.call(Action::ObjectMetadata(metadata(&fresh,false,&bo)))else{panic!("fresh selected token")};assert_eq!(v.size,b_old.len()as u64);assert_unchanged(&before,p);
    }
}
