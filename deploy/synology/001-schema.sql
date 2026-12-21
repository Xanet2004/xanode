BEGIN;
CREATE EXTENSION IF NOT EXISTS vector;
CREATE SCHEMA xanode;
CREATE TABLE xanode.schema_version (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    version integer NOT NULL CHECK (version > 0)
);
INSERT INTO xanode.schema_version VALUES (true,1);
CREATE TABLE xanode.records (
    owner_id text NOT NULL,
    workspace_id text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('workspace','conversation','message','turn','memory','grant')),
    record_id text NOT NULL,
    revision bigint NOT NULL CHECK (revision > 0),
    digest text NOT NULL CHECK (digest ~ '^[0-9a-f]{64}$'),
    payload text NOT NULL,
    deleted boolean NOT NULL,
    memory_text text,
    memory_state text CHECK (memory_state IN ('active','candidate','disabled')),
    embedding_model text,
    embedding vector(384),
    PRIMARY KEY (owner_id,workspace_id,kind,record_id),
    CHECK ((deleted AND payload='null' AND embedding IS NULL AND memory_text IS NULL) OR (NOT deleted AND jsonb_typeof(payload::jsonb)='object')),
    CHECK ((embedding IS NULL)=(embedding_model IS NULL))
);
CREATE INDEX records_memory_scope ON xanode.records(owner_id,workspace_id,embedding_model) WHERE kind='memory' AND NOT deleted AND memory_state='active';
ALTER TABLE xanode.records ENABLE ROW LEVEL SECURITY;
CREATE POLICY scoped_records ON xanode.records
    USING (owner_id=current_setting('xanode.owner_id',true) AND workspace_id=current_setting('xanode.workspace_id',true))
    WITH CHECK (owner_id=current_setting('xanode.owner_id',true) AND workspace_id=current_setting('xanode.workspace_id',true));
REVOKE ALL ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public,xanode TO xanode_app;
GRANT SELECT ON xanode.schema_version TO xanode_app;
GRANT SELECT,INSERT,UPDATE ON xanode.records TO xanode_app;
COMMIT;
