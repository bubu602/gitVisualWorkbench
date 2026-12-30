# GD017: actual selected installed builtin concise usage and late-result isolation

Original physical page 58: selected installed topic description, preserved
search, fallback when manual viewer unavailable, and no late result replacing
new selection or changing repository. Previously only static in-app concise
help existed; installed-manual filter correctly remained unknown.

The selected help/command center now offers a separate explicit read of
actual installed builtin concise usage for a narrow allowlist (restore,
status, log, diff, switch), using the already trusted Git executable in an
independent core that has **no opened repository**. The new typed request
842/response 843 requires explicit selection. Verify actual native builtin
inventory first; then run only the exact builtin `-h` in a fresh private
system temp directory with absent GIT_DIR and explicit exclusive empty config,
sanitized Git environment and private HOME/XDG. Refuse temp in a repository
ancestry. Never invoke git help, man/browser/viewer, alias, external command,
user-supplied arguments, repository worktree or config. Bounded actual
usage from exactly one stream must have native usage exit 0/129 and matching
`usage: git <topic>` prefix, printable bounded lines. Unknown/malformed
output is unavailable, never fabricated. No automatic browser link:
the original in-app explanation and copy-only official link remain.

Native concise usage comes from the actual installed Git version, not the
full installed manual. Full-manual/viewer status remains unknown and the
existing "only installed manuals" filter is not falsely promoted. The real
selected pane shows native source and exact topic. Independent request epoch,
source context, exact row/search, trusted path/version and response identity
must all match. The actual response is applied on the next event turn; any
new selection or search invalidates the pending/received result and closes
that independent session. The source MainWindow generation is not changed.

Actual local native Git 2.47 test commands verified short usage exit129:
restore/log/diff/switch use stdout, status uses stderr. Both streams are
explicitly handled without accepting general errors. Added pure parser
negative, actual native dual-format source fixture with no-repo scope,
actual restore/status usage and refusal of unknown alias/raw arguments/
no consent, source bytes preserved. Added actual Qt dual-format fixture
observes real old restore response then changes search before queued
application, independently reads actual new status response, verifies old
pane not applied, exact new usage/search retained and source HEAD/index/
config/live file unchanged. Canonical source capture GD-017-native-selected-help
only after real assertions. Existing static fallback test unchanged.
No full-manual installed availability, native viewer, network or formal
release claim. Source-only protobuf descriptor/diff checks passed; native
product tests await CI.
