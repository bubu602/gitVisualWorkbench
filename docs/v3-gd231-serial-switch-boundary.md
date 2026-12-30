# GD231-B native serial repository-switch precursor (source only)

The ordinary desktop pipeline has exactly one active query, with a queued
new selection. An approved Open of repository B retires A's visible
selection immediately; the old native terminal response must drain before
the queued Open actually reaches the core. The normal CoreClient parses
that one response, updates TaskAudit for its original request/generation,
and only then emits it to MainWindow. It cannot first receive A's terminal
response after a successful B native Open under the existing serialization.

The dual-format `taskAuditActualPendingSwitchKeepsOriginalRecord` source
fixture holds an authentic pending native history-search frame at the
disposable CoreClient stdout boundary before audit/UI receive it. It
peeks for exact old request, generation, tree and matched commit without
consuming. It selects distinct repository B via real trusted Open
consent, asserts the queued B target and retired A view, then reconnects
the normal CoreClient reader and drains that frame exactly once through
normal audit + dispatcher. The old record alone transitions from cancel
requested to completed without presenting A's stale history result; the
old immutable record identity and all other pre-drain records stay
unchanged. Real B Open and history subsequently bind distinct repository,
tree and commit identities. The actual audit dialog defaults to B, then
allows explicitly reading A's old exact redacted record without changing
B or enabling the selected old tree's lock check. Both independent fixture
repositories are byte-sealed.

No production code or authority is changed, no response is fabricated,
and no consumer is separately invoked or replayed. The source fixture
does **not** demonstrate a literal first delivery of an A terminal
response after B's native Open, which is not a reachable normal serialized
wire order. Existing synthetic TaskAudit unit tests cover isolated
out-of-order record robustness; this is separate, partial runtime-scenario
coverage, not full GD231-B/formal acceptance. Actual dual-format Qt runtime
and the rendered legacy audit dialog capture remain unverified.
