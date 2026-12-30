//! Read-only metadata about registered local worktrees. Never opens a listed
//! path, acquires/deletes a worktree lock, prunes or switches a repository.
use super::*;
use crate::pb::{WorktreeListQuery,WorktreeList,WorktreeInfo};
const DISPLAY_MAX:usize=200;
const MAX_RECORDS:usize=10_000;

fn same_path(key:&[u8],root:&str)->bool{
    #[cfg(not(windows))]{key==root.as_bytes()}
    #[cfg(windows)]{
        fn normalized(value:&str)->String{
            let s=value.replace('\\',"/");
            if let Some(unc)=s.strip_prefix("//?/UNC/"){format!("//{unc}")}
            else{s.strip_prefix("//?/").unwrap_or(&s).to_owned()}
        }
        std::str::from_utf8(key).is_ok_and(|raw|normalized(raw)==normalized(root))
    }
}
fn parse_record(fields:&[&[u8]],oid_len:usize,root:&str)->Result<WorktreeInfo>{
    let key=fields.first().and_then(|s|s.strip_prefix(b"worktree ")).ok_or_else(failed)?;
    if key.is_empty()||key.len()>8192{return Err(failed());}
    let mut item=WorktreeInfo{path_key:key.to_vec(),display_path:path_display(key),
        current_path:same_path(key,root),..Default::default()};
    let mut have_head=false;let mut have_branch=false;
    for &field in &fields[1..]{
        if let Some(head)=field.strip_prefix(b"HEAD "){
            if have_head{return Err(failed());}have_head=true;
            let oid=std::str::from_utf8(head).map_err(|_|failed())?;
            if !is_oid(oid,oid_len){return Err(failed());}
            if head.iter().all(|b|*b==b'0'){item.unborn=true;}else{item.head_oid=oid.into();}
        }else if let Some(branch)=field.strip_prefix(b"branch "){
            if have_branch||branch.len()>4096||!branch.starts_with(b"refs/heads/")||branch.len()==b"refs/heads/".len(){return Err(failed());}
            have_branch=true;item.branch=display(&String::from_utf8_lossy(branch),256);
        }else if field==b"bare"{
            if item.bare{return Err(failed());}item.bare=true;
        }else if field==b"detached"{
            if item.detached{return Err(failed());}item.detached=true;
        }else if field==b"locked"||field.starts_with(b"locked "){
            if item.locked{return Err(failed());}item.locked=true;
            item.lock_reason=display(&String::from_utf8_lossy(field.strip_prefix(b"locked ").unwrap_or(b"")),256);
        }else if field==b"prunable"||field.starts_with(b"prunable "){
            if item.prunable{return Err(failed());}item.prunable=true;
            item.prunable_reason=display(&String::from_utf8_lossy(field.strip_prefix(b"prunable ").unwrap_or(b"")),256);
        }else{return Err(unsupported());}
    }
    if item.bare{
        if have_head||have_branch||item.detached||item.unborn{return Err(failed());}
    }else if !have_head||have_branch==item.detached||item.unborn&&!have_branch{return Err(failed());}
    Ok(item)
}
fn parse_worktrees(raw:&[u8],oid_len:usize,root:&str)->Result<(Vec<WorktreeInfo>,u32)>{
    if raw.is_empty(){return Err(failed());}
    let raw=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut seen=HashSet::new();let mut result=Vec::new();let mut record=Vec::new();
    for value in raw.split(|b|*b==0){
        if !value.is_empty(){if record.len()>=8{return Err(failed());}record.push(value);continue;}
        if record.is_empty(){return Err(failed());}
        let item=parse_record(&record,oid_len,root)?;record.clear();
        if !seen.insert(item.path_key.clone())||seen.len()>MAX_RECORDS{return Err(limited());}
        if result.len()<DISPLAY_MAX{result.push(item);}
    }
    if !record.is_empty()||seen.is_empty(){return Err(failed());}
    Ok((result,seen.len() as u32))
}
impl Git{
    pub async fn open_registered_worktree(&self,ctx:&Context,q:&crate::pb::WorktreeOpenQuery,cancel:Cancel)->Result<Context>{
        if !q.trusted{return Err(failure(ErrorCode::TrustRequired,"打开关联工作树前须确认可信来源"));}
        let list=self.worktree_list(ctx,&WorktreeListQuery{tree_id:q.tree_id.clone()},cancel.clone()).await?;
        let entry=list.entries.iter().find(|e|e.path_key==q.path_key).ok_or_else(||failure(ErrorCode::StaleContext,"工作树登记已变化，请刷新"))?;
        if q.expected_branch.is_empty()!=q.expected_head_oid.is_empty()||(!q.expected_branch.is_empty()&&(entry.branch!=q.expected_branch||entry.head_oid!=q.expected_head_oid)){return Err(failure(ErrorCode::StaleContext,"所选分支的工作树绑定已变化，请重新复核"));}
        if entry.prunable||entry.locked||entry.bare{return Err(failure(ErrorCode::Unsupported,"工作树可能失效、已锁定或为裸库，不能直接切换"));}
        let path=std::str::from_utf8(&entry.path_key).map_err(|_|unsupported())?;
        // Before Git discovery, verify a normal linked worktree's .git
        // pointer is confined to this already-approved common worktrees dir,
        // and its registration backlink is the exact chosen path.
        let stale=||failure(ErrorCode::StaleContext,"工作树链接或目录已变化，请刷新");
        let requested=Path::new(path);let root=requested.canonicalize().map_err(|_|stale())?;
        if !same_path(path.as_bytes(),&path_string(&root)?)||!root.is_dir(){return Err(stale());}
        if !entry.current_path{
            use cap_std::{ambient_authority,fs::Dir};
            use cap_fs_ext::DirExt;
            let root_dir=Dir::open_ambient_dir(&root,ambient_authority()).map_err(|_|stale())?;
            let link=super::commit_note::read_plain(&root_dir,".git",8192)?.ok_or_else(stale)?;
            let link=link.strip_suffix(b"\n").unwrap_or(&link);
            let raw=std::str::from_utf8(link.strip_prefix(b"gitdir: ").ok_or_else(stale)?).map_err(|_|stale())?;
            let target=root.join(raw);let actual=target.canonicalize().map_err(|_|stale())?;
            let common=Path::new(&ctx.repo.common_dir);let registered=common.join("worktrees");
            if actual.parent()!=Some(registered.as_path())||!actual.is_dir()||registered.canonicalize().map_err(|_|stale())?!=registered{return Err(stale());}
            let parent=Dir::open_ambient_dir(&registered,ambient_authority()).map_err(|_|stale())?;
            let dir=parent.open_dir_nofollow(actual.file_name().ok_or_else(stale)?).map_err(|_|stale())?;
            let back=super::commit_note::read_plain(&dir,"gitdir",8192)?.ok_or_else(stale)?;
            let back=std::str::from_utf8(back.strip_suffix(b"\n").unwrap_or(&back)).map_err(|_|stale())?;
            if actual.join(back).canonicalize().map_err(|_|stale())?!=root.join(".git"){return Err(stale());}
            let commondir=super::commit_note::read_plain(&dir,"commondir",8192)?.ok_or_else(stale)?;
            let commondir=std::str::from_utf8(commondir.strip_suffix(b"\n").unwrap_or(&commondir)).map_err(|_|stale())?;
            if actual.join(commondir).canonicalize().map_err(|_|stale())?!=common{return Err(stale());}
        }
        let candidate=self.open(path,true,cancel.clone()).await?;
        if candidate.repo.common_dir!=ctx.repo.common_dir||candidate.repo.head_oid!=entry.head_oid||
            candidate.repo.head_ref!=entry.branch||candidate.repo.bare!=entry.bare{
            return Err(failure(ErrorCode::StaleContext,"关联工作树位置、引用或公共库已变化，请刷新"));
        }
        Ok(candidate)
    }
    pub async fn worktree_list(&self,ctx:&Context,q:&WorktreeListQuery,cancel:Cancel)->Result<WorktreeList>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let args=["worktree","list","--porcelain","-z"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let (entries,total)=parse_worktrees(&raw,ctx.oid_len,&ctx.repo.root)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(WorktreeList{tree_id:q.tree_id.clone(),entries,total,truncated:total>DISPLAY_MAX as u32})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn registered_worktree_records_are_not_display_path_guesses(){
        let oid="a".repeat(40);let root="/repo";
        let good=format!("worktree {root}\0HEAD {oid}\0branch refs/heads/main\0\0worktree /linked\nname\0HEAD {oid}\0detached\0locked reason\0\0");
        let (entries,total)=parse_worktrees(good.as_bytes(),40,root).unwrap();
        assert_eq!(total,2);assert!(entries[0].current_path);assert_eq!(entries[1].path_key,b"/linked\nname");
        assert!(entries[1].display_path.contains("\\n"));assert!(entries[1].locked&&entries[1].detached);
        for invalid in [
            format!("worktree /r\0HEAD {oid}\0HEAD {oid}\0branch refs/heads/main\0\0"),
            format!("worktree /r\0HEAD {oid}\0detached\0branch refs/heads/main\0\0"),
            format!("worktree /r\0HEAD {oid}\0branch refs/heads/main\0"),
            format!("worktree /r\0HEAD {oid}\0branch refs/heads/main\0\0worktree /r\0HEAD {oid}\0detached\0\0"),
        ]{assert!(parse_worktrees(invalid.as_bytes(),40,root).is_err());}
    }
}
