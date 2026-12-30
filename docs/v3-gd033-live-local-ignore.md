# GD033 current worktree local ignore diagnosis

Existing fixed-commit immutable ignore checks remain unchanged. The additional
typed 820/821 read-only scope supports a concrete ordinary selected relative
path in the current direct files-backend worktree, including unborn HEAD with
missing index and existing staged entries. It accepts internal spaces and
preserves exact ASCII case and spelling, rejects unsafe paths and directory/
symlink/special-file/alias ambiguity, and does not read selected live file
contents. Linked/bare, sequence, case-folding, sparse, included and unsupported
extension/redirected configurations refuse rather than guessing semantics.
Local and external global excludes are deliberately separated: the actual
current ancestor .gitignore files (including unstaged rule changes) and
.git/info/exclude are covered, while source global/user/system and configured
external rule files are not opened. This is explicitly local-only, not a
complete effective system Git result.

The current source physical root and metadata identity are captured without
running any command in the source repository. Direct actual HEAD/ref bytes
and selected path metadata, relevant rule bytes, no-follow raw index bytes
(max 4 MiB; native DIRC v2/v3/v4 and format checksum) and fixed local config
are frozen and rechecked. Missing and empty rule/index state are distinct.
Config is interpreted with a fixed isolated no-includes native config parser,
never passed to Git as source configuration. The raw SHA-1 checksum helper
was moved unchanged from the Linux ordinary first-commit module into the
portable staged-index module; Linux callers retain their existing alias.

In a generated private native repository, exact rule bytes and raw index are
copied under fixed names; no source object alternate, repository config,
external path data, or live target contents are copied. A zero-length private
marker represents only an observed regular selected file. The native whole
index catalog determines exact path membership, and stage, sparse-directory,
alias and ancestor/descendant ambiguity are refused. A native verbose
--no-index check-ignore NUL record gives matching source/line/pattern; separate
native quiet checks with and without index validate ignore and tracked
override independently. Return selected actual rule SHA-256/line and
redacted pattern, both rule result and tracked status, optional ignore-index
display, and explicit external exclusion scope. Copied raw index unchanged,
complete source rule/config/index/path/ref identity and current context
rechecked. This is a bounded observational consistency check, not a source
lock, write authorization or guarantee against external ABA.

Qt's existing ignore query entry now offers immutable commit or current
local rules (unborn defaults current), explicit ignore-index display, exact
current request tree/path/mode response matching, selected matched rule and
line reveal, redacted raw matching fields without rerunning, and clear
tracked/ignore/negation/no-local-rule states. It does not open source files in
an external editor. No writes, execution task, or formal installed claim.

## Evidence

Disposable native prototype independent private rule+raw index copy matched
source native oracle 12/12 (SHA1/SHA256 × tracked, ignored nested path with
spaces, negation, local info/exclude, missing ancestors and no rule), plus
native absent unborn index remained absent. The source test
`maintenance::live_ignore_actual_local_rules_and_raw_index_unborn_and_born_both_formats`
covers born/unborn, actual missing and existing index, live local priority,
ignored tracked override, explicit ignore-index, no rule, actual updated
rule, external exclusion scope, invalid path/symlink/lock and wrong context,
complete source snapshots and raw selected rule/index digests. Proto descriptor
and diff checks passed. Exact product native and Qt execution remain pending;
no full original GD033 visual acceptance claimed.
