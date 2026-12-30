//! Actual existing-stage resolution, index only, paused merge-backend rebase.
//! No source file/object/ref write other than the exact expected-old index.
use super::*;
use crate::pb::{OrdinaryConflictIndexReviewQuery,OrdinaryConflictIndexReview,OrdinaryConflictIndexBackupQuery,OrdinaryConflictIndexBackup,
 OrdinaryConflictIndexConfirmQuery,OrdinaryConflictIndexStatusQuery,OrdinaryConflictIndexStatus,OrdinaryConflictIndexPhase as P};
use std::{time::Instant,collections::BTreeMap};
const TTL:Duration=Duration::from_secs(600);
fn refuse()->Failure{failure(ErrorCode::Unsupported,"当前现场不支持；仅允许严格直接 merge 变基暂停、实际文件已完全等于所选原阶段的索引解决；未写入")}
fn stale_conflict()->Failure{failure(ErrorCode::StaleContext,"实际变基现场、冲突索引、所选文件或备份已变化；旧确认失效")}
fn invalid_conflict()->Failure{failure(ErrorCode::InvalidRequest,"缺少明确所选阶段、备份或最终确认")}
fn ck(domain:&[u8],parts:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/ordinary-conflict-index/v1");d.update(domain);
    for v in parts{d.update((v.len() as u64).to_be_bytes());d.update(v);}Key(d.finalize().into())
}
fn require_absent(dir:&Dir,name:&str)->Result<()>{match dir.symlink_metadata(name){Err(e)if e.kind()==ErrorKind::NotFound=>Ok(()),_=>Err(refuse())}}
fn leaf(name:&str)->bool{!name.is_empty()&&name.len()<=80&&!name.starts_with(['.','-'])&&!name.ends_with('.')&&!name.contains("..")&&!name.to_ascii_lowercase().ends_with(".lock")&&name.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))}
fn read_state(source:&Source,c:&Cancel)->Result<(String,String,String,String,Key)>{
    let(_,g,dev,mnt)=source.ensure_open()?;let rebase=open_child(&g,Path::new("rebase-merge"),dev,mnt)?;
    let mut files=BTreeMap::new();let mut total=0usize;
    for entry in rebase.entries().map_err(|_|stale_conflict())?{
        canceled_check(c)?;let name=entry.map_err(|_|stale_conflict())?.file_name();let s=name.to_str().ok_or_else(refuse)?;
        if files.len()>=64||s.ends_with(".lock"){return Err(refuse());}
        let (_,raw)=read_file(&rebase,Path::new(s),dev,mnt,256*1024)?;total=total.checked_add(raw.len()).ok_or_else(limited)?;
        if total>1024*1024{return Err(limited());}files.insert(s.to_owned(),raw);
    }
    let value=|s:&str|->Result<String>{line(files.get(s).ok_or_else(refuse)?)};
    let branch=value("head-name")?.strip_prefix("refs/heads/").filter(|s|leaf(s)).ok_or_else(refuse)?.to_owned();
    let orig=value("orig-head")?;let onto=value("onto")?;let stopped=value("stopped-sha")?;
    if [&orig,&onto,&stopped].iter().any(|s|!is_oid(s,source.oid_len)){return Err(refuse());}
    let step=value("msgnum")?.parse::<u32>().map_err(|_|refuse())?;let total=value("end")?.parse::<u32>().map_err(|_|refuse())?;
    if step==0||step>total||total>100{return Err(refuse());}
    let(_,orig_head)=read_file(&g,Path::new("ORIG_HEAD"),dev,mnt,128)?;
    let(_,rebase_head)=read_file(&g,Path::new("REBASE_HEAD"),dev,mnt,128)?;
    if line(&orig_head)?!=orig||line(&rebase_head)?!=stopped{return Err(stale_conflict());}
    let mut d=Sha256::new();d.update(b"gitdock/rebase-merge-exact");
    for(k,v)in files{d.update((k.len() as u64).to_be_bytes());d.update(k.as_bytes());d.update((v.len() as u64).to_be_bytes());d.update(v);}
    d.update(orig_head);d.update(rebase_head);Ok((branch,orig,onto,stopped,Key(d.finalize().into())))
}
fn structure(source:&Source,old:&str,allow:bool,c:&Cancel)->Result<Key>{
    let(root,g,dev,mnt)=source.ensure_open()?;let md=root.dir_metadata().map_err(|_|stale_conflict())?;
    let mut d=Sha256::new();d.update(b"gitdock/ordinary-conflict-index-structure");d.update(dev.to_be_bytes());d.update(mnt.to_be_bytes());
    for v in [md.dev(),md.ino(),md.mode() as u64,md.uid() as u64]{d.update(v.to_be_bytes());}
    let branch_lock=format!("refs/heads/{}.lock",source.branch);let mut count=0;let mut found=false;
    source.walk(&g,"",dev,mnt,0,&mut count,&mut d,allow,&branch_lock,None,&mut found,c)?;
    for name in ["commondir","worktrees","reftable","objects/info/alternates","objects/info/http-alternates","info/attributes","config.worktree","packed-refs","shallow","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","rebase-apply","modules","refs/replace","info/grafts","info/sparse-checkout","BISECT_LOG"]{require_absent(&g,name)?;}
    if !matches!(g.symlink_metadata("hooks"),Err(e)if e.kind()==ErrorKind::NotFound){
        if open_child(&g,Path::new("hooks"),dev,mnt)?.entries().map_err(|_|refuse())?.next().is_some(){return Err(refuse());}
    }
    let(_,config)=read_file(&g,Path::new("config"),dev,mnt,64*1024)?;source.minimal_config(&config)?;
    let(_,head)=read_file(&g,Path::new("HEAD"),dev,mnt,128)?;if head!=format!("{}\n",source.head).as_bytes(){return Err(stale_conflict());}
    let refs=open_child(&g,Path::new("refs"),dev,mnt)?;let heads=open_child(&refs,Path::new("heads"),dev,mnt)?;
    let(_,branch)=read_file(&heads,Path::new(&source.branch),dev,mnt,128)?;if branch!=format!("{old}\n").as_bytes(){return Err(stale_conflict());}
    let (name,orig,_,_,state)=read_state(source,c)?;if name!=source.branch||orig!=old{return Err(stale_conflict());}
    for v in [config,head,branch,state.0.to_vec()]{d.update((v.len() as u64).to_be_bytes());d.update(v);}
    let mut parent=root;let parts=source.path_str.split('/').collect::<Vec<_>>();
    for name in &parts[..parts.len()-1]{parent=open_child(&parent,Path::new(name),dev,mnt)?;let md=parent.dir_metadata().map_err(|_|stale_conflict())?;for v in [md.dev(),md.ino(),md.mode() as u64,md.uid() as u64]{d.update(v.to_be_bytes());}}
    canceled_check(c)?;Ok(Key(d.finalize().into()))
}

#[derive(Clone,PartialEq,Eq)]
struct Row{path:Vec<u8>,mode:u32,oid:String,stage:u16,raw:Vec<u8>}
fn parse(raw:&[u8],len:usize)->Result<Vec<Row>>{
    let width=len/2;if !matches!(width,20|32)||raw.len()>INDEX_CAP||raw.len()<12+width||&raw[..4]!=b"DIRC"||be32(&raw[4..8])?!=2{return Err(refuse());}
    let count=be32(&raw[8..12])? as usize;if count>MAX_RECORDS{return Err(limited());}
    let end=raw.len()-width;if width==32&&Sha256::digest(&raw[..end]).as_slice()!=&raw[end..]{return Err(refuse());}
    let mut pos=12usize;let mut rows:Vec<Row>=Vec::new();
    for _ in 0..count{
        let start=pos;let header=start.checked_add(42+width).ok_or_else(limited)?;if header>end{return Err(refuse());}
        let mode=be32(&raw[start+24..start+28])?;if !matches!(mode,0o100644|0o100755){return Err(refuse());}
        let oid=hex(&raw[start+40..start+40+width]);if !is_oid(&oid,len)||oid.bytes().all(|b|b==b'0'){return Err(refuse());}
        let flags=u16::from_be_bytes(raw[start+40+width..header].try_into().map_err(|_|failed())?);
        if flags&0xc000!=0{return Err(refuse());}let stage=(flags>>12)&3;
        let offset=raw[header..end].iter().position(|b|*b==0).ok_or_else(refuse)?;
        let path=raw[header..header+offset].to_vec();
        if flags&0x0fff!=path.len().min(0xfff) as u16||backup_manifest::validate_path(&path,Platform::Unix).is_err()||
            rows.last().is_some_and(|r|r.path>path||r.path==path&&(r.stage>=stage||r.stage==0||stage==0)){return Err(refuse());}
        let used=header+offset+1-start;pos=start.checked_add((used+7)&!7).ok_or_else(limited)?;
        if pos>end||raw[header+offset..pos].iter().any(|b|*b!=0){return Err(refuse());}
        rows.push(Row{path,mode,oid,stage,raw:raw[start..pos].to_vec()});
    }
    let mut seen=BTreeSet::new();while pos<end{
        if pos+8>end||!matches!(&raw[pos..pos+4],b"TREE"|b"REUC")||!seen.insert(&raw[pos..pos+4]){return Err(refuse());}
        let size=be32(&raw[pos+4..pos+8])? as usize;pos=pos.checked_add(8+size).ok_or_else(limited)?;if pos>end{return Err(refuse());}
    }
    Ok(rows)
}
fn catalog(native:&Native,dir:&Path,rows:&[Row],c:&Cancel)->Result<()>{
    let mut expected=Vec::new();for r in rows{expected.extend(format!("{:06o} {} {}\t",r.mode,r.oid,r.stage).as_bytes());expected.extend(&r.path);expected.push(0);}
    if native.run(dir,&["ls-files","--stage","-z"],None,c)?!=expected{return Err(stale_conflict());}Ok(())
}
fn undo(native:&Native,dir:&Path,len:usize,c:&Cancel)->Result<Vec<crate::pb::IndexInspectRow>>{
    crate::git::index_inspect::parse_rows(&native.run(dir,&["ls-files","--resolve-undo","-z"],None,c)?,len,b"",true)
}
fn conflict_count(rows:&[Row])->u32{rows.iter().filter(|r|r.stage!=0).map(|r|&r.path).collect::<BTreeSet<_>>().len() as u32}
fn valid_candidate(before:&[Row],after:&[Row],path:&[u8],oid:&str,mode:u32)->bool{
    let old=before.iter().filter(|r|r.path!=path).collect::<Vec<_>>();let new=after.iter().filter(|r|r.path!=path).collect::<Vec<_>>();
    let selected=after.iter().filter(|r|r.path==path).collect::<Vec<_>>();
    old==new&&selected.len()==1&&selected[0].stage==0&&selected[0].oid==oid&&selected[0].mode==mode&&conflict_count(after)+1==conflict_count(before)
}
fn index_stamp(source:&Source)->Result<[u64;10]>{
    let(_,g,dev,mnt)=source.ensure_open()?;let m=g.symlink_metadata("index").map_err(|_|stale_conflict())?;
    if !m.is_file()||!owner(&m,dev)||m.mode()&0o7777!=0o644{return Err(refuse());}
    let _=open_file(&g,Path::new("index"),&m,dev,mnt)?;Ok(stamp(&m))
}
fn marker_free(bytes:&[u8])->bool{bytes.contains(&0)||std::str::from_utf8(bytes).is_err()||!bytes.split(|b|*b==b'\n').any(|s|s.len()>=7&&matches!(s[0],b'<'|b'='|b'>'|b'|')&&s[..7].iter().all(|b|*b==s[0]))}
struct Selected{row:Row,bytes:Vec<u8>}
pub(in crate::git) struct ConflictSession{scratch:tempfile::TempDir,native:Native,source:Source,original_branch:String,structure:Key,raw:Vec<u8>,old_index_stamp:[u64;10],rows:Vec<Row>,
    selected:Vec<Selected>,live:Vec<u8>,live_seal:ObservationSeal,live_mode:u32,attributes:AttributeAbsence,candidate:Vec<u8>,oid:String,plan:Key,started:Instant,
    before:u32,after:u32,backup:Option<Backup>,attempt:Option<RecordSpec>,result:Option<RecordSpec>,attempted:bool,phase:P,verified:bool,message:String}
impl ConflictSession{
    pub(in crate::git) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryConflictIndexReviewQuery,c:Cancel)->Result<(OrdinaryConflictIndexReview,Self)>{
        if !q.explicitly_read_selected||q.tree_id!=repo.tree_id||!matches!(q.selected_stage,2|3)||!raw_head.is_empty()||repo.shallow||repo.bare||repo.sequence!="rebase"||PIN.len()!=64{return Err(refuse());}
        backup_manifest::validate_path(&q.path_key,Platform::Unix).map_err(|_|refuse())?;
        let path_str=std::str::from_utf8(&q.path_key).map_err(|_|refuse())?.to_string();if path_str.len()>512||path_str.chars().any(char::is_control)||path_str.split('/').count()>16{return Err(refuse());}
        let oid_len=match repo.object_format.as_str(){"sha1"=>40,"sha256"=>64,_=>return Err(refuse())};
        if !is_oid(&repo.head_oid,oid_len)||!is_oid(&q.expected_oid,oid_len)||!is_oid(&q.snapshot_id,64){return Err(invalid_conflict());}
        let mut source=Source{repo:repo.clone(),identity,branch:String::new(),head:repo.head_oid.clone(),path:q.path_key.clone(),path_str,format:repo.object_format.clone(),oid_len};
        let(branch,original_branch,onto,stopped,_)=read_state(&source,&c)?;source.branch=branch;
        let structure=structure(&source,&original_branch,false,&c)?;let old_index_stamp=index_stamp(&source)?;let raw=source.raw_index()?;
        if index_stamp(&source)?!=old_index_stamp||hex(&h(&raw).0)!=q.snapshot_id{return Err(stale_conflict());}
        let rows=parse(&raw,oid_len)?;
        let stages=rows.iter().filter(|r|r.path==source.path).collect::<Vec<_>>();
        if stages.is_empty()||stages.iter().any(|r|r.stage==0){return Err(stale_conflict());}
        let chosen=stages.iter().find(|r|r.stage==q.selected_stage as u16&&r.oid==q.expected_oid).ok_or_else(stale_conflict)?;
        let candidate_mode=chosen.mode;let mode=candidate_mode&0o777;let oid=chosen.oid.clone();
        let temp=std::env::temp_dir().canonicalize().map_err(|_|refuse())?;if temp.starts_with(source.root()){return Err(refuse());}
        let mut b=tempfile::Builder::new();b.prefix("gitdock-conflict-index-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        let scratch=b.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(refuse());}
        let native=Native::install(&exe,scratch.path())?;let dir=scratch.path().join("candidate");
        Session::candidate_repo(&native,&dir,&source,&raw,&c)?;catalog(&native,&dir,&rows,&c)?;
        // Confirm the actual paused graph endpoints from immutable objects,
        // not merely syntactically plausible marker files.
        for id in [&source.head,&original_branch,&onto,&stopped]{
            if native.run(&dir,&["cat-file","-t",id],None,&c)?!=b"commit\n"{return Err(refuse());}
            let content=native.run(&dir,&["cat-file","commit",id],None,&c)?;
            if line(&native.run(&dir,&["hash-object","-t","commit","--stdin"],Some(&content),&c)?)?!=*id{return Err(stale_conflict());}
        }
        if !native.run(&dir,&["merge-base","--is-ancestor",&stopped,&original_branch],None,&c)?.is_empty()||
            !native.run(&dir,&["merge-base","--is-ancestor",&onto,&source.head],None,&c)?.is_empty(){return Err(stale_conflict());}
        let old_undo=undo(&native,&dir,oid_len,&c)?;if old_undo.iter().any(|r|r.path_key==source.path){return Err(refuse());}
        let mut selected=Vec::new();
        for row in stages{let data=native.run(&dir,&["cat-file","blob",&row.oid],None,&c)?;
            if data.len()>FILE_CAP||line(&native.run(&dir,&["hash-object","--no-filters","--stdin"],Some(&data),&c)?)?!=row.oid{return Err(stale_conflict());}
            selected.push(Selected{row:row.clone(),bytes:data});
        }
        let attrs=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        Session::verify_no_attrs(&native,&dir,&source,&attrs,&c)?;
        let (live,live_seal,live_mode)=source.live(&attrs,&c)?;
        let data=selected.iter().find(|r|r.row.stage==q.selected_stage as u16).ok_or_else(stale_conflict)?;
        if live!=data.bytes||live_mode!=mode||!marker_free(&live){return Err(failure(ErrorCode::InvalidRequest,"实际工作文件必须已在外部完成并与所选原阶段的整份字节和模式精确一致；不能直接暂存冲突标记或覆盖文件"));}
        let mut input=format!("0 {}\t","0".repeat(oid_len)).into_bytes();input.extend(&source.path);input.push(0);
        input.extend(format!("{:06o} {oid}\t",candidate_mode).as_bytes());input.extend(&source.path);input.push(0);
        native.run(&dir,&["update-index","-z","--index-info"],Some(&input),&c)?;
        let candidate=private_read(&dir.join(".git/index"),INDEX_CAP)?;let after_rows=parse(&candidate,oid_len)?;catalog(&native,&dir,&after_rows,&c)?;
        if !valid_candidate(&rows,&after_rows,&source.path,&oid,candidate_mode){return Err(stale_conflict());}
        let after_undo=undo(&native,&dir,oid_len,&c)?;
        if after_undo.iter().filter(|r|r.path_key!=source.path).ne(old_undo.iter())||after_undo.iter().find(|r|r.path_key==source.path).is_some_and(|r|
            r.stages.len()!=selected.len()||r.stages.iter().zip(&selected).any(|(s,v)|s.stage!=v.row.stage as u32||s.oid!=v.row.oid||s.mode!=v.row.mode)){return Err(stale_conflict());}
        let before=conflict_count(&rows);let after=conflict_count(&after_rows);
        let stamp_bytes=old_index_stamp.iter().flat_map(|n|n.to_be_bytes()).collect::<Vec<_>>();
        let plan=ck(b"plan",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&h(&raw).0,&stamp_bytes,&h(&candidate).0,&h(&live).0,&source.path,oid.as_bytes()]);
        let session=Self{scratch,native,source,original_branch,structure,raw,old_index_stamp,rows,selected,live,live_seal,live_mode,attributes:attrs,candidate,oid,plan,started:Instant::now(),before,after,
            backup:None,attempt:None,result:None,attempted:false,phase:P::OrdinaryConflictIndexReviewed,verified:false,message:"原阶段与工作文件已核验；尚未备份或授权写入。".into()};
        session.verify_original(false,&c)?;
        let v=OrdinaryConflictIndexReview{query:Some(q),plan_id:session.plan.0.to_vec(),display_path:path_display(&session.source.path),head_oid:session.source.head.clone(),mode:session.live_mode,
            bytes:session.live.len() as u64,sha256:h(&session.live).0.to_vec(),conflicts_before:before,conflicts_after:after,live_exact:true,candidate_verified:true};
        Ok((v,session))
    }
    fn verify_live(&self,c:&Cancel)->Result<()>{
        let(live,seal,mode)=self.source.live(&self.attributes,c)?;
        if live!=self.live||seal!=self.live_seal||mode!=self.live_mode{return Err(stale_conflict());}Ok(())
    }
    fn verify_private(&self,c:&Cancel)->Result<()>{
        self.native.attest()?;let dir=self.scratch.path().join("candidate");
        if private_read(&dir.join(".git/index"),INDEX_CAP)?!=self.candidate{return Err(stale_conflict());}
        let after=parse(&self.candidate,self.source.oid_len)?;catalog(&self.native,&dir,&after,c)?;
        if !valid_candidate(&self.rows,&after,&self.source.path,&self.oid,0o100000|self.live_mode){return Err(stale_conflict());}
        for stage in &self.selected{
            let bytes=self.native.run(&dir,&["cat-file","blob",&stage.row.oid],None,c)?;
            if bytes!=stage.bytes||line(&self.native.run(&dir,&["hash-object","--no-filters","--stdin"],Some(&bytes),c)?)?!=stage.row.oid{return Err(stale_conflict());}
        }
        Ok(())
    }
    fn verify_original(&self,allow:bool,c:&Cancel)->Result<()>{
        self.native.attest()?;canceled_check(c)?;
        if self.started.elapsed()>TTL||structure(&self.source,&self.original_branch,allow,c)?!=self.structure||index_stamp(&self.source)?!=self.old_index_stamp||self.source.raw_index()?!=self.raw{return Err(stale_conflict());}
        self.verify_live(c)?;self.verify_private(c)?;
        if structure(&self.source,&self.original_branch,allow,c)?!=self.structure||index_stamp(&self.source)?!=self.old_index_stamp||self.source.raw_index()?!=self.raw{return Err(stale_conflict());}Ok(())
    }
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=b"GDCONFLICTIDX\x01".to_vec();
        for v in [&self.plan.0[..],&self.structure.0,&self.source.path,self.source.head.as_bytes(),self.oid.as_bytes(),&self.live_mode.to_be_bytes(),&self.raw,&self.live,&h(&self.candidate).0]{field(&mut b,v);}
        b.push(self.selected.len() as u8);
        for s in &self.selected{field(&mut b,&s.row.stage.to_be_bytes());field(&mut b,&s.row.mode.to_be_bytes());field(&mut b,s.row.oid.as_bytes());field(&mut b,&s.bytes);}
        b
    }
    fn verify_backup(&self,bytes:&[u8],independent:bool,c:&Cancel)->Result<()>{
        let mut b=bytes.strip_prefix(b"GDCONFLICTIDX\x01").ok_or_else(stale_conflict)?;
        if get(&mut b,32)?!=self.plan.0||get(&mut b,32)?!=self.structure.0||get(&mut b,512)?!=self.source.path||
            get(&mut b,64)?!=self.source.head.as_bytes()||get(&mut b,64)?!=self.oid.as_bytes()||get(&mut b,4)?!=self.live_mode.to_be_bytes(){return Err(stale_conflict());}
        let raw=get(&mut b,INDEX_CAP)?;let live=get(&mut b,FILE_CAP)?;
        if raw!=self.raw||live!=self.live||get(&mut b,32)?!=h(&self.candidate).0||b.first().copied()!=Some(self.selected.len() as u8){return Err(stale_conflict());}
        b=&b[1..];let mut objects=Vec::new();
        for s in &self.selected{
            if get(&mut b,2)?!=s.row.stage.to_be_bytes()||get(&mut b,4)?!=s.row.mode.to_be_bytes()||get(&mut b,64)?!=s.row.oid.as_bytes(){return Err(stale_conflict());}
            let data=get(&mut b,FILE_CAP)?;if data!=s.bytes{return Err(stale_conflict());}objects.push((&s.row.oid,data));
        }
        if !b.is_empty(){return Err(stale_conflict());}
        if independent{
            let dir=self.scratch.path().join("backup-independent");self.native.init(&dir,&self.source.format,c)?;
            write_new(&dir.join(".git/index"),raw,0o600)?;
            let rows=parse(&private_read(&dir.join(".git/index"),INDEX_CAP)?,self.source.oid_len)?;
            if rows!=self.rows{return Err(stale_conflict());}catalog(&self.native,&dir,&rows,c)?;
            for (oid,data) in objects{
                let actual=self.native.run(&dir,&["hash-object","-w","--stdin"],Some(data),c)?;
                if line(&actual)?!=*oid||self.native.run(&dir,&["cat-file","blob",oid],None,c)?!=data{return Err(stale_conflict());}
            }
            let file=dir.join("selected-live");write_new(&file,live,self.live_mode)?;
            if private_read(&file,FILE_CAP)?!=live||line(&self.native.run(&dir,&["hash-object","--stdin"],Some(live),c)?)?!=self.oid{return Err(stale_conflict());}
        }
        Ok(())
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryConflictIndexBackupQuery,c:Cancel)->Result<OrdinaryConflictIndexBackup>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||self.phase!=P::OrdinaryConflictIndexReviewed||self.attempted{return Err(invalid_conflict());}
        self.verify_original(false,&c)?;
        let vault=PathBuf::from(&q.vault_directory);
        if !vault.is_absolute()||vault.canonicalize().map_err(|_|stale_conflict())?!=vault||vault.starts_with(self.source.root())||self.source.root().starts_with(&vault)||vault.starts_with(self.scratch.path())||self.scratch.path().starts_with(&vault){return Err(refuse());}
        private_dir(&vault)?;if fs::read_dir(&vault).map_err(|_|stale_conflict())?.next().is_some(){return Err(invalid_conflict());}
        let store=Store::create(&vault,&[self.source.root(),self.scratch.path()]).map_err(|_|stale_conflict())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,ck(b"backup",&[&self.plan.0]),&bytes);put(&store,backup,bytes,&c)?;
        self.verify_backup(&read_record(&store,backup,&c)?,true,&c)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
        let mut receipt_bytes=b"GDCONFLICTRECEIPT\x01".to_vec();
        for v in [&self.plan.0,&self.structure.0,&h(&self.raw).0,&h(&self.candidate).0,&backup.id.0,&backup.digest.0,&store.registration().0,&h(&challenge).0]{receipt_bytes.extend(v);}
        let receipt=record_spec(Kind::Receipt,ck(b"receipt",&[&self.plan.0]),&receipt_bytes);put(&store,receipt,receipt_bytes.clone(),&c)?;
        if read_record(&store,receipt,&c)?!=receipt_bytes{return Err(stale_conflict());}
        self.verify_original(false,&c)?;self.phase=P::OrdinaryConflictIndexBackedUp;self.message="原始冲突索引、原阶段与实际工作文件已独立备份；尚未授权写入。".into();
        self.backup=Some(Backup{store,backup,receipt,receipt_bytes,challenge});
        Ok(OrdinaryConflictIndexBackup{tree_id:q.tree_id,plan_id:self.plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),vault_directory:q.vault_directory,
            backup_relative_path:backup_path(backup),receipt_relative_path:receipt_path(receipt),backup_digest:backup.digest.0.to_vec(),independently_verified:true})
    }
    fn durable(&self,c:&Cancel)->Result<()>{
        let b=self.backup.as_ref().ok_or_else(stale_conflict)?;
        if read_record(&b.store,b.receipt,c)?!=b.receipt_bytes{return Err(stale_conflict());}
        self.verify_backup(&read_record(&b.store,b.backup,c)?,false,c)
    }
    fn publish(&self,c:&Cancel)->Result<Publication>{
        self.verify_original(false,c)?;self.durable(c)?;
        let lease=tx(IndexLease::acquire(self.source.root()))?;
        let lock=fs::symlink_metadata(self.source.git().join("index.lock")).map_err(|_|stale_conflict())?;
        if !lock.is_file()||lock.uid()!=unsafe{libc::geteuid()}||lock.mode()&0o777!=0o644||lock.nlink()!=1{return Err(refuse());}
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|failed())?;
        let pinned=rt.block_on(PreparedStage::pin_detached_rebase(self.source.root(),&self.native.exe,&self.source.branch,&self.source.head,&self.original_branch,&lease)).map_err(|_|stale_conflict())?;
        let check=(||{self.verify_original(true,c)?;self.durable(c)?;tx(pinned.verify())?;canceled_check(c)})();
        if let Err(e)=check{rt.block_on(pinned.abort());return Err(e);}
        let outcome=rt.block_on(pinned.publish(&self.candidate,h(&self.candidate).0));drop(lease);Ok(outcome)
    }
    fn verify_published(&self,c:&Cancel)->Result<()>{
        self.native.attest()?;
        if structure(&self.source,&self.original_branch,false,c)?!=self.structure||self.source.raw_index()?!=self.candidate{return Err(stale_conflict());}
        self.verify_live(c)?;self.verify_private(c)?;self.durable(c)?;
        if structure(&self.source,&self.original_branch,false,c)?!=self.structure||self.source.raw_index()?!=self.candidate{return Err(stale_conflict());}Ok(())
    }
    pub(in crate::git) fn confirm(&mut self,q:OrdinaryConflictIndexConfirmQuery,c:Cancel)->Result<OrdinaryConflictIndexStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_confirmed||!q.explicitly_recheck_selected||self.phase!=P::OrdinaryConflictIndexBackedUp||self.attempted{return Err(invalid_conflict());}
        let b=self.backup.as_ref().ok_or_else(stale_conflict)?;
        if q.receipt_digest!=b.receipt.digest.0||q.challenge!=b.challenge{return Err(invalid_conflict());}
        self.attempted=true;self.phase=P::OrdinaryConflictIndexRefused;self.message="旧确认已消耗；不能自动重试。".into();
        self.durable(&c)?;self.verify_original(false,&c)?;
        let mut bytes=b"GDCONFLICTATTEMPT\x01".to_vec();bytes.extend(self.plan.0);bytes.extend(h(&self.raw).0);bytes.extend(h(&self.candidate).0);
        let attempt=record_spec(Kind::Receipt,ck(b"attempt",&[&self.plan.0]),&bytes);put(&b.store,attempt,bytes.clone(),&c)?;
        if read_record(&b.store,attempt,&c)?!=bytes{return Err(stale_conflict());}self.attempt=Some(attempt);
        match self.publish(&c){
            Ok(Publication::Published)if self.verify_published(&c).is_ok()=>{self.phase=P::OrdinaryConflictIndexCompleted;self.verified=true;self.message="实际索引所选冲突已解决并读回；工作文件、HEAD、变基现场和其他索引记录未改变。没有继续变基。".into();},
            Ok(Publication::Published|Publication::Unknown)=>{self.phase=P::OrdinaryConflictIndexUnknown;self.message="发布后读回或状态未知；保留备份，不重试。".into();},
            _=>{self.phase=P::OrdinaryConflictIndexRefused;self.message="发布前核验拒绝；保留备份，不重试。".into();}
        }
        let b=self.backup.as_ref().ok_or_else(stale_conflict)?;let mut bytes=b"GDCONFLICTRESULT\x01".to_vec();bytes.extend(self.plan.0);bytes.push(self.phase as u8);bytes.extend(h(&self.candidate).0);
        let result=record_spec(Kind::Receipt,ck(b"result",&[&self.plan.0]),&bytes);
        if put(&b.store,result,bytes.clone(),&c).and_then(|_|read_record(&b.store,result,&c)).ok()!=Some(bytes){self.phase=P::OrdinaryConflictIndexUnknown;self.verified=false;self.message="结果记录无法确认；禁止重试，需核对实际索引。".into();}
        else{self.result=Some(result);}
        self.status(OrdinaryConflictIndexStatusQuery{tree_id:q.tree_id,plan_id:q.plan_id},c)
    }
    pub(in crate::git) fn status(&self,q:OrdinaryConflictIndexStatusQuery,c:Cancel)->Result<OrdinaryConflictIndexStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0{return Err(invalid_conflict());}
        let durable=self.backup.is_some()&&self.durable(&c).is_ok();
        let receipts=self.backup.as_ref().is_some_and(|b|self.attempt.is_some_and(|r|read_record(&b.store,r,&c).is_ok())&&self.result.is_some_and(|r|read_record(&b.store,r,&c).is_ok()));
        let ok=self.verified&&durable&&receipts&&self.verify_published(&c).is_ok();
        let phase=if self.phase==P::OrdinaryConflictIndexCompleted&&!ok{P::OrdinaryConflictIndexUnknown}else{self.phase};
        Ok(OrdinaryConflictIndexStatus{tree_id:q.tree_id,plan_id:q.plan_id,phase:phase as i32,durable_backup_verified:durable,readback_verified:ok,working_file_retained:ok,
            verified_candidate_oid:if ok{self.oid.clone()}else{String::new()},conflicts_after:if ok{self.after}else{self.before},index_only:true,
            message:if phase!=self.phase{"原发布读回无法重新核实，禁止重试。".into()}else{self.message.clone()}})
    }
}
