ALTER TABLE workspaces ADD COLUMN archived INTEGER NOT NULL DEFAULT 0 CHECK(archived IN (0,1));
INSERT INTO workspaces(id,kind,title) VALUES ('global','global','Global user');
INSERT INTO memory_scopes(id,workspace_id,kind) VALUES ('global-user','global','global');
CREATE TABLE workspace_grants (
    requester_id TEXT NOT NULL REFERENCES workspaces(id),
    target_id TEXT NOT NULL REFERENCES workspaces(id),
    PRIMARY KEY(requester_id,target_id),
    CHECK(requester_id <> target_id)
);
