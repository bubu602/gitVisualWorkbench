# Native package smoke: read-only probe evidence v2

The acceptance-only GUI sends fifteen typed IPC requests against the generated SHA-1 fixture on both its first and repeat run. The nine v1 probes are unchanged. Six additional replies must match known answers:

* Exact refs: the fully qualified parent branch resolves to HEAD's parent and the root tag to the fixture root commit.
* Object metadata and largest files: the committed blob for tracked.txt is four bytes, mode 100644, and the only regular file; staged and working-tree contents must not be substituted.
* Stable patch identity: Git's stable ID for the tracked.txt change from one to two is checked together with its parent and tip.
* Direct local config: synthetic name/email entries are counted but their canary values must not appear on the response wire.
* Annotated tag draft: requesting the existing root tag for HEAD returns the exact collision and original target; no tag is written.

All existing workspace navigation and stale-state checks still run after these probes. The harness hashes the disposable repository across installation, each run and removal. The CI gate requires both native platforms, the exact candidate and workflow run, a 20,000-commit fixture, v2 and fifteen valid timing entries per round. A timing of zero is valid. A historical unversioned or v1 report remains readable outside that gate.

Run the report gate with:
```
python tools/acceptance_report.py --native-20k --expected-sha <candidate> --expected-run <run-id> linux.json windows.json
```
