CREATE TABLE file_attachments (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    message_id TEXT REFERENCES messages(id),
    position INTEGER,
    filename TEXT NOT NULL,
    original BLOB NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX file_attachments_message ON file_attachments(message_id,created_at,id);
CREATE INDEX file_attachments_conversation ON file_attachments(conversation_id,message_id);
CREATE TRIGGER discard_hidden_conversation_file_drafts AFTER UPDATE OF deleted_at ON conversations
WHEN NEW.deleted_at IS NOT NULL BEGIN
    DELETE FROM file_attachments WHERE conversation_id=NEW.id AND message_id IS NULL;
END;
