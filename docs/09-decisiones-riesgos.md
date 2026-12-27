# 09 · Decisiones arquitectónicas (ADR) y riesgos vivos

ADRs propuestas/aceptadas para plan inicial, todas pendientes de prueba donde se indique. Si la implementación contradice una decisión, añadir ADR numerada con evidencia y alternativas; no editar silenciosamente la historia.

| ADR | Decisión | Razón | Coste / cuándo reconsiderar |
|---|---|---|---|
| 001 | Local-first, Core único + cliente + worker + device agent | Distribuir uso sin sumar VRAM por VPN, datos bajo control | No HA activo-activo; reconsiderar servidor siempre encendido al ampliar |
| 002 | Rust Core, egui desktop, React/TS browser, React/Tauri Android | Updated by ADR-023/024; native desktop resource efficiency, independent API | Desktop acceptance and Android device testing; fallback Tauri desktop |
| 003 | Specialized Rust/Python workers, optional isolated Hermes | Reuse proven libraries and orchestration where appropriate | On-demand processes, licensing and OS/policy acceptance under ADR-023 |
| 004 | Monolito modular inicial | evita microservicios, Kafka/Redis/K8s y sobrecarga | extraer servicio solo por aislamiento/carga medidos |
| 005 | Provider-agnostic, Strata/Ollama primero | modelos reemplazables, API compatible con matices | tests de capacidades por modelo; llama.cpp opcional |
| 006 | SQLite+FTS5+sqlite-vec local | una autoridad, fácil offline, índice pequeño | sqlite-vec pre-v1; fijar versión y fallback; Postgres+pgvector si métricas justifican |
| 007 | NAS cold objects/snapshots, nunca DB activa | baja latencia, seguridad de datos, no depender VPN | checksum/backup/restauración y caché; no compute en NAS |
| 008 | RAG selectivo, scopes y presupuesto | no buscar en vano, contexto acotado | modelo puede no recordar: búsqueda explícita y eval; no router adicional por turno |
| 009 | Historical private vault and separate indexes; updated by ADR-025 | Private fiction and retrieval isolation | Prefer logical isolation; physical segregation when justified. Encryption, recovery and negative tests remain mandatory |
| 010 | Tool policy fuera del modelo | seguridad de archivos/servicios/hosts | UX confirmaciones; grants temporales, diff, fail closed |
| 011 | Pipeline voz cascada local | controlar CPU/GPU, interrupciones y voces | latencia/expresividad inferiores a audio end-to-end posibles; medir y sustituir |
| 012 | Ambient eventos discretos no raw | coste, privacidad, iniciativa controlada | clasificaciones imperfectas, opt-in y confianza |
| 013 | GPU single-heavy scheduler | 8 GB VRAM/16 GB RAM y ComfyUI | reload lento; fallback opcional/worker remoto, no garantía simultánea |
| 014 | REST+SSE+WS, WebRTC voz | simple en texto, full duplex para audio | compatibilidad webviews/TLS/NAT, PoC de transporte |
| 015 | Scheduler durable en Core, FCM opt-in | no LLM idle, móvil nativo, no Telegram obligatorio | Core apagado no notifica novedades; recordatorios locales, privacidad y restricciones Android |
| 016 | Extensiones por manifest/scopes | módulos futuros sin rediseñar Core | v1 sin plugins no confiables dinámicos |
| 017 | Git monorepo + tags y ramas cortas | continuidad Codex, PR pequeñas, reproducibilidad | solo crear directorios cuando haya código; no secrets |
| 018 | No cloud/pago obligatorio | autonomía y costes controlados | conectores externos opcionales con licencias/quotas/consentimiento |
| 019 | Cliente sin modelos, Core migrable | cambiar Windows/Linux, teléfono ligero | escritor único y snapshots; migración ensayada |
| 020 | Codex principal, OpenHands/Langflow opcionales | evitar herramientas redundantes/recursos | evaluar experimentos aislados cuando haya tarea |

## ADR-021 — Public repository and consistent commit conventions

- Date: 2026-12-18.
- Status: Accepted by the project owner.
- Context: The initial plan assumed a private GitHub repository. The owner confirmed that the existing `xanode` repository should remain public and authorized the first local documentation commit and creation of the v0.0.1 issues. The owner also requested consistent English commit messages.
- Decision: Use a public repository and Conventional Commits (`type(scope): description`, with an optional scope). Write commit messages, issue content and new technical documentation in English. Use neutral project-focused messages without authorship or tool attribution footers. Retain the current no-license decision until a distribution license is explicitly selected. Repository publication and release authorization remain separate decisions.
- Consequences: Public issues, tracked files and Git history must be suitable for public disclosure. Keep credentials, personal information, private workspace data, active databases, models and generated runtime artifacts outside version control. Preserve the existing runtime network and privacy requirements. Pushes and releases continue to require owner authorization. The current task changes no runtime architecture.
- Validation: Verify the remote visibility through GitHub, review the staged baseline for sensitive material, verify the phase issues and initial local commit, and retain the evidence in `docs/STATUS.md`.
- Affected documents: `AGENTS.md`, `README.md`, `docs/07-roadmap.md`, `docs/08-desarrollo-calidad.md`, and `docs/STATUS.md`.

## Registro de riesgos prioritarios

### ADR-025 — Logical memory scopes and stable conversation ownership

- Status: accepted by the owner for the scope evolution before v0.1.0.
- Context: users may have independent assistant knowledge, development projects and private stories with multiple conversations. Original transcript lineage and future structured facts must survive context budgeting and archival.
- Decision: keep a Core-owned SQLite database with mandatory logical scope identifiers and default-deny cross-scope access. v0.1.0 has only one accessible personal workspace. Future partitions, grants, character and world state, events, branching and NAS archival belong to their original milestones. ADR-009's privacy guarantees remain mandatory; physical separation is selected only when the future threat model, encryption or storage needs justify it.
- Consequences: avoid per-project database instances and schema duplication. Scope filters, migration round-trips, cross-scope denial and reindexing must be verified before exposing future retrieval. Never delete original history through context truncation.

The owner accepted [ADR-023 — sovereign Rust authority and conditional Hermes reuse](research/adr-023-hermes-architecture-proposal.md) and [ADR-024 — egui desktop](research/adr-024-desktop-strategy-reassessment.md) for v0.0.1 after F00-08 migration and successful release checks. [ADR-022](research/adr-022-ui-strategy-proposal.md) is superseded for the desktop choice. Retain the Tauri fallback while native Linux GUI and full accessibility verification remain outstanding.

### ADR-026 — Portable initial vector retrieval

- Status: implemented for v0.3.0. The roadmap explicitly permits exact similarity if the sqlite-vec prototype cannot establish portable production use.
- Evidence: the optional sqlite-vec 0.1.6 Windows Python probe passed scoped partition KNN using a synthetic in-memory database. Linux and the statically linked Core extension have not been verified. A dynamic extension in the production process would add a native binary and extension-loading boundary before portability is established.
- Decision: keep FTS5 and reconstructible normalized 384-dimensional vectors in Core-owned SQLite. Use an exact cosine adapter with scope-bound SQL before similarity, an initial per-scope item ceiling and bounded outputs. Use the optional pinned E5 CPU ONNX worker on demand. No model or Python dependency is mandatory for normal chat.
- Consequences: predictable portable behavior and explicit reindexing at the initial scale. Reassess sqlite-vec using the same scope tests when measured scale requires it. The [prototype](../scripts/memory-vector-probe.py) is isolated from production. See [memory development](memory-development.md).

### ADR-027 — Network PostgreSQL archive with offline SQLite authority

- Status: accepted by the owner for v0.4.0; supersedes the NAS share and deferred PostgreSQL portions of ADR-007 and ADR-025. Existing local SQLite and vector-index decisions remain valid.
- Core owns writes, scope authorization, embeddings and revision ordering. SQLite is the local authoritative write journal and offline cache. One PostgreSQL database on the DS925+ stores a durable synchronized archive and pgvector indexes, accessed using authenticated, hostname-verified TLS over LAN or VPN. The NAS runs no inference or embedding services. No SMB mount or Synology Drive is needed.
- Assign a persistent Core identity and monotonically ordered per-record revisions. Persist an immutable pending transfer before sending it; verify its remote digest and revision before acknowledging it locally. A conflicting remote revision is retained and reported for explicit reconciliation; it must never be overwritten by an unacknowledged local revision. The archive is not an independent multi-writer system.
- Remote search receives explicit authorized scope keys, excludes deleted/revoked items, and is reconciled with current local state before context assembly. Grants are read-only and revocable, with deny-by-default behavior. Private vault functionality remains unavailable until encryption and recovery are verified.
- Preserve original local history and unacknowledged data. Remote-derived cache retention is configurable and automatic eviction disabled by default; local original records remain available offline. Separate PostgreSQL backups and local SQLite recovery are required. No credentials or database files are tracked.
- DS925+ supports Container Manager and has an AMD Ryzen 64-bit CPU. Use the official pgvector PostgreSQL 16 image pinned by digest, verified locally on linux/amd64. Physical DSM deployment, LAN/VPN firewall and certificate trust remain manual acceptance tasks. Sources: [DS925+ specifications](https://www.synology.com/en-eu/products/DS925%2B), [Container Manager](https://www.synology.com/en-global/dsm/packages/ContainerManager), [pgvector](https://github.com/pgvector/pgvector), [PostgreSQL TLS](https://www.postgresql.org/docs/16/ssl-tcp.html).

### ADR-028 — Core-approved tools and optional isolated execution

- Status: implementation for v0.6.0 under the owner's approved tools, permissions and activity requirements. ADR-023 and workspace isolation remain authoritative.
- The Core owns the tool registry, validation, exact proposal digest, expiry, an unrepeatable approval claim and actual results. Memory tools reuse current scoped storage, grants, revision checks and outbox. Exact normalized digests of removed or superseded memory are retired locally, including recoverable previous revisions. Legacy purged content cannot be reconstructed. Conflicting semantic claims still require owner review.
- Local directory capabilities use non-following handles and an explicit per-workspace root registry. Read and write operations require local owner confirmation. File modifications preserve a local before image, apply guarded atomic replacement or no-clobber creation, and support a separately approved rollback. External concurrent edits are checked immediately before mutation; the filesystem does not offer a portable compare-and-swap rename across unrelated writers. An uncertain operation is never retried automatically.
- The remote Device Agent has a separate paired role, explicit device/workspace/root grants and short single-use read-only leases. Remote results are ephemeral and owner-only. No remote write or shell authority is granted.
- The optional terminal and isolated MCP stdio adapter use a local Docker Engine with an explicit pinned image, no network/host mounts, no privilege escalation, non-root execution and resource/time/output limits. Runtime probe failure disables execution. Loopback MCP Streamable HTTP supports explicitly configured metadata discovery; arbitrary external HTTP tool execution is unavailable. The contained MCP adapter supports allowlisted tools and closed flat primitive argument schemas; unsupported constraints are rejected. No automatic pulls, plugin discovery, executable Agent Skills scripts or Hermes runtime.
- The owner has requested separate display of actual provider reasoning. Existing no-persistence policy remains; only explicitly enabled direct-local profile reasoning text is streamed transiently, with no worker forwarding or archival. Activity contains bounded type/status labels and opaque identifiers; pending proposal contents are retrieved through local approval endpoints and cleared on completion/restart. See [tools development](tools-development.md).

### ADR-029 — Structured personal facts and verified memory receipts

- Status: accepted for the v0.6.0 reliability correction. Retain the existing scoped SQLite records, revision history, and PostgreSQL archive protocol. Explicit facts use canonical `subject.key = value` text and expose derived structured metadata; ordinary semantic memories remain supported. Interpret recognized legacy first-person facts as user facts only in personal or global scopes; require explicit subjects for structured facts elsewhere.
- Migration 011 disables equivalent active facts within the same scope through versioned changes, preserving records and provenance. Conflicting values require review. Normalize equivalent facts before creating or updating and retain retired identities. The Core reports actual version conflicts and verified success receipts and bounds model-visible search and tool exchange data.
- Narrow personal fact questions with matching approved structured evidence can return the exact value directly. Conflicting retrieved values prompt owner clarification. General conversational answers continue through the provider; direct lookup reports its actual Core activity and no generated token count.
- Reviewed the pinned Hermes memory tool implementation (`tools/memory_tool.py`, `364f658`), including its explicit operation targets and bounded memory store. Retain Xanode's existing Rust scope, revision and authorization mechanisms; no upstream code or dependencies are added. Validate migration, tool approval, recall, and archive synchronization with isolated fixtures.

### ADR-030 — Shared durable agent plans and bounded continuity

- Status: owner-approved product direction; the subsequent owner-approved sequence moves F10-09 into v0.8.1 (F081-01–05) and F11-07 into v0.8.2 (F082-01–04), with advanced coding in v0.8.3 (F083-01–04). Preserve later integration F12-01/F09-03/F09-06/F10-07 and F14-08; no duplicate runtime or ticket.
- Build on v0.7 project tasks, Core approvals, durable job attempts and the existing scoped storage. Use a single task/event contract for coding, narrative and assistant domains, with parent/dependency identifiers, revisions, factual states, checkpoints and explicit cancellation, pause and restart reconciliation. Ordinary chat and simple retrieval bypass planning.
- Use bounded context assembly and honest progress; keep source references, full original history and actual tool receipts. Compact derivative tool output and reconstruct from authorized, relevant records near the model budget. Retain the original evidence. Never claim a job succeeded without verified completion. Checkpoint Git only with owner-approved operations, and detect loops/stalls with configurable limits.
- Evaluate pinned Hermes and OpenCode plan/agent components before implementation; ADR-023 and Core-only authorization remain binding. Validate 8K–16K profiles and the large offloaded 35B only when available; reliability is bounded by the model, hardware and task. Do not promise unlimited execution.

### ADR-031 — Shared scoped narrative and media state

- Status: owner-approved future direction for v0.10–v0.11; no schema or runtime changes today.
- Reuse the SQLite/PostgreSQL/pgvector scope and archive architecture in ADR-025/027. Stories/universes own multiple chats, ordered events and versioned projections. Conversation-specific memory, actor knowledge, player/protagonist separation and disclosure are explicit filters. Keep private vault encryption and deny-by-default external access as an independent security release gate.
- Separate permanent profile fields from temporary state, and distinguish confirmed canon, beliefs, rumors and model-generated proposals. Authorize and validate structured changes, link source messages, retain reversible revisions, and record in-world clock separately from real time. Branches reference immutable lineage. Character attributes, including optional adult-only fields, use extensible user-editable schemas and remain private by default.
- Use typed relationship links, labeled direction and history; show a graph constructed from stored links. Media generation references exact scoped scene/event revisions, receives only authorized assets, retains provenance and is optional/on demand; background work never blocks dialogue. No automatic model/node downloads or disruption of unrelated processes. Voice profiles are reusable references to the v0.8 capability.
- Review SillyTavern, Character Card V2 and RisuAI as design/interoperability references before adopting any schema or code. The published [Character.AI memory overview](https://blog.character.ai/memory/) describes story pins, actor-specific editable facts and context-usage visibility; [CrushOn's continuity guide](https://companion.crushon.ai/blog/how-to-keep-long-ai-roleplay-consistent/) discusses selective memory, scene continuity and concise recaps. Use these as product behavior references only. Verify upstream licenses at the pinned revision before importing; no external implementation, proprietary interface, character or asset is adopted by this ADR.

### ADR-032 — Proactive assistant authority and notifications

- Status: owner-approved future direction, v0.12–v0.13. Extend the single Core task/event API and durable scheduler/outbox, with deterministic polling and timezone-aware reminders. Only relevant new evidence triggers optional LLM classification; distinguish suggested obligations from confirmed tasks and track source/date.
- Use minimal OAuth read grants for Gmail and Calendar; Drive and vetted web/RSS sources are opt-in. Confirm external writes and account actions explicitly. Travel/departure reminders require current verified estimates or an explicit unknown status and user-defined margins.
- Notifications have Done, Snooze, Reschedule and Dismiss/Will not do actions, dedupe, quiet hours, cooldown, optional deadline escalation and a configurable latest useful moment. Daily/periodic reviews include evidenced conflicts, birthdays and optional gift reminders. Mobile reminders already synchronized may run offline; no new Core/account information is fabricated. Keep private content out of push payloads and shared notification surfaces.
- v1.0 consolidates scoped revocable UI grants, settings, accessible composer and attachment controls, factual collapsible activity/task progress, contextual project/story panels and multilingual accessibility without changing Core authority.
### ADR-033 — Optional local PCM voice and scoped transcript receipts

- Status: published v0.8.0 implementation, using ADR-011/014's approved fallback while WebRTC/Opus and physical platform acceptance remain pending.
- The Core owns one local-owner call lease, scope, profile, limits and interruption. Clients explicitly request system microphone permission, stream bounded mono PCM and play actual synthesized chunks. The loopback WebSocket uses 16 kHz input and 24 kHz output; the remote TLS router exposes no voice routes in this milestone. Audio is ephemeral; optional transcript retention is immutable per call and uses the ordinary scoped SQLite/archive path. Playback acknowledgement is software evidence; lost acknowledgements are treated as unknown/unheard rather than completed audio.
- Use CPAL and browser AudioWorklet/Web Audio for I/O, Faster Whisper CPU INT8 and bundled Silero VAD for local recognition, and optional Kokoro ONNX CPU for sentence synthesis. Start the trusted, explicitly configured Python worker only on demand; restrict its environment and allowed operations, paths and payloads. No model or worker command can alter Core permissions. No runtime downloads, raw audio files or external inference are required. Manual push-to-talk and explicit interruption remain reliable fallback controls.
- The worker dependencies are locally installed and excluded from the portable archive, including GPL-3.0 phonemizer-fork and eSpeak-related dependencies. No upstream source or models are copied to Git. Future redistribution requires pinned component/model/voice-asset license and notice review under ADR-021. Physical playback/echo, Linux GUI/audio runtime, remote/Android WebRTC, and Smart Turn remain open. Later optimization is recorded in the voice development guide and the updated roadmap.
| ID | Riesgo | Probabilidad / impacto inicial cualitativo | Mitigación y fase de comprobación |
|---|---|---|---|
| R-01 | LLM cuantizado repite/olvida y tool JSON no fiable | alta / alta | eval 0.1, 0.3, 0.6; capacidades y perfiles, fallback heurístico/manual |
| R-02 | Contexto sobre límite o prefill lento | alta / alta | budget/tokenizer, resúmenes y selección, 0.1/0.3 |
| R-03 | VRAM/RAM insuficiente para coexistencia | alta / alta | single-heavy, medir, liberar/reload, 0.5/0.8/0.12 |
| R-04 | GTX 1660/Strata no compatible | posible / media | verificar engine actual; Ollama/llama.cpp/worker alterno; portátil local no depende |
| R-05 | VPN/WOL y NAS inaccesibles | alta / media | local DB, caché y retry, no perder turno, 0.2/0.4 |
| R-06 | Encryption failure or private memory leakage | Possible / critical | Enforced scope boundaries, physical separation when justified and deny tests; blocking for v0.4/v0.11 |
| R-07 | Prompt injection o tool destructiva | alta / crítica | policy/diff/confirmación/sandbox, 0.6 |
| R-08 | Corrupción por sincronizar DB viva | posible / crítica | snapshots consistentes y sin SMB DB directa, pruebas restore 0.4 |
| R-09 | Tauri Android/audio WebView/Wayland no compatible | posible / alta | PoCs 0.0/0.8/0.11, cliente web/Kotlin separado si necesario |
| R-10 | Voz lenta por CPU ocupada / interrupción deficiente | alta / alta | pipeline streaming, perfiles, benchmark, PTT 0.8 |
| R-11 | Sonidos falsos o proactividad molesta | alta / media | umbrales, cooldown, opt-in, expiración 0.13 |
| R-12 | ComfyUI custom nodes/modelos incompatibles o inseguros | posible / alta | catálogo, pin/allowlist/consentimiento, 0.12 |
| R-13 | OAuth/push Google/FCM límites o permisos cambiantes | posible / media | APIs oficiales, polling incremental, scopes y opt-in 0.10/0.11 |
| R-14 | Core apagado, avisos no llegan | alta / media | recordatorios locales y estado última sync, no inferir nuevas tareas |
| R-15 | Demasiada arquitectura antes de MVP | alta / alta | vertical slices, un ticket, no dependencia futura, status |
| R-16 | Licencias voz/modelos o datos externos impiden uso | posible / alta | revisión de cada licencia/peso y consentimiento, no distribuir assets sin permiso |
| R-17 | Retención de backups contradice borrado | posible / alta | policy retención, tombstones, informar purga diferida 0.4 |
| R-18 | Uso exagerado de tokens Codex o dependencia agente | posible / media | docs compactas, Sol por defecto, fixtures y review acotada |
| R-19 | Cámara futura no identifica objeto pequeño | alta / media | última observación + confianza/evidencia, etiquetas, no prometer verdad actual |
| R-20 | Name/slug ocupado o marca existente | posible / baja | confirmar disponibilidad antes de publicar; provisional editable |

## Preguntas abiertas por puerta de decisión

- **0.0.1:** project name and slug, repository owner, minimum toolchain, browser/Tauri desktop and initial licensing decision (see ADR-021).
- **0.1.0:** endpoint/modelos que realmente funcionan en cada máquina; contexto/sampling; RAM/VRAM cold/warm; APIs disponibles.
- **0.2.0:** conexión OpenVPN y TLS, pairing UX, arranque sin UI, puertos/config del host, política de worker.
- **0.3.0:** integración real sqlite-vec+rusqlite y embeddings ONNX, validez del corpus, thresholds y retención.
- **0.4.0:** share NAS, espacio, cifrado, tiempo de backup, recovery key, política snapshots y purga; no almacenar datos privados en docs.
- **0.5–0.10:** visión disponible, STT/TTS idiomas/calidad, WebRTC y audio, detector ambiente, workflows existentes y compatibilidad GPU.
- **0.11:** seguridad vault y backups; persistencia, permisos, UI discreta, contenido configurable y pruebas.
- **0.12–0.13:** proveedor búsqueda (costes/cuotas), cuentas/scopes Google, FCM opt-in, intervalos y notificaciones, Android reales.
- **1.0:** migración Windows→Linux, recuperación y estabilidad; no afirmar capacidades no probadas.

### ADR-034 — Version-aware local Core lifecycle (accepted)

Portable clients verify the adjacent executable and running Core version before connecting. A version match permits reuse; an older Core may be replaced only when it explicitly supports local managed shutdown, presents the Xanode identity, and accepts an OS-local management credential. The Core refuses shutdown while a request, generation, project operation, voice call or device job is active. Legacy and remotely managed instances require explicit operator shutdown. Unknown port occupants are never terminated. A verified SQLite snapshot precedes a version transition and a local version marker prevents newer launchers or Cores from opening a previously upgraded installation with an older version. Existing configuration and credentials remain in the OS-local directories; serde defaults handle new compatible settings. The Core remains independent of the client lifecycle.

### Plantilla para una ADR nueva
- ID, fecha, título:
- Estado: propuesta / aceptada / sustituida / rechazada
- Contexto y métricas:
- Alternativas consideradas:
- Decisión y razones:
- Consecuencias / compromisos:
- Prueba de validación / criterio de reevaluación:
- Requisitos y documentos afectados:

### ADR-035 — Product priorities and shared continuity (accepted)

Coding, persistent fiction and proactive assistance share the same scoped Core orchestration, renewal and authorization contract. Deliver F081, F082 and F083 first. ADR-031 now targets F09 for canonical state and F091 for optional dynamics. ADR-032 targets F10 scheduling and F11 delivery. F12 supplies optional media and F13 improves calls and sound recognition. Neither rendering nor ambient capture gates the story engine. ADR-033 calls remain available. F14 stabilizes the product before optional distributed execution in v1.x.

Keep issue identities, old acceptance details and released milestones. For future tickets, old F09 becomes F13, F10 becomes F12, F11 becomes F09 (character media moves to F091-04), F12 becomes F10 and F13 becomes F11. The previously moved F10-09 and F11-07 retain their F081 and F082 identities. The active roadmap supersedes legacy scheduling references.

### ADR-036 — Source-backed context renewal and execution recovery

Accepted under ADR-023/030. Reviewed pinned [Hermes compressor](https://github.com/NousResearch/hermes-agent/blob/364f6582025d4c9c85690e1030924699f175b02d/agent/context_compressor.py) (original-window fallback), transcript views in hermes_state.py and the optional run_agent.py loop. Reviewed OpenCode v1.2.0 [compaction](https://github.com/anomalyco/opencode/blob/ffc000de8e446c63d41a2e352d119d9ff43530d0/packages/opencode/src/session/compaction.ts), session prompt loop and processor (recent tool protection, session retry and unfinished call reconciliation). Both MIT. Reimplement the bounded behavior independently because upstream session ownership, a second inference call and a fixed 40K tool tail do not suit scoped offline 8K sessions. No upstream code or dependencies copied. Recheck pins and notices on upgrade using scope, context and replay tests.

Keep graph snapshots and turn IDs as checkpoints. Scoped revisions link the evidence needed to reconstruct working context. Core approvals are never inferred from text. Committed operations require receipts and arbitrary uncertain operations require review. Authoritative evidence outlives derived excerpts. Store SQLite working records locally and attach scoped evidence to the existing turn archive without remote execution authority. Revert via a verified pre-upgrade snapshot, never by opening newer schema files with an old Core.
