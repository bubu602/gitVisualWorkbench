# GD-009 fixed tree missing object and late selection

Private atlas physical page 50 and original GD-009 A/B/C criteria were
inspected. The fixed tree names an immutable entry and its complete object
ID even when its referenced blob is absent. Previously "open selected item"
went straight to a bounded historical text read and could only report an
undifferentiated failure. The real tree open now first requests the existing
typed CommitLineScope classifier, including the exact displayed blob OID.
There is no new core protocol or additional network capability. Only an
actual validated text or verified empty blob advances to the existing
historical text query. Binary/limited/missing object states are not displayed
as fabricated empty content or replaced by a working-tree file.

The existing classifier distinguishes native `cat-file --batch-check`
missing_object from verified empty bytes. Its normal exact query/shape
validation remains in force and a selected tree open requires the expected
complete blob and regular mode. For confirmed missing objects only, the
dialog exposes a separate explicit action into the existing redacted remote
selection/fetch-review route. No remote is guessed, contacted, or fetched by
this action; it cannot promise the remote actually contains that blob.
Other repository/configuration restrictions still fail closed.

The new actual Qt fixture
`fixedTreeMissingBlobShowsExplicitStateAndOnlyFetchReview` runs both formats.
A separate disposable fixture actor removes only the exact loose blob after
its genuine tree entry is observed, retains its actual bytes outside the
source fixture and checks native absence. The real UI and actual core
missing_object receipt must identify the original selected commit/path/blob,
unknown bytes/no text, blocked line range, and explicit offline remote
selection. It clicks the existing review entry, checks the configured remote
metadata only and verifies no live fetch or file-content response, and the
exact source config/index/HEAD/ref/reflog/worktree and removed blob absence.
Optional actual source capture is `GD-009-missing-object`, only after these
missing-state assertions. Existing verified-empty and normal text tests
remain unchanged.

`fixedTreeActualLateSelectedBlobScopeCannotReplaceNewCommit` uses the actual
uncanceled typed reply from the real core pipe, deliberately delivered to the
existing production result consumer only after selecting a different actual
history row. It proves a pending new detail generation, rejects any old
scope/content modal and requires only the newer selection to settle with
identical source bytes. No response is fabricated, no cancellation is assumed
to roll back a write, and no unrelated screen is captured for this negative case.

This advances the original B/C interactions within the existing supported
direct read scope. It does not prove object-specific live download, arbitrary
partial-clone handling or package-installed acceptance; no ledger promotion,
native run or actual screenshot is claimed by this source checkpoint.
