// Included under owned_first::unix::stage. Exact small owned profile only.
// Tag creation does not modify HEAD/index/worktree. Switch and detach are
// HEAD-only same-commit operations; no checkout worktree write or hook.
use super::*;
use crate::{first_commit_cli::{PreparedNavigation,RefLogSnapshot},task_ledger::{Confirmation,Outcome,Intent as TaskIntent}};
use super::branch::{born_anchor,branch_anchor_for};
use crate::branch_create as br;

#[derive(Clone,PartialEq,Eq)]
struct Tag{name:String,oid:String,target:String,annotated:bool,payload:Key}
fn leaf(s:&str)->bool{
    let stem=s.split('.').next().unwrap_or("").to_ascii_uppercase();
    !s.is_empty()&&s.len()<=80&&!s.starts_with('-')&&!s.starts_with('.')&&!s.ends_with('.')&&!s.contains("..")&&!s.to_ascii_lowercase().ends_with(".lock")&&
    s.bytes().all(|b|b.is_ascii_alphanumeric()||b"_.-".contains(&b))&&!s.eq_ignore_ascii_case("HEAD")&&
    !matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL")&&!(stem.len()==4&&(stem.starts_with("COM")||stem.starts_with("LPT"))&&stem.as_bytes()[3].is_ascii_digit())
}
fn oid(v:&[u8],len:usize)->bool{v.len()==len&&v.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b))&&v.iter().any(|b|*b!=b'0')}
fn absent(p:&Path)->Result<()>{if matches!(fs::symlink_metadata(p),Err(e)if e.kind()==std::io::ErrorKind::NotFound){Ok(())}else{Err(unverified())}}
fn locks(s:&Source)->Result<()>{
    no_locks(s)?;absent(&s.root.join(".git/packed-refs.lock"))?;
    for d in [".git/refs/heads",".git/refs/tags"]{
        for e in fs::read_dir(s.root.join(d)).map_err(|_|unverified())?{if e.map_err(|_|unverified())?.file_name().to_string_lossy().ends_with(".lock"){return Err(unverified());}}
    }Ok(())
}
fn tag_bytes(tags:&[Tag])->Vec<u8>{
    let mut b=Vec::new();b.push(tags.len() as u8);for t in tags{for s in [&t.name,&t.oid,&t.target]{b.push(s.len() as u8);b.extend(s.as_bytes());}b.push(t.annotated as u8);b.extend(t.payload.0);}b
}
struct NavImage{base:Image,tags:Vec<Tag>,other:String,raw_head:Vec<u8>,logs:RefLogSnapshot,nav_scope:Key}
impl NavImage{
    fn copy(&self)->Self{let i=&self.base;Self{base:Image{repository:i.repository,tree:i.tree,safeguards:i.safeguards,index_image:i.index_image,catalog:i.catalog.clone(),commit:i.commit.clone()},tags:self.tags.clone(),other:self.other.clone(),raw_head:self.raw_head.clone(),logs:self.logs.clone(),nav_scope:self.nav_scope}}
    fn fingerprint(&self)->TxResult<Key>{let mut d=Sha256::new();d.update(b"gitdock-owned-nav-image-v1");let i=&self.base;let scoped=Image{repository:i.repository,tree:i.tree,safeguards:self.nav_scope,index_image:i.index_image,catalog:i.catalog.clone(),commit:i.commit.clone()};
        d.update(scoped.fingerprint()?.0);let t=tag_bytes(&self.tags);d.update((t.len() as u64).to_be_bytes());d.update(t);d.update((self.raw_head.len() as u64).to_be_bytes());d.update(&self.raw_head);Ok(Key(d.finalize().into()))}
    fn main_oid(&self)->Result<String>{String::from_utf8(self.base.catalog.head_oid.clone()).map_err(|_|unverified())}
}
fn observed_tag(n:&Native,s:&Source,c:&Cancel,name:&str,object:&str,target:&str)->Result<Tag>{
    let ty=line(n.run(&s.root,&["cat-file","-t",object],None,c)?)?;
    if ty=="commit"&&object==target{return Ok(Tag{name:name.into(),oid:object.into(),target:target.into(),annotated:false,payload:Key([0;32])});}
    if ty!="tag"{return Err(unverified());}
    let b=n.run(&s.root,&["cat-file","tag",object],None,c)?;
    let prefix=format!("object {target}\ntype commit\ntag {name}\ntagger {AUTHOR} ");
    if !b.starts_with(prefix.as_bytes())||b.len()>MAX_TEXT||!b.windows(2).any(|w|w==b"\n\n"){return Err(unverified());}
    Ok(Tag{name:name.into(),oid:object.into(),target:target.into(),annotated:true,payload:key(&b)})
}
fn observe(n:&Native,s:&Source,c:&Cancel)->Result<(NavImage,Contents)>{
    s.check_structure()?;let logs=RefLogSnapshot::read(&s.root).map_err(map)?;let g=s.root.join(".git");let raw_head=regular(&g.join("HEAD"),1024)?;s.check_at(&raw_head)?;
    let raw_index=regular(&g.join("index"),1024*1024)?;
    let row=n.run(&s.root,&["ls-files","--stage","-z"],None,c)?;
    let t=std::str::from_utf8(row.strip_suffix(b"\0").ok_or_else(unverified)?).map_err(|_|unverified())?;
    let f=t.split_whitespace().collect::<Vec<_>>();let len=if s.format==ObjectFormat::Sha1{40}else{64};
    if f.len()!=4||f[0]!="100644"||f[2]!="0"||f[3]!=FILE||!oid(f[1].as_bytes(),len){return Err(unverified());}
    let staged=n.run(&s.root,&["cat-file","blob",f[1]],None,c)?;let live=regular(&s.root.join(FILE),MAX_TEXT as u64)?;
    let all=n.run(&s.root,&["for-each-ref","--sort=refname","--format=%(refname) %(objectname) %(symref)"],None,c)?;
    let text=std::str::from_utf8(&all).map_err(|_|unverified())?;let mut refs=Vec::new();let mut raw_tags=Vec::new();
    for r in text.lines(){let fields=r.split(' ').collect::<Vec<_>>();if fields.len()!=3||!fields[2].is_empty()||!oid(fields[1].as_bytes(),len){return Err(unverified());}
        if let Some(name)=fields[0].strip_prefix("refs/heads/"){
            if !leaf(name){return Err(unverified());}if name!="main"{absent(&g.join("logs/refs/heads").join(name))?;}
            refs.push(bm::RefState{name:fields[0].as_bytes().to_vec(),oid:fields[1].as_bytes().to_vec()});
        }else if let Some(name)=fields[0].strip_prefix("refs/tags/"){
            if !leaf(name){return Err(unverified());}absent(&g.join("logs/refs/tags").join(name))?;raw_tags.push((name.to_owned(),fields[1].to_owned()));
        }else{return Err(unverified());}
    }
    if refs.len()!=2||raw_tags.len()>2{return Err(unverified());}
    let main=refs.iter().find(|r|r.name==b"refs/heads/main").ok_or_else(unverified)?.oid.clone();
    if refs.iter().any(|r|r.oid!=main){return Err(unverified());}
    let other=refs.iter().find(|r|r.name!=b"refs/heads/main").ok_or_else(unverified)?.name.strip_prefix(b"refs/heads/").ok_or_else(unverified)?;
    let other=String::from_utf8(other.to_vec()).map_err(|_|unverified())?;
    let head_ref=if raw_head==b"ref: refs/heads/main\n"{b"refs/heads/main".to_vec()}
        else if raw_head==format!("ref: refs/heads/{other}\n").as_bytes(){format!("refs/heads/{other}").into_bytes()}
        else if raw_head==[main.as_slice(),b"\n"].concat(){Vec::new()}else{return Err(unverified());};
    let target=std::str::from_utf8(&main).map_err(|_|unverified())?;if !logs.valid_tip(target){return Err(unverified());}let commit=stamp(n,&s.root,target,c)?;
    let mut tags=Vec::new();for (name,obj) in raw_tags{if tags.iter().any(|t:&Tag|t.name.eq_ignore_ascii_case(&name)){return Err(unverified());}tags.push(observed_tag(n,s,c,&name,&obj,target)?);}
    let catalog=Manifest{version:1,object_format:s.format as i32,platform:Platform::Unix as i32,head_oid:main.clone(),target_oid:main,head_ref,
        refs,index:vec![IndexEntry{path_key:FILE.as_bytes().to_vec(),mode:0o100644,oid:f[1].as_bytes().to_vec(),blob:Some(content(&staged))}],
        worktree:vec![WorktreeEntry{path_key:FILE.as_bytes().to_vec(),kind:EntryKind::Regular as i32,mode:0o644,content:Some(content(&live))}],..Default::default()};
    if fs::symlink_metadata(s.root.join(FILE)).map_err(|_|unverified())?.mode()&0o777!=0o644{return Err(unverified());}
    s.check_at(&raw_head)?;logs.same(&s.root).map_err(map)?;if regular(&g.join("index"),1024*1024)?!=raw_index||regular(&s.root.join(FILE),MAX_TEXT as u64)?!=live{return Err(unverified());}
    let contents=BTreeMap::from([(key(&staged).0.to_vec(),staged),(key(&live).0.to_vec(),live)]);
    let branch_scope=key(&[s.config.0,logs.seal()].concat());
    let nav_scope=key(&[s.config.0.as_slice(),logs.main_binding().as_slice()].concat());
    Ok((NavImage{base:Image{repository:s.repository,tree:s.tree,safeguards:branch_scope,index_image:key(&raw_index),catalog,commit:Some(commit)},tags,other,raw_head,logs,nav_scope},contents))
}
struct NavDestination<'a>{inner:Destination<'a>,bundle:fs::File,path:PathBuf,tags:Vec<Tag>}
impl RestoreTarget for NavDestination<'_>{
    fn identity(&self)->TxResult<(Key,Key)>{UnbornRestoreTarget::identity(&self.inner)}
    fn bundle_sink(&mut self)->TxResult<&mut dyn Write>{Ok(&mut self.bundle)}
    fn import_history(&mut self,head_ref:&[u8],head_oid:&[u8],refs:&[bm::RefState])->TxResult<()>{
        if refs.len()!=2||head_ref.is_empty()||refs.iter().any(|r|r.oid!=head_oid){return Err(Error::Unsupported);}
        self.bundle.sync_all().map_err(|_|Error::Unverified)?;let p=self.path.to_str().ok_or(Error::Invalid)?;
        let n=self.inner.native;let s=&self.inner.source.root;let c=&self.inner.cancel;
        tx(n.run(s,&["bundle","verify",p],None,c))?;let b=tx(n.run(s,&["bundle","unbundle",p],None,c))?;
        let actual=std::str::from_utf8(&b).map_err(|_|Error::Unverified)?;let mut rows=actual.lines().collect::<Vec<_>>();rows.sort_unstable();
        let mut expected=Vec::new();for r in refs{let name=std::str::from_utf8(&r.name).map_err(|_|Error::Invalid)?;let o=std::str::from_utf8(&r.oid).map_err(|_|Error::Invalid)?;
            if !name.strip_prefix("refs/heads/").is_some_and(leaf){return Err(Error::Invalid);}expected.push((name.to_owned(),o.to_owned()));}
        for t in &self.tags{expected.push((format!("refs/tags/{}",t.name),t.oid.clone()));}
        let mut lines=expected.iter().map(|(r,o)|format!("{o} {r}")).collect::<Vec<_>>();lines.sort();
        if rows!=lines.iter().map(String::as_str).collect::<Vec<_>>(){return Err(Error::Unverified);}
        for (r,o) in expected{tx(n.run(s,&["-c","core.logAllRefUpdates=false","update-ref",&r,&o,""],None,c))?;}
        let head=std::str::from_utf8(head_ref).map_err(|_|Error::Invalid)?;
        if !head.strip_prefix("refs/heads/").is_some_and(leaf){return Err(Error::Invalid);}
        if head!="refs/heads/main"{tx(n.run(s,&["-c","core.logAllRefUpdates=false","symbolic-ref","HEAD",head],None,c))?;}Ok(())
    }
    fn add_index(&mut self,e:&IndexEntry,b:&[u8])->TxResult<()>{UnbornRestoreTarget::add_index(&mut self.inner,e,b)}
    fn create_worktree(&mut self,e:&WorktreeEntry,b:Option<&[u8]>)->TxResult<()>{UnbornRestoreTarget::create_worktree(&mut self.inner,e,b)}
    fn read_back(self)->TxResult<it::Image>{
        let n=self.inner.native;let s=&self.inner.source;let c=&self.inner.cancel;let (nav,b)=tx(observe(n,s,c))?;
        if nav.tags!=self.tags{return Err(Error::Unverified);}let i=nav.base;
        tx(n.run(&s.root,&["fsck","--full","--strict"],None,c))?;
        let index=b.get(&i.catalog.index[0].blob.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        let live=b.get(&i.catalog.worktree[0].content.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        let head=tx(n.run(&s.root,&["show","HEAD:draft.txt"],None,c))?;
        Ok(it::Image{repository:i.repository,tree:i.tree,safeguards:i.safeguards,index_image:i.index_image,format:s.format,platform:Platform::Unix,
            head_ref:i.catalog.head_ref,head_oid:i.catalog.head_oid,refs:i.catalog.refs,index:i.catalog.index,files:i.catalog.worktree,path:FILE.as_bytes().to_vec(),
            head_blob:Blob::Regular{mode:0o100644,bytes:head},index_blob:Blob::Regular{mode:0o100644,bytes:index},live_blob:Blob::Regular{mode:0o100644,bytes:live}})
    }
}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Op{Light=1,Annotated=2,Switch=3,Detach=4}
impl Op{
    fn from(v:i32,tag:bool)->Result<Self>{let o=match v{1=>Self::Light,2=>Self::Annotated,3=>Self::Switch,4=>Self::Detach,_=>return Err(invalid())};if o.is_tag()!=tag{return Err(invalid());}Ok(o)}
    fn is_tag(self)->bool{matches!(self,Self::Light|Self::Annotated)}
    fn paths(self)->(&'static str,&'static str,&'static str){match self{
        Self::Light=>("tag-light-vault","tag-light-restored","tag-light-enrollment"),
        Self::Annotated=>("tag-annotated-vault","tag-annotated-restored","tag-annotated-enrollment"),
        Self::Switch=>("switch-vault","switch-restored","switch-enrollment"),
        Self::Detach=>("detach-vault","detach-restored","detach-enrollment")}}
}
#[derive(Clone)]
struct Receipt{op:Op,progress:bool,repo:Key,tree:Key,plan:Key,before:Key,expected:Key,archive:Key,raw:Key,tags_before:Vec<u8>,head_before:Vec<u8>}
const MAGIC:&[u8]=b"GDON\x02";
const PROGRESS_MAGIC:&[u8]=b"GDON\x03";
impl Receipt{
    fn encode(&self)->Vec<u8>{let mut b=if self.progress{PROGRESS_MAGIC}else{MAGIC}.to_vec();b.push(self.op as u8);for k in [self.repo,self.tree,self.plan,self.before,self.expected,self.archive,self.raw]{b.extend(k.0);}b.extend((self.tags_before.len() as u32).to_be_bytes());b.extend(&self.tags_before);b.extend(&self.head_before);b}
    fn decode(b:&[u8])->Result<Self>{
        let (b,progress)=if let Some(v)=b.strip_prefix(PROGRESS_MAGIC){(v,true)}else{(b.strip_prefix(MAGIC).ok_or_else(unverified)?,false)};
        if b.len()<1+7*32+4+57||b.len()>2112{return Err(unverified());}
        let op=Op::from(b[0] as i32,b[0]<=2)?;let mut k=b[1..225].chunks_exact(32);let mut get=||k.next().and_then(|b|b.try_into().ok()).map(Key).ok_or_else(unverified);
        let n=u32::from_be_bytes(b[225..229].try_into().map_err(|_|unverified())?) as usize;if n==0||b.len()!=229+n+57{return Err(unverified());}
        if progress&&op.is_tag(){return Err(unverified());}
        Ok(Self{op,progress,repo:get()?,tree:get()?,plan:get()?,before:get()?,expected:get()?,archive:get()?,raw:get()?,tags_before:b[229..229+n].to_vec(),head_before:b[229+n..].to_vec()})
    }
    // Fixed, independently verifiable immutable phase records. No arbitrary
    // text, PID, command, percentage, token, or mutable filename.
    fn phase_record(&self,receipt:RecordSpec,task:i64,phase:u8)->(RecordSpec,Vec<u8>){
        let mut id=b"gitdock-owned-nav-progress-v1".to_vec();id.extend(receipt.digest.0);id.extend(task.to_be_bytes());id.push(phase);
        let mut b=id.clone();b.extend(self.plan.0);b.extend(self.repo.0);b.extend(self.tree.0);b.extend(self.before.0);b.extend(self.expected.0);b.extend(self.archive.0);b.extend(self.raw.0);
        (spec(Kind::Receipt,key(&id),&b),b)
    }
    fn publish_phase(&self,store:&Store,receipt:RecordSpec,task:i64,phase:u8,c:&Cancel)->Result<()>{
        let (spec,b)=self.phase_record(receipt,task,phase);
        store.publish(spec,Cursor::new(b),||*c.borrow()).map_err(|_|unverified())?;
        store.read(spec,||*c.borrow()).map_err(|_|unverified())?;Ok(())
    }
    fn phase_observed(&self,store:&Store,receipt:RecordSpec,task:i64,c:&Cancel)->u32{
        // A missing or invalid record cannot establish any later phase.
        (1u8..=3).take_while(|&phase|store.read(self.phase_record(receipt,task,phase).0,||*c.borrow()).is_ok()).count() as u32
    }
    fn confirmation(&self)->Confirmation{let (objects,index)=it::resource_keys(self.repo,self.tree);
        // Existing v1 ledger Intent::Branch means shared local ref mutation.
        // The typed op and receipt distinguish tag vs branch; no schema
        // weakening or migration, and checkout uses its dedicated intent.
        Confirmation{plan:self.plan,dedup:key(&self.encode()),fingerprint:self.before,repository:self.repo,
            intent:if self.op.is_tag(){TaskIntent::Branch}else{TaskIntent::Checkout},resources:vec![objects,index,fc::reference_resource(self.repo)]}}
    fn before_matches(&self,i:&NavImage)->Result<bool>{Ok(i.base.repository==self.repo&&i.base.tree==self.tree&&i.fingerprint().map_err(map)?==self.before&&i.logs.head_binding()==self.head_before)}
    fn matches(&self,i:&NavImage)->Result<bool>{
        let logs=if self.op.is_tag(){i.logs.head_binding()==self.head_before}else{i.logs.head_matches_after(&self.head_before,&i.main_oid()?)};
        Ok(i.base.repository==self.repo&&i.base.tree==self.tree&&i.fingerprint().map_err(map)?==self.expected&&logs)
    }
    fn verify(&self,store:&Store,records:Records,raw:RecordSpec,c:&Cancel)->Result<()>{
        let b=read_raw(store,raw,c).map_err(map)?;if key(&b)!=self.raw||b.len()<12||!b.starts_with(b"DIRC"){return Err(unverified());}
        let mut bytes=Vec::new();store.read(records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut bytes).map_err(|_|unverified())?;
        if bytes!=self.encode(){return Err(unverified());}
        let a=Archive::open(store.read(records.backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        a.manifest().check_binding(&self.repo.0,&self.plan.0,&self.before.0).map_err(|e|map(e.into()))?;
        if a.manifest().version!=1||a.manifest().bundle.is_none()||Key(a.initial_report().manifest_digest)!=self.archive{return Err(unverified());}Ok(())
    }
    fn compare(&self,i:&NavImage,published:bool)->Result<Outcome>{
        if i.base.repository!=self.repo||i.base.tree!=self.tree{return Err(unverified());}
        let seen=i.fingerprint().map_err(map)?;let mut b=self.encode();b.extend(seen.0);b.extend(i.logs.head_binding());b.extend(i.logs.main_binding());
        if self.matches(i)?{return Ok(Outcome::Completed(key(&b)));}if published||!self.before_matches(i)?{return Ok(Outcome::Partial(key(&b)));}Ok(Outcome::Unknown)
    }
}
fn load(root:&Path,e:&Enrollment,op:Op,c:&Cancel)->Result<(Store,Ledger,StageRecords,Receipt,Task)>{
    let (v,_,name)=op.paths();let rec=StageRecords::open(root,e,name)?;let v=root.join(v);
    let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
    let l=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;
    let mut b=Vec::new();store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
    let r=Receipt::decode(&b)?;if r.op!=op{return Err(unverified());}
    let t=l.lookup_plan(r.repo,r.plan).map_err(|_|unverified())?.ok_or_else(unverified)?;
    if l.verify_identity(t.id,&r.confirmation()).map_err(|_|unverified())?!=t{return Err(unverified());}
    r.verify(&store,rec.records,rec.raw,c)?;Ok((store,l,rec,r,t))
}
fn owned_anchor(root:&Path,c:&Cancel)->Result<(Enrollment,Native,Vec<Store>,br::Receipt)>{
    // Validate the original physical enrollment before any dynamic HEAD
    // read; never follow an unverified root or alternate source.
    let e=Enrollment::open_structure(root)?;let (e,n,first,_,_)=first_anchor_enrolled(root,e,c)?;locks(&e.source)?;
    let (stage,_)=stage_anchor(root,&e,c)?;let (born,_)=born_anchor(root,&e,c)?;
    let (created,_)=branch_anchor_for(root,&e,false,c)?;let (renamed,r)=branch_anchor_for(root,&e,true,c)?;
    Ok((e,n,vec![first,stage,born,created,renamed],r))
}
fn anchor_tags(root:&Path,e:&Enrollment,i:&NavImage,c:&Cancel,anchors:&mut Vec<Store>)->Result<bool>{
    let mut matches=false;
    for op in [Op::Light,Op::Annotated]{
        if i.tags.iter().any(|t|t.annotated==(op==Op::Annotated)){
            let (s,_l,_rec,r,t)=load(root,e,op,c)?;if t.state!=State::Completed{return Err(unverified());}
            matches|=r.matches(i)?;anchors.push(s);
        }
    }Ok(matches)
}
pub struct NavSession{id:String,op:Op,native:Native,source:Source,_anchors:Vec<Store>,store:Store,ledger:Option<Ledger>,records:Records,raw_record:RecordSpec,
    receipt:Receipt,name:String,target:String,object:String,other:String,annotation:Option<Vec<u8>>,challenge:[u8;32],generation:u64,task:Option<i64>,progress_observer:NavProgressObserver}
fn nav_status(id:String,r:&Receipt,t:Task,n:&Native,s:&Source,store:&Store,records:Records,raw:RecordSpec,c:&Cancel)->Result<pb::OwnedNavStatus>{
    r.verify(store,records,raw,c)?;let state=status(id.clone(),r.plan,t,String::new());let mut result=pb::OwnedNavStatus{workspace_id:id,operation:r.op as i32,plan_id:state.plan_id,task_id:t.id,sequence:t.sequence,state:state.state,..Default::default()};
    if t.state==State::Completed{let i=observe(n,s,c)?.0;if !r.matches(&i)?{return Err(unverified());}
        result.verified_target_oid=i.main_oid()?;
        if r.op.is_tag(){let t=i.tags.iter().find(|t|t.annotated==(r.op==Op::Annotated)).ok_or_else(unverified)?;result.verified_name=t.name.clone();result.verified_object_oid=t.oid.clone();}
        else{result.verified_head_ref=String::from_utf8(i.base.catalog.head_ref).map_err(|_|unverified())?;result.detached=result.verified_head_ref.is_empty();}
    }Ok(result)
}
fn progress_value(id:&str,r:&Receipt,receipt:RecordSpec,t:Task,phase:u32,active:bool,current:Option<pb::OwnedNavStatus>)->pb::OwnedNavProgress{
    let recorded=status(id.to_owned(),r.plan,t,String::new()).state;
    // An active process-local observation may report the actual ledger state;
    // after restart only independently reverified completed state is exposed.
    let observed=if current.is_some()||active{recorded}else{pb::FirstCommitTaskState::Unknown as i32};
    pb::OwnedNavProgress{workspace_id:id.into(),operation:r.op as i32,plan_id:r.plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),
        task_id:t.id,sequence:t.sequence,recorded_state:recorded,observed_state:observed,durable_phase:phase,
        active_observer:active,native_currently_live:false,readback_fresh:current.is_some()&&!active,verified_readback:current,execution_authorized:false}
}
impl NavSession{
    pub fn progress_observer(&self,q:&pb::OwnedNavConfirmRequest,generation:u64)->Option<NavProgressObserver>{
        if self.receipt.progress&&q.operation==self.op as i32&&q.workspace_id==self.id&&generation==self.generation&&q.explicitly_confirmed&&
           q.plan_id==self.receipt.plan.0&&q.receipt_digest==self.records.receipt.digest.0&&q.challenge==self.challenge{
            Some(self.progress_observer.clone())
        }else{None}
    }
    pub fn selected_progress(&self,q:&pb::OwnedNavProgressQuery)->Option<Result<pb::OwnedNavProgress>>{
        if !self.receipt.progress{return None;}
        Some(self.progress_observer.read(q).map(|mut v|{v.active_observer=false;if v.verified_readback.is_none(){v.observed_state=pb::FirstCommitTaskState::Unknown as i32;}v}))
    }
    pub async fn progress(q:pb::OwnedNavProgressQuery,c:Cancel)->Result<pb::OwnedNavProgress>{
        if !cfg!(target_os="linux"){return Err(unverified());}
        tokio::task::spawn_blocking(move||{
            Native::check_pin()?;let op=Op::from(q.operation,false)?;
            if !name_valid(&q.workspace_id)||q.plan_id.len()!=32||q.receipt_digest.len()!=32||q.task_id<0{return Err(invalid());}
            let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));
            // Do not require absent native locks merely to report unresolved
            // historical state. No native child or reconciliation in this branch.
            let e=Enrollment::open_structure(&root)?;
            let (store,_ledger,rec,r,t)=load(&root,&e,op,&c)?;
            if !r.progress||q.plan_id!=r.plan.0||q.receipt_digest!=rec.records.receipt.digest.0||
               (q.task_id!=0&&q.task_id!=t.id){return Err(unverified());}
            let phase=r.phase_observed(&store,rec.records.receipt,t.id,&c);
            if *c.borrow(){return Err(failure(pb::ErrorCode::Canceled,"查询已取消"));}
            let current=if t.state==State::Completed&&phase==3{
                let n=Native{exe:root.join("pinned-git"),home:root.join("home")};
                n.attest()?;locks(&e.source)?;
                Some(nav_status(q.workspace_id.clone(),&r,t,&n,&e.source,&store,rec.records,rec.raw,&c)?)
            }else{None};
            Ok(progress_value(&q.workspace_id,&r,rec.records.receipt,t,phase,false,current))
        }).await.map_err(|_|unverified())?
    }
    pub async fn prepare(q:pb::OwnedNavPlanRequest,generation:u64,c:Cancel,tag:bool)->Result<(pb::OwnedNavPlan,Self)>{
        tokio::task::spawn_blocking(move||Self::prepare_sync(q,generation,c,tag)).await.map_err(|_|unverified())?
    }
    fn prepare_sync(q:pb::OwnedNavPlanRequest,generation:u64,c:Cancel,tag:bool)->Result<(pb::OwnedNavPlan,Self)>{
        Native::check_pin()?;let op=Op::from(q.operation,tag)?;
        if generation==0||!name_valid(&q.workspace_id)||!leaf(&q.name)||!q.explicit_scoped||q.durable_progress&&(tag||!cfg!(target_os="linux")){return Err(invalid());}
        if op==Op::Annotated{crate::commit_review::validate_message(&q.message)?;}else if !q.message.is_empty(){return Err(invalid());}
        let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,mut anchors,branch)=owned_anchor(&root,&c)?;
        let (initial,mut contents)=observe(&n,&e.source,&c)?;let target=initial.main_oid()?;
        if initial.base.catalog.head_ref.is_empty(){return Err(unverified());}
        let tags_current=anchor_tags(&root,&e,&initial,&c,&mut anchors)?;
        if op==Op::Switch||op.is_tag(){
            if initial.raw_head!=b"ref: refs/heads/main\n"||
                !branch.matches_completed(&br::Observation{image:initial.copy().base,target:initial.base.commit.clone().ok_or_else(unverified)?}).map_err(map)?||
                !initial.tags.is_empty()&&!tags_current{return Err(unverified());}
        }
        if op==Op::Detach{let (s,_l,_rec,r,t)=load(&root,&e,Op::Switch,&c)?;if t.state!=State::Completed||!r.matches(&initial)?||(r.progress&&(!q.durable_progress||r.phase_observed(&s,spec(Kind::Receipt,r.plan,&r.encode()),t.id,&c)!=3)){return Err(unverified());}anchors.push(s);}
        if op.is_tag()&&initial.tags.iter().any(|t|t.name.eq_ignore_ascii_case(&q.name)||t.annotated==(op==Op::Annotated)){return Err(invalid());}
        if op==Op::Switch&&q.name!=initial.other{return Err(invalid());}
        if op==Op::Detach&&(initial.raw_head!=format!("ref: refs/heads/{}\n",initial.other).as_bytes()||!initial.tags.iter().any(|t|t.name==q.name&&t.target==target)){return Err(invalid());}
        let (v,d,enroll)=op.paths();let vault=root.join(v);make_dir(&vault)?;let dest=root.join(d);
        let bundle_path=vault.join("source.bundle");let p=bundle_path.to_str().ok_or_else(unverified)?;
        let mut names=initial.base.catalog.refs.iter().map(|r|String::from_utf8(r.name.clone()).map_err(|_|unverified())).collect::<Result<Vec<_>>>()?;
        names.extend(initial.tags.iter().map(|t|format!("refs/tags/{}",t.name)));let mut args=vec!["bundle","create",p];args.extend(names.iter().map(String::as_str));
        n.run(&e.source.root,&args,None,&c)?;let bundle=regular(&bundle_path,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
        // Candidate annotation is made in private independent storage. All
        // original refs/objects are imported before mktag validates target.
        let mut expected=initial.copy();let mut annotation=None;let mut object=target.clone();
        if op.is_tag(){
            if initial.tags.iter().any(|t|t.name.eq_ignore_ascii_case(&q.name)||t.annotated==(op==Op::Annotated)){return Err(invalid());}
            if op==Op::Annotated{
                let cand=root.join("tag-annotated-candidate");n.init(&cand,e.source.format,&c)?;
                n.run(&cand,&["bundle","verify",p],None,&c)?;n.run(&cand,&["bundle","unbundle",p],None,&c)?;
                let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|unverified())?.as_secs();
                let mut msg=q.message.clone();if !msg.ends_with('\n'){msg.push('\n');}
                let b=format!("object {target}\ntype commit\ntag {}\ntagger {AUTHOR} {time} +0000\n\n{msg}",q.name).into_bytes();
                object=line(n.run(&cand,&["mktag"],Some(&b),&c)?)?;
                if n.run(&cand,&["cat-file","tag",&object],None,&c)?!=b{return Err(unverified());}annotation=Some(b);
            }
            expected.tags.push(Tag{name:q.name.clone(),oid:object.clone(),target:target.clone(),annotated:op==Op::Annotated,payload:annotation.as_deref().map(key).unwrap_or(Key([0;32]))});
            expected.tags.sort_by(|a,b|a.name.cmp(&b.name));
        }else if op==Op::Switch{
            if q.name!=initial.other{return Err(invalid());}expected.base.catalog.head_ref=format!("refs/heads/{}",q.name).into_bytes();expected.raw_head=format!("ref: refs/heads/{}\n",q.name).into_bytes();
        }else{
            if initial.raw_head!=format!("ref: refs/heads/{}\n",initial.other).as_bytes(){return Err(unverified());}
            object=initial.tags.iter().find(|t|t.name==q.name&&t.target==target).ok_or_else(invalid)?.oid.clone();
            expected.base.catalog.head_ref.clear();expected.raw_head=format!("{target}\n").into_bytes();
        }
        let before=initial.fingerprint().map_err(map)?;let after=expected.fingerprint().map_err(map)?;
        let head_before=initial.logs.head_binding();let mut plan_data=if q.durable_progress{b"gitdock-owned-nav-plan-v3".to_vec()}else{b"gitdock-owned-nav-plan-v2".to_vec()};plan_data.push(op as u8);plan_data.extend(before.0);plan_data.extend(after.0);plan_data.extend(&head_before);let plan=key(&plan_data);
        let mut manifest=initial.base.catalog.clone();manifest.repository_key=initial.base.repository.0.to_vec();manifest.plan_key=plan.0.to_vec();manifest.fingerprint=before.0.to_vec();manifest.bundle=Some(content(&bundle));
        let mut a=Cursor::new(Vec::new());let report=write_archive(&mut a,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let store=Store::create(&vault,&[&e.source.root]).map_err(|_|unverified())?;let a=a.into_inner();let backup=spec(Kind::Backup,plan,&a);store.publish(backup,Cursor::new(a),||*c.borrow()).map_err(|_|unverified())?;
        let raw_record=publish_raw(&store,plan,&e.source,&initial.base,&c)?;
        let raw=read_raw(&store,raw_record,&c).map_err(map)?;if key(&raw)!=initial.base.index_image{return Err(unverified());}
        let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
            tx(n.init(&dest,fmt,&c))?;let path=vault.join("restore.bundle");let bundle=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
            Ok(NavDestination{inner:Destination{source:tx(Source::enroll(dest.clone(),fmt))?,native:&n,cancel:c.clone()},bundle,path,tags:initial.tags.clone()})
        },||*c.borrow()).map_err(map)?;
        let restored=Source::enroll(dest.clone(),e.source.format)?;let observed=observe(&n,&restored,&c)?.0;
        if proof.image().catalog()!=initial.base.catalog||observed.base.catalog!=initial.base.catalog||observed.tags!=initial.tags||
            observed.raw_head!=initial.raw_head||observed.base.commit!=initial.base.commit||observed.base.repository==initial.base.repository{return Err(unverified());}
        let archive=Key(a.verify(||*c.borrow()).map_err(|e|map(e.into()))?.manifest_digest);
        let r=Receipt{op,progress:q.durable_progress,repo:initial.base.repository,tree:initial.base.tree,plan,before,expected:after,archive,raw:initial.base.index_image,tags_before:tag_bytes(&initial.tags),head_before};
        let b=r.encode();let receipt=spec(Kind::Receipt,plan,&b);store.publish(receipt,Cursor::new(b),||*c.borrow()).map_err(|_|unverified())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;let records=Records{backup,receipt};
        StageRecords{registration:store.registration(),records,raw:raw_record}.save(&root,&e,enroll)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|unverified())?;
        if !r.before_matches(&observe(&n,&e.source,&c)?.0)?{return Err(unverified());}
        let response=pb::OwnedNavPlan{workspace_id:q.workspace_id.clone(),operation:op as i32,name:q.name.clone(),target_oid:target.clone(),object_oid:object.clone(),
            previous_head_ref:String::from_utf8(initial.base.catalog.head_ref.clone()).map_err(|_|unverified())?,plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),
            challenge:challenge.to_vec(),independently_restored:true,same_commit_no_worktree_write:true,unsigned:true,durable_progress:q.durable_progress};
        Ok((response,Self{id:q.workspace_id,op,native:n,source:e.source,_anchors:anchors,store,ledger:Some(ledger),records,raw_record,receipt:r,
            name:q.name,target,object,other:initial.other,annotation,challenge,generation,task:None,progress_observer:NavProgressObserver::default()}))
    }
    pub async fn confirm(self,q:pb::OwnedNavConfirmRequest,generation:u64,c:Cancel,tag:bool)->(Result<pb::OwnedNavStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=s.confirm_sync(q,generation,c,tag);(result,s)}).await.expect("owned navigation stopped; never replay")
    }
    fn confirm_sync(&mut self,q:pb::OwnedNavConfirmRequest,generation:u64,c:Cancel,tag:bool)->Result<pb::OwnedNavStatus>{
        if Op::from(q.operation,tag)?!=self.op||q.workspace_id!=self.id||generation!=self.generation||!q.explicitly_confirmed||
            q.plan_id!=self.receipt.plan.0||q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge{return Err(invalid());}
        let mut l=self.ledger.take().ok_or_else(unverified)?;
        let result=(||{
            self.receipt.verify(&self.store,self.records,self.raw_record,&c)?;
            if let Some(id)=self.task{
                let t=l.get(id).map_err(|_|unverified())?;
                if self.receipt.progress&&t.state==State::Completed&&self.receipt.phase_observed(&self.store,self.records.receipt,t.id,&c)!=3{return Err(unverified());}
                return nav_status(self.id.clone(),&self.receipt,t,&self.native,&self.source,&self.store,self.records,self.raw_record,&c);
            }
            let submission=l.submit(&self.receipt.confirmation()).map_err(|_|unverified())?;self.task=Some(submission.task.id);
            let t=if let Some(ticket)=submission.ticket{
                let running=l.claim(ticket).map_err(|_|unverified())?;
                let outcome=(||->Result<Outcome>{
                    let claimed=if self.receipt.progress{Some(l.current_claim(&running).map_err(|_|unverified())?)}else{None};
                    if let Some(claimed)=claimed{
                        self.receipt.publish_phase(&self.store,self.records.receipt,claimed.id,1,&c)?;
                        self.progress_observer.publish(progress_value(&self.id,&self.receipt,self.records.receipt,claimed,1,true,None))?;
                    }
                    if *c.borrow()||l.current_claim(&running).map_err(|_|unverified())?.state!=State::Running{return Ok(Outcome::Canceled(key(b"owned-nav-canceled")));}
                    let lease=IndexLease::acquire(&self.source.root).map_err(map)?;
                    self.receipt.verify(&self.store,self.records,self.raw_record,&c)?;
                    if !self.receipt.before_matches(&observe(&self.native,&self.source,&c)?.0)?{return Err(unverified());}
                    if let Some(b)=&self.annotation{
                        if line(self.native.run(&self.source.root,&["mktag"],Some(b),&c)?)?!=self.object||
                            self.native.run(&self.source.root,&["cat-file","tag",&self.object],None,&c)?!=*b{return Ok(Outcome::Unknown);}
                    }
                    self.native.attest()?;let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|unverified())?;
                    let published=rt.block_on(async{
                        let p=match self.op{
                            Op::Light|Op::Annotated=>PreparedNavigation::tag(&self.source.root,&self.native.exe,&self.target,&self.other,&self.name,&self.object,&lease).await,
                            Op::Switch=>PreparedNavigation::switch(&self.source.root,&self.native.exe,&self.target,&self.other,&lease).await,
                            Op::Detach=>PreparedNavigation::detach(&self.source.root,&self.native.exe,&self.target,&self.other,&self.name,&self.object,&lease).await,
                        };
                        let Ok(mut p)=p else{return Publication::Unknown;};
                        if let Some(claimed)=claimed{
                            #[cfg(target_os="linux")]
                            {
                                if p.observe_prepared_child().is_err()||
                                   self.receipt.publish_phase(&self.store,self.records.receipt,claimed.id,2,&c).is_err()||
                                   self.progress_observer.publish(progress_value(&self.id,&self.receipt,self.records.receipt,claimed,2,true,None)).is_err(){
                                    p.abort().await;return Publication::Unknown;
                                }
                            }
                            #[cfg(not(target_os="linux"))]
                            {p.abort().await;return Publication::Unknown;}
                        }
                        let n=self.native.clone();let src=self.source.clone();let cancel=c.clone();let before=self.receipt.before;
                        let before_head=self.receipt.head_before.clone();
                        let fresh=tokio::task::spawn_blocking(move||observe(&n,&src,&cancel).ok().and_then(|(i,_)|i.fingerprint().ok().map(|f|(f,i.logs.head_binding())))).await.ok().flatten();
                        if fresh!=Some((before,before_head))||*c.borrow(){p.abort().await;return Publication::Unknown;}p.commit().await
                    });
                    drop(lease);if self.native.attest().is_err(){return Ok(Outcome::Unknown);}
                    match published{Publication::Published=>{
                        let actual=self.receipt.compare(&observe(&self.native,&self.source,&c)?.0,true)?;
                        if let Some(claimed)=claimed{if matches!(&actual,Outcome::Completed(_)){
                            self.receipt.publish_phase(&self.store,self.records.receipt,claimed.id,3,&c)?;
                        }}
                        Ok(actual)
                    },_=>Ok(Outcome::Unknown)}
                })().unwrap_or(Outcome::Unknown);
                l.record_outcome(running,outcome).map_err(|_|unverified())?
            }else{submission.task};
            let mut result=nav_status(self.id.clone(),&self.receipt,t,&self.native,&self.source,&self.store,self.records,self.raw_record,&c);
            if self.receipt.progress{
                let phase=self.receipt.phase_observed(&self.store,self.records.receipt,t.id,&c);
                if t.state==State::Completed&&phase!=3{result=Err(unverified());}
                let current=result.as_ref().ok().filter(|v|v.state==pb::FirstCommitTaskState::Completed as i32&&phase==3).cloned();
                self.progress_observer.publish(progress_value(&self.id,&self.receipt,self.records.receipt,t,phase,false,current))?;
            }
            result
        })();self.ledger=Some(l);result
    }
    pub async fn recover(q:pb::OwnedNavRecoverRequest,c:Cancel,tag:bool)->Result<pb::OwnedNavStatus>{
        tokio::task::spawn_blocking(move||{
            Native::check_pin()?;let op=Op::from(q.operation,tag)?;if !name_valid(&q.workspace_id){return Err(invalid());}
            let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,_anchors,_branch)=owned_anchor(&root,&c)?;
            let (store,mut l,rec,r,mut t)=load(&root,&e,op,&c)?;
            if r.progress{return Err(failure(pb::ErrorCode::Unsupported,"使用精确只读进度回执；不重新执行或调和"));}
            if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
                let outcome=r.compare(&observe(&n,&e.source,&c)?.0,false)?;
                if !matches!((&t.state,&outcome),(State::Unknown,Outcome::Unknown)|(State::Partial,Outcome::Unknown|Outcome::Partial(_))){
                    t=l.reconcile_after_verification(t,outcome).map_err(|_|unverified())?;
                }
            }
            nav_status(q.workspace_id,&r,t,&n,&e.source,&store,rec.records,rec.raw,&c)
        }).await.map_err(|_|unverified())?
    }
}
