# Formal V3 GD113–116: reference transaction review and revision reading

Source: supplied GitDock-V3 PDF physical pages 154–157, rendered and visually reviewed, and the matching SPEC sections. Four actual Qt dialog entry points adapt the functional fields, results and actions; integrated screen layout and pixel parity remain incomplete.

## GD113 — update specified reference (review only; production write disabled)
Requires a full ordinary local branch path, exact nonzero expected old OID and target OID. Checks current direct reference, old value equality, target actual commit type, checked-out branch via observed HEAD symbolic chain and linked-worktree occupancy evidence. No forced update, no symbolic dereference, no production write protocol action. The result dialog explicitly disables the write button and defaults to Cancel. Snapshot recheck prevents representing a changing ref as a current review. Real disposable SHA1/SHA256 fixtures exercise native `update-ref --no-deref <ref> <new> <old>` CAS success and stale-value failure, while the production review IPC changes nothing. Production acceptance A/C (backup/confirmation/write/readback and cancellation durability) is not complete; the fixture does not authorize deployment of write capability.

## GD114 — symbolic reference
Observe current HEAD or a full local ref without a source Git process. Bounded symbolic chain with explicit direct target, optional recursive traversal, dangling/missing/cycle/depth errors and actual object type. Detached HEAD is distinguished from corruption, with a link to the existing commit detail and branch preservation draft. Full safe path and short display name are shown.

## GD115 — commit traversal
Two explicit input endpoints (excluded start and included end), separately resolve to complete immutable commit IDs. Fixed topo-order and parents, optional merge-only filter, no all-history fallback when an endpoint fails. Explicit unrelated and empty states. Paged results (100 per page, bounded offset) pin both resolved endpoints on continuation and refuse changed expressions. Select a result to navigate existing immutable commit detail. A range beyond the budget is explicitly marked bounded, not presented as complete.

## GD116 — revision expression
Single revision only, separate expected type. Accept HEAD, complete known local refs, bounded short object IDs and unambiguous short ref names, controlled parent operators and explicit object type suffix. Reject reflog, path, message search, ranges and command flags; parent depth/work bounded. Candidate ambiguity is returned explicitly; type mismatch and missing/invalid parent are distinct, with no copyable final ID. Private native rev-parse receives only a verified complete base OID plus controlled suffix. Copy always uses full ID, including SHA256.

All four reuse direct files-backend snapshots and private object views, no source Git or external config interpretation, no live worktree reads or production writes. Recheck snapshot/config after computation, reject shallow/graft history for range/revision graph operations, and preserve existing reference safety gates. Dual-format protocol and native Qt tests are included, including late real-response navigation; execution results are reported separately. Cross-platform native verification remains outstanding.
