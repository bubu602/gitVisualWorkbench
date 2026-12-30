"""Bind actual source-build Qt fixture captures; is not installed or formal acceptance."""
import argparse
import json
import re
import struct
from pathlib import Path

import v3_release_gate as gate


def manifest(directory, candidate, platform, run_id, test_status):
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", candidate), "exact candidate required")
    gate.require(platform and run_id and test_status in ("success", "failure", "cancelled", "skipped"),
                 "native runner/run/test status required")
    refs = gate.design(gate.ROOT)
    captures = []
    gate.require(directory.is_dir(), "source visual directory missing")
    for file in sorted(directory.glob("*.png")):
        match = re.fullmatch(r"(GD-\d{3}|FLOW-\d{2})(?:-[A-Za-z0-9_-]+)?--([A-Za-z0-9_-]{1,100})(?:--([A-Za-z0-9_-]{1,100}))?\.png",
                             file.name)
        gate.require(match and match.group(1) in refs, "unknown source fixture image identity: " + file.name)
        expected_kind = "flow" if match.group(1).startswith("FLOW-") else "page"
        gate.require(refs[match.group(1)]["kind"] == expected_kind, "source fixture reference kind mismatch")
        gate.require(not file.is_symlink() and file.stat().st_size <= 32 * 1024 * 1024,
                     "invalid source image")
        with file.open("rb") as stream:
            header = stream.read(24)
        gate.require(len(header) == 24 and header[:16] == b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
                     "invalid source screenshot header")
        width, height = struct.unpack(">II", header[16:24])
        gate.require(480 <= width <= 8192 and 260 <= height <= 8192, "invalid source screenshot dimensions")
        item = refs[match.group(1)]
        captures.append({"id": match.group(1), "reference_kind": expected_kind, "reference_sha256": item["reference_sha256"],
                         "test_fixture": file.stem, "path": file.name, "width": width, "height": height,
                         "sha256": gate.file_sha(file), "visual_review": "pending"})
    gate.require(captures or test_status != "success", "successful native source suite produced no expected capture")
    # Count canonical original identities, not screenshots, fixtures, variants or
    # suffixes. Source snapshots do not certify visual matching. Identical pixels
    # labelled as distinct references are explicitly flagged for independent review.
    coverage = {}
    for kind in ("page", "flow"):
        expected = {identifier for identifier, ref in refs.items() if ref["kind"] == kind}
        captured = {item["id"] for item in captures if item["reference_kind"] == kind}
        coverage[kind] = {"expected": len(expected), "distinct_captured": len(captured),
                          "captured_ids": sorted(captured), "missing_ids": sorted(expected - captured)}
    hashes = {}
    for item in captures:
        hashes.setdefault(item["sha256"], set()).add(item["id"])
    coverage["identical_pixels_across_ids"] = [
        {"sha256": digest, "ids": sorted(ids)} for digest, ids in sorted(hashes.items()) if len(ids) > 1]
    return {"schema": "gitdock-source-visual-capture-v1", "candidate": candidate,
            "runner": platform, "run_id": run_id, "source_test_status": test_status,
            "native_installed": False, "release_eligible": False, "captures": captures,
            "source_capture_coverage": coverage}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, required=True)
    parser.add_argument("--candidate", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--run-id", required=True)
    parser.add_argument("--test-status", required=True)
    args = parser.parse_args()
    try:
        data = manifest(args.directory, args.candidate, args.platform, args.run_id, args.test_status)
        with (args.directory / "source-visual-manifest.json").open("x", encoding="utf-8") as f:
            json.dump(data, f, indent=2, ensure_ascii=False)
        print(f"Bound {len(data['captures'])} source-only fixture captures; no release approval.")
        return 0
    except (OSError, ValueError, KeyError) as error:
        print(f"Source visual evidence refused: {error}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
