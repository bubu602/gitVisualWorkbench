//! GD151/152: selected local path metadata and existing approved native Git
//! capability only. No source/destination mutation, network query, source
//! content read, bridge invocation, or execution token.
use super::*;
use crate::pb::{MigrationBridgeKind as B, MigrationSourceKind as S,
    MigrationTargetReviewQuery, MigrationTargetReview, SelectedStreamTargetQuery, SelectedStreamTargetReview};
use prost::Message;
use sha2::{Digest,Sha256};

impl Git {
    pub async fn selected_stream_target(&self,ctx:&Context,q:&SelectedStreamTargetQuery,c:Cancel)->Result<SelectedStreamTargetReview>{
        if !q.explicitly_read_selected||(!q.expected_observation_id.is_empty()&&!is_oid(&q.expected_observation_id,64)){return Err(invalid());}
        let old_error=|e:Failure|if !q.expected_observation_id.is_empty()&&e.code!=ErrorCode::Canceled as i32{failure(ErrorCode::StaleContext,"所选历史流或目标无法再次核验；旧预检已失效，请重新选择")}else{e};
        super::config_overview::direct_context(ctx,&q.tree_id).map_err(&old_error)?;
        if ctx.opened_identity!=Some(preview_context_identity(ctx).map_err(&old_error)?){return Err(stale_selection());}
        #[cfg(target_os="linux")]
        {Box::pin(self.selected_stream_target_linux(ctx,q,c)).await}
        #[cfg(not(target_os="linux"))]
        {let _=c;Err(failure(ErrorCode::Unsupported,"当前平台未验证真实目标与输入文件的无链接物理身份；不会将其视为空目标"))}
    }
    pub async fn migration_target_review(&self,ctx:&Context,q:&MigrationTargetReviewQuery,c:Cancel)->Result<MigrationTargetReview>{
        let kind=B::try_from(q.kind).map_err(|_|invalid())?;
        let source=S::try_from(q.source).map_err(|_|invalid())?;
        if !q.explicitly_selected || !is_oid(&q.input_id,32) ||
            (!q.expected_observation_id.is_empty()&&!is_oid(&q.expected_observation_id,64)) ||
            !matches!((kind,source,q.mode),(B::Svn,S::Local|S::Network,1|2)|(B::P4,S::Depot,1|2)) ||
            (source==S::Local)!=!q.local_source_directory.is_empty(){
            return Err(invalid());
        }
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        if ctx.opened_identity!=Some(preview_context_identity(ctx)?) {return Err(stale_selection());}
        #[cfg(target_os="linux")]
        {Box::pin(self.migration_target_review_linux(ctx,q,kind,source,c)).await}
        #[cfg(not(target_os="linux"))]
        {let _=(kind,source,c);Err(failure(ErrorCode::Unsupported,"此平台尚未验证所选目录的无链接、物理身份与可访问性；不得将其视为空目标"))}
    }
}
fn stale_selection()->Failure{failure(ErrorCode::StaleContext,"迁移输入、目录身份或环境观察发生变化；旧预检无效，请重新检查")}

#[cfg(target_os="linux")]
pub(super) use linux::selected_pack_file;
#[cfg(target_os="linux")]
mod linux {
use super::*;
use crate::pb::{MigrationPathState as P,MigrationDependencyState as D};
use cap_fs_ext::{DirExt,MetadataExt as CapMetadataExt};
use cap_std::{ambient_authority,fs::{Dir,Metadata as CapMetadata,MetadataExt as UnixCapMetadata}};
use std::{ffi::OsString,fs,io::{self,Read},os::{fd::AsRawFd,unix::{ffi::OsStringExt,fs::MetadataExt}},path::{Component,Path,PathBuf}};
const MOUNTS_MAX:usize=2*1024*1024;
const DEPENDENCY_PATH_MAX:usize=128;
type Identity=(u64,u64,u64);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Stamp{identity:Identity,mode:u32,nlink:u64,mtime:(i64,i64),ctime:(i64,i64)}
#[derive(Clone,Debug,PartialEq,Eq)]
struct Seal{state:P,chain:Vec<Identity>,leaf:Option<Stamp>}
struct Walk{seal:Seal,dir:Option<Dir>}
fn cancel(c:&Cancel)->Result<()>{if *c.borrow(){Err(canceled())}else{Ok(())}}
fn path(raw:&str)->Result<PathBuf>{
    if raw.len()>4096||!raw.starts_with('/')||raw=="/"||
        raw.chars().any(|x|x.is_control()||matches!(x,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||
        raw[1..].split('/').any(|p|p.is_empty()||p=="."||p==".."||p.contains('\\')||p.len()>255)||
        raw[1..].split('/').count()>64{return Err(invalid());}
    Ok(PathBuf::from(raw))
}
fn meta_id(m:&CapMetadata)->(u64,u64){(CapMetadataExt::dev(m),CapMetadataExt::ino(m))}
fn stamp(dir:&Dir)->Result<Stamp>{
    let f=dir.try_clone().map_err(|_|failed())?.into_std_file();
    let md=f.metadata().map_err(|_|failed())?;
    if !md.is_dir(){return Err(stale_selection());}
    let mount=crate::worktree_capture::mount_id(&f)?;
    Ok(Stamp{identity:(MetadataExt::dev(&md),MetadataExt::ino(&md),mount),mode:md.mode(),nlink:MetadataExt::nlink(&md),
        mtime:(md.mtime(),md.mtime_nsec()),ctime:(md.ctime(),md.ctime_nsec())})
}
#[derive(Clone)]
struct Mount{id:u64,root:PathBuf,point:PathBuf,filesystem:String,device:String}
fn decode_mount(raw:&str)->Result<PathBuf>{
    let bytes=raw.as_bytes();let mut out=Vec::with_capacity(bytes.len());let mut i=0;
    while i<bytes.len(){
        if bytes[i]==b'\\'{
            if i+3>=bytes.len()||!bytes[i+1..i+4].iter().all(|b|matches!(b,b'0'..=b'7')){return Err(unsupported());}
            let d=(bytes[i+1]-b'0') as u16*64+(bytes[i+2]-b'0') as u16*8+(bytes[i+3]-b'0') as u16;
            if d>255||d==0{return Err(unsupported());}out.push(d as u8);i+=4;
        }else{out.push(bytes[i]);i+=1;}
    }
    let p=PathBuf::from(OsString::from_vec(out));if !p.is_absolute(){return Err(unsupported());}Ok(p)
}
fn mounts()->Result<Vec<Mount>>{
    // Read only bounded OS mount metadata; reject unknown, network and
    // automount filesystems before touching selected path components.
    let mut raw=Vec::new();fs::File::open("/proc/self/mountinfo").map_err(|_|unsupported())?
        .take((MOUNTS_MAX+1) as u64).read_to_end(&mut raw).map_err(|_|unsupported())?;
    if raw.len()>MOUNTS_MAX{return Err(limited());}
    let text=std::str::from_utf8(&raw).map_err(|_|unsupported())?;
    let mut result=Vec::new();
    for line in text.lines(){
        let (left,right)=line.split_once(" - ").ok_or_else(unsupported)?;
        let f=left.split_ascii_whitespace().collect::<Vec<_>>();
        if f.len()<6{return Err(unsupported());}
        result.push(Mount{id:f[0].parse().map_err(|_|unsupported())?,root:decode_mount(f[3])?,
            point:decode_mount(f[4])?,filesystem:right.split_ascii_whitespace().next().ok_or_else(unsupported)?.into(),device:f[2].into()});
        if result.len()>8192{return Err(limited());}
    }
    Ok(result)
}
fn mount_for<'a>(mounts:&'a[Mount],p:&Path)->Option<&'a Mount>{
    let mut matches=mounts.iter().filter(|v|p.starts_with(&v.point)).collect::<Vec<_>>();
    matches.sort_by_key(|v|std::cmp::Reverse(v.point.components().count()));
    let first=*matches.first()?;
    if matches.get(1).is_some_and(|m|m.point==first.point)||
        !matches!(first.filesystem.as_str(),"ext2"|"ext3"|"ext4"|"xfs"|"btrfs"|"tmpfs"|"overlay")||
        (first.point!=Path::new("/")&&(first.root!=Path::new("/")||
            mounts.iter().any(|m|m.id!=first.id&&m.device==first.device&&m.root==first.root))){return None;}
    Some(first)
}
fn exact_open_name(dir:&Dir,expected:&Path)->Result<()> {
    let handle=dir.try_clone().map_err(|_|failed())?.into_std_file();
    let link=fs::read_link(format!("/proc/self/fd/{}",handle.as_raw_fd())).map_err(|_|unsupported())?;
    if link!=expected{return Err(stale_selection());}Ok(())
}
fn issue(state:P,chain:Vec<Identity>,leaf:Option<Stamp>)->Walk{Walk{seal:Seal{state,chain,leaf},dir:None}}
fn unavailable(e:&io::Error)->P{
    match e.kind(){io::ErrorKind::NotFound=>P::Missing,io::ErrorKind::PermissionDenied=>P::Inaccessible,_=>P::Unsafe}
}
fn walk(p:&Path,table:&[Mount],c:&Cancel)->Result<Walk>{
    cancel(c)?;
    let Some(root_mount)=mount_for(table,Path::new("/"))else{return Ok(issue(P::Unsafe,vec![],None));};
    let mut dir=Dir::open_ambient_dir("/",ambient_authority()).map_err(|_|unsupported())?;
    exact_open_name(&dir,Path::new("/"))?;
    let mut observed=stamp(&dir)?;
    if observed.identity.2!=root_mount.id{return Err(stale_selection());}
    let mut chain=vec![observed.identity];let mut prefix=PathBuf::from("/");
    for component in p.components().skip(1){
        cancel(c)?;
        let Component::Normal(name)=component else{return Err(invalid());};
        prefix.push(name);
        let Some(expected)=mount_for(table,&prefix)else{return Ok(issue(P::Unsafe,chain,None));};
        let md=match dir.symlink_metadata(name){Ok(v)=>v,Err(e)=>return Ok(issue(unavailable(&e),chain,None))};
        if !md.is_dir()||md.file_type().is_symlink(){return Ok(issue(P::Unsafe,chain,None));}
        let child=match dir.open_dir_nofollow(name){Ok(v)=>v,Err(e)=>return Ok(issue(unavailable(&e),chain,None))};
        exact_open_name(&child,&prefix)?;
        let actual=stamp(&child)?;
        let (dev,ino)=meta_id(&md);
        if (dev,ino)!=(actual.identity.0,actual.identity.1)||actual.identity.2!=expected.id{return Err(stale_selection());}
        // When there is no known mount boundary, the opened path must remain
        // on the exact existing mount. Same-device bind aliases not accepted.
        if expected.id==observed.identity.2&&actual.identity.0!=observed.identity.0{return Err(stale_selection());}
        dir=child;observed=actual;chain.push(observed.identity);
    }
    Ok(Walk{seal:Seal{state:P::DirectoryObserved,chain,leaf:Some(observed)},dir:Some(dir)})
}
fn same_physical(a:Identity,b:Identity)->bool{(a.0,a.1)==(b.0,b.1)}
fn overlap(a:&Seal,b:&Seal)->bool{
    if a.state!=P::DirectoryObserved||b.state!=P::DirectoryObserved{return false;}
    let (Some(x),Some(y))=(a.leaf,b.leaf)else{return false;};
    a.chain.iter().any(|v|same_physical(*v,y.identity))||b.chain.iter().any(|v|same_physical(*v,x.identity))
}
fn lexical(a:&Path,b:&Path)->bool{a.starts_with(b)||b.starts_with(a)}
fn observe(mut w:Walk,target:bool,c:&Cancel)->Result<Seal>{
    cancel(c)?;
    if let Some(dir)=w.dir.take(){
        let before=stamp(&dir)?;
        let state=match dir.entries(){
            Err(e)=>unavailable(&e),
            Ok(mut entries)=>match entries.next(){
                Some(Err(e))=>unavailable(&e),Some(Ok(_))=>if target{P::Nonempty}else{P::DirectoryObserved},
                None=>if target{P::Empty}else{P::DirectoryObserved},
            },
        };
        let after=stamp(&dir)?;
        if before!=after||w.seal.leaf!=Some(before){return Err(stale_selection());}
        w.seal.state=state;
    }
    Ok(w.seal)
}
#[derive(Clone,Debug,PartialEq,Eq)]
struct Dependency{state:D,seal:String}
fn dependency(name:&str,table:&[Mount],c:&Cancel)->Result<Dependency>{
    let Some(raw)=std::env::var_os("PATH")else{return Ok(Dependency{state:D::Unverified,seal:String::new()});};
    let mut hash=Sha256::new();use std::os::unix::ffi::OsStrExt;
    hash.update(raw.as_os_str().as_bytes());
    let(mut uncertain,mut count)=(false,0);
    for entry in std::env::split_paths(&raw){
        cancel(c)?;count+=1;if count>DEPENDENCY_PATH_MAX{uncertain=true;break;}
        let Some(raw)=entry.to_str()else{uncertain=true;continue;};
        let Ok(p)=path(raw)else{uncertain=true;continue;};
        let w=walk(&p,table,c)?;hash.update(format!("{:?}{:?}",w.seal.state,w.seal.chain).as_bytes());
        let Some(dir)=w.dir else{if w.seal.state!=P::Missing{uncertain=true;}continue;};
        match dir.symlink_metadata(name){
            Ok(md) if md.is_file()&&!md.file_type().is_symlink()&&UnixCapMetadata::mode(&md)&0o111!=0=>{
                // PATH visibility only; never open file content or run it.
                hash.update(format!("{:?}",(meta_id(&md),UnixCapMetadata::mode(&md),UnixCapMetadata::nlink(&md),
                    md.len(),UnixCapMetadata::mtime(&md),UnixCapMetadata::mtime_nsec(&md),
                    UnixCapMetadata::ctime(&md),UnixCapMetadata::ctime_nsec(&md))).as_bytes());
                return Ok(Dependency{state:D::ExecutableFileObserved,seal:format!("{:x}",hash.finalize())});
            }
            Ok(_)=>{uncertain=true;},
            Err(e)=>{if e.kind()!=io::ErrorKind::NotFound{uncertain=true;}},
        }
    }
    Ok(Dependency{state:if uncertain{D::Unverified}else{D::NotFound},seal:format!("{:x}",hash.finalize())})
}
#[derive(Clone,Debug,PartialEq,Eq)]
struct Inputs{source:Seal,target:Seal,dependency:Dependency,protected:Vec<Identity>}
fn inputs(ctx:&Context,source:&Option<PathBuf>,target:&Path,name:&str,c:&Cancel)->Result<Inputs>{
    let table=mounts()?;
    let roots=[ctx.cwd.as_path(),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir)];
    let mut protected=Vec::new();
    for root in roots{
        let w=walk(root,&table,c)?;
        if w.dir.is_none(){
            // An intentionally unsupported repository mount is not evidence of
            // a changing selection. Preserve the strict mount identity policy
            // (including duplicate mount points and bind aliases), but report
            // the unsupported boundary rather than an indefinite stale retry.
            if w.seal.state==P::Unsafe{return Err(failure(ErrorCode::Unsupported,"当前仓库目录或挂载边界未通过安全核验（例如重复挂载或绑定别名）；不能核验迁移路径"));}
            return Err(stale_selection());
        }
        protected.push(w.seal);
    }
    let source_lexical=source.as_ref().is_some_and(|p|roots.iter().any(|r|lexical(p,r)));
    let target_lexical=roots.iter().any(|r|lexical(target,r))||source.as_ref().is_some_and(|p|lexical(p,target));
    let mut src=match source{
        None=>issue(P::RemoteNotChecked,vec![],None),
        Some(_) if source_lexical=>issue(P::Overlap,vec![],None),
        Some(p)=>walk(p,&table,c)?,
    };
    let mut dst=if target_lexical{issue(P::Overlap,vec![],None)}else{walk(target,&table,c)?};
    if protected.iter().any(|r|overlap(&src.seal,r)){src=issue(P::Overlap,vec![],None);}
    if protected.iter().any(|r|overlap(&dst.seal,r))||overlap(&dst.seal,&src.seal){dst=issue(P::Overlap,vec![],None);}
    Ok(Inputs{source:observe(src,false,c)?,target:observe(dst,true,c)?,dependency:dependency(name,&table,c)?,
        protected:protected.iter().map(|v|v.leaf.unwrap().identity).collect()})
}
// GD141 shares the exact no-follow path/mount walk, but never scans PATH,
// invokes a bridge, reads a directory's entry names or writes the selected target.
fn stream_roots(ctx:&Context,table:&[Mount],c:&Cancel)->Result<Vec<Seal>>{
    [ctx.cwd.as_path(),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir)].into_iter().map(|root|{
        let w=walk(root,table,c)?;if w.dir.is_none(){return Err(unsupported());}Ok(w.seal)
    }).collect()
}
fn selected_target(ctx:&Context,p:&Path,table:&[Mount],protected:&[Seal],c:&Cancel)->Result<Seal>{
    if [ctx.cwd.as_path(),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir)].into_iter().any(|r|lexical(p,r)){return Ok(issue(P::Overlap,vec![],None).seal);}
    let w=walk(p,table,c)?;
    if protected.iter().any(|r|overlap(&w.seal,r)){return Ok(issue(P::Overlap,vec![],None).seal);}
    // Do not treat an empty subdirectory of another ordinary/bare repo as an
    // independent migration directory. Observe only fixed metadata names.
    if w.dir.is_some(){for ancestor in p.ancestors(){
        cancel(c)?;let a=walk(ancestor,table,c)?;let Some(dir)=a.dir else{return Ok(issue(P::Unsafe,vec![],None).seal)};
        if ancestor.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(".git")){return Ok(issue(P::Unsafe,vec![],None).seal);}
        let exists=|name:&str|->Result<bool>{match dir.symlink_metadata(name){Ok(_)=>Ok(true),Err(e)if e.kind()==io::ErrorKind::NotFound=>Ok(false),Err(_)=>Err(unsupported())}};
        if exists(".git")?||(exists("HEAD")?&&exists("objects")?&&exists("refs")?){return Ok(issue(P::Unsafe,vec![],None).seal);}
    }}
    observe(w,true,c)
}
#[derive(Clone,Debug,PartialEq,Eq)]
struct StreamSeal{parent:Seal,stamp:Stamp,bytes:u64,digest:String}
#[derive(Clone,Copy,PartialEq,Eq)]
enum SelectedInput{Stream,Pack}
fn selected_file_capture(ctx:&Context,p:&Path,table:&[Mount],protected:&[Seal],c:&Cancel,kind:SelectedInput)->Result<(StreamSeal,Vec<u8>)>{
    use cap_fs_ext::{FollowSymlinks,OpenOptionsFollowExt};use cap_std::fs::{OpenOptions,OpenOptionsExt};
    let (extension,min_size)=match kind{SelectedInput::Stream=>("stream",13),SelectedInput::Pack=>("pack",0)};
    if p.extension().and_then(|x|x.to_str())!=Some(extension)||[ctx.cwd.as_path(),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir)].into_iter().any(|r|lexical(p,r)){return Err(invalid());}
    let parent=p.parent().ok_or_else(invalid)?;let name=p.file_name().ok_or_else(invalid)?;let w=walk(parent,table,c)?;let dir=w.dir.ok_or_else(unsupported)?;
    if protected.iter().any(|r|r.leaf.is_some_and(|leaf|w.seal.chain.iter().any(|v|same_physical(*v,leaf.identity)))){return Err(unsupported());}
    let selected=dir.symlink_metadata(name).map_err(|_|unsupported())?;
    const CAP:u64=384*1024;
    if !selected.is_file()||selected.file_type().is_symlink()||UnixCapMetadata::nlink(&selected)!=1||selected.len()<min_size||selected.len()>CAP{return Err(unsupported());}
    let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let mut f=dir.open_with(name,&opts).map_err(|_|unsupported())?.into_std();
    let capture=|f:&fs::File|->Result<(Stamp,u64)>{let m=f.metadata().map_err(|_|failed())?;if !m.is_file()||std::os::unix::fs::MetadataExt::nlink(&m)!=1||m.len()<min_size||m.len()>CAP{return Err(unsupported());}
        let mount=crate::worktree_capture::mount_id(f)?;if Some(mount)!=w.seal.leaf.map(|v|v.identity.2){return Err(unsupported());}
        let absolute=fs::read_link(format!("/proc/self/fd/{}",f.as_raw_fd())).map_err(|_|unsupported())?;if absolute!=p{return Err(stale_selection());}
        Ok((Stamp{identity:(std::os::unix::fs::MetadataExt::dev(&m),std::os::unix::fs::MetadataExt::ino(&m),mount),mode:m.mode(),nlink:std::os::unix::fs::MetadataExt::nlink(&m),mtime:(m.mtime(),m.mtime_nsec()),ctime:(m.ctime(),m.ctime_nsec())},m.len()))};
    let exact_meta=|m:&CapMetadata,stamp:&Stamp,size:u64|m.is_file()&&meta_id(m)==(stamp.identity.0,stamp.identity.1)&&m.len()==size&&UnixCapMetadata::nlink(m)==stamp.nlink&&UnixCapMetadata::mode(m)==stamp.mode&&(UnixCapMetadata::mtime(m),UnixCapMetadata::mtime_nsec(m))==stamp.mtime&&(UnixCapMetadata::ctime(m),UnixCapMetadata::ctime_nsec(m))==stamp.ctime;
    let (before,size)=capture(&f)?;if !exact_meta(&selected,&before,size){return Err(stale_selection());}
    cancel(c)?;let mut bytes=Vec::new();(&mut f).take(CAP+1).read_to_end(&mut bytes).map_err(|_|failed())?;cancel(c)?;
    if bytes.len()as u64!=size||kind==SelectedInput::Stream&&!bytes.starts_with(b"feature done\n")||capture(&f)?!=(before,size)||stamp(&dir)?!=w.seal.leaf.ok_or_else(stale_selection)?{return Err(stale_selection());}
    let end=dir.symlink_metadata(name).map_err(|_|stale_selection())?;if !exact_meta(&end,&before,size){return Err(stale_selection());}
    let digest=format!("{:x}",Sha256::digest(&bytes));Ok((StreamSeal{parent:w.seal,stamp:before,bytes:size,digest},bytes))
}
fn stream_capture(ctx:&Context,p:&Path,table:&[Mount],protected:&[Seal],c:&Cancel)->Result<(StreamSeal,Vec<u8>)>{
    selected_file_capture(ctx,p,table,protected,c,SelectedInput::Stream)
}
// GD139 exact selected .pack capture. The only caller receives bounded raw
// bytes and a digest binding physical metadata, not arbitrary file access.
pub(in crate::git) fn selected_pack_file(ctx:&Context,raw:&str,c:&Cancel)->Result<(String,Vec<u8>)>{
    let p=path(raw)?;let table=mounts()?;let protected=stream_roots(ctx,&table,c)?;
    let (seal,bytes)=selected_file_capture(ctx,&p,&table,&protected,c,SelectedInput::Pack)?;
    let mut h=Sha256::new();h.update(b"gitdock/selected-pack-file/v1");h.update(format!("{:?}",seal).as_bytes());
    Ok((format!("{:x}",h.finalize()),bytes))
}
impl Git{
    pub(super) async fn selected_stream_target_linux(&self,ctx:&Context,q:&SelectedStreamTargetQuery,c:Cancel)->Result<SelectedStreamTargetReview>{
        // An old observation is not valid if the selected file or directory
        // can no longer be reopened/verified (removed, unreadable, replaced
        // by a link, or unsafe mount). Do not imply a particular change cause.
        let stale=||failure(ErrorCode::StaleContext,"所选历史流或目标无法再次核验；旧预检已失效，请重新选择");
        let old_error=|e:Failure|if !q.expected_observation_id.is_empty()&&e.code!=ErrorCode::Canceled as i32{stale()}else{e};
        let after_error=|e:Failure|if e.code!=ErrorCode::Canceled as i32{stale()}else{e};
        let src=path(&q.stream_path).map_err(&old_error)?;
        if src.extension().and_then(|x|x.to_str())!=Some("stream"){return Err(old_error(invalid()));}
        let dst=path(&q.target_directory).map_err(&old_error)?;let table=mounts().map_err(&old_error)?;let protected=stream_roots(ctx,&table,&c).map_err(&old_error)?;
        let target=selected_target(ctx,&dst,&table,&protected,&c).map_err(&old_error)?;
        if target.state!=P::Empty||src.starts_with(&dst){
            if !q.expected_observation_id.is_empty(){return Err(stale());}
            return Ok(SelectedStreamTargetReview{selection:Some(q.clone()),target_state:if src.starts_with(&dst){P::Overlap as i32}else{target.state as i32},..Default::default()});
        }
        let temp=std::env::temp_dir().canonicalize().map_err(|_|old_error(unsupported()))?;let temp_walk=walk(&temp,&table,&c).map_err(&old_error)?;
        if temp_walk.dir.is_none()||temp.starts_with(&dst)||target.leaf.is_some_and(|leaf|temp_walk.seal.chain.iter().any(|v|same_physical(*v,leaf.identity))){return Err(old_error(unsupported()));}
        drop(temp_walk);
        let (seal,bytes)=stream_capture(ctx,&src,&table,&protected,&c).map_err(&old_error)?;
        let mut selection=q.clone();selection.expected_observation_id.clear();let mut hash=Sha256::new();hash.update(b"gitdock/selected-stream-target/v1");hash.update(selection.encode_to_vec());hash.update(format!("{:?}{:?}{:?}",target,seal,protected.iter().map(|v|v.leaf.map(|s|s.identity)).collect::<Vec<_>>()).as_bytes());
        let id=format!("{:x}",hash.finalize());if !q.expected_observation_id.is_empty()&&q.expected_observation_id!=id{return Err(stale());}
        let verified=Box::pin(self.storage_stream_import(ctx,&crate::pb::StorageStreamInput{tree_id:q.tree_id.clone(),stream:bytes.clone()},c.clone())).await?;
        let after_table=mounts().map_err(&after_error)?;let after_roots=stream_roots(ctx,&after_table,&c).map_err(&after_error)?;
        let after_target=selected_target(ctx,&dst,&after_table,&after_roots,&c).map_err(&after_error)?;let (after_seal,after_bytes)=stream_capture(ctx,&src,&after_table,&after_roots,&c).map_err(&after_error)?;
        if target!=after_target||seal!=after_seal||bytes!=after_bytes||verified.sha256!=seal.digest||!verified.verified||ctx.opened_identity!=Some(preview_context_identity(ctx).map_err(&after_error)?)||protected.iter().map(|v|v.leaf.map(|s|s.identity)).collect::<Vec<_>>()!=after_roots.iter().map(|v|v.leaf.map(|s|s.identity)).collect::<Vec<_>>(){return Err(stale());}
        super::super::config_overview::direct_context(ctx,&q.tree_id)?;cancel(&c)?;
        Ok(SelectedStreamTargetReview{selection:Some(q.clone()),target_state:P::Empty as i32,observation_id:id,stream_sha256:seal.digest,stream_bytes:seal.bytes,synthetic_ref:verified.synthetic_ref,private_tip:verified.private_tip,commits:verified.commits,blobs:verified.blobs,independently_verified:true,selected_target_rechecked:true,execution_allowed:false})
    }
}
impl Git{
    pub(super) async fn migration_target_review_linux(&self,ctx:&Context,q:&MigrationTargetReviewQuery,kind:B,source:S,c:Cancel)->Result<MigrationTargetReview>{
        let src=if source==S::Local{Some(path(&q.local_source_directory)?)}else{None};
        let dst=path(&q.target_directory)?;
        let name=if kind==B::Svn{"svn"}else{"p4"};
        let before=inputs(ctx,&src,&dst,name,&c)?;
        // Use only the already-approved Git executable, fixed native
        // installed-command inventory. No PATH "others" scan by Git, and
        // never execute git-svn/p4 or a dependency. Private cache must not
        // be inside either explicitly selected path.
        let temp=std::env::temp_dir().canonicalize().map_err(|_|unsupported())?;
        let temp_walk=walk(&temp,&mounts()?,&c)?;
        let temp_inside=|s:&Seal|s.leaf.is_some_and(|leaf|temp_walk.seal.chain.iter().any(|id|same_physical(*id,leaf.identity)));
        let selected_safe=matches!(before.target.state,P::Empty|P::Nonempty|P::Missing)&&
            matches!(before.source.state,P::DirectoryObserved|P::Missing|P::RemoteNotChecked);
        let inventory_safe=selected_safe&&temp_walk.dir.is_some()&&!temp.starts_with(&dst)&&
            src.as_ref().is_none_or(|p|!temp.starts_with(p))&&!temp_inside(&before.target)&&!temp_inside(&before.source);
        let scratch=if inventory_safe{Some(Self::private_git_cache(ctx,None)?)}else{None};
        let (observed,present)=if let Some(scratch)=scratch.as_ref(){
            if scratch.path().starts_with(&dst)||src.as_ref().is_some_and(|p|scratch.path().starts_with(p)){return Err(unsupported());}
            let text=self.query(scratch.path(),&["--list-cmds=builtins,main"],&c).await?;
            (true,std::str::from_utf8(&text).map_err(|_|failed())?.split_ascii_whitespace().any(|v|v==name))
        }else{(false,false)};
        let after=inputs(ctx,&src,&dst,name,&c)?;
        if before!=after||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale_selection());}
        super::super::config_overview::direct_context(ctx,&q.tree_id)?;
        cancel(&c)?;
        let mut input=q.clone();input.expected_observation_id.clear();
        let mut h=Sha256::new();h.update(b"gitdock/migration-selected-metadata/v1");h.update(input.encode_to_vec());
        h.update(format!("{:?}",after).as_bytes());h.update([observed as u8,present as u8]);
        let observation_id=format!("{:x}",h.finalize());
        if !q.expected_observation_id.is_empty()&&q.expected_observation_id!=observation_id{return Err(stale_selection());}
        Ok(MigrationTargetReview{selection:Some(q.clone()),observation_id,source_state:after.source.state as i32,target_state:after.target.state as i32,
            command_inventory_observed:observed,command_present:present,dependency:name.into(),dependency_state:after.dependency.state as i32,
            remote_access_checked:false,execution_allowed:false,target_write_permission_verified:false})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn mount(id:u64,root:&str,point:&str,device:&str,filesystem:&str)->Mount{
        Mount{id,root:PathBuf::from(root),point:PathBuf::from(point),device:device.into(),filesystem:filesystem.into()}
    }
    #[test]
    fn migration_strict_mount_policy_refuses_stacked_and_bind_aliases(){
        let root=mount(1,"/","/","0:1","overlay");
        let direct=mount(2,"/","/tmp","0:2","tmpfs");
        let direct_table=[root.clone(),direct.clone()];
        assert_eq!(mount_for(&direct_table,Path::new("/tmp/fixture")).unwrap().id,2);
        // Actual managed sandbox has same device/root mounted twice at /tmp;
        // top writable remount does not grant a migration readiness proof.
        let stacked=[root.clone(),direct.clone(),mount(3,"/","/tmp","0:2","tmpfs")];
        assert!(mount_for(&stacked,Path::new("/tmp/fixture")).is_none());
        let subtree=[root.clone(),direct.clone(),mount(3,"/subtree","/workspace/scratch","0:3","ext4")];
        assert!(mount_for(&subtree,Path::new("/workspace/scratch/fixture")).is_none());
        let full_alias=[root.clone(),direct.clone(),mount(3,"/","/alias","0:2","tmpfs")];
        assert!(mount_for(&full_alias,Path::new("/tmp/fixture")).is_none());
        let network=[root,mount(4,"/","/network","0:4","nfs")];
        assert!(mount_for(&network,Path::new("/network/fixture")).is_none());
    }
}

}
