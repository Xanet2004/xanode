CREATE TABLE workspaces (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    title TEXT NOT NULL
);
INSERT INTO workspaces VALUES ('personal', 'personal', 'Personal');
CREATE TABLE conversations (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    title TEXT NOT NULL,
    profile_id TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE INDEX conversations_scope ON conversations(workspace_id, created_at);
CREATE TABLE messages (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    role TEXT NOT NULL CHECK(role IN ('user','assistant')),
    text TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('partial','committed','cancelled','failed')),
    created_at INTEGER NOT NULL,
    UNIQUE(conversation_id, id)
);
CREATE INDEX messages_conversation ON messages(conversation_id, sequence);
CREATE TABLE turns (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    user_message_id TEXT NOT NULL REFERENCES messages(id),
    assistant_message_id TEXT NOT NULL UNIQUE REFERENCES messages(id),
    profile_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('partial','committed','cancelled','failed')),
    error TEXT,
    retry_of TEXT REFERENCES turns(id),
    UNIQUE(conversation_id, id),
    FOREIGN KEY(conversation_id, user_message_id) REFERENCES messages(conversation_id, id),
    FOREIGN KEY(conversation_id, assistant_message_id) REFERENCES messages(conversation_id, id),
    FOREIGN KEY(conversation_id, retry_of) REFERENCES turns(conversation_id, id)
);
CREATE UNIQUE INDEX one_active_turn ON turns(conversation_id) WHERE status='partial';
CREATE INDEX turns_conversation ON turns(conversation_id);
