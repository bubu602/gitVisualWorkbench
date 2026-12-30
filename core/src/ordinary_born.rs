// Actual ordinary born commit: an explicit bounded current-main transaction,
// never an app-owned rehearsal and never a general ordinary repository writer.
use super::*;
use crate::{born_commit as bc,index_transaction::{self as it,RestoreTarget},first_commit_cli::{BornUpdate,PreparedStash},selection::Blob};
const BORN_FOUR_PREFIX:&str="gitdock-ordinary-born-four-";
const BORN_PREFIX:&str="gitdock-ordinary-born-";
const AMEND_PREFIX:&str="gitdock-ordinary-amend-";
const STASH_PREFIX:&str="gitdock-ordinary-stash-";
#[derive(Clone,Copy,PartialEq,Eq)]
enum Profile{Born,BornFour,Amend,Stash}
fn stash_denied()->pb::Failure{failure(pb::ErrorCode::Unsupported,"仅支持受信任直接 Linux 当前 main 的首次贮藏，已暂存跟踪修改与全部工作文件原始字节一致；不清理未暂存或未跟踪文件")}
fn profile(p:Profile)->(&'static str,&'static [u8]){match p{Profile::Born=>(BORN_PREFIX,b"GDOB\x01"),Profile::BornFour=>(BORN_FOUR_PREFIX,b"GDOB\x02"),Profile::Amend=>(AMEND_PREFIX,b"GDOA\x01"),Profile::Stash=>(STASH_PREFIX,b"GDOS\x01")}}
fn stash_message(raw:&[u8])->Result<&str>{
    let split=raw.windows(2).position(|x|x==b"\n\n").ok_or_else(bad)?;
    let message=std::str::from_utf8(&raw[split+2..]).map_err(|_|od())?;
    if !message.starts_with("On main: ")||message.len()>300||message.bytes().any(|b|b<32||b==127)||message.as_bytes().windows(2).any(|b|b==b"  "){return Err(od());}Ok(message)
}
fn stash_candidate(n:&Native,path:&Path,old:&CommitStamp,oid:&str,c:&Cancel)->Result<(CommitStamp,Vec<u8>,CommitStamp,Vec<u8>)>{
    let raw=n.run(path,&["cat-file","commit",oid],None,c)?;
    let candidate=stamp(n,path,oid,c)?;let message=stash_message(&raw)?;
    if line(n.run(path,&["hash-object","-t","commit","--stdin"],Some(&raw),c)?)?!=oid{return Err(bad());}
    let mut header=raw.split(|b|*b==b'\n');header.next();header.next();
    let index_oid=std::str::from_utf8(header.next().and_then(|v|v.strip_prefix(b"parent ")).ok_or_else(bad)?).map_err(|_|bad())?;
    if index_oid.len()!=old.oid.len()||!index_oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(od());}
    let index_raw=n.run(path,&["cat-file","commit",index_oid],None,c)?;let index=stamp(n,path,index_oid,c)?;
    if line(n.run(path,&["hash-object","-t","commit","--stdin"],Some(&index_raw),c)?)?!=index_oid{return Err(bad());}
    bc::verify_stash(&raw,&candidate,&index_raw,&index,old,message.as_bytes()).map_err(map)?;
    Ok((candidate,raw,index,index_raw))
}
pub(super) fn observed_stash(n:&Native,s:&OrdinarySource,old:&CommitStamp,oid:&str,catalog:&Manifest,c:&Cancel)->Result<(CommitStamp,CommitStamp)>{
    let (candidate,raw,index,_)=stash_candidate(n,&s.root,old,oid,c)?;
    let tree=std::str::from_utf8(&candidate.tree_oid).map_err(|_|bad())?;
    if catalog.index.len()!=catalog.worktree.len()||n.run(&s.root,&["ls-tree","-r","-z",tree],None,c)?!=native_tree_lines(&catalog.index)?||
        !catalog.index.iter().zip(&catalog.worktree).all(|(i,w)|i.path_key==w.path_key&&i.blob==w.content&&i.mode==(0o100000|w.mode)){return Err(od());}
    let log=regular(&s.root.join(".git/logs/refs/stash"),1024)?;
    let row=log.strip_suffix(b"\n").ok_or_else(bad)?;
    if row.contains(&b'\n'){return Err(bad());}
    let prefix=format!("{} {oid} ","0".repeat(oid.len()));
    let body=row.strip_prefix(prefix.as_bytes()).ok_or_else(bad)?;
    let tab=body.iter().position(|b|*b==b'\t').ok_or_else(bad)?;
    if &body[tab+1..]!=stash_message(&raw)?.as_bytes(){return Err(bad());}
    // Native identity matches the stash commit's explicit committer;
    // timestamp may legitimately differ between review and confirmation.
    let identity=body[..tab].iter().rposition(|b|*b==b'>').ok_or_else(bad)?;
    let commit_identity=raw.split(|b|*b==b'\n').find_map(|l|l.strip_prefix(b"committer ")).ok_or_else(bad)?;
    let end=commit_identity.iter().rposition(|b|*b==b'>').ok_or_else(bad)?;
    if body[..=identity]!=commit_identity[..=end]||n.run(&s.root,&["reflog","show","--format=%H","refs/stash"],None,c)?!=format!("{oid}\n").as_bytes(){return Err(bad());}
    Ok((candidate,index))
}
struct HeadEntry{file:String,mode:u32,oid:String}
fn head_entries(n:&Native,source:&OrdinarySource,old:&CommitStamp,c:&Cancel)->Result<Vec<HeadEntry>>{
    let tree=std::str::from_utf8(&old.tree_oid).map_err(|_|bad())?;
    let raw=n.run(&source.root,&["ls-tree","-r","-z",tree],None,c)?;
    let mut result=Vec::new();let body=raw.strip_suffix(b"\0").ok_or_else(bad)?;
    for row in body.split(|b|*b==0){
        let row_text=std::str::from_utf8(row).map_err(|_|od())?;let (header,file)=row_text.split_once('\t').ok_or_else(od)?;
        let v=header.split_ascii_whitespace().collect::<Vec<_>>();
        if v.len()!=3||v[1]!="blob"||!member_name(file,true)||v[2].len()!=old.oid.len()||!v[2].bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(od());}
        let mode=u32::from_str_radix(v[0],8).map_err(|_|od())?;
        let size=line(n.run(&source.root,&["cat-file","-s",v[2]],None,c)?)?.parse::<usize>().map_err(|_|od())?;if size>MAX_TEXT{return Err(od());}
        let member=source.members.get(result.len()).ok_or_else(od)?;
        let expected_mode=if source.extra.is_some()&&member.file==".gitignore"&&member.mode==0o600{0o100644}else{0o100000|member.mode};
        if file!=member.file||mode!=expected_mode{return Err(od());}
        result.push(HeadEntry{file:file.into(),mode,oid:v[2].into()});
    }
    if result.len()!=source.members.len(){return Err(od());}Ok(result)
}
fn select_born_source(repo:&pb::Repository,identity:[(u64,u64);3],c:&Cancel)->Result<OrdinarySource>{
    if repo.head_oid.is_empty()||repo.head_ref!="refs/heads/main"||repo.git_dir!=repo.common_dir||
        Path::new(&repo.git_dir)!=Path::new(&repo.root).join(".git"){return Err(od());}
    let p=crate::enrollment_preflight::preflight(pb::EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()},repo.clone(),identity,"refs/heads/main".into(),c)?;
    if !p.structural_candidate||!p.index_present{return Err(od());}
    let raw=regular(&Path::new(&repo.git_dir).join("index"),RAW_CAP)?;
    let names=parse_bounded_index(&raw,format(&repo.object_format)?,true,true)?.into_iter().map(|e|e.file).collect();
    OrdinarySource::enroll_born(repo,identity,names,c)
}
// The only new authorization profile is the immediate follow-on to a
// completed GDOF04 receipt on this same physical tree. Never infer enrollment
// from a matching directory name, a guessed first commit or a current rule.
struct FourAnchor{kept:Member,kept_content:bm::ContentRef,rule:Member,rule_content:bm::ContentRef}
fn select_born_four(repo:&pb::Repository,identity:[(u64,u64);3],id:&str,c:&Cancel)->Result<(OrdinarySource,FourAnchor)>{
    if !name_valid(id)||repo.head_oid.is_empty()||repo.head_ref!="refs/heads/main"{return Err(od());}
    let root=root_dir()?.join(format!("{ORD_PREFIX}{id}"));private_dir(&root)?;
    let (prior,reg,plan,records,raw_record)=read_first_enrollment(&root,repo,identity,true,true)?;
    let extra=prior.extra.as_ref().ok_or_else(bad)?;
    let names=prior.members.iter().map(|m|m.file.clone()).collect::<Vec<_>>();
    let source=OrdinarySource::enroll_born_four(repo,identity,names,extra.file.clone(),c)?;
    if source.repository!=prior.repository||source.tree!=prior.tree||source.objects!=prior.objects||source.heads!=prior.heads||source.config!=prior.config||source.mnt!=prior.mnt{return Err(bad());}
    let rule=prior.members.iter().find(|m|m.file==".gitignore").ok_or_else(bad)?;
    let current_rule=source.members.iter().find(|m|m.file==".gitignore").ok_or_else(bad)?;
    let current_extra=source.extra.as_ref().ok_or_else(bad)?;
    if current_rule.identity!=rule.identity||current_rule.mode!=rule.mode||current_extra.identity!=extra.identity||current_extra.mode!=extra.mode{return Err(bad());}
    let vault=root.join("vault");let store=Store::open(&vault,&[&source.root],reg).map_err(|_|bad())?;
    let ledger=Ledger::open_private(&vault.join("tasks.sqlite")).map_err(|_|bad())?;
    let mut receipt_bytes=Vec::new();store.read(records.receipt,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut receipt_bytes).map_err(|_|bad())?;
    let (receipt,task)=fc::Receipt::load_record(&ledger,&receipt_bytes).map_err(map)?;
    if receipt.plan_key()!=plan||task.state!=State::Completed{return Err(bad());}
    receipt.recheck_backup(store.read(records.backup,||*c.borrow()).map_err(|_|bad())?,||*c.borrow()).map_err(map)?;
    let mut archive=Archive::open(store.read(records.backup,||*c.borrow()).map_err(|_|bad())?,||*c.borrow()).map_err(|e|map(e.into()))?;
    archive.verify(||*c.borrow()).map_err(|e|map(e.into()))?;
    let mut original=archive.manifest().clone();let mut raw=Vec::new();store.read(raw_record,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut raw).map_err(|_|bad())?;
    if key(&raw)!=prior.raw||original.index.len()!=3||original.worktree.len()!=4||original.version!=UNBORN_VERSION{return Err(bad());}
    // The completed original receipt contains exact before/after fingerprints,
    // not a returned commit string. Reconstruct its ORIGINAL logical image,
    // using the actual observed current root commit and stored original index
    // digest and physical safeguards; no reconstruction of missing objects.
    let n=Native{exe:root.join("pinned-git"),home:root.join("home")};n.attest()?;
    let current=stamp(&n,&source.root,&repo.head_oid,c)?;
    if current.parents!=0||n.run(&source.root,&["ls-tree","-r","-z",std::str::from_utf8(&current.tree_oid).map_err(|_|bad())?],None,c)?!=native_tree_lines(&original.index)?{return Err(bad());}
    original.repository_key.clear();original.plan_key.clear();original.fingerprint.clear();
    original.version=1;original.head_oid=current.oid.clone();original.target_oid=current.oid.clone();original.refs=vec![bm::RefState{name:original.head_ref.clone(),oid:current.oid.clone()}];
    let old_image=Image{repository:prior.repository,tree:prior.tree,safeguards:key(&source_safeguard(&prior)),index_image:prior.raw,catalog:original,commit:Some(current)};
    if !receipt.matches_completed_image(&old_image).map_err(map)?{return Err(bad());}
    let find=|m:&Member|->Result<bm::ContentRef>{let w=old_image.catalog.worktree.iter().find(|w|w.path_key==m.file.as_bytes()).ok_or_else(bad)?;if w.mode!=m.mode{return Err(bad());}w.content.clone().ok_or_else(bad)};
    let anchor=FourAnchor{kept:extra.clone(),kept_content:find(extra)?,rule:rule.clone(),rule_content:find(rule)?};
    if content(&source.member_bytes(current_extra,c)?)!=anchor.kept_content||content(&source.member_bytes(current_rule,c)?)!=anchor.rule_content{return Err(bad());}
    Ok((source,anchor))
}
fn verify_four_anchor(i:&Image,anchor:&FourAnchor)->Result<()>{
    for (m,r) in [(&anchor.kept,&anchor.kept_content),(&anchor.rule,&anchor.rule_content)]{
        let w=i.catalog.worktree.iter().find(|w|w.path_key==m.file.as_bytes()).ok_or_else(bad)?;
        if w.mode!=m.mode||w.content.as_ref()!=Some(r){return Err(bad());}
    }
    Ok(())
}
struct OrdinaryBornDestination<'a>{inner:OrdinaryDestination<'a>,bundle:fs::File,bundle_path:PathBuf}
impl RestoreTarget for OrdinaryBornDestination<'_>{
    fn identity(&self)->TxResult<(Key,Key)>{UnbornRestoreTarget::identity(&self.inner)}
    fn bundle_sink(&mut self)->TxResult<&mut dyn Write>{Ok(&mut self.bundle)}
    fn import_history(&mut self,head_ref:&[u8],head_oid:&[u8],refs:&[bm::RefState])->TxResult<()>{
        if head_ref!=b"refs/heads/main"||refs.len()!=1||refs[0].name!=head_ref||refs[0].oid!=head_oid{return Err(Error::Unsupported);}
        self.bundle.sync_all().map_err(|_|Error::Unverified)?;
        let p=self.bundle_path.to_str().ok_or(Error::Invalid)?;let root=&self.inner.root;let n=self.inner.n;let c=&self.inner.c;
        tx(n.run(root,&["bundle","verify",p],None,c))?;
        if tx(n.run(root,&["bundle","unbundle",p],None,c))?!=[head_oid,b" refs/heads/main\n"].concat(){return Err(Error::Unverified);}
        let oid=std::str::from_utf8(head_oid).map_err(|_|Error::Invalid)?;
        tx(n.run(root,&["update-ref","refs/heads/main",oid,""],None,c))?;Ok(())
    }
    fn add_index(&mut self,e:&IndexEntry,b:&[u8])->TxResult<()>{UnbornRestoreTarget::add_index(&mut self.inner,e,b)}
    fn create_worktree(&mut self,e:&WorktreeEntry,b:Option<&[u8]>)->TxResult<()>{UnbornRestoreTarget::create_worktree(&mut self.inner,e,b)}
    fn read_back(self)->TxResult<it::Image>{
        let root=&self.inner.root;let g=root.join(".git");let n=self.inner.n;let c=&self.inner.c;
        let md=fs::symlink_metadata(root).map_err(|_|Error::Unverified)?;let gm=fs::symlink_metadata(&g).map_err(|_|Error::Unverified)?;
        let oid=tx(line(tx(n.run(root,&["rev-parse","--verify","HEAD^{commit}"],None,c))?))?;
        let repo=pb::Repository{root:root.to_string_lossy().into_owned(),git_dir:g.to_string_lossy().into_owned(),common_dir:g.to_string_lossy().into_owned(),
            tree_id:g.to_string_lossy().into_owned(),object_format:format_text(self.inner.fmt).into(),head_ref:"refs/heads/main".into(),head_oid:oid.clone(),
            branches:vec![pb::Branch{name:"refs/heads/main".into(),oid}],..Default::default()};
        let identity=[(md.dev(),md.ino()),(gm.dev(),gm.ino()),(gm.dev(),gm.ino())];
        let s=tx(if let Some(extra)=self.inner.extra{OrdinarySource::enroll_born_four(&repo,identity,self.inner.names.clone(),extra,c)}else{OrdinarySource::enroll_born(&repo,identity,self.inner.names.clone(),c)})?;
        let (i,contents,_)=tx(ordinary_observe(n,&s,false,c))?;
        let old=i.commit.as_ref().ok_or(Error::Unverified)?;
        let entries=tx(head_entries(n,&s,old,c))?;
        let index=&i.catalog.index[0];let live=i.catalog.worktree.iter().find(|w|w.path_key==index.path_key).ok_or(Error::Unverified)?;let first=&entries[0];
        let head=tx(n.run(root,&["cat-file","blob",&first.oid],None,c))?;
        let staged=contents.get(&index.blob.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        let live_data=contents.get(&live.content.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        tx(n.run(root,&["fsck","--full","--strict"],None,c))?;
        Ok(it::Image{repository:i.repository,tree:i.tree,safeguards:i.safeguards,index_image:i.index_image,format:s.format,platform:Platform::Unix,
            path:index.path_key.clone(),head_blob:Blob::Regular{mode:first.mode,bytes:head},index_blob:Blob::Regular{mode:index.mode,bytes:staged},
            live_blob:Blob::Regular{mode:if s.extra.is_some()&&live.path_key==b".gitignore"&&live.mode==0o600{0o100644}else{0o100000|live.mode},bytes:live_data},head_ref:i.catalog.head_ref,head_oid:i.catalog.head_oid,refs:i.catalog.refs,index:i.catalog.index,files:i.catalog.worktree})
    }
}
pub struct OrdinaryBornSession{
    id:String,n:Native,source:OrdinarySource,old:CommitStamp,candidate:CommitStamp,raw:Vec<u8>,old_raw:Option<Vec<u8>>,stash:bool,pack:Vec<u8>,author_name:String,author_email:String,
    prepared:Option<bc::Prepared>,receipt:bc::Receipt,store:Store,ledger:Option<Ledger>,records:Records,raw_record:RecordSpec,challenge:[u8;32],generation:u64,task:Option<i64>
}
impl OrdinaryBornSession{
    pub async fn prepare(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,q,generation,Profile::Born,None,c)).await.map_err(|_|bad())?
    }
    pub async fn prepare_amend(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryAmendPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        if !q.explicitly_rewrite_message||!q.explicitly_preserve_index||!q.explicitly_not_shared{return Err(od());}
        let q=pb::OrdinaryBornPlanRequest{tree_id:q.tree_id,expected_old_oid:q.expected_old_oid,changed_path_keys:Vec::new(),author_name:q.author_name,author_email:q.author_email,message:q.message,explicitly_all_staged_changes:false,explicitly_private_backup:q.explicitly_private_backup,explicitly_preserve_live:q.explicitly_preserve_live};
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,q,generation,Profile::Amend,None,c)).await.map_err(|_|bad())?
    }
    pub async fn prepare_stash(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryStashKeepPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        if !q.explicitly_keep_index||!q.explicitly_first_stash||!q.explicitly_staged_only||q.include_untracked{return Err(stash_denied());}
        let q=pb::OrdinaryBornPlanRequest{tree_id:q.tree_id,expected_old_oid:q.expected_old_oid,changed_path_keys:Vec::new(),author_name:q.author_name,author_email:q.author_email,message:q.message,explicitly_all_staged_changes:false,explicitly_private_backup:q.explicitly_private_backup,explicitly_preserve_live:true};
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,q,generation,Profile::Stash,None,c)).await.map_err(|_|bad())?
    }
    pub async fn prepare_four(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornFourPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        let plan=q.plan.ok_or_else(od)?;if q.tree_id!=plan.tree_id||!q.explicitly_preserve_fourth{return Err(od());}
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,plan,generation,Profile::BornFour,Some(q.first_four_vault_id),c)).await.map_err(|_|bad())?
    }
    fn prepare_sync(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornPlanRequest,generation:u64,mode:Profile,first_four:Option<String>,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        let amend=mode==Profile::Amend;let stash=mode==Profile::Stash;
        Native::check_pin()?;if generation==0||q.tree_id!=repo.tree_id||q.expected_old_oid!=repo.head_oid||q.explicitly_all_staged_changes!=matches!(mode,Profile::Born|Profile::BornFour)||
            !q.explicitly_private_backup||!q.explicitly_preserve_live{return Err(od());}
        crate::commit_review::validate_message(&q.message)?;let author=author(&q.author_name,&q.author_email)?;
        let selected=if amend||stash{Vec::new()}else{selected_names(q.changed_path_keys,true)?};
        if stash&&(q.message.len()>256||q.message.trim()!=q.message||q.message.starts_with('-')||q.message.bytes().any(|b|b<32||b==127)||q.message.as_bytes().windows(2).any(|b|b==b"  ")){return Err(failure(pb::ErrorCode::InvalidRequest,"贮藏说明须为精确单行且不含连续空格；原生引用日志会折叠这些空格"));}
        let (prefix,magic)=profile(mode);
        let (source,anchor)=if mode==Profile::BornFour{
            let (s,a)=select_born_four(&repo,identity,first_four.as_deref().ok_or_else(od)?,&c)?;(s,Some(a))
        }else{(select_born_source(&repo,identity,&c)?,None)};
        let temp=tempfile::Builder::new().prefix(prefix).rand_bytes(16).permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_dir()?).map_err(|_|bad())?;
        let root=temp.path().canonicalize().map_err(|_|bad())?;private_dir(&root)?;
        if root.starts_with(&source.root)||source.root.starts_with(&root){return Err(od());}
        let id=root.file_name().and_then(|n|n.to_str()).and_then(|n|n.strip_prefix(prefix)).ok_or_else(bad)?.to_owned();
        if !name_valid(&id){return Err(bad());}
        let n=Native::install(&exe,&root)?;
        let (initial,mut contents,raw_index,_)=ordinary_observe_profile(&n,&source,false,stash,&c)?;
        if let Some(a)=&anchor{verify_four_anchor(&initial,a)?;}
        if stash{absent(&source.root.join(".git/refs/stash"))?;absent(&source.root.join(".git/logs/refs/stash"))?;}
        let old=initial.commit.clone().ok_or_else(bad)?;let old_oid=String::from_utf8(old.oid.clone()).map_err(|_|bad())?;
        if old_oid!=q.expected_old_oid{return Err(bad());}
        let heads=head_entries(&n,&source,&old,&c)?;
        let changed=heads.iter().zip(&initial.catalog.index).filter_map(|(h,i)|if h.oid.as_bytes()!=i.oid{Some(h.file.clone())}else{None}).collect::<Vec<_>>();
        if !amend&&!stash&&(changed.is_empty()||changed!=selected){return Err(od());}
        if mode==Profile::BornFour&&changed.iter().any(|name|name==".gitignore"){return Err(od());}
        if stash{
            if !initial.catalog.index.iter().zip(&initial.catalog.worktree).all(|(i,w)|i.path_key==w.path_key&&i.blob==w.content&&i.mode==(0o100000|w.mode)){return Err(stash_denied());}
            if changed.is_empty(){return Err(failure(pb::ErrorCode::Unsupported,"没有可保存的已暂存修改；未创建贮藏"));}
        }
        let candidate_path=root.join("candidate");let restored=root.join("independent-restore");let vault=root.join("vault");make_dir(&vault)?;
        let bundle_path=vault.join("source.bundle");let bp=bundle_path.to_str().ok_or_else(bad)?;
        n.run(&source.root,&["bundle","create",bp,"refs/heads/main"],None,&c)?;
        let bundle=regular(&bundle_path,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
        n.init(&candidate_path,source.format,&c)?;
        n.run(&candidate_path,&["bundle","verify",bp],None,&c)?;
        if n.run(&candidate_path,&["bundle","unbundle",bp],None,&c)?!=format!("{old_oid} refs/heads/main\n").as_bytes(){return Err(bad());}
        n.run(&candidate_path,&["update-ref","refs/heads/main",&old_oid,""],None,&c)?;
        if stamp(&n,&candidate_path,&old_oid,&c)?!=old{return Err(bad());}
        for e in &initial.catalog.index{
            let data=contents.get(&e.blob.as_ref().ok_or_else(bad)?.digest).ok_or_else(bad)?;
            let oid=line(n.run(&candidate_path,&["hash-object","-w","--stdin"],Some(data),&c)?)?;
            if oid.as_bytes()!=e.oid{return Err(bad());}
        }
        write_new_sync(&candidate_path.join(".git/index"),&raw_index)?;
        if n.run(&candidate_path,&["ls-files","--stage","-z"],None,&c)?!=native_index_lines(&initial.catalog.index)?{return Err(bad());}
        let staged_tree=line(n.run(&candidate_path,&["write-tree"],None,&c)?)?;
        if (!amend&&staged_tree.as_bytes()==old.tree_oid)||n.run(&candidate_path,&["ls-tree","-r","-z",&staged_tree],None,&c)?!=native_tree_lines(&initial.catalog.index)?{return Err(od());}
        let (tree,next,raw,old_raw,candidate,stash_index)=if stash{
            for (i,w) in initial.catalog.index.iter().zip(&initial.catalog.worktree){
                let name=std::str::from_utf8(&i.path_key).map_err(|_|bad())?;let data=contents.get(&w.content.as_ref().ok_or_else(bad)?.digest).ok_or_else(bad)?;
                let path=candidate_path.join(name);let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(w.mode).open(&path).map_err(|_|bad())?;
                f.write_all(data).and_then(|_|f.sync_all()).map_err(|_|bad())?;fs::set_permissions(&path,fs::Permissions::from_mode(w.mode)).map_err(|_|bad())?;
            }
            let name=format!("user.name={}",q.author_name);let email=format!("user.email={}",q.author_email);
            let next=line(n.run(&candidate_path,&["-c",&name,"-c",&email,"stash","create",&q.message],None,&c)?)?;
            let (candidate,raw,index,index_raw)=stash_candidate(&n,&candidate_path,&old,&next,&c)?;
            let expected=format!("On main: {}",q.message);
            if candidate.tree_oid!=staged_tree.as_bytes()||stash_message(&raw)?!=expected{return Err(bad());}
            for object in [&raw,&index_raw]{
                for header in ["author","committer"]{
                    let prefix=format!("{header} {author} ");
                    if !object.split(|b|*b==b'\n').take_while(|l|!l.is_empty()).any(|l|l.starts_with(prefix.as_bytes())){return Err(bad());}
                }
            }
            (staged_tree.clone(),next,raw,None,candidate,Some((index,index_raw)))
        }else{
        let (tree,parent,old_raw)=if amend{
            let raw=n.run(&candidate_path,&["cat-file","commit",&old_oid],None,&c)?;
            let parents=bc::amend_parents(&raw,&old).map_err(map)?;
            (String::from_utf8(old.tree_oid.clone()).map_err(|_|bad())?,String::from_utf8(parents).map_err(|_|bad())?,Some(raw))
        }else{(staged_tree.clone(),format!("parent {old_oid}\n"),None)};
        let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|bad())?.as_secs();
        let author_header=if let Some(raw)=&old_raw{bc::amend_author(raw,&old).map_err(map)?.to_owned()}else{format!("author {author} {time} +0000")};
        let raw=format!("tree {tree}\n{parent}{author_header}\ncommitter {author} {time} +0000\n\n{}",q.message).into_bytes();
        let next=line(n.run(&candidate_path,&["hash-object","-w","-t","commit","--stdin"],Some(&raw),&c)?)?;
        if n.run(&candidate_path,&["cat-file","commit",&next],None,&c)?!=raw{return Err(bad());}
        let candidate=stamp(&n,&candidate_path,&next,&c)?;
        if amend&&!absent_amend_object(&n,&source,&next,&c)?{return Err(od());}
            (tree,next,raw,old_raw,candidate,None)
        };
        // Existing complete old DAG is independently restored above. Export
        // only new reachable objects; no thin pack or arbitrary input.
        let pack=n.run(&candidate_path,&["pack-objects","--stdout","--revs"],Some(format!("{next}\n^{old_oid}\n").as_bytes()),&c)?;
        let review=if let Some((index,index_raw))=&stash_index{bc::Review::prepare_stash(&initial,staged_tree.as_bytes(),candidate.clone(),&raw,index,index_raw,stash_message(&raw)?.as_bytes())}
            else if let Some(old_raw)=&old_raw{bc::Review::prepare_amend(&initial,&q.message,staged_tree.as_bytes(),candidate.clone(),&raw,old_raw)}
            else{bc::Review::prepare(&initial,&q.message,staged_tree.as_bytes(),candidate.clone(),&raw)}.map_err(map)?;
        let manifest=review.manifest(&initial,content(&bundle)).map_err(map)?;let plan=review.plan_key();
        let mut a=Cursor::new(Vec::new());let report=write_archive(&mut a,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing exact history/index/live content")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let store=Store::create(&vault,&[&source.root,&candidate_path]).map_err(|_|bad())?;let a=a.into_inner();
        let backup=spec(Kind::Backup,plan,&a);store.publish(backup,Cursor::new(a),||*c.borrow()).map_err(|_|bad())?;
        let raw_record=raw_spec(plan,&raw_index);store.publish(raw_record,Cursor::new(raw_index.clone()),||*c.borrow()).map_err(|_|bad())?;
        let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|bad())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let names=source.members.iter().map(|m|m.file.clone()).collect::<Vec<_>>();
        let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
            tx(n.init(&restored,fmt,&c))?;let path=vault.join("restore.bundle");
            let b=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
            Ok(OrdinaryBornDestination{inner:OrdinaryDestination{n:&n,root:restored.clone(),names:names.clone(),multi:true,extra:source.extra.as_ref().map(|m|m.file.clone()),fmt,c:c.clone()},bundle:b,bundle_path:path})
        },||*c.borrow()).map_err(map)?;
        let restored_stamp=stamp(&n,&restored,&old_oid,&c)?;let restored_tree=line(n.run(&restored,&["write-tree"],None,&c)?)?;
        let prepared=review.verify(&initial,&proof,&restored_stamp,restored_tree.as_bytes(),&mut a,||*c.borrow()).map_err(map)?;
        let receipt=prepared.receipt().clone();receipt.verify_raw_index(&raw_index).map_err(map)?;
        let bytes=receipt.encode();let stored=spec(Kind::Receipt,plan,&bytes);store.publish(stored,Cursor::new(bytes),||*c.borrow()).map_err(|_|bad())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|bad())?;
        let mut enrolled=magic.to_vec();for k in [dir_key(&root)?,source.repository,source.tree,source.objects,source.heads,source.config,source.raw,store.registration(),plan]{enrolled.extend(k.0);}
        for r in [backup,stored,raw_record]{enrolled.extend(r.id.0);enrolled.extend(r.len.to_be_bytes());enrolled.extend(r.digest.0);}
        enrolled.push(source.members.len() as u8);
        for m in &source.members{enrolled.extend((m.file.len() as u16).to_be_bytes());enrolled.extend(m.file.as_bytes());enrolled.extend(m.identity.0.to_be_bytes());enrolled.extend(m.identity.1.to_be_bytes());enrolled.extend(m.mode.to_be_bytes());}
        if let Some(m)=&source.extra{enrolled.extend((m.file.len() as u16).to_be_bytes());enrolled.extend(m.file.as_bytes());enrolled.extend(m.identity.0.to_be_bytes());enrolled.extend(m.identity.1.to_be_bytes());enrolled.extend(m.mode.to_be_bytes());}
        enrolled.extend(source.mnt.to_be_bytes());enrolled.extend(source.index_identity.0.to_be_bytes());enrolled.extend(source.index_identity.1.to_be_bytes());enrolled.extend(source.index_mode.to_be_bytes());
        write_new_sync(&root.join("enrollment"),&enrolled)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|bad())?;
        if ordinary_observe_profile(&n,&source,false,stash,&c)?.0.fingerprint().map_err(map)?!=initial.fingerprint().map_err(map)?{return Err(bad());}
        fs::File::open(&root).and_then(|f|f.sync_all()).map_err(|_|bad())?;fs::File::open(root.parent().ok_or_else(bad)?).and_then(|f|f.sync_all()).map_err(|_|bad())?;
        if temp.into_path()!=root{return Err(bad());}
        let members=initial.catalog.index.iter().map(|i|{let w=initial.catalog.worktree.iter().find(|w|w.path_key==i.path_key).ok_or_else(bad)?;
            let staged=i.blob.as_ref().ok_or_else(bad)?;let live=w.content.as_ref().ok_or_else(bad)?;
            Ok(pb::OrdinaryFirstMember{path_key:i.path_key.clone(),staged_oid:String::from_utf8(i.oid.clone()).map_err(|_|bad())?,staged_bytes:staged.length,live_bytes:live.length,live_differs:staged.digest!=live.digest})
        }).collect::<Result<Vec<_>>>()?;
        let amend_parent_oids=if let Some(old_raw)=&old_raw{
            let p=bc::amend_parents(old_raw,&old).map_err(map)?;
            if p.is_empty(){Vec::new()}else{vec![String::from_utf8(p[7..p.len()-1].to_vec()).map_err(|_|bad())?]}
        }else{Vec::new()};
        let amend_preserved_author_header=if let Some(raw)=&old_raw{bc::amend_author(raw,&old).map_err(map)?.to_owned()}else{String::new()};
        let p=pb::OrdinaryBornPlan{tree_id:q.tree_id,vault_id:id.clone(),plan_id:plan.0.to_vec(),receipt_digest:stored.digest.0.to_vec(),challenge:challenge.to_vec(),
            candidate_oid:next,tree_oid:tree,expected_old_oid:old_oid,author,message:q.message,amend_preserved_author_header,raw_index_digest:source.raw.0.to_vec(),
            independently_restored:true,source_unchanged:true,publication_authorized:true,members,amend_original_tree_oid:if amend{String::from_utf8(old.tree_oid.clone()).map_err(|_|bad())?}else{String::new()},amend_preserved_parent_oids:amend_parent_oids,amend_preserves_index:amend,stash_index_oid:if let Some((index,_))=&stash_index{String::from_utf8(index.oid.clone()).map_err(|_|bad())?}else{String::new()},stash_keeps_index:stash,changed_path_keys:if amend{Vec::new()}else{changed.into_iter().map(String::into_bytes).collect()},exact_fourth_verified:source.extra.is_some(),kept_path:source.extra.as_ref().map(|m|m.file.as_bytes().to_vec()).unwrap_or_default(),kept_mode:source.extra.as_ref().map(|m|m.mode).unwrap_or_default(),kept_bytes:source.extra.as_ref().and_then(|m|initial.catalog.worktree.iter().find(|w|w.path_key==m.file.as_bytes())).and_then(|w|w.content.as_ref()).map(|r|r.length).unwrap_or_default()};
        Ok((p,Self{id,n,source,old,candidate,raw,old_raw,stash,pack,author_name:q.author_name,author_email:q.author_email,prepared:Some(prepared),receipt,store,ledger:Some(ledger),
            records:Records{backup,receipt:stored},raw_record,challenge,generation,task:None}))
    }
}
fn born_raw(store:&Store,raw:RecordSpec,source:&OrdinarySource,c:&Cancel)->TxResult<Vec<u8>>{
    verify_raw(store,raw,source,c)?;
    let mut bytes=Vec::new();store.read(raw,||*c.borrow()).map_err(|_|Error::Unverified)?.read_to_end(&mut bytes).map_err(|_|Error::Unverified)?;Ok(bytes)
}
fn absent_amend_object(n:&Native,s:&OrdinarySource,oid:&str,c:&Cancel)->Result<bool>{
    Ok(n.run(&s.root,&["cat-file","--batch-check"],Some(format!("{oid}\n").as_bytes()),c)?==format!("{oid} missing\n").as_bytes())
}
struct BornPublisher<'a>{s:&'a OrdinaryBornSession,lease:IndexLease,c:Cancel,before:Key}
impl bc::LockedBornCommit for BornPublisher<'_>{
    fn observe(&self)->TxResult<Image>{Ok(tx(ordinary_observe_profile(&self.s.n,&self.s.source,true,self.s.stash,&self.c))?.0)}
    fn verify_backup(&self,r:&bc::Receipt)->TxResult<bc::CheckedBackup>{r.recheck_backup(self.s.store.read(self.s.records.backup,||*self.c.borrow()).map_err(|_|Error::Unverified)?,||*self.c.borrow())}
    fn verify_raw_index(&self,r:&bc::Receipt)->TxResult<()>{r.verify_raw_index(&born_raw(&self.s.store,self.s.raw_record,&self.s.source,&self.c)?)}
    fn prepare(&mut self,old:&CommitStamp,candidate:&CommitStamp)->TxResult<()>{
        if old!=&self.s.old||candidate!=&self.s.candidate||self.observe()?.fingerprint()?!=self.before{return Err(Error::Stale);}Ok(())
    }
    fn publish(self)->Publication{
        let s=self.s;let c=&self.c;
        let Ok(initial)=self.observe()else{return Publication::Rejected;};
        if *c.borrow()||initial.fingerprint()!=Ok(self.before)||s.n.attest().is_err(){return Publication::Rejected;}
        let Ok(oid)=std::str::from_utf8(&s.candidate.oid)else{return Publication::Unknown;};
        if s.old_raw.is_some()&&!matches!(absent_amend_object(&s.n,&s.source,oid,c),Ok(true)){return Publication::Rejected;}
        if s.n.run(&s.source.root,&["unpack-objects"],Some(&s.pack),c).is_err(){return Publication::Unknown;}
        if s.old_raw.is_some()&&s.n.run(&s.source.root,&["cat-file","commit",oid],None,c).ok().as_ref()!=Some(&s.raw){return Publication::Unknown;}
        let Ok(tree)=std::str::from_utf8(&s.candidate.tree_oid)else{return Publication::Unknown;};
        if stamp(&s.n,&s.source.root,oid,c).ok().as_ref()!=Some(&s.candidate){return Publication::Unknown;}
        let (Ok(expected),Ok(staged))=(s.n.run(&s.source.root,&["ls-tree","-r","-z",tree],None,c),s.n.run(&s.source.root,&["ls-files","--stage","-z"],None,c))else{return Publication::Unknown;};
        let tree_correct=if let Some(old_raw)=&s.old_raw{
            bc::verify_amend(old_raw,&s.old,&s.raw,&s.candidate).is_ok()&&
                s.n.run(&s.source.root,&["ls-tree","-r","-z",std::str::from_utf8(&s.old.tree_oid).unwrap_or("")],None,c).ok().as_ref()==Some(&expected)
        }else{native_tree_lines(&initial.catalog.index).ok()==Some(expected)};
        if !tree_correct||native_index_lines(&initial.catalog.index).ok()!=Some(staged){return Publication::Unknown;}
        if s.stash&&stash_candidate(&s.n,&s.source.root,&s.old,oid,c).ok().as_ref().map(|v|&v.0)!=Some(&s.candidate){return Publication::Unknown;}
        if self.observe().and_then(|i|i.fingerprint())!=Ok(self.before)||*c.borrow()||s.n.attest().is_err(){return Publication::Unknown;}
        let rt=match tokio::runtime::Builder::new_current_thread().enable_all().build(){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let result=rt.block_on(async{
            if s.stash{
                let Ok(old)=std::str::from_utf8(&s.old.oid)else{return Publication::Unknown;};
                let Ok(msg)=stash_message(&s.raw)else{return Publication::Unknown;};
                let Ok(p)=PreparedStash::pin(&s.source.root,&s.n.exe,old,oid,&s.author_name,&s.author_email,msg,&self.lease).await else{return Publication::Unknown;};
                let n=s.n.clone();let source=s.source.clone();let cancel=c.clone();let before=self.before;
                let fresh=tokio::task::spawn_blocking(move||ordinary_observe_profile(&n,&source,true,true,&cancel).ok().and_then(|(i,_,_,_)|i.fingerprint().ok())).await.ok().flatten();
                if fresh!=Some(before)||*c.borrow()||s.n.attest().is_err()||p.verify().is_err()||self.verify_backup(&s.receipt).is_err()||self.verify_raw_index(&s.receipt).is_err(){p.abort().await;return Publication::Unknown;}
                return p.commit().await;
            }

            let pin=if let Some(old_raw)=&s.old_raw{BornUpdate::pin_amend(&s.source.root,&s.n.exe,"main",&s.old,&s.candidate,&s.raw,old_raw,&self.lease)}
                else{BornUpdate::pin(&s.source.root,&s.n.exe,"main",&s.old,&s.candidate,&s.raw,&self.lease)};
            let Ok(pin)=pin.and_then(|p|p.explicit_reflog_identity(&s.author_name,&s.author_email))else{return Publication::Unknown;};
            let Ok(p)=pin.prepare().await else{return Publication::Unknown;};
            let n=s.n.clone();let source=s.source.clone();let cancel=c.clone();let before=self.before;
            let fresh=tokio::task::spawn_blocking(move||ordinary_observe(&n,&source,true,&cancel).ok().and_then(|(i,_,_)|i.fingerprint().ok())).await.ok().flatten();
            if fresh!=Some(before)||*c.borrow()||s.n.attest().is_err()||p.verify_locks().is_err()||self.verify_backup(&s.receipt).is_err()||self.verify_raw_index(&s.receipt).is_err(){p.abort().await;return Publication::Unknown;}
            p.commit().await
        });
        if s.n.attest().is_err(){Publication::Unknown}else{result}
    }
}
struct BornRecovered<'a>{n:&'a Native,s:&'a OrdinarySource,store:&'a Store,records:Records,raw:RecordSpec,stash:bool,c:Cancel}
impl bc::RecoveryGuard for BornRecovered<'_>{
    fn verify_backup(&self,r:&bc::Receipt)->TxResult<bc::CheckedBackup>{r.recheck_backup(self.store.read(self.records.backup,||*self.c.borrow()).map_err(|_|Error::Unverified)?,||*self.c.borrow())}
    fn verify_raw_index(&self,r:&bc::Receipt)->TxResult<()>{r.verify_raw_index(&born_raw(self.store,self.raw,self.s,&self.c)?)}
    fn observe_after_stop(&self,_:Task)->TxResult<Image>{Ok(tx(ordinary_observe_profile(self.n,self.s,false,self.stash,&self.c))?.0)}
}
fn born_status(id:String,r:&bc::Receipt,t:Task,store:&Store,records:Records,raw:RecordSpec,n:&Native,s:&OrdinarySource,stash:bool,c:&Cancel)->Result<pb::OwnedFirstStatus>{
    let guard=BornRecovered{n,s,store,records,raw,stash,c:c.clone()};
    bc::RecoveryGuard::verify_raw_index(&guard,r).map_err(map)?;
    let oid=if t.state==State::Completed{
        bc::RecoveryGuard::verify_backup(&guard,r).map_err(map)?;
        let (i,_,_,stash_oid)=ordinary_observe_profile(n,s,false,stash,c)?;
        if !r.matches_completed(&i).map_err(map)?{return Err(bad());}
        if stash{stash_oid.ok_or_else(bad)?}else{String::from_utf8(i.catalog.head_oid).map_err(|_|bad())?}
    }else{String::new()};
    Ok(status(id,r.plan_key(),t,oid))
}
impl OrdinaryBornSession{
    pub fn is_amend(&self)->bool{self.old_raw.is_some()}
    pub fn is_stash(&self)->bool{self.stash}
    pub fn is_four(&self)->bool{self.source.extra.is_some()}
    pub async fn confirm(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
        self.confirm_scope(repo,identity,q,generation,false,c).await
    }
    pub async fn confirm_four(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
        self.confirm_scope(repo,identity,q,generation,true,c).await
    }
    async fn confirm_scope(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornConfirmRequest,generation:u64,four:bool,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let r=s.confirm_sync(repo,identity,q,generation,four,c);(r,s)}).await.expect("ordinary born worker stopped; no replay")
    }
    fn confirm_sync(&mut self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornConfirmRequest,generation:u64,four:bool,c:Cancel)->Result<pb::OwnedFirstStatus>{
        if four!=self.is_four()||generation!=self.generation||q.tree_id!=repo.tree_id||identity!=self.source.identity||Path::new(&repo.root)!=self.source.root||
            Path::new(&repo.git_dir)!=self.source.root.join(".git")||q.vault_id!=self.id||q.expected_old_oid.as_bytes()!=self.old.oid||
            q.plan_id!=self.receipt.plan_key().0||q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge||!q.explicitly_confirmed{return Err(od());}
        let mut ledger=self.ledger.take().ok_or_else(bad)?;
        let result=(||{
            if let Some(id)=self.task{return born_status(self.id.clone(),&self.receipt,ledger.get(id).map_err(|_|bad())?,&self.store,self.records,self.raw_record,&self.n,&self.source,self.stash,&c);}
            let prepared=self.prepared.take().ok_or_else(bad)?;
            let (initial,_,_,_)=ordinary_observe_profile(&self.n,&self.source,false,self.stash,&c)?;
            if initial.commit.as_ref()!=Some(&self.old){return Err(bad());}
            let raw=born_raw(&self.store,self.raw_record,&self.source,&c).map_err(map)?;
            let mut bytes=Vec::new();self.store.read(self.records.receipt,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut bytes).map_err(|_|bad())?;
            let (t,pending)=prepared.confirm(&mut ledger,&bytes,&raw).map_err(map)?;self.task=Some(t.id);
            let before=initial.fingerprint().map_err(map)?;
            let t=if let Some(p)=pending{p.claim(&mut ledger).map_err(map)?.execute(&mut ledger,
                ||Ok(BornPublisher{s:self,lease:IndexLease::acquire(&self.source.root)?,before,c:c.clone()}),
                ||Ok(tx(ordinary_observe_profile(&self.n,&self.source,false,self.stash,&c))?.0)).map_err(map)?}else{t};
            born_status(self.id.clone(),&self.receipt,t,&self.store,self.records,self.raw_record,&self.n,&self.source,self.stash,&c)
        })();self.ledger=Some(ledger);result
    }
    pub async fn recover(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{
        tokio::task::spawn_blocking(move||recover_born(repo,identity,q,Profile::Born,c)).await.map_err(|_|bad())?
    }
    pub async fn recover_four(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{tokio::task::spawn_blocking(move||recover_born(repo,identity,q,Profile::BornFour,c)).await.map_err(|_|bad())?}
    pub async fn recover_amend(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{
        tokio::task::spawn_blocking(move||recover_born(repo,identity,q,Profile::Amend,c)).await.map_err(|_|bad())?
    }
    pub async fn recover_stash(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{
        tokio::task::spawn_blocking(move||recover_born(repo,identity,q,Profile::Stash,c)).await.map_err(|_|bad())?
    }
}
fn recover_born(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,mode:Profile,c:Cancel)->Result<pb::OwnedFirstStatus>{
    let stash=mode==Profile::Stash;let (prefix,magic)=profile(mode);
    Native::check_pin()?;if !name_valid(&q.vault_id)||q.tree_id!=repo.tree_id||repo.bare||repo.shallow||!repo.sequence.is_empty()||
        repo.head_oid.is_empty()||repo.head_ref!="refs/heads/main"||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]||Path::new(&repo.git_dir)!=Path::new(&repo.root).join(".git"){return Err(od());}
    let root=root_dir()?.join(format!("{prefix}{}",q.vault_id));private_dir(&root)?;
    let e=regular(&root.join("enrollment"),2048)?;let e=e.strip_prefix(magic).ok_or_else(bad)?;
    if e.len()<9*32+3*72+1+2+48{return Err(bad());}
    let mut k=e[..9*32].chunks_exact(32);let mut get=||k.next().and_then(|b|b.try_into().ok()).map(Key).ok_or_else(bad);
    if get()?!=dir_key(&root)?{return Err(bad());}
    let repository=get()?;let tree=get()?;let objects=get()?;let heads=get()?;let config=get()?;let raw=get()?;let reg=get()?;let plan=get()?;
    let mut records=e[9*32..9*32+3*72].chunks_exact(72);let mut rec=|kind|->Result<RecordSpec>{
        let b=records.next().ok_or_else(bad)?;Ok(RecordSpec{kind,id:Key(b[..32].try_into().map_err(|_|bad())?),len:u64::from_be_bytes(b[32..40].try_into().map_err(|_|bad())?),digest:Key(b[40..].try_into().map_err(|_|bad())?)})
    };
    let backup=rec(Kind::Backup)?;let receipt=rec(Kind::Receipt)?;let raw_record=rec(Kind::Backup)?;
    if backup.id!=plan||receipt.id!=plan||raw_record.digest!=raw{return Err(bad());}
    let data=&e[9*32+3*72..];let count=*data.first().ok_or_else(bad)? as usize;let mut offset=1;
    if count==0||count>4||mode==Profile::BornFour&&count!=3{return Err(bad());}
    let mut members:Vec<Member>=Vec::new();
    for _ in 0..count{
        let len=u16::from_be_bytes(data.get(offset..offset+2).ok_or_else(bad)?.try_into().map_err(|_|bad())?) as usize;offset+=2;
        let file=String::from_utf8(data.get(offset..offset+len).ok_or_else(bad)?.to_vec()).map_err(|_|bad())?;offset+=len;
        if !member_name(&file,true)||members.last().is_some_and(|m|m.file>=file){return Err(od());}
        let r=data.get(offset..offset+20).ok_or_else(bad)?;offset+=20;
        let identity=(u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?));
        let mode=u32::from_be_bytes(r[16..20].try_into().map_err(|_|bad())?);members.push(Member{file,identity,mode});
    }
    let extra=if mode==Profile::BornFour{
        let len=u16::from_be_bytes(data.get(offset..offset+2).ok_or_else(bad)?.try_into().map_err(|_|bad())?) as usize;offset+=2;
        let file=String::from_utf8(data.get(offset..offset+len).ok_or_else(bad)?.to_vec()).map_err(|_|bad())?;offset+=len;
        if !leaf(&file)||members.iter().any(|m|m.file.eq_ignore_ascii_case(&file))||!members.iter().any(|m|m.file==".gitignore"){return Err(bad());}
        let r=data.get(offset..offset+20).ok_or_else(bad)?;offset+=20;let identity=(u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?));let mode=u32::from_be_bytes(r[16..20].try_into().map_err(|_|bad())?);Some(Member{file,identity,mode})
    }else{None};
    let r=data.get(offset..).ok_or_else(bad)?;if r.len()!=28{return Err(bad());}
    let mnt=u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?);let index_identity=(u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[16..24].try_into().map_err(|_|bad())?));let index_mode=u32::from_be_bytes(r[24..].try_into().map_err(|_|bad())?);
    let s=OrdinarySource{root:PathBuf::from(repo.root),identity,repository,tree,objects,heads,config,format:format(&repo.object_format)?,members,multi:true,born:true,extra,hook:None,index_identity,index_mode,mnt,raw};
    s.check(false,&c)?;let n=Native{exe:root.join("pinned-git"),home:root.join("home")};n.attest()?;
    let vault=root.join("vault");let store=Store::open(&vault,&[&s.root],reg).map_err(|_|bad())?;
    let mut ledger=Ledger::open_private(&vault.join("tasks.sqlite")).map_err(|_|bad())?;
    let mut bytes=Vec::new();store.read(receipt,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut bytes).map_err(|_|bad())?;
    let (r,mut t)=bc::Receipt::load_record(&ledger,&bytes).map_err(map)?;if r.plan_key()!=plan{return Err(bad());}
    let records=Records{backup,receipt};
    if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
        t=r.reconcile(&mut ledger,t.id,&BornRecovered{n:&n,s:&s,store:&store,records,raw:raw_record,stash,c:c.clone()}).map_err(map)?;
    }
    born_status(q.vault_id,&r,t,&store,records,raw_record,&n,&s,stash,&c)
}
