#!/usr/bin/env python3
"""Pure source/sentinel tests; never launch actual native executables."""
import io
import os
import pathlib
import stat
import sys
import unittest
from unittest import mock
from types import SimpleNamespace

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "tools"))
import probe_macos_homebrew_ref_transactions as m
import probe_native_ref_transactions as p


class SelectorTest(unittest.TestCase):
    target = pathlib.Path("/opt/homebrew/Cellar/git/2.56.1/bin/git")
    def metadata(self, mode, inode=10):
        return SimpleNamespace(st_dev=1, st_ino=inode, st_mode=mode, st_uid=os.getuid(),
                               st_gid=1, st_nlink=1, st_size=128, st_mtime_ns=1, st_ctime_ns=2)
    def fixture(self, *, locator=None, target=None, link=None, path_hit=None, header=None,
                changed=False, unsafe_parent=False, reopened_mismatch=False, truncated=False, trailing=False):
        loc=m.LOCATOR
        target = self.target if target is None else target
        link = "../Cellar/git/2.56.1/bin/git" if link is None else link
        path_hit=str(loc) if path_hit is None else path_hit
        locator=self.metadata(stat.S_IFLNK|0o777) if locator is None else locator
        file=self.metadata(stat.S_IFREG|0o755, 11)
        parent=self.metadata(stat.S_IFDIR|(0o777 if unsafe_parent else 0o755), 12)
        native_header=b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01"+b"\0"*4+b"\x02\0\0\0"+b"\0"*16
        header=native_header if header is None else header
        def lst(path):
            if path==loc: return locator
            if path==target: return file
            return parent
        def resolve(path, **kwargs): return target if path==loc else path
        def islink(path): return path==loc
        payload=header + b"x"*max(0,128-len(header))
        if truncated: payload=payload[:-1]
        if trailing: payload+=b"extra"
        offsets={123:0,124:0}
        def read(fd,count):
            raw=payload if fd==123 or not reopened_mismatch else payload[:-1]+b"z"
            offset=offsets[fd];out=raw[offset:offset+count];offsets[fd]+=len(out)
            if changed and fd==124: file.st_ctime_ns += 1
            return out
        with mock.patch.object(m.platform,"system",return_value="Darwin"), \
             mock.patch.object(m.platform,"machine",return_value="arm64"), \
             mock.patch.object(pathlib.Path,"lstat",lst), \
             mock.patch.object(pathlib.Path,"resolve",resolve), \
             mock.patch.object(pathlib.Path,"is_symlink",islink), \
             mock.patch.object(m.os,"readlink",return_value=link), \
             mock.patch.object(m.os,"open",side_effect=[123,124]), \
             mock.patch.object(m.os,"fstat",side_effect=lambda *_:file), \
             mock.patch.object(m.os,"read",side_effect=read), \
             mock.patch.object(m.os,"close"), \
             mock.patch.object(m.shutil,"which",return_value=path_hit), \
             mock.patch.object(p,"digest_file",side_effect=AssertionError("unchecked reopen")), \
             mock.patch.object(m.subprocess,"Popen",side_effect=AssertionError("native invoked")), \
             mock.patch.object(m.subprocess,"run",side_effect=AssertionError("native invoked")):
            return m.physical_provider()
    def test_exact_fixed_shape(self):
        self.assertTrue(m.fixed_shape(self.target))
        for v in ("/usr/bin/git", "/opt/homebrew/bin/git",
                  "/opt/homebrew/Cellar/git/2/bin/git/extra",
                  "/opt/homebrew/Cellar/git/../bin/git", "/opt/homebrew/Cellar/git/latest/bin/git",
                  "/opt/homebrew/Cellar/git/2/bin/git.sh", "relative/git"):
            self.assertFalse(m.fixed_shape(pathlib.Path(v)), v)
    def test_exact_fixture_selection_pure(self):
        got=self.fixture()
        self.assertEqual(got["path"],self.target)
        self.assertEqual(got["digest"],m.hashlib.sha256(b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01"+b"\0"*4+b"\x02\0\0\0"+b"\0"*16+b"x"*96).hexdigest())
        self.assertEqual(got["alias_target"],"../Cellar/git/2.56.1/bin/git")
    def test_negative_redirect_header_path_parent_and_drift(self):
        for changes in (
            {"locator":self.metadata(stat.S_IFREG|0o755)},
            {"target":pathlib.Path("/usr/bin/git")},
            {"link":"../opt/git/bin/git"},
            {"path_hit":"/usr/bin/git"},
            {"header":b"#!/bin/sh\n"},
            {"header":b"\xcf\xfa\xed\xfe\x07\0\0\x01"+b"\0"*24},
            {"header":b"\xcf\xfa\xed\xfe\x0c\0\0\x01"+b"\0"*24},
            {"changed":True}, {"unsafe_parent":True}, {"reopened_mismatch":True},
            {"truncated":True}, {"trailing":True},
        ):
            with self.subTest(changes=changes), self.assertRaises(p.ProbeError):
                self.fixture(**changes)
    def test_unsupported_platform_never_locates(self):
        with mock.patch.object(m.platform,"system",return_value="Linux"), \
             mock.patch.object(m.shutil,"which",side_effect=AssertionError("locator invoked")), \
             self.assertRaises(p.ProbeError):
            m.physical_provider()
    def test_distinct_role_before_any_fixture(self):
        runner=mock.Mock()
        runner.fixture_root.side_effect=AssertionError("created fixture")
        with self.assertRaises(p.ProbeError):
            m.run_cases({},{"digest":"a"*64},{"apple_git_sha256":"a"*64},"hash",runner)


class OriginTest(unittest.TestCase):
    def origin(self):
        context=dict(candidate="a"*64,run_id="1",runner_os="macOS",runner_arch="ARM64",release_eligible=False)
        old=dict(actual_os="Darwin",actual_arch="arm64",runner_layout="darwin_xcrun_native",
                 git_executable_sha256="b"*64,all_native_primitives_observed=False,
                 production_writes_authorized=False,platform_writer_verified=False,
                 dependency_trust_closure_verified=False,private_durable_store_verified=False,
                 installed_package_verified=False)
        old["results"]=[dict(format=f,primitive=op,status="failed" if op=="switch" else "passed")
                        for f in ("sha1","sha256")
                        for op in ("create","rename","switch","existing_logs_abort_only")]
        return context,old
    def test_origin_only_exact_eight_actual_rows_and_flags(self):
        c,o=self.origin()
        runner=mock.Mock()
        runner.open_origin.return_value=(55,(1,2,3,4,5))
        with mock.patch.object(m.os,"close"), mock.patch.object(m,"read_small_json",
                side_effect=[(c,"c"*64,(1,2)),(o,"d"*64,(3,4))]):
            self.assertEqual(m.origin_identity("a"*64,"1",runner)["apple_git_sha256"],"b"*64)
        for changes in ({"runner_layout":"explicit_exact_executable"},
                        {"git_executable_sha256":"unbound"},
                        {"production_writes_authorized":True},
                        {"all_native_primitives_observed":True},
                        {"results":o["results"][:-1]},
                        {"results":list(reversed(o["results"]))}):
            with self.subTest(changes=changes), mock.patch.object(m.os,"close"), \
                 mock.patch.object(m,"read_small_json",
                     side_effect=[(c,"c"*64,(1,2)),({**o,**changes},"d"*64,(3,4))]), \
                 self.assertRaises(p.ProbeError):
                m.origin_identity("a"*64,"1",runner)
    def test_missing_provider_no_case_or_native_invocation(self):
        env={"VERIFIED_COMMIT":"a"*64,"GITHUB_RUN_ID":"1","GITHUB_RUN_ATTEMPT":"1","RUNNER_TEMP":"/fixture"}
        runner=mock.Mock()
        context=mock.MagicMock()
        context.__enter__.return_value=runner
        with mock.patch.dict(os.environ,env,clear=True), \
             mock.patch.object(m,"HeldRunnerTemp",return_value=context), \
             mock.patch.object(m,"origin_identity",return_value={"apple_git_sha256":"b"*64}), \
             mock.patch.object(m,"physical_provider",side_effect=p.ProbeError("missing")), \
             mock.patch.object(m,"run_cases",side_effect=AssertionError("case invoked")), \
             mock.patch.object(m.subprocess,"run",side_effect=AssertionError("native invoked")), \
             mock.patch.object(m.subprocess,"Popen",side_effect=AssertionError("native invoked")), \
             mock.patch("builtins.print") as println:
            self.assertEqual(m.main([]),1)
            println.assert_called_once_with("macOS Homebrew diagnostic report bound; actual diagnostic exit=1; no production authority.")
            r=runner.write_report.call_args.args[0]
            self.assertEqual(r["results"],[])
            self.assertTrue(r["diagnostic_failed"])
            self.assertEqual(r["diagnostic_failure_stage"],"provider_selection")
            self.assertEqual(r["diagnostic_failure_class"],"unknown_rejection")
            self.assertFalse(r["release_eligible"])
    def test_failure_class_finite_guard_and_no_dynamic_data(self):
        for exc, expected in (
            (p.ProbeError("homebrew_ancestor_unsafe"), "homebrew_ancestor_unsafe"),
            (p.ProbeError("origin_context_mismatch"), "origin_context_mismatch"),
            (p.ProbeError("homebrew_ancestor_unsafe /private/path"), "unknown_rejection"),
            (p.ProbeError(["/private/path"]), "unknown_rejection"),
            (FileNotFoundError("/private/path"), "filesystem_missing"),
            (PermissionError("/private/path"), "filesystem_permission_denied"),
            (OSError("native /private/path"), "filesystem_or_process_error"),
            (ValueError("json /private/path"), "data_or_runtime_rejected"),
            (m.subprocess.TimeoutExpired(["/private/path"], 1), "native_timeout"),
            (RuntimeError("/private/path"), "unknown_rejection"),
        ):
            with self.subTest(expected=expected):
                result=m.failure_class(exc)
                self.assertEqual(result,expected)
                self.assertNotIn("private/path",result)

    def test_failure_stage_is_exact_and_never_leaks_native_data(self):
        env={"VERIFIED_COMMIT":"a"*64,"GITHUB_RUN_ID":"1","GITHUB_RUN_ATTEMPT":"1","RUNNER_TEMP":"/fixture"}
        expected_digest="2bc7995218580bdecedb80cdb760e2902ea4824c64af77a945319cdfbeb04519"
        origin={"apple_git_sha256":"b"*64}
        selected={"digest":"c"*64}
        for stage,failure,expected in (
            ("origin_identity",p.ProbeError("origin_context_mismatch"),"origin_context_mismatch"),
            ("provider_selection",p.ProbeError("homebrew_ancestor_unsafe"),"homebrew_ancestor_unsafe"),
            ("fixture_source_identity",FileNotFoundError("/private/path"),"filesystem_missing"),
            ("runner_identity_recheck",PermissionError("/private/path"),"filesystem_permission_denied"),
            ("native_cases",RuntimeError("/private/path"),"unknown_rejection"),
            ("origin_identity_recheck",p.ProbeError("origin_report_drift"),"origin_report_drift"),
        ):
            with self.subTest(stage=stage):
                runner=mock.Mock()
                context=mock.MagicMock()
                context.__enter__.return_value=runner
                origin_effect=([failure] if stage=="origin_identity" else
                               [origin,failure] if stage=="origin_identity_recheck" else [origin,origin])
                runner.verify.side_effect=failure if stage=="runner_identity_recheck" else None
                def run_cases(report,*_):
                    # Simulate a late retained green result so the outer guard must revoke it.
                    report["all_native_primitives_observed"]=True
                    if stage=="native_cases":
                        raise failure
                with mock.patch.dict(os.environ,env,clear=True), \
                     mock.patch.object(m,"HeldRunnerTemp",return_value=context), \
                     mock.patch.object(m,"origin_identity",side_effect=origin_effect), \
                     mock.patch.object(m,"physical_provider",side_effect=failure if stage=="provider_selection" else None,
                                       return_value=selected), \
                     mock.patch.object(p,"digest_file",side_effect=failure if stage=="fixture_source_identity" else None,
                                       return_value=expected_digest), \
                     mock.patch.object(m,"run_cases",side_effect=run_cases), \
                     mock.patch("builtins.print") as println:
                    self.assertEqual(m.main([]),1)
                    println.assert_called_once_with("macOS Homebrew diagnostic report bound; actual diagnostic exit=1; no production authority.")
                    report=runner.write_report.call_args.args[0]
                self.assertEqual(report["diagnostic_failure_stage"],stage)
                self.assertEqual(report["diagnostic_failure_class"],expected)
                self.assertTrue(report["diagnostic_failed"])
                self.assertFalse(report["all_native_primitives_observed"])
                self.assertNotIn("private/path",str(report))
                self.assertFalse(report["release_eligible"])

    def test_unsafe_runner_or_existing_report_refuses_before_provider(self):
        env={"VERIFIED_COMMIT":"a"*64,"GITHUB_RUN_ID":"1","GITHUB_RUN_ATTEMPT":"1","RUNNER_TEMP":"/fixture"}
        runner=mock.Mock()
        context=mock.MagicMock()
        context.__enter__.return_value=runner
        runner.require_new_report.side_effect=p.ProbeError("existing")
        with mock.patch.dict(os.environ,env,clear=True), \
             mock.patch.object(m,"HeldRunnerTemp",side_effect=[p.ProbeError("unsafe"),context]), \
             mock.patch.object(m,"origin_identity",side_effect=AssertionError("origin accessed")), \
             mock.patch.object(m,"physical_provider",side_effect=AssertionError("provider accessed")), \
             mock.patch.object(m,"run_cases",side_effect=AssertionError("case invoked")), \
             mock.patch("builtins.print") as println:
            self.assertEqual(m.main([]),2)
            self.assertEqual(m.main([]),2)
        runner.write_report.assert_not_called()
        self.assertTrue(all("report bound;" not in call.args[0] for call in println.call_args_list))
    def test_report_write_failure_never_emits_bound_receipt(self):
        env={"VERIFIED_COMMIT":"a"*64,"GITHUB_RUN_ID":"1","GITHUB_RUN_ATTEMPT":"1","RUNNER_TEMP":"/fixture"}
        runner=mock.Mock()
        runner.write_report.side_effect=p.ProbeError("readback mismatch")
        context=mock.MagicMock()
        context.__enter__.return_value=runner
        with mock.patch.dict(os.environ,env,clear=True), \
             mock.patch.object(m,"HeldRunnerTemp",return_value=context), \
             mock.patch.object(m,"origin_identity",return_value={"apple_git_sha256":"b"*64}), \
             mock.patch.object(m,"physical_provider",side_effect=p.ProbeError("missing")), \
             mock.patch("builtins.print") as println:
            self.assertEqual(m.main([]),2)
        self.assertTrue(all("report bound;" not in call.args[0] for call in println.call_args_list))
    def test_no_arbitrary_output_cli(self):
        with mock.patch.object(m,"HeldRunnerTemp",side_effect=AssertionError("runner accessed")), \
             mock.patch("sys.stderr",new=io.StringIO()), self.assertRaises(SystemExit):
            m.main(["--report","/arbitrary"])


class RunnerTempTest(unittest.TestCase):
    def directory(self, mode=stat.S_IFDIR|0o755, inode=2, **extra):
        return SimpleNamespace(st_dev=1,st_ino=inode,st_mode=mode,st_uid=os.getuid(),
                               st_gid=1,**extra)
    def test_directory_stamp_strict_rejects_links_and_permissions(self):
        self.assertEqual(m.directory_stamp(self.directory()),(1,2,stat.S_IFDIR|0o755,os.getuid(),1))
        for d in (self.directory(stat.S_IFLNK|0o777),self.directory(stat.S_IFDIR|0o777),
                  self.directory(inode=0), self.directory(st_file_attributes=0x400)):
            with self.subTest(d=d),self.assertRaises(p.ProbeError):
                m.directory_stamp(d)
    def test_held_fd_and_chain_drift(self):
        base=pathlib.Path("/fixture")
        directory=self.directory()
        with mock.patch.object(pathlib.Path,"resolve",lambda path,**kwargs:path), \
             mock.patch.object(pathlib.Path,"lstat",lambda path:directory), \
             mock.patch.object(m.os,"open",return_value=77) as opened, \
             mock.patch.object(m.os,"fstat",return_value=directory), \
             mock.patch.object(m.os,"close"):
            runner=m.HeldRunnerTemp(base)
            self.assertEqual(opened.call_args.args[0],base)
            self.assertTrue(opened.call_args.args[1]&os.O_NOFOLLOW)
            runner.verify()
            directory.st_ino=44
            with self.assertRaises(p.ProbeError):
                runner.verify()
    def test_origin_and_report_names_fixed_relative_to_held_fd(self):
        runner=m.HeldRunnerTemp.__new__(m.HeldRunnerTemp)
        runner.fd=77;runner.verify=mock.Mock()
        good=self.directory()
        with mock.patch.object(m.os,"stat",return_value=good) as st, \
             mock.patch.object(m.os,"fstat",return_value=good), \
             mock.patch.object(m.os,"open",return_value=78) as opened:
            fd,_=runner.open_origin()
            self.assertEqual(fd,78)
            self.assertEqual(opened.call_args.args[0],m.ORIGIN_DIR)
            self.assertEqual(opened.call_args.kwargs["dir_fd"],77)
            self.assertFalse(st.call_args.kwargs["follow_symlinks"])
        with mock.patch.object(m.os,"stat",return_value=self.directory(stat.S_IFLNK|0o777)), \
             mock.patch.object(m.os,"open",side_effect=AssertionError("link opened")), \
             self.assertRaises(p.ProbeError):
            runner.open_origin()
        with mock.patch.object(m.os,"stat",return_value=good), \
             mock.patch.object(m.os,"open",side_effect=AssertionError("existing report opened")), \
             self.assertRaises(p.ProbeError):
            runner.write_report({})
        with mock.patch.object(m.os,"stat",side_effect=AssertionError("arbitrary name stat")), \
             self.assertRaises(p.ProbeError):
            m.read_small_json(78,"../not-approved.json")

    def test_origin_member_held_nofollow_exact_bytes_and_changed_identity(self):
        raw=b'{"candidate":"ok"}'
        def regular(mode=stat.S_IFREG|0o600, inode=9):
            return SimpleNamespace(st_dev=1,st_ino=inode,st_mode=mode,st_uid=os.getuid(),
                st_gid=1,st_nlink=1,st_size=len(raw),st_mtime_ns=1,st_ctime_ns=2)
        before=regular()
        with mock.patch.object(m.os,"stat",return_value=before) as st, \
             mock.patch.object(m.os,"open",return_value=90) as opened, \
             mock.patch.object(m.os,"fstat",return_value=before), \
             mock.patch.object(m.os,"dup",return_value=91), \
             mock.patch.object(m.os,"fdopen",return_value=io.BytesIO(raw)), \
             mock.patch.object(m.os,"close"):
            result=m.read_small_json(78,"context.json")
            self.assertEqual(result[0],{"candidate":"ok"})
            self.assertEqual(result[1],m.hashlib.sha256(raw).hexdigest())
            self.assertEqual(opened.call_args.args[0],"context.json")
            self.assertTrue(opened.call_args.args[1]&os.O_NOFOLLOW)
            self.assertEqual(opened.call_args.kwargs["dir_fd"],78)
            self.assertFalse(st.call_args.kwargs["follow_symlinks"])
        with mock.patch.object(m.os,"stat",return_value=regular(stat.S_IFLNK|0o777)), \
             mock.patch.object(m.os,"open",side_effect=AssertionError("origin symlink opened")), \
             self.assertRaises(p.ProbeError):
            m.read_small_json(78,"context.json")
        with mock.patch.object(m.os,"stat",side_effect=[before,regular(inode=10)]), \
             mock.patch.object(m.os,"open",return_value=90), \
             mock.patch.object(m.os,"fstat",return_value=before), \
             mock.patch.object(m.os,"dup",return_value=91), \
             mock.patch.object(m.os,"fdopen",return_value=io.BytesIO(raw)), \
             mock.patch.object(m.os,"close"), self.assertRaises(p.ProbeError):
            m.read_small_json(78,"context.json")

    def test_fixture_anchored_private_relative_and_held_identity(self):
        runner=m.HeldRunnerTemp.__new__(m.HeldRunnerTemp)
        runner.fd=77;runner.path=pathlib.Path("/runner");runner.verify=mock.Mock()
        meta=self.directory(stat.S_IFDIR|0o700, inode=8)
        with mock.patch.object(m.secrets,"token_hex",return_value="a"*32), \
             mock.patch.object(m.os,"mkdir") as create, \
             mock.patch.object(m.os,"stat",return_value=meta), \
             mock.patch.object(m.os,"fstat",return_value=meta), \
             mock.patch.object(m.os,"open",return_value=78) as opened, \
             mock.patch.object(m.os,"close"):
            with runner.fixture_root() as (path,verify):
                self.assertEqual(path,runner.path/("gitdock-homebrew-ref-probe-"+"a"*32))
                verify()
            self.assertEqual(create.call_args.kwargs,{"mode":0o700,"dir_fd":77})
            self.assertEqual(opened.call_args.kwargs["dir_fd"],77)
            self.assertTrue(opened.call_args.args[1]&os.O_NOFOLLOW)
        meta=self.directory(stat.S_IFDIR|0o700, inode=8)
        with mock.patch.object(m.secrets,"token_hex",return_value="a"*32), \
             mock.patch.object(m.os,"mkdir"), \
             mock.patch.object(m.os,"stat",return_value=meta), \
             mock.patch.object(m.os,"fstat",return_value=meta), \
             mock.patch.object(m.os,"open",return_value=78), \
             mock.patch.object(m.os,"close"), self.assertRaises(p.ProbeError):
            with runner.fixture_root() as (_,verify):
                meta.st_ino=9
                verify()
    def test_report_exact_held_reopened_readback_no_replace(self):
        runner=m.HeldRunnerTemp.__new__(m.HeldRunnerTemp)
        runner.fd=77;runner.verify=mock.Mock()
        body={"diagnostic_only":True}
        raw=(m.json.dumps(body,sort_keys=True,indent=2)+"\n").encode()
        def file(size):
            return SimpleNamespace(st_dev=1,st_ino=9,st_mode=stat.S_IFREG|0o600,
                st_uid=os.getuid(),st_gid=1,st_nlink=1,st_size=size,st_mtime_ns=size,st_ctime_ns=size)
        first,after=file(0),file(len(raw))
        for corrupt in (False,True):
            with self.subTest(corrupt=corrupt), \
                 mock.patch.object(m.os,"stat",side_effect=[FileNotFoundError(),after,after]), \
                 mock.patch.object(m.os,"open",side_effect=[90,91]) as opened, \
                 mock.patch.object(m.os,"fstat",side_effect=[first,after,after,after,after,after]), \
                 mock.patch.object(m.os,"dup",return_value=92), \
                 mock.patch.object(m.os,"fdopen",side_effect=[io.BytesIO(),io.BytesIO(raw),io.BytesIO(b"bad" if corrupt else raw)]), \
                 mock.patch.object(m.os,"lseek"), mock.patch.object(m.os,"close"):
                if corrupt:
                    with self.assertRaises(p.ProbeError):
                        runner.write_report(body)
                else:
                    runner.write_report(body)
                    self.assertEqual(opened.call_count,2)
                    self.assertEqual(opened.call_args_list[0].args[0],m.REPORT_NAME)
                    self.assertTrue(opened.call_args_list[0].args[1]&os.O_EXCL)
                    self.assertTrue(opened.call_args_list[0].args[1]&os.O_NOFOLLOW)
                    self.assertTrue(opened.call_args_list[1].args[1]&os.O_NOFOLLOW)
                    self.assertEqual(opened.call_args_list[1].kwargs["dir_fd"],77)


class StderrTest(unittest.TestCase):
    def test_classifier_fail_closed_and_no_raw_output(self):
        cases=[
            (b"fatal: unknown command: symref-update HEAD refs/heads/other ref refs/heads/main\n",False,128,"unknown_symref_update_command"),
            (b"fatal: cannot lock ref 'refs/heads/main': File exists\n",False,128,"lock_conflict"),
            (b"fatal: cannot lock ref 'HEAD': is at "+b"0"*40+b" but expected "+b"1"*40+b"\n",False,128,"old_target_mismatch"),
            (b"",False,128,"empty"), (b"anything",True,128,"overflow"),
            (b"\xff",False,128,"unknown"),
            (b"fatal: unknown command: symref-update\nextra",False,128,"unknown"),
            (b"fatal: unknown command: symref-update\n",False,None,"unknown"),
            (b"fatal: unknown command: symref-update\n",False,0,"unknown"),
            (b"fatal: unknown command: symref-update\n",False,-9,"unknown"),
            (b"fatal: unknown command: symref-update\x00",False,128,"unknown"),
            (b"fatal: unknown command: symref-update\r",False,128,"unknown"),
            (b"fatal: /private/path",False,128,"unknown"),
        ]
        for args in cases:
            with self.subTest(args=args): self.assertEqual(m.classify_stderr(*args[:3]),args[3])
    def test_drain_bounded_with_actual_pipe_no_child(self):
        read,write=os.pipe()
        try:
            with os.fdopen(read,"rb",buffering=0) as stream:
                drain=m.BoundedDrain(stream)
                with os.fdopen(write,"wb",buffering=0) as sender:
                    sender.write(b"x"*(m.CAP+2048))
                self.assertTrue(drain.finish())
                self.assertTrue(drain.overflow)
                self.assertEqual(len(drain.data),m.CAP)
        finally:
            pass
    def test_transaction_failure_classification_isolated_no_process(self):
        tx=m.DiagnosticTransaction.__new__(m.DiagnosticTransaction)
        tx.p=mock.Mock()
        tx.p.poll.return_value=128
        tx.native=mock.Mock()
        tx.phase="prepare"
        tx.stderr_drain=mock.Mock(data=b"fatal: unknown command: symref-update HEAD refs/heads/private\n",
                                 overflow=False)
        tx.stderr_drain.finish.return_value=True
        error=p.ProbeError("synthetic")
        with mock.patch.object(p.Transaction,"__exit__") as base:
            tx.__exit__(p.ProbeError,error,None)
        self.assertEqual(error.diagnostic["stderr_class"],"unknown_symref_update_command")
        self.assertEqual(error.diagnostic["exit_before_cleanup"],128)
        self.assertFalse(error.diagnostic["cleanup_needed"])
        self.assertNotIn("private",str(error.diagnostic))
        tx.native.verify.assert_called_once()
        base.assert_called_once()
    def test_case_failure_seal_before_commit_only(self):
        selected={"digest":"a"*64,"path":pathlib.Path("/opt/homebrew/Cellar/git/2/bin/git"),
                  "file_stamp":(1,2,3,4,5,1,7,8,9),"alias_stamp":(1,3,3,4,5,1,7,8,9)}
        native=mock.Mock()
        native.run.return_value=b"git version 2.56.1"
        error=p.ProbeError("must never leak")
        error.diagnostic=dict(phase="prepare",exit_before_cleanup=128,cleanup_needed=False,
                              stderr_class="unknown_symref_update_command",stderr_retained_bytes=12,
                              stderr_overflow=False,drain_complete=True)
        root=pathlib.Path("/fake/new-fixture")
        context=mock.MagicMock()
        context.__enter__.return_value=(root,mock.Mock())
        runner=mock.Mock()
        runner.fixture_root.return_value=context
        with mock.patch.object(pathlib.Path,"resolve",lambda path,**kwargs:path), \
             mock.patch.object(pathlib.Path,"write_bytes"), \
             mock.patch.object(pathlib.Path,"exists",return_value=True), \
             mock.patch.object(m,"DiagnosticNative",return_value=native), \
             mock.patch.object(m,"physical_provider",return_value=selected), \
             mock.patch.object(p,"fixture",return_value=(root,"oid","alt")), \
             mock.patch.object(p,"image",return_value={"private":"seal"}), \
             mock.patch.object(p,"create_or_rename"), \
             mock.patch.object(p,"same_tip_switch",side_effect=error), \
             mock.patch.object(p,"existing_logs_abort_only"), \
             mock.patch.object(p,"exact_image",side_effect=[None,p.ProbeError("changed")]) as seal:
            report=m.base_report("a"*64,"1","1")
            m.run_cases(report,selected,{"apple_git_sha256":"b"*64},"fixture-sha",runner)
        self.assertEqual(len(report["results"]),8)
        switches=[r for r in report["results"] if r["primitive"]=="switch"]
        self.assertEqual([r["first_prepare_fixture_unchanged"] for r in switches],[True,False])
        self.assertEqual([r["status"] for r in switches],["failed","failed"])
        self.assertEqual(seal.call_count,2)
        self.assertFalse(report["all_native_primitives_observed"])
        self.assertNotIn("must never leak",str(report))
    def test_original_exchange_prepare_unchanged(self):
        self.assertIs(m.DiagnosticTransaction.exchange,p.Transaction.exchange)
        tx=m.DiagnosticTransaction.__new__(m.DiagnosticTransaction)
        with mock.patch.object(p.Transaction,"prepare") as prepare:
            tx.prepare("literal unchanged actions")
        prepare.assert_called_once_with("literal unchanged actions")
        self.assertEqual(tx.phase,"prepared")
        self.assertIs(m.DiagnosticNative.command,p.Native.command)
        self.assertIs(m.DiagnosticNative.environment,p.Native.environment)
        self.assertIs(m.DiagnosticNative.run,p.Native.run)


if __name__ == "__main__":
    unittest.main()
