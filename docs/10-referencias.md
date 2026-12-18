# 10 · Referencias técnicas primarias

Fecha de preparación: 2026-12-18. Enlaces para orientación y verificación previa a implementar; las APIs/modelos/licencias cambian. Los planes de Xanode no certifican que una combinación de versiones o hardware haya sido probada. En cada fase registrar versiones y fuentes efectivamente usadas.

## Núcleo y cliente
- [Rust](https://www.rust-lang.org/learn), [Cargo Book](https://doc.rust-lang.org/cargo/), [Axum](https://docs.rs/axum/latest/axum/), [Tokio](https://tokio.rs/). Contrastar versiones stable, features y middleware.
- [Tauri 2](https://tauri.app/), [prerrequisitos](https://v2.tauri.app/start/prerequisites/), [webview versions](https://v2.tauri.app/reference/webview-versions/). Plataformas soportadas no garantizan paridad de plugins/audio.
- [React](https://react.dev/), [TypeScript](https://www.typescriptlang.org/docs/), [Vite](https://vite.dev/guide/).
- [WebRTC](https://webrtc.org/), [Android trabajo persistente](https://developer.android.com/develop/background-work/background-tasks/persistent/getting-started/define-work), [FCM](https://firebase.google.com/docs/cloud-messaging). Confirmar permisos y límites de segundo plano.

## Persistencia y memoria
- [SQLite WAL](https://www.sqlite.org/wal.html) (restricciones de filesystem de red), [Online Backup](https://www.sqlite.org/backup.html), [FTS5](https://www.sqlite.org/fts5.html).
- [sqlite-vec](https://github.com/asg017/sqlite-vec), [uso Rust](https://github.com/asg017/sqlite-vec/blob/main/site/using/rust.md). Pre-v1: cambios de API posibles.
- [pgvector](https://github.com/pgvector/pgvector) (búsqueda vectorial/híbrida en PostgreSQL).
- [Multilingual E5 small](https://huggingface.co/intfloat/multilingual-e5-small), [ONNX Runtime](https://onnxruntime.ai/). Validar modelo de embeddings, licencia/versión y prefijos.
- [Synology DS925+](https://www.synology.com/en-eu/products/DS925%2B), [Synology File Station](https://www.synology.com/en-global/dsm/feature/file_sharing). NAS de 4 GB por defecto, almacenamiento remoto.
- [SQLCipher](https://www.zetetic.net/sqlcipher/) (candidato cifrado; verificar integración y opciones, no elegir sin PoC).

## Inferencia, herramientas y multimedia
- [Strata](https://github.com/alexplong/strata), [release 0.2.29](https://www.stratat.com/en/releases/v0.2.29), [guía AI setup](https://github.com/alexplong/strata/blob/main/docs/AI_SETUP.md). Revisar compatibilidad RTX/GTX y versión instalada; modelos/CLI/APIs cambian. No asumir que GTX 1660 está soportada.
- [Ollama API](https://docs.ollama.com/api), [llama.cpp](https://github.com/ggml-org/llama.cpp). Comprobar contratos/cancelación.
- [Model Context Protocol](https://modelcontextprotocol.io/), [OpenCode](https://opencode.ai/docs/). Tools requieren política externa.
- [ComfyUI](https://docs.comfy.org/), [rutas servidor](https://github.com/Comfy-Org/docs/blob/main/development/comfyui-server/comms_routes.mdx), [código](https://github.com/Comfy-Org/ComfyUI). Validación /prompt, WS y catálogo; verificar free/unload de versión instalada.

## Voz y sonidos
- [Pipecat](https://docs.pipecat.ai/), [Smart Turn](https://docs.pipecat.ai/api-reference/server/utilities/turn-detection/smart-turn-overview).
- [Faster Whisper](https://github.com/SYSTRAN/faster-whisper), [Silero VAD](https://github.com/snakers4/silero-vad), [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M), [YAMNet](https://www.tensorflow.org/hub/tutorials/yamnet). Probar precisión, recursos CPU y voces; modelos no constituyen una llamada end-to-end. Revisar licencias/pesos de todo TTS.

## Conectores y futuro
- [Gmail push](https://developers.google.com/workspace/gmail/api/guides/push), [Calendar push](https://developers.google.com/workspace/calendar/api/guides/push), [Drive API](https://developers.google.com/workspace/drive/api/guides/about-sdk), [Google OAuth 2](https://developers.google.com/identity/protocols/oauth2). Scopes, cuotas y requisitos de webhooks deben revisarse.
- [Maps Timeline](https://support.google.com/maps/answer/6258979?hl=es): historial basado en dispositivo, no prometer acceso live al historial.
- [Home Assistant MQTT](https://www.home-assistant.io/integrations/mqtt/), [Frigate](https://docs.frigate.video/), [búsqueda semántica Frigate](https://docs.frigate.video/configuration/semantic_search/). Detección/cámaras futura fuera NAS, limitaciones de objetos pequeños y privacidad.

## Desarrollo asistido y Git
- [OpenAI: model selection](https://developers.openai.com/api/docs/guides/model-selection), [catálogo](https://developers.openai.com/api/docs/models), [flujo iterativo Codex](https://developers.openai.com/cookbook/examples/codex/iterating-development-workflows-with-codex), [instrucciones AGENTS.md concisas](https://developers.openai.com/blog/rethinking-skills-and-prompts-for-gpt-6-astra). Selección concreta y esfuerzo en picker varían; precios API no son allowance Plus.
- [OpenHands](https://docs.openhands.dev/openhands/usage/agent-canvas/overview), [Langflow](https://docs.langflow.org/). Herramientas opcionales, no runtime obligatorio.
- [Git](https://git-scm.com/docs), [GitHub repositorios](https://docs.github.com/repositories), [GitHub Actions](https://docs.github.com/actions), [SemVer](https://semver.org/). Comprobar decisiones Git hash/licencia y disponibilidad del nombre antes de creación/publicación.
