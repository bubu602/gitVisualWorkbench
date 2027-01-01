"""Bind the separate Windows alias matrix diagnostic; never a product gate."""
import contextlib
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import re
import subprocess
import sys
import threading
import time
import types

# Standard-library bootstrap only: local helper modules are loaded from
# immutable candidate blob bytes under their fixed names, never via sys.path.
def require(condition, message):
    if not condition:
        raise RuntimeError(message)


MAX_REPORT_BYTES = 65536  # Pre-import bound, must match verified module.
MODULES = ("probe_windows_private_vault", "probe_windows_runtime_file_lease",
           "probe_windows_runtime_alias_lease_matrix")
# Public diagnostic vocabulary, fixed locally. No exception text, native
# error, private path, source bytes, or candidate hash enters refusal logging.
BLOB_STAGES = ("blob_vault", "blob_lease", "blob_matrix")
PIN_STAGES = ("pin_vault", "pin_lease", "pin_matrix")
STAGES = frozenset(("event_identity", "fixed_sources", "runner_root", "checkout_head",
                    *BLOB_STAGES, "bootstrap_vault", *PIN_STAGES,
                    "load_lease", "load_matrix", "probe", "post_pin_recheck",
                    "report_schema", "context_binding", "publish"))
PIN_REASONS = frozenset(("source_size_mismatch", "source_bytes_mismatch",
                         "exact_crlf_checkout_mismatch"))


class PinRefusal(RuntimeError):
    def __init__(self, reason):
        # Accept only fixed vocabulary; never echo a caller-provided message.
        self.reason = reason if reason in PIN_REASONS else "unspecified"
        super().__init__("immutable source refusal")


def refusal_line(stage, error):
    code = stage if stage in STAGES else "unspecified"
    reason = error.reason if isinstance(error, PinRefusal) and error.reason in PIN_REASONS else "unspecified"
    return ("Windows alias matrix diagnostic binding refused; no artifact authorized. "
            f"stage={code}; reason={reason}.")
# Fixed isolated subprocess bootstrap. No external path is accepted by the
# measurement, and no local helper import or cached bytecode is consulted.
CHILD_BOOTSTRAP = """
import hashlib, pathlib, sys, types
names = ("probe_windows_private_vault", "probe_windows_runtime_file_lease",
         "probe_windows_runtime_alias_lease_matrix")
if len(sys.argv) != 5:
    raise RuntimeError("invalid fixed child bootstrap")
root = pathlib.Path(sys.argv[1])
bodies = []
for i, name in enumerate(names):
    source = root / (name + ".py")
    with source.open("rb") as f:
        body = f.read(65537)
    if not 0 < len(body) <= 65536 or hashlib.sha256(body).hexdigest() != sys.argv[i+2]:
        raise RuntimeError("immutable child module mismatch")
    bodies.append((source, body))
for i, (source, body) in enumerate(bodies):
    name = names[i]
    module = types.ModuleType(name if i < 2 else "__main__")
    module.__file__ = str(source)
    sys.modules[module.__name__] = module
    if i == 2:
        sys.argv = [str(source)]
    exec(compile(body, str(source), "exec"), module.__dict__)
"""

OUT_NAME = "gitdock-windows-runtime-alias-matrix-diagnostic"
REPORT_NAME = "runtime-alias-matrix.json"
CONTEXT_NAME = "context.json"
DERIVED = ("observation_complete", "primary_all_sharing_exclusions_verified",
           "held_matrix_all_sharing_exclusions_verified", "release_controls_accepted",
           "strict_exclusion_observation_passed")
CHECKS = ("identity_and_bytes_rechecked", "same_volume_rechecked",
          "namespace_rechecked", "independent_copy_single_link")
ROW_KEYS = {"open_accepted", "open_error", "close_ok", "close_error"}
TOPO_KEYS = {"requested", "accepted", "denial", "before_count", "after_count",
             "held_identity_rechecked", "all_known_names_read_back"}


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON key")
        result[key] = value
    return result


def valid_code_or_none(value, matrix):
    return value is None or matrix.valid_code(value)


def validate_partial_row(row, matrix):
    require(type(row) is dict and set(row) == ROW_KEYS
            and type(row["open_accepted"]) is bool
            and valid_code_or_none(row["open_error"], matrix)
            and valid_code_or_none(row["close_error"], matrix)
            and (row["close_ok"] is None or type(row["close_ok"]) is bool),
            "invalid partial observation row")
    if row["open_accepted"]:
        require(row["open_error"] is None and
                (row["close_ok"] is False or row["close_error"] is None),
                "invalid accepted partial observation")
    else:
        require(row["close_ok"] is None and row["close_error"] is None,
                "invalid denied partial observation")


def ordered_labels(late, matrix):
    def phase(name, roles):
        return [f"{name}_{role}_{op}" for role in roles for op, _ in matrix.OPERATIONS]
    roles = matrix.ROLE3 if late else matrix.ROLE2
    pre = ["preexisting_writer"] + phase("hold_original", matrix.ROLE2) + \
        phase("hold_alias", matrix.ROLE2) + phase("hold_both_before", matrix.ROLE2)
    post = phase("hold_both_after", roles)
    if late:
        post += phase("hold_three", matrix.ROLE3)
    post += phase("hold_copy", ("copy",)) + phase("released", roles + ("copy",))
    return pre, post


def validate_partial_topology(topo, matrix):
    require(type(topo) is dict, "invalid partial topology")
    if not topo:
        return False
    initial = {"requested", "accepted", "denial", "before_count"}
    stages = (initial, initial | {"after_count"},
              initial | {"after_count", "held_identity_rechecked"}, TOPO_KEYS)
    require(set(topo) in stages and topo["requested"] is True
            and type(topo["accepted"]) is bool
            and type(topo["before_count"]) is int and topo["before_count"] == 2
            and valid_code_or_none(topo["denial"], matrix)
            and (not topo["accepted"] or topo["denial"] is None),
            "invalid late-link initial prefix")
    if "after_count" in topo:
        require(type(topo["after_count"]) is int and
                topo["after_count"] == (3 if topo["accepted"] else 2),
                "late link/count disagreement")
    for key in ("held_identity_rechecked", "all_known_names_read_back"):
        if key in topo:
            require(topo[key] is True, "invalid late-link check progression")
    return topo["accepted"]


def validate_incomplete_progression(report, matrix):
    rows, topo = report["rows"], report["late_third_link"]
    require(type(rows) is dict, "invalid incomplete rows")
    late = validate_partial_topology(topo, matrix)
    pre, post = ordered_labels(late, matrix)
    order = pre + post
    require(set(rows) == set(order[:len(rows)]), "rows are not a measurement prefix")
    require(not report["independent_copy_single_link"] or report["filesystem"] == "NTFS",
            "copy proof precedes filesystem check")
    require(not (rows or topo) or report["independent_copy_single_link"],
            "measurement precedes verified independent copy")
    require(not topo or set(pre) <= set(rows), "late topology precedes held rows")
    require(len(rows) <= len(pre) or set(topo) == TOPO_KEYS,
            "post-topology rows precede identity/readback")
    final_keys = CHECKS[:3]
    final = [report[key] for key in final_keys]
    require(final in ([False, False, False], [True, False, False],
                      [True, True, False], [True, True, True]),
            "invalid final check progression")
    require(not any(final) or (len(rows) == len(order) and set(topo) == TOPO_KEYS),
            "final checks precede full inventory")
    for i, label in enumerate(order[:len(rows)]):
        row = rows[label]
        validate_partial_row(row, matrix)
        # OSError without a Win32 code may be recorded on a failed open
        # and execution may continue; it never counts as a strict denial.
        # An accepted but unfinished/failed close aborts before any later
        # observation, topology update or final check.
        if row["open_accepted"] and row["close_ok"] is not True:
            require(i == len(rows) - 1 and not any(final)
                    and not (topo and i < len(pre)), "rows after failed close")



def validate_report(raw, probe_exit, matrix):
    require(type(raw) is bytes and 0 < len(raw) <= matrix.MAX_REPORT_BYTES
            and raw.endswith(b"\n") and b"\0" not in raw
            and b"\r" not in raw and type(probe_exit) is int and probe_exit in (0, 1),
            "invalid diagnostic bytes or probe exit")
    report = json.loads(raw.decode("ascii", errors="strict"), object_pairs_hook=unique_object,
                        parse_constant=lambda _: (_ for _ in ()).throw(ValueError("invalid JSON constant")))
    require(type(report) is dict and matrix.encode_report(report) == raw,
            "diagnostic report is not one canonical JSON document")
    fields = set(matrix.new_report())
    require(set(report) in (fields, fields | {"failure"})
            and type(report["schema"]) is int and report["schema"] == 1
            and report["platform"] == "win32" and report["fixture_only"] is True
            and report["filesystem"] in (None, "NTFS")
            and report["accepted_access_used_for_mutation"] is False
            and all(report[key] is False for key in matrix.FORBIDDEN)
            and all(type(report[key]) is bool for key in DERIVED + CHECKS),
            "invalid diagnostic identity or authority flags")
    if report["observation_complete"]:
        require("failure" not in report, "completed report contains failure")
        actual = matrix.classify(report)
        require(all(report[key] is actual[key] for key in DERIVED),
                "reported classification differs from observations")
        require(probe_exit == (0 if actual["strict_exclusion_observation_passed"] else 1),
                "actual probe exit disagrees with strict evidence")
        return "strict_pass" if probe_exit == 0 else "complete_negative"
    require(probe_exit == 1 and all(report[key] is False for key in DERIVED)
            and "failure" in report, "incomplete diagnostic must remain red")
    failure = report["failure"]
    require(type(failure) is dict and set(failure) == {"type", "winerror"}
            and type(failure["type"]) is str
            and re.fullmatch(r"[A-Za-z][A-Za-z0-9_]{0,63}", failure["type"])
            and valid_code_or_none(failure["winerror"], matrix), "invalid failure envelope")
    validate_incomplete_progression(report, matrix)
    return "incomplete"


def runner_temp_path(raw):
    # Only the hosted runner's fixed local temp root is used. Reject aliases,
    # ADS, UNC/device paths and lexical traversal before native inspection.
    require(type(raw) is str and 0 < len(raw) <= 1024, "invalid runner temp root")
    p = PureWindowsPath(raw)
    require(p.is_absolute() and re.fullmatch(r"[A-Za-z]:", p.drive or "")
            and str(p) == raw and len(p.parts) > 1, "nonlocal runner temp root")
    require(all(0 < len(part) <= 255 and part.isascii() and part not in (".", "..")
                and not part.endswith((".", " "))
                and not re.search(r'[\x00-\x1f\x7f<>:"/\\|?*~]', part)
                and not re.fullmatch(r"(?i:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])",
                                     part.split(".")[0])
                for part in p.parts[1:]), "unsafe runner temp component")
    return p


def runner_owned_root(env, checkout):
    temp = runner_temp_path(env.get("RUNNER_TEMP"))
    workspace = runner_temp_path(env.get("GITHUB_WORKSPACE"))
    actual = runner_temp_path(checkout)
    # Hosted Windows Actions checkout convention: D:\\a\\repo\\repo and
    # D:\\a\\_temp. Refuse unexpected runner layout rather than let an
    # environment value choose an unrelated directory.
    require(workspace == actual and temp.name == "_temp"
            and temp.parent == workspace.parent.parent and len(workspace.parts) >= 4,
            "runner temp is not the fixed hosted checkout sibling")
    return temp


def validate_identity(identity):
    require(type(identity) is dict and set(identity) == {
        "candidate", "run_id", "run_attempt", "runner_os", "runner_arch"
    } and identity["runner_os"] == "Windows" and identity["runner_arch"] == "X64"
            and all(type(identity[key]) is str for key in ("candidate", "run_id", "run_attempt"))
            and re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", identity["candidate"])
            and re.fullmatch(r"[1-9][0-9]{0,19}", identity["run_id"])
            and re.fullmatch(r"[1-9][0-9]{0,5}", identity["run_attempt"]), "invalid event identity")
    return identity


def env_identity(env):
    require(env.get("GITHUB_ACTIONS") == "true"
            and env.get("RUNNER_OS") == "Windows" and env.get("RUNNER_ARCH") == "X64",
            "hosted Windows X64 runner required")
    candidate, run_id, attempt = (env.get(key, "") for key in
        ("VERIFIED_COMMIT", "GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT"))
    return validate_identity(dict(candidate=candidate, run_id=run_id, run_attempt=attempt,
                                  runner_os="Windows", runner_arch="X64"))


def encode_context(identity, raw, probe_exit, classification, probe_sha, matrix, pins):
    validate_identity(identity)
    require(re.fullmatch(r"[0-9a-f]{64}", probe_sha)
            and classification == validate_report(raw, probe_exit, matrix), "invalid report binding")
    require(type(pins) is dict and set(pins) == set(MODULES)
            and all(type(pin) is str and re.fullmatch(r"[0-9a-f]{64}", pin) for pin in pins.values())
            and pins[MODULES[2]] == probe_sha, "invalid immutable dependency binding")
    context = dict(schema="gitdock-windows-runtime-alias-matrix-diagnostic-v1",
                   **identity, report_sha256=hashlib.sha256(raw).hexdigest(),
                   report_size_bytes=len(raw), probe_sha256=probe_sha,
                   probe_exit_code=probe_exit, diagnostic_outcome=classification,
                   private_vault_sha256=pins[MODULES[0]], runtime_file_lease_sha256=pins[MODULES[1]],
                   fixture_only=True, source_only=True, release_eligible=False,
                   production_writes_authorized=False, ordinary_credit=False,
                   installed_acceptance=False)
    return (json.dumps(context, indent=2, sort_keys=True, ensure_ascii=True) + "\n").encode("ascii")


def publish(temp, raw, context, vault):
    """Write only two fixed, new diagnostic files below one new private root."""
    require(os.name == "nt" and sys.platform == "win32", "native Windows required")
    base = Path(str(runner_temp_path(str(temp))))
    n = vault.Native()
    require(n.k.GetDriveTypeW(base.anchor) == 3, "local fixed runner temp required")
    with contextlib.ExitStack() as stack:
        volume = None
        for piece in reversed((base, *base.parents)):
            h = stack.enter_context(n.open(piece, vault.READ_ATTR, vault.SHARE_READ | vault.SHARE_WRITE))
            verified = n.verify(h, True, volume, private=False)
            require(any(ch != "0" for ch in verified[1]), "invalid directory identity")
            volume = verified[0]
        fs, flags, component = C.create_unicode_buffer(64), W.DWORD(), W.DWORD()
        n.check(n.k.GetVolumeInformationByHandleW(h, None, 0, None,
                C.byref(component), C.byref(flags), fs, len(fs)))
        require(fs.value == "NTFS" and flags.value & 8, "runner temp NTFS required")
        out = base / OUT_NAME
        with n.security(True) as sd:
            n.check(n.k.CreateDirectoryW(str(out), C.byref(sd)))
        root = stack.enter_context(n.open(out, vault.GENERIC_READ | vault.READ_CONTROL, vault.SHARE_READ | vault.SHARE_WRITE))
        root_id = n.verify(root, True, volume)[:2]
        require(any(ch != "0" for ch in root_id[1]), "invalid report directory identity")
        for name, body in ((REPORT_NAME, raw), (CONTEXT_NAME, context)):
            file = out / name
            with n.create(file) as handle:
                n.write(handle, body)
                verified = n.verify(handle, False, volume)
                require(verified[2] == len(body), "short diagnostic file")
            n.readback(file, volume, verified, body)
        require(n.verify(root, True, volume)[:2] == root_id
                and set(os.listdir(out)) == {REPORT_NAME, CONTEXT_NAME},
                "diagnostic namespace changed")
    # Any parent/root close failure prevents the workflow's bound output.


def bounded_child(args, *, stdout_limit, timeout, cwd=None):
    """Own one exact child; reject overflow/stderr before binding partial bytes."""
    proc = subprocess.Popen(args, cwd=cwd, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=0)
    deadline = time.monotonic() + timeout
    failed = threading.Event()
    buffers = [bytearray(), bytearray()]
    finished = [threading.Event(), threading.Event()]

    def drain(stream, index, cap):
        try:
            while True:
                # At most cap+1 bytes per stream are ever retained/read.
                chunk = stream.read(min(4096, cap + 1 - len(buffers[index])))
                if not chunk:
                    break
                buffers[index].extend(chunk)
                if len(buffers[index]) > cap:
                    failed.set()
                    break
        except (OSError, ValueError):
            failed.set()
        finally:
            stream.close()
            finished[index].set()

    workers = [threading.Thread(target=drain, args=(proc.stdout, 0, stdout_limit), daemon=True),
               threading.Thread(target=drain, args=(proc.stderr, 1, 0), daemon=True)]
    try:
        for worker in workers:
            worker.start()
        while True:
            require(not failed.is_set(), "child stream exceeded budget or failed")
            if all(event.is_set() for event in finished) and proc.poll() is not None:
                require(not failed.is_set(), "child stream failed")
                return subprocess.CompletedProcess(args, proc.returncode,
                    stdout=bytes(buffers[0]), stderr=bytes(buffers[1]))
            require(time.monotonic() < deadline, "child output timed out")
            failed.wait(min(0.02, max(0, deadline - time.monotonic())))
    finally:
        # The pinned probe and git rev-parse have no child workers. A
        # malformed/over-budget stream cannot be returned even if exit=1.
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)
        for worker in workers:
            if worker.ident is not None:
                worker.join(timeout=1)


def held_bytes_equal(native, handle, expected):
    # Bound the allocation even for the refused CRLF observation below.
    require(0 < len(expected) <= 2 * MAX_REPORT_BYTES, "source comparison exceeds bound")
    buf, count = C.create_string_buffer(len(expected) + 1), W.DWORD()
    native.check(native.k.ReadFile(handle, buf, len(buf), C.byref(count), None))
    return count.value == len(expected) and buf.raw[:count.value] == expected


def read_source_bytes(native, handle, expected):
    # No diagnostic module import is permitted before its bytes are pinned.
    if not held_bytes_equal(native, handle, expected):
        raise PinRefusal("source_bytes_mismatch")


def refuse_size_mismatch(native, handle, expected, observed_size):
    # Only the already refused size mismatch is classified further. Require
    # a pure LF immutable blob and exactly equal CRLF bytes on this held
    # physical handle; a mere size coincidence is never classified as CRLF.
    # This function cannot return or normalize a successful pin.
    if (0 < len(expected) <= MAX_REPORT_BYTES and b"\r" not in expected and
            b"\n" in expected and observed_size == len(expected) + expected.count(b"\n")):
        converted = expected.replace(b"\n", b"\r\n")
        if held_bytes_equal(native, handle, converted):
            raise PinRefusal("exact_crlf_checkout_mismatch")
    raise PinRefusal("source_size_mismatch")


@contextlib.contextmanager
def verified_module(name, source, blob):
    # The caller binds name/path to the fixed candidate blob registry.
    require(name in MODULES and source.name == name + ".py",
            "unexpected verified module identity")
    module = types.ModuleType(name)
    module.__file__ = str(source)
    missing = object()
    previous = sys.modules.get(name, missing)
    sys.modules[name] = module
    try:
        exec(compile(blob, str(source), "exec"), module.__dict__)
        yield module
    finally:
        if previous is missing:
            sys.modules.pop(name, None)
        else:
            sys.modules[name] = previous


@contextlib.contextmanager
def pinned_source(source, expected, vault):
    """Hold the exact one-link, non-reparse source and its ancestor names."""
    require(os.name == "nt" and sys.platform == "win32", "native Windows required")
    n = vault.Native()
    require(n.k.GetDriveTypeW(source.anchor) == 3, "local source drive required")
    with contextlib.ExitStack() as stack:
        volume = None
        for directory in reversed(source.parents):
            h = stack.enter_context(n.open(directory, vault.READ_ATTR, vault.SHARE_READ | vault.SHARE_WRITE))
            verified = n.verify(h, True, volume, private=False)
            require(any(ch != "0" for ch in verified[1]), "invalid source ancestor identity")
            volume = verified[0]
        held = stack.enter_context(n.open(source, vault.GENERIC_READ, vault.SHARE_READ))
        initial = n.verify(held, False, volume, private=False)
        require(any(ch != "0" for ch in initial[1]), "source identity differs")
        if initial[2] != len(expected):
            refuse_size_mismatch(n, held, expected, initial[2])
        read_source_bytes(n, held, expected)
        yield hashlib.sha256(expected).hexdigest()
        require(n.verify(held, False, volume, private=False) == initial,
                "held source identity changed")
        # Independently reopen the same live name and compare against the
        # immutable blob again. No ACL assumption on a checkout source.
        with n.open(source, vault.GENERIC_READ, vault.SHARE_READ) as observed:
            require(n.verify(observed, False, volume, private=False) == initial,
                    "source name identity changed")
            read_source_bytes(n, observed, expected)


def main(argv=None):
    if argv is None:
        argv = sys.argv[1:]
    if argv:
        print("This hosted diagnostic binder accepts no arguments.", file=sys.stderr)
        return 2
    stage = "event_identity"
    try:
        identity = env_identity(os.environ)
        stage = "fixed_sources"
        root = Path(__file__).absolute().parent
        sources = {name: root / (name + ".py") for name in MODULES}
        require(all(path.is_file() and not path.is_symlink() for path in sources.values()),
                "fixed diagnostic source missing")
        stage = "runner_root"
        temp = runner_owned_root(os.environ, str(root.parent))
        stage = "checkout_head"
        head = bounded_child(["git", "--no-replace-objects", "rev-parse", "HEAD"],
                             cwd=root.parent, stdout_limit=128, timeout=15)
        require(head.returncode == 0 and not head.stderr and
                head.stdout.strip() == identity["candidate"].encode("ascii"), "checkout identity differs")
        blobs = {}
        for name, stage in zip(MODULES, BLOB_STAGES):
            blob = bounded_child(["git", "--no-replace-objects", "show",
                                  identity["candidate"] + ":tools/" + name + ".py"],
                                 cwd=root.parent, stdout_limit=MAX_REPORT_BYTES, timeout=15)
            require(blob.returncode == 0 and not blob.stderr and bool(blob.stdout),
                    "immutable module blob unavailable")
            blobs[name] = blob.stdout
        with contextlib.ExitStack() as stack:
            # Bootstrap native identity code only from immutable event bytes;
            # never import a mutable checkout helper before its authority.
            stage = "bootstrap_vault"
            vault = stack.enter_context(verified_module(MODULES[0], sources[MODULES[0]], blobs[MODULES[0]]))
            pins = {}
            with contextlib.ExitStack() as physical:
                for name, stage in zip(MODULES, PIN_STAGES):
                    pins[name] = physical.enter_context(pinned_source(sources[name], blobs[name], vault))
                stage = "load_lease"
                stack.enter_context(verified_module(MODULES[1], sources[MODULES[1]], blobs[MODULES[1]]))
                stage = "load_matrix"
                matrix = stack.enter_context(verified_module(MODULES[2], sources[MODULES[2]], blobs[MODULES[2]]))
                require(matrix.MAX_REPORT_BYTES == MAX_REPORT_BYTES, "verified report bound differs")
                stage = "probe"
                result = bounded_child([sys.executable, "-I", "-B", "-c", CHILD_BOOTSTRAP,
                                        str(root), *(pins[name] for name in MODULES)],
                                       stdout_limit=MAX_REPORT_BYTES, timeout=90)
                require(result.stderr == b"", "unexpected diagnostic stderr")
                stage = "post_pin_recheck"
            # All three physical source handles and names reverified/closed.
            stage = "report_schema"
            classification = validate_report(result.stdout, result.returncode, matrix)
            stage = "context_binding"
            context = encode_context(identity, result.stdout, result.returncode, classification,
                                     pins[MODULES[2]], matrix, pins)
            stage = "publish"
            publish(temp, result.stdout, context, vault)
        print(f"Windows alias matrix diagnostic outcome: {classification}; actual probe exit={result.returncode}; no production authority.")
        return result.returncode
    except (RuntimeError, OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError) as error:
        # Do not emit raw exceptions, paths, native stderr or unbound output.
        print(refusal_line(stage, error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
