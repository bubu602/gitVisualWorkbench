# GD-007 selected reflog comparison and recovery draft

The private atlas physical page 48 and GD-007 specification select a
historical reflog entry, expose its exact object identity and a secondary
comparison, and default to a new recovery branch. The source implementation
now offers an actual exact OID copy and typed history comparison against the
HEAD captured when the current repository was opened. This is explicitly
a fixed immutable comparison, not a claim that the live HEAD was read again.
Both exact inputs flow through the existing BranchComparison request/response
scope guards, native bounded ancestry and membership observation. The full
selected object identity remains visible/accessibility-bound; filtering an
entry out clears its draft and both read actions. Comparison and copy do not
require a proposed branch name. The default branch recovery mode remains
draft-only; cherry-pick/reset are visible but blocked. Existing name collision
and branch-draft review behavior is unchanged.

The real disposable Qt fixture
`reflogSelectedHistoricalComparisonCopiesExactOidAndDiscardsHiddenSelection`
selects a prior actual commit instead of the current tip, requires the exact
clipboard and no copy request, hides it and requires all stale actions/draft
to disappear, then reselects and compares the two actual OIDs. It checks the
typed ancestry (one left-only commit, zero right-only, exact prior merge base)
and visible OIDs, exactly the two read requests, and preserved HEAD, current
branch, reflog, config, index and working file bytes. Its two optional
`GD-007-selected-compare*` captures are taken from the genuine source-built
dialogs after appropriate assertions. No reference artwork is included.

This is a source-only implementation of the original secondary comparison
and recovery selection semantics. It does not satisfy GD-007-A creation of
a branch at an older commit, nor prove a write or GD-007-C duplicate-write
idempotency. No source writes, live-current HEAD claim, installed evidence,
formal ledger change or release claim. Native runtime/capture pending.
