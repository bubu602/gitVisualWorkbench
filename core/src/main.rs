use gitdock_core::{framing, git::{self, Context, Git, WorkspaceRead}, pb::{
    request::Action, response::Result as Reply, CancelAccepted, ErrorCode, HelloResult,
    Request, Response,
}};
use prost::Message;
use tokio::{io, sync::{mpsc, watch}, task::JoinHandle};

use gitdock_core::owned_first::{Session as OwnedSession,StageSession,BranchSession,NavSession,NavProgressObserver,RevertSession,ReplaySession,OrdinaryFirstSession,OrdinaryBornSession};

use gitdock_core::owned_remote::Session as OwnedRemoteSession;

const MAJOR: u32 = 1;
enum Update { None, Git(Git), Repository(Context), Workspace(Option<WorkspaceRead>), Owned(Option<OwnedSession>), Stage(Option<StageSession>), OwnedRemote(Option<OwnedRemoteSession>), OwnedBranch(Option<BranchSession>), Nav(Option<NavSession>), Revert(Option<Box<RevertSession>>), Replay(Option<Box<ReplaySession>>), OrdinaryFirst(Option<Box<OrdinaryFirstSession>>), OrdinaryBorn(Option<Box<OrdinaryBornSession>>) }
struct Completion { response: Response, update: Update }
struct Active { id: u64, mutation: bool, nav_progress:Option<NavProgressObserver>, private_clone_preflight:Option<(u64,String,String)>, scoped_read_selection: bool, retire_untrack_on_cancel:bool, retire_restore_on_cancel:bool, retire_unstage_on_cancel:bool, retire_stage_on_cancel:bool, retire_clean_on_cancel:bool, retire_file_delete_on_cancel:bool, retire_conflict_index_on_cancel:bool, retire_lines_on_cancel:bool, cancel: watch::Sender<bool>, worker: JoinHandle<Completion> }

// Cancellation acknowledges a request to stop, not a rollback. A bounded
// explicit mutation may already have published or allocated durable output.
// Return its actual terminal outcome without restoring a consumed capability.
// All ordinary query/preview cancellations keep the original suppression.
use gitdock_core::pb::audited_unborn_operation::Action as AuditedUnbornAction;
fn audited_unborn_action(a:Option<&Action>)->Option<&AuditedUnbornAction>{match a{Some(Action::AuditedUnbornOperation(q)) if q.explicitly_preserve_fixed_commit_msg=>q.action.as_ref(),_=>None}}
fn audited_unborn_mutation(q:&gitdock_core::pb::AuditedUnbornOperation)->bool{
    if !q.explicitly_preserve_fixed_commit_msg{return false;}match q.action.as_ref(){
        Some(AuditedUnbornAction::StageBackup(v)|AuditedUnbornAction::UnstageBackup(v))=>v.explicitly_create_backup&&v.explicitly_recheck_selected,
        Some(AuditedUnbornAction::StageConfirm(v)|AuditedUnbornAction::UnstageConfirm(v))=>v.explicitly_confirmed&&v.explicitly_recheck_selected,
        Some(AuditedUnbornAction::IgnorePrepare(v))=>v.explicitly_approve_vault&&v.missing_shared_only,
        Some(AuditedUnbornAction::IgnoreConfirm(v))=>v.explicitly_confirmed&&v.missing_shared_only,_=>false}
}
fn mutation_outcome_required(action:Option<&Action>)->bool{
    match action {
        Some(Action::OrdinaryUntrackBackup(q))=>q.explicitly_create_backup,
        Some(Action::OrdinaryUntrackConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryRestoreBackup(q))=>q.explicitly_create_backup&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryRestoreConfirm(q))=>q.explicitly_confirmed&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryUnstageBackup(q))=>q.explicitly_create_backup&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryConflictIndexBackup(q))=>q.explicitly_create_backup,
        Some(Action::RebaseAbortDraftBackup(q))=>q.explicitly_create_backup,
        Some(Action::OrdinaryManualConflictBackup(q))=>q.explicitly_create_backup,
        Some(Action::OrdinaryManualConflictConfirm(q))=>q.explicitly_confirmed&&q.explicitly_recheck_selected&&q.explicitly_publish_new_blob,
        Some(Action::OrdinaryConflictIndexConfirm(q))=>q.explicitly_confirmed&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryUnstageConfirm(q))=>q.explicitly_confirmed&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryUnstageLinesBackup(q))=>q.explicitly_create_backup&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryUnstageLinesConfirm(q))=>q.explicitly_confirmed&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryCleanBackup(q))=>q.explicitly_create_backup,
        Some(Action::OrdinaryFileDeleteBackup(q))=>q.explicitly_create_backup,
        Some(Action::OrdinaryMoveBackup(q))=>q.explicitly_create_backup,
        Some(Action::OrdinaryFileDeleteCancel(q))=>q.explicitly_cancel,
        Some(Action::OrdinaryCleanCancel(q))=>q.explicitly_cancel,
        Some(Action::UnbornUnstageBackup(q))|Some(Action::UnbornStageBackup(q))|Some(Action::OrdinaryStagePublicationBackup(q))=>q.explicitly_create_backup&&q.explicitly_recheck_selected,
        Some(Action::UnbornUnstageConfirm(q))|Some(Action::UnbornStageConfirm(q))|Some(Action::OrdinaryStagePublicationConfirm(q))=>q.explicitly_confirmed&&q.explicitly_recheck_selected,
        Some(Action::OrdinaryRenameBackup(q))=>q.explicitly_selected,
        Some(Action::OrdinaryRenamePrepare(q))=>q.explicit_backup_and_vault&&q.ref_only,
        Some(Action::OrdinaryRenameConfirm(q))=>q.explicitly_confirmed!=q.explicitly_declined,
        Some(Action::OrdinaryDeleteBackup(q))=>q.explicitly_selected&&q.local_only,
        Some(Action::OrdinaryDeletePrepare(q))=>q.explicit_backup_and_vault&&q.local_only,
        Some(Action::OrdinaryDeleteConfirm(q))=>q.explicitly_confirmed&&q.local_only,
        Some(Action::AuditedUnbornOperation(q))=>audited_unborn_mutation(q),
        Some(Action::OrdinaryIgnoreCreatePrepare(q))=>q.explicitly_approve_vault&&q.missing_shared_only,
        Some(Action::OrdinaryIgnoreCreateConfirm(q))=>q.explicitly_confirmed&&q.missing_shared_only,
        Some(Action::OrdinarySameTipSwitchBackup(q))=>q.explicitly_selected&&q.same_tip_only,
        Some(Action::OrdinaryTagDetachPrepare(q))=>q.explicit_backup_and_vault&&q.explicitly_same_commit_detach,
        Some(Action::OrdinaryTagDetachConfirm(q))=>q.explicitly_confirmed&&q.explicitly_same_commit_detach,
        Some(Action::OrdinarySameTipSwitchPrepare(q))=>q.explicit_backup_and_vault&&q.same_tip_only,
        Some(Action::OrdinarySameTipSwitchConfirm(q))=>q.explicitly_confirmed&&q.same_tip_only,
        Some(Action::OrdinaryDetachedBackup(q))=>q.explicitly_selected,
        Some(Action::OrdinaryDetachedPrepare(q))=>q.explicit_backup_and_vault&&q.attach_only,
        Some(Action::OrdinaryDetachedConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryBranchPrepare(q))|Some(Action::OrdinaryLightweightTagPrepare(q))=>q.explicit_backup_and_vault&&q.create_only,
        Some(Action::OrdinaryBranchConfirm(q))|Some(Action::OrdinaryLightweightTagConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryNotePrepare(q))=>q.explicitly_first_default_note&&q.explicit_backup_and_vault,
        Some(Action::OrdinaryNoteConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryAnnotatedTagPrepare(q))=>q.explicitly_first_unsigned_annotated_tag&&q.explicit_backup_and_vault,
        Some(Action::OrdinaryAnnotatedTagConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryHistoricalBranchPrepare(q))=>q.explicitly_selected_reflog&&q.explicit_backup_and_vault,
        Some(Action::OrdinaryHistoricalBranchConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryFirstPlan(q))=>q.explicitly_review&&q.explicitly_private_backup,
        Some(Action::OrdinaryStashKeepPlan(q))=>q.explicitly_keep_index&&q.explicitly_private_backup&&q.explicitly_first_stash&&q.explicitly_staged_only&&!q.include_untracked,
        Some(Action::OrdinaryStashKeepConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryAmendPlan(q))=>q.explicitly_rewrite_message&&q.explicitly_private_backup&&q.explicitly_preserve_live&&q.explicitly_preserve_index&&q.explicitly_not_shared,
        Some(Action::OrdinaryAmendConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryBornFourPlan(q))=>q.explicitly_preserve_fourth&&q.plan.as_ref().is_some_and(|p|p.explicitly_all_staged_changes&&p.explicitly_private_backup&&p.explicitly_preserve_live),
        Some(Action::OrdinaryBornFourConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryBornPlan(q))=>q.explicitly_all_staged_changes&&q.explicitly_private_backup&&q.explicitly_preserve_live,
        Some(Action::OrdinaryBornConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryFirstConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryFirstMultiPlan(q))=>q.explicitly_all_staged&&q.explicitly_private_backup&&q.explicitly_preserve_live,
        Some(Action::OrdinaryFirstHookPlan(q))=>q.explicitly_run_audited_commit_msg&&q.scope.as_ref().is_some_and(|s|s.explicitly_all_staged&&s.explicitly_private_backup&&s.explicitly_preserve_live&&s.explicitly_preserve_fourth),
        Some(Action::OrdinaryFirstHookConfirm(q))=>q.explicitly_run_audited_commit_msg&&q.confirmation.as_ref().is_some_and(|s|s.explicitly_confirmed),
        Some(Action::OrdinaryFirstFourPlan(q))=>q.explicitly_all_staged&&q.explicitly_private_backup&&q.explicitly_preserve_live&&q.explicitly_preserve_fourth,
        Some(Action::OrdinaryFirstFourConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryFirstMultiConfirm(q))=>q.explicitly_confirmed,
        Some(Action::StorageStaticExport(q))=>q.explicitly_publish_local,
        Some(Action::StoragePackPublish(q))=>q.explicitly_publish_local,
        Some(Action::StorageStreamPublish(q))=>q.explicitly_publish_local,
        Some(Action::PatchInput(q))=>q.explicitly_publish_split,
        Some(Action::DurableBackupExport(q))=>q.explicitly_selected,
        Some(Action::DurableRestoreTarget(q))=>q.execute&&q.explicitly_selected,
        Some(Action::LiveFetchPublishPrepare(q))=>q.explicitly_review,
        Some(Action::ControlledImportPrepare(q))=>q.explicitly_review&&q.explicitly_approve_vault,
        Some(Action::ControlledImportConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryReceiverImportPrepare(q))=>q.explicitly_review&&q.explicitly_approve_vault,
        Some(Action::OrdinaryReceiverImportConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryLocalPublishPrepare(q))=>q.explicitly_review&&q.explicitly_approve_vault,
        Some(Action::OrdinaryLocalPublishConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OrdinaryTrackingPrepare(q))=>q.explicitly_review&&q.explicitly_approve_vault,
        Some(Action::OrdinaryTrackingConfirm(q))=>q.explicitly_confirmed,
        Some(Action::LiveFetchPublishConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OwnedFirstConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OwnedChangeConfirm(q))=>q.explicitly_confirmed&&!q.recover_only,
        Some(Action::OwnedBranchConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OwnedTagConfirm(q)|Action::OwnedSwitchConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OwnedRevertConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OwnedReplayConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OwnedRemoteConfirm(q))=>q.explicitly_confirmed,
        Some(Action::OwnedUpstreamConfirm(q))=>q.explicitly_confirmed,
        _=>false,
    }
}
fn canceled_completion_response(mut response:Response,mutation:bool)->Response{
    if !mutation{
        response.result=Some(Reply::Failure(git::failure(ErrorCode::Canceled,"查询已取消")));
    }
    // For mutations retain even a failure's specific message; generic
    // Canceled must never erase a returned published/unknown/partial receipt.
    response
}

fn reply(r: &Request, result: Reply) -> Response {
    Response { request_id: r.request_id, generation: r.generation, result: Some(result) }
}
fn error(r: &Request, code: ErrorCode, message: &str) -> Response {
    reply(r, Reply::Failure(git::failure(code, message)))
}

// Keep the expanding typed object/index dispatcher in a separate poll frame.
// Heap-boxing the selected worker avoids accumulating all native query
// temporaries on the main dispatcher stack in unoptimized builds.
async fn execute_private_objects(action:Action,git:Git,ctx:Context,cancel:git::Cancel)->Result<Reply,gitdock_core::pb::Failure>{
    match action{
        Action::IndexObject(q)=>Box::pin(git.index_object(&ctx,&q,cancel)).await.map(Reply::IndexObject),
        Action::PrivateExport(q)=>Box::pin(git.private_export(&ctx,&q,cancel)).await.map(Reply::PrivateExport),
        Action::TreeConstruct(q)=>Box::pin(git.tree_construct(&ctx,&q,cancel)).await.map(Reply::TreeConstruct),
        Action::CommitConstruct(q)=>Box::pin(git.commit_construct(&ctx,&q,cancel)).await.map(Reply::CommitConstruct),
        Action::TreeIndexDiff(q)=>Box::pin(git.tree_index_diff(&ctx,&q,cancel)).await.map(Reply::TreeIndexDiff),
        Action::ObjectPairDiff(q)=>Box::pin(git.object_pair_diff(&ctx,&q,cancel)).await.map(Reply::ObjectPairDiff),
        _=>Err(git::failure(ErrorCode::InvalidRequest,"未知私有对象查询")),
    }
}

async fn execute(r: Request, git: Option<Git>, ctx: Option<Context>,
    workspace: Option<WorkspaceRead>, owned:Option<OwnedSession>,stage:Option<StageSession>,owned_remote:Option<OwnedRemoteSession>,branch:Option<BranchSession>,nav:Option<NavSession>,revert:Option<Box<RevertSession>>,replay:Option<Box<ReplaySession>>,ordinary_first:Option<Box<OrdinaryFirstSession>>,ordinary_born:Option<Box<OrdinaryBornSession>>,cancel: git::Cancel) -> Completion {
    // Each composed query future lives on the heap, rather than making
    // the dispatcher state inherit the largest Git worker future on its
    // thread stack. This matters most in debug and Windows builds.
    // New owned replay and inverse dispatcher session slots are heap-owned
    // to avoid stack-copying both large transaction modes for ordinary Open.
    let mut update = Update::None;
    let result = match r.action.clone() {
        Some(Action::Hello(h)) if git.is_none() => {
            if h.major != MAJOR {
                Err(git::failure(ErrorCode::Incompatible, "协议主版本不匹配"))
            } else {
                Box::pin(Git::probe(&h.git_executable, cancel)).await.map(|g| {
                    let info = HelloResult { major: MAJOR, git_version: g.version.clone(), read_only: true };
                    update = Update::Git(g);
                    Reply::Hello(info)
                })
            }
        },
        Some(Action::OrdinaryAssociationPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_association_prepare(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryAssociationPlan(p)})
        },
        Some(Action::OrdinaryAssociationRead(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_association_read(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryAssociationObservation(p)})
        },
        Some(Action::SelectedLiveHashPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().selected_live_hash_prepare(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::SelectedLiveHashPlan(p)})
        },
        Some(Action::SelectedLiveHashRead(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().selected_live_hash_read(&mut c,&q,cancel)).await.map(Reply::SelectedLiveHashObservation)
        },
        Some(Action::OrdinaryUpstreamPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_upstream_prepare(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryUpstreamPlan(p)})
        },
        Some(Action::OrdinaryUpstreamRead(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_upstream_read(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryUpstreamObservation(p)})
        },
        Some(Action::SelectedAuthPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().selected_auth_prepare(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::SelectedAuthPlan(p)})
        },
        Some(Action::SelectedAuthRun(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().selected_auth_run(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::SelectedAuthObservation(p)})
        },
        Some(Action::PrivateAuth(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().private_auth(&ctx.unwrap(),&q,cancel)).await.map(Reply::PrivateAuth),
        Some(Action::TransportSecurity(q)) if git.is_some() && ctx.is_some() =>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().transport_security(&mut c,&q,r.request_id,cancel)).await.map(|v|{
                if q.explicitly_observe_ftp_mirror{update=Update::Repository(c);}
                Reply::TransportSecurity(v)
            })
        },
        Some(Action::ConnectionSecurity(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().connection_security(&ctx.unwrap(),&q,cancel)).await.map(Reply::ConnectionSecurity),
        Some(Action::NativeHelp(q)) if git.is_some()&&ctx.is_none()=>Box::pin(git.unwrap().native_help(&q,cancel)).await.map(Reply::NativeHelp),
        Some(Action::Environment(q)) if git.is_some() && ctx.is_none() =>
            Box::pin(git.unwrap().environment(&q, cancel)).await.map(Reply::Environment),
        Some(Action::RepositoryStructure(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().repository_structure(&ctx.unwrap(), &q, cancel)).await.map(Reply::RepositoryStructure),
        Some(Action::InitPreflight(q)) if git.is_some() => Box::pin(git.unwrap().init_preflight(&q, cancel)).await.map(Reply::InitPreflight),
        Some(Action::InitExistingOpen(q)) if git.is_some()=>Box::pin(git.unwrap().open_existing_init(&q,cancel)).await.map(|c|{
            let repo=c.repo.clone();update=Update::Repository(c);Reply::Repository(repo)
        }),
        Some(Action::Open(o)) if git.is_some()&&o.terminal_return.is_some()=>Box::pin(git.unwrap().terminal_return_open(ctx.as_ref(),&o,cancel)).await.map(|c| {
            let repo=c.repo.clone();update=Update::Repository(c);Reply::Repository(repo)
        }),
        Some(Action::Open(o)) if git.is_some() => Box::pin(git.unwrap().open(&o.directory, o.trusted, cancel)).await.map(|c| {
            let repo = c.repo.clone();
            update = Update::Repository(c);
            Reply::Repository(repo)
        }),
        Some(Action::OrdinaryFileKeys(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_file_keys(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryFileKeys),
        Some(Action::OrdinaryFilePlan(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_file_plan(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::OrdinaryFilePlan(v)
            })
        },
        Some(Action::OrdinaryMoveConflictRead(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_move_conflict_read(&mut c,&q,cancel)).await.map(|v|{update=Update::Repository(c);Reply::OrdinaryMoveConflictRead(v)})
        },
        Some(Action::OrdinaryFileRecheck(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_file_recheck(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryFileRecheck),
        Some(Action::OrdinaryStashChoices(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_stash_choices(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryStashChoices),
        Some(Action::Flow10StashPreview(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().flow10_stash_preview(&ctx.unwrap(),&q,cancel)).await.map(Reply::Flow10StashPreview),
        Some(Action::Flow08Review(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().flow08_review(&ctx.unwrap(),&q,cancel)).await.map(Reply::Flow08Review),
        Some(Action::LinkedStagePreview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().linked_stage_preview(&mut c,&q,r.request_id,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::LinkedStagePreview(v)
            })
        },
        Some(Action::LinkedStageGuard(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().linked_stage_guard(&ctx.unwrap(),&q,cancel)).await.map(Reply::LinkedStageGuard),
        Some(Action::OrdinaryUnstageLinesPreview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_unstage_lines_preview(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::OrdinaryUnstageLinesPreview(v)
            })
        },
        Some(Action::OrdinaryUnstageLinesBuild(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_unstage_lines_build(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUnstageLinesBuild),
        Some(Action::OrdinaryUnstageLinesBackup(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_unstage_lines_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUnstageLinesBackup),
        Some(Action::OrdinaryUnstageLinesConfirm(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_unstage_lines_confirm(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUnstageLinesConfirm),
        Some(Action::OrdinaryUnstageLinesStatus(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_unstage_lines_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUnstageLinesStatus),
        Some(Action::OrdinaryUnstageReview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_unstage_review(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::OrdinaryUnstageReview(v)
            })
        },
        Some(Action::OrdinaryUnstageBackup(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_unstage_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUnstageBackup),
        Some(Action::OrdinaryConflictIndexReview(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_conflict_index_review(&mut c,&q,cancel)).await.map(|v|{update=Update::Repository(c);Reply::OrdinaryConflictIndexReview(v)})},
        Some(Action::OrdinaryConflictIndexBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_conflict_index_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryConflictIndexBackup),
        Some(Action::OrdinaryConflictIndexConfirm(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_conflict_index_confirm(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryConflictIndexConfirm),
        Some(Action::OrdinaryConflictIndexStatus(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_conflict_index_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryConflictIndexStatus),
        Some(Action::OrdinaryManualConflictReview(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_manual_conflict_review(&mut c,&q,cancel)).await.map(|v|{update=Update::Repository(c);Reply::OrdinaryManualConflictReview(v)})},
        Some(Action::OrdinaryManualConflictBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_manual_conflict_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryManualConflictBackup),
        Some(Action::OrdinaryManualConflictConfirm(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_manual_conflict_confirm(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryManualConflictConfirm),
        Some(Action::OrdinaryManualConflictStatus(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_manual_conflict_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryManualConflictStatus),
        Some(Action::OrdinaryUnstageConfirm(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_unstage_confirm(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUnstageConfirm),
        Some(Action::OrdinaryUnstageStatus(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_unstage_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUnstageStatus),
        Some(Action::OrdinaryFileDeleteReview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_file_delete_review(&mut c,&q,cancel)).await.map(|v|{update=Update::Repository(c);Reply::OrdinaryFileDeleteReview(v)})
        },
        Some(Action::OrdinaryFileDeleteBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_file_delete_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryFileDeleteBackup),
        Some(Action::OrdinaryFileDeleteRecheck(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_file_delete_recheck(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryFileDeleteRecheck),
        Some(Action::OrdinaryFileDeleteCancel(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_file_delete_cancel(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryFileDeleteCancel),
        Some(Action::OrdinaryMoveReview(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_move_review(&mut c,&q,cancel)).await.map(|v|{update=Update::Repository(c);Reply::OrdinaryMoveReview(v)})},
        Some(Action::OrdinaryMoveBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_move_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryMoveBackup),
        Some(Action::OrdinaryMoveRecheck(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_move_recheck(&mut c,&q,cancel)).await.map(Reply::OrdinaryMoveRecheck)},
        Some(Action::OrdinaryBatchStatus(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_batch_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryBatchStatus),
        Some(Action::OrdinaryCleanReview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_clean_review(&mut c,&q,cancel)).await.map(|v|{update=Update::Repository(c);Reply::OrdinaryCleanReview(v)})
        },
        Some(Action::OrdinaryCleanBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_clean_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryCleanBackup),
        Some(Action::OrdinaryCleanRecheck(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_clean_recheck(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryCleanRecheck),
        Some(Action::OrdinaryCleanCancel(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_clean_cancel(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryCleanCancel),
        Some(Action::OrdinaryUntrackReview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_untrack_review(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::OrdinaryUntrackReview(v)
            })
        },
        Some(Action::OrdinaryUntrackBackup(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_untrack_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUntrackBackup),
        Some(Action::OrdinaryUntrackConfirm(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_untrack_confirm(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUntrackConfirm),
        Some(Action::OrdinaryUntrackStatus(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_untrack_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryUntrackStatus),
        Some(Action::OrdinaryRestoreReview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_restore_review(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::OrdinaryRestoreReview(v)
            })
        },
        Some(Action::OrdinaryRestoreBackup(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_restore_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryRestoreBackup),
        Some(Action::OrdinaryRestoreConfirm(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_restore_confirm(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryRestoreConfirm),
        Some(Action::OrdinaryRestoreStatus(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_restore_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryRestoreStatus),
        Some(Action::MaintenanceSpace(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_space(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceSpace),
        Some(Action::IgnoreEditorOpen(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ignore_editor_open(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::IgnoreEditorOpen(v)
            })
        },
        Some(Action::IgnoreEditorPreview(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ignore_editor_preview(&ctx.unwrap(),&q,cancel)).await.map(Reply::IgnoreEditorPreview),
        Some(Action::IgnoreEditorSave(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ignore_editor_save(&ctx.unwrap(),&q,cancel)).await.map(Reply::IgnoreEditorSave),
        Some(Action::IgnoreEditorAdvance(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ignore_editor_advance(&ctx.unwrap(),&q,cancel)).await.map(Reply::IgnoreEditorAdvance),
        Some(Action::UndoPreflight(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().undo_preflight(&ctx.unwrap(),&q,cancel)).await.map(Reply::UndoPreflight),
        Some(Action::UndoBackup(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().undo_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::UndoBackup),
        Some(Action::FileOperationPlan(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().file_operation_plan(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::FileOperationPlan(v)
            })
        },
        Some(Action::FileOperationRead(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().file_operation_read(&ctx.unwrap(),&q,cancel)).await.map(Reply::FileOperationRead),
        Some(Action::FileOperationBackup(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().file_operation_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::FileOperationBackup),
        Some(Action::FileOperationExecute(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().file_operation_execute(&ctx.unwrap(),&q,cancel)).await.map(Reply::FileOperationExecute),
        Some(Action::FileOperationCleanRecheck(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().file_operation_clean_recheck(&ctx.unwrap(),&q,cancel)).await.map(Reply::FileOperationCleanRecheck),
        Some(Action::LiveIgnore(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().live_ignore(&ctx.unwrap(),&q,cancel)).await.map(Reply::LiveIgnore),
        Some(Action::CommitIgnore(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().commit_ignore(&ctx.unwrap(),&q,cancel)).await.map(Reply::CommitIgnore),
        Some(Action::RebaseAbortDraftBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().rebase_abort_draft_backup(&ctx.unwrap(),q,cancel)).await.map(Reply::RebaseAbortDraftBackup),
        Some(Action::RebaseAbortCapture(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().rebase_abort_capture(&ctx.unwrap(),q,cancel)).await.map(Reply::RebaseAbortCapture),
        Some(Action::RebaseAbortReview(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().rebase_abort_review(&ctx.unwrap(),q,cancel)).await.map(Reply::RebaseAbortReview),
        Some(Action::RebaseCompletionCapture(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().rebase_completion_capture(&ctx.unwrap(),q,cancel)).await.map(Reply::RebaseCompletionCapture),
        Some(Action::RebaseCompletionReview(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().rebase_completion_review(&ctx.unwrap(),q,cancel)).await.map(Reply::RebaseCompletionReview),
        Some(Action::OrdinaryRebaseAction(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().ordinary_rebase_action(&ctx.unwrap(), &q, cancel)).await.map(Reply::OrdinaryRebaseAction),
        Some(Action::RebaseStagedContinue(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().rebase_staged_continue(&ctx.unwrap(),&q,cancel)).await.map(Reply::RebaseStagedContinue),
        Some(Action::RecoveryLive(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().recovery_live(&ctx.unwrap(), &q, cancel)).await.map(Reply::RecoveryLive),
        Some(Action::RecoveryLabStart(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().recovery_lab_start(&mut c,&q,cancel)).await.map(|v|{
                update=Update::Repository(c);Reply::RecoveryLabStart(v)
            })
        },
        Some(Action::RecoveryLabQuery(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().recovery_lab_query(&ctx.unwrap(), &q, cancel)).await.map(Reply::RecoveryLabQuery),
        Some(Action::RecoveryLabResolve(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().recovery_lab_resolve(&ctx.unwrap(), &q, cancel)).await.map(Reply::RecoveryLabResolve),
        Some(Action::RecoveryLabBackup(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().recovery_lab_backup(&ctx.unwrap(), &q, cancel)).await.map(Reply::RecoveryLabBackup),
        Some(Action::RecoveryLabAction(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().recovery_lab_action(&ctx.unwrap(), &q, cancel)).await.map(Reply::RecoveryLabAction),
        Some(Action::RecoveryLabOutcome(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().recovery_lab_outcome(&ctx.unwrap(), &q, cancel)).await.map(Reply::RecoveryLabOutcome),
        Some(Action::MigrationBridge(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().migration_bridge(&ctx.unwrap(), &q, cancel)).await.map(Reply::MigrationBridge),
        Some(Action::SelectedStreamTarget(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().selected_stream_target(&ctx.unwrap(), &q, cancel)).await.map(Reply::SelectedStreamTarget),
        Some(Action::MigrationTargetReview(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().migration_target_review(&ctx.unwrap(), &q, cancel)).await.map(Reply::MigrationTargetReview),
        Some(Action::MigrationQuilt(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().migration_quilt(&ctx.unwrap(), &q, cancel)).await.map(Reply::MigrationQuilt),
        Some(Action::MigrationCvs(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().migration_cvs(&ctx.unwrap(), &q, cancel)).await.map(Reply::MigrationCvs),
        Some(Action::MigrationTool(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().migration_tool(&ctx.unwrap(), &q, cancel)).await.map(Reply::MigrationTool),
        Some(Action::MigrationWeb(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().migration_web(&ctx.unwrap(), &q, cancel)).await.map(Reply::MigrationWeb),
        Some(Action::StorageStream(q)) if git.is_some() && ctx.is_some() =>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().storage_stream(&mut c,&q,r.generation,cancel)).await.map(|v|{update=Update::Repository(c);Reply::StorageStream(v)})
        },
        Some(Action::StorageStreamPublish(q)) if git.is_some() && ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().storage_stream_publish(&mut c,&q,r.generation,cancel)).await.map(Reply::StorageStreamPublish)
        },
        Some(Action::StorageStreamImport(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().storage_stream_import(&ctx.unwrap(), &q, cancel)).await.map(Reply::StorageStreamImport),
        Some(Action::StorageStaticInfo(q)) if git.is_some() && ctx.is_some() =>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().storage_static_info(&mut c,&q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::StorageStaticInfo(p)})
        },
        Some(Action::StorageStaticExport(q)) if git.is_some() && ctx.is_some() =>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().storage_static_export(&mut c,&q,r.generation,cancel)).await.map(Reply::StorageStaticExport)
        },
        Some(Action::StorageCapability(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().storage_capability(&ctx.unwrap(), &q, cancel)).await.map(Reply::StorageCapability),
        Some(Action::StoragePack(q)) if git.is_some() && ctx.is_some() =>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().storage_pack(&mut c,&q,r.generation,cancel)).await.map(|v|{update=Update::Repository(c);Reply::StoragePack(v)})
        },
        Some(Action::StorageIndex(q)) if git.is_some() && ctx.is_some() =>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().storage_index(&mut c,&q,r.generation,cancel)).await.map(|v|{update=Update::Repository(c);Reply::StorageIndex(v)})
        },
        Some(Action::StoragePackPublish(q)) if git.is_some() && ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().storage_pack_publish(&mut c,&q,r.generation,cancel)).await.map(Reply::StoragePackPublish)
        },
        Some(Action::SelectedPackUnpack(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().selected_pack_unpack(&ctx.unwrap(),&q,cancel)).await.map(Reply::SelectedPackUnpack),
        Some(Action::StorageUnpack(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().storage_unpack(&ctx.unwrap(), &q, cancel)).await.map(Reply::StorageUnpack),
        Some(Action::MaintenanceTask(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_task(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceTask),
        Some(Action::MaintenanceDiagnosticArchive(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_diagnostic_archive(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceDiagnosticArchive),
        Some(Action::MaintenanceIssueDraft(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_issue_draft(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceIssueDraft),
        Some(Action::MaintenanceExpiry(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_expiry(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceExpiry),
        Some(Action::MaintenanceGcPlan(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_gc_plan(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceGcPlan),
        Some(Action::MaintenanceRedundant(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_redundant(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceRedundant),
        Some(Action::MaintenanceRepackPreview(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_repack_preview(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceRepackPreview),
        Some(Action::MaintenancePackRefsPreview(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_pack_refs_preview(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenancePackRefsPreview),
        Some(Action::MaintenanceIntegrity(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_integrity(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceIntegrity),
        Some(Action::MaintenanceGraph(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_graph(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceGraph),
        Some(Action::MaintenanceMidx(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_midx(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceMidx),
        Some(Action::MaintenancePrunePacked(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_prune_packed(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenancePrunePacked),
        Some(Action::MaintenanceIndex(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_index(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceIndex),
        Some(Action::MaintenancePack(q)) if git.is_some() && ctx.is_some() =>
            Box::pin(git.unwrap().maintenance_pack(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenancePack),
        Some(Action::LocalConfig(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().local_config_overview(&ctx.unwrap(), &q, cancel)).await.map(Reply::LocalConfig)
        },
        Some(Action::LiveRemotePrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().live_remote_prepare(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::LiveRemotePlan(p)})
        }
        Some(Action::LiveRemoteRead(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().live_remote_read(&mut c,&q,cancel)).await.map(|p|{c.discard_live_remote();update=Update::Repository(c);Reply::LiveRemoteObservation(p)})
        }
        Some(Action::LiveFetchPreview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().live_fetch_preview(&mut c,&q,cancel)).await.map(|p|{c.discard_live_fetch();update=Update::Repository(c);Reply::LiveFetchObservation(p)})
        }
        Some(Action::ControlledImportPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().controlled_import_prepare(&mut c,&q,cancel)).await.map(|p|{c.discard_import_offer();update=Update::Repository(c);Reply::ControlledImportPublication(p)})
        }
        Some(Action::ControlledImportConfirm(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().controlled_import_confirm(&ctx.unwrap(),q,cancel)).await.map(Reply::ControlledImportPublication),
        Some(Action::ControlledImportRecheck(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().controlled_import_recheck(&ctx.unwrap(),q,cancel)).await.map(Reply::ControlledImportPublication),
        Some(Action::OrdinaryReceiverImportPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_receiver_import_prepare(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryReceiverImportPlan(p)})
        },
        Some(Action::OrdinaryReceiverImportConfirm(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_receiver_import_confirm(&mut c,&q,cancel)).await.map(Reply::OrdinaryReceiverImportObservation)
        },
        Some(Action::OrdinaryReceiverImportRecheck(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_receiver_import_recheck(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryReceiverImportObservation),
        Some(Action::OrdinaryLocalPublishPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_local_publish_prepare(&mut c,&q,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryLocalPublishPlan(p)})
        },
        Some(Action::OrdinaryLocalPublishConfirm(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_local_publish_confirm(&mut c,&q,cancel)).await.map(Reply::OrdinaryLocalPublishObservation)
        },
        Some(Action::OrdinaryLocalPublishRecheck(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_local_publish_recheck(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryLocalPublishObservation),
        Some(Action::OrdinaryTrackingPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_tracking_prepare(&mut c,&q,cancel)).await.map(|p|{c.discard_ordinary_offer();update=Update::Repository(c);Reply::OrdinaryTrackingPublication(p)})
        }
        Some(Action::OrdinaryTrackingConfirm(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_tracking_confirm(&ctx.unwrap(),q,cancel)).await.map(Reply::OrdinaryTrackingPublication),
        Some(Action::OrdinaryTrackingRecheck(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_tracking_recheck(&ctx.unwrap(),q,cancel)).await.map(Reply::OrdinaryTrackingPublication),
        Some(Action::LiveFetchPublishPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().live_fetch_publish_prepare(&mut c,&q,cancel)).await.map(|p|{c.discard_publication_offer();update=Update::Repository(c);Reply::LiveFetchPublication(p)})
        }
        Some(Action::LiveFetchPublishConfirm(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().live_fetch_publish_confirm(&ctx.unwrap(),q,cancel)).await.map(Reply::LiveFetchPublication),
        Some(Action::LiveFetchPublishRecheck(q)) if git.is_some()&&ctx.is_some()=>{
            Box::pin(git.unwrap().live_fetch_publish_recheck(&ctx.unwrap(),q,cancel)).await.map(Reply::LiveFetchPublication)
        }
        Some(Action::RemoteEndpointDraft(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().remote_endpoint_draft(&ctx.unwrap(), &q, cancel)).await.map(Reply::RemoteEndpointDraft)
        }
        Some(Action::RemoteReview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().remote_review(&ctx.unwrap(), &q, cancel)).await.map(Reply::RemoteReview)
        }
        Some(Action::ConfigDraft(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();Box::pin(git.unwrap().config_draft(&mut c,&q,r.request_id,cancel)).await.map(|v|{update=Update::Repository(c);Reply::ConfigDraft(v)})
        }
        Some(Action::MaintenanceRegistration(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().maintenance_registration_preview(&ctx.unwrap(),&q,cancel)).await.map(Reply::MaintenanceRegistration),
        Some(Action::MaintenanceConfig(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().maintenance_config_overview(&ctx.unwrap(), &q, cancel)).await.map(Reply::MaintenanceConfig)
        }
        Some(Action::AliasConfig(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().alias_config_overview(&ctx.unwrap(), &q, cancel)).await.map(Reply::AliasConfig)
        }
        Some(Action::RemoteConfig(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().remote_config_overview(&ctx.unwrap(), &q, cancel)).await.map(Reply::RemoteConfig)
        },
        Some(Action::ExactRefs(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().exact_refs(&ctx.unwrap(), &q, cancel)).await.map(Reply::ExactRefs)
        },
        Some(Action::TagSignatureReview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().tag_signature_review(&ctx.unwrap(),&q,cancel)).await.map(Reply::TagSignatureReview)
        },
        Some(Action::CommitSshVerify(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_ssh_verify(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitSshVerification)
        }
        Some(Action::SignatureMetadata(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().signature_metadata(&ctx.unwrap(), &q, cancel)).await.map(Reply::SignatureMetadata)
        },
        Some(Action::Contributors(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().contributors(&ctx.unwrap(), &q, cancel)).await.map(Reply::Contributors)
        },
        Some(Action::VersionDescription(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().version_description(&ctx.unwrap(), &q, cancel)).await.map(Reply::VersionDescription)
        },
        Some(Action::History(h)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().history(&ctx.unwrap(), &h, cancel)).await.map(Reply::History)
        },
        Some(Action::HistorySearch(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().history_search(&ctx.unwrap(), &q, cancel)).await.map(Reply::HistorySearch)
        },
        Some(Action::RefList(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().ref_list(&ctx.unwrap(), &q, cancel)).await.map(Reply::RefList)
        },
        Some(Action::BranchSelection(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().branch_selection(&ctx.unwrap(),&q,cancel)).await.map(Reply::BranchSelection)
        }
        Some(Action::BranchComparison(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().branch_comparison(&ctx.unwrap(), &q, cancel)).await.map(Reply::BranchComparison)
        },
        Some(Action::SwitchRisk(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().switch_risk(&ctx.unwrap(), &q, cancel)).await.map(Reply::SwitchRisk)
        },
        Some(Action::TagDraft(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().tag_draft(&ctx.unwrap(), &q, cancel)).await.map(Reply::TagDraft)
        },
        Some(Action::ResetRisk(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().reset_risk(&ctx.unwrap(), &q, cancel)).await.map(Reply::ResetRisk)
        },
        Some(Action::NativeHistorySplit(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().native_history_split(&ctx.unwrap(),&q,cancel)).await.map(Reply::NativeHistorySplit),
        Some(Action::NativeReplay(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().native_replay(&ctx.unwrap(),&q,cancel)).await.map(Reply::NativeReplay),
        Some(Action::RebasePlan(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().rebase_plan(&mut c,&q,cancel)).await.map(|p|{
                update=Update::Repository(c); Reply::RebasePlan(p)
            })
        },
        Some(Action::RebaseReview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().rebase_review(&ctx.unwrap(),&q,cancel)).await.map(Reply::RebaseReview)
        },
        Some(Action::DurableRestoreTarget(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().durable_restore_target(&ctx.unwrap(),&q,cancel)).await.map(Reply::DurableRestoreTarget),
        Some(Action::DurableBackupExport(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().durable_backup_export(&ctx.unwrap(),&q,cancel)).await.map(Reply::DurableBackupExport),
        Some(Action::DurableBackupRestore(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().durable_backup_restore(&ctx.unwrap(),&q,cancel)).await.map(Reply::DurableBackupRestore),
        Some(Action::ResetReadbackPrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().reset_readback_prepare(&mut c,&q,r.request_id,cancel)).await.map(|v|{update=Update::Repository(c);Reply::ResetReadbackPrepare(v)})
        },
        Some(Action::ResetReadback(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().reset_readback(&mut c,&q,cancel)).await.map(Reply::ResetReadback)
        },
        Some(Action::ResetRehearsal(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().reset_rehearsal(&ctx.unwrap(),&q,cancel)).await.map(Reply::ResetRehearsal),
        Some(Action::BranchProtection(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().branch_protection(&ctx.unwrap(),&q,cancel)).await.map(Reply::BranchProtection),
        Some(Action::BranchDraft(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().branch_draft(&ctx.unwrap(), &q, cancel)).await.map(Reply::BranchDraft)
        },
        Some(Action::CommitContentSearch(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_content_search(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitContentSearch)
        },
        Some(Action::CommitFileContext(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_file_context(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitFileContext)
        },
        Some(Action::HistoricalChanges(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().historical_changes(&ctx.unwrap(),&q,cancel)).await.map(Reply::HistoricalChanges),
        Some(Action::CherryReview(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().cherry_review(&ctx.unwrap(),&q,cancel)).await.map(Reply::CherryReview),
        Some(Action::LastModified(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().last_modified(&ctx.unwrap(),&q,cancel)).await.map(Reply::LastModified),
        Some(Action::CommitTree(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_tree(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitTree)
        },
        Some(Action::CommitLineScope(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_line_scope(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitLineScope)
        },
        Some(Action::CommitBlame(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_blame(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitBlame)
        },
        Some(Action::LargeFiles(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().large_files(&ctx.unwrap(), &q, cancel)).await.map(Reply::LargeFiles)
        }
        Some(Action::LiveAttributes(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().live_attributes(&ctx.unwrap(),&q,cancel)).await.map(Reply::LiveAttributes)
        }
        Some(Action::CommitAttributes(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_attributes(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitAttributes)
        }
        Some(Action::AdvancedLog(q)) if git.is_some()&&ctx.is_some()=>{
            Box::pin(git.unwrap().advanced_log(&ctx.unwrap(),&q,cancel)).await.map(Reply::AdvancedLog)
        },
        Some(Action::PrivateClone(q)) if q.preflight_only&&git.is_some()&&ctx.is_some()=>Err(git.unwrap().private_clone_preflight(&ctx.unwrap(),&q,&cancel,r.request_id,r.generation)),
        Some(Action::PrivateClone(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().private_clone(&ctx.unwrap(),&q,cancel)).await.map(Reply::PrivateClone),
        Some(Action::CollaborationLocal(q)) if git.is_some()&&ctx.is_some()=>{
            Box::pin(git.unwrap().collaboration_local(&ctx.unwrap(),&q,cancel)).await.map(Reply::CollaborationLocal)
        },
        Some(Action::SnapshotExport(q)) if git.is_some()&&ctx.is_some()=>{
            Box::pin(git.unwrap().snapshot_export(&ctx.unwrap(),&q,cancel)).await.map(Reply::SnapshotExport)
        },
        Some(Action::WorktreeOpen(q)) if git.is_some()&&ctx.is_some()=>{
            Box::pin(git.unwrap().open_registered_worktree(&ctx.unwrap(),&q,cancel)).await.map(|c|{let repo=c.repo.clone();update=Update::Repository(c);Reply::Repository(repo)})
        },
        Some(Action::WorktreeAddReview(q)) if git.is_some()&&ctx.is_some()=>{
            Box::pin(git.unwrap().worktree_add_review(&ctx.unwrap(),&q,cancel)).await.map(Reply::WorktreeAddReview)
        },
        Some(Action::ComponentDiagnostic(q)) if git.is_some()=> {
            Box::pin(git.unwrap().component_diagnostic(ctx.as_ref(),&q,cancel)).await.map(Reply::ComponentDiagnostic)
        },
        Some(action @ (Action::IndexObject(_)|Action::PrivateExport(_)|Action::TreeConstruct(_)|Action::CommitConstruct(_)|Action::TreeIndexDiff(_)|Action::ObjectPairDiff(_))) if git.is_some() && ctx.is_some() => {
            Box::pin(execute_private_objects(action,git.unwrap(),ctx.unwrap(),cancel)).await
        }
        Some(Action::RevisionFormat(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().revision_format(&ctx.unwrap(), &q, cancel)).await.map(Reply::RevisionFormat)
        }
        Some(Action::MergeStrategy(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().merge_strategy(&ctx.unwrap(),&q,cancel)).await.map(Reply::MergeStrategy),
        Some(Action::TextConflict(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().text_conflict_preview(&ctx.unwrap(),&q,cancel)).await.map(Reply::TextConflict),
        Some(Action::BinaryConflict(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().binary_conflict_preview(&ctx.unwrap(),&q,cancel)).await.map(Reply::BinaryConflict),
        Some(Action::IndexConflict(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().index_conflict(&ctx.unwrap(),&q,cancel)).await.map(Reply::IndexConflict),
        Some(Action::Mailmap(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().mailmap(&ctx.unwrap(),&q,cancel)).await.map(Reply::Mailmap),
        Some(Action::IdentityLocalDraftRead(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().identity_local_draft_read(&ctx.unwrap(),&q,cancel)).await.map(Reply::IdentityLocalDraftRead),
        Some(Action::IdentityVariable(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().identity_variable(&ctx.unwrap(), &q, cancel)).await.map(Reply::IdentityVariable)
        }
        Some(Action::TextPresentation(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().text_presentation(&ctx.unwrap(), &q, cancel)).await.map(Reply::TextPresentation)
        }
        Some(Action::ArchiveOrigin(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().archive_origin(&ctx.unwrap(), &q, cancel)).await.map(Reply::ArchiveOrigin)
        }
        Some(Action::RefUpdateReview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().ref_update_review(&ctx.unwrap(), &q, cancel)).await.map(Reply::RefUpdateReview)
        }
        Some(Action::SymbolicQuery(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().symbolic_query(&ctx.unwrap(), &q, cancel)).await.map(Reply::SymbolicQuery)
        }
        Some(Action::RevisionRange(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().revision_range(&ctx.unwrap(), &q, cancel)).await.map(Reply::RevisionRange)
        }
        Some(Action::RevisionResolve(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().revision_resolve(&ctx.unwrap(), &q, cancel)).await.map(Reply::RevisionResolve)
        }
        Some(Action::RefStorage(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().ref_storage(&ctx.unwrap(), &q, cancel)).await.map(Reply::RefStorage)
        }
        Some(Action::RefLookup(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().ref_lookup(&ctx.unwrap(), &q, cancel)).await.map(Reply::RefLookup)
        }
        Some(Action::ObjectInspect(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().object_inspect(&ctx.unwrap(), &q, cancel)).await.map(Reply::ObjectInspect)
        }
        Some(Action::ObjectPrefix(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().object_prefix(&ctx.unwrap(), &q, cancel)).await.map(Reply::ObjectPrefix)
        }
        Some(Action::IndexInspect(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().index_inspect(&ctx.unwrap(), &q, cancel)).await.map(Reply::IndexInspect)
        }
        Some(Action::FileHash(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().file_hash(&ctx.unwrap(), &q, cancel)).await.map(Reply::FileHash)
        }
        Some(Action::RefNameCheck(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().ref_name_check(&ctx.unwrap(), &q, cancel)).await.map(Reply::RefNameCheck)
        }
        Some(Action::ReplacementPrivate(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();Box::pin(git.unwrap().replacement_private(&mut c,&q,r.generation,cancel)).await.map(|v|{update=Update::Repository(c);Reply::ReplacementPrivate(v)})
        }
        Some(Action::Replacements(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().replacements(&ctx.unwrap(), &q, cancel)).await.map(Reply::Replacements)
        }
        Some(Action::ExistingNoteCompare(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().existing_note_compare(&ctx.unwrap(),&q,cancel)).await.map(Reply::ExistingNoteCompare)
        }
        Some(Action::CommitNote(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_note(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitNote)
        }
        Some(Action::ObjectMetadata(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().object_metadata(&ctx.unwrap(), &q, cancel)).await.map(Reply::ObjectMetadata)
        }
        Some(Action::BisectDraft(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().bisect_draft(&ctx.unwrap(), &q, cancel)).await.map(Reply::BisectDraft)
        }
        Some(Action::CherryPickPreview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_replay_preview(&ctx.unwrap(),&q,false,cancel)).await.map(Reply::CherryPickPreview)
        },
        Some(Action::RevertPreview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_replay_preview(&ctx.unwrap(),&q,true,cancel)).await.map(Reply::RevertPreview)
        },
        Some(Action::TrackingDraft(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().tracking_draft(&ctx.unwrap(),&q,cancel)).await.map(Reply::TrackingDraft),
        Some(Action::CommitAncestors(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().commit_ancestors(&ctx.unwrap(),&q,cancel)).await.map(Reply::CommitAncestors),
        Some(Action::PrivateSquash(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().private_squash(&ctx.unwrap(),&q,cancel)).await.map(Reply::PrivateSquash)
        },
        Some(Action::MergePreview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();let bound=q.direction.is_some()||c.has_bound_merge_direction();
            match Box::pin(git.unwrap().merge_preview(&c,&q,cancel)).await{
                Ok(page)=>{c.remember_merge_preview(&page);update=Update::Repository(c);Ok(Reply::MergePreview(page))},
                Err(e)=>{if bound{c.discard_merge_preview();update=Update::Repository(c);}Err(e)}
            }
        },
        Some(Action::WorktreeList(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().worktree_list(&ctx.unwrap(), &q, cancel)).await.map(Reply::WorktreeList)
        },
        Some(Action::SubmoduleList(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().submodule_list(&ctx.unwrap(), &q, cancel)).await.map(Reply::SubmoduleList)
        },
        Some(Action::FileHistory(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().file_history(&ctx.unwrap(), &q, cancel)).await.map(Reply::FileHistory)
        },
        Some(Action::PatchIdentity(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().patch_identity(&ctx.unwrap(), &q, cancel)).await.map(Reply::PatchIdentity)
        }
        Some(Action::PatchRange(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().patch_range(&ctx.unwrap(), &q, cancel)).await.map(Reply::PatchRange)
        }
        Some(Action::PatchEquivalence(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().patch_equivalence(&ctx.unwrap(), &q, cancel)).await.map(Reply::PatchEquivalence)
        }
        Some(Action::PatchExport(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().patch_export(&ctx.unwrap(),&q,cancel)).await.map(Reply::PatchExport),
        Some(Action::PatchInput(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().patch_input(&ctx.unwrap(),&q,cancel)).await.map(Reply::PatchInput),
        Some(Action::MergeMessage(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().merge_message(&ctx.unwrap(),&q,cancel)).await.map(Reply::MergeMessage),
        Some(Action::ThreeWayFile(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();let bound=q.direction.is_some()||c.has_bound_merge_direction();
            let outcome=Box::pin(git.unwrap().three_way_file(&c,&q,cancel)).await.map(Reply::ThreeWayFile);
            if bound&&outcome.is_err(){c.discard_merge_preview();update=Update::Repository(c);}
            outcome
        },
        Some(Action::MergeConflict(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();let bound=q.direction.is_some()||c.has_bound_merge_direction();
            let outcome=Box::pin(git.unwrap().merge_conflict(&c,&q,cancel)).await.map(Reply::MergeConflict);
            if bound&&outcome.is_err(){c.discard_merge_preview();update=Update::Repository(c);}
            outcome
        },
        Some(Action::PrepareHistoryIndex(q)) if git.is_some() && ctx.is_some() => {
            let mut c = ctx.unwrap();
            Box::pin(git.unwrap().prepare_history_index(&mut c, &q, r.request_id, cancel)).await.map(|info| {
                update = Update::Repository(c);
                Reply::HistoryIndex(info)
            })
        },
        Some(Action::Staged(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().staged(&ctx.unwrap(), &q, cancel)).await.map(Reply::Staged)
        },
        Some(Action::AmendDraft(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().amend_draft(&ctx.unwrap(),&q,cancel)).await.map(Reply::AmendDraft)
        },
        Some(Action::CommitReview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().commit_review(&ctx.unwrap(), &q, cancel)).await.map(Reply::CommitReview)
        },
        Some(Action::AuditedUnbornOperation(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().audited_unborn_operation(&mut c,q,r.request_id,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::AuditedUnbornOperation(p)})},
        Some(Action::OrdinaryIgnoreCreatePrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_ignore_create_prepare(&mut c,q,r.generation,false,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryIgnoreCreatePrepare(p)})},
        Some(Action::OrdinaryIgnoreCreateConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_ignore_create_confirm(&mut c,q,r.generation,false,cancel)).await.map(Reply::OrdinaryIgnoreCreateConfirm)},
        Some(Action::OrdinaryTagDetachPrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_tag_detach_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryTagDetachPrepare(p)})},
        Some(Action::OrdinaryTagDetachConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_tag_detach_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryTagDetachConfirm)},
        Some(Action::OrdinarySameTipSwitchBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_same_tip_switch_backup(&ctx.unwrap(),q,cancel)).await.map(Reply::OrdinarySameTipSwitchBackup),
        Some(Action::OrdinarySameTipSwitchPrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_same_tip_switch_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinarySameTipSwitchPrepare(p)})},
        Some(Action::OrdinarySameTipSwitchConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_same_tip_switch_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinarySameTipSwitchConfirm)},
        Some(Action::OrdinaryDetachedBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_detached_backup(&ctx.unwrap(),q,cancel)).await.map(Reply::OrdinaryDetachedBackup),
        Some(Action::OrdinaryDetachedPrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_detached_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryDetachedPrepare(p)})},
        Some(Action::OrdinaryDetachedConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_detached_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryDetachedConfirm)},
        Some(Action::OrdinaryDeleteBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_delete_backup(&ctx.unwrap(),q,cancel)).await.map(Reply::OrdinaryDeleteBackup),
        Some(Action::OrdinaryDeletePrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_delete_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryDeletePrepare(p)})},
        Some(Action::OrdinaryDeleteConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_delete_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryDeleteConfirm)},
        Some(Action::OrdinaryRenameBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().ordinary_rename_backup(&ctx.unwrap(),q,cancel)).await.map(Reply::OrdinaryRenameBackup),
        Some(Action::OrdinaryRenamePrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_rename_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryRenamePrepare(p)})},
        Some(Action::OrdinaryRenameConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_rename_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryRenameConfirm)},
        Some(Action::OrdinaryBranchPrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_branch_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryBranchPrepare(p)})},
        Some(Action::OrdinaryBranchConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_branch_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryBranchConfirm)},
        Some(Action::OrdinaryLightweightTagPrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_lightweight_tag_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryLightweightTagPrepare(p)})},
        Some(Action::OrdinaryLightweightTagConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_lightweight_tag_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryLightweightTagConfirm)},
        Some(Action::OrdinaryNotePrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_note_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryNotePrepare(p)})},
        Some(Action::OrdinaryNoteConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_note_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryNoteConfirm)},
        Some(Action::OrdinaryAnnotatedTagPrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_annotated_tag_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryAnnotatedTagPrepare(p)})},
        Some(Action::OrdinaryAnnotatedTagConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_annotated_tag_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryAnnotatedTagConfirm)},
        Some(Action::OrdinaryHistoricalBranchPrepare(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_historical_branch_prepare(&mut c,q,r.generation,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryHistoricalBranchPrepare(p)})},
        Some(Action::OrdinaryHistoricalBranchConfirm(q)) if git.is_some()&&ctx.is_some()=>{let mut c=ctx.unwrap();Box::pin(git.unwrap().ordinary_historical_branch_confirm(&mut c,q,r.generation,cancel)).await.map(Reply::OrdinaryHistoricalBranchConfirm)},
        Some(Action::RawWorktreePrepare(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_raw_prepare(&mut c,&q,r.request_id,cancel)).await.map(|p|{update=Update::Repository(c);Reply::RawWorktreePlan(p)})
        },
        Some(Action::OrdinaryStagePreview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_stage_preview(&mut c,&q,r.request_id,cancel)).await.map(|p|{update=Update::Repository(c);Reply::OrdinaryStagePreview(p)})
        },
        Some(Action::UnbornSharedRuleReview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().unborn_shared_rule_review(&mut c,&q,r.request_id,false,cancel)).await.map(|v|{update=Update::Repository(c);Reply::UnbornSharedRuleReview(v)})
        },
        Some(Action::UnbornStagePreview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().unborn_stage_preview(&mut c,&q,r.request_id,false,false,cancel)).await.map(|v|{update=Update::Repository(c);Reply::UnbornStagePreview(v)})
        },
        Some(Action::UnbornStageReview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().unborn_stage_review(&mut c,&q,false,false,cancel)).await.map(|v|{update=Update::Repository(c);Reply::UnbornStageReview(v)})
        },
        Some(Action::UnbornStageBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().unborn_stage_backup(&ctx.unwrap(),&q,false,false,cancel)).await.map(Reply::UnbornStageBackup),
        Some(Action::UnbornStageConfirm(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().unborn_stage_confirm(&ctx.unwrap(),&q,false,false,cancel)).await.map(Reply::UnbornStageConfirm),
        Some(Action::UnbornStageStatus(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().unborn_stage_status(&ctx.unwrap(),&q,false,false,cancel)).await.map(Reply::UnbornStageStatus),
        Some(Action::UnbornUnstagePreview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();let q=gitdock_core::pb::UnbornStagePreviewQuery{selection:q.selection,explicitly_read_new_file:q.explicitly_read_staged_and_live};Box::pin(git.unwrap().unborn_stage_preview(&mut c,&q,r.request_id,true,false,cancel)).await.map(|v|{update=Update::Repository(c);Reply::UnbornUnstagePreview(v)})
        },
        Some(Action::UnbornUnstageReview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();Box::pin(git.unwrap().unborn_stage_review(&mut c,&q,true,false,cancel)).await.map(|v|{update=Update::Repository(c);Reply::UnbornUnstageReview(v)})
        },
        Some(Action::UnbornUnstageBackup(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().unborn_stage_backup(&ctx.unwrap(),&q,true,false,cancel)).await.map(Reply::UnbornUnstageBackup),
        Some(Action::UnbornUnstageConfirm(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().unborn_stage_confirm(&ctx.unwrap(),&q,true,false,cancel)).await.map(Reply::UnbornUnstageConfirm),
        Some(Action::UnbornUnstageStatus(q)) if git.is_some()&&ctx.is_some()=>Box::pin(git.unwrap().unborn_stage_status(&ctx.unwrap(),&q,true,false,cancel)).await.map(Reply::UnbornUnstageStatus),
        Some(Action::OrdinaryStagePublicationReview(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_stage_publication_review(&mut c,&q,cancel)).await.map(|v|{update=Update::Repository(c);Reply::OrdinaryStagePublicationReview(v)})
        },
        Some(Action::OrdinaryStagePublicationBackup(q)) if git.is_some()&&ctx.is_some()=>
            Box::pin(git.unwrap().ordinary_stage_publication_backup(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryStagePublicationBackup),
        Some(Action::OrdinaryStagePublicationConfirm(q)) if git.is_some()&&ctx.is_some()=>
            Box::pin(git.unwrap().ordinary_stage_publication_confirm(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryStagePublicationConfirm),
        Some(Action::OrdinaryStagePublicationStatus(q)) if git.is_some()&&ctx.is_some()=>
            Box::pin(git.unwrap().ordinary_stage_publication_status(&ctx.unwrap(),&q,cancel)).await.map(Reply::OrdinaryStagePublicationStatus),
        Some(Action::OrdinaryStageBuild(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_stage_build(&mut c,&q,cancel)).await.map(Reply::OrdinaryStageCandidate)
        },
        Some(Action::OrdinaryTwoLayer(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_two_layer(&mut c,&q,cancel)).await.map(Reply::OrdinaryTwoLayer)
        },
        Some(Action::RawWorktreeRead(q)) if git.is_some()&&ctx.is_some()=>{
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().ordinary_raw_read(&mut c,&q,cancel)).await.map(Reply::RawWorktreeRead)
        },
        Some(Action::Tracked(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().tracked(&ctx.unwrap(), q, r.request_id, cancel)).await.map(|(list, state)| {
                update = Update::Workspace(state);
                Reply::Tracked(list)
            })
        },
        Some(Action::WorktreePreview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().worktree_preview(&ctx.unwrap(), workspace, q, cancel)).await.map(|(page, state)| {
                update = Update::Workspace(Some(state));
                Reply::WorktreePreview(page)
            })
        },
        Some(Action::EnrollmentPreflight(q)) if git.is_some() && ctx.is_some()=>Box::pin(git.unwrap().enrollment_preflight(&ctx.unwrap(),q,cancel)).await.map(Reply::EnrollmentPreflight),
        Some(Action::StageCandidate(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().stage_candidate(&ctx.unwrap(),workspace,q,cancel)).await.map(Reply::StageCandidate),
        Some(Action::OwnedReplayPlan(q)) if git.is_some()&&ctx.is_none()=>{
            drop(owned);drop(stage);drop(branch);drop(nav);drop(revert);drop(replay);
            Box::pin(ReplaySession::prepare(q,r.generation,cancel)).await.map(|(p,s)|{update=Update::Replay(Some(Box::new(s)));Reply::OwnedReplayPlan(p)})
        },
        Some(Action::OwnedReplayConfirm(q)) if git.is_some()&&ctx.is_none()&&replay.is_some()=>{
            let (p,s)=Box::pin((*replay.unwrap()).confirm(q,r.generation,cancel)).await;update=Update::Replay(Some(Box::new(s)));p.map(Reply::OwnedReplayConfirm)
        },
        Some(Action::OwnedReplayRecover(q)) if git.is_some()&&ctx.is_none()=>{
            drop(owned);drop(stage);drop(branch);drop(nav);drop(revert);drop(replay);Box::pin(ReplaySession::recover(q,cancel)).await.map(Reply::OwnedReplayRecover)
        },
        Some(Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通仓库仍为只读；需要应用自有工作区能力")),
        Some(Action::OwnedRevertPlan(q)) if git.is_some()&&ctx.is_none()=>{
            drop(owned);drop(stage);drop(branch);drop(nav);drop(revert);
            Box::pin(RevertSession::prepare(q,r.generation,cancel)).await.map(|(p,s)|{update=Update::Revert(Some(Box::new(s)));Reply::OwnedRevertPlan(p)})
        },
        Some(Action::OwnedRevertConfirm(q)) if git.is_some()&&ctx.is_none()&&revert.is_some()=>{
            let (p,s)=Box::pin((*revert.unwrap()).confirm(q,r.generation,cancel)).await;update=Update::Revert(Some(Box::new(s)));p.map(Reply::OwnedRevertConfirm)
        },
        Some(Action::OwnedRevertRecover(q)) if git.is_some()&&ctx.is_none()=>{
            drop(owned);drop(stage);drop(branch);drop(nav);drop(revert);Box::pin(RevertSession::recover(q,cancel)).await.map(Reply::OwnedRevertRecover)
        },
        Some(Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通仓库仍为只读；需要应用自有工作区能力")),
        Some(Action::OwnedNavProgress(q)) if git.is_some()&&ctx.is_none()=>Box::pin(NavSession::progress(q,cancel)).await.map(Reply::OwnedNavProgress),
        Some(Action::OwnedNavProgress(_))=>Err(git::failure(ErrorCode::Unsupported,"仅应用自有导航回执支持只读进度")),
        Some(Action::OwnedTagPlan(q)|Action::OwnedSwitchPlan(q)) if git.is_some()&&ctx.is_none()=>{
            let tag=matches!(&r.action,Some(Action::OwnedTagPlan(_)));drop(owned);drop(stage);drop(branch);drop(nav);
            Box::pin(NavSession::prepare(q,r.generation,cancel,tag)).await.map(|(p,s)|{update=Update::Nav(Some(s));if tag{Reply::OwnedTagPlan(p)}else{Reply::OwnedSwitchPlan(p)}})
        },
        Some(Action::OwnedTagConfirm(q)|Action::OwnedSwitchConfirm(q)) if git.is_some()&&ctx.is_none()&&nav.is_some()=>{
            let tag=matches!(&r.action,Some(Action::OwnedTagConfirm(_)));let (p,s)=Box::pin(nav.unwrap().confirm(q,r.generation,cancel,tag)).await;
            update=Update::Nav(Some(s));p.map(|v|if tag{Reply::OwnedTagConfirm(v)}else{Reply::OwnedSwitchConfirm(v)})
        },
        Some(Action::OwnedTagRecover(q)|Action::OwnedSwitchRecover(q)) if git.is_some()&&ctx.is_none()=>{
            let tag=matches!(&r.action,Some(Action::OwnedTagRecover(_)));drop(owned);drop(stage);drop(branch);drop(nav);
            Box::pin(NavSession::recover(q,cancel,tag)).await.map(|v|if tag{Reply::OwnedTagRecover(v)}else{Reply::OwnedSwitchRecover(v)})
        },
        Some(Action::OwnedTagPlan(_)|Action::OwnedTagConfirm(_)|Action::OwnedTagRecover(_)|Action::OwnedSwitchPlan(_)|Action::OwnedSwitchConfirm(_)|Action::OwnedSwitchRecover(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通仓库仍为只读；需要应用自有工作区能力")),
        Some(Action::OwnedBranchPlan(q)) if git.is_some()&&ctx.is_none()=>{
            drop(owned);drop(stage);drop(branch);
            Box::pin(BranchSession::prepare(q,r.generation,cancel)).await.map(|(plan,s)|{update=Update::OwnedBranch(Some(s));Reply::OwnedBranchPlan(plan)})
        },
        Some(Action::OwnedBranchRecover(q)) if git.is_some()&&ctx.is_none()=>{
            drop(owned);drop(stage);drop(branch);Box::pin(BranchSession::recover(q,cancel)).await.map(Reply::OwnedBranchRecover)
        },
        Some(Action::OwnedBranchConfirm(q)) if git.is_some()&&ctx.is_none()&&branch.is_some()=>{
            let (status,s)=Box::pin(branch.unwrap().confirm(q,r.generation,cancel)).await;update=Update::OwnedBranch(Some(s));status.map(Reply::OwnedBranchConfirm)
        },
        Some(Action::OwnedBranchPlan(_)|Action::OwnedBranchConfirm(_)|Action::OwnedBranchRecover(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通仓库仍为只读；需要应用自有工作区能力")),
        Some(Action::OwnedChangePlan(q)) if git.is_some()&&ctx.is_none()=>{
            drop(owned);drop(stage);
            Box::pin(StageSession::prepare(q,r.generation,cancel)).await.map(|(plan,s)|{update=Update::Stage(s);Reply::OwnedChangePlan(plan)})
        },
        Some(Action::OwnedChangeConfirm(q)) if git.is_some()&&ctx.is_none()&&q.recover_only=>{
            drop(owned);drop(stage);Box::pin(StageSession::recover(q,cancel)).await.map(Reply::OwnedChangeConfirm)
        },
        Some(Action::OwnedChangeConfirm(q)) if git.is_some()&&ctx.is_none()&&stage.is_some()=>{
            let (status,s)=Box::pin(stage.unwrap().confirm(q,r.generation,cancel)).await;update=Update::Stage(Some(s));status.map(Reply::OwnedChangeConfirm)
        },
        Some(Action::OwnedChangePlan(_)|Action::OwnedChangeConfirm(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通仓库仍为只读；需要应用自有工作区能力")),
        Some(Action::OwnedPolicyProbe(q)) if git.is_some()&&ctx.is_none()&&owned.is_none()&&owned_remote.is_none()=>Box::pin(git.unwrap().owned_policy_probe(q,cancel)).await.map(Reply::OwnedPolicyObservation),
        Some(Action::OwnedPolicyProbe(_))=>Err(git::failure(ErrorCode::Unsupported,"请在独立自有策略演练会话中操作")),
        Some(Action::OwnedRemoteExternalCapability(q)) if git.is_some()=>{
            if (1..=3).contains(&q.kind){
                Err(git::failure(ErrorCode::Unsupported,"自有本地能力不联网；无法核实外部认证或服务器保护规则，不开放强制更新"))
            }else{Err(git::failure(ErrorCode::InvalidRequest,"未知外部能力"))}
        },
        Some(Action::OwnedUpstreamPrepare(q)) if git.is_some()&&ctx.is_none()&&owned.is_none()=>{
            if let Some(session)=owned_remote{
                let (plan,session)=Box::pin(session.upstream_prepare(q,r.generation,cancel)).await;
                update=Update::OwnedRemote(Some(session));plan.map(Reply::OwnedUpstreamPlan)
            }else{Box::pin(git.unwrap().owned_upstream_prepare_recover(q,r.generation,cancel)).await.map(|(plan,session)|{update=Update::OwnedRemote(Some(session));Reply::OwnedUpstreamPlan(plan)})}
        },
        Some(Action::OwnedUpstreamConfirm(q)) if git.is_some()&&ctx.is_none()&&owned_remote.is_some()=>{
            let (status,session)=Box::pin(owned_remote.unwrap().upstream_confirm(q,r.generation,cancel)).await;
            update=Update::OwnedRemote(Some(session));status.map(Reply::OwnedUpstreamStatus)
        },
        Some(Action::OwnedUpstreamRecheck(q)) if git.is_some()&&ctx.is_none()=>{
            if let Some(session)=owned_remote{
                let (status,session)=Box::pin(session.upstream_recheck(q,cancel)).await;update=Update::OwnedRemote(Some(session));status.map(Reply::OwnedUpstreamStatus)
            }else{Box::pin(git.unwrap().owned_upstream_recover(q,cancel)).await.map(Reply::OwnedUpstreamStatus)}
        },
        Some(Action::OwnedUpstreamPrepare(_)|Action::OwnedUpstreamConfirm(_)|Action::OwnedUpstreamRecheck(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通仓库没有应用自有本地上游配置能力")),
        Some(Action::OwnedFetchProfile(q)) if git.is_some()&&ctx.is_none()&&owned.is_none()&&stage.is_none()=>
            Box::pin(git.unwrap().owned_fetch_profile(q,r.generation,cancel)).await.map(|(plan,session)|{update=Update::OwnedRemote(Some(session));Reply::OwnedRemotePlan(plan)}),
        Some(Action::OwnedRemotePrepare(q)) if git.is_some()&&ctx.is_none()&&owned.is_none()&&stage.is_none()=>
            Box::pin(git.unwrap().owned_remote_plan(q,r.generation,cancel)).await.map(|(plan,session)|{update=Update::OwnedRemote(Some(session));Reply::OwnedRemotePlan(plan)}),
        Some(Action::OwnedRemoteConfirm(q)) if git.is_some()&&ctx.is_none()&&owned_remote.is_some()=>{
            let (status,session)=Box::pin(owned_remote.unwrap().confirm(q,r.generation,cancel)).await;
            update=Update::OwnedRemote(Some(session));status.map(Reply::OwnedRemoteStatus)
        },
        Some(Action::OwnedProtectedReview(q)) if git.is_some()&&ctx.is_none()=>{
            if let Some(session)=owned_remote{
                let (result,session)=Box::pin(session.protected_review(q,cancel)).await;
                update=Update::OwnedRemote(Some(session));result.map(Reply::OwnedProtectedReviewObservation)
            }else{Box::pin(git.unwrap().owned_protected_review(q,cancel)).await.map(Reply::OwnedProtectedReviewObservation)}
        },
        Some(Action::OwnedRemoteResultQuery(q)) if git.is_some()&&ctx.is_none()=>{
            if let Some(session)=owned_remote{
                let (result,session)=Box::pin(session.result_query(q,cancel)).await;
                update=Update::OwnedRemote(Some(session));result.map(Reply::OwnedRemoteResultObservation)
            }else{Box::pin(git.unwrap().owned_remote_result_query(q,cancel)).await.map(Reply::OwnedRemoteResultObservation)}
        },
        Some(Action::OwnedRemoteRecheck(q)) if git.is_some()&&ctx.is_none()=>{
            if let Some(session)=owned_remote{
                let (status,session)=Box::pin(session.recheck(q,r.generation,cancel)).await;
                update=Update::OwnedRemote(Some(session));status.map(Reply::OwnedRemoteStatus)
            }else{Box::pin(git.unwrap().owned_remote_recover(q,cancel)).await.map(Reply::OwnedRemoteStatus)}
        },
        Some(Action::OwnedFetchProfile(_)|Action::OwnedRemotePrepare(_)|Action::OwnedRemoteConfirm(_)|Action::OwnedRemoteRecheck(_)|Action::OwnedRemoteResultQuery(_)|Action::OwnedProtectedReview(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通打开的仓库没有应用自有远端能力")),
        Some(Action::OrdinaryStashKeepPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);
            Box::pin(git.unwrap().ordinary_stash_keep_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryBorn(Some(Box::new(session)));Reply::OrdinaryStashKeepPlan(p)})
        },
        Some(Action::OrdinaryStashKeepConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_born.as_ref().is_some_and(|s|s.is_stash())=>{
            match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>{let (result,s)=Box::pin((*ordinary_born.unwrap()).confirm(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryBorn(Some(Box::new(s)));result.map(Reply::OrdinaryStashKeepConfirm)},
                Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryStashKeepRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>Box::pin(OrdinaryBornSession::recover_stash(repo,identity,q,cancel)).await.map(Reply::OrdinaryStashKeepRecover),Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryAmendPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);
            Box::pin(git.unwrap().ordinary_amend_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryBorn(Some(Box::new(session)));Reply::OrdinaryAmendPlan(p)})
        },
        Some(Action::OrdinaryAmendConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_born.as_ref().is_some_and(|s|s.is_amend())=>{
            match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>{let (result,s)=Box::pin((*ordinary_born.unwrap()).confirm(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryBorn(Some(Box::new(s)));result.map(Reply::OrdinaryAmendConfirm)},
                Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryAmendRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>Box::pin(OrdinaryBornSession::recover_amend(repo,identity,q,cancel)).await.map(Reply::OrdinaryAmendRecover),Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryBornFourPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);
            Box::pin(git.unwrap().ordinary_born_four_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryBorn(Some(Box::new(session)));Reply::OrdinaryBornFourPlan(p)})
        },
        Some(Action::OrdinaryBornFourConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_born.as_ref().is_some_and(|s|s.is_four()&&!s.is_amend()&&!s.is_stash())=>{
            match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>{let (result,s)=Box::pin((*ordinary_born.unwrap()).confirm_four(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryBorn(Some(Box::new(s)));result.map(Reply::OrdinaryBornFourConfirm)},
                Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryBornFourRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>Box::pin(OrdinaryBornSession::recover_four(repo,identity,q,cancel)).await.map(Reply::OrdinaryBornFourRecover),Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryBornPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);
            Box::pin(git.unwrap().ordinary_born_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryBorn(Some(Box::new(session)));Reply::OrdinaryBornPlan(p)})
        },
        Some(Action::OrdinaryBornConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_born.as_ref().is_some_and(|s|!s.is_four()&&!s.is_amend()&&!s.is_stash())=>{
            match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>{let (result,s)=Box::pin((*ordinary_born.unwrap()).confirm(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryBorn(Some(Box::new(s)));result.map(Reply::OrdinaryBornConfirm)},
                Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryBornRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_born);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>Box::pin(OrdinaryBornSession::recover(repo,identity,q,cancel)).await.map(Reply::OrdinaryBornRecover),Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryBornFourPlan(_)|Action::OrdinaryBornFourConfirm(_)|Action::OrdinaryBornFourRecover(_)|Action::OrdinaryBornPlan(_)|Action::OrdinaryBornConfirm(_)|Action::OrdinaryBornRecover(_)|Action::OrdinaryAmendPlan(_)|Action::OrdinaryAmendConfirm(_)|Action::OrdinaryAmendRecover(_)|Action::OrdinaryStashKeepPlan(_)|Action::OrdinaryStashKeepConfirm(_)|Action::OrdinaryStashKeepRecover(_))=>Err(git::failure(ErrorCode::Unsupported,"普通后续提交需要已打开的直接仓库和明确候选")),
        Some(Action::OrdinaryFirstHookPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);Box::pin(git.unwrap().ordinary_first_hook_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryFirst(Some(Box::new(session)));Reply::OrdinaryFirstHookPlan(p)})
        },
        Some(Action::OrdinaryFirstHookConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_first.is_some()=>{
            let tree=q.confirmation.as_ref().map(|v|v.tree_id.clone()).unwrap_or_default();match git.unwrap().ordinary_first_context(&ctx.unwrap(),&tree){Ok((repo,identity))=>{let(result,s)=Box::pin((*ordinary_first.unwrap()).confirm_hook(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryFirst(Some(Box::new(s)));result.map(Reply::OrdinaryFirstHookConfirm)},Err(e)=>Err(e)}
        },
        Some(Action::OrdinaryFirstHookRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){Ok((repo,identity))=>Box::pin(OrdinaryFirstSession::recover_hook(repo,identity,q,cancel)).await.map(Reply::OrdinaryFirstHookRecover),Err(e)=>Err(e)}
        },
        Some(Action::OrdinaryFirstHookPlan(_)|Action::OrdinaryFirstHookConfirm(_)|Action::OrdinaryFirstHookRecover(_))=>Err(git::failure(ErrorCode::Unsupported,"仅允许明确受信任并审计的固定提交摘要钩子")),
        Some(Action::OrdinaryFirstFourPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);
            Box::pin(git.unwrap().ordinary_first_four_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryFirst(Some(Box::new(session)));Reply::OrdinaryFirstFourPlan(p)})
        },
        Some(Action::OrdinaryFirstFourConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_first.is_some()=>{
            match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>{let (result,s)=Box::pin((*ordinary_first.unwrap()).confirm_four(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryFirst(Some(Box::new(s)));result.map(Reply::OrdinaryFirstFourConfirm)},
                Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryFirstFourRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>Box::pin(OrdinaryFirstSession::recover_four(repo,identity,q,cancel)).await.map(Reply::OrdinaryFirstFourRecover),Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryFirstFourPlan(_)|Action::OrdinaryFirstFourConfirm(_)|Action::OrdinaryFirstFourRecover(_))=>Err(git::failure(ErrorCode::Unsupported,"首次提交需要已打开的直接仓库和明确候选")),
        Some(Action::OrdinaryFirstMultiPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);
            Box::pin(git.unwrap().ordinary_first_multi_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryFirst(Some(Box::new(session)));Reply::OrdinaryFirstMultiPlan(p)})
        },
        Some(Action::OrdinaryFirstMultiConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_first.is_some()=>{
            match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>{let (result,s)=Box::pin((*ordinary_first.unwrap()).confirm_multi(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryFirst(Some(Box::new(s)));result.map(Reply::OrdinaryFirstMultiConfirm)},
                Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryFirstMultiRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>Box::pin(OrdinaryFirstSession::recover_multi(repo,identity,q,cancel)).await.map(Reply::OrdinaryFirstMultiRecover),Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryFirstMultiPlan(_)|Action::OrdinaryFirstMultiConfirm(_)|Action::OrdinaryFirstMultiRecover(_))=>Err(git::failure(ErrorCode::Unsupported,"首次提交需要已打开的直接仓库和明确候选")),
        Some(Action::OrdinaryFirstPlan(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);
            Box::pin(git.unwrap().ordinary_first_plan(&ctx.unwrap(),q,r.generation,cancel)).await.map(|(p,session)|{update=Update::OrdinaryFirst(Some(Box::new(session)));Reply::OrdinaryFirstPlan(p)})
        },
        Some(Action::OrdinaryFirstConfirm(q)) if git.is_some()&&ctx.is_some()&&ordinary_first.is_some()=>{
            match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>{let (result,s)=Box::pin((*ordinary_first.unwrap()).confirm(repo,identity,q,r.generation,cancel)).await;update=Update::OrdinaryFirst(Some(Box::new(s)));result.map(Reply::OrdinaryFirstConfirm)},
                Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryFirstRecover(q)) if git.is_some()&&ctx.is_some()=>{
            drop(ordinary_first);match git.unwrap().ordinary_first_context(&ctx.unwrap(),&q.tree_id){
                Ok((repo,identity))=>Box::pin(OrdinaryFirstSession::recover(repo,identity,q,cancel)).await.map(Reply::OrdinaryFirstRecover),Err(e)=>Err(e)
            }
        },
        Some(Action::OrdinaryFirstPlan(_)|Action::OrdinaryFirstConfirm(_)|Action::OrdinaryFirstRecover(_))=>Err(git::failure(ErrorCode::Unsupported,"首次提交需要已打开的直接仓库和明确候选")),
        Some(Action::OwnedFirstPlan(q)) if git.is_some()&&ctx.is_none()=>
            Box::pin(git.unwrap().owned_first_plan(q,r.generation,cancel)).await.map(|(plan,session)|{update=Update::Owned(Some(session));Reply::OwnedFirstPlan(plan)}),
        Some(Action::OwnedFirstConfirm(q)) if git.is_some()&&ctx.is_none()&&owned.is_some()=>{
            let (status,session)=Box::pin(owned.unwrap().confirm(q,r.generation,cancel)).await;
            update=Update::Owned(Some(session));status.map(Reply::OwnedFirstConfirm)
        },
        Some(Action::OwnedFirstRecover(q)) if git.is_some()&&ctx.is_none()=>
            Box::pin(OwnedSession::recover(q,cancel)).await.map(Reply::OwnedFirstRecover),
        Some(Action::OwnedFirstPlan(_)|Action::OwnedFirstConfirm(_)|Action::OwnedFirstRecover(_))=>
            Err(git::failure(ErrorCode::Unsupported,"普通打开的仓库没有应用自有写入能力")),
        Some(Action::StageConfirm(_))=>Err(git::failure(ErrorCode::Unsupported,"暂存写事务尚未开放")),
        Some(Action::WorktreeStatus(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().worktree_status(&ctx.unwrap(), workspace, q, cancel)).await.map(|(result, state)| {
                update = Update::Workspace(Some(state));
                Reply::WorktreeStatus(result)
            })
        },
        Some(Action::StagedPreview(q)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().staged_preview(&ctx.unwrap(),&q,cancel)).await.map(Reply::StagedPreview)
        },
        Some(Action::UnstagePreview(q)) if git.is_some() && ctx.is_some() => {
            let mut c = ctx.unwrap();
            let page = Box::pin(git.unwrap().unstage_preview(&mut c, &q, r.request_id, cancel)).await;
            if page.is_ok() || (q.offset > 0 && matches!(&page, Err(e) if e.code == ErrorCode::Busy as i32)) {
                if page.is_err() { c.suspend_unstage(); }
                update = Update::Repository(c);
            }
            page.map(Reply::UnstagePreview)
        },
        Some(Action::UnstageRecheck(q)) if git.is_some() && ctx.is_some() => {
            let mut c = ctx.unwrap();
            let rechecked = Box::pin(git.unwrap().unstage_recheck(&mut c, q, r.request_id, cancel)).await;
            if rechecked.is_ok() || matches!(&rechecked, Err(e) if e.code == ErrorCode::Busy as i32) {
                update = Update::Repository(c);
            }
            rechecked.map(Reply::UnstageRechecked)
        },
        Some(Action::UnstageDraft(q)) if git.is_some() && ctx.is_some() => {
            let mut c = ctx.unwrap();
            let draft = Box::pin(git.unwrap().unstage_draft(&c, q, cancel)).await;
            if matches!(&draft, Err(e) if e.code == ErrorCode::Busy as i32) {
                c.suspend_unstage();
                update = Update::Repository(c);
            } else if draft.is_ok() || matches!(&draft, Err(e) if e.code == ErrorCode::InvalidRequest as i32) {
                update = Update::Repository(c);
            }
            draft.map(Reply::UnstageDraft)
        },
        Some(Action::FilePreview(q)) if git.is_some() && ctx.is_some() => {
            let mut c=ctx.unwrap();
            Box::pin(git.unwrap().file_preview(&mut c,&q,cancel)).await.map(|page|{
                update=Update::Repository(c);Reply::FilePreview(page)
            })
        },
        Some(Action::Detail(d)) if git.is_some() && ctx.is_some() => {
            Box::pin(git.unwrap().detail(&ctx.unwrap(), &d, cancel)).await.map(Reply::Detail)
        },
        Some(Action::BackupInspect(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().backup_inspect(&ctx.unwrap(),q,cancel)).await.map(Reply::BackupInspect),
        Some(Action::BackupRestorePrecheck(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().backup_restore_precheck(&ctx.unwrap(),q,cancel)).await.map(Reply::BackupRestorePrecheck),
        Some(Action::WriteOccupancy(q)) if git.is_some() && ctx.is_some() => Box::pin(git.unwrap().write_occupancy(&ctx.unwrap(),&q,cancel)).await.map(Reply::WriteOccupancy),
        Some(Action::FirstCommitReview(_)|Action::FirstCommitConfirm(_)|Action::FirstCommitStatus(_)|Action::FirstCommitReconcile(_)) => Err(git::failure(ErrorCode::Unsupported, "写事务尚未开放")),
        _ => Err(git::failure(ErrorCode::InvalidRequest, "请先握手并打开可信仓库"))
    };
    Completion { response: reply(&r, result.unwrap_or_else(Reply::Failure)), update }
}

async fn send(out: &mut io::Stdout, mut r: Response) -> std::io::Result<()> {
    if r.encoded_len() > framing::MAX_FRAME {
        r.result = Some(Reply::Failure(git::failure(ErrorCode::ResourceLimit, "响应超过安全预算")));
    }
    framing::write(out, &r).await
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    // Separate reader task: select! must not cancel mid-frame reads.
    let (tx, mut rx) = mpsc::channel::<Request>(4);
    tokio::spawn(async move {
        let mut stdin = io::stdin();
        while let Ok(Some(r)) = framing::read(&mut stdin).await {
            if tx.send(r).await.is_err() { break; }
        }
    });
    let mut out = io::stdout();
    let mut git: Option<Git> = None;
    let mut ctx: Option<Context> = None;
    let mut workspace: Option<WorkspaceRead> = None;
    let mut owned:Option<OwnedSession>=None;
    let mut stage:Option<StageSession>=None;
    let mut owned_remote:Option<OwnedRemoteSession>=None;
    let mut branch:Option<BranchSession>=None;
    let mut nav:Option<NavSession>=None;
    let mut revert:Option<Box<RevertSession>>=None;
    let mut replay:Option<Box<ReplaySession>>=None;
    let mut ordinary_first:Option<Box<OrdinaryFirstSession>>=None;
    let mut ordinary_born:Option<Box<OrdinaryBornSession>>=None;
    let mut active: Option<Active> = None;
    let mut scoped_receipt_request_id:Option<u64>=None;
    let mut last_id = 0;
    let mut idle_pending = false;
    loop {
        enum Event { IdleIndex, Request(Option<Request>), Complete(std::result::Result<Completion, tokio::task::JoinError>) }
        let event = if let Some(a) = active.as_mut() {
            tokio::select! {
                request = rx.recv() => Event::Request(request),
                result = &mut a.worker => Event::Complete(result)
            }
        } else if idle_pending {
            tokio::select! {
                biased;
                request = rx.recv() => Event::Request(request),
                _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => Event::IdleIndex
            }
        } else { Event::Request(rx.recv().await) };
        match event {
            Event::IdleIndex => {
                idle_pending = false;
                if let Some(c) = ctx.as_ref() { c.schedule_index_idle(); }
            },
            Event::Request(None) => {
                if let Some(a) = active.take() {
                    let _ = a.cancel.send(true);
                    let _ = a.worker.await;
                }
                break;
            },
            Event::Request(Some(r)) => {
                if r.request_id == 0 || r.request_id <= last_id {
                    send(&mut out, error(&r, ErrorCode::InvalidRequest, "请求标识必须单调递增")).await?;
                    continue;
                }
                last_id = r.request_id;
                if let Some(Action::Cancel(c)) = &r.action {
                    // A completed scoped prepare can be declined by its own
                    // request ID. Retire only this independent read authority;
                    // ordinary mutation cancellation is unchanged.
                    let retired=scoped_receipt_request_id==Some(c.target_request_id);
                    if retired{
                        scoped_receipt_request_id=None;
                        if let Some(ctx)=ctx.as_mut(){ctx.discard_replacement_offer();ctx.discard_static_export();ctx.discard_storage_pack_export();ctx.discard_storage_stream_export();ctx.discard_ordinary_receiver_import();ctx.discard_ordinary_local_publish();ctx.discard_ordinary_association();ctx.discard_selected_live_hash();ctx.discard_ordinary_upstream();ctx.discard_live_remote();ctx.discard_live_fetch();ctx.discard_ftp_mirror_observation();}
                    }
                    let accepted = retired||active.as_ref().is_some_and(|a| {
                        a.id == c.target_request_id && a.cancel.send(true).is_ok()
                    });
                    send(&mut out, reply(&r, Reply::Cancel(CancelAccepted { target_request_id: c.target_request_id, accepted }))).await?;
                    continue;
                }
                // Exact progress queries neither cancel nor redispatch the
                // original operation and never change its request/generation.
                if let Some(Action::OwnedNavProgress(q))=&r.action{
                    if let Some(a)=active.as_ref(){
                        let result=a.nav_progress.as_ref().ok_or_else(||git::failure(ErrorCode::Busy,"已有其他任务运行"))
                            .and_then(|o|o.read(q)).map(Reply::OwnedNavProgress).unwrap_or_else(Reply::Failure);
                        send(&mut out,reply(&r,result)).await?;continue;
                    }
                    if let Some(result)=nav.as_ref().and_then(|n|n.selected_progress(q)){
                        send(&mut out,reply(&r,result.map(Reply::OwnedNavProgress).unwrap_or_else(Reply::Failure))).await?;continue;
                    }
                }
                if let Some(a)=active.as_ref() {
                    // A newer valid request is a selection boundary even if
                    // the core is concurrently busy preparing/reading one of
                    // these scoped one-shot receipts. Suppress its late result
                    // and do not reinstall an obsolete receipt.
                    if a.scoped_read_selection{let _=a.cancel.send(true);}
                    send(&mut out, error(&r, ErrorCode::Busy, "已有查询运行，请取消或等待")).await?;
                    continue;
                }
                scoped_receipt_request_id=None;
                // Only the selected read-only terminal refresh worker can
                // observe the previous physical identity. All live controller
                // authority is still invalidated before any new open attempt.
                let terminal_return_context=if matches!(&r.action,Some(Action::Open(q)) if q.terminal_return.is_some()){ctx.take()}else{None};
                // A new open attempt invalidates the previous context, even if opening fails.
                if matches!(&r.action, Some(Action::Open(_)|Action::InitExistingOpen(_))) { ctx = None;owned=None;stage=None;owned_remote=None;branch=None;nav=None;revert=None;replay=None;ordinary_first=None;ordinary_born=None; }
                if matches!(&r.action,Some(Action::FilePreview(q)) if q.snapshot_id.is_empty()) ||
                    matches!(&r.action,Some(Action::ObjectMetadata(q)) if q.preview.is_none()) ||
                    matches!(&r.action,Some(Action::AuditedUnbornOperation(_)|Action::SelectedLiveHashRead(_)|Action::SelectedLiveHashPrepare(_)|Action::SelectedStreamTarget(_)|Action::MigrationTargetReview(_)|Action::UnbornUnstageStatus(_)|Action::UnbornUnstageReview(_)|Action::UnbornUnstagePreview(_)|Action::UnbornUnstageConfirm(_)|Action::UnbornUnstageBackup(_)|Action::OrdinaryAssociationPrepare(_)|Action::OrdinaryAssociationRead(_)|Action::OrdinaryUpstreamPrepare(_)|Action::OrdinaryUpstreamRead(_)|Action::UnbornSharedRuleReview(_)|Action::UnbornStagePreview(_)|Action::UnbornStageReview(_)|Action::UnbornStageBackup(_)|Action::UnbornStageConfirm(_)|Action::UnbornStageStatus(_)|Action::OrdinaryRebaseAction(_)|Action::ControlledImportPrepare(_)|Action::ControlledImportConfirm(_)|Action::ControlledImportRecheck(_)|Action::OrdinaryReceiverImportPrepare(_)|Action::OrdinaryReceiverImportConfirm(_)|Action::OrdinaryReceiverImportRecheck(_)|Action::OrdinaryLocalPublishPrepare(_)|Action::OrdinaryLocalPublishConfirm(_)|Action::OrdinaryLocalPublishRecheck(_)|Action::OrdinaryTrackingPrepare(_)|Action::OrdinaryTrackingConfirm(_)|Action::OrdinaryTrackingRecheck(_)|Action::LiveFetchPublishPrepare(_)|Action::LiveFetchPublishConfirm(_)|Action::LiveFetchPublishRecheck(_)|Action::DurableRestoreTarget(_)|Action::OrdinaryStagePreview(_)|Action::OrdinaryStageBuild(_)|Action::OrdinaryStagePublicationReview(_)|Action::OrdinaryStagePublicationBackup(_)|Action::OrdinaryStagePublicationConfirm(_)|Action::OrdinaryStagePublicationStatus(_)|Action::LiveFetchPreview(_)|Action::LiveRemotePrepare(_)|Action::LiveRemoteRead(_)|Action::RawWorktreePrepare(_)|Action::RawWorktreeRead(_)|Action::OrdinaryTwoLayer(_)|Action::DurableBackupExport(_)|Action::DurableBackupRestore(_)|Action::OrdinaryFileKeys(_)|Action::OrdinaryFilePlan(_)|Action::OrdinaryMoveConflictRead(_)|Action::OrdinaryFileRecheck(_)|Action::OrdinaryStashChoices(_)|Action::SelectedAuthPrepare(_)|Action::SelectedAuthRun(_)|Action::PrivateAuth(_)|Action::PrivateClone(_)|Action::AdvancedLog(_)|Action::IgnoreEditorOpen(_)|Action::IgnoreEditorPreview(_)|Action::IgnoreEditorSave(_)|Action::IgnoreEditorAdvance(_)|Action::UndoPreflight(_)|Action::UndoBackup(_)|Action::TransportSecurity(_)|Action::ResetRehearsal(_)|Action::ResetReadbackPrepare(_)|Action::ResetReadback(_)|Action::BranchProtection(_)|Action::FileOperationPlan(_)|Action::FileOperationRead(_)|Action::FileOperationBackup(_)|Action::FileOperationExecute(_)|Action::FileOperationCleanRecheck(_)|Action::LiveIgnore(_)|Action::CommitIgnore(_)|Action::CollaborationLocal(_)|Action::SnapshotExport(_)|Action::WorktreeAddReview(_)|Action::WorktreeOpen(_)|Action::RecoveryLive(_)|Action::RecoveryLabStart(_)|Action::RecoveryLabQuery(_)|Action::RecoveryLabResolve(_)|Action::RecoveryLabBackup(_)|Action::RecoveryLabAction(_)|Action::RecoveryLabOutcome(_)|Action::ComponentDiagnostic(_)|Action::MergeStrategy(_)|Action::ConnectionSecurity(_)|Action::MigrationBridge(_)|Action::MigrationQuilt(_)|Action::MigrationCvs(_)|Action::MigrationTool(_)|Action::MigrationWeb(_)|Action::IndexConflict(_)|Action::Mailmap(_)|Action::StorageStream(_)|Action::StorageStreamImport(_)|Action::StorageStaticInfo(_)|Action::StorageCapability(_)|Action::StoragePack(_)|Action::StorageIndex(_)|Action::StorageUnpack(_)|Action::SelectedPackUnpack(_)|Action::IndexObject(_)|Action::PrivateExport(_)|Action::TreeConstruct(_)|Action::CommitConstruct(_)|Action::TreeIndexDiff(_)|Action::ObjectPairDiff(_)|Action::PatchExport(_)|Action::PatchInput(_)|Action::RevisionFormat(_)|Action::IdentityVariable(_)|Action::IdentityLocalDraftRead(_)|Action::TextPresentation(_)|Action::ArchiveOrigin(_)|Action::ThreeWayFile(_)|Action::MergeMessage(_)|Action::RefUpdateReview(_)|Action::SymbolicQuery(_)|Action::RevisionRange(_)|Action::RevisionResolve(_)|Action::RefStorage(_)|Action::RefLookup(_)|Action::CherryReview(_)|Action::ObjectInspect(_)|Action::ObjectPrefix(_)|Action::IndexInspect(_)|Action::MaintenanceSpace(_)|Action::MaintenancePack(_)|Action::MaintenanceIndex(_)|Action::MaintenancePrunePacked(_)|Action::MaintenanceRepackPreview(_)|Action::MaintenancePackRefsPreview(_)|Action::MaintenanceExpiry(_)|Action::MaintenanceTask(_)|Action::EnrollmentPreflight(_)|Action::MaintenanceDiagnosticArchive(_)|Action::MaintenanceIssueDraft(_)|Action::MaintenanceGcPlan(_)|Action::MaintenanceRedundant(_)|Action::MaintenanceGraph(_)|Action::MaintenanceMidx(_)|Action::MaintenanceIntegrity(_)|Action::RepositoryStructure(_)|Action::BackupInspect(_)|Action::BackupRestorePrecheck(_)|Action::WriteOccupancy(_)|Action::FileHash(_)|Action::RefNameCheck(_)|Action::ReplacementPrivate(_)|Action::StorageStreamPublish(_)|Action::Replacements(_)|Action::ExistingNoteCompare(_)|Action::CommitNote(_)|Action::LocalConfig(_)|Action::RemoteEndpointDraft(_)|Action::RemoteReview(_)|Action::ConfigDraft(_)|Action::MaintenanceConfig(_)|Action::AliasConfig(_)|Action::RemoteConfig(_)|Action::LargeFiles(_)|Action::ExactRefs(_)|Action::TagSignatureReview(_)|Action::StoragePackPublish(_)|Action::SignatureMetadata(_)|Action::CommitSshVerify(_)|Action::LiveAttributes(_)|Action::CommitAttributes(_)|Action::Contributors(_)|Action::VersionDescription(_)|Action::BisectDraft(_)|Action::Detail(_)|Action::HistorySearch(_)|Action::RefList(_)|Action::BranchSelection(_)|Action::BranchComparison(_)|Action::BranchDraft(_)|Action::ResetRisk(_)|Action::TagDraft(_)|Action::SwitchRisk(_)|Action::RebasePlan(_)|Action::RebaseReview(_)|Action::CommitContentSearch(_)|Action::CommitFileContext(_)|Action::HistoricalChanges(_)|Action::LastModified(_)|Action::CommitTree(_)|Action::CommitLineScope(_)|Action::StorageStaticExport(_)|Action::CommitBlame(_)|Action::TrackingDraft(_)|Action::CommitAncestors(_)|Action::PrivateSquash(_)|Action::MergePreview(_)|Action::CherryPickPreview(_)|Action::RevertPreview(_)|Action::WorktreeList(_)|Action::SubmoduleList(_)|Action::FileHistory(_)|Action::MergeConflict(_)|Action::PatchIdentity(_)|Action::PatchEquivalence(_)|Action::PatchRange(_)|Action::CommitReview(_)|Action::AmendDraft(_)|Action::Staged(_)|Action::StagedPreview(_)|
                        Action::UnstagePreview(_)|Action::UnstageDraft(_)|Action::UnstageRecheck(_)|Action::PrepareHistoryIndex(_)|
                        Action::Tracked(_)|Action::WorktreePreview(_)|Action::WorktreeStatus(_))) {
                    if let Some(c)=ctx.as_mut(){c.discard_preview();}
                }
                if matches!(&r.action, Some(Action::PrepareHistoryIndex(_))) {
                    if let Some(c) = ctx.as_mut() { c.discard_index(); }
                }
                if !matches!(&r.action,Some(Action::RebaseReview(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_rebase_plan();}
                }
                if !matches!(&r.action,Some(Action::MergeConflict(_)|Action::ThreeWayFile(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_merge_preview();}
                }
                let (cancel, receiver) = watch::channel(false);
                let id = r.request_id;
                // BUSY can retain a frozen cursor for explicit rechecking.
                // A canceled request, navigation or a new first page retires it.
                if !matches!(&r.action,Some(Action::ConfigDraft(q)) if q.explicitly_compare_direct_boolean&&q.previous_observation_request_id!=0){if let Some(c)=ctx.as_mut(){c.discard_config_draft_observation();}}
                if !matches!(&r.action,Some(Action::TransportSecurity(q)) if q.explicitly_observe_ftp_mirror&&q.previous_ftp_observation_request_id!=0){
                    if let Some(c)=ctx.as_mut(){c.discard_ftp_mirror_observation();}
                }
                if !matches!(&r.action,Some(Action::ResetReadback(_))){if let Some(c)=ctx.as_mut(){c.discard_reset_readback();}}
                if !matches!(&r.action,Some(Action::RawWorktreeRead(_)|Action::OrdinaryStagePreview(_)|Action::OrdinaryTwoLayer(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_raw_plan();}
                }
                if !matches!(&r.action,Some(Action::OrdinaryStageBuild(_)|Action::OrdinaryStagePublicationReview(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_stage_plan();}
                }
                // A fresh review is a new authorization boundary. Failure or
                // cancellation must not leave an earlier backed-up plan live.
                if matches!(&r.action,Some(Action::OrdinaryConflictIndexReview(_)|Action::OrdinaryManualConflictReview(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_conflict_index();}}
                if matches!(&r.action,Some(Action::OrdinaryFileDeleteReview(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_file_delete();}}
                if !matches!(&r.action,Some(Action::OrdinaryMoveBackup(_)|Action::OrdinaryMoveRecheck(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_move();}}
                if matches!(&r.action,Some(Action::OrdinaryCleanReview(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_clean();}}
                if matches!(&r.action,Some(Action::OrdinaryUntrackReview(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_untrack();}
                }
                if matches!(&r.action,Some(Action::OrdinaryRestoreReview(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_restore();}
                }
                if matches!(&r.action,Some(Action::OrdinaryUnstageReview(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_unstage();}
                }
                if matches!(&r.action,Some(Action::OrdinaryCleanReview(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_clean();}
                }
                if matches!(&r.action,Some(Action::OrdinaryUnstageLinesPreview(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_unstage_lines();}
                }
                if !matches!(&r.action,Some(Action::OrdinaryBranchConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_branch();}}
                if !matches!(&r.action,Some(Action::OrdinaryLightweightTagConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_lightweight_tag();}}
                if !matches!(&r.action,Some(Action::OrdinaryNoteConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_note();}}
                if !matches!(&r.action,Some(Action::OrdinaryAnnotatedTagConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_annotated_tag();}}
                if !matches!(&r.action,Some(Action::OrdinaryHistoricalBranchConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_historical_branch();}}
                if !matches!(&r.action,Some(Action::UnbornUnstageReview(_)|Action::UnbornStageReview(_)))&&!matches!(audited_unborn_action(r.action.as_ref()),Some(AuditedUnbornAction::StageReview(_)|AuditedUnbornAction::UnstageReview(_))){if let Some(c)=ctx.as_mut(){c.discard_unborn_stage_preview();}}
                if !matches!(&r.action,Some(Action::UnbornUnstageBackup(_)|Action::UnbornStageBackup(_)|Action::UnbornUnstageConfirm(_)|Action::UnbornStageConfirm(_)|Action::UnbornUnstageStatus(_)|Action::UnbornStageStatus(_)))&&!matches!(audited_unborn_action(r.action.as_ref()),Some(AuditedUnbornAction::StageBackup(_)|AuditedUnbornAction::UnstageBackup(_)|AuditedUnbornAction::StageConfirm(_)|AuditedUnbornAction::UnstageConfirm(_)|AuditedUnbornAction::StageStatus(_)|AuditedUnbornAction::UnstageStatus(_))){if let Some(c)=ctx.as_mut(){c.discard_unborn_stage_publication();}}
                if !matches!(&r.action,Some(Action::OrdinaryStagePublicationBackup(_)|Action::OrdinaryStagePublicationConfirm(_)|Action::OrdinaryStagePublicationStatus(_))){
                    if let Some(c)=ctx.as_mut(){c.discard_ordinary_stage_publication();}
                }
                if !matches!(&r.action,Some(Action::OrdinaryRenameConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_rename();}}
                if !matches!(&r.action,Some(Action::OrdinaryDeleteConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_delete();}}
                if !matches!(&r.action,Some(Action::OrdinaryDetachedConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_detached();}}
                if !matches!(&r.action,Some(Action::OrdinaryTagDetachConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_tag_detach();}}
                if !matches!(&r.action,Some(Action::OrdinarySameTipSwitchConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_same_tip_switch();}}
                if !matches!(&r.action,Some(Action::OrdinaryIgnoreCreateConfirm(_)))&&!matches!(audited_unborn_action(r.action.as_ref()),Some(AuditedUnbornAction::IgnoreConfirm(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_ignore_create();}}
                if !matches!(&r.action,Some(Action::ReplacementPrivate(q)) if !q.prepare_only){if let Some(c)=ctx.as_mut(){c.discard_replacement_offer();}}
                let mut worker_ctx = terminal_return_context.or_else(||ctx.clone());
                // Consume the old read-only mirror seal in the controller
                // before dispatch; only the matching worker clone can use
                // it, and failure/cancellation cannot reinstall it.
                if let Some(c)=ctx.as_mut(){c.discard_ftp_mirror_observation();}
                // Retire one-shot private replacement consent before worker
                // launch, even if confirmation fails or is canceled.
                if let Some(c)=ctx.as_mut(){c.discard_replacement_offer();}
                if matches!(&r.action,Some(Action::OrdinaryMoveRecheck(_))){if let Some(c)=ctx.as_mut(){c.discard_ordinary_move();}}
                // One-shot static ZIP offer; any subsequent query or failed
                // confirmation retires the original before dispatch.
                if let Some(c)=ctx.as_mut(){c.discard_static_export();c.discard_storage_pack_export();c.discard_storage_stream_export();}
                if !matches!(&r.action,Some(Action::StorageStaticExport(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_static_export();}}
                if !matches!(&r.action,Some(Action::StoragePackPublish(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_storage_pack_export();}}
                if !matches!(&r.action,Some(Action::StorageStreamPublish(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_storage_stream_export();}}
                if let Some(c)=ctx.as_mut(){c.discard_ordinary_ignore_create();}
                if let Some(c)=ctx.as_mut(){c.discard_ordinary_branch();c.discard_ordinary_lightweight_tag();c.discard_ordinary_note();c.discard_ordinary_annotated_tag();c.discard_ordinary_historical_branch();c.discard_ordinary_rename();c.discard_ordinary_delete();c.discard_ordinary_detached();c.discard_ordinary_same_tip_switch();c.discard_ordinary_tag_detach();}
                // Single use: consume the prior plan before spawning a worker,
                // even if a read is refused, canceled or the task panics.
                if let Some(c) = ctx.as_mut() { c.discard_unstage();c.discard_ordinary_raw_plan();c.discard_ordinary_stage_plan();c.discard_reset_readback();c.discard_unborn_stage_preview(); }
                // One-shot read consent; any navigation/query invalidates prepare.
                if let Some(c)=ctx.as_mut(){c.discard_ordinary_receiver_import();c.discard_ordinary_local_publish();c.discard_ordinary_association();c.discard_selected_live_hash();c.discard_ordinary_upstream();c.discard_selected_auth();c.discard_live_remote();c.discard_live_fetch();c.discard_publication_offer();c.discard_publication_plan();c.discard_ordinary_offer();c.discard_ordinary_plan();c.discard_import_offer();c.discard_import_plan();}
                if !matches!(&r.action,Some(Action::OrdinaryAssociationRead(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_ordinary_association();}}
                if !matches!(&r.action,Some(Action::SelectedLiveHashRead(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_selected_live_hash();}}
                if !matches!(&r.action,Some(Action::OrdinaryUpstreamRead(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_ordinary_upstream();}}
                if !matches!(&r.action,Some(Action::SelectedAuthRun(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_selected_auth();}}
                if !matches!(&r.action,Some(Action::ControlledImportPrepare(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_import_offer();}}
                if !matches!(&r.action,Some(Action::ControlledImportConfirm(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_import_plan();}}
                if !matches!(&r.action,Some(Action::OrdinaryTrackingPrepare(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_ordinary_offer();}}
                if !matches!(&r.action,Some(Action::OrdinaryReceiverImportConfirm(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_ordinary_receiver_import();}}
                if !matches!(&r.action,Some(Action::OrdinaryLocalPublishConfirm(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_ordinary_local_publish();}}
                if !matches!(&r.action,Some(Action::OrdinaryTrackingConfirm(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_ordinary_plan();}}
                if !matches!(&r.action,Some(Action::LiveFetchPublishPrepare(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_publication_offer();}}
                if !matches!(&r.action,Some(Action::LiveFetchPublishConfirm(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_publication_plan();}}
                if !matches!(&r.action,Some(Action::LiveFetchPreview(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_live_fetch();}}
                if !matches!(&r.action,Some(Action::LiveRemoteRead(_))){if let Some(c)=worker_ctx.as_mut(){c.discard_live_remote();}}
                if !matches!(&r.action, Some(Action::UnstageDraft(_)|Action::UnstageRecheck(_))) &&
                    !matches!(&r.action, Some(Action::UnstagePreview(q)) if q.offset != 0) {
                    if let Some(c) = worker_ctx.as_mut() { c.discard_unstage(); }
                }
                let selection_id = match &r.action {
                    Some(Action::WorktreePreview(q)) => Some(q.selection_id),
                    Some(Action::WorktreeStatus(q)) => Some(q.selection_id),
                    Some(Action::StageCandidate(q))=>q.selection.as_ref().map(|s|s.selection_id),
                    _ => None,
                };
                let worker_workspace = workspace.take().filter(|_| selection_id.is_some());
                workspace = worker_workspace.as_ref().zip(selection_id)
                    .map(|(state, generation)| state.retire_page(generation));
                if matches!(&r.action,Some(Action::OwnedPolicyProbe(_)))&&(owned.is_some()||owned_remote.is_some()){
                    send(&mut out,error(&r,ErrorCode::Unsupported,"请在独立自有策略演练会话中操作")).await?;continue;
                }
                let policy_request=matches!(&r.action,Some(Action::OwnedPolicyProbe(_)));
                let remote_request=matches!(&r.action,Some(Action::OwnedFetchProfile(_)|Action::OwnedRemotePrepare(_)|Action::OwnedRemoteConfirm(_)|Action::OwnedRemoteRecheck(_)|Action::OwnedRemoteResultQuery(_)|Action::OwnedProtectedReview(_)|Action::OwnedUpstreamPrepare(_)|Action::OwnedUpstreamConfirm(_)|Action::OwnedUpstreamRecheck(_)));
                let replay_request=matches!(&r.action,Some(Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_)));
                let first_request=replay_request||matches!(&r.action,Some(Action::OwnedFirstPlan(_)|Action::OwnedFirstConfirm(_)|Action::OwnedFirstRecover(_)|Action::OwnedChangePlan(_)|Action::OwnedChangeConfirm(_)|Action::OwnedBranchPlan(_)|Action::OwnedBranchConfirm(_)|Action::OwnedBranchRecover(_)|Action::OwnedTagPlan(_)|Action::OwnedTagConfirm(_)|Action::OwnedTagRecover(_)|Action::OwnedSwitchPlan(_)|Action::OwnedSwitchConfirm(_)|Action::OwnedSwitchRecover(_)|Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_)));
                let branch_request=matches!(&r.action,Some(Action::OwnedBranchPlan(_)|Action::OwnedBranchConfirm(_)|Action::OwnedBranchRecover(_)));
                let nav_request=matches!(&r.action,Some(Action::OwnedTagPlan(_)|Action::OwnedTagConfirm(_)|Action::OwnedTagRecover(_)|Action::OwnedSwitchPlan(_)|Action::OwnedSwitchConfirm(_)|Action::OwnedSwitchRecover(_)));
                let revert_request=matches!(&r.action,Some(Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_)));
                // Each rehearsal owns a distinct core session; neither can
                // consume another capability or an ordinarily opened repo.
                if (policy_request&&(owned.is_some()||stage.is_some()||branch.is_some()||nav.is_some()||revert.is_some()||replay.is_some()||owned_remote.is_some()))||(remote_request&&(owned.is_some()||stage.is_some()||branch.is_some()||nav.is_some()||revert.is_some()||replay.is_some()))||(first_request&&owned_remote.is_some())||(first_request&&!branch_request&&!nav_request&&branch.is_some())||(first_request&&!nav_request&&nav.is_some())||(first_request&&!revert_request&&!replay_request&&revert.is_some())||(first_request&&!replay_request&&replay.is_some()){
                    send(&mut out,error(&r,ErrorCode::Unsupported,"请在独立应用自有会话中操作")).await?;continue;
                }
                let worker_owned=if matches!(&r.action,Some(Action::OwnedFirstConfirm(_)|Action::OwnedFirstPlan(_)|Action::OwnedChangePlan(_)|Action::OwnedChangeConfirm(_)|Action::OwnedBranchPlan(_)|Action::OwnedBranchConfirm(_)|Action::OwnedBranchRecover(_)|Action::OwnedTagPlan(_)|Action::OwnedTagConfirm(_)|Action::OwnedTagRecover(_)|Action::OwnedSwitchPlan(_)|Action::OwnedSwitchConfirm(_)|Action::OwnedSwitchRecover(_)|Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_)|Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_))){owned.take()}else{None};
                let worker_stage=if matches!(&r.action,Some(Action::OwnedChangePlan(_)|Action::OwnedChangeConfirm(_)|Action::OwnedBranchPlan(_)|Action::OwnedBranchConfirm(_)|Action::OwnedBranchRecover(_)|Action::OwnedTagPlan(_)|Action::OwnedTagConfirm(_)|Action::OwnedTagRecover(_)|Action::OwnedSwitchPlan(_)|Action::OwnedSwitchConfirm(_)|Action::OwnedSwitchRecover(_)|Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_)|Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_))){stage.take()}else{None};
                let worker_branch=if matches!(&r.action,Some(Action::OwnedBranchPlan(_)|Action::OwnedBranchConfirm(_)|Action::OwnedBranchRecover(_)|Action::OwnedTagPlan(_)|Action::OwnedTagConfirm(_)|Action::OwnedTagRecover(_)|Action::OwnedSwitchPlan(_)|Action::OwnedSwitchConfirm(_)|Action::OwnedSwitchRecover(_)|Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_)|Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_))){branch.take()}else{None};
                let nav_progress=match &r.action{Some(Action::OwnedSwitchConfirm(q))=>nav.as_ref().and_then(|s|s.progress_observer(q,r.generation)),_=>None};
                let worker_nav=if matches!(&r.action,Some(Action::OwnedTagPlan(_)|Action::OwnedTagConfirm(_)|Action::OwnedTagRecover(_)|Action::OwnedSwitchPlan(_)|Action::OwnedSwitchConfirm(_)|Action::OwnedSwitchRecover(_)|Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_)|Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_))){nav.take()}else{None};
                let worker_revert=if matches!(&r.action,Some(Action::OwnedRevertPlan(_)|Action::OwnedRevertConfirm(_)|Action::OwnedRevertRecover(_)|Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_))){revert.take()}else{None};
                let worker_replay=if matches!(&r.action,Some(Action::OwnedReplayPlan(_)|Action::OwnedReplayConfirm(_)|Action::OwnedReplayRecover(_))){replay.take()}else{None};
                let worker_remote=if remote_request{owned_remote.take()}else{None};
                let worker_ordinary_first=if matches!(&r.action,Some(Action::OrdinaryFirstHookPlan(_)|Action::OrdinaryFirstHookConfirm(_)|Action::OrdinaryFirstHookRecover(_)|Action::OrdinaryFirstFourPlan(_)|Action::OrdinaryFirstFourConfirm(_)|Action::OrdinaryFirstFourRecover(_)|Action::OrdinaryFirstPlan(_)|Action::OrdinaryFirstConfirm(_)|Action::OrdinaryFirstRecover(_)|Action::OrdinaryFirstMultiPlan(_)|Action::OrdinaryFirstMultiConfirm(_)|Action::OrdinaryFirstMultiRecover(_))){ordinary_first.take()}else{ordinary_first=None;None};
                let worker_ordinary_born=if matches!(&r.action,Some(Action::OrdinaryBornFourPlan(_)|Action::OrdinaryBornFourConfirm(_)|Action::OrdinaryBornFourRecover(_)|Action::OrdinaryBornPlan(_)|Action::OrdinaryBornConfirm(_)|Action::OrdinaryBornRecover(_)|Action::OrdinaryAmendPlan(_)|Action::OrdinaryAmendConfirm(_)|Action::OrdinaryAmendRecover(_)|Action::OrdinaryStashKeepPlan(_)|Action::OrdinaryStashKeepConfirm(_)|Action::OrdinaryStashKeepRecover(_))){ordinary_born.take()}else{ordinary_born=None;None};
                let mutation=mutation_outcome_required(r.action.as_ref());
                let private_clone_preflight=match &r.action{Some(Action::PrivateClone(q)) if q.preflight_only=>Some((r.generation,q.tree_id.clone(),q.branch.clone())),_=>None};
                let retire_untrack_on_cancel=matches!(&r.action,Some(Action::OrdinaryUntrackBackup(_)));
                let retire_restore_on_cancel=matches!(&r.action,Some(Action::OrdinaryRestoreBackup(_)));
                let retire_unstage_on_cancel=matches!(&r.action,Some(Action::OrdinaryUnstageBackup(_)));
                let retire_stage_on_cancel=matches!(&r.action,Some(Action::OrdinaryStagePublicationBackup(_)|Action::UnbornUnstageBackup(_)|Action::UnbornStageBackup(_)))||matches!(audited_unborn_action(r.action.as_ref()),Some(AuditedUnbornAction::StageBackup(_)|AuditedUnbornAction::UnstageBackup(_)));
                let retire_clean_on_cancel=matches!(&r.action,Some(Action::OrdinaryCleanBackup(_)));
                let retire_conflict_index_on_cancel=matches!(&r.action,Some(Action::OrdinaryConflictIndexBackup(_)|Action::OrdinaryManualConflictBackup(_)));
                let retire_file_delete_on_cancel=matches!(&r.action,Some(Action::OrdinaryFileDeleteBackup(_)));
                let retire_lines_on_cancel=matches!(&r.action,Some(Action::OrdinaryUnstageLinesBackup(_)));
                let scoped_read_selection=matches!(&r.action,Some(Action::ReplacementPrivate(q)) if q.prepare_only)||matches!(&r.action,Some(Action::TransportSecurity(q)) if q.explicitly_observe_ftp_mirror)||matches!(&r.action,Some(Action::StorageStream(_)|Action::StoragePack(_)|Action::StorageIndex(_)|Action::StorageStaticInfo(_)|Action::OrdinaryReceiverImportPrepare(_)|Action::OrdinaryLocalPublishPrepare(_)|Action::OrdinaryAssociationPrepare(_)|Action::OrdinaryAssociationRead(_)|Action::OrdinaryUpstreamPrepare(_)|Action::OrdinaryUpstreamRead(_)|Action::SelectedLiveHashPrepare(_)|Action::SelectedLiveHashRead(_)|Action::LiveRemotePrepare(_)|Action::LiveRemoteRead(_)));
                let worker = tokio::spawn(Box::pin(execute(r, git.clone(), worker_ctx, worker_workspace,worker_owned,worker_stage,worker_remote,worker_branch,worker_nav,worker_revert,worker_replay,worker_ordinary_first,worker_ordinary_born, receiver)));
                active = Some(Active { id, mutation, nav_progress, private_clone_preflight, scoped_read_selection, retire_untrack_on_cancel, retire_restore_on_cancel, retire_unstage_on_cancel, retire_stage_on_cancel, retire_clean_on_cancel, retire_file_delete_on_cancel, retire_conflict_index_on_cancel, retire_lines_on_cancel, cancel, worker });
            },
            Event::Complete(result) => {
                let a = active.take().expect("active worker");
                idle_pending = true;
                let completion = match result {
                    Ok(c) => c,
                    Err(_) => {
                        // Do not emit arbitrary panic information or retry.
                        break;
                    }
                };
                let was_canceled = *a.cancel.borrow();
                if was_canceled {
                    if a.retire_untrack_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_untrack();}}
                    if a.retire_restore_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_restore();}}
                    if a.retire_unstage_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_unstage();}}
                    if a.retire_stage_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_stage_publication();c.discard_unborn_stage_publication();}}
                    if a.retire_clean_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_clean();}}
                    if a.retire_conflict_index_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_conflict_index();}}
                    if a.retire_file_delete_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_file_delete();}}
                    if a.retire_lines_on_cancel{if let Some(c)=ctx.as_mut(){c.discard_ordinary_unstage_lines();}}
                    // Never reinstall a canceled session/plan. Durable recovery
                    // and status requests remain explicit, not replay permits.
                    let response=completion.response;
                    let retained=a.private_clone_preflight.as_ref().is_some_and(|(generation,tree,branch)|
                        response.request_id==a.id&&response.generation==*generation&&matches!(response.result.as_ref(),Some(Reply::Failure(f)) if f.private_clone_preflight.as_ref().is_some_and(|v|
                            v.attempt_request==a.id&&v.attempt_generation==*generation&&v.tree_id==*tree&&v.branch==*branch&&!v.native_clone_dispatched&&!v.private_directory_created)));
                    if retained{send(&mut out,response).await?;}else{send(&mut out,canceled_completion_response(response,a.mutation)).await?;}
                    continue;
                }
                // Remember the exact completed prepare for explicit idle
                // cancellation. Refused/unsupported plans have no receipt.
                scoped_receipt_request_id=match completion.response.result.as_ref(){
                    Some(Reply::ReplacementPrivate(p)) if p.status=="private_ready"&&p.plan_id.len()==32=>Some(a.id),
                    Some(Reply::StorageStaticInfo(p)) if p.export_plan_id.len()==32=>Some(a.id),
                    Some(Reply::StoragePack(p)) if p.export_plan_id.len()==32=>Some(a.id),
                    Some(Reply::StorageStream(p)) if p.export_plan_id.len()==32=>Some(a.id),
                    Some(Reply::StorageIndex(p)) if p.export_plan_id.len()==32=>Some(a.id),
                    Some(Reply::OrdinaryReceiverImportPlan(p)) if p.challenge.len()==32=>Some(a.id),
                    Some(Reply::OrdinaryLocalPublishPlan(p)) if p.challenge.len()==32=>Some(a.id),
                    Some(Reply::OrdinaryAssociationPlan(p)) if p.receipt_id.len()==32=>Some(a.id),
                    Some(Reply::OrdinaryUpstreamPlan(p)) if p.receipt_id.len()==32=>Some(a.id),
                    Some(Reply::SelectedLiveHashPlan(p)) if p.receipt_id.len()==32=>Some(a.id),
                    Some(Reply::LiveRemotePlan(p)) if p.challenge.len()==32=>Some(a.id),
                    Some(Reply::LiveRemoteObservation(p)) if p.fetch_challenge.len()==32=>Some(a.id),
                    Some(Reply::TransportSecurity(p)) if p.ftp_mirror.as_ref().is_some_and(|m|m.observation_request_id==a.id)=>Some(a.id),
                    _=>None,
                };
                match completion.update {
                    Update::None => {},
                    Update::Git(value) => git = Some(value),
                    Update::Repository(value) => ctx = Some(value),
                    Update::Workspace(state) => workspace = state,
                    Update::Owned(state)=>owned=state,
                    Update::Stage(value)=>stage=value,
                    Update::OwnedRemote(state)=>owned_remote=state,
                    Update::OwnedBranch(value)=>branch=value,
                    Update::Nav(value)=>nav=value,
                    Update::Revert(value)=>revert=value,
                    Update::Replay(value)=>replay=value,
                    Update::OrdinaryFirst(value)=>ordinary_first=value,
                    Update::OrdinaryBorn(value)=>ordinary_born=value,
                }
                // Only an actual completed, non-canceled typed terminal
                // result becomes an eligible read-only refresh selection in
                // this freshly opened context. Never retain on failure.
                if let (Some(c),Some(Reply::AdvancedLog(v)))=(ctx.as_mut(),completion.response.result.as_ref()){
                    Git::remember_terminal_return_session(c,v.session_id,&v.tree_id);
                }
                send(&mut out, completion.response).await?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    #[test]
    fn canceled_mutation_preserves_outcome_without_classifying_read_as_mutation(){
        use gitdock_core::pb::*;
        assert!(mutation_outcome_required(Some(&Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:true,explicitly_selected:true,..Default::default()}))));
        assert!(!mutation_outcome_required(Some(&Action::DurableRestoreTarget(DurableRestoreTargetQuery{execute:false,explicitly_selected:true,..Default::default()}))));
        assert!(mutation_outcome_required(Some(&Action::DurableBackupExport(DurableBackupExportQuery{explicitly_selected:true,..Default::default()}))));
        assert!(mutation_outcome_required(Some(&Action::OrdinaryUntrackConfirm(OrdinaryUntrackConfirmQuery{explicitly_confirmed:true,..Default::default()}))));
        assert!(!mutation_outcome_required(Some(&Action::OrdinaryUntrackConfirm(OrdinaryUntrackConfirmQuery::default()))));
        assert!(!mutation_outcome_required(Some(&Action::OrdinaryUntrackStatus(OrdinaryUntrackStatusQuery::default()))));
        assert!(mutation_outcome_required(Some(&Action::ControlledImportPrepare(ControlledImportPrepare{explicitly_review:true,explicitly_approve_vault:true,..Default::default()}))));
        assert!(mutation_outcome_required(Some(&Action::ControlledImportConfirm(ControlledImportConfirm{explicitly_confirmed:true,..Default::default()}))));
        assert!(!mutation_outcome_required(Some(&Action::ControlledImportRecheck(ControlledImportRecheck::default()))));
        assert!(mutation_outcome_required(Some(&Action::OrdinaryTrackingPrepare(OrdinaryTrackingPrepare{explicitly_review:true,explicitly_approve_vault:true,..Default::default()}))));
        assert!(!mutation_outcome_required(Some(&Action::OrdinaryTrackingPrepare(OrdinaryTrackingPrepare{explicitly_review:true,..Default::default()}))));
        assert!(mutation_outcome_required(Some(&Action::OrdinaryTrackingConfirm(OrdinaryTrackingConfirm{explicitly_confirmed:true,..Default::default()}))));
        assert!(!mutation_outcome_required(Some(&Action::OrdinaryTrackingRecheck(OrdinaryTrackingRecheck::default()))));

        for (action, expected) in [
            (Action::OrdinarySameTipSwitchBackup(OrdinarySameTipSwitchBackupQuery{explicitly_selected:true,same_tip_only:true,..Default::default()}),true),
            (Action::OrdinarySameTipSwitchBackup(OrdinarySameTipSwitchBackupQuery{explicitly_selected:true,..Default::default()}),false),
            (Action::OrdinarySameTipSwitchPrepare(OrdinarySameTipSwitchPrepare{explicit_backup_and_vault:true,same_tip_only:true,..Default::default()}),true),
            (Action::OrdinarySameTipSwitchPrepare(OrdinarySameTipSwitchPrepare{same_tip_only:true,..Default::default()}),false),
            (Action::OrdinarySameTipSwitchConfirm(OrdinarySameTipSwitchConfirm{explicitly_confirmed:true,same_tip_only:true,..Default::default()}),true),
            (Action::OrdinarySameTipSwitchConfirm(OrdinarySameTipSwitchConfirm{explicitly_confirmed:true,..Default::default()}),false),
        ] {assert_eq!(mutation_outcome_required(Some(&action)),expected);}
        let switch_response=Response{request_id:44,generation:7,result:Some(Reply::OrdinarySameTipSwitchConfirm(OrdinarySameTipSwitchResult{state:"unknown".into(),task_id:1,..Default::default()}))};
        assert_eq!(canceled_completion_response(switch_response.clone(),true),switch_response);
        assert!(mutation_outcome_required(Some(&Action::OwnedReplayConfirm(OwnedReplayConfirmRequest{explicitly_confirmed:true,..Default::default()}))));
        assert!(!mutation_outcome_required(Some(&Action::OwnedReplayRecover(OwnedReplayRecoverRequest::default()))));
        assert!(!mutation_outcome_required(Some(&Action::OwnedChangeConfirm(OwnedChangeConfirmRequest{explicitly_confirmed:true,recover_only:true,..Default::default()}))));
        let response=Response{request_id:42,generation:5,result:Some(Reply::DurableRestoreTarget(DurableRestoreTargetResult{
            status:"partial_staging_retained".into(),staging_path:"/fixture/staged".into(),..Default::default()}))};
        assert_eq!(canceled_completion_response(response.clone(),true),response);
        let canceled=canceled_completion_response(response,false);
        assert_eq!((canceled.request_id,canceled.generation),(42,5));
        assert!(matches!(canceled.result,Some(Reply::Failure(f))if f.code==ErrorCode::Canceled as i32));
        let status=Response{request_id:43,generation:6,result:Some(Reply::OrdinaryUntrackConfirm(OrdinaryUntrackStatus{
            phase:OrdinaryUntrackPhase::Unknown as i32,..Default::default()}))};
        assert_eq!(canceled_completion_response(status.clone(),true),status);
    }
    #[test]
    fn request_dispatch_future_stays_small_enough_for_worker_stack() {
        let (_sender, receiver) = watch::channel(false);
        let future = execute(Request::default(), None, None, None, None, None, None, None, None, None, None, None, None, receiver);
        let size = std::mem::size_of_val(&future);
        assert!(size <= 64 * 1024, "dispatcher future occupies {size} bytes; box composed query futures");
    }
}
