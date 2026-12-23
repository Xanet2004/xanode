CREATE TABLE project_runs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    task_id TEXT NOT NULL REFERENCES project_tasks(id),
    task_revision INTEGER NOT NULL,
    command TEXT NOT NULL,
    snapshot_digest TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('passed','failed','error')),
    exit_code INTEGER,
    stdout TEXT NOT NULL,
    stderr TEXT NOT NULL,
    truncated INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX project_runs_scope ON project_runs(workspace_id, created_at DESC);
