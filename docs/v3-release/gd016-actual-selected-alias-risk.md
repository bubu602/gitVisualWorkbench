# GD016-B/C: actual direct alias risk and cancel-only local draft

Original physical page 57 / SPEC GD016: distinguish ordinary aliases from
external interpreter aliases, display their actual local source and high
risk, prohibit auto trial; cancel a repository-only draft without changing
local/global config, return to original observed value.

Existing native direct metadata used independently read private
`config --file - --no-includes --null --list` but only counted definitions
whose first byte is !. It did not identify actual ordinary first-word chains
reaching an external alias, nor offer selected source/risk and return to the
original local value. This change retains the existing name/count redaction
and bounded native parser. From actual direct records, conservatively traverse
a maximum of 100 alias identities and each possible first-word definition
once per origin. Flag direct/transitive external interpreter possibility,
possible cycle, duplicate/unrecognized/quoted/include or incomplete expansion.
No effective-config precedence inference, complete expansion, trial, or
execution. An unrecognized literal is not declared safe.

Only a unique visible-name direct literal from a narrow exact display-only
allowlist (e.g. `log -5 --oneline`, bounded decimal count 1..100) may be
returned. It is the actual direct literal, NOT an effective alias expansion
or execution permission. Arbitrary arguments, shell commands, secret values,
hidden names and duplicate/ambiguous/cyclic/external risk values remain
undisclosed. Source-only result identifies the actual direct config source;
global/system/include are not read. The selection screen shows actual
risk/source and an exact limited original literal with optional copy.
Only an observed unique displayable literal can prefill an in-memory
repository-only draft; no save or trial action enabled. Cancel discards it.
A fresh entry reads the actual original local value again, not the discarded
draft. No repository or global changes.

Dualformat actual native source tests create external, indirect, duplicate,
cyclic, leading whitespace, quoted, unrecognized secret and ordinary aliases
and confirm exact observed flags/literal, absence of secrets and sentinel
execution and unchanged source. Dualformat actual Qt source tests assert
selected transitive risk and disabled trial/save, actual original direct
literal, exact original clipboard even after editing the in-memory draft,
no extra query on cancel, then fresh original local value and untouched
fixture global/repository/index/worktree/HEAD. Canonical source captures
GD-016-actual-external-alias-risk and GD-016-local-alias-cancel-reopen only
after actual typed/visible assertions. Original count-only test remains
compatible. Protobuf descriptor and diff checks pass; no native build/run
or installed/formal acceptance claim on this source checkpoint. GD016-A
actual save and effective command-center alias expansion remain incomplete.
