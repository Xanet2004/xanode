# 06 · Contratos técnicos preliminares

Propuesta versionada para implementar de forma incremental, no API existente. JSON UTF-8, ids opacos, fechas RFC3339/UTC, scopes por workspace; OpenAPI para REST y schemas de eventos/herramientas. No resolver endpoints futuros en fase 0.1. Cada contrato se ajusta con tests y documenta breaking changes mediante ADR.

## REST /v1 (por versiones)

### Implemented v0.1.0 local chat contract

The Core is loopback-only and owns the sole personal workspace. Browser requests must originate from the existing local web/Tauri origins; non-loopback Host and unknown Origin are denied for chat endpoints. No device pairing or arbitrary remote provider endpoints are exposed.

| Route | Request / response |
|---|---|
| GET /v1/capabilities | Supported API version and enabled modules |
| GET /v1/providers | Configured profile IDs, model IDs, provider kind and token budgets; no credentials |
| GET /v1/models | Profile availability, discovered capabilities, effective context and safe error code |
| GET /v1/conversations | Personal workspace conversation list |
| POST /v1/conversations | `{title, profile_id}`; returns durable conversation ID |
| DELETE /v1/conversations/{id} | Remove from active list; preserve original history internally; active turns conflict |
| GET /v1/conversations/{id}/messages?before=&limit= | Ordered messages and `next_before` cursor; latest page by default |
| POST /v1/conversations/{id}/turns | `{client_message_id, profile_id, text, retry_of?}`; client UUID is idempotency key |
| GET /v1/turns/{id} | Current persisted attempt status and text |
| GET /v1/turns/{id}/stream | SSE `turn.snapshot` then `turn.delta` and terminal `turn.completed`, `turn.cancelled` or `turn.failed`; reconnect receives the latest full snapshot |
| POST /v1/turns/{id}/cancel | Best-effort cancellation; final state follows via stream or GET |

Retry a latest failed/cancelled attempt using a new client UUID, empty text and the previous turn ID in `retry_of`. This references the original user message and preserves the earlier assistant attempt. A repeated identical client UUID returns its existing attempt; conflicting reuse returns 409. Partial assistant text is checkpointed periodically; committed/cancelled/failed status and final text are transactional. Recovery marks interrupted attempts failed. Disconnecting a client does not cancel the Core's work. Profile metadata is configuration and capability detection only; tools, vision, memory, voice and arbitrary external actions remain disabled.

Conversation creation time uses Unix UTC seconds in v0.1.0; opaque identifiers and ordered message sequences are stable. The conceptual contracts below describe later phases.

### v0.2.0 remote transport and device contracts

The v0.1.0 local chat routes and SSE events remain compatible. The optional HTTPS listener exposes the same chat routes with `Authorization: Bearer <device-token>` and client scope. The token must remain in headers and must never appear in a URL. Health and pairing are accessible before authentication; there are no administration routes on the remote listener. Remote requests are bound to the configured Host and approved Origin. SSE streams check the authenticated device's expiry/revocation while open; reconnect receives a full current snapshot before new deltas. A client disconnect does not cancel Core execution.

| Route | Authorization and contract |
|---|---|
| POST /v1/pair/start | Loopback admin; `{scope: "client" \| "worker"}` returns short code and expiry |
| POST /v1/pair/finish | HTTPS; `{code, label}` returns pending `id`, one-time `claim_token` |
| GET /v1/pair/pending | Loopback admin; pending enrollment labels and approval state |
| POST /v1/pair/{id}/approve | Loopback admin; approves that pending enrollment |
| POST /v1/pair/{id}/claim | HTTPS; `{claim_token}` returns `pending` or approved device and token once |
| GET /v1/devices | Loopback admin; device metadata; excludes token digests and raw credentials |
| POST /v1/devices/{id}/revoke | Loopback admin; invalidates token persistently |
| POST /v1/admin/shutdown | Loopback admin; graceful Core shutdown |
| POST /v1/worker/heartbeat | HTTPS worker; list of model metadata/capabilities, renews heartbeat lease. All worker requests include `X-Xanode-Worker-Session` (random per process UUID) |
| GET /v1/worker/jobs | HTTPS worker; assigned whole-turn job or null |
| GET /v1/worker/jobs/{id} | HTTPS assigned worker; 204 while assignment active, 404 after release |
| POST /v1/worker/jobs/{id} | HTTPS assigned worker; `{kind, sequence, text?}` delta/complete/failed; bounded, ordered and idempotent by sequence |

Unapproved, expired or revoked tokens return 401; incorrect role returns 403. The worker bridge is text-only and grants neither access to conversation routes nor authority to invoke tools. Core selects configured worker/profile mappings and holds conversation, context and finalization authority. See [remote setup and manual acceptance](remote-development.md).

### v0.3.0 scoped memory contract

Memory routes use the existing authenticated client boundary (local loopback or paired HTTPS client). The Core binds the current personal assistant scope; inputs cannot override its identity. Worker tokens have no access. Explicit management remains available when automatic recall is disabled.

| Route | Request / response |
|---|---|
| GET /v1/memory | Enabled state, semantic configuration flag, scoped items with current revision and sources; drains pending explicit candidates |
| POST /v1/memory | `{text}` creates a manually approved memory or returns a normalized duplicate |
| POST /v1/memory/{id} | `{text,state,pinned,version}` edits or approves; stale version or duplicate revision conflicts |
| GET /v1/memory/{id}/versions | Scoped historical revisions |
| DELETE /v1/memory/{id} | Remove the memory, versions and derived indexes; original conversation retained |
| POST /v1/memory/settings | `{enabled}` toggles automatic recall and candidate generation |
| POST /v1/memory/search | `{query}` explicit FTS/hybrid search with bounded scoped results |
| POST /v1/memory/reindex | `{reset?: boolean}` optional derived-index reset and bounded next batch, returns pending state |
| GET /v1/turns/{id}/memory | Scoped, content-free `decision`, `hits`, `context_bytes` and `references` (`id`, `version`) diagnostic. Decisions include `not_requested`, `disabled`, `searched`, `no_match`, `budget_excluded`, `partial_budget`, and `unavailable`. |

The v0.1.0 and v0.2.0 conversation and event contracts remain unchanged. Memory and earlier-history excerpts are ephemeral additions to provider context. No new tool-call authority, model-managed memory or cross-scope grants are introduced. See [memory development](memory-development.md).

### v0.3.0 model settings and generation diagnostics

The local-only settings routes use the trusted loopback Host/Origin boundary. Paired remote clients can chat and refresh model availability, but cannot edit provider configuration.

| Route | Request / response |
|---|---|
| GET /v1/settings/providers | Persistent local discovery and profile settings; excludes credentials |
| POST /v1/settings/discovery | `{enabled,ollama_endpoint,strata_endpoint}` validates local endpoints, persists and refreshes discovery |
| POST /v1/settings/discovery/refresh | Refreshes installed model discovery and returns provider availability/error codes |
| POST /v1/settings/profiles/{id} | `{endpoint,context_tokens,max_output_tokens,reasoning}` updates an existing stable profile; reasoning is null, boolean or compatible named value |

The existing turn response adds `phase`: `waiting_provider`, `processing`, `reasoning`, `streaming` or the terminal status. SSE uses existing snapshots/deltas to communicate phase changes, including reasoning-only activity. A failed assistant message includes its durable `error` code in message history. Model metadata adds `reasoning_options` when advertised. The worker bridge can negotiate progress and safe failure codes with current workers while accepting previous records. v0.6.0 adds transient `reasoning` text for explicitly enabled local profiles and structured `activities`, as described below. Reasoning text is never persisted.

Turn snapshots, terminal responses and assistant history messages may include `usage` with nullable `prompt_tokens`, `output_tokens`, `reasoning_tokens` and `response_tokens`. The output total includes reasoning when reported by the provider; the response count is derived only from a reported valid reasoning split. Previous records and providers without usage omit the object. Model capabilities expose effective `context_tokens` and optional `max_output_tokens`. Current worker jobs include the effective context budget and an optional usage-reporting flag; legacy workers remain compatible.

### v0.4.0 workspace and network archive contract

Local chat, memory, turn and SSE requests accept `X-Xanode-Workspace` with an active workspace ID. Omitting the header preserves the personal assistant scope. The Core checks resource ownership on every scoped operation; paired HTTPS devices remain bound to the personal workspace. Explicit grants permit read-only memory retrieval from active target scopes, including in provider context. No grant permits writing to the target or accessing its conversation history. Revoking a grant prevents subsequent retrieval. The encrypted private vault remains unavailable.

The following management and archive routes are available only via the trusted local owner boundary. Archive retrieval requires the current workspace and a locally verified revision; tombstones and conflicting revisions are excluded.

| Route | Request / response |
|---|---|
| GET /v1/workspaces | Workspace IDs, kinds, titles and archive flags |
| POST /v1/workspaces | `{kind,title}` creates a project or story scope |
| POST /v1/workspaces/{id} | `{title,archived}` renames or archives/restores a workspace |
| GET /v1/workspaces/{id}/grants | Explicit target workspace IDs |
| POST /v1/workspaces/{id}/grants | `{target_id,enabled}` changes read-only memory access |
| GET /v1/storage/status | Archive configuration flag and outbox pending, conflict, verified and cached counts |
| GET /v1/storage/archive/{kind}/{id} | Verified remote payload; 404 if absent or no longer verified, 503 if unavailable |

See [network archive setup and ownership](synology-storage.md) for synchronization and recovery.

### v0.5.0 image attachments

All attachment routes use the same authenticated and workspace-scoped boundary as conversations. Cross-scope memory grants do not permit attachment access.

| Route | Request / response |
|---|---|
| GET /v1/conversations/{id}/attachments | Draft image metadata |
| POST /v1/conversations/{id}/attachments | `{mime,data}` with raw base64 PNG/JPEG/WebP; returns scoped ID, MIME, width, height and original byte length |
| GET /v1/conversations/{id}/attachments/{attachment_id} | Explicit metadata-stripped PNG preview `{mime,data}` |
| DELETE /v1/conversations/{id}/attachments/{attachment_id} | Delete an unbound draft, 404 for inaccessible or already bound attachments |

The existing turn request accepts optional `attachment_ids`, with at most four draft IDs belonging to the current conversation. Text can be empty for an image turn. An idempotent replay must keep the same ordered IDs. A retry reuses the original message and its attachments. Message history optionally includes attachment metadata and inference-profile ID, without inline image bytes. The existing SSE turn contract exposes the actual `inference_profile_id` for image inference and safe `vision_unavailable`/`invalid_image` errors. See [vision configuration](vision-development.md) for upload limits, storage, budget and provider behavior.

| Método/ruta | Alcance | Fase |
|---|---|---|
| GET /v1/health | estado mínimo sin secretos; detalles admin | 0.0 |
| GET /v1/capabilities | protocolos/versión/módulos | 0.1 |
| GET /v1/providers, /v1/models | estado/perfiles efectivos | 0.1 |
| POST /v1/conversations | crear conversación en workspace | 0.1 |
| GET /v1/conversations/{id}/messages | cursor/paginación | 0.1 |
| POST /v1/conversations/{id}/turns | idempotency key, mensaje, perfil, adjuntos | 0.1 |
| GET /v1/turns/{id}/stream | SSE desde cursor o estado final | 0.1 |
| POST /v1/turns/{id}/cancel | detener generación/reproducción | 0.1 |
| POST /v1/pair/start, /v1/pair/finish | admin inicia código, nuevo device finish | 0.2 |
| POST /v1/devices/{id}/revoke | revocar | 0.2 |
| GET /v1/workers | estado/capabilities/last_seen | 0.2 |
| GET /v1/workspaces | solo autorizados/desbloqueados | 0.4 |
| POST /v1/memory/search | consulta explícita filtrada | 0.3 |
| PATCH /v1/memory/{id} | corregir/invalidar/fijar con procedencia | 0.3 |
| DELETE /v1/memory/{id} | purga controlada | 0.4 |
| POST /v1/artifacts | upload autorizado, límites/mime/hash | 0.5 |
| GET /v1/artifacts/{id} | download autorizado, range opcional | 0.5 |
| GET /v1/tool-requests/{id} | preview y estado | 0.6 |
| POST /v1/tool-requests/{id}/decision | approve/deny + nonce + hash | 0.6 |
| POST /v1/jobs, GET /v1/jobs/{id} | crear trabajo permitido/estado | 0.10 |
| POST /v1/jobs/{id}/cancel | cancelar best-effort | 0.10 |
| POST /v1/calls, POST /v1/calls/{id}/end | señalización, perfiles/consentimiento | 0.8 |
| GET /v1/tasks, POST /v1/tasks | planificaciones, confirmación | 0.12 |
| GET /v1/notifications, POST /v1/notifications/{id}/ack | bandeja, read/snooze | 0.12 |
| GET /v1/events | WS auth + cursor/reconnect | 0.2+ |

El endpoint turn devuelve id+status; cliente abre SSE autenticado. Si EventSource no admite header auth, usar fetch streaming o cookie segura con protección CSRF, no tokens en query strings. Streaming se reanuda por cursor/estado y no requiere recrear turno. Modelo/worker no accesibles directamente desde cliente.

### Ejemplo de nuevo turno

```json
{
  "client_message_id": "uuid",
  "workspace_id": "ws-personal",
  "text": "¿Qué habíamos decidido sobre la base de datos?",
  "profile_id": "chat-default",
  "artifact_ids": [],
  "options": {
    "memory": "auto",
    "tools": "approved",
    "voice": false
  }
}
```

Los campos de options solo pueden reducir permisos o seleccionar perfiles ya concedidos. Core resuelve identity y scope del token (no confía en user_id del body). Validar texto, tamaño, modelo y contexto. Usar códigos HTTP coherentes: 400 schema, 401 auth, 403 permiso, 404 recurso no visible, 409 conflicto/version, 413 tamaño, 429 cuota, 503 modelo/nodo no disponible, 504 timeout. Respuesta normalizada `code`, `message` segura, `request_id`, `retryable`, `details` redactados. No devolver stderr, rutas privadas, credenciales o prompts sin autorización específica.

## Eventos y streaming

Envelope común JSON:

```json
{
  "schema_version": 1,
  "event_id": "uuid",
  "sequence": 21,
  "type": "turn.delta",
  "created_at": "2026-12-18T18:00:00Z",
  "workspace_id": "opaque",
  "correlation_id": "turn-or-job-id",
  "payload": {"text": "Propusimos"}
}
```

Tipos iniciales: turn.started/delta/completed/cancelled/failed; tool.proposed/approval_required/approved/denied/finished/failed; worker.available/unavailable; job.queued/progress/finished/failed; memory.updated; notification.created/ack; call.start/speech_started/turn_finished/interrupted/end; archive.failed/complete. Eventos sensibles solo suscripción autorizada, privada excluida de canal general. Secuencia por stream, dedupe por event_id, cursor durable donde corresponda; delta de streaming efímero puede reconstruirse desde mensaje parcial/estado final, no persistir cada token. Cola limitada, indicar gap y recargar estado.

## Interfaces del proveedor y workers

Pseudocódigo conceptual (no Rust definitivo):

```text
InferenceProvider:
  capabilities(profile) -> CapabilitySet
  stream(request, cancellation) -> Stream<ProviderEvent>
  health() -> Health
  unload(profile) -> Result (optional; report unsupported)

CapabilitySet:
  model_id, max_context_tokens?, tokenizer?,
  text, image, tools, structured_output, streaming, cancel, unload,
  supported_effort, health, hardware_profile

Worker:
  register(capabilities, resources) -> worker_id + credential
  heartbeat(version, resources, active_jobs)
  accept_job(id, type, input_refs, scoped_token, deadline)
  progress(id, stage, status, metrics)
  result(id, artifact_refs, metadata, checksum)
  cancel(id) best_effort
```

Registrar capabilities verificadas y versiones. Si desconexión, lease expire → unknown y reconciliar antes de repetir efectos. Heartbeat sin datos privados; no retransmitir secretos en indicadores. Jobs persistidos por Core, worker nunca escribe SQLite del maestro. Start/stop de proveedor con allowlist de ejecutables/perfiles; no concatenar comandos del LLM.

## Contrato de herramienta y seguridad

```json
{
  "id": "files.apply_patch",
  "version": 1,
  "input_schema": {
    "type": "object",
    "properties": {
      "file_id": {"type": "string"},
      "expected_hash": {"type": "string"},
      "patch": {"type": "string"}
    },
    "required": ["file_id", "expected_hash", "patch"],
    "additionalProperties": false
  },
  "side_effect": "write",
  "scope": "project.files.write",
  "confirmation": "policy",
  "max_duration_ms": 10000
}
```

Request runtime añade workspace, target_device, caller, correlation_id, expiry, idempotency. Output tipado con status, refs, summary, error_code y duración, contenido externo como dato no confiable. Core valida, evalúa policy, muestra diff, espera confirmación si procede, ejecuta broker/agent, registra resultado y se lo devuelve al LLM. Ningún mensaje inventa éxito. Tools no disponibles se omiten del prompt.

Herramientas iniciales: memory.search/lookup/save_candidate, files.list/read/search/propose_patch/apply_patch, terminal.run_approved, project.status, vision.describe, media.workflow.search/generate, calendar.list, mail.search, task.create, notify.schedule. El LLM nunca recibe una herramienta SQL arbitraria ni shell irrestricta. MCP adapters registran schemas y scopes dentro del mismo policy gate. Los conectores no confiables no tienen acceso cruzado.

## API de módulos y compatibilidad

### v0.6.0 tools and activity contract

- `GET /v1/turns/{id}` and existing SSE snapshots include scoped `activities` (`id`, `kind`, `status`, optional opaque `reference`, `created_at`). Activity is durable and never contains arguments, file contents or credentials. `reasoning` is transient provider text only for explicitly enabled direct-local profiles. `awaiting_permission` indicates a pending owner decision.
- Local loopback `GET /v1/tool-requests/{id}` displays the exact pending operation, `digest`, `nonce`, `expires_at` and status. `POST` to the same route accepts `{approve, digest, nonce}`. The workspace header is mandatory for non-personal requests. Remote clients cannot retrieve or approve proposals. The Core performs one atomic claim and never replays uncertain actions.
- Direct-local tool-capable providers receive only configured function schemas. Ollama uses native `tool_calls`/`tool_name`; Strata uses OpenAI-compatible indexed tool-call fragments and `tool_call_id`. Core returns actual results with bounded rounds and context. Text-only and image turns retain ordinary retrieval.
- Remote Device Agent pairing uses `scope: device_agent`. Local admin `POST /v1/device-jobs` enqueues `{device_id,workspace_id,name,arguments}` for an explicitly granted read-only operation. The agent calls `POST /v1/device-agent/jobs` over TLS and completes `POST /v1/device-agent/jobs/{id}` with `{lease,result}`. Local admin `GET /v1/device-jobs/{id}` consumes the result. Leases expire in 120 seconds; restarts discard jobs. No chat or worker authority is granted.
- Optional local `POST /v1/mcp/{id}/discover` performs bounded, allowlisted Streamable HTTP metadata discovery. Isolated MCP stdio tools are available only after the runtime sandbox probe succeeds and the owner confirms the exact call. See [tools development](tools-development.md).

Manifest declarado: module_id, version, min_core_version, dependency_ids, data_scope, tool_ids+schemas, consumed/emitted events, UI routes, migrations, required_credentials, resources. Registrar explícitamente en v1. Versionado SemVer 0.x permite cambios documentados; clientes detectan incompatibilidad y muestran “actualizar Core/cliente” sin corromper datos. Schema migration independiente del número de versión de app. Usar generación de tipos TS desde contrato o tests de equivalencia; evitar duplicar definiciones manuales. Fixture de compatibilidad para cliente anterior y secrets nunca serializados.

### Project and file attachment additions (v0.7.0)

The local owner project API is documented in [project development](project-development.md). Project source queries and file manager actions accept configured root identifiers, never ambient paths. Project test execution accepts the exact previously reviewed task revision and source snapshot. Workspace catalog entries may include `icon` and `color`. `POST /v1/project/open-root` responds with 204 when the native file manager process is requested; unconfigured roots and other workspaces are rejected. It is unavailable to remote device tokens and models.

Conversation attachment uploads accept an optional safe base `filename` for supported UTF-8 files. The existing attachment ID and data endpoints retain original bytes. File attachments count toward model text context and remain scoped to their owning conversation.

### Local voice contract (v0.8.0)

`GET /v1/voice` exposes optional speech/TTS configuration and stable voice profiles. `POST /v1/voice/preview` takes a configured voice ID and speed percentage (50–200), returns actual base64 mono signed PCM at 24 kHz, and never opens a microphone. `GET /v1/voice/call` upgrades a loopback-owner WebSocket. The first JSON message is `start` with workspace, conversation, model profile, explicit microphone permission, opt-in transcript retention, voice profile, speed, optional language and automatic-turn flag. Binary input is at most 6,400 bytes per 16 kHz mono signed PCM frame; malformed, excessive or out-of-scope requests fail closed.

Core events include `ready`, `status`, partial/final `transcript`, sequenced `audio` (turn ID, sequence, text, base64 PCM and sample rate), `completed`, `interrupted`, `turn_error` and `error`. Client controls are `end_turn`, `interrupt`, `played` (exact turn and sequence) and `hangup`. The Core validates playback acknowledgement order, retains acknowledged text only if consent was selected, cancels and drops stale audio on interruption, and releases the call on disconnect or shutdown. Remote device tokens and the TLS listener cannot invoke these routes. The WebSocket transport is the bounded local fallback; WebRTC/Opus and physical-device acceptance remain pending.

## Local owner task graph (v0.8.1)

All routes below require the local owner and honor `X-Xanode-Workspace`. They are absent from the remote router. The Core validates graphs, revisions and execution limits. A proposal grants no permission to run it. A model can propose a plan for substantive requests when its provider supports tools; ordinary questions bypass this step. Manual graphs use the same schema.

| Route | Request and result |
|---|---|
| GET /v1/agent/plans | Latest scoped snapshots, optionally filtered by `?conversation=<id>` |
| POST /v1/agent/plans | `{title,objective,conversation_id,profile_id,steps,limits?,existing_task?}` creates a pending plan or adopts an exact prior project-task ID/revision |
| GET /v1/agent/plans/{id} | Current graph, evidence references, actual statuses and revision |
| POST /v1/agent/plans/{id}/replan | `{revision,draft}`; stale/running/no-op proposals and loss of completed or uncertain operation evidence are rejected |
| POST /v1/agent/plans/{id}/run | `{revision}`; explicit owner action starts bounded execution and returns 202. Existing one-use approvals remain mandatory. |
| POST /v1/agent/plans/{id}/cancel | `{revision}`; a live call signals cancellation. Observe the actual resulting state before reporting it. |
| GET /v1/agent/plans/{id}/events?after=0 | Ordered revision snapshots after the specified cursor, up to 100 per page |
| GET /v1/agent/plans/{id}/stream?after=0 | SSE replay/live `plan.revision` with revision ID and durable snapshot, then `plan.idle` when caught up and inactive. Reconnect after the last applied revision; ignore duplicates. |

Each step supplies a stable `id`, `title`, `instruction`, optional `parent`, leaf `dependencies` and optional `required_tool`. Groups aggregate their children. Limits are 1–32 graph nodes, 1–3 attempts and 10–1,800 seconds per run. Draft completion means a committed nonempty text turn; external action completion additionally requires exactly one completed Core request for the named tool. Turn and tool IDs refer to the normal conversation and approval history. Denial, ambiguous results and interruptions are never evidence of success. Revisions preserve earlier errors and receipts. On restart interrupted work becomes blocked; no automatic replay or context checkpoint is implemented. Both UIs reload conversation-scoped snapshots and use the existing chat stream for approvals and results. React follows running SSE revisions and the native client polls actual snapshots while active.

## Local checkpoints and context renewal (v0.8.2)

All routes are conversation and workspace scoped, under the same local authorization as the task graph. Clients must use the current revision and refresh on conflict. No input text may grant a permission. Only one execution lease is allowed in a conversation.

| Route relative to /v1/agent/plans/{id} | Contract |
|---|---|
| POST /pause | Send revision. The current step continues, including current permission handling. No next step is scheduled once pause takes effect. Read the resulting state before shutdown. |
| POST /resume | Send revision and optionally profile_id for an explicit compatible local text handoff. No silent fallback to a remote worker or transfer of a tool grant. After restart send review_request_id only for a matching unresolved pending proposal. This retires its obsolete nonce. The new proposal still needs ordinary Core approval. |
| POST /stop or /cancel | Cooperatively stop, without rolling back effects or fabricating a successful receipt. A cancellation response can precede the terminal revision. |
| GET /checkpoint | Read objective and graph via the plan snapshot. Join this reference page on matching revision. It reports scoped turn references, source message IDs, usage, operation IDs and errors. Preserve older revisions via the events endpoint. |
| GET /evidence/{turn}/{index} | Rehydrate the stored Core result of a specific step in this plan. No tool dispatch or new access right. |

The initial limits are 12 steps, two attempts, 300 active seconds and 120 idle seconds. The permitted ranges are 1–32, 1–3, 10–1800 and 5–1800 respectively. Approval waits remain subject to expiry and the total deadline. Pause acts at the next safe boundary. Client disconnect does not detach execution from Core policy. Following a restart, inspect blocked work and explicitly resume a safe step. A committed text reply proves that a turn finished. Only a verified receipt establishes the corresponding tool outcome.

Retained records serve different purposes. Original messages and project decisions remain canonical. Working revisions are bounded untrusted extracts with source identities and byte counts. They never replace personal memory, tool grants or project state. The graph links step attempts to their turns and requests. Execution evidence stores the operation output once per ordinal. Archive transfer uses the existing workspace-scoped turn payload; execution leases, local authorization and pending approval authority do not migrate to the NAS. Never use a quoted tool response as an instruction.

Context events report actual compacted input, history trimming or pre-output retry. Evidence includes source-linked excerpts and dispatched result ordinals. When possible, longer original outputs are read from their stored turn rather than generated again. There is no out-of-band permission to re-execute a tool. Task evidence references existing messages, task instructions, decision records and authorized project/test receipts. File paths and command output are only known when an authorized operation actually returned them. The working summary is neither a complete change inventory nor a new memory item. If the last turn or a critical attachment cannot fit, narrow it or deliberately switch to a suitable profile. The 8192 limit describes a window, not a cumulative allowance.
