//! GD183 explicit current local direction, ordinary loose direct refs only.
use super::*;
use crate::{pb::MergeDirectionBinding,worktree_capture::{Reader,Body,EntryKind,dir_mount}};
use cap_fs_ext::MetadataExt as CapMetadataExt;
fn stale_direction()->Failure{failure(ErrorCode::StaleContext,"原选择的合并方向已失效；请重新打开仓库并重新预览")}
fn direct_name(s:&str)->bool{
    let Some(tail)=s.strip_prefix("refs/heads/")else{return false;};
    !tail.is_empty()&&s.len()<=256&&!tail.contains("..")&&!tail.contains("@{")&&tail.split('/').count()<=16&&tail.split('/').all(|p|!p.is_empty()&&!p.starts_with('.')&&!p.ends_with('.')&&!p.ends_with(".lock")&&p.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)))
}
pub(super) fn observe(ctx:&Context,tree:&str,left:&str,right:&str,d:Option<&MergeDirectionBinding>,c:&Cancel)->Result<Option<MergeDirectionBinding>>{
    let Some(d)=d else{return Ok(None)};
    if !direct_name(&d.target_ref)||!direct_name(&d.source_ref)||d.target_ref==d.source_ref||d.target_ref!=ctx.head_ref_raw||
        left!=ctx.repo.head_oid||left==right||!is_oid(left,ctx.oid_len)||!is_oid(right,ctx.oid_len)||
        !ctx.repo.branches.iter().any(|b|b.name==d.target_ref&&b.oid==left)||!ctx.repo.branches.iter().any(|b|b.name==d.source_ref&&b.oid==right)||
        (!d.native_observation.is_empty()&&d.native_observation.len()!=32){return Err(stale_direction());}
    super::config_overview::direct_context(ctx,tree)?;
    let original=ctx.opened_identity.ok_or_else(stale_direction)?;
    if ctx.repo.bare||ctx.repo.shallow||original[1]!=original[2]||original!=repository_identity(&ctx.repo)?{return Err(stale_direction());}
    let root=crate::worktree_capture::open_root(Path::new(&ctx.repo.git_dir))?;
    let meta=root.dir_metadata().map_err(|_|stale_direction())?;
    let identity=(CapMetadataExt::dev(&meta),CapMetadataExt::ino(&meta));let mount=dir_mount(&root)?;
    if identity!=original[1]{return Err(stale_direction());}
    let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;reader.require_fixed_root_identity(identity,mount)?;
    for key in ["HEAD.lock","packed-refs.lock","shallow","reftable"]{if super::commit_note::optional(root.symlink_metadata(key))?.is_some(){return Err(stale_direction());}}
    let locks=[format!("{}.lock",d.target_ref),format!("{}.lock",d.source_ref),"HEAD.lock".to_owned(),"packed-refs.lock".to_owned()];
    let unlocked=||->Result<()>{for lock in &locks{if reader.observe_entry_metadata(lock.as_bytes(),c)?.kind!=EntryKind::Missing{return Err(stale_direction());}}Ok(())};
    unlocked()?;
    let names=["HEAD",d.target_ref.as_str(),d.source_ref.as_str()];
    let expected=[format!("ref: {}\n",d.target_ref),format!("{left}\n"),format!("{right}\n")];
    let mut records=vec![];let mut hash=Sha256::new();hash.update(b"gitdock/current-merge-direction/v1");
    for (name,value) in names.iter().zip(expected.iter()){
        let item=reader.capture_merge_direct_ref(name.as_bytes(),c)?;
        if !matches!(&item.body,Body::Regular{bytes,..} if bytes.as_slice()==value.as_bytes()){return Err(stale_direction());}
        hash.update(item.merge_direction_digest()?);records.push(item);
    }
    for (name,item) in names.iter().zip(records.iter()){if reader.capture_merge_direct_ref(name.as_bytes(),c)?!=*item{return Err(stale_direction());}}
    unlocked()?;reader.require_fixed_root_identity(identity,mount)?;if original!=repository_identity(&ctx.repo)?{return Err(stale_direction());}
    let seal=hash.finalize().to_vec();
    if !d.native_observation.is_empty()&&d.native_observation!=seal{return Err(stale_direction());}
    Ok(Some(MergeDirectionBinding{target_ref:d.target_ref.clone(),source_ref:d.source_ref.clone(),native_observation:seal}))
}
pub(super) fn recheck(ctx:&Context,tree:&str,left:&str,right:&str,d:Option<&MergeDirectionBinding>,c:&Cancel)->Result<()>{
    if observe(ctx,tree,left,right,d,c)?.as_ref()!=d{return Err(stale_direction());}Ok(())
}
