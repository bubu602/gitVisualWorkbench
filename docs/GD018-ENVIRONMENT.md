# GD-018 native executable and environment detection — partial
The design p59 calls for actual version/build capability checks, path replacement, and prior output review without re-running a command. The desktop creates a separate private CoreClient, explicitly confirms the chosen executable, and performs fixed Hello plus typed environment probes without opening the current repository. Only Git's builtin inventory and fixed build fields are observed; no executable is started from config or PATH beyond the explicitly selected Git. Builtin presence is distinguished from business-operation authorization; absent builtin entries remain unknown rather than claiming an external program is absent. Optional ssh/gpg/git-lfs PATH checks report only filename availability, not execution capability. The build output view contains captured normalized whitelisted fields and explicitly redacts other fields including shell path, compiler metadata, and unknown data; expanding it performs no query.
Editing the executable or options synchronously clears the table and output, increments a dialog epoch and closes the prior private session; late responses cannot populate a newer selection. Missing or unsupported Git can be reselected without changing the active workspace. Actual dual-query IPC and Qt recheck/invalidation tests are added. Full native three-platform evidence and installation capability coverage/visual parity remain pending.

Wave34: actual builtin presence is labelled “可用” only at the command
inventory level, unobserved external execution remains “未知”, and optional
PATH lookup absence is “缺失” in that PATH only, not a claim of uninstallation.
On Unix a selected existing non-executable regular file is refused before
starting an independent probe or asking execution consent. Windows leaves
runtime launch/permission decisions with the real native core; no simulated
Unix permission result on Windows. Missing or inaccessible paths leave the
picker available and the current repository session untouched.

The actual typed environment receipt now has a second epoch/session check at
the queued UI presentation boundary. The both-hash Qt source fixture observes
the real independent CoreClient reply before presentation, changes the selected
path, drains the queued presentation, and checks that table, raw output and
status stay invalidated; it checks main request/generation, tree, HEAD, branch
ref, index, config and live bytes unchanged. Separate actual missing and Unix
non-executable fixture captures occur only after these respective assertions.
The native protocol test rejects environment diagnostics on each actual opened
repository object format and checks source bytes. Wave34 is source-only;
integrated native/Qt execution and installed evidence are not claimed.
