# 07 · Roadmap de implementación por entregas

Estado inicial: **ninguna fase implementada**. Las versiones son hitos previstos, no fechas o promesas. Se cierran únicamente con pruebas y documentación. Fases 0.1–0.4 proporcionan una base usable; 0.5–0.10 añaden capacidades; 0.11–0.13 completan productos; 1.0 estabiliza. Una fase se divide en tickets pequeños (una rama/PR por cambio coherente); no generar el proyecto completo en un solo prompt.

**Convención:** [Fxx-nn] ticket. Cada bullet indica entrega verificable. Pruebas comunes: build/lint/test, permisos, no secretos, logs redactados, migración/rollback cuando aplique, prueba manual en hardware real cuando sea necesario. No instalar paquetes/modelos de fases futuras. Priorizar vertical slices.

## v0.0.1 · Fundamentos

**Status:** released on 2026-12-20. [Release v0.0.1](https://github.com/Xanet2004/xanode/releases/tag/v0.0.1), [verified CI](https://github.com/Xanet2004/xanode/actions/runs/50492663793) and [closed milestone](https://github.com/Xanet2004/xanode/milestone/1). See [STATUS.md](STATUS.md) for platform limitations. v0.1.0 has not started.

**Resultado:** repositorio reproducible, contratos base y stub que compila, sin inferencia. Depende de nombre, repositorio y autorización del usuario.
**Requisitos:** NF-01/10/11/12; base F-32.

- [F00-01] Confirm the name and slug, public repository visibility (ADR-021), and first documentation revision; create issues for the active phase and maintain `docs/STATUS.md`. Remote repository creation and pushes require authorization.
- [F00-02] Prototipo mínimo Rust stable/Cargo workspace (core/server), Axum /health loopback, config con defaults y rutas OS, tracing redactado. Crear fixture, test 200/errores y parada limpia; no workers.
- [F00-03] React+TS mínimo (Vite/pnpm) cliente web de health; prueba Tauri 2 desktop en Windows/Linux cuando entorno esté disponible. Confirmar toolchains y permisos webview.
- [F00-04] CI GitHub Actions Windows y Linux: cargo fmt/clippy/test, TS typecheck/lint/test; lockfiles, .gitignore, escaneo secrets, plantilla de config no sensible y manual dev inicial.
- [F00-05] Preflight de recursos: reportar SO, RAM/disco y GPU si disponible sin requerir NVIDIA; no descargar modelos. Smoke test y registrar platform matrix.
- [F00-06] Evaluate desktop UI frameworks and cross-platform strategy: screen Tauri, Slint, Iced, egui and GPUI using official evidence; build isolated comparable prototypes, measure release workloads, document trade-offs and propose an ADR. Preserve the production frontend pending owner approval. Complete this evaluation and any approved follow-up verification before the release gate.
- [F00-07] Reassess architecture and Hermes Agent reuse: audit a pinned stable upstream release, map all requirements, evaluate backend and UI alternatives, run isolated mock/resource tests, review security and licensing gates, and present a proposed ADR and revised roadmap for owner approval. Preserve production and defer migration and the next milestone.
- [F00-08] Adopt owner-approved ADR-023 and conditionally accepted ADR-024; implement native egui health client, preserve browser and Tauri fallback, verify visuals, interaction, resources and full foundation suite, then obtain publication approval and hosted Windows/Linux CI before milestone closure.

Approved reuse sequence (ADR-023): review Hermes source before each relevant ticket. Start with provider/profile and skill metadata in 0.1, without executing tools. In 0.2 define and verify worker isolation, protocol and fail-closed broker with mocks. In 0.3 evaluate selective retrieval/context adapters. In 0.6 require adversarial isolation, authorization, dependency licensing and actual resource tests before executable agent, skill, MCP or computer tools. Progressively evaluate coding/delegation (0.7), voice (0.8), ComfyUI (0.12), Google/scheduling (0.10) and plugins in their original milestones. Core retains all writes, credentials, memory, permissions and workspace isolation. Hermes installation is optional. Preserve every requirement and existing ticket acceptance criterion.

**Exit:** a clean checkout builds in hosted Windows and Linux CI; /health responds and native desktop/browser show online/offline states; no tracked secrets or generated artifacts. Local smoke, resource and platform results are documented. Retain the Tauri and browser fallback if native desktop acceptance fails on a platform and record the blocker before packaging. The owner must approve visuals and publication. Chat remains in v0.1.0.

## v0.1.0 · Chatbot local

**Status:** local implementation and verification; [milestone v0.1.0](https://github.com/Xanet2004/xanode/milestone/2) remains open pending owner approval to publish and hosted checks. See [STATUS.md](STATUS.md). No v0.2.0 work started.

**Resultado:** chat real con historial y streaming en el portátil; puede usar modelo Strata existente o Ollama sin código específico del UI.
**Depende:** 0.0.1. F-01/02/32, NF-03/06/07/11.

ADR-025 (owner-approved scope evolution): v0.1.0 persists original history and stable conversation/workspace identifiers in a single local SQLite database. In v0.3–0.4 introduce explicit global-user, assistant, project and story scope ownership, configurable cross-scope grants, and NAS archive/cache; project and story-specific features remain in their corresponding milestones. In v0.11 add private roleplay isolation, character-specific knowledge/relationships, world state, chronological events, and story branching/duplication/export/archival. Preserve original history and default-deny all cross-scope access. Physical separation is justified only by later security or storage requirements.

- [F01-01] SQLite local + migración inicial (conversation/message, workspace personal interno, settings), servicio de repositorio, IDs, estados partial/committed/cancelled. Test persistencia/restart en temp dir.
- [F01-02] Provider trait, Mock streaming, health/capabilities/timeout/cancel; config endpoint, model id y contexto, sin credenciales hardcoded. Tests contract de chunks, fallo y cancel.
- [F01-03] Implementar Strata OpenAI-compatible adapter; endpoint local configurable, parse SSE sin depender de una quant concreta. Probar manual con modelo que el usuario ya tiene; registrar rendimiento y si acepta tools/visión, sin activarlos.
- [F01-04] Adapter Ollama, pruebas de proveedor simulado y smoke opcional modelo existente; selector de perfiles y fallback manual, no descarga. Error contexto excedido explica límite y no lo etiqueta VRAM.
- [F01-05] API turn/stream/cancel, idempotencia y finalizar transacción al terminar; estado de parcial, reintento sin duplicados. Medir overhead con fixture.
- [F01-06] UI chat (crear/abrir/eliminar controlado, streaming, stop, reintento, model picker, scroll, accesibilidad), feedback de errores y modelo desconectado.
- [F01-07] Pruebas reales de conversación larga sintética y reinicio; budget básico de historial para no exceder contexto, sin RAG.

**Salida:** 2 conversaciones persistentes tras reinicio, streaming y stop correctos, modelo offline da error claro, ningún pago/descarga automática, Mock y adapters probados (marcar hardware no disponible). Reporte de p50/p95 y tok/s reales separados de overhead. Solo chat y texto: no tools/voz/visión aún.

## v0.2.0 · Servidor maestro, clientes y nodos

**Resultado:** portátil como Core e inferencia; cliente remoto en Arch o navegador por VPN, sin modelo local; mínima base de worker independiente.
**Depende:** 0.1. F-03/04/32; NF-08/10/15.

- [F02-01] Authentication device pairing: código único corto/expiración, aprobación admin, token scoped y revocación; loopback por defecto, bind LAN/VPN solo explícito y TLS verificado. Negative tests token y device revoked.
- [F02-02] Separar lifecycle cliente/Core; selector de servidor, configuración persistente, reconexión SSE/event state; cliente puro no instala Python ni pesos.
- [F02-03] Configuración de arranque de usuario Windows/Linux (opt-in), shutdown/restart limpio, Core único. Documentar IP/hostname y uso OpenVPN; sin abrir puertos/router.
- [F02-04] Registro worker con heartbeat/capabilities; bridge de inferencia remota autenticado para tarea completa; mock de desconexión. Aún no scheduler GPU sofisticado.
- [F02-05] Test dos clientes simultáneos sobre misma conversación, cursor/retry/idempotencia, Core local mantiene chat con NAS/worker apagado; permisos admin vs client.
- [F02-06] Smoke LAN y VPN entre máquinas si disponibles; medir RTT/TTFT; cliente web móvil experimental solo texto, sin prometer segundo plano.

**Salida:** cliente remoto autenticado usa modelo de portátil; no accede a motores/DB directamente; token revocado bloquea; reintento no duplica; desconectar worker no rompe local. Si WOL/PC no disponible, mock y prueba local + nota: no certificar VPN hasta probar. No tensor-parallel por WAN.

## v0.3.0 · Memoria selectiva e historial

**Resultado:** recuperar hechos de conversaciones antiguas cuando hacen falta; conversación directa sin búsqueda innecesaria.
**Depende:** 0.2. F-05/06, NF-05/11/12/16.

- [F03-01] Esquema memory_item/source/chunk/embedding/version, edición y procedencia, resumen de historial y token budget configurable. Mock de contexto excedido y resumen.
- [F03-02] FTS5 + prototipo sqlite-vec, adapter vector trait, E5 Small CPU ONNX worker bajo demanda (probar versión/licencia), batch/reindex. Si no cumple portabilidad, fallback exacto/FTS con ADR.
- [F03-03] Memory.search híbrida scope-first, top-k/umbral/tokens, limitador, IDs y fuentes; consulta explícita y heurística para proveedor sin tools. No clasificador adicional siempre activo.
- [F03-04] Extracción de candidatos diferida (job local simple), dedup/corrección/invalidación, consentimiento y UI recuerdos (buscar/ver/editar/fijar); no convertir hipótesis en hecho.
- [F03-05] Corpus de evaluación sintético es/en con preguntas directas, antiguas, ambiguas, fechas, versión corregida, desconocidas y separadas. Medir recall@5, llamadas evitadas, latencia, calidad, contexto.
- [F03-06] Diagnóstico local de “buscó / no buscó” sin contenido sensible global; probar conversación larga y errores de contexto.

Owner-requested v0.3.0 corrective tasks after manual v0.2.0 Windows testing:

- [F03-07] Fix Ollama reasoning-only streams, output exhaustion and error classification; configurable reasoning per compatible profile and a short real-model smoke.
- [F03-08] Discover local Ollama/Strata models and persist stable editable profiles and provider endpoints without routine TOML editing.
- [F03-09] Provide observable generation progress, durable safe error diagnostics and regression tests without private logging.
- [F03-10] Prepare optimized Windows/MSVC and Linux portable archives, checksums and optional local Core launcher; preserve independent and remote operation.
- [F03-11] Construct concise configurable Core-owned system context with actual model/provider, permissions, memory scope and no unsupported tool claims.
- [F03-12] Use model-specific editable context and generation budgets, preserve essential context, forward effective limits to supported provider controls, and persist/display reported token usage.

**Salida:** memoria persiste, muestra procedencia, recuerda hecho etiquetado y su corrección; suite sin fugas/saludos innecesarios, fixture de contexto no desborda; publicar resultados respecto a objetivos de doc 03. No archivar a NAS aún salvo backup manual seguro.

Implementation decision ADR-026: the optional pinned sqlite-vec partition probe is kept outside production; use bounded exact similarity over scope-bound, rebuildable SQLite vectors and FTS5 with the local CPU E5 worker until production extension portability is verified. Broader workspace access, grants and NAS storage remain in their corresponding phases.

## v0.4.0 · Workspaces, NAS y recuperación

**Outcome:** independent workspace scopes, offline SQLite and network PostgreSQL/pgvector persistence on the DS925+, verified archival, synchronization and recovery (ADR-027).
**Depende:** 0.3. F-07/08/34/27 base; NF-08/09/10/11.

- [F04-01] Workspace ownership, CRUD/policy, default-deny cross-scope grants and scoped conversation, FTS and vector retrieval. Keep the unencrypted private vault unavailable.
- [F04-02] Local storage abstraction, catalog, durable revision/outbox records, cache retention and disabled-by-default eviction of verified remote-derived cache.
- [F04-03] Authenticated TLS PostgreSQL/pgvector archive adapter, idempotent transfers, verified digests, conflict and tombstone handling, reconnection/backoff and historical scoped retrieval.
- [F04-04] Synology Container Manager deployment package, pinned image, migrations, least-privilege app role, health checks, backup/restore and Windows/Linux validation scripts.
- [F04-05] Isolated local PostgreSQL integration, offline/reconnection, data integrity, revision conflicts, deletion and scope tests, migration and recovery.
- [F04-06] Minimal workspace controls in egui and React, disabled private vault until encryption is verified, portable binaries and manual NAS acceptance checklist.

**Exit:** zero unauthorized retrieval in negative fixtures, verified remote archival and retrieval, offline write continuity, conflict/deletion handling and restoration in a clean environment. No NAS inference, mounted share or physical deployment required for local implementation. Physical LAN/VPN/NAS acceptance remains pending until the owner returns.

## v0.5.0 · Visión y adjuntos

**Resultado:** preguntas sobre imágenes proporcionadas con proveedor compatible.
**Depende:** 0.4. F-09, NF-07/10/16.

- [F05-01] Upload/preview de imagen, comprobación MIME/dimensiones/tamaño, metadata stripping según configuración, artefactos scoped y lifecycle.
- [F05-02] Adapter capacidad visión (Strata configurado vision on **si viable** o worker independiente), profile por modalidad, mock y fixtures; modelos sin visión rechazan correctamente.
- [F05-03] Pipeline resize/encode y presupuesto de VRAM/contexto, UI adjuntar/cancelar/estado; referencias de imagen por ID, no repetir base64 en eventos ni en prompts innecesarios.
- [F05-04] Evaluar imágenes sintéticas (objeto/texto sencillo, ambigüedad, imagen borrosa), respuesta con incertidumbre, prueba de acceso cruzado, captura de desktop queda opcional y con permiso.
- [F05-05] Probar en hardware objetivo o documentar incompatibilidad/fallback. No bajar otro modelo sin decisión.
- [F05-06] Correct multimodal context and generation budgets, preserve original dimensions below the configured maximum, distinguish context and output exhaustion, allow explicitly requested historical image reanalysis, and configure send shortcuts. Verify with a locally installed model and Windows/Linux CI before publication.

**Salida:** al menos un perfil compatible interpreta fixture de forma comprobable y puede rechazar capacidades ausentes; archivos grandes o falsos se bloquean; metadata y storage protegidos. No ComfyUI aún.

## v0.6.0 · Herramientas, permisos y Device Agent

**Resultado:** controlar archivos y comandos concretos en equipo autorizado con diff, confirmación y auditoría.
**Depende:** 0.5. F-10/11, NF-10/12/15.

- [F06-01] Tool registry JSON schemas + policy engine deny-by-default; scopes por workspace/device/root, expiry, grants, audit y preview. Confirmación ligada a hash y versión, negative tests.
- [F06-02] Device Agent local/remote básico; pair role, roots permitidas, token por operación; list/read/search con canonicalización, symlink/junction/traversal. Fixtures fuera de root no accesibles.
- [F06-03] Proponer y aplicar patch/crear con hash previo, diff, atomic write cuando posible, backup/rollback y confirmación de overwrite/delete. No repetir escritura incierta.
- [F06-04] Terminal approved argv/cwd, timeout, output truncado, entorno limitado, sin admin; allowlist y sandbox por plataforma; herramienta no implementada no se anuncia.
- [F06-05] Provider tools/JSON testado o modo confirmación manual; máximo rondas, cancelación, tool output no confiable; UI approvals y deny.
- [F06-06] Prototipo de control GUI autorizado en Windows y Linux (Wayland portals; fallback no disponible). Solo acciones con consentimiento visible; no garantizar control global si SO lo impide.
- [F06-07] Core memory tools with scoped search/get/list, revision-bound create/update/delete proposals, actual provider results and retired-memory protection.
- [F06-08] Explicit MCP discovery and isolated execution, allowlisted Agent Skills metadata and instructions, no unrestricted Hermes or external tool runtime.
- [F06-09] Shared factual activity events, opt-in transient provider reasoning, basic Markdown and code-block copy in egui and React.
- [F06-10] Personal fact recall and identity normalization, revision-safe deduplication, verified memory tool receipts, actionable failures, bounded tool rounds and provider completion reasons. Verify scope isolation and existing 4B and 9B profiles.

**Salida:** patch fixture solo tras aprobación, rechazo mantiene bytes, permisos expiran y no se reutilizan con cambios, log sin secretos, lectura fuera bloqueada, comando permitido termina/timeout. GUI es S y puede quedar pendiente con nota. Ninguna acción destructiva sobre datos reales.

## v0.7.0 · Modo proyectos/programador

**Resultado:** asistente de código que retoma un repo, entiende arquitectura contextual y modifica/testea con permiso.
**Depende:** 0.6 y memoria. F-12/13; NF-10/16.

- [F07-01] Proyecto workspace con roots/device, repo branch/commit, tareas, decisiones, AGENTS.md propio; UI selector proyecto y estado.
- [F07-02] Tree/search ripgrep/FTS + índice incremental code/docs por hash; ignore secretos y binarios; lectura rangos/símbolos; fuente file+commit/working tree.
- [F07-03] Flujo issue→plan→diff→test→resultado; tool broker, test/formatter sandbox, no sobrescribir user changes; Git status/diff, commit opcional con autorización.
- [F07-04] Evaluar OpenCode como adapter aislado (probar con modelo local que siga tools); si no permite policy gate, mantener herramientas propias, agente externo solo en sandbox/fixture. Comparar OpenHands solo si aporta valor.
- [F07-05] Eval en repo sintético: bug, archivo no relevante, test fails/passes, cambio usuario concurrente, repos distintos/metadatos, proyecto recordado tras reinicio.
- [F07-06] UI tarea/panel diff/test output/recordar decisiones; grant opcional de disponibilidad personal (no vault).
- [F07-07] Generic scoped file attachments through file selection, supported clipboard formats and drag-and-drop. Preserve originals and provide explicit unsupported-format errors.
- [F07-08] Expandable, scrollable project navigation with optional icons and colors; open authorized project directories in the native file manager. Improve code syntax highlighting without changing Core authorization.

**Salida:** una tarea de código realista sobre fixture, diff revisado, test ejecutado y resultado verdadero, proyecto recuperable tras reinicio y no acceso a otro repo. No publicar/push automático.

### Future milestone issue planning

| Version | Milestone | Tickets |
|---|---|---|
| v0.8.0 | [9](https://github.com/Xanet2004/xanode/milestone/9) | F08-01–07 (#64–69, #112) |
| v0.8.1 | [16](https://github.com/Xanet2004/xanode/milestone/16) | F081-01–05 (#83, #113, #115, #114, #120) |
| v0.8.2 | [17](https://github.com/Xanet2004/xanode/milestone/17) | F082-01–04 (#90, #118, #116, #117) |
| v0.8.3 | [18](https://github.com/Xanet2004/xanode/milestone/18) | F083-01–04 (#119, #121, #123, #122) |
| v0.9.0 | [12](https://github.com/Xanet2004/xanode/milestone/12) | F09-01–03, 05–06 (#84–86, #88–89) |
| v0.9.1 | [19](https://github.com/Xanet2004/xanode/milestone/19) | F091-01–04 (#124–126, #87) |
| v0.10.0 | [13](https://github.com/Xanet2004/xanode/milestone/13) | F10-01–07 (#91–97) |
| v0.11.0 | [14](https://github.com/Xanet2004/xanode/milestone/14) | F11-01–06 (#98–103) |
| v0.12.0 | [11](https://github.com/Xanet2004/xanode/milestone/11) | F12-01–08 (#75–82) |
| v0.13.0 | [10](https://github.com/Xanet2004/xanode/milestone/10) | F13-01–06 (#70–74, #127) |
| v1.0.0 | [15](https://github.com/Xanet2004/xanode/milestone/15) | F14-01–08 (#104–111) |

Planning these issues does not authorize implementation or publication ahead of their existing phase gates.
## v0.8.0 · Llamada y voces

**Resultado:** conversación hablada streaming con interrupción y voces elegibles sin API de pago obligatoria.
**Depende:** 0.2/0.3/0.6 para scopes. F-14/15; NF-04/05/06/07.

- [F08-01] PoC audio local desde cliente (mic permiso, sample rate/resampling, jitter buffers) y transporte WebRTC/Opus, fallback acotado; comprobar Windows/Linux realmente.
- [F08-02] Worker STT Faster Whisper CPU INT8, transcripción parcial/ventanas, Silero VAD y Pipecat Smart Turn; fixtures es/en, silencios y ruido. PTT fallback.
- [F08-03] Conectar turn aggregator a chat streaming con perfil breve, sentence chunking y TTS Kokoro CPU. Voice picker/preview, velocidad y volumen; alternativa Piper si necesario.
- [F08-04] Barge-in: stop reproductor, cancelar upstream, drop old frames, reconciliar historial, eco. UI mute/hangup y estado listening/thinking/speaking.
- [F08-05] Integrar scopes y persistencia de transcripción opt-config, ausencia de audio bruto por defecto; desconexión y cierre sesión liberan mic.
- [F08-06] Benchmark caliente/frío en hardware (primer audio, turn end, p50/p95, CPU, RSS, interrupción), test 10+ turnos y pausas, registrar fallos y alternativas.
- [F08-07] Version-aware portable launch: verify package, client and Core versions; reuse compatible Cores, safely stop only authenticated idle managed instances, refuse conflicts and downgrades, preserve data/configuration with verified SQLite backups and show actionable diagnostics. Hosted Windows/Linux launcher regression required.

Voice profile IDs are reusable in future stories. Keep the existing local voice acceptance, privacy, optional transcript and explicit microphone gates.

**Salida:** llamada breve real con voz local, interrupción funcional, permiso denegado manejado, sin grabaciones residuales, métrica publicada. Objetivo 0.5–2 s aspiracional; si no se alcanza, registrar bottleneck/perfil y decisión antes de declarar calidad. No ambient automático aún.

## v0.8.1 — Universal agent orchestration

**Depends on:** 0.7, 0.8; F-35, F-36 (execution bounds only), NF-09/10/12/15/16.

- [F081-01] Extend the existing scoped project-task storage with one persistent plan/task graph, stable hierarchy/dependencies, revision history and actual states. Moved from F10-09 (#83); do not duplicate legacy project tasks.
- [F081-02] Core-owned execution through existing providers and permission gates, actual results and errors, bounded retries/time/steps, cancellation and repeated-work detection. Unknown or irreversible actions never retry automatically; a result must have evidence.
- [F081-03] Conditional model-assisted planning for complex requests, validated dynamic replanning with revision checks and preserved completed work. Simple chat and searches bypass planning. Workers cannot grant themselves authority.
- [F081-04] Scoped durable task/event API, live state and reconnect, minimal expandable egui/React task tree showing actual pending/running/blocked/completed/failed/cancelled states and run/cancel actions. No invented percentages or elapsed work.
- [F081-05] Migration, restart visibility, scope denial, dependencies, execution/cancellation/retry/loop fixtures, both clients and local portable acceptance. Prepare stable IDs and receipts for checkpoints; do not implement resumable working context yet.

**Exit:** a scoped multi-step plan actually executes through the Core, records evidence and revisions, exposes progress to both clients and survives UI reconnect. Existing project and chat workflows remain usable. Distributed orchestration is a later extension.

## v0.8.2 — Automatic context compaction and resumable execution (local, unpublished)

**Depends on:** 0.8.1; F-06/36, NF-08/09/11/15.

- [F082-01] Checkpointed execution and scoped contextual reconstruction, moved from F11-07 (#90). Preserve original transcripts, sources, verified receipts, unfinished tasks, errors and constraints; separate working context from durable knowledge.
- [F082-02] Actual effective context/completion reasons, budgets for system, history, memories, tools, images and output. Automatic pre-exhaustion compaction of derivative evidence with provenance/revisions, selective retrieval, bounded recovery of provider context-limit errors.
- [F082-03] Pause/resume/cancel, durable checkpoints, restart and compatible model switching, temporary network/provider failure recovery, bounded execution/retry/resources and stall detection. Never replay an unverified irreversible action.
- [F082-04] Real multi-step programming acceptance with intentionally constrained 8K–16K profiles; test Qwen3 4B, 9B and offloaded 35B only when available. Verify restart, provider/model switch, progress, evidence and resource limits. Renewable context is a bounded working mechanism.

## v0.8.3 — Advanced coding-agent experience (planned)

**Depends on:** 0.7, 0.8.1, 0.8.2; F-12/13/43.

- [F083-01] Extend scoped source indexing and project understanding, shared tasks/checkpoints, file create/read/edit/rename/delete, authorized dependency installation, terminal/build/test/lint and correction loops. Review pinned Hermes/OpenCode adapters under ADR-023.
- [F083-02] Capture actual filesystem and Git changes: create/modify/delete/rename, added/removed lines, unified and optional side-by-side diffs, executed commands and test receipts, incomplete tasks and errors. Preserve pre-existing changes.
- [F083-03] Open changed files, review granular differences, safely accept/reject or revert agent-owned changes and commit only with explicit authorization. Preserve unrelated edits and exact before images.
- [F083-04] Verify realistic isolated multi-step coding with a dirty fixture, reviewed changes, test/fix cycle, task/checkpoint recovery and authorized Git. Keep functional lightweight UI; editor polish belongs to v1.0.

Verify an isolated React, Spring Boot and PostgreSQL application with existing uncommitted changes. Require planning, implementation, authorized build/test, diagnosis, correction and safe rollback with limited context and minimal intervention. Report observed operations only.

### Future proposal: project conversations and coordinated models

Track [Project mode](research/project-conversations.md) as a future extension of F081-01 to F081-03 and F083-01 to F083-04. No new milestone assignment or execution permission. Keep the existing single conversation path for small requests. Before scheduling, review the pinned Hermes delegation mechanisms under ADR-023 and verify scoped handoff, bounded local resource use, conflicting edits, approval and restart behavior.

## v0.9.0 · Modo privado de ficción

**Resultado:** simulador de historias persistente, independent of rendering or character speech; vault aislado.
**Depends on:** 0.4/0.8/0.8.1/0.8.2/0.8.3. F-21/22/33/34.

- [F09-01] Completar DB/índice/assets privados cifrados con gestión clave, PIN/lock/auto-lock, restore vault, caché/log/notif separados; threat model y test acceso fuera.
- [F09-02] Character sheet, world/event/state, relaciones/ropa/ubicación ficticia, conocimientos por actor, canon vs rumor y edición/retcon. Fixtures de dos personajes.
- [F09-03] Orquestador escena (narrador opcional, turnos individuales/grupo, iniciativa limitada), contexto filtrado por personaje; memoria episódica y structured state. Estilo y límites configurables.
- [F09-05] UI acceso discreto/PIN, no modo en historial general, desactivar voz/ambient/iniciativa/media, salida rápida a pantalla normal sin prometer ocultación perfecta.
- [F09-06] Test historia continúa tras restart y retcon, personaje B desconoce secreto A, ningún índice/push/búsqueda fuera filtra actividad, prohibición conectores externos por default.
F11-07 moved to F082-01. Integrate the shared checkpoint/plan API into F09-03/F09-06 without separate narrative runtimes. Allow explicit shared world/character libraries, guided profile questionnaires, flexible lists, reusable voice/expression references, manual/automatic/mixed fictional time, source-linked reversible state changes with optional activity indicators, director intensity/frequency and view filters. Preserve protagonist agency, actor-specific secrets, inactive character state, private lock/quiet surfaces, original history and logical scope isolation. Future dedicated character/narrator/state models use the same authoritative story state.

ADR-025 and ADR-031 acceptance for F09-02/03/06 additionally covers multiple conversations per story/universe, story and conversation-specific memory, original history, lorebooks/pinned memories, context budget visibility, editable structured profile fields and templates, per-character knowledge/beliefs/rumors/secrets, player/protagonist separation, disclosure modes, active-character retrieval, scene/location cards, in-world clock/date and elapsed time, routines/consequences, reversible source-linked events and temporary state, an interactive labeled directional relationship graph, optional narrative director, branching/save points/retcons and model switching with immutable lineage. Optional export, diaries, illustrations, backgrounds, albums and suggested replies reuse existing scoped storage and media; distributed multi-model orchestration is a later extension. No cross-scope roleplay access is enabled by default.

**Salida:** historia persistente coherente, prueba aislamiento/lock/backup, toggles, no media dependency. Si vault no supera seguridad, la fase no se publica.

Store fictional date, elapsed time, transient emotions and physical state alongside permanent traits. Link chapter, scene, location, participants and ordered events to messages and reversible revisions. Reconstruct selectively across model switches from canonical records and actor-visible evidence. Test private access, restart and retcons with rendering disabled. Advanced dynamics below consume this state.

Each story or private chat owns independent structured and semantic memory. Use extensible, editable lists for appearance, clothes, accessories, inventory, personality, preferences, goals, secrets and relationships. Track the user-controlled protagonist separately from active and dormant supporting actors. Test multiple scenes per chapter, safe rollback of message evidence and continuity after switching models. Future role-specific workers may only use authorized projections.

## v0.9.1 — Advanced narrative dynamics and immersion

**Depends on:** v0.9.0. F-21/22/38/39. Media adapters are optional.

- [F091-01] Guided creation, progressive disclosure, viewpoint and omniscience controls. Test secrets in first-person and narrator views.
- [F091-02] Directional relationship graphs with evidence-linked histories, routines, commitments, consequences and a configurable narrative director. Verify plausible unexpected events respect chronology, frequency and player agency.
- [F091-03] Reusable worlds and lorebooks, optional replies and saved alternate timelines with immutable lineage. Verify selective activation and branch isolation.
- [F091-04] Voz por personaje/perfil, adjuntar imagen, render escena opcional (programación y presupuesto), archivo privado y prioridad de llamada.

Use existing consented voices. Defer actual image generation to F12 and distributed actors, narrators and directors to v1.x. Verify continuity with all optional workers disabled.

## v0.10.0 · Asistente, integraciones y automatizaciones

**Resultado:** asistente proactivo con tareas, agenda, consultas autorizadas, avisos útiles y fuentes.
**Depends on:** 0.4/0.6/0.7/0.8.2/0.9.1. F-23/24/25 parcial/33.

- [F10-01] Scheduler durable + outbox, one-shot/recurrent, TZ, next_run, dedupe/idempotencia, retries, quiet hours, snooze, catch-up sin inundar; no LLM idle.
- [F10-02] UI bandeja, tareas, prioridad, intereses, horarios y “motivo”; aviso in-app, offline explicito.
- [F10-03] OAuth Google: scopes mínimos, secure store, revocación; mocks, Gmail read-only search/incremental, Calendar list, Drive opt-in. Confirmación precisa para enviar/modificar. Probar con cuenta de prueba consentida, nunca cuenta real en CI.
- [F10-04] Fuente web/RSS/API permitida con fecha/URL, cuotas, intervalos y dedupe; summarization solo ante novedad/perfil; no almacenar todo Internet. Permitir consulta manual.
- [F10-05] Automatizaciones de ejemplo (evento próximo, email importante, tarea de interés, resumen diario); no acciones externas sin aprobación. Test horario/Doze futuro, cambios de hora y apagado/reinicio.
- [F10-06] Diseño/piloto de importación Timeline si datos exportables disponibles; de no serlo, registrar limitación; sin seguimiento de ubicación sin opt-in. No depender de WhatsApp/Telegram.
- [F10-07] Reuse the shared task/event contract for confirmed obligations, optional follow-ups and daily agenda preparation, verified travel estimates, actionable reminders and offline synchronization; preserve source provenance and read-only connector defaults.

F10-01/02/05 also cover one-time and recurring agent jobs, appointment conflict/deadline extraction, birthday and optional gift reminders, reschedule/done/snooze/dismiss/decline, optional escalation as deadlines approach, preparation/departure margins and the last useful reminder. Respect configured cadence, quiet hours, deduplication and evidence-backed obligations; Android offline reminder behavior remains F11-04/05.

**Salida:** recordatorio sobrevive restart y no se duplica, evento próximo visible, conector read-only autorizado y revocable demostrado (mocks siempre, prueba real solo autorizada), sin alertas privadas ni correo enviado sin permiso. Apagado Core explícitamente limita novedades.

Use official least-privilege Gmail and Calendar APIs, durable recurrence, source-linked agenda reviews and user-approved periodic research. Provide persistent attention-friendly reminders with quiet periods and frequency caps. Avoid keeping inference resident between jobs.

## v0.11.0 · Android y notificaciones

**Resultado:** chat y llamadas en Android por conexión segura, bandeja y push, recordatorios ya sincronizados.
**Depends on:** 0.2/0.8/0.10. F-26; NF-01/08/10/13.

- [F11-01] Tauri 2 build Android, revisar SDK/webview/permisos, UI responsive y reusar tipos/UI. PoC login/emparejamiento.
- [F11-02] Chat SSE/reconexión/estado offline/cache mínimo, adjuntar desde picker/cámara con permiso; servidor remoto por VPN.
- [F11-03] Voz WebRTC, audio focus/background solo en llamada iniciada y permitido por SO, mute/hangup; screen lock y permisos; fallback PTT.
- [F11-04] FCM opt-in mediante plugin/Kotlin, token vinculado a device, payload opaco y backend sender, notifs in-app/directas; sin contenido privado. Programar recordatorios locales aceptados, gestionar Doze/permiso notificación.
- [F11-05] Revocar dispositivo + cache purge/bloqueo, prueba WiFi/4G/VPN caída, app en background/locked, notificación genérica, Core apagado, expiración token.
- [F11-06] Empaquetar APK de prueba firmado con clave privada fuera de Git, manual instalación/actualización y rollback.

Android notifications include synchronized Done, Snooze and Dismiss/Will not do actions and honest offline limitations.

**Salida:** prueba en teléfono Android real, chat remoto y llamada autorizada, aviso llega con pantalla bloqueada según sistema, evento ya sincronizado offline probado, revocación bloquea. Si FCM no activado, mostrar alternativa in-app y limitación; no asegurar avisos en cada dispositivo sin prueba.

Verify actionable offline cached reminders and explicit disconnect states over LAN and VPN without disclosing notification contents.

## v0.12.0 · ComfyUI y gestor de recursos

**Resultado:** imágenes desde chat y trabajos en GPU local/remota, vídeos si workflows/hardware compatibles.
**Depends on:** 0.4/0.5/0.6/0.2/0.8.1/0.11. F-18/19/20/32, NF-07/15.

- [F12-01] Cola durable job/attempt, idempotencia, progress/cancel/reconcile, heartbeat recursos, scheduler prioridad y reserva GPU single-heavy; mock de crash/unknown.
- [F12-02] Adapter lifecycle de Strata/Ollama, detectar VRAM real, unload/stop/reload allowlisted, preservar turno/contexto, no matar proceso ajeno. Probar fallback sin GPU.
- [F12-03] ComfyUI local existente: catalogar workflows/modelos/nodos y metadata; adapter /prompt + WS, history/results, /free si soportado, sandbox perfiles. Workflow fixture pequeño aprobado.
- [F12-04] Asistente media selecciona template, completa schema parámetros, muestra estimates, ejecuta bajo permiso, archiva output/hash/seed y referencias.
- [F12-05] Borrador de workflow nuevo con nodos permitidos, validación y prueba pequeña, no instalar/download automático.
- [F12-06] Test con conversación → generar → recuperar chat, error OOM/timeouts, GPU ocupada, cancel, caída worker, duplicado y NAS inconexo. Validar RTX 5050 y opcional GTX 1660; vídeo únicamente si workflow cabe, no descargar modelos nuevos sin autorización.
- [F12-07] UI cola/nodos/VRAM, selección worker, progreso, pausa/cancel, prioridad llamada y configuración de fallback.
- [F12-08] Render generated images directly in the originating conversation with provenance and scoped attachment access. Include approved reusable workflows for portraits/references, historical scene illustrations, albums, backgrounds, expressions, outfits and optional image/video assets; on-demand first and non-blocking background generation/cache only when enabled.
F12-01 extends the shared F081 plan/event contract with GPU job reservations and attempts. Media jobs preserve scoped assets, workflow versions and seeds, optionally delegate to authorized computers and allow per-story/per-feature controls. Do not unload unrelated models or modify unapproved custom nodes. F10-09 moved to F081-01.

**Salida:** una imagen local con workflow existente aprobado, progreso y resultado archivado, sin co-residencia peligrosa, regreso a conversación, recuperación fallo. Vídeo muestra compatibilidad/limitación y no promete generación si hardware insuficiente.

Allow asynchronous cached portraits, albums, backgrounds, expressions and individual message renders from historical state. Coordinate unloading and restoration only where supported. Chat and stories must work without ComfyUI.

## v0.13.0 · Audio contextual e iniciativa

**Resultado:** sonidos como contexto y comentarios oportunos opcionales, sin interrumpir constantemente.
**Depends on:** 0.8/0.12. F-16/17/33.

- [F13-01] PoC YAMNet CPU para clips etiquetados, catálogo clases realmente disponibles, threshold/smoothing, precisión/confusión (respirar vs ruido).
- [F13-02] Event bus audio con timestamp/confidence/TTL, dedupe y límites; no generar tokens por cada frame. Distinguir audio ambiental de habla y del TTS propio.
- [F13-03] Policy iniciativa por workspace: off, context-only, proactive; cooldown, budget, quiet/mute y prioridad a habla; test tormenta de clicks.
- [F13-04] UI ajustes y diagnóstico agregados sin audio bruto; evaluar clips grabados con consentimiento, falsa detección y latencia coexistiendo con STT.
- [F13-05] Confirmar comportamiento sin modelo disponible, cancel y sin acceso privado cruzado.

Shared voice profiles and environmental events remain workspace-configurable; initiative is opt-in and bounded.

**Salida:** reconocer clases seleccionadas con incertidumbre y pruebas, contexto relevante llega al turno, no comentarios repetidos en ráfaga, desactivado se detiene. No afirmar emociones/identidad por sonido.

- [F13-06] Preserve calls, evaluate streaming recognition and synthesis, endpoints and interruption, consented profiles and physical duplex latency. Environmental recognition is optional, local and privacy-scoped.

## v1.0.0 · Estabilización y migración

**Resultado:** producto personal completo, reproducible, administrable y restaurable.
**Depende:** todas las fases M. F-27/32/34; todos NF.

- [F14-01] Inventario de requisitos M con evidencia/tests y gaps; resolver fallos de seguridad, corrupción, memoria, crashes y UX bloqueo.
- [F14-02] Benchmark hardware de referencia local/remoto, RAM/VRAM/CPU/latencia, modelo quality/tool eval; optimizar bottlenecks medidos, no prometer velocidad por modelo.
- [F14-03] Ensayo backup/restore de todo (vault incluido), cambio Core Windows→Linux, escritor único, token revocation, provider paths y rollback. Probar pérdida NAS/worker.
- [F14-04] Instaladores/arranque, actualización, migraciones y downgrade policy; AB/fixtures anteriores, guía administración/dispositivo, troubleshooting, registro licencias y versiones.
- [F14-05] Revisión externa o independiente de scopes, tool permissions, log/no secretos, OSS/licenses, accesibilidad, pruebas E2E y matriz Windows/Linux/Android.
- [F14-06] Changelog, tag v1.0.0 solo tras gate, release privado si autorizado, plan mantenimiento y extensión.
- [F14-07] Dedicated interface design and accessibility refinement after the functional milestones, including keyboard, screen reader, contrast, responsive layout and platform acceptance. Include non-intrusive scoped permission popups and per-chat/per-session grants with revocation, centralized settings and send shortcuts, fixed composer and compact attachment controls, native paste/drop, collapsible actual activity, Markdown/copy, project and task-tree navigation with factual progress, roleplay cards/scene timeline/relationship graph, optional multimedia controls and multilingual usability.
- [F14-08] Verify long-running shared agent sessions and coding recovery at 8K–16K context, pause/restart, selective context reconstruction and factual completion. Test the large offloaded 35B only when available and measure actual limits. No infinite-session guarantee.

**Salida:** checklist README/producto muestra tests reales para requisitos M; restore y migración demostrados, aislamiento verificado y ningún blocker sin resolver. Si alguna plataforma o requisito M sigue sin prueba, publicar prerelease/notas de limitación, no certificar 1.0.

Centralize settings, permission scope and revocation, shortcut configuration and non-intrusive prompts. Verify accessibility, consistency, project navigation, scene panels, attachments, chat formatting, collapsible tasks, performance and upgrade safety.

## v1.x · Extensiones futuras (no dependencias de v1)

- [FX-01] SDK interno de módulos estabilizado + manifest/scopes/versiones; módulo demo fixture con registro y actualización.
- [FX-02] Fitness: CRUD sesiones, unidades, rutina/objetivos configurables, progreso y propuestas con confirmación; notas privadas. Test registrar/recuperar último ejercicio, export, permisos y no mezclar con otros modos.
- [FX-03] Home Assistant/MQTT: leer estados autorizados, acciones no críticas con permisos, simulador de sensores, dedupe y outage. No actuadores sensibles en automático.
- [FX-04] Object Finder: Frigate/visión en nodo compute dedicado, última observación (timestamp/cámara/zone/confidence/ref), control de privacidad/retención, etiquetas opcionales. Test con objetos y clips consentidos, no confundir última vista con ubicación actual.
- [FX-05] Adaptador juegos: contrato de telemetría y eventos, NPC ficticios reactivos con contexto/ropa, permisos y cooldown. Solo juegos propios o mods permitidos, no replicar activos.
- [FX-06] Re-evaluar pgvector, búsqueda ANN, almacenamiento a escala, múltiples usuarios y gateway siempre encendido solo con métricas y necesidad. No asumir NAS como compute.
- [FX-07] Modelos voz/visión más avanzados, GPU nueva, workflows de vídeo pesados, idiomas y mayor offline; introducir por perfiles/capabilities sin migrar recuerdos.

Advanced distributed agents remain optional extensions across the three product modes.

## Gestión de tickets y cambios

- Por ticket: objetivo → plan breve → commit pequeño → tests → diff/review → STATUS → siguiente; rama feature con scope. Dependencias comprobadas antes de iniciar.
- Criterio de aceptación debe ser reproducible (comando, fixture, comportamiento) y indicar prueba no ejecutada. Cambios en requisitos/arquitectura con ADR, no improvisación.
- Si una fase se alarga por riesgo, dividir en versión prerelease o tickets con feature flag; no activar funciones incompletas por defecto. Los módulos futuros no bloquean MVP.
