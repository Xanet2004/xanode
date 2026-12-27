use crate::provider::TokenUsage;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const PERSONAL: &str = "personal";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    Database,
    NotFound,
    Conflict,
    Invalid,
    MemoryRevision,
    MemoryDuplicate,
    MemoryRetired,
    MemoryDisabled,
}

impl From<rusqlite::Error> for StoreError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Database
    }
}

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub profile_id: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub sequence: i64,
    pub role: String,
    pub text: String,
    pub status: String,
    pub turn_id: Option<String>,
    pub created_at: i64,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::attachments::Attachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inference_profile_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Turn {
    pub id: String,
    pub conversation_id: String,
    pub user_message_id: String,
    pub assistant_message_id: String,
    pub profile_id: String,
    pub status: String,
    pub text: String,
    pub error: Option<String>,
    #[serde(default)]
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inference_profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activities: Vec<crate::tools::Activity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NewTurn {
    pub client_message_id: String,
    pub profile_id: String,
    #[serde(default)]
    pub text: String,
    pub retry_of: Option<String>,
    #[serde(default)]
    pub attachment_ids: Vec<String>,
}

pub enum Begin {
    Started(Turn),
    Existing(Turn),
}

#[derive(Clone)]
pub struct Store(
    pub(crate) Arc<Mutex<Connection>>,
    pub(crate) String,
    pub(crate) String,
);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

const SCHEMA: &str = include_str!("../migrations/001_initial.sql");

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::initialize(Connection::open(path)?)
    }

    pub fn memory() -> Result<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }

    pub fn snapshot(&self, destination: &Path) -> Result<()> {
        let db = self.db()?;
        Self::snapshot_connection(&db, destination)
    }
    pub fn snapshot_file(source: &Path, destination: &Path) -> Result<()> {
        let db = Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        Self::snapshot_connection(&db, destination)
    }
    fn snapshot_connection(db: &Connection, destination: &Path) -> Result<()> {
        if !destination.is_absolute()
            || destination.exists()
            || destination.components().any(|part| {
                part.as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("SynologyDrive")
            })
            || destination.to_string_lossy().starts_with("\\\\")
        {
            return Err(StoreError::Invalid);
        }
        let destination = destination.to_str().ok_or(StoreError::Invalid)?;
        db.execute("VACUUM INTO ?1", [destination])?;
        Self::verify_snapshot(Path::new(destination))
    }

    pub fn verify_snapshot(path: &Path) -> Result<()> {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let integrity: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if integrity != "ok" || !(1..=17).contains(&version) {
            return Err(StoreError::Database);
        }
        Ok(())
    }

    fn initialize(mut db: Connection) -> Result<Self> {
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA locking_mode=EXCLUSIVE; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version == 0 {
            let tx = db.transaction()?;
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        } else if !(0..=17).contains(&version) {
            return Err(StoreError::Database);
        }
        if version < 2 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/002_devices.sql"))?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }
        if version < 3 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/003_memory.sql"))?;
            tx.pragma_update(None, "user_version", 3)?;
            tx.commit()?;
        }
        if version < 4 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/004_profiles.sql"))?;
            tx.pragma_update(None, "user_version", 4)?;
            tx.commit()?;
        }
        if version < 5 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/005_memory_references.sql"))?;
            tx.pragma_update(None, "user_version", 5)?;
            tx.commit()?;
        }
        if version < 6 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/006_token_usage.sql"))?;
            tx.pragma_update(None, "user_version", 6)?;
            tx.commit()?;
        }
        if version < 7 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/007_workspaces.sql"))?;
            tx.pragma_update(None, "user_version", 7)?;
            tx.commit()?;
        }
        if version < 8 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/008_archive_outbox.sql"))?;
            tx.pragma_update(None, "user_version", 8)?;
            tx.commit()?;
        }
        if version < 9 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/009_attachments.sql"))?;
            tx.pragma_update(None, "user_version", 9)?;
            tx.commit()?;
        }
        if version < 10 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/010_tools.sql"))?;
            crate::memory::seed_retired_digests(&tx)?;
            tx.pragma_update(None, "user_version", 10)?;
            tx.commit()?;
        }
        if version < 11 {
            let tx = db.transaction()?;
            crate::memory::seed_retired_digests(&tx)?;
            crate::memory::reconcile_personal_fact_duplicates(&tx)?;
            tx.pragma_update(None, "user_version", 11)?;
            tx.commit()?;
        }
        if version < 12 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/012_projects.sql"))?;
            tx.pragma_update(None, "user_version", 12)?;
            tx.commit()?;
        }
        if version < 13 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/013_project_index.sql"))?;
            tx.pragma_update(None, "user_version", 13)?;
            tx.commit()?;
        }
        if version < 14 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/014_project_runs.sql"))?;
            tx.pragma_update(None, "user_version", 14)?;
            tx.commit()?;
        }
        if version < 15 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/015_file_attachments.sql"))?;
            tx.pragma_update(None, "user_version", 15)?;
            tx.commit()?;
        }
        if version < 16 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/016_agent_plans.sql"))?;
            tx.pragma_update(None, "user_version", 16)?;
            tx.commit()?;
        }
        if version < 17 {
            let tx = db.transaction()?;
            tx.execute_batch(include_str!("../migrations/017_continuity.sql"))?;
            tx.pragma_update(None, "user_version", 17)?;
            tx.commit()?;
        }
        // Interrupted attempts survive restart with their last durable partial content.
        let tx = db.transaction()?;
        tx.execute("UPDATE tool_requests SET status=CASE WHEN status='executing' THEN 'unknown' ELSE 'cancelled' END,arguments=NULL,nonce='' WHERE status IN ('pending','approved','executing') AND NOT (status='pending' AND EXISTS(SELECT 1 FROM project_tasks p, json_each(p.orchestration,'$.steps') s WHERE p.workspace_id=tool_requests.workspace_id AND json_extract(s.value,'$.turn_id')=tool_requests.turn_id AND json_extract(s.value,'$.state')='running'))",[])?;
        tx.execute("UPDATE messages SET status='failed' WHERE id IN (SELECT assistant_message_id FROM turns WHERE status='partial')", [])?;
        tx.execute(
            "UPDATE turns SET status='failed', error='interrupted' WHERE status='partial'",
            [],
        )?;
        tx.commit()?;
        crate::agent::recover_interrupted_plans(&mut db)?;
        Ok(Self(
            Arc::new(Mutex::new(db)),
            PERSONAL.into(),
            "personal-assistant".into(),
        ))
    }

    pub(crate) fn db(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.0.lock().map_err(|_| StoreError::Database)
    }

    pub fn create_conversation(&self, title: &str, profile: &str) -> Result<Conversation> {
        let id = Uuid::new_v4().to_string();
        let created_at = now();
        let changed=self.db()?.execute("INSERT INTO conversations (id,workspace_id,title,profile_id,created_at) SELECT ?1,id,?3,?4,?5 FROM workspaces WHERE id=?2 AND archived=0",
            params![id, self.workspace_id(), title, profile, created_at])?;
        if changed != 1 {
            return Err(StoreError::NotFound);
        }
        Ok(Conversation {
            id,
            title: title.into(),
            profile_id: profile.into(),
            created_at,
        })
    }

    pub fn conversations(&self) -> Result<Vec<Conversation>> {
        let db = self.db()?;
        let mut stmt = db.prepare("SELECT id,title,profile_id,created_at FROM conversations WHERE workspace_id=?1 AND deleted_at IS NULL ORDER BY created_at DESC,rowid DESC")?;
        Ok(stmt
            .query_map([self.workspace_id()], |r| {
                Ok(Conversation {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    profile_id: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        let db = self.db()?;
        let changed = db.execute("UPDATE conversations SET deleted_at=?1 WHERE id=?2 AND workspace_id=?3 AND deleted_at IS NULL AND NOT EXISTS (SELECT 1 FROM turns WHERE conversation_id=?2 AND status='partial') AND NOT EXISTS (SELECT 1 FROM project_tasks WHERE workspace_id=?3 AND json_extract(orchestration,'$.conversation_id')=?2 AND json_extract(orchestration,'$.state')='running')",
            params![now(), id, self.workspace_id()])?;
        if changed != 0 {
            return Ok(());
        }
        if visible(&db, id, self.workspace_id())? {
            Err(StoreError::Conflict)
        } else {
            Err(StoreError::NotFound)
        }
    }

    pub fn messages(&self, id: &str, before: i64, limit: u32) -> Result<Vec<Message>> {
        let db = self.db()?;
        if !visible(&db, id, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        let mut stmt = db.prepare("SELECT m.id,m.sequence,m.role,m.text,m.status,t.id,m.created_at,t.error,t.usage_json,t.inference_profile_id FROM messages m LEFT JOIN turns t ON t.assistant_message_id=m.id WHERE m.conversation_id=?1 AND m.sequence<?2 ORDER BY m.sequence DESC LIMIT ?3")?;
        let mut rows: Vec<_> = stmt
            .query_map(params![id, before, limit], message)?
            .collect::<rusqlite::Result<_>>()?;
        for item in &mut rows {
            item.attachments = crate::attachments::message_attachments(&db, &item.id)?;
        }
        rows.reverse();
        Ok(rows)
    }

    pub fn begin(&self, conversation: &str, input: &NewTurn) -> Result<Begin> {
        self.begin_scoped(conversation, input, false)
    }

    pub fn begin_agent_step(&self, conversation: &str, input: &NewTurn) -> Result<Begin> {
        self.begin_scoped(conversation, input, true)
    }

    fn begin_scoped(&self, conversation: &str, input: &NewTurn, agent: bool) -> Result<Begin> {
        if Uuid::parse_str(&input.client_message_id).is_err()
            || input.text.len() > 65536
            || (input.retry_of.is_none()
                && input.text.trim().is_empty()
                && input.attachment_ids.is_empty())
            || (input.retry_of.is_some()
                && (!input.text.is_empty() || !input.attachment_ids.is_empty()))
            || input.attachment_ids.len() > crate::attachments::MAX_IMAGES
        {
            return Err(StoreError::Invalid);
        }
        let mut db = self.db()?;
        let tx = db.transaction()?;
        if !visible(&tx, conversation, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        if let Some(existing) = read_turn(&tx, &input.client_message_id, self.workspace_id())? {
            let (original, retry): (String,Option<String>) = tx.query_row("SELECT u.text,t.retry_of FROM turns t JOIN messages u ON u.id=t.user_message_id WHERE t.id=?1", [&existing.id], |r| Ok((r.get(0)?,r.get(1)?)))?;
            if existing.conversation_id != conversation
                || existing.profile_id != input.profile_id
                || retry != input.retry_of
                || (retry.is_none() && original != input.text)
                || (retry.is_none()
                    && crate::attachments::message_attachments(&tx, &existing.user_message_id)?
                        .iter()
                        .map(|a| &a.id)
                        .ne(input.attachment_ids.iter()))
            {
                return Err(StoreError::Conflict);
            }
            return Ok(Begin::Existing(existing));
        }
        let reserved:Option<String>=tx.query_row(
            "SELECT orchestration FROM project_tasks WHERE workspace_id=?1 AND json_extract(orchestration,'$.conversation_id')=?2 AND json_extract(orchestration,'$.state')='running' LIMIT 1",
            params![self.workspace_id(),conversation],|row|row.get(0)).optional()?;
        if agent {
            let plan: crate::agent::AgentPlan =
                serde_json::from_str(reserved.as_deref().ok_or(StoreError::Conflict)?)
                    .map_err(|_| StoreError::Database)?;
            if !plan.steps.iter().any(|step| {
                step.state == crate::agent::TaskState::Running
                    && step.turn_id.as_deref() == Some(&input.client_message_id)
            }) {
                return Err(StoreError::Conflict);
            }
        } else if reserved.is_some() {
            return Err(StoreError::Conflict);
        }
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM turns WHERE conversation_id=?1 AND status='partial')",
            [conversation],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(StoreError::Conflict);
        }
        let user_id = if let Some(retry) = &input.retry_of {
            tx.query_row("SELECT user_message_id FROM turns WHERE id=?1 AND conversation_id=?2 AND status IN ('failed','cancelled') AND rowid=(SELECT max(rowid) FROM turns WHERE conversation_id=?2)",
                params![retry,conversation], |r|r.get::<_,String>(0)).optional()?.ok_or(StoreError::Conflict)?
        } else {
            let id = insert_message(&tx, conversation, "user", &input.text, "committed")?;
            crate::attachments::bind_attachments(&tx, conversation, &id, &input.attachment_ids)?;
            id
        };
        let assistant_id = insert_message(&tx, conversation, "assistant", "", "partial")?;
        tx.execute("INSERT INTO turns (id,conversation_id,user_message_id,assistant_message_id,profile_id,status,retry_of) VALUES (?1,?2,?3,?4,?5,'partial',?6)",
            params![input.client_message_id,conversation,user_id,assistant_id,input.profile_id,input.retry_of])?;
        tx.execute(
            "UPDATE conversations SET profile_id=?1 WHERE id=?2",
            params![input.profile_id, conversation],
        )?;
        let turn = read_turn(&tx, &input.client_message_id, self.workspace_id())?
            .ok_or(StoreError::Database)?;
        tx.commit()?;
        Ok(Begin::Started(turn))
    }

    pub fn turn(&self, id: &str) -> Result<Turn> {
        let db = self.db()?;
        read_turn(&db, id, self.workspace_id())?.ok_or(StoreError::NotFound)
    }

    pub fn turn_user_text(&self, id: &str) -> Result<String> {
        let db = self.db()?;
        db.query_row("SELECT m.text FROM turns t JOIN messages m ON m.id=t.user_message_id JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?1 AND c.workspace_id=?2 AND c.deleted_at IS NULL",params![id,self.workspace_id()],|r|r.get(0)).optional()?.ok_or(StoreError::NotFound)
    }

    pub fn checkpoint(&self, id: &str, text: &str) -> Result<()> {
        let changed=self.db()?.execute("UPDATE messages SET text=?1 WHERE id=(SELECT t.assistant_message_id FROM turns t JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?2 AND t.status='partial' AND c.workspace_id=?3)", params![text,id,self.workspace_id()])?;
        if changed == 1 {
            Ok(())
        } else {
            Err(StoreError::Conflict)
        }
    }
    pub fn record_usage(&self, id: &str, usage: &TokenUsage) -> Result<()> {
        let value = serde_json::to_string(usage).map_err(|_| StoreError::Invalid)?;
        let changed = self.db()?.execute(
            "UPDATE turns SET usage_json=?1 WHERE id=?2 AND status='partial' AND conversation_id IN (SELECT id FROM conversations WHERE workspace_id=?3)",
            params![value, id, self.workspace_id()],
        )?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }
    pub fn record_inference_profile(&self, id: &str, profile: &str) -> Result<()> {
        let changed=self.db()?.execute("UPDATE turns SET inference_profile_id=?1 WHERE id=?2 AND status='partial' AND conversation_id IN (SELECT id FROM conversations WHERE workspace_id=?3)",params![profile,id,self.workspace_id()])?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    pub fn finish(&self, id: &str, status: &str, text: &str, error: Option<&str>) -> Result<Turn> {
        if !matches!(status, "committed" | "cancelled" | "failed") {
            return Err(StoreError::Invalid);
        }
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let changed = tx.execute(
            "UPDATE turns SET status=?1,error=?2 WHERE id=?3 AND status='partial' AND conversation_id IN (SELECT id FROM conversations WHERE workspace_id=?4)",
            params![status, error, id, self.workspace_id()],
        )?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        tx.execute("UPDATE messages SET text=?1,status=?2 WHERE id=(SELECT assistant_message_id FROM turns WHERE id=?3)",params![text,status,id])?;
        tx.execute("UPDATE tool_requests SET status='cancelled',arguments=NULL,nonce='' WHERE turn_id=?1 AND status IN ('pending','approved')",[id])?;
        tx.execute("UPDATE tool_requests SET status='unknown',arguments=NULL,nonce='' WHERE turn_id=?1 AND status='executing'",[id])?;
        let turn = read_turn(&tx, id, self.workspace_id())?.ok_or(StoreError::Database)?;
        if status == "committed" {
            crate::memory::queue_candidate(&tx, &turn)?;
        }
        tx.commit()?;
        Ok(turn)
    }

    pub fn context(&self, conversation: &str, budget: usize) -> Result<Vec<Message>> {
        let db = self.db()?;
        if !visible(&db, conversation, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        let mut stmt=db.prepare("SELECT id,sequence,role,text,status,NULL,created_at,NULL,NULL,NULL FROM messages WHERE conversation_id=?1 AND status='committed' ORDER BY sequence DESC")?;
        let mut rows = stmt.query([conversation])?;
        let mut selected = Vec::new();
        let mut remain = budget;
        while let Some(row) = rows.next()? {
            let mut item = message(row)?;
            item.attachments = crate::attachments::message_attachments(&db, &item.id)?;
            // UTF-8 bytes conservatively bound ordinary text token counts, plus per-message framing.
            let cost = item
                .text
                .len()
                .saturating_add(16)
                .saturating_add(if !item.attachments.is_empty() { 128 } else { 0 });
            if cost > remain {
                if selected.is_empty() {
                    return Err(StoreError::Invalid);
                }
                break;
            }
            remain -= cost;
            selected.push(item);
        }
        selected.reverse();
        if selected
            .first()
            .is_some_and(|message| message.role == "assistant")
        {
            selected.remove(0);
        }
        Ok(selected)
    }
}

pub(crate) fn visible(db: &Connection, id: &str, workspace: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM conversations c JOIN workspaces w ON w.id=c.workspace_id WHERE c.id=?1 AND c.workspace_id=?2 AND c.deleted_at IS NULL AND w.archived=0)",params![id,workspace],|r|r.get(0))?)
}

fn message(r: &rusqlite::Row<'_>) -> rusqlite::Result<Message> {
    Ok(Message {
        id: r.get(0)?,
        sequence: r.get(1)?,
        role: r.get(2)?,
        text: r.get(3)?,
        status: r.get(4)?,
        turn_id: r.get(5)?,
        created_at: r.get(6)?,
        error: r.get(7)?,
        usage: read_usage(r, 8)?,
        attachments: Vec::new(),
        inference_profile_id: r.get(9)?,
    })
}
fn read_usage(r: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<Option<TokenUsage>> {
    r.get::<_, Option<String>>(index)?
        .map(|value| {
            serde_json::from_str(&value).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    index,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()
}

fn insert_message(
    tx: &Transaction<'_>,
    conversation: &str,
    role: &str,
    text: &str,
    status: &str,
) -> Result<String> {
    let id = Uuid::new_v4().to_string();
    tx.execute("INSERT INTO messages(id,conversation_id,role,text,status,created_at) VALUES (?1,?2,?3,?4,?5,?6)",params![id,conversation,role,text,status,now()])?;
    Ok(id)
}

fn read_turn(db: &Connection, id: &str, workspace: &str) -> Result<Option<Turn>> {
    let mut turn = db.query_row("SELECT t.id,t.conversation_id,t.user_message_id,t.assistant_message_id,t.profile_id,t.status,m.text,t.error,t.usage_json,t.inference_profile_id FROM turns t JOIN conversations c ON c.id=t.conversation_id JOIN workspaces w ON w.id=c.workspace_id JOIN messages m ON m.id=t.assistant_message_id WHERE t.id=?1 AND c.workspace_id=?2 AND c.deleted_at IS NULL AND w.archived=0",params![id,workspace],|r|{
        let status:String=r.get(5)?;let text:String=r.get(6)?;let phase=if status=="partial"{if text.is_empty(){"waiting_provider"}else{"streaming"}}else{status.as_str()}.to_owned();
        Ok(Turn{id:r.get(0)?,conversation_id:r.get(1)?,user_message_id:r.get(2)?,assistant_message_id:r.get(3)?,profile_id:r.get(4)?,status,text,error:r.get(7)?,phase,usage:read_usage(r,8)?,inference_profile_id:r.get(9)?,activities:Vec::new(),reasoning:None})}).optional()?;
    if let Some(turn) = &mut turn {
        turn.activities = crate::tools::activity_rows(db, id)?;
    }
    Ok(turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(text: &str) -> NewTurn {
        NewTurn {
            client_message_id: Uuid::new_v4().to_string(),
            profile_id: "mock".into(),
            text: text.into(),
            retry_of: None,
            attachment_ids: Vec::new(),
        }
    }
    fn start(store: &Store, conversation: &str, input: &NewTurn) -> Turn {
        match store.begin(conversation, input).unwrap() {
            Begin::Started(turn) => turn,
            Begin::Existing(_) => panic!("Expected new turn"),
        }
    }
    #[test]
    fn bounded_context_uses_scoped_originals_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("renewal.sqlite");
        let store = Store::open(&path).unwrap();
        let c = store.create_conversation("Synthetic", "mock").unwrap();
        for index in 0..15 {
            let turn = start(
                &store,
                &c.id,
                &input(&format!(
                    "Must retain COPPER-{index} {}",
                    "history ".repeat(120)
                )),
            );
            store
                .finish(&turn.id, "committed", "Synthetic result", None)
                .unwrap();
        }
        let current = start(&store, &c.id, &input("Continue"));
        let before = store.context(&c.id, 320).unwrap()[0].sequence;
        let (revision, body) = store.renew_context(&current, before, 512).unwrap().unwrap();
        assert_eq!(revision, 1);
        assert!(body.contains("COPPER-0") && body.len() <= 512);
        assert_eq!(
            store
                .renew_context(&current, before, 512)
                .unwrap()
                .unwrap()
                .0,
            1
        );
        assert_eq!(
            store
                .renew_context(&current, before, 800)
                .unwrap()
                .unwrap()
                .0,
            2
        );
        let source = serde_json::json!({"synthetic":"proof".repeat(300)});
        store
            .preserve_result(&current.id, 0, "project.status", &source)
            .unwrap();
        let other = store.create_workspace("project", "Synthetic").unwrap();
        let scoped = store.for_workspace(&other.id).unwrap();
        assert!(scoped.original_result(&current.id, 0).is_err());
        assert!(scoped.compact_revisions(&current.id).is_err());
        assert!(scoped.renew_context(&current, before, 512).is_err());
        assert_eq!(
            store
                .agent_tool_receipt(&current.id, "memory_list")
                .unwrap(),
            None
        );
        store
            .preserve_result(
                &current.id,
                1,
                "memory_list",
                &serde_json::json!({"items":[]}),
            )
            .unwrap();
        assert_eq!(
            store
                .agent_tool_receipt(&current.id, "memory_list")
                .unwrap(),
            Some(format!("{}:1", current.id))
        );
        assert_eq!(
            scoped
                .agent_tool_receipt(&current.id, "memory_list")
                .unwrap(),
            None
        );
        store
            .preserve_result(
                &current.id,
                2,
                "memory_search",
                &serde_json::json!({"error":"denied"}),
            )
            .unwrap();
        assert_eq!(
            store
                .agent_tool_receipt(&current.id, "memory_search")
                .unwrap(),
            None
        );
        store
            .preserve_result(
                &current.id,
                3,
                "memory_list",
                &serde_json::json!({"items":[]}),
            )
            .unwrap();
        assert!(
            store
                .agent_tool_receipt(&current.id, "memory_list")
                .unwrap()
                .is_none()
        );
        drop(scoped);
        drop(store);
        let db = Store::open(&path).unwrap();
        assert_eq!(db.compact_revisions(&current.id).unwrap().len(), 2);
        assert_eq!(db.original_result(&current.id, 0).unwrap(), source);
        assert_eq!(db.context(&c.id, 64000).unwrap().len(), 31);
        assert_eq!(crate::continuity::excerpt("a🦀", 3), "a");
    }
    #[test]
    fn durable_history_restart_retry_and_idempotency() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chat.sqlite");
        let store = Store::open(&path).unwrap();
        let a = store.create_conversation("A", "mock").unwrap();
        let b = store.create_conversation("B", "mock").unwrap();
        let request = input("Original user message");
        let first = start(&store, &a.id, &request);
        assert!(matches!(
            store.begin(&a.id, &request).unwrap(),
            Begin::Existing(_)
        ));
        assert!(matches!(
            store.begin(&a.id, &input("second")),
            Err(StoreError::Conflict)
        ));
        assert!(matches!(
            store.begin(&b.id, &request),
            Err(StoreError::Conflict)
        ));
        store.checkpoint(&first.id, "partial response").unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.conversations().unwrap().len(), 2);
        assert_eq!(store.turn(&first.id).unwrap().status, "failed");
        assert_eq!(store.turn(&first.id).unwrap().text, "partial response");
        let mut retry = input("");
        retry.retry_of = Some(first.id);
        let attempt = start(&store, &a.id, &retry);
        let usage = TokenUsage {
            prompt_tokens: Some(12),
            output_tokens: Some(8),
            ..Default::default()
        };
        store.record_usage(&attempt.id, &usage).unwrap();
        store
            .finish(&attempt.id, "committed", "Final response", None)
            .unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.turn(&attempt.id).unwrap().usage, Some(usage.clone()));
        let messages = store.messages(&a.id, i64::MAX, 100).unwrap();
        assert_eq!(messages.len(), 3);
        assert_eq!(messages.iter().filter(|m| m.role == "user").count(), 1);
        assert_eq!(messages[2].text, "Final response");
        assert_eq!(messages[2].usage, Some(usage));
        assert!(store.messages(&b.id, i64::MAX, 100).unwrap().is_empty());
        store.delete_conversation(&a.id).unwrap();
        assert!(matches!(
            store.messages(&a.id, i64::MAX, 100),
            Err(StoreError::NotFound)
        ));
    }
    #[test]
    fn bounded_context_preserves_original_history() {
        let store = Store::memory().unwrap();
        let c = store.create_conversation("Long chat", "mock").unwrap();
        for _ in 0..100 {
            let turn = start(&store, &c.id, &input(&"a".repeat(100)));
            store
                .finish(&turn.id, "committed", &"b".repeat(100), None)
                .unwrap();
        }
        let turn = start(&store, &c.id, &input("latest")).id;
        let recent = store.context(&c.id, 400).unwrap();
        assert_eq!(recent.last().unwrap().text, "latest");
        assert!(recent.iter().map(|m| m.text.len() + 16).sum::<usize>() <= 400);
        assert_eq!(store.messages(&c.id, i64::MAX, 1000).unwrap().len(), 202);
        store.finish(&turn, "cancelled", "", None).unwrap();
    }

    #[test]
    fn migrates_existing_v1_database_and_excludes_second_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        let id = Uuid::new_v4().to_string();
        conn.execute("INSERT INTO conversations (id,workspace_id,title,profile_id,created_at) VALUES (?1,?2,'Legacy','mock',0)",params![id,PERSONAL]).unwrap();
        drop(conn);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.conversations().unwrap()[0].id, id);
        assert_eq!(
            store
                .db()
                .unwrap()
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            17
        );
        assert!(Store::open(&path).is_err());
        drop(store);
        assert_eq!(
            Store::open(&path).unwrap().conversations().unwrap()[0].id,
            id
        );
    }

    #[test]
    fn migrates_v04_archive_acknowledgements_without_rewriting_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v04.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        for migration in [
            include_str!("../migrations/002_devices.sql"),
            include_str!("../migrations/003_memory.sql"),
            include_str!("../migrations/004_profiles.sql"),
            include_str!("../migrations/005_memory_references.sql"),
            include_str!("../migrations/006_token_usage.sql"),
            include_str!("../migrations/007_workspaces.sql"),
            include_str!("../migrations/008_archive_outbox.sql"),
        ] {
            conn.execute_batch(migration).unwrap();
        }
        conn.pragma_update(None, "user_version", 8).unwrap();
        conn.execute("INSERT INTO conversations (id,workspace_id,title,profile_id,created_at) VALUES ('old','personal','Legacy archive','mock',1)",[]).unwrap();
        conn.execute("INSERT INTO messages(id,conversation_id,role,text,status,created_at) VALUES ('old-message','old','user','Original','committed',1)",[]).unwrap();
        let sequence: i64 = conn
            .query_row(
                "SELECT sequence FROM messages WHERE id='old-message'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let payload=serde_json::json!({"id":"old-message","conversation_id":"old","sequence":sequence,"role":"user","text":"Original","status":"committed","created_at":1}).to_string();
        let digest = crate::archive::checksum(&payload);
        conn.execute("UPDATE archive_outbox SET acknowledged_revision=revision,acknowledged_digest=?1 WHERE kind='message' AND record_id='old-message'",[&digest]).unwrap();
        drop(conn);
        let store = Store::open(&path).unwrap();
        let messages = store.messages("old", i64::MAX, 20).unwrap();
        assert_eq!(messages[0].text, "Original");
        assert!(messages[0].attachments.is_empty());
        assert!(
            store
                .verified_archive_record("message", "old-message", 1, &digest, &payload)
                .unwrap()
        );
    }
    #[test]
    fn migrates_v2_device_and_history_without_replacing_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v2.sqlite");
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch(SCHEMA).unwrap();
        connection
            .execute_batch(include_str!("../migrations/002_devices.sql"))
            .unwrap();
        connection.pragma_update(None, "user_version", 2).unwrap();
        let token = crate::devices::random_token();
        let hash = crate::devices::digest(&token);
        let id = Uuid::new_v4().to_string();
        let timestamp = now();
        connection.execute("INSERT INTO devices(id,label,scope,token_hash,created_at,expires_at) VALUES(?1,'Fixture','client',?2,?3,?4)",params![id,hash.as_slice(),timestamp,timestamp+3600]).unwrap();
        connection.execute("INSERT INTO conversations(id,workspace_id,title,profile_id,created_at) VALUES ('fixture','personal','Existing','custom',?1)",[timestamp]).unwrap();
        connection.execute("INSERT INTO messages(id,conversation_id,role,text,status,created_at) VALUES ('message','fixture','user','Original text','committed',?1)",[timestamp]).unwrap();
        drop(connection);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.authenticate_device(&token).unwrap().unwrap().id, id);
        assert_eq!(
            store.messages("fixture", i64::MAX, 10).unwrap()[0].text,
            "Original text"
        );
        assert_eq!(store.conversations().unwrap()[0].profile_id, "custom");
        assert!(store.personal_memory().list().unwrap().is_empty());
    }
}
