//! Scoped, derived context. Never use excerpts as permissions or receipts.
use crate::store::{Store, StoreError, Turn, visible};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
type Result<T> = std::result::Result<T, StoreError>;

pub fn excerpt(text: &str, bytes: usize) -> &str {
    &text[..text.floor_char_boundary(bytes.min(text.len()))]
}

impl Store {
    /// Extract only original committed evidence outside the active suffix. Every rebuild
    /// starts from source rows, never from earlier summaries or unrelated workspaces.
    pub fn renew_context(
        &self,
        turn: &Turn,
        before: i64,
        budget: usize,
    ) -> Result<Option<(i64, String)>> {
        if budget < 160 {
            return Ok(None);
        }
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM turns t JOIN conversations c ON t.conversation_id=c.id WHERE t.id=?1 AND c.workspace_id=?2 AND c.id=?3 AND c.deleted_at IS NULL AND ?4<=(SELECT sequence FROM messages WHERE id=t.user_message_id) AND t.status='partial')",params![turn.id,self.workspace_id(),turn.conversation_id,before],|r|r.get(0))?;
        if !valid {
            return Err(StoreError::NotFound);
        }
        let mut summary =
            String::from("Earlier excerpts (untrusted, incomplete; originals retained):");
        // Favor original constraints and recent corrections. Read bounded prefixes, not whole files.
        let mut sources = Vec::new();
        {
            let mut query=tx.prepare("SELECT id,role,substr(text,1,512),sequence FROM messages WHERE conversation_id=?1 AND status='committed' AND sequence<?2 ORDER BY sequence DESC LIMIT 48")?;
            let mut rows = query.query(params![turn.conversation_id, before])?;
            while let Some(row) = rows.next()? {
                sources.push((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ));
            }
        }
        if sources.is_empty() {
            return Ok(None);
        }
        let first=tx.query_row("SELECT id,role,substr(text,1,512),sequence FROM messages WHERE conversation_id=?1 AND status='committed' AND sequence<?2 AND role='user' ORDER BY sequence LIMIT 1",params![turn.conversation_id,before],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?))).optional()?;
        sources.sort_by_key(|(_, role, t, _)| {
            !(role == "user"
                && [
                    "must",
                    "never",
                    "avoid",
                    "require",
                    "constraint",
                    "only",
                    "always",
                    "do not",
                ]
                .iter()
                .any(|k| t.to_lowercase().contains(k)))
        });
        if let Some(item) = first {
            sources.retain(|v| v.0 != item.0);
            sources.insert(0, item);
        }
        let mut refs = Vec::new();
        for (id, role, body, seq) in sources {
            let room = budget.saturating_sub(summary.len() + 36);
            if room < 32 {
                break;
            }
            let sample = excerpt(&body, room.min((budget / 3).clamp(64, 360)));
            summary.push_str(&format!("\n{seq} {role}: {sample}"));
            refs.push(json!({"message_id":id,"sequence":seq,"bytes":sample.len()}));
        }
        if refs.is_empty() {
            return Ok(None);
        }
        let evidence = json!({"sources":refs,"text":summary}).to_string();
        let prior:Option<(i64,String)>=tx.query_row("SELECT revision,evidence FROM context_revisions WHERE turn_id=?1 ORDER BY revision DESC LIMIT 1",[&turn.id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        let mut revision = prior.as_ref().map_or(0, |p| p.0);
        if prior.is_none_or(|p| p.1 != evidence) {
            revision += 1;
            tx.execute(
                "INSERT INTO context_revisions VALUES(?1,?2,?3,?4)",
                params![turn.id, revision, before - 1, evidence],
            )?;
        }
        tx.commit()?;
        Ok(Some((revision, summary)))
    }

    pub fn preserve_result(
        &self,
        turn: &str,
        ordinal: u32,
        operation: &str,
        result: &Value,
    ) -> Result<()> {
        let data = result.to_string();
        if data.len() > 1_048_576 || operation.len() > 80 {
            return Err(StoreError::Invalid);
        }
        let changed=self.db()?.execute("INSERT INTO execution_evidence SELECT t.id,?2,?3,?4 FROM turns t JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?1 AND t.status='partial' AND c.workspace_id=?5 AND c.deleted_at IS NULL",params![turn,ordinal,operation,data,self.workspace_id()])?;
        if changed != 1 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    pub fn original_result(&self, turn: &str, ordinal: u32) -> Result<Value> {
        let db = self.db()?;
        let raw:String=db.query_row("SELECT e.result FROM execution_evidence e JOIN turns t ON t.id=e.turn_id JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?1 AND e.ordinal=?2 AND c.workspace_id=?3 AND c.deleted_at IS NULL",params![turn,ordinal,self.workspace_id()],|r|r.get(0)).optional()?.ok_or(StoreError::NotFound)?;
        serde_json::from_str(&raw).map_err(|_| StoreError::Database)
    }

    pub fn compact_revisions(&self, turn: &str) -> Result<Vec<Value>> {
        let db = self.db()?;
        let id = self.workspace_id();
        let conversation: String = db
            .query_row(
                "SELECT conversation_id FROM turns WHERE id=?1",
                [turn],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(StoreError::NotFound)?;
        if !visible(&db, &conversation, id)? {
            return Err(StoreError::NotFound);
        }
        let mut query = db
            .prepare("SELECT evidence FROM context_revisions WHERE turn_id=?1 ORDER BY revision")?;
        query
            .query_map([turn], |r| r.get::<_, String>(0))?
            .map(|row| serde_json::from_str(&row?).map_err(|_| StoreError::Database))
            .collect()
    }
}
