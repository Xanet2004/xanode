use crate::{
    provider::{Kind, Profile, validate_profiles},
    store::{Store, StoreError},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct DiscoverySettings {
    pub enabled: bool,
    pub ollama_endpoint: String,
    pub strata_endpoint: String,
}
impl Default for DiscoverySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            ollama_endpoint: "http://127.0.0.1:11434".into(),
            strata_endpoint: "http://127.0.0.1:8080/v1".into(),
        }
    }
}
impl DiscoverySettings {
    pub fn validate(&self) -> bool {
        [
            (Kind::Ollama, &self.ollama_endpoint),
            (Kind::Strata, &self.strata_endpoint),
        ]
        .iter()
        .all(|(kind, endpoint)| {
            let mut p = Profile::mock();
            p.kind = *kind;
            p.endpoint = (*endpoint).clone();
            validate_profiles(&[p]).is_ok()
        })
    }
}
pub fn discovered_profile(kind: Kind, endpoint: &str, model: &str) -> Profile {
    let hash =
        Sha256::digest(format!("{kind:?}\0{}\0{model}", endpoint.trim_end_matches('/')).as_bytes());
    let suffix: String = hash[..12].iter().map(|b| format!("{b:02x}")).collect();
    let mut profile = Profile::mock();
    profile.id = format!(
        "{}-{suffix}",
        if kind == Kind::Ollama {
            "ollama"
        } else {
            "strata"
        }
    );
    profile.kind = kind;
    profile.endpoint = endpoint.into();
    profile.model = model.into();
    profile.label = model.into();
    profile.context_tokens = 8192;
    profile.max_output_tokens = 2048;
    let normalized = model.to_ascii_lowercase();
    let small = normalized
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| matches!(part, "4b" | "9b"));
    if kind == Kind::Ollama && small {
        profile.context_tokens = 16384;
        profile.max_output_tokens = if normalized.contains("qwen3.5") {
            8192
        } else {
            4096
        };
    }
    profile
}

impl Store {
    pub fn profiles(&self) -> Result<Vec<Profile>, StoreError> {
        let db = self.db()?;
        let mut s =
            db.prepare("SELECT profile_json FROM model_profiles ORDER BY id='mock',rowid")?;
        let rows = s
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.iter()
            .map(|value| serde_json::from_str(value).map_err(|_| StoreError::Database))
            .collect()
    }
    pub fn seed_profiles(&self, profiles: &[Profile]) -> Result<(), StoreError> {
        validate_profiles(profiles).map_err(|_| StoreError::Invalid)?;
        let mut db = self.db()?;
        let tx = db.transaction()?;
        for profile in profiles {
            if tx.query_row("SELECT count(*) FROM model_profiles", [], |r| {
                r.get::<_, i64>(0)
            })? >= 128
            {
                break;
            }
            tx.execute(
                "INSERT OR IGNORE INTO model_profiles(id,profile_json) VALUES(?1,?2)",
                params![
                    profile.id,
                    serde_json::to_string(profile).map_err(|_| StoreError::Invalid)?
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn edit_profile(&self, profile: &Profile) -> Result<(), StoreError> {
        validate_profiles(std::slice::from_ref(profile)).map_err(|_| StoreError::Invalid)?;
        let changed = self.db()?.execute(
            "UPDATE model_profiles SET profile_json=?1 WHERE id=?2",
            params![
                serde_json::to_string(profile).map_err(|_| StoreError::Invalid)?,
                profile.id
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }
    pub fn discovery_settings(&self) -> Result<DiscoverySettings, StoreError> {
        let value = self
            .db()?
            .query_row(
                "SELECT settings_json FROM local_provider_settings WHERE key='discovery'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        match value {
            Some(value) => serde_json::from_str(&value).map_err(|_| StoreError::Database),
            None => Ok(DiscoverySettings {
                enabled: false,
                ..Default::default()
            }),
        }
    }
    pub fn save_discovery(
        &self,
        settings: &DiscoverySettings,
        overwrite: bool,
    ) -> Result<(), StoreError> {
        if !settings.validate() {
            return Err(StoreError::Invalid);
        }
        let value = serde_json::to_string(settings).map_err(|_| StoreError::Invalid)?;
        let sql = if overwrite {
            "INSERT OR REPLACE INTO local_provider_settings VALUES('discovery',?1)"
        } else {
            "INSERT OR IGNORE INTO local_provider_settings VALUES('discovery',?1)"
        };
        self.db()?.execute(sql, [value])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_budgets_are_model_specific_and_editable() {
        let small = discovered_profile(Kind::Ollama, "http://127.0.0.1:11434", "qwen3:4b-instruct");
        let thinking = discovered_profile(
            Kind::Ollama,
            "http://127.0.0.1:11434",
            "huihui_ai/qwen3.5-abliterated:9b",
        );
        let offloaded =
            discovered_profile(Kind::Strata, "http://127.0.0.1:8080/v1", "qwen4-35b-a3b");
        assert_eq!(
            (small.context_tokens, small.max_output_tokens),
            (16384, 4096)
        );
        assert_eq!(
            (thinking.context_tokens, thinking.max_output_tokens),
            (16384, 8192)
        );
        assert_eq!(
            (offloaded.context_tokens, offloaded.max_output_tokens),
            (8192, 2048)
        );
        let store = Store::memory().unwrap();
        store.seed_profiles(std::slice::from_ref(&small)).unwrap();
        let mut edited = small.clone();
        edited.context_tokens = 32768;
        edited.max_output_tokens = 8192;
        store.edit_profile(&edited).unwrap();
        store.seed_profiles(&[small]).unwrap();
        assert_eq!(store.profiles().unwrap(), vec![edited]);
    }
}
