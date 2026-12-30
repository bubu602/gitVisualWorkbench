# GD114 editable pending symbolic reference selection

The actual symbolic-reference dialog now uses the same explicitly submitted, still-editable read-only input lifecycle as revision traversal/resolution. Both exact reference name and recursive mode changes retire the dialog's own selected generation, and do not cancel unrelated jobs. A fresh explicit Run can replace its own draining request. The actual old typed reply must never close the new form or paint its result. Only the exact current echoed query, current visible input, repository and generation can open the real result view.

The result identifies the selected reference and mode, distinguishes missing reference, unreadable object, dangling link, recursion limit and unreduced direct target, and shows unknown final object identity instead of implying an empty or resolved target. The existing redacted native chain remains the source of displayed steps. An explicit open action is enabled only for a resolved/detached commit with exact nonzero full-width OID; generation and repository are rechecked after the result dialog. No new protocol fields, native query expansion, automatic remote operation, or source writer.

Validation source:
- `symbolic_gd114_selected_chain_mode_and_unknown_receipts_both_formats`: actual HEAD, a distinct real symbolic chain, recursive vs direct, dangling and nonexistent exact refs, invalid non-full-name input, complete source snapshot unchanged.
- `symbolicEditableSelectionRejectsAuthenticOldHead`: six actual SHA-1/SHA-256 resolved, single-step and dangling replacement cases. Before the production consumer sees the authentic HEAD reply, change the actual still-visible input (including recursion mode), explicitly queue replacement, then deliver the untouched old native reply. Assert old result cannot appear or change detail/clipboard, fresh exact selected response/UI and correct unknown-state target action, capture fresh actual result, full source snapshot/HEAD/index/branch/reflog unchanged.
- Existing symbolic result fixture now clicks the visible Run rather than accepting an unsubmitted input form.

Standalone local Git oracle passed both object formats. Product native/Qt execution and actual capture/installed acceptance remain pending.
