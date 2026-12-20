CREATE TABLE memory_scopes (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    kind TEXT NOT NULL CHECK(kind IN ('assistant','global','project','story')),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
    UNIQUE(workspace_id,kind)
);
INSERT INTO memory_scopes(id,workspace_id,kind) VALUES ('personal-assistant','personal','assistant');
CREATE TABLE memory_items (
    id TEXT PRIMARY KEY,
    scope_id TEXT NOT NULL REFERENCES memory_scopes(id),
    digest TEXT NOT NULL,
    text TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('candidate','active','disabled')),
    pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN (0,1)),
    version INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL,
    UNIQUE(scope_id,id), UNIQUE(scope_id,digest)
);
CREATE TABLE memory_sources (
    scope_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('manual','message')),
    conversation_id TEXT,
    message_id TEXT,
    created_at INTEGER NOT NULL,
    FOREIGN KEY(scope_id,item_id) REFERENCES memory_items(scope_id,id) ON DELETE CASCADE,
    FOREIGN KEY(conversation_id,message_id) REFERENCES messages(conversation_id,id),
    CHECK((kind='manual' AND conversation_id IS NULL AND message_id IS NULL) OR (kind='message' AND conversation_id IS NOT NULL AND message_id IS NOT NULL))
);
CREATE UNIQUE INDEX memory_source_message ON memory_sources(scope_id,item_id,message_id) WHERE message_id IS NOT NULL;
CREATE TABLE memory_versions (
    scope_id TEXT NOT NULL, item_id TEXT NOT NULL, version INTEGER NOT NULL,
    text TEXT NOT NULL, state TEXT NOT NULL, pinned INTEGER NOT NULL, changed_at INTEGER NOT NULL,
    PRIMARY KEY(scope_id,item_id,version),
    FOREIGN KEY(scope_id,item_id) REFERENCES memory_items(scope_id,id) ON DELETE CASCADE
);
CREATE TABLE memory_chunks (
    rowid INTEGER PRIMARY KEY, scope_id TEXT NOT NULL, item_id TEXT NOT NULL, text TEXT NOT NULL,
    UNIQUE(scope_id,item_id), UNIQUE(scope_id,rowid),
    FOREIGN KEY(scope_id,item_id) REFERENCES memory_items(scope_id,id) ON DELETE CASCADE
);
CREATE VIRTUAL TABLE memory_fts USING fts5(scope_id, text, tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER memory_chunk_insert AFTER INSERT ON memory_chunks BEGIN
    INSERT INTO memory_fts(rowid,scope_id,text) VALUES (new.rowid,new.scope_id,new.text);
END;
CREATE TRIGGER memory_chunk_delete AFTER DELETE ON memory_chunks BEGIN
    DELETE FROM memory_fts WHERE rowid=old.rowid;
END;
CREATE TABLE memory_embeddings (
    scope_id TEXT NOT NULL, chunk_id INTEGER NOT NULL, model_id TEXT NOT NULL,
    dimensions INTEGER NOT NULL CHECK(dimensions=384), vector BLOB NOT NULL CHECK(length(vector)=1536),
    PRIMARY KEY(scope_id,chunk_id,model_id),
    FOREIGN KEY(scope_id,chunk_id) REFERENCES memory_chunks(scope_id,rowid) ON DELETE CASCADE
);
CREATE TABLE memory_jobs (
    scope_id TEXT NOT NULL REFERENCES memory_scopes(id),
    conversation_id TEXT NOT NULL, message_id TEXT NOT NULL, created_at INTEGER NOT NULL,
    PRIMARY KEY(scope_id,message_id),
    FOREIGN KEY(conversation_id,message_id) REFERENCES messages(conversation_id,id)
);
CREATE TABLE context_summaries (
    scope_id TEXT NOT NULL REFERENCES memory_scopes(id), conversation_id TEXT NOT NULL REFERENCES conversations(id),
    through_sequence INTEGER NOT NULL, text TEXT NOT NULL, source_ids TEXT NOT NULL,
    PRIMARY KEY(scope_id,conversation_id,through_sequence)
);
CREATE TABLE memory_diagnostics (
    scope_id TEXT NOT NULL REFERENCES memory_scopes(id), turn_id TEXT NOT NULL REFERENCES turns(id),
    decision TEXT NOT NULL, hits INTEGER NOT NULL, context_bytes INTEGER NOT NULL,
    PRIMARY KEY(scope_id,turn_id)
);
