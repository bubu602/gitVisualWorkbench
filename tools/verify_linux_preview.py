#!/usr/bin/env python3
"""Developer-only check of a locally built, trusted Linux preview DEB.

Extract without sudo or package-manager installation; use a disposable Xvfb,
20k synthetic commits, the same sample_app smoke and source snapshot checks.
This is explicitly NOT an install/uninstall acceptance report or release gate.
Never pass an untrusted package: the locally built application is executed.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import select
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
from package_smoke import audit_linux, isolated_env, make_fixture, sample_app, snapshot


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("--xvfb", default=shutil.which("Xvfb"))
    parser.add_argument("--offscreen", action="store_true", help="restricted local machine only; never counts as XCB display acceptance")
    parser.add_argument("--commits", type=int, default=20_000, choices=(20_000, 100_000, 1_000_000))
    args = parser.parse_args()
    if platform.system() != "Linux" or (not args.offscreen and not args.xvfb):
        parser.error("Linux and Xvfb (or explicit --offscreen) are required")
    package = args.package.resolve(strict=True)
    if not package.is_file() or package.suffix != ".deb":
        parser.error("a locally built GitDock preview .deb is required")
    git_path = shutil.which("git")
    if not git_path:
        parser.error("Git is required")
    git = Path(git_path).resolve()
    with tempfile.TemporaryDirectory(prefix="gitdock-extract-smoke-") as tmp:
        root = Path(tmp).resolve()
        extracted = root / "extracted"
        subprocess.run(["dpkg-deb", "-x", str(package), str(extracted)], check=True, timeout=60)
        install = extracted / "opt/gitdock-preview"
        if not install.is_dir() or not install.resolve().is_relative_to(extracted.resolve()):
            raise RuntimeError("preview installation root is not inside extraction")
        exe = install / "bin/GitDock"
        for binary in (exe, exe.with_name("gitdock-core"), install / "plugins/platforms/libqxcb.so"):
            if not binary.is_file() or not binary.resolve().is_relative_to(install.resolve()):
                raise RuntimeError("preview payload missing or outside the extraction root")
        state = root / "state"
        state.mkdir()
        env = isolated_env(git, state)
        env["HOME"] = str(state)
        offscreen_plugin = install / "plugins/platforms/libqoffscreen.so"
        audit_linux(exe, env, install_root=install, extra_plugins=(offscreen_plugin,) if args.offscreen else ())
        fixture = root / "repository"
        make_fixture(fixture, git, args.commits, env)
        original = snapshot(fixture)
        def run_twice():
            runs = []
            for label in ("first", "repeat"):
                runs.append(sample_app(exe, git, fixture, state, env, label))
                if snapshot(fixture) != original:
                    raise RuntimeError("disposable repository changed during extracted preview")
            return runs

        if args.offscreen:
            plugin = install / "plugins/platforms/libqoffscreen.so"
            if not plugin.is_file() or not plugin.resolve().is_relative_to(install.resolve()):
                raise RuntimeError("bundled offscreen platform plugin missing")
            env.pop("DISPLAY", None)
            env["QT_QPA_PLATFORM"] = "offscreen"
            runs = run_twice()
        else:
            with (state / "xvfb.log").open("wb") as log:
                server = subprocess.Popen([str(Path(args.xvfb).resolve()), "-displayfd", "1",
                                           "-screen", "0", "1600x900x24", "-nolisten", "tcp"],
                                          stdout=subprocess.PIPE, stderr=log, env=env)
                try:
                    readable, _, _ = select.select([server.stdout], [], [], 15)
                    display = server.stdout.readline().strip() if readable else b""
                    if not display.isdigit() or server.poll() is not None:
                        raise RuntimeError("disposable Xvfb did not start: " + (state / "xvfb.log").read_bytes()[-2000:].decode(errors="replace"))
                    env["DISPLAY"] = ":" + display.decode()
                    env["QT_QPA_PLATFORM"] = "xcb"
                    runs = run_twice()
                finally:
                    if server.poll() is None:
                        server.terminate()
                        try:
                            server.wait(timeout=5)
                        except subprocess.TimeoutExpired:
                            server.kill(); server.wait(timeout=5)
        print(json.dumps({"extracted_preview_passed": True, "repository_unchanged": True,
                          "commit_count": args.commits, "display_backend": "offscreen" if args.offscreen else "xcb",
                          "xcb_exercised": not args.offscreen, "install_uninstall_verified": False,
                          "runs": runs}, ensure_ascii=False))


if __name__ == "__main__":
    main()
