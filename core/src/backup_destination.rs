//! Explicit, local-only GDBA publication. A mode-0600 pending sibling is
//! fsynced then linked atomically to the new final name; existing names are
//! never truncated or overwritten. A post-link failure is reported honestly
//! as unverified publication, never silently removed or retried.
use crate::{backup_archive::Archive,backup_manifest::VerifiedContent,git::{Cancel,failure},pb::ErrorCode};
use sha2::{Digest,Sha256};
use std::{fs::File,path::{Path,PathBuf},io::{Read,Write,Seek,SeekFrom}};
type Result<T>=std::result::Result<T,crate::pb::Failure>;
fn invalid()->crate::pb::Failure{failure(ErrorCode::InvalidRequest,"备份目标不满足新文件安全条件")}
fn changed()->crate::pb::Failure{failure(ErrorCode::StaleContext,"备份目录或文件身份已变化")}
fn failed()->crate::pb::Failure{failure(ErrorCode::GitFailed,"备份文件持久化或回读失败")}
#[cfg(not(unix))] fn unsupported()->crate::pb::Failure{failure(ErrorCode::Unsupported,"当前平台未提供安全的不可覆盖备份发布")}
const MAX:u64=40*1024*1024;
fn hex(b:&[u8])->String{b.iter().map(|v|format!("{v:02x}")).collect()}
pub(crate) struct Published {pub(crate) verified:bool,pub(crate) sha256:String,pub(crate) bytes:u64}
#[cfg(unix)]
mod native{
    use super::*;
    use cap_fs_ext::{FollowSymlinks,MetadataExt as CapExt,OpenOptionsFollowExt};
    use cap_std::fs::{Dir,OpenOptions,OpenOptionsExt,Metadata};
    use std::os::unix::fs::{MetadataExt,PermissionsExt};
    type Id=(u64,u64);
    fn cap_id(m:&Metadata)->Id{(CapExt::dev(m),CapExt::ino(m))}
    fn file_id(m:&std::fs::Metadata)->Id{(MetadataExt::dev(m),MetadataExt::ino(m))}
    fn canonical_parent(path:&Path,suffix:&str)->Result<(PathBuf,String,Dir,Id)>{
        if !path.is_absolute()||path.as_os_str().len()>8192{return Err(invalid());}
        let leaf=path.file_name().and_then(|x|x.to_str()).ok_or_else(invalid)?;
        let max_name=if matches!(suffix,".pack"|".idx"){136}else{120};
        if !leaf.ends_with(suffix)||leaf.len()>max_name||leaf.len()<5||leaf.starts_with(['.','-'])||
            leaf.contains("..")||!leaf.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)){return Err(invalid());}
        let parent=path.parent().ok_or_else(invalid)?;
        let canonical=parent.canonicalize().map_err(|_|invalid())?;
        if canonical!=parent||!std::fs::symlink_metadata(parent).map_err(|_|invalid())?.is_dir(){return Err(invalid());}
        let dir=crate::worktree_capture::open_root(&canonical)?;
        let identity=cap_id(&dir.dir_metadata().map_err(|_|failed())?);
        Ok((canonical,leaf.into(),dir,identity))
    }
    fn check_parent(parent:&Path,dir:&Dir,id:Id)->Result<()>{
        if parent.canonicalize().map_err(|_|changed())?!=parent||cap_id(&dir.dir_metadata().map_err(|_|changed())?)!=id{return Err(changed());}
        let fresh=crate::worktree_capture::open_root(parent)?;
        if cap_id(&fresh.dir_metadata().map_err(|_|changed())?)!=id{return Err(changed());}Ok(())
    }
    fn check_unoccupied(dir:&Dir,leaf:&str,c:&Cancel)->Result<()>{
        match dir.symlink_metadata(leaf){Ok(_)=>return Err(invalid()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(invalid())}
        for(i,e) in dir.entries().map_err(|_|invalid())?.enumerate(){
            if i>=10000||*c.borrow(){return Err(invalid());}
            if e.map_err(|_|invalid())?.file_name().to_string_lossy().eq_ignore_ascii_case(leaf){return Err(invalid());}
        }Ok(())
    }
    fn safe_parent_mode(dir:&Dir)->Result<()>{
        let m=dir.try_clone().map_err(|_|changed())?.into_std_file().metadata().map_err(|_|changed())?;
        if m.uid()!=unsafe{libc::geteuid()}||m.permissions().mode()&0o022!=0{return Err(changed());}Ok(())
    }
    // A static output may not use elevated privileges to bypass the
    // selected directory's owner write/search policy. Check the anchored
    // handle before staging and on each pre/post-publication recheck.
    fn static_parent_writable(dir:&Dir)->Result<()>{
        let m=dir.try_clone().map_err(|_|changed())?.into_std_file().metadata().map_err(|_|changed())?;
        if m.permissions().mode()&0o700!=0o700{
            return Err(failure(ErrorCode::InvalidRequest,"所选本机静态元数据输出目录缺少所有者读写或搜索权限；未取得安全输出凭据"));
        }Ok(())
    }
    fn check_published_name(dir:&Dir,leaf:&str)->Result<()>{
        for(i,e) in dir.entries().map_err(|_|changed())?.enumerate(){
            if i>=10000{return Err(changed());}
            let name=e.map_err(|_|changed())?.file_name();
            if name.to_string_lossy().eq_ignore_ascii_case(leaf)&&name.as_os_str()!=leaf{return Err(changed());}
        }Ok(())
    }
    fn safe_file_mode(f:&File)->Result<()>{
        let m=f.metadata().map_err(|_|changed())?;
        if m.uid()!=unsafe{libc::geteuid()}||m.permissions().mode()&0o777!=0o600{return Err(changed());}Ok(())
    }
    fn sync_dir(dir:&Dir,id:Id)->Result<()>{
        let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_DIRECTORY|libc::O_NONBLOCK);
        let f=dir.open_with(".",&opts).map_err(|_|failed())?.into_std();
        let md=f.metadata().map_err(|_|failed())?;
        if !md.is_dir()||file_id(&md)!=id{return Err(changed());}
        f.sync_all().map_err(|_|failed())
    }
    fn check_file(dir:&Dir,name:&str,id:Id,size:u64,links:u64)->Result<()>{
        let md=dir.symlink_metadata(name).map_err(|_|changed())?;
        if !md.is_file()||cap_id(&md)!=id||md.len()!=size||CapExt::nlink(&md)!=links{return Err(changed());}Ok(())
    }
    fn read_file(dir:&Dir,name:&str)->Result<(File,Id,u64)>{
        let md=dir.symlink_metadata(name).map_err(|_|invalid())?;
        if !md.is_file()||CapExt::nlink(&md)!=1||md.len()>MAX||md.len()==0{return Err(invalid());}
        let mut opt=OpenOptions::new();opt.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
        let f=dir.open_with(name,&opt).map_err(|_|invalid())?.into_std();
        let opened=f.metadata().map_err(|_|invalid())?;
        if !opened.is_file()||MetadataExt::nlink(&opened)!=1||file_id(&opened)!=cap_id(&md)||opened.len()!=md.len(){return Err(changed());}
        Ok((f,file_id(&opened),opened.len()))
    }
    fn sha(mut f:impl Read,mut out:impl Write,limit:u64,c:&Cancel,finish:bool)->Result<(String,u64)>{
        let mut hash=Sha256::new();let mut size=0u64;let mut buf=vec![0;32*1024];
        loop{
            if !finish&&*c.borrow(){return Err(failure(ErrorCode::Canceled,"备份发布已取消"));}
            let n=f.read(&mut buf).map_err(|_|failed())?;if n==0{break;}
            size=size.checked_add(n as u64).ok_or_else(failed)?;if size>limit{return Err(invalid());}
            hash.update(&buf[..n]);out.write_all(&buf[..n]).map_err(|_|failed())?;
        }Ok((hex(&hash.finalize()),size))
    }
    // Refuse other checkout/bare metadata ancestors on every path recheck.
    // Never create or switch a repository target for this independent ZIP.
    fn static_destination_ancestor(parent:&Path)->Result<()>{
        let refused=||failure(ErrorCode::InvalidRequest,"本机输出目标位于仓库或 Git 元数据祖先下，或无法安全核验该边界；未公布输出");
        for ancestor in parent.ancestors(){
            if ancestor.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(".git")){return Err(refused());}
            match std::fs::symlink_metadata(ancestor.join(".git")){Ok(_)=>return Err(refused()),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(refused())}
            if ancestor.join("HEAD").is_file()&&ancestor.join("objects").is_dir()&&ancestor.join("refs").is_dir(){return Err(refused());}
        }Ok(())
    }
    #[derive(Clone,Copy,PartialEq,Eq)]
    enum OutputKind{Backup,StaticZip,Pack,Index,Stream,NumberedMail}
    impl OutputKind{fn suffix(self)->&'static str{match self{Self::Backup=>".gda",Self::StaticZip=>".zip",Self::Pack=>".pack",Self::Index=>".idx",Self::Stream=>".stream",Self::NumberedMail=>".eml"}}}
    pub(crate) struct Destination {parent:PathBuf,leaf:String,dir:Dir,id:Id,excluded:Vec<(PathBuf,Id,u64)>,kind:OutputKind}
    impl Destination{
        pub(crate) fn prepare(path:&str,roots:&[PathBuf],c:&Cancel)->Result<Self>{
            Self::prepare_kind(path,roots,c,OutputKind::Backup)
        }
        #[cfg(target_os="linux")]
        pub(crate) fn prepare_static_zip(path:&str,roots:&[PathBuf],c:&Cancel)->Result<Self>{
            Self::prepare_kind(path,roots,c,OutputKind::StaticZip)
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn prepare_static_zip(_:&str,_:&[PathBuf],_:&Cancel)->Result<Self>{Err(invalid())}
        #[cfg(target_os="linux")]
        pub(crate) fn prepare_storage_artifact(path:&str,roots:&[PathBuf],c:&Cancel,pack_id:&str,index:bool)->Result<Self>{
            let kind=if index{OutputKind::Index}else{OutputKind::Pack};
            if !matches!(pack_id.len(),40|64)||!pack_id.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f')){return Err(invalid());}
            let leaf=Path::new(path).file_name().and_then(|v|v.to_str()).ok_or_else(invalid)?;
            let suffix=format!("-{pack_id}{}",kind.suffix());let id=leaf.strip_prefix("gitdock-pack-").and_then(|v|v.strip_suffix(suffix.as_str())).ok_or_else(invalid)?;
            if id.is_empty()||id.len()>48||!id.as_bytes()[0].is_ascii_alphanumeric()||!id.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-".contains(&b)){return Err(invalid());}
            Self::prepare_kind(path,roots,c,kind)
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn prepare_storage_artifact(_:&str,_:&[PathBuf],_:&Cancel,_:&str,_:bool)->Result<Self>{Err(invalid())}
        pub(crate) fn recheck_storage_artifact(&self,c:&Cancel)->Result<()>{if !matches!(self.kind,OutputKind::Pack|OutputKind::Index){return Err(invalid());}self.recheck(c,true)}
        #[cfg(target_os="linux")]
        pub(crate) fn prepare_stream(path:&str,roots:&[PathBuf],c:&Cancel)->Result<Self>{
            let name=Path::new(path).file_name().and_then(|v|v.to_str()).and_then(|v|v.strip_prefix("gitdock-stream-")).and_then(|v|v.strip_suffix(".stream")).ok_or_else(invalid)?;
            if name.is_empty()||name.len()>48||!name.as_bytes()[0].is_ascii_alphanumeric()||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-".contains(&b)){return Err(invalid());}
            Self::prepare_kind(path,roots,c,OutputKind::Stream)
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn prepare_stream(_:&str,_:&[PathBuf],_:&Cancel)->Result<Self>{Err(invalid())}
        #[cfg(target_os="linux")]
        pub(crate) fn publish_stream(&self,private:&Path,expected:&[u8],c:&Cancel,before_link:impl FnOnce()->Result<()>)->Result<Published>{
            if self.kind!=OutputKind::Stream||expected.is_empty()||expected.len()>384*1024{return Err(invalid());}
            self.publish_checked(private,c,|file,_|{let mut raw=Vec::new();file.take(expected.len()as u64+1).read_to_end(&mut raw).map_err(|_|failed())?;if raw!=expected{return Err(failed());}Ok(())},before_link)
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn publish_stream(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(invalid())}
        #[cfg(target_os="linux")]
        pub(crate) fn prepare_numbered_mail(path:&str,roots:&[PathBuf],c:&Cancel,ordinal:usize)->Result<Self>{
            if !(1..=9).contains(&ordinal)||Path::new(path).file_name().and_then(|s|s.to_str())!=Some(format!("{ordinal:04}.eml").as_str()){return Err(invalid());}
            Self::prepare_kind(path,roots,c,OutputKind::NumberedMail)
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn prepare_numbered_mail(_:&str,_:&[PathBuf],_:&Cancel,_:usize)->Result<Self>{Err(invalid())}
        pub(crate) fn same_mail_parent(&self,other:&Self)->bool{
            self.kind==OutputKind::NumberedMail&&other.kind==OutputKind::NumberedMail&&self.parent==other.parent&&self.id==other.id&&self.excluded==other.excluded
        }
        pub(crate) fn recheck_numbered_mail(&self,c:&Cancel)->Result<()>{if self.kind!=OutputKind::NumberedMail{return Err(invalid());}self.recheck(c,true)}
        #[cfg(target_os="linux")]
        pub(crate) fn publish_numbered_mail(&self,private:&Path,expected:&[u8],c:&Cancel,before_link:impl FnOnce()->Result<()>)->Result<Published>{
            if self.kind!=OutputKind::NumberedMail||expected.is_empty()||expected.len()>384*1024{return Err(invalid());}
            self.publish_checked(private,c,|file,_|{
                let mut bytes=Vec::new();file.take(expected.len()as u64+1).read_to_end(&mut bytes).map_err(|_|failed())?;if bytes!=expected{return Err(failed());}Ok(())
            },before_link)
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn publish_numbered_mail(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(invalid())}
        pub(crate) fn verify_numbered_mail(&self,expected:&[u8],c:&Cancel)->Result<()>{
            if self.kind!=OutputKind::NumberedMail||expected.is_empty()||expected.len()>384*1024{return Err(invalid());}
            self.recheck(c,false)?;check_published_name(&self.dir,&self.leaf)?;
            let (file,id,size)=read_file(&self.dir,&self.leaf)?;safe_file_mode(&file)?;if size!=expected.len()as u64{return Err(changed());}
            let mut bytes=Vec::new();file.take(size+1).read_to_end(&mut bytes).map_err(|_|failed())?;if bytes!=expected{return Err(changed());}
            self.recheck(c,false)?;check_file(&self.dir,&self.leaf,id,size,1)?;Ok(())
        }
        fn prepare_kind(path:&str,roots:&[PathBuf],c:&Cancel,kind:OutputKind)->Result<Self>{
            let path=Path::new(path);let (parent,leaf,dir,id)=canonical_parent(path,kind.suffix())?;
            if kind==OutputKind::StaticZip{
                let name=leaf.strip_prefix("gitdock-static-").and_then(|v|v.strip_suffix(".zip")).ok_or_else(invalid)?;
                if name.is_empty()||name.len()>48||!name.as_bytes()[0].is_ascii_alphanumeric()||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-".contains(&b)){return Err(invalid());}
            }
            if kind!=OutputKind::Backup{static_destination_ancestor(&parent)?;}
            // No shared-writable parent for a sensitive source-code archive.
            safe_parent_mode(&dir)?;
            if kind==OutputKind::StaticZip{static_parent_writable(&dir)?;}
            let mount=crate::worktree_capture::dir_mount(&dir)?;let mut excluded=vec![];
            for root in roots{
                let root=root.canonicalize().map_err(|_|invalid())?;
                if path.starts_with(&root)||root.starts_with(path){return Err(invalid());}
                let d=crate::worktree_capture::open_root(&root)?;
                let rid=cap_id(&d.dir_metadata().map_err(|_|invalid())?);let rm=crate::worktree_capture::dir_mount(&d)?;
                // Refuse same-device differing mount identities: one could be
                // a bind alias into the protected source or metadata.
                if id==rid||id.0==rid.0&&mount!=rm{return Err(invalid());}
                excluded.push((root,rid,rm));
            }
            check_unoccupied(&dir,&leaf,c).map_err(|e|if matches!(kind,OutputKind::Pack|OutputKind::Index|OutputKind::Stream){failure(ErrorCode::InvalidRequest,"目标同名或无法确认空闲；保留原文件，请另选输出标识或目录")}else{e})?;check_parent(&parent,&dir,id)?;
            if fs2::available_space(&parent).map_err(|_|invalid())?<MAX+32*1024*1024{return Err(invalid());}
            Ok(Self{parent,leaf,dir,id,excluded,kind})
        }
        fn recheck(&self,c:&Cancel,unoccupied:bool)->Result<()>{
            check_parent(&self.parent,&self.dir,self.id)?;safe_parent_mode(&self.dir)?;
            if self.kind==OutputKind::StaticZip{static_parent_writable(&self.dir)?;}
            if self.kind!=OutputKind::Backup{static_destination_ancestor(&self.parent)?;}
            for (root,id,mount) in &self.excluded{
                let d=crate::worktree_capture::open_root(root)?;
                if cap_id(&d.dir_metadata().map_err(|_|changed())?)!=*id||crate::worktree_capture::dir_mount(&d)?!=*mount{return Err(changed());}
            }
            if unoccupied{check_unoccupied(&self.dir,&self.leaf,c)?;}Ok(())
        }
        pub(crate) fn publish(&self,private:&Path,expected:VerifiedContent,c:&Cancel)->Result<Published>{
            if self.kind!=OutputKind::Backup{return Err(invalid());}
            self.publish_checked(private,c,|file,finish|{
                let mut checked=Archive::open(file,||!finish&&*c.borrow()).map_err(|_|failed())?;
                if checked.verify(||!finish&&*c.borrow()).map_err(|_|failed())?!=expected{return Err(failed());}Ok(())
            },||Ok(()))
        }
        // Only the typed GD147 path can use this exact, already independently
        // verified, fixed-two-member metadata ZIP. Never a generic user payload.
        #[cfg(target_os="linux")]
        pub(crate) fn publish_static_zip(&self,private:&Path,expected:&[u8],c:&Cancel,before_link:impl FnOnce()->Result<()>)->Result<Published>{
            if self.kind!=OutputKind::StaticZip||expected.is_empty()||expected.len()>64*1024{return Err(invalid());}
            self.publish_checked(private,c,|file,_|{
                let mut raw=Vec::new();file.take(expected.len()as u64+1).read_to_end(&mut raw).map_err(|_|failed())?;
                if raw!=expected{return Err(failed());}Ok(())
            },before_link)
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn publish_static_zip(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(invalid())}
        #[cfg(target_os="linux")]
        pub(crate) fn publish_storage_artifact(&self,private:&Path,expected:&[u8],c:&Cancel,before_link:impl FnOnce()->Result<()>)->Result<Published>{
            let cap=match self.kind{OutputKind::Pack=>384*1024,OutputKind::Index=>192*1024,_=>return Err(invalid())};
            if expected.is_empty()||expected.len()>cap{return Err(invalid());}
            self.publish_checked(private,c,|file,_|{let mut raw=Vec::new();file.take(expected.len()as u64+1).read_to_end(&mut raw).map_err(|_|failed())?;if raw!=expected{return Err(failed());}Ok(())},before_link)
        }
        pub(crate) fn verify_storage_artifact(&self,expected:&[u8],c:&Cancel)->Result<()>{
            let cap=match self.kind{OutputKind::Pack=>384*1024,OutputKind::Index=>192*1024,_=>return Err(invalid())};if expected.is_empty()||expected.len()>cap{return Err(invalid());}
            self.recheck(c,false)?;check_published_name(&self.dir,&self.leaf)?;let (file,id,size)=read_file(&self.dir,&self.leaf)?;safe_file_mode(&file)?;if size!=expected.len()as u64{return Err(changed());}
            let mut raw=Vec::new();file.take(size+1).read_to_end(&mut raw).map_err(|_|failed())?;if raw!=expected{return Err(changed());}self.recheck(c,false)?;check_file(&self.dir,&self.leaf,id,size,1)?;Ok(())
        }
        #[cfg(not(target_os="linux"))]
        pub(crate) fn publish_storage_artifact(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(invalid())}
        fn publish_checked(&self,private:&Path,c:&Cancel,verify:impl Fn(File,bool)->Result<()>,before_link:impl FnOnce()->Result<()>)->Result<Published>{
            self.recheck(c,true)?;
            let input=File::open(private).map_err(|_|failed())?;
            let size=input.metadata().map_err(|_|failed())?.len();if size==0||size>MAX{return Err(invalid());}
            let mut nonce=[0;16];File::open("/dev/urandom").map_err(|_|failed())?.read_exact(&mut nonce).map_err(|_|failed())?;
            let pending=format!(".gitdock-pending-{}{}",hex(&nonce),if self.kind==OutputKind::Stream{".incomplete"}else{self.kind.suffix()});
            let mut opt=OpenOptions::new();opt.read(true).write(true).create_new(true).follow(FollowSymlinks::No).mode(0o600).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
            let mut f=self.dir.open_with(&pending,&opt).map_err(|_|invalid())?.into_std();
            let md=f.metadata().map_err(|_|failed())?;let identity=file_id(&md);
            if !md.is_file()||MetadataExt::nlink(&md)!=1||md.permissions().mode()&0o777!=0o600||md.uid()!=unsafe{libc::geteuid()}||identity.0!=self.id.0{return Err(failed());}
            let outcome=(||{
                sync_dir(&self.dir,self.id)?;
                let (digest,n)=sha(input,&mut f,size,c,false)?;
                if n!=size{return Err(failed());}f.sync_all().map_err(|_|failed())?;
                check_file(&self.dir,&pending,identity,size,1)?;
                f.seek(SeekFrom::Start(0)).map_err(|_|failed())?;
                verify(f.try_clone().map_err(|_|failed())?,false)?;
                self.recheck(c,true)?;safe_file_mode(&f)?;check_file(&self.dir,&pending,identity,size,1)?;
                before_link()?;if *c.borrow(){return Err(failure(ErrorCode::Canceled,"本机输出已取消，未公布新文件"));}self.recheck(c,true)?;if *c.borrow(){return Err(failure(ErrorCode::Canceled,"本机输出已取消，未公布新文件"));}
                // The only irreversible step. Never replace an existing name.
                self.dir.hard_link(&pending,&self.dir,&self.leaf).map_err(|_|invalid())?;
                // Once the final name exists, finish the bounded readback even
                // if cancellation was requested. Report uncertainty, not a
                // false clean failure or silent deletion of a published file.
                let verified=(||{
                    self.recheck(c,false)?;safe_file_mode(&f)?;check_published_name(&self.dir,&self.leaf)?;
                    check_file(&self.dir,&pending,identity,size,2)?;
                    check_file(&self.dir,&self.leaf,identity,size,2)?;
                    sync_dir(&self.dir,self.id)?;
                    check_file(&self.dir,&pending,identity,size,2)?;
                    self.dir.remove_file(&pending).map_err(|_|failed())?;
                    sync_dir(&self.dir,self.id)?;
                    check_file(&self.dir,&self.leaf,identity,size,1)?;
                    let (mut final_file,id,n)=read_file(&self.dir,&self.leaf)?;
                    if id!=identity||n!=size{return Err(changed());}safe_file_mode(&final_file)?;
                    let (actual,total)=sha(&mut final_file,std::io::sink(),size,c,true)?;
                    if actual!=digest||total!=size{return Err(failed());}
                    final_file.seek(SeekFrom::Start(0)).map_err(|_|failed())?;
                    verify(final_file,true)?;
                    self.recheck(c,false)?;safe_file_mode(&f)?;check_published_name(&self.dir,&self.leaf)?;check_file(&self.dir,&self.leaf,identity,size,1)?;Ok(())
                })().is_ok();
                Ok(Published{verified,sha256:digest,bytes:size})
            })();
            // Before publication, retire only the still-identical private
            // pending entry. If another actor changed it, leave it untouched.
            if outcome.is_err(){if let Ok(m)=self.dir.symlink_metadata(&pending){if cap_id(&m)==identity&&m.is_file()&&CapExt::nlink(&m)==1{let _=self.dir.remove_file(&pending);let _=sync_dir(&self.dir,self.id);}}}
            outcome
        }
    }
    pub(crate) struct Selected {pub(crate) archive:Archive<File>,parent:PathBuf,leaf:String,dir:Dir,parent_id:Id,file_id:Id,size:u64,stamp:[i64;4]}
    impl Selected{
        pub(crate) fn open(path:&str,c:&Cancel)->Result<Self>{
            let (parent,leaf,dir,parent_id)=canonical_parent(Path::new(path),".gda")?;
            let (file,file_id,size)=read_file(&dir,&leaf)?;
            let m=file.metadata().map_err(|_|changed())?;let stamp=[m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec()];
            let archive=Archive::open(file,||*c.borrow()).map_err(|_|failed())?;
            let result=Self{archive,parent,leaf,dir,parent_id,file_id,size,stamp};
            check_parent(&result.parent,&result.dir,result.parent_id)?;
            check_file(&result.dir,&result.leaf,result.file_id,result.size,1)?;
            Ok(result)
        }
        pub(crate) fn identity_token(&self)->String{
            let mut h=Sha256::new();h.update(b"gitdock/selected-archive-identity/v1");h.update(self.parent.as_os_str().as_encoded_bytes());h.update(self.leaf.as_bytes());
            for n in [self.parent_id.0,self.parent_id.1,self.file_id.0,self.file_id.1,self.size]{h.update(n.to_be_bytes());}for n in self.stamp{h.update(n.to_be_bytes());}hex(&h.finalize())
        }
        pub(crate) fn recheck(&mut self,c:&Cancel)->Result<VerifiedContent>{
            let report=self.archive.verify(||*c.borrow()).map_err(|_|failed())?;
            check_parent(&self.parent,&self.dir,self.parent_id)?;
            check_file(&self.dir,&self.leaf,self.file_id,self.size,1)?;
            let (f,id,size)=read_file(&self.dir,&self.leaf)?;
            let m=f.metadata().map_err(|_|changed())?;
            if id!=self.file_id||size!=self.size||[m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec()]!=self.stamp{return Err(changed());}
            let other=Archive::open(f,||*c.borrow()).map_err(|_|failed())?;
            if other.initial_report()!=report||other.manifest()!=self.archive.manifest(){return Err(changed());}
            check_parent(&self.parent,&self.dir,self.parent_id)?;
            check_file(&self.dir,&self.leaf,self.file_id,self.size,1)?;
            let (final_file,id,size)=read_file(&self.dir,&self.leaf)?;let m=final_file.metadata().map_err(|_|changed())?;
            if id!=self.file_id||size!=self.size||[m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec()]!=self.stamp{return Err(changed());}
            Ok(report)
        }
    }
}
#[cfg(unix)] pub(crate) use native::{Destination,Selected};
#[cfg(not(unix))]
pub(crate) struct Destination;
#[cfg(not(unix))]
impl Destination{
    pub(crate) fn prepare(_: &str,_:&[PathBuf],_:&Cancel)->Result<Self>{Err(unsupported())}
    pub(crate) fn publish(&self,_:&Path,_:VerifiedContent,_:&Cancel)->Result<Published>{Err(unsupported())}
    pub(crate) fn prepare_numbered_mail(_:&str,_:&[PathBuf],_:&Cancel,_:usize)->Result<Self>{Err(unsupported())}
    pub(crate) fn same_mail_parent(&self,_:&Self)->bool{false}
    pub(crate) fn recheck_numbered_mail(&self,_:&Cancel)->Result<()>{Err(unsupported())}
    pub(crate) fn publish_numbered_mail(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(unsupported())}
    pub(crate) fn verify_numbered_mail(&self,_:&[u8],_:&Cancel)->Result<()>{Err(unsupported())}
    pub(crate) fn prepare_static_zip(_: &str,_:&[PathBuf],_:&Cancel)->Result<Self>{Err(unsupported())}
    pub(crate) fn prepare_stream(_: &str,_:&[PathBuf],_:&Cancel)->Result<Self>{Err(unsupported())}
    pub(crate) fn publish_stream(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(unsupported())}
    pub(crate) fn prepare_storage_artifact(_:&str,_:&[PathBuf],_:&Cancel,_:&str,_:bool)->Result<Self>{Err(unsupported())}
    pub(crate) fn recheck_storage_artifact(&self,_:&Cancel)->Result<()>{Err(unsupported())}
    pub(crate) fn verify_storage_artifact(&self,_:&[u8],_:&Cancel)->Result<()>{Err(unsupported())}
    pub(crate) fn publish_storage_artifact(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(unsupported())}
    pub(crate) fn publish_static_zip(&self,_:&Path,_:&[u8],_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Published>{Err(unsupported())}
}
#[cfg(not(unix))]
pub(crate) struct Selected{pub(crate) archive:Archive<File>}
#[cfg(not(unix))]
impl Selected{
    pub(crate) fn open(_:&str,_:&Cancel)->Result<Self>{Err(unsupported())}
    pub(crate) fn identity_token(&self)->String{String::new()}
    pub(crate) fn recheck(&mut self,_:&Cancel)->Result<VerifiedContent>{Err(unsupported())}
}

#[cfg(all(test,unix))]
mod tests{
    use super::*;
    #[cfg(target_os="linux")]
    #[test]
    fn stream_canceled_after_staged_readback_never_publishes_migration_name(){
        let source=tempfile::tempdir().unwrap();let out=tempfile::tempdir().unwrap();
        let parent=out.path().canonicalize().unwrap();let final_path=parent.join("gitdock-stream-cancel.stream");
        let private=source.path().join("private.stream");
        // Actual bounded payload write/read/fsync reaches the before-link
        // boundary. Cancel there deterministically, not through a fake error.
        let bytes=b"feature done\nblob\nmark :1\ndata 3\nhi\n";
        std::fs::write(&private,bytes).unwrap();
        let (tx,c)=tokio::sync::watch::channel(false);
        let dest=Destination::prepare_stream(final_path.to_str().unwrap(),&[source.path().canonicalize().unwrap()],&c).unwrap();
        let result=dest.publish_stream(&private,bytes,&c,||{
            let names=std::fs::read_dir(&parent).unwrap().collect::<std::result::Result<Vec<_>,_>>().unwrap();
            assert_eq!(names.len(),1);assert_eq!(names[0].path().extension().and_then(|s|s.to_str()),Some("incomplete"));
            assert_eq!(std::fs::read(names[0].path()).unwrap(),bytes);assert!(!final_path.exists());
            tx.send(true).unwrap();Ok(())
        });
        assert!(matches!(result,Err(f) if f.code==ErrorCode::Canceled as i32));assert!(!final_path.exists());
        assert_eq!(std::fs::read_dir(&parent).unwrap().count(),0);
    }
    #[cfg(target_os="linux")]
    #[test]
    fn numbered_mail_existing_capability_retains_first_after_late_second_collision(){
        let source=tempfile::tempdir().unwrap();let d=tempfile::tempdir().unwrap();let parent=d.path().canonicalize().unwrap();
        let first=parent.join("0001.eml");let second=parent.join("0002.eml");
        let a=source.path().join("first");let b=source.path().join("second");
        std::fs::write(&a,b"first native candidate").unwrap();std::fs::write(&b,b"second native candidate").unwrap();
        let (_tx,c)=tokio::sync::watch::channel(false);let roots=[source.path().to_path_buf()];
        let one=Destination::prepare_numbered_mail(first.to_str().unwrap(),&roots,&c,1).unwrap();
        let two=Destination::prepare_numbered_mail(second.to_str().unwrap(),&roots,&c,2).unwrap();assert!(one.same_mail_parent(&two));
        let receipt=one.publish_numbered_mail(&a,b"first native candidate",&c,||two.recheck_numbered_mail(&c)).unwrap();assert!(receipt.verified);
        // Simulate another writer after the second file's private bytes
        // were verified but before its irreversible link publication.
        assert!(two.publish_numbered_mail(&b,b"second native candidate",&c,||{
            std::fs::write(&second,b"late existing file").unwrap();Ok(())
        }).is_err());
        one.verify_numbered_mail(b"first native candidate",&c).unwrap();
        assert_eq!(std::fs::read(&first).unwrap(),b"first native candidate");assert_eq!(std::fs::read(&second).unwrap(),b"late existing file");assert_eq!(std::fs::read_dir(parent).unwrap().count(),2);
    }
    #[test]
    fn destination_late_occupation_never_consumes_or_replaces_existing_file(){
        let source=tempfile::tempdir().unwrap();let out=tempfile::tempdir().unwrap();
        let parent=out.path().canonicalize().unwrap();let final_path=parent.join("late.gda");
        let private=source.path().join("unpublished");std::fs::write(&private,b"unread test input").unwrap();
        let (_tx,c)=tokio::sync::watch::channel(false);
        let dest=Destination::prepare(final_path.to_str().unwrap(),&[source.path().to_path_buf()],&c).unwrap();
        std::fs::write(&final_path,b"late external file").unwrap();
        let dummy=VerifiedContent{manifest_digest:[0;32],unique_objects:0,total_bytes:0};
        assert!(dest.publish(&private,dummy,&c).is_err());
        assert_eq!(std::fs::read(&final_path).unwrap(),b"late external file");
        assert_eq!(std::fs::read_dir(parent).unwrap().count(),1);
    }
}
