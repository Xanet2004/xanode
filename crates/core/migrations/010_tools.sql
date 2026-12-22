CREATE TABLE memory_retired_digests (
    scope_id TEXT NOT NULL REFERENCES memory_scopes(id),
    digest TEXT NOT NULL,
    PRIMARY KEY(scope_id,digest)
);
ALTER TABLE devices RENAME TO devices_previous;
CREATE TABLE devices (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    scope TEXT NOT NULL CHECK(scope IN ('client','worker','device_agent')),
    token_hash BLOB NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    revoked_at INTEGER
);
INSERT INTO devices SELECT * FROM devices_previous;
DROP TABLE devices_previous;
CREATE TRIGGER memory_retire_edited AFTER UPDATE OF digest ON memory_items
WHEN OLD.digest<>NEW.digest BEGIN
    INSERT OR IGNORE INTO memory_retired_digests VALUES(OLD.scope_id,OLD.digest);
END;
CREATE TRIGGER memory_retire_deleted BEFORE DELETE ON memory_items BEGIN
    INSERT OR IGNORE INTO memory_retired_digests VALUES(OLD.scope_id,OLD.digest);
END;

CREATE TABLE tool_requests (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    turn_id TEXT NOT NULL REFERENCES turns(id),
    name TEXT NOT NULL,
    arguments TEXT,
    digest TEXT NOT NULL,
    nonce TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('pending','approved','denied','executing','completed','failed','expired','cancelled','unknown')),
    outcome TEXT
);
CREATE INDEX tool_requests_turn ON tool_requests(workspace_id,turn_id);
CREATE TABLE turn_activity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    turn_id TEXT NOT NULL REFERENCES turns(id),
    kind TEXT NOT NULL,
    status TEXT NOT NULL,
    reference TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX turn_activity_turn ON turn_activity(turn_id,id);

CREATE TABLE file_backups (
    id TEXT PRIMARY KEY REFERENCES tool_requests(id),
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    root_id TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    previous_text TEXT,
    after_digest TEXT,
    verified INTEGER NOT NULL DEFAULT 0 CHECK(verified IN (0,1))
);
