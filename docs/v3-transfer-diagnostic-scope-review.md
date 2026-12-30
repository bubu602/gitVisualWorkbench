# Integrated transfer task diagnostic scope review (source-only)

Reviewed exact 2d94793 integration. GD149/150 already fence ordinary
repository/tree/generation via a currentScope callback and exact task ID;
GD142/144 and GD143/145 did not consume that callback. An old diagnostic
could still copy/expand/reopen a selected task after navigation. In addition,
currentRow plus any selected items was not proof that the current row was
the selected row (keyboard/current focus divergence). The session-only
owned observation had exact scope on insertion but did not bind candidate
again at display, and a failed later inspection could leave prior local
policy evidence visible as the latest diagnostic.

Correction:
- The workbench entry captures exact origin page, tree, generation, active
  state; pass scope to all component routes and guard the owned recovery
  callback again. GD142/144 also bind audit repository/tree and relookup
  the exact original task when selecting; server→local expansion remains
  same-task only. A selected row must be the only selected row and current
  row, and its immutable row ID must match. This same selection helper
  covers owned, receive, authentication and ordinary task log views.
- Scope change clears visible old rows/details and disables actions; exact
  related task log hides and guards unrelated actions. GD143/145 inspection
  no longer exposes global retention controls; the independent general
  owned task audit retains its existing explicit opt-in retention.
- Owned recovery after modal acceptance rechecks exact original record and
  scope; bound diagnostic evidence also requires the same candidate at
  display and private policy observation. A later failed/canceled/malformed
  explicit readback/recovery/policy query invalidates old session inspection
  evidence for the exact plan; prior actual send receipt remains untouched.
- Existing actual dual-receipt Qt fixture source adds focus-without-selection
  cross-row check, and actual workbench page navigation behind genuine
  GD142/GD143 diagnostic modal: original data/actions retire and no diagnostic
  IPC/remote/cleanup/task creation. GD149/150 actual repository-switch tests
  remain in place and now stale tables also clear. No native build or CI run.

## Full workbench migration (proposal, not implemented)

Reuse live MainWindow shell and existing navigation, not a standalone mock.
Move the existing typed selected-task projection to a shared read-only
transfer page model. For GD143, keep a left exact-existing-task selector
and right fixed send receipt / independent current-readback cards; separate
unknown receipt, historical local confirmation, observed mismatch/absence,
and not-provided server statistics. For GD145, show the same selected
identity and a three-part receiver observation / isolated policy proof /
recovery action pane; never label a policy probe as original server
rejection. Both show exact redacted plan/task IDs and timestamp, persistent
status, no-clobber clipboard and one explicit GD226 recovery-only
navigation scoped to the selected immutable identity. Shell/history page
epoch, selection row and audit scope changes clear dependent actions
immediately; ordinary source and generated local tasks remain different
authority domains. No send button, no native command editor or implicit
network/maintenance action. Drive actual dual-format native receipt and
policy fixture through new real shell, verify complete 1600x900 and
responsive whole-page captures and exact navigation/selection transitions,
then installed cross-platform acceptance against private original.
