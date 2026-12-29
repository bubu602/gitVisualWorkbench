"""Regression for the Linux package audit without installing on the host."""
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import package_smoke


class LinuxAuditTest(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name) / "package"
        self.exe = self.root / "bin/GitDock"
        self.plugin = self.root / "plugins/platforms/libqxcb.so"
        self.plugin.parent.mkdir(parents=True)
        redirect = patch.object(package_smoke, "Path", side_effect=self.fixture_path)
        redirect.start()
        self.addCleanup(redirect.stop)

    def fixture_path(self, literal):
        return self.root if literal == "/opt/gitdock-preview" else Path(literal)

    def audit(self, plugin_result):
        def ldd(args, **_):
            if args[1] == self.exe:
                line = f"libQt6Core.so.6 => {self.root}/lib/libQt6Core.so.6 (0x1)"
            elif args[1] == self.plugin:
                line = plugin_result
            else:
                line = "libc.so.6 => /lib/libc.so.6 (0x1)"
            return SimpleNamespace(stdout=line.encode())

        with patch.object(package_smoke, "execute", side_effect=ldd):
            package_smoke.audit_linux(self.exe, {})

    def test_missing_and_external_plugin_are_rejected(self):
        with self.assertRaisesRegex(RuntimeError, "missing bundled Qt xcb"):
            self.audit("")
        outside = self.root.parent / "outside"
        outside.touch()
        self.plugin.symlink_to(outside)
        with self.assertRaisesRegex(RuntimeError, "missing bundled Qt xcb"):
            self.audit("")

    def test_plugin_dependencies_must_be_available_and_private(self):
        self.plugin.touch()
        with self.assertRaisesRegex(RuntimeError, "missing runtime library"):
            self.audit("libQt6XcbQpa.so.6 => not found")
        with self.assertRaisesRegex(RuntimeError, "resolved outside package"):
            self.audit("libQt6XcbQpa.so.6 => /usr/lib/libQt6XcbQpa.so.6 (0x1)")
        self.audit(f"libQt6XcbQpa.so.6 => {self.root}/lib/libQt6XcbQpa.so.6 (0x1)")

    def test_extracted_root_and_extra_plugin_share_private_dependency_gate(self):
        self.plugin.touch()
        offscreen = self.plugin.with_name("libqoffscreen.so")
        offscreen.touch()
        seen = []
        def ldd(args, **_):
            binary = args[1];seen.append(binary)
            line = f"libQt6Core.so.6 => {self.root}/lib/libQt6Core.so.6 (0x1)"
            return SimpleNamespace(stdout=line.encode())
        with patch.object(package_smoke, "execute", side_effect=ldd):
            package_smoke.audit_linux(self.exe, {}, install_root=self.root, extra_plugins=(offscreen,))
            self.assertIn(offscreen, seen)
            offscreen.unlink()
            outside = self.root.parent / "outside2";outside.touch();offscreen.symlink_to(outside)
            with self.assertRaisesRegex(RuntimeError, "missing bundled requested platform plugin"):
                package_smoke.audit_linux(self.exe, {}, install_root=self.root, extra_plugins=(offscreen,))


if __name__ == "__main__":
    unittest.main()
