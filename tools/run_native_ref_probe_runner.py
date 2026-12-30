#!/usr/bin/env python3
"""Select the actual native installed Git for the disposable runner probe only.

No production trust enrollment or repo path is accepted. Selected bytes are
observed and hashed solely to bind the test executable, never a package pin.
"""
import argparse
import json
import pathlib
import platform
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True  # no generated cache in candidate checkout
import probe_native_ref_transactions as probe


def select_native():
    system = platform.system()
    if system == "Windows":
        launcher = shutil.which("git.exe")
        probe.demand(bool(launcher), "runner Git for Windows launcher missing")
        actual = pathlib.Path(launcher).resolve(strict=True)
        directory = actual.parent
        if directory.name.lower() == "cmd":
            roots = ("mingw64", "mingw32", "clangarm64")
            choices = [directory.parent / root / "bin" / "git.exe" for root in roots]
            choices = [item for item in choices if item.is_file()]
            probe.demand(len(choices) == 1, "ambiguous or missing Git for Windows native runtime")
            actual = choices[0].resolve(strict=True)
        elif not (directory.name.lower() == "bin" and directory.parent.name.lower() in
                  {"mingw64", "mingw32", "clangarm64"}):
            raise probe.ProbeError("unknown Git for Windows native layout; no launcher fallback")
        probe.demand(actual.parent.name.lower() == "bin" and actual.parent.parent.name.lower() in
                     {"mingw64", "mingw32", "clangarm64"},
                     "resolved executable is not the known native Git for Windows location")
        return actual
    if system == "Darwin":
        # /usr/bin/git is normally a developer-tools dispatcher. Use the
        # native developer-tool target selected on this actual runner.
        output = subprocess.run(["/usr/bin/xcrun", "--find", "git"], stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, check=False, timeout=12)
        probe.demand(output.returncode == 0, "xcrun cannot locate native Git")
        text = output.stdout.decode("utf-8").strip()
        probe.demand(text.startswith("/") and "\n" not in text and "\r" not in text,
                     "invalid xcrun native executable path")
        actual = pathlib.Path(text).resolve(strict=True)
        probe.demand(actual != pathlib.Path("/usr/bin/git"), "xcrun returned Git dispatcher, not native target")
        return actual
    if system == "Linux":
        found = shutil.which("git")
        probe.demand(bool(found), "runner native Git missing")
        return pathlib.Path(found).resolve(strict=True)
    raise probe.ProbeError("native probe runner platform not supported")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", required=True, help="new absolute JSON diagnostic path")
    args = parser.parse_args()
    target = pathlib.Path(args.report)
    probe.demand(target.is_absolute() and not target.exists() and not target.is_symlink(),
                 "report must be new absolute path")
    try:
        actual = select_native()
        digest = probe.digest_file(actual, single_link=False)
    except Exception as exc:
        result = {
            "scope": "native_disposable_ref_transaction_primitives_only",
            "actual_os": platform.system(),
            "selection_failed": True,
            "all_native_primitives_observed": False,
            "production_writes_authorized": False,
            "platform_writer_verified": False,
            "dependency_trust_closure_verified": False,
            "private_durable_store_verified": False,
            "installed_package_verified": False,
            "failure": str(exc) if isinstance(exc, probe.ProbeError) else type(exc).__name__,
        }
        with target.open("x", encoding="utf-8") as out:
            json.dump(result, out, indent=2, sort_keys=True)
            out.write("\n")
        print(json.dumps(result, indent=2, sort_keys=True))
        return 1
    # Native primitive fixture rechecks the exact selected executable hash
    # independently before and after every invocation.
    script = pathlib.Path(__file__).with_name("probe_native_ref_transactions.py")
    return subprocess.run([sys.executable, str(script), "--git-executable", str(actual),
                           "--git-sha256", digest, "--report", str(target)], check=False).returncode


if __name__ == "__main__":
    raise SystemExit(main())
