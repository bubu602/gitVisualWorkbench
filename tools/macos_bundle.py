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

def brew_lib_roots():
    # Only search the installed protobuf formula and its declared installed dependencies.
    # Do not copy arbitrary dylibs merely because a matching basename exists somewhere.
    formulas = ["protobuf", *run("brew", "deps", "--installed", "protobuf").splitlines()]
    roots = set()
    for formula in formulas:
        root = Path(run("brew", "--prefix", formula.strip()).strip()) / "lib"
        if root.is_dir():
            roots.add(root.resolve())
    return roots

def find_missing_dylib(name, roots):
    if Path(name).name != name or not name.endswith(".dylib"):
        raise RuntimeError(f"not an eligible third-party dylib: {name}")
    candidates = {(root / name).resolve() for root in roots if (root / name).is_file()}
    if len(candidates) != 1:
        raise RuntimeError(f"missing or ambiguous third-party dylib {name}: {sorted(map(str,candidates))}")
    return next(iter(candidates))

def complete(bundle):
    bundle = bundle.resolve(strict=True)
    frameworks = bundle / "Contents/Frameworks"
    executable_dir = bundle / "Contents/MacOS"
    frameworks.mkdir(exist_ok=True)
    roots = brew_lib_roots()
    seen = set()

    def ensure_dylib(source, target):
        # Copy only the exact referenced ABI filename; then visit its own dependency closure.
        if not target.exists():
            shutil.copy2(source.resolve(strict=True), target)
            target.chmod(target.stat().st_mode | 0o200)
            run("install_name_tool", "-id", "@rpath/" + target.name, str(target))
        return target

    def inside_exists(candidate, dep):
        if not candidate.exists() or not candidate.resolve().is_relative_to(bundle):
            raise RuntimeError(f"unresolved or external bundle link: {dep}")

    while True:
        files = [p for p in bundle.rglob("*") if p not in seen and macho(p)]
        if not files:
            break
        for path in files:
            seen.add(path)
            # otool -L includes a dylib's install ID; normalize Homebrew IDs separately.
            if path.suffix == ".dylib":
                ids = run("otool", "-D", str(path)).splitlines()[1:]
                for dylib_id in ids:
                    if dylib_id.strip().startswith(BREW):
                        run("install_name_tool", "-id", "@rpath/" + path.name, str(path))
                        break
            for dep in set(dependencies(path)):
                if dep.startswith(SYSTEM):
                    continue
                if dep.startswith("@loader_path/"):
                    inside_exists(path.parent / dep.removeprefix("@loader_path/"), dep)
                    continue
                if dep.startswith("@executable_path/"):
                    inside_exists(executable_dir / dep.removeprefix("@executable_path/"), dep)
                    continue
                if dep.startswith("@rpath/"):
                    relative = dep.removeprefix("@rpath/")
                    target = frameworks / relative
                    if not target.exists():
                        # macdeployqt can rewrite a transitive dependency to @rpath without
                        # actually copying it (e.g. protobuf's libutf8_validity).
                        target = ensure_dylib(find_missing_dylib(relative, roots), target)
                    inside_exists(target, dep)
                    # Use an explicit bundle-relative reference for bare third-party dylibs.
                    # Framework paths retain the standard Qt @rpath layout.
                    if "/" in relative or target.resolve()==path.resolve():
                        continue
                elif dep.startswith(BREW):
                    source = Path(dep)
                    target = ensure_dylib(source, frameworks / source.name)
                    inside_exists(target, dep)
                else:
                    raise RuntimeError(f"unexpected non-system dependency in {path.name}: {dep}")
                rel = os.path.relpath(target, path.parent).replace(os.sep, "/")
                if target.resolve()!=path.resolve():
                    run("install_name_tool", "-change", dep, "@loader_path/" + rel, str(path))
            # Never keep build-machine absolute search paths.
            for rpath in set(rpaths(path)):
                if rpath.startswith("/") and not rpath.startswith(SYSTEM):
                    run("install_name_tool", "-delete_rpath", rpath, str(path))
    # Audit @rpath as well as absolute references; a rewritten name is not proof of deployment.
    for path in seen:
        for dep in dependencies(path):
            if dep.startswith(SYSTEM):
                continue
            if dep.startswith("@loader_path/"):
                candidate = path.parent / dep.removeprefix("@loader_path/")
            elif dep.startswith("@executable_path/"):
                candidate = executable_dir / dep.removeprefix("@executable_path/")
            elif dep.startswith("@rpath/"):
                candidate = frameworks / dep.removeprefix("@rpath/")
            else:
                raise RuntimeError(f"external runtime dependency in {path.name}: {dep}")
            inside_exists(candidate, dep)
    # Ad-hoc signing only ensures loader consistency after Mach-O relocation.
    # This is not Developer ID signing/notarization.
    run("codesign", "--force", "--deep", "--sign", "-", str(bundle))
    run("codesign", "--verify", "--deep", "--strict", str(bundle))
    print(f"Audited {len(seen)} Mach-O files; bundle dependency closure resolved.")

if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: macos_bundle.py GitDock.app")
    complete(Path(sys.argv[1]))
