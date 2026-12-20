use serde::Deserialize;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::Semaphore,
};

pub const DIMENSIONS: usize = 384;
pub const MODEL_ID: &str =
    "multilingual-e5-small:614241f622f53c4eeff9890bdc4f31cfecc418b3:qint8-v1";
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct MemoryConfig {
    pub top_k: usize,
    pub context_bytes: usize,
    pub summary_bytes: usize,
    pub semantic_threshold_percent: u8,
    pub embedding: Option<EmbeddingConfig>,
}
impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            top_k: 5,
            context_bytes: 1200,
            summary_bytes: 600,
            semantic_threshold_percent: 78,
            embedding: None,
        }
    }
}
impl MemoryConfig {
    pub fn validate(&self) -> bool {
        (1..=8).contains(&self.top_k)
            && self.context_bytes <= 8192
            && self.summary_bytes <= 8192
            && (50..=100).contains(&self.semantic_threshold_percent)
            && self
                .embedding
                .as_ref()
                .is_none_or(EmbeddingConfig::validate)
    }
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EmbeddingConfig {
    pub python: PathBuf,
    pub script: PathBuf,
    pub model_dir: PathBuf,
}
impl EmbeddingConfig {
    fn validate(&self) -> bool {
        [&self.python, &self.script, &self.model_dir]
            .iter()
            .all(|p| p.is_absolute())
    }
}

#[derive(Clone)]
pub struct Embedder(std::sync::Arc<Semaphore>);
impl Default for Embedder {
    fn default() -> Self {
        Self::new()
    }
}
impl Embedder {
    pub fn new() -> Self {
        Self(std::sync::Arc::new(Semaphore::new(1)))
    }
    pub async fn encode(
        &self,
        config: &EmbeddingConfig,
        texts: &[String],
        query: bool,
    ) -> Option<Vec<Vec<f32>>> {
        if texts.is_empty() || texts.len() > 32 || texts.iter().any(|text| text.len() > 4000) {
            return None;
        }
        let _permit = self.0.try_acquire().ok()?;
        let input = serde_json::to_vec(&serde_json::json!({"query":query,"texts":texts})).ok()?;
        let task = async {
            let mut command = Command::new(&config.python);
            command
                .arg("-I")
                .arg(&config.script)
                .arg(&config.model_dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            // The embedding process receives text and model files only, not Core credentials.
            command.env_clear();
            for name in [
                "SystemRoot",
                "WINDIR",
                "TEMP",
                "TMP",
                "TMPDIR",
                "PATH",
                "LANG",
                "LC_ALL",
            ] {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
            #[cfg(windows)]
            command.creation_flags(0x08000000);
            let mut child = command.spawn().ok()?;
            let mut stdin = child.stdin.take()?;
            let stdout = child.stdout.take()?;
            stdin.write_all(&input).await.ok()?;
            drop(stdin);
            let mut bytes = Vec::new();
            stdout
                .take(512 * 1024 + 1)
                .read_to_end(&mut bytes)
                .await
                .ok()?;
            if bytes.len() > 512 * 1024 || !child.wait().await.ok()?.success() {
                return None;
            }
            let result: Vec<Vec<f32>> = serde_json::from_slice(&bytes).ok()?;
            if result.len() != texts.len()
                || result.iter().any(|v| {
                    v.len() != DIMENSIONS
                        || v.iter().any(|x| !x.is_finite())
                        || !(0.99..=1.01).contains(&v.iter().map(|x| x * x).sum::<f32>())
                })
            {
                return None;
            }
            Some(result)
        };
        tokio::time::timeout(Duration::from_secs(30), task)
            .await
            .ok()
            .flatten()
    }
}
