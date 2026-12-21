CREATE TABLE attachments (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    message_id TEXT REFERENCES messages(id),
    position INTEGER,
    mime TEXT NOT NULL CHECK(mime IN ('image/png','image/jpeg','image/webp')),
    width INTEGER NOT NULL CHECK(width > 0),
    height INTEGER NOT NULL CHECK(height > 0),
    original BLOB NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX attachments_message ON attachments(message_id,created_at,id);
CREATE INDEX attachments_conversation ON attachments(conversation_id,message_id);
ALTER TABLE turns ADD COLUMN inference_profile_id TEXT;
CREATE TRIGGER discard_hidden_conversation_drafts AFTER UPDATE OF deleted_at ON conversations
WHEN NEW.deleted_at IS NOT NULL BEGIN
    DELETE FROM attachments WHERE conversation_id=NEW.id AND message_id IS NULL;
END;
