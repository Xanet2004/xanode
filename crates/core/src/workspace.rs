use crate::store::{Store, StoreError};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl Store {
    pub fn workspace_id(&self) -> &str {
        &self.1
    }
    pub fn scope_id(&self) -> &str {
        &self.2
    }

    pub fn for_workspace(&self, id: &str) -> Result<Self> {
        let scope = self.db()?.query_row(
            "SELECT s.id FROM workspaces w JOIN memory_scopes s ON s.workspace_id=w.id WHERE w.id=?1 AND w.archived=0", [id], |r| r.get::<_, String>(0)
        ).optional()?.ok_or(StoreError::NotFound)?;
        Ok(Self(self.0.clone(), id.into(), scope))
    }

    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let db = self.db()?;
        let mut statement = db.prepare(
            "SELECT w.id,w.kind,w.title,w.archived,NULLIF(p.icon,''),NULLIF(p.color,'') FROM workspaces w LEFT JOIN project_preferences p ON p.workspace_id=w.id ORDER BY w.archived,w.kind,w.title,w.id",
        )?;
        Ok(statement
            .query_map([], |r| {
                Ok(Workspace {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    title: r.get(2)?,
                    archived: r.get(3)?,
                    icon: r.get(4)?,
                    color: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_workspace(&self, kind: &str, title: &str) -> Result<Workspace> {
        let title = title.trim();
        if !matches!(kind, "project" | "story") || title.is_empty() || title.len() > 200 {
            return Err(StoreError::Invalid);
        }
        let id = Uuid::new_v4().to_string();
        let mut db = self.db()?;
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO workspaces(id,kind,title) VALUES (?1,?2,?3)",
            params![id, kind, title],
        )?;
        tx.execute(
            "INSERT INTO memory_scopes(id,workspace_id,kind) VALUES (?1,?1,?2)",
            params![id, kind],
        )?;
        tx.commit()?;
        Ok(Workspace {
            id,
            kind: kind.into(),
            title: title.into(),
            archived: false,
            icon: None,
            color: None,
        })
    }

    pub fn update_workspace(&self, id: &str, title: &str, archived: bool) -> Result<()> {
        let title = title.trim();
        if title.is_empty() || title.len() > 200 || archived && matches!(id, "personal" | "global")
        {
            return Err(StoreError::Invalid);
        }
        let db = self.db()?;
        let changed = db.execute("UPDATE workspaces SET title=?2,archived=?3 WHERE id=?1 AND NOT EXISTS (SELECT 1 FROM conversations c JOIN turns t ON t.conversation_id=c.id WHERE c.workspace_id=?1 AND t.status='partial')",params![id,title,archived])?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    pub fn set_grant(&self, requester: &str, target: &str, enabled: bool) -> Result<()> {
        if requester == target {
            return Err(StoreError::Invalid);
        }
        let db = self.db()?;
        if enabled {
            let changed = db.execute("INSERT OR IGNORE INTO workspace_grants(requester_id,target_id) SELECT a.id,b.id FROM workspaces a, workspaces b WHERE a.id=?1 AND b.id=?2 AND a.archived=0 AND b.archived=0",params![requester,target])?;
            if changed == 0 && !db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_grants WHERE requester_id=?1 AND target_id=?2)",params![requester,target],|r|r.get::<_,bool>(0))? { return Err(StoreError::NotFound); }
        } else {
            db.execute(
                "DELETE FROM workspace_grants WHERE requester_id=?1 AND target_id=?2",
                params![requester, target],
            )?;
        }
        Ok(())
    }

    pub fn granted_workspaces(&self) -> Result<Vec<String>> {
        let db = self.db()?;
        let mut statement = db.prepare("SELECT g.target_id FROM workspace_grants g JOIN workspaces w ON w.id=g.target_id JOIN workspaces r ON r.id=g.requester_id WHERE g.requester_id=?1 AND w.archived=0 AND r.archived=0 ORDER BY g.target_id")?;
        Ok(statement
            .query_map([self.workspace_id()], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
}
