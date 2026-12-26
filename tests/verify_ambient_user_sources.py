"""Probe Git's user configuration and attribute sources in disposable fixtures."""

import os
from pathlib import Path
import subprocess
import tempfile

from verify_staged_isolation import file_snapshot


def verify(object_format):
    with tempfile.TemporaryDirectory(prefix="gitdock-user-sources-") as temporary:
        root = Path(temporary)
        source = root / "source"
        home = root / "home"
        xdg = home / ".config"
        global_config = home / ".gitconfig"
        xdg_config = xdg / "git/config"
        default_attrs = xdg / "git/attributes"
        included = home / "included"
        system_config = root / "system-config"
        source.mkdir()
        default_attrs.parent.mkdir(parents=True)

        # Git for this probe only sees fixture homes. The system config is
        # disabled except when explicitly pointed at a fixture file below.
        environment = {
            key: value for key, value in os.environ.items()
            if not key.upper().startswith("GIT_")
        }
        environment.update(
            {
                "HOME": str(home),
                "XDG_CONFIG_HOME": str(xdg),
                "LC_ALL": "C",
                "GIT_CONFIG_NOSYSTEM": "1",
                "GIT_ATTR_NOSYSTEM": "1",
                "GIT_OPTIONAL_LOCKS": "0",
                "GIT_TERMINAL_PROMPT": "0",
                "GIT_ALLOW_PROTOCOL": "",
            }
        )

        def git(*args, overrides=None, check=True):
            return subprocess.run(
                ["git", "--no-pager", "-c", "core.fsmonitor=false", *args],
                cwd=source,
                env=environment | (overrides or {}),
                capture_output=True,
                check=check,
                timeout=10,
            )

        def read(*args, **kwargs):
            before = file_snapshot(root)
            result = git(*args, **kwargs)
            assert file_snapshot(root) == before, args
            return result

        git("init", "-q", "--template=", "-b", "main", f"--object-format={object_format}")
        key = "fixture.txt"
        attr_query = ("check-attr", "-z", "text", "--", key)
        unspecified = b"fixture.txt\0text\0unspecified\0"
        declared = b"fixture.txt\0text\0set\0"
        assert read(*attr_query).stdout == unspecified
        assert set(read("var", "GIT_CONFIG_GLOBAL").stdout.splitlines()) == {
            os.fsencode(global_config), os.fsencode(xdg_config)
        }
        assert read("var", "GIT_ATTR_GLOBAL").stdout.strip() == os.fsencode(default_attrs)

        default_attrs.write_bytes(b"*.txt text\n")
        assert read(*attr_query).stdout == declared
        assert read("-c", f"core.attributesFile={os.devnull}", *attr_query).stdout == unspecified
        default_attrs.unlink()

        # The global path query itself follows include directives. Only
        # fixture includes are evaluated here, including this malformed file.
        global_config.write_bytes(b"[include]\npath = included\n")
        included.write_bytes(b"[bad\n")
        for variable in ("GIT_CONFIG_GLOBAL", "GIT_ATTR_GLOBAL"):
            failed = read("var", variable, check=False)
            assert failed.returncode != 0 and not failed.stdout
            assert b"bad config line" in failed.stderr and b"included" in failed.stderr
        (home / "selected-attributes").write_bytes(b"*.txt text\n")
        included.write_bytes(b"[core]\nattributesFile = ~/selected-attributes\n")
        assert read("var", "GIT_ATTR_GLOBAL").stdout.strip() == os.fsencode(home / "selected-attributes")
        assert read(*attr_query).stdout == declared
        global_config.unlink()
        xdg_config.write_bytes(included.read_bytes())
        assert read(*attr_query).stdout == declared
        xdg_config.unlink()

        # An absent user profile cannot rule out system or command-scope
        # settings. Use only explicit, isolated fixture sources here.
        system_scope = {"GIT_CONFIG_NOSYSTEM": "0", "GIT_CONFIG_SYSTEM": str(system_config)}
        system_config.write_bytes(included.read_bytes())
        assert read(*attr_query, overrides=system_scope).stdout == declared
        assert read("var", "GIT_CONFIG_SYSTEM", overrides=system_scope).stdout.strip() == os.fsencode(system_config)
        system_config.write_bytes(b"[bad\n")
        failed = read("var", "GIT_CONFIG_SYSTEM", overrides=system_scope, check=False)
        assert failed.returncode != 0 and not failed.stdout
        assert b"bad config line" in failed.stderr and b"system-config" in failed.stderr
        assert read(*attr_query, overrides={
            "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "core.attributesFile",
            "GIT_CONFIG_VALUE_0": str(home / "selected-attributes"),
        }).stdout == declared
        assert read(*attr_query).stdout == unspecified
        print(f"PASS {object_format}: default user sources, include lookup, XDG, "
              "system/command overrides and fixture byte/mtime stability")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
