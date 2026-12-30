# CI59 macOS source fixture modal identity correction

Exact CI59 candidate 9d1dfa3cf62ca65df4eb5e9d24aa28c4178131856f211b11ea43bcca6a1735d5, run 52687802736, macos-15 job 163057037959. Core tests and desktop build succeeded; desktop 8/16, source failure. The native Qt6.8.3 arm64 message box's actual windowTitle was empty in the Mac logs. Real visible dialogs and exact earlier fixture steps existed; title-dependent selection then timed out or failed to observe the receipt.

This change adds stable production object names to actual specific dialogs, preserving original title/icon/text, controls, user consent/default rejection and scope:
- patch output duplicate warning (phase 7, existing new-only output already saved), exact existing cover filename and no-overwrite warning, actual OK;
- environment Git executable permission (phase 1), exact canonical chosen executable, only fixed version/capability query, actual enabled Yes and default Cancel;
- maintenance registration raw receipt (phase 2), exact redacted original 0→1 evidence, actual Close;
- durable backup export confirmation (phase 3 after actual save filename selection), exact path/new-only no upload/reset and default No; named actual publication receipt, selected archive read confirmation, independent native raw index/HEAD restore receipt. The bounded existing-file chooser fix from CI59 Linux is unchanged;
- detached mutation receipt shown after generation change or same-generation cancellation, exact target/staging or independently verified backup path and lack of reauthorization; stale preview still shows no receipt;
- registered worktree read-only open confirmation, actual selected fixture A/B path and default Cancel, no Git checkout/index/ref writes.

Fixture recognition uses actual QMessageBox class, unique production semantic ID, title if exposed, exact semantic body and required standard action/default where applicable. No arbitrary affirmative click or accepting an unexpected title-less modal. The earlier Linux GD208 wording fix is already separate. Three last-observed timeout cases (rebase grouping, FLOW08 occupied worktree route, ordinary conflict index consent) are owned by the adjacent correction lane, not silently marked passed here.

This source-only patch does not claim a new Mac test result or installed package. Native Qt execution and the unchanged safety/backup/no-overwrite/readback assertions are required.
