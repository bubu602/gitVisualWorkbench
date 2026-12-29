//! Largest logical regular-file blobs from an immutable commit. This is not
//! disk usage, history storage, nor LFS payload size. No content reads.
use super::*;
use super::content_search::valid_path;
use crate::pb::{LargeFiles,LargeFilesQuery,LargeFileEntry};
use std::collections::BTreeMap;

const ENTRY_CAP:usize=10_000;
const TOP:usize=100;
fn parse_inventory(raw:&[u8],len:usize)->Result<(u32,u32,u64,Vec<LargeFileEntry>,BTreeMap<String,u64>)>{
    if raw.is_empty(){return Ok((0,0,0,vec![],BTreeMap::new()));}
    let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut seen=HashSet::new();let mut rows=vec![];let mut sum=0u64;let mut other=0u32;let mut blobs=BTreeMap::new();
    for row in body.split(|b|*b==0){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let key=&row[tab+1..];
        if !valid_path(key)||!seen.insert(key){return Err(failed());}
        if seen.len()>ENTRY_CAP{return Err(limited());}
        let hdr=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?;
        let f=hdr.split_ascii_whitespace().collect::<Vec<_>>();
        if f.len()!=4||!is_oid(f[2],len)||f[2].bytes().all(|b|b==b'0'){return Err(failed());}
        let size=||->Result<u64>{
            if f[3].is_empty()||!f[3].bytes().all(|b|b.is_ascii_digit()){return Err(failed());}
            f[3].parse().map_err(|_|failed())
        };
        let mode=match (f[0],f[1]){
            ("100644","blob")=>0o100644,("100755","blob")=>0o100755,
            ("120000","blob")=>0o120000,
            ("160000","commit") if f[3]=="-"=>{other+=1;continue;}
            _=>return Err(unsupported()),
        };
        let size=size()?;
        if let Some(old)=blobs.insert(f[2].to_owned(),size){if old!=size{return Err(failed());}}
        if mode==0o120000{other+=1;continue;}
        sum=sum.checked_add(size).ok_or_else(limited)?;
        rows.push(LargeFileEntry{path_key:key.to_vec(),display_path:path_display(key),oid:f[2].into(),size,mode});
    }
    let count=rows.len() as u32;
    rows.sort_unstable_by(|a,b|b.size.cmp(&a.size).then_with(||a.path_key.cmp(&b.path_key)));
    rows.truncate(TOP);
    Ok((count,other,sum,rows,blobs))
}
// ls-tree labels an entry by its recorded mode, not necessarily the actual
// object type in a corrupt crafted tree. Validate every unique blob and its
// reported size in one bounded private batch without retrieving any payload.
fn verify_blob_metadata(raw:&[u8],blobs:&BTreeMap<String,u64>)->Result<()>{
    if blobs.is_empty(){return if raw.is_empty(){Ok(())}else{Err(failed())};}
    let body=raw.strip_suffix(b"\n").ok_or_else(failed)?;
    let lines=body.split(|b|*b==b'\n').collect::<Vec<_>>();
    if lines.len()!=blobs.len(){return Err(failed());}
    for ((oid,size),row) in blobs.iter().zip(lines){
        let line=std::str::from_utf8(row).map_err(|_|failed())?;
        let f=line.split_ascii_whitespace().collect::<Vec<_>>();
        if f.len()!=3||f[0]!=oid||f[1]!="blob"||!f[2].bytes().all(|b|b.is_ascii_digit())||f[2].parse::<u64>().ok()!=Some(*size){return Err(failed());}
    }
    Ok(())
}
impl Git{
    pub async fn large_files(&self,ctx:&Context,q:&LargeFilesQuery,cancel:Cancel)->Result<LargeFiles>{
        if !is_oid(&q.oid,ctx.oid_len){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let view=self.private_object_view(ctx,&cancel).await?;let dir=view.path();
        if self.immutable_object_type(dir,&q.oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        let args=["ls-tree","-r","-l","-z","--full-tree",&q.oid,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let (regular_count,other_count,logical_bytes,entries,blobs)=parse_inventory(&raw,ctx.oid_len)?;
        if !blobs.is_empty(){
            let mut input=Vec::new();for oid in blobs.keys(){input.extend_from_slice(oid.as_bytes());input.push(b'\n');}
            if input.len()>OUTPUT_LIMIT{return Err(limited());}
            let args=["cat-file","--batch-check=%(objectname) %(objecttype) %(objectsize)"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let (code,raw)=self.run_child(self.command(Some(dir),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            verify_blob_metadata(&raw,&blobs)?;
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(LargeFiles{tree_id:q.tree_id.clone(),oid:q.oid.clone(),regular_count,other_count,logical_bytes,entries})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn rejects_bad_inventory_and_excess_entries(){
        let id="a".repeat(40);
        assert!(parse_inventory(format!("100644 blob {id} 2\ta\0").as_bytes(),40).is_ok());
        for text in [format!("100644 blob {id} -\ta\0"),format!("100644 blob {id} 2\t../a\0"),format!("100644 blob {id} 2\ta\0").repeat(2)]{
            assert!(parse_inventory(text.as_bytes(),40).is_err());
        }
        let blobs=BTreeMap::from([(id.clone(),2u64)]);
        assert!(verify_blob_metadata(format!("{id} blob 2\n").as_bytes(),&blobs).is_ok());
        for row in [format!("{id} commit 2\n"),format!("{id} blob 3\n"),format!("{id} blob 2\n{id} blob 2\n"),format!("{id} missing\n")]{assert!(verify_blob_metadata(row.as_bytes(),&blobs).is_err());}
        let inconsistent=format!("100644 blob {id} 2\ta\0" );
        assert!(parse_inventory(format!("{inconsistent}100644 blob {id} 3\tb\0").as_bytes(),40).is_err());
        let many=(0..=ENTRY_CAP).map(|i|format!("100644 blob {id} 1\tx{i}\0")).collect::<String>();
        assert_eq!(parse_inventory(many.as_bytes(),40).unwrap_err().code,ErrorCode::ResourceLimit as i32);
    }
}
