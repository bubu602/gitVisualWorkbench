# GD-124 bounded integrity query

V3 reference physical page 165 reviewed. This is an actual repository sidebar
entry plus the existing maintenance route. It exposes selectable reachability
and ignore-reflog options, typed diagnostic problem filtering, dangling commit
view and full OID copy. It explicitly **does not certify overall repository
health**.

## Supported scope and conservative refusal

- Ordinary direct files-layout object store with no external alternate,
  shallow, unsupported shared or indirect repository layout. Same 64 MiB /
  10000 physical object limits. Existing derived graph/MIDX indexes are not
  interpreted by this integrity check.
- Capture direct loose/packed ref contents within 8 MiB / 4096 metadata
  entries and a bounded directory depth. Resolve only strict Git ref
  names and exact full OIDs, with bounded symbolic resolution. Replay only
  unique OID roots into synthetic private refs. Optionally include old/new
  OIDs from captured reflogs; identities and messages remain private and
  are never copied to the scratch Git repository or emitted.
- Existing no-follow source staged-index capture is written only to fresh
  private storage. Split/unsupported index forms can fail closed;
  staged index data are not interpreted by the source Git process. Shared
  worktrees and source active lock records are unsupported/busy.
- Run bounded Git fsck --full on the independently created bare copy,
  with captured synthetic roots and staged-index cache where applicable;
  optional second unreachable-object pass. No source config, replacements,
  hooks, network, cleanup or recovery ref creation. No actual maintenance
  write operation exists in this route.
- Existing process isolation, timeout, stdout/stderr caps and resource
  monitor remain in effect. Only finite typed category/OID fields are
  returned. No arbitrary stderr or object contents, reflog data or
  source paths are emitted. Duplicate diagnostics are reduced; unsupported
  errors may be categorized as other/unknown. Never turn a nonzero exit,
  unknown error, warning, cancellation or limit into a healthy result.
- Re-capture object store, root metadata digests and staged-index digest
  after the query. Changed observations invalidate the result; no source
  lock is deleted. This is observation, not an atomic source-filesystem
  transaction, and must not authorize further writes or cleanup.

## Acceptance mapping

- GD124-A: SHA-1/SHA-256 real Git fixtures make a reflog-retained dangling
  commit, confirm optional reflog roots change reachability and actual fsck
  emits dangling/unreachable typed rows. Qt test uses real dialog filter
  after rerunning ignore-logs option.
- GD124-B: deliberate fixture missing object returns incomplete typed
  damage/missing diagnostics; malformed symbolic ref is rejected without
  following its target. Qt test observes incomplete state. Query
  cancellation follows existing dispatcher/process limits; no complete
  result is issued on failure.
- GD124-C: generation-bound Qt navigation discards late result; real
  fixture compares full source bytes before and after queries. Source
  index/worktree checks also performed in Qt.

Full health on every ref backend, shared-worktree or partial/shallow layout,
large repository scopes, precise raw error provenance, full object count,
cross-page recovery workflows and Windows/native package validation remain
unverified or deliberately unsupported. A full V3 acceptance claim is not
appropriate from this bounded slice alone.
