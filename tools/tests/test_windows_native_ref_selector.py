"""Filesystem layout-classification unit tests, not Windows native execution."""
import pathlib
import sys
import tempfile
import unittest

sys.dont_write_bytecode=True
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
import run_native_ref_probe_runner as runner
import probe_native_ref_transactions as probe


class WindowsLayout(unittest.TestCase):
    def make(self,root,relative):
        p=root/relative;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(b"layout fixture, never executed")
        return p

    def test_known_root_bin_and_cmd_wrappers_select_exact_sibling(self):
        for wrapper in ("bin","cmd"):
            for runtime in runner.WINDOWS_RUNTIMES:
                with self.subTest(wrapper=wrapper,runtime=runtime), tempfile.TemporaryDirectory() as directory:
                    root=pathlib.Path(directory).resolve()
                    launcher=self.make(root,wrapper+"/git.exe")
                    native=self.make(root,runtime+"/bin/git.exe")
                    selected,label=runner.classify_windows_git(launcher)
                    self.assertEqual(selected,native)
                    self.assertNotEqual(selected,launcher)
                    self.assertIn(runtime,label)
                    self.assertEqual(runner.classify_windows_git(native),(native,"windows_native_"+runtime))

    def test_missing_or_ambiguous_sibling_no_launcher_fallback(self):
        with tempfile.TemporaryDirectory() as directory:
            root=pathlib.Path(directory).resolve()
            launcher=self.make(root,"bin/git.exe")
            with self.assertRaisesRegex(probe.ProbeError,"windows_root_bin_launcher_native_sibling_missing"):
                runner.classify_windows_git(launcher)
            self.make(root,"mingw64/bin/git.exe");self.make(root,"ucrt64/bin/git.exe")
            with self.assertRaisesRegex(probe.ProbeError,"windows_root_bin_launcher_native_sibling_ambiguous"):
                runner.classify_windows_git(launcher)

    def test_usr_bin_and_unknown_shim_fail_closed(self):
        with tempfile.TemporaryDirectory() as directory:
            root=pathlib.Path(directory).resolve()
            for name,label in (("usr/bin/git.exe","windows_usr_bin_layout_unsupported"),
                               ("shims/git.exe","windows_unknown_layout_unsupported")):
                launcher=self.make(root,name)
                with self.assertRaisesRegex(probe.ProbeError,label):runner.classify_windows_git(launcher)

    def test_no_redirected_native_sibling(self):
        if sys.platform=="win32":
            self.skipTest("symlink creation requires separate native runner privilege")
        with tempfile.TemporaryDirectory() as directory:
            root=pathlib.Path(directory).resolve()
            launcher=self.make(root,"bin/git.exe")
            redirected=self.make(root,"other/bin/git.exe")
            native=root/"mingw64/bin/git.exe";native.parent.mkdir(parents=True)
            native.symlink_to(redirected)
            with self.assertRaisesRegex(probe.ProbeError,"windows_root_bin_launcher_native_sibling_redirected"):
                runner.classify_windows_git(launcher)


if __name__=="__main__":
    unittest.main()
