use crate::{
    archive::{Transfer, checksum},
    embedding::{DIMENSIONS, MODEL_ID},
    memory::Item,
    store::Store,
};
use native_tls::{Certificate, TlsConnector};
use postgres_native_tls::MakeTlsConnector;
use serde::Deserialize;
use serde_json::Value;
use std::{
    net::IpAddr,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio_postgres::{Client, config::SslMode};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ArchiveConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password_env: String,
    pub ca_file: PathBuf,
    #[serde(default = "default_interval")]
    pub sync_interval_seconds: u64,
    #[serde(default = "default_retention")]
    pub cache_retention_days: u64,
    #[serde(default)]
    pub automatic_cache_eviction: bool,
}
fn default_interval() -> u64 {
    10
}
fn default_retention() -> u64 {
    30
}
impl ArchiveConfig {
    pub fn validate(&self) -> bool {
        !self.host.is_empty()
            && self.host.len() <= 253
            && self
                .host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
            && self.port != 0
            && !self.database.is_empty()
            && !self.user.is_empty()
            && !self.password_env.is_empty()
            && self
                .password_env
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && self.ca_file.is_absolute()
            && (1..=3600).contains(&self.sync_interval_seconds)
            && (1..=36500).contains(&self.cache_retention_days)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveError {
    Unavailable,
    Configuration,
    Integrity,
    Conflict,
    Storage,
}
type Result<T> = std::result::Result<T, ArchiveError>;
impl From<crate::store::StoreError> for ArchiveError {
    fn from(_: crate::store::StoreError) -> Self {
        Self::Storage
    }
}
impl From<tokio_postgres::Error> for ArchiveError {
    fn from(_: tokio_postgres::Error) -> Self {
        Self::Unavailable
    }
}

fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            v.is_loopback()
                || v.is_private()
                || v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1])
        }
        IpAddr::V6(v) => v.is_loopback() || v.is_unique_local(),
    }
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Clone)]
pub struct RemoteArchive {
    config: ArchiveConfig,
    owner: String,
}
impl RemoteArchive {
    pub fn new(config: ArchiveConfig, store: &Store) -> Result<Self> {
        if !config.validate() {
            return Err(ArchiveError::Configuration);
        }
        Ok(Self {
            config,
            owner: store.archive_identity()?,
        })
    }
    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.config.sync_interval_seconds)
    }

    async fn connect(&self) -> Result<Client> {
        let addresses = tokio::time::timeout(
            Duration::from_secs(3),
            tokio::net::lookup_host((self.config.host.as_str(), self.config.port)),
        )
        .await
        .map_err(|_| ArchiveError::Unavailable)?
        .map_err(|_| ArchiveError::Unavailable)?;
        let address = addresses
            .into_iter()
            .find(|a| private(a.ip()))
            .ok_or(ArchiveError::Configuration)?;
        let password =
            std::env::var(&self.config.password_env).map_err(|_| ArchiveError::Configuration)?;
        if password.is_empty() {
            return Err(ArchiveError::Configuration);
        }
        let pem = std::fs::read(&self.config.ca_file).map_err(|_| ArchiveError::Configuration)?;
        let certificate = Certificate::from_pem(&pem).map_err(|_| ArchiveError::Configuration)?;
        let tls = TlsConnector::builder()
            .disable_built_in_roots(true)
            .add_root_certificate(certificate)
            .build()
            .map_err(|_| ArchiveError::Configuration)?;
        let mut config = tokio_postgres::Config::new();
        config
            .host(&self.config.host)
            .hostaddr(address.ip())
            .port(self.config.port)
            .dbname(&self.config.database)
            .user(&self.config.user)
            .password(password)
            .ssl_mode(SslMode::Require)
            .connect_timeout(Duration::from_secs(3));
        let (client, connection) = tokio::time::timeout(
            Duration::from_secs(5),
            config.connect(MakeTlsConnector::new(tls)),
        )
        .await
        .map_err(|_| ArchiveError::Unavailable)??;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        let version: i32 = tokio::time::timeout(
            Duration::from_secs(3),
            client.query_one(
                "SELECT version FROM xanode.schema_version WHERE singleton=true",
                &[],
            ),
        )
        .await
        .map_err(|_| ArchiveError::Unavailable)??
        .get(0);
        if version != 1 {
            return Err(ArchiveError::Configuration);
        }
        client
            .query_one(
                "SELECT set_config('xanode.owner_id',$1,false)",
                &[&self.owner],
            )
            .await?;
        Ok(client)
    }

    pub async fn sync_once(&self, store: &Store) -> Result<usize> {
        let cutoff = now().saturating_sub((self.config.cache_retention_days * 86400) as i64);
        store.evict_remote_cache(cutoff, self.config.automatic_cache_eviction)?;
        let Some(mut pending) = store.stage_archive()? else {
            return Ok(0);
        };
        let mut client = self.connect().await?;
        let mut count = 0;
        for _ in 0..64 {
            match tokio::time::timeout(Duration::from_secs(10), self.write(&mut client, &pending))
                .await
                .map_err(|_| ArchiveError::Unavailable)?
            {
                Ok(()) => {
                    store.acknowledge_archive(&pending)?;
                    count += 1;
                }
                Err(ArchiveError::Conflict | ArchiveError::Integrity) => {
                    store.mark_archive_conflict(&pending)?
                }
                Err(error) => return Err(error),
            }
            let Some(next) = store.stage_archive()? else {
                break;
            };
            pending = next;
        }
        Ok(count)
    }

    async fn write(&self, client: &mut Client, transfer: &Transfer) -> Result<()> {
        if checksum(&transfer.payload) != transfer.digest {
            return Err(ArchiveError::Integrity);
        }
        let value: Value =
            serde_json::from_str(&transfer.payload).map_err(|_| ArchiveError::Integrity)?;
        let deleted = value.is_null();
        let memory_text = value["text"]
            .as_str()
            .filter(|_| transfer.key.kind == "memory");
        let memory_state = value["state"]
            .as_str()
            .filter(|_| transfer.key.kind == "memory");
        let embedding_model = value["embedding_model"].as_str();
        let vector = value.get("embedding").map(Value::to_string);
        let key = &transfer.key;
        let tx = client.transaction().await?;
        tx.query_one(
            "SELECT set_config('xanode.workspace_id',$1,true)",
            &[&key.workspace_id],
        )
        .await?;
        let existing=tx.query_opt("SELECT revision,digest,payload FROM xanode.records WHERE owner_id=$1 AND workspace_id=$2 AND kind=$3 AND record_id=$4 FOR UPDATE",&[&self.owner,&key.workspace_id,&key.kind,&key.record_id]).await?;
        let already = if let Some(row) = existing {
            let revision: i64 = row.get(0);
            let digest: String = row.get(1);
            let payload: String = row.get(2);
            if revision == transfer.revision
                && digest == transfer.digest
                && payload == transfer.payload
            {
                true
            } else if revision == transfer.previous_revision
                && revision < transfer.revision
                && transfer.previous_digest.as_deref() == Some(digest.as_str())
                && checksum(&payload) == digest
            {
                false
            } else {
                return Err(ArchiveError::Conflict);
            }
        } else {
            if transfer.previous_revision != 0 {
                return Err(ArchiveError::Conflict);
            }
            false
        };
        if !already {
            let rows=tx.execute("INSERT INTO xanode.records(owner_id,workspace_id,kind,record_id,revision,digest,payload,deleted,memory_text,memory_state,embedding_model,embedding) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12::text::vector) ON CONFLICT(owner_id,workspace_id,kind,record_id) DO UPDATE SET revision=excluded.revision,digest=excluded.digest,payload=excluded.payload,deleted=excluded.deleted,memory_text=excluded.memory_text,memory_state=excluded.memory_state,embedding_model=excluded.embedding_model,embedding=excluded.embedding WHERE xanode.records.revision=$13",&[&self.owner,&key.workspace_id,&key.kind,&key.record_id,&transfer.revision,&transfer.digest,&transfer.payload,&deleted,&memory_text,&memory_state,&embedding_model,&vector,&transfer.previous_revision]).await?;
            if rows != 1 {
                return Err(ArchiveError::Conflict);
            }
        }
        let row=tx.query_one("SELECT revision,digest,payload,embedding::text,deleted,memory_text,memory_state,embedding_model FROM xanode.records WHERE owner_id=$1 AND workspace_id=$2 AND kind=$3 AND record_id=$4",&[&self.owner,&key.workspace_id,&key.kind,&key.record_id]).await?;
        let remote_vector: Option<String> = row.get(3);
        let vector_matches = match (remote_vector, vector) {
            (None, None) => true,
            (Some(remote), Some(local)) => {
                match (
                    serde_json::from_str::<Vec<f32>>(&remote),
                    serde_json::from_str::<Vec<f32>>(&local),
                ) {
                    (Ok(a), Ok(b)) => a == b,
                    _ => false,
                }
            }
            _ => false,
        };
        if row.get::<_, i64>(0) != transfer.revision
            || row.get::<_, String>(1) != transfer.digest
            || row.get::<_, String>(2) != transfer.payload
            || !vector_matches
            || row.get::<_, bool>(4) != deleted
            || row.get::<_, Option<String>>(5).as_deref() != memory_text
            || row.get::<_, Option<String>>(6).as_deref() != memory_state
            || row.get::<_, Option<String>>(7).as_deref() != embedding_model
        {
            return Err(ArchiveError::Integrity);
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn search(
        &self,
        store: &Store,
        vector: &[f32],
        threshold: f32,
        limit: usize,
    ) -> Result<Vec<Item>> {
        if vector.len() != DIMENSIONS
            || vector.iter().any(|v| !v.is_finite())
            || !(0.0..=1.0).contains(&threshold)
        {
            return Err(ArchiveError::Configuration);
        }
        let client = self.connect().await?;
        client
            .query_one(
                "SELECT set_config('xanode.workspace_id',$1,false)",
                &[&store.workspace_id()],
            )
            .await?;
        let vector = serde_json::to_string(vector).map_err(|_| ArchiveError::Integrity)?;
        let limit = limit.clamp(1, 8) as i64;
        let rows=tokio::time::timeout(Duration::from_secs(3),client.query("SELECT record_id,revision,digest,payload FROM xanode.records WHERE owner_id=$1 AND workspace_id=$2 AND kind='memory' AND NOT deleted AND memory_state='active' AND embedding_model=$3 AND embedding IS NOT NULL AND 1-(embedding <=> $4::text::vector)>=$5::float8 ORDER BY embedding <=> $4::text::vector,record_id LIMIT $6",&[&self.owner,&store.workspace_id(),&MODEL_ID,&vector,&f64::from(threshold),&limit])).await.map_err(|_|ArchiveError::Unavailable)??;
        let mut items = Vec::new();
        for row in rows {
            let id: String = row.get(0);
            let revision: i64 = row.get(1);
            let digest: String = row.get(2);
            let payload: String = row.get(3);
            if !store.cache_remote_memory(&id, revision, &digest, &payload, now())? {
                continue;
            }
            let mut value: Value =
                serde_json::from_str(&payload).map_err(|_| ArchiveError::Integrity)?;
            let pinned = value["pinned"].as_i64().ok_or(ArchiveError::Integrity)? != 0;
            value["pinned"] = Value::Bool(pinned);
            let item: Item = serde_json::from_value(value).map_err(|_| ArchiveError::Integrity)?;
            if item.state == "active" && item.scope_id == store.scope_id() {
                items.push(item);
            }
        }
        Ok(items)
    }

    pub async fn fetch(&self, store: &Store, kind: &str, id: &str) -> Result<Option<Value>> {
        let client = self.connect().await?;
        client
            .query_one(
                "SELECT set_config('xanode.workspace_id',$1,false)",
                &[&store.workspace_id()],
            )
            .await?;
        let row=tokio::time::timeout(Duration::from_secs(3),client.query_opt("SELECT revision,digest,payload FROM xanode.records WHERE owner_id=$1 AND workspace_id=$2 AND kind=$3 AND record_id=$4 AND NOT deleted",&[&self.owner,&store.workspace_id(),&kind,&id])).await.map_err(|_|ArchiveError::Unavailable)??;
        let Some(row) = row else {
            return Ok(None);
        };
        let revision: i64 = row.get(0);
        let digest: String = row.get(1);
        let payload: String = row.get(2);
        if !store.verified_archive_record(kind, id, revision, &digest, &payload)? {
            return Ok(None);
        }
        Ok(Some(
            serde_json::from_str(&payload).map_err(|_| ArchiveError::Integrity)?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn postgres_archive_integration() {
        let Some(path) = std::env::var_os("XANODE_TEST_ARCHIVE_CONFIG") else {
            eprintln!("PostgreSQL fixture not configured");
            return;
        };
        let config: ArchiveConfig =
            toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.sqlite");
        let store = Store::open(&path).unwrap();
        let project = store
            .create_workspace("project", "Synthetic project")
            .unwrap();
        let scoped = store.for_workspace(&project.id).unwrap();
        let personal = store
            .workspace_memory()
            .create("Synthetic personal fact")
            .unwrap();
        let secret = scoped
            .workspace_memory()
            .create("Synthetic project fact")
            .unwrap();
        let mut vector = vec![0.0; DIMENSIONS];
        vector[0] = 1.0;
        for memory in [store.workspace_memory(), scoped.workspace_memory()] {
            let entries = memory.pending_index(32).unwrap();
            let vectors = vec![vector.clone(); entries.len()];
            memory.index(&entries, &vectors).unwrap();
        }
        let first = store.stage_archive().unwrap().unwrap();
        drop(scoped);
        drop(store);
        let store = Store::open(&path).unwrap();
        let scoped = store.for_workspace(&project.id).unwrap();
        assert_eq!(store.stage_archive().unwrap().unwrap(), first);
        let archive = RemoteArchive::new(config.clone(), &store).unwrap();
        let mut client = archive.connect().await.unwrap();
        archive.write(&mut client, &first).await.unwrap();
        // The previous transfer was committed remotely but its local acknowledgement was lost.
        while store.archive_status().unwrap().pending > 0 {
            assert!(archive.sync_once(&store).await.unwrap() > 0);
        }
        assert_eq!(
            archive.search(&store, &vector, 0.9, 8).await.unwrap()[0].id,
            personal.id
        );
        assert_eq!(
            archive.search(&scoped, &vector, 0.9, 8).await.unwrap()[0].id,
            secret.id
        );
        assert!(
            archive
                .fetch(&store, "memory", &secret.id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            archive
                .fetch(&store, "memory", &personal.id)
                .await
                .unwrap()
                .is_some()
        );
        let mut unavailable = config.clone();
        unavailable.port = 1;
        let offline = RemoteArchive::new(unavailable, &store).unwrap();
        let updated = store
            .workspace_memory()
            .edit(
                &personal.id,
                crate::memory::Edit {
                    text: "Synthetic updated fact".into(),
                    state: "active".into(),
                    pinned: false,
                    version: personal.version,
                },
            )
            .unwrap();
        assert!(offline.sync_once(&store).await.is_err());
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let conversation = scoped
            .create_conversation("Synthetic offline image", "mock")
            .unwrap();
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            32,
            16,
            image::Rgb([14, 128, 255]),
        ))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
        let bytes = bytes.into_inner();
        let attachment = scoped
            .add_attachment(&conversation.id, "image/png", bytes.clone())
            .unwrap();
        let file_bytes = b"fn archive_fixture() {}\r\n".to_vec();
        let file = scoped
            .add_file_attachment(&conversation.id, "archive-fixture.rs", file_bytes.clone())
            .unwrap();
        let crate::store::Begin::Started(image_turn) = scoped
            .begin(
                &conversation.id,
                &crate::store::NewTurn {
                    client_message_id: uuid::Uuid::new_v4().to_string(),
                    profile_id: "mock".into(),
                    text: "Synthetic offline attachment".into(),
                    retry_of: None,
                    attachment_ids: vec![attachment.id.clone(), file.id.clone()],
                },
            )
            .unwrap()
        else {
            panic!("Expected new turn")
        };
        scoped
            .finish(&image_turn.id, "failed", "", Some("vision_unavailable"))
            .unwrap();
        assert!(offline.sync_once(&store).await.is_err());
        assert_eq!(
            scoped.attachment(&conversation.id, &attachment.id).unwrap(),
            bytes
        );
        assert_eq!(
            scoped.attachment(&conversation.id, &file.id).unwrap(),
            file_bytes
        );
        assert_eq!(
            store.workspace_memory().list().unwrap()[0].text,
            updated.text
        );
        assert!(
            archive
                .fetch(&store, "memory", &personal.id)
                .await
                .unwrap()
                .is_none()
        );
        while store.archive_status().unwrap().pending > 0 {
            archive.sync_once(&store).await.unwrap();
        }
        let image_record = archive
            .fetch(&scoped, "message", &image_turn.user_message_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            STANDARD
                .decode(
                    image_record["attachments"][0]["original_base64"]
                        .as_str()
                        .unwrap()
                )
                .unwrap(),
            bytes
        );
        assert_eq!(
            image_record["attachments"][1]["filename"],
            "archive-fixture.rs"
        );
        assert_eq!(
            STANDARD
                .decode(
                    image_record["attachments"][1]["original_base64"]
                        .as_str()
                        .unwrap()
                )
                .unwrap(),
            file_bytes
        );
        assert!(
            archive
                .fetch(&store, "message", &image_turn.user_message_id)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            archive
                .fetch(&store, "memory", &personal.id)
                .await
                .unwrap()
                .unwrap()["text"],
            updated.text
        );
        store.workspace_memory().delete(&personal.id).unwrap();
        while store.archive_status().unwrap().pending > 0 {
            archive.sync_once(&store).await.unwrap();
        }
        assert!(
            archive
                .fetch(&store, "memory", &personal.id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            archive
                .search(&store, &vector, 0.9, 8)
                .await
                .unwrap()
                .is_empty()
        );
        client
            .query_one(
                "SELECT set_config('xanode.workspace_id',$1,false)",
                &[&project.id],
            )
            .await
            .unwrap();
        client.execute("UPDATE xanode.records SET revision=revision+100 WHERE owner_id=$1 AND workspace_id=$2 AND kind='memory' AND record_id=$3",&[&archive.owner,&project.id,&secret.id]).await.unwrap();
        let updated = scoped
            .workspace_memory()
            .edit(
                &secret.id,
                crate::memory::Edit {
                    text: "Synthetic conflict retained locally".into(),
                    state: "active".into(),
                    pinned: false,
                    version: secret.version,
                },
            )
            .unwrap();
        while store.archive_status().unwrap().pending > 0 {
            archive.sync_once(&store).await.unwrap();
        }
        assert_eq!(store.archive_status().unwrap().conflicts, 1);
        assert_eq!(
            scoped.workspace_memory().list().unwrap()[0].text,
            updated.text
        );
        assert!(
            archive
                .fetch(&scoped, "memory", &secret.id)
                .await
                .unwrap()
                .is_none()
        );
        let unscoped: i64 = client
            .query_one(
                "SELECT count(*) FROM xanode.records WHERE workspace_id='personal'",
                &[],
            )
            .await
            .unwrap()
            .get(0);
        assert_eq!(unscoped, 0);
    }
}
