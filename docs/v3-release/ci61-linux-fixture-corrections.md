# CI61 Linux source desktop fixture corrections

Full run 52693464341, native Linux job 163075526172, exact candidate
333e4f37f545684edab9d17419adf61ca67febb68e0133ba742a7a937c8b975e.
Core tests and pinned native groups passed; the separate both-Git-and-shell
pinned Qt FLOW01 source lane aborted after the first actual data row
`unbornStageActualFiveOfSeven(sha1-absent)` timed out at 300 seconds.
No pinned Qt fixture screenshot was obtained. Ordinary desktop was 13/16
CTest groups, with three actual failures:

* GD013 linked structure copy expected the full selected ref but copied
  the exact linked path. The fixture performed `setCurrentCell(row,1)`
  then `selectRow(row)`; row selection can reset the current index to
  column 0. Select the row first, then set its exact current cell without
  altering selection, assert both row/column and item selection, and keep
  the real QAction/clipboard exact ref assertion. No production copy behavior
  is changed or weakened.
* Responsive header fixture failed before opening an app because
  `git switch -cq <branch>` is not the intended argument sequence:
  `-c` takes a branch argument. Use distinct `-q`, `-c`, branch arguments.
  Retain the real long branch, both viewport sizes, exact copy/accessibility,
  geometry and offline clearing assertions.
* GD147 static metadata modal appeared but the typed readback compound
  assertion failed. The **exact CI61 candidate source** registers the
  passive observer after the MainWindow production result slot, which
  enters the nested modal before the observer can run. Wave22 already
  orders the observer first. Retain that correction and count exactly
  one static response, bind its actual tree and all verification flags/
  direct+peeled/pack counts, compare the displayed counts and both exact
  SHA values/tooltips to the receipt, and separately report each failure
  predicate. Also count the actual daemon/archive read responses in the
  existing GD148/GD146 continuation. No core, write, network or capture
  gate changed.

The ordinary source screenshot archive 18218855079 downloaded 9,759,801 bytes
with SHA-256
`afd647bd37ab72d9fbd0b93bf777df3e4406ecf68002c0eb99ef6e7bff987a66`,
matching the CI upload. It contains 122 PNGs, 102 unique GD pages and 3 unique
FLOW IDs (08/09/10), no cross-ID duplicate pixels; same-ID FLOW09 blocker
pixels repeat across hashes. All CRC, file hashes, canonical reference
hashes, membership and decoded dimensions were independently checked.
Source suite failed and no installed/release eligibility is asserted.

Pinned Qt artifact 18217662040 downloaded 2,226 bytes with SHA-256
`d464edb231694b42ab1ee6b82d0cef09f400c889b0dc1d6a58d6f523b49a00b0`.
Its manifest and log are hash-bound; exit status 134 and zero captures.
The separate timeout correction is out of scope. None of these source
fixture corrections is native runtime proof until the exact candidate is run.
