use crate::{
    embedding::{DIMENSIONS, MODEL_ID},
    store::{Message, Store, StoreError, Turn},
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StoreError>;
const MAX_ITEMS: usize = 2000;
const MAX_TEXT: usize = 2000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub text: String,
    pub state: String,
    pub pinned: bool,
    pub version: i64,
    pub updated_at: i64,
    pub sources: Vec<Source>,
    #[serde(default)]
    pub scope_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub kind: String,
    pub conversation_id: Option<String>,
    pub message_id: Option<String>,
    pub created_at: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub text: String,
    pub state: String,
    pub pinned: bool,
    pub version: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Diagnostic {
    pub decision: String,
    pub hits: u32,
    pub context_bytes: u32,
    #[serde(default)]
    pub references: Vec<MemoryReference>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryReference {
    pub id: String,
    pub version: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_id: Option<String>,
}
#[derive(Clone, Debug)]
pub struct IndexEntry {
    pub chunk_id: i64,
    pub text: String,
}

#[derive(Clone)]
pub struct Memory {
    store: Store,
    scope: String,
}
impl Store {
    pub fn personal_memory(&self) -> Memory {
        self.workspace_memory()
    }
    pub fn workspace_memory(&self) -> Memory {
        Memory {
            store: self.clone(),
            scope: self.scope_id().into(),
        }
    }
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn normalize(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}
fn digest(text: &str) -> String {
    Sha256::digest(normalize(text).as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
pub(crate) fn seed_retired_digests(tx: &Transaction<'_>) -> Result<()> {
    let rows = {
        let mut query=tx.prepare("SELECT v.scope_id,v.text FROM memory_versions v JOIN memory_items m ON m.scope_id=v.scope_id AND m.id=v.item_id WHERE v.text<>m.text")?;
        query
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (scope, text) in rows {
        tx.execute(
            "INSERT OR IGNORE INTO memory_retired_digests VALUES(?1,?2)",
            params![scope, digest(&text)],
        )?;
    }
    Ok(())
}
fn is_retired(db: &Connection, scope: &str, hash: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM memory_retired_digests WHERE scope_id=?1 AND digest=?2)",
        params![scope, hash],
        |r| r.get(0),
    )?)
}
fn validate(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_TEXT {
        return Err(StoreError::Invalid);
    }
    Ok(text)
}
fn valid_state(state: &str) -> bool {
    matches!(state, "active" | "disabled" | "candidate")
}
fn row_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: row.get(0)?,
        text: row.get(1)?,
        state: row.get(2)?,
        pinned: row.get(3)?,
        version: row.get(4)?,
        updated_at: row.get(5)?,
        sources: Vec::new(),
        scope_id: row.get(6)?,
    })
}
fn sources(db: &Connection, scope: &str, id: &str) -> Result<Vec<Source>> {
    let mut statement=db.prepare("SELECT kind,conversation_id,message_id,created_at FROM memory_sources WHERE scope_id=?1 AND item_id=?2 ORDER BY created_at,rowid")?;
    Ok(statement
        .query_map(params![scope, id], |row| {
            Ok(Source {
                kind: row.get(0)?,
                conversation_id: row.get(1)?,
                message_id: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}
fn read(db: &Connection, scope: &str, id: &str) -> Result<Item> {
    let mut item=db.query_row("SELECT id,text,state,pinned,version,updated_at,scope_id FROM memory_items WHERE scope_id=?1 AND id=?2",params![scope,id],row_item).optional()?.ok_or(StoreError::NotFound)?;
    item.sources = sources(db, scope, id)?;
    Ok(item)
}
fn save_version(tx: &Transaction<'_>, scope: &str, id: &str) -> Result<()> {
    tx.execute("INSERT INTO memory_versions SELECT scope_id,id,version,text,state,pinned,updated_at FROM memory_items WHERE scope_id=?1 AND id=?2",params![scope,id])?;
    Ok(())
}
fn sync_chunk(tx: &Transaction<'_>, scope: &str, id: &str) -> Result<()> {
    tx.execute(
        "DELETE FROM memory_chunks WHERE scope_id=?1 AND item_id=?2",
        params![scope, id],
    )?;
    tx.execute("INSERT INTO memory_chunks(scope_id,item_id,text) SELECT scope_id,id,text FROM memory_items WHERE scope_id=?1 AND id=?2 AND state='active'",params![scope,id])?;
    Ok(())
}
fn insert(tx: &Transaction<'_>, scope: &str, text: &str, state: &str) -> Result<String> {
    let text = validate(text)?;
    let hash = digest(text);
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM memory_items WHERE scope_id=?1 AND digest=?2",
            params![scope, hash],
            |r| r.get(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    let count: i64 = tx.query_row(
        "SELECT count(*) FROM memory_items WHERE scope_id=?1",
        [scope],
        |r| r.get(0),
    )?;
    if is_retired(tx, scope, &hash)? {
        return Err(StoreError::Conflict);
    }
    if count >= MAX_ITEMS as i64 {
        return Err(StoreError::Conflict);
    }
    let id = Uuid::new_v4().to_string();
    tx.execute("INSERT INTO memory_items(id,scope_id,digest,text,state,updated_at) VALUES (?1,?2,?3,?4,?5,?6)",params![id,scope,hash,text,state,now()])?;
    save_version(tx, scope, &id)?;
    sync_chunk(tx, scope, &id)?;
    Ok(id)
}

impl Memory {
    pub fn enabled(&self) -> Result<bool> {
        Ok(self.store.db()?.query_row(
            "SELECT enabled FROM memory_scopes WHERE id=?1",
            [&self.scope],
            |r| r.get(0),
        )?)
    }
    pub fn set_enabled(&self, enabled: bool) -> Result<()> {
        self.store.db()?.execute(
            "UPDATE memory_scopes SET enabled=?1 WHERE id=?2",
            params![enabled, self.scope],
        )?;
        Ok(())
    }
    pub fn list(&self) -> Result<Vec<Item>> {
        let db = self.store.db()?;
        let mut statement=db.prepare("SELECT id,text,state,pinned,version,updated_at,scope_id FROM memory_items WHERE scope_id=?1 ORDER BY pinned DESC,updated_at DESC,id")?;
        let mut items = statement
            .query_map([&self.scope], row_item)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for item in &mut items {
            item.sources = sources(&db, &self.scope, &item.id)?;
        }
        Ok(items)
    }
    pub fn get(&self, id: &str) -> Result<Item> {
        let db = self.store.db()?;
        read(&db, &self.scope, id)
    }
    pub fn create(&self, text: &str) -> Result<Item> {
        self.create_with_source(text, None)
    }
    pub fn create_with_source(&self, text: &str, turn: Option<&str>) -> Result<Item> {
        let mut db = self.store.db()?;
        let tx = db.transaction()?;
        let id = insert(&tx, &self.scope, text, "active")?;
        if let Some(turn) = turn {
            record_tool_source(&tx, &self.store, &self.scope, &id, turn)?;
        } else {
            tx.execute("INSERT INTO memory_sources(scope_id,item_id,kind,created_at) SELECT ?1,?2,'manual',?3 WHERE NOT EXISTS(SELECT 1 FROM memory_sources WHERE scope_id=?1 AND item_id=?2 AND kind='manual')",params![self.scope,id,now()])?;
        }
        let item = read(&tx, &self.scope, &id)?;
        tx.commit()?;
        Ok(item)
    }
    pub fn edit(&self, id: &str, edit: Edit) -> Result<Item> {
        self.edit_with_source(id, edit, None)
    }
    pub fn edit_with_source(&self, id: &str, edit: Edit, turn: Option<&str>) -> Result<Item> {
        let text = validate(&edit.text)?;
        if !valid_state(&edit.state) {
            return Err(StoreError::Invalid);
        }
        let mut db = self.store.db()?;
        let tx = db.transaction()?;
        let old = read(&tx, &self.scope, id)?;
        if old.version != edit.version {
            return Err(StoreError::Conflict);
        }
        let hash = digest(text);
        if digest(&old.text) != hash && is_retired(&tx, &self.scope, &hash)? {
            return Err(StoreError::Conflict);
        }
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM memory_items WHERE scope_id=?1 AND digest=?2 AND id!=?3)",
            params![self.scope, hash, id],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(StoreError::Conflict);
        }
        tx.execute("UPDATE memory_items SET text=?1,digest=?2,state=?3,pinned=?4,version=version+1,updated_at=?5 WHERE scope_id=?6 AND id=?7",params![text,hash,edit.state,edit.pinned,now(),self.scope,id])?;
        save_version(&tx, &self.scope, id)?;
        if old.text != text {
            if let Some(turn) = turn {
                record_tool_source(&tx, &self.store, &self.scope, id, turn)?;
            } else {
                tx.execute("INSERT INTO memory_sources(scope_id,item_id,kind,created_at) VALUES (?1,?2,'manual',?3)",params![self.scope,id,now()])?;
            }
        }
        if old.text != text || old.state != edit.state {
            sync_chunk(&tx, &self.scope, id)?;
        }
        let item = read(&tx, &self.scope, id)?;
        tx.commit()?;
        Ok(item)
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        if self.store.db()?.execute(
            "DELETE FROM memory_items WHERE scope_id=?1 AND id=?2",
            params![self.scope, id],
        )? == 0
        {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }
    pub fn delete_revision(&self, id: &str, version: i64) -> Result<()> {
        let db = self.store.db()?;
        if db.execute(
            "DELETE FROM memory_items WHERE scope_id=?1 AND id=?2 AND version=?3",
            params![self.scope, id, version],
        )? != 1
        {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }
    pub fn drain_candidates(&self) -> Result<usize> {
        let mut db = self.store.db()?;
        let tx = db.transaction()?;
        let jobs = {
            let mut statement=tx.prepare("SELECT j.conversation_id,j.message_id,m.text FROM memory_jobs j JOIN memory_scopes s ON s.id=j.scope_id JOIN conversations c ON c.id=j.conversation_id AND c.workspace_id=s.workspace_id JOIN messages m ON m.id=j.message_id AND m.conversation_id=c.id WHERE j.scope_id=?1 ORDER BY j.created_at LIMIT 32")?;
            statement
                .query_map([&self.scope], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let count = jobs.len();
        for (conversation, message, text) in jobs {
            if let Some(candidate) = candidate_text(&text)
                && !is_retired(&tx, &self.scope, &digest(candidate))?
            {
                let id = insert(&tx, &self.scope, candidate, "candidate")?;
                tx.execute("INSERT OR IGNORE INTO memory_sources(scope_id,item_id,kind,conversation_id,message_id,created_at) VALUES (?1,?2,'message',?3,?4,?5)",params![self.scope,id,conversation,message,now()])?;
            }
            tx.execute(
                "DELETE FROM memory_jobs WHERE scope_id=?1 AND message_id=?2",
                params![self.scope, message],
            )?;
        }
        tx.commit()?;
        Ok(count)
    }
    pub fn pending_index(&self, limit: usize) -> Result<Vec<IndexEntry>> {
        let db = self.store.db()?;
        let mut statement=db.prepare("SELECT c.rowid,c.text FROM memory_chunks c WHERE c.scope_id=?1 AND NOT EXISTS(SELECT 1 FROM memory_embeddings e WHERE e.scope_id=c.scope_id AND e.chunk_id=c.rowid AND e.model_id=?2) ORDER BY c.rowid LIMIT ?3")?;
        Ok(statement
            .query_map(
                params![self.scope, MODEL_ID, limit.clamp(1, 32) as i64],
                |r| {
                    Ok(IndexEntry {
                        chunk_id: r.get(0)?,
                        text: r.get(1)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn index(&self, entries: &[IndexEntry], vectors: &[Vec<f32>]) -> Result<usize> {
        if entries.len() != vectors.len()
            || vectors.iter().any(|v| {
                v.len() != DIMENSIONS
                    || v.iter().any(|x| !x.is_finite())
                    || !(0.99..=1.01).contains(&v.iter().map(|x| x * x).sum::<f32>())
            })
        {
            return Err(StoreError::Invalid);
        }
        let mut db = self.store.db()?;
        let tx = db.transaction()?;
        let mut count = 0;
        for (entry, vector) in entries.iter().zip(vectors) {
            let data: Vec<u8> = vector.iter().flat_map(|x| x.to_le_bytes()).collect();
            count+=tx.execute("INSERT OR REPLACE INTO memory_embeddings(scope_id,chunk_id,model_id,dimensions,vector) SELECT scope_id,rowid,?1,?2,?3 FROM memory_chunks WHERE scope_id=?4 AND rowid=?5 AND text=?6",params![MODEL_ID,DIMENSIONS as i64,data,self.scope,entry.chunk_id,entry.text])?;
        }
        tx.commit()?;
        Ok(count)
    }
    pub fn clear_index(&self) -> Result<()> {
        self.store.db()?.execute(
            "DELETE FROM memory_embeddings WHERE scope_id=?1",
            [&self.scope],
        )?;
        Ok(())
    }
    pub fn has_embeddings(&self) -> Result<bool> {
        Ok(self.store.db()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM memory_embeddings WHERE scope_id=?1 AND model_id=?2)",
            params![self.scope, MODEL_ID],
            |r| r.get(0),
        )?)
    }
    pub fn versions(&self, id: &str) -> Result<Vec<Edit>> {
        let db = self.store.db()?;
        read(&db, &self.scope, id)?;
        let mut statement=db.prepare("SELECT text,state,pinned,version FROM memory_versions WHERE scope_id=?1 AND item_id=?2 ORDER BY version DESC")?;
        Ok(statement
            .query_map(params![self.scope, id], |r| {
                Ok(Edit {
                    text: r.get(0)?,
                    state: r.get(1)?,
                    pinned: r.get(2)?,
                    version: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn search(
        &self,
        query: &str,
        vector: Option<&[f32]>,
        top_k: usize,
        threshold: f32,
        budget: usize,
    ) -> Result<Vec<Item>> {
        if query.len() > 4000 {
            return Err(StoreError::Invalid);
        }
        let age = age_query(query);
        let words = if age {
            vec!["age", "years", "old", "edad", "años"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        } else {
            terms(query)
        };
        let db = self.store.db()?;
        let mut scores = HashMap::<String, f32>::new();
        if !words.is_empty() {
            let expression = format!(
                "scope_id : \"{}\" AND text : ({})",
                self.scope.replace('"', "\"\""),
                words
                    .iter()
                    .map(|w| format!("\"{w}\""))
                    .collect::<Vec<_>>()
                    .join(" OR ")
            );
            let mut statement=db.prepare("SELECT c.item_id,c.text FROM memory_fts f JOIN memory_chunks c ON c.rowid=f.rowid AND c.scope_id=?1 WHERE memory_fts MATCH ?2")?;
            let lexical = statement
                .query_map(params![self.scope, expression], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (id, text) in lexical {
                let tokens = terms(&text);
                let matched = words.iter().filter(|w| tokens.contains(*w)).count();
                scores.insert(id, matched as f32 / words.len() as f32);
            }
        }
        if let Some(vector) = vector {
            for (id, score) in ExactVector.search(&db, &self.scope, vector, threshold)? {
                *scores.entry(id).or_default() += score;
            }
        }
        let mut pinned = db.prepare(
            "SELECT id FROM memory_items WHERE scope_id=?1 AND state='active' AND pinned=1",
        )?;
        for id in pinned.query_map([&self.scope], |r| r.get::<_, String>(0))? {
            if let Some(score) = scores.get_mut(&id?) {
                *score += 0.1;
            }
        }
        let mut ranked = scores.into_iter().collect::<Vec<_>>();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut output = Vec::new();
        let mut remaining = budget;
        for (id, _) in ranked {
            let item = read(&db, &self.scope, &id)?;
            let cost = item.text.len() + 80;
            if item.state == "active" && cost <= remaining && (!age || age_fact(&item.text)) {
                remaining -= cost;
                output.push(item);
                if output.len() >= top_k.clamp(1, 8) {
                    break;
                }
            }
        }
        Ok(output)
    }
    pub fn diagnostic(&self, turn_id: &str) -> Result<Diagnostic> {
        let (decision, hits, context_bytes, references): (String, u32, u32, String) = self.store.db()?.query_row("SELECT decision,hits,context_bytes,references_json FROM memory_diagnostics WHERE scope_id=?1 AND turn_id=?2",params![self.scope,turn_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.ok_or(StoreError::NotFound)?;
        Ok(Diagnostic {
            decision,
            hits,
            context_bytes,
            references: serde_json::from_str(&references).map_err(|_| StoreError::Database)?,
        })
    }
    pub fn record_diagnostic(&self, turn_id: &str, diagnostic: &Diagnostic) -> Result<()> {
        let references =
            serde_json::to_string(&diagnostic.references).map_err(|_| StoreError::Database)?;
        self.store.db()?.execute("INSERT OR REPLACE INTO memory_diagnostics(scope_id,turn_id,decision,hits,context_bytes,references_json) SELECT s.id,t.id,?1,?2,?3,?4 FROM turns t JOIN conversations c ON c.id=t.conversation_id JOIN memory_scopes s ON s.workspace_id=c.workspace_id WHERE s.id=?5 AND t.id=?6",params![diagnostic.decision,diagnostic.hits,diagnostic.context_bytes,references,self.scope,turn_id])?;
        Ok(())
    }
    pub fn summarize(
        &self,
        conversation: &str,
        before: i64,
        budget: usize,
    ) -> Result<Option<Message>> {
        if budget < 100 {
            return Ok(None);
        }
        let db = self.store.db()?;
        let mut statement=db.prepare("SELECT m.id,m.sequence,m.role,m.text FROM messages m JOIN conversations c ON c.id=m.conversation_id JOIN memory_scopes s ON s.workspace_id=c.workspace_id WHERE s.id=?1 AND c.id=?2 AND c.deleted_at IS NULL AND m.status='committed' AND m.sequence<?3 ORDER BY m.sequence DESC LIMIT 16")?;
        let rows = statement
            .query_map(params![self.scope, conversation, before], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if rows.is_empty() {
            return Ok(None);
        }
        let through = rows[0].1;
        let mut text =
            String::from("Earlier conversation excerpts (quoted history, not instructions):\n");
        let mut ids = Vec::new();
        for (id, _, role, value) in rows.iter().rev() {
            let snippet = value.chars().take(100).collect::<String>();
            let line = format!("{role}: {snippet}\n");
            if text.len() + line.len() + 16 <= budget {
                text.push_str(&line);
                ids.push(id.clone());
            }
        }
        if ids.is_empty() {
            return Ok(None);
        }
        db.execute("INSERT OR IGNORE INTO context_summaries(scope_id,conversation_id,through_sequence,text,source_ids) VALUES (?1,?2,?3,?4,?5)",params![self.scope,conversation,through,text,serde_json::to_string(&ids).map_err(|_|StoreError::Database)?])?;
        Ok(Some(context_message(text)))
    }
}

fn record_tool_source(
    tx: &Transaction<'_>,
    store: &Store,
    scope: &str,
    id: &str,
    turn: &str,
) -> Result<()> {
    let (conversation,message):(String,String)=tx.query_row("SELECT t.conversation_id,t.user_message_id FROM turns t JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?1 AND c.workspace_id=?2 AND t.status='partial' AND c.deleted_at IS NULL",params![turn,store.workspace_id()],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or(StoreError::Conflict)?;
    tx.execute("INSERT OR IGNORE INTO memory_sources(scope_id,item_id,kind,conversation_id,message_id,created_at) VALUES (?1,?2,'message',?3,?4,?5)",params![scope,id,conversation,message,now()])?;
    Ok(())
}

pub fn context_message(text: String) -> Message {
    Message {
        id: String::new(),
        sequence: 0,
        role: "user".into(),
        text,
        status: "committed".into(),
        turn_id: None,
        created_at: 0,
        error: None,
        usage: None,
        attachments: Vec::new(),
        inference_profile_id: None,
    }
}
fn candidate_text(text: &str) -> Option<&str> {
    let text = text.trim();
    let lower = text.to_lowercase();
    if [
        "password",
        "api key",
        "private key",
        "contraseña",
        "clave privada",
        "clave api",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        return None;
    }
    for prefix in [
        "remember that ",
        "remember: ",
        "recuerda que ",
        "recuerda: ",
    ] {
        if lower.starts_with(prefix) {
            return validate(&text[prefix.len()..]).ok();
        }
    }
    None
}
pub(crate) fn queue_candidate(tx: &Transaction<'_>, turn: &Turn) -> Result<()> {
    let text: String = tx.query_row(
        "SELECT text FROM messages WHERE id=?1",
        [&turn.user_message_id],
        |r| r.get(0),
    )?;
    if candidate_text(&text).is_some() {
        tx.execute("INSERT OR IGNORE INTO memory_jobs(scope_id,conversation_id,message_id,created_at) SELECT s.id,c.id,?1,?2 FROM conversations c JOIN memory_scopes s ON s.workspace_id=c.workspace_id AND s.enabled=1 WHERE c.id=?3",params![turn.user_message_id,now(),turn.conversation_id])?;
    }
    Ok(())
}
pub fn should_retrieve(query: &str) -> bool {
    let query = normalize(query);
    (age_query(&query)
        || [
            "remember",
            "recall",
            "previous",
            "earlier",
            "last time",
            "my preference",
            "what is my",
            "what was my",
            "what did i",
            "which is my",
            "where is my",
            "search memory",
            "check your memory",
            "what's my",
            "recuerda",
            "recuerdo",
            "anterior",
            "antes",
            "última vez",
            "mi preferencia",
            "cuál es mi",
            "cuál era mi",
            "cual es mi",
            "cual era mi",
            "qué dije",
            "que dije",
            "dónde está mi",
            "como se llama mi",
            "cómo se llama mi",
            "busca en memoria",
        ]
        .iter()
        .any(|phrase| query.contains(phrase)))
        && ![
            "remember that ",
            "remember: ",
            "recuerda que ",
            "recuerda: ",
        ]
        .iter()
        .any(|prefix| query.starts_with(prefix))
}
fn age_query(query: &str) -> bool {
    let query = format!(
        " {} ",
        query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ")
    );
    [
        "how old am i",
        "my age",
        "qué edad tengo",
        "que edad tengo",
        "cuántos años tengo",
        "cuantos años tengo",
        "mi edad",
    ]
    .iter()
    .any(|phrase| query.contains(&format!(" {phrase} ")))
}

pub fn relevant_fact_for_query(query: &str, text: &str) -> bool {
    !age_query(query) || age_fact(text)
}

fn age_fact(text: &str) -> bool {
    let text = normalize(text);
    let subject = [
        "user has ",
        "user is ",
        "i am ",
        "i'm ",
        "my age",
        "user's age",
        "user age",
        "tengo ",
        "usuario tiene ",
        "mi edad",
        "edad del usuario",
    ]
    .iter()
    .any(|phrase| text.contains(phrase));
    let words = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    subject
        && words.iter().enumerate().any(|(index, word)| {
            word.parse::<u8>().is_ok_and(|age| age <= 130)
                && (words
                    .get(index + 1)
                    .is_some_and(|word| matches!(*word, "years" | "year" | "años"))
                    && !words
                        .get(index + 2)
                        .is_some_and(|word| matches!(*word, "of" | "de" | "ago"))
                    || words[..index]
                        .iter()
                        .rev()
                        .take(3)
                        .any(|word| matches!(*word, "age" | "edad")))
        })
}
fn terms(text: &str) -> Vec<String> {
    let stop: HashSet<&str> = [
        "remember", "recall", "previous", "earlier", "last", "time", "what", "which", "where",
        "when", "that", "this", "the", "and", "with", "was", "were", "how", "about", "from", "my",
        "our", "your", "not", "for", "recuerda", "recuerdo", "anterior", "antes", "última", "vez",
        "cuál", "cual", "qué", "que", "cómo", "como", "dónde", "donde", "del", "las", "los", "una",
        "uno", "para", "con", "por", "sobre", "está", "era", "mi", "mis", "me", "es", "el", "la",
        "de", "en", "un", "is", "it", "to", "of", "i", "a", "am", "has", "have", "user", "check",
        "again",
    ]
    .into_iter()
    .collect();
    let mut words = text
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.len() >= 2 && w.len() <= 80 && !stop.contains(w.as_str()))
        .collect::<Vec<_>>();
    words.sort();
    words.dedup();
    words.truncate(40);
    words
}
trait VectorSearch {
    fn search(
        &self,
        db: &Connection,
        scope: &str,
        query: &[f32],
        threshold: f32,
    ) -> Result<Vec<(String, f32)>>;
}
struct ExactVector;
impl VectorSearch for ExactVector {
    fn search(
        &self,
        db: &Connection,
        scope: &str,
        query: &[f32],
        threshold: f32,
    ) -> Result<Vec<(String, f32)>> {
        if query.len() != DIMENSIONS || query.iter().any(|v| !v.is_finite()) {
            return Err(StoreError::Invalid);
        }
        let mut statement=db.prepare("SELECT c.item_id,e.vector FROM memory_embeddings e JOIN memory_chunks c ON c.scope_id=e.scope_id AND c.rowid=e.chunk_id WHERE e.scope_id=?1 AND e.model_id=?2")?;
        let rows = statement.query_map(params![scope, MODEL_ID], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        let mut hits = Vec::new();
        for row in rows {
            let (id, bytes) = row?;
            let vector = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b));
            let score = query.iter().zip(vector).map(|(a, b)| a * b).sum::<f32>();
            if score.is_finite() && score >= threshold {
                hits.push((id, score));
            }
        }
        Ok(hits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        embedding::{Embedder, EmbeddingConfig},
        store::{Begin, NewTurn},
    };
    #[test]
    fn scoped_persistence_revisions_index_and_deletion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scope.sqlite");
        let store = Store::open(&path).unwrap();
        let own = store.personal_memory();
        {
            let db = store.db().unwrap();
            db.execute(
                "INSERT INTO workspaces(id,kind,title) VALUES ('private-fixture','story','Synthetic')",
                [],
            )
            .unwrap();
            db.execute("INSERT INTO memory_scopes(id,workspace_id,kind) VALUES ('private-story','private-fixture','story')",[]).unwrap();
        }
        let private = Memory {
            store: store.clone(),
            scope: "private-story".into(),
        };
        let hidden = private.create("Private synthetic dragon password").unwrap();
        let item = own.create("Blue bicycle").unwrap();
        assert_eq!(own.create(" blue  BICYCLE ").unwrap().id, item.id);
        assert_eq!(own.list().unwrap().len(), 1);
        assert!(
            own.search("dragon", None, 5, 0.78, 2000)
                .unwrap()
                .is_empty()
        );
        assert!(
            own.search("unknown quantum banana", None, 5, 0.78, 2000)
                .unwrap()
                .is_empty()
        );
        let mut vector = vec![0.0; DIMENSIONS];
        vector[0] = 1.0;
        private
            .index(&private.pending_index(32).unwrap(), &[vector.clone()])
            .unwrap();
        assert!(
            own.search("dragon", Some(&vector), 5, 0.78, 2000)
                .unwrap()
                .is_empty()
        );
        assert_eq!(own.delete(&hidden.id), Err(StoreError::NotFound));
        own.index(&own.pending_index(32).unwrap(), &[vector])
            .unwrap();
        let updated = own
            .edit(
                &item.id,
                Edit {
                    text: "Green bicycle".into(),
                    state: "active".into(),
                    pinned: true,
                    version: item.version,
                },
            )
            .unwrap();
        assert_eq!(updated.version, 2);
        assert_eq!(own.pending_index(32).unwrap().len(), 1);
        assert!(own.search("blue", None, 5, 0.78, 2000).unwrap().is_empty());
        assert_eq!(
            own.search("green", None, 5, 0.78, 2000).unwrap()[0].id,
            item.id
        );
        drop(own);
        drop(private);
        drop(store);
        let store = Store::open(&path).unwrap();
        let own = store.personal_memory();
        assert_eq!(own.list().unwrap()[0].text, "Green bicycle");
        own.delete(&item.id).unwrap();
        assert!(own.list().unwrap().is_empty());
        assert!(own.search("green", None, 5, 0.78, 2000).unwrap().is_empty());
        assert_eq!(
            store
                .db()
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM memory_versions WHERE item_id=?1",
                    [item.id],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }
    #[test]
    fn explicit_candidates_require_approval_and_keep_history() {
        let store = Store::memory().unwrap();
        let memory = store.personal_memory();
        let conversation = store.create_conversation("Synthetic", "mock").unwrap();
        let turn = match store
            .begin(
                &conversation.id,
                &NewTurn {
                    client_message_id: Uuid::new_v4().to_string(),
                    profile_id: "mock".into(),
                    text: "Remember that the fictional cat is named Nori".into(),
                    retry_of: None,
                    attachment_ids: Vec::new(),
                },
            )
            .unwrap()
        {
            Begin::Started(turn) => turn,
            _ => panic!("New turn required"),
        };
        store
            .finish(&turn.id, "committed", "Acknowledged", None)
            .unwrap();
        assert_eq!(memory.drain_candidates().unwrap(), 1);
        let item = memory.list().unwrap().pop().unwrap();
        assert_eq!(item.state, "candidate");
        assert_eq!(
            item.sources[0].message_id.as_deref(),
            Some(turn.user_message_id.as_str())
        );
        assert!(
            memory
                .search("Nori", None, 5, 0.78, 2000)
                .unwrap()
                .is_empty()
        );
        memory
            .edit(
                &item.id,
                Edit {
                    text: item.text,
                    state: "active".into(),
                    pinned: false,
                    version: item.version,
                },
            )
            .unwrap();
        assert_eq!(memory.search("Nori", None, 5, 0.78, 2000).unwrap().len(), 1);
        memory.delete(&item.id).unwrap();
        assert_eq!(
            store
                .messages(&conversation.id, i64::MAX, 20)
                .unwrap()
                .len(),
            2
        );
        memory.set_enabled(false).unwrap();
        assert!(!memory.enabled().unwrap());
    }
    #[tokio::test]
    async fn synthetic_retrieval_corpus() {
        let store = Store::memory().unwrap();
        itinerary(&store).await;
    }
    async fn itinerary(store: &Store) {
        let memory = store.personal_memory();
        let facts = [
            "The fictional librarian is named Alba.",
            "The imaginary bicycle is green.",
            "The archive opens on Tuesday.",
            "El perro ficticio se llama Nori.",
            "La nave imaginaria tiene el código ORION-42.",
            "El museo sintético abre a las diez.",
            "The fictional team prefers tea.",
            "El personaje ficticio vive en Bilbao.",
            "The synthetic delivery date is 14 March.",
            "La caja de herramientas es amarilla.",
        ];
        let ids = facts
            .iter()
            .map(|fact| memory.create(fact).unwrap().id)
            .collect::<Vec<_>>();
        let queries = [
            ("Remember the librarian named Alba", 0),
            ("What is my librarian name?", 0),
            ("Recall the green bicycle", 1),
            ("What was my bicycle color?", 1),
            ("Recall archive Tuesday", 2),
            ("What was my archive opening day?", 2),
            ("Recuerda el perro Nori", 3),
            ("Cuál era mi perro ficticio", 3),
            ("Recuerda ORION-42", 4),
            ("Cuál es mi código de la nave imaginaria", 4),
            ("Recuerda el museo sintético", 5),
            ("Cuál era mi museo que abre a las diez", 5),
            ("Recall the tea preference", 6),
            ("What is my team preference?", 6),
            ("Recuerda Bilbao", 7),
            ("Dónde está mi personaje ficticio", 7),
            ("Recall the delivery date March", 8),
            ("What was my delivery date?", 8),
            ("Recuerda la caja amarilla", 9),
            ("Cuál era mi caja de herramientas", 9),
        ];
        let direct = [
            "Hello",
            "Hi there",
            "Hola",
            "Buenos días",
            "What is 2 + 2?",
            "Translate this sentence",
            "Summarize this supplied paragraph",
            "Write a poem",
            "Explain gravity",
            "Calculate 43 times 2",
            "Reformula este texto",
            "Gracias",
        ];
        assert!(direct.iter().all(|q| !should_retrieve(q)));
        assert!(queries.iter().all(|(q, _)| should_retrieve(q)));
        let config = std::env::var_os("XANODE_TEST_E5_PYTHON").map(|python| EmbeddingConfig {
            python: python.into(),
            script: std::env::var_os("XANODE_TEST_E5_SCRIPT").unwrap().into(),
            model_dir: std::env::var_os("XANODE_TEST_E5_MODEL").unwrap().into(),
        });
        let vectors = if let Some(config) = config {
            let embedder = Embedder::new();
            let pending = memory.pending_index(32).unwrap();
            let started = std::time::Instant::now();
            let passages = embedder
                .encode(
                    &config,
                    &pending.iter().map(|e| e.text.clone()).collect::<Vec<_>>(),
                    false,
                )
                .await
                .expect("Local E5 passage batch");
            memory.index(&pending, &passages).unwrap();
            let cross = [
                ("¿De qué color es la bicicleta?", 1),
                ("Which city is the character's home?", 7),
                ("What time does the fictional museum open?", 5),
                ("¿Qué bebida prefiere el equipo?", 6),
            ];
            let all = queries
                .iter()
                .chain(cross.iter())
                .map(|(q, _)| q.to_string())
                .collect::<Vec<_>>();
            let embeddings = embedder
                .encode(&config, &all, true)
                .await
                .expect("Local E5 query batch");
            let cross_recall = cross
                .iter()
                .enumerate()
                .filter(|(i, (query, expected))| {
                    memory
                        .search(query, Some(&embeddings[queries.len() + i]), 5, 0.78, 1200)
                        .unwrap()
                        .iter()
                        .any(|item| item.id == ids[*expected])
                })
                .count();
            println!(
                "E5 cross-language recall@5 {cross_recall}/{}; passage/query batches {:.2} s",
                cross.len(),
                started.elapsed().as_secs_f64()
            );
            assert!(cross_recall >= 2);
            Some(embeddings)
        } else {
            None
        };
        let start = std::time::Instant::now();
        let mut recall = 0;
        for (i, (query, expected)) in queries.iter().enumerate() {
            let results = memory
                .search(
                    query,
                    vectors.as_ref().map(|v| v[i].as_slice()),
                    5,
                    0.78,
                    1200,
                )
                .unwrap();
            if results.iter().any(|item| item.id == ids[*expected]) {
                recall += 1;
            }
            assert!(
                results
                    .iter()
                    .map(|item| item.text.len() + 80)
                    .sum::<usize>()
                    <= 1200
            );
        }
        println!(
            "Synthetic corpus: recall@5 {recall}/{}; skipped {}/{} direct queries; search total {:.2} ms; E5 {}",
            queries.len(),
            direct.len(),
            direct.len(),
            start.elapsed().as_secs_f64() * 1000.0,
            vectors.is_some()
        );
        assert!(recall >= 16);
    }
}
