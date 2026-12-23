CREATE TABLE project_documents (
    id INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    root_id TEXT NOT NULL,
    path TEXT NOT NULL,
    checksum TEXT NOT NULL,
    text TEXT NOT NULL,
    UNIQUE(workspace_id, root_id, path)
);
CREATE VIRTUAL TABLE project_documents_fts USING fts5(path, text, content='project_documents', content_rowid='id');
CREATE TRIGGER project_documents_insert AFTER INSERT ON project_documents BEGIN
    INSERT INTO project_documents_fts(rowid,path,text) VALUES(NEW.id,NEW.path,NEW.text);
END;
CREATE TRIGGER project_documents_delete AFTER DELETE ON project_documents BEGIN
    INSERT INTO project_documents_fts(project_documents_fts,rowid,path,text) VALUES('delete',OLD.id,OLD.path,OLD.text);
END;
CREATE TRIGGER project_documents_update AFTER UPDATE ON project_documents BEGIN
    INSERT INTO project_documents_fts(project_documents_fts,rowid,path,text) VALUES('delete',OLD.id,OLD.path,OLD.text);
    INSERT INTO project_documents_fts(rowid,path,text) VALUES(NEW.id,NEW.path,NEW.text);
END;
