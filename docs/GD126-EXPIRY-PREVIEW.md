# GD-126 safe expiration preview

The actual sidebar entry **不可达对象预演** opens a default two-week preview.
The V3 physical page 167's scope, expiration option, candidate view and
cancel/review behavior are represented by the real dialog; expiry is
intentionally restricted to fixed 1, 14 and 30 day conditions. No arbitrary
Git parameter, shell or executable cleanup endpoint is offered.

- Bound and capture the direct object store, source loose-object modification
  times via no-follow directory handles, validated ref/reflog OID roots and
  supported staged index. Reject unsupported/indirect/shared/shallow
  storage, corruption, locks, invalid or changed observations.
- Before preview, perform actual limited fsck with reachable roots and actual
  independently verified packed-duplicate preview. In an independent private
  copy, restore each captured loose object mtime and check its seconds-level
  value; never change source timestamps. Freeze an absolute cutoff based on
  the selected days.
- Run only Git `prune --dry-run --expire=@<frozen epoch seconds>` in the
  private object store. Validate each returned loose candidate's exact OID,
  type, cutoff and prior verified unreachable/dangling diagnosis. Verify
  and separate actual duplicate-packed output against GD127's independently
  verified OID set. Never blend duplicate cleanup with unreachable candidates.
- Compare original object bytes, source mtime observations, captured roots
  and staged-index digest again. A changed observation invalidates preview.
  This is not an atomic lock or authorization for future deletion.
- Changing expiry in the actual dialog disables old rows and their selection
  actions immediately; only a fresh preview restores candidates. A selected
  dangling commit can open its actual independent detail/recovery branch
  draft route, after first closing and invalidating the candidate list.
  No actual protection ref or source cleanup is created.

Acceptance tests: actual old/fresh unreachable loose fixtures and separate
packed duplicates in SHA-1 and SHA-256; candidate exists only for correct
cutoff, invalid days rejected, full source byte and mtime unchanged. Actual
Qt test uses a real old loose commit fixture, invalidates rows after changed
cutoff, opens candidate commit detail and suppresses late navigation result.
Full protection-ref execution, backup/external writer coordination, other
expiry syntax, platform and package acceptance remain outstanding.
