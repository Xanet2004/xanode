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

| ID | Riesgo | Probabilidad / impacto inicial cualitativo | Mitigación y fase de comprobación |
|---|---|---|---|
| R-01 | LLM cuantizado repite/olvida y tool JSON no fiable | alta / alta | eval 0.1, 0.3, 0.6; capacidades y perfiles, fallback heurístico/manual |
| R-02 | Contexto sobre límite o prefill lento | alta / alta | budget/tokenizer, resúmenes y selección, 0.1/0.3 |
| R-03 | VRAM/RAM insuficiente para coexistencia | alta / alta | single-heavy, medir, liberar/reload, 0.5/0.8/0.10 |
| R-04 | GTX 1660/Strata no compatible | posible / media | verificar engine actual; Ollama/llama.cpp/worker alterno; portátil local no depende |
| R-05 | VPN/WOL y NAS inaccesibles | alta / media | local DB, caché y retry, no perder turno, 0.2/0.4 |
| R-06 | Encryption failure or private memory leakage | Possible / critical | Enforced scope boundaries, physical separation when justified and deny tests; blocking for v0.4/v0.11 |
| R-07 | Prompt injection o tool destructiva | alta / crítica | policy/diff/confirmación/sandbox, 0.6 |
| R-08 | Corrupción por sincronizar DB viva | posible / crítica | snapshots consistentes y sin SMB DB directa, pruebas restore 0.4 |
| R-09 | Tauri Android/audio WebView/Wayland no compatible | posible / alta | PoCs 0.0/0.8/0.13, cliente web/Kotlin separado si necesario |
| R-10 | Voz lenta por CPU ocupada / interrupción deficiente | alta / alta | pipeline streaming, perfiles, benchmark, PTT 0.8 |
| R-11 | Sonidos falsos o proactividad molesta | alta / media | umbrales, cooldown, opt-in, expiración 0.9 |
| R-12 | ComfyUI custom nodes/modelos incompatibles o inseguros | posible / alta | catálogo, pin/allowlist/consentimiento, 0.10 |
| R-13 | OAuth/push Google/FCM límites o permisos cambiantes | posible / media | APIs oficiales, polling incremental, scopes y opt-in 0.12/0.13 |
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

### Plantilla para una ADR nueva
- ID, fecha, título:
- Estado: propuesta / aceptada / sustituida / rechazada
- Contexto y métricas:
- Alternativas consideradas:
- Decisión y razones:
- Consecuencias / compromisos:
- Prueba de validación / criterio de reevaluación:
- Requisitos y documentos afectados:
