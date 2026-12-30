"""Native macOS unsigned candidate artifact inspection and isolated pilot install.

No signing, notarization, publishing, security override, or user repo access.
The build and pilot are separately reviewed manual workflows.
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import tempfile

from run_macos_native_ui_pilot import (
    Ax, PilotError, canonical, clean_account, manifest, manifest_digest,
    provenance, require, run, sha,
)


APP = Path("/Applications/GitDock.app")


def full_commit(commit):
    require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", commit), "Exact full commit required")


def sha_pin(value):
    require(re.fullmatch(r"[0-9a-f]{64}", value), "Independently reviewed exact SHA256 required")


def native_macos():
    require(platform.system() == "Darwin" and platform.machine() == "arm64",
            "Actual macOS arm64 required")


def read_package(directory):
    canonical(directory, directory=True)
    files = list(directory.iterdir())
    packages = [p for p in files if p.name.endswith(".dmg")]
    require(len(packages) == 1, "Exactly one DMG required")
    package = canonical(packages[0])
    require("candidate-unsigned-Darwin-arm64" in package.name,
            "Expected unsigned production-identity arm64 candidate DMG")
    return package


def inspect_mount(package, candidate, *, install=False, expected_manifest=None):
    native_macos()
    full_commit(candidate)
    canonical(package)
    mount = Path(tempfile.mkdtemp(prefix="gitdock-macos-pilot-mount-")).resolve()
    attached = False
    try:
        run(["/usr/bin/hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen",
             "-mountpoint", mount, package])
        attached = True
        source = mount / "GitDock.app"
        record = provenance(source, candidate)
        # Loader's ad-hoc signature consistency only, not an approved signer,
        # trusted timestamp, Gatekeeper acceptance, or notarization.
        run(["/usr/bin/codesign", "--verify", "--strict", "--deep", source])
        for name in ("GitDock", "gitdock-core"):
            arch = run(["/usr/bin/lipo", "-archs", source / "Contents/MacOS" / name]).decode().strip()
            require(arch == "arm64", "Actual candidate binary architecture mismatch")
        inventory = manifest(source, allow_internal_links=True)
        digest = manifest_digest(inventory)
        if expected_manifest is not None:
            require(digest == expected_manifest, "Mounted bundle differs from reviewed build manifest")
        if install:
            require(not os.path.lexists(APP), "Existing installed app; refusing replacement")
            # The ordinary drag-copy equivalent from read-only DMG, preserving
            # resource forks/xattrs/quarantine. No sudo or signing/security changes.
            run(["/usr/bin/ditto", source, APP])
            provenance(APP, candidate)
            require(manifest(APP, allow_internal_links=True) == inventory,
                    "Installed bundle differs from downloaded package")
            run(["/usr/bin/codesign", "--verify", "--strict", "--deep", APP])
        return digest, record
    finally:
        if attached:
            run(["/usr/bin/hdiutil", "detach", mount])
        mount.rmdir()


def validate_build_metadata(record, *, candidate, run_id, package_sha256):
    full_commit(candidate)
    sha_pin(package_sha256)
    require(re.fullmatch(r"[0-9]{1,20}", run_id), "Exact build run ID required")
    require(record.get("schema") == "gitdock-macos-unsigned-candidate-artifact-v1"
            and record.get("candidate") == candidate
            and record.get("build_run_id") == run_id
            and record.get("package_sha256") == package_sha256
            and record.get("platform") == "Darwin" and record.get("architecture") == "arm64"
            and record.get("formal_release_approved") is False
            and record.get("release_eligible") is False,
            "Build artifact metadata mismatch")
    sha_pin(record.get("bundle_manifest_sha256", ""))
    return record


def build_record(args):
    native_macos()
    full_commit(args.candidate)
    require(re.fullmatch(r"[0-9]{1,20}", args.run_id), "Exact build run ID required")
    package = read_package(args.directory)
    digest = sha(package)
    bundle, provenance_record = inspect_mount(package, args.candidate)
    require(sha(package) == digest, "Package changed during inspection")
    return {"schema": "gitdock-macos-unsigned-candidate-artifact-v1",
            "candidate": args.candidate, "build_run_id": args.run_id,
            "package_name": package.name, "package_sha256": digest,
            "bundle_manifest_sha256": bundle, "candidate_provenance": provenance_record,
            "platform": "Darwin", "architecture": "arm64", "formal_release_approved": False,
            "release_eligible": False, "signature_verified": False,
            "loader_ad_hoc_integrity_only": True}


def install_for_pilot(args):
    native_macos()
    require(args.isolated_runner, "Explicit fresh isolated GUI runner authorization required")
    full_commit(args.candidate)
    sha_pin(args.package_sha256)
    sha_pin(args.git_sha256)
    git = canonical(args.git)
    require(git.name == "git" and sha(git) == args.git_sha256, "Approved actual native Git pin mismatch")
    package = read_package(args.directory)
    require(sha(package) == args.package_sha256, "Independent package digest mismatch")
    record = json.loads(canonical(args.directory / "BUILD-ARTIFACT.json").read_text())
    validate_build_metadata(record, candidate=args.candidate, run_id=args.run_id,
                            package_sha256=args.package_sha256)
    require(record.get("package_name") == package.name, "Artifact package name differs")
    require(set(p.name for p in args.directory.iterdir()) == {package.name, "BUILD-ARTIFACT.json"},
            "Unexpected additional artifact content")
    # Actual PyObjC driver's permission checks and clean account before mounting
    # or copying executable code. No prompt, permission grant or TCC mutation.
    try:
        Ax(APP)
    except ImportError as exc:
        raise PilotError("Native PyObjC Cocoa/Quartz/ApplicationServices dependencies missing; no installation") from exc
    clean_account()
    require(not os.path.lexists(APP), "Existing application; refusing to install")
    bundle, prov = inspect_mount(package, args.candidate, install=True,
                                 expected_manifest=record["bundle_manifest_sha256"])
    require(sha(package) == args.package_sha256 and sha(git) == args.git_sha256,
            "Package or Git changed during install")
    return {"schema": "gitdock-macos-unsigned-pilot-install-v1", "result": "diagnostic_installed",
            "candidate": args.candidate, "build_run_id": args.run_id,
            "package_sha256": args.package_sha256, "bundle_manifest_sha256": bundle,
            "native_git_sha256": args.git_sha256, "candidate_provenance": prov,
            "formal_release_approved": False, "release_eligible": False, "signature_verified": False}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=["build-record", "install-for-pilot"])
    p.add_argument("--directory", type=Path, required=True)
    p.add_argument("--candidate", required=True)
    p.add_argument("--run-id", required=True)
    p.add_argument("--report", type=Path, required=True)
    p.add_argument("--package-sha256")
    p.add_argument("--git", type=Path)
    p.add_argument("--git-sha256")
    p.add_argument("--isolated-runner", action="store_true")
    args = p.parse_args()
    require(canonical(args.report.parent, directory=True) and not os.path.lexists(args.report),
            "New evidence report path required")
    result = {"schema": "gitdock-macos-candidate-pilot-blocker-v1", "stage": args.mode,
              "candidate": args.candidate, "result": "blocked_or_failed",
              "formal_release_approved": False, "release_eligible": False, "signature_verified": False}
    status = 1
    try:
        if args.mode == "build-record":
            result = build_record(args)
        else:
            require(args.package_sha256 and args.git and args.git_sha256, "Reviewed package and Git pins required")
            result = install_for_pilot(args)
        status = 0
    except (PilotError, OSError, ValueError, ImportError, subprocess.SubprocessError) as exc:
        result["failure"] = str(exc) if isinstance(exc, PilotError) else type(exc).__name__
    finally:
        with args.report.open("x", encoding="utf-8") as f:
            json.dump(result, f, indent=2)
    return status


if __name__ == "__main__":
    raise SystemExit(main())
