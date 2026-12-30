# GD083 / GD088 local read-only boundaries, wave 27

No source writes, remote ref updates, network access, credential access,
mail/provider communication, actual request-pull, or hosted request creation.

## GD083-B
The fixed commit is independently native-hashed; the selected .mailmap blob
already uses independent native byte/hash verification. The native no-map
baseline is validated and compared with actual selected map output. Native
formatting normalization alone is not a map: retain the literal input,
including spacing and case, when the selected map produces no change.
Current worktree and configured alternate map are ignored. Bind physical
opened identity/config/layout before/after. UI rejects inconsistent mapping
and missing/invalid map object IDs, explicitly marks no source or no
observed normalization as unmapped and displays exact before/after values.
Identity rule that maps to itself is not claimed as an observed change.

## GD088-B
An optional explicit local receiver read is bound to exact fixed commits and
the selected safe literal `refs/remotes/<name>/main`. Changing source range
or selected ref resets consent. The existing direct configuration allowlist
and pinned, enrolled application-owned Linux receiver gate are reused;
no generic URL, arbitrary local target, external helper, network, fetch or
push is allowed. Native local receiver advertisement plus direct loose ref,
fsck and snapshot checks (existing LiveTarget) are performed twice. Target,
config, physical source identity and local tracking ref are rechecked.
Result distinguishes unrequested, unknown/unsupported/timeout, verified
absent, verified mismatch and verified match. Observed exact OID and time
are shown separately from local tracking, which may say matched incorrectly.
No raw endpoint/credential in returned summary. All summaries remain
explicitly editable local drafts, not ready to send; send control disabled
even for a verified matching *local* receiver. The remote publication status
of an actual network server remains unknown.

Typed extension uses existing patch export request/response only:
explicitly_read_local_receiver field 7; receiver enum, exact OID and
observed Unix milliseconds fields 6–8. No new dispatcher action tags.

## Test source
- `mailmap_request_gd083_unmatched_native_baseline_exact_original_both_formats`
  independently observes native baseline normalization and same mapped result,
  asserts literal product original, actual selected map ID, ignored live and
  configured source, absent-map and positive controls, separate stale query,
  complete source byte snapshots.
- `mailmap_request_gd088_external_or_unsupported_receiver_unknown_never_network_both_formats`
  explicit selected HTTPS fixture remains unknown, no receiver OID/time,
  no credentials exposed, no source write.
- Linux pinned `patch_request_gd088_actual_local_receiver_mismatch_even_when_tracking_matches_both_formats`
  creates and confirms actual enrolled disposable receiver, independently
  reads exact native receiver/stale tracking, asserts no consent yields no
  receiver result and explicit consent yields actual mismatch + draft warning,
  malformed selection/stale refusal, complete independent source/receiver
  bytes unchanged.
- Qt `mailmapUnmatchedExactIdentityActualDialog` dual-format actual
  selected identity entry; `patchRequestActualControlledReceiverMismatch`
  dual-format pinned Linux actual native receiver, exact consent reset,
  matching local tracking separately from receiver mismatch/time, editable
  blocked-send draft, source and receiver ref unchanged. Optional actual
  source modal screenshots.

Standalone native Git 2.56.1 verified no-map baseline vs selected fixed
map produces same normalized output with significant input spacing in both
hash formats. SDK protocol descriptor and source diff checks passed.
Source checkpoint only: no Rust IPC / Qt product execution and no remote
network, installed or complete GD083/088 A/B/C acceptance claim.
