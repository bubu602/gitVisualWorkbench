//! Strict ordinary selected-line cancellation. Index -> fixed HEAD, exactly
//! the same immutable selection semantics as the established unstage draft.
use super::*;
use crate::{pb::{OrdinaryUnstageLinesPreviewQuery,OrdinaryUnstageLinesPreview,OrdinaryUnstageLinesBuildQuery,OrdinaryUnstageLinesBuild,unstage_edit},
    selection::{self,Binding,Blob,Intent,Side,EditId,Snapshot,DisplayKind}};
use std::collections::BTreeSet;

pub(super) struct LineProof { binding:Binding, ids:Vec<EditId>, head:Vec<u8>, total:usize }
impl LineProof{
    pub(super) fn head(&self)->&[u8]{&self.head}
    pub(super) fn anchor_bytes(&self)->Vec<u8>{
        let mut ids=self.ids.clone();ids.sort_unstable();
        let mut out=(self.total as u32).to_be_bytes().to_vec();out.extend((ids.len()as u32).to_be_bytes());
        for id in ids{out.extend(id.hunk.to_be_bytes());out.push((id.side==Side::Add)as u8);out.extend(id.ordinal.to_be_bytes());}
        out
    }
    pub(super) fn recompute(&self,old:&[u8],head:&[u8],mode:u32,expected:&[u8],c:&Cancel)->Result<()>{
        if self.head!=head{return Err(stale());}
        let a=Blob::Regular{mode,bytes:old.to_vec()};let b=Blob::Regular{mode,bytes:head.to_vec()};
        let snap=Snapshot::from_raw(self.binding.clone(),a.clone(),b.clone(),||*c.borrow()).map_err(|_|stale())?;
        let page=snap.preview(&self.binding,0,200).map_err(|_|stale())?;
        if page.total_edits!=self.total||page.next_offset!=page.total_edits||self.ids.is_empty()||self.ids.len()>=self.total{return Err(stale());}
        let result=snap.plan(&self.binding,&a,&b,&self.ids).map_err(|_|stale())?.result;
        if result!=(Blob::Regular{mode,bytes:expected.to_vec()}){return Err(stale());}Ok(())
    }
}
struct Preview{
    scratch:tempfile::TempDir,native:Native,source:Source,original:UnstageOriginal,head_oid:String,head:Vec<u8>,
    mode:u32,attributes:AttributeAbsence,config:LocalConfigObservation,binding:Binding,total:usize,preview_id:Key,started:Instant
}
pub(in crate::git) struct LineSession{ preview:Option<Preview>, built:Option<UnstageSession> }
fn selected_id(e:&crate::pb::UnstageEdit)->Result<EditId>{
    let side=match e.side(){unstage_edit::Side::RemoveIndex=>Side::Remove,unstage_edit::Side::RestoreHead=>Side::Add,_=>return Err(bad())};
    Ok(EditId{hunk:e.hunk,side,ordinal:e.ordinal})
}
impl LineSession{
    pub(in crate::git) fn invalidate(&mut self){
        self.preview=None;if let Some(v)=self.built.as_mut(){v.invalidate_review();}
    }
    pub(in crate::git) fn preview(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryUnstageLinesPreviewQuery,c:Cancel)
        ->Result<(OrdinaryUnstageLinesPreview,Self)>{
        canceled_check(&c)?;
        if PIN.len()!=64{return Err(denied());}
        let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{
            tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),explicitly_read_selected:q.explicitly_read_selected},&c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|denied())?;
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-ordinary-unstage-lines-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        if temp.starts_with(source.root()){return Err(denied());}
        let scratch=builder.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(denied());}
        let native=Native::install(&exe,scratch.path())?;
        let structure=source.structural(false,&c)?;let raw=source.raw_index()?;
        let records=parse_index(&raw,source.oid_len)?;let record=records.iter().find(|r|r.path==source.path).ok_or_else(denied)?;
        let candidate_repo=scratch.path().join("candidate");Session::candidate_repo(&native,&candidate_repo,&source,&raw,&c)?;
        Session::verify_catalog(&native,&candidate_repo,&records,&c)?;
        let target_oid=head_entry(&native,&candidate_repo,&source,record.mode,&c)?;
        if target_oid==record.oid{return Err(failure(ErrorCode::InvalidRequest,"所选文件没有可取消暂存的原始内容差异；未写入"));}
        let old=native.run(&candidate_repo,&["cat-file","blob",&record.oid],None,&c)?;
        let target=native.run(&candidate_repo,&["cat-file","blob",&target_oid],None,&c)?;
        if old.len()>FILE_CAP||target.len()>FILE_CAP||native_hash(&native,&candidate_repo,&old,&c)?!=record.oid||
            native_hash(&native,&candidate_repo,&target,&c)?!=target_oid{return Err(stale());}
        let ids=records.iter().map(|r|r.oid.clone()).collect::<BTreeSet<_>>();
        let input=ids.iter().map(|v|format!("{v}\n")).collect::<String>();
        let expected=ids.iter().map(|v|format!("{v} blob\n")).collect::<String>();
        if native.run(&candidate_repo,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(input.as_bytes()),&c)?!=expected.as_bytes(){return Err(denied());}
        let config=LocalConfigObservation::capture(&source.git(),&source.git(),&c)?;
        let attributes=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        Session::verify_no_attrs(&native,&candidate_repo,&source,&attributes,&c)?;
        // Exact selected bytes are read only after explicit consent. They may
        // differ from both index and HEAD; independent edits must be preserved.
        let (live,live_seal,live_mode)=source.live(&attributes,&c)?;
        if (if live_mode==0o755{0o100755}else{0o100644})!=record.mode{return Err(denied());}
        let mode=record.mode;let selected_oid=record.oid.clone();
        if source.raw_index()?!=raw||source.structural(false,&c)?!=structure{return Err(stale());}
        let (again,seal,again_mode)=source.live(&attributes,&c)?;
        if again!=live||seal!=live_seal||again_mode!=live_mode{return Err(stale());}config.recheck(&c)?;
        let preview_id=key(b"unstage-line-preview",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&h(&raw).0,&h(&old).0,&h(&target).0,&h(&live).0,&source.path]);
        let binding=Binding{repository:source.repo.tree_id.clone(),snapshot:hex(&preview_id.0),generation:1,path_key:source.path.clone(),intent:Intent::Unstage};
        let a=Blob::Regular{mode,bytes:old.clone()};let b=Blob::Regular{mode,bytes:target.clone()};
        let snap=Snapshot::from_raw(binding.clone(),a,b,||*c.borrow()).map_err(|_|denied())?;
        let page=snap.preview(&binding,0,200).map_err(|_|denied())?;
        if page.total_edits<2||page.next_offset!=page.total_edits{return Err(failure(ErrorCode::Unsupported,"选行取消暂存仅支持完整 2–200 个差异行的有限文本；不会改用整文件操作"));}
        let total=page.total_edits;let reply=OrdinaryUnstageLinesPreview{tree_id:source.repo.tree_id.clone(),path_key:source.path.clone(),display_path:path_display(&source.path),
            preview_id:preview_id.0.to_vec(),head_oid:source.head.clone(),old_index_oid:selected_oid.clone(),head_blob_oid:target_oid.clone(),
            total_rows:total as u32,lines:page.lines.into_iter().map(Git::display_row).collect(),raw_only:true,execution_allowed:false};
        let preview=Preview{scratch,native,source,original:UnstageOriginal{structure,raw,records,selected_oid,old,live,live_seal,live_mode},
            head_oid:target_oid,head:target,mode,attributes,config,binding,total,preview_id,started:Instant::now()};
        Ok((reply,Self{preview:Some(preview),built:None}))
    }
    pub(in crate::git) fn build(&mut self,q:OrdinaryUnstageLinesBuildQuery,c:Cancel)->Result<OrdinaryUnstageLinesBuild>{
        let p=self.preview.as_ref().ok_or_else(stale)?;
        if q.tree_id!=p.source.repo.tree_id||q.preview_id!=p.preview_id.0||q.total_rows as usize!=p.total{return Err(bad());}
        // A matching explicit candidate request is one shot. Declining or
        // invalid selection cannot silently fall back to whole-file unstage.
        let p=self.preview.take().ok_or_else(stale)?;
        if !q.confirm_private_candidate||q.selected.is_empty()||q.selected.len()>=p.total||p.started.elapsed()>=REVIEW_TTL{return Err(bad());}
        let ids=q.selected.iter().map(selected_id).collect::<Result<Vec<_>>>()?;
        let unique=ids.iter().copied().collect::<BTreeSet<_>>();if unique.len()!=ids.len(){return Err(bad());}
        p.native.attest()?;canceled_check(&c)?;
        if p.source.structural(false,&c)?!=p.original.structure||p.source.raw_index()?!=p.original.raw{return Err(stale());}
        p.config.recheck(&c)?;
        let (live,seal,mode)=p.source.live(&p.attributes,&c)?;
        if live!=p.original.live||seal!=p.original.live_seal||mode!=p.original.live_mode{return Err(stale());}
        let candidate_repo=p.scratch.path().join("candidate");
        if private_read(&candidate_repo.join(".git/index"),INDEX_CAP)?!=p.original.raw||
            head_entry(&p.native,&candidate_repo,&p.source,p.mode,&c)?!=p.head_oid{return Err(stale());}
        Session::verify_catalog(&p.native,&candidate_repo,&p.original.records,&c)?;
        let old=p.native.run(&candidate_repo,&["cat-file","blob",&p.original.selected_oid],None,&c)?;
        let head=p.native.run(&candidate_repo,&["cat-file","blob",&p.head_oid],None,&c)?;
        if old!=p.original.old||head!=p.head||native_hash(&p.native,&candidate_repo,&old,&c)?!=p.original.selected_oid||
            native_hash(&p.native,&candidate_repo,&head,&c)?!=p.head_oid{return Err(stale());}
        let a=Blob::Regular{mode:p.mode,bytes:old};let b=Blob::Regular{mode:p.mode,bytes:head};
        let snap=Snapshot::from_raw(p.binding.clone(),a.clone(),b.clone(),||*c.borrow()).map_err(|_|stale())?;
        let page=snap.preview(&p.binding,0,200).map_err(|_|stale())?;
        if page.total_edits!=p.total||page.next_offset!=p.total{return Err(stale());}
        for id in &ids {let row=page.lines.iter().find(|r|r.id==*id).ok_or_else(bad)?;
            if row.truncated||row.kind==DisplayKind::NonUtf8||row.kind==DisplayKind::Masked&&!q.confirm_masked_rows{return Err(bad());}}
        let result=snap.plan(&p.binding,&a,&b,&ids).map_err(|_|bad())?.result;
        let Blob::Regular{mode,bytes}=result else{return Err(denied());};
        // Strict partial-only profile. Even all IDs or an accidentally equal
        // full HEAD result never use the whole-file path.
        if mode!=p.mode||bytes==p.head||bytes==p.original.old||bytes.len()>FILE_CAP{return Err(bad());}
        let oid=native_hash(&p.native,&candidate_repo,&bytes,&c)?;
        if !is_oid(&oid,p.source.oid_len)||p.native.run(&candidate_repo,&["cat-file","blob",&oid],None,&c).ok().as_deref()!=Some(bytes.as_slice()){
            return Err(failure(ErrorCode::Unsupported,"选行候选 blob 必须已经存在于源对象库且字节完全一致；不会写入新对象或退回整文件"));}
        let mut entry=format!("{mode:06o} {oid}\t").into_bytes();entry.extend_from_slice(&p.source.path);entry.push(0);
        p.native.run(&candidate_repo,&["update-index","-z","--index-info"],Some(&entry),&c)?;
        let candidate_index=private_read(&candidate_repo.join(".git/index"),INDEX_CAP)?;
        let after=parse_index(&candidate_index,p.source.oid_len)?;
        if !matching_records(&p.original.records,&after,&p.source.path,&oid,mode){return Err(stale());}
        Session::verify_catalog(&p.native,&candidate_repo,&after,&c)?;
        let mut edit_bytes=Vec::new();for id in &unique{edit_bytes.extend_from_slice(&id.hunk.to_be_bytes());edit_bytes.push((id.side==Side::Add)as u8);edit_bytes.extend_from_slice(&id.ordinal.to_be_bytes());}
        let plan=key(b"unstage-line-plan",&[&p.preview_id.0,&h(&p.original.raw).0,&h(&candidate_index).0,&h(&bytes).0,&edit_bytes]);
        let proof=LineProof{binding:p.binding,ids,head:p.head,total:p.total};
        let reply=OrdinaryUnstageLinesBuild{tree_id:p.source.repo.tree_id.clone(),path_key:p.source.path.clone(),display_path:path_display(&p.source.path),
            preview_id:p.preview_id.0.to_vec(),plan_id:plan.0.to_vec(),head_oid:p.source.head.clone(),old_index_oid:p.original.selected_oid.clone(),
            candidate_oid:oid.clone(),selected_rows:unique.len() as u32,unselected_rows:(p.total-unique.len())as u32,
            candidate_verified:true,source_candidate_exists:true,working_file_retained:true};
        let built=UnstageSession{_scratch:p.scratch,native:p.native,source:p.source,original:p.original,candidate_index,
            candidate_oid:oid,candidate_bytes:bytes,candidate_mode:mode,plan,attributes:p.attributes,config:p.config,
            head_blob_oid:p.head_oid,line_proof:Some(proof),started:p.started,backup:None,attempt_record:None,result_record:None,attempted:false,
            phase:Phase::Reviewed,readback:false,message:"选行实际取消暂存的私有候选已核验；未写入普通仓库。".into()};
        built.verify_original(false,&c)?;
        self.built=Some(built);Ok(reply)
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryUnstageBackupQuery,c:Cancel)->Result<OrdinaryUnstageBackup>{self.built.as_mut().ok_or_else(stale)?.backup(q,c)}
    pub(in crate::git) fn confirm(&mut self,q:OrdinaryUnstageConfirmQuery,c:Cancel)->Result<OrdinaryUnstageStatus>{self.built.as_mut().ok_or_else(stale)?.confirm(q,c)}
    pub(in crate::git) fn status(&self,q:OrdinaryUnstageStatusQuery,c:Cancel)->Result<OrdinaryUnstageStatus>{self.built.as_ref().ok_or_else(stale)?.status(q,c)}
}
