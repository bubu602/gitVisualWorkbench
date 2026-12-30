# GD188–201: exact retained report/module/cache navigation (narrow source wave)

Base `307e04592a20bc8de1fbcbd4845b1bd972154352226dbde88d210178499cb128`.
This update strengthens three real existing read-only routes. No new protocol
tags, helper command, task replay, ref/index/worktree mutation, global config,
credential cache access or service action.

* GD189 selects an existing actual GD124 integrity response, retained in
  memory only for the current opened repository context (up to eight bounded
  validated responses). Source/request scope, local observation time and
  request identity distinguish the report. The selected original data is
  displayed in the actual GD124 report with an explicit historical label;
  refresh and scope-changing controls disabled, no new integrity request.
  No history shows the existing GD124 pending view and never Pass. No report
  payloads persisted or reused even after reopening the same pathname.
* GD195 retains the actual raw selected gitlink key and fixed parent HEAD from
  the existing GD53 module-record list. The diagnostic displays the exact
  selected record, returns to that row only when same parent tree, opened tip
  and selection still match. It shows the immutable selected record, not the
  current submodule checkout. No new module query for this retained-selection
  route, no child execution. With no selected record the existing unselected
  fixed-HEAD list query remains available. A nested update task, failure or
  concrete error is not invented in the absence of any actual such task.
* GD196 opens a separate read-only cache settings view using the actual
  just-returned diagnostic configuration scope and timeout. The process/
  session state is explicitly Unknown; no socket access, no helper invocation,
  no credentials read and no cache clear. Ambiguous/unavailable configuration
  stays unknown; never treat local configuration as an effective global value.
* GD188's existing opened repository structure / initialization entry remains
  as before, without an initialization executor. GD193 still has no genuine
  retained parent checkout worker or concrete per-file error receipt; the
  unavailable route is retained rather than generating a fictitious task.

Actual core requests checking component diagnostics, integrity report and
committed submodule list now require the same physical opened repository
identity before/after capture; canonical pathname and matching symbolic HEAD
are insufficient. The GUI also requires exact current generation/page/tree
and current context, and clears retained state on open, related-worktree
context replacement and offline. The integrity report is historical even if
contents subsequently change; the module record is pinned to the originally
opened immutable commit, not a statement of current checkout. No task-audit
payload or durable task changes were added.

Source fixtures:
* Actual dual-format existing component catalog protocol case now additionally
  swaps in a new metadata directory at exactly the original canonical path
  with matching HEAD bytes; stale physical-context diagnostic must fail.
* Qt `WorkspaceFlowTest::internalComponentRetainedReportModuleAndCacheNoRerun`
  creates two actual committed gitlinks and direct configured timeout731,
  collects actual GD124 result, opens historical selection, verifies disabled
  rerun, selects actual module-b and returns to selected row; counts actual
  core responses for report/module/diagnostic and compares original raw index,
  HEAD, tip, config and working file bytes. Reopening the same path must retire
  retained payload/selection and show the pending GD189 route. Existing actual
  GD189 empty report, GD188/201 structure route, and late page result tests
  remain in place.

Source-only checkpoint; no native/Qt execution or formal screen promotion.
This does not satisfy GD193 actual checkout failure diagnosis, GD195 nested
worker failure, or complete installed visual acceptance.
