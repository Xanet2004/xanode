# Hermes coverage of the Xanode requirements

Source of truth: [product requirements](../01-producto-requisitos.md). All 34 functional and 16 non-functional requirements retain their original scope and priority. The assessment refers to the same pinned upstream tree as [the audit](hermes-agent-evaluation.md).

Classification: D = directly reusable component; A = adaptation; P = partial; S = skill/plugin; E = external service; X = independent Xanode development; I = incompatible as-is; U = unverified. Mixed classifications identify an independently reusable part and the remaining work. Source paths are relative to the audited upstream commit. A feature found in code does not establish product acceptance.

| Requirement | Coverage | Source evidence and remaining work |
|---|---|---|
| F-01 Chat, stream, cancel, retry, history, model | A | `run_agent.py`, `agent/conversation_loop.py`, `agent/interrupt_control.py`, `persistence/conversation/`. Core owns turn IDs, retry and UI contract. |
| F-02 Providers | A/U | `providers/base.py` (D for profile), `agent/agent_init_ollama.py`, `agent/model_metadata_llamacpp.py`. Strata and actual capabilities need tests. |
| F-03 Independent authenticated Core | P/X | `gateway/platforms/api_server.py`, `gateway/authz_mixin.py`. Device pair/revoke, LAN/VPN and authority independent. |
| F-04 Workers | P/X | `agent/managed_worker.py`, `tools/delegate_task_tool.py`. Core registry, heartbeat, capability leases and remote security. |
| F-05 Selective personal memory | P/X | `agent/memory_provider.py`, `tools/memory_tool.py`, `tools/session_search_tool.py`. Selective retrieval and consent, provenance/edit/delete required. |
| F-06 Context budgets | A | `agent/context_compressor.py`, `agent/conversation_compression.py`. Apply authorized retrieval/token budget and preserve source IDs. |
| F-07 Workspace isolation | P/I | `hermes_scope.py`, `persistence_assembly.py`; shared profile process is insufficient. Core isolation, explicit sharing and revocation. |
| F-08 NAS archive | P/X | `persistence/sqlite/admin/_backup.py`. Coherent snapshot concept useful; asynchronous archive, cache, quota, restore and degraded mode independent. |
| F-09 Vision | A/U | `run_agent.py`, provider metadata; verify actual local model capability/limits and attachment policies. |
| F-10 Tool registry and consent | A/I | `tools/registry.py`, `agent/tool_executor.py`, `approval/`. Fail-open hook and host execution cannot enforce Core policy; broker and sandbox mandatory. |
| F-11 Device Agent | P/X | `tools/computer_use/permissions.py`, `tools/builtin/files/`. Authorized host, diffs, GUI and audit independent. |
| F-12 Coding projects | P/X | `skills/`, terminal/file tools. Project identity, indexing/search, decisions, tests, Git policy and UI independent. |
| F-13 Coding agent | P/X | `tools/delegate_task_tool.py`, terminal backends. Adapter and isolated execution required; OpenCode candidate unverified. |
| F-14 Voice call | P/U | `speech/`, `tests/speech/test_tts_streaming.py`, `test_transcription_streaming.py`. Integrated local VAD, turn timing and barge-in unverified. |
| F-15 Configurable offline voices | P/U | `speech/`. Test voices, licenses, hardware, language, tempo and quality. |
| F-16 Ambient audio | X | No verified equivalent; event recognition, distinction from speech and privacy controls required. |
| F-17 Proactive initiative | P/X | `cron/`, `tools/cronjob_tools.py`. Core cooldown, quiet mode, consent and frequency. |
| F-18 ComfyUI workflows | S/A | `optional-skills/creative/comfyui/`, workflow tests; own queue, progress, cancellation and local outputs. |
| F-19 Validated workflow creation | S/X | ComfyUI schema/extraction tests; independent validation and approval for installs. |
| F-20 Resource manager | X | No verified global GPU/RAM reservation, eviction or priority manager. |
| F-21 Private fiction | P/X | `agent/memory_manager.py`, session storage. Separate canon/character facts, relationships, narrator and private media. |
| F-22 Private lock and encryption | X/I | `hermes_scope.py`, `persistence_assembly.py` scopes do not establish encryption or side-channel freedom; Core lock, storage and redaction. |
| F-23 Gmail, Calendar, Drive | S/E/A | `optional-skills/productivity/google-workspace/`; direct external Google APIs with own OAuth; Core consent and scopes. |
| F-24 Scheduler | A | `cron/`, `tools/cronjob_tools.py`. Dedup, priority, snooze, durable reconciliation and per-workspace consent are Xanode work. |
| F-25 Timeline import | X/U | No verified live API or import equivalent; voluntary export parser and location retention. |
| F-26 Android | X/U | Gateway messaging and web are not validated native Android; React/Tauri candidate needs actual device tests. |
| F-27 Core migration | P/X | `persistence_assembly.py`, SQLite backup modules. Neutral export, OS migration, single writer and restore independent. |
| F-28 Fitness | X | Domain data, metrics, approval and consent independent. |
| F-29 Home automation | S/U/X | Skill/plugin and MCP architecture can connect; exact HA/MQTT support unverified. Independent permission policy. |
| F-30 Object location | X | Evidence/last observation schema, camera consent and retention independent. |
| F-31 Games | X | Allowed mod/telemetry contracts, autonomy and permissions independent. |
| F-32 Management panel | P/X | `web/`, `apps/desktop/`, gateway API. Xanode service, permission, storage and job state independent. |
| F-33 Per-workspace controls | P/X | Toolsets and profiles in `run_agent.py`, `hermes_scope.py`. Core independently owns enforceable toggles. |
| F-34 Export, correction, erasure | P/X | `persistence/conversation/`, memory tools. Coordinated indexes, archive and backup retention/deletion. |
| NF-01 Platform | P/U | Python runtime and Electron/web exist; Xanode Linux, Wayland and Android runtime not verified. |
| NF-02 Local-first | A | Local model docs, SQLite and local skills. Disable Portal and hosted connectors unless explicitly opted in. |
| NF-03 Mock p95 <150 ms | U | Narrow backend medians measured in F00-07; full Core/UI p95 remains unverified. |
| NF-04 First voice audio 0.5–2 s | U | Streaming speech source exists; combined local pipeline metrics unavailable. |
| NF-05 Barge-in <250 ms | U/X | Agent interrupt and speech modules useful; actual audio frame cut and end-to-end cancellation tests required. |
| NF-06 Idle Core RSS <200 MB | P/U | Minimal Rust and Python fixture results below target; initialized production Hermes runtime and full Core still unverified. |
| NF-07 8 GB VRAM/16 GB RAM | X | No verified admission control or workload coexistence test. |
| NF-08 Timeout/degraded | P/A | Provider/gateway and worker handling; Core specifies bounded retry, NAS and worker offline behavior. |
| NF-09 Transaction/restore | P/X | SQLite persistence/backup; confirm durable turn semantics and test restores independently. |
| NF-10 Policy/TLS/scope/isolation | I/X | `SECURITY.md`, `agent/tool_executor.py`, gateway auth. Mandatory OS boundary and Core broker, tested fail closed. |
| NF-11 Versioned API/migrations | P/X | Gateway REST/SSE and persistence interfaces; Core contract/version, forward migrations, neutral export. |
| NF-12 Redacted trace | P/X | Gateway, logging and approval machinery; redaction, provenance and action audit under Core. |
| NF-13 Accessibility/i18n | U/X | React/Electron and web interfaces; actual keyboard, assistive tech, responsive and es/en acceptance unverified. |
| NF-14 Cost/license | P/E | MIT upstream; inference/local tools may be free, external providers and Google scopes subject to terms. Distribution audit outstanding. |
| NF-15 Idempotency/reconciliation | P/X | Gateway runs, managed worker and cron; Core job ledger, retries and failure semantics. |
| NF-16 Uncertainty and evidence | P/X | Agent context and tools support results, but instructions alone cannot guarantee truth; Core provenance and explicit action results. |

No whole product requirement is classified as fully satisfied solely by importing Hermes. Directly demonstrated pieces are provider profile metadata and skill frontmatter parsing. The actual savings arise from adapting tested agent, context, skills, provider and integration implementations behind narrow boundaries. All requirements remain tracked in the proposed roadmap.
