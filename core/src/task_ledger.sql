-- P0-03 SQLite contract. Applied only to an independently owned private DB.
-- Runtime must set foreign_keys=ON, trusted_schema=OFF, synchronous=EXTRA,
-- rollback journal mode DELETE, bounded busy timeout and database page count.
-- Never store Git commands, paths, URLs, tokens, file content or raw output.
PRAGMA application_id = 1195656241; -- GD01
PRAGMA user_version = 1;

CREATE TABLE task (
    id INTEGER PRIMARY KEY,
    plan_key TEXT NOT NULL UNIQUE CHECK(length(plan_key) = 64 AND plan_key NOT GLOB '*[^0-9a-f]*'),
    dedup_key TEXT NOT NULL UNIQUE CHECK(length(dedup_key) = 64 AND dedup_key NOT GLOB '*[^0-9a-f]*'),
    fingerprint TEXT NOT NULL CHECK(length(fingerprint) = 64 AND fingerprint NOT GLOB '*[^0-9a-f]*'),
    repository_key TEXT NOT NULL CHECK(length(repository_key) = 64 AND repository_key NOT GLOB '*[^0-9a-f]*'),
    intent TEXT NOT NULL CHECK(intent IN ('stage','unstage','commit','branch','checkout','merge','rebase','reset','push')),
    resource_count INTEGER NOT NULL CHECK(resource_count BETWEEN 1 AND 8),
    state TEXT NOT NULL CHECK(state IN ('queued','running','cancel_requested','paused','partial','unknown','completed','failed','canceled','abandoned')),
    sequence INTEGER NOT NULL CHECK(sequence BETWEEN 1 AND 16),
    evidence TEXT CHECK(evidence IS NULL OR (length(evidence) = 64 AND evidence NOT GLOB '*[^0-9a-f]*')),
    CHECK(state NOT IN ('completed','failed','canceled','paused','partial') OR evidence IS NOT NULL)
) STRICT;

CREATE TABLE task_resource (
    task_id INTEGER NOT NULL REFERENCES task(id) ON DELETE RESTRICT,
    resource_key TEXT NOT NULL CHECK(length(resource_key) = 64 AND resource_key NOT GLOB '*[^0-9a-f]*'),
    PRIMARY KEY(task_id, resource_key)
) STRICT, WITHOUT ROWID;

CREATE TABLE reservation (
    resource_key TEXT PRIMARY KEY,
    task_id INTEGER NOT NULL,
    FOREIGN KEY(task_id, resource_key) REFERENCES task_resource(task_id, resource_key) ON DELETE RESTRICT
) STRICT, WITHOUT ROWID;

CREATE INDEX reservation_task ON reservation(task_id);

CREATE TABLE task_event (
    task_id INTEGER NOT NULL REFERENCES task(id) ON DELETE RESTRICT,
    sequence INTEGER NOT NULL CHECK(sequence BETWEEN 1 AND 16),
    state TEXT NOT NULL,
    evidence TEXT,
    PRIMARY KEY(task_id, sequence)
) STRICT, WITHOUT ROWID;

-- Every new task is durably queued before a caller can obtain a live ticket.
CREATE TRIGGER task_initial_guard BEFORE INSERT ON task
WHEN new.state != 'queued' OR new.sequence != 1 OR new.evidence IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'invalid_initial_task'); END;

CREATE TRIGGER task_initial_event AFTER INSERT ON task
BEGIN INSERT INTO task_event(task_id,sequence,state,evidence)
VALUES(new.id,new.sequence,new.state,new.evidence); END;

-- Reject identity change, stale updates, replay and transitions from terminal.
-- In particular paused/unknown/partial NEVER return to queued or running.
CREATE TRIGGER task_transition_guard BEFORE UPDATE ON task
WHEN new.id != old.id OR new.plan_key != old.plan_key OR new.dedup_key != old.dedup_key
    OR new.fingerprint != old.fingerprint OR new.repository_key != old.repository_key
    OR new.intent != old.intent OR new.resource_count != old.resource_count OR new.sequence != old.sequence + 1
    OR NOT (
        (old.state = 'queued' AND new.state IN ('running','abandoned')) OR
        (old.state = 'running' AND new.state IN ('cancel_requested','paused','partial','unknown','completed','failed','canceled')) OR
        (old.state = 'cancel_requested' AND new.state IN ('paused','partial','unknown','completed','failed','canceled')) OR
        (old.state = 'paused' AND new.state IN ('partial','unknown','completed','failed','canceled')) OR
        (old.state = 'partial' AND new.state IN ('completed','failed','canceled')) OR
        (old.state = 'unknown' AND new.state IN ('partial','completed','failed','canceled'))
    )
BEGIN SELECT RAISE(ABORT, 'invalid_task_transition'); END;

CREATE TRIGGER task_transition_event AFTER UPDATE ON task
BEGIN INSERT INTO task_event(task_id,sequence,state,evidence)
VALUES(new.id,new.sequence,new.state,new.evidence); END;

-- Planned resource set becomes immutable once execution is claimed.
CREATE TRIGGER resource_initial_guard BEFORE INSERT ON task_resource
WHEN NOT EXISTS(SELECT 1 FROM task WHERE id=new.task_id AND state='queued')
    OR (SELECT count(*) FROM task_resource WHERE task_id=new.task_id) >=
        (SELECT resource_count FROM task WHERE id=new.task_id)
BEGIN SELECT RAISE(ABORT, 'invalid_task_resource'); END;

CREATE TRIGGER resource_update_guard BEFORE UPDATE ON task_resource
BEGIN SELECT RAISE(ABORT, 'immutable_task_resource'); END;

CREATE TRIGGER resource_delete_guard BEFORE DELETE ON task_resource
BEGIN SELECT RAISE(ABORT, 'immutable_task_resource'); END;

CREATE TRIGGER reservation_initial_guard BEFORE INSERT ON reservation
WHEN NOT EXISTS(SELECT 1 FROM task WHERE id=new.task_id AND state='running')
BEGIN SELECT RAISE(ABORT, 'invalid_reservation_state'); END;

CREATE TRIGGER reservation_update_guard BEFORE UPDATE ON reservation
BEGIN SELECT RAISE(ABORT, 'immutable_reservation'); END;

-- Claim all resources atomically as part of the very same state update.
-- If another task holds even one resource, the UPDATE and event roll back.
CREATE TRIGGER task_claim_resources AFTER UPDATE ON task
WHEN old.state='queued' AND new.state='running'
BEGIN
    SELECT CASE WHEN (SELECT count(*) FROM task_resource WHERE task_id=new.id) != new.resource_count
        THEN RAISE(ABORT, 'incomplete_task_resources') END;
    INSERT INTO reservation(resource_key,task_id)
        SELECT resource_key,task_id FROM task_resource WHERE task_id=new.id ORDER BY resource_key;
END;

-- Unknown/partial/paused/cancel requested cannot release ownership. Only
-- verified terminal transitions may release reservations, in the same txn.
CREATE TRIGGER reservation_release_guard BEFORE DELETE ON reservation
WHEN NOT EXISTS(SELECT 1 FROM task WHERE id=old.task_id AND state IN ('completed','failed','canceled') AND evidence IS NOT NULL)
BEGIN SELECT RAISE(ABORT, 'unverified_reservation_release'); END;

CREATE TRIGGER task_release_resources AFTER UPDATE ON task
WHEN new.state IN ('completed','failed','canceled')
BEGIN DELETE FROM reservation WHERE task_id=new.id; END;

CREATE TRIGGER event_initial_guard BEFORE INSERT ON task_event
WHEN NOT EXISTS(SELECT 1 FROM task WHERE id=new.task_id AND sequence=new.sequence
    AND state=new.state AND evidence IS new.evidence)
BEGIN SELECT RAISE(ABORT, 'invalid_task_event'); END;

-- No retention policy exists yet; fail closed instead of forgetting dedup
-- identities or dropping unresolved tasks during a crash.
CREATE TRIGGER task_delete_guard BEFORE DELETE ON task
BEGIN SELECT RAISE(ABORT, 'task_retention_not_enabled'); END;
CREATE TRIGGER event_update_guard BEFORE UPDATE ON task_event
BEGIN SELECT RAISE(ABORT, 'immutable_task_event'); END;
CREATE TRIGGER event_delete_guard BEFORE DELETE ON task_event
BEGIN SELECT RAISE(ABORT, 'immutable_task_event'); END;
