# GD-025 retained real version diff and on-demand metadata

The private original atlas physical page 66 and GD-025 A/B criteria use a
fixed pair of versions, selected path, per-file statistics, mode switch and
optional whitespace filtering. The existing historical preview already has
a bounded virtual diff model, exact edit anchors and a metadata-only core
path. This change retains those existing core scopes rather than creating a
parallel protocol or permitting a larger payload.

The file list now retains exact model path identity and actual observed
status/line-count presentation from the parent typed detail, including
unknown statistics and binary when actually observed. A path's complete
display value and accessible description are independent of its projected
list text. Selected stats and overall summary stay visible alongside the
fixed full left/right OIDs. A guarded relayout/append preserves the selected
hunk/side/ordinal across both modes without treating automatic model-reset
selection as a new user choice. If a selected whitespace-only edit becomes
hidden, no unrelated line is selected; an explicit notice remains and
removing the filter restores the original exact anchor. The operation is
presentation-only, without a new IPC request or recomputing the diff.

When the historical preview is metadata-only, the line table is hidden,
the actual core notice and exact old/new mode/OID remain, and the user can
independently request actual regular blob type/size for either exact side
using the existing ObjectMetadata query. The result is bound to the same
source fixture, selected path, generation and exact side object. File
change/navigation clears the old metadata and cancels or invalidates any
in-flight old side request. The UI does not interpret a missing or unknown
size as zero, load a binary or oversized payload, or offer an arbitrary
external program/fetch. The staged preview/draft pipeline and its safety
permissions remain unchanged. Actual oversized body loading is not
supported by this conservative route and is stated explicitly.

The new real dual-format Qt fixture
`versionDiffModesAndMetadataKeepActualSelectedObjects` creates actual old/new
text and binary revisions, plus a separate over-4MiB changed blob revision
(the core correctly withholds aggregate statistics when an included object
exceeds budget). It asserts actual two added/deleted lines, the selected
edit and fixed direction/statistics/snapshot across split/unified, restores
a hidden whitespace-only anchor, and proves no mode/filter IPC. It
independently derives exact blob OIDs and sizes from native fixture bytes,
asserts real metadata-only receipts and zero text rows, each explicit
side's actual typed size/hash, no prefetch, disabled paging and retained
source bytes, HEAD/tip/config/reflog/index. Optional actual source captures
GD-025-text-mode-split, GD-025-text-mode-unified, GD-025-binary-metadata and
GD-025-large-metadata follow these assertions, not reference artwork.

This source advances GD-025-A and B's safe metadata/on-demand interaction.
It does not prove unbounded content loading, general C stale selection
acceptance, installed runtime or formal release. No ledger promotion,
network, source write or native runtime/capture claim.
