//! Read-only Git allowlist. Never forward arbitrary CLI arguments or raw stderr.
mod unstage;
mod environment;
mod native_help;
mod connection_security;
mod transport_security;
mod private_auth;
mod upstream_status;
mod upstream_association;
mod ordinary_local_publish;
mod ordinary_receiver_import;
mod workspace;
mod ordinary_raw;
mod ordinary_branch;
mod reflog_selection;
mod ordinary_stage_publication;
mod ordinary_unborn_stage;
mod branch_draft;
mod branch_selection;
mod branch_protection;
mod reset_draft;
mod reset_rehearsal;
mod tag_draft;
mod switch_draft;
mod draft_guard;
mod content_search;
mod large_files;
mod attr_object;
mod commit_note;
mod ref_check;
mod file_hash;
mod selected_live_hash;
mod maintenance;
mod index_inspect;
mod index_conflict;
mod object_inspect;
mod ref_diagnostics;
mod maintenance_integrity;
mod maintenance_preview;
mod revision_review;
mod maintenance_gc;
mod maintenance_expiry;
mod presentation_review;
mod identity_draft;
mod maintenance_export;
mod maintenance_task;
mod storage_pack;
mod storage_diagnostics;
mod storage_stream;
mod private_index_ops;
mod private_construction;
mod private_diff_ops;
mod migration_preflight;
mod migration_readiness;
mod migration_quilt;
mod internal_components;
mod collaboration_local;
mod advanced_log;
mod private_clone;
mod replacements;
mod bisect;
mod fixed_graph;
mod last_modified;
mod mailmap;
mod cherry_review;
mod merge_preview;
mod merge_direction;
mod merge_mainline;
mod merge_strategy;
mod local_inventory;
mod ordinary_file_preflight;
mod ordinary_untrack;
mod ordinary_file_delete;
mod ordinary_move;
mod ordinary_conflict_index;
mod ordinary_restore;
mod ordinary_unstage;
mod ordinary_clean;
mod ordinary_unstage_lines;
mod linked_stage_guard;
mod repository_structure;
mod commit_inventory;
mod merge_conflict;
mod three_way_file;
mod merge_message;
mod patch_mail;
mod reuse_observation;
mod rebase_draft;
mod recovery_live;
mod rebase_completion;
mod recovery_lab;
mod file_operations;
mod commit_ignore;
mod ignore_editor;
mod undo_preflight;
mod native_history_preview;
mod patch_identity;
mod history_stats;
mod ref_signature;
mod config_overview;
pub use workspace::WorkspaceRead;
use crate::pb::WorktreeDisposition;
use crate::history_index::{self, PrivateIndex};
use crate::{cache_lease, staged_index, selection};
use crate::process_isolation;
use crate::pb::{Branch, CommitDetail, ErrorCode, Failure, FileStat, FilePreview, FilePreviewQuery, FilePreviewLine, PreviewLineKind, PreviewLineEnding, HistoryBatch, HistoryTiming, Repository, Revision, StagedChangeKind, StagedFile, StagedList, StagedPreview, StagedPreviewQuery};
use sha2::{Digest, Sha256};
use prost::Message;
use std::{collections::HashSet, path::{Path, PathBuf}, process::Stdio, sync::Arc, time::{Duration,Instant}};
use tokio::{io::{AsyncRead, AsyncReadExt, AsyncWriteExt}, process::Command, sync::watch};

const OUTPUT_LIMIT: usize = 512 * 1024;
const PREVIEW_BLOB_LIMIT: usize = 4 * 1024 * 1024;
const PREVIEW_PRESENTATION_LIMIT: usize = 2 * 1024 * 1024;
const STDERR_LIMIT: usize = 32 * 1024;
const PAGE_MAX: u32 = 200;
pub const HISTORY_MAX: u32 = 5_000;
const BRANCH_MAX: usize = 100;
const FORMAT: &str = "--format=tformat:%H%x00%P%x00%an%x00%aI%x00%s%x00%cn%x00%cI";
type Result<T> = std::result::Result<T, Failure>;
pub type Cancel = watch::Receiver<bool>;

pub fn failure(code: ErrorCode, message: &str) -> Failure {
    Failure { code: code as i32, message: message.into(),..Default::default() }
}
fn canceled() -> Failure { failure(ErrorCode::Canceled, "查询已取消") }
fn failed() -> Failure { failure(ErrorCode::GitFailed, "Git 查询失败；请检查仓库与本地 Git 配置") }
fn limited() -> Failure { failure(ErrorCode::ResourceLimit, "结果超过安全预算；请缩小查询范围") }
fn invalid() -> Failure { failure(ErrorCode::InvalidRequest, "请求参数无效") }
fn unsupported() -> Failure { failure(ErrorCode::Unsupported, "当前仓库格式或路径暂不支持") }

#[derive(Clone)]
pub struct Git {
    exe: PathBuf,
    pub version: String,
    rebase_completion:Arc<std::sync::Mutex<Option<Arc<rebase_completion::Receipt>>>>,
    #[cfg(unix)]
    worktree_source: Option<Arc<workspace::ApprovedSource>>,
}
#[derive(Clone)]
pub struct Context {
    opened_identity:Option<[(u64,u64);3]>,
    static_export:Option<Arc<storage_diagnostics::StaticExportPlan>>,
    storage_pack_export:Option<Arc<storage_pack::PackExportPlan>>,
    storage_stream_export:Option<Arc<storage_stream::StreamExportPlan>>,
    reset_readback:Option<Arc<reset_rehearsal::readback::Plan>>,
    ordinary_preflight:Option<Arc<ordinary_file_preflight::PlanSeal>>,
    ordinary_raw_plan:Option<Arc<ordinary_raw::RawPlan>>,
    ordinary_stage_plan:Option<Arc<ordinary_raw::StagePlan>>,
    ordinary_conflict_index:Option<Arc<std::sync::Mutex<ordinary_conflict_index::Session>>>,
    ordinary_restore:Option<Arc<std::sync::Mutex<ordinary_restore::Session>>>,
    linked_stage_plan:Option<Arc<std::sync::Mutex<linked_stage_guard::GuardPlan>>>,
    ordinary_unstage_lines:Option<Arc<std::sync::Mutex<ordinary_unstage_lines::Session>>>,
    ordinary_unstage:Option<Arc<std::sync::Mutex<ordinary_unstage::Session>>>,
    unborn_stage_preview:Option<Arc<ordinary_untrack::UnbornPreviewPlan>>,
    unborn_stage_publication:Option<Arc<std::sync::Mutex<ordinary_stage_publication::StageSession>>>,
    ordinary_stage_publication:Option<Arc<std::sync::Mutex<ordinary_stage_publication::StageSession>>>,
    ordinary_file_delete:Option<Arc<std::sync::Mutex<ordinary_file_delete::Session>>>,
    ordinary_move:Option<Arc<std::sync::Mutex<ordinary_move::Session>>>,
    ordinary_clean:Option<Arc<std::sync::Mutex<ordinary_clean::Session>>>,
    ordinary_untrack:Option<Arc<std::sync::Mutex<ordinary_untrack::Session>>>,
    ordinary_branch:Option<Arc<ordinary_branch::Plan>>,
    ordinary_lightweight_tag:Option<Arc<ordinary_branch::Plan>>,
    ordinary_note:Option<Arc<ordinary_branch::NotePlan>>,
    ordinary_annotated_tag:Option<Arc<ordinary_branch::AnnotatedTagPlan>>,
    ordinary_historical_branch:Option<Arc<ordinary_branch::HistoricalPlan>>,
    ordinary_rename:Option<Arc<ordinary_branch::RenamePlan>>,
    ordinary_delete:Option<Arc<ordinary_branch::DeletePlan>>,
    ordinary_detached:Option<Arc<ordinary_branch::DetachedPlan>>,
    ordinary_ignore_create:Option<Arc<ordinary_branch::IgnoreCreatePlan>>,
    ordinary_same_tip_switch:Option<Arc<ordinary_branch::SameTipSwitchPlan>>,
    ordinary_tag_detach:Option<Arc<ordinary_branch::TagDetachPlan>>,
    pub repo: Repository, cwd: PathBuf, oid_len: usize, head_ref_raw: String,
    index: Option<Arc<PrivateIndex>>, preview: Option<Arc<PreviewCache>>,
    unstage: Option<unstage::Cursor>,
    recovery_lab: Option<Arc<recovery_lab::Lab>>,
    file_operation: Option<Arc<file_operations::FileLab>>,
    ignore_editor: Option<Arc<ignore_editor::Editor>>,
    rebase_plan: Option<Arc<crate::pb::RebasePlan>>,
    selected_auth:Option<Arc<private_auth::SelectedAuthReceipt>>,
    ordinary_receiver_import:Option<Arc<ordinary_receiver_import::ReceiverImportDraft>>,
    ordinary_local_publish:Option<Arc<ordinary_local_publish::LocalPublishDraft>>,
    ordinary_association:Option<Arc<upstream_association::AssociationReceipt>>,
    selected_live_hash:Option<Arc<selected_live_hash::LiveHashReceipt>>,
    ordinary_upstream:Option<Arc<upstream_status::UpstreamReceipt>>,
    config_draft_observation:Option<Arc<config_overview::ConfigDraftObservation>>,
    ftp_mirror_observation:Option<Arc<transport_security::FtpMirrorSeal>>,
    terminal_return_sessions:Vec<u64>,
    live_remote: Option<Arc<config_overview::LiveRemotePrepared>>,
    live_fetch: Option<Arc<config_overview::LiveFetchPrepared>>,
    live_publication_offer: Option<Arc<config_overview::LivePublicationOffer>>,
    live_publication_plan: Option<Arc<config_overview::LivePublicationPlan>>,
    ordinary_offer:Option<Arc<config_overview::LivePublicationOffer>>,
    ordinary_plan:Option<Arc<config_overview::OrdinaryPublicationPlan>>,
    import_offer:Option<Arc<config_overview::LivePublicationOffer>>,
    import_plan:Option<Arc<config_overview::ControlledImportPlan>>,
    merge_preview: Option<Arc<crate::pb::MergePreview>>,
    replacement_offer:Option<Arc<native_history_preview::ReplacementOffer>>,
    private_tree_preview:Arc<std::sync::Mutex<Option<private_index_ops::TreePreview>>>,
    private_exports: Arc<std::sync::Mutex<Vec<cache_lease::Cache>>>,
}
// Short-lived, private index observation; never stored in Context.
struct StagedCapture {
    scratch:cache_lease::Cache, list:StagedList, digest:Option<[u8;32]>, identity:[(u64,u64);3],
}
// A listing of possible tracked worktree entries for one verified index.
// No target file or object bytes are read while making this listing.
struct TrackedIndexInventory {
    snapshot_id: String,
    candidates: Vec<crate::worktree_member::TrackedCandidate>,
    excluded: u32,
    exceptions: Vec<crate::worktree_member::Exception>,
}

// Local config grammar/policy evidence only. This is neither the
// effective configuration nor a permission to read worktree bytes or write.
// No Debug/Clone/serialization of the observation, which can contain secrets.
struct CheckedLocalConfig(crate::worktree_capture::LocalConfigObservation,crate::worktree_policy::LocalPolicy);
#[derive(Clone, Copy, PartialEq, Eq)]
enum WorktreeMemberOrigin { StagedDelta, Tracked }

// Internal observation, not an effective-config certificate. No live target
// bytes, no display or IPC serialization, no write authorization.
struct CheckedWorktreeCandidate {
    key:Vec<u8>, snapshot_id:String, identity:[(u64,u64);3], index_oid:String,
    origin: WorktreeMemberOrigin,
    index_blob:selection::Blob, config:CheckedLocalConfig,
    attributes:crate::worktree_capture::AttributeAbsence,
}

// Byte comparisons only under the isolated candidate profile. In particular,
// equal bytes do not mean Git's ambient status is clean. Never use these
// internal results as a selection/write plan or publish raw bytes via IPC.
#[derive(Clone,Copy,PartialEq,Eq)]
enum RawModeEvidence { VerifiedUnix, WindowsByteOnly }
#[derive(Clone,Copy,PartialEq,Eq)]
enum RawMetadataReason { MissingOrUnresolved, Mode, Binary, OversizedLines }
struct CheckedRawPair {
    candidate:CheckedWorktreeCandidate,
    reader:crate::worktree_capture::Reader,
    live:crate::worktree_capture::Observation,
    mode:RawModeEvidence,
}
// The batch reader needs to recheck metadata-only and equal results as
// well as text. Consume this immediately, retaining no contents per key.
struct CheckedWorktreeTarget {
    candidate: CheckedWorktreeCandidate,
    reader: crate::worktree_capture::Reader,
    live: crate::worktree_capture::Observation,
    disposition: RawDisposition,
}
// Internal, opaque preview session. No source bytes, config values,
// cached display rows, private directory, or file handles survive a page.
// The dispatcher binds the selection to a single approved inventory.
const WORKTREE_PREVIEW_TTL: Duration = Duration::from_secs(60);
#[derive(Clone,Copy)]
struct WorktreePreviewRequest<'a> {
    tree_id: &'a str,
    staged_snapshot_id: &'a str,
    key: &'a [u8],
    generation: u64,
    offset: usize,
    limit: usize,
}
#[derive(PartialEq,Eq)]
struct RawPairSeal {
    identity: [(u64,u64);3],
    index_oid: String,
    origin: WorktreeMemberOrigin,
    mode: RawModeEvidence,
    live_mount: u64,
    live: crate::worktree_capture::ObservationSeal,
    config: (u64,crate::worktree_capture::ObservationSeal),
    attributes: (u64,u64,Vec<crate::worktree_capture::ObservationSeal>),
}
impl CheckedRawPair {
    fn seal(&self)->RawPairSeal {
        RawPairSeal {
            identity:self.candidate.identity,index_oid:self.candidate.index_oid.clone(),
            origin:self.candidate.origin,mode:self.mode,live_mount:self.reader.observed_mount(),live:self.live.seal(),
            config:self.candidate.config.0.seal(),attributes:self.candidate.attributes.seal(),
        }
    }
}
struct ActiveWorktreePreview {
    started: Instant,
    tree_id: String,
    staged_snapshot_id: String,
    key: Vec<u8>,
    generation: u64,
    seal: RawPairSeal,
}
struct WorktreePreviewSession { active: Option<ActiveWorktreePreview> }
// Internal Unix entry point state. Holding an observation across pages lets
// us compare against the original identity, including missing source paths.
#[cfg(unix)]
struct AttestedWorktreePreviewSession {
    active: Option<(WorktreePreviewSession, Arc<crate::worktree_capture::AmbientSourceAbsence>)>,
}
struct WorktreePreviewPage {
    disposition: WorktreeDisposition,
    offset: usize,
    next_offset: usize,
    total_rows: usize,
    rows: Vec<selection::PreviewLine>,
}

/// Owns one selected file for an internal reader. The reader supplies a
/// trusted selection generation and receives only bounded display pages.
#[cfg(unix)]
struct WorktreePreviewFlow<'a> {
    git: &'a Git,
    ctx: &'a Context,
    approved_home: &'a Path,
    generation: Option<u64>,
    active: Option<FlowSelection>,
    completed: Option<FlowSelection>,
}

#[cfg(unix)]
struct FlowSelection {
    snapshot_id: String,
    key: Vec<u8>,
    limit: usize,
    next_offset: usize,
    session: AttestedWorktreePreviewSession,
}

#[cfg(unix)]
impl<'a> WorktreePreviewFlow<'a> {
    fn new(git: &'a Git, ctx: &'a Context, approved_home: &'a Path) -> Self {
        Self { git, ctx, approved_home, generation: None, active: None, completed:None }
    }

    async fn select(
        &mut self,
        request: &WorktreePreviewRequest<'_>,
        layout: Option<&crate::worktree_capture::AttestedSystemLayout>,
        cancel: Cancel,
    ) -> Result<WorktreePreviewPage> {
        if self.generation.is_some_and(|current| request.generation <= current) {
            return Err(stale_worktree_preview());
        }
        self.generation = Some(request.generation);
        self.active = None;self.completed=None;
        let (session, page) = Box::pin(self.git.start_attested_worktree_preview(
            self.ctx, request, self.approved_home, layout, cancel,
        )).await?;
        if page.disposition==WorktreeDisposition::WorktreeText{
            let selection=FlowSelection{snapshot_id:request.staged_snapshot_id.into(),key:request.key.to_vec(),limit:request.limit,next_offset:page.next_offset,session};
            if page.next_offset<page.total_rows{self.active=Some(selection);}else{self.completed=Some(selection);}
        }
        Ok(page)
    }

    async fn next(
        &mut self,
        generation: u64,
        offset: usize,
        layout: Option<&crate::worktree_capture::AttestedSystemLayout>,
        cancel: Cancel,
    ) -> Result<WorktreePreviewPage> {
        if self.generation != Some(generation)
            || self.active.as_ref().map(|selection| selection.next_offset) != Some(offset)
        {
            return Err(stale_worktree_preview());
        }
        let mut active = self.active.take().ok_or_else(stale_worktree_preview)?;
        let request = WorktreePreviewRequest {
            tree_id: &self.ctx.repo.tree_id,
            staged_snapshot_id: &active.snapshot_id,
            key: &active.key,
            generation,
            offset,
            limit: active.limit,
        };
        let page = Box::pin(self.git.continue_attested_worktree_preview(
            self.ctx, &mut active.session, &request, layout, cancel,
        )).await?;
        active.next_offset=page.next_offset;
        if page.next_offset<page.total_rows{self.active=Some(active);}else if page.disposition==WorktreeDisposition::WorktreeText{self.completed=Some(active);}

        Ok(page)
    }

    fn cancel(&mut self, generation: u64) {
        if self.generation == Some(generation) {
            self.active = None;self.completed=None;
        }
    }
}

fn stale_worktree_preview()->Failure {
    failure(ErrorCode::StaleContext,"工作区预览会话已过期，请重新读取")
}
impl ActiveWorktreePreview {
    fn check(&self,ctx:&Context,q:&WorktreePreviewRequest<'_>,cancel:&Cancel)->Result<()> {
        if *cancel.borrow(){return Err(canceled());}
        if self.started.elapsed()>=WORKTREE_PREVIEW_TTL||self.tree_id!=ctx.repo.tree_id||
            self.tree_id!=q.tree_id||self.staged_snapshot_id!=q.staged_snapshot_id||
            self.key.as_slice()!=q.key||self.generation!=q.generation {
            return Err(stale_worktree_preview());
        }
        Ok(())
    }
}
impl WorktreePreviewRequest<'_> {
    fn validate(&self)->Result<()> {
        if self.key.is_empty()||self.key.len()>4096||self.key.contains(&0)||
            !is_oid(self.staged_snapshot_id,64)||self.offset>20_000||
            self.limit==0||self.limit>PAGE_MAX as usize{return Err(invalid());}
        Ok(())
    }
}
enum RawWorktreeComparison {
    EqualBytes(RawModeEvidence),
    MetadataOnly(RawMetadataReason),
    Text(CheckedRawPair),
}
impl RawWorktreeComparison {
    fn into_text(self) -> std::result::Result<CheckedRawPair, WorktreeDisposition> {
        match self {
            Self::Text(pair) => Ok(pair),
            Self::EqualBytes(_) => Err(WorktreeDisposition::WorktreeEqualBytes),
            Self::MetadataOnly(reason) => Err(reason.disposition()),
        }
    }
}
impl RawMetadataReason {
    fn disposition(self) -> WorktreeDisposition {
        use WorktreeDisposition::*;
        match self {
            Self::MissingOrUnresolved => WorktreeMissingOrUnresolved,
            Self::Mode => WorktreeModeUnverified,
            Self::Binary => WorktreeBinary,
            Self::OversizedLines => WorktreeLineLimit,
        }
    }
}
enum RawDisposition {
    Equal(RawModeEvidence), Metadata(RawMetadataReason), Text(RawModeEvidence),
}
fn classify_raw_pair(index:&selection::Blob,live:&crate::worktree_capture::Observation,
    policy:crate::worktree_policy::LocalPolicy)->Result<RawDisposition>{
    use crate::worktree_capture::Body;
    let (index_mode,before)=match index{
        selection::Blob::Regular{mode,bytes} if matches!(*mode,0o100644|0o100755)=>(*mode,bytes.as_slice()),
        _=>return Err(unsupported()),
    };
    let (live_mode,after)=match &live.body{
        Body::Regular{mode,bytes,..}=>(*mode,bytes.as_slice()),
        // Neither absence of the leaf nor a missing ancestor is an empty
        // blob or authority to present a deletion.
        Body::Missing=>return Ok(RawDisposition::Metadata(RawMetadataReason::MissingOrUnresolved)),
    };
    let mode=match (policy.filemode,live_mode){
        (Some(_),Some(m)) if m&0o7000==0&&(m&0o111==0||m&0o100!=0)&&
            (if m&0o100!=0{0o100755}else{0o100644})==index_mode=>RawModeEvidence::VerifiedUnix,
        // Never infer executable mode on Windows. Only a regular 100644
        // index object with explicit local filemode=false permits a byte-only
        // observation. No synthetic live mode or write intent is produced.
        (Some(false),None) if cfg!(windows)&&index_mode==0o100644=>RawModeEvidence::WindowsByteOnly,
        _=>return Ok(RawDisposition::Metadata(RawMetadataReason::Mode)),
    };
    if before==after{return Ok(RawDisposition::Equal(mode));}
    if before.contains(&0)||after.contains(&0){
        return Ok(RawDisposition::Metadata(RawMetadataReason::Binary));
    }
    if [before,after].iter().any(|b|b.split_inclusive(|c|*c==b'\n').enumerate()
        .any(|(i,line)|i>=100_000||line.len()>64*1024)){
        return Ok(RawDisposition::Metadata(RawMetadataReason::OversizedLines));
    }
    Ok(RawDisposition::Text(mode))
}
enum PreviewContent { Rows(Vec<FilePreviewLine>), Metadata(&'static str) }
// Exists only during a query. Neither the patch nor the blobs enter Context.
enum ObjectDiff {
    Text { old: selection::Blob, new: selection::Blob, patch: Vec<u8> },
    Metadata(&'static str),
}
enum DiffAttributes<'a> {
    Display(&'a str), // --cached or a specific --source commit
    Unstage,          // full conversion policy on both layers
}
// One immutable, presentation-only cache per open context. FilePreviewLine
// contains masked/truncated display content, never raw blob bytes or a patch.
// Do not derive Debug or serialize the cache as a whole.
struct PreviewCache { header:FilePreview, requested_base:String, rows:Vec<FilePreviewLine>, identity:[(u64,u64);3] }
impl PreviewCache {
    fn page(&self,q:&FilePreviewQuery,cached:bool)->Result<FilePreview>{
        if self.header.metadata_only{return Err(failure(ErrorCode::StaleContext,"元数据预览没有可分页的正文"));}
        let change=self.header.change.as_ref().ok_or_else(failed)?;
        if q.tree_id!=self.header.tree_id||q.oid!=self.header.oid||
            (q.base_oid!=self.requested_base&&q.base_oid!=self.header.base_oid)||
            q.path_key!=change.path_key||(!q.snapshot_id.is_empty()&&q.snapshot_id!=self.header.snapshot_id){
            return Err(failure(ErrorCode::StaleContext,"文件差异快照不匹配，请重新读取"));
        }
        let start=q.offset as usize;if start>self.rows.len(){return Err(invalid());}
        let end=(start+q.limit as usize).min(self.rows.len());
        let mut page=self.header.clone();page.offset=q.offset;page.next_offset=end as u32;
        page.lines=self.rows[start..end].to_vec();page.cached_page=cached;Ok(page)
    }
}
impl Context {
    pub(crate) fn cwd(&self) -> &Path { &self.cwd }
    pub fn discard_index(&mut self) { self.index = None; }
    pub fn discard_preview(&mut self){self.preview=None;}
    pub fn discard_unstage(&mut self) { self.unstage = None; }
    pub fn discard_ordinary_file_delete(&mut self){self.ordinary_file_delete=None;}
    pub fn discard_ordinary_clean(&mut self){self.ordinary_clean=None;}
    pub fn discard_ordinary_untrack(&mut self){self.ordinary_untrack=None;}
    /// A bounded observation of the actual conflict list, not an execution
    /// plan. Superseded by any unrelated query or a new preview.
    pub fn discard_merge_preview(&mut self){self.merge_preview=None;}
    pub fn has_bound_merge_direction(&self)->bool{self.merge_preview.as_ref().is_some_and(|p|p.direction.is_some())}
    pub fn remember_merge_preview(&mut self,preview:&crate::pb::MergePreview){
        self.merge_preview=if preview.tree_id==self.repo.tree_id&&preview.status==crate::pb::MergePreviewStatus::MergePreviewConflict as i32{
            Some(Arc::new(preview.clone()))
        }else{None};
    }
    /// Main loop calls only after a quiet interval. The worker holds a clone
    /// of this specific index; it cannot affect a newly opened context.
    pub fn schedule_index_idle(&self) {
        if let Some(index) = self.index.clone() {
            // Disk sync may block. Keep the IPC event loop responsive. The
            // lease mutex serializes this with begin; active uses reject IDLE.
            let _ = tokio::task::spawn_blocking(move || index.mark_idle());
        }
    }
}

pub(crate) fn history_roots(ctx: &Context, scope: &str) -> Result<Vec<String>> {
        let mut roots = Vec::new();
        match scope {
            "" => { if !ctx.repo.head_oid.is_empty() { roots.push(ctx.repo.head_oid.clone()); } },
            "*" => {
                if ctx.repo.branches_truncated { return Err(failure(ErrorCode::ResourceLimit, "分支过多：请仅查看 HEAD 或选定分支")); }
                roots.extend(ctx.repo.branches.iter().map(|b| b.oid.clone()));
                if !ctx.repo.head_oid.is_empty() { roots.push(ctx.repo.head_oid.clone()); }
            },
            oid if ctx.repo.branches.iter().any(|b| b.oid == oid) => roots.push(oid.into()),
            _ => return Err(invalid())
        }
        let mut seen = HashSet::new();
        roots.retain(|oid| seen.insert(oid.clone()));
    Ok(roots)
}

async fn collect<R: AsyncRead + Unpin>(mut r: R, cap: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    // Heap-backed chunks keep composed subprocess futures small on Tokio workers.
    let mut chunk = vec![0_u8; 8192];
    loop {
        let n = r.read(&mut chunk).await.map_err(|_| failed())?;
        if n == 0 { return Ok(bytes); }
        if bytes.len() + n > cap { return Err(limited()); }
        bytes.extend_from_slice(&chunk[..n]);
    }
}

impl Git {
    pub async fn owned_policy_probe(&self,q:crate::pb::OwnedPolicyProbe,c:Cancel)->Result<crate::pb::OwnedPolicyObservation>{crate::owned_remote::policy_probe(self.exe.clone(),q,c).await}
    pub async fn owned_upstream_prepare_recover(&self,q:crate::pb::OwnedUpstreamPrepare,generation:u64,cancel:Cancel)->Result<(crate::pb::OwnedUpstreamPlan,crate::owned_remote::Session)>{
        crate::owned_remote::Session::upstream_prepare_recover(self.exe.clone(),q,generation,cancel).await
    }
    pub async fn owned_upstream_recover(&self,q:crate::pb::OwnedUpstreamRecheck,cancel:Cancel)->Result<crate::pb::OwnedUpstreamStatus>{
        crate::owned_remote::Session::upstream_recover(self.exe.clone(),q,cancel).await
    }
    pub async fn owned_fetch_profile(&self,q:crate::pb::OwnedFetchProfile,generation:u64,cancel:Cancel)->Result<(crate::pb::OwnedRemotePlan,crate::owned_remote::Session)>{crate::owned_remote::Session::prepare_profile(self.exe.clone(),q,generation,cancel).await}
    pub async fn owned_remote_plan(&self,q:crate::pb::OwnedRemotePrepare,generation:u64,cancel:Cancel)->Result<(crate::pb::OwnedRemotePlan,crate::owned_remote::Session)>{
        crate::owned_remote::Session::prepare(self.exe.clone(),q,generation,cancel).await
    }
    pub async fn owned_protected_review(&self,q:crate::pb::OwnedProtectedReviewQuery,cancel:Cancel)->Result<crate::pb::OwnedProtectedReviewObservation>{
        crate::owned_remote::Session::protected_review_recover(self.exe.clone(),q,cancel).await
    }
    pub async fn owned_remote_result_query(&self,q:crate::pb::OwnedRemoteResultQuery,cancel:Cancel)->Result<crate::pb::OwnedRemoteResultObservation>{
        crate::owned_remote::Session::result_query_recover(self.exe.clone(),q,cancel).await
    }
    pub async fn owned_remote_recover(&self,q:crate::pb::OwnedRemoteRecheck,cancel:Cancel)->Result<crate::pb::OwnedRemoteStatus>{
        crate::owned_remote::Session::recover(self.exe.clone(),q,cancel).await
    }
    pub async fn owned_first_plan(&self,q:crate::pb::OwnedFirstPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OwnedFirstPlan,crate::owned_first::Session)>{
        crate::owned_first::Session::prepare(self.exe.clone(),q,generation,cancel).await
    }
    pub async fn probe(executable: &str, cancel: Cancel) -> Result<Self> {
        let path = Path::new(executable);
        if !path.is_absolute() || !path.is_file() {
            return Err(failure(ErrorCode::GitUnavailable, "请选择可信 Git 可执行文件的绝对路径"));
        }
        #[cfg(windows)]
        if !path.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
            return Err(failure(ErrorCode::GitUnavailable, "Windows 仅支持 Git EXE 文件"));
        }
        let exe = path.canonicalize().map_err(|_| failure(ErrorCode::GitUnavailable, "无法定位 Git"))?;
        let mut git = Self {
            exe, version: String::new(),rebase_completion:Arc::new(std::sync::Mutex::new(None)),
            // Probing a user-selected executable never attests a Git install.
            #[cfg(unix)]
            worktree_source: None,
        };
        let bytes = git.run(None, &["--version".into()], cancel).await?;
        let version = std::str::from_utf8(&bytes).map_err(|_| failed())?.trim();
        let number = version.strip_prefix("git version ").ok_or_else(failed)?;
        let mut parts = number.split('.');
        let major = parts.next().and_then(|p| p.parse::<u32>().ok()).ok_or_else(failed)?;
        let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).ok_or_else(failed)?;
        // Conservative P0 version floor; never lower Git security policy.
        if major < 2 || (major == 2 && minor < 45) {
            return Err(failure(ErrorCode::Unsupported, "P0 需要 Git 2.45 或更新版本"));
        }
        git.version = display(version, 100);
        Ok(git)
    }

    fn command(&self, cwd: Option<&Path>, args: &[String]) -> Command {
        let mut command = Command::new(&self.exe);
        if let Some(cwd) = cwd { command.current_dir(cwd); }
        // Remove ambient Git routing/credential/trace configuration. No shell or pager.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command.env("LC_ALL", "C")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_PROTOCOL_FROM_USER", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .arg("--no-pager").arg("--no-replace-objects")
            .arg("-c").arg(if cfg!(windows) { "core.attributesFile=NUL" } else { "core.attributesFile=/dev/null" })
            .args(["-c", "core.fsmonitor=false", "-c", "protocol.allow=never",
                   "-c", "maintenance.auto=false", "-c", "gc.auto=0",
                   "-c", "log.showSignature=false", "-c", "core.quotePath=true"])
            .args(args)
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    pub(crate) async fn run_status(&self, cwd: Option<&Path>, args: &[String], cancel: Cancel)
        -> Result<(Option<i32>, Vec<u8>)> {
        self.run_input(cwd, args, None, cancel).await
    }
    async fn run_input(&self, cwd: Option<&Path>, args: &[String], input: Option<Vec<u8>>, cancel: Cancel)
        -> Result<(Option<i32>, Vec<u8>)> {
        self.run_child(self.command(cwd, args), input, cancel, Duration::from_secs(15), false, None, OUTPUT_LIMIT).await
    }
    pub(crate) async fn run_index_command(&self, cwd: &Path, args: &[String], input: Option<Vec<u8>>,
        cancel: Cancel, cache_dir: Option<&Path>, timeout: Duration) -> Result<Vec<u8>> {
        let (code, out) = self.run_child(self.command(Some(cwd), args), input, cancel,
            timeout, true, cache_dir, OUTPUT_LIMIT).await?;
        if code == Some(0) { Ok(out) } else { Err(failed()) }
    }
    async fn run_child(&self, command: Command, input: Option<Vec<u8>>, cancel: Cancel,
        timeout: Duration, monitor: bool, cache_dir: Option<&Path>, stdout_cap: usize) -> Result<(Option<i32>, Vec<u8>)> {
        self.run_child_diagnostic(command,input,cancel,timeout,monitor,cache_dir,stdout_cap,false).await.map(|(code,out,_)|(code,out))
    }
    // Private integrity diagnostics classify bounded stderr without publishing raw messages.
    fn run_child_diagnostic<'a>(&'a self, command: Command, input: Option<Vec<u8>>, cancel: Cancel,
        timeout: Duration, monitor: bool, cache_dir: Option<&'a Path>, stdout_cap: usize, allow_success_stderr:bool)
        -> std::pin::Pin<Box<dyn std::future::Future<Output=Result<(Option<i32>,Vec<u8>,Vec<u8>)>> + Send + 'a>> {
        // Keep native child, bounded stdio, cancellation and timeout state
        // heap-owned, rather than nesting it in ordinary Open's worker stack.
        Box::pin(self.run_child_diagnostic_inner(command,input,cancel,timeout,monitor,cache_dir,stdout_cap,allow_success_stderr))
    }
    async fn run_child_diagnostic_inner(&self, mut command: Command, input: Option<Vec<u8>>, mut cancel: Cancel,
        timeout: Duration, monitor: bool, cache_dir: Option<&Path>, stdout_cap: usize, allow_success_stderr:bool) -> Result<(Option<i32>, Vec<u8>,Vec<u8>)> {
        if *cancel.borrow() { return Err(canceled()); }
        if stdout_cap > PREVIEW_BLOB_LIMIT { return Err(limited()); }
        if input.is_some() { command.stdin(Stdio::piped()); }
        let (mut child, mut isolation) = process_isolation::spawn(command).await.map_err(|_| {
            failure(ErrorCode::GitUnavailable, "无法启动受资源约束的 Git 进程；未降级为非隔离执行")
        })?;
        let observation=isolation.resource_observation(&child).map_err(|_|failure(ErrorCode::ResourceLimit,"无法核验隔离 Git 进程资源观察"))?;
        let stdout = child.stdout.take().ok_or_else(failed)?;
        let stderr = child.stderr.take().ok_or_else(failed)?;
        let stdin = child.stdin.take();
        let outcome = tokio::select! {
            biased;
            _ = cancel.changed() => Err(canceled()),
            result = tokio::time::timeout(timeout, async {
                let (out, err, status, _) = tokio::try_join!(
                    collect(stdout, stdout_cap),
                    collect(stderr, STDERR_LIMIT),
                    async { isolation.wait(&mut child).await.map_err(|_| failed()) },
                    async {
                        if let (Some(bytes), Some(mut pipe)) = (input, stdin) {
                            pipe.write_all(&bytes).await.map_err(|_| failed())?;
                            pipe.shutdown().await.map_err(|_| failed())?;
                        }
                        Ok::<(), Failure>(())
                    }
                )?;
                // A private graph must not silently degrade after a Git warning.
                if monitor && !allow_success_stderr && !err.is_empty() && status.success() { return Err(failed()); }
                Ok((status.code(), out,err))
            }) => result.unwrap_or_else(|_| Err(failure(ErrorCode::Timeout, "查询超时；未自动重试"))),
            result = history_index::watch_resources(observation, cache_dir, monitor) => result.map(|(code,out)|(code,out,Vec::new()))
        };
        if outcome.is_err() {
            // Signal the job/group before reaping the leader. On Unix the
            // unreaped PID prevents accidentally targeting a reused group.
            let _ = isolation.stop();
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
        outcome
    }

    async fn run(&self, cwd: Option<&Path>, args: &[String], cancel: Cancel) -> Result<Vec<u8>> {
        let (ok, out) = self.run_status(cwd, args, cancel).await?;
        if ok == Some(0) { Ok(out) } else { Err(failed()) }
    }
    pub(crate) async fn query(&self, cwd: &Path, args: &[&str], cancel: &Cancel) -> Result<Vec<u8>> {
        self.run(Some(cwd), &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), cancel.clone()).await
    }
    async fn optional(&self, cwd: &Path, args: &[&str], cancel: &Cancel) -> Result<Option<Vec<u8>>> {
        let (ok, out) = self.run_status(Some(cwd), &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), cancel.clone()).await?;
        Ok((ok == Some(0)).then_some(out))
    }

    pub async fn init_preflight(&self,q:&crate::pb::InitPreflightQuery,cancel:Cancel)->Result<crate::pb::InitPreflight>{
        crate::repository_init::validate(q)?;
        // Explicit full ref; never expand @{-1}, run hooks, or invoke init.
        self.run(None,&["check-ref-format".into(),format!("refs/heads/{}",q.branch)],cancel.clone()).await?;
        let result=crate::repository_init::inspect(q,&cancel)?;
        Ok(result)
    }

    pub async fn open_existing_init(&self,q:&crate::pb::InitExistingOpenQuery,cancel:Cancel)->Result<Context>{
        if !q.trusted{return Err(failure(ErrorCode::TrustRequired,"打开现有仓库前须单独确认信任"));}
        crate::repository_init::verify_existing_marker(&q.directory,&q.marker_snapshot_id,&cancel)?;
        let ctx=Box::pin(self.open_scoped(&q.directory,true,true,cancel.clone())).await?;
        crate::repository_init::verify_existing_marker(&q.directory,&q.marker_snapshot_id,&cancel)?;
        Ok(ctx)
    }

    pub async fn open(&self, directory: &str, trusted: bool, cancel: Cancel) -> Result<Context> {
        Box::pin(self.open_scoped(directory,trusted,false,cancel)).await
    }
    pub fn remember_terminal_return_session(ctx:&mut Context,session_id:u64,tree:&str){
        if session_id==0||tree!=ctx.repo.tree_id{return}
        ctx.terminal_return_sessions.retain(|id|*id!=session_id);
        if ctx.terminal_return_sessions.len()>=12{ctx.terminal_return_sessions.remove(0);}
        ctx.terminal_return_sessions.push(session_id);
    }
    pub async fn terminal_return_open(&self,old:Option<&Context>,q:&crate::pb::Open,cancel:Cancel)->Result<Context>{
        let stale=||failure(ErrorCode::StaleContext,"原终端仓库或工作树身份已变化；请重新选择可信仓库");
        let selected=q.terminal_return.as_ref().ok_or_else(invalid)?;
        if !q.trusted||selected.session_id==0||selected.tree_id.is_empty(){return Err(invalid())}
        let old=old.ok_or_else(stale)?;
        if selected.tree_id!=old.repo.tree_id||q.directory!=old.repo.root||!old.terminal_return_sessions.contains(&selected.session_id){return Err(stale())}
        let identity=old.opened_identity.ok_or_else(stale)?;
        if repository_identity(&old.repo).ok()!=Some(identity){return Err(stale())}
        // HEAD and index may genuinely have changed externally. Reopen only
        // the original physical repository/worktree; never reuse its cache,
        // private plans, preview cursor or write receipt.
        let fresh=Box::pin(self.open(&q.directory,true,cancel.clone())).await?;
        if fresh.repo.repo_id!=old.repo.repo_id||fresh.repo.tree_id!=old.repo.tree_id||fresh.repo.root!=old.repo.root||
            fresh.repo.git_dir!=old.repo.git_dir||fresh.repo.common_dir!=old.repo.common_dir||fresh.repo.object_format!=old.repo.object_format||
            fresh.repo.bare!=old.repo.bare||fresh.opened_identity!=Some(identity)||repository_identity(&fresh.repo).ok()!=Some(identity){return Err(stale())}
        if *cancel.borrow(){return Err(canceled())}
        Ok(fresh)
    }
    async fn open_scoped(&self,directory:&str,trusted:bool,exact_direct:bool,cancel:Cancel)->Result<Context>{
        if !trusted { return Err(failure(ErrorCode::TrustRequired, "打开前须确认仓库来源可信")); }
        if directory.len() > 8192 || !Path::new(directory).is_absolute() { return Err(invalid()); }
        let cwd = Path::new(directory).canonicalize().map_err(|_| failure(ErrorCode::NotRepository, "目录不存在或无法访问"))?;
        if !cwd.is_dir() { return Err(invalid()); }
        let dir = self.optional(&cwd, &["rev-parse", "--absolute-git-dir"], &cancel).await?
            .ok_or_else(|| failure(ErrorCode::NotRepository, "不是可访问的 Git 仓库；不会自动设置 safe.directory"))?;
        let git_dir = canonical_path(&dir)?;
        let common_dir = canonical_path(&self.query(&cwd, &["rev-parse", "--path-format=absolute", "--git-common-dir"], &cancel).await?)?;
        let bare = boolean(&self.query(&cwd, &["rev-parse", "--is-bare-repository"], &cancel).await?)?;
        let root = if bare { git_dir.clone() } else {
            canonical_path(&self.query(&cwd, &["rev-parse", "--show-toplevel"], &cancel).await?)?
        };
        if exact_direct&&(bare||root!=cwd||git_dir!=cwd.join(".git")||common_dir!=git_dir||cwd.as_os_str()!=Path::new(directory).as_os_str()){
            return Err(failure(ErrorCode::StaleContext,"所选目录不再是已观察的直接普通仓库；没有打开祖先或其他仓库"));
        }
        let object_format = line(&self.query(&cwd, &["rev-parse", "--show-object-format"], &cancel).await?)?;
        let oid_len = match object_format.as_str() { "sha1" => 40, "sha256" => 64, _ => return Err(unsupported()) };
        let shallow = boolean(&self.query(&cwd, &["rev-parse", "--is-shallow-repository"], &cancel).await?)?;
        let head_ref = match self.optional(&cwd, &["symbolic-ref", "--quiet", "HEAD"], &cancel).await? {
            Some(bytes) => line(&bytes)?, None => String::new()
        };
        let head_oid = match self.optional(&cwd, &["rev-parse", "--verify", "HEAD^{commit}"], &cancel).await? {
            Some(bytes) => {
                let oid = line(&bytes)?;
                if !is_oid(&oid, oid_len) { return Err(failed()); }
                oid
            },
            None if !head_ref.is_empty() => {
                // A symbolic HEAD with an existing branch tip is not an unborn repository.
                let (code, _) = self.run_status(Some(&cwd),
                    &["show-ref".into(), "--exists".into(), head_ref.clone()], cancel.clone()).await?;
                if code != Some(2) { return Err(failed()); }
                String::new()
            },
            None => return Err(failed())
        };
        let raw = self.query(&cwd, &["for-each-ref", "--count=101", "--format=%(objectname)%00%(refname)", "refs/heads"], &cancel).await?;
        let mut branches = Vec::new();
        for record in raw.split(|b| *b == b'\n').filter(|r| !r.is_empty()) {
            let mut split = record.splitn(2, |b| *b == 0);
            let oid = std::str::from_utf8(split.next().ok_or_else(failed)?).map_err(|_| failed())?;
            let name = split.next().ok_or_else(failed)?;
            if !is_oid(oid, oid_len) || !name.starts_with(b"refs/heads/") { return Err(failed()); }
            branches.push(Branch { name: display(&String::from_utf8_lossy(name), 256), oid: oid.into() });
        }
        let branches_truncated = branches.len() > BRANCH_MAX;
        branches.truncate(BRANCH_MAX);
        let sequence = [
            ("rebase-merge", "rebase"), ("rebase-apply", "rebase/apply"),
            ("MERGE_HEAD", "merge"), ("CHERRY_PICK_HEAD", "cherry-pick"), ("REVERT_HEAD", "revert")
        ].iter().find(|(p, _)| git_dir.join(p).exists()).map(|(_, label)| label.to_string()).unwrap_or_default();
        let repo = Repository {
            repo_id: path_string(&common_dir)?, tree_id: path_string(&git_dir)?,
            root: path_string(&root)?, git_dir: path_string(&git_dir)?, common_dir: path_string(&common_dir)?,
            object_format, bare, head_ref: display(&head_ref, 256), head_oid, branches, branches_truncated, shallow, sequence
        };
        let opened_identity=repository_identity(&repo).ok();
        Ok(Context { opened_identity,config_draft_observation:None,ftp_mirror_observation:None,terminal_return_sessions:Vec::new(),storage_stream_export:None,storage_pack_export:None,static_export:None,selected_auth:None,ordinary_receiver_import:None,ordinary_local_publish:None,ordinary_association:None,selected_live_hash:None,ordinary_upstream:None,reset_readback:None,ordinary_preflight:None,linked_stage_plan:None,ordinary_branch:None,ordinary_lightweight_tag:None,ordinary_note:None,ordinary_annotated_tag:None,ordinary_historical_branch:None,ordinary_rename:None,ordinary_delete:None,ordinary_detached:None,ordinary_ignore_create:None,ordinary_same_tip_switch:None,ordinary_tag_detach:None,ordinary_untrack:None,ordinary_clean:None,ordinary_file_delete:None,ordinary_move:None,ordinary_conflict_index:None,ordinary_restore:None,ordinary_unstage:None,ordinary_unstage_lines:None,ordinary_raw_plan:None,ordinary_stage_plan:None,ordinary_stage_publication:None,unborn_stage_preview:None,unborn_stage_publication:None,repo, cwd: root, oid_len, head_ref_raw: head_ref, index: None, preview:None, unstage:None, merge_preview:None, replacement_offer:None, rebase_plan:None, recovery_lab:None, file_operation:None, ignore_editor:None, live_remote:None,live_fetch:None,live_publication_offer:None,live_publication_plan:None,ordinary_offer:None,ordinary_plan:None,import_offer:None,import_plan:None, private_tree_preview:Arc::new(std::sync::Mutex::new(None)), private_exports:Arc::new(std::sync::Mutex::new(Vec::new())) })
    }

    pub(crate) async fn check_context(&self, ctx: &Context, tree_id: &str, cancel: &Cancel) -> Result<()> {
        if ctx.repo.tree_id != tree_id { return Err(failure(ErrorCode::StaleContext, "工作树已切换，请刷新")); }
        let actual = canonical_path(&self.query(&ctx.cwd, &["rev-parse", "--absolute-git-dir"], cancel).await?)?;
        if path_string(&actual)? != tree_id {
            return Err(failure(ErrorCode::StaleContext, "工作树位置已变化，请重新打开"));
        }
        Ok(())
    }

    pub async fn history(&self, ctx: &Context, q: &crate::pb::History, cancel: Cancel) -> Result<HistoryBatch> {
        let started=Instant::now();
        let mut timing=HistoryTiming::default();
        let mut mark=Instant::now();
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        timing.context_before_us=elapsed_us(mark);
        if q.limit == 0 || q.limit > PAGE_MAX || q.offset >= HISTORY_MAX { return Err(invalid()); }
        let index = if q.index_id == 0 { None } else {
            let index = ctx.index.as_ref().filter(|i| i.id == q.index_id && i.scope == q.scope)
                .ok_or_else(|| failure(ErrorCode::StaleContext, "历史索引已失效，请刷新"))?;
            mark=Instant::now();index.check()?;timing.index_verify_before_us=elapsed_us(mark);
            Some(index)
        };
        let roots = history_roots(ctx, &q.scope)?;
        if roots.is_empty() {
            timing.total_us=elapsed_us(started);
            return Ok(HistoryBatch { revisions: vec![], next_offset: q.offset, has_more: false, tree_id: q.tree_id.clone(), index_id: q.index_id,timing:Some(timing) });
        }
        let limit = q.limit.min(HISTORY_MAX - q.offset);
        let mut args = vec!["log".into(), "-z".into(), "--topo-order".into(),
            "--no-show-signature".into(), "--no-notes".into(), "--no-decorate".into(),
            FORMAT.into(), format!("--skip={}", q.offset), format!("--max-count={}", limit + 1)];
        args.extend(roots);
        args.push("--".into());
        let out = if let Some(index) = index {
            args.splice(0..0, ["-c".into(), "core.commitGraph=true".into()]);
            let mut command = self.command(Some(&ctx.cwd), &args);
            command.env("GIT_OBJECT_DIRECTORY", history_index::git_path(&index.objects())?);
            mark=Instant::now();let lease = index.begin_use()?;timing.lease_begin_us=elapsed_us(mark);
            mark=Instant::now();
            let (code, out) = self.run_child(command, None, cancel.clone(), Duration::from_secs(15), true, None, OUTPUT_LIMIT).await?;
            timing.git_query_us=elapsed_us(mark);
            if code != Some(0) { return Err(failed()); }
            mark=Instant::now();index.check()?;timing.index_verify_after_us=elapsed_us(mark);
            mark=Instant::now();self.check_context(ctx, &q.tree_id, &cancel).await?;timing.context_after_us=elapsed_us(mark);
            mark=Instant::now();lease.finish().map_err(|_| failed())?;timing.lease_finish_us=elapsed_us(mark);
            out
        } else {
            mark=Instant::now();let data=self.run(Some(&ctx.cwd), &args, cancel).await?;timing.git_query_us=elapsed_us(mark);data
        };
        mark=Instant::now();
        let mut revisions = parse_revisions(&out, ctx.oid_len)?;
        let has_more = revisions.len() > limit as usize;
        revisions.truncate(limit as usize);
        let next_offset = q.offset + revisions.len() as u32;
        timing.decode_us=elapsed_us(mark);timing.total_us=elapsed_us(started);
        Ok(HistoryBatch { revisions, next_offset, has_more, tree_id: q.tree_id.clone(), index_id: q.index_id,timing:Some(timing) })
    }

    /// Search the pinned scope without loading or changing the history table.
    /// Git treats the input as a literal message, never as an option, regex,
    /// revision or path. We return a flat list rather than a false topology.
    pub async fn history_search(&self, ctx: &Context, q: &crate::pb::HistorySearch,
        cancel: Cancel) -> Result<crate::pb::HistorySearchResults> {
        const MAX_MATCHES: usize = 100;
        if q.literal.is_empty() || q.literal.len() > 256 || q.literal.trim().is_empty() ||
            q.literal.chars().any(char::is_control) { return Err(invalid()); }
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        let roots = history_roots(ctx, &q.scope)?;
        let mut revisions = if roots.is_empty() { vec![] } else {
            let mut args = vec!["log".into(), "-z".into(), "--topo-order".into(),
                "--no-show-signature".into(), "--no-notes".into(), "--no-decorate".into(),
                "--fixed-strings".into(), "--regexp-ignore-case".into(),
                format!("--grep={}", q.literal), FORMAT.into(),
                format!("--max-count={}", MAX_MATCHES + 1)];
            args.extend(roots);
            args.push("--".into());
            let command = self.command(Some(&ctx.cwd), &args);
            let (code, out) = self.run_child(command, None, cancel.clone(),
                Duration::from_secs(15), true, None, OUTPUT_LIMIT).await?;
            if code != Some(0) { return Err(failed()); }
            parse_revisions(&out, ctx.oid_len)?
        };
        if revisions.len() > MAX_MATCHES + 1 { return Err(failed()); }
        let mut seen = HashSet::new();
        if revisions.iter().any(|r| !seen.insert(r.oid.clone())) { return Err(failed()); }
        let has_more = revisions.len() > MAX_MATCHES;
        revisions.truncate(MAX_MATCHES);
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        Ok(crate::pb::HistorySearchResults { tree_id: q.tree_id.clone(), scope: q.scope.clone(), revisions, has_more })
    }

    /// Enumerate bounded local refs from fixed namespaces. Remote tracking
    /// refs are local observations only; this never contacts a network remote.
    pub async fn ref_list(&self,ctx:&Context,q:&crate::pb::RefListQuery,cancel:Cancel)->Result<crate::pb::RefList>{
        use crate::pb::{RefListKind,RefEntry};
        const MAX_REFS:usize=200;
        if matches!(RefListKind::try_from(q.kind),Ok(RefListKind::RefListHeadReflog|RefListKind::RefListStash)){return self.local_reflog(ctx,q,cancel).await;}
        let prefix=match RefListKind::try_from(q.kind){
            Ok(RefListKind::RefListTags)=>"refs/tags/",
            Ok(RefListKind::RefListRemoteTracking)=>"refs/remotes/",
            _=>return Err(invalid()),
        };
        let tags=prefix=="refs/tags/";
        let identity=if tags{
            let id=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(id){return Err(failure(ErrorCode::StaleContext,"标签仓库已改变"));}
            Some(id)
        }else{None};
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let args=["for-each-ref","--sort=refname","--count=201",
            "--format=%(refname)%00%(objectname)%00%(objecttype)%00%(*objectname)%00%(*objecttype)%00%(symref)",prefix]
            .iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,output)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),
            Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let mut refs=Vec::new();let mut seen=HashSet::new();
        let valid_type=|s:&str|matches!(s,"commit"|"tag"|"tree"|"blob");
        for raw in output.split(|b|*b==b'\n').filter(|r|!r.is_empty()){
            let fields:Vec<_>=raw.split(|b|*b==0).collect();
            if fields.len()!=6||refs.len()>MAX_REFS||!fields[0].starts_with(prefix.as_bytes())||
                fields[0].len()<=prefix.len()||fields[0].len()>4096||fields[5].len()>4096||!seen.insert(fields[0].to_vec()) {return Err(failed());}
            let ascii=|i:usize|std::str::from_utf8(fields[i]).map_err(|_|failed());
            let oid=ascii(1)?;let object_type=ascii(2)?;let peeled=ascii(3)?;let peeled_type=ascii(4)?;
            if !is_oid(oid,ctx.oid_len)||!valid_type(object_type)||
                (peeled.is_empty()!=peeled_type.is_empty())||
                (!peeled.is_empty()&&(!is_oid(peeled,ctx.oid_len)||!valid_type(peeled_type)))||
                (!fields[5].is_empty()&&!fields[5].starts_with(b"refs/")) {return Err(failed());}
            let commit_oid=if object_type=="commit"{oid}else if object_type=="tag"&&peeled_type=="commit"{peeled}else{""};
            let exact_tag_ref=if tags&&fields[5].is_empty(){
                std::str::from_utf8(fields[0]).ok().filter(|name|ref_signature::safe_tag_ref(name)).unwrap_or("").to_owned()
            }else{String::new()};
            refs.push(RefEntry{display_name:display(&String::from_utf8_lossy(&fields[0][prefix.len()..]),512),oid:oid.into(),
                object_type:object_type.into(),commit_oid:commit_oid.into(),symbolic_target:display(&String::from_utf8_lossy(fields[5]),512),
                reflog_message:String::new(),reflog_actor:String::new(),stash_parents:vec![],exact_tag_ref});
        }
        let truncated=refs.len()>MAX_REFS;refs.truncate(MAX_REFS);
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if let Some(id)=identity{if preview_context_identity(ctx)?!=id{return Err(failure(ErrorCode::StaleContext,"标签仓库已改变"));}}
        Ok(crate::pb::RefList{tree_id:q.tree_id.clone(),kind:q.kind,refs,truncated,head_reflog_sha256:vec![]})
    }

    async fn local_reflog(&self,ctx:&Context,q:&crate::pb::RefListQuery,cancel:Cancel)->Result<crate::pb::RefList>{
        use crate::pb::{RefEntry,RefListKind};
        let stash=q.kind==RefListKind::RefListStash as i32;
        let reference=if stash{"refs/stash"}else{"HEAD"};
        let selector=if stash{b"refs/stash@{".as_slice()}else{b"HEAD@{".as_slice()};
        let format=if stash{"--format=tformat:%H%x00%gD%x00%gs%x00%gn%x00%P"}else{"--format=tformat:%H%x00%gD%x00%gs%x00%gn"};
        let width=if stash{5}else{4};
        const MAX:usize=200;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        // Optional strict raw-row evidence does not weaken the ordinary
        // read-only reflog support on other layouts or incomplete logs.
        let observed=if stash{None}else{reflog_selection::HeadLog::capture(ctx,&cancel).ok()};
        let (code,_)=self.run_status(Some(&ctx.cwd),&["reflog".into(),"exists".into(),reference.into()],cancel.clone()).await?;
        let mut refs=Vec::new();
        if code==Some(0){
            // A reflog is a live, local observation, not the pinned graph.
            // Never use a displayed HEAD@{...} selector as an execution argument.
            let args=["reflog","show","-z","--date=iso-strict","--no-show-signature","--no-notes","--no-decorate",
                format,"--max-count=201",reference,"--"]
                .iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            if !raw.is_empty(){
                let fields:Vec<_>=raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0).collect();
                if fields.len()%width!=0||fields.len()/width>MAX+1{return Err(failed());}
                for row in fields.chunks_exact(width){
                    let oid=std::str::from_utf8(row[0]).map_err(|_|failed())?;
                    if !is_oid(oid,ctx.oid_len)||!row[1].starts_with(selector){return Err(failed());}
                    let mut parents=Vec::new();
                    if stash{
                        let raw=std::str::from_utf8(row[4]).map_err(|_|failed())?;
                        let mut seen=HashSet::new();
                        for parent in raw.split_ascii_whitespace(){
                            if !is_oid(parent,ctx.oid_len)||oid==parent||!seen.insert(parent)||parents.len()>=32{return Err(failed());}
                            parents.push(parent.to_owned());
                        }
                        // Nonstandard/missing parent observations may still
                        // be opened as a commit, but not labelled as stash layers.
                        if !matches!(parents.len(),2|3){parents.clear();}
                    }
                    refs.push(RefEntry{display_name:display(&String::from_utf8_lossy(row[1]),128),oid:oid.into(),
                        object_type:"commit".into(),commit_oid:oid.into(),symbolic_target:String::new(),
                        reflog_message:display(&String::from_utf8_lossy(row[2]),512),reflog_actor:display(&String::from_utf8_lossy(row[3]),128),stash_parents:parents,exact_tag_ref:String::new()});
                }
            }
        } else if code!=Some(1){return Err(failed());}
        let truncated=refs.len()>MAX;refs.truncate(MAX);
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let head_reflog_sha256=observed.as_ref().filter(|r|!truncated&&r.matches(&refs)&&r.recheck(ctx,&cancel).is_ok()).map(|r|r.digest().to_vec()).unwrap_or_default();
        Ok(crate::pb::RefList{tree_id:q.tree_id.clone(),kind:q.kind,refs,truncated,head_reflog_sha256})
    }

    pub async fn branch_comparison(&self,ctx:&Context,q:&crate::pb::BranchComparisonQuery,cancel:Cancel)
        ->Result<crate::pb::BranchComparison>{
        let known=|oid:&str| is_oid(oid,ctx.oid_len)&&(ctx.repo.head_oid==oid||ctx.repo.branches.iter().any(|b|b.oid==oid));
        let historical=if q.head_reflog_row==0 {
            if !known(&q.left_oid)||!known(&q.right_oid){return Err(invalid());}
            None
        } else {
            if q.head_reflog_row>200||!is_oid(&q.left_oid,ctx.oid_len)||!is_oid(&q.right_oid,ctx.oid_len){return Err(invalid());}
            let selected=if q.left_oid==ctx.repo.head_oid{&q.right_oid}
                else if q.right_oid==ctx.repo.head_oid{&q.left_oid}else{return Err(invalid());};
            Some(selected)
        };
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        fixed_graph::graph_layout(ctx)?;let cfg=self.draft_config(ctx,&cancel).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let log_query=crate::pb::RefListQuery{tree_id:q.tree_id.clone(),kind:crate::pb::RefListKind::RefListHeadReflog as i32};
        let selected_row=|log:&crate::pb::RefList|->Result<crate::pb::RefEntry>{
            let selected=historical.ok_or_else(invalid)?;
            log.refs.get((q.head_reflog_row-1) as usize)
                .filter(|row|row.oid==*selected&&row.commit_oid==*selected&&row.object_type=="commit")
                .cloned().ok_or_else(||failure(ErrorCode::StaleContext,"所选 HEAD 日志记录已变化，请重新选择"))
        };
        // Native fixed HEAD reflog query only, never a user-supplied selector.
        // Match exact row and OID before evaluating the graph and again after.
        let original_row=if historical.is_some(){
            Some(selected_row(&self.local_reflog(ctx,&log_query,cancel.clone()).await?)?)
        }else{None};
        let verify_shallow=|value:Vec<u8>|->Result<()>{
            if boolean(&value)?!=ctx.repo.shallow{return Err(failure(ErrorCode::StaleContext,"仓库浅克隆边界已变化，请刷新"));}Ok(())
        };
        verify_shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        let range=format!("{}...{}",q.left_oid,q.right_oid);
        let args=["rev-list","--left-right","--count",&range,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let count=line(&raw)?;let values=count.split_whitespace().map(str::parse::<u64>).collect::<std::result::Result<Vec<_>,_>>().map_err(|_|failed())?;
        if values.len()!=2{return Err(failed());}
        let args=["merge-base","--all",&q.left_oid,&q.right_oid].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        let mut bases:Vec<String>=Vec::new();let mut seen=HashSet::new();
        if code==Some(0){
            for oid in std::str::from_utf8(&raw).map_err(|_|failed())?.lines(){
                if !is_oid(oid,ctx.oid_len)||!seen.insert(oid)||bases.len()>=32{return Err(limited());}bases.push(oid.into());
            }
            if bases.is_empty(){return Err(failed());}
        }else if code!=Some(1)||!raw.is_empty(){return Err(failed());}
        let mut membership=vec![];let mut membership_truncated=false;
        if !ctx.repo.shallow{
            fixed_graph::graph_layout(ctx)?;
            let scratch=self.private_object_view(ctx,&cancel).await?;let dir=scratch.path();let mut seen=HashSet::new();
            // Unique membership is determined by reachability, not commit dates.
            let args=["rev-list","--left-right","--topo-order","--max-count=101",&range,"--"].map(str::to_owned);
            let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(8),true,None,8192).await?;
            if code!=Some(0){return Err(failed());}
            for v in std::str::from_utf8(&raw).map_err(|_|failed())?.lines(){
                let (left,oid)=match v.as_bytes().first(){Some(b'<')=>(true,&v[1..]),Some(b'>')=>(false,&v[1..]),_=>return Err(failed())};
                if !is_oid(oid,ctx.oid_len)||!seen.insert(oid.to_owned()){return Err(failed());}
                if membership.len()==100{membership_truncated=true;break;}
                membership.push(crate::pb::BranchMembership{oid:oid.into(),left,right:!left});
            }
            if !bases.is_empty(){
                let mut args=vec!["rev-list".to_owned(),"--topo-order".into(),"--max-count=101".into()];args.extend(bases.iter().cloned());args.push("--".into());
                let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(8),true,None,8192).await?;
                if code!=Some(0){return Err(failed());}
                for (i,oid) in std::str::from_utf8(&raw).map_err(|_|failed())?.lines().enumerate(){
                    if !is_oid(oid,ctx.oid_len)||!seen.insert(oid.to_owned()){return Err(failed());}
                    if i==100{membership_truncated=true;break;}
                    membership.push(crate::pb::BranchMembership{oid:oid.into(),left:true,right:true});
                }
            }
            cfg.recheck(&cancel).await?;fixed_graph::graph_layout(ctx)?;
        }
        verify_shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        cfg.recheck(&cancel).await?;fixed_graph::graph_layout(ctx)?;
        if let Some(original)=original_row {
            let current=selected_row(&self.local_reflog(ctx,&log_query,cancel.clone()).await?)?;
            if original!=current{return Err(failure(ErrorCode::StaleContext,"所选 HEAD 日志记录已变化，请重新选择"));}
            cfg.recheck(&cancel).await?;fixed_graph::graph_layout(ctx)?;
        }
        Ok(crate::pb::BranchComparison{tree_id:q.tree_id.clone(),left_oid:q.left_oid.clone(),right_oid:q.right_oid.clone(),
            left_only:values[0],right_only:values[1],merge_bases:bases,shallow:ctx.repo.shallow,membership,membership_truncated,head_reflog_row:q.head_reflog_row})
    }

    pub async fn prepare_history_index(&self, ctx: &mut Context, q: &crate::pb::PrepareHistoryIndex,
        id: u64, cancel: Cancel) -> Result<crate::pb::HistoryIndex> {
        let index = history_index::prepare(self, ctx, q, id, cancel).await?;
        let response = index.response(ctx);
        ctx.index = Some(Arc::new(index));
        Ok(response)
    }

    async fn verify_staged_head(&self, ctx:&Context, cancel:&Cancel)->Result<()> {
        let stale=|| failure(ErrorCode::StaleContext,"HEAD 或工作树已变化，请刷新仓库");
        let (code,raw_ref)=self.run_status(Some(&ctx.cwd), &["symbolic-ref".into(),"--quiet".into(),"HEAD".into()],cancel.clone()).await?;
        let head_ref=match code {
            Some(0)=>line(&raw_ref)?,
            Some(1)=>String::new(),
            _=>return Err(stale()),
        };
        if head_ref!=ctx.head_ref_raw { return Err(stale()); }
        let (code,out)=self.run_status(Some(&ctx.cwd), &["rev-parse".into(),"--verify".into(),"--quiet".into(),"HEAD^{commit}".into()],cancel.clone()).await?;
        if code==Some(0) {
            let head=line(&out)?;
            if !is_oid(&head,ctx.oid_len)||head!=ctx.repo.head_oid { return Err(stale()); }
        } else if code==Some(1) && ctx.repo.head_oid.is_empty() && !head_ref.is_empty() {
            let (exists,_)=self.run_status(Some(&ctx.cwd), &["show-ref".into(),"--exists".into(),head_ref],cancel.clone()).await?;
            if exists!=Some(2) { return Err(stale()); }
        } else { return Err(stale()); }
        Ok(())
    }

    /// Source objects only as a read alternate; no source index, refs,
    /// configuration or worktree is interpreted by a diff subprocess.
    /// The leases use the same private ACL and conservative BUSY cleanup
    /// policy as the history cache; never seal/auto-reclaim scratch content.
    async fn private_object_view(&self,ctx:&Context,cancel:&Cancel)->Result<cache_lease::Cache> {
        self.private_object_view_with_cache(ctx, None, cancel).await
    }

    async fn private_object_view_with_cache(
        &self, ctx: &Context, prepared: Option<cache_lease::Cache>, cancel: &Cancel,
    ) -> Result<cache_lease::Cache> {
        let raw_objects=self.query(&ctx.cwd,&["rev-parse","--path-format=absolute","--git-path","objects"],cancel).await?;
        let objects_line=line(&raw_objects)?;
        if objects_line.is_empty()||objects_line.len()>8192||
            objects_line.chars().any(|c| matches!(c,'\r'|'\n'|'\0'))||!Path::new(&objects_line).is_absolute() {
            return Err(unsupported());
        }
        let common=Path::new(&ctx.repo.common_dir);
        let expected=common.join("objects");
        if !std::fs::symlink_metadata(&expected).map_err(|_|unsupported())?.file_type().is_dir() {
            return Err(unsupported());
        }
        let objects=Path::new(&objects_line).canonicalize().map_err(|_|failed())?;
        if objects!=expected.canonicalize().map_err(|_|failed())? {return Err(unsupported());}
        let scratch = match prepared {
            // A worktree preflight uses a fresh application cache only as a
            // parser cwd. Initialize that same cache here for this page.
            Some(cache) => {
                Self::require_private_git_location(ctx, cache.path(), Some(&objects))?;
                cache
            }
            None => Self::private_git_cache(ctx, Some(&objects))?,
        };
        let private=scratch.path();
        let init_arg=format!("--object-format={}",ctx.repo.object_format);
        self.query(private,&["init","--bare","--template=","--initial-branch=main",&init_arg,"."],cancel).await?;
        // Private objects are the primary namespace; the source object
        // directory is an alternate used only for reading immutable objects.
        use std::io::Write;
        let mut alternate=std::fs::OpenOptions::new().create_new(true).write(true)
            .open(private.join("objects/info/alternates")).map_err(|_|failed())?;
        writeln!(alternate,"{objects_line}").map_err(|_|failed())?;
        drop(alternate);
        Ok(scratch)
    }

    /// Obtain a private application directory outside the source worktree
    /// and its metadata. Requires no Git query against the repository.
    fn private_git_cache(ctx: &Context, objects: Option<&Path>) -> Result<cache_lease::Cache> {
        let temp = std::env::temp_dir().canonicalize().map_err(|_| failed())?;
        Self::require_private_git_location(ctx, &temp, objects)?;
        cache_lease::Cache::new(&temp).map_err(|_| failed())
    }

    fn require_private_git_location(ctx: &Context, path: &Path, objects: Option<&Path>) -> Result<()> {
        if [ctx.cwd.as_path(), Path::new(&ctx.repo.git_dir), Path::new(&ctx.repo.common_dir)]
            .into_iter().chain(objects).any(|root| path.starts_with(root)) {
            return Err(unsupported());
        }
        Ok(())
    }

    pub async fn backup_inspect(&self,ctx:&Context,q:crate::pb::BackupInspectQuery,cancel:Cancel)->Result<crate::pb::BackupInspection>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
        let tree=q.tree_id.clone();let c=cancel.clone();
        let report=tokio::task::spawn_blocking(move||crate::backup_inspector::verify(&q,&c)).await.map_err(|_|failed())??;
        self.check_context(ctx,&tree,&cancel).await?;
        if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
        Ok(report)
    }
    pub async fn backup_restore_precheck(&self,ctx:&Context,q:crate::pb::BackupRestorePrecheckQuery,cancel:Cancel)->Result<crate::pb::BackupRestorePrecheck>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
        let tree=q.tree_id.clone();let c=cancel.clone();
        let roots=[PathBuf::from(&ctx.repo.root),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir)];
        let report=tokio::task::spawn_blocking(move||crate::backup_inspector::precheck(&q,&roots,&c)).await.map_err(|_|failed())??;
        self.check_context(ctx,&tree,&cancel).await?;
        if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
        Ok(report)
    }
    pub fn ordinary_first_context(&self,ctx:&Context,tree_id:&str)->Result<(Repository,[(u64,u64);3])>{
        if tree_id!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"{return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        Ok((ctx.repo.clone(),identity))
    }
    pub async fn ordinary_stash_keep_plan(&self,ctx:&Context,q:crate::pb::OrdinaryStashKeepPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryBornPlan,crate::owned_first::OrdinaryBornSession)>{
        if q.tree_id!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"||ctx.repo.head_oid.is_empty()||q.expected_old_oid!=ctx.repo.head_oid{return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryBornSession::prepare_stash(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn ordinary_amend_plan(&self,ctx:&Context,q:crate::pb::OrdinaryAmendPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryBornPlan,crate::owned_first::OrdinaryBornSession)>{
        if q.tree_id!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"||ctx.repo.head_oid.is_empty()||q.expected_old_oid!=ctx.repo.head_oid{return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryBornSession::prepare_amend(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn ordinary_born_four_plan(&self,ctx:&Context,q:crate::pb::OrdinaryBornFourPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryBornPlan,crate::owned_first::OrdinaryBornSession)>{
        let p=q.plan.as_ref().ok_or_else(invalid)?;
        if q.tree_id!=ctx.repo.tree_id||p.tree_id!=q.tree_id||ctx.head_ref_raw!="refs/heads/main"||ctx.repo.head_oid.is_empty()||p.expected_old_oid!=ctx.repo.head_oid{return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryBornSession::prepare_four(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn ordinary_born_plan(&self,ctx:&Context,q:crate::pb::OrdinaryBornPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryBornPlan,crate::owned_first::OrdinaryBornSession)>{
        if q.tree_id!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"||ctx.repo.head_oid.is_empty()||q.expected_old_oid!=ctx.repo.head_oid{return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryBornSession::prepare(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn ordinary_first_hook_plan(&self,ctx:&Context,q:crate::pb::OrdinaryFirstHookPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryFirstHookPlan,crate::owned_first::OrdinaryFirstSession)>{
        if q.scope.as_ref().is_none_or(|s|s.tree_id!=ctx.repo.tree_id)||ctx.head_ref_raw!="refs/heads/main"||!ctx.repo.head_oid.is_empty(){return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryFirstSession::prepare_hook(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn ordinary_first_four_plan(&self,ctx:&Context,q:crate::pb::OrdinaryFirstFourPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryFirstPlan,crate::owned_first::OrdinaryFirstSession)>{
        if q.tree_id!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"||!ctx.repo.head_oid.is_empty(){return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryFirstSession::prepare_four(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn ordinary_first_multi_plan(&self,ctx:&Context,q:crate::pb::OrdinaryFirstMultiPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryFirstPlan,crate::owned_first::OrdinaryFirstSession)>{
        if q.tree_id!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"||!ctx.repo.head_oid.is_empty(){return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryFirstSession::prepare_multi(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn ordinary_first_plan(&self,ctx:&Context,q:crate::pb::OrdinaryFirstPlanRequest,generation:u64,cancel:Cancel)->Result<(crate::pb::OrdinaryFirstPlan,crate::owned_first::OrdinaryFirstSession)>{
        if q.tree_id!=ctx.repo.tree_id||ctx.head_ref_raw!="refs/heads/main"||!ctx.repo.head_oid.is_empty(){return Err(unsupported());}
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库已变化，请重新打开"));}
        crate::owned_first::OrdinaryFirstSession::prepare(self.exe.clone(),ctx.repo.clone(),identity,q,generation,cancel).await
    }
    pub async fn enrollment_preflight(&self,ctx:&Context,q:crate::pb::EnrollmentPreflightQuery,cancel:Cancel)->Result<crate::pb::EnrollmentPreflight>{
        if q.tree_id!=ctx.repo.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换，请刷新"));}
        let identity=repository_identity(&ctx.repo)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
        let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let c=cancel.clone();
        let report=tokio::task::spawn_blocking(move||crate::enrollment_preflight::preflight(q,repo,identity,head,&c)).await.map_err(|_|failed())??;
        if repository_identity(&ctx.repo)?!=identity||*cancel.borrow(){return Err(failure(ErrorCode::StaleContext,"工作树已变化，请重新检查"));}
        Ok(report)
    }
    pub async fn write_occupancy(&self,ctx:&Context,q:&crate::pb::WriteOccupancyQuery,cancel:Cancel)->Result<crate::pb::WriteOccupancy>{
        use crate::pb::WriteOccupancyState as S;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if ctx.repo.bare{return Err(unsupported());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
        let read=|| {
            match std::fs::symlink_metadata(Path::new(&ctx.repo.git_dir).join("index.lock")){
                Ok(m)=>(S::Present,m.file_type().is_file()),
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(S::Absent,false),
                Err(_)=>(S::Unverified,false),
            }
        };
        let first=read();
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if preview_context_identity(ctx)?!=identity||*cancel.borrow(){return Err(failure(ErrorCode::StaleContext,"工作树已变化，请重新检查"));}
        let second=read();
        let (state,regular)=if first==second {second}else{(S::Unverified,false)};
        Ok(crate::pb::WriteOccupancy{tree_id:q.tree_id.clone(),state:state as i32,regular_lock_file:regular})
    }

    /// Refuse a preexisting index lock; never create or remove one.
    fn staged_lock_free(ctx:&Context)->Result<()> {
        match std::fs::symlink_metadata(Path::new(&ctx.repo.git_dir).join("index.lock")) {
            Ok(_)=>Err(failure(ErrorCode::Busy,"索引被占用；释放后请重新读取，不会自动删除锁")),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
            Err(_)=>Err(failed()),
        }
    }
    async fn verify_staged_capture(&self,ctx:&Context,cap:&StagedCapture,cancel:&Cancel)->Result<()> {
        Self::staged_lock_free(ctx)?;
        let source_path=PathBuf::from(ctx.repo.git_dir.as_str());
        let observe_cancel=cancel.clone();
        let repeated=tokio::task::spawn_blocking(move ||
            staged_index::capture(&source_path,None,&observe_cancel))
            .await.map_err(|_|failed())??;
        self.verify_staged_head(ctx,cancel).await?;
        self.check_context(ctx,&cap.list.tree_id,cancel).await?;
        Self::staged_lock_free(ctx)?;
        if cap.digest!=repeated||preview_context_identity(ctx)?!=cap.identity{
            return Err(failure(ErrorCode::StaleContext,"暂存区或工作树已变化，请重新读取"));
        }
        if *cancel.borrow(){return Err(canceled());}
        Ok(())
    }
    /// Read a bounded index copy and interpret it exclusively in our private
    /// Git directory. Preserve the digest and directory identities for a
    /// second observation after the caller finishes reading.
    async fn capture_staged(&self,ctx:&Context,tree_id:&str,cancel:Cancel)->Result<StagedCapture> {
        self.capture_staged_with_cache(ctx, tree_id, None, cancel).await
    }

    async fn capture_staged_with_cache(
        &self, ctx: &Context, tree_id: &str, prepared: Option<cache_lease::Cache>, cancel: Cancel,
    ) -> Result<StagedCapture> {
        self.check_context(ctx,tree_id,&cancel).await?;
        if ctx.repo.bare { return Err(unsupported()); }
        let identity=preview_context_identity(ctx)?;
        Self::staged_lock_free(ctx)?;
        self.verify_staged_head(ctx,&cancel).await?;
        // Git can freshen sharedindex.* even with optional locks disabled.
        // Never interpret the source index in its original Git directory.
        let scratch = self.private_object_view_with_cache(ctx, prepared, &cancel).await?;
        let private=scratch.path();
        let source=Path::new(&ctx.repo.git_dir);
        let source_path=source.to_path_buf();
        let private_index=private.join("index");
        let observe_cancel=cancel.clone();
        let captured=tokio::task::spawn_blocking(move ||
            staged_index::capture(&source_path,Some(&private_index),&observe_cancel))
            .await.map_err(|_|failed())??;
        let mut args=vec!["diff","--cached","--raw","-z","--no-abbrev","--no-renames",
            "--no-ext-diff","--no-textconv","--no-color","--ita-invisible-in-index","--ignore-submodules=dirty"];
        if !ctx.repo.head_oid.is_empty() { args.push(&ctx.repo.head_oid); }
        args.push("--");
        // Split indexes require sharedindex.* from their own Git directory;
        // none is copied. Such a query must fail closed, not fall back to the
        // source directory or reconstruct partial data.
        let (code,raw)=self.run_status(Some(private),&args.iter().map(|x|x.to_string()).collect::<Vec<_>>(),cancel.clone()).await?;
        if code!=Some(0) {
            return Err(failure(ErrorCode::Unsupported,"私有索引快照无法读取；拆分索引等格式暂不支持，未回退到源库"));
        }
        let files=parse_staged(&raw,ctx.oid_len)?;
        let mut digest=Sha256::new();
        for bytes in [ctx.repo.tree_id.as_bytes(),ctx.head_ref_raw.as_bytes(),ctx.repo.head_oid.as_bytes(),raw.as_slice()] {
            digest.update((bytes.len() as u64).to_be_bytes()); digest.update(bytes);
        }
        if let Some(index_digest)=captured {digest.update([1]);digest.update(index_digest);}
        else {digest.update([0]);}
        let snapshot_id=format!("{:x}",digest.finalize());
        let list=StagedList {tree_id:tree_id.into(),head_oid:ctx.repo.head_oid.clone(),snapshot_id,files};
        let cap=StagedCapture{scratch,list,digest:captured,identity};
        self.verify_staged_capture(ctx,&cap,&cancel).await?;
        Ok(cap)
    }

    /// Internal-only local config policy. The caller must supply an observed
    /// fixed source config and an application-owned private cache outside
    /// the source roots; no source Git lookup or arbitrary config path here.
    /// The observation remains short-lived and must be rechecked alongside
    /// repo/index/attribute evidence before any future raw comparison.
    async fn check_observed_local_config(&self, scratch:&cache_lease::Cache,
        observed:crate::worktree_capture::LocalConfigObservation, cancel:Cancel)
        ->Result<CheckedLocalConfig>{
        use crate::worktree_policy::{self,PolicyError,MAX_CONFIG_BYTES};
        let verify_cancel=cancel.clone();
        let observed=tokio::task::spawn_blocking(move ||{
            observed.recheck(&verify_cancel)?;
            Ok::<_,Failure>(observed)
        }).await.map_err(|_|failed())??;
        let bytes=observed.bytes()?;
        if bytes.len()>MAX_CONFIG_BYTES{return Err(limited());}
        // Git 2.56.1 accepts embedded NULs in source values and can silently
        // truncate them in --null output. Reject ambiguity before parsing.
        if bytes.is_empty()||bytes.contains(&0){return Err(unsupported());}
        let args=["config","--file","-","--no-includes","--null","--list"]
            .iter().map(|s|s.to_string()).collect::<Vec<_>>();
        // --file - receives only in-memory bytes, no source path or source
        // config discovery. Explicit --no-includes; no credentials on argv,
        // scratch disk, logs or IPC. Independently cap the expanded output:
        // repeated long subsection names can amplify even small source files.
        let mut command = self.command(Some(scratch.path()), &args);
        // Keep even incidental repository discovery inside the private
        // directory. This invocation does not need an initialized index.
        command.env("GIT_DIR", scratch.path());
        let (code,records)=self.run_child(command,
            Some(bytes.to_vec()),cancel.clone(),Duration::from_secs(15),true,None,MAX_CONFIG_BYTES).await?;
        if code!=Some(0){return Err(unsupported());}
        let policy=worktree_policy::check_config(&records).map_err(|e|match e{
            PolicyError::Limit=>limited(),
            _=>unsupported(),
        })?;
        let verify_cancel=cancel.clone();
        let observed=tokio::task::spawn_blocking(move ||{
            observed.recheck(&verify_cancel)?;
            Ok::<_,Failure>(observed)
        }).await.map_err(|_|failed())??;
        if *cancel.borrow(){return Err(canceled());}
        Ok(CheckedLocalConfig(observed,policy))
    }

    async fn observe_worktree_local_config(
        &self, ctx: &Context, scratch: &cache_lease::Cache, cancel: Cancel,
    ) -> Result<CheckedLocalConfig> {
        use crate::worktree_capture::LocalConfigObservation;
        let git_dir = PathBuf::from(ctx.repo.git_dir.as_str());
        let common = PathBuf::from(ctx.repo.common_dir.as_str());
        let worker_cancel = cancel.clone();
        let observed = tokio::task::spawn_blocking(move ||
            LocalConfigObservation::capture(&git_dir, &common, &worker_cancel)
        ).await.map_err(|_| failed())??;
        self.check_observed_local_config(scratch, observed, cancel).await
    }

    /// Exact, bounded membership query over a private index. The caller
    /// establishes the identity of the copy and rechecks it before reuse.
    async fn lookup_private_regular_member(
        &self, ctx: &Context, cap: &StagedCapture, key: &[u8], cancel: Cancel,
    ) -> Result<crate::worktree_member::Member> {
        use crate::worktree_member::{self, MemberError};

        if cap.digest.is_none() || key.is_empty() || key.len() > 4096 || key.contains(&0) ||
            key.contains(&b'\\') || key.contains(&b':') ||
            key.split(|b| *b == b'/').any(|part| part.is_empty() || part == b"." || part == b".." ||
                part.eq_ignore_ascii_case(b".git")) {
            return Err(unsupported());
        }
        let path = std::str::from_utf8(key).map_err(|_| unsupported())?;
        let args = ["--literal-pathspecs", "ls-files", "--stage", "--debug", "--sparse", "-z", "--", path]
            .map(str::to_owned);
        let (code, raw) = self.run_child(
            self.command(Some(cap.scratch.path()), &args), None, cancel,
            Duration::from_secs(15), true, None, worktree_member::MAX_OUTPUT,
        ).await?;
        if code != Some(0) {
            return Err(unsupported());
        }
        worktree_member::exact_member(key, ctx.oid_len, &raw).map_err(|error| match error {
            MemberError::Limit => limited(),
            _ => unsupported(),
        })
    }

    /// Retain the independent staged row check for a staged delta.
    async fn observe_staged_member(&self, ctx: &Context, cap: &StagedCapture, key: &[u8],
        cancel: Cancel) -> Result<selection::Blob> {
        let row = cap.list.files.iter().find(|row| row.path_key.as_slice() == key)
            .ok_or_else(unsupported)?;
        if cap.digest.is_none() || !matches!(row.new_mode, 0o100644 | 0o100755) ||
            ![StagedChangeKind::StagedAdded as i32, StagedChangeKind::StagedModified as i32]
                .contains(&row.kind) {
            return Err(unsupported());
        }
        self.verify_staged_capture(ctx, cap, &cancel).await?;
        let member = self.lookup_private_regular_member(ctx, cap, key, cancel.clone()).await?;
        if member.mode != row.new_mode || member.oid.as_slice() != row.new_oid.as_bytes() {
            return Err(unsupported());
        }
        let blob = self.preview_blob(cap.scratch.path(), member.mode, &row.new_oid, &cancel).await?;
        self.verify_staged_capture(ctx, cap, &cancel).await?;
        Ok(blob)
    }

    async fn verify_private_index_copy(cap:&StagedCapture,cancel:&Cancel)->Result<()>{
        if cap.digest.is_none() { return Err(unsupported()); }
        Self::verify_private_index_state(cap, cancel).await
    }

    async fn verify_private_index_state(cap:&StagedCapture,cancel:&Cancel)->Result<()>{
        let path=cap.scratch.path().to_path_buf();
        let observe_cancel=cancel.clone();
        let actual=tokio::task::spawn_blocking(move ||{
            let lock_free=||match std::fs::symlink_metadata(path.join("index.lock")){
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
                Ok(_)=>Err(failure(ErrorCode::Busy,"私有索引被占用")),
                Err(_)=>Err(failed()),
            };
            lock_free()?;
            let digest=staged_index::capture(&path,None,&observe_cancel)?;
            lock_free()?;Ok::<_,Failure>(digest)
        }).await.map_err(|_|failed())??;
        if actual!=cap.digest{
            return Err(failure(ErrorCode::StaleContext,"私有索引副本发生变化，请重新读取"));
        }
        if *cancel.borrow(){return Err(canceled());}
        Ok(())
    }

    async fn observe_tracked_inventory(
        &self,
        ctx: &Context,
        cap: &StagedCapture,
        cancel: Cancel,
    ) -> Result<TrackedIndexInventory> {
        use crate::backup_manifest::Platform;
        use crate::worktree_member::{self, MemberError};

        self.verify_staged_capture(ctx, cap, &cancel).await?;
        Self::verify_private_index_copy(cap, &cancel).await?;
        let args = ["ls-files", "--stage", "--debug", "--sparse", "-z"]
            .map(str::to_owned);
        let (code, output) = self.run_child(
            self.command(Some(cap.scratch.path()), &args), None, cancel.clone(),
            Duration::from_secs(15), true, None, worktree_member::MAX_INVENTORY_OUTPUT,
        ).await?;
        if code != Some(0) {
            return Err(unsupported());
        }
        let platform = if cfg!(windows) { Platform::Windows } else { Platform::Unix };
        let inventory = worktree_member::tracked_candidates(&output, ctx.oid_len, platform)
            .map_err(|error| match error {
                MemberError::Limit => limited(),
                _ => unsupported(),
            })?;
        Self::verify_private_index_copy(cap, &cancel).await?;
        self.verify_staged_capture(ctx, cap, &cancel).await?;
        Ok(TrackedIndexInventory {
            snapshot_id: cap.list.snapshot_id.clone(), candidates: inventory.candidates,
            excluded: inventory.excluded, exceptions: inventory.exceptions,
        })
    }

    #[cfg(test)]
    async fn observe_worktree_candidate_attributes(&self, ctx: &Context, cap: &StagedCapture,
        key: &[u8], cancel: Cancel) -> Result<CheckedWorktreeCandidate> {
        let config = Box::pin(self.observe_worktree_local_config(ctx, &cap.scratch, cancel.clone())).await?;
        Box::pin(self.observe_worktree_candidate_with_config(ctx, cap, key, config, cancel)).await
    }

    /// Initial private attribute proof. Verify each matching private index
    /// source as an ordinary stage-0 blob under a shared budget, then query
    /// the seven exact attributes using the private copy. The POSIX preview
    /// entry point separately checks system/global sources.
    async fn observe_worktree_candidate_with_config(
        &self, ctx: &Context, cap: &StagedCapture, key: &[u8], config: CheckedLocalConfig,
        cancel: Cancel,
    ) -> Result<CheckedWorktreeCandidate> {
        use crate::{worktree_capture::AttributeAbsence,
            worktree_member::{self,MemberError},worktree_policy::{self,PolicyError,MAX_ATTR_BYTES,ATTRS}};
        if ctx.repo.bare || *cancel.borrow() {
            return Err(if *cancel.borrow() { canceled() } else { unsupported() });
        }
        let root = PathBuf::from(ctx.repo.root.as_str());
        let git_dir = PathBuf::from(ctx.repo.git_dir.as_str());
        let common = PathBuf::from(ctx.repo.common_dir.as_str());
        let worker_cancel = cancel.clone();
        let config = tokio::task::spawn_blocking(move || {
            config.0.recheck(&worker_cancel)?;
            Ok::<_, Failure>(config)
        }).await.map_err(|_| failed())??;
        Self::verify_private_index_copy(cap,&cancel).await?;
        // If the path has a staged delta, require agreement with its row.
        // Otherwise use an exact lookup over the same verified private copy.
        // A listing entry alone never authorizes a live file read, and the
        // selected path need not pay the cost of a full inventory scan.
        let staged = cap.list.files.iter().find(|row| row.path_key.as_slice() == key);
        let (index_blob, index_oid, origin) = if let Some(row) = staged {
            let blob = Box::pin(self.observe_staged_member(ctx, cap, key, cancel.clone())).await?;
            (blob, row.new_oid.clone(), WorktreeMemberOrigin::StagedDelta)
        } else {
            self.verify_staged_capture(ctx, cap, &cancel).await?;
            let member = Box::pin(self.lookup_private_regular_member(ctx, cap, key, cancel.clone())).await?;
            let oid = String::from_utf8(member.oid).map_err(|_| unsupported())?;
            let blob = self.preview_blob(cap.scratch.path(), member.mode, &oid, &cancel).await?;
            Self::verify_private_index_copy(cap, &cancel).await?;
            self.verify_staged_capture(ctx, cap, &cancel).await?;
            (blob, oid, WorktreeMemberOrigin::Tracked)
        };
        let observe_key=key.to_vec();let observe_cancel=cancel.clone();
        let attributes=tokio::task::spawn_blocking(move ||
            AttributeAbsence::capture(&root,&git_dir,&common,&observe_key,&observe_cancel))
            .await.map_err(|_|failed())??;
        let private=cap.scratch.path();
        Self::check_info_attributes(private)?;
        let mut remaining=MAX_ATTR_BYTES;
        for attribute_path in attributes.keys(){
            let path=std::str::from_utf8(attribute_path).map_err(|_|unsupported())?;
            let args=["--literal-pathspecs","ls-files","--stage","--debug","--sparse","-z","--",path]
                .iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let (code,raw)=self.run_child(self.command(Some(private),&args),None,cancel.clone(),
                Duration::from_secs(15),true,None,worktree_member::MAX_OUTPUT).await?;
            if code!=Some(0){return Err(unsupported());}
            if raw.is_empty(){continue;}
            let member=worktree_member::exact_member(attribute_path,ctx.oid_len,&raw).map_err(|e|match e{
                MemberError::Limit=>limited(),_=>unsupported(),
            })?;
            let oid=std::str::from_utf8(&member.oid).map_err(|_|unsupported())?;
            // A bounded, hash-verified blob read verifies the input source
            // before Git's attribute evaluator. Do not materialize it to
            // disk. NULs are ambiguous and rejected, not silently ignored.
            match self.preview_blob_bounded(private,member.mode,oid,remaining,&cancel).await?{
                selection::Blob::Regular{bytes,..}=>{
                    if bytes.contains(&0){return Err(unsupported());}
                    remaining=remaining.checked_sub(bytes.len()).ok_or_else(limited)?;
                },
                selection::Blob::Missing=>return Err(unsupported()),
            }
        }
        // The isolated Git directory can have its own filesystem default.
        // Keep matching in the case-sensitive profile approved above.
        let mut args=["-c","core.ignorecase=false","check-attr","--cached","-z","--stdin"].iter()
            .map(|s|s.to_string()).collect::<Vec<_>>();
        // Names are the fixed ASCII allowlist shared with the exact parser.
        args.extend(ATTRS.iter().map(|name|String::from_utf8_lossy(name).into_owned()));
        let mut input=key.to_vec();input.push(0);
        let (code,records)=self.run_child(self.command(Some(private),&args),Some(input),cancel.clone(),
            Duration::from_secs(15),true,None,MAX_ATTR_BYTES).await?;
        if code!=Some(0){return Err(unsupported());}
        worktree_policy::check_attributes(key,&records).map_err(|e|match e{
            PolicyError::Limit=>limited(),_=>unsupported(),
        })?;
        Self::check_info_attributes(private)?;
        Self::verify_private_index_copy(cap,&cancel).await?;
        self.verify_staged_capture(ctx,cap,&cancel).await?;
        let check_cancel=cancel.clone();
        let (config,attributes)=tokio::task::spawn_blocking(move ||{
            config.0.recheck(&check_cancel)?;attributes.recheck(&check_cancel)?;
            Ok::<_,Failure>((config,attributes))
        }).await.map_err(|_|failed())??;
        if *cancel.borrow(){return Err(canceled());}
        Ok(CheckedWorktreeCandidate{key:key.to_vec(),snapshot_id:cap.list.snapshot_id.clone(),
            identity:cap.identity,index_oid,origin,index_blob,config,attributes})
    }

    /// Development-only raw byte comparison for a verified index member. No Git command interprets live bytes, no scratch file or
    /// object is created from them, no diffs/plans are exposed to production.
    async fn observe_worktree_raw_comparison(&self,ctx:&Context,cap:&StagedCapture,
        candidate:CheckedWorktreeCandidate,cancel:Cancel)->Result<RawWorktreeComparison>{
        let CheckedWorktreeTarget { candidate, reader, live, disposition } =
            Box::pin(self.observe_worktree_target(ctx, cap, candidate, cancel)).await?;
        match disposition {
            RawDisposition::Equal(mode)=>Ok(RawWorktreeComparison::EqualBytes(mode)),
            RawDisposition::Metadata(reason)=>Ok(RawWorktreeComparison::MetadataOnly(reason)),
            RawDisposition::Text(mode)=>Ok(RawWorktreeComparison::Text(CheckedRawPair{candidate,reader,live,mode})),
        }
    }

    async fn observe_worktree_target(&self,ctx:&Context,cap:&StagedCapture,
        candidate:CheckedWorktreeCandidate,cancel:Cancel)->Result<CheckedWorktreeTarget>{
        use crate::worktree_capture::Reader;
        let reject=||failure(ErrorCode::StaleContext,"工作区比较观察已过期，请重新读取");
        if candidate.snapshot_id!=cap.list.snapshot_id||candidate.identity!=cap.identity{
            return Err(reject());
        }
        let mode=match &candidate.index_blob{
            selection::Blob::Regular{mode,..}=>*mode,_=>return Err(unsupported()),
        };
        let row = cap.list.files.iter().find(|row| row.path_key == candidate.key);
        match candidate.origin {
            WorktreeMemberOrigin::StagedDelta => {
                let row = row.ok_or_else(reject)?;
                if row.new_oid != candidate.index_oid || row.new_mode != mode {
                    return Err(reject());
                }
            }
            WorktreeMemberOrigin::Tracked if row.is_some() => return Err(reject()),
            WorktreeMemberOrigin::Tracked => {}
        }
        // The original observation is consumed once; it cannot silently be
        // reused with a different index capture or path.
        let check_cancel=cancel.clone();
        let candidate=tokio::task::spawn_blocking(move ||{
            candidate.config.0.recheck(&check_cancel)?;candidate.attributes.recheck(&check_cancel)?;
            Ok::<_,Failure>(candidate)
        }).await.map_err(|_|failed())??;
        Self::verify_private_index_copy(cap,&cancel).await?;
        self.verify_staged_capture(ctx,cap,&cancel).await?;
        if candidate.origin == WorktreeMemberOrigin::Tracked {
            let member = Box::pin(self.lookup_private_regular_member(
                ctx, cap, &candidate.key, cancel.clone(),
            )).await?;
            if member.mode != mode || member.oid.as_slice() != candidate.index_oid.as_bytes() {
                return Err(reject());
            }
            Self::verify_private_index_copy(cap, &cancel).await?;
            self.verify_staged_capture(ctx, cap, &cancel).await?;
        }
        let root=PathBuf::from(ctx.repo.root.as_str());
        let git_dir=PathBuf::from(ctx.repo.git_dir.as_str());
        let common_dir=PathBuf::from(ctx.repo.common_dir.as_str());
        let observe_cancel=cancel.clone();
        let (candidate,reader,live)=tokio::task::spawn_blocking(move ||{
            candidate.config.0.recheck(&observe_cancel)?;candidate.attributes.recheck(&observe_cancel)?;
            let reader=Reader::open(&root,&git_dir,&common_dir)?;
            reader.require_bound_identity(candidate.identity)?;
            let live=reader.capture(&candidate.key,&observe_cancel)?;
            candidate.config.0.recheck(&observe_cancel)?;candidate.attributes.recheck(&observe_cancel)?;
            Ok::<_,Failure>((candidate,reader,live))
        }).await.map_err(|_|failed())??;
        Self::verify_private_index_copy(cap,&cancel).await?;
        self.verify_staged_capture(ctx,cap,&cancel).await?;
        let check_cancel=cancel.clone();
        let (candidate,reader,live)=tokio::task::spawn_blocking(move ||{
            reader.require_bound_identity(candidate.identity)?;
            reader.recheck(&candidate.key,&live,&check_cancel)?;
            candidate.config.0.recheck(&check_cancel)?;candidate.attributes.recheck(&check_cancel)?;
            Ok::<_,Failure>((candidate,reader,live))
        }).await.map_err(|_|failed())??;
        if *cancel.borrow(){return Err(canceled());}
        let disposition = classify_raw_pair(&candidate.index_blob, &live, candidate.config.1)?;
        Ok(CheckedWorktreeTarget { candidate, reader, live, disposition })
    }

    /// Build display-only rows from a short-lived checked worktree pair.
    async fn preview_worktree_pair(
        &self,
        ctx: &Context,
        cap: &StagedCapture,
        pair: CheckedRawPair,
        cancel: Cancel,
    ) -> Result<selection::RawPreview> {
        use crate::worktree_capture::Body;
        if pair.candidate.snapshot_id != cap.list.snapshot_id || pair.candidate.identity != cap.identity {
            return Err(failure(ErrorCode::StaleContext, "工作区比较观察已过期，请重新读取"));
        }

        let compute_cancel = cancel.clone();
        let (preview, pair) = tokio::task::spawn_blocking(move || {
            let selection::Blob::Regular { bytes: before, .. } = &pair.candidate.index_blob else {
                return Err(unsupported());
            };
            let Body::Regular { bytes: after, .. } = &pair.live.body else {
                return Err(unsupported());
            };
            let preview = selection::RawPreview::from_bytes(before, after, || *compute_cancel.borrow())
                .map_err(|error| match error {
                    selection::Error::Canceled => canceled(),
                    selection::Error::Limit => limited(),
                    _ => unsupported(),
                })?;
            pair.candidate.config.0.recheck(&compute_cancel)?;
            Ok::<_, Failure>((preview, pair))
        }).await.map_err(|_| failed())??;

        Self::verify_private_index_copy(cap, &cancel).await?;
        self.verify_staged_capture(ctx, cap, &cancel).await?;
        let recheck_cancel = cancel.clone();
        tokio::task::spawn_blocking(move || {
            pair.reader.require_bound_identity(pair.candidate.identity)?;
            pair.reader.recheck(&pair.candidate.key, &pair.live, &recheck_cancel)?;
            pair.candidate.attributes.recheck(&recheck_cancel)?;
            pair.candidate.config.0.recheck(&recheck_cancel)
        }).await.map_err(|_| failed())??;
        if *cancel.borrow() {
            return Err(canceled());
        }
        Ok(preview)
    }

    /// Fresh capture for every internal worktree page. A staged snapshot
    /// match is mandatory before reading candidate attributes or live bytes.
    async fn worktree_page_pair(&self,ctx:&Context,q:&WorktreePreviewRequest<'_>,cancel:Cancel)
        ->Result<(StagedCapture,RawWorktreeComparison)>{
        q.validate()?;
        if *cancel.borrow(){return Err(canceled());}
        if q.tree_id != ctx.repo.tree_id {
            return Err(stale_worktree_preview());
        }
        // Source metadata commands can parse local include directives even
        // when they have no reason to inspect the index or worktree. Validate
        // the fixed config in a private directory before such a command.
        let config_scratch = Self::private_git_cache(ctx, None)?;
        let config = Box::pin(self.observe_worktree_local_config(ctx, &config_scratch, cancel.clone())).await?;
        let cap = Box::pin(self.capture_staged_with_cache(
            ctx, q.tree_id, Some(config_scratch), cancel.clone(),
        )).await?;
        if cap.list.snapshot_id!=q.staged_snapshot_id{return Err(stale_worktree_preview());}
        let candidate = Box::pin(self.observe_worktree_candidate_with_config(
            ctx, &cap, q.key, config, cancel.clone(),
        )).await?;
        let pair=Box::pin(self.observe_worktree_raw_comparison(ctx,&cap,candidate,cancel)).await?;
        Ok((cap,pair))
    }

    fn worktree_display_page(preview:selection::RawPreview,q:&WorktreePreviewRequest<'_>)
        ->Result<WorktreePreviewPage>{
        let total_rows=preview.len();
        if q.offset>total_rows{return Err(invalid());}
        let rows=preview.page(q.offset,q.limit).map_err(|_|limited())?.to_vec();
        Ok(WorktreePreviewPage{disposition:WorktreeDisposition::WorktreeText,
            offset:q.offset,next_offset:q.offset+rows.len(),total_rows,rows})
    }

    async fn start_isolated_worktree_preview(&self,ctx:&Context,q:&WorktreePreviewRequest<'_>,cancel:Cancel)
        ->Result<(WorktreePreviewSession,WorktreePreviewPage)>{
        if q.offset!=0{return Err(invalid());}
        let started=Instant::now();
        let (cap,comparison)=Box::pin(self.worktree_page_pair(ctx,q,cancel.clone())).await?;
        let pair = match comparison.into_text() {
            Ok(pair) => pair,
            Err(disposition) => {
                // The raw comparison already rechecked the live file,
                // attributes and config. Reconfirm the index before sending
                // this one-shot classification, never an empty diff cursor.
                Self::verify_private_index_copy(&cap,&cancel).await?;
                self.verify_staged_capture(ctx,&cap,&cancel).await?;
                if started.elapsed() >= WORKTREE_PREVIEW_TTL { return Err(stale_worktree_preview()); }
                return Ok((WorktreePreviewSession { active: None }, WorktreePreviewPage {
                    disposition, offset: 0, next_offset: 0, total_rows: 0, rows: Vec::new(),
                }));
            }
        };
        let active=ActiveWorktreePreview{started,tree_id:q.tree_id.into(),
            staged_snapshot_id:q.staged_snapshot_id.into(),key:q.key.to_vec(),
            generation:q.generation,seal:pair.seal()};
        // A sealed pair is not itself a permission: run the existing full
        // display computation and final source/private rechecks before use.
        let preview=Box::pin(self.preview_worktree_pair(ctx,&cap,pair,cancel.clone())).await?;
        let page=Self::worktree_display_page(preview,q)?;
        active.check(ctx,q,&cancel)?;
        Ok((WorktreePreviewSession{active:Some(active)},page))
    }

    async fn continue_isolated_worktree_preview(&self,ctx:&Context,session:&mut WorktreePreviewSession,
        q:&WorktreePreviewRequest<'_>,cancel:Cancel)->Result<WorktreePreviewPage>{
        // Consume the active seal BEFORE any await. Errors, task drops,
        // cancellation, malformed requests or stale observations permanently
        // retire the session; restoration requires a wholly successful page.
        let active=session.active.take().ok_or_else(stale_worktree_preview)?;
        q.validate()?;
        active.check(ctx,q,&cancel)?;
        let (cap,comparison)=Box::pin(self.worktree_page_pair(ctx,q,cancel.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{stale_worktree_preview()}else{e})?;
        let RawWorktreeComparison::Text(pair) = comparison else { return Err(stale_worktree_preview()); };
        if pair.seal()!=active.seal{return Err(stale_worktree_preview());}
        active.check(ctx,q,&cancel)?;
        let preview=Box::pin(self.preview_worktree_pair(ctx,&cap,pair,cancel.clone())).await?;
        let page=Self::worktree_display_page(preview,q)?;
        active.check(ctx,q,&cancel)?;
        // Absolute monotonic TTL; never renewed by paging. No raw bytes or
        // output rows cached in the session. All prior diff limits apply.
        session.active=Some(active);
        Ok(page)
    }

    #[cfg(unix)]
    async fn recheck_preview_ambient(
        &self,
        sources: Arc<crate::worktree_capture::AmbientSourceAbsence>,
        layout: &crate::worktree_capture::AttestedSystemLayout,
        cancel: Cancel,
    ) -> Result<()> {
        let executable = self.exe.clone();
        let layout = layout.clone();
        tokio::task::spawn_blocking(move || {
            sources.recheck(&executable, Some(&layout), std::env::vars_os, &cancel)
        }).await.map_err(|_| failed())?
    }

    #[cfg(unix)]
    async fn capture_preview_ambient(&self, home: &Path,
        layout: &crate::worktree_capture::AttestedSystemLayout, cancel: Cancel)
        -> Result<Arc<crate::worktree_capture::AmbientSourceAbsence>> {
        let executable = self.exe.clone();
        let home = home.to_path_buf();
        let layout = layout.clone();
        tokio::task::spawn_blocking(move || {
            crate::worktree_capture::AmbientSourceAbsence::capture(
                &home, &executable, Some(&layout), std::env::vars_os, &cancel,
            ).map(Arc::new)
        }).await.map_err(|_| failed())?
    }

    /// Internal entry point intended for a trusted installation provider.
    /// The caller must supply an approved HOME and a currently registered
    /// layout. Both are application inputs and stay outside the protocol.
    #[cfg(unix)]
    async fn start_attested_worktree_preview(
        &self,
        ctx: &Context,
        q: &WorktreePreviewRequest<'_>,
        approved_home: &Path,
        layout: Option<&crate::worktree_capture::AttestedSystemLayout>,
        cancel: Cancel,
    ) -> Result<(AttestedWorktreePreviewSession, WorktreePreviewPage)> {
        q.validate()?;
        if q.offset != 0 {
            return Err(invalid());
        }
        if *cancel.borrow() {
            return Err(canceled());
        }
        let started = Instant::now();
        let layout = layout.ok_or_else(unsupported)?;
        let sources = self.capture_preview_ambient(approved_home, layout, cancel.clone()).await?;
        if started.elapsed() >= WORKTREE_PREVIEW_TTL {
            return Err(stale_worktree_preview());
        }
        let (mut preview, page) =
            Box::pin(self.start_isolated_worktree_preview(ctx, q, cancel.clone())).await?;
        if page.disposition != WorktreeDisposition::WorktreeText {
            self.recheck_preview_ambient(sources, layout, cancel.clone()).await?;
            if *cancel.borrow() { return Err(canceled()); }
            if started.elapsed() >= WORKTREE_PREVIEW_TTL { return Err(stale_worktree_preview()); }
            return Ok((AttestedWorktreePreviewSession { active: None }, page));
        }
        let active = preview.active.as_mut().ok_or_else(stale_worktree_preview)?;
        active.started = started;
        active.check(ctx, q, &cancel)?;
        self.recheck_preview_ambient(sources.clone(), layout, cancel.clone()).await?;
        active.check(ctx, q, &cancel)?;
        Ok((AttestedWorktreePreviewSession { active: Some((preview, sources)) }, page))
    }

    #[cfg(unix)]
    async fn continue_attested_worktree_preview(
        &self,
        ctx: &Context,
        session: &mut AttestedWorktreePreviewSession,
        q: &WorktreePreviewRequest<'_>,
        layout: Option<&crate::worktree_capture::AttestedSystemLayout>,
        cancel: Cancel,
    ) -> Result<WorktreePreviewPage> {
        // Retire all evidence across an error or dropped task, including
        // failures that occur after computing a page.
        let (mut preview, sources) = session.active.take().ok_or_else(stale_worktree_preview)?;
        q.validate()?;
        preview.active.as_ref().ok_or_else(stale_worktree_preview)?.check(ctx, q, &cancel)?;
        let layout = layout.ok_or_else(stale_worktree_preview)?;
        self.recheck_preview_ambient(sources.clone(), layout, cancel.clone()).await?;
        let page =
            Box::pin(self.continue_isolated_worktree_preview(ctx, &mut preview, q, cancel.clone())).await?;
        self.recheck_preview_ambient(sources.clone(), layout, cancel.clone()).await?;
        preview.active.as_ref().ok_or_else(stale_worktree_preview)?.check(ctx, q, &cancel)?;
        session.active = Some((preview, sources));
        Ok(page)
    }

    /// HEAD vs index, not a write authorization.
    pub async fn staged(&self,ctx:&Context,q:&crate::pb::StagedQuery,cancel:Cancel)->Result<StagedList> {
        Ok(self.capture_staged(ctx,&q.tree_id,cancel).await?.list)
    }

    pub async fn commit_review(&self, ctx:&Context, q:&crate::pb::CommitReviewQuery,
        cancel:Cancel)->Result<crate::pb::CommitReview> {
        Box::pin(self.review_commit_draft(ctx,q,None,cancel)).await
    }

    pub async fn amend_draft(&self,ctx:&Context,q:&crate::pb::AmendDraftQuery,cancel:Cancel)->Result<crate::pb::CommitReview>{
        if ctx.repo.head_oid.is_empty(){return Err(failure(ErrorCode::Unsupported,"没有可修订的 HEAD 提交"));}
        if !is_oid(&q.head_oid,ctx.oid_len){return Err(invalid());}
        if q.head_oid!=ctx.repo.head_oid{return Err(failure(ErrorCode::StaleContext,"修订目标已变化，请刷新"));}
        let review=crate::pb::CommitReviewQuery{tree_id:q.tree_id.clone(),staged_snapshot_id:q.staged_snapshot_id.clone(),message:q.message.clone()};
        Box::pin(self.review_commit_draft(ctx,&review,Some(q.head_oid.as_str()),cancel)).await
    }

    async fn review_commit_draft(&self,ctx:&Context,q:&crate::pb::CommitReviewQuery,amend_head:Option<&str>,cancel:Cancel)
        ->Result<crate::pb::CommitReview>{
        crate::commit_review::validate_message(&q.message)?;
        if !is_oid(&q.staged_snapshot_id,64) { return Err(invalid()); }
        let cap=self.capture_staged(ctx,&q.tree_id,cancel.clone()).await?;
        if cap.list.snapshot_id!=q.staged_snapshot_id {
            return Err(failure(ErrorCode::StaleContext,"暂存区已变化，请刷新并重新复核草稿"));
        }
        if let Some(head)=amend_head {
            if cap.list.head_oid!=head{return Err(failure(ErrorCode::StaleContext,"修订目标已变化，请刷新"));}
        }
        let sequence=||->Result<bool>{
            let mut present=false;
            for name in ["rebase-merge","rebase-apply","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer"]{
                match std::fs::symlink_metadata(Path::new(&ctx.repo.git_dir).join(name)) {
                    Ok(_)=>present=true,
                    Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
                    Err(_)=>return Err(unsupported()),
                }
            }
            Ok(present)
        };
        let observed=sequence()?;
        let config=self.read_local_commit_config(ctx,&cancel).await?;
        let mut result=crate::commit_review::review(&cap.list,&q.message,observed)?;
        crate::commit_review::local_config(&mut result,&config)?;
        self.review_commit_content(&cap,&mut result,&cancel).await?;
        self.verify_staged_capture(ctx,&cap,&cancel).await?;
        if sequence()?!=observed || self.read_local_commit_config(ctx,&cancel).await?!=config {
            return Err(failure(ErrorCode::StaleContext,"Git 操作序列或本地提交配置已变化，请刷新并重新复核"));
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if amend_head.is_some(){
            // Separate digest domain; bind both reviewed content and risk
            // observations, never serialize raw identity/configuration values.
            let mut digest=Sha256::new();
            digest.update(b"gitdock:amend-review-only:v1\0");
            digest.update(result.encode_to_vec());
            result.draft_digest=format!("{:x}",digest.finalize());
        }
        Ok(result)
    }

    async fn read_local_commit_config(&self,ctx:&Context,cancel:&Cancel)->Result<Vec<u8>>{
        // Only fixed commit-related keys; no global/system/worktree config or
        // include-file traversal. Git never receives user text as a key/regex.
        let args=["config","--local","--no-includes","--null","--get-regexp",
            r"^(user\.(name|email|useconfigonly)|commit\.gpgsign|core\.hookspath|extensions\.worktreeconfig|include\.path|includeif\..*\.path)$"]
            .iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),
            Duration::from_secs(15),true,None,64*1024).await?;
        match code{Some(0)=>Ok(raw),Some(1) if raw.is_empty()=>Ok(raw),_=>Err(unsupported())}
    }

    /// Inspect only exact staged blob IDs already obtained from the private
    /// snapshot. No worktree reads, conversions, or blob data in the response.
    async fn review_commit_content(&self,cap:&StagedCapture,result:&mut crate::pb::CommitReview,
        cancel:&Cancel)->Result<()> {
        use crate::commit_review::{self,ContentHint};
        let started=Instant::now();let mut attempts=0usize;let mut remaining=commit_review::SCAN_TOTAL_BYTES;
        for (i,file) in cap.list.files.iter().enumerate() {
            if *cancel.borrow(){return Err(canceled());}
            let conflict=file.kind==StagedChangeKind::StagedUnmerged as i32;
            if file.new_mode==0 && !conflict {continue;}
            let mut hint=ContentHint::Unchecked;let mut locations=Vec::new();let mut more=false;
            if !conflict && matches!(file.new_mode,0o100644|0o100755) && remaining>0 &&
                attempts<commit_review::SCAN_FILES && started.elapsed()<Duration::from_secs(12) &&
                file.new_oid.bytes().any(|b|b!=b'0') {
                attempts+=1;
                let limit=remaining.min(commit_review::SCAN_FILE_BYTES);
                match self.preview_blob_bounded(cap.scratch.path(),file.new_mode,&file.new_oid,limit,cancel).await {
                    Ok(selection::Blob::Regular{bytes,..})=>{
                        remaining=remaining.checked_sub(bytes.len()).ok_or_else(limited)?;
                        hint=commit_review::content_hint(&bytes);
                        if hint==ContentHint::Suspect{(locations,more)=commit_review::sensitive_locations(&bytes);}
                    },
                    Ok(selection::Blob::Missing)=>{},
                    Err(e) if matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::ResourceLimit|ErrorCode::Unsupported|ErrorCode::GitFailed))=>{},
                    Err(e)=>return Err(e),
                }
            }
            commit_review::record_content(result,(i+1) as u32,hint,locations,more);
        }
        Ok(())
    }

    fn validate_staged_page(q: &StagedPreviewQuery) -> Result<()> {
        if q.limit==0||q.limit>PAGE_MAX||q.offset>20_000||q.path_key.is_empty()||q.path_key.len()>4096||
            q.path_key.contains(&0)||!is_oid(&q.staged_snapshot_id,64)||
            (q.offset!=0&&q.snapshot_id.is_empty())||(!q.snapshot_id.is_empty()&&!is_oid(&q.snapshot_id,64)){
            return Err(invalid());
        }
        Ok(())
    }

    fn require_no_info_attributes(ctx: &Context) -> Result<()> {
        Self::check_info_attributes(Path::new(&ctx.repo.git_dir))?;
        if ctx.repo.common_dir != ctx.repo.git_dir {
            Self::check_info_attributes(Path::new(&ctx.repo.common_dir))?;
        }
        Ok(())
    }

    fn check_info_attributes(dir: &Path) -> Result<()> {
        let info = dir.join("info");
        match std::fs::symlink_metadata(&info) {
            Ok(md) if md.is_dir() && !md.file_type().is_symlink() => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if md.file_attributes() & 0x400 != 0 { return Err(unsupported()); }
                }
            }
            Ok(_) => return Err(unsupported()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(failed()),
        }
        match std::fs::symlink_metadata(info.join("attributes")) {
            Ok(_) => Err(failure(ErrorCode::Unsupported,"本地 info/attributes 尚未支持；未读取源属性或执行过滤器")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(failed()),
        }
    }

    async fn staged_file(&self, ctx: &Context, tree: &str, staged: &str, key: &[u8],
        cancel: Cancel) -> Result<(StagedCapture, StagedFile)> {
        let cap=self.capture_staged(ctx,tree,cancel).await?;
        if cap.list.snapshot_id!=staged{
            return Err(failure(ErrorCode::StaleContext,"暂存区已变化，请刷新暂存摘要"));
        }
        Self::require_no_info_attributes(ctx)?;
        let change=cap.list.files.iter().find(|f|f.path_key==key).ok_or_else(invalid)?.clone();
        Ok((cap, change))
    }

    /// A separately keyed, stateless HEAD -> index preview. Each page
    /// captures and rechecks the current index; raw blobs are never cached.
    pub async fn staged_preview(&self,ctx:&Context,q:&StagedPreviewQuery,cancel:Cancel)->Result<StagedPreview>{
        Self::validate_staged_page(q)?;
        let (cap,change)=self.staged_file(ctx,&q.tree_id,&q.staged_snapshot_id,&q.path_key,cancel.clone()).await?;
        let mut digest=Sha256::new();
        for v in [b"gitdock-staged-preview-v1".as_slice(),q.staged_snapshot_id.as_bytes(),q.path_key.as_slice()]{
            digest.update((v.len() as u64).to_be_bytes());digest.update(v);
        }
        let snapshot_id=format!("{:x}",digest.finalize());
        if !q.snapshot_id.is_empty()&&q.snapshot_id!=snapshot_id{
            return Err(failure(ErrorCode::StaleContext,"暂存文件差异快照不匹配，请重新读取"));
        }
        let content=self.preview_content(ctx,cap.scratch.path(),&change,&snapshot_id,"--cached",cancel.clone()).await?;
        self.verify_staged_capture(ctx,&cap,&cancel).await?;
        Self::require_no_info_attributes(ctx)?;
        let page=FilePreview{tree_id:q.tree_id.clone(),base_oid:cap.list.head_oid.clone(),
            change:Some(change),snapshot_id,offset:q.offset,..Default::default()};
        Self::staged_page(q, page, content)
    }

    fn staged_page(q: &StagedPreviewQuery, mut page: FilePreview, content: PreviewContent) -> Result<StagedPreview> {
        match content {
            PreviewContent::Metadata(notice)=>{
                if q.offset!=0{return Err(failure(ErrorCode::StaleContext,"无法继续原差异，请重新读取"));}
                page.metadata_only=true;page.notice=notice.into();
            },
            PreviewContent::Rows(rows)=>{
                let start=q.offset as usize;if start>=rows.len(){return Err(invalid());}
                let end=(start+q.limit as usize).min(rows.len());
                page.total_edits=rows.len() as u32;page.next_offset=end as u32;
                page.lines=rows[start..end].to_vec();
            },
        }
        Ok(StagedPreview{staged_snapshot_id:q.staged_snapshot_id.clone(),page:Some(page)})
    }

    async fn revision(&self, ctx: &Context, oid: &str, cancel: &Cancel) -> Result<Revision> {
        if !is_oid(oid, ctx.oid_len) { return Err(invalid()); }
        let out = self.query(&ctx.cwd, &["log", "-z", "-1", "--no-show-signature", "--no-notes", "--no-decorate", FORMAT, oid, "--"], cancel).await?;
        let revs = parse_revisions(&out, ctx.oid_len)?;
        revs.into_iter().find(|r| r.oid == oid).ok_or_else(failed)
    }

    pub async fn detail(&self, ctx: &Context, q: &crate::pb::Detail, cancel: Cancel) -> Result<CommitDetail> {
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        let revision = self.revision(ctx, &q.oid, &cancel).await?;
        let base_oid = if q.base_oid.is_empty() {
            revision.parents.first().cloned().unwrap_or_default()
        } else { self.revision(ctx, &q.base_oid, &cancel).await?.oid };
        // Even commit-to-commit diff-tree may read the source index to
        // resolve attributes, freshening split-index metadata. Do not run
        // either raw or numstat in the source repository. Bind attributes to
        // the fixed destination commit; user/global/system attrs aren't used.
        if ctx.repo.shallow && base_oid.is_empty() {
            // An omitted parent at a shallow boundary is not an empty tree.
            return Err(failure(ErrorCode::Unsupported,"浅克隆边界无法安全确定比较基准；请选择明确的可用提交"));
        }
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        let attr_source=format!("--attr-source={}",revision.oid);
        // Inspect path list and blob sizes first; don't materialize giant diffs.
        let mut raw_args = vec![attr_source.as_str(),"diff-tree", "-r", "--no-commit-id", "--raw", "-z",
            "--no-abbrev", "--no-renames", "--no-ext-diff", "--no-textconv", "--no-color"];
        if base_oid.is_empty() { raw_args.push("--root"); } else { raw_args.push(&base_oid); }
        raw_args.push(&revision.oid);
        raw_args.push("--");
        let raw = self.query(private, &raw_args, &cancel).await?;
        let (summary, objects) = parse_raw(&raw, ctx.oid_len)?;
        let safe = if objects.is_empty() { true } else {
            let input = objects.iter().map(|s| format!("{s}\n")).collect::<String>().into_bytes();
            let (status, sizes) = self.run_input(Some(private),
                &["cat-file".into(), "--batch-check=%(objecttype) %(objectsize)".into()], Some(input), cancel.clone()).await?;
            status == Some(0) && within_blob_budget(&sizes, objects.len())
        };
        if !safe {
            self.check_context(ctx,&q.tree_id,&cancel).await?;
            return Ok(CommitDetail { revision: Some(revision), base_oid, files: summary, tree_id: q.tree_id.clone(),
                stats_available: false, notice: "对象过大或不可用；仅显示路径摘要，不读取补丁。".into() });
        }
        let mut args = vec![attr_source.as_str(),"diff-tree", "-r", "--no-commit-id", "--numstat", "-z",
            "--no-renames", "--no-ext-diff", "--no-textconv", "--no-color"];
        if base_oid.is_empty() { args.push("--root"); } else { args.push(&base_oid); }
        args.push(&revision.oid);
        args.push("--");
        let mut files = parse_stats(&self.query(private, &args, &cancel).await?)?;
        let mut status=summary.into_iter().map(|v|(v.path_key,v.status)).collect::<std::collections::HashMap<_,_>>();
        if files.len()!=status.len(){return Err(failed());}
        for f in &mut files{f.status=status.remove(&f.path_key).ok_or_else(failed)?;}
        if !status.is_empty(){return Err(failed());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(CommitDetail { revision: Some(revision), base_oid, files, tree_id: q.tree_id.clone(), stats_available: true, notice: String::new() })
    }

    /// Inspect only the blob IDs obtained from the exact raw comparison.
    /// The type/size gate precedes the payload; a separate streaming cap
    /// and object hash check detect corruption or changes during capture.
    async fn preview_blob(&self, private: &Path, mode: u32, oid: &str, cancel: &Cancel)
        -> Result<selection::Blob> {
        self.preview_blob_bounded(private,mode,oid,PREVIEW_BLOB_LIMIT,cancel).await
    }
    async fn preview_blob_bounded(&self, private:&Path, mode:u32, oid:&str, limit:usize, cancel:&Cancel)
        ->Result<selection::Blob>{
        if limit>PREVIEW_BLOB_LIMIT{return Err(limited());}
        if mode == 0 { return Ok(selection::Blob::Missing); }
        let (code, meta) = self.run_input(Some(private),
            &["cat-file".into(), "--batch-check=%(objecttype) %(objectsize)".into()],
            Some(format!("{oid}\n").into_bytes()), cancel.clone()).await?;
        if code != Some(0) { return Err(failed()); }
        let size = line(&meta)?.strip_prefix("blob ").and_then(|v| v.parse::<usize>().ok())
            .ok_or_else(unsupported)?;
        if size > limit { return Err(limited()); }
        let args = ["cat-file".into(), "blob".into(), oid.into()];
        let (code, bytes) = self.run_child(self.command(Some(private), &args), None,
            cancel.clone(), Duration::from_secs(15), false, None, size).await?;
        if code != Some(0) || bytes.len() != size { return Err(failed()); }
        // No -w, no path/filter: hash the exact blob in the private repo's
        // object format (SHA-1 or SHA-256). Never add objects to the source.
        let (code, actual) = self.run_input(Some(private),
            &["hash-object".into(), "--stdin".into()], Some(bytes.clone()), cancel.clone()).await?;
        if code != Some(0) || line(&actual)? != oid { return Err(failed()); }
        Ok(selection::Blob::Regular { mode, bytes })
    }

    /// GD-025: first page captures immutable objects in a private repo.
    /// Subsequent pages use a single bounded session-local presentation
    /// snapshot, without keeping raw blobs or re-running Git diff.
    pub async fn file_preview(&self, ctx: &mut Context, q: &FilePreviewQuery, cancel: Cancel)
        -> Result<FilePreview> {
        if q.limit == 0 || q.limit > PAGE_MAX || q.offset > 20_000 ||
            q.path_key.is_empty() || q.path_key.len() > 4096 || q.path_key.contains(&0) ||
            (q.offset != 0 && q.snapshot_id.is_empty()) ||
            (!q.snapshot_id.is_empty() && !is_oid(&q.snapshot_id,64)) {
            return Err(invalid());
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let identity=preview_context_identity(ctx)?;
        if !q.snapshot_id.is_empty(){
            let cached=ctx.preview.as_ref().ok_or_else(||failure(ErrorCode::StaleContext,"差异快照已清除，请重新读取"))?;
            if cached.identity!=identity{return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
            let page=cached.page(q,true)?;
            self.check_context(ctx,&q.tree_id,&cancel).await?;
            if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
            return Ok(page);
        }
        ctx.discard_preview();
        let revision = self.revision(ctx,&q.oid,&cancel).await?;
        let base = if q.base_oid.is_empty() { revision.parents.first().cloned().unwrap_or_default() }
            else { self.revision(ctx,&q.base_oid,&cancel).await?.oid };
        if ctx.repo.shallow && base.is_empty() { return Err(unsupported()); }
        let scratch = self.private_object_view(ctx,&cancel).await?;
        let private = scratch.path();
        let attr_source = format!("--attr-source={}", revision.oid);
        let mut args = vec![attr_source.as_str(),"diff-tree","-r","--no-commit-id","--raw","-z",
            "--no-abbrev","--no-renames","--no-ext-diff","--no-textconv","--no-color"];
        if base.is_empty() { args.push("--root"); } else { args.push(&base); }
        args.push(&revision.oid); args.push("--");
        let raw = self.query(private,&args,&cancel).await?;
        // Match raw bytes, never interpolate an untrusted path into Git args
        // or the local filesystem. Blob IDs/modes come only from this record.
        let change = parse_staged(&raw,ctx.oid_len)?.into_iter().find(|f|f.path_key==q.path_key)
            .ok_or_else(invalid)?;
        let mut digest = Sha256::new();
        for v in [b"gitdock-commit-preview-v1".as_slice(), q.tree_id.as_bytes(),
            revision.oid.as_bytes(), base.as_bytes(), change.path_key.as_slice(),
            change.old_oid.as_bytes(), change.new_oid.as_bytes()] {
            digest.update((v.len() as u64).to_be_bytes()); digest.update(v);
        }
        digest.update(change.old_mode.to_be_bytes()); digest.update(change.new_mode.to_be_bytes());
        // Unique newly allocated cache directory name adds an observation
        // nonce, so a token from an evicted/re-opened comparison is invalid
        // even if both commits and raw path happen to be unchanged.
        let nonce=private.file_name().and_then(|s|s.to_str()).ok_or_else(failed)?;
        digest.update(nonce.as_bytes());
        let snapshot_id = format!("{:x}",digest.finalize());
        let mut page=FilePreview {tree_id:q.tree_id.clone(),oid:revision.oid.clone(),base_oid:base,
            change:Some(change.clone()),snapshot_id:snapshot_id.clone(),offset:q.offset,..Default::default()};
        let attr_arg=format!("--source={}",revision.oid);
        let content=self.preview_content(ctx,private,&change,&snapshot_id,&attr_arg,cancel.clone()).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开"));}
        let rows=match content{
            PreviewContent::Metadata(notice)=>{
                if q.offset!=0{return Err(failure(ErrorCode::StaleContext,"无法继续原差异，请重新读取"));}
                page.metadata_only=true;page.notice=notice.into();
                // Retain only the exact metadata header; no raw blob bytes or
                // body/paging rows are retained or authorized by this receipt.
                ctx.preview=Some(Arc::new(PreviewCache{header:page.clone(),requested_base:q.base_oid.clone(),rows:vec![],identity}));
                return Ok(page);
            },
            PreviewContent::Rows(rows)=>rows,
        };
        page.total_edits=rows.len() as u32;
        let cached=Arc::new(PreviewCache{header:page,requested_base:q.base_oid.clone(),rows,identity});
        let first=cached.page(q,false)?;ctx.preview=Some(cached);Ok(first)
    }

    /// Shared object-only rendering: exact raw record, checked OIDs, private
    /// attributes, no caller-provided path to Git or filesystem. Caller must
    /// verify context and (for staged) full index state before publication.
    async fn preview_content(&self,ctx:&Context,private:&Path,change:&StagedFile,
        snapshot_id:&str,attr_arg:&str,cancel:Cancel)->Result<PreviewContent>{
        let diff = self.object_diff(ctx,private,change,DiffAttributes::Display(attr_arg),cancel).await?;
        Self::present_diff(ctx, change, snapshot_id, diff)
    }

    async fn display_attributes(&self,private:&Path,change:&StagedFile,
        attr_arg:&str,cancel:Cancel)->Result<bool>{
        // The destination's committed or staged diff attribute can mark a text-looking blob binary
        // or specify a driver. A named driver is deliberately metadata-only;
        // never load the source config or execute textconv/external diff.
        let mut input = change.path_key.clone(); input.push(0);
        let (code,attrs)=self.run_input(Some(private),
            &["check-attr".into(),attr_arg.into(),"-z".into(),"--stdin".into(),"diff".into()],
            Some(input),cancel).await?;
        if code!=Some(0) {return Err(failed());}
        let body=attrs.strip_suffix(&[0]).ok_or_else(failed)?;
        let fields:Vec<_>=body.split(|b|*b==0).collect();
        if fields.len()!=3 || fields[0]!=change.path_key.as_slice() || fields[1]!=b"diff" {return Err(failed());}
        Ok(fields[2]==b"set" || fields[2]==b"unspecified")
    }

    async fn object_diff(&self,ctx:&Context,private:&Path,change:&StagedFile,
        attributes:DiffAttributes<'_>,cancel:Cancel)->Result<ObjectDiff>{
        // Don't materialize symlinks, submodules, conflicts or mode changes.
        if ![change.old_mode,change.new_mode].iter().all(|m|matches!(*m,0|0o100644|0o100755)) ||
            (change.old_mode != 0 && change.new_mode != 0 && change.old_mode != change.new_mode) ||
            change.kind == StagedChangeKind::StagedUnmerged as i32 {
            return Ok(ObjectDiff::Metadata("特殊对象或权限变更：仅显示元数据。"));
        }
        match attributes {
            DiffAttributes::Display(source) => {
                if !self.display_attributes(private, change, source, cancel.clone()).await? {
                    return Ok(ObjectDiff::Metadata("二进制属性或自定义差异驱动：仅显示元数据。"));
                }
            }
            DiffAttributes::Unstage => {
                if !self.unstage_attributes(private, &change.path_key, &ctx.repo.head_oid, &cancel).await? {
                    return Ok(ObjectDiff::Metadata("HEAD 或索引含二进制、驱动或内容转换属性，无法按行核对。"));
                }
            }
        }
        let capture = async {
            let old=self.preview_blob(private,change.old_mode,&change.old_oid,&cancel).await?;
            let new=self.preview_blob(private,change.new_mode,&change.new_oid,&cancel).await?;
            Ok::<_,Failure>((old,new))
        }.await;
        let (old,new)=match capture {
            Ok(v)=>v,
            Err(e) if [ErrorCode::ResourceLimit as i32,ErrorCode::Unsupported as i32].contains(&e.code)=>{
                return Ok(ObjectDiff::Metadata("对象过大、缺失或类型不支持：仅显示元数据。"));
            },
            Err(e)=>return Err(e),
        };
        fn bytes(blob:&selection::Blob)->&[u8] {
            match blob {selection::Blob::Missing=>&[],selection::Blob::Regular{bytes,..}=>bytes}
        }
        if bytes(&old)==bytes(&new) || bytes(&old).contains(&0) || bytes(&new).contains(&0) ||
            [&old,&new].iter().any(|b|bytes(b).split_inclusive(|c|*c==b'\n').any(|l|l.len()>64*1024)) {
            return Ok(ObjectDiff::Metadata("二进制、空文件存在性变化或超长行：仅显示元数据。"));
        }
        if *cancel.borrow() {return Err(canceled());}
        // Compare by full blob IDs in the private bare repo, not by writing
        // plaintext snapshots to disk. For an absent side only, synthesize
        // the empty blob in the private object database (never the source).
        let mut before=change.old_oid.clone(); let mut after=change.new_oid.clone();
        if change.old_mode==0 || change.new_mode==0 {
            let (code,out)=self.run_input(Some(private),
                &["hash-object".into(),"-w".into(),"--stdin".into()],Some(vec![]),cancel.clone()).await?;
            let empty=line(&out)?;
            if code!=Some(0)||!is_oid(&empty,ctx.oid_len){return Err(failed());}
            if change.old_mode==0 { before=empty.clone(); }
            if change.new_mode==0 { after=empty; }
        }
        let diff_args=["diff","--exit-code","--full-index","--no-ext-diff","--no-textconv",
            "--no-color","--no-renames","--unified=0","--src-prefix=a/","--dst-prefix=b/",
            "--diff-algorithm=myers","--no-indent-heuristic",&before,&after,"--"].map(str::to_owned);
        let raw_patch=match self.run_status(Some(private),&diff_args,cancel.clone()).await {
            Ok((Some(1),v))=>v,
            Ok(_)=>return Err(failed()),
            Err(e) if e.code==ErrorCode::ResourceLimit as i32=>{
                return Ok(ObjectDiff::Metadata("补丁超过安全预算：仅显示元数据。"));
            },
            Err(e)=>return Err(e),
        };
        // Validate the exact object-only header and normalize only those four
        // fixed header lines for the existing byte-exact patch parser. No
        // display path, source name, or unvalidated patch header is executed.
        let header=format!("diff --git a/{before} b/{after}\nindex {before}..{after} 100644\n--- a/{before}\n+++ b/{after}\n");
        let Some(body)=raw_patch.strip_prefix(header.as_bytes()) else {
            // Git may classify non-NUL content as binary; never force text.
            return Ok(ObjectDiff::Metadata("Git 未生成受支持的文本差异：仅显示元数据。"));
        };
        let mut patch=format!("diff --git a/old b/new\nindex {before}..{after} 100644\n--- a/old\n+++ b/new\n").into_bytes();
        patch.extend_from_slice(body);
        Ok(ObjectDiff::Text { old, new, patch })
    }

    fn present_diff(ctx: &Context, change: &StagedFile, snapshot_id: &str,
        diff: ObjectDiff) -> Result<PreviewContent> {
        let (old, new, patch) = match diff {
            ObjectDiff::Metadata(notice) => return Ok(PreviewContent::Metadata(notice)),
            ObjectDiff::Text { old, new, patch } => (old, new, patch),
        };
        let binding=selection::Binding{repository:ctx.repo.tree_id.clone(),snapshot:snapshot_id.into(),
            generation:0,path_key:change.path_key.clone(),intent:selection::Intent::ReadOnly};
        let snapshot=match selection::Snapshot::parse(binding.clone(),old,new,&patch) {
            Ok(s)=>s,
            Err(selection::Error::Limit|selection::Error::Unsupported|selection::Error::NoChange)=>{
                return Ok(PreviewContent::Metadata("差异不支持或超过行预算：仅显示元数据。"));
            },
            Err(_)=>return Err(failed()),
        };
        let edits=snapshot.into_presentation().map_err(|_|failed())?;
        drop(patch); // raw content must not enter the cache
        let rows:Vec<_>=edits.into_iter().map(Self::display_row).collect();
        let encoded=rows.iter().try_fold(0usize,|n,row|n.checked_add(row.encoded_len()));
        if encoded.is_none_or(|n|n>PREVIEW_PRESENTATION_LIMIT){
            return Ok(PreviewContent::Metadata("差异展示超过 2 MiB 编码预算：仅显示元数据。"));
        }
        Ok(PreviewContent::Rows(rows))
    }

    fn display_row(v: selection::PreviewLine) -> FilePreviewLine {
        FilePreviewLine {
            hunk:v.id.hunk, added:v.id.side==selection::Side::Add,ordinal:v.id.ordinal,
            source_line:v.source_line, ending:match v.ending {
                selection::LineEnding::Lf=>PreviewLineEnding::PreviewLf,
                selection::LineEnding::CrLf=>PreviewLineEnding::PreviewCrlf,
                selection::LineEnding::NoFinalNewline=>PreviewLineEnding::PreviewNoFinalNewline,
            } as i32,
            kind:match v.kind {
                selection::DisplayKind::Text=>PreviewLineKind::PreviewText,
                selection::DisplayKind::Masked=>PreviewLineKind::PreviewMasked,
                selection::DisplayKind::NonUtf8=>PreviewLineKind::PreviewNonUtf8,
            } as i32,
            display_text:v.display_text.unwrap_or_default(),truncated:v.truncated,
            escaped_controls:v.escaped_controls,whitespace_only_hunk:v.whitespace_only_hunk,
        }
    }
}

// A canonical path is not an inode/file identity: an external process may
// replace an entire repository at the same path between cached pages.
fn preview_context_identity(ctx:&Context)->Result<[(u64,u64);3]>{repository_identity(&ctx.repo)}
fn repository_identity(repo:&Repository)->Result<[(u64,u64);3]>{
    use cap_fs_ext::MetadataExt as CapMetadataExt;
    use cap_std::{ambient_authority,fs::Dir};
    let stale=||failure(ErrorCode::StaleContext,"工作树身份已变化，请重新打开");
    let mut identity=[(0,0);3];
    for (i,path) in [&repo.root,&repo.git_dir,&repo.common_dir].into_iter().enumerate(){
        let path=Path::new(path);
        if path.canonicalize().map_err(|_|stale())?!=path{return Err(stale());}
        let dir=Dir::open_ambient_dir(path,ambient_authority()).map_err(|_|stale())?;
        let md=dir.dir_metadata().map_err(|_|stale())?;
        if !md.is_dir(){return Err(stale());}
        identity[i]=(CapMetadataExt::dev(&md),CapMetadataExt::ino(&md));
    }
    Ok(identity)
}

fn elapsed_us(started:Instant)->u64 { started.elapsed().as_micros().min(u64::MAX as u128) as u64 }

fn line(data: &[u8]) -> Result<String> {
    let data = data.strip_suffix(b"\n").unwrap_or(data);
    std::str::from_utf8(data).map(str::to_owned).map_err(|_| unsupported())
}
fn canonical_path(data: &[u8]) -> Result<PathBuf> {
    let s = line(data)?;
    let p = Path::new(&s);
    if !p.is_absolute() { return Err(unsupported()); }
    p.canonicalize().map_err(|_| failed())
}
fn path_string(path: &Path) -> Result<String> {
    path.to_str().filter(|s| s.len() <= 8192).map(str::to_owned).ok_or_else(unsupported)
}
fn boolean(data: &[u8]) -> Result<bool> {
    match line(data)?.as_str() { "true" => Ok(true), "false" => Ok(false), _ => Err(failed()) }
}
pub fn is_oid(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn display(s: &str, max: usize) -> String {
    let lower = s.to_ascii_lowercase();
    if ["password=", "token=", "authorization:", "private key", "secret=", "https://"].iter().any(|p| lower.contains(p)) {
        return "[敏感内容已隐藏]".into();
    }
    let mut text: String = s.chars().take(max).map(|c| if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '�' } else { c }).collect();
    if s.chars().count() > max { text.push('…'); }
    text
}
fn parse_revisions(data: &[u8], oid_len: usize) -> Result<Vec<Revision>> {
    if data.is_empty() { return Ok(vec![]); }
    let body = data.strip_suffix(&[0]).ok_or_else(failed)?;
    let fields: Vec<_> = body.split(|b| *b == 0).collect();
    if fields.len() % 7 != 0 || fields.len() / 7 > PAGE_MAX as usize + 1 { return Err(failed()); }
    fields.chunks_exact(7).map(|f| {
        let oid = std::str::from_utf8(f[0]).map_err(|_| failed())?;
        let parent_text = std::str::from_utf8(f[1]).map_err(|_| failed())?;
        let parents: Vec<String> = parent_text.split_whitespace().map(str::to_owned).collect();
        if !is_oid(oid, oid_len) || parents.len() > 32 || parents.iter().any(|p| !is_oid(p, oid_len)) {
            return Err(limited());
        }
        let field = |n: usize, max| display(&String::from_utf8_lossy(f[n]), max);
        Ok(Revision { oid: oid.into(), parents, author: field(2, 128), authored_at: field(3, 40),
            subject: field(4, 512), committer: field(5, 128), committed_at: field(6, 40) })
    }).collect()
}
fn path_display(path: &[u8]) -> String {
let escaped: String = String::from_utf8_lossy(path).chars().flat_map(|c| match c {
            '\n' => "\\n".chars().collect::<Vec<_>>(),
            '\r' => "\\r".chars().collect(), '\t' => "\\t".chars().collect(), _ => vec![c]
        }).collect();
    display(&escaped, 512)
}

fn parse_raw(data: &[u8], oid_len: usize) -> Result<(Vec<FileStat>, Vec<String>)> {
    if data.is_empty() { return Ok((vec![], vec![])); }
    let body = data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut parts = body.split(|b| *b == 0);
    let mut files = Vec::new();
    let mut ids = HashSet::new();
    while let Some(header) = parts.next() {
        let path = parts.next().ok_or_else(failed)?;
        if path.is_empty() || path.len() > 4096 || files.len() >= 1000 { return Err(limited()); }
        let text = std::str::from_utf8(header).map_err(|_| failed())?;
        let fields: Vec<_> = text.strip_prefix(':').ok_or_else(failed)?.split_whitespace().collect();
        if fields.len() != 5 || !is_oid(fields[2], oid_len) || !is_oid(fields[3], oid_len) || !matches!(fields[4],"A"|"D"|"M"|"T") {
            return Err(failed());
        }
        for id in [fields[2], fields[3]] {
            if id.bytes().any(|b| b != b'0') { ids.insert(id.to_owned()); }
        }
        files.push(FileStat { path_key: path.to_vec(), display_path: path_display(path),
            added: 0, deleted: 0, binary: false,status:fields[4].into() });
    }
    let mut objects: Vec<_> = ids.into_iter().collect();
    objects.sort_unstable();
    Ok((files, objects))
}
fn parse_staged(data:&[u8],oid_len:usize)->Result<Vec<StagedFile>> {
    if data.is_empty(){return Ok(vec![]);}
    let body=data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut parts=body.split(|b|*b==0);
    let mut files=Vec::new();
    let mut paths=HashSet::new();
    let mode=|s:&str|->Result<u32>{
        match s {
            "000000"|"100644"|"100755"|"120000"|"160000"=>u32::from_str_radix(s,8).map_err(|_|failed()),
            _=>Err(unsupported()),
        }
    };
    while let Some(header)=parts.next(){
        let path=parts.next().ok_or_else(failed)?;
        if path.is_empty()||path.len()>4096||files.len()>=1000{return Err(limited());}
        if !paths.insert(path){return Err(failed());}
        let text=std::str::from_utf8(header).map_err(|_|failed())?;
        let fields:Vec<_>=text.strip_prefix(':').ok_or_else(failed)?.split_whitespace().collect();
        if fields.len()!=5||!is_oid(fields[2],oid_len)||!is_oid(fields[3],oid_len){return Err(failed());}
        let old_mode=mode(fields[0])?; let new_mode=mode(fields[1])?;
        let old_zero=fields[2].bytes().all(|b|b==b'0');
        let new_zero=fields[3].bytes().all(|b|b==b'0');
        let kind=match fields[4]{
            "A" if old_mode==0&&old_zero&&new_mode!=0&&!new_zero=>StagedChangeKind::StagedAdded,
            "D" if old_mode!=0&&!old_zero&&new_mode==0&&new_zero=>StagedChangeKind::StagedDeleted,
            "M" if old_mode!=0&&!old_zero&&new_mode!=0&&!new_zero=>StagedChangeKind::StagedModified,
            "T" if old_mode!=0&&!old_zero&&new_mode!=0&&!new_zero=>StagedChangeKind::StagedTypeChanged,
            "U"=>StagedChangeKind::StagedUnmerged,
            _=>return Err(unsupported()),
        };
        files.push(StagedFile{path_key:path.to_vec(),display_path:path_display(path),kind:kind as i32,
            old_mode,new_mode,old_oid:fields[2].into(),new_oid:fields[3].into()});
    }
    Ok(files)
}
fn within_blob_budget(data: &[u8], expected: usize) -> bool {
    let Ok(text) = std::str::from_utf8(data) else { return false; };
    let mut count = 0;
    let mut total = 0_u64;
    for line in text.lines() {
        let Some(size) = line.strip_prefix("blob ").and_then(|s| s.parse::<u64>().ok()) else { return false; };
        if size > 4*1024*1024 { return false; }
        total = total.saturating_add(size);
        if total > 64*1024*1024 { return false; }
        count += 1;
    }
    count == expected
}

fn parse_stats(data: &[u8]) -> Result<Vec<FileStat>> {
    if data.is_empty() { return Ok(vec![]); }
    let body = data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut files = Vec::new();
    for record in body.split(|b| *b == 0) {
        let mut fields = record.splitn(3, |b| *b == b'\t');
        let added = fields.next().ok_or_else(failed)?;
        let deleted = fields.next().ok_or_else(failed)?;
        let path = fields.next().ok_or_else(failed)?;
        if files.len() >= 1000 || path.len() > 4096 || path.is_empty() { return Err(limited()); }
        let binary = added == b"-" && deleted == b"-";
        let number = |b: &[u8]| -> Result<u64> {
            std::str::from_utf8(b).ok().and_then(|s| s.parse().ok()).ok_or_else(failed)
        };

        files.push(FileStat { path_key: path.to_vec(), display_path: path_display(path),
            added: if binary { 0 } else { number(added)? }, deleted: if binary { 0 } else { number(deleted)? }, binary,status:String::new() });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_nul_delimited_paths_and_binary() {
        let files = parse_stats(b"2\t1\t-a b\nfile\0-\t-\timage.bin\0").unwrap();
        assert_eq!(files[0].path_key, b"-a b\nfile");
        assert_eq!(files[0].display_path, "-a b\\nfile");
        assert!(files[1].binary);
        assert!(parse_stats(b"1\t0\tbad").is_err());
    }
    #[test]
    fn validates_full_object_ids() {
        assert!(is_oid(&"a".repeat(40), 40));
        assert!(is_oid(&"0".repeat(64), 64));
        assert!(!is_oid("--all", 40));
        assert!(!is_oid(&"a".repeat(40), 64));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "run with tests/verify_attested_git_fixture.py and pinned Git source"]
    async fn attested_worktree_preview_from_static_build() {
        use crate::worktree_capture::AttestedSystemLayout;
        use std::{collections::BTreeMap, fs, process::Command as FixtureCommand, time::SystemTime};

        let fixture_path = |key| PathBuf::from(std::env::var_os(key).unwrap());
        let binary = fixture_path("GITDOCK_FIXTURE_EXECUTABLE");
        let expected = fixture_path("GITDOCK_FIXTURE_ATTESTED_PATH");
        let hexadecimal = std::env::var("GITDOCK_FIXTURE_DIGEST").unwrap();
        assert!(is_oid(&hexadecimal, 64));
        let mut digest = [0u8; 32];
        for (index, byte) in digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hexadecimal[index * 2..index * 2 + 2], 16).unwrap();
        }
        let layout = AttestedSystemLayout::for_static_build_fixture(
            expected.clone(), digest, &fixture_path("GITDOCK_FIXTURE_SYSTEM_CONFIG"),
            &fixture_path("GITDOCK_FIXTURE_SYSTEM_ATTRIBUTES"),
        );
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let fixture_mode = std::env::var("GITDOCK_FIXTURE_MODE").unwrap();
        let transition = match fixture_mode.as_str() {
            "absent" | "source-present" | "layout-mismatch" => None,
            "transition-sha1" => Some("sha1"),
            "transition-sha256" => Some("sha256"),
            _ => panic!("invalid build fixture mode"),
        };
        let moved_with_old_layout = fixture_mode == "layout-mismatch";
        assert_eq!(binary != expected, moved_with_old_layout);
        let blocked = fixture_mode == "source-present" || moved_with_old_layout;

        fn snapshot(repo: &Path) -> BTreeMap<PathBuf, ([u8; 32], SystemTime)> {
            fn walk(dir: &Path, files: &mut BTreeMap<PathBuf, ([u8; 32], SystemTime)>) {
                for entry in fs::read_dir(dir).unwrap() {
                    let entry = entry.unwrap();
                    let path = entry.path();
                    if entry.file_type().unwrap().is_dir() {
                        walk(&path, files);
                    } else {
                        files.insert(path.clone(), (
                            Sha256::digest(fs::read(&path).unwrap()).into(),
                            fs::metadata(&path).unwrap().modified().unwrap(),
                        ));
                    }
                }
            }
            let mut files = BTreeMap::new();
            walk(repo, &mut files);
            files
        }

        let (_sender, cancel) = watch::channel(false);
        let git = Git::probe(binary.to_str().unwrap(), cancel.clone()).await.unwrap();
        assert!(git.worktree_source.is_none());
        for format in ["sha1", "sha256"] {
            if transition.is_some_and(|only| only != format) {
                continue;
            }
            let temporary = tempfile::tempdir().unwrap();
            let repo = temporary.path();
            let setup = |args: &[&str]| {
                let output = FixtureCommand::new(&binary).current_dir(repo)
                    .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
                    .args(args).output().unwrap();
                assert!(output.status.success(), "fixture Git failed for {args:?}: {}",
                    String::from_utf8_lossy(&output.stderr));
            };
            setup(&["init", "-q", "--template=", "-b", "main", &format!("--object-format={format}")]);
            for (key, value) in [("core.autocrlf", "false"), ("core.ignorecase", "false"),
                ("core.filemode", "true")] {
                setup(&["config", "--local", "--replace-all", key, value]);
            }
            let path = repo.join("tracked.txt");
            fs::write(&path, b"index line\r\n").unwrap();
            setup(&["add", "--", "tracked.txt"]);
            setup(&["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"]);
            fs::write(&path, b"worktree line").unwrap();

            let before = snapshot(repo);
            let ctx = git.open(repo.to_str().unwrap(), true, cancel.clone()).await.unwrap();
            let cap = Box::pin(git.capture_staged(&ctx, &ctx.repo.tree_id, cancel.clone())).await.unwrap();
            assert!(cap.list.files.is_empty());
            let snapshot_id = cap.list.snapshot_id.clone();
            let qt_fixture = std::env::var_os("GITDOCK_FIXTURE_QT_PAGES").is_some() && !blocked;
            let key = if qt_fixture {
                let inventory = Box::pin(git.observe_tracked_inventory(&ctx, &cap, cancel.clone())).await.unwrap();
                assert_eq!(inventory.snapshot_id, snapshot_id);
                assert_eq!(inventory.candidates.len(), 1);
                inventory.candidates.into_iter().next().unwrap().key
            } else {
                b"tracked.txt".to_vec()
            };
            assert_eq!(key, b"tracked.txt");
            drop(cap);
            let first = WorktreePreviewRequest {
                tree_id: &ctx.repo.tree_id, staged_snapshot_id: &snapshot_id,
                key: &key, generation: 1, offset: 0, limit: 1,
            };
            // The same fixture binary stays unregistered until a test-only
            // layout is injected. Client query flags cannot grant live reads.
            let index_only = crate::pb::TrackedQuery {
                tree_id: ctx.repo.tree_id.clone(), staged_snapshot_id: snapshot_id.clone(),
                include_untracked: false, use_repository_ignores: false,
            };
            let (unregistered, state) = Box::pin(git.tracked(
                &ctx, index_only.clone(), 10, cancel.clone(),
            )).await.unwrap();
            assert_eq!(unregistered.files.len(), 1);
            assert_eq!(unregistered.files[0].path_key, key);
            assert!(!unregistered.preview_available && !unregistered.untracked_available);
            assert!(!unregistered.untracked_checked && unregistered.status_limit == 0);
            assert!(unregistered.untracked.is_empty() && state.is_none());
            for query in [
                crate::pb::TrackedQuery { include_untracked: true, ..index_only.clone() },
                crate::pb::TrackedQuery {
                    include_untracked: true, use_repository_ignores: true, ..index_only
                },
            ] {
                assert!(matches!(
                    Box::pin(git.tracked(&ctx, query, 11, cancel.clone())).await,
                    Err(e) if e.code == ErrorCode::Unsupported as i32
                ));
            }
            let unregistered_page = crate::pb::WorktreePreviewQuery {
                tree_id: ctx.repo.tree_id.clone(), staged_snapshot_id: snapshot_id.clone(),
                path_key: key.clone(), inventory_request_id: 10,
                selection_id: 1, offset: 0, limit: 1,
            };
            let unregistered_status = crate::pb::WorktreeStatusQuery {
                tree_id: ctx.repo.tree_id.clone(), staged_snapshot_id: snapshot_id.clone(),
                inventory_request_id: 10, selection_id: 2, path_keys: vec![key.clone()],
            };
            assert!(matches!(
                Box::pin(git.worktree_preview(
                    &ctx, None, unregistered_page, cancel.clone(),
                )).await,
                Err(e) if e.code == ErrorCode::Unsupported as i32
            ));
            assert!(matches!(
                Box::pin(git.worktree_status(
                    &ctx, None, unregistered_status, cancel.clone(),
                )).await,
                Err(e) if e.code == ErrorCode::Unsupported as i32
            ));
            assert!(matches!(
                Box::pin(git.start_attested_worktree_preview(
                    &ctx, &first, &home, None, cancel.clone(),
                )).await,
                Err(f) if f.code == ErrorCode::Unsupported as i32
            ));
            if !blocked {
                let mut wrong = digest;
                wrong[0] ^= 0xff;
                let mismatched = AttestedSystemLayout::for_static_build_fixture(
                    expected.clone(), wrong,
                    &fixture_path("GITDOCK_FIXTURE_SYSTEM_CONFIG"),
                    &fixture_path("GITDOCK_FIXTURE_SYSTEM_ATTRIBUTES"),
                );
                assert!(matches!(
                    Box::pin(git.start_attested_worktree_preview(
                        &ctx, &first, &home, Some(&mismatched), cancel.clone(),
                    )).await,
                    Err(f) if f.code == ErrorCode::Unsupported as i32
                ));
            }
            assert_eq!(snapshot(repo), before);
            if !blocked && transition.is_none() {
                // Exercise the same typed boundary as the private dispatcher.
                // Only this signed-installation fixture can supply a layout.
                let mut approved = git.clone();
                approved.worktree_source = Some(Arc::new(workspace::ApprovedSource {
                    home: home.clone(), layout: layout.clone(),
                }));
                let query = crate::pb::TrackedQuery {
                    tree_id: ctx.repo.tree_id.clone(), staged_snapshot_id: snapshot_id.clone(),
                    include_untracked: true, use_repository_ignores: true,
                };
                let (list, state) = Box::pin(approved.tracked(&ctx, query, 10, cancel.clone())).await.unwrap();
                assert!(list.preview_available && list.untracked_available && list.untracked_checked);
                assert!(list.repository_ignores_checked && list.status_limit == 16);
                assert_eq!(list.files.len(), 1);
                assert!(list.untracked.is_empty());
                let wire = crate::pb::WorktreePreviewQuery {
                    tree_id: list.tree_id, staged_snapshot_id: list.staged_snapshot_id,
                    path_key: list.files[0].path_key.clone(), inventory_request_id: 10,
                    selection_id: 1, offset: 0, limit: 1,
                };
                let (page, state) = Box::pin(approved.worktree_preview(&ctx, state, wire.clone(), cancel.clone())).await.unwrap();
                assert_eq!(page.selection.as_ref(), Some(&wire));
                assert_eq!(page.disposition(), WorktreeDisposition::WorktreeText);
                assert_eq!(page.lines[0].display_text, "index line");
                let next = crate::pb::WorktreePreviewQuery { offset: 1, ..wire.clone() };
                assert!(matches!(Box::pin(approved.worktree_preview(
                    &ctx, Some(state.retire_page(1)), next.clone(), cancel.clone()
                )).await, Err(e) if e.code == ErrorCode::StaleContext as i32));
                let (page, state) = Box::pin(approved.worktree_preview(
                    &ctx, Some(state), next, cancel.clone()
                )).await.unwrap();
                assert_eq!((page.next_offset, page.total_rows), (2, 2));
                assert_eq!(page.lines[0].display_text, "worktree line");
                let check = crate::pb::WorktreeStatusQuery {
                    tree_id: wire.tree_id.clone(), staged_snapshot_id: wire.staged_snapshot_id.clone(),
                    inventory_request_id: 10, selection_id: 2, path_keys: vec![wire.path_key.clone()],
                };
                let (status, state) = Box::pin(approved.worktree_status(
                    &ctx, Some(state), check.clone(), cancel.clone(),
                )).await.unwrap();
                assert_eq!(status.selection.as_ref(), Some(&check));
                assert_eq!(status.results, [WorktreeDisposition::WorktreeText as i32]);
                assert!(matches!(Box::pin(approved.worktree_status(
                    &ctx, Some(state.retire_page(2)), check, cancel.clone(),
                )).await, Err(e) if e.code == ErrorCode::StaleContext as i32));
                assert!(matches!(Box::pin(approved.worktree_preview(
                    &ctx, Some(state), wire, cancel.clone()
                )).await, Err(e) if e.code == ErrorCode::StaleContext as i32));
                // A complete approved preview is the only stage-candidate
                // input. Candidate hashes use the private checked index area.
                let (list2,state2)=Box::pin(approved.tracked(&ctx,crate::pb::TrackedQuery{
                    tree_id:ctx.repo.tree_id.clone(),staged_snapshot_id:snapshot_id.clone(),
                    include_untracked:false,use_repository_ignores:false},11,cancel.clone())).await.unwrap();
                let wire2=crate::pb::WorktreePreviewQuery{tree_id:list2.tree_id,staged_snapshot_id:list2.staged_snapshot_id,
                    path_key:list2.files[0].path_key.clone(),inventory_request_id:11,selection_id:1,offset:0,limit:200};
                let (page2,state2)=Box::pin(approved.worktree_preview(&ctx,state2,wire2.clone(),cancel.clone())).await.unwrap();
                let stage=crate::pb::StageCandidateQuery{tree_id:wire2.tree_id.clone(),selection:Some(wire2),total_rows:page2.total_rows,
                    selected:page2.lines.iter().map(|l|crate::pb::StageEdit{hunk:l.hunk,added:l.added,ordinal:l.ordinal}).collect()};
                let candidate=Box::pin(approved.stage_candidate(&ctx,Some(state2),stage,cancel.clone())).await.unwrap();
                assert_eq!(candidate.result_lines,1);assert_eq!(candidate.unselected_edits,0);assert!(!candidate.execution_allowed);
                assert_eq!(snapshot(repo),before);
                let mut flow = WorktreePreviewFlow::new(&git, &ctx, &home);
                let first_page = Box::pin(flow.select(&first, Some(&layout), cancel.clone())).await.unwrap();
                assert_eq!((first_page.offset, first_page.next_offset, first_page.total_rows), (0, 1, 2));
                assert_eq!(first_page.rows[0].display_text.as_deref(), Some("index line"));
                let replacement = WorktreePreviewRequest { generation: 2, ..first };
                let replacement_page = Box::pin(flow.select(&replacement, Some(&layout), cancel.clone())).await.unwrap();
                flow.cancel(1);
                assert!(matches!(Box::pin(flow.next(1, 1, Some(&layout), cancel.clone())).await,
                    Err(f) if f.code == ErrorCode::StaleContext as i32));
                assert!(matches!(Box::pin(flow.select(&first, Some(&layout), cancel.clone())).await,
                    Err(f) if f.code == ErrorCode::StaleContext as i32));
                assert!(matches!(Box::pin(flow.next(2, 0, Some(&layout), cancel.clone())).await,
                    Err(f) if f.code == ErrorCode::StaleContext as i32));
                let second = Box::pin(flow.next(2, 1, Some(&layout), cancel.clone())).await.unwrap();
                assert_eq!((second.offset, second.next_offset, second.total_rows), (1, 2, 2));
                assert_eq!(second.rows[0].display_text.as_deref(), Some("worktree line"));
                if qt_fixture {
                    let hex = |input: &[u8]| input.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
                    let tree = hex(first.tree_id.as_bytes());
                    let key = hex(first.key);
                    for page in [&replacement_page, &second] {
                        let line = &page.rows[0];
                        assert_eq!(page.rows.len(), 1);
                        assert!(line.kind == selection::DisplayKind::Text);
                        let text = line.display_text.as_deref().unwrap();
                        assert!(matches!(text, "index line" | "worktree line"));
                        println!("GITDOCK_QT_PAGE\t{format}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{text}\t{tree}\t{snapshot_id}\t{key}",
                            page.offset, page.next_offset, page.total_rows, line.source_line,
                            u8::from(line.id.side == selection::Side::Add), line.ending);
                    }
                }
                assert!(flow.active.is_none());
                let third = WorktreePreviewRequest { generation: 3, ..first };
                Box::pin(flow.select(&third, Some(&layout), cancel.clone())).await.unwrap();
                let (_stop, canceled) = watch::channel(true);
                assert!(matches!(Box::pin(flow.next(3, 1, Some(&layout), canceled)).await,
                    Err(f) if f.code == ErrorCode::Canceled as i32));
                assert!(flow.active.is_none());
                let fourth = WorktreePreviewRequest { generation: 4, ..first };
                Box::pin(flow.select(&fourth, Some(&layout), cancel.clone())).await.unwrap();
                flow.cancel(4);
                assert!(matches!(Box::pin(flow.next(4, 1, Some(&layout), cancel.clone())).await,
                    Err(f) if f.code == ErrorCode::StaleContext as i32));
                assert_eq!(snapshot(repo), before);
            }
            let first_page = Box::pin(git.start_attested_worktree_preview(
                &ctx, &first, &home, Some(&layout), cancel.clone(),
            )).await;
            if blocked {
                assert!(matches!(first_page, Err(f) if f.code == ErrorCode::Unsupported as i32));
                assert_eq!(snapshot(repo), before);
                continue;
            }
            let (mut session, page) = first_page.unwrap();
            assert_eq!((page.offset, page.next_offset, page.total_rows), (0, 1, 2));
            assert_eq!(page.rows[0].display_text.as_deref(), Some("index line"));
            let next = WorktreePreviewRequest { offset: 1, ..first };
            let page = Box::pin(git.continue_attested_worktree_preview(
                &ctx, &mut session, &next, Some(&layout), cancel.clone(),
            )).await.unwrap();
            assert_eq!((page.offset, page.next_offset, page.total_rows), (1, 2, 2));
            assert_eq!(page.rows[0].display_text.as_deref(), Some("worktree line"));
            assert_eq!(page.rows[0].ending, selection::LineEnding::NoFinalNewline);
            let exhausted = WorktreePreviewRequest { offset: 2, ..first };
            if transition.is_some() {
                // The fixture owner changes its own system source between
                // successful pages and signals this process. The Rust test
                // itself never writes outside its disposable repository.
                use std::io::Write;
                println!("GITDOCK_FIXTURE_READY_FOR_SOURCE_CHANGE");
                std::io::stdout().flush().unwrap();
                let mut reply = String::new();
                std::io::stdin().read_line(&mut reply).unwrap();
                assert_eq!(reply.trim_end(), "source changed");
                for _ in 0..2 {
                    assert!(matches!(
                        Box::pin(git.continue_attested_worktree_preview(
                            &ctx, &mut session, &exhausted, Some(&layout), cancel.clone(),
                        )).await,
                        Err(f) if f.code == ErrorCode::StaleContext as i32
                    ));
                    assert!(session.active.is_none());
                }
                assert_eq!(snapshot(repo), before);
                continue;
            }
            for manifest in [None, Some(&layout)] {
                assert!(matches!(
                    Box::pin(git.continue_attested_worktree_preview(
                        &ctx, &mut session, &exhausted, manifest, cancel.clone(),
                    )).await,
                    Err(f) if f.code == ErrorCode::StaleContext as i32
                ));
                assert!(session.active.is_none());
            }
            assert_eq!(snapshot(repo), before);
        }
    }

    #[tokio::test]
    async fn worktree_preview_sessions_never_reuse_stale_pages() {
        use std::{collections::BTreeMap,fs,process::Command as FixtureCommand,time::SystemTime};
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"}))
            .find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let fixture_git=|root:&Path,args:&[&str]|{
            let mut cmd=FixtureCommand::new(&exe);
            for (k,_) in std::env::vars_os(){
                if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}
            }
            assert!(cmd.current_dir(root).args(["-c","maintenance.auto=false","-c","gc.auto=0"])
                .env("GIT_CONFIG_NOSYSTEM","1")
                .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
                .env("GIT_ATTR_NOSYSTEM","1").env("GIT_OPTIONAL_LOCKS","0")
                .args(args).output().unwrap().status.success());
        };
        type State=BTreeMap<PathBuf,Option<(Vec<u8>,SystemTime)>>;
        fn snapshot(root:&Path)->State {
            fn walk(root:&Path,dir:&Path,out:&mut State){
                for e in fs::read_dir(dir).unwrap(){
                    let e=e.unwrap();let path=e.path();let key=path.strip_prefix(root).unwrap().to_path_buf();
                    if e.file_type().unwrap().is_dir(){out.insert(key,None);walk(root,&path,out);}
                    else{out.insert(key,Some((fs::read(&path).unwrap(),fs::metadata(&path).unwrap().modified().unwrap())));}
                }
            }
            let mut out=State::new();walk(root,root,&mut out);out
        }
        let (_sender,cancel)=watch::channel(false);
        let git=Git::probe(exe.to_str().unwrap(),cancel.clone()).await.unwrap();
        for format in ["sha1","sha256"] {
            let root=crate::test_repository::TempDir::new().unwrap();let dir=root.path();
            fixture_git(dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
            fixture_git(dir,&["config","--local","--replace-all","core.autocrlf","false"]);
            fixture_git(dir,&["config","--local","--replace-all","core.ignorecase","false"]);
            fixture_git(dir,&["config","--local","--replace-all","core.filemode",
                if cfg!(windows){"false"}else{"true"}]);
            fs::create_dir(dir.join("nested")).unwrap();
            let key=b"nested/file.txt";let file=dir.join("nested/file.txt");
            fs::write(&file,b"old\r\nlast\n").unwrap();
            fixture_git(dir,&["--literal-pathspecs","add","--","nested/file.txt"]);
            fixture_git(dir, &["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"]);
            let ctx=git.open(dir.to_str().unwrap(),true,cancel.clone()).await.unwrap();
            let prepared = Git::private_git_cache(&ctx, None).unwrap();
            let cache_path = prepared.path().to_path_buf();
            let before_prepare = snapshot(dir);
            let temporary_files = prepared.fixture_snapshot();
            let config = Box::pin(git.observe_worktree_local_config(&ctx, &prepared, cancel.clone()))
                .await.unwrap();
            assert_eq!(prepared.fixture_snapshot(), temporary_files);
            let cap = Box::pin(git.capture_staged_with_cache(
                &ctx, &ctx.repo.tree_id, Some(prepared), cancel.clone(),
            )).await.unwrap();
            assert_eq!(cap.scratch.path(), cache_path.as_path());
            assert_eq!(snapshot(dir), before_prepare);
            config.0.recheck(&cancel).unwrap();
            assert!(cap.list.files.is_empty());
            let staged_snapshot_id=cap.list.snapshot_id.clone();drop(cap);
            let live=b"new\r\nlast";
            fs::write(&file,live).unwrap();
            let first=WorktreePreviewRequest{tree_id:&ctx.repo.tree_id,staged_snapshot_id:&staged_snapshot_id,
                key,generation:42,offset:0,limit:2};
            let next=WorktreePreviewRequest{offset:2,..first};
            fs::write(dir.join("nested/untracked"), b"untracked file").unwrap();
            let before=snapshot(dir);
            let untracked = WorktreePreviewRequest { key: b"nested/untracked", ..first };
            assert!(matches!(
                Box::pin(git.start_isolated_worktree_preview(&ctx, &untracked, cancel.clone())).await,
                Err(f) if f.code == ErrorCode::Unsupported as i32
            ));
            #[cfg(unix)]
            {
                // A real staged/worktree pair must still be ineligible
                // through the attested entry point without a trusted build
                // mapping. No fixture invents a mapping for the real git.
                assert!(matches!(
                    Box::pin(git.start_attested_worktree_preview(&ctx, &first, dir, None, cancel.clone())).await,
                    Err(f) if f.code == ErrorCode::Unsupported as i32
                ));
                let mut retired = AttestedWorktreePreviewSession { active: None };
                assert!(matches!(
                    Box::pin(git.continue_attested_worktree_preview(&ctx, &mut retired, &next, None, cancel.clone())).await,
                    Err(f) if f.code == ErrorCode::StaleContext as i32
                ));
                assert_eq!(snapshot(dir),before);
            }
            let (mut session,page)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            assert_eq!((page.offset,page.next_offset,page.total_rows),(0,2,4));
            assert_eq!(page.rows[0].display_text.as_deref(),Some("old"));
            let active = session.active.as_ref().unwrap();
            assert!(matches!(active.seal.origin, WorktreeMemberOrigin::Tracked));
            let started=active.started;
            let page=git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await.unwrap();
            assert_eq!((page.offset,page.next_offset,page.total_rows),(2,4,4));
            assert_eq!(page.rows[0].display_text.as_deref(),Some("new"));
            assert_eq!(page.rows[1].ending,selection::LineEnding::NoFinalNewline);
            let end=WorktreePreviewRequest{offset:4,..first};
            let page=git.continue_isolated_worktree_preview(&ctx,&mut session,&end,cancel.clone()).await.unwrap();
            assert!(page.rows.is_empty());assert_eq!(page.next_offset,4);
            assert_eq!(session.active.as_ref().unwrap().started,started);
            assert_eq!(snapshot(dir),before);

            // Different bytes at the same path and same length, even if a
            // later read restored old bytes, must not resurrect a failed page.
            fs::write(&file,b"NEW\r\nlast").unwrap();let changed=snapshot(dir);
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(snapshot(dir),changed);
            fs::write(&file,live).unwrap();
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));

            // Identical bytes on another ordinary file identity are stale.
            let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            let replacement=dir.join("replacement");
            fs::write(&replacement,live).unwrap();
            fs::remove_file(&file).unwrap();fs::rename(&replacement,&file).unwrap();
            let changed=snapshot(dir);
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(snapshot(dir),changed);

            // Even a harmless config comment leaves effective isolated
            // policy unchanged, but the evidence seal must change.
            let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            let config_path=dir.join(".git/config");let config=fs::read(&config_path).unwrap();
            let mut changed_config=config.clone();changed_config.extend_from_slice(b"\n# changed comment\n");
            fs::write(&config_path,&changed_config).unwrap();let changed=snapshot(dir);
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(snapshot(dir),changed);fs::write(&config_path,&config).unwrap();

            // A Git source metadata query would fail on this included file.
            // The private parser rejects the include before those queries.
            let included = dir.join("malformed-include.cfg");
            fs::write(&included, b"[broken\n").unwrap();
            let mut with_include = config.clone();
            with_include.extend_from_slice(b"\n[include]\n path = ../malformed-include.cfg\n");
            fs::write(&config_path, &with_include).unwrap();
            let changed = snapshot(dir);
            assert!(matches!(
                Box::pin(git.start_isolated_worktree_preview(&ctx, &first, cancel.clone())).await,
                Err(f) if f.code == ErrorCode::Unsupported as i32
            ));
            assert_eq!(snapshot(dir), changed);
            fs::write(&config_path, &config).unwrap();
            fs::remove_file(included).unwrap();

            let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            let attr=dir.join("nested/.gitattributes");fs::write(&attr,b"").unwrap();let changed=snapshot(dir);
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(snapshot(dir),changed);fs::remove_file(attr).unwrap();

            // Generation, exact key, tree, snapshot and pagination limits
            // are bound, even where all visible bytes would be identical.
            for (bad,expected) in [
                (WorktreePreviewRequest{generation:43,..next},ErrorCode::StaleContext),
                (WorktreePreviewRequest{key:b"nested/other.txt",..next},ErrorCode::StaleContext),
                (WorktreePreviewRequest{tree_id:"other",..next},ErrorCode::StaleContext),
                (WorktreePreviewRequest{staged_snapshot_id:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",..next},ErrorCode::StaleContext),
                (WorktreePreviewRequest{limit:201,..next},ErrorCode::InvalidRequest),
                (WorktreePreviewRequest{offset:5,..next},ErrorCode::InvalidRequest),
            ]{
                let before=snapshot(dir);
                let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
                assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&bad,cancel.clone()).await,
                    Err(f) if f.code==expected as i32));
                assert!(session.active.is_none());assert_eq!(snapshot(dir),before);
            }
            let before=snapshot(dir);
            let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            session.active.as_mut().unwrap().started=Instant::now().checked_sub(WORKTREE_PREVIEW_TTL).unwrap();
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert!(session.active.is_none());
            let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            let (_sender,stopped)=watch::channel(true);
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,stopped).await,
                Err(f) if f.code==ErrorCode::Canceled as i32));
            assert!(session.active.is_none());assert_eq!(snapshot(dir),before);

            let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            let lock=dir.join(".git/index.lock");fs::write(&lock,b"fixture lock").unwrap();
            let changed=snapshot(dir);
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::Busy as i32));
            assert!(session.active.is_none());assert_eq!(snapshot(dir),changed);
            fs::remove_file(lock).unwrap();
            // Actual source index change: capture the new snapshot, but do
            // not read live bytes or reuse a page from the old snapshot.
            let (mut session,_)=git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await.unwrap();
            fixture_git(dir,&["--literal-pathspecs","add","--","nested/file.txt"]);
            let changed=snapshot(dir);
            assert!(matches!(git.continue_isolated_worktree_preview(&ctx,&mut session,&next,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert!(session.active.is_none());assert_eq!(snapshot(dir),changed);
            assert!(matches!(git.start_isolated_worktree_preview(&ctx,&first,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
        }
    }

    #[tokio::test]
    async fn raw_worktree_comparison_reads_only_verified_bytes_and_degrades(){
        use crate::worktree_capture::Body;
        use std::{collections::BTreeMap,fs,process::Command as FixtureCommand,time::SystemTime};
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"}))
            .find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let fixture_git=|root:&Path,args:&[&str]|{
            let mut cmd=FixtureCommand::new(&exe);
            for (k,_) in std::env::vars_os(){
                if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}
            }
            assert!(cmd.current_dir(root).args(["-c","maintenance.auto=false","-c","gc.auto=0"])
                .env("GIT_CONFIG_NOSYSTEM","1")
                .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
                .env("GIT_ATTR_NOSYSTEM","1").env("GIT_OPTIONAL_LOCKS","0")
                .args(args).output().unwrap().status.success());
        };
        type Snapshot=BTreeMap<PathBuf,Option<(Vec<u8>,SystemTime)>>;
        fn snapshot(root:&Path)->Snapshot{
            fn walk(root:&Path,dir:&Path,out:&mut Snapshot){
                for e in fs::read_dir(dir).unwrap(){
                    let e=e.unwrap();let path=e.path();
                    let rel=path.strip_prefix(root).unwrap().to_path_buf();
                    if e.file_type().unwrap().is_dir(){out.insert(rel,None);walk(root,&path,out);}
                    else{out.insert(rel,Some((fs::read(&path).unwrap(),fs::metadata(&path).unwrap().modified().unwrap())));}
                }
            }
            let mut out=Snapshot::new();walk(root,root,&mut out);out
        }
        let (_sender,cancel)=watch::channel(false);
        let git=Git::probe(exe.to_str().unwrap(),cancel.clone()).await.unwrap();
        for format in ["sha1","sha256"]{
            let root=crate::test_repository::TempDir::new().unwrap();let dir=root.path();
            fixture_git(dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
            fixture_git(dir,&["config","--local","--replace-all","core.autocrlf","false"]);
            fixture_git(dir,&["config","--local","--replace-all","core.ignorecase","false"]);
            fixture_git(dir,&["config","--local","--replace-all","core.filemode",
                if cfg!(windows){"false"}else{"true"}]);
            fs::create_dir(dir.join("nested")).unwrap();
            let key="nested/-[literal] 中文.txt";let file=dir.join(key);
            let index_bytes=b"old\r\nlast\n";
            fs::write(&file,index_bytes).unwrap();
            fixture_git(dir,&["--literal-pathspecs","add","--",key]);
            let ctx=git.open(dir.to_str().unwrap(),true,cancel.clone()).await.unwrap();
            let cap=git.capture_staged(&ctx,&ctx.repo.tree_id,cancel.clone()).await.unwrap();
            let live_bytes=b"new\r\nlast";
            fs::write(&file,live_bytes).unwrap();
            let before=snapshot(dir);
            let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
            let comparison=git.observe_worktree_raw_comparison(&ctx,&cap,candidate,cancel.clone()).await.unwrap();
            let RawWorktreeComparison::Text(pair)=comparison else{panic!("expected raw byte pair")};
            assert!(matches!(&pair.candidate.index_blob,selection::Blob::Regular{mode:0o100644,bytes}
                if bytes.as_slice()==index_bytes.as_slice()));
            assert!(matches!(&pair.live.body,Body::Regular{bytes,..} if bytes.as_slice()==live_bytes.as_slice()));
            assert!(if cfg!(windows){matches!(pair.mode,RawModeEvidence::WindowsByteOnly)}
                else{matches!(pair.mode,RawModeEvidence::VerifiedUnix)});
            let preview = git.preview_worktree_pair(&ctx, &cap, pair, cancel.clone()).await.unwrap();
            let page = preview.page(0, 4).unwrap();
            assert_eq!(page.len(), 4);
            assert_eq!(page[0].display_text.as_deref(), Some("old"));
            assert_eq!(page[2].display_text.as_deref(), Some("new"));
            assert_eq!(page[3].ending, selection::LineEnding::NoFinalNewline);
            assert_eq!(snapshot(dir), before);

            let candidate = git.observe_worktree_candidate_attributes(&ctx, &cap, key.as_bytes(), cancel.clone()).await.unwrap();
            let comparison = git.observe_worktree_raw_comparison(&ctx, &cap, candidate, cancel.clone()).await.unwrap();
            let RawWorktreeComparison::Text(stale_pair) = comparison else { panic!("expected raw byte pair") };
            fs::write(&file, index_bytes).unwrap();
            assert!(matches!(
                git.preview_worktree_pair(&ctx, &cap, stale_pair, cancel.clone()).await,
                Err(f) if f.code == ErrorCode::StaleContext as i32
            ));
            let before=snapshot(dir);
            let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
            assert!(matches!(git.observe_worktree_raw_comparison(&ctx,&cap,candidate,cancel.clone()).await.unwrap(),
                RawWorktreeComparison::EqualBytes(_)));
            assert_eq!(snapshot(dir),before);

            for (payload,reason) in [(b"binary\0value".to_vec(),RawMetadataReason::Binary),
                (vec![b'x';64*1024+1],RawMetadataReason::OversizedLines)]{
                fs::write(&file,&payload).unwrap();let before=snapshot(dir);
                let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
                assert!(matches!(git.observe_worktree_raw_comparison(&ctx,&cap,candidate,cancel.clone()).await.unwrap(),
                    RawWorktreeComparison::MetadataOnly(r) if r==reason));
                assert_eq!(snapshot(dir),before);
            }
            fs::remove_file(&file).unwrap();let before=snapshot(dir);
            let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
            assert!(matches!(git.observe_worktree_raw_comparison(&ctx,&cap,candidate,cancel.clone()).await.unwrap(),
                RawWorktreeComparison::MetadataOnly(RawMetadataReason::MissingOrUnresolved)));
            assert_eq!(snapshot(dir),before);

            fs::write(&file,b"").unwrap();let before=snapshot(dir);
            let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
            assert!(matches!(git.observe_worktree_raw_comparison(&ctx,&cap,candidate,cancel.clone()).await.unwrap(),
                RawWorktreeComparison::Text(pair) if matches!(&pair.live.body,Body::Regular{bytes,..} if bytes.is_empty())));
            assert_eq!(snapshot(dir),before);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file,fs::Permissions::from_mode(0o755)).unwrap();
                let before=snapshot(dir);
                let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
                assert!(matches!(git.observe_worktree_raw_comparison(&ctx,&cap,candidate,cancel.clone()).await.unwrap(),
                    RawWorktreeComparison::MetadataOnly(RawMetadataReason::Mode)));
                assert_eq!(snapshot(dir),before);
                assert_eq!(fs::metadata(&file).unwrap().permissions().mode()&0o7777,0o755);
                fs::set_permissions(&file,fs::Permissions::from_mode(0o644)).unwrap();
            }
            // The checked source config must still be the same before
            // acquiring the live file; failed evidence cannot be reused.
            let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
            let path=dir.join(".git/config");let mut config=fs::read(&path).unwrap();
            config.extend_from_slice(b"\n[core]\n autocrlf = true\n");fs::write(&path,&config).unwrap();
            let before=snapshot(dir);
            assert!(matches!(git.observe_worktree_raw_comparison(&ctx,&cap,candidate,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(snapshot(dir),before);
        }
    }

    #[tokio::test]
    async fn worktree_candidate_attributes_bind_absence_and_private_members(){
        use std::{collections::BTreeMap,fs,process::Command as FixtureCommand,time::SystemTime};
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"}))
            .find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let fixture_git=|root:&Path,args:&[&str]|{
            let mut cmd=FixtureCommand::new(&exe);
            for (k,_) in std::env::vars_os(){
                if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}
            }
            assert!(cmd.current_dir(root).args(["-c","maintenance.auto=false","-c","gc.auto=0"])
                .env("GIT_CONFIG_NOSYSTEM","1")
                .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
                .env("GIT_ATTR_NOSYSTEM","1").env("GIT_OPTIONAL_LOCKS","0")
                .args(args).output().unwrap().status.success());
        };
        type Snapshot=BTreeMap<PathBuf,Option<(Vec<u8>,SystemTime)>>;
        fn snapshot(root:&Path)->Snapshot{
            fn walk(root:&Path,dir:&Path,out:&mut Snapshot){
                for e in fs::read_dir(dir).unwrap(){
                    let e=e.unwrap();let path=e.path();
                    let rel=path.strip_prefix(root).unwrap().to_path_buf();
                    if e.file_type().unwrap().is_dir(){out.insert(rel,None);walk(root,&path,out);}
                    else{out.insert(rel,Some((fs::read(&path).unwrap(),fs::metadata(&path).unwrap().modified().unwrap())));}
                }
            }
            let mut out=Snapshot::new();walk(root,root,&mut out);out
        }
        let (_sender,cancel)=watch::channel(false);
        let git=Git::probe(exe.to_str().unwrap(),cancel.clone()).await.unwrap();
        for format in ["sha1","sha256"]{
            let temp=crate::test_repository::TempDir::new().unwrap();let dir=temp.path();
            fixture_git(dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
            fixture_git(dir,&["config","--local","--replace-all","core.autocrlf","false"]);
            fixture_git(dir,&["config","--local","--replace-all","core.ignorecase","false"]);
            fs::create_dir(dir.join("nested")).unwrap();
            let key="nested/-[literal] 中文.txt";
            let root_attr=dir.join(".gitattributes");
            let nested_attr=dir.join("nested/.gitattributes");
            fs::write(dir.join(key),b"index bytes\n").unwrap();
            fs::write(&root_attr,b"*.txt diff\n").unwrap();
            fs::write(&nested_attr,b"*.other text\n").unwrap();
            fixture_git(dir,&["--literal-pathspecs","add","--",key,".gitattributes","nested/.gitattributes"]);
            // No live attrs: native Git may fall back to the private index.
            fs::remove_file(&root_attr).unwrap();fs::remove_file(&nested_attr).unwrap();
            fs::write(dir.join(key),b"live target is deliberately different\n").unwrap();
            let ctx=git.open(dir.to_str().unwrap(),true,cancel.clone()).await.unwrap();
            let cap=git.capture_staged(&ctx,&ctx.repo.tree_id,cancel.clone()).await.unwrap();
            let before=snapshot(dir);
            let candidate=git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.unwrap();
            assert_eq!(candidate.key.as_slice(),key.as_bytes());
            assert_eq!(candidate.snapshot_id,cap.list.snapshot_id);
            assert_eq!(candidate.identity,cap.identity);
            assert!(matches!(&candidate.index_blob,selection::Blob::Regular{mode:0o100644,bytes}
                if bytes==b"index bytes\n"));
            candidate.config.0.recheck(&cancel).unwrap();candidate.attributes.recheck(&cancel).unwrap();
            assert_eq!(snapshot(dir),before);
            // A tampered private index cannot be accepted as the previous
            // capture merely because the source digest remains unchanged.
            let private_index=cap.scratch.path().join("index");
            let private_bytes=fs::read(&private_index).unwrap();
            let mut changed_private=private_bytes.clone();changed_private[0]^=1;
            fs::write(&private_index,&changed_private).unwrap();
            assert!(matches!(git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(snapshot(dir),before);fs::write(&private_index,&private_bytes).unwrap();
            for relative in [".gitattributes","nested/.gitattributes",".git/info/attributes"]{
                let path=dir.join(relative);fs::create_dir_all(path.parent().unwrap()).unwrap();
                let before_restore=snapshot(dir);
                fs::write(&path,b"* text eol=lf\n").unwrap();let changed=snapshot(dir);
                assert!(matches!(git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await,
                    Err(f) if f.code==ErrorCode::Unsupported as i32));
                assert!(candidate.attributes.recheck(&cancel).is_err());
                assert_eq!(snapshot(dir),changed);fs::remove_file(path).unwrap();
                assert_eq!(snapshot(dir),before_restore);
            }
            // Change only the disposable fixture's index. Even with live
            // files absent, a staged conversion rule defeats this subset.
            fs::write(&root_attr,b"*.txt text eol=lf\n").unwrap();
            fixture_git(dir,&["--literal-pathspecs","add","--",".gitattributes"]);fs::remove_file(&root_attr).unwrap();
            let changed_cap=git.capture_staged(&ctx,&ctx.repo.tree_id,cancel.clone()).await.unwrap();
            let changed=snapshot(dir);
            assert!(matches!(git.observe_worktree_candidate_attributes(&ctx,&changed_cap,key.as_bytes(),cancel.clone()).await,
                Err(f) if f.code==ErrorCode::Unsupported as i32));
            assert_eq!(snapshot(dir),changed);
            assert!(git.observe_worktree_candidate_attributes(&ctx,&cap,key.as_bytes(),cancel.clone()).await.is_err());
            // Nonzero flags and oversized staged attribute blobs are not
            // evidence for an ordinary, bounded index attribute source.
            fs::write(&root_attr,b"*.txt diff\n").unwrap();
            fixture_git(dir,&["--literal-pathspecs","add","--",".gitattributes"]);
            fixture_git(dir,&["update-index","--skip-worktree","--",".gitattributes"]);fs::remove_file(&root_attr).unwrap();
            let flagged=git.capture_staged(&ctx,&ctx.repo.tree_id,cancel.clone()).await.unwrap();
            let before=snapshot(dir);
            assert!(git.observe_worktree_candidate_attributes(&ctx,&flagged,key.as_bytes(),cancel.clone()).await.is_err());
            assert_eq!(snapshot(dir),before);
            fixture_git(dir,&["update-index","--no-skip-worktree","--",".gitattributes"]);
            fs::write(&root_attr,vec![b'#';crate::worktree_policy::MAX_ATTR_BYTES+1]).unwrap();
            fixture_git(dir,&["--literal-pathspecs","add","--",".gitattributes"]);fs::remove_file(&root_attr).unwrap();
            let big=git.capture_staged(&ctx,&ctx.repo.tree_id,cancel.clone()).await.unwrap();
            let before=snapshot(dir);
            assert!(matches!(git.observe_worktree_candidate_attributes(&ctx,&big,key.as_bytes(),cancel.clone()).await,
                Err(f) if f.code==ErrorCode::ResourceLimit as i32));
            assert_eq!(snapshot(dir),before);
        }
    }

    #[tokio::test]
    async fn local_config_policy_uses_fixed_stdin_bounded_and_rechecks(){
        use crate::worktree_capture::LocalConfigObservation;
        use std::{fs,process::Command as FixtureCommand};
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"}))
            .find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let (_sender,cancel)=watch::channel(false);
        let git=Git::probe(exe.to_str().unwrap(),cancel.clone()).await.unwrap();
        for format in ["sha1","sha256"]{
            let temp=crate::test_repository::TempDir::new().unwrap();
            let root=temp.path().canonicalize().unwrap();
            let source=root.join("source");fs::create_dir(&source).unwrap();
            let mut cmd=FixtureCommand::new(&exe);
            for (k,_) in std::env::vars_os(){
                if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}
            }
            assert!(cmd.current_dir(&source)
                .env("GIT_CONFIG_NOSYSTEM","1")
                .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
                .args(["init","-q","--template=","-b","main",&format!("--object-format={format}")])
                .output().unwrap().status.success());
            for key in ["core.autocrlf", "core.ignorecase"] {
                let mut cmd=FixtureCommand::new(&exe);
                for (k,_) in std::env::vars_os(){
                    if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}
                }
                assert!(cmd.current_dir(&source)
                    .env("GIT_CONFIG_NOSYSTEM","1")
                    .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
                    .args(["config","--local","--replace-all",key,"false"])
                    .output().unwrap().status.success());
            }
            let metadata=source.join(".git");let config=metadata.join("config");
            let scratch=cache_lease::Cache::new(&root).unwrap();
            let scratch_names=|| -> Vec<_> {
                let mut names=fs::read_dir(scratch.path()).unwrap().map(|e|e.unwrap().file_name()).collect::<Vec<_>>();
                names.sort();names
            };
            let private_before=scratch_names();
            // Rewrite only the disposable fixture, before each independent
            // observation. Never load the mutated source config via Git.
            let valid=fs::read(&config).unwrap();
            let before=fs::metadata(&config).unwrap().modified().unwrap();
            let observation=LocalConfigObservation::capture(&metadata,&metadata,&cancel).unwrap();
            let checked=git.check_observed_local_config(&scratch,observation,cancel.clone()).await.unwrap();
            checked.0.recheck(&cancel).unwrap();
            assert_eq!(fs::read(&config).unwrap(),valid);
            assert_eq!(fs::metadata(&config).unwrap().modified().unwrap(),before);
            // An include target containing invalid syntax would make Git
            // config fail if loaded. The policy rejects the preserved
            // include directive, not a source discovery attempt.
            let poison=source.join("poison.cfg");fs::write(&poison,b"[broken section\n").unwrap();
            let mut with_include=valid.clone();
            let include=poison.to_str().unwrap().replace('\\',"/");
            assert!(!include.contains('"'));
            with_include.extend_from_slice(format!("\n[include]\n path = \"{include}\"\n").as_bytes());
            for bad in [with_include,
                b"[core]\n autocrlf = false\0true\n".to_vec(),
                b"[core]\n autocrlf = false\n autocrlf = false\n".to_vec(),
                b"[core]\n autocrlf = false\n bareflag\n".to_vec(),
                b"[core]\n autocrlf = false\n ignoreCase = true\n".to_vec(),
                b"[core]\n autocrlf = false\n[filter \"fixture\"]\n clean = forbidden\n".to_vec(),
                b"[core\n invalid".to_vec()]{
                fs::write(&config,&bad).unwrap();
                let before=fs::metadata(&config).unwrap().modified().unwrap();
                let observation=LocalConfigObservation::capture(&metadata,&metadata,&cancel).unwrap();
                assert!(matches!(git.check_observed_local_config(&scratch,observation,cancel.clone()).await,
                    Err(f) if [ErrorCode::Unsupported as i32,ErrorCode::GitFailed as i32].contains(&f.code)));
                assert_eq!(fs::read(&config).unwrap(),bad);
                assert_eq!(fs::metadata(&config).unwrap().modified().unwrap(),before);
            }
            // Under 64 KiB input, but over 64 KiB expanded key/value output.
            let mut amplified=valid.clone();
            amplified.extend_from_slice(format!("[remote \"{}\"]\n","x".repeat(500)).as_bytes());
            amplified.extend_from_slice(b" url=x\n".repeat(180).as_slice());
            assert!(amplified.len()<crate::worktree_policy::MAX_CONFIG_BYTES);
            fs::write(&config,&amplified).unwrap();
            let observation=LocalConfigObservation::capture(&metadata,&metadata,&cancel).unwrap();
            assert!(matches!(git.check_observed_local_config(&scratch,observation,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::ResourceLimit as i32));
            assert_eq!(fs::read(&config).unwrap(),amplified);
            fs::write(&config,&valid).unwrap();
            let observation=LocalConfigObservation::capture(&metadata,&metadata,&cancel).unwrap();
            fs::write(&config,b"[core]\n autocrlf = true\n").unwrap();
            let changed=fs::read(&config).unwrap();
            assert!(matches!(git.check_observed_local_config(&scratch,observation,cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(fs::read(&config).unwrap(),changed);
            assert_eq!(fs::read(&poison).unwrap(),b"[broken section\n");
            fs::write(&config,&valid).unwrap();
            let observation=LocalConfigObservation::capture(&metadata,&metadata,&cancel).unwrap();
            let (_cancel_sender,already_canceled)=watch::channel(true);
            assert!(matches!(git.check_observed_local_config(&scratch,observation,already_canceled).await,
                Err(f) if f.code==ErrorCode::Canceled as i32));
            assert_eq!(fs::read(&config).unwrap(),valid);
            assert_eq!(scratch_names(),private_before);
        }
    }

    #[tokio::test]
    async fn staged_member_candidate_is_bounded_exact_and_snapshot_bound(){
        use std::{collections::BTreeMap,fs,process::Command as FixtureCommand,time::SystemTime};
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"}))
            .find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        // This helper never takes a real repository from the user. All Git
        // writes below target a separately allocated disposable test root.
        let fixture_git=|root:&Path,args:&[&str]|{
            let mut cmd=FixtureCommand::new(&exe);
            for (k,_) in std::env::vars_os(){
                if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}
            }
            let output=cmd.current_dir(root).args(["-c","maintenance.auto=false","-c","gc.auto=0"])
                .args(args).env("GIT_CONFIG_NOSYSTEM","1")
                .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
                .env("GIT_ATTR_NOSYSTEM","1").env("GIT_OPTIONAL_LOCKS","0")
                .output().unwrap();
            assert!(output.status.success(),"fixture setup failed");
        };
        type Snapshot=BTreeMap<PathBuf,Option<(Vec<u8>,SystemTime)>>;
        fn snapshot(root:&Path)->Snapshot{
            fn walk(root:&Path,dir:&Path,out:&mut Snapshot){
                for item in fs::read_dir(dir).unwrap(){
                    let item=item.unwrap();let path=item.path();
                    let rel=path.strip_prefix(root).unwrap().to_path_buf();
                    if item.file_type().unwrap().is_dir(){out.insert(rel,None);walk(root,&path,out);}
                    else{out.insert(rel,Some((fs::read(&path).unwrap(),fs::metadata(&path).unwrap().modified().unwrap())));}
                }
            }
            let mut out=Snapshot::new();walk(root,root,&mut out);out
        }
        let (_sender,cancel)=watch::channel(false);
        let git=Git::probe(exe.to_str().unwrap(),cancel.clone()).await.unwrap();
        for format in ["sha1","sha256"]{
            let root=crate::test_repository::TempDir::new().unwrap();let dir=root.path();
            fixture_git(dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
            fixture_git(dir,&["config","core.autocrlf","false"]);
            fs::write(dir.join("committed"), b"committed index bytes\n").unwrap();
            fixture_git(dir, &["add", "--", "committed"]);
            fixture_git(dir, &["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"]);
            fs::write(dir.join("committed"), b"unstaged only\n").unwrap();
            fs::write(dir.join("untracked"), b"untracked\n").unwrap();
            let name="-[literal] 中文.txt";
            for key in [name,"empty","assume","skip","intent"]{
                fs::write(dir.join(key),if key=="empty"{b"".as_slice()}else{b"staged bytes\n".as_slice()}).unwrap();
            }
            fixture_git(dir,&["--literal-pathspecs","add","--",name,"empty","assume","skip"]);
            fixture_git(dir,&["add","-N","--","intent"]);
            fixture_git(dir,&["update-index","--assume-unchanged","--","assume"]);
            fixture_git(dir,&["update-index","--skip-worktree","--","skip"]);
            let index=dir.join(".git/index");let original=fs::read(&index).unwrap();
            fixture_git(dir,&["--literal-pathspecs","update-index","--force-remove","--",name]);
            let removed=fs::read(&index).unwrap();assert_ne!(original,removed);
            fs::write(&index,&original).unwrap();
            // Never run a fixture-side Git command that can interpret the
            // live worktree after installing this hostile filter.
            fs::write(dir.join(name),b"LIVE SECRET\n").unwrap();
            fs::write(dir.join(".gitattributes"),b"* filter=forbidden\n").unwrap();
            fixture_git(dir,&["config","filter.forbidden.clean","echo unexpected > forbidden-filter-ran"]);
            fixture_git(dir,&["config","filter.forbidden.required","true"]);
            let before=snapshot(dir);
            let ctx=git.open(dir.to_str().unwrap(),true,cancel.clone()).await.unwrap();
            let mut cap=git.capture_staged(&ctx,&ctx.repo.tree_id,cancel.clone()).await.unwrap();
            assert!(cap.list.files.iter().all(|row| row.path_key != b"committed"));
            let private_before = cap.scratch.fixture_snapshot();
            let inventory = Box::pin(git.observe_tracked_inventory(&ctx, &cap, cancel.clone()))
                .await.unwrap();
            assert_eq!(inventory.snapshot_id, cap.list.snapshot_id);
            let keys = inventory.candidates.iter().map(|entry| entry.key.as_slice()).collect::<Vec<_>>();
            assert_eq!(keys, [name.as_bytes(), b"committed", b"empty"]);
            let private_member = inventory.candidates.iter().find(|entry| entry.key == b"committed").unwrap();
            assert_eq!(private_member.member.mode, 0o100644);
            assert_eq!(private_member.member.oid.len(), if format == "sha1" { 40 } else { 64 });
            assert_eq!(cap.scratch.fixture_snapshot(), private_before);
            assert_eq!(snapshot(dir), before);
            assert!(!dir.join("forbidden-filter-ran").exists());

            let private_index = cap.scratch.path().join("index");
            fs::write(&private_index, &removed).unwrap();
            assert!(matches!(
                Box::pin(git.observe_tracked_inventory(&ctx, &cap, cancel.clone())).await,
                Err(f) if f.code == ErrorCode::StaleContext as i32
            ));
            fs::write(&private_index, &original).unwrap();
            assert_eq!(snapshot(dir), before);
            assert!(matches!(git.observe_staged_member(&ctx,&cap,name.as_bytes(),cancel.clone()).await,
                Ok(selection::Blob::Regular{mode:0o100644,bytes}) if bytes==b"staged bytes\n"));
            assert!(matches!(git.observe_staged_member(&ctx,&cap,b"empty",cancel.clone()).await,
                Ok(selection::Blob::Regular{mode:0o100644,bytes}) if bytes.is_empty()));
            for key in [b"assume".as_slice(),b"skip",b"intent",b"absent",b"../.git/index",b":(glob)*",b"bad\\path",b"\xff"]{
                assert!(matches!(git.observe_staged_member(&ctx,&cap,key,cancel.clone()).await,
                    Err(f) if f.code==ErrorCode::Unsupported as i32));
            }
            // A mismatched row from the same capture must not substitute a
            // different valid blob ID for the exact private member.
            let empty_oid=cap.list.files.iter().find(|r|r.path_key==b"empty").unwrap().new_oid.clone();
            let row=cap.list.files.iter_mut().find(|r|r.path_key==name.as_bytes()).unwrap();
            let actual=std::mem::replace(&mut row.new_oid,empty_oid);
            assert!(matches!(git.observe_staged_member(&ctx,&cap,name.as_bytes(),cancel.clone()).await,
                Err(f) if f.code==ErrorCode::Unsupported as i32));
            cap.list.files.iter_mut().find(|r|r.path_key==name.as_bytes()).unwrap().new_oid=actual;
            assert_eq!(snapshot(dir),before);
            assert!(!dir.join("forbidden-filter-ran").exists());
            let lock=dir.join(".git/index.lock");fs::write(&lock,b"fixture lock").unwrap();
            let locked=snapshot(dir);
            assert!(matches!(git.observe_staged_member(&ctx,&cap,name.as_bytes(),cancel.clone()).await,
                Err(f) if f.code==ErrorCode::Busy as i32));
            assert_eq!(snapshot(dir),locked);fs::remove_file(lock).unwrap();
            // Replace only disposable fixture bytes, not by invoking Git.
            fs::write(&index,&removed).unwrap();
            let changed=snapshot(dir);
            assert!(matches!(
                Box::pin(git.observe_tracked_inventory(&ctx, &cap, cancel.clone())).await,
                Err(f) if f.code == ErrorCode::StaleContext as i32
            ));
            assert!(matches!(git.observe_staged_member(&ctx,&cap,name.as_bytes(),cancel.clone()).await,
                Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert_eq!(snapshot(dir),changed);assert!(!dir.join("forbidden-filter-ran").exists());
        }
    }
}
