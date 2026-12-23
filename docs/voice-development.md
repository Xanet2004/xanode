# Local call development

## Scope and transport

Voice is an explicit, optional local-owner session. The initial PCM WebSocket fallback carries 16 kHz signed little-endian mono frames, at most 200 ms per frame, with bounded 2–60 second utterances. No audio is stored by the transport. The Core checks loopback origin, workspace, conversation, selected profile and explicit microphone consent before admitting one session. The socket releases its lease on hangup, disconnect, timeout or Core shutdown. Remote device voice and WebRTC/Opus remain unverified; the local fallback does not require NAT, signaling services or paid APIs.

The egui client uses CPAL 0.18.2 for native audio I/O and Tungstenite 0.29.0, matching Axum's WebSocket transport. CPAL uses WASAPI on Windows and ALSA on Linux; Linux builds require `libasound2-dev` (Ubuntu) or `alsa-lib` (Arch). Browser capture uses an AudioWorklet, bounded PCM frames and explicit system microphone permission. Both clients release capture at hangup, workspace or conversation change. Physical microphones and Linux GUI require separate manual acceptance. Sources: [CPAL](https://docs.rs/crate/cpal/0.18.2), [Tungstenite](https://docs.rs/tungstenite/0.29.0/tungstenite/).

## Hermes reuse decision

Reviewed pinned Hermes Agent `364f6582025d4c9c85690e1030924699f175b02d`, particularly `hermes_cli/voice.py`, `agent/tts_provider.py`, and `speech/`. Reuse the behavioral approach of bounded PCM, separate selectable TTS providers, sentence-level synthesis, interruption and explicit cleanup. The upstream CLI's process-wide recorder, broad provider/plugin discovery and temporary WAV flow are unsuitable for Core-scoped calls. Use established audio and speech libraries behind a narrow, owner-configured worker. No Hermes runtime or upstream code is added; ADR-023 remains binding.
