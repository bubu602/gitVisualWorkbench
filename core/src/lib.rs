mod cache_lease;
mod process_isolation;
mod history_index;
mod staged_index;
mod worktree_capture;
mod worktree_policy;
mod worktree_member;
mod repository_init;
mod commit_review;
#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod test_repository;
pub mod git;
pub mod framing;
pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/gitdock.v1.rs"));
}

pub mod selection;
pub mod task_ledger;
pub mod task_store;
pub mod backup_manifest;
pub mod backup_archive;
pub mod index_transaction;
pub mod unborn_restore;
pub mod first_commit;
pub mod branch_create;

#[cfg(unix)]
mod first_commit_cli;
#[cfg(all(test, unix))]
mod first_commit_ipc;

mod backup_inspector;
mod backup_destination;
mod backup_restore_destination;

pub mod restore_receipt;
pub mod unborn_index;

pub mod owned_first;

mod enrollment_preflight;
pub mod born_commit;

pub mod born_stage;

pub mod owned_remote;
