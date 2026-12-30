# GD015-C: explicit actual direct identity observation and cancel/re-entry

Original physical page 56 / SPEC GD015 requires repository-scoped author
name/email, separately author/committer/signing and cancel preserving the
original local/global settings. Earlier combined configuration and GD118
views were intentionally redacted; they did not have an explicit selected
local identity editor that could freshly redisplay actual original values.

Keep existing generic redacted views unchanged. A separate explicit consent
from the direct local config screen authorizes only the selected repository's
direct user.name, user.email and literal commit.gpgsign observation. Request
882 / response 883 is read-only, no save endpoint or execution grant. No
effective, global, system, include or ambient identity is read. Use existing
bounded anchored LocalConfigObservation and fixed private native Git config
parser with no includes. Return a literal name/email only if exactly one
nonempty supported value is present; duplicate/invalid/missing fields have
explicit state and no unusable value disclosure. Name is bounded, trimmed,
free of controls/angle/bidi characters; email uses a deliberately narrow
ASCII address shape. Other signing literals remain hidden.

For the actual valid pair, use an independent private Git bare directory,
explicit empty global config and private HOME/XDG, fixed GIT_AUTHOR_* and
GIT_COMMITTER_* equal to the observed direct pair. Check native Git var
GIT_AUTHOR_IDENT and GIT_COMMITTER_IDENT separately against the actual pair;
no commit, signing program, hooks or source write. These are isolated
direct-pair checks, never current effective identity. Reread direct config
and compare its private full capture seal and parsed bytes; changed
observation fails stale. No raw source seal serialized or persisted.

The source screen shows the exact selected direct config path, actual
unique local fields, separate author/committer check and local signing
state, with effective identity explicitly unknown. Editable inputs change
only this in-memory draft, leaving the actual observed table untouched.
Invalid drafts are identified, save permanently disabled, cancel discards
the draft, and re-entry requires fresh explicit consent/read. No actual
local or global save, so GD015-A and partial-write GD015-B remain incomplete.

Added dualformat actual native tests: explicit local read, no consent,
legacy email redaction, real author/committer checks, fresh same observation,
duplicate/missing/invalid field suppression and source preservation. Actual
Qt SHA-1/SHA-256 disposable fixtures exercise real consent, observed local
pair and separate native check flags, invalid/valid in-memory draft, cancel
without extra query, fresh actual original values and unchanged source/
global config/index/HEAD/live file. Canonical capture
GD-015-local-identity-cancel-reopen after actual UI/receipt assertions only.

Actual standalone installed Git 2.47 native author/committer var semantics
were verified in disposable isolated SHA-1 and SHA-256 bare directories;
this does not establish integrated app runtime. Protobuf descriptor and
git diff check passed. Source-only checkpoint, no heavy build, native CI
pending, no installed/formal release acceptance claim.
