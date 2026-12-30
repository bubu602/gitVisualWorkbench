#!/usr/bin/env python3
"""Fail-closed V3 coverage and release evidence gate (no CI network access).

The independently verified CI artifact SHA is an explicit trust anchor; never
derive it from the untrusted evidence bundle being evaluated.
"""
import argparse
import csv
import hashlib
import json
import re
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = "ccfcfe6feabc3f331ee5bf7d751c2cc285815823ce0edd475766198ee0e60178"
REFERENCE = {
    "docs/design/data/pages.csv": "a257bd31d277462ea69da72cd5312937e46149d8e3c7c11f63cc0273bcb40516",
    "docs/design/qa/acceptance.csv": "702ed8fd1ddcb000b0a36d42f7bd313789b1e0cec78ab39bc147d060ae43a08c",
    "docs/design/qa/journeys.csv": "c9df8e805528ddd84d89b352457f21d1c0f21e3cf5d2ecfa5d42da0a4423b1cf",
}
EXTERNAL = {
    "GitDock-SPEC.md": "04c06c6b0e57a4ce5961f51974c44c22efcdb93233f7eba030c078bc3fc2d2dd",
    "GitDock-V3.pdf": "91d0a56aae8de12a9183c836c7cb328fa3649bc7a817ee3e0a5074344e3f1fb6",
}
PLATFORMS = ("windows-x64", "linux-x64", "macos-arm64")
LEVELS = {"unimplemented", "partial", "fixture-only", "verified"}
LEDGER = "docs/v3-release/ledger.json"


class GateError(ValueError):
    pass


def require(condition, reason):
    if not condition:
        raise GateError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def canonical(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode()


def file_sha(path):
    with path.open("rb") as source:
        digest = hashlib.sha256()
        for chunk in iter(lambda: source.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def exact_ids(prefix, end, width):
    return {f"{prefix}-{i:0{width}d}" for i in range(1, end + 1)}


def design(root):
    tables = []
    for name, digest in REFERENCE.items():
        path = root / name
        require(file_sha(path) == digest, f"reference changed: {name}")
        with path.open(encoding="utf-8-sig", newline="") as source:
            tables.append(list(csv.DictReader(source)))
    pages, tests, flows = tables
    pids = exact_ids("GD", 235, 3)
    tids = {f"{p}-{c}" for p in pids for c in "ABC"}
    fids = exact_ids("FLOW", 15, 2)
    out = {}
    for kind, rows, key, expected in (
        ("page", pages, "编号", pids), ("test", tests, "用例编号", tids),
        ("flow", flows, "场景 ID", fids),
    ):
        require(len(rows) == len(expected) and {r[key] for r in rows} == expected,
                f"{kind}: missing/duplicate source identifier")
        for row in rows:
            identifier = row[key]
            if kind == "test":
                require(row["界面编号"] == identifier.rsplit("-", 1)[0], f"{identifier}: wrong page")
            if kind == "flow":
                refs = re.findall(r"GD-\d{3}", row["涉及界面"])
                require(refs and set(refs) <= pids, f"{identifier}: invalid flow reference")
            out[identifier] = {"kind": kind, "reference": row, "reference_sha256": sha(canonical(row))}
    require({int(p["模块编号"]) for p in pages} == set(range(1, 22)), "bad module IDs")
    return out


def load_ledger(root):
    refs = design(root)
    ledger = json.loads((root / LEDGER).read_text(encoding="utf-8"))
    require(ledger["baseline"] == BASE and ledger["external_reference"] == EXTERNAL, "ledger baseline mismatch")
    rows = ledger["items"]
    require(ledger.get("columns") == ["kind", "reference_sha256", "level", "gap_key", "source_evidence"],
            "unexpected ledger schema")
    require(set(rows) == set(refs), "ledger omits or adds IDs")
    gaps = ledger["gaps"]
    require(isinstance(gaps, dict) and gaps and all(isinstance(v, str) and v.strip() for v in gaps.values()),
            "invalid gap glossary")
    items = {}
    for key, row in rows.items():
        require(isinstance(row, list) and len(row) == 5, f"{key}: malformed compact row")
        kind, digest, level, gap_key, evidence = row
        require(kind == refs[key]["kind"] and digest == refs[key]["reference_sha256"],
                f"{key}: changed source row")
        require(level in LEVELS and isinstance(gap_key, str) and gap_key in gaps,
                f"{key}: missing evidence level/gap")
        require(isinstance(evidence, list), f"{key}: invalid source evidence list")
        if level in ("partial", "fixture-only"):
            require(evidence, f"{key}: partial status has no code evidence")
        for path in evidence:
            require(isinstance(path, str) and not Path(path).is_absolute() and
                    root.resolve() in (root / path).resolve().parents and (root / path).is_file(),
                    f"{key}: source evidence path missing or escaped: {path}")
        # Only the digest is stored; all original fields (including the physical
        # PDF page and original image identity) come from the pinned CSVs.
        items[key] = {**refs[key], "level": level, "gap": gaps[gap_key], "source_evidence": evidence}
    return items


def safe_file(root, rel):
    require(isinstance(rel, str) and rel and not Path(rel).is_absolute(), "artifact path is not relative")
    target = (root / rel).resolve()
    require(root.resolve() in target.parents and target.is_file(), f"missing or escaped artifact: {rel}")
    return target


def validate_artifact(root, entry, used, kind):
    require(isinstance(entry, dict), f"missing {kind} artifact")
    target = safe_file(root, entry.get("path"))
    digest = file_sha(target)
    require(digest == entry.get("sha256") and target.stat().st_size > 0, f"bad {kind} hash: {target}")
    require((kind, digest) not in used, f"reused {kind} bytes: {target}")
    used.add((kind, digest))
    return target, digest


# These checks bind the real signed package, the native runner's recorded
# install/upgrade/uninstall and signature checks, and the independent review
# to the same candidate. The trusted external manifest digest remains the
# authority; this offline program is not a substitute for native signature
# validation or a trusted reviewer's inspection of the original CI run.
SIGNATURE_SCHEMES = {
    "windows-x64": "authenticode",
    "linux-x64": "detached-openpgp",
    "macos-arm64": "codesign-notarized",
}
NATIVE_CHECKS = {
    "installation", "launch", "upgrade", "uninstallation",
    "signature", "architecture", "runtime_dependencies",
}


def native_provenance(root, platform, run, candidate, used):
    prefix = f"{platform}: "
    require(run.get("candidate") == candidate and run.get("native_installed") is True,
            prefix + "missing installed candidate provenance")
    for field in ("run_id", "job_id", "runner_id"):
        require(isinstance(run.get(field), str) and run[field].strip(),
                prefix + f"missing {field}")
    pkg, package_sha = validate_artifact(root, run.get("package"), used, "package")
    require(run.get("package_sha256") == package_sha, prefix + "package hash mismatch")
    identity = {
        "candidate": candidate, "platform": platform,
        "run_id": run["run_id"], "job_id": run["job_id"],
        "runner_id": run["runner_id"], "package_sha256": package_sha,
    }
    native, _ = validate_artifact(root, run.get("native_report"), used, "native report")
    raw = json.loads(native.read_text(encoding="utf-8"))
    require(all(raw.get(k) == v for k, v in identity.items()), prefix + "native report identity mismatch")
    checks = raw.get("checks")
    require(isinstance(checks, dict) and set(checks) == NATIVE_CHECKS,
            prefix + "native lifecycle checks incomplete")
    for check, observation in checks.items():
        require(isinstance(observation, dict) and observation.get("result") == "pass"
                and isinstance(observation.get("observed"), str) and observation["observed"].strip(),
                prefix + f"native {check} not passed")
        validate_artifact(root, observation.get("log"), used, "native check log")
    signature = checks["signature"]
    require(signature.get("scheme") == SIGNATURE_SCHEMES[platform]
            and isinstance(signature.get("signer"), str) and signature["signer"].strip(),
            prefix + "missing valid platform signature identity")
    if platform == "linux-x64":
        validate_artifact(root, signature.get("detached_signature"), used, "detached package signature")
    if platform == "macos-arm64":
        require(signature.get("notarized") is True and signature.get("staple_verified") is True,
                prefix + "missing notarized and stapled package")
    review, _ = validate_artifact(root, run.get("independent_review"), used, "independent review")
    review_raw = json.loads(review.read_text(encoding="utf-8"))
    require(all(review_raw.get(k) == v for k, v in identity.items()) and review_raw.get("result") == "pass"
            and isinstance(review_raw.get("reviewer"), str) and review_raw["reviewer"].strip()
            and review_raw.get("source_run_verified") is True
            and review_raw.get("package_signature_verified") is True,
            prefix + "independent native result review missing")
    return identity


def verify(root, refs_dir, evidence, attested_sha, candidate):
    items = load_ledger(root)
    require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", candidate or ""), "specific candidate SHA required")
    for name, digest in EXTERNAL.items():
        require(file_sha(refs_dir / name) == digest, f"external reference changed: {name}")
    require(re.fullmatch(r"[0-9a-f]{64}", attested_sha or "") and file_sha(evidence) == attested_sha,
            "independently attested evidence manifest digest required")
    bundle = json.loads(evidence.read_text(encoding="utf-8"))
    require(bundle.get("candidate") == candidate, "manifest candidate mismatch")
    platforms = bundle.get("platforms", {})
    require(set(platforms) == set(PLATFORMS), "native platform evidence incomplete")
    used = set()
    originals = {x["reference"]["原图 SHA256"] for x in items.values() if x["kind"] == "page"}
    for platform, run in platforms.items():
        identity = native_provenance(evidence.parent, platform, run, candidate, used)
        results = run.get("results", {})
        require(set(results) == set(items), f"{platform}: incomplete or unknown coverage")
        for key, item in items.items():
            prefix = f"{platform}/{key}"
            entry = results[key]
            require(entry.get("reference_sha256") == item["reference_sha256"], f"{prefix}: wrong exact test")
            require(entry.get("result") == "pass" and entry.get("fixture_only") is False, f"{prefix}: not production pass")
            log, _ = validate_artifact(evidence.parent, entry.get("observations"), used, "observations")
            raw = json.loads(log.read_text(encoding="utf-8"))
            require(all(raw.get(k) == v for k, v in {
                **identity, "id": key,
                "reference_sha256": item["reference_sha256"], "result": "pass",
            }.items()), f"{prefix}: observation identity mismatch")
            require(isinstance(raw.get("assertions"), list) and raw["assertions"] and all(
                isinstance(a, dict) and isinstance(a.get("expected"), str) and a["expected"].strip()
                and isinstance(a.get("actual"), str) and a["actual"].strip() and a.get("pass") is True
                for a in raw["assertions"]), f"{prefix}: missing actual assertions")
            require(isinstance(raw.get("side_effects"), dict) and
                    all(k in raw["side_effects"] for k in ("before", "after", "expected", "observed")),
                    f"{prefix}: no side-effect record")
            if item["kind"] == "page":
                screenshot, digest = validate_artifact(evidence.parent, entry.get("screenshot"), used, "screenshot")
                require(digest not in originals, f"{prefix}: design screenshot used as runtime evidence")
                with screenshot.open("rb") as source:
                    head = source.read(24)
                require(len(head) == 24 and head[:16] == b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
                        and min(struct.unpack(">II", head[16:24])) >= 480, f"{prefix}: invalid screenshot")
                require(raw.get("visual_reference_page") == item["reference"]["图册物理页"]
                        and raw.get("visual_review") == "pass", f"{prefix}: missing V3 visual review")
    return len(items)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-ledger", action="store_true", help="validate coverage only; not release approval")
    parser.add_argument("--references", type=Path)
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--attested-sha256")
    parser.add_argument("--candidate")
    args = parser.parse_args()
    try:
        items = load_ledger(ROOT)
        if args.check_ledger:
            from collections import Counter
            print("Ledger valid:", dict(Counter((x["kind"], x["level"]) for x in items.values())))
            print("Coverage accounting only; release NOT approved.")
            return 0
        require(all((args.references, args.evidence, args.attested_sha256, args.candidate)),
                "release blocked: original references and independently attested exact candidate native evidence required")
        count = verify(ROOT, args.references, args.evidence, args.attested_sha256, args.candidate)
        print(f"V3 gate passed: {count} IDs × {len(PLATFORMS)} platforms; {args.candidate}")
        return 0
    except (GateError, OSError, KeyError, TypeError, ValueError) as error:
        print(f"V3 gate blocked: {error}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
