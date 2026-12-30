# GD014-B: actual same-count external config change

Original physical page 55 / GD014-B requires a stale configuration edit to
stop saving and compare the new value with the original draft. The previous
safe read-only editor could reread counts, but could not distinguish
`pull.rebase=false` from a later `pull.rebase=true` with the same count.

A separately selected comparison in the existing repository-only draft editor
now reads literal direct `pull.rebase` or `commit.gpgsign` values only. The
existing generic count-only view and alias/identity redaction are unchanged.
Only exact canonical literal true/false and empty are identified; every other
value is masked and no effective/global/system/include value is inferred.
This is not a Git boolean normalization or an effective-config calculation.

The core uses the same anchored LocalConfigObservation and fixed private
native `config --file - --no-includes --null --list` parser, including recheck.
Keep the actual file equality seal only inside one in-memory Context
observation, never serialize raw config, seal, digest or identity. The
response/request use only the actual prior request ID. Match tree, target,
operation and exact boolean draft before comparing a freshly captured seal.
A changed file (including comment-only change with same parsed values)
invalidates the original observation, and returns original/current permitted
literal values for an explicit comparison. New unrelated requests retire
the old observation; this is read-only evidence, not an execution grant.

The result compares previous direct observation, current direct observation,
and the exact proposed boolean/removal. The actual external-change state
explicitly says saving stopped; save remains disabled. Recheck is explicit,
and cancel performs no request or write. Unknown inherited layers remain
unknown. No production local or global config write is introduced.

Dual-format native source test checks false→true same-count mutation,
comment-only mutation, unchanged recheck, new selection invalidation, and
unknown value masked, with actual source preservation. Dual-format Qt
source fixture uses a separate native Git actor to change the selected
configuration after the first actual receipt and before clicking recheck;
requires exact previous/current/draft, actual changed receipt and stopped
save, cancel without extra request, unchanged original repo HEAD/index/live
file and fixture global config. Capture GD-014-same-count-external-change
only after actual assertions. Existing generic redacted preview and tests
remain intact. Source-only descriptor/diff checks passed; no native build
or installed/formal acceptance claim. GD014-A actual save/removal and
effective inherited value remain incomplete.
