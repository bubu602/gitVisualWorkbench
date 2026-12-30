# GD225 — Selected direct remote, private one-shot authentication observation

The ordinary repository's GD225 navigation now selects an actual direct
remote configuration record. From remote configuration or the existing remote
review the user explicitly selects the fetch/push direction. The preview
displays only the safe remote name, local opened commit, direct address
counts/transport type, push fallback record classification and coarse
include/rewrite/credential-related flags. No address, host, path, token,
helper value or effective remote identity is exposed.

Only one well-shaped direct HTTP(S) record without include/rewrite ambiguity
can receive an opt-in local-only diagnostic receipt on Linux. The opaque
one-use receipt is kept in memory, binding the current ordinary metadata
identity, actual fixed HEAD / loose branch ref observation, exact direct
config observation, selected name and direction. A changed HEAD/config,
changed selection, different query, decline, cancellation or completed
attempt retires it. Unsupported or ambiguous selections remain unknown and
have no diagnostic challenge. No credentials or receipt data are persisted.

The existing real loopback HTTP 401 diagnostic is reused and hardened, not
repeated as a second mock. It starts one temporary 127.0.0.1 server with a
random private path. Only the selected trusted native ELF Git and the exact
native HTTP helper are copied to the private lookup directory, checked by
bounded pre/post digest and file identity; the original and copies are
reattested. The child inherits no environment, user configuration, proxy,
credential helper, account or credential inputs. The only URL constructed
by the operation is its ephemeral loopback URL. The server accepts exactly
one Git upload-pack discovery GET and returns actual HTTP 401, refusing any
authorization, proxy-authorization or cookie header. Raw stderr is not
returned. The source metadata/HEAD/config are reread after the attempt.

The result repeats the selected context and actual 401/nonzero native Git
exit with exactly one request, receipt consumed, no automatic retry, no
credential transmission or remote/source write. It explicitly says this is
not the selected external server's response; production authentication,
authorization and write permission remain unknown. The user may return to
the selected remote review or inspect local credential settings read-only.
No real reauthentication, external connection, publish or replay occurs.
