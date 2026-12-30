# GD048 / GD051 — Restricted, actual live ref read
The ordinary remote review can now open **实时读取资格复核** for the selected
direct remote. The core checks the exact direct configuration (no includes),
requires one literal URL, refuses duplicates/alternate destinations/rewrites/
credential configuration/helpers/proxies/unknown selected remote keys, and
requires installation-pinned Git. An opaque random one-shot plan is bound to
the exact observed source config, repository identity and durable target
enrollment. The dialog separately displays the generated target ID and asks
for explicit consent; navigation, a failed read or any read request retires it.

Only the exact local URL profile
`file:///tmp/gitdock-owned-remote-<16 alphanumeric ID>/receiver.git`
can be admitted. The target is the product's previously generated, enrolled
bare receiver, not any arbitrary local path. Remote URL values are never
returned. The enrolled native companion is separately attested; no transport
helpers, DNS, network, TLS weakening, prompt, credentials, or external Git
path execution are used. The generic HTTPS path remains explicitly unsupported
until trusted native HTTPS companion/redirect/TLS policy can be attested.

On confirmation the core reads the actual native upload-pack advertisement
for HEAD/main twice, verifies exact bounded receiver layout, enrollment receipt,
loose main and object integrity, then rechecks the source config observation and
repository identity. Empty real receiver, nonempty tip, and a changed observed
tip are distinguished. Source config/ref/index and receiver ref/object data
remain unchanged. No pack download, fetch, push, prune, ref update, remote
configuration change, or receipt/task publication is performed; the existing
receiver store is opened only for coordination and receipt verification.

This closes the local controlled profile live observation path, **not** general
HTTPS remote discovery/authentication or a production fetch operation.
