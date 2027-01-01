"""Synthetic evidence-binding tests, not actual Windows execution."""
import builtins
import copy
import contextlib
import io
import inspect
import hashlib
import json
from pathlib import Path
import sys
import subprocess
import types
import unittest
from unittest import mock

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
import probe_windows_runtime_alias_lease_matrix as matrix
import run_windows_runtime_alias_matrix_diagnostic as gate

ENV = dict(GITHUB_ACTIONS="true", RUNNER_OS="Windows", RUNNER_ARCH="X64",
           VERIFIED_COMMIT="a" * 64, GITHUB_RUN_ID="123", GITHUB_RUN_ATTEMPT="2")


def validate_report(raw, code):
    return gate.validate_report(raw, code, matrix)


def ordered_labels(late):
    return gate.ordered_labels(late, matrix)


def encode_context(identity, raw, code, classification, pin):
    return gate.encode_context(identity, raw, code, classification, pin, matrix,
                               {name: pin for name in gate.MODULES})


def accepted():
    return dict(open_accepted=True, open_error=None, close_ok=True, close_error=None)


def denied(code=32):
    return dict(open_accepted=False, open_error=code, close_ok=None, close_error=None)


def complete(late=False, negative=False):
    report = matrix.new_report()
    report.update(platform="win32", filesystem="NTFS", identity_and_bytes_rechecked=True,
                  same_volume_rechecked=True, namespace_rechecked=True,
                  independent_copy_single_link=True)
    report["late_third_link"] = dict(requested=True, accepted=late, denial=None if late else 32,
        before_count=2, after_count=3 if late else 2,
        held_identity_rechecked=True, all_known_names_read_back=True)
    held, release = matrix.matrix_labels(late)
    report["rows"] = {label: denied() for label in held}
    report["rows"].update({label: accepted() for label in release})
    if negative:
        report["rows"]["hold_original_alias_delete"] = accepted()
    report.update(matrix.classify(report))
    return report


def incomplete():
    report = matrix.new_report()
    report.update(platform="win32", filesystem="NTFS", independent_copy_single_link=True)
    report["failure"] = {"type": "RuntimeError", "winerror": None}
    pre, _ = ordered_labels(False)
    end = pre.index("hold_original_alias_delete")
    report["rows"] = {label: denied() for label in pre[:end]}
    report["rows"][pre[end]] = dict(open_accepted=True, open_error=None,
                                   close_ok=False, close_error=32)
    return report


def raw(report):
    return matrix.encode_report(report)


class MatrixArtifactGate(unittest.TestCase):
    def test_exact_positive_and_negative_exit_correlation(self):
        p = complete()
        self.assertEqual(validate_report(raw(p), 0), "strict_pass")
        n = complete(late=True, negative=True)
        self.assertEqual(validate_report(raw(n), 1), "complete_negative")
        self.assertEqual(validate_report(raw(incomplete()), 1), "incomplete")
        for report, exit_code in ((p, 1), (n, 0), (incomplete(), 0), (n, 2), (p, True)):
            with self.assertRaises(RuntimeError):
                validate_report(raw(report), exit_code)

    def test_canonical_bounded_ascii_one_document_required(self):
        good = raw(complete())
        cases = (good[:-1], good + b"\n", good + b"{}", b"\x00" + good,
                 good.replace(b"\n", b"\r\n"), good + b"\xff",
                 b" " * matrix.MAX_REPORT_BYTES + good,
                 good.replace(b'"schema": 1,', b'"schema": 1, "schema": 1,'),
                 good.replace(b'"schema": 1,', b'"schema": NaN,'),
                 b"[]\n")
        for bad in cases:
            with self.assertRaises((RuntimeError, ValueError, UnicodeError)):
                validate_report(bad, 0)

    def test_authority_or_false_classification_refused(self):
        for mutate in (
            lambda r: r.update(production_writes_authorized=True),
            lambda r: r.update(installed_package_verified=True),
            lambda r: r.update(all_installed_links_frozen=True),
            lambda r: r.update(accepted_access_used_for_mutation=True),
            lambda r: r.update(primary_all_sharing_exclusions_verified=True),
            lambda r: r.update(strict_exclusion_observation_passed=True),
            lambda r: r.update(ordinary_credit=True),
            lambda r: r.update(platform="linux"),
            lambda r: r["rows"].update({"foreign-name": denied()}),
        ):
            report = complete(late=True, negative=True); mutate(report)
            with self.assertRaises(RuntimeError):
                validate_report(raw(report), 1)

    def test_incomplete_report_does_not_loosen_or_leak(self):
        for mutate in (
            lambda r: r.pop("failure"),
            lambda r: r.update(observation_complete=True),
            lambda r: r.update(release_controls_accepted=True),
            lambda r: r["failure"].update(type="C:\\secret"),
            lambda r: r["failure"].update(message="private path"),
            lambda r: r["failure"].update(winerror=True),
            lambda r: r["rows"].update({"C:\\private": denied()}),
            lambda r: r["rows"]["hold_original_alias_delete"].update(open_error="foreign"),
            lambda r: r["late_third_link"].update(path="private"),
            lambda r: r["late_third_link"].update(after_count=3),
        ):
            report = incomplete(); mutate(report)
            with self.assertRaises(RuntimeError):
                validate_report(raw(report), 1)

    def test_incomplete_prefix_exhaustive_and_impossible_states(self):
        for late in (False, True):
            full = complete(late)
            pre, post = ordered_labels(late)
            order = pre + post
            for count in range(len(order) + 1):
                r = copy.deepcopy(full)
                r.update({key: False for key in gate.DERIVED + gate.CHECKS[:3]})
                r["failure"] = {"type": "RuntimeError", "winerror": None}
                r["rows"] = {label: full["rows"][label] for label in order[:count]}
                if count < len(pre):
                    r["late_third_link"] = {}
                self.assertEqual(validate_report(raw(r), 1), "incomplete")
            r["identity_and_bytes_rechecked"] = True
            self.assertEqual(validate_report(raw(r), 1), "incomplete")
            r.update(same_volume_rechecked=True, namespace_rechecked=True)
            self.assertEqual(validate_report(raw(r), 1), "incomplete")
            r.update({key: False for key in gate.CHECKS[:3]})
            r["rows"] = {label: full["rows"][label] for label in pre}
            for keys in ((), ("requested", "accepted", "denial", "before_count"),
                         ("requested", "accepted", "denial", "before_count", "after_count"),
                         ("requested", "accepted", "denial", "before_count", "after_count",
                          "held_identity_rechecked"), tuple(gate.TOPO_KEYS)):
                r["late_third_link"] = {key: full["late_third_link"][key] for key in keys}
                self.assertEqual(validate_report(raw(r), 1), "incomplete")
            for mutate in (
                lambda x: x["late_third_link"].pop("before_count"),
                lambda x: x["late_third_link"].pop("requested"),
                lambda x: x["late_third_link"].update(requested=False),
                lambda x: x["late_third_link"].update(held_identity_rechecked=False),
                lambda x: x["late_third_link"].update(all_known_names_read_back=False),
                lambda x: x["rows"].pop("preexisting_writer"),
                lambda x: x.update(filesystem=None),
                lambda x: x.update(independent_copy_single_link=False),
                lambda x: x.update(namespace_rechecked=True),
                lambda x: x.update(identity_and_bytes_rechecked=True),
                lambda x: x["rows"].update(hold_three_late_delete=denied()),
                lambda x: x["rows"].update(preexisting_writer=dict(
                    open_accepted=True, open_error=None, close_ok=False, close_error=32)),
            ):
                malformed = copy.deepcopy(r); mutate(malformed)
                with self.assertRaises(RuntimeError):
                    validate_report(raw(malformed), 1)
        # Late rows impossible without successful, fully read-back topology.
        r = complete(True)
        r.update({key: False for key in gate.DERIVED + gate.CHECKS[:3]})
        r["failure"] = {"type": "RuntimeError", "winerror": None}
        r["late_third_link"]["accepted"] = False
        r["late_third_link"]["after_count"] = 2
        with self.assertRaises(RuntimeError):
            validate_report(raw(r), 1)
        empty = matrix.new_report()
        empty.update(platform="win32", failure={"type": "RuntimeError", "winerror": None})
        self.assertEqual(validate_report(raw(empty), 1), "incomplete")

    def test_actual_child_bounded_streams_and_timeout(self):
        # Real disposable Python children, no Windows fixture or native claims.
        def child(code, cap=8, seconds=2):
            return gate.bounded_child([sys.executable, "-B", "-c", code],
                                      stdout_limit=cap, timeout=seconds)
        good = child("import sys; sys.stdout.buffer.write(b'12345678'); sys.exit(1)")
        self.assertEqual((good.returncode, good.stdout, good.stderr), (1, b"12345678", b""))
        for code in (
            "import sys; sys.stdout.buffer.write(b'x'*9)",
            "import sys; sys.stdout.buffer.write(b'x'*1000000)",
            "import sys; sys.stderr.buffer.write(b'x')",
            "import sys; sys.stderr.buffer.write(b'x'*1000000)",
            "import sys; sys.stdout.buffer.write(b'partial'); sys.stdout.buffer.flush(); "
            "import time; time.sleep(30)",
        ):
            with self.assertRaises(RuntimeError):
                child(code, seconds=0.5)

    def test_exact_context_binding_preserves_nonacceptance(self):
        identity = gate.env_identity(ENV)
        report = raw(complete(late=True, negative=True))
        bound = json.loads(encode_context(identity, report, 1, "complete_negative", "b"*64))
        self.assertEqual(bound["candidate"], "a"*64)
        self.assertEqual(bound["run_id"], "123")
        self.assertEqual(bound["run_attempt"], "2")
        self.assertEqual(bound["probe_exit_code"], 1)
        self.assertEqual(bound["diagnostic_outcome"], "complete_negative")
        self.assertEqual(bound["report_size_bytes"], len(report))
        self.assertFalse(bound["production_writes_authorized"] or bound["release_eligible"]
                         or bound["ordinary_credit"] or bound["installed_acceptance"])
        with self.assertRaises(RuntimeError):
            encode_context(identity, report, 1, "strict_pass", "b"*64)
        with self.assertRaises(RuntimeError):
            encode_context(dict(identity, path="foreign"), report, 1, "complete_negative", "b"*64)
        for key, bad in (("GITHUB_ACTIONS", "false"), ("RUNNER_OS", "Linux"),
                         ("RUNNER_ARCH", "ARM64"), ("VERIFIED_COMMIT", "bad"),
                         ("GITHUB_RUN_ID", "0"), ("GITHUB_RUN_ATTEMPT", "0")):
            with self.assertRaises(RuntimeError):
                gate.env_identity(dict(ENV, **{key: bad}))

    def test_binder_returns_real_exit_and_only_publishes_bound_report(self):
        body = raw(complete(late=True, negative=True))
        env = dict(ENV, RUNNER_TEMP=r"D:\a\_temp", GITHUB_WORKSPACE=r"D:\a\repo\repo")
        head = subprocess.CompletedProcess([], 0, stdout=b"a"*64+b"\n", stderr=b"")
        root = Path(matrix.__file__).parent
        blobs = [subprocess.CompletedProcess([], 0, stdout=(root/(name+".py")).read_bytes(), stderr=b"")
                 for name in gate.MODULES]
        def pin(source, expected, vault):
            return contextlib.nullcontext(hashlib.sha256(expected).hexdigest())
        for exit_code, child_stderr, expected in ((1, b"", 1), (0, b"", 2), (1, b"foreign", 2)):
            child = subprocess.CompletedProcess([], exit_code, stdout=body, stderr=child_stderr)
            out, err = io.StringIO(), io.StringIO()
            with mock.patch.dict(gate.os.environ, env, clear=True), \
                 mock.patch.object(gate, "runner_owned_root", return_value=gate.runner_temp_path(env["RUNNER_TEMP"])), \
                 mock.patch.object(gate, "bounded_child", side_effect=(head, *blobs, child)) as run, \
                 mock.patch.object(gate, "pinned_source", side_effect=pin) as held, \
                 mock.patch.object(gate, "publish") as publish, \
                 contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                self.assertEqual(gate.main([]), expected)
            self.assertEqual(run.call_args_list[0].args[0], ["git", "--no-replace-objects", "rev-parse", "HEAD"])
            for i, name in enumerate(gate.MODULES):
                self.assertEqual(run.call_args_list[i+1].args[0], ["git", "--no-replace-objects",
                     "show", "a"*64 + ":tools/" + name + ".py"])
                self.assertEqual(held.call_args_list[i].args[1], blobs[i].stdout)
            self.assertEqual(run.call_args.args[0][1:5], ["-I", "-B", "-c", gate.CHILD_BOOTSTRAP])
            if expected == 1:
                publish.assert_called_once()
                written_temp, written_report, context, vault = publish.call_args.args
                self.assertEqual(str(written_temp), env["RUNNER_TEMP"])
                self.assertEqual(written_report, body)
                bound = json.loads(context)
                self.assertEqual(bound["probe_exit_code"], 1)
                self.assertEqual(bound["private_vault_sha256"], hashlib.sha256(blobs[0].stdout).hexdigest())
                self.assertEqual(bound["runtime_file_lease_sha256"], hashlib.sha256(blobs[1].stdout).hexdigest())
                self.assertEqual(bound["probe_sha256"], hashlib.sha256(blobs[2].stdout).hexdigest())
                self.assertIn("actual probe exit=1", out.getvalue())
                self.assertEqual(err.getvalue(), "")
            else:
                publish.assert_not_called()
                self.assertEqual(out.getvalue(), "")
                self.assertNotIn("foreign", err.getvalue())

    def test_immutable_source_blob_refusal_prevents_execution_or_publication(self):
        env = dict(ENV, RUNNER_TEMP=r"D:\a\_temp", GITHUB_WORKSPACE=r"D:\a\repo\repo")
        head = subprocess.CompletedProcess([], 0, stdout=b"a"*64+b"\n", stderr=b"")
        root = Path(matrix.__file__).parent
        blobs = [subprocess.CompletedProcess([], 0, stdout=(root/(name+".py")).read_bytes(), stderr=b"")
                 for name in gate.MODULES]
        sentinel = subprocess.CompletedProcess([], 0,
            stdout=b"raise AssertionError('unverified diagnostic executed')\n", stderr=b"")
        child = subprocess.CompletedProcess([], 1,
            stdout=raw(complete(True, True)), stderr=b"")
        def pin(source, expected, vault):
            return contextlib.nullcontext(hashlib.sha256(expected).hexdigest())
        def mismatch_before(source, expected, vault):
            if source.name == gate.MODULES[2] + ".py":
                raise RuntimeError("source bytes differ")
            return pin(source, expected, vault)
        @contextlib.contextmanager
        def mismatch_after(source, expected, vault):
            yield hashlib.sha256(expected).hexdigest()
            if source.name == gate.MODULES[2] + ".py":
                raise RuntimeError("changed source name")
        for calls, pin_effect, count, loads in (
            ((head, subprocess.CompletedProcess([], 1, stdout=b"", stderr=b"")), None, 2, 0),
            ((head, *blobs[:2], sentinel), mismatch_before, 4, 1),
            ((head, *blobs, child), mismatch_after, 5, 3),
        ):
            out, err = io.StringIO(), io.StringIO()
            with mock.patch.dict(gate.os.environ, env, clear=True), \
                 mock.patch.object(gate, "runner_owned_root", return_value=gate.runner_temp_path(env["RUNNER_TEMP"])), \
                 mock.patch.object(gate, "bounded_child", side_effect=calls) as run, \
                 mock.patch.object(gate, "pinned_source", side_effect=pin_effect), \
                 mock.patch.object(gate, "verified_module", wraps=gate.verified_module) as load, \
                 mock.patch.object(gate, "publish") as publish, \
                 contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                self.assertEqual(gate.main([]), 2)
                self.assertEqual(run.call_count, count)
                publish.assert_not_called()
                self.assertEqual(load.call_count, loads)
                if loads == 1:
                    self.assertEqual(load.call_args.args[0], gate.MODULES[0])
            self.assertEqual(out.getvalue(), "")
            self.assertNotIn("source bytes differ", err.getvalue())

    def test_fixed_refusal_vocabulary_never_emits_private_exception(self):
        for stage in gate.STAGES:
            self.assertEqual(gate.refusal_line(stage, RuntimeError("C:\\private secret")),
                "Windows alias matrix diagnostic binding refused; no artifact authorized. "
                f"stage={stage}; reason=unspecified.")
        self.assertEqual(gate.refusal_line("C:\\private", gate.PinRefusal("secret")),
            "Windows alias matrix diagnostic binding refused; no artifact authorized. "
            "stage=unspecified; reason=unspecified.")
        for reason in gate.PIN_REASONS:
            self.assertIn(f"reason={reason}.", gate.refusal_line("pin_matrix", gate.PinRefusal(reason)))

    def test_refused_held_source_crlf_requires_exact_bytes_and_never_returns(self):
        # Simulated native ReadFile only, not Windows runtime evidence.
        expected = b"first\nsecond\n"
        converted = expected.replace(b"\n", b"\r\n")
        def native(body):
            n = types.SimpleNamespace(k=types.SimpleNamespace(), check=lambda ok: self.assertTrue(ok))
            def read(handle, buf, capacity, count, overlapped):
                self.assertEqual(handle, 42)
                self.assertLessEqual(capacity, 2 * gate.MAX_REPORT_BYTES + 1)
                data = body[:capacity]
                gate.C.memmove(buf, data, len(data))
                count._obj.value = len(data)
                return True
            n.k.ReadFile = mock.Mock(side_effect=read)
            return n
        for body, original, size, reason, reads in (
            (converted, expected, len(converted), "exact_crlf_checkout_mismatch", 1),
            (b"x" + converted[1:], expected, len(converted), "source_size_mismatch", 1),
            (converted + b"x", expected, len(converted), "source_size_mismatch", 1),
            (converted[:-1], expected, len(converted), "source_size_mismatch", 1),
            (converted, expected, len(converted)+1, "source_size_mismatch", 0),
            (converted, b"first\r\nsecond\n", len(converted), "source_size_mismatch", 0),
            (b"", b"\n"*(gate.MAX_REPORT_BYTES+1), 2*(gate.MAX_REPORT_BYTES+1), "source_size_mismatch", 0),
        ):
            n = native(body)
            with self.assertRaises(gate.PinRefusal) as refused:
                gate.refuse_size_mismatch(n, 42, original, size)
            self.assertEqual(refused.exception.reason, reason)
            self.assertEqual(n.k.ReadFile.call_count, reads)
        gate.read_source_bytes(native(expected), 42, expected)
        with self.assertRaises(gate.PinRefusal) as refused:
            gate.read_source_bytes(native(b"x"+expected[1:]), 42, expected)
        self.assertEqual(refused.exception.reason, "source_bytes_mismatch")

    def test_each_fixed_pin_refusal_stops_before_untrusted_import_probe_or_publish(self):
        env = dict(ENV, RUNNER_TEMP=r"D:\a\_temp", GITHUB_WORKSPACE=r"D:\a\repo\repo")
        head = subprocess.CompletedProcess([], 0, stdout=b"a"*64+b"\n", stderr=b"")
        root = Path(matrix.__file__).parent
        blobs = [subprocess.CompletedProcess([], 0, stdout=(root/(name+".py")).read_bytes(), stderr=b"")
                 for name in gate.MODULES]
        for denied, stage in zip(gate.MODULES, gate.PIN_STAGES):
            def pin(source, expected, vault):
                if source.name == denied + ".py":
                    raise gate.PinRefusal("exact_crlf_checkout_mismatch")
                return contextlib.nullcontext(hashlib.sha256(expected).hexdigest())
            out, err = io.StringIO(), io.StringIO()
            with mock.patch.dict(gate.os.environ, env, clear=True), \
                 mock.patch.object(gate, "runner_owned_root", return_value=gate.runner_temp_path(env["RUNNER_TEMP"])), \
                 mock.patch.object(gate, "bounded_child", side_effect=(head, *blobs)) as run, \
                 mock.patch.object(gate, "pinned_source", side_effect=pin), \
                 mock.patch.object(gate, "verified_module", wraps=gate.verified_module) as load, \
                 mock.patch.object(gate, "publish") as publish, \
                 contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                self.assertEqual(gate.main([]), 2)
                self.assertEqual(run.call_count, 4)
                self.assertEqual(load.call_count, 1)  # immutable vault bootstrap only
                publish.assert_not_called()
            self.assertEqual(out.getvalue(), "")
            self.assertEqual(err.getvalue(),
                "Windows alias matrix diagnostic binding refused; no artifact authorized. "
                f"stage={stage}; reason=exact_crlf_checkout_mismatch.\n")

    def test_binder_initialization_does_not_import_mutable_probe(self):
        source = inspect.getsource(gate)
        isolated = types.ModuleType("_gate_import_sentinel")
        isolated.__file__ = gate.__file__
        original_import = builtins.__import__
        def checked_import(name, *args, **kwargs):
            if name in gate.MODULES:
                raise AssertionError("mutable diagnostic imported before source pin")
            return original_import(name, *args, **kwargs)
        with mock.patch.object(builtins, "__import__", side_effect=checked_import):
            exec(compile(source, gate.__file__, "exec"), isolated.__dict__)
        self.assertFalse(hasattr(isolated, "matrix"))

    def test_verified_module_compiled_from_bytes_not_import_cache(self):
        self.assertFalse(hasattr(gate, "matrix"))
        root = Path(matrix.__file__).parent
        originals = {name: sys.modules[name] for name in gate.MODULES}
        with contextlib.ExitStack() as stack:
            for name in gate.MODULES:
                source = root / (name + ".py")
                loaded = stack.enter_context(gate.verified_module(name, source, source.read_bytes()))
                self.assertIsNot(loaded, originals[name])
            self.assertEqual(loaded.MAX_REPORT_BYTES, gate.MAX_REPORT_BYTES)
            self.assertEqual(loaded.classify(complete(True, True)), matrix.classify(complete(True, True)))
        self.assertTrue(all(sys.modules[name] is originals[name] for name in gate.MODULES))
        with self.assertRaises(AssertionError), gate.verified_module(gate.MODULES[2],
            Path(matrix.__file__), b"raise AssertionError('sentinel')\n"):
            pass
        self.assertIs(sys.modules[gate.MODULES[2]], matrix)

    def test_actual_isolated_child_bootstrap_and_bad_digest_refusal(self):
        root = Path(matrix.__file__).parent
        pins = [hashlib.sha256((root/(name+".py")).read_bytes()).hexdigest() for name in gate.MODULES]
        cmd = [sys.executable, "-I", "-B", "-c", gate.CHILD_BOOTSTRAP, str(root), *pins]
        for i in range(3):
            wrong = cmd.copy(); wrong[-3+i] = "0"*64
            with self.assertRaises(RuntimeError):
                gate.bounded_child(wrong, stdout_limit=gate.MAX_REPORT_BYTES, timeout=5)
        if sys.platform != "win32":
            result = gate.bounded_child(cmd, stdout_limit=gate.MAX_REPORT_BYTES, timeout=5)
            self.assertEqual(result.returncode, 1)
            report = json.loads(result.stdout)
            self.assertEqual(report["platform"], sys.platform)
            self.assertFalse(report["observation_complete"])
            self.assertEqual(report["rows"], {})
            self.assertEqual(report["failure"]["type"], "RuntimeError")

    def test_runner_temp_requires_exact_checkout_sibling(self):
        env = dict(ENV, RUNNER_TEMP=r"D:\a\_temp", GITHUB_WORKSPACE=r"D:\a\repo\repo")
        self.assertEqual(str(gate.runner_owned_root(env, r"D:\a\repo\repo")), env["RUNNER_TEMP"])
        for bad in (dict(env, RUNNER_TEMP=r"D:\other\_temp"),
                    dict(env, RUNNER_TEMP=r"D:\a\foreign"),
                    dict(env, GITHUB_WORKSPACE=r"D:\a\repo\other")):
            with self.assertRaises(RuntimeError):
                gate.runner_owned_root(bad, r"D:\a\repo\repo")

    def test_runner_root_is_fixed_local_lexical_preflight_only(self):
        self.assertEqual(str(gate.runner_temp_path(r"D:\a\_temp")), r"D:\a\_temp")
        for path in (None, "", "C:\\", r"C:relative", r"\\server\share\out",
                     r"\\.\device", r"\\?\C:\a\_temp", r"C:\a\..\other",
                     r"C:\a\out:stream", r"C:\a\CON", r"C:\a\name.",
                     r"C:\a\SHORT~1", r"C:\a\name ", r"C:/out", "relative"):
            with self.assertRaises(RuntimeError):
                gate.runner_temp_path(path)


if __name__ == "__main__":
    unittest.main()
