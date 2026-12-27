-- Derived context is replaceable. Original messages and task revisions stay authoritative.
CREATE TABLE IF NOT EXISTS context_revisions (
    turn_id TEXT NOT NULL REFERENCES turns(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    through_sequence INTEGER NOT NULL,
    evidence TEXT NOT NULL,
    PRIMARY KEY (turn_id,revision)
);
CREATE TABLE IF NOT EXISTS execution_evidence (
    turn_id TEXT NOT NULL REFERENCES turns(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    operation TEXT NOT NULL,
    result TEXT NOT NULL,
    PRIMARY KEY (turn_id,ordinal)
);
