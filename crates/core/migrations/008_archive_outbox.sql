CREATE TABLE archive_identity (
    id TEXT PRIMARY KEY
);
INSERT INTO archive_identity VALUES (lower(hex(randomblob(16))));

CREATE TABLE archive_outbox (
    workspace_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('workspace','conversation','message','turn','memory','grant')),
    record_id TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    acknowledged_revision INTEGER NOT NULL DEFAULT 0,
    acknowledged_digest TEXT,
    pending_revision INTEGER,
    pending_payload TEXT,
    pending_digest TEXT,
    conflicted INTEGER NOT NULL DEFAULT 0 CHECK(conflicted IN (0,1)),
    PRIMARY KEY(workspace_id,kind,record_id),
    CHECK(acknowledged_revision <= revision),
    CHECK((acknowledged_revision=0 AND acknowledged_digest IS NULL) OR (acknowledged_revision>0 AND acknowledged_digest IS NOT NULL)),
    CHECK((pending_revision IS NULL AND pending_payload IS NULL AND pending_digest IS NULL)
        OR (pending_revision IS NOT NULL AND pending_payload IS NOT NULL AND pending_digest IS NOT NULL))
);
CREATE TABLE archive_cache (
    workspace_id TEXT NOT NULL,
    record_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    payload TEXT NOT NULL,
    digest TEXT NOT NULL,
    received_at INTEGER NOT NULL,
    PRIMARY KEY(workspace_id,record_id)
);

CREATE TRIGGER invalidate_archive_cache_update AFTER UPDATE ON memory_items BEGIN
    DELETE FROM archive_cache WHERE workspace_id=(SELECT workspace_id FROM memory_scopes WHERE id=NEW.scope_id) AND record_id=NEW.id;
END;
CREATE TRIGGER invalidate_archive_cache_delete BEFORE DELETE ON memory_items BEGIN
    DELETE FROM archive_cache WHERE workspace_id=(SELECT workspace_id FROM memory_scopes WHERE id=OLD.scope_id) AND record_id=OLD.id;
END;

CREATE TRIGGER archive_workspaces_insert AFTER INSERT ON workspaces BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.id, 'workspace', NEW.id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_workspaces_update AFTER UPDATE ON workspaces BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.id, 'workspace', NEW.id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_workspaces_delete BEFORE DELETE ON workspaces BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (OLD.id, 'workspace', OLD.id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_scopes_insert AFTER INSERT ON memory_scopes BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.workspace_id, 'workspace', NEW.workspace_id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_scopes_update AFTER UPDATE ON memory_scopes BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.workspace_id, 'workspace', NEW.workspace_id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_scopes_delete BEFORE DELETE ON memory_scopes BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (OLD.workspace_id, 'workspace', OLD.workspace_id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_conversations_insert AFTER INSERT ON conversations BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.workspace_id, 'conversation', NEW.id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_conversations_update AFTER UPDATE ON conversations BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.workspace_id, 'conversation', NEW.id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_conversations_delete BEFORE DELETE ON conversations BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (OLD.workspace_id, 'conversation', OLD.id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_messages_insert AFTER INSERT ON messages BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT c.workspace_id, 'message', NEW.id FROM conversations c WHERE c.id=NEW.conversation_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_messages_update AFTER UPDATE ON messages BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT c.workspace_id, 'message', NEW.id FROM conversations c WHERE c.id=NEW.conversation_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_messages_delete BEFORE DELETE ON messages BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT c.workspace_id, 'message', OLD.id FROM conversations c WHERE c.id=OLD.conversation_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_turns_insert AFTER INSERT ON turns BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT c.workspace_id, 'turn', NEW.id FROM conversations c WHERE c.id=NEW.conversation_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_turns_update AFTER UPDATE ON turns BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT c.workspace_id, 'turn', NEW.id FROM conversations c WHERE c.id=NEW.conversation_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_turns_delete BEFORE DELETE ON turns BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT c.workspace_id, 'turn', OLD.id FROM conversations c WHERE c.id=OLD.conversation_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_items_insert AFTER INSERT ON memory_items BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', NEW.id FROM memory_scopes s WHERE s.id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_items_update AFTER UPDATE ON memory_items BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', NEW.id FROM memory_scopes s WHERE s.id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_items_delete BEFORE DELETE ON memory_items BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', OLD.id FROM memory_scopes s WHERE s.id=OLD.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_sources_insert AFTER INSERT ON memory_sources BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', NEW.item_id FROM memory_scopes s WHERE s.id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_sources_update AFTER UPDATE ON memory_sources BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', NEW.item_id FROM memory_scopes s WHERE s.id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_sources_delete BEFORE DELETE ON memory_sources BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', OLD.item_id FROM memory_scopes s WHERE s.id=OLD.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_versions_insert AFTER INSERT ON memory_versions BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', NEW.item_id FROM memory_scopes s WHERE s.id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_versions_update AFTER UPDATE ON memory_versions BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', NEW.item_id FROM memory_scopes s WHERE s.id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_versions_delete BEFORE DELETE ON memory_versions BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', OLD.item_id FROM memory_scopes s WHERE s.id=OLD.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_embeddings_insert AFTER INSERT ON memory_embeddings BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', c.item_id FROM memory_chunks c JOIN memory_scopes s ON s.id=c.scope_id WHERE c.rowid=NEW.chunk_id AND c.scope_id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_embeddings_update AFTER UPDATE ON memory_embeddings BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', c.item_id FROM memory_chunks c JOIN memory_scopes s ON s.id=c.scope_id WHERE c.rowid=NEW.chunk_id AND c.scope_id=NEW.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_memory_embeddings_delete BEFORE DELETE ON memory_embeddings BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    SELECT s.workspace_id, 'memory', c.item_id FROM memory_chunks c JOIN memory_scopes s ON s.id=c.scope_id WHERE c.rowid=OLD.chunk_id AND c.scope_id=OLD.scope_id
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_workspace_grants_insert AFTER INSERT ON workspace_grants BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.requester_id, 'grant', NEW.target_id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_workspace_grants_update AFTER UPDATE ON workspace_grants BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (NEW.requester_id, 'grant', NEW.target_id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

CREATE TRIGGER archive_workspace_grants_delete BEFORE DELETE ON workspace_grants BEGIN
    INSERT INTO archive_outbox(workspace_id,kind,record_id)
    VALUES (OLD.requester_id, 'grant', OLD.target_id)
    ON CONFLICT(workspace_id,kind,record_id) DO UPDATE SET revision=revision+1;
END;

-- Existing v0.3.0 data receives its first pending revision without rewriting it.
INSERT OR IGNORE INTO archive_outbox(workspace_id,kind,record_id) SELECT id,'workspace',id FROM workspaces;
INSERT OR IGNORE INTO archive_outbox(workspace_id,kind,record_id) SELECT workspace_id,'conversation',id FROM conversations;
INSERT OR IGNORE INTO archive_outbox(workspace_id,kind,record_id) SELECT c.workspace_id,'message',m.id FROM messages m JOIN conversations c ON c.id=m.conversation_id;
INSERT OR IGNORE INTO archive_outbox(workspace_id,kind,record_id) SELECT c.workspace_id,'turn',t.id FROM turns t JOIN conversations c ON c.id=t.conversation_id;
INSERT OR IGNORE INTO archive_outbox(workspace_id,kind,record_id) SELECT s.workspace_id,'memory',m.id FROM memory_items m JOIN memory_scopes s ON s.id=m.scope_id;
INSERT OR IGNORE INTO archive_outbox(workspace_id,kind,record_id) SELECT requester_id,'grant',target_id FROM workspace_grants;
