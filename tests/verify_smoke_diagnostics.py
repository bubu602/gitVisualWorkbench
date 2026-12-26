"""Regression for CI diagnostics; no installer or real repository accessed."""
import tempfile
from pathlib import Path
from package_smoke import app_failure_message, diagnostic_tail

with tempfile.TemporaryDirectory(prefix="gitdock-smoke-diagnostic-") as temp:
    root = Path(temp)
    report, log = root / "report.json", root / "app.log"
    # U+9010 (UTF-8 includes 0x90) triggers Windows CP1252 decoding failure.
    report.write_bytes('{"passed":false,"reason":"逐步读取失败"}'.encode("utf-8"))
    log.write_bytes(b"\x90\xff" + "阶段失败".encode("utf-8"))
    msg = app_failure_message(1, report, log)
    assert "returned 1" in msg and "逐步读取失败" in msg and "阶段失败" in msg
    assert "\ufffd" in msg
    report.unlink()
    assert "returned 1" in app_failure_message(1, report, log)
    assert "unavailable" in diagnostic_tail(report)
    log.write_bytes(b"a" * 20_000 + b"last marker")
    tail = diagnostic_tail(log, 100)
    assert tail.startswith("[truncated]") and tail.endswith("last marker")
    assert len(tail) <= 112
print("smoke diagnostics: UTF-8, invalid bytes, missing file, bounded tail passed")
