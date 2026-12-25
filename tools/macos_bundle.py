"""Complete/audit third-party Mach-O dependencies after Qt deployment (preview only)."""
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

MAGICS = {bytes.fromhex(x) for x in ("feedface", "cefaedfe", "feedfacf", "cffaedfe", "cafebabe", "bebafeca", "cafebabf", "bfbafeca")}
SYSTEM = ("/usr/lib/", "/System/Library/")
BREW = ("/opt/homebrew/", "/usr/local/")

def run(*args):
    return subprocess.check_output(args, text=True, stderr=subprocess.STDOUT)

def macho(path):
    if not path.is_file() or path.is_symlink():
        return False
    with path.open("rb") as stream:
        return stream.read(4) in MAGICS

def dependencies(path):
    return re.findall(r"^\s+(.+?) \(compatibility version [^\n]*\)", run("otool", "-L", str(path)), re.M)

def rpaths(path):
    return re.findall(r"^\s*path (.+?) \(offset \d+\)", run("otool", "-l", str(path)), re.M)

def complete(bundle):
    bundle = bundle.resolve(strict=True)
    frameworks = bundle / "Contents/Frameworks"
    frameworks.mkdir(exist_ok=True)
    seen = set()
    while True:
        files = [p for p in bundle.rglob("*") if p not in seen and macho(p)]
        if not files:
            break
        for path in files:
            seen.add(path)
            # otool -L includes a dylib's own install ID; relocate it as well.
            if path.suffix == ".dylib":
                ids = run("otool", "-D", str(path)).splitlines()[1:]
                for dylib_id in ids:
                    dylib_id = dylib_id.strip()
                    if dylib_id.startswith(BREW):
                        run("install_name_tool", "-id", "@rpath/" + path.name, str(path))
                        break
            for dep in set(dependencies(path)):
                if not dep.startswith("/") or dep.startswith(SYSTEM):
                    continue
                if not dep.startswith(BREW):
                    raise RuntimeError(f"unexpected non-system dependency in {path.name}: {dep}")
                source = Path(dep)
                target = frameworks / source.name
                if not target.exists():
                    shutil.copy2(source.resolve(strict=True), target)
                    target.chmod(target.stat().st_mode | 0o200)
                    run("install_name_tool", "-id", "@rpath/" + target.name, str(target))
                # Existing deployed copy may already have a rewritten install name.
                rel = os.path.relpath(target, path.parent).replace(os.sep, "/")
                run("install_name_tool", "-change", dep, "@loader_path/" + rel, str(path))
            # Never keep build-machine absolute search paths.
            for rpath in set(rpaths(path)):
                if rpath.startswith("/") and not rpath.startswith(SYSTEM):
                    run("install_name_tool", "-delete_rpath", rpath, str(path))
    for path in seen:
        bad = [d for d in dependencies(path) if d.startswith("/") and not d.startswith(SYSTEM)]
        if bad:
            raise RuntimeError(f"external runtime dependency in {path.name}: {bad}")
    # Ad-hoc signing only ensures loader consistency after Mach-O relocation.
    # This is not Developer ID signing/notarization.
    run("codesign", "--force", "--deep", "--sign", "-", str(bundle))
    run("codesign", "--verify", "--deep", "--strict", str(bundle))
    print(f"Audited {len(seen)} Mach-O files; no absolute non-system links.")

if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: macos_bundle.py GitDock.app")
    complete(Path(sys.argv[1]))
