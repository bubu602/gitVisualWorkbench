# GD-004-B retained fast-forward-only intent

The private original atlas physical page 45 shows the fixed target, selected
source, proposed strategies and a disabled fast-forward option for diverged
history. The original B case selects only-fast-forward and requires an
explicit refusal without silently falling back to normal merge. The earlier
UI disabled the ff-only radio in a divergent result but initially selected
normal merge even when the user wished to request ff-only.

The current source selector now lets the user choose the intended draft
strategy before computing the real isolated preview. The exact selected mode
is carried as UI-only metadata in that queued MergePreview job, with the
existing request/generation/target/source validation unchanged. It is not a
core execution flag, global preference or authorization. A divergent native
result with previously selected ff-only keeps the ff-only radio checked and
disabled, displays the exact `--ff-only` argument and complete source/target
identities, explains that the actual common ancestor is not the target, and
disables execution and the unrelated merge-commit-message draft action.
No automatic fallback or command execution occurs. A deliberate new source
selection retains the chosen draft strategy and recomputes through the real
typed pipeline. If the new source is a descendant, ff-only is selectable
and the result states that the fixed history permits fast-forward; real
execution is still unavailable. A user may explicitly choose another draft
mode; it is not chosen for them. Default generic comparison and squash
draft-only paths remain available.

New native Qt fixture
`mergeRequestedFastForwardOnlyDivergenceNeverFallsBack` runs both object
formats with actual disposable histories: current local main diverges from
side, then a second source is an actual descendant of main. The original
branch-selected source and fixed main are compared against exact native
MergePreview replies (left, right, common ancestor, clean diverged vs actual
fast-forward status and changed path). The UI must show the selected
ff-only intent, exact arguments, explicit blocker and no merge-message
fallback; attempts on both disabled buttons must issue no request. A
reselected source must retain ff-only, recompute and continue to block live
writes. Only two preview requests settle, with exact source HEAD, all tips,
reflog/config/index/live files unchanged. Optional canonical source captures
`GD-004-ff-only-blocked` and `GD-004-ff-only-recomputed` follow actual assertions.
The earlier independent default/squash and fast-forward preview checks remain
unchanged.

This source change addresses B's blocked strategy interaction. The original
A squash application and C live multi-step execution/resumption remain
unsupported; no writing, installed proof, actual screenshot claim or ledger
promotion. Native runtime not yet executed for this commit.
