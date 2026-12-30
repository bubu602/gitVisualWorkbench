#!/usr/bin/env python3
"""Disposable Linux diagnostic, not a GitDock source mutation capability.

Show exactly why RENAME_NOREPLACE cannot authorize a selected ordinary
worktree move with an expected-old inode and why the index is a second
publication domain. No user repository or caller-controlled path accepted.
"""
from __future__ import annotations

import ctypes
import errno
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

RENAME_NOREPLACE = 1
LIB = ctypes.CDLL(None, use_errno=True)
RENAME = getattr(LIB, "renameat2", None)
if RENAME is not None:
    RENAME.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
    RENAME.restype = ctypes.c_int


def move(source_dir: int, source: bytes, target_dir: int, target: bytes) -> int:
    """Return errno (zero for success) from an anchored no-replace rename."""
    ctypes.set_errno(0)
    if RENAME(source_dir, source, target_dir, target, RENAME_NOREPLACE) == 0:
        return 0
    return ctypes.get_errno()


@unittest.skipUnless(sys.platform.startswith("linux") and RENAME is not None, "Linux renameat2 probe")
class OrdinaryMoveGuardProbe(unittest.TestCase):
    def test_destination_winner_never_overwritten(self):
        with tempfile.TemporaryDirectory(prefix="gitdock-move-cas-probe-") as path:
            root = Path(path)
            source = root / "source"
            target = root / "destination"
            source.mkdir()
            target.mkdir()
            (source / "Task.java").write_bytes(b"selected tracked bytes\n")
            (target / "ExportTask.java").write_bytes(b"independent destination winner\n")
            sfd = os.open(source, os.O_DIRECTORY | os.O_NOFOLLOW)
            tfd = os.open(target, os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                self.assertEqual(move(sfd, b"Task.java", tfd, b"ExportTask.java"), errno.EEXIST)
                self.assertEqual((source / "Task.java").read_bytes(), b"selected tracked bytes\n")
                self.assertEqual((target / "ExportTask.java").read_bytes(), b"independent destination winner\n")
            finally:
                os.close(tfd)
                os.close(sfd)

    def test_source_replacement_is_not_expected_old_cas(self):
        with tempfile.TemporaryDirectory(prefix="gitdock-move-cas-probe-") as path:
            root = Path(path)
            source = root / "source"
            target = root / "destination"
            source.mkdir()
            target.mkdir()
            selected = source / "Task.java"
            selected.write_bytes(b"selected tracked bytes\n")
            sfd = os.open(source, os.O_DIRECTORY | os.O_NOFOLLOW)
            tfd = os.open(target, os.O_DIRECTORY | os.O_NOFOLLOW)
            selected_fd = os.open(selected, os.O_RDONLY | os.O_NOFOLLOW)
            try:
                # The reviewed inode is retained and compared to the source
                # name at the final pre-syscall check.
                held = os.fstat(selected_fd)
                named = os.stat(b"Task.java", dir_fd=sfd, follow_symlinks=False)
                self.assertEqual((held.st_dev, held.st_ino), (named.st_dev, named.st_ino))
                self.assertEqual(os.read(selected_fd, 4096), b"selected tracked bytes\n")
                self.assertFalse((target / "ExportTask.java").exists())
                # Generated external writer as an ordinary atomic editor
                # save between that check and renameat2. This does not
                # replace either retained directory capability.
                replacement = source / "replacement.tmp"
                replacement.write_bytes(b"external replacement must remain in source\n")
                replacement_inode = replacement.stat().st_ino
                os.replace(replacement, selected)
                self.assertNotEqual(os.stat(selected).st_ino, held.st_ino)
                self.assertEqual(move(sfd, b"Task.java", tfd, b"ExportTask.java"), 0)
                # NOREPLACE worked exactly as specified: *wrong source*
                # inode moved. Even held source FD still has original bytes.
                self.assertFalse(selected.exists())
                self.assertEqual((target / "ExportTask.java").stat().st_ino, replacement_inode)
                self.assertEqual((target / "ExportTask.java").read_bytes(), b"external replacement must remain in source\n")
                os.lseek(selected_fd, 0, os.SEEK_SET)
                self.assertEqual(os.read(selected_fd, 4096), b"selected tracked bytes\n")
            finally:
                os.close(selected_fd)
                os.close(tfd)
                os.close(sfd)

    def test_move_and_index_are_separate_native_publications(self):
        for object_format in ("sha1", "sha256"):
            with self.subTest(object_format=object_format), tempfile.TemporaryDirectory(prefix="gitdock-move-index-probe-") as path:
                root = Path(path)
                env = dict(os.environ)
                for key in list(env):
                    if key.upper().startswith("GIT_"):
                        del env[key]
                env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null", GIT_OPTIONAL_LOCKS="0")

                def git(*args: str) -> bytes:
                    return subprocess.run(
                        ["git", "-c", "maintenance.auto=false", "-c", "gc.auto=0", *args],
                        cwd=root, env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                    ).stdout

                git("init", "-q", "--template=", "-b", "main", "--object-format=" + object_format)
                (root / "src").mkdir()
                (root / "dest").mkdir()
                (root / "src" / "Task.java").write_bytes(b"tracked\n")
                git("add", "--", "src/Task.java")
                git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "fixture")
                index = (root / ".git/index").read_bytes()
                head = git("rev-parse", "HEAD")
                catalog = git("ls-files", "--stage", "-z")
                # Retaining an exact Git index.lock fences cooperating Git
                # processes but does not combine the two publication domains.
                lock = root / ".git/index.lock"
                lock_fd = os.open(lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
                sfd = os.open(root / "src", os.O_DIRECTORY | os.O_NOFOLLOW)
                tfd = os.open(root / "dest", os.O_DIRECTORY | os.O_NOFOLLOW)
                try:
                    self.assertEqual(move(sfd, b"Task.java", tfd, b"ExportTask.java"), 0)
                    # This is the state at an interruption directly after
                    # filesystem rename, before independent index publish.
                    self.assertFalse((root / "src/Task.java").exists())
                    self.assertEqual((root / "dest/ExportTask.java").read_bytes(), b"tracked\n")
                    self.assertEqual((root / ".git/index").read_bytes(), index)
                    self.assertEqual(git("ls-files", "--stage", "-z"), catalog)
                    self.assertIn(b"\tsrc/Task.java\0", catalog)
                    self.assertNotIn(b"dest/ExportTask.java", catalog)
                    self.assertEqual(git("rev-parse", "HEAD"), head)
                finally:
                    os.close(tfd)
                    os.close(sfd)
                    os.close(lock_fd)
                    # Only this test owns this generated index.lock; no
                    # compensating source rename or index write is attempted.


if __name__ == "__main__":
    unittest.main()
