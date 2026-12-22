use crate::{
    archive::checksum,
    devices::now,
    store::{Store, StoreError},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StoreError>;
pub const APPROVAL_SECONDS: i64 = 120;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewTurn;
    #[test]
    fn permissions_bind_workspace_arguments_revision_and_single_use() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("test.sqlite")).unwrap();
        let other = store
            .create_workspace("story", "Synthetic private story")
            .unwrap();
        let other = store.for_workspace(&other.id).unwrap();
        let conversation = store.create_conversation("Synthetic", "mock").unwrap();
        let turn = Uuid::new_v4().to_string();
        store
            .begin(
                &conversation.id,
                &NewTurn {
                    client_message_id: turn.clone(),
                    profile_id: "mock".into(),
                    text: "Synthetic fact".into(),
                    retry_of: None,
                    attachment_ids: vec![],
                },
            )
            .unwrap();
        let created = store
            .workspace_memory()
            .create("Synthetic original fact")
            .unwrap();
        let args =
            json!({"id":created.id,"version":created.version,"text":"Synthetic revised fact"});
        let op = MemoryOperation::parse("memory_update", &args).unwrap();
        assert!(op.execute(&store, false, &turn, 2048).is_err());
        assert!(op.execute(&other, true, &turn, 2048).is_err());
        assert!(
            MemoryOperation::parse(
                "memory_update",
                &json!({"id":created.id,"version":1,"text":"X","scope":"other"})
            )
            .is_err()
        );
        let request = store.propose_tool(&turn, "memory_update", &args).unwrap();
        let mut decision = Decision {
            approve: true,
            digest: "wrong".into(),
            nonce: request.nonce.clone(),
        };
        assert!(store.decide_tool(&request.id, &decision).is_err());
        decision.digest = request.digest.clone();
        assert!(other.decide_tool(&request.id, &decision).is_err());
        store.decide_tool(&request.id, &decision).unwrap();
        assert!(store.decide_tool(&request.id, &decision).is_err());
        store.claim_tool(&request.id).unwrap();
        assert!(store.claim_tool(&request.id).is_err());
        let result = op.execute(&store, true, &turn, 2048).unwrap();
        assert_eq!(result["success"], true);
        assert_eq!(result["status"], "updated");
        assert_eq!(result["version"], 2);
        assert!(matches!(
            op.execute(&store, true, &turn, 2048),
            Err(StoreError::MemoryRevision)
        ));
        assert!(
            store
                .workspace_memory()
                .get(&created.id)
                .unwrap()
                .sources
                .iter()
                .any(|source| source.message_id.as_deref()
                    == Some(&store.turn(&turn).unwrap().user_message_id))
        );
        store
            .finish_tool(&request.id, "completed", "completed")
            .unwrap();
        assert!(store.tool_request(&request.id).unwrap().arguments.is_none());
        assert!(op.execute(&store, true, &turn, 2048).is_err());
        assert!(
            store
                .workspace_memory()
                .create("synthetic original fact")
                .is_err()
        );
        let delete =
            MemoryOperation::parse("memory_delete", &json!({"id":created.id,"version":2})).unwrap();
        delete.execute(&store, true, &turn, 2048).unwrap();
        assert!(
            store
                .workspace_memory()
                .create("Synthetic revised fact")
                .is_err()
        );
        assert!(
            other
                .workspace_memory()
                .create("Synthetic revised fact")
                .is_ok()
        );
        let pending = store
            .propose_tool(&turn, "memory_create", &json!({"text":"Another fact"}))
            .unwrap();
        store
            .db()
            .unwrap()
            .execute(
                "UPDATE tool_requests SET expires_at=0 WHERE id=?1",
                [&pending.id],
            )
            .unwrap();
        assert!(
            store
                .decide_tool(
                    &pending.id,
                    &Decision {
                        approve: true,
                        digest: pending.digest,
                        nonce: pending.nonce
                    }
                )
                .is_err()
        );
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Activity {
    pub id: i64,
    pub kind: String,
    pub status: String,
    pub reference: Option<String>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolExchange {
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub results: Vec<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolRequest {
    pub id: String,
    pub turn_id: String,
    pub name: String,
    pub arguments: Option<Value>,
    pub digest: String,
    pub nonce: String,
    pub expires_at: i64,
    pub status: String,
    pub outcome: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub approve: bool,
    pub digest: String,
    pub nonce: String,
}

fn request_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ToolRequest> {
    let arguments: Option<String> = row.get(3)?;
    Ok(ToolRequest {
        id: row.get(0)?,
        turn_id: row.get(1)?,
        name: row.get(2)?,
        arguments: arguments
            .map(|v| serde_json::from_str(&v).map_err(|_| rusqlite::Error::InvalidQuery))
            .transpose()?,
        digest: row.get(4)?,
        nonce: row.get(5)?,
        expires_at: row.get(6)?,
        status: row.get(7)?,
        outcome: row.get(8)?,
    })
}
pub(crate) fn activity_rows(db: &rusqlite::Connection, turn: &str) -> Result<Vec<Activity>> {
    let mut query=db.prepare("SELECT id,kind,status,reference,created_at FROM turn_activity WHERE turn_id=?1 ORDER BY id")?;
    Ok(query
        .query_map([turn], |r| {
            Ok(Activity {
                id: r.get(0)?,
                kind: r.get(1)?,
                status: r.get(2)?,
                reference: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

impl Store {
    pub fn record_activity(
        &self,
        turn: &str,
        kind: &str,
        status: &str,
        reference: Option<&str>,
    ) -> Result<Activity> {
        // Callers provide only bounded, predefined labels and opaque identifiers.
        if kind.len() > 64 || status.len() > 64 || reference.is_some_and(|v| v.len() > 80) {
            return Err(StoreError::Invalid);
        }
        let db = self.db()?;
        let created_at = now();
        let rows=db.execute("INSERT INTO turn_activity(turn_id,kind,status,reference,created_at) SELECT t.id,?2,?3,?4,?5 FROM turns t JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?1 AND c.workspace_id=?6 AND c.deleted_at IS NULL AND (SELECT count(*) FROM turn_activity WHERE turn_id=t.id)<512",params![turn,kind,status,reference,created_at,self.workspace_id()])?;
        if rows != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(Activity {
            id: db.last_insert_rowid(),
            kind: kind.into(),
            status: status.into(),
            reference: reference.map(str::to_owned),
            created_at,
        })
    }
    pub fn propose_tool(&self, turn: &str, name: &str, arguments: &Value) -> Result<ToolRequest> {
        let args = arguments.to_string();
        if args.len() > 32768 || name.is_empty() || name.len() > 64 {
            return Err(StoreError::Invalid);
        }
        let nonce = crate::devices::random_token();
        let id = Uuid::new_v4().to_string();
        let digest = checksum(&format!(
            "{}\0{}\0{}\0{}\0{}",
            self.workspace_id(),
            turn,
            name,
            args,
            nonce
        ));
        let expires = now() + APPROVAL_SECONDS;
        let db = self.db()?;
        let rows=db.execute("INSERT INTO tool_requests(id,workspace_id,turn_id,name,arguments,digest,nonce,expires_at,status) SELECT ?1,?2,t.id,?4,?5,?6,?7,?8,'pending' FROM turns t JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?3 AND t.status='partial' AND c.workspace_id=?2 AND c.deleted_at IS NULL",params![id,self.workspace_id(),turn,name,args,digest,nonce,expires])?;
        if rows != 1 {
            return Err(StoreError::NotFound);
        }
        Ok(ToolRequest {
            id,
            turn_id: turn.into(),
            name: name.into(),
            arguments: Some(arguments.clone()),
            digest,
            nonce,
            expires_at: expires,
            status: "pending".into(),
            outcome: None,
        })
    }
    pub fn tool_request(&self, id: &str) -> Result<ToolRequest> {
        self.db()?.query_row("SELECT id,turn_id,name,arguments,digest,nonce,expires_at,status,outcome FROM tool_requests WHERE id=?1 AND workspace_id=?2",params![id,self.workspace_id()],request_row).optional()?.ok_or(StoreError::NotFound)
    }
    pub fn decide_tool(&self, id: &str, decision: &Decision) -> Result<()> {
        let db = self.db()?;
        let status = if decision.approve {
            "approved"
        } else {
            "denied"
        };
        let rows=db.execute("UPDATE tool_requests SET status=?1 WHERE id=?2 AND workspace_id=?3 AND status='pending' AND expires_at>?4 AND digest=?5 AND nonce=?6 AND EXISTS(SELECT 1 FROM turns t JOIN conversations c ON c.id=t.conversation_id WHERE t.id=tool_requests.turn_id AND t.status='partial' AND c.deleted_at IS NULL)",params![status,id,self.workspace_id(),now(),decision.digest,decision.nonce])?;
        if rows != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }
    pub fn claim_tool(&self, id: &str) -> Result<ToolRequest> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let rows=tx.execute("UPDATE tool_requests SET status='executing',nonce='' WHERE id=?1 AND workspace_id=?2 AND status='approved' AND expires_at>?3 AND EXISTS(SELECT 1 FROM turns WHERE id=tool_requests.turn_id AND status='partial')",params![id,self.workspace_id(),now()])?;
        if rows != 1 {
            return Err(StoreError::Conflict);
        }
        let request=tx.query_row("SELECT id,turn_id,name,arguments,digest,nonce,expires_at,status,outcome FROM tool_requests WHERE id=?1",[id],request_row)?;
        tx.commit()?;
        Ok(request)
    }
    pub fn finish_tool(&self, id: &str, status: &str, outcome: &str) -> Result<()> {
        if !matches!(
            status,
            "completed" | "failed" | "expired" | "cancelled" | "denied"
        ) || outcome.len() > 64
        {
            return Err(StoreError::Invalid);
        }
        let rows=self.db()?.execute("UPDATE tool_requests SET status=?1,outcome=?2,arguments=NULL,nonce='' WHERE id=?3 AND workspace_id=?4 AND status IN ('pending','approved','executing','denied')",params![status,outcome,id,self.workspace_id()])?;
        if rows != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }
}

pub(crate) fn schema(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"type":"function","function":{"name":name,"description":description,"parameters":{"type":"object","properties":properties,"required":required,"additionalProperties":false}}})
}
pub fn memory_definitions() -> Vec<Value> {
    let fact = json!({"type":"object","properties":{"subject":{"type":"string","enum":["user","assistant"]},"key":{"type":"string"},"value":{"type":"string"}},"required":["subject","key","value"],"additionalProperties":false});
    vec![
        schema(
            "memory_search",
            "Search approved memories accessible to this workspace",
            json!({"query":{"type":"string"}}),
            &["query"],
        ),
        schema(
            "memory_list",
            "List a page of current workspace approved memory records (default 5, max 10); search for a particular fact first",
            json!({"limit":{"type":"integer","minimum":1,"maximum":10},"offset":{"type":"integer","minimum":0}}),
            &[],
        ),
        schema(
            "memory_get",
            "Retrieve one current workspace approved memory by ID",
            json!({"id":{"type":"string"}}),
            &["id"],
        ),
        schema(
            "memory_create",
            "Propose a new memory for owner confirmation. Supply either text or a structured fact with explicit user or assistant subject, key and value.",
            json!({"text":{"type":"string"},"fact":fact}),
            &[],
        ),
        schema(
            "memory_update",
            "Propose rewriting the current memory revision. Supply exact ID and version from actual results and either text or structured fact.",
            json!({"id":{"type":"string"},"version":{"type":"integer"},"text":{"type":"string"},"fact":fact}),
            &["id", "version"],
        ),
        schema(
            "memory_delete",
            "Propose deletion of a current memory revision for owner confirmation",
            json!({"id":{"type":"string"},"version":{"type":"integer"}}),
            &["id", "version"],
        ),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    query: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    #[serde(default = "default_memory_limit")]
    limit: usize,
    #[serde(default)]
    offset: usize,
}
fn default_memory_limit() -> usize {
    5
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    text: Option<String>,
    fact: Option<crate::facts::PersonalFact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    id: String,
    version: i64,
    text: Option<String>,
    fact: Option<crate::facts::PersonalFact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Delete {
    id: String,
    version: i64,
}

#[derive(Debug)]
pub enum MemoryOperation {
    Search(String),
    List {
        limit: usize,
        offset: usize,
    },
    Get(String),
    Create(String),
    Update {
        id: String,
        version: i64,
        text: String,
    },
    Delete {
        id: String,
        version: i64,
    },
}
fn parse<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|_| StoreError::Invalid)
}
fn valid_text(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.len() <= limit
}
fn memory_text(text: Option<String>, fact: Option<crate::facts::PersonalFact>) -> Result<String> {
    match (text, fact) {
        (Some(text), None) => Ok(text),
        (None, Some(fact)) => fact
            .normalized()
            .map(|f| f.encoded())
            .ok_or(StoreError::Invalid),
        _ => Err(StoreError::Invalid),
    }
}
impl MemoryOperation {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Search(_) => "memory_search",
            Self::List { .. } => "memory_list",
            Self::Get(_) => "memory_get",
            Self::Create(_) => "memory_create",
            Self::Update { .. } => "memory_update",
            Self::Delete { .. } => "memory_delete",
        }
    }
    pub fn preview(&self, store: &Store, arguments: &Value) -> Result<Value> {
        self.validate_revision(store)?;
        let previous = match self {
            Self::Update { id, version, text } => {
                let item = store.workspace_memory().get(id)?;
                Some(store.workspace_memory().validate_edit(
                    id,
                    &crate::memory::Edit {
                        text: text.clone(),
                        state: item.state,
                        pinned: item.pinned,
                        version: *version,
                    },
                )?)
            }
            Self::Delete { id, .. } => Some(store.workspace_memory().get(id)?),
            _ => None,
        };
        Ok(json!({"requested":arguments,"previous":previous}))
    }
    pub fn parse(name: &str, args: &Value) -> Result<Self> {
        let operation = match name {
            "memory_search" => Self::Search(parse::<Query>(args)?.query),
            "memory_list" => {
                let x: List = parse(args)?;
                Self::List {
                    limit: x.limit,
                    offset: x.offset,
                }
            }
            "memory_get" => Self::Get(parse::<Id>(args)?.id),
            "memory_create" => {
                let x: Create = parse(args)?;
                Self::Create(memory_text(x.text, x.fact)?)
            }
            "memory_update" => {
                let x: Update = parse(args)?;
                Self::Update {
                    id: x.id,
                    version: x.version,
                    text: memory_text(x.text, x.fact)?,
                }
            }
            "memory_delete" => {
                let x: Delete = parse(args)?;
                Self::Delete {
                    id: x.id,
                    version: x.version,
                }
            }
            _ => return Err(StoreError::NotFound),
        };
        let valid = match &operation {
            Self::Search(q) => valid_text(q, 4000),
            Self::List { limit, offset } => (1..=10).contains(limit) && *offset <= 2000,
            Self::Get(id) => Uuid::parse_str(id).is_ok(),
            Self::Create(text) => valid_text(text, 2000),
            Self::Update { id, version, text } => {
                Uuid::parse_str(id).is_ok() && *version > 0 && valid_text(text, 2000)
            }
            Self::Delete { id, version } => Uuid::parse_str(id).is_ok() && *version > 0,
        };
        if !valid {
            return Err(StoreError::Invalid);
        }
        Ok(operation)
    }
    pub fn requires_approval(&self) -> bool {
        matches!(
            self,
            Self::Create(_) | Self::Update { .. } | Self::Delete { .. }
        )
    }
    pub fn validate_revision(&self, store: &Store) -> Result<()> {
        if let Self::Update { id, version, .. } | Self::Delete { id, version } = self {
            let item = store.workspace_memory().get(id)?;
            if item.version != *version || item.state != "active" {
                return Err(if item.version != *version {
                    StoreError::MemoryRevision
                } else {
                    StoreError::MemoryDisabled
                });
            }
        }
        Ok(())
    }
    pub fn execute(
        &self,
        store: &Store,
        approved: bool,
        turn: &str,
        budget: usize,
    ) -> Result<Value> {
        let memory = store.workspace_memory();
        if self.requires_approval() && !approved {
            return Err(StoreError::Conflict);
        }
        if !memory.enabled()? {
            return Err(StoreError::MemoryDisabled);
        }
        self.validate_revision(store)?;
        match self {
            Self::Search(_) => Err(StoreError::Invalid), // Core performs the existing hybrid scoped search asynchronously.
            Self::List { limit, offset } => {
                Ok(compact_memories(memory.list()?, *offset, *limit, budget))
            }
            Self::Get(id) => {
                let item = memory.get(id)?;
                if item.state != "active" {
                    return Err(StoreError::NotFound);
                }
                Ok(item.tool_value())
            }
            Self::Create(text) => {
                let (item, status) = memory.create_with_outcome(text, Some(turn))?;
                let mut result = item.tool_value();
                result["status"] = json!(status);
                result["success"] = json!(true);
                result["modified"] = json!(status != "already_present");
                Ok(result)
            }
            Self::Update { id, version, text } => {
                let item = memory.get(id)?;
                let updated = memory.edit_with_source(
                    id,
                    crate::memory::Edit {
                        text: text.clone(),
                        state: item.state,
                        pinned: item.pinned,
                        version: *version,
                    },
                    Some(turn),
                )?;
                let modified = updated.version != *version;
                let mut result = updated.tool_value();
                result["success"] = json!(true);
                result["status"] = json!(if modified { "updated" } else { "unchanged" });
                result["modified"] = json!(modified);
                Ok(result)
            }
            Self::Delete { id, version } => {
                memory.delete_revision(id, *version)?;
                Ok(
                    json!({"success":true,"modified":true,"status":"deleted","deleted":true,"id":id,"version":version}),
                )
            }
        }
    }
}

/// Send whole records only, with bounded output and an explicit continuation offset.
pub fn compact_memories(
    items: Vec<crate::memory::Item>,
    offset: usize,
    limit: usize,
    budget: usize,
) -> Value {
    let mut identities = std::collections::HashSet::new();
    let records = items
        .into_iter()
        .filter(|item| {
            item.state == "active" && identities.insert((item.scope_id.clone(), item.identity()))
        })
        .collect::<Vec<_>>();
    let total = records.len();
    let mut selected = Vec::new();
    let mut used = 120usize;
    for item in records.into_iter().skip(offset).take(limit) {
        let compact = item.tool_value();
        let cost = compact.to_string().len() + 1;
        if used + cost > budget {
            break;
        }
        used += cost;
        selected.push(compact);
    }
    if selected.is_empty() && offset < total {
        return json!({"error":"tool_result_too_large","detail":"Search a narrower fact or retrieve its ID directly."});
    }
    let next = offset + selected.len();
    json!({"items":selected,"next_offset":(next<total).then_some(next)})
}
