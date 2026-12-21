# Image attachments and local vision

## Use and configuration

Select a conversation and a local model. In egui, use **Attach image**, paste an image into the focused message editor or drop a file on the chat. The React client also supports file selection, clipboard images and dropping files. Preview and remove draft attachments before sending. Drafts remain available for the same conversation after a restart. Attachments associated with a sent message belong to its original history; **View image** loads a small preview on demand. A turn may contain images without text. A rejected or cancelled image turn retains its original message and attachments for retry.

The Core accepts PNG, JPEG and WebP still images. It verifies the detected format against the declared MIME type, fully decodes with dimension and allocation limits, and accepts at most 6 MiB per file, 4096 pixels per side, 16 million pixels, four attachments and 12 MiB of originals per draft. Draft deletion and binding are scoped to the conversation. Previews and inference inputs are resized and re-encoded as PNG, applying camera orientation and removing original metadata. Original bytes are retained independently in SQLite and the verified network archive.

Ollama `/api/show` supplies the advertised `vision` capability and `/api/chat` accepts its native base64 image array. Strata model metadata may report `supports_vision` or `vision`; when absent, a separately configured Strata profile can set `vision_enabled = true` only after the owner has enabled and verified the local vision encoder. An explicit provider denial takes precedence. Strata receives the OpenAI-compatible `image_url` content part with an inline PNG data URL. Both adapters retain their existing context/output limits and streaming contracts. References: [Ollama vision](https://docs.ollama.com/capabilities/vision), [Ollama Chat API](https://docs.ollama.com/api/chat), [Strata](https://github.com/alexplong/strata).

Optional configuration in the existing Core TOML. Select a saved local vision profile ID (from `/v1/models`). The delegate answers the complete image turn, while the conversation keeps its chosen primary profile. The actual inference profile is recorded in the turn and displayed in history.

```toml
[vision]
# delegate_profile = "local-vision-profile-id"
max_dimension = 1024
tokens_per_image = 1024
```

The delegate is disabled by default. Images with no supported local profile return `vision_unavailable`. The vision budget uses the configured per-image reserve and increases it when provider encoder geometry indicates a larger input. Small images retain their original dimensions. Core reserves the complete mandatory system and current user message, image costs and requested recall allowance before capping generation at the configured maximum and available space. Actual effective context/output and image reserve are visible with provider token counts. Insufficient mandatory capacity returns `context_limit`; provider generation length is distinguished using its reported usage. Earlier images remain in history and are represented by a short context notice, so ordinary follow-up turns can use prior text without re-transmitting image bytes. **Reanalyze image** copies a scoped historical original into the draft for explicit reanalysis. Image bytes are never embedded in the SSE stream, memory candidates or vector index. The locally saved send shortcut can be Enter, Shift+Enter or Ctrl+Enter; other Enter combinations insert a newline.

Only one vision turn runs at a time; it waits for active Core text turns to finish. A delegate uses one provider for the entire turn, without simultaneous primary inference. Ollama image requests set `keep_alive: 0` to release the selected model after use. This does not control models loaded by external applications or guarantee hardware fit. On 8 GB VRAM/16 GB RAM, prefer an existing compact vision model, a smaller context/output budget and one image at a time when resources are constrained. No new model download is required. Strata CPU/GPU encoder activation and large model resource acceptance remain manual. Images are never sent to a cloud endpoint or to an inference worker in this milestone; direct models must use the existing loopback local-model boundary.

## Storage, privacy and migration

Migration 009 adds the attachment table and the optional inference-profile provenance field without rewriting v0.4.0 records. Each draft is tied to its scoped conversation. Binding to a committed user message is transactional with turn creation and idempotent retry. Original bytes live in SQLite outside synchronized folders. The existing message outbox captures committed image originals within its scoped, digest-verified revision; no PostgreSQL schema upgrade is required. Drafts are local until sent. Offline turns and attachments remain accessible. The archive uses the existing TLS connection and workspace-RLS policy; memory grants never grant attachment access. Previews use the authenticated Core API, not external image URLs. Never put attachments or actual conversation payloads into Git or logs. Back up the database before migrating an existing installation.

## Hermes review and tests

Reviewed pinned Hermes Agent `364f6582025d4c9c85690e1030924699f175b02d` (`agent/vision_message_prep.py`, `agent/auxiliary_client.py`, `agent/chat_completion_helpers.py` and `tools/vision_tools.py`, MIT). The useful principles are native routing when a capability is verified, explicit auxiliary-model selection, bounded image transformation and reserving image context separately from wire size. Xanode independently implements these behaviors in its existing Rust providers, scoped Store and UI; no Hermes code or runtime is imported. This leaves authorization and local storage in Core and allows the provider implementation to evolve independently.

Run the existing Rust and browser suites as documented in [development.md](development.md). `vision_payloads_scope_failure_and_delegate` verifies deterministic HTTP provider request fixtures, and the Core attachment test exercises persistence, binding, preview and archival integrity. Run the existing PostgreSQL integration test with the temporary fixture configuration described in [synology-storage.md](synology-storage.md) to verify offline image synchronization and scope isolation. Only synthetic images should be used in automated or manual acceptance.

On Windows, with both local Ollama models already installed, run `scripts/vision-smoke.ps1 -ServerBinary <release-binary> -Model <vision-model> -TextModel <text-only-model>`. It generates synthetic color/text and missing-evidence images, starts an isolated Core without a NAS connection and checks native and delegated answers plus persisted attachment references.

Physical acceptance still includes Synology/LAN/OpenVPN, actual Strata vision with the installed encoder, Linux native dialogs/Wayland, Android, and the previous manual tests. Real provider behavior is separate from the deterministic HTTP fixtures.
