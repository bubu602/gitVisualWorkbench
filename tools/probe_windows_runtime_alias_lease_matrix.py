"""Independent inert NTFS link-name sharing observation; never authorizes writes.

No installed executable or repository path is accepted. Every file and link
is created below one newly allocated protected local temporary directory.
Only handle open/close is attempted after creation; accepted access is never
used to modify bytes, rename, delete, or unlink. The previous diagnostic and
its strict original five sharing-denial criterion are unchanged.
"""
import contextlib
import ctypes as C
from ctypes import wintypes as W
import json
import os
from pathlib import Path
import secrets
import sys
import tempfile

from probe_windows_private_vault import (
    Native, READ_ATTR, READ_CONTROL, GENERIC_READ, GENERIC_WRITE, DELETE,
    SHARE_READ, SHARE_WRITE, SHARE_DELETE, require,
)
from probe_windows_runtime_file_lease import identity, read

SHARE_ALL = SHARE_READ | SHARE_WRITE | SHARE_DELETE
LEASE_ACCESS = GENERIC_READ | READ_CONTROL
ROLE2 = ("original", "alias")
ROLE3 = ROLE2 + ("late",)
OPERATIONS = (("write", GENERIC_WRITE), ("delete", DELETE))
FORBIDDEN = ("production_writes_authorized", "installed_package_verified",
             "all_installed_links_frozen", "installed_one_link_topology_verified",
             "loader_containment_verified", "dependency_trust_closure_verified",
             "namespace_crash_durability_verified")
MAX_REPORT_BYTES = 65536
PRIMARY = {"preexisting_writer"} | {f"hold_original_{r}_{op}"
    for r in ROLE2 for op, _ in OPERATIONS}


def winerror(exc):
    code = getattr(exc, "winerror", None)
    return code if type(code) is int and 0 < code <= 0xffffffff else None


def observe_access(rows, label, open_context):
    """Record open and close independently; accepted handle is never used."""
    require(label not in rows, "duplicate observation label")
    row = dict(open_accepted=False, open_error=None,
               close_ok=None, close_error=None)
    rows[label] = row
    try:
        context = open_context()
        context.__enter__()
    except OSError as exc:
        row["open_error"] = winerror(exc)
        return
    row["open_accepted"] = True
    try:
        context.__exit__(None, None, None)
    except OSError as exc:
        row["close_ok"] = False
        row["close_error"] = winerror(exc)
        raise
    row["close_ok"] = True


def is_denial32(row):
    return row["open_accepted"] is False and row["open_error"] == 32


def is_accepted(row):
    return row["open_accepted"] is True and row["close_ok"] is True


def valid_code(value):
    return type(value) is int and 0 < value <= 0xffffffff


def validate_row(row):
    require(type(row) is dict and set(row) == {
        "open_accepted", "open_error", "close_ok", "close_error"
    } and type(row["open_accepted"]) is bool, "malformed open observation")
    if row["open_accepted"]:
        require(row["open_error"] is None and row["close_ok"] is True
                and row["close_error"] is None, "accepted open/close incomplete")
    else:
        require(valid_code(row["open_error"]) and row["close_ok"] is None
                and row["close_error"] is None, "denied open observation incomplete")


def matrix_labels(late_accepted):
    roles = ROLE3 if late_accepted else ROLE2
    held = {f"{phase}_{role}_{op}" for phase, phase_roles in (
        ("hold_original", ROLE2), ("hold_alias", ROLE2),
        ("hold_both_before", ROLE2), ("hold_both_after", roles),
        ("hold_copy", ("copy",)),
    ) for role in phase_roles for op, _ in OPERATIONS}
    if late_accepted:
        held |= {f"hold_three_{role}_{op}" for role in ROLE3 for op, _ in OPERATIONS}
    release = {f"released_{role}_{op}" for role in roles + ("copy",)
               for op, _ in OPERATIONS}
    return held | {"preexisting_writer"}, release


def classify(report):
    """Validate only a complete fixture measurement; no production authority."""
    require(type(report) is dict and set(report) == set(new_report())
            and type(report["schema"]) is int and report["schema"] == 1 and report["platform"] == "win32"
            and report["fixture_only"] is True and report["filesystem"] == "NTFS"
            and report["accepted_access_used_for_mutation"] is False
            and all(report[key] is False for key in FORBIDDEN),
            "non-synthetic or unsafe report")
    require(report["identity_and_bytes_rechecked"] is True
            and report["same_volume_rechecked"] is True
            and report["namespace_rechecked"] is True
            and report["independent_copy_single_link"] is True,
            "identity or namespace proof incomplete")
    topo = report["late_third_link"]
    require(type(topo) is dict and set(topo) == {
        "requested", "accepted", "denial", "before_count", "after_count",
        "held_identity_rechecked", "all_known_names_read_back",
    } and topo["requested"] is True and type(topo["accepted"]) is bool
            and type(topo["before_count"]) is int and topo["before_count"] == 2
            and type(topo["after_count"]) is int
            and topo["after_count"] == (3 if topo["accepted"] else 2)
            and topo["held_identity_rechecked"] is True
            and topo["all_known_names_read_back"] is True
            and ((topo["accepted"] and topo["denial"] is None)
                 or (not topo["accepted"] and valid_code(topo["denial"]))),
            "late-link observation incomplete")
    held, release = matrix_labels(topo["accepted"])
    rows = report["rows"]
    require(type(rows) is dict and set(rows) == held | release,
            "observation matrix has missing or foreign labels")
    for row in rows.values():
        validate_row(row)
    primary = all(is_denial32(rows[label]) for label in PRIMARY)
    held_denied = all(is_denial32(rows[label]) for label in held)
    released_accepted = all(is_accepted(rows[label]) for label in release)
    # A denied late link under this exact profile is not an installed
    # namespace freeze. Only exact sharing-violation 32 counts for this
    # stricter supplemental diagnostic; no alternative denial is a pass.
    strict = (primary and held_denied and released_accepted
              and not topo["accepted"] and topo["denial"] == 32)
    return dict(observation_complete=True,
                primary_all_sharing_exclusions_verified=primary,
                held_matrix_all_sharing_exclusions_verified=held_denied,
                release_controls_accepted=released_accepted,
                strict_exclusion_observation_passed=strict)


def new_report():
    return dict(schema=1, platform=sys.platform, fixture_only=True,
                filesystem=None, accepted_access_used_for_mutation=False,
                **{key: False for key in FORBIDDEN},
                identity_and_bytes_rechecked=False, same_volume_rechecked=False,
                namespace_rechecked=False, independent_copy_single_link=False,
                late_third_link={}, rows={}, observation_complete=False,
                primary_all_sharing_exclusions_verified=False,
                held_matrix_all_sharing_exclusions_verified=False,
                release_controls_accepted=False,
                strict_exclusion_observation_passed=False)


def run(report):
    require(os.name == "nt" and sys.platform == "win32", "native Windows required")
    n = Native()
    base = Path(tempfile.gettempdir()).absolute()
    require(base.drive and len(base.drive) == 2 and base.drive[1] == ":"
            and n.k.GetDriveTypeW(base.anchor) == 3, "local fixed drive required")
    with contextlib.ExitStack() as stack:
        volume = None
        for part in reversed((base, *base.parents)):
            parent = stack.enter_context(n.open(part, READ_ATTR, SHARE_READ | SHARE_WRITE))
            volume = n.verify(parent, True, volume, private=False)[0]
        fs, flags, component = C.create_unicode_buffer(64), W.DWORD(), W.DWORD()
        n.check(n.k.GetVolumeInformationByHandleW(parent, None, 0, None,
                C.byref(component), C.byref(flags), fs, len(fs)))
        require(fs.value == "NTFS" and flags.value & 8, "local ACL-capable NTFS required")
        report["filesystem"] = fs.value
        root = base / ("gitdock-runtime-alias-matrix-" + secrets.token_hex(16))
        with n.security(True) as sd:
            n.check(n.k.CreateDirectoryW(str(root), C.byref(sd)))
        rh = stack.enter_context(n.open(root, LEASE_ACCESS, SHARE_READ | SHARE_WRITE))
        root_id = n.verify(rh, True, volume)[:2]
        paths = {role: root / name for role, name in (
            ("original", "original.dat"), ("alias", "alias.dat"),
            ("late", "late-third.dat"), ("copy", "independent.dat"),
        )}
        payload = b"GitDock disposable inert alias matrix, never loaded or executed\n"
        for role in ("original", "copy"):
            with n.create(paths[role]) as file:
                n.write(file, payload)
        n.check(n.k.CreateHardLinkW(str(paths["alias"]), str(paths["original"]), None))
        rows = report["rows"]
        def lease(role):
            return n.open(paths[role], LEASE_ACCESS, SHARE_READ)
        def checked(role, expected=None):
            with lease(role) as h:
                observed = identity(n, h, volume)
                if expected is not None:
                    require(observed == expected, "fixture identity/count changed")
                read(n, h, payload)
                return observed
        first = checked("original")
        require(first[3] == 2 and checked("alias") == first, "two-link fixture differs")
        copy_id = checked("copy")
        require(copy_id[3] == 1 and copy_id[1] != first[1], "independent copy differs")
        report["independent_copy_single_link"] = True
        def measure(phase, roles):
            for role in roles:
                for operation, access in OPERATIONS:
                    observe_access(rows, f"{phase}_{role}_{operation}",
                        lambda role=role, access=access: n.open(paths[role], access, SHARE_ALL))
        with n.open(paths["alias"], GENERIC_WRITE, SHARE_ALL):
            observe_access(rows, "preexisting_writer", lambda: lease("original"))
        for holder in ROLE2:
            with lease(holder) as h:
                require(identity(n, h, volume) == first, "held identity changed")
                read(n, h, payload)
                measure("hold_" + holder, ROLE2)
                require(identity(n, h, volume) == first, "held identity changed")
                for role in ROLE2:
                    checked(role, first)
        with lease("original") as original, lease("alias") as alias:
            require(identity(n, original, volume) == first
                    and identity(n, alias, volume) == first, "dual held identity differs")
            read(n, original, payload); read(n, alias, payload)
            measure("hold_both_before", ROLE2)
            require(identity(n, original, volume) == first and identity(n, alias, volume) == first,
                    "dual held identity changed before late-link attempt")
            topo = report["late_third_link"]
            topo.update(requested=True, accepted=False, denial=None, before_count=2)
            try:
                n.check(n.k.CreateHardLinkW(str(paths["late"]), str(paths["original"]), None))
            except OSError as exc:
                topo["denial"] = winerror(exc)
            else:
                topo["accepted"] = True
            after = identity(n, original, volume)
            require(after[:3] == first[:3] and after[3] == (3 if topo["accepted"] else 2)
                    and identity(n, alias, volume) == after, "late-link held identity/count differs")
            topo["after_count"] = after[3]
            topo["held_identity_rechecked"] = True
            roles = ROLE3 if topo["accepted"] else ROLE2
            for role in roles:
                checked(role, after)
            topo["all_known_names_read_back"] = True
            measure("hold_both_after", roles)
            if topo["accepted"]:
                with lease("late") as late:
                    require(identity(n, late, volume) == after, "third lease identity differs")
                    read(n, late, payload)
                    measure("hold_three", ROLE3)
                    require(identity(n, late, volume) == after, "third held identity changed")
            require(identity(n, original, volume) == after
                    and identity(n, alias, volume) == after, "dual held identity changed")
            for role in roles:
                checked(role, after)
        with lease("copy") as copied:
            require(identity(n, copied, volume) == copy_id, "copy lease identity differs")
            read(n, copied, payload)
            measure("hold_copy", ("copy",))
            require(identity(n, copied, volume) == copy_id, "copy held identity changed")
        measure("released", roles + ("copy",))
        for role in roles:
            checked(role, after)
        checked("copy", copy_id)
        require(n.verify(rh, True, volume)[:2] == root_id
                and set(os.listdir(root)) == {paths[r].name for r in roles + ("copy",)},
                "fixture namespace changed")
        report["identity_and_bytes_rechecked"] = True
        report["same_volume_rechecked"] = True
        report["namespace_rechecked"] = True
        # Leave tiny inert generated fixture for independent runner cleanup.
        # Never remove a name when identity or namespace is uncertain.
    # Classify only after every retained parent/root handle has closed.
    report.update(classify(report))


def encode_report(report):
    body = (json.dumps(report, indent=2, sort_keys=True, ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")
    require(0 < len(body) <= MAX_REPORT_BYTES, "report byte budget exceeded")
    return body


def main(argv=None):
    # No arbitrary output destination, even a new pathname, is accepted.
    # CI may capture this one bounded JSON document into its own artifact
    # location. No user pathname, ADS, UNC, device or reparse path is opened.
    if argv is None:
        argv = sys.argv[1:]
    if argv:
        print("This diagnostic accepts no arguments; report is written to stdout.", file=sys.stderr)
        return 2
    report = new_report()
    try:
        run(report)
    except Exception as exc:
        # No path, raw file ID, command line or exception text in output.
        report.update(observation_complete=False,
                      primary_all_sharing_exclusions_verified=False,
                      held_matrix_all_sharing_exclusions_verified=False,
                      release_controls_accepted=False,
                      strict_exclusion_observation_passed=False)
        report["failure"] = {"type": type(exc).__name__, "winerror": winerror(exc)}
    try:
        body = encode_report(report)
    except (RuntimeError, TypeError, ValueError):
        report = new_report()
        report["failure"] = {"type": "ReportEncodingFailed", "winerror": None}
        body = encode_report(report)
    # Binary stdout avoids Windows text-mode newline conversion.
    sys.stdout.buffer.write(body)
    sys.stdout.buffer.flush()
    return 0 if report["strict_exclusion_observation_passed"] else 1

if __name__ == "__main__":
    sys.exit(main())
