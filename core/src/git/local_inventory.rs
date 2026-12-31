//! Read-only metadata about registered local worktrees. Never opens a listed
//! path, acquires/deletes a worktree lock, prunes or switches a repository.
use super::*;
use crate::pb::{WorktreeListQuery,WorktreeList,WorktreeInfo};
use std::collections::BTreeMap;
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
type NativeBranches=BTreeMap<Vec<u8>,Vec<u8>>;
fn parse_worktrees(raw:&[u8],oid_len:usize,root:&str)->Result<(Vec<WorktreeInfo>,u32)>{
    let (entries,total,_)=parse_worktrees_bounded(raw,oid_len,root,DISPLAY_MAX,false)?;
    Ok((entries,total))
}
fn parse_worktrees_bounded(raw:&[u8],oid_len:usize,root:&str,retain:usize,raw_branches:bool)
    ->Result<(Vec<WorktreeInfo>,u32,NativeBranches)>{
    if raw.is_empty(){return Err(failed());}
    let raw=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut seen=HashSet::new();let mut result=Vec::new();let mut record=Vec::new();let mut branches=NativeBranches::new();
    for value in raw.split(|b|*b==0){
        if !value.is_empty(){if record.len()>=8{return Err(failed());}record.push(value);continue;}
        if record.is_empty(){return Err(failed());}
        let item=parse_record(&record,oid_len,root)?;
        if !seen.insert(item.path_key.clone())||seen.len()>MAX_RECORDS{return Err(limited());}
        if result.len()<retain{
            // Native branch bytes are retained only for the opt-in catalog's
            // private identity comparison, never as display or response data.
            if raw_branches{
                let raw=record.iter().find_map(|field|field.strip_prefix(b"branch ")).unwrap_or(b"");
                branches.insert(item.path_key.clone(),raw.to_vec());
            }
            result.push(item);
        }
        record.clear();
    }
    if !record.is_empty()||seen.is_empty(){return Err(failed());}
    Ok((result,seen.len() as u32,branches))
}
// All entries only for an explicit catalog read, under the existing native
// output/record bounds. Not a path handle, open token, or retained authority.
#[derive(PartialEq)]
pub(super) struct WorktreeCatalog{
    pub(super) entries:Vec<WorktreeInfo>,
    branches:NativeBranches,
    snapshot:Vec<u8>,
}
impl WorktreeCatalog{
    pub(super) fn page(&self,tree_id:&str,offset:u32)->Result<WorktreeList>{
        let start=offset as usize;
        if start>=self.entries.len()||start%DISPLAY_MAX!=0{return Err(invalid());}
        let end=start.checked_add(DISPLAY_MAX).ok_or_else(limited)?.min(self.entries.len());
        Ok(WorktreeList{tree_id:tree_id.into(),entries:self.entries[start..end].to_vec(),
            total:self.entries.len() as u32,truncated:end<self.entries.len(),
            catalog_snapshot:self.snapshot.clone(),page_offset:offset})
    }
    pub(super) fn matches_snapshot(&self,expected:&[u8])->bool{self.snapshot.as_slice()==expected}
    pub(super) fn matches_opened(&self,entry:&WorktreeInfo,opened:&Context,object_format:&str)->bool{
        // The porcelain bare record carries no HEAD/ref witness. It cannot
        // prove this stronger opt-in identity; ordinary legacy inventory is
        // still supported. Compare the raw branch, not its lossy display label.
        !entry.bare&&!entry.prunable&&!opened.repo.bare&&opened.repo.object_format==object_format&&
            entry.head_oid==opened.repo.head_oid&&entry.unborn==opened.repo.head_oid.is_empty()&&
            entry.detached==opened.head_ref_raw.is_empty()&&
            self.branches.get(&entry.path_key).is_some_and(|raw|raw.as_slice()==opened.head_ref_raw.as_bytes())&&
            entry.branch==opened.repo.head_ref
    }
}
fn catalog_digest(git:&Git,ctx:&Context,raw:&[u8])->Vec<u8>{
    // Domain-separated, length-delimited current repository/worktree scope
    // plus actual complete validated native bytes (including undisplayed
    // fields). Observation identity only; no authentication or persistence.
    // A UI must separately bind its generation/selection epoch. Identical
    // repeated observations cannot prove absence of a transient external ABA.
    let mut hash=Sha256::new();hash.update(b"GitDock related worktree catalog v1\0");
    for field in [git.exe.as_os_str().as_encoded_bytes(),git.version.as_bytes(),
        ctx.repo.repo_id.as_bytes(),ctx.repo.tree_id.as_bytes(),ctx.repo.root.as_bytes(),
        ctx.repo.git_dir.as_bytes(),ctx.repo.common_dir.as_bytes(),ctx.repo.object_format.as_bytes(),
        ctx.repo.head_oid.as_bytes(),ctx.head_ref_raw.as_bytes(),raw]{
        hash.update((field.len() as u64).to_be_bytes());hash.update(field);
    }
    hash.finalize().to_vec()
}
fn catalog_absolute_key(raw:&[u8])->bool{
    #[cfg(unix)]{
        use std::os::unix::ffi::OsStrExt;
        Path::new(std::ffi::OsStr::from_bytes(raw)).is_absolute()
    }
    #[cfg(not(unix))]{
        std::str::from_utf8(raw).is_ok_and(|path|Path::new(path).is_absolute())
    }
}
fn valid_catalog_request(q:&WorktreeListQuery)->bool{
    if !q.capture_catalog{return q.catalog_snapshot.is_empty()&&q.page_offset==0;}
    let offset=q.page_offset as usize;
    offset<MAX_RECORDS&&offset%DISPLAY_MAX==0&&
        ((q.catalog_snapshot.is_empty()&&offset==0)||q.catalog_snapshot.len()==32)
}
impl Git{
    pub async fn open_registered_worktree(&self,ctx:&Context,q:&crate::pb::WorktreeOpenQuery,cancel:Cancel)->Result<Context>{
        if !q.trusted{return Err(failure(ErrorCode::TrustRequired,"打开关联工作树前须确认可信来源"));}
        let list=self.worktree_list(ctx,&WorktreeListQuery{tree_id:q.tree_id.clone(),..Default::default()},cancel.clone()).await?;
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
    async fn worktree_inventory_bytes(&self,ctx:&Context,tree_id:&str,cancel:&Cancel)->Result<Vec<u8>>{
        self.check_context(ctx,tree_id,cancel).await?;
        let args=["worktree","list","--porcelain","-z"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        Ok(raw)
    }
    pub(super) async fn worktree_catalog(&self,ctx:&Context,tree_id:&str,cancel:&Cancel)->Result<WorktreeCatalog>{
        let raw=Box::pin(self.worktree_inventory_bytes(ctx,tree_id,cancel)).await?;
        let (mut entries,total,branches)=parse_worktrees_bounded(&raw,ctx.oid_len,&ctx.repo.root,MAX_RECORDS,true)?;
        if entries.len()!=total as usize||branches.len()!=entries.len()||
            entries.iter().any(|e|!catalog_absolute_key(&e.path_key)){return Err(failed());}
        let snapshot=catalog_digest(self,ctx,&raw);
        // New opt-in pages use a stable exact raw-key order, current registration
        // first when actually identified. The legacy first-200 native order
        // remains unchanged. No display string is used for sort or membership.
        entries.sort_by(|a,b|b.current_path.cmp(&a.current_path).then_with(||a.path_key.cmp(&b.path_key)));
        self.check_context(ctx,tree_id,cancel).await?;
        let catalog=WorktreeCatalog{entries,branches,snapshot};
        let mut current=catalog.entries.iter().filter(|e|e.current_path);
        let stale=||failure(ErrorCode::StaleContext,"当前打开工作树登记或 HEAD 已变化；请重新打开");
        let observed=current.next().ok_or_else(stale)?;
        if current.next().is_some(){return Err(stale());}
        if observed.bare&&ctx.repo.bare{return Err(failure(ErrorCode::Unsupported,"裸库登记未给出 HEAD 或引用证据；无法核验目录续页范围"));}
        if !catalog.matches_opened(observed,ctx,&ctx.repo.object_format){return Err(stale());}
        Ok(catalog)
    }
    pub async fn worktree_list(&self,ctx:&Context,q:&WorktreeListQuery,cancel:Cancel)->Result<WorktreeList>{
        if !valid_catalog_request(q){return Err(invalid());}
        if q.capture_catalog{
            let first=Box::pin(self.worktree_catalog(ctx,&q.tree_id,&cancel)).await?;
            if !q.catalog_snapshot.is_empty()&&!first.matches_snapshot(&q.catalog_snapshot){
                return Err(failure(ErrorCode::StaleContext,"关联工作树目录已变化；请刷新"));
            }
            let page=first.page(&q.tree_id,q.page_offset)?;
            let second=Box::pin(self.worktree_catalog(ctx,&q.tree_id,&cancel)).await?;
            if first!=second{return Err(failure(ErrorCode::StaleContext,"关联工作树目录已变化；请刷新"));}
            return Ok(page);
        }
        // Preserve the legacy query's single native invocation, native order,
        // first-200 contents and exact default wire response.
        let raw=Box::pin(self.worktree_inventory_bytes(ctx,&q.tree_id,&cancel)).await?;
        let (entries,total)=parse_worktrees(&raw,ctx.oid_len,&ctx.repo.root)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(WorktreeList{tree_id:q.tree_id.clone(),entries,total,truncated:total>DISPLAY_MAX as u32,..Default::default()})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn catalog_request_bounds_reject_unbound_and_overflowing_offsets(){
        let mut q=WorktreeListQuery{tree_id:"tree".into(),..Default::default()};
        assert!(valid_catalog_request(&q));
        q.page_offset=200;assert!(!valid_catalog_request(&q));
        q.capture_catalog=true;assert!(!valid_catalog_request(&q));
        q.catalog_snapshot=vec![0;31];assert!(!valid_catalog_request(&q));
        q.catalog_snapshot=vec![0;32];assert!(valid_catalog_request(&q));
        for invalid_offset in [1,199,201,10_000,u32::MAX]{
            q.page_offset=invalid_offset;assert!(!valid_catalog_request(&q));
        }
        q.page_offset=0;q.catalog_snapshot.clear();assert!(valid_catalog_request(&q));
        q.capture_catalog=false;q.catalog_snapshot=vec![0;32];assert!(!valid_catalog_request(&q));
        assert!(!catalog_absolute_key(b"relative/path"));
        #[cfg(unix)]assert!(catalog_absolute_key(b"/fixture/\xff"));
    }
    #[test]
    fn catalog_parser_retains_all_and_rejects_duplicate_beyond_legacy_page(){
        // Structural parser fixture only; actual >200 registration proof
        // belongs to the independent native and product IPC integration tests.
        let oid="a".repeat(40);let mut raw=Vec::new();
        for i in 0..DISPLAY_MAX+2{
            raw.extend(format!("worktree /w/{i:04}\0HEAD {oid}\0detached\0\0").as_bytes());
        }
        let (first,total)=parse_worktrees(&raw,40,"/w/0000").unwrap();
        let (all,complete,branches)=parse_worktrees_bounded(&raw,40,"/w/0000",MAX_RECORDS,true).unwrap();
        assert_eq!(branches.len(),all.len());assert!(branches.values().all(|raw|raw.is_empty()));
        assert_eq!(first.len(),DISPLAY_MAX);assert_eq!(complete,total);
        assert_eq!(all.len(),DISPLAY_MAX+2);assert_eq!(all[..DISPLAY_MAX],first);
        raw.extend(format!("worktree /w/0000\0HEAD {oid}\0detached\0\0").as_bytes());
        assert!(parse_worktrees(&raw,40,"/w/0000").is_err());
        assert!(parse_worktrees_bounded(&raw,40,"/w/0000",MAX_RECORDS,true).is_err());
    }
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
