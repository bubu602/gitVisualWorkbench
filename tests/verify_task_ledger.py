"""P0-03 SQLite contract feasibility/fault probe, only disposable databases.

This is not the Rust runtime, does not access a Git repository, does not invoke
Git, and never provides an actual Git execution API. The SQL schema is shared
with the future Rust storage adapter. Use actual processes and transactions.
"""
import hashlib
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

SCHEMA = (Path(__file__).resolve().parents[1] / "core/src/task_ledger.sql").read_text()
def key(value):
    return hashlib.sha256(value.encode()).hexdigest()

class Ledger:
    """Probe only. Tickets are connection-local, issued once after durable insert."""
    def __init__(self, path, create=False):
        self.db = sqlite3.connect(path, timeout=.25, isolation_level=None)
        self.db.execute("PRAGMA foreign_keys=ON")
        self.db.execute("PRAGMA trusted_schema=OFF")
        self.db.execute("PRAGMA synchronous=EXTRA")
        assert self.db.execute("PRAGMA journal_mode=DELETE").fetchone()[0] == "delete"
        self.db.execute("PRAGMA max_page_count=4096")
        self.tickets = set()
        if create:
            self.db.executescript("BEGIN IMMEDIATE;\n"+SCHEMA+"\nCOMMIT;")
        assert self.db.execute("PRAGMA application_id").fetchone()[0] == 1195656241
        assert self.db.execute("PRAGMA user_version").fetchone()[0] == 1

    def transaction(self, body):
        self.db.execute("BEGIN IMMEDIATE")
        try:
            answer = body()
            self.db.execute("COMMIT")
            return answer
        except BaseException:
            if self.db.in_transaction:
                self.db.execute("ROLLBACK")
            raise

    def submit(self, plan, dedup, fingerprint, repository, intent, resources):
        resources = tuple(sorted(resources))
        assert 0 < len(resources) <= 8 and len(set(resources)) == len(resources)
        identity = (key(plan), key(dedup), key(fingerprint), key(repository), intent)
        resources = tuple(sorted(map(key, resources)))
        def insert():
            existing = self.db.execute(
                "SELECT id,plan_key,dedup_key,fingerprint,repository_key,intent FROM task WHERE plan_key=? OR dedup_key=?",
                identity[:2]).fetchall()
            if existing:
                assert len(existing) == 1 and tuple(existing[0][1:]) == identity, "conflicting confirmation"
                task = existing[0][0]
                persisted = self.db.execute("SELECT resource_key FROM task_resource WHERE task_id=? ORDER BY resource_key", (task,)).fetchall()
                assert tuple(r[0] for r in persisted) == resources, "conflicting resources"
                return task, False
            assert self.db.execute("SELECT count(*) FROM task").fetchone()[0] < 10_000
            task = self.db.execute("INSERT INTO task(plan_key,dedup_key,fingerprint,repository_key,intent,resource_count,state,sequence) VALUES(?,?,?,?,?,?,'queued',1)", (*identity,len(resources))).lastrowid
            self.db.executemany("INSERT INTO task_resource(task_id,resource_key) VALUES(?,?)", ((task,r) for r in resources))
            return task, True
        task, created = self.transaction(insert)
        # Commit has succeeded. A crash before this line strands a queued task,
        # rather than giving a duplicate caller permission to run it.
        if created:
            self.tickets.add(task)
        return task, created

    def claim(self, task, before_commit=None):
        assert task in self.tickets, "no fresh confirmation ticket"
        self.tickets.remove(task) # consumed even if claim fails or is blocked
        def start():
            rows = self.db.execute("UPDATE task SET state='running',sequence=sequence+1 WHERE id=? AND state='queued'",(task,)).rowcount
            assert rows == 1
            resources = self.db.execute("SELECT resource_key FROM task_resource WHERE task_id=? ORDER BY resource_key",(task,)).fetchall()
            assert resources
            assert self.db.execute("SELECT count(*) FROM reservation WHERE task_id=?", (task,)).fetchone()[0] == len(resources)
            if before_commit:
                before_commit()
        self.transaction(start)
        # Only here could a future transaction hand a one-shot execution
        # capability to a trusted adapter. The probe never starts Git.
        return task

    def record(self, task, state, evidence=None):
        def update():
            assert self.db.execute("UPDATE task SET state=?,sequence=sequence+1,evidence=? WHERE id=?", (state, key(evidence) if evidence else None, task)).rowcount == 1

        self.transaction(update)

    def tasks(self):
        return self.db.execute("SELECT id,state,sequence FROM task ORDER BY id").fetchall()
    def held(self):
        return self.db.execute("SELECT resource_key,task_id FROM reservation ORDER BY resource_key").fetchall()
    def events(self, task):
        return self.db.execute("SELECT sequence,state FROM task_event WHERE task_id=? ORDER BY sequence",(task,)).fetchall()

def must_fail(action, exc=(AssertionError, sqlite3.IntegrityError, sqlite3.OperationalError)):
    try:
        action()
    except exc:
        return
    raise AssertionError("unexpected success")

def submit(l, suffix, resources=("worktree-A",), fingerprint=None, dedup=None):
    return l.submit("plan-"+suffix, dedup or "dedup-"+suffix, fingerprint or "fingerprint-"+suffix, "repo", "stage", resources)

def child(path, point):
    path = path.resolve()
    parent = path.parent
    guard = os.environ.get("GITDOCK_LEDGER_TEST_GUARD", "")
    assert len(guard) == 64 and path.name == "ledger.sqlite"
    assert parent.name.startswith("gitdock-task-ledger-") and parent.parent == Path(tempfile.gettempdir()).resolve()
    assert (parent/"fixture.guard").read_text() == guard
    l = Ledger(path)
    task, created = submit(l, point)
    assert created
    if point == "queued-crash":
        os._exit(71)
    if point == "claim-crash":
        l.claim(task, lambda: os._exit(72))
    if point == "running-crash":
        l.claim(task)
        os._exit(73)
    raise AssertionError(point)

def run():
    with tempfile.TemporaryDirectory(prefix="gitdock-task-ledger-") as td:
        path = Path(td)/"ledger.sqlite"
        guard = os.urandom(32).hex()
        (Path(td)/"fixture.guard").write_text(guard)
        l = Ledger(path, True)
        a, created = submit(l, "a")
        assert created and submit(l, "a") == (a, False)
        must_fail(lambda: submit(l, "a", fingerprint="different"))
        must_fail(lambda: submit(l, "other", dedup="dedup-a"))
        must_fail(lambda: submit(l, "a", resources=("different",)))
        second = Ledger(path)
        assert submit(second, "a") == (a, False)
        must_fail(lambda: second.claim(a))
        assert l.claim(a) == a and len(l.held()) == 1
        must_fail(lambda: l.claim(a))
        # A different task overlapping either of two resources cannot
        # partially reserve the free one; claim rolls back atomically.
        b, _ = submit(second, "b", ("free", "worktree-A"))
        must_fail(lambda: second.claim(b))
        assert len(l.held()) == 1 and l.tasks() == [(a,"running",2),(b,"queued",1)]
        must_fail(lambda: second.claim(b))
        l.record(a, "cancel_requested")
        l.record(a, "unknown")
        assert len(l.held()) == 1
        must_fail(lambda: l.db.execute("DELETE FROM reservation WHERE task_id=?", (a,)))
        must_fail(lambda: l.record(a, "running"))
        must_fail(lambda: l.record(a, "completed"))
        l.record(a, "completed", "observed-repository-and-stopped-process")
        assert not l.held() and l.events(a) == [(1,"queued"),(2,"running"),(3,"cancel_requested"),(4,"unknown"),(5,"completed")]
        must_fail(lambda: l.record(a, "running"))
        must_fail(lambda: l.db.execute("DELETE FROM task WHERE id=?", (a,)))
        assert submit(l, "a") == (a,False)
        c, _ = submit(l, "c")
        l.claim(c)
        l.record(c, "partial", "verified-partial")
        assert len(l.held()) == 1
        must_fail(lambda: l.record(c, "running"))
        l.record(c, "failed", "observed-and-resolved-no-further-writes")
        assert not l.held()
        second.db.close()
        l.db.close()

        # Real process exits before and during commit, and after running has
        # been committed. Each restart sees durable state, never a fresh ticket.
        for point, code, state in (("queued-crash",71,"queued"),("claim-crash",72,"queued"),("running-crash",73,"running")):
            child_result = subprocess.run([sys.executable, __file__, "--child", str(path), point], check=False, env={**os.environ, "GITDOCK_LEDGER_TEST_GUARD": guard})
            assert child_result.returncode == code
            fresh = Ledger(path)
            task, created = submit(fresh, point)
            assert not created and fresh.tasks()[-1][1] == state
            must_fail(lambda: fresh.claim(task))
            if state == "running":
                assert len(fresh.held()) == 1
                # Only an explicitly simulated verification would allow release.
                fresh.record(task, "unknown")
                assert len(fresh.held()) == 1
                fresh.record(task, "completed", "explicit-fixture-reconciliation")
            else:
                assert not fresh.held()
                fresh.record(task, "abandoned")
            assert not fresh.held()
            fresh.db.close()

        # Held SQLite writer lock blocks confirmations, never grants tickets.
        l = Ledger(path)
        contender = Ledger(path)
        l.db.execute("BEGIN IMMEDIATE")
        must_fail(lambda: submit(contender, "locked"))
        assert not contender.tickets
        l.db.execute("ROLLBACK")
        contender.db.close()
        l.db.close()
        # Bound page count, induce SQLITE_FULL instead of relying on host disk
        # exhaustion. A failed insert must never mint an execution ticket.
        tiny = Ledger(Path(td)/"full.sqlite", True)
        pages = tiny.db.execute("PRAGMA page_count").fetchone()[0]
        tiny.db.execute(f"PRAGMA max_page_count={pages}")
        full = False
        for count in range(1000):
            before = tiny.tasks()
            tickets = set(tiny.tickets)
            try:
                submit(tiny, f"full-{count}", tuple(f"resource-{i}" for i in range(8)))
            except sqlite3.OperationalError as exc:
                assert exc.sqlite_errorcode == sqlite3.SQLITE_FULL
                assert tiny.tasks() == before and tiny.tickets == tickets
                assert not tiny.db.in_transaction and not tiny.held()
                assert tiny.db.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
                full = True
                break
        assert full, "failed to inject SQLite page budget exhaustion"
        tiny.db.close()
    print("PASS SQLite task contract: dedup, exact identity, atomic resources, lock contention, actual process-exit crash boundaries, SQLite FULL, no replay")

if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--child":
        child(Path(sys.argv[2]), sys.argv[3])
    elif len(sys.argv) == 1:
        run()
    else:
        raise SystemExit("test-only invocation")
