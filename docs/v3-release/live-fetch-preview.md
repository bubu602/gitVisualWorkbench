# GD048 / GD230 — Actual controlled local fetch preflight
From the actual selected enrolled local remote advertisement, a nonempty
remote tip and existing local HEAD allow independent one-shot consent
**私有抓取预核验**. Both exact OIDs and the prior config/target identity
are bound to a new random token. Navigation, failure or any attempt retires
the token. A changed source config, local HEAD or actual remote advertised tip
invalidates this preview.

After confirmation, native pinned upload-pack negotiates exactly that advertised
commit through bounded stateless stdin/stdout. Its sole possible Git child
resolves via a freshly created private copy attested to the installation hash.
No remote URL or caller command is passed to the native subprocess. The actual
PACK goes into a new, isolated, no-alternates disposable bare receiver via
strict index-pack, a fixed absent-only ref CAS, strict fsck and independent
readback. The original enrolled receiver is sealed before/after transfer;
the ordinary selected source receives no objects, ref updates, worktree or
configuration writes. The new receiver is released with the request.

Both actual immutable commit metadata and recursive tree entries are observed:
the ordinary local pinned HEAD through an existing isolated object-only view,
the remote pinned commit through the fetched private receiver. The comparison
shows commit/tree OIDs, sanitized author names and identity equality (email
never disclosed), plus added/removed/modified/unchanged path counts. It compares
exact tree snapshots, not ancestry, merge/rebase, or a claim of production
fetch completion. Unsupported metadata/large trees/ambiguous alternates fail
closed; external network, HTTPS, credentials and actual production mutation
remain unsupported.
