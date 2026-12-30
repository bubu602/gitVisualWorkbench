# GD-014 repository configuration: scoped removal draft

Private atlas physical page 55 and the GD-014 specification were inspected.
The left source/observation table and right configuration editor now follow the
reference's source/detail structure. The scope is fixed to the current trusted
repository's direct local records. The removal option disables the replacement
value, and the footer distinguishes review from the blocked save action.
The review table shows the actual typed direct count, empty count, and planned
count; unobserved worktree/global/system layers explicitly remain unknown. The
tool does not read additional configuration scopes, infer inherited values,
expose private identities/alias text, run commands, or save configuration.

The new `configDraftLocalRemovalShowsOnlyObservedScopeAndRechecks` Qt fixture
adds an actual direct pull.rebase record, uses the native UI/typed preview to
review one-to-zero removal, preserves the source bytes, then adds a second
record through a separate disposable Git fixture actor. The fresh review
must report two-to-zero, while explicit cancel must issue no request. Exact
configuration, HEAD, index and working file remain unchanged by GitDock.
Optional real result capture uses `GD-014-local-remove-preview`; no screenshot
is manufactured or supplied from the reference.

This source change advances the original GD-014-A removal interaction and
GD-014-B/C observation/cancel behavior but **does not satisfy** GD-014-A
because no live removal or effective inherited value is proven. The separate
original B stale-write confirmation and C all-scopes preservation requirements
remain formal acceptance dependencies. No ledger status or release gate changes.
Native runtime/screenshot must be run on the exact candidate.
