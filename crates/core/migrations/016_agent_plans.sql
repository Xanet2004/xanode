ALTER TABLE project_tasks ADD COLUMN orchestration TEXT;

CREATE TABLE agent_plan_revisions (
    plan_id TEXT NOT NULL REFERENCES project_tasks(id),
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    revision INTEGER NOT NULL,
    kind TEXT NOT NULL,
    step_id TEXT,
    snapshot TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (plan_id, revision)
);
CREATE INDEX agent_plan_revisions_scope ON agent_plan_revisions(workspace_id, plan_id, revision);
