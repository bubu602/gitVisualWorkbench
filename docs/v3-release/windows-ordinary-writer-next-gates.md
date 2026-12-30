# Windows ordinary create-only writer: next gates after CI58

Baseline 32b136e, exact independent native primitives reported in
portable-ordinary-ref-writer-gap.md and windows-private-vault-gap.md.
CI58 proved native ref primitive transaction and NT same-directory publication.
It did **not** prove a production writer or executable/runtime trust closure.

## Smallest viable route and blockers

1. **Review/install trust before executing native Git.** Current Windows
   UCRT64 git.exe observed four hardlinks. A digest of one pathname establishes
   observed file bytes, not stability or trust of any hardlinked alias. Require
   a reviewed, release-pinned vendor distribution *manifest* and signed package
   provenance (not runtime enrollment from PATH or a CI diagnostic digest).
   Avoid the cmd/bin wrapper. Stage the complete approved native runtime into
   a new protected local NTFS installation, preserve its required layout, and
   verify all allowlisted executable/library/support-file hashes from held
   NO_REPARSE handles with exact file IDs, one link, ACL/owner, and unchanged
   readback. Reject extra DLLs, reparse points, unsafe ACLs, shared file links,
   ambiguous install roots and alternate data streams. Copying only git.exe
   is invalid: its import/delay-import table and recursive dependent library
   closure, loader API-set/System32 and side-by-side policy, Git helper and
   exec-path resources must be reviewed, bounded and bound to supported OS
   architecture/patch policy. A static PE import scanner or one observed
   ToolHelp module list is **not** a proof of all possible dynamic loads.
   Use fixed executable path/argv, explicit child environment, controlled
   working and DLL search directory, no PATH fallback or untrusted CWD
   execution. Enforce closure prior to code execution (e.g. approved image
   policy for all modules/helpers and no unreviewed loads); suspended child
   plus post-load module inspection alone is insufficient because loader/
   DllMain code may execute before inspection. If installed loader policy
   cannot be enforced and independently tested, ordinary Windows writes stay
   unsupported. Hashes alone do not make unsigned/test distribution trusted.

2. **Lease the runtime and exact repository.** On Windows, source identity
   must be a volume serial + full 128-bit FileId from held directory and file
   handles, not the Linux tuple/dev/inode shim. Reject remote/removable,
   non-NTFS, reparse, linked/bare/shallow or packed/reftable config, unsupported
   permissions, alternate streams, duplicate folded physical names and any
   junction/short-name or case-sensitive directory. Enumerate exact long
   names plus 8.3 alias (even if per-directory creation disabled now), verify
   each component using parent-handle relative native opens and exact name
   readback; no path-based canonicalize-only acceptance. Conservative
   approved leaves are ASCII alnum/underscore start, <=80, remainder
   alnum/underscore/dot/dash, non-leading/trailing-dot, no '..', no '.lock'
   suffix, no HEAD/main, no control/space/colon/slash/backslash/tilde, no DOS
   device stem (including extensions). Reject non-ASCII source names for this
   first transaction instead of pretending ASCII fold covers NTFS Unicode.
   Hold per-component identities without delete sharing; check FileCaseSensitiveInfo
   and case-insensitive aliases based on actual enumeration, not lowercasing
   arbitrary paths. Source image single-link regular files only, bounded
   exact content and physical identity, actual ACL readback including owner/
   inheritance/grants, no source metadata change. Runtime hold is read-only;
   only use sharing constraints proven compatible with precise native loader.
   An ordinary Git source image cannot hold every file against native writes:
   use exact transaction lock leases and independent reread, and refuse
   unsupported concurrent-writer conditions. Untrusted same-user/admin/kernel
   actor resistance is not established by a private DACL.

3. **Must persist a valid backup/attempt before any source lock.** Extend
   Windows GDA destination and immutable Store as separate platform types,
   not by changing cfg guards. Use protected current-user/System-only
   DACL, single-link new-only files, exact volume/parent identity, actual
   CREATE_NEW, file flush, NtSetInformationFile same-directory no-replace,
   independent reopening exact payload/identity and archive reconstruction,
   then namespace durability barrier. CI58 successful directory
   FlushFileBuffers is an observation only, not survival across power loss.
   Test controlled crash at every state (before private publication, after
   rename, after receipt, after durable attempt, during source ref transaction
   and after ref commit but before result), independently reopen after reboot
   in disposable Windows VM. Until documented and demonstrated durability,
   no source mutation. Fail closed if destination/vault do not meet approved
   NTFS profile. Preserve pending/unknown records; never silently retry or
   overwrite a foreign destination. Process-kill alone is not power-loss
   durability. Do not use unprivileged full-volume flush or elevation workaround.
   Keep ledger and source lock ownership independent; no automatic rollback.

4. **Only then integrate create-only typed branch transaction.** Use actual
   ordinary Linux route semantics as contract, not its Unix syscalls:
   independent actual GDA raw-index+objects/history/worktree restore, exact
   source/repository/plan identity, user consent and one-shot challenge.
   Own CREATE_NEW index.lock with verified native file ID; never delete a
   foreign/replaced lock by pathname. Separate native abort-only main/HEAD
   guard, separate absent-only create transaction. Check expected native
   lock identities and exact guard/source snapshot before committing subject.
   Always abort guard, verify exact new loose ref and unchanged all other
   source bytes/refs/logs/metadata, persist result. Cancellation and unknown
   after commit never permit replay. CI58 primitive success helps this layer
   but is not normal product IPC/installer evidence. Existing log refusals,
   foreign lock refusals, case aliases, stale plans and no arbitrary checkout
   remain. GD035/037 require separate transaction proof; do not broaden
   create-only. Native CI tests plus signed installed candidate acceptance
   are required before enabling this writer.

## Next diagnostic code island

tools/probe_windows_runtime_file_lease.py and its test exercise a narrowly
bounded native primitive using **inert, newly-created synthetic data**
under a protected random local NTFS directory. No executable is copied,
loaded, trusted or executed. Test preexisting writer vs held read-only
sharing lease, exact same FileId/volume and two links through original and
alias, sharing-violation 32 for WRITE/DELETE opens via both names, independent
single-link copy identity, exact fresh readback and positive control after
lease release. No write/delete request is issued to either aliased file
during the held lease; unexpected open success is a failed observation.
Report fields keep production, executable dependency closure, loader
containment, installed package and namespace durability false. No source
repo/destination/executable argument. No production gate changed.

Run on native Windows (new absolute optional retained report path):
```
python -B tools/tests/test_windows_runtime_file_lease.py -v
```
GITDOCK_WINDOWS_RUNTIME_LEASE_REPORT may name a new absolute report file.
Linux validates explicit refusal/report nonoverwrite only. This diagnostic
does not replace future loader-compatible runtime/alias/ACL proof and does
not close any production blocker. No native execution yet.

## Actual CI59 hardlink sharing blocker

Windows native job 163057037975 (CI59) observed sharing violation 32 for
original WRITE and DELETE opens and for alias WRITE, but the synthetic
hardlink alias DELETE-capable open **succeeded** while the original
FILE_SHARE_READ-only handle was held. This is a genuine namespace/trust
closure blocker, not an acceptable alternative denial code. No deletion or
unlink was issued: only handle open/close was attempted. Do not infer that
either hardlink pathname is immutable from the observed shared file identity
and denied WRITE. Actual alias rename/unlink semantics were not exercised,
and the successful open is sufficient to refuse a production immutability
claim without any destructive follow-up.

Schema 2 records `alias_delete_open_accepted=true` separately from a numeric
denial (null when accepted), and continues independent identity/byte/namespace
readback of inert synthetic objects where possible. All five exact sharing
violations are still mandatory: any successful open or other error keeps
`primitive_observations_passed=false`, nonzero diagnostic/test result, and
all production/loader/durability flags false. Reopening unchanged content
does not convert incomplete exclusion into a pass. Use independently
verified single-link protected full runtime, actual loader policy and
durability evidence; never treat the four-link runner executable as trusted
by a file lease alone. No native rerun yet for the more precise report.
