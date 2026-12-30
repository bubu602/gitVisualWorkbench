# GD-142–150: local component diagnostics and private static metadata

Reviewed the supplied V3 physical pages 183–191. The storage sidebar has
an actual static metadata simulation route plus an eight-component
selector. These are private simulation and local capability observations,
not connected remote process records or service-management controls.

## GD147 static metadata simulation

Capture bounded direct object bytes and validated effective ref mappings,
reject unsupported/active source layouts, verify every captured pack pair
(up to eight). Copy into independent bare storage. Map effective direct
refs to safe synthetic names; never copy source name as write path.
Run actual Git update-server-info only in the independent copy, then read
back info/refs and objects/info/packs. Validate complete synthetic ref
mapping and exact pack list, number and SHA-256 for both files. Reject
missing/incomplete output and changed source observations. No source
metadata, refs, service setup or network is modified. Actual configured
static service repository deployment and source write permissions/backup
coordination are not implied by this simulation.

A/C dual-format fixtures produce actual static files in private copy,
verify mappings/pack list and unchanged full source snapshots; actual Qt
shows both readback digests and original source metadata bytes retained.
Unsupported/malformed source and failed private readback are refused;
full source-directory write-permission scenario is outside this simulation.

## GD142–146 / GD148–150 component observations

Distinct selectable screens:
- GD142 fetch-pack (receive remote objects)
- GD143 send-pack (send object packs)
- GD144 upload-pack (fetch service component)
- GD145 receive-pack (push receiver)
- GD146 upload-archive (remote archive service)
- GD148 daemon (Git service status)
- GD149 http-backend (HTTP service adapter)
- GD150 shell (restricted Git login)

Actual observed source is the local trusted Git executable's
`--list-cmds=builtins,main` command list, queried in a private location.
The backend uses a closed typed enum, not arbitrary command strings.
It never invokes the listed helper, opens a network connection, starts
a service, authenticates, queries a port or changes configuration.
Presence reports capability only, not remote availability/deployment.
Source session/transport/server/task history is explicitly uncollected:
we never invent request stages, origins, identity, server rejection,
listening status, archive content or login history.

Each actual diagnostic shows a named component, observed local capability
and Git version, explicit unknown history/state, component relationship
as explanation, a real local remote-config read-only fallback route and
a disabled operation-log action labelled uncollected. Closing the view
does not create a business task or remote operation.
Dual-format tests compare all eight actual capability observations with
the executable's real command list and full unchanged source snapshots.
Actual Qt exercises the daemon selector and unknown-history state.
Other component screen stage histories, remote logs, service connection
and permission-role records, and GD231 task cross-navigation are not
implemented/accepted by a local capability observation.
