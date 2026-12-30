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


WINDOWS_RUNTIMES = ("mingw64", "mingw32", "ucrt64", "clangarm64")


def classify_windows_git(launcher):
    """Fixed Git-for-Windows layouts only, no recursive/PATH/shim execution."""
    actual = pathlib.Path(launcher).resolve(strict=True)
    directory = actual.parent
    leaf = directory.name.lower()
    container = directory.parent.name.lower()
    if leaf=="bin" and container in WINDOWS_RUNTIMES:
        return actual, "windows_native_"+container
    if leaf=="cmd":
        layout="windows_cmd_launcher"
    elif leaf=="bin" and container!="usr":
        # Git for Windows ships root/bin/git.exe wrappers as well as cmd.
        # Never execute this wrapper. Probe only its exact known siblings.
        layout="windows_root_bin_launcher"
    elif leaf=="bin" and container=="usr":
        raise probe.ProbeError("windows_usr_bin_layout_unsupported")
    else:
        raise probe.ProbeError("windows_unknown_layout_unsupported")
    install_root=directory.parent
    choices=[install_root/runtime/"bin"/"git.exe" for runtime in WINDOWS_RUNTIMES]
    choices=[item for item in choices if item.is_file()]
    probe.demand(len(choices)==1,layout+("_native_sibling_missing" if not choices else "_native_sibling_ambiguous"))
    expected=choices[0]
    selected=expected.resolve(strict=True)
    # Refuse a symlink/junction whose canonical target leaves this exact
    # known sibling layout. Never climb upward or substitute another install.
    probe.demand(selected==expected and selected.parent.parent.parent==install_root,
                 layout+"_native_sibling_redirected")
    return selected,layout+"_"+selected.parent.parent.name.lower()


def select_native_with_layout():
    system = platform.system()
    if system == "Windows":
        launcher = shutil.which("git.exe")
        probe.demand(bool(launcher), "windows_git_path_missing")
        return classify_windows_git(launcher)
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
        return actual, "darwin_xcrun_native"
    if system == "Linux":
        found = shutil.which("git")
        probe.demand(bool(found), "runner native Git missing")
        return pathlib.Path(found).resolve(strict=True), "linux_canonical_native"
    raise probe.ProbeError("native probe runner platform not supported")


def select_native():
    # Existing external Windows UI preflight consumes only the canonical path.
    return select_native_with_layout()[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", required=True, help="new absolute JSON diagnostic path")
    args = parser.parse_args()
    target = pathlib.Path(args.report)
    probe.demand(target.is_absolute() and not target.exists() and not target.is_symlink(),
                 "report must be new absolute path")
    layout = None
    try:
        actual, layout = select_native_with_layout()
        digest = probe.digest_file(actual, single_link=False)
    except Exception as exc:
        result = {
            "scope": "native_disposable_ref_transaction_primitives_only",
            "actual_os": platform.system(),
            "selection_failed": True,
            "runner_layout": layout,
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
                           "--git-sha256", digest, "--runner-layout", layout,
                           "--report", str(target)], check=False).returncode


if __name__ == "__main__":
    raise SystemExit(main())
