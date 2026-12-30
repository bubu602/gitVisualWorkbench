# GD-013 responsive repository structure (source correction)

Exact base `28f8ab903fc48bfb5eddd192708009458f0ddf4b5b92af6584844f149c15015c`.
Original reference physical PDF page 54; canonical GD-013 page hash
`172b65acaf35b1b2aa783dca7b9b69eb9fe5b1c03df9a202c1be43d40cd204fb`.
Actual CI57 source capture `GD-013--repositoryStructureSelectsTrustedLinkedTreeWithoutSwitching.png`
in the independent native Linux source visual artifact, 1100x650 px.
The original private reference and capture are inspected locally, not copied
into this repository. The reference uses approximately 37% condition /
63% result area at 1600x900.

Observed defect: at 1100x650 the nested condition scroll consumed roughly
410 pixels of the available content width and the right repository-result
table only around 308 pixels. Fixed widths of 170 (item) and 130 (state)
left the actual location column near 30 pixels; paths reduced to "/…",
with a horizontal scrollbar. The associated-worktree list and action were
mostly below the left viewport. This is a GD013-specific nested layout
issue, not missing native metadata. No global toolbar/sidebar/history
redesign or other page layout changes in this patch.

The production condition/result splitter now uses an adaptive initial
ratio, bounded condition width, noncollapsible panes and larger result
allocation. The table measures its actual post-layout viewport on resize/
show/font/style and reserves meaningful location width; item/state widths
are bounded, with scroll fallback at exceptionally small width rather than
squeezing the path. The GD013-only delegate wraps unbroken path tokens,
sizes rows for visible lines, and explicitly elides only the last bounded
line of exceptionally long values. Full actual item text and tooltip remain
unchanged; actual "复制所选" copies the full selected value. No fake path data,
new native query or write. The selected worktree button is above the
independently scrollable records, query spacing is compact, and freshly
observed current/selected row is selected visually without initiating
trust, navigation or a repository switch.

Existing actual linked-worktree test remains: independent index, shared
object directory, reference storage, original tree/source unchanged and
late response not covering another page. Additional tests assert the actual
result pane wider than query pane, meaningful non-clipped location column,
horizontal scrollbar absent at 1100x650, wrapped row height when required,
exact full copy and tooltip, and responsive larger width at 1600x900.
Existing GD013 source capture remains at 1100x650; optional additional
GD013-wide capture at 1600x900 only after actual assertions pass.
This checkpoint has passed focused C++ syntax checking of the exact new
delegate/viewport helper against real Qt6 headers, but no linked Qt build,
native test, or corrected screenshot yet; source/runtime and independent
visual parity are pending. Formal acceptance status unchanged.
