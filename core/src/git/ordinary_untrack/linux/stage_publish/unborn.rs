//! GD219 exact ordinary unborn selected-new-file candidate. Uses the existing
//! transaction only after a distinct immutable absent-entry/raw selection.
use super::*;
use crate::{pb::{UnbornStagePreviewQuery,UnbornStagePreview,UnbornStageReview,OrdinaryStagePublicationReviewQuery,OrdinaryCandidateLine,UnbornSharedRuleReviewQuery,UnbornSharedRuleReview,OrdinaryStageBuildQuery,StageEdit,RawWorktreePrepareQuery},
    worktree_capture::Observation};

const RULE_CAP:usize=64*1024;
const ROWS:usize=200;
// Strictly absent physical index is represented by zero length internally;
// no valid Git index is zero bytes. Every nonempty raw image is v2 and must
// have its actual object-format trailing checksum, including raw SHA-1.
pub(super) fn records(raw:&[u8],len:usize)->Result<Vec<Record>>{
    if raw.is_empty(){return Ok(vec![]);}
    if len==40{if raw.len()<32||crate::owned_first::index_sha1(&raw[..raw.len()-20]).as_slice()!=&raw[raw.len()-20..]{return Err(denied());}}
    parse_index(raw,len)
}
// Exact GD218 single ordinary literal pattern; no wildcard, negation,
 // comments, path traversal, general dotfile or shell interpretation.
fn literal_rule(name:&str)->Result<Vec<u8>>{
    if name.is_empty()||name.len()>80||!name.as_bytes()[0].is_ascii_alphanumeric()||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))||name.ends_with('.')||name.to_ascii_lowercase().ends_with(".lock"){return Err(denied());}
    Ok(format!("/{name}\n").into_bytes())
}
fn source(repo:&Repository,identity:[Id;3],head:&str,q:&crate::pb::RawWorktreePrepareQuery,shared:Option<&str>,audited:bool,c:&Cancel)->Result<Source>{
    if q.tree_id!=repo.tree_id||repo.bare||repo.shallow||!repo.sequence.is_empty()||!repo.head_oid.is_empty()||!repo.branches.is_empty()||
        head!="refs/heads/main"||repo.head_ref!=head||!is_oid(&q.staged_snapshot_id,64){return Err(denied());}
    let path=std::str::from_utf8(&q.path_key).map_err(|_|denied())?;
    if let Some(name)=shared{literal_rule(name)?;if path!=".gitignore"{return Err(denied());}}
    else if path.is_empty()||path.len()>80||!path.as_bytes()[0].is_ascii_alphanumeric()||!path.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))||
        path.ends_with('.')||path.to_ascii_lowercase().ends_with(".lock"){return Err(denied());}
    if backup_manifest::validate_path(&q.path_key,Platform::Unix).is_err(){return Err(denied());}
    let oid_len=match repo.object_format.as_str(){"sha1"=>40,"sha256"=>64,_=>return Err(denied())};
    let audited_hook=if audited{Some(crate::enrollment_preflight::AuditedHookPresence::capture(repo,identity,c)?)}else{None};
    let pre=if audited{crate::enrollment_preflight::preflight_audited_commit_msg(repo.clone(),identity,c)?}else{crate::enrollment_preflight::preflight(EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()},repo.clone(),identity,head.into(),c)?};
    if !pre.structural_candidate{return Err(denied());}
    let src=Source{repo:repo.clone(),identity,branch:"main".into(),head:String::new(),path:q.path_key.clone(),path_str:path.into(),format:repo.object_format.clone(),oid_len,audited_hook};
    if src.unborn_index_identity()?.is_some()!=pre.index_present{return Err(stale());}
    Ok(src)
}
pub(super) struct UnbornRules{source:Source,worktree:Reader,metadata:Reader,root_rule:Observation,local_rule:Observation,shared:Option<String>,pub(super) key:Key}
impl UnbornRules{
    fn capture(source:&Source,shared:Option<&str>,c:&Cancel)->Result<Self>{
        let worktree=Reader::open(source.root(),&source.git(),&source.git())?;worktree.require_bound_identity(source.identity)?;
        let metadata=Reader::fixed_metadata_root(&source.git())?;
        let root_rule=worktree.capture(b".gitignore",c)?;let local_rule=metadata.capture(b"info/exclude",c)?;
        let stamp=|observed:&Observation|->Result<Vec<u8>>{
            let mut b=vec![];match &observed.body{
                Body::Missing=>b.push(0),
                Body::Regular{bytes,digest,identity,mode}=>{
                    if bytes.len()>RULE_CAP||bytes.contains(&0)||mode.is_none_or(|m|m>0o777){return Err(denied());}
                    b.push(1);b.extend(digest);b.extend(identity.0.to_be_bytes());b.extend(identity.1.to_be_bytes());b.extend(mode.unwrap().to_be_bytes());
                }
            }Ok(b)
        };
        let k=key(b"unborn-stage-rule-evidence",&[&stamp(&root_rule)?,&stamp(&local_rule)?]);
        let rules=Self{source:source.clone(),worktree,metadata,root_rule,local_rule,shared:shared.map(str::to_owned),key:k};rules.recheck(c)?;Ok(rules)
    }
    fn private_check(&self,n:&Native,dir:&Path,source:&Source,shared:Option<&str>,c:&Cancel)->Result<()>{
        // Only exact root rule file and local exclude are copied. The
        // pinned native process queries a private name-only placeholder,
        // never source files, inherited attributes or an outside rules path.
        if let Body::Regular{bytes,..}=&self.root_rule.body{write_new(&dir.join(".gitignore"),bytes,0o600)?;}
        if let Body::Regular{bytes,..}=&self.local_rule.body{
            let info=dir.join(".git/info");if !info.exists(){make_dir(&info)?;}
            write_new(&info.join("exclude"),bytes,0o600)?;
        }
        if let Some(name)=shared{
            let expected=literal_rule(name)?;
            if source.path!=b".gitignore"||!matches!(&self.root_rule.body,Body::Regular{bytes,mode:Some(0o600|0o644),..} if *bytes==expected){return Err(denied());}
            // The already copied root rule IS the selected file. Do not
            // create a conflicting placeholder. Verify exact native match
            // even when target is itself indexed. No source target read.
            let query=[name.as_bytes(),b"\0"].concat();
            let provenance=[b".gitignore\0".as_slice(),b"1\0",&expected[..expected.len()-1],b"\0",query.as_slice()].concat();
            if n.run(dir,&["check-ignore","--no-index","-v","-z","--stdin"],Some(&query),c)?!=provenance{return Err(denied());}
        }else{write_new(&dir.join(&source.path_str),b"",0o600)?;}
        let expected=[source.path.as_slice(),b"\0"].concat();
        let actual=n.run(dir,&["--literal-pathspecs","ls-files","--others","--exclude-standard","-z","--",&source.path_str],None,c)?;
        if actual!=expected{return Err(failure(ErrorCode::Unsupported,"所选新文件未通过受限忽略规则及索引空基底核验；不会强制暂存"));}self.recheck(c)
    }
    pub(super) fn selected_live(&self,attributes:&AttributeAbsence,c:&Cancel)->Result<(Vec<u8>,ObservationSeal,u32)>{
        let Some(name)=&self.shared else{return self.source.live(attributes,c);};
        if self.source.path!=b".gitignore"{return Err(denied());}
        attributes.recheck(c)?;self.recheck(c)?;
        let Body::Regular{bytes,mode:Some(mode),..}=&self.root_rule.body else{return Err(denied());};
        // GD218 creates mode 0600 by design. Only this typed .gitignore
        // lane accepts that protected mode, not arbitrary new-file staging.
        if !matches!(*mode,0o600|0o644)||*bytes!=literal_rule(name)?{return Err(denied());}
        let result=(bytes.clone(),self.root_rule.seal(),*mode);attributes.recheck(c)?;self.recheck(c)?;Ok(result)
    }
    pub(super) fn recheck(&self,c:&Cancel)->Result<()>{
        self.worktree.recheck(b".gitignore",&self.root_rule,c)?;self.metadata.recheck(b"info/exclude",&self.local_rule,c)?;
        let(root,git,dev,mnt)=self.source.ensure_open()?;
        if self.shared.is_some(){
            let mut exact_name=false;
            for (i,e) in root.entries().map_err(|_|stale())?.enumerate(){
                if i>=10000{return Err(limited());}canceled_check(c)?;let name=e.map_err(|_|stale())?.file_name();
                if name.as_encoded_bytes().eq_ignore_ascii_case(b".gitignore"){if name!=".gitignore"||exact_name{return Err(denied());}exact_name=true;}
            }if !exact_name{return Err(stale());}
        }
        let exact=|dir:&Dir,name:&str,obs:&Observation|->Result<()>{
            match &obs.body{
                Body::Missing if matches!(dir.symlink_metadata(name),Err(e)if e.kind()==ErrorKind::NotFound)=>Ok(()),
                Body::Regular{bytes,identity,mode,..}=>{let(m,read)=read_file(dir,Path::new(name),dev,mnt,RULE_CAP)?;
                    if id(&m)!=*identity||mode!=&Some(m.mode()&0o7777)||read!=*bytes{return Err(stale());}Ok(())},
                _=>Err(stale()),
            }
        };
        exact(&root,".gitignore",&self.root_rule)?;
        match git.symlink_metadata("info"){
            Ok(_)=>{let info=open_child(&git,Path::new("info"),dev,mnt)?;exact(&info,"exclude",&self.local_rule)?;},
            Err(e)if e.kind()==ErrorKind::NotFound&&matches!(&self.local_rule.body,Body::Missing)=>{},
            _=>return Err(stale()),
        }
        canceled_check(c)
    }
}
struct Observe{source:Source,_scratch:tempfile::TempDir,native:Native,structure:Key,raw:Vec<u8>,index_id:Option<Id>,records:Vec<Record>,
    attributes:AttributeAbsence,config:LocalConfigObservation,rules:UnbornRules,selected_oid:String,old:Vec<u8>,live:Vec<u8>,live_seal:ObservationSeal,live_mode:u32}
impl Observe{
    fn new(repo:Repository,identity:[Id;3],head:String,exe:PathBuf,q:&crate::pb::RawWorktreePrepareQuery,removing:bool,shared:Option<&str>,audited:bool,c:&Cancel)->Result<Self>{
        if PIN.len()!=64||removing&&shared.is_some(){return Err(denied());}let source=source(&repo,identity,&head,q,shared,audited,c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|denied())?;
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-unborn-selected-stage-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        if temp.starts_with(source.root()){return Err(denied());}
        let scratch=builder.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(denied());}
        let native=Native::install(&exe,scratch.path())?;
        let structure=source.structural(false,c)?;let raw=source.raw_index()?;let index_id=source.unborn_index_identity()?;
        if raw.is_empty()!=index_id.is_none(){return Err(stale());}let records=records(&raw,source.oid_len)?;
        // A new path must be truly absent, not intent-to-add or a selected
        // tracked member, and no case/directory collision can be reinterpreted.
        let selected_fold=source.path.to_ascii_lowercase();
        let matching=records.iter().filter(|r|r.path.to_ascii_lowercase()==selected_fold||r.path.to_ascii_lowercase().starts_with(&[selected_fold.as_slice(),b"/"].concat())).collect::<Vec<_>>();
        if if removing {index_id.is_none()||matching.len()!=1||matching[0].path!=source.path}else{!matching.is_empty()}{return Err(denied());}
        let candidate=scratch.path().join("candidate");native.init(&candidate,&source.format,c)?;
        let objects=source.git().join("objects");let text=objects.to_str().ok_or_else(denied)?;
        if text.contains('\n')||text.contains('\r')||objects.canonicalize().map_err(|_|stale())?!=objects{return Err(stale());}
        write_new(&candidate.join(".git/objects/info/alternates"),format!("{text}\n").as_bytes(),0o600)?;
        if !raw.is_empty(){write_new(&candidate.join(".git/index"),&raw,0o600)?;}
        Session::verify_catalog(&native,&candidate,&records,c)?;
        let ids=records.iter().map(|r|r.oid.clone()).collect::<BTreeSet<_>>();
        let input=ids.iter().map(|v|format!("{v}\n")).collect::<String>();let expect=ids.iter().map(|v|format!("{v} blob\n")).collect::<String>();
        if native.run(&candidate,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(input.as_bytes()),c)?!=expect.as_bytes(){return Err(denied());}
        // Match the exact ordinary staged snapshot formula using the
        // build-pinned native child and copied/absent index; no source Git.
        let delta=native.run(&candidate,&["diff","--cached","--raw","-z","--no-abbrev","--no-renames","--no-ext-diff","--no-textconv","--no-color","--ita-invisible-in-index","--ignore-submodules=dirty","--"],None,c)?;
        let mut digest=Sha256::new();for bytes in [q.tree_id.as_bytes(),head.as_bytes(),b"".as_slice(),delta.as_slice()]{digest.update((bytes.len() as u64).to_be_bytes());digest.update(bytes);}
        if raw.is_empty(){digest.update([0]);}else{digest.update([1]);digest.update(h(&raw).0);}
        if hex(&digest.finalize())!=q.staged_snapshot_id{return Err(stale());}
        let config=LocalConfigObservation::capture(&source.git(),&source.git(),c)?;
        let attributes=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,c)?;
        for k in attributes.keys(){let name=std::str::from_utf8(k).map_err(|_|denied())?;
            if !native.run(&candidate,&["--literal-pathspecs","ls-files","--stage","-z","--",name],None,c)?.is_empty(){return Err(denied());}}
        let rules=UnbornRules::capture(&source,shared,c)?;if !removing{rules.private_check(&native,&candidate,&source,shared,c)?;}
        let (selected_oid,old,selected_mode)=if removing{let r=matching[0];let data=native.run(&candidate,&["cat-file","blob",&r.oid],None,c)?;
            if data.is_empty()||data.len()>FILE_CAP||data.contains(&0)||std::str::from_utf8(&data).is_err()||native_hash(&native,&candidate,&data,c)?!=r.oid{return Err(denied());}(r.oid.clone(),data,Some(r.mode))}else{(String::new(),vec![],None)};
        let (live,live_seal,live_mode)=rules.selected_live(&attributes,c)?;
        if live.is_empty()||live.contains(&0)||std::str::from_utf8(&live).is_err()||selected_mode.is_some_and(|m|m!=if live_mode==0o755{0o100755}else{0o100644}){return Err(denied());}
        if let Some(name)=shared{if live!=literal_rule(name)?||!matches!(live_mode,0o600|0o644){return Err(stale());}}
        let result=Self{source,_scratch:scratch,native,structure,raw,index_id,records,attributes,config,rules,selected_oid,old,live,live_seal,live_mode};result.recheck(c)?;Ok(result)
    }
    fn recheck(&self,c:&Cancel)->Result<()>{
        self.native.attest()?;if self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw||self.source.unborn_index_identity()?!=self.index_id{return Err(stale());}
        self.config.recheck(c)?;self.rules.recheck(c)?;
        let (live,seal,mode)=self.rules.selected_live(&self.attributes,c)?;
        if live!=self.live||seal!=self.live_seal||mode!=self.live_mode{return Err(stale());}
        self.config.recheck(c)?;self.rules.recheck(c)?;if self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw||self.source.unborn_index_identity()?!=self.index_id{return Err(stale());}Ok(())
    }
    fn snapshot(&self,binding:selection::Binding,c:&Cancel)->Result<(selection::Snapshot,Blob,Blob)>{
        let mode=if self.live_mode==0o755{0o100755}else{0o100644};let old=Blob::Missing;let live=Blob::Regular{mode,bytes:if self.selected_oid.is_empty(){self.live.clone()}else{self.old.clone()}};
        let snap=selection::Snapshot::from_raw(binding,old.clone(),live.clone(),||*c.borrow()).map_err(|_|denied())?;Ok((snap,old,live))
    }
}
pub(in crate::git) struct UnbornPreviewPlan{
    selection:crate::pb::RawWorktreePrepareQuery,id:u64,started:Instant,identity:[Id;3],structure:Key,raw:Key,index_id:Option<Id>,
    live:ObservationSeal,mode:u32,config:(u64,ObservationSeal),attributes:(u64,u64,Vec<ObservationSeal>),rules:Key,total:usize,removing:bool,selected_oid:String,selected_digest:Key,shared:Option<String>,audited:bool,
}
impl StageSession{
    pub(in crate::git) fn unborn_preview(repo:Repository,identity:[Id;3],head:String,exe:PathBuf,q:UnbornStagePreviewQuery,id:u64,removing:bool,audited:bool,c:Cancel)->Result<(UnbornStagePreview,UnbornPreviewPlan)>{
        Self::unborn_preview_mode(repo,identity,head,exe,q,id,removing,None,audited,c)
    }
    fn unborn_preview_mode(repo:Repository,identity:[Id;3],head:String,exe:PathBuf,q:UnbornStagePreviewQuery,id:u64,removing:bool,shared:Option<String>,audited:bool,c:Cancel)->Result<(UnbornStagePreview,UnbornPreviewPlan)>{
        if !q.explicitly_read_new_file||id==0{return Err(bad());}
        let selection=q.selection.as_ref().ok_or_else(bad)?;
        let obs=Observe::new(repo,identity,head,exe,selection,removing,shared.as_deref(),audited,&c)?;
        let binding=stage_binding(selection,id);let(snap,_,_)=obs.snapshot(binding.clone(),&c)?;
        let page=snap.preview(&binding,0,ROWS).map_err(|_|denied())?;
        if page.total_edits==0||(removing&&page.total_edits<2)||page.total_edits>ROWS||page.next_offset!=page.total_edits||page.lines.iter().any(|r|r.id.side!=Side::Add){return Err(denied());}
        let lines=page.lines.into_iter().map(Git::display_row).collect();
        obs.recheck(&c)?;let total=page.total_edits;
        let plan=UnbornPreviewPlan{selection:selection.clone(),id,started:Instant::now(),identity,structure:obs.structure,raw:h(&obs.raw),index_id:obs.index_id,
            live:obs.live_seal,mode:obs.live_mode,config:obs.config.seal(),attributes:obs.attributes.seal(),rules:obs.rules.key,total,removing,selected_oid:obs.selected_oid.clone(),selected_digest:h(&obs.old),shared,audited};
        Ok((UnbornStagePreview{selection:Some(selection.clone()),session_id:id,total_rows:total as u32,lines,index_present:plan.index_id.is_some(),empty_base:true,raw_only:true,execution_allowed:false},plan))
    }
    pub(in crate::git) fn unborn_review(repo:Repository,identity:[Id;3],head:String,exe:PathBuf,plan:Arc<UnbornPreviewPlan>,q:OrdinaryStagePublicationReviewQuery,removing:bool,audited:bool,c:Cancel)->Result<(UnbornStageReview,Self)>{
        if plan.shared.is_some()||plan.audited!=audited{return Err(denied());}
        Self::unborn_review_mode(repo,identity,head,exe,plan,q,removing,c)
    }
    fn unborn_review_mode(repo:Repository,identity:[Id;3],head:String,exe:PathBuf,plan:Arc<UnbornPreviewPlan>,q:OrdinaryStagePublicationReviewQuery,removing:bool,c:Cancel)->Result<(UnbornStageReview,Self)>{
        if plan.removing!=removing||removing&&plan.shared.is_some()||!q.explicitly_review_real_stage||plan.started.elapsed()>=WORKTREE_PREVIEW_TTL||identity!=plan.identity{return Err(stale());}
        let build=q.selection.as_ref().ok_or_else(bad)?;let selected=build.selection.as_ref().ok_or_else(bad)?;
        if selected!=&plan.selection||build.session_id!=plan.id||build.total_rows as usize!=plan.total||!build.confirm_private_candidate||build.selected.is_empty()||build.selected.len()>plan.total||(removing&&build.selected.len()==plan.total){return Err(bad());}
        let obs=Observe::new(repo,identity,head,exe,selected,removing,plan.shared.as_deref(),plan.audited,&c)?;
        if obs.structure!=plan.structure||h(&obs.raw)!=plan.raw||obs.index_id!=plan.index_id||obs.live_seal!=plan.live||obs.live_mode!=plan.mode||
            obs.config.seal()!=plan.config||obs.attributes.seal()!=plan.attributes||obs.rules.key!=plan.rules||obs.selected_oid!=plan.selected_oid||h(&obs.old)!=plan.selected_digest{return Err(stale());}
        if [&obs.live,&obs.old].iter().any(|v|v.windows(b"private key".len()).any(|w|w.eq_ignore_ascii_case(b"private key"))){return Err(denied());}
        let binding=stage_binding(selected,plan.id);let(snap,old,live)=obs.snapshot(binding.clone(),&c)?;
        let page=snap.preview(&binding,0,ROWS).map_err(|_|stale())?;if page.total_edits!=plan.total||page.next_offset!=plan.total{return Err(stale());}
        let edits=build.selected.iter().map(|e|EditId{hunk:e.hunk,side:if e.added{Side::Add}else{Side::Remove},ordinal:e.ordinal}).collect::<Vec<_>>();
        let mut mask=false;for edit in &edits{let row=page.lines.iter().find(|r|r.id==*edit).ok_or_else(bad)?;
            if edit.side!=Side::Add||row.truncated||row.kind==DisplayKind::NonUtf8{return Err(denied());}mask|=row.kind==DisplayKind::Masked;}
        if mask!=build.confirm_masked_rows{return Err(if mask{failure(ErrorCode::TrustRequired,"所选遮盖行须明确授权原始字节")}else{bad()});}
        // Rows are immutable additions relative to absent HEAD. For unstage,
        // keep exactly the complement of explicit removal IDs, in native order.
        // Duplicate or forged IDs cannot silently remove additional rows.
        if edits.iter().enumerate().any(|(i,e)|edits[..i].contains(e)){return Err(bad());}
        let keep=if removing{page.lines.iter().filter(|r|!edits.contains(&r.id)).map(|r|r.id.clone()).collect::<Vec<_>>()}else{edits.clone()};
        let candidate=snap.plan(&binding,&old,&live,&keep).map_err(|_|stale())?;
        let Blob::Regular{mode,bytes}=candidate.result else{return Err(denied());};
        if bytes.is_empty()||bytes.len()>FILE_CAP{return Err(denied());}
        if let Some(name)=&plan.shared{if bytes!=literal_rule(name)?||bytes!=obs.live||mode!=0o100644||edits.len()!=plan.total||mask{return Err(denied());}}
        let dir=obs._scratch.path().join("candidate");let oid=native_hash(&obs.native,&dir,&bytes,&c)?;
        if !is_oid(&oid,obs.source.oid_len)||oid.bytes().all(|b|b==b'0'){return Err(stale());}
        let check=obs.native.run(&dir,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(format!("{oid}\n").as_bytes()),&c)?;
        let new_loose=if check==format!("{oid} blob\n").as_bytes(){
            if obs.native.run(&dir,&["cat-file","blob",&oid],None,&c)?!=bytes{return Err(stale());}None
        }else if check==format!("{oid} missing\n").as_bytes(){
            if !q.explicitly_review_new_blob{return Err(failure(ErrorCode::TrustRequired,"未确认独立的新对象预检，未写入源"));}
            Some(NewLoose::prepare(&obs.native,&obs.source,&dir,obs._scratch.path(),&oid,&bytes,&c)?)
        }else{return Err(denied());};
        let mut entry=format!("{mode:06o} {oid}\t").into_bytes();entry.extend(&obs.source.path);entry.push(0);
        obs.native.run(&dir,&["update-index","-z","--index-info"],Some(&entry),&c)?;
        let after_raw=private_read(&dir.join(".git/index"),INDEX_CAP)?;let after=records(&after_raw,obs.source.oid_len)?;
        if !stage_records(&obs.records,&after,&obs.source.path,&oid,mode,!removing){return Err(stale());}Session::verify_catalog(&obs.native,&dir,&after,&c)?;
        if obs.native.run(&dir,&["cat-file","blob",&oid],None,&c)?!=bytes{return Err(stale());}
        obs.recheck(&c)?;if plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale());}
        let mut ids_bytes=vec![];for e in &edits{ids_bytes.extend(e.hunk.to_be_bytes());ids_bytes.push((e.side==Side::Add)as u8);ids_bytes.extend(e.ordinal.to_be_bytes());}
        let mut physical=vec![obs.index_id.is_some() as u8];if let Some((dev,ino))=obs.index_id{physical.extend(dev.to_be_bytes());physical.extend(ino.to_be_bytes());}
        let loose=new_loose.as_ref().map(NewLoose::identity_bytes).unwrap_or_default();
        let add_id=key(if plan.shared.is_some(){b"unborn-shared-rule-publication-plan"}else{b"unborn-stage-publication-plan"},&[obs._scratch.path().as_os_str().as_encoded_bytes(),&obs.structure.0,&h(&obs.raw).0,&physical,&h(&after_raw).0,&h(&obs.live).0,&h(&bytes).0,&obs.rules.key.0,&obs.source.path,&ids_bytes,&loose]);
        let id=if removing{key(b"unborn-unstage-publication-plan",&[&add_id.0,obs.selected_oid.as_bytes(),&h(&obs.old).0])}else{add_id};
        let candidate_rows=selection::candidate_display(&bytes,ROWS).into_iter().map(|r|{let r=Git::display_row(r);OrdinaryCandidateLine{line_number:r.source_line,ending:r.ending,kind:r.kind,display_text:r.display_text,truncated:r.truncated,escaped_controls:r.escaped_controls}}).collect();
        let result_lines=bytes.split_inclusive(|b|*b==b'\n').count() as u32;
        let review=OrdinaryStagePublicationReview{selection:Some(selected.clone()),session_id:plan.id,plan_id:id.0.to_vec(),head_oid:String::new(),old_index_oid:obs.selected_oid.clone(),candidate_oid:oid.clone(),selected_edits:edits.len() as u32,
            unselected_edits:(plan.total-edits.len()) as u32,source_candidate_exists:new_loose.is_none(),private_index_verified:true,raw_only:true,new_blob_required:new_loose.is_some()};
        let result=UnbornStageReview{review:Some(review),candidate_rows,result_lines,index_present:obs.index_id.is_some(),other_index_records_verified:obs.records.len() as u32 - removing as u32,empty_base:true,result_bytes:bytes.len() as u32};
        Ok((result,Self{_scratch:obs._scratch,native:obs.native,source:obs.source,original:StageOriginal{structure:obs.structure,raw:obs.raw,records:obs.records,selected_oid:obs.selected_oid,
            old:obs.old,live:obs.live,live_seal:obs.live_seal,live_mode:obs.live_mode,unborn_index:Some(obs.index_id)},candidate_index:after_raw,candidate_oid:oid,candidate_bytes:bytes,candidate_mode:mode,plan:id,
            attributes:obs.attributes,config:obs.config,started:Instant::now(),backup:None,attempt_record:None,new_loose,published_loose:None,object_may_exist:false,result_record:None,attempted:false,phase:Phase::Reviewed,readback:false,
            message:if removing{"未出生索引所选移除行候选已核验；未写入真实索引。".into()}else{"未出生新文件精确选行与空基底候选已核验；未写入真实索引。".into()},unborn_rules:Some(obs.rules),published_index_identity:None}))
    }
    pub(in crate::git) fn unborn_shared_rule_review(repo:Repository,identity:[Id;3],head:String,exe:PathBuf,q:UnbornSharedRuleReviewQuery,id:u64,audited:bool,c:Cancel)->Result<(UnbornSharedRuleReview,Self)>{
        if !q.explicitly_read_shared_rule||!q.explicitly_review_new_blob||id==0{return Err(bad());}
        let exact=literal_rule(&q.literal_path)?;let selection=RawWorktreePrepareQuery{tree_id:q.tree_id.clone(),staged_snapshot_id:q.staged_snapshot_id.clone(),path_key:b".gitignore".to_vec()};
        let (pre,plan)=Self::unborn_preview_mode(repo.clone(),identity,head.clone(),exe.clone(),UnbornStagePreviewQuery{selection:Some(selection.clone()),explicitly_read_new_file:true},id,false,Some(q.literal_path.clone()),audited,c.clone())?;
        if pre.total_rows!=1||pre.lines.len()!=1||!pre.lines[0].added||pre.lines[0].truncated||pre.lines[0].kind()!=crate::pb::PreviewLineKind::PreviewText{return Err(denied());}
        let verified=OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(selection),session_id:id,total_rows:1,selected:vec![StageEdit{hunk:pre.lines[0].hunk,added:true,ordinal:pre.lines[0].ordinal}],confirm_private_candidate:true,confirm_masked_rows:false}),explicitly_review_real_stage:true,explicitly_review_new_blob:true};
        let (candidate,session)=Self::unborn_review_mode(repo,identity,head,exe,Arc::new(plan),verified.clone(),false,c)?;
        if candidate.result_lines!=1||candidate.result_bytes as usize!=exact.len(){return Err(stale());}
        Ok((UnbornSharedRuleReview{query:Some(q),verified_selection:Some(verified),candidate:Some(candidate),exact_rule:String::from_utf8(exact).map_err(|_|denied())?,actual_rule_verified:true,private_match_verified:true,shared_file_not_ignored:true,execution_allowed:false},session))
    }

}
