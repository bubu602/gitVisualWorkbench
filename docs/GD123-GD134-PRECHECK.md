# GD-123 / GD-134 read-only maintenance evidence

V3 physical pages 164 and 175 reviewed. Two actual sidebar entries:
repository GC precheck and legacy redundant-pack component diagnosis.
No source GC, prune, pack-redundant, maintenance scheduler, backup creation,
repository locking or write transaction are invoked.

## GD-123 GC precheck

- Begin with direct ref-layout and activity-lock checks. A visible
  packed-refs/HEAD/index lock or maintenance marker yields a typed busy
  result and pauses before deeper checks; the lock is never changed.
- Capture object/ref/reflog/index state, collect actual bounded loose/pack
  statistics, run the limited integrity query with all captured reflog
  roots and reachability, and only when integrity completes inspect
  verified duplicate loose candidates using private dry-run.
- Unknown integrity, damaged packs, resource limits, and unverified
  duplicates do not become zero or authorize cleaning. Observed dangling /
  unreachable OIDs require independent protection review.
- Direct repository GC expiry-policy fields are observed using private
  config parsing without includes, global/system settings or execution.
  Only validated simple relative-age and now/never forms are shown;
  unknown, multi-valued, indirect and unset fields remain explicit.
  These are not effective expiry rules. No object expiration or
  actual deletion candidate calculation is offered.
- Capture object/ref/log/index/config again after composing checks and
  reject stale observations. No protection guarantee against external
  concurrent processes is asserted.
- UI presents separate current observations and planned review states.
  Cancel is the default. Confirm is review-only and unavailable with
  activity lock, incomplete diagnostics or protected objects. It never
  dispatches GC or stores an executable plan. Existing integrity
  diagnostic is the actual secondary route.

A: dual-format precheck fixture reads observed policy/counts and no
source change. B: unreferenced object fixture requires protection; real
index lock returns busy with no changes; unknown policy is redacted.
C: actual Qt cancel and old-generation suppression, source byte checks.
Independent protected-ref creation, backup receipts, source-file expiry
policy reconstruction, final checkout/approval transaction and actual GC
execution remain deliberately out of scope.

## GD-134 legacy component diagnostic

Runs only `git --list-cmds=builtins` in an independent private location,
observes actual Git version and whether the exact legacy name occurs.
Never invokes the helper, generates a redundancy analysis, or assumes
presence implies safe support. No legacy analysis/task history has been
collected by this workflow, so it prominently says uncollected. The real
**查看回收计划** button opens GD-123 precheck in current repository scope;
operation-log navigation remains disabled and honestly labelled uncollected.
No business task or remote/source operation is created.

A: actual Qt route to current repository precheck. B: explicit uncollected
history and observed capability presence checked against real Git builtins
in both SHA-1/SHA-256 fixture loops. C: no source byte changes and late
navigation ignored. Legacy task-history integration and full cross-page
GD231 acceptance remain outstanding.

These are implementation/verification slices; they do not constitute all
V3 destructive-maintenance or package-level acceptance.
