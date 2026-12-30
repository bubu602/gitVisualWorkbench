# GD-084 / GD-089 responsive local patch and mail lists

Exact base `3a9888e7287f4ca4c04b4ab9c95d2faa4a8cbe7fbb586ff1b51934720ed32e2b`.
Physical design PDF p125 GD-084 canonical page SHA256
`baf2b27ad215cb30aeb1bd079436e1ceee2ac950e627cdf86286afd8c92bc0f4`;
p130 GD-089 canonical page SHA256
`837d25c42a12d9c778fc400407681db12c83ac92dc002dbee9da72871d7abad5`.
Actual CI57 Linux source screenshots:
`GD-084-fixed-series--patchMailSeriesAndStripspaceRealDialogs.png` (950x560)
and `GD-089-local-mail-draft--patchMailSeriesAndStripspaceRealDialogs.png`
(900x520). Both gave the actual filename column only ~100 pixels: native
`0000-cover-letter.patch` / `0001.patch` appeared as incomplete names. GD089
also clipped the red unconfirmed-extra-address policy and showed stock English
Close. Private original design/artifact inspected, not copied to source repo.

## Local native dialog correction

* Measured actual complete native filenames, fixed type/bytes and address
  policy before allocating remaining space to variable subject; adapts to
  actual fonts, table viewport, header and scrollbar changes. Full filename
  and address policy are never squeezed to zero; explicit horizontal-scroll
  fallback for genuinely small viewport. Bounded subject wrapping preserves
  original native subject text, including actual English Git cover placeholder;
  UI labels are localized, **not** a translation or rewrite of actual patch
  bytes/subjects. Row headers removed and native row separation retained.
* Actual result model text, exact full filename tooltip and accessible text,
  explicit selected-row filename-only clipboard action. No directory path
  guess, no clipboard bulk patch content or hidden recipient hints. All copy
  callbacks capture their dialog-owned widgets by value across nested modal
  lifetime. Existing CI57 summary and stripspace copy lifetime fixes unchanged.
* GD084 exact visible start/end OIDs, actual output count, candidate/local-only
  notice, explicit no-overwrite notice, compact action footer with actual
  save/preview/close. GD089 actual proposed target, explicit zero sent/zero
  uploaded, unconfirmed address warning and readable red policy, actual count,
  disabled send/upload, filename-only local copy. Localized range/recipient
  input and result Close buttons; recipient validation and explicit input
  cancellation remain unchanged. Existing embedded hints only in escaped
  tooltip, not exposed to any new output destination.
* Existing `savePatchFiles` path validation, real QFileDialog selection,
  canonical directory verification, new-only creation, duplicate refusal,
  actual output bytes and source read-only boundaries unchanged. No network,
  actual send/upload, bridge or patch application functionality enabled.

The genuine existing `patchMailSeriesAndStripspaceRealDialogs` test is extended,
not replaced. It still drives actual native generated rows, real asynchronous
chooser, first save, duplicate warning and unchanged bytes, recipient draft,
zero-send/address-blocked/disabled send, stripspace and editable summary
clipboard assertions, untouched index/worktree/ref. Added checks for exact
names/tooltip/accessible role, actual complete filename and policy column
geometry without horizontal clipping at the default dialog sizes, localized
Close and queued actual filename-only copy on both dialogs. Source capture
names are unchanged and only taken on successful real assertions. No additional
fake screenshot.

Focused exact sizing/copy helper C++ syntax check passed against real Qt6
headers. Full linked Qt fixture/native execution and corrected screenshots are
not available from this source-only lane; no independent visual match,
installed candidate acceptance, full original form layout parity or formal
release case completion is asserted.
