# GD066-B / GD070-B actual boundary behavior (wave23)

Base 160d86c79fef12e0bcc910ff4df51cb488e42f7ce239eca679335bb4bfa44133.
No new protocol. Original GD066-B requires explicit missing-tag observation
and choice of commit abbreviation; GD070-B requires actual log-compatible
history view when the old whatchanged command does not exist.

**GD066:** the real native fixed-commit describe query and its existing
typed result already distinguish absence of a reachable tag from the
description. The result dialog now preserves that distinction: no tag or
distance row, no output initially, disabled copy. A separate explicit
checkbox displays the exact already-observed commit abbreviation, enables
copy only for that choice, and unchecking clears the selection. No invented
tag, suffix, dirty indicator or additional query. Tagged results retain
their exact old copy behavior; result structure validates the selected
commit, abbreviation prefix and exact selected long/short tag composition.
The copy also rechecks generation/current tree/commit and exact display.
Core fixed-commit description now checks physical opened repository
identity before/after the read, in addition to existing tag/config checks.

**GD070:** actual native log --no-merges followed by per-commit
diff-tree --name-status was already the compatibility implementation;
the real result dialog now shows the exact fixed commit, selected literal
path, maximum commits, deletion filter and actual read-only native query
options, always labeling compatibility/no dependency on whatchanged.
Selected retained rows can be expanded as a safe typed record summary,
explicitly not native raw stdout; it does not rerun any query. Parent
navigation remains actual and scoped. Added result path, duplicate
commit/path, parent and commit count guards; core checks opened physical
identity before/after compatibility query. No legacy invocation, new
task, ambient paths, remote access, source modification or hook execution.

Actual fixture sources:
* history_fallback_gd066_no_reachable_tag_native_abbreviation_both_formats:
  native disposable SHA1/SHA256 fixture with initially no tags, then a real
  annotated tag at an unrelated root from a fixture actor. For both tag
  policy and long/short selections native provider independently calculates
  the actual abbreviation, while typed product must return empty tag/
  description and unchanged chosen commit. Full source path/bytes checked.
* history_fallback_gd070_unavailable_whatchanged_actual_log_and_diff_tree_both_formats:
  Unix test-only explicitly selected local provider wrapper **actually**
  refuses the obsolete command with exit127; all remaining argv delegated
  unchanged to genuine native Git. Native fixture actor constructs two
  branches with a merge and literal directory with same input names/
  unrelated deletion. Real protocol query must return exactly the selected
  nonmerge deletion, exact parent and path, with actual provider trace
  proving log/no-merges/max-count and diff-tree/name-status, no whatchanged.
  Trace is outside source and full source path/bytes checked. This is an
  unavailable-command provider fixture, not a claim every Git installation
  lacks that command.
* Portable Qt actual versionNoReachableTagRequiresExplicitAbbreviation
  dual-format source verifies copy/field disabled until user explicitly
  chooses fallback, toggling off clears, chosen value exact native typed
  response and clipboard, no repeat query and source unchanged.
* Portable Qt actual historicalCompatibilityExactScopeAndRetainedRows
  dual-format source verifies exact literal directory/deletion filter,
  actual log/diff-tree disclosure and retained exact selected row/parent
  without repeat query, then actual parent detail navigation. Original
  source and deleted path remain unchanged.

Source-only checkpoint. Lightweight separate disposable **native Git-only**
SHA1/SHA256 experiments confirmed actual no-tag/unreachable tag values,
explicit legacy provider exit127, actual nonmerge log/diff-tree selected
deletion boundaries. Git diff check passed; no GitDock native or Qt build
or runtime in this wave, no acceptance promotion. The preceding isolated
test portability commit uses the existing verified fixture loose-object
removal helper for the GD061/062 generated missing-object case on Windows;
product behavior unchanged.

## Actual mandatory-pinned native evidence

Exact normal product source `f8d7baf26ca07c32828f0977f383d488dfc5fdb7c2663747da2284d5ab78448c` compiled and both targeted distinct dual-format GD066/GD070 fixtures passed. Native core SHA-256 `643f9167cd22ae9c511dc3e1b7f69984faa87bb3100eff97c7b66710e3cd9a37`, protocol harness `3da33b7a7bc06204aecd3eb0ef61c5d13b6a341da860ae4afa82c0b19e7363f3`; Git 2.56.1 pin `97544cf49c1d8cd7e4963e396bea2b7a54c408992c7afbea6ecee013fe51a755`; separate hook shell pin `a6f559e00b69a4aa4d8cb607be18d9386c5aee55c509e2c075549dcf00e00fc7`. Actual no reachable tag and literal native abbreviation, actual disposable trusted provider refuses unavailable `whatchanged` and logs actual fallback log/diff-tree; exact source and selected rows preserved. Partial GD066-B/GD070-B only; actual Qt visible choice and copied output still pending. Same run separate GD032 note terminal Unknown and GD141 actual selected target safety refusal, neither counted as pass. No installed/formal claim.
