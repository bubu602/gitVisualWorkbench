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

## CI57 actual native observation and corrected comparison (not yet rerun)

Exact candidate `3dff0e9`, Windows diagnostic artifact 18211667417 actually
observed protected same-volume NTFS root DACL and new-file CREATE_NEW,
FlushFileBuffers and independent readback. Duplicate creation returned Win32
80. The first Win32 root-relative same-parent no-replace rename returned 87
(ERROR_INVALID_PARAMETER), **not** a demonstrated collision or publication.
Do not infer namespace durability from those observations.

Two separate random protected fixtures now distinguish namespaces/API contracts:

* Required source-handle-anchored native NT same-directory trial uses
  `NtSetInformationFile(FileRenameInformation=10)`, DELETE-capable synchronous
  source handle, NULL RootDirectory, fixed **simple leaf only**, ReplaceIfExists
  false, native structure size plus UTF-16 byte length and terminator.
  The Windows driver SDK describes this precise same-directory form; the
  user-mode Nt entrypoint is documented. Only native STATUS_OBJECT_NAME_COLLISION
  (0xC0000035) proves refusal of each existing foreign/case-alias target; exact
  identity/bytes are independently verified and a separate absent name must
  genuinely publish with unchanged source handle identity, absent old name,
  fresh reopen after writer close and exact namespace. No path translation,
  absolute-path replacement, retries after uncertainty or Win32 fallback.
* The prior Win32 non-NULL target-root relative trial remains separately
  observable with corrected full-size buffer and dedicated traverse/read-
  attribute directory handle. The Windows Win32 documentation permits a
  target-root relative form, while the native driver documentation describes
  same-directory simple names using NULL RootDirectory. The old 87 could be
  an API-specific same-parent restriction or insufficient structure buffer;
  neither is proven in isolation. Only actual Win32 80/183 plus actual absent
  publication count for this comparative primitive. The result (including
  unexpected numeric failure) stays separate; its failure cannot substitute
  for a successful required native anchored proof, and a successful comparative
  probe does not certify the required native case.

The required NT trial still performs the independent directory flush
observation and reparse/hardlink/inherited DACL refusals. No success claim for
Windows since the corrected source has not run on native Windows yet. Namespace
crash durability, installed package verification and production write permission
remain false regardless of primitive pass.

Primary API references:
* https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/ns-ntifs-_file_rename_information
* https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/nf-ntifs-ntsetinformationfile
* https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_rename_info

## CI58 independent native result (not production acceptance)

Exact candidate `65718d6dba2f7548b02a7094219ecbeafe5c95cb85213c24ad59a1c906546389`, run [52685100689](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52685100689), artifact 18213672199; ZIP SHA-256 `10eeb078a74efbede2382805b498fa1e436d926013005ceee47aeca0e8ea3990`. Real Windows X64 build 26100 NTFS. Schema 2 selected `nt_same_directory`: protected same-volume directory, CREATE_NEW + file flush/readback, inherited DACL rejection, hardlink and reparse rejection, exact same-directory handle-anchored no-replace publication and foreign target preservation all observed. Existing and case-alias target collisions returned decimal NTSTATUS 3221225525 (0xC0000035), and old name read returned Win32 2. Directory FlushFileBuffers returned success. Comparative Win32 root-relative operation still rejected with error 87 and is not a successful proof. This establishes the isolated primitive observations only; namespace crash durability, hostile concurrent writer coordination, production trust, integrated ordinary writer and installed package are unverified. The artifact explicitly carries `production_writes_authorized=false`.
