"""Verify one existing native candidate installer without signing or releasing it.

A successful run records actual native signature verification with an explicit
independently approved signer. It is NOT formal V3 approval or an independently
attested manifest. Never use generated test signer identities for release.
"""
import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import tempfile
from pathlib import Path


class SignatureError(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise SignatureError(message)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def direct_file(path):
    require(path.is_absolute() and path.is_file() and not path.is_symlink()
            and path.resolve(strict=True) == path, "Select an absolute canonical regular file")
    return path


def tool(name):
    path = shutil.which(name)
    require(path is not None, f"Required native validation tool missing: {name}")
    return str(Path(path).resolve(strict=True))


def run(args, log, *, env=None, timeout=120):
    result = subprocess.run([str(x) for x in args], capture_output=True,
                            text=True, encoding="utf-8", errors="replace",
                            timeout=timeout, env=env)
    log.append({"command": Path(args[0]).name, "exit_code": result.returncode,
                "stdout": result.stdout, "stderr": result.stderr})
    require(result.returncode == 0, f"Native signature verification failed: {Path(args[0]).name}")
    return result.stdout, result.stderr


def verify_linux(package, signature, keyring, expected, log):
    require(re.fullmatch(r"[0-9A-F]{40,64}", expected) and len(expected) in (40, 64),
            "Approved OpenPGP primary fingerprint required")
    require(signature is not None and keyring is not None,
            "Explicit detached signature and independently approved keyring required")
    direct_file(signature)
    direct_file(keyring)
    with tempfile.TemporaryDirectory(prefix="gitdock-gpgv-") as home:
        out, _ = run([tool("gpgv"), "--homedir", home, "--keyring", keyring,
                      "--status-fd", "1", signature, package], log)
    signer, signing_key = verified_openpgp_identity(out, expected)
    package_fields, _ = run([tool("dpkg-deb"), "--field", package, "Package", "Architecture"], log)
    fields = dict(line.split(": ", 1) for line in package_fields.splitlines() if ": " in line)
    require(fields.get("Package") == "gitdock" and fields.get("Architecture") == "amd64",
            "Verified signature is not for the intended production-identity amd64 Debian package")
    return {"scheme": "detached-openpgp", "signer": signer,
            "actual_signing_key": signing_key, "detached_signature_sha256": digest(signature)}


def verified_openpgp_identity(out, expected):
    records = [line.removeprefix("[GNUPG:] ").split() for line in out.splitlines()
               if line.startswith("[GNUPG:] ")]
    valid = [r for r in records if r and r[0] == "VALIDSIG"]
    refused = {"BADSIG", "ERRSIG", "EXPSIG", "EXPKEYSIG", "REVKEYSIG", "NO_PUBKEY"}
    require(len(valid) == 1 and not any(r and r[0] in refused for r in records),
            "Exactly one valid non-revoked/non-expired approved signature required")
    v = valid[0]
    require(len(v) >= 11 and re.fullmatch(r"[0-9A-F]{40,64}", v[1]),
            "Missing GnuPG verified signer fingerprint")
    primary = v[-1] if re.fullmatch(r"[0-9A-F]{40,64}", v[-1]) else v[1]
    require(primary == expected, "The actual primary signing key is not the approved fingerprint")
    return primary, v[1]


def verify_windows(package, signtool, expected, log):
    require(re.fullmatch(r"[0-9A-F]{64}", expected),
            "Approved certificate SHA256 fingerprint required")
    native = direct_file(signtool) if signtool else tool("signtool")
    run([native, "verify", "/pa", "/all", "/tw", package], log)
    # No package path is embedded into PowerShell source.
    ps = """
$s = Get-AuthenticodeSignature -LiteralPath $env:GITDOCK_VERIFY_PACKAGE
if ($null -eq $s.SignerCertificate) { exit 2 }
$hash = $s.SignerCertificate.GetCertHash([System.Security.Cryptography.HashAlgorithmName]::SHA256)
$hex = [System.BitConverter]::ToString($hash).Replace('-','')
@{ status = $s.Status.ToString(); fingerprint = $hex; timestamp = ($null -ne $s.TimeStamperCertificate) } | ConvertTo-Json -Compress
"""
    env = dict(os.environ, GITDOCK_VERIFY_PACKAGE=str(package))
    out, _ = run([tool("pwsh"), "-NoProfile", "-NonInteractive", "-Command", ps], log, env=env)
    actual = json.loads(out)
    require(actual.get("status") == "Valid" and actual.get("timestamp") is True
            and actual.get("fingerprint") == expected,
            "Authenticode signature, trusted timestamp or approved certificate fingerprint mismatch")
    return {"scheme": "authenticode", "signer": expected, "timestamp_verified": True}


def verified_team(path, expected, log, *, deep=False):
    args = [tool("codesign"), "--verify", "--strict", "--verbose=2"]
    if deep:
        args.append("--deep")
    run([*args, path], log)
    out, err = run([tool("codesign"), "-d", "--verbose=4", path], log)
    matches = re.findall(r"^TeamIdentifier=([A-Z0-9]+)$", out + "\n" + err, re.M)
    require(matches == [expected], "The actual code signing Team ID does not match the approved identity")


def verify_macos(package, expected, log):
    require(re.fullmatch(r"[A-Z0-9]{10}", expected), "Approved Developer ID Team ID required")
    verified_team(package, expected, log)
    run([tool("xcrun"), "stapler", "validate", package], log)
    run([tool("spctl"), "--assess", "--type", "open", "--context", "context:primary-signature",
         "--verbose=2", package], log)
    # Read-only, no auto-open; verify the actual application within this exact
    # image. Do not recursively delete a mounted or uncertain directory.
    mount = Path(tempfile.mkdtemp(prefix="gitdock-dmg-verify-"))
    attached = False
    try:
        run([tool("hdiutil"), "attach", "-readonly", "-nobrowse", "-noautoopen",
             "-mountpoint", mount, package], log)
        attached = True
        app = mount / "GitDock.app"
        require(app.is_dir() and not app.is_symlink(), "Exact mounted GitDock.app missing")
        verified_team(app, expected, log, deep=True)
        run([tool("spctl"), "--assess", "--type", "execute", "--verbose=2", app], log)
    finally:
        if attached:
            run([tool("hdiutil"), "detach", mount], log)
        try:
            mount.rmdir()
        except OSError as e:
            raise SignatureError("Mount directory still exists; inspect and detach manually, never auto-delete it") from e
    return {"scheme": "codesign-notarized", "signer": expected,
            "notarized": True, "staple_verified": True}


def verify(package, expected, *, signature=None, keyring=None, signtool=None, log):
    package = direct_file(package)
    system, machine = platform.system(), platform.machine().lower()
    suffix = {"Linux": ".deb", "Windows": ".exe", "Darwin": ".dmg"}.get(system)
    require(suffix is not None and package.suffix.lower() == suffix,
            "Select the installer for this native platform")
    require(machine in (("arm64", "aarch64") if system == "Darwin" else ("amd64", "x86_64")),
            "Native formal target architecture mismatch")
    require(package.stat().st_size > 0, "Empty package")
    before = digest(package)
    if system == "Linux":
        actual = verify_linux(package, signature, keyring, expected.upper(), log)
    elif system == "Windows":
        actual = verify_windows(package, signtool, expected.upper(), log)
    else:
        actual = verify_macos(package, expected.upper(), log)
    require(digest(package) == before, "Package bytes changed during native verification")
    return {"schema": "gitdock-native-signature-verification-v1",
            "candidate_package_sha256": before, "platform": system, "architecture": machine,
            "result": "pass", "formal_release_approved": False, **actual,
            "native_observations": log}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", type=Path, required=True)
    parser.add_argument("--expected-signer", required=True)
    parser.add_argument("--signature", type=Path)
    parser.add_argument("--keyring", type=Path)
    parser.add_argument("--signtool", type=Path)
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()
    log = []
    try:
        # Never overwrite a user's previous signature audit.
        require(args.report.is_absolute() and not args.report.exists() and not args.report.is_symlink(),
                "Select a new absolute signature report path")
        result = verify(args.package, args.expected_signer, signature=args.signature,
                        keyring=args.keyring, signtool=args.signtool, log=log)
        with args.report.open("x", encoding="utf-8") as f:
            json.dump(result, f, indent=2)
        print("Native signature verified; formal release approval remains separate.")
        return 0
    except (SignatureError, OSError, subprocess.SubprocessError, ValueError) as error:
        print(f"Native signature verification refused: {error}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
