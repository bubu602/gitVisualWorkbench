# CI72 history insights actual contributor/detail/tag route

Actual Linux job 163172449448: workspace shard 6 failed (117.15s); the
specific `historyInsightsOpenSampleCommitAndCopyExactTag` assertion
`opened&&!window.active_&&window.detailOid_==head` failed after one
propagateSizeHints diagnostic. Mac job 163172449517: shard 8 hit its existing
160s wrapper timeout after entering the same test and logging the first
modal warning. Neither log proves which initial control, expansion or
detail transition failed; no Windows/macOS/Linux pass is inferred.

Source inspection found old fixture discovery depended on positional
`findChildren<QListWidget*>()`, translated labels and direct nested
clicks, with no per-modal guard or watchdog. The actual dialog is now a
splitter with named contributor/expanded-commit controls and two native
sample requests. Fix drives those exact controls and actual selection,
queues real clicks, checks both typed sample responses and their identical
sample ID, the actual expanded group and exact HEAD detail result, and the
actual version response for v-ui at that same HEAD (not merely click
delivery). Bounded watchdog unwinds nested dialogs; failure emits bounded
phase/control reason or actual typed error code. Exact detail equality and
inactive guard retained, and HEAD/tag/index/live bytes asserted unchanged.

Production contributor modal also reconciles actual item selection and
current-row changes in either signal order. Empty selection clears prior
commit rows/actions, reselecting the same verified group restores only
that receipt, chosen commit is captured from matching exact item value and
typed expanded group before acceptance, checked again afterward, and
pending/canceled generations never open stale details. The actual fixture
exercises commit/group deselection and re-selection before opening. The
existing fixed-range two-group fixture remains unchanged. No native
backend, source write permission, synthetic result or timeout increase.

Diff checks passed; CI and actual Qt runtime re-run pending. Source-only
correction, not confirmed root cause or formal acceptance.
