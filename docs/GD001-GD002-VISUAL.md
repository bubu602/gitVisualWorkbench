# GD-001 / GD-002 visual review (actual source-build slices, partial)

Original V3 physical pages 42/43 consulted locally, not copied into the
repository. Actual baseline rendered using the previously verified ef06a43
source-build UI and temporary acceptance-only probe on a disposable real
multi-branch/merge Git repository. The baseline history at 1600×900 displayed
only four graph rows because independent full-width secondary buttons consumed
roughly 440 pixels of vertical space. Commit detail's ordinary diff button
was below the fold. The staged overview and inventory used the entire
horizontal width for their file lists, with detail/actions below.

Current layout places actual secondary history controls in a one-row
horizontally scrollable tray, retaining existing button objects, handlers and
availability. Selected commit details retain exact full OID in tooltip/copy
and actual comparison arguments in model data; short display IDs, actual
local branch-tip badges (no fabricated tag names), actual relative timestamp
display with exact full tooltip, and real added/deleted ratio improve scanning.
Changed file list and primary comparison controls precede secondary analyses.

The main staged workspace is a two-pane screen: actual staged file list and
commit review controls at left; selected path/status/mode and existing guarded
diff/file inventory entry at right. No unobserved worktree is labeled clean or
given a fabricated diff. Actual inventory/unstaged preview uses a horizontal
split with separate file-state list and preview; exact path keys, model fields,
explicit consent, keyboard traversal, stale cancellation, selection and
read-only stage-candidate review remain the existing implementation. Optional
index mode/object columns stay available without occupying the ordinary
narrow file list. No production stage, unstage, commit or remote write is
enabled by this layout.

The acceptance-only real application partial probe captures GD-001 and GD-002
from actual rendered main windows, verifies loaded history and selected commit,
actual branch labels, staged selection and guarded diff navigation, and
inventory state. Original diagram examples are not substituted for actual
data. Full A/B/C, installed all platforms, true write operations, visual parity
and formal release approval remain unclaimed.
