CREATE TABLE project_preferences (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(id),
    icon TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT ''
);
CREATE TABLE project_tasks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    title TEXT NOT NULL,
    plan TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX project_tasks_scope ON project_tasks(workspace_id, updated_at DESC);
CREATE TABLE project_decisions (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    text TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX project_decisions_scope ON project_decisions(workspace_id, created_at DESC);
