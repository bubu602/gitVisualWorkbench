//! Direct config observations: no includes, no effective config, no value disclosure.
use super::*;
use crate::pb::{LocalConfigQuery,LocalConfigOverview,RemoteConfigQuery,RemoteConfigOverview,RemoteConfigRow};
use crate::worktree_capture::{LocalConfigObservation,ObservationSeal};
use std::collections::{BTreeMap,BTreeSet};

pub(super) fn is_include(key:&[u8])->bool{
    key==b"include.path"||key.starts_with(b"includeif.")&&key.ends_with(b".path")
}
pub(super) fn transport(value:&[u8])->String{
    let lower=value.to_ascii_lowercase();
    let class=if lower.is_empty(){"empty"}
        else if lower.starts_with(b"https://"){"https"}
        else if lower.starts_with(b"http://"){"http"}
        else if lower.starts_with(b"ssh://")||lower.starts_with(b"git+ssh://")||lower.starts_with(b"ssh+git://"){"ssh"}
        else if lower.starts_with(b"git://"){"git"}
        else if lower.starts_with(b"file://"){"file"}
        else if lower.starts_with(b"/")||lower.starts_with(b"./")||lower.starts_with(b"../")||(lower.first().is_some_and(|b|b.is_ascii_alphabetic())&&lower.get(1)==Some(&b':')&&matches!(lower.get(2),Some(b'/'|b'\\'))){"local"}
        else {"other/unknown"};
    class.into()
}
// Bounded syntactic candidate review only. Do not resolve DNS, probe paths,
// inspect credential helpers, parse remote helper commands or echo an address.
fn endpoint_candidate(value:&str)->Result<String>{
    if value.is_empty()||value.len()>2048||value.trim()!=value||value.chars().any(char::is_control){return Err(invalid());}
    let class=transport(value.as_bytes());
    if matches!(class.as_str(),"https"|"http"|"ssh"|"git"|"file"){
        let Some((scheme,rest))=value.split_once("://")else{return Err(invalid());};
        if !matches!(scheme,"https"|"http"|"ssh"|"git"|"file")||value.contains('?')||value.contains('#')||value.chars().any(char::is_whitespace){return Err(invalid());}
        if class=="file" {
            // Only path-shaped file URLs, no remote host, no UNC.
            if !rest.starts_with('/')||rest.starts_with("//")||rest=="/"||rest.contains('\\'){return Err(invalid());}
        }else{
            let (host,path)=rest.split_once('/').ok_or_else(invalid)?;
            let (name,port)=match host.split_once(':'){Some((n,p))=>(n,Some(p)),None=>(host,None)};
            if name.is_empty()||name.len()>253||path.is_empty()||!name.split('.').all(|label|!label.is_empty()&&label.len()<=63&&label.as_bytes()[0].is_ascii_alphanumeric()&&label.as_bytes()[label.len()-1].is_ascii_alphanumeric()&&label.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'))||
                port.is_some_and(|p|p.is_empty()||!p.bytes().all(|b|b.is_ascii_digit())||p.parse::<u16>().ok().is_none_or(|n|n==0))||
                path.contains('\\'){return Err(invalid());}
        }
    }else if class=="local"{
        let b=value.as_bytes();
        let drive=cfg!(windows)&&b.first().is_some_and(u8::is_ascii_alphabetic)&&b.get(1)==Some(&b':')&&matches!(b.get(2),Some(b'/'|b'\\'));
        if (!value.starts_with('/')&&!drive)||value.starts_with("//")||value.starts_with("\\")||value=="/"{return Err(invalid());}
    }else{return Err(invalid());}
    Ok(class)
}
pub(super) fn review_remote_name(name:&str)->bool{
    let b=name.as_bytes();!b.is_empty()&&b.len()<=64&&b[0].is_ascii_alphanumeric()&&
        b.iter().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'.'|b'_'|b'-'))&&
        !name.contains("..")&&!name.ends_with('.')&&!name.ends_with(".lock")
}
pub(super) fn review_branch_tail(tail:&str)->bool{
    !tail.is_empty()&&tail.len()<=180&&!tail.contains("..")&&tail.split('/').all(|p|!p.is_empty()&&!p.starts_with('.')&&!p.ends_with('.')&&!p.ends_with(".lock")&&p.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-')))
}
fn name_label(raw:&[u8])->String{
    if raw.len()>120||raw.is_empty()||!raw.iter().all(|b| b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-'|b'/')){
        "[远端名称已隐藏]".into()
    }else{display(&String::from_utf8_lossy(raw),120)}
}
// Exact direct literal only: deliberately not a complete Git alias parser,
// not a safe execution allowlist. Arbitrary options/paths/quotes/values are
// never sent to the UI, even if their first word looks familiar.
fn alias_display_literal(raw:&[u8])->Option<&str>{
    let value=std::str::from_utf8(raw).ok()?;
    if matches!(value,"status"|"status -s"|"status --short"|"log"|"log --oneline"|"branch --list"|"show --stat"|"diff --stat"){return Some(value);}
    let mut words=value.split(' ');
    if words.next()!=Some("log"){return None;}
    let count=words.next()?.strip_prefix('-')?;
    if count.is_empty()||count.len()>3||count.starts_with('0')||!count.bytes().all(|b|b.is_ascii_digit())||!(1..=100).contains(&count.parse::<u32>().ok()?){return None;}
    match (words.next(),words.next()){(None,None)|(Some("--oneline"),None)=>Some(value),_=>None}
}
#[derive(Default)]
struct AliasHeadRisk{external:bool,cycle:bool,unknown:bool}
fn alias_head_risk(name:&[u8],groups:&BTreeMap<Vec<u8>,Vec<&[u8]>>,visiting:&mut BTreeSet<Vec<u8>>,finished:&mut BTreeSet<Vec<u8>>,risk:&mut AliasHeadRisk){
    if finished.contains(name){return;}
    if !visiting.insert(name.to_vec()){risk.cycle=true;return;}
    if let Some(values)=groups.get(name){
        // Duplicate definitions are never resolved as an effective winner;
        // conservatively inspect each possible literal first-word path.
        if values.len()!=1{risk.unknown=true;}
        for value in values{
            let trimmed=value.iter().position(|b|!b.is_ascii_whitespace()).map(|i|&value[i..]).unwrap_or_default();
            if trimmed.starts_with(b"!"){risk.external=true;continue;}
            let head=trimmed.split(|b|b.is_ascii_whitespace()).next().unwrap_or_default().to_ascii_lowercase();
            if head.is_empty()||!head.iter().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_')){risk.unknown=true;continue;}
            if groups.contains_key(&head){risk.unknown=true;alias_head_risk(&head,groups,visiting,finished,risk);}
            else if alias_display_literal(value).is_none(){risk.unknown=true;}
        }
    }else{risk.unknown=true;}
    visiting.remove(name);finished.insert(name.to_vec());
}
// Only ordinary in-place .git or bare repository layouts: no new Git
// discovery on the source, since even rev-parse reads included config.
pub(super) fn direct_context(ctx:&Context,tree_id:&str)->Result<()>{
    let stale=||failure(ErrorCode::StaleContext,"仓库位置已变化，请重新打开");
    if tree_id!=ctx.repo.tree_id{return Err(stale());}
    let root=Path::new(&ctx.repo.root);
    if root!=ctx.cwd||root.canonicalize().map_err(|_|stale())?!=root{return Err(stale());}
    let expected=if ctx.repo.bare{root.to_path_buf()}else{root.join(".git")};
    if expected!=Path::new(&ctx.repo.git_dir)||expected!=Path::new(&ctx.repo.common_dir){return Err(unsupported());}
    let md=std::fs::symlink_metadata(&expected).map_err(|_|stale())?;
    if !md.file_type().is_dir()||expected.canonicalize().map_err(|_|stale())?!=expected{return Err(stale());}
    Ok(())
}
// A private equality seal, never serialized or stored in user-visible receipts.
pub(super) struct ConfigDraftObservation {
    id:u64,tree:String,target:i32,remove:bool,candidate:String,
    seal:(u64,ObservationSeal),values:Vec<i32>,
}
pub(super) struct LiveRemotePrepared{
    config:LocalConfigObservation,target:crate::owned_remote::LiveTarget,
    challenge:[u8;32],name:String,tree:String,
}
pub(super) struct LiveFetchPrepared{
    live:Arc<LiveRemotePrepared>,challenge:[u8;32],local:String,remote:String,
}
pub(super) struct LivePublicationOffer{fetch:Arc<LiveFetchPrepared>,challenge:[u8;32]}
pub(super) struct LivePublicationPlan{offer:Arc<LivePublicationOffer>,plan:crate::pb::LiveFetchPublication}
pub(super) struct OrdinaryPublicationPlan{offer:Arc<LivePublicationOffer>,plan:crate::pb::OrdinaryTrackingPublication}
pub(super) struct ControlledImportPlan{offer:Arc<LivePublicationOffer>,plan:crate::pb::ControlledImportPublication}
impl Context{
    pub fn discard_config_draft_observation(&mut self){self.config_draft_observation=None;}
    pub fn discard_import_offer(&mut self){self.import_offer=None;}
    pub fn discard_import_plan(&mut self){self.import_plan=None;}
    pub fn discard_ordinary_offer(&mut self){self.ordinary_offer=None;}
    pub fn discard_ordinary_plan(&mut self){self.ordinary_plan=None;}
    pub fn discard_publication_offer(&mut self){self.live_publication_offer=None;}
    pub fn discard_publication_plan(&mut self){self.live_publication_plan=None;}
    pub fn discard_live_remote(&mut self){self.live_remote=None;}
    pub fn discard_live_fetch(&mut self){self.live_fetch=None;}
}
pub(super) fn live_challenge()->Result<[u8;32]>{
    #[cfg(target_os="linux")]
    {use std::io::Read;let mut c=[0;32];std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut c)).map_err(|_|unsupported())?;Ok(c)}
    #[cfg(not(target_os="linux"))]
    {Err(unsupported())}
}
pub(super) fn live_endpoint(raw:&[u8],name:&str)->Result<String>{
    let refused=||failure(ErrorCode::Unsupported,"实时读取仅支持唯一直接登记的应用自有本地接收器；不支持 include、重写、凭据或外部传输");
    let prefix=format!("remote.{name}.");
    let overlapping=format!("remote.{name}/");
    let mut url=None;let mut fetch=0;
    for (key,val) in records(raw)?{
        if is_include(key)||key.starts_with(b"url.")||key.starts_with(b"credential.")||key.starts_with(b"http.")||key.starts_with(b"https.")||key.starts_with(b"protocol.")||
            matches!(key,b"core.sshcommand"|b"core.gitproxy"|b"core.worktree"|b"extensions.worktreeconfig")||key.starts_with(overlapping.as_bytes()){return Err(refused());}
        if let Some(field)=key.strip_prefix(prefix.as_bytes()){
            match field{
                b"url" if url.is_none()=>{url=Some(std::str::from_utf8(val).map_err(|_|refused())?.to_owned());},
                b"fetch" if fetch==0=>{let canonical=format!("refs/heads/*:refs/remotes/{name}/*");if val!=canonical.as_bytes()&&val!=format!("+{canonical}").as_bytes(){return Err(refused());}fetch+=1;},
                // Duplicate URL, push override, helper/uploadpack/proxy/mirror,
                // unusual refspec or unfamiliar selected remote key: fail closed.
                _=>return Err(refused()),
            }
        }
    }
    url.ok_or_else(refused)
}
// This is an allowlist, not a general effective config parser. Ordinary
// publication avoids reflogs by requiring explicitly disabled reflogs; it
// never edits the source config to make a repository eligible.
pub(super) fn ordinary_profile(raw:&[u8],name:&str,workspace:&str,format:&str)->Result<()>{
    let refused=||failure(ErrorCode::Unsupported,"普通仓库跟踪发布仅支持唯一直接受控远端、文件引用布局和明确关闭 reflog 的安全配置");
    if !review_remote_name(name)||workspace.len()!=16||!workspace.bytes().all(|b|b.is_ascii_alphanumeric()){return Err(refused());}
    let url=format!("file:///tmp/gitdock-owned-remote-{workspace}/receiver.git");
    let mapping=format!("+refs/heads/*:refs/remotes/{name}/*");
    let prefix=format!("remote.{name}.");
    let mut seen=std::collections::HashSet::new();
    for (k,v) in records(raw)?{
        if !seen.insert(k){return Err(refused());}
        let allowed=match k{
            b"core.repositoryformatversion"=>v==if format=="sha256"{b"1"}else{b"0"},
            b"core.filemode"=>matches!(v,b"true"|b"false"),
            b"core.bare"=>v==b"false",
            b"core.logallrefupdates"=>v==b"false",
            b"extensions.objectformat"=>format=="sha256"&&v==b"sha256",
            b"user.name"|b"user.email"=>!v.is_empty()&&v.len()<=512&&!v.iter().any(|b|b.is_ascii_control()),
            b"branch.main.remote"=>v==name.as_bytes(),
            b"branch.main.merge"=>v==b"refs/heads/main",
            _=>match k.strip_prefix(prefix.as_bytes()){Some(b"url")=>v==url.as_bytes(),Some(b"fetch")=>v==mapping.as_bytes(),_=>false},
        };
        if !allowed{return Err(refused());}
    }
    let url_key=format!("{prefix}url");let fetch_key=format!("{prefix}fetch");
    for key in [b"core.repositoryformatversion".as_slice(),b"core.bare",b"core.logallrefupdates",url_key.as_bytes(),fetch_key.as_bytes()]{
        if !seen.contains(key){return Err(refused());}
    }
    if format=="sha256"&&!seen.contains(b"extensions.objectformat".as_slice())||seen.contains(b"branch.main.remote".as_slice())!=seen.contains(b"branch.main.merge".as_slice()){return Err(refused());}
    Ok(())
}
impl Git{
    pub(super) async fn direct_config_records(&self,ctx:&Context,q:&LocalConfigQuery,cancel:&Cancel)->Result<Vec<u8>>{
        Box::pin(self.direct_config_records_observed(ctx,q,cancel)).await.map(|(records,_)|records)
    }
    pub(super) async fn direct_config_records_observed(&self,ctx:&Context,q:&LocalConfigQuery,cancel:&Cancel)->Result<(Vec<u8>,(u64,ObservationSeal))>{
        direct_context(ctx,&q.tree_id)?;
        let git_dir=PathBuf::from(&ctx.repo.git_dir);let common=PathBuf::from(&ctx.repo.common_dir);
        let worker=cancel.clone();
        let observed=tokio::task::spawn_blocking(move||LocalConfigObservation::capture(&git_dir,&common,&worker)).await.map_err(|_|failed())??;
        Box::pin(self.parse_direct_config_observation(ctx,q,cancel,observed)).await
    }
    async fn parse_direct_config_observation(&self,ctx:&Context,q:&LocalConfigQuery,cancel:&Cancel,observed:LocalConfigObservation)->Result<(Vec<u8>,(u64,ObservationSeal))>{
        let scratch=Self::private_git_cache(ctx,None)?;
        let source=observed.bytes()?;
        let limit=crate::worktree_policy::MAX_CONFIG_BYTES;
        if source.len()>limit{return Err(limited());}
        if source.contains(&0){return Err(unsupported());}
        let args=["config","--file","-","--no-includes","--null","--list"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(scratch.path()),&args);command.env("GIT_DIR",scratch.path());
        let (code,records)=self.run_child(command,Some(source.to_vec()),cancel.clone(),Duration::from_secs(15),true,None,limit).await?;
        if code!=Some(0){return Err(unsupported());}
        let worker=cancel.clone();
        let seal=tokio::task::spawn_blocking(move||{observed.recheck(&worker)?;Ok::<_,Failure>(observed.seal())}).await.map_err(|_|failed())??;
        direct_context(ctx,&q.tree_id)?;
        if *cancel.borrow(){return Err(canceled());}
        Ok((records,seal))
    }
    pub async fn live_remote_prepare(&self,ctx:&mut Context,q:&crate::pb::LiveRemotePrepare,cancel:Cancel)->Result<crate::pb::LiveRemotePlan>{
        ctx.discard_live_remote();
        if !review_remote_name(&q.remote_name)||!q.previously_observed_oid.is_empty()&&!is_oid(&q.previously_observed_oid,ctx.oid_len){return Err(invalid());}
        direct_context(ctx,&q.tree_id)?;
        let stale=||failure(ErrorCode::StaleContext,"仓库配置或身份已变化，请重新复核");
        if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale());}
        crate::owned_remote::LiveTarget::check_install(self.exe.clone()).await?;
        let git_dir=PathBuf::from(&ctx.repo.git_dir);let common=PathBuf::from(&ctx.repo.common_dir);let worker=cancel.clone();
        let config=tokio::task::spawn_blocking(move||LocalConfigObservation::capture(&git_dir,&common,&worker)).await.map_err(|_|failed())??;
        let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
        let url=live_endpoint(&raw,&q.remote_name)?;
        let target=crate::owned_remote::LiveTarget::prepare(self.exe.clone(),url,cancel.clone()).await?;
        let worker=cancel.clone();let config=tokio::task::spawn_blocking(move||{config.recheck(&worker)?;Ok::<_,Failure>(config)}).await.map_err(|_|failed())??;
        direct_context(ctx,&q.tree_id)?;
        if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale());}
        let challenge=live_challenge()?;
        let plan=crate::pb::LiveRemotePlan{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),challenge:challenge.to_vec(),workspace_id:target.workspace_id().into()};
        ctx.live_remote=Some(Arc::new(LiveRemotePrepared{config,target,challenge,name:q.remote_name.clone(),tree:q.tree_id.clone()}));Ok(plan)
    }
    pub async fn live_remote_read(&self,ctx:&mut Context,q:&crate::pb::LiveRemoteRead,cancel:Cancel)->Result<crate::pb::LiveRemoteObservation>{
        if !q.explicitly_consented||!review_remote_name(&q.remote_name)||q.challenge.len()!=32||!q.previously_observed_oid.is_empty()&&!is_oid(&q.previously_observed_oid,ctx.oid_len){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"选中远端、配置或仓库身份已变化，请重新复核");
        let p=ctx.live_remote.as_ref().filter(|p|p.tree==q.tree_id&&p.name==q.remote_name&&p.challenge==q.challenge.as_slice()&&p.target.workspace_id()==q.workspace_id).ok_or_else(stale)?.clone();
        let recheck=|ctx:&Context|->Result<()>{
            direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale());}Ok(())
        };
        recheck(ctx)?;
        let worker=cancel.clone();let plan=p.clone();tokio::task::spawn_blocking(move||plan.config.recheck(&worker)).await.map_err(|_|failed())??;
        let (format,tip)=p.target.read(self.exe.clone(),cancel.clone()).await?;
        if format!=ctx.repo.object_format{return Err(failure(ErrorCode::Unsupported,"接收器对象格式与当前仓库不一致"));}
        let worker=cancel.clone();let plan=p.clone();tokio::task::spawn_blocking(move||plan.config.recheck(&worker)).await.map_err(|_|failed())??;
        recheck(ctx)?;
        let empty=tip.is_none();let id=tip.unwrap_or_default();
        ctx.discard_live_fetch();
        let mut fetch_challenge=vec![];let mut local_head_oid=String::new();
        if !empty&&is_oid(&ctx.repo.head_oid,ctx.oid_len){
            let challenge=live_challenge()?;fetch_challenge=challenge.to_vec();local_head_oid=ctx.repo.head_oid.clone();
            ctx.live_fetch=Some(Arc::new(LiveFetchPrepared{live:p.clone(),challenge,local:local_head_oid.clone(),remote:id.clone()}));
        }
        Ok(crate::pb::LiveRemoteObservation{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),workspace_id:p.target.workspace_id().into(),object_format:format,observed_head_oid:id.clone(),observed_main_oid:id.clone(),receiver_empty:empty,source_config_unchanged:true,snapshot_changed:!q.previously_observed_oid.is_empty()&&q.previously_observed_oid!=id,network_used:false,fetch_challenge,local_head_oid})
    }
    async fn live_local_snapshot(&self,ctx:&Context,oid:&str,c:&Cancel)->Result<crate::owned_remote::CommitSnapshot>{
        // Avoid recursive object alternates and arbitrary backing directories.
        for path in ["objects/info/alternates","objects/info/http-alternates"]{
            if !matches!(std::fs::symlink_metadata(Path::new(&ctx.repo.common_dir).join(path)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(unsupported());}
        }
        let view=self.private_object_view(ctx,c).await?;let dir=view.path();
        let read=|args:Vec<String>,cap|async move{
            let (code,bytes)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,None,cap).await?;
            if code!=Some(0){return Err(failed());}Ok::<_,Failure>(bytes)
        };
        let commit=read(vec!["cat-file".into(),"commit".into(),oid.into()],128*1024).await?;
        let rows=read(vec!["ls-tree".into(),"-r".into(),"-z".into(),"--full-tree".into(),oid.into()],256*1024).await?;
        crate::owned_remote::commit_snapshot(&commit,&rows,&ctx.repo.object_format)
    }
    pub async fn live_fetch_preview(&self,ctx:&mut Context,q:&crate::pb::LiveFetchPreview,cancel:Cancel)->Result<crate::pb::LiveFetchObservation>{
        if !q.explicitly_consented||!review_remote_name(&q.remote_name)||q.challenge.len()!=32||!is_oid(&q.reviewed_remote_oid,ctx.oid_len)||!is_oid(&q.reviewed_local_oid,ctx.oid_len){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"抓取复核的配置、HEAD 或远端尖端已变化，请重新读取");
        let p=ctx.live_fetch.as_ref().filter(|p|p.live.tree==q.tree_id&&p.live.name==q.remote_name&&p.live.target.workspace_id()==q.workspace_id&&p.challenge==q.challenge.as_slice()&&p.local==q.reviewed_local_oid&&p.remote==q.reviewed_remote_oid).ok_or_else(stale)?.clone();
        let source_check=|ctx:&Context|->Result<()>{
            direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale());}Ok(())
        };
        source_check(ctx)?;
        crate::owned_remote::LiveTarget::check_install(self.exe.clone()).await?;
        let worker=cancel.clone();let plan=p.clone();tokio::task::spawn_blocking(move||plan.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        let local=Box::pin(self.live_local_snapshot(ctx,&p.local,&cancel)).await?;
        let fetched=p.live.target.fetch(self.exe.clone(),p.remote.clone(),cancel.clone()).await?;
        let worker=cancel.clone();let plan=p.clone();tokio::task::spawn_blocking(move||plan.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;source_check(ctx)?;
        let again=Box::pin(self.live_local_snapshot(ctx,&p.local,&cancel)).await?;
        if again.tree!=local.tree||again.author_identity!=local.author_identity||again.entries!=local.entries{return Err(stale());}
        let worker=cancel.clone();let plan=p.clone();tokio::task::spawn_blocking(move||plan.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;source_check(ctx)?;
        let remote=fetched.commit;
        let mut added=0;let mut removed=0;let mut modified=0;let mut unchanged=0;
        for (path,entry) in &remote.entries{match local.entries.get(path){None=>added+=1,Some(prior) if prior==entry=>unchanged+=1,Some(_)=>modified+=1}}
        for path in local.entries.keys(){if !remote.entries.contains_key(path){removed+=1;}}
        // This offer is not write authority. Only the exact normal source
        // under the same durable enrollment can receive a publication plan.
        ctx.discard_publication_offer();ctx.discard_ordinary_offer();ctx.discard_import_offer();
        let mut publication_challenge=vec![];let mut ordinary_publication_challenge=vec![];let mut import_challenge=vec![];
        if q.remote_name=="owned"&&p.local==p.remote&&ctx.repo.root==format!("/tmp/gitdock-owned-remote-{}/source",q.workspace_id){
            let challenge=live_challenge()?;publication_challenge=challenge.to_vec();
            ctx.live_publication_offer=Some(Arc::new(LivePublicationOffer{fetch:p.clone(),challenge}));
        }else if p.local==p.remote&&!ctx.repo.bare&&!ctx.repo.shallow&&ctx.head_ref_raw=="refs/heads/main"{
            let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
            if ordinary_profile(&raw,&q.remote_name,&q.workspace_id,&ctx.repo.object_format).is_ok(){
                let challenge=live_challenge()?;ordinary_publication_challenge=challenge.to_vec();
                ctx.ordinary_offer=Some(Arc::new(LivePublicationOffer{fetch:p.clone(),challenge}));
            }
        }else if p.local!=p.remote&&!ctx.repo.bare&&!ctx.repo.shallow&&ctx.head_ref_raw=="refs/heads/main"{
            let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
            if ordinary_profile(&raw,&q.remote_name,&q.workspace_id,&ctx.repo.object_format).is_ok(){
                // Only offer missing candidate closure. Actual anchored native
                // source verification repeats after vault approval.
                let view=self.private_object_view(ctx,&cancel).await?;
                let args=["cat-file".into(),"--batch-check=%(objectname) %(objecttype)".into()];
                let (code,bytes)=self.run_child(self.command(Some(view.path()),&args),Some(format!("{}\n",p.remote).into_bytes()),cancel.clone(),Duration::from_secs(15),true,None,128).await?;
                if code==Some(0)&&bytes==format!("{} missing\n",p.remote).as_bytes(){
                    let challenge=live_challenge()?;import_challenge=challenge.to_vec();
                    ctx.import_offer=Some(Arc::new(LivePublicationOffer{fetch:p.clone(),challenge}));
                }else if code==Some(0)&&bytes==format!("{} commit\n",p.remote).as_bytes(){
                    let challenge=live_challenge()?;ordinary_publication_challenge=challenge.to_vec();
                    ctx.ordinary_offer=Some(Arc::new(LivePublicationOffer{fetch:p.clone(),challenge}));
                }
            }
        }
        Ok(crate::pb::LiveFetchObservation{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),workspace_id:q.workspace_id.clone(),object_format:ctx.repo.object_format.clone(),
            remote_oid:p.remote.clone(),local_oid:p.local.clone(),remote_tree_oid:remote.tree,local_tree_oid:local.tree,remote_author:remote.author,local_author:local.author,
            author_same:remote.author_identity==local.author_identity,added,removed,modified,unchanged,pack_bytes:fetched.pack_bytes,private_receiver_verified:true,source_config_unchanged:true,source_head_unchanged:true,network_used:false,publication_challenge,ordinary_publication_challenge,import_challenge})
    }
    pub async fn live_fetch_publish_prepare(&self,ctx:&mut Context,q:&crate::pb::LiveFetchPublishPrepare,cancel:Cancel)->Result<crate::pb::LiveFetchPublication>{
        if !q.explicitly_review||q.challenge.len()!=32{return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"本地跟踪发布预核验已过期，请重新读取");
        let offer=ctx.live_publication_offer.as_ref().filter(|p|p.challenge==q.challenge.as_slice()&&p.fetch.live.tree==q.tree_id&&p.fetch.live.target.workspace_id()==q.workspace_id).ok_or_else(stale)?.clone();
        direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale());}
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        let mut plan=crate::owned_remote::publication_prepare(self.exe.clone(),ctx.repo.root.clone(),q.workspace_id.clone(),offer.fetch.remote.clone(),cancel.clone()).await?;
        plan.tree_id=q.tree_id.clone();
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        ctx.live_publication_plan=Some(Arc::new(LivePublicationPlan{offer,plan:plan.clone()}));Ok(plan)
    }
    pub async fn live_fetch_publish_confirm(&self,ctx:&Context,q:crate::pb::LiveFetchPublishConfirm,cancel:Cancel)->Result<crate::pb::LiveFetchPublication>{
        if !q.explicitly_confirmed||q.challenge.len()!=32||q.plan_id.len()!=32||q.receipt_digest.len()!=32{return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"本地跟踪发布确认已失效；不会重放");
        let p=ctx.live_publication_plan.as_ref().filter(|p|p.plan.tree_id==q.tree_id&&p.plan.workspace_id==q.workspace_id&&p.plan.plan_id==q.plan_id&&p.plan.receipt_digest==q.receipt_digest&&p.plan.challenge==q.challenge).ok_or_else(stale)?.clone();
        direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale());}
        let worker=cancel.clone();let plan=p.clone();tokio::task::spawn_blocking(move||plan.offer.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        crate::owned_remote::publication_confirm(self.exe.clone(),ctx.repo.root.clone(),q,cancel).await
    }
    pub async fn live_fetch_publish_recheck(&self,ctx:&Context,q:crate::pb::LiveFetchPublishRecheck,cancel:Cancel)->Result<crate::pb::LiveFetchPublication>{
        if q.plan_id.len()!=32{return Err(invalid());}direct_context(ctx,&q.tree_id)?;
        if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(failure(ErrorCode::StaleContext,"源仓库身份已变化"));}
        crate::owned_remote::publication_recheck(self.exe.clone(),ctx.repo.root.clone(),q,cancel).await
    }
    pub(super) async fn ordinary_pack(&self,ctx:&Context,oid:&str,c:&Cancel)->Result<Vec<u8>>{
        crate::owned_remote::LiveTarget::check_install(self.exe.clone()).await?;
        Box::pin(self.verify_staged_head(ctx,c)).await?;
        let view=self.private_object_view(ctx,c).await?;let args=["pack-objects".into(),"--stdout".into(),"--revs".into()];
        let (code,pack)=self.run_child(self.command(Some(view.path()),&args),Some(format!("{oid}\n").into_bytes()),c.clone(),Duration::from_secs(20),true,None,4*1024*1024).await?;
        if code!=Some(0)||!pack.starts_with(b"PACK"){return Err(unsupported());}
        crate::owned_remote::LiveTarget::check_install(self.exe.clone()).await?;
        Box::pin(self.verify_staged_head(ctx,c)).await?;Ok(pack)
    }
    pub(super) async fn ordinary_source_profile(&self,ctx:&Context,tree:&str,remote:&str,workspace:&str,c:&Cancel)->Result<()>{
        crate::owned_remote::LiveTarget::check_install(self.exe.clone()).await?;
        direct_context(ctx,tree)?;
        if ctx.repo.bare||ctx.repo.shallow||ctx.head_ref_raw!="refs/heads/main"||ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(unsupported());}
        let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:tree.into()},c)).await?;
        ordinary_profile(&raw,remote,workspace,&ctx.repo.object_format)
    }
    pub async fn ordinary_tracking_prepare(&self,ctx:&mut Context,q:&crate::pb::OrdinaryTrackingPrepare,cancel:Cancel)->Result<crate::pb::OrdinaryTrackingPublication>{
        if !q.explicitly_review||!q.explicitly_approve_vault||q.challenge.len()!=32{return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"普通跟踪发布预核验已失效，请重新读取");
        let offer=ctx.ordinary_offer.as_ref().filter(|p|p.challenge==q.challenge.as_slice()&&p.fetch.live.tree==q.tree_id&&p.fetch.live.name==q.remote_name&&p.fetch.live.target.workspace_id()==q.workspace_id).ok_or_else(stale)?.clone();
        self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel).await?;
        let digest=Sha256::digest(offer.fetch.live.config.bytes()?).into();
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        let pack=Box::pin(self.ordinary_pack(ctx,&offer.fetch.remote,&cancel)).await?;
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        let mut plan=crate::owned_remote::ordinary_tracking_prepare(self.exe.clone(),ctx.repo.root.clone(),q.workspace_id.clone(),q.remote_name.clone(),offer.fetch.local.clone(),offer.fetch.remote.clone(),digest,pack,cancel.clone()).await?;
        plan.tree_id=q.tree_id.clone();
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        ctx.ordinary_plan=Some(Arc::new(OrdinaryPublicationPlan{offer,plan:plan.clone()}));Ok(plan)
    }
    pub async fn ordinary_tracking_confirm(&self,ctx:&Context,q:crate::pb::OrdinaryTrackingConfirm,cancel:Cancel)->Result<crate::pb::OrdinaryTrackingPublication>{
        if !q.explicitly_confirmed||q.challenge.len()!=32||q.plan_id.len()!=32||q.receipt_digest.len()!=32{return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"普通跟踪发布确认已失效；不会重放");
        let p=ctx.ordinary_plan.as_ref().filter(|p|p.plan.tree_id==q.tree_id&&p.plan.workspace_id==q.workspace_id&&p.plan.remote_name==q.remote_name&&p.plan.plan_id==q.plan_id&&p.plan.receipt_digest==q.receipt_digest&&p.plan.challenge==q.challenge).ok_or_else(stale)?.clone();
        self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel).await?;
        let worker=cancel.clone();let prior=p.clone();tokio::task::spawn_blocking(move||prior.offer.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        let pack=Box::pin(self.ordinary_pack(ctx,&p.offer.fetch.remote,&cancel)).await?;
        let worker=cancel.clone();let prior=p.clone();tokio::task::spawn_blocking(move||prior.offer.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        crate::owned_remote::ordinary_tracking_confirm(self.exe.clone(),ctx.repo.root.clone(),q,pack,cancel).await
    }
    pub async fn ordinary_tracking_recheck(&self,ctx:&Context,q:crate::pb::OrdinaryTrackingRecheck,cancel:Cancel)->Result<crate::pb::OrdinaryTrackingPublication>{
        if q.plan_id.len()!=32{return Err(invalid());}
        self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel).await?;
        crate::owned_remote::ordinary_tracking_recheck(self.exe.clone(),ctx.repo.root.clone(),q,cancel).await
    }
    pub async fn controlled_import_prepare(&self,ctx:&mut Context,q:&crate::pb::ControlledImportPrepare,cancel:Cancel)->Result<crate::pb::ControlledImportPublication>{
        if !q.explicitly_review||!q.explicitly_approve_vault||q.challenge.len()!=32{return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"受控对象导入预核验已失效，请重新读取");
        let offer=ctx.import_offer.as_ref().filter(|p|p.challenge==q.challenge.as_slice()&&p.fetch.live.tree==q.tree_id&&p.fetch.live.name==q.remote_name&&p.fetch.live.target.workspace_id()==q.workspace_id).ok_or_else(stale)?.clone();
        self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel).await?;
        let digest=Sha256::digest(offer.fetch.live.config.bytes()?).into();
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        let fetched=offer.fetch.live.target.fetch(self.exe.clone(),offer.fetch.remote.clone(),cancel.clone()).await?;
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        let mut plan=crate::owned_remote::controlled_import_prepare(self.exe.clone(),ctx.repo.root.clone(),q.workspace_id.clone(),q.remote_name.clone(),offer.fetch.local.clone(),offer.fetch.remote.clone(),digest,fetched.material,cancel.clone()).await?;
        plan.tree_id=q.tree_id.clone();
        let worker=cancel.clone();let prior=offer.clone();tokio::task::spawn_blocking(move||prior.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        ctx.import_plan=Some(Arc::new(ControlledImportPlan{offer,plan:plan.clone()}));Ok(plan)
    }
    pub async fn controlled_import_confirm(&self,ctx:&Context,q:crate::pb::ControlledImportConfirm,cancel:Cancel)->Result<crate::pb::ControlledImportPublication>{
        if !q.explicitly_confirmed||q.challenge.len()!=32||q.plan_id.len()!=32||q.receipt_digest.len()!=32{return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"受控对象导入确认已失效；不会重放");
        let p=ctx.import_plan.as_ref().filter(|p|p.plan.tree_id==q.tree_id&&p.plan.workspace_id==q.workspace_id&&p.plan.remote_name==q.remote_name&&p.plan.plan_id==q.plan_id&&p.plan.receipt_digest==q.receipt_digest&&p.plan.challenge==q.challenge).ok_or_else(stale)?.clone();
        self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel).await?;
        let worker=cancel.clone();let prior=p.clone();tokio::task::spawn_blocking(move||prior.offer.fetch.live.config.recheck(&worker)).await.map_err(|_|failed())??;
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        crate::owned_remote::controlled_import_confirm(self.exe.clone(),ctx.repo.root.clone(),q,cancel).await
    }
    pub async fn controlled_import_recheck(&self,ctx:&Context,q:crate::pb::ControlledImportRecheck,cancel:Cancel)->Result<crate::pb::ControlledImportPublication>{
        if q.plan_id.len()!=32{return Err(invalid());}
        self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel).await?;
        crate::owned_remote::controlled_import_recheck(self.exe.clone(),ctx.repo.root.clone(),q,cancel).await
    }
    async fn remote_review_refs(&self,ctx:&Context,prefix:&str,cancel:&Cancel)->Result<Vec<u8>>{
        let args=["for-each-ref","--sort=refname","--count=101","--format=%(refname)%00%(objectname)%00%(symref)",prefix].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(failed());}Ok(raw)
    }
    pub async fn remote_review(&self,ctx:&Context,q:&crate::pb::RemoteReviewQuery,cancel:Cancel)->Result<crate::pb::RemoteReview>{
        use crate::pb::{RemoteReview,LocalRemoteTip,TrackingDraftQuery};
        if !review_remote_name(&q.remote_name)||!q.previously_observed_oid.is_empty()&&!is_oid(&q.previously_observed_oid,ctx.oid_len){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"仓库或本地远端记录已变化，请重新核对");
        let local_q=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let raw=Box::pin(self.direct_config_records(ctx,&local_q,&cancel)).await?;
        let mut out=RemoteReview{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),head_oid:ctx.repo.head_oid.clone(),..Default::default()};
        let remote_prefix=format!("remote.{}.",q.remote_name);
        let ref_prefix=format!("refs/remotes/{}/",q.remote_name);
        let canonical=format!("refs/heads/*:{}*",ref_prefix);
        let forced=format!("+{canonical}");
        let mut found=false;let mut conventional=false;let mut overlapping_namespace=false;
        let mut deps=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        let mut merge=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        for (key,val) in records(&raw)? {
            if is_include(key){out.include_count+=1;}
            if key.starts_with(b"url.")&&(key.ends_with(b".insteadof")||key.ends_with(b".pushinsteadof")){out.rewrite_rules_present=true;}
            if key.starts_with(format!("remote.{}/",q.remote_name).as_bytes()){overlapping_namespace=true;}
            if let Some(field)=key.strip_prefix(remote_prefix.as_bytes()){
                found=true;match field{
                    b"url"=>out.fetch_urls+=1,b"pushurl"=>out.push_urls+=1,
                    b"fetch"=>{out.fetch_rules+=1;conventional|=val==canonical.as_bytes()||val==forced.as_bytes();},
                    b"push"=>out.push_rules+=1,_=>{}
                }
            }
            if let Some(branch)=key.strip_prefix(b"branch."){
                if let Some(n)=branch.strip_suffix(b".remote"){deps.entry(n.to_vec()).or_default().push(val);}
                if let Some(n)=branch.strip_suffix(b".merge"){merge.entry(n.to_vec()).or_default().push(val);}
            }
        }
        if !found{return Err(stale());}
        out.conventional_fetch_mapping=out.fetch_rules==1&&conventional&&!overlapping_namespace;
        for (name,values) in &deps{
            if !values.contains(&q.remote_name.as_bytes()){continue;}
            out.configured_dependency_count+=1;
            if values.len()!=1{out.dependencies_incomplete=true;}
            let full=format!("refs/heads/{}",String::from_utf8_lossy(name));
            if let Ok(name)=std::str::from_utf8(name){
                if review_branch_tail(name)&&ctx.repo.branches.iter().any(|b|b.name==full){
                    out.local_branch_dependencies.push(full);continue;
                }
            }
            out.dependencies_incomplete=true;
        }
        out.dependencies_incomplete|=ctx.repo.branches_truncated||out.include_count!=0;
        // Direct metadata remains available with external configuration; do not
        // invoke Git against that source's config for the local ref view.
        if out.include_count!=0||records(&raw)?.iter().any(|(key,_)|matches!(*key,b"extensions.worktreeconfig"|b"core.worktree")){
            out.head_oid.clear();out.snapshot_changed=!q.previously_observed_oid.is_empty();return Ok(out);
        }
        let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        cfg.recheck(&cancel).await?;
        if Box::pin(self.direct_config_records(ctx,&local_q,&cancel)).await?!=raw{return Err(stale());}
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        let refs=Box::pin(self.remote_review_refs(ctx,&ref_prefix,&cancel)).await?;
        let mut tips=BTreeMap::<Vec<u8>,(String,bool)>::new();
        for row in refs.split(|b|*b==b'\n').filter(|row|!row.is_empty()){
            let fields=row.split(|b|*b==0).collect::<Vec<_>>();
            if fields.len()!=3||!fields[0].starts_with(ref_prefix.as_bytes())||fields[0].len()>4096{return Err(failed());}
            let oid=std::str::from_utf8(fields[1]).map_err(|_|failed())?;
            if !is_oid(oid,ctx.oid_len)||tips.insert(fields[0].to_vec(),(oid.into(),!fields[2].is_empty())).is_some(){return Err(failed());}
            if tips.len()>100{return Err(limited());}
        }
        out.refs_known=true;
        for (name,(oid,symbolic)) in &tips{
            out.tips.push(LocalRemoteTip{display_ref:display(&String::from_utf8_lossy(name),512),oid:oid.clone(),symbolic:*symbolic});
        }
        if let Some(branch)=ctx.head_ref_raw.strip_prefix("refs/heads/"){
            let exact=deps.get(branch.as_bytes()).is_some_and(|v|v.as_slice()==[q.remote_name.as_bytes()]);
            if exact&&out.conventional_fetch_mapping{
                if let Some(values)=merge.get(branch.as_bytes()){
                    if values.len()==1{
                        if let Some(tail)=values[0].strip_prefix(b"refs/heads/").and_then(|v|std::str::from_utf8(v).ok()).filter(|v|review_branch_tail(v)){
                            let target=format!("{ref_prefix}{tail}");
                            out.upstream_ref=target.clone();
                            if let Some((oid,false))=tips.get(target.as_bytes()){
                                out.observed_upstream_oid=oid.clone();
                                if !ctx.repo.head_oid.is_empty()&&!ctx.repo.shallow&&target.len()<=255&&!target.ends_with("/HEAD"){
                                    let rq=TrackingDraftQuery{tree_id:q.tree_id.clone(),local_oid:ctx.repo.head_oid.clone(),remote_ref:target};
                                    // Run this existing heavy graph worker as a separate Tokio task.
                                    // Await it fully with the same cancellation watch and owned pinned context;
                                    // nesting its private-object future inside this worker overflows debug stacks.
                                    let graph_git=self.clone();let graph_ctx=ctx.clone();let graph_cancel=cancel.clone();
                                    let graph=tokio::spawn(async move{Box::pin(graph_git.tracking_draft(&graph_ctx,&rq,graph_cancel)).await}).await.map_err(|_|failed())?;
                                    match graph {
                                        Ok(graph)=>{if graph.observed_remote_oid!=*oid{return Err(stale());}out.graph_known=true;out.ahead=graph.ahead;out.behind=graph.behind;out.merge_base_oid=graph.merge_base_oid;},
                                        Err(e) if e.code==ErrorCode::Unsupported as i32=>{},
                                        Err(e)=>return Err(e)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        out.snapshot_changed=!q.previously_observed_oid.is_empty()&&q.previously_observed_oid!=out.observed_upstream_oid;
        if Box::pin(self.remote_review_refs(ctx,&ref_prefix,&cancel)).await?!=refs{return Err(stale());}
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        cfg.recheck(&cancel).await?;
        if Box::pin(self.direct_config_records(ctx,&local_q,&cancel)).await?!=raw{return Err(stale());}
        Ok(out)
    }
    // No source or private on-disk config write: only native --file - reads
    // against a private cwd, with complete exact record comparison. This is
    // a direct-record candidate, not an effective config or native save.
    async fn remote_candidate_roundtrip(&self,ctx:&Context,q:&crate::pb::RemoteEndpointDraftQuery,raw:&[u8],out:&mut crate::pb::RemoteEndpointDraft,c:&Cancel)->Result<()> {
        if out.include_count!=0||out.rewrite_rules_present{return Err(unsupported());}
        let prefix=format!("remote.{}.",q.remote_name);
        let selected_key=format!("{prefix}{}",if q.operation==1{"url"}else{"pushurl"});
        let mut entries=Vec::new();
        let mut fetch=BTreeMap::<Vec<u8>,Vec<Option<&[u8]>>>::new();
        let mut push=BTreeMap::<Vec<u8>,Vec<Option<&[u8]>>>::new();
        let mut push_default=Vec::new();let mut inserted=false;let mut selected=0u32;
        let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
        for entry in body.split(|b|*b==0){
            let mut pair=entry.splitn(2,|b|*b==b'\n');let key=pair.next().ok_or_else(failed)?;let val=pair.next();
            if matches!(key,b"core.worktree"|b"extensions.worktreeconfig"){return Err(unsupported());}
            // A dotted subsection such as origin.backup must never be
            // mistaken for a field belonging to selected origin.
            let exact=key.strip_prefix(prefix.as_bytes()).is_some_and(|field|!field.contains(&b'.'));
            if exact{selected+=1;}
            if let Some(n)=key.strip_prefix(b"branch.").and_then(|v|v.strip_suffix(b".remote")){fetch.entry(n.to_vec()).or_default().push(val);}
            if let Some(n)=key.strip_prefix(b"branch.").and_then(|v|v.strip_suffix(b".pushremote")){push.entry(n.to_vec()).or_default().push(val);}
            if key==b"remote.pushdefault"{push_default.push(val);}
            if q.operation==4&&exact{continue;}
            if key==selected_key.as_bytes()&&q.operation!=4{
                if q.operation<=2&&!inserted{entries.push((key,Some(q.candidate.as_bytes())));inserted=true;}
                continue;
            }
            entries.push((key,val));
        }
        // Old read-only summary may overcount a dotted subsection. Refuse
        // rather than presenting a contradictory exact selected candidate.
        if selected==0||selected!=out.direct_remote_keys{return Err(unsupported());}
        if q.operation<=2&&!inserted{entries.push((selected_key.as_bytes(),Some(q.candidate.as_bytes())));}
        let dependencies=|map:BTreeMap<Vec<u8>,Vec<Option<&[u8]>>>,incomplete:&mut bool|->Vec<String>{
            map.into_iter().filter_map(|(name,values)|{
                if !values.contains(&Some(q.remote_name.as_bytes())){return None;}
                *incomplete|=values.len()!=1;
                match std::str::from_utf8(&name).ok().filter(|n|review_branch_tail(n)){
                    Some(n)=>{let full=format!("refs/heads/{n}");*incomplete|=!ctx.repo.branches.iter().any(|b|b.name==full);Some(full)},None=>{*incomplete=true;None}
                }
            }).collect()
        };
        out.direct_fetch_dependency_refs=dependencies(fetch,&mut out.private_candidate_dependencies_incomplete);
        out.direct_push_dependency_refs=dependencies(push,&mut out.private_candidate_dependencies_incomplete);
        out.direct_push_default_dependency=push_default.contains(&Some(q.remote_name.as_bytes()));
        out.private_candidate_dependencies_incomplete|=push_default.len()>1||out.dependencies_incomplete;
        // Canonical serialization preserves ordered direct records, including
        // implicit booleans (no separator) versus explicit empty values.
        let mut candidate=Vec::new();let mut expected=Vec::new();
        for (key,value) in entries{
            let key=std::str::from_utf8(key).map_err(|_|unsupported())?;
            let (section,rest)=key.split_once('.').ok_or_else(unsupported)?;
            let (sub,name)=match rest.rsplit_once('.') {Some((sub,name))=>(Some(sub),name),None=>(None,rest)};
            let ascii_name=|s:&str|!s.is_empty()&&s.as_bytes()[0].is_ascii_alphabetic()&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-');
            if !ascii_name(section)||!ascii_name(name){return Err(unsupported());}
            candidate.extend_from_slice(format!("[{section}").as_bytes());
            if let Some(sub)=sub{if sub.is_empty()||sub.bytes().any(|b|b<32||b==127){return Err(unsupported());}candidate.extend_from_slice(b" ");config_quote(sub.as_bytes(),&mut candidate)?;}
            candidate.extend_from_slice(format!("]\n\t{name}").as_bytes());expected.extend_from_slice(key.as_bytes());
            if let Some(v)=value{candidate.extend_from_slice(b" = ");config_quote(v,&mut candidate)?;expected.push(b'\n');expected.extend_from_slice(v);}
            candidate.push(b'\n');expected.push(0);
            if candidate.len()>crate::worktree_policy::MAX_CONFIG_BYTES{return Err(limited());}
        }
        let scratch=Self::private_git_cache(ctx,None)?;let args=["config","--file","-","--no-includes","--null","--list"].map(str::to_owned);
        let mut command=self.command(Some(scratch.path()),&args);command.env("GIT_DIR",scratch.path());
        let (code,actual)=self.run_child(command,Some(candidate),c.clone(),Duration::from_secs(15),true,None,crate::worktree_policy::MAX_CONFIG_BYTES).await?;
        if code!=Some(0)||actual!=expected{return Err(unsupported());}
        out.native_direct_candidate_verified=true;Ok(())
    }
    pub async fn remote_endpoint_draft(&self,ctx:&Context,q:&crate::pb::RemoteEndpointDraftQuery,cancel:Cancel)->Result<crate::pb::RemoteEndpointDraft>{
        use crate::pb::RemoteEndpointDraft;
        if !review_remote_name(&q.remote_name){return Err(invalid());}
        let candidate_transport=match q.operation{
            1|2=>endpoint_candidate(&q.candidate)?,
            3|4 if q.candidate.is_empty()=>String::new(),
            _=>return Err(invalid())
        };
        let local=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let (raw,seal)=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await?;
        if q.verify_private_candidate&&ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(failure(ErrorCode::StaleContext,"仓库身份已变化"));}
        let prefix=format!("remote.{}.",q.remote_name);
        let mut dependencies=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        let mut out=RemoteEndpointDraft{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),operation:q.operation,candidate_transport,..Default::default()};
        for (key,val) in records(&raw)?{
            if is_include(key){out.include_count+=1;}
            if key.starts_with(b"url.")&&(key.ends_with(b".insteadof")||key.ends_with(b".pushinsteadof")){out.rewrite_rules_present=true;}
            if let Some(field)=key.strip_prefix(prefix.as_bytes()){
                out.direct_remote_keys+=1;
                match field{b"url"=>out.direct_fetch_count+=1,b"pushurl"=>out.direct_push_count+=1,b"fetch"=>out.direct_fetch_rules+=1,b"push"=>out.direct_push_rules+=1,_=>{}}
            }
            if let Some(name)=key.strip_prefix(b"branch.").and_then(|b|b.strip_suffix(b".remote")){
                dependencies.entry(name.to_vec()).or_default().push(val);
            }
        }
        if out.direct_remote_keys==0{return Err(failure(ErrorCode::StaleContext,"指定远端已不存在于直接配置，请重新选择"));}
        for (name,values) in dependencies{
            if values.contains(&q.remote_name.as_bytes()){
                out.configured_branch_dependencies+=1;
                let exact=std::str::from_utf8(&name).ok().filter(|s|review_branch_tail(s)).is_some_and(|n|ctx.repo.branches.iter().any(|b|b.name==format!("refs/heads/{n}")));
                out.dependencies_incomplete|=values.len()!=1||!exact;
            }
        }
        out.dependencies_incomplete|=ctx.repo.branches_truncated||out.include_count!=0;
        out.planned_fetch_count=match q.operation{1=>1,4=>0,_=>out.direct_fetch_count};
        out.planned_push_count=match q.operation{2=>1,3|4=>0,_=>out.direct_push_count};
        if q.verify_private_candidate{
            Box::pin(self.remote_candidate_roundtrip(ctx,q,&raw,&mut out,&cancel)).await?;
            let(now,new_seal)=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await?;
            if now!=raw||new_seal!=seal||ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(failure(ErrorCode::StaleContext,"直接配置或仓库身份已变化；旧草稿作废"));}
        }
        Ok(out)
    }
    pub async fn config_draft(&self,ctx:&mut Context,q:&crate::pb::ConfigDraftQuery,id:u64,cancel:Cancel)->Result<crate::pb::ConfigDraftPreview>{
        use crate::pb::{ConfigDraftPreview,DirectBooleanValue};
        if q.explicitly_compare_direct_boolean&&(!matches!(q.target,1|4)||id==0)||!q.explicitly_compare_direct_boolean&&q.previous_observation_request_id!=0{return Err(invalid());}
        let previous=ctx.config_draft_observation.take();
        let previous=if q.previous_observation_request_id!=0{
            Some(previous.filter(|p|p.id==q.previous_observation_request_id&&p.tree==q.tree_id&&p.target==q.target&&p.remove==q.remove&&p.candidate==q.candidate)
                .ok_or_else(||failure(ErrorCode::StaleContext,"原配置观察或草稿范围已失效；请重新核对"))?)
        }else{None};
        let key=match q.target{
            1=>"pull.rebase".into(),2=>"user.name".into(),3=>"user.email".into(),4=>"commit.gpgsign".into(),
            5=>{
                let b=q.alias_name.as_bytes();
                if b.is_empty()||b.len()>64||!b[0].is_ascii_alphabetic()||!b.iter().all(|c|c.is_ascii_alphanumeric()||*c==b'-'){return Err(invalid());}
                format!("alias.{}",q.alias_name.to_ascii_lowercase())
            },
            _=>return Err(invalid())
        };
        if q.target!=5&&!q.alias_name.is_empty(){return Err(invalid());}
        let candidate=&q.candidate;
        if candidate.len()>1024||candidate.chars().any(char::is_control)||q.remove&&!candidate.is_empty(){return Err(invalid());}
        if !q.remove {
            if candidate.trim().is_empty(){return Err(invalid());}
            if matches!(q.target,1|4)&&!matches!(candidate.as_str(),"true"|"false"){return Err(invalid());}
            if q.target==3 {
                let Some((local,domain))=candidate.split_once('@')else{return Err(invalid());};
                if local.is_empty()||domain.is_empty()||domain.contains('@')||candidate.chars().any(char::is_whitespace){return Err(invalid());}
            }
        }
        let (raw,seal)=Box::pin(self.direct_config_records_observed(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
        let entries=records(&raw)?;
        let mut out=ConfigDraftPreview{tree_id:q.tree_id.clone(),target:q.target,remove:q.remove,planned_count:u32::from(!q.remove),..Default::default()};
        let mut aliases=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        for (k,v) in entries {
            if k==key.as_bytes(){
                out.current_count+=1;if v.is_empty(){out.current_empty_count+=1;}
                if q.explicitly_compare_direct_boolean{
                    if out.current_boolean_values.len()>=128{return Err(limited());}
                    out.current_boolean_values.push(match v {b"true"=>DirectBooleanValue::DirectBooleanTrue,b"false"=>DirectBooleanValue::DirectBooleanFalse,b""=>DirectBooleanValue::DirectBooleanEmpty,_=>DirectBooleanValue::DirectBooleanOtherHidden} as i32);
                }
            }
            if is_include(k){out.include_count+=1;}
            if q.target==5 {
                if let Some(n)=k.strip_prefix(b"alias."){aliases.entry(n.to_vec()).or_default().push(v);}
            }
        }
        if q.target==5&&!q.remove{
            // Only recognize simple unquoted command heads. This is a risk hint,
            // never an expansion parser, command invocation or execution grant.
            let mut value=candidate.as_bytes();let mut seen=std::collections::BTreeSet::new();
            seen.insert(q.alias_name.to_ascii_lowercase().into_bytes());
            out.alias_expansion_unknown=out.include_count!=0;
            for depth in 0..1024{
                if depth==1023{out.alias_expansion_unknown=true;}
                let value_trim=value.iter().position(|b|!b.is_ascii_whitespace()).map(|i|&value[i..]).unwrap_or_default();
                if value_trim.starts_with(b"!"){out.alias_shell_like=true;break;}
                let head=value_trim.split(|b|b.is_ascii_whitespace()).next().unwrap_or_default().to_ascii_lowercase();
                if head.is_empty()||!head.iter().all(|b|b.is_ascii_alphanumeric()||*b==b'-'){out.alias_expansion_unknown=true;break;}
                if !seen.insert(head.clone()){out.alias_cycle_possible=true;break;}
                if let Some(values)=aliases.get(&head){
                    if values.len()!=1{out.alias_expansion_unknown=true;break;}
                    value=values[0];
                }else{
                    if !matches!(head.as_slice(),b"log"|b"status"|b"show"|b"diff"|b"branch"){out.alias_expansion_unknown=true;}
                    break;
                }
            }
        }
        if q.explicitly_compare_direct_boolean {
            out.explicitly_compare_direct_boolean=true;out.observation_request_id=id;out.previous_observation_request_id=q.previous_observation_request_id;
            if let Some(prior)=previous{out.observation_changed=prior.seal!=seal;out.previous_boolean_values=prior.values.clone();}
            ctx.config_draft_observation=Some(Arc::new(ConfigDraftObservation{id,tree:q.tree_id.clone(),target:q.target,remove:q.remove,candidate:q.candidate.clone(),seal,values:out.current_boolean_values.clone()}));
        }
        Ok(out)
    }
    pub async fn maintenance_registration_preview(&self,ctx:&Context,q:&crate::pb::MaintenanceRegistrationQuery,cancel:Cancel)->Result<crate::pb::MaintenanceRegistrationPreview>{
        use crate::pb::{MaintenanceRegistrationPreview,MaintenanceRegistrationRow,MaintenanceRegistrationClass as C,MaintenanceRegistrationOperation as O};
        let op=O::try_from(q.operation).map_err(|_|invalid())?;
        if !q.explicitly_read_local_scope||q.selected_root!=ctx.repo.root||q.selected_root.len()>8192||q.selected_root.chars().any(char::is_control)||op==O::MaintRegUnspecified{return Err(invalid());}
        direct_context(ctx,&q.tree_id)?;
        let identity=repository_identity(&ctx.repo)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库身份变化，请重新打开"));}
        let local=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let raw=self.direct_config_records(ctx,&local,&cancel).await?;
        let mut seen=std::collections::BTreeSet::new();
        let mut out=MaintenanceRegistrationPreview{query:Some(q.clone()),..Default::default()};
        for (key,value) in records(&raw)?{
            if is_include(key){out.include_count+=1;}
            if key!=b"maintenance.repo"{continue;}
            let repeated=!seen.insert(value);
            // Only the already authorized canonical root is identified. The
            // other bytes never leave the parser, are never used as paths to
            // open/canonicalize, and may not even be valid path values.
            let class=if value.is_empty(){C::MaintRegEmpty}
                else if value==q.selected_root.as_bytes(){out.exact_current_count+=1;C::MaintRegExactSelected}
                else if std::str::from_utf8(value).ok().is_some_and(|s|!s.chars().any(char::is_control)&&Path::new(s).is_absolute()){C::MaintRegOtherAbsolute}
                else{C::MaintRegRelativeOrInvalid};
            out.rows.push(MaintenanceRegistrationRow{ordinal:out.rows.len() as u32+1,classification:class as i32,repeated_exact_value:repeated});
        }
        out.exact_planned_count=out.exact_current_count;
        out.disposition=match op{
            O::MaintRegList=>"list_only",
            _ if out.include_count!=0=>"blocked_include",
            _ if out.exact_current_count>1=>"blocked_duplicate",
            O::MaintRegRegister if out.exact_current_count==0=>{out.exact_planned_count=1;"local_add_preview"},
            O::MaintRegRegister=>"already_exact",
            O::MaintRegRemove if out.exact_current_count==1=>{out.exact_planned_count=0;"local_remove_preview"},
            O::MaintRegRemove=>"not_registered",
            O::MaintRegUnspecified=>return Err(invalid()),
        }.into();
        let again=self.direct_config_records(ctx,&local,&cancel).await?;
        if raw!=again||repository_identity(&ctx.repo)?!=identity||*cancel.borrow(){return Err(failure(ErrorCode::StaleContext,"配置记录或仓库身份变化，请重新复核"));}
        out.rechecked=true;out.execution_allowed=false;Ok(out)
    }
    pub async fn maintenance_config_overview(&self,ctx:&Context,q:&LocalConfigQuery,cancel:Cancel)->Result<crate::pb::MaintenanceConfigOverview>{
        let raw=self.direct_config_records(ctx,q,&cancel).await?;
        let mut result=crate::pb::MaintenanceConfigOverview{tree_id:q.tree_id.clone(),..Default::default()};
        let mut registrations=std::collections::BTreeSet::new();
        for (key,value) in records(&raw)?{
            match key {
                b"maintenance.repo"=>{result.registration_count+=1;if value.is_empty(){result.empty_registration_count+=1;}else if !registrations.insert(value){result.duplicate_registration_count+=1;}},
                b"maintenance.auto"=>result.auto_count+=1,
                b"maintenance.strategy"=>result.strategy_count+=1,
                key if key.starts_with(b"maintenance.")=>result.task_setting_count+=1,
                key if is_include(key)=>result.include_count+=1,
                _=>{}
            }
        }
        Ok(result)
    }
    pub async fn local_config_overview(&self,ctx:&Context,q:&LocalConfigQuery,cancel:Cancel)->Result<LocalConfigOverview>{
        let raw=self.direct_config_records(ctx,q,&cancel).await?;
        let mut result=LocalConfigOverview{tree_id:q.tree_id.clone(),..Default::default()};
        for (key,value) in records(&raw)?{
            match key{
                b"user.name"=>{result.name_count+=1;result.name_nonempty|=!value.is_empty();}
                b"user.email"=>{result.email_count+=1;result.email_nonempty|=!value.is_empty();}
                b"commit.gpgsign"|b"tag.gpgsign"=>result.signing_count+=1,
                b"user.signingkey"=>result.signing_key_count+=1,
                b"gpg.program"|b"gpg.openpgp.program"|b"gpg.x509.program"|b"gpg.ssh.program"|b"gpg.ssh.allowedsignersfile"|b"gpg.ssh.revocationfile"=>result.signer_program_count+=1,
                b"core.hookspath"=>result.hooks_path_count+=1,
                b"extensions.worktreeconfig"=>result.worktree_config_count+=1,
                b"diff.tool"=>{
                    result.direct_diff_tool_count+=1;
                    if result.direct_diff_tool_count==1&&matches!(value,b"meld"|b"kdiff3"|b"bcompare"){
                        result.direct_known_diff_tool=String::from_utf8_lossy(value).into_owned();
                    }else{result.direct_known_diff_tool.clear();}
                }
                key if key.starts_with(b"difftool.")&&(key.ends_with(b".cmd")||key.ends_with(b".path"))=>result.direct_diff_tool_override_present=true,
                key if is_include(key)=>result.include_count+=1,
                _=>{}
            }
        }
        Ok(result)
    }

    pub async fn alias_config_overview(&self,ctx:&Context,q:&LocalConfigQuery,cancel:Cancel)->Result<crate::pb::AliasConfigOverview>{
        use crate::pb::{AliasConfigOverview,AliasConfigRow};
        let raw=self.direct_config_records(ctx,q,&cancel).await?;
        let mut result=AliasConfigOverview{tree_id:q.tree_id.clone(),direct_source_observed:true,..Default::default()};
        let mut groups=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        for (key,value) in records(&raw)?{
            if is_include(key){result.include_count+=1;}
            if let Some(name)=key.strip_prefix(b"alias."){
                groups.entry(name.to_vec()).or_default().push(value);
                if groups.len()>100{return Err(limited());}
            }
        }
        for (name,values) in &groups {
            if *cancel.borrow(){return Err(canceled());}
            let visible=!name.is_empty()&&name.len()<=64&&name.iter().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'));
            let mut risk=AliasHeadRisk{unknown:result.include_count!=0,..Default::default()};
            alias_head_risk(name,&groups,&mut BTreeSet::new(),&mut BTreeSet::new(),&mut risk);
            let literal=if visible&&values.len()==1&&!risk.external&&!risk.cycle{alias_display_literal(values[0]).unwrap_or_default()}else{""};
            result.aliases.push(AliasConfigRow{
                display_name:if visible{String::from_utf8_lossy(name).into_owned()}else{"[名称已隐藏]".into()},
                definitions:values.len() as u32,empty_count:values.iter().filter(|v|v.is_empty()).count() as u32,
                shell_like_count:values.iter().filter(|v|v.first()==Some(&b'!')).count() as u32,
                external_possible:risk.external,cycle_possible:risk.cycle,expansion_unknown:risk.unknown,
                safe_literal_preview:literal.into(),
            });
        }
        Ok(result)
    }
    pub async fn remote_config_overview(&self,ctx:&Context,q:&RemoteConfigQuery,cancel:Cancel)->Result<RemoteConfigOverview>{
        let local=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let (raw,bound_oid)=if let Some(bound)=&q.first_commit{
            let stale=||failure(ErrorCode::StaleContext,"首次提交或直接配置观察已变化，请重新打开");
            direct_context(ctx,&q.tree_id)?;
            if !cfg!(target_os="linux")||ctx.repo.bare||ctx.repo.shallow||!ctx.repo.sequence.is_empty()||ctx.head_ref_raw!="refs/heads/main"||
                !is_oid(&bound.expected_head_oid,ctx.oid_len)||bound.expected_head_oid!=ctx.repo.head_oid||bound.expected_config_sha256.len()!=32||
                bound.root_inode==0||bound.git_inode==0||bound.config_inode==0{return Err(stale());}
            let expected=[(bound.root_device,bound.root_inode),(bound.git_device,bound.git_inode),(bound.git_device,bound.git_inode)];
            if ctx.opened_identity!=Some(expected)||repository_identity(&ctx.repo)?!=expected{return Err(stale());}
            let root=PathBuf::from(&ctx.repo.root);let git_dir=PathBuf::from(&ctx.repo.git_dir);let common=PathBuf::from(&ctx.repo.common_dir);
            let config_identity=(bound.config_device,bound.config_inode);let digest=bound.expected_config_sha256.clone();let oid=bound.expected_head_oid.clone();let worker=cancel.clone();
            let observed=tokio::task::spawn_blocking(move||LocalConfigObservation::capture_first_commit(&root,&git_dir,&common,expected,config_identity,&digest,&oid,&worker)).await.map_err(|_|failed())??;
            // The first commit object was read by the same no-follow
            // metadata capability. Never launch Git against source objects
            // or an alternate, or ask source Git to resolve configuration.
            let commit=observed.first_commit_bytes()?;
            let end=commit.windows(2).position(|v|v==b"\n\n").ok_or_else(stale)?;
            let mut lines=commit[..end].split(|b|*b==b'\n');
            let tree=lines.next().and_then(|line|line.strip_prefix(b"tree ")).and_then(|v|std::str::from_utf8(v).ok()).ok_or_else(stale)?;
            let identity=|line:Option<&[u8]>,prefix:&[u8]|line.and_then(|v|v.strip_prefix(prefix)).is_some_and(|v|!v.is_empty()&&v.len()<=2048&&!v.iter().any(|b|b.is_ascii_control()));
            if !is_oid(tree,ctx.oid_len)||tree.bytes().all(|b|b==b'0')||!identity(lines.next(),b"author ")||!identity(lines.next(),b"committer ")||lines.next().is_some(){return Err(stale());}
            // In an empty private format-matched Git repository, hash the
            // captured raw commit only. No source path or alternate is used.
            let scratch=Self::private_git_cache(ctx,None)?;let format=format!("--object-format={}",ctx.repo.object_format);
            self.query(scratch.path(),&["init","--bare","--template=","--initial-branch=main",&format,"."],&cancel).await?;
            let (code,hash)=self.run_input(Some(scratch.path()),&["hash-object","-t","commit","--stdin"].map(str::to_owned),Some(commit),cancel.clone()).await?;
            if code!=Some(0)||line(&hash)?!=bound.expected_head_oid{return Err(stale());}
            // The parser uses only the bound exact copy, then rechecks the
            // same config plus fixed HEAD/ref and source identities.
            let (raw,_)=Box::pin(self.parse_direct_config_observation(ctx,&local,&cancel,observed)).await?;
            if ctx.opened_identity!=Some(expected)||repository_identity(&ctx.repo)?!=expected{return Err(stale());}
            (raw,bound.expected_head_oid.clone())
        }else{(Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?,String::new())};
        let mut result=RemoteConfigOverview{tree_id:q.tree_id.clone(),bound_first_commit_oid:bound_oid,..Default::default()};
        let mut remotes=BTreeMap::<Vec<u8>,RemoteConfigRow>::new();
        for (key,value) in records(&raw)?{
            if is_include(key){result.include_count+=1;}
            if key.starts_with(b"url.")&&(key.ends_with(b".insteadof")||key.ends_with(b".pushinsteadof")){result.rewrite_rules_present=true;}
            let Some(rest)=key.strip_prefix(b"remote.")else{continue};
            let Some(last)=rest.iter().rposition(|b|*b==b'.')else{continue};
            let (name,field)=rest.split_at(last);
            if name.is_empty(){continue;}
            let row=remotes.entry(name.to_vec()).or_insert_with(||RemoteConfigRow{display_name:name_label(name),..Default::default()});
            match field{
                b".url"=>{row.fetch_url_count+=1;let kind=transport(value);if !row.fetch_transports.contains(&kind){row.fetch_transports.push(kind);}}
                b".pushurl"=>{row.push_url_count+=1;let kind=transport(value);if !row.push_transports.contains(&kind){row.push_transports.push(kind);}}
                b".fetch"=>row.fetch_refspec_count+=1,
                b".push"=>row.push_refspec_count+=1,
                _=>{}
            }
            if remotes.len()>100{return Err(limited());}
        }
        result.remotes=remotes.into_values().collect();
        Ok(result)
    }
}
// Git config value quoting, used only for stdin native round-trip evidence.
fn config_quote(value:&[u8],out:&mut Vec<u8>)->Result<()> {
    out.push(b'"');for &b in value{match b{b'"'|b'\\'=>{out.push(b'\\');out.push(b);},b'\n'=>out.extend_from_slice(b"\\n"),b'\t'=>out.extend_from_slice(b"\\t"),8=>out.extend_from_slice(b"\\b"),0..=31|127=>return Err(unsupported()),_=>out.push(b)}}out.push(b'"');Ok(())
}
pub(super) fn records(raw:&[u8])->Result<Vec<(&[u8],&[u8])>>{
    if raw.is_empty(){return Ok(vec![]);}
    let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut parsed=Vec::new();
    for item in body.split(|b|*b==0){
        let mut parts=item.splitn(2,|b|*b==b'\n');
        let key=parts.next().filter(|k|!k.is_empty()).ok_or_else(failed)?;
        let value=parts.next().unwrap_or_default();
        parsed.push((key,value));
        if parsed.len()>1024{return Err(limited());}
    }
    Ok(parsed)
}
