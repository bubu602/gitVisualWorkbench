//! Optional read-only exact HEAD reflog row binding. A displayed date or
//! redacted reflog label is never converted into an execution argument.
use super::*;
use crate::worktree_capture::{Reader,Observation,Body};
const MAX_ROWS:usize=200;
const MAX_RAW:usize=256*1024;
pub(super) struct HeadLog{reader:Reader,observed:Observation,oids:Vec<String>}
fn parse(raw:&[u8],len:usize,head:&str)->Result<Vec<String>>{
    if raw.is_empty()||raw.len()>MAX_RAW{return Err(unsupported());}
    let body=raw.strip_suffix(&[b'\n']).ok_or_else(unsupported)?;let mut oids=vec![];
    for row in body.split(|b|*b==b'\n'){
        if row.len()>4096||oids.len()>=MAX_ROWS{return Err(unsupported());}
        let mut fields=row.splitn(3,|b|*b==b' ');
        let old=std::str::from_utf8(fields.next().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
        let new=std::str::from_utf8(fields.next().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
        let rest=fields.next().ok_or_else(unsupported)?;
        if !is_oid(old,len)||!is_oid(new,len)||new.bytes().all(|b|b==b'0')||!rest.contains(&b'\t')||
            oids.last().is_some_and(|prev|prev!=old){return Err(unsupported());}
        oids.push(new.to_owned());
    }
    if oids.last().is_none_or(|v|v!=head){return Err(unsupported());}
    oids.reverse();Ok(oids)
}
impl HeadLog{
    pub(super) fn capture(ctx:&Context,c:&Cancel)->Result<Self>{
        if !cfg!(target_os="linux")||ctx.repo.bare||ctx.repo.shallow||ctx.head_ref_raw!="refs/heads/main"||
            ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(unsupported());}
        super::config_overview::direct_context(ctx,&ctx.repo.tree_id)?;
        let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;let observed=reader.capture(b"logs/HEAD",c)?;
        let Body::Regular{bytes,..}=&observed.body else{return Err(unsupported());};
        let oids=parse(bytes,ctx.oid_len,&ctx.repo.head_oid)?;
        let v=Self{reader,observed,oids};v.recheck(ctx,c)?;Ok(v)
    }
    pub(super) fn digest(&self)->[u8;32]{match &self.observed.body{Body::Regular{digest,..}=>*digest,Body::Missing=>[0;32]}}
    pub(super) fn bytes(&self)->&[u8]{match &self.observed.body{Body::Regular{bytes,..}=>bytes,Body::Missing=>&[]}}
    pub(super) fn selected(&self,row:u32,oid:&str)->bool{self.oids.get(row as usize).is_some_and(|v|v==oid)}
    pub(super) fn matches(&self,refs:&[crate::pb::RefEntry])->bool{refs.len()==self.oids.len()&&refs.iter().zip(&self.oids).all(|(r,id)|r.oid==*id&&r.commit_oid==*id&&r.object_type=="commit")}
    pub(super) fn recheck(&self,ctx:&Context,c:&Cancel)->Result<()>{
        if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(unsupported());}
        self.reader.recheck(b"logs/HEAD",&self.observed,c)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn reflog_binding_rejects_discontinuity_missing_and_truncation(){
        let zero="0".repeat(40);let first="1".repeat(40);let second="2".repeat(40);
        let a=format!("{zero} {first} Fixture <f@example.invalid> 1 +0000\tcommit\n{first} {second} Fixture <f@example.invalid> 2 +0000\tcommit\n");
        assert_eq!(parse(a.as_bytes(),40,&second).unwrap(),vec![second.clone(),first.clone()]);
        assert!(parse(a.trim_end().as_bytes(),40,&second).is_err());
        assert!(parse(a.as_bytes(),40,&first).is_err());
        let bad=a.replace(&format!("{first} {second}"),&format!("{zero} {second}"));assert!(parse(bad.as_bytes(),40,&second).is_err());
    }
}
