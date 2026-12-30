# GD-012 initialization — formal V3 foundation (partial)

Design: original V3 PDF physical page 53; GD-012-A/B/C and linked GD-217.
The recent repository page now opens a real form (directory picker, initial
branch, default/SHA-1/SHA-256 object-format choice, bare-mode choice, cancel,
open-existing route). A separate explicit trust prompt explains the bounded
content read and no-write policy. The typed private IPC 77 → 78 preflight is
read-only and requires a successful trusted executable handshake. No creation
request exists in the production protocol.

Linux preflight pins the literal path through nofollow directory descriptors,
checks ancestors and nested directories for existing Git metadata and case
aliases (an exact, fd-verified, empty ancestor-only .git directory is not a repository; its identity and observed emptiness are bound into each check; all target/nested markers remain blocked), refuses symlink/hardlink/special files and mount crossings, and hashes
bounded source contents (4096 entries, 16 MiB, 32 levels) without exporting
content or hashes. Git itself validates the initial branch by fixed
check-ref-format invocation. Directory access permission is checked without
creating anything. The result exposes only path/intent and counts, not a write
permit. Existing repositories are refused rather than reinitialized; the
independent open-existing route remains available. Bare mode, Windows and
macOS preflight fail closed. The UI explicitly says that production creation is
unavailable. Empty ordinary repositories receive a truthful first-commit
guidance banner, not a simulated completed wizard.

A Linux-only unit-test adapter owns a newly-created isolated fixture directory,
uses a consumable plan and separate confirmation, runs actual Git init with
empty templates in a same-filesystem private staging directory, verifies
branch/format/unborn state, flushes generated files and directories, rechecks source and publishes the complete
Git-generated metadata with fd-relative renameat2(RENAME_NOREPLACE). After
publication it flushes both pinned rename parents and verifies actual Git and source bytes again; unknown postreadback
must not retry or remove created metadata. Test adapter is excluded from
production builds and cannot accept user directory paths. Real source
preservation, conflict and reinitialization rejection, symlink and replacement
checks are exercised by the disposable tests.

Not yet release authorization: arbitrary external writers are not coordinated
with the read/check/publish boundary, process-crash durability and recovery
remain unproven, platform-exclusive publication is Linux-only, and GD-217
candidate selection and GD-218 handoff remain incomplete. No formal A/B/C or
FLOW-01 completion claimed. Production write authorization, exclusive resource
lease, durable recovery ledger, native platform behavior and real installed
screen/flow acceptance are required before enabling the creation action.
