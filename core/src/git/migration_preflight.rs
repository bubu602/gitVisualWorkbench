//! Local migration dependency/capability observations. No connector, GUI,
//! web service or login program is launched. Source addresses and target
//! paths are never received by the core; Qt observes the selected target.
use super::*;
use crate::pb::{MigrationBridgeQuery,MigrationBridge,MigrationBridgeKind as B,MigrationSourceKind as S,
    MigrationCvsQuery,MigrationCvs,MigrationCvsFile,MigrationToolQuery,MigrationTool,MigrationToolKind as T,
    MigrationWebQuery,MigrationWeb,MigrationPortState as P,MigrationCvsEnableState as E};
use std::collections::BTreeMap;
#[cfg(target_os="linux")]
mod gui_capability {
    use super::*;
    use crate::pb::MigrationExecutableState as E;
    use cap_fs_ext::MetadataExt as CapExt;
    use cap_std::fs::PermissionsExt;
    use crate::worktree_capture::{open_root,dir_mount};

    // Metadata of the exact fixed filename only. Never open its contents,
    // launch it, expand PATHEXT, infer tool installation or return any path.
    #[derive(PartialEq,Eq)]
    enum Candidate{Absent,Unknown,Regular{dev:u64,ino:u64,mode:u32,len:u64,stamp:std::time::SystemTime}}
    #[derive(PartialEq,Eq)]
    struct Directory{canonical:PathBuf,id:(u64,u64),mount:u64,stamp:std::time::SystemTime,candidate:Candidate}
    fn stamp(m:&cap_std::fs::Metadata)->Option<std::time::SystemTime>{m.modified().ok().map(|x|x.into_std())}
    fn scene(path:&Path,name:&str)->Option<Directory>{
        if !path.is_absolute()||path.as_os_str().len()>8192{return None;}
        let canonical=path.canonicalize().ok()?;let d=open_root(&canonical).ok()?;
        let before=d.dir_metadata().ok()?;let id=(CapExt::dev(&before),CapExt::ino(&before));let mount=dir_mount(&d).ok()?;let time=stamp(&before)?;
        let candidate=match d.symlink_metadata(name){
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Candidate::Absent,
            Err(_)=>Candidate::Unknown,
            Ok(m) if m.is_file()&&CapExt::dev(&m)==id.0=>Candidate::Regular{dev:CapExt::dev(&m),ino:CapExt::ino(&m),mode:m.permissions().mode(),len:m.len(),stamp:stamp(&m)?},
            Ok(_)=>Candidate::Unknown, // links, directories and special leaves
        };
        let after=d.dir_metadata().ok()?;if (CapExt::dev(&after),CapExt::ino(&after))!=id||stamp(&after)?!=time||path.canonicalize().ok()?!=canonical{return None;}
        let fresh=open_root(&canonical).ok()?;let meta=fresh.dir_metadata().ok()?;
        if (CapExt::dev(&meta),CapExt::ino(&meta))!=id||stamp(&meta)?!=time||dir_mount(&fresh).ok()?!=mount{return None;}
        Some(Directory{canonical,id,mount,stamp:time,candidate})
    }
    fn scan(dirs:&[PathBuf],name:&str,c:&Cancel)->Result<(E,u32,Option<Vec<Directory>>)>{
        if dirs.is_empty()||dirs.len()>128||!matches!(name,"git-gui"|"git-citool"){return Ok((E::Unknown,0,None));}
        let pass=||->Result<Option<Vec<Directory>>>{
            let mut records=Vec::new();for dir in dirs{if *c.borrow(){return Err(canceled());}let Some(value)=scene(dir,name)else{return Ok(None)};records.push(value);}
            Ok(Some(records))
        };
        let Some(first)=pass()?else{return Ok((E::Unknown,0,None))};
        if pass()?.as_ref()!=Some(&first)||first.iter().any(|d|d.candidate==Candidate::Unknown){return Ok((E::Unknown,0,None));}
        let visible=first.iter().any(|d|matches!(&d.candidate,Candidate::Regular{mode,..}if *mode&0o111!=0));
        let nonexec=first.iter().any(|d|matches!(&d.candidate,Candidate::Regular{..}));
        Ok((if visible{E::Visible}else if nonexec{E::NonExecutable}else{E::Absent},first.len()as u32,Some(first)))
    }
    pub(super) async fn observe(g:&Git,ctx:&Context,name:&str,c:&Cancel)->Result<(E,E,u32)>{
        let input=std::env::var_os("PATH");let mut dirs=Vec::new();if let Some(value)=&input{
            dirs=std::env::split_paths(value).take(129).collect();
        }
        let (state,count,seal)=scan(&dirs,name,c)?;
        // The exact existing trusted Git is asked only for its own native
        // exec-path (ambient Git routing removed by command()). Unlike PATH
        // visibility, this does not imply runtime helper availability.
        let scratch=Git::private_git_cache(ctx,None)?;let dir=scratch.path();let args=["--exec-path".to_owned()];
        let(code,raw)=g.run_child(g.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,Some(dir),8192).await?;
        let path=if code==Some(0){raw.strip_suffix(b"\n").and_then(|v|std::str::from_utf8(v).ok()).filter(|v|!v.is_empty()&&!v.chars().any(char::is_control)).map(PathBuf::from)}else{None};
        let (exec,_,exec_seal)=if let Some(path)=&path{scan(&[path.clone()],name,c)?}else{(E::Unknown,0,None)};
        let(path_again,count_again,seal_again)=scan(&dirs,name,c)?;
        let(code_again,raw_again)=g.run_child(g.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,Some(dir),8192).await?;
        let stable_exec=if code_again==code&&raw_again==raw{
            if let Some(path)=path{let (again,_,again_seal)=scan(&[path],name,c)?;if again==exec&&again_seal==exec_seal{exec}else{E::Unknown}}else{E::Unknown}
        }else{E::Unknown};
        if *c.borrow(){return Err(canceled());}
        if std::env::var_os("PATH")!=input||state!=path_again||count!=count_again||seal!=seal_again{return Ok((E::Unknown,stable_exec,0));}Ok((state,stable_exec,count))
    }
}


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
// GitDock's explicitly configured project browsing address, not Gitweb's
// clone URL list, remote URL, or external server configuration. Only a
// simple credential-free HTTP(S) literal is displayable; never launch it.
fn project_web_address(raw:&[u8])->Option<(String,String,String,String)>{
    let text=std::str::from_utf8(raw).ok()?;
    if text.is_empty()||text.len()>512||text.trim()!=text||text.chars().any(|c|c.is_control()||c.is_whitespace())||text.contains(['?','#','@','%','\\']){return None;}
    let (scheme,rest)=text.split_once("://")?;let scheme=scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(),"http"|"https"){return None;}
    let (authority,path)=rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host,port,hidden)=super::presentation_review::parse_host(authority,true).ok()?;
    if hidden||super::commit_note::sensitive_note(path)||path.contains("//")||path.split('/').any(|part|matches!(part,"."|"..")||part.len()>96)||!path.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'/'|b'.'|b'_'|b'-')){return None;}
    let host_display=if host.contains(':'){format!("[{host}]")}else{host.clone()};let authority=if port.is_empty(){host_display}else{format!("{host_display}:{port}")};
    let address=format!("{scheme}://{authority}{path}");
    Some((address,scheme,host,port))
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
        let gui=matches!(kind,T::Gui|T::Citool);
        #[cfg(target_os="linux")]
        if gui&&ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"工具诊断所属仓库已变化"));}
        let name=match kind{T::CvsServer=>"cvsserver",T::FilterBranch=>"filter-branch",T::Gui=>"gui",T::Gitk=>"gitk",T::Citool=>"citool",T::Gitweb=>"gitweb",T::Unspecified=>return Err(invalid())};
        let text=self.migration_commands(ctx,&q.tree_id,&cancel).await?;
        let mut result=MigrationTool{tree_id:q.tree_id.clone(),kind:q.kind,command:name.into(),command_present:text.split_ascii_whitespace().any(|v|v==name),
            path_executable_visible:!(cfg!(target_os="linux")&&gui)&&visible_executable(if matches!(kind,T::Gitk|T::Gitweb){name}else{match name{"cvsserver"=>"git-cvsserver","filter-branch"=>"git-filter-branch","gui"=>"git-gui","citool"=>"git-citool",_=>return Err(invalid())}}),
            history_collected:false,git_version:self.version.clone(),..Default::default()};
        #[cfg(target_os="linux")]
        if gui{
            let candidate=if kind==T::Gui{"git-gui"}else{"git-citool"};
            let(path_state,exec_state,count)=Box::pin(gui_capability::observe(self,ctx,candidate,&cancel)).await?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"工具诊断所属仓库已变化"));}
            result.fixed_gui_filename_observed=true;result.gui_path_candidate_state=path_state as i32;
            result.gui_exec_path_candidate_state=exec_state as i32;result.gui_path_directories_observed=count;
            result.path_executable_visible=path_state==crate::pb::MigrationExecutableState::Visible;
        }
        if kind==T::Gitweb{
            result.web_address_state="unknown".into();
            let local=crate::pb::LocalConfigQuery{tree_id:q.tree_id.clone()};
            if let Ok((raw,seal))=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await{
                if let Ok(rows)=super::config_overview::records(&raw){
                    let values=rows.iter().filter_map(|(k,v)|(*k==b"gitdock.webviewurl").then_some(*v)).collect::<Vec<_>>();
                    let includes=rows.iter().filter(|(k,_)|super::config_overview::is_include(k)).count() as u32;
                    let address=if values.len()==1{project_web_address(values[0])}else{None};
                    if Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await.is_ok_and(|(again,next)|again==raw&&next==seal){
                        result.web_config_observed=true;result.web_include_count=includes;
                        result.web_address_state=match values.len(){0=>"not_configured",1 if address.is_some()=>"configured",1=>"hidden_or_invalid",_=>"ambiguous"}.into();
                        if let Some((url,scheme,host,port))=address{result.web_address=url;result.web_scheme=scheme;result.web_host=host;result.web_port=port;}
                    }
                }
            }
            if *cancel.borrow(){return Err(canceled());}
        }
        if kind==T::CvsServer{
            // Direct local Git config only, never read a service config or
            // expose arbitrary gitcvs values, database credentials or paths.
            // git-cvsserver documents one branch per CVS module. Ref capture
            // uses the existing bounded nofollow/same-volume files backend.
            // Both observations must survive a second exact read; failures
            // remain unknown, not disabled/not-configured.
            let local=crate::pb::LocalConfigQuery{tree_id:q.tree_id.clone()};
            if let Ok((raw,config_seal))=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await{
                if let Ok(records)=super::config_overview::records(&raw){
                    let enabled=|key:&[u8]|{
                        let mut found=records.iter().filter(|(k,_)|*k==key);
                        let Some((_,v))=found.next()else{return E::NotConfigured;};
                        if found.next().is_some(){return E::Unknown;}
                        if [b"true".as_slice(),b"yes",b"on",b"1"].iter().any(|x|v.eq_ignore_ascii_case(x)){E::Enabled}
                        else if [b"false".as_slice(),b"no",b"off",b"0"].iter().any(|x|v.eq_ignore_ascii_case(x)){E::Disabled}else{E::Unknown}
                    };
                    let direct=enabled(b"gitcvs.enabled");let ext=enabled(b"gitcvs.ext.enabled");let pserver=enabled(b"gitcvs.pserver.enabled");
                    let includes=records.iter().filter(|(k,_)|*k==b"include.path"||k.starts_with(b"includeif.")&&k.ends_with(b".path")).count() as u32;
                    // An included/worktree configuration is not interpreted
                    // against a source repo. Local rows only for a direct
                    // supported layout and no external/ambiguous ref config.
                    let supported=includes==0&&!records.iter().any(|(k,v)|
                        matches!(*k,b"extensions.worktreeconfig"|b"core.worktree")||*k==b"extensions.refstorage"&&*v!=b"files");
                    if supported {
                        if let Ok((root,_))=super::commit_note::paths(ctx,&q.tree_id){
                            if let Ok(snapshot)=super::ref_diagnostics::capture(&root,&cancel){
                                if let Ok(refs)=super::ref_diagnostics::refs(&snapshot,ctx.oid_len){
                                    let mut modules=Vec::new();let mut complete=true;
                                    for (name,r) in refs{
                                        let Some(module)=name.strip_prefix("refs/heads/")else{continue;};
                                        if module.is_empty()||module.len()>240||module.chars().any(char::is_control)||
                                            r.state!="direct"||!is_oid(&r.oid,ctx.oid_len)||super::commit_note::sensitive_note(module)||modules.len()>=100{
                                            complete=false;break;
                                        }
                                        modules.push(crate::pb::Branch{name,oid:r.oid});
                                    }
                                    if complete&&super::commit_note::paths(ctx,&q.tree_id).and_then(|(again,_)|super::ref_diagnostics::capture(&again,&cancel)).is_ok_and(|again|again==snapshot){
                                        result.cvs_local_modules=modules;result.cvs_ref_mapping_observed=true;
                                    }
                                }
                            }
                        }
                    }
                    if Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await.is_ok_and(|(again,seal)|again==raw&&seal==config_seal){
                        result.cvs_config_observed=true;result.cvs_direct_enabled=direct as i32;
                        result.cvs_ext_enabled=ext as i32;result.cvs_pserver_enabled=pserver as i32;result.cvs_include_count=includes;
                    }else{result.cvs_local_modules.clear();result.cvs_ref_mapping_observed=false;}
                }
            }
            if *cancel.borrow(){return Err(canceled());}
        }
        Ok(result)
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
