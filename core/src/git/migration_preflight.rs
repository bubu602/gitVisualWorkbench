//! Local migration dependency/capability observations. No connector, GUI,
//! web service or login program is launched. Source addresses and target
//! paths are never received by the core; Qt observes the selected target.
use super::*;
use crate::pb::{MigrationBridgeQuery,MigrationBridge,MigrationBridgeKind as B,MigrationSourceKind as S,
    MigrationCvsQuery,MigrationCvs,MigrationCvsFile,MigrationToolQuery,MigrationTool,MigrationToolKind as T,
    MigrationWebQuery,MigrationWeb,MigrationPortState as P};
use std::collections::BTreeMap;

fn visible_executable(name:&str)->bool{
    let Some(path)=std::env::var_os("PATH")else{return false};
    for dir in std::env::split_paths(&path).take(128).filter(|d|d.is_absolute()){
        #[cfg(windows)] let names=[format!("{name}.exe"),format!("{name}.cmd"),format!("{name}.bat")];
        #[cfg(not(windows))] let names=[name.to_owned()];
        for candidate in names{
            if let Ok(meta)=std::fs::metadata(dir.join(candidate)){
                if !meta.is_file(){continue;}
                #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;if meta.permissions().mode()&0o111==0{continue;}}
                return true;
            }
        }
    }
    false
}
fn author_map(raw:&[u8])->Result<(u32,Vec<u32>,Vec<u32>)>{
    if raw.len()>64*1024{return Err(limited());}
    let text=std::str::from_utf8(raw).map_err(|_|unsupported())?;
    let mut seen=BTreeMap::new();let mut rows=0;let mut duplicates=Vec::new();let mut malformed=Vec::new();
    for (i,line) in text.lines().enumerate(){
        if i>=1000{return Err(limited());}
        let line=line.trim();if line.is_empty()||line.starts_with('#'){continue;}
        rows+=1;
        let Some((name,identity))=line.split_once('=')else{malformed.push((i+1) as u32);continue};
        let name=name.trim();let identity=identity.trim();
        if name.is_empty()||name.len()>128||name.chars().any(|c|c.is_whitespace()||c.is_control())||
            identity.is_empty()||identity.len()>512||identity.chars().any(char::is_control){
            malformed.push((i+1) as u32);continue;
        }
        let Some((label,email))=identity.rsplit_once('<')else{malformed.push((i+1) as u32);continue};
        if label.trim().is_empty()||!email.ends_with('>')||!email[..email.len()-1].contains('@'){malformed.push((i+1) as u32);continue;}
        if let Some(previous)=seen.insert(name,(i+1) as u32){duplicates.extend([previous,(i+1) as u32]);}
    }
    duplicates.sort_unstable();duplicates.dedup();Ok((rows,duplicates,malformed))
}
impl Git{
    async fn migration_commands(&self,ctx:&Context,id:&str,cancel:&Cancel)->Result<String>{
        super::config_overview::direct_context(ctx,id)?;
        let scratch=Self::private_git_cache(ctx,None)?;
        let raw=self.query(scratch.path(),&["--list-cmds=builtins,main,others"],cancel).await?;
        let text=String::from_utf8(raw).map_err(|_|failed())?;
        super::config_overview::direct_context(ctx,id)?;
        Ok(text)
    }
    pub async fn migration_bridge(&self,ctx:&Context,q:&MigrationBridgeQuery,cancel:Cancel)->Result<MigrationBridge>{
        let kind=B::try_from(q.kind).map_err(|_|invalid())?;let source=S::try_from(q.source).map_err(|_|invalid())?;
        let (cmd,dependency)=match (kind,source,q.mode){
            (B::Svn,S::Network|S::Local,1|2)=>("svn","svn"),
            (B::P4,S::Depot,1|2)=>("p4","p4"),
            (B::Arch,S::Archive,1)=>("archimport","tla"),
            (B::Cvs,S::Module,1)=>("cvsimport","cvs"),
            _=>return Err(invalid()),
        };
        if kind!=B::Cvs&&!q.authors.is_empty(){return Err(invalid());}
        let text=self.migration_commands(ctx,&q.tree_id,&cancel).await?;
        let (author_rows,duplicate_lines,malformed_lines)=author_map(&q.authors)?;
        Ok(MigrationBridge{tree_id:q.tree_id.clone(),kind:q.kind,mode:q.mode,source:q.source,
            command_present:text.split_ascii_whitespace().any(|v|v==cmd),dependency:dependency.into(),dependency_present:visible_executable(dependency),
            cvsps_present:kind==B::Cvs&&visible_executable("cvsps"),author_rows,duplicate_lines,malformed_lines,authors_supplied:!q.authors.is_empty()})
    }
    pub async fn migration_cvs(&self,ctx:&Context,q:&MigrationCvsQuery,cancel:Cancel)->Result<MigrationCvs>{
        let text=self.migration_commands(ctx,&q.tree_id,&cancel).await?;
        let detail=Box::pin(self.detail(ctx,&crate::pb::Detail{tree_id:q.tree_id.clone(),oid:q.commit_oid.clone(),base_oid:String::new()},cancel)).await?;
        if detail.revision.as_ref().is_none_or(|r|r.parents.len()>1){return Err(unsupported());}
        if detail.files.len()>1000{return Err(limited());}
        Ok(MigrationCvs{tree_id:q.tree_id.clone(),commit_oid:q.commit_oid.clone(),command_present:text.split_ascii_whitespace().any(|v|v=="cvsexportcommit"),
            cvs_present:visible_executable("cvs"),stats_available:detail.stats_available,
            files:detail.files.into_iter().map(|f|MigrationCvsFile{display_path:f.display_path,added:f.added,deleted:f.deleted,binary:f.binary}).collect()})
    }
    pub async fn migration_tool(&self,ctx:&Context,q:&MigrationToolQuery,cancel:Cancel)->Result<MigrationTool>{
        let kind=T::try_from(q.kind).map_err(|_|invalid())?;
        let name=match kind{T::CvsServer=>"cvsserver",T::FilterBranch=>"filter-branch",T::Gui=>"gui",T::Gitk=>"gitk",T::Citool=>"citool",T::Gitweb=>"gitweb",T::Unspecified=>return Err(invalid())};
        let text=self.migration_commands(ctx,&q.tree_id,&cancel).await?;
        Ok(MigrationTool{tree_id:q.tree_id.clone(),kind:q.kind,command:name.into(),command_present:text.split_ascii_whitespace().any(|v|v==name),
            path_executable_visible:visible_executable(if matches!(kind,T::Gitk|T::Gitweb){name}else{match name{"cvsserver"=>"git-cvsserver","filter-branch"=>"git-filter-branch","gui"=>"git-gui","citool"=>"git-citool",_=>return Err(invalid())}}),
            history_collected:false,git_version:self.version.clone()})
    }
    pub async fn migration_web(&self,ctx:&Context,q:&MigrationWebQuery,cancel:Cancel)->Result<MigrationWeb>{
        let port:u16=q.port.try_into().map_err(|_|invalid())?;if port==0{return Err(invalid());}
        let list=self.migration_commands(ctx,&q.tree_id,&cancel).await?;
        if *cancel.borrow(){return Err(canceled());}
        // Explicit, momentary loopback-only bind. No service task, accept,
        // request, external address, background listener or port retention.
        let port_state=match std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port)){
            Ok(socket)=>{drop(socket);P::Available},
            Err(e) if e.kind()==std::io::ErrorKind::AddrInUse=>P::Occupied,
            Err(_)=>P::Unknown,
        };
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        Ok(MigrationWeb{tree_id:q.tree_id.clone(),port:q.port,port_state:port_state as i32,
            instaweb_present:list.split_ascii_whitespace().any(|v|v=="instaweb"),
            visible_server_candidates:["lighttpd","apache2","httpd"].into_iter().filter(|n|visible_executable(n)).count() as u32})
    }
}
