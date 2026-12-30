# Windows private-vault primitive diagnostic (not a writer)

Base `b88a7477b03901cb27b60856ae5a5b75dce7656dd2103ffdc63f7dde654a93fe`.
No production core, IPC, backup destination, task store, package, release ledger
or trust policy is changed. The fixture is not a GDA or a recoverable task.
The Windows-only probe has no repository/destination argument and never accesses
a Git repository. Only a bounded new random directory under the runner temp
directory is used; the small inert data-only fixture remains there rather than
attempting path-based recursive cleanup after an uncertain result.

## Actual primitive evidence requested
* Existing cache_lease Windows owner pattern reimplemented as a test-only Win32
  boundary: atomic explicit protected DACL; token **USER**, not default owner;
  exact user and LocalSystem FILE_ALL_ACCESS ACEs; explicit inheritance flags.
  Each handle's actual owner, ACL protection, ACE masks/flags/SID are queried;
  inherited DACL fixture must be denied. No owner/group/user SID printed.
* Require fixed local ACL-capable NTFS, same FileIdInfo.VolumeSerialNumber from
  drive root to vault, non-reparse ancestors held open without delete sharing.
  FileIdInfo, FileStandardInfo and FileAttributeTagInfo observe real identities,
  link count, directory bit, delete-pending and reparse state; synthetic symlink
  and hardlink fixtures must be rejected. No claim of defense against hostile
  administrators, kernel actors, reparse mutation or concurrent same-user ACL
  edits. Failure of symlink privilege or any API is an actual unsupported
  diagnostic, not an automatic pass.
* CREATE_NEW protected file and duplicate-denial observation; exact synthetic
  write and FlushFileBuffers. Independent open by name must match native file
  identity, owner/DACL and bytes. Native SetFileInformationByHandle(FileRenameInfo)
  uses the held same-volume vault handle plus fixed relative leaf and zero
  ReplaceIfExists/flags. There is **no** fallback to path replacement, MoveFileEx
  or copy/delete. A preexisting separately closed foreign target and its
  case-folded alias must deny the operation; independently reopen both foreign
  and pending with unchanged identities/bytes. Then publish to an absent leaf,
  verify live original handle, independently reopen published from new name
  (also after closing original writer), require old name missing, exact namespace
  and independent unchanged directory identity.
* Flush the actual directory handle and record exact return and Win32 error.
  A directory flush success is a primitive observation only; file flush, file
  rename, successful ordinary reopen and directory flush do **not** prove
  surviving a power failure or reboot. No full-volume flush or elevation.
  The JSON always reports namespace_crash_durability_verified=false,
  production_writes_authorized=false, installed_package_verified=false.

Execute on Windows native runner:
`python -B tools/tests/test_windows_private_vault_probe.py -v`.
Set GITDOCK_WINDOWS_VAULT_REPORT to a **new absolute** JSON path to preserve the
actual report even on failure. Manual diagnostic workflow is pinned to existing
action digests and uploads independently of exit status. Existing Windows CI can
instead run the same test independently before product builds with a separate
diagnostic artifact and continue-on-error. Linux tests only verify explicit
non-Windows refusal and existing report non-overwrite; a skipped native test
is not a pass. No native Windows runner was available while preparing source.

Documented API references:
* https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_rename_info
* https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-setfileinformationbyhandle
* https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers

## Remaining proof and macOS counterpart
For production Windows vault, independently prove anchored relative opens with
all ancestors verified and explicit alias/stream/short-name/drive/reparse
policy under replacement races, ACL mutation and same-process handle ownership;
then a durable namespace barrier with supported semantics on each allowed
filesystem and controlled crash/power-loss recovery in a disposable VM. A
process-kill/reopen test alone is insufficient. Establish absence or exact
expected identity immediately before and after every mutation plus immutable
attempt/result seals, failure preservation, and independent fresh GDA restore
across a restart; if any barrier or proof unsupported, keep production writers
fail-closed. Test one-shot, no-replace, expected-absent, protected ACL, alternate
stream/link/alias/reparse rejection, independently restored refs/worktree/index,
and installed product executable trust separately. Never delete an unknown
foreign target.

macOS: actual native local APFS fixture (not Linux's dummy mount ID) with
fstatfs device/volume identity, fstat inode/type/link count, mode 0700/0600
at creation plus actual acl_get_fd_np checks for extended ACLs; dirfd
openat(O_NOFOLLOW|O_EXCL), verified ancestor capabilities, renameatx_np
(RENAME_EXCL) with destination-existing and case/normalization-alias failures,
fresh native open/readback exact inode and bytes. fsync files and dirs and
explicit fcntl(F_FULLFSYNC) on supported files; separately record every error
without assuming a volume's namespace persists from file flush. Crash/restart
and independent restore proof on approved APFS configurations plus runtime
trust and installed-package gates are still required. No enabling code or
macOS empirical pass yet.
