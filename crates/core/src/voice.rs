//! Bounded local voice session settings and the wire audio format.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const SAMPLE_RATE: usize = 16_000;
pub const MAX_FRAME_BYTES: usize = 6_400;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct VoiceConfig {
    pub enabled: bool,
    pub max_turn_seconds: usize,
    pub silence_ms: usize,
    pub partial_interval_seconds: usize,
    pub max_reply_tokens: usize,
    pub max_reply_seconds: u64,
    pub worker: Option<VoiceWorkerConfig>,
    pub voices: Vec<VoiceProfile>,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_turn_seconds: 30,
            silence_ms: 700,
            partial_interval_seconds: 5,
            max_reply_tokens: 256,
            max_reply_seconds: 120,
            worker: None,
            voices: default_voices(),
        }
    }
}

impl VoiceConfig {
    pub fn validate(&self) -> bool {
        (2..=60).contains(&self.max_turn_seconds)
            && (300..=3000).contains(&self.silence_ms)
            && (2..=10).contains(&self.partial_interval_seconds)
            && (32..=2048).contains(&self.max_reply_tokens)
            && (10..=300).contains(&self.max_reply_seconds)
            && self.worker.as_ref().is_none_or(VoiceWorkerConfig::validate)
            && !self.voices.is_empty()
            && self.voices.len() <= 16
            && self.voices.iter().all(VoiceProfile::validate)
            && self
                .voices
                .iter()
                .map(|voice| &voice.id)
                .collect::<std::collections::HashSet<_>>()
                .len()
                == self.voices.len()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VoiceProfile {
    pub id: String,
    pub label: String,
    pub voice: String,
    pub language: String,
}

impl VoiceProfile {
    fn validate(&self) -> bool {
        [&self.id, &self.voice].into_iter().all(|value| {
            !value.is_empty()
                && value.len() <= 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        }) && !self.label.trim().is_empty()
            && self.label.len() <= 100
            && !self.label.chars().any(char::is_control)
            && matches!(self.language.as_str(), "en-us" | "en-gb" | "es")
    }
}

fn default_voices() -> Vec<VoiceProfile> {
    [
        (
            "english-female",
            "English · Female (Heart)",
            "af_heart",
            "en-us",
        ),
        ("english-male", "English · Male (Adam)", "am_adam", "en-us"),
        ("spanish-female", "Spanish · Female (Dora)", "ef_dora", "es"),
        ("spanish-male", "Spanish · Male (Alex)", "em_alex", "es"),
    ]
    .into_iter()
    .map(|(id, label, voice, language)| VoiceProfile {
        id: id.into(),
        label: label.into(),
        voice: voice.into(),
        language: language.into(),
    })
    .collect()
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VoiceWorkerConfig {
    pub python: PathBuf,
    pub script: PathBuf,
    pub stt_model: PathBuf,
    pub tts_model: Option<PathBuf>,
    pub tts_voices: Option<PathBuf>,
    pub threads: usize,
}

impl VoiceWorkerConfig {
    pub fn validate(&self) -> bool {
        self.python.is_absolute()
            && self.script.is_absolute()
            && [&self.stt_model]
                .into_iter()
                .chain(self.tts_model.iter())
                .chain(self.tts_voices.iter())
                .all(|path| {
                    path.is_absolute()
                        && !path.to_string_lossy().starts_with("\\\\")
                        && !path.components().any(|part| {
                            part.as_os_str()
                                .to_string_lossy()
                                .eq_ignore_ascii_case("SynologyDrive")
                        })
                })
            && (1..=8).contains(&self.threads)
            && self.tts_model.is_some() == self.tts_voices.is_some()
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    Invalid,
    Limit,
}

pub struct TurnAudio {
    bytes: Vec<u8>,
    limit: usize,
}

impl TurnAudio {
    pub fn new(max_turn_seconds: usize) -> Self {
        Self {
            bytes: Vec::new(),
            limit: max_turn_seconds * SAMPLE_RATE * 2,
        }
    }

    pub fn push(&mut self, frame: &[u8]) -> Result<(), FrameError> {
        if frame.is_empty() || frame.len() > MAX_FRAME_BYTES || !frame.len().is_multiple_of(2) {
            return Err(FrameError::Invalid);
        }
        if self.bytes.len() + frame.len() > self.limit {
            return Err(FrameError::Limit);
        }
        self.bytes.extend_from_slice(frame);
        Ok(())
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes)
    }
    pub fn len(&self) -> usize {
        self.bytes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
    pub fn clear(&mut self) {
        self.bytes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_bounded_and_preserved_in_order() {
        let mut audio = TurnAudio::new(1);
        assert_eq!(audio.push(&[1]), Err(FrameError::Invalid));
        assert_eq!(
            audio.push(&vec![0; MAX_FRAME_BYTES + 2]),
            Err(FrameError::Invalid)
        );
        for value in 0..5 {
            audio.push(&vec![value; MAX_FRAME_BYTES]).unwrap();
        }
        assert_eq!(audio.push(&[2, 0]), Err(FrameError::Limit));
        let bytes = audio.take();
        assert_eq!(bytes.len(), SAMPLE_RATE * 2);
        assert_eq!(bytes[MAX_FRAME_BYTES * 4], 4);
        assert!(audio.is_empty());
    }
    #[test]
    fn voice_defaults_disabled_and_rejects_ambiguous_profiles() {
        let mut config = VoiceConfig::default();
        assert!(!config.enabled && config.worker.is_none() && config.validate());
        config.voices.push(config.voices[0].clone());
        assert!(!config.validate());
        config.voices.pop();
        config.max_reply_seconds = 0;
        assert!(!config.validate());
    }
}
