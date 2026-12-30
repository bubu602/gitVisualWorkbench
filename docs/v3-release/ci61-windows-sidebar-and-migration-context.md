# CI61 Windows exact sidebar and migration context

Full run 52693464341, Windows job 163075526277, candidate
333e4f37f545684edab9d17419adf61ca67febb68e0133ba742a7a937c8b975e.
Core/desktop build reached the native Qt suite. Two relevant failures:

- Both `productionThemeToolWidths` data rows (1100x650 and 1600x900)
  recorded `sidebarScroll` viewport 286, widget 293. The existing 300px
  cap plus native 14px vertical scrollbar gutter cannot fit the 293px
  measured content. The sidebar layout used two 10px horizontal insets.
  Compact these to 4px each, recovering 12px without shrinking glyphs,
  truncating labels, changing button padding/vertical hit targets, enlarging
  the cap or removing any existing control. Retain dynamic measurement and
  genuine too-wide horizontal scrollbar fallback. The test's original
  viewport>=widget, actual 300px cap, late wide label fallback, controls,
  focus, and overall geometry assertions are unchanged; additional native
  layout/gutter diagnostics report the actual dimensions.
- All seven `migrationSelectedDiagnosticRoutesActualLocal` rows failed
  the same phase-1 compound "capability context lost" guard. The actual
  candidate checked whether a raw displayed core path contained the Qt
  fixture's literal `root_`. The core's Windows filesystem canonical path
  is native/verbatim (Rust canonicalize + path_string); Qt uses forward
  slash path spelling. This is a concrete cross-platform mismatch in the
  display assertion, not proof the native tree selection was changed.
  Render the human-facing project root using the existing platform-aware
  path spelling helper; keep the exact authorized raw root in accessibility
  and tooltip, and the existing query tree, selected path, generation,
  current page and history endpoint guards untouched. The fixture separately
  resolves the authorized observed root and actual fixture directory to
  equal nonempty canonical paths, asserts the exact displayed root/HEAD
  lines and raw identity, and reports each predicate if still failing.
  It does not replace the authorized path with a display normalization in
  any request. All actual CVS, rebase, history, web route and no-write
  assertions are unchanged.

These are source-only changes. Native Windows width/layout and migration
route completion are pending rerun. No formal acceptance, hidden test
skips, changed source authorization, or new network/write behavior.
