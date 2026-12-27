use crate::store::{Store, StoreError};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecordKey {
    pub workspace_id: String,
    pub kind: String,
    pub record_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub key: RecordKey,
    pub revision: i64,
    pub previous_revision: i64,
    pub previous_digest: Option<String>,
    pub payload: String,
    pub digest: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ArchiveStatus {
    pub pending: i64,
    pub conflicts: i64,
    pub verified: i64,
    pub cached: i64,
}

pub fn checksum(payload: &str) -> String {
    Sha256::digest(payload.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn payload(db: &Connection, key: &RecordKey) -> Result<String> {
    let sql = match key.kind.as_str() {
        "workspace" => {
            "SELECT json_object('id',w.id,'kind',w.kind,'title',w.title,'archived',w.archived,'scope_id',s.id,'memory_enabled',s.enabled) FROM workspaces w JOIN memory_scopes s ON s.workspace_id=w.id WHERE w.id=?1 AND w.id=?2"
        }
        "conversation" => {
            "SELECT json_object('id',id,'workspace_id',workspace_id,'title',title,'profile_id',profile_id,'created_at',created_at,'deleted_at',deleted_at) FROM conversations WHERE workspace_id=?1 AND id=?2"
        }
        "message" => {
            "SELECT json_object('id',m.id,'conversation_id',m.conversation_id,'sequence',m.sequence,'role',m.role,'text',m.text,'status',m.status,'created_at',m.created_at) FROM messages m JOIN conversations c ON c.id=m.conversation_id WHERE c.workspace_id=?1 AND m.id=?2"
        }
        "turn" => {
            "SELECT json_object('id',t.id,'conversation_id',t.conversation_id,'user_message_id',t.user_message_id,'assistant_message_id',t.assistant_message_id,'profile_id',t.profile_id,'status',t.status,'error',t.error,'retry_of',t.retry_of,'usage',t.usage_json) FROM turns t JOIN conversations c ON c.id=t.conversation_id WHERE c.workspace_id=?1 AND t.id=?2"
        }
        "memory" => {
            "SELECT json_object('id',m.id,'scope_id',m.scope_id,'text',m.text,'state',m.state,'pinned',m.pinned,'version',m.version,'updated_at',m.updated_at,'sources',json((SELECT json_group_array(json_object('kind',kind,'conversation_id',conversation_id,'message_id',message_id,'created_at',created_at)) FROM memory_sources WHERE scope_id=m.scope_id AND item_id=m.id)),'versions',json((SELECT json_group_array(json_object('version',version,'text',text,'state',state,'pinned',pinned,'changed_at',changed_at)) FROM memory_versions WHERE scope_id=m.scope_id AND item_id=m.id))) FROM memory_items m JOIN memory_scopes s ON s.id=m.scope_id WHERE s.workspace_id=?1 AND m.id=?2"
        }
        "grant" => {
            "SELECT json_object('requester_id',requester_id,'target_id',target_id) FROM workspace_grants WHERE requester_id=?1 AND target_id=?2"
        }
        _ => return Err(StoreError::Invalid),
    };
    let Some(raw) = db
        .query_row(sql, params![key.workspace_id, key.record_id], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
    else {
        return Ok("null".into());
    };
    let mut value: Value = serde_json::from_str(&raw).map_err(|_| StoreError::Database)?;
    if key.kind == "message" {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let mut query=db.prepare("SELECT id,mime,width,height,original,NULL AS filename,position FROM attachments WHERE message_id=?1 UNION ALL SELECT id,'text/plain',0,0,original,filename,position FROM file_attachments WHERE message_id=?1 ORDER BY position")?;
        let attachments=query.query_map([&key.record_id],|row|{let mut attachment=serde_json::json!({"id":row.get::<_,String>(0)?,"mime":row.get::<_,String>(1)?,"width":row.get::<_,u32>(2)?,"height":row.get::<_,u32>(3)?,"original_base64":STANDARD.encode(row.get::<_,Vec<u8>>(4)?)});if let Some(filename)=row.get::<_,Option<String>>(5)?{attachment["filename"]=serde_json::json!(filename);}Ok(attachment)} )?.collect::<rusqlite::Result<Vec<_>>>()?;
        if !attachments.is_empty() {
            value["attachments"] = serde_json::json!(attachments);
        }
    }
    if key.kind == "turn" {
        // Evidence travels with the existing scoped, revisioned turn, never with credentials.
        for (field, sql) in [
            (
                "working_revisions",
                "SELECT json_group_array(json_object('revision',revision,'through',through_sequence,'evidence',json(evidence))) FROM context_revisions WHERE turn_id=?1",
            ),
            (
                "operation_results",
                "SELECT json_group_array(json_object('ordinal',ordinal,'operation',operation,'result',json(result))) FROM execution_evidence WHERE turn_id=?1",
            ),
        ] {
            let raw: String = db.query_row(sql, [&key.record_id], |row| row.get(0))?;
            if raw != "[]" {
                value[field] = serde_json::from_str(&raw).map_err(|_| StoreError::Database)?;
            }
        }
        let profile: Option<String> = db.query_row(
            "SELECT inference_profile_id FROM turns WHERE id=?1",
            [&key.record_id],
            |row| row.get(0),
        )?;
        if let Some(profile) = profile {
            value["inference_profile_id"] = serde_json::json!(profile);
        }
    }
    if key.kind == "memory" {
        let embedding = db.query_row("SELECT e.vector FROM memory_embeddings e JOIN memory_chunks c ON c.scope_id=e.scope_id AND c.rowid=e.chunk_id JOIN memory_scopes s ON s.id=c.scope_id WHERE s.workspace_id=?1 AND c.item_id=?2 AND e.model_id=?3",params![key.workspace_id,key.record_id,crate::embedding::MODEL_ID],|r|r.get::<_,Vec<u8>>(0)).optional()?;
        if let Some(bytes) = embedding {
            if bytes.len() != crate::embedding::DIMENSIONS * 4 {
                return Err(StoreError::Database);
            }
            let vector: Vec<f32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            if vector.iter().any(|v| !v.is_finite()) {
                return Err(StoreError::Database);
            }
            value["embedding"] = serde_json::json!(vector);
            value["embedding_model"] = serde_json::json!(crate::embedding::MODEL_ID);
        }
    }
    serde_json::to_string(&value).map_err(|_| StoreError::Database)
}

impl Store {
    pub fn archive_identity(&self) -> Result<String> {
        Ok(self
            .db()?
            .query_row("SELECT id FROM archive_identity", [], |r| r.get(0))?)
    }

    pub fn archive_status(&self) -> Result<ArchiveStatus> {
        let db = self.db()?;
        Ok(db.query_row("SELECT coalesce(sum(revision>acknowledged_revision AND conflicted=0),0),coalesce(sum(conflicted),0),coalesce(sum(revision=acknowledged_revision),0),(SELECT count(*) FROM archive_cache) FROM archive_outbox",[],|r|Ok(ArchiveStatus{pending:r.get(0)?,conflicts:r.get(1)?,verified:r.get(2)?,cached:r.get(3)?}))?)
    }

    pub fn stage_archive(&self) -> Result<Option<Transfer>> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let pending=tx.query_row("SELECT workspace_id,kind,record_id,revision,acknowledged_revision,pending_revision,pending_payload,pending_digest,acknowledged_digest FROM archive_outbox WHERE revision>acknowledged_revision AND conflicted=0 ORDER BY pending_revision IS NULL,kind,workspace_id,record_id LIMIT 1",[],|r|Ok((RecordKey{workspace_id:r.get(0)?,kind:r.get(1)?,record_id:r.get(2)?},r.get::<_,i64>(3)?,r.get::<_,i64>(4)?,r.get::<_,Option<i64>>(5)?,r.get::<_,Option<String>>(6)?,r.get::<_,Option<String>>(7)?,r.get::<_,Option<String>>(8)?))).optional()?;
        let Some((
            key,
            revision,
            previous_revision,
            pending_revision,
            pending_payload,
            pending_digest,
            previous_digest,
        )) = pending
        else {
            return Ok(None);
        };
        let (revision, payload, digest) = match (pending_revision, pending_payload, pending_digest)
        {
            (Some(revision), Some(payload), Some(digest)) => (revision, payload, digest),
            (None, None, None) => {
                let payload = payload(&tx, &key)?;
                let digest = checksum(&payload);
                tx.execute("UPDATE archive_outbox SET pending_revision=?4,pending_payload=?5,pending_digest=?6 WHERE workspace_id=?1 AND kind=?2 AND record_id=?3",params![key.workspace_id,key.kind,key.record_id,revision,payload,digest])?;
                (revision, payload, digest)
            }
            _ => return Err(StoreError::Database),
        };
        tx.commit()?;
        Ok(Some(Transfer {
            key,
            revision,
            previous_revision,
            previous_digest,
            payload,
            digest,
        }))
    }

    pub fn acknowledge_archive(&self, transfer: &Transfer) -> Result<()> {
        if checksum(&transfer.payload) != transfer.digest {
            return Err(StoreError::Invalid);
        }
        let changed=self.db()?.execute("UPDATE archive_outbox SET acknowledged_revision=?4,acknowledged_digest=?5,pending_revision=NULL,pending_payload=NULL,pending_digest=NULL WHERE workspace_id=?1 AND kind=?2 AND record_id=?3 AND pending_revision=?4 AND pending_digest=?5 AND acknowledged_revision=?6 AND acknowledged_digest IS ?7 AND conflicted=0",params![transfer.key.workspace_id,transfer.key.kind,transfer.key.record_id,transfer.revision,transfer.digest,transfer.previous_revision,transfer.previous_digest])?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    pub fn mark_archive_conflict(&self, transfer: &Transfer) -> Result<()> {
        let changed=self.db()?.execute("UPDATE archive_outbox SET conflicted=1 WHERE workspace_id=?1 AND kind=?2 AND record_id=?3 AND pending_revision=?4 AND pending_digest=?5",params![transfer.key.workspace_id,transfer.key.kind,transfer.key.record_id,transfer.revision,transfer.digest])?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    pub fn verified_memory(
        &self,
        id: &str,
        revision: i64,
        digest: &str,
        remote_payload: &str,
    ) -> Result<bool> {
        self.verified_archive_record("memory", id, revision, digest, remote_payload)
    }

    pub fn verified_archive_record(
        &self,
        kind: &str,
        id: &str,
        revision: i64,
        digest: &str,
        remote_payload: &str,
    ) -> Result<bool> {
        if checksum(remote_payload) != digest {
            return Ok(false);
        }
        let db = self.db()?;
        let key = RecordKey {
            workspace_id: self.workspace_id().into(),
            kind: kind.into(),
            record_id: id.into(),
        };
        let matched=db.query_row("SELECT EXISTS(SELECT 1 FROM archive_outbox WHERE workspace_id=?1 AND kind=?2 AND record_id=?3 AND revision=?4 AND acknowledged_revision=?4 AND acknowledged_digest=?5 AND conflicted=0)",params![key.workspace_id,key.kind,key.record_id,revision,digest],|r|r.get::<_,bool>(0))?;
        Ok(matched && payload(&db, &key)? == remote_payload)
    }

    pub fn cache_remote_memory(
        &self,
        id: &str,
        revision: i64,
        digest: &str,
        payload: &str,
        now: i64,
    ) -> Result<bool> {
        if !self.verified_memory(id, revision, digest, payload)? {
            return Ok(false);
        }
        let changed=self.db()?.execute("INSERT OR REPLACE INTO archive_cache(workspace_id,record_id,revision,payload,digest,received_at) SELECT ?1,?2,?3,?4,?5,?6 WHERE EXISTS(SELECT 1 FROM archive_outbox WHERE workspace_id=?1 AND kind='memory' AND record_id=?2 AND revision=?3 AND acknowledged_revision=?3 AND acknowledged_digest=?5 AND conflicted=0)",params![self.workspace_id(),id,revision,payload,digest,now])?;
        Ok(changed == 1)
    }

    pub fn evict_remote_cache(&self, cutoff: i64, enabled: bool) -> Result<usize> {
        if !enabled {
            return Ok(0);
        }
        Ok(self.db()?.execute("DELETE FROM archive_cache WHERE received_at<?1 AND EXISTS(SELECT 1 FROM archive_outbox o WHERE o.workspace_id=archive_cache.workspace_id AND o.kind='memory' AND o.record_id=archive_cache.record_id AND o.acknowledged_revision>=archive_cache.revision)",[cutoff])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_preserves_original_data_and_pending_archive() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.sqlite");
        let snapshot = dir.path().join("snapshot.sqlite");
        let store = Store::open(&source).unwrap();
        let item = store
            .workspace_memory()
            .create("Synthetic backup memory")
            .unwrap();
        let pending = store.stage_archive().unwrap().unwrap();
        store.snapshot(&snapshot).unwrap();
        assert!(store.snapshot(&snapshot).is_err());
        let restored = Store::open(&snapshot).unwrap();
        assert_eq!(restored.workspace_memory().list().unwrap()[0].id, item.id);
        assert_eq!(restored.stage_archive().unwrap().unwrap(), pending);
        drop(restored);
        drop(store);
        let offline = dir.path().join("offline.sqlite");
        Store::snapshot_file(&source, &offline).unwrap();
        Store::verify_snapshot(&offline).unwrap();
    }
    #[test]
    fn pending_transfers_are_immutable_and_revision_aware() {
        let store = Store::memory().unwrap();
        let item = store
            .workspace_memory()
            .create("Synthetic initial fact")
            .unwrap();
        let first = loop {
            let t = store.stage_archive().unwrap().unwrap();
            if t.key.kind == "memory" {
                break t;
            }
            store.acknowledge_archive(&t).unwrap();
        };
        let changed = store
            .workspace_memory()
            .edit(
                &item.id,
                crate::memory::Edit {
                    text: "Synthetic updated fact".into(),
                    state: "active".into(),
                    pinned: false,
                    version: item.version,
                },
            )
            .unwrap();
        assert_eq!(store.stage_archive().unwrap().unwrap(), first);
        store.acknowledge_archive(&first).unwrap();
        let second = store.stage_archive().unwrap().unwrap();
        assert_eq!(second.previous_revision, first.revision);
        assert!(second.revision > first.revision && second.payload.contains(&changed.text));
        store.acknowledge_archive(&second).unwrap();
        assert!(
            store
                .cache_remote_memory(
                    &item.id,
                    second.revision,
                    &second.digest,
                    &second.payload,
                    10
                )
                .unwrap()
        );
        assert_eq!(store.evict_remote_cache(20, false).unwrap(), 0);
        assert_eq!(store.evict_remote_cache(20, true).unwrap(), 1);
        store.workspace_memory().delete(&item.id).unwrap();
        let deleted = store.stage_archive().unwrap().unwrap();
        assert_eq!(deleted.payload, "null");
        assert!(
            !store
                .verified_memory(&item.id, second.revision, &second.digest, &second.payload)
                .unwrap()
        );
        store.mark_archive_conflict(&deleted).unwrap();
        assert_eq!(store.archive_status().unwrap().conflicts, 1);
    }
}
