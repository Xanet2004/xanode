//! Narrow local speech-process adapter. No request can select an executable or model path.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};
use tokio_util::sync::CancellationToken;
use xanode_core::voice::VoiceWorkerConfig;

const MAX_RESPONSE: u64 = 2_100_000;

pub(crate) struct SpeechWorker {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl SpeechWorker {
    pub(crate) fn spawn(config: &VoiceWorkerConfig) -> Result<Self, &'static str> {
        if !config.validate()
            || !config.python.is_file()
            || !config.script.is_file()
            || !config.stt_model.is_dir()
        {
            return Err("speech_backend_unavailable");
        }
        let mut command = Command::new(&config.python);
        command
            .arg(&config.script)
            .arg("--stt")
            .arg(&config.stt_model)
            .arg("--threads")
            .arg(config.threads.to_string());
        if let (Some(model), Some(voices)) = (&config.tts_model, &config.tts_voices) {
            if !model.is_file() || !voices.is_file() {
                return Err("voice_unavailable");
            }
            command.arg("--tts").arg(model).arg("--voices").arg(voices);
        }
        command.env_clear();
        for name in [
            "SystemRoot",
            "WINDIR",
            "PATH",
            "TEMP",
            "TMP",
            "TMPDIR",
            "LANG",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
            .env("PYTHONUTF8", "1")
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            .env("OMP_NUM_THREADS", config.threads.to_string());
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| "speech_backend_unavailable")?;
        let input = child.stdin.take().ok_or("speech_backend_unavailable")?;
        let output = BufReader::new(child.stdout.take().ok_or("speech_backend_unavailable")?);
        Ok(Self {
            child,
            input,
            output,
        })
    }

    async fn exchange(
        &mut self,
        request: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, &'static str> {
        let mut bytes = serde_json::to_vec(&request).map_err(|_| "speech_backend_unavailable")?;
        bytes.push(b'\n');
        let response = tokio::select! {
            biased;
            _=cancel.cancelled()=>Err("interrupted"),
            result=tokio::time::timeout(Duration::from_secs(60),async {
                self.input.write_all(&bytes).await.map_err(|_|"speech_backend_unavailable")?;
                self.input.flush().await.map_err(|_|"speech_backend_unavailable")?;
                let mut line=Vec::new();
                (&mut self.output).take(MAX_RESPONSE).read_until(b'\n',&mut line).await.map_err(|_|"speech_backend_unavailable")?;
                if line.last()!=Some(&b'\n'){return Err("speech_backend_unavailable");}
                serde_json::from_slice::<Value>(&line).map_err(|_|"speech_backend_unavailable")
            })=>result.unwrap_or(Err("speech_timeout")),
        };
        match response {
            Ok(value) if value["ok"] == true => Ok(value),
            Ok(_) => Err("speech_backend_unavailable"),
            Err(error) => {
                let _ = self.child.kill().await;
                Err(error)
            }
        }
    }
    pub(crate) async fn speech(
        &mut self,
        audio: &[u8],
        cancel: &CancellationToken,
    ) -> Result<bool, &'static str> {
        self.exchange(
            json!({"operation":"vad","audio":STANDARD.encode(audio)}),
            cancel,
        )
        .await?["speech"]
            .as_bool()
            .ok_or("invalid_speech_result")
    }
    pub(crate) async fn transcribe(
        &mut self,
        audio: &[u8],
        language: &str,
        cancel: &CancellationToken,
    ) -> Result<String, &'static str> {
        let response=self.exchange(json!({"operation":"transcribe","audio":STANDARD.encode(audio),"language":language}),cancel).await?;
        let text = response["text"].as_str().ok_or("invalid_speech_result")?;
        if text.len() > 16_000 {
            return Err("transcript_limit");
        }
        Ok(text.to_owned())
    }
}
