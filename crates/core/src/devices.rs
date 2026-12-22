use crate::store::{Store, StoreError};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Client,
    Worker,
    DeviceAgent,
}
impl Scope {
    fn as_str(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Worker => "worker",
            Self::DeviceAgent => "device_agent",
        }
    }
    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "worker" => Ok(Self::Worker),
            "client" => Ok(Self::Client),
            "device_agent" => Ok(Self::DeviceAgent),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub label: String,
    pub scope: Scope,
    pub expires_at: i64,
    pub revoked: bool,
}
#[derive(Serialize, Deserialize)]
pub struct Session {
    pub device: Device,
    pub token: String,
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub fn random_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
pub fn digest(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}

impl Store {
    pub fn issue_device(&self, label: &str, scope: Scope) -> Result<Session, StoreError> {
        let token = random_token();
        let hash = digest(&token);
        let id = Uuid::new_v4().to_string();
        let created = now();
        let expires = created + 86400;
        self.db()?.execute("INSERT INTO devices(id,label,scope,token_hash,created_at,expires_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![id,label,scope.as_str(),hash.as_slice(),created,expires])?;
        Ok(Session {
            device: Device {
                id,
                label: label.into(),
                scope,
                expires_at: expires,
                revoked: false,
            },
            token,
        })
    }
    pub fn authenticate_device(&self, token: &str) -> Result<Option<Device>, StoreError> {
        if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let hash = digest(token);
        Ok(self.db()?.query_row("SELECT id,label,scope,expires_at,revoked_at IS NOT NULL FROM devices WHERE token_hash=?1 AND revoked_at IS NULL AND expires_at>?2",
            params![hash.as_slice(),now()],device).optional()?)
    }
    pub fn device_active(&self, id: &str) -> Result<bool, StoreError> {
        Ok(self.db()?.query_row("SELECT EXISTS(SELECT 1 FROM devices WHERE id=?1 AND revoked_at IS NULL AND expires_at>?2)",params![id,now()],|r|r.get(0))?)
    }
    pub fn devices(&self) -> Result<Vec<Device>, StoreError> {
        let db = self.db()?;
        let mut s=db.prepare("SELECT id,label,scope,expires_at,revoked_at IS NOT NULL FROM devices ORDER BY created_at DESC").map_err(StoreError::from)?;
        Ok(s.query_map([], device)?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn revoke_device(&self, id: &str) -> Result<bool, StoreError> {
        Ok(self.db()?.execute(
            "UPDATE devices SET revoked_at=?1 WHERE id=?2 AND revoked_at IS NULL",
            params![now(), id],
        )? == 1)
    }
}
fn device(row: &rusqlite::Row<'_>) -> rusqlite::Result<Device> {
    Ok(Device {
        id: row.get(0)?,
        label: row.get(1)?,
        scope: Scope::parse(&row.get::<_, String>(2)?)?,
        expires_at: row.get(3)?,
        revoked: row.get(4)?,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persisted_token_scope_and_revocation() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.db");
        let store = Store::open(&file).unwrap();
        let session = store.issue_device("Synthetic", Scope::Worker).unwrap();
        assert_eq!(
            store
                .authenticate_device(&session.token)
                .unwrap()
                .unwrap()
                .scope,
            Scope::Worker
        );
        assert!(
            store
                .authenticate_device(&random_token())
                .unwrap()
                .is_none()
        );
        drop(store);
        let store = Store::open(&file).unwrap();
        assert!(store.device_active(&session.device.id).unwrap());
        assert!(store.revoke_device(&session.device.id).unwrap());
        assert!(store.authenticate_device(&session.token).unwrap().is_none());
    }
    #[test]
    fn expired_device_is_rejected() {
        let store = Store::memory().unwrap();
        let session = store.issue_device("Synthetic", Scope::Client).unwrap();
        store
            .db()
            .unwrap()
            .execute(
                "UPDATE devices SET expires_at=0 WHERE id=?1",
                [&session.device.id],
            )
            .unwrap();
        assert!(!store.device_active(&session.device.id).unwrap());
        assert!(store.authenticate_device(&session.token).unwrap().is_none());
    }
}
