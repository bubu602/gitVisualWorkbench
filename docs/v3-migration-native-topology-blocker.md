# GD151/152 selected migration local readiness — actual native diagnostic blocker

Exact integrated core candidate
`3a9888e7287f4ca4c04b4ab9c95d2faa4a8cbe7fbb586ff1b51934720ed32e2b`
built successfully in 3m10s using actual Git 2.56.1, explicit approved native
Git binary SHA-256
`97544cf49c1d8cd7e4963e396bea2b7a54c408992c7afbea6ecee013fe51a755`,
locked/offline Cargo, low-debug nonincremental build, one job. Required
`migration_target_readiness::selected_migration_local_readiness_binding_both_formats`
protocol test **failed 0/1**, at generic observation helper, in 0.16s:
StaleContext. Exact native core SHA-256
`fcb95194338418ea7f184076cbe3ec8713f59228792270bd663645cfbf38b67b`,
protocol SHA-256
`11a443c9759a41be952982b3dddda80ef394ee506eed6124d3b0d2e4de586924`,
log SHA-256
`352119eb5d267b1f081c585213b4b602e9a9d3072af21615b2cf16430ce796fa`.

A separate small actual IPC probe used the exact preserved core process and
generated disposable repository, local source directory, empty target and
metadata-only fake PATH dependency. It independently confirmed Hello and Open
success and the **first** MigrationTargetReview request failing with the
same StaleContext. The actual child native mount metadata showed two identical
mount points for its fixture's `/tmp` ancestor, same device and filesystem root:
lower read-only mount plus writable remount of the same root. The actual
fixture file descriptor resolved the top mount ID. This concretely triggers the
existing deliberate duplicate mount-point rejection; the protected repository
path walk returns Unsafe, which the original code mapped to generic stale.
This is not an old observation replay, private-cache recheck mismatch, or a
proven failure on normal hosted Linux direct local storage.

The source correction keeps the duplicate mount and bind alias prohibition
unchanged and reports explicit Unsupported for protected unsafe mount topology,
not an instruction to retry an unchanged unsupported environment. It adds
per-stage actual response diagnostics, a separate negative fixture for the
observed stacked topology, and a mount-policy unit test source covering direct
local, stacked, subtree/full bind alias and network mounts. The required actual
positive migration test has not been relaxed or skipped. The managed sandbox's
workspace writable mount is likewise a bind subtree and is not an approved
alternative for the positive fixture; do not change the mount policy, perform
mount manipulation or mount a new volume solely to turn this failure green.
A separate actual hosted Linux runner on an ordinary eligible local mount must
run the complete required dual-format positive test before any acceptance
statement. Neither the next source correction nor its new tests have been
built/run locally at this checkpoint. No actual migration, dependency execution,
network operation, source/destination content read or source write was enabled.

## Independent hosted native CI59 positive result

Exact candidate `9d1dfa3cf62ca65df4eb5e9d24aa28c4178131856f211b11ea43bcca6a1735d5`, Linux job [163057037586](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52687802736/job/163057037586): ordinary source protocol and mandatory pinned native `migration_target_readiness::selected_migration_local_readiness_binding_both_formats` each actually passed. The pinned group was explicitly reported PASS. This is the independently eligible host positive result, resolving the managed duplicate-mount fixture blocker for the narrow local observation path without relaxing any path rule. It does not authorize migration execution, arbitrary external connection, target writes or installed UI.
