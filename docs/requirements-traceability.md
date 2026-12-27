# Requirements traceability

This table tracks implementation and acceptance separately. See [requirements](01-producto-requisitos.md), [roadmap](07-roadmap.md), [decisions](09-decisiones-riesgos.md) and [current status](STATUS.md) for evidence and outstanding acceptance. A published milestone is not proof of unavailable physical-platform tests. Optional capabilities require their explicit prerequisites.

| Requirement | Milestone / tickets | Status | Acceptance evidence or gate |
|---|---|---|---|
| F-01, F-02 | v0.1.0 F01-01–07; F03-07–12; F05-06 | Implemented; Strata-specific physical tests pending | Persistent streaming, cancellation, provider requests, effective budgets and real local model smoke |
| F-03, F-04 | v0.2.0 F02-01–06; F08-07; F12-01–02 | Partial; LAN/VPN/physical worker pending | Auth, revocation, TLS, reconnect, unique local Core and worker failure fixture; later resource scheduler |
| F-05, F-06 | v0.3.0 F03-01–12; F06-10; v0.8.2 | Implemented selective recall and budgets; compaction planned | Scope-first retrieval, explicit facts/provenance, original history, provider limits and completion reasons |
| F-07, F-08 | v0.4.0 F04-01–06; F09-01 | Implemented logical scopes/archive; physical NAS and secure vault pending | Default-deny, TLS pgvector, offline/reconnection, revisions, tombstones and restoration |
| F-09 | v0.5.0 F05-01–06 | Implemented; physical Strata vision pending | Original attachment persistence, supported native/delegate vision, errors and historical-image budget |
| F-10, F-11 | v0.6.0 F06-01–10 | Partial; GUI/physical remote agent optional | Core schema validation, exact approvals, scoped roots, sandbox, read-only remote agent, verified receipts |
| F-12, F-13 | v0.7.0 F07-01–08; v0.8.3 | Partial; external agent adapter optional | Scoped project index, reviewed changes/test receipts, task persistence; later change ledger and authorized Git |
| F-14, F-15 | v0.8.0 F08-01–07; F13-04/06; F14-02 | Partially verified (synthetic voice and Windows); physical audio pending | Real local STT/TTS and model fixture, interruption, optional transcript, voice profiles; physical latency/AEC |
| F-16, F-17 | v0.13.0 F13-01–05 | Planned | Classified environmental events with uncertainty, opt-in initiative, dedupe, cooldown and privacy |
| F-18, F-19, F-20 | v0.12.0 F12-01–08 | Planned; workflow creation optional | Authorized ComfyUI discovery, typed parameters/queue, assets/seed/provenance, GPU coordination and safe recovery |
| F-21, F-22 | v0.9.0 F09-01–03/05–06; v0.9.1 F091-01–04 | Planned; vault security gate | Isolated stories; profiles, actor knowledge, canonical events, timeline, relationships, provenance and encrypted lock/backup |
| F-23, F-24 | v0.10.0 F10-01–07 | Planned | Least-privilege OAuth read-first, approved writes, sources, persistent reminders, dedupe and retry |
| F-25 | v0.10.0 F10-06 | Optional | Consent-based supported location import, availability and privacy validation |
| F-26 | v0.11.0 F11-01–06 | Planned; runtime pending | Android pairing, LAN/VPN chat, media/audio, actionable private notifications, offline cache and revocation |
| F-27 | v0.4.0 F04-04–05; v1.0 F14-03–04; F08-07 | Partial | Verified SQLite and PostgreSQL backups; cross-platform full migration/recovery and signed distribution later |
| F-28, F-29, F-30, F-31 | v1.x FX-02–05 | Optional | Fitness with owner-approved records, smart home with consent, camera evidence privacy, permitted game adapters |
| F-32, F-33, F-34 | incremental F01-06/F04-06/F06-09/F08-05; F13-03; F09-05; F14-01–07 | Partial | Scoped settings, consent/revocation, truthful activity, correction/export and disabled-by-default optional features |
| F-35 | v0.8.1 F081-01–05; F10-07 | Local shared graph verified; distributed execution pending | Core graph and server agent tests cover revisions, dependencies, receipts, cancellation and scoped replay. Edge and egui smoke tests cover the task tree. |
| F-36 | v0.8.1 F081-02–03; v0.8.2 F082-01–04; F14-08 | Local candidate; extended acceptance pending | Scoped source-linked revisions, safe restart reconciliation, pending review, idle and runtime limits, explicit model handoff, constrained Ollama coding test. See STATUS for physical and provider limitations. |
| F-37 | v0.12.0 F12-08; F091-04 | Optional | Historical message scene, provenance, image/cache controls and nonblocking generation |
| F-38, F-39 | v0.9.0 F09-01–03/05–06; v0.9.1 F091-01–04 | Planned; director/branching/distributed orchestration optional | Canonical timeline, histories and actor-specific knowledge, scene controls, editable profiles and reversible events |
| F-40 | v0.10.0 F10-01–07; F11-04–05 | Planned | Source-based obligations, travel estimates, actionable reminders, quiet hours, privacy-safe offline delivery |
| F-41 | v1.0 F14-07; v0.8.1 F081-04 | Partial basic composer/activity; refinement planned | Accessible UI, scoped approvals, actual task states, keyboard, screen reader and responsive clients |
| F-42 | v0.8.0 F08-07; F14-04 | Implemented local version-aware launcher; platform CI gate | Fresh/reuse/managed upgrade, busy and unknown port refusal, backup, marker, explicit legacy handling |
| F-43 | v0.8.3 F083-01–04 | Planned | Actual repository changes, diffs, review and authorized Git, no unrelated edits lost |
| NF-01, NF-13 | F00-03/08; F14-05/07; F11-01–06 | Partial; physical Linux GUI/Wayland, Android and accessibility pending | Hosted builds, native/web smoke, physical accessibility and Android acceptance |
| NF-02, NF-14 | ADR-021/023; all milestones | Implemented policy; continuing gate | No mandatory cloud, no paid dependency, local optional engines with license and resource controls |
| NF-03, NF-04, NF-05 | F01-05/07; F08-04/06; F14-02 | Partial; physical acoustic and latency targets pending | Measure actual provider and speech stages, warm/cold timing, cancellation |
| NF-06, NF-07 | F00-05; F08-06; F12-01–02; F14-02 | Partial | Resource inventory and local speech sample; later idle/multi-engine scheduling on target hardware |
| NF-08, NF-09, NF-11, NF-15 | F02-05; F04-02–05; F08-07; F082-01–04; F14-03 | Partial | Transactional state, idempotency, offline archive, version-aware snapshot and failure recovery; resumable execution later |
| NF-10, NF-12, NF-16 | F04-01; F06-01–10; F081-01–05; F09-01; F14-05 | Implemented base permissions and factual telemetry; continuing gate | Negative scope/approval tests, evidence-backed action results, no leaked secrets or private metadata, vault review |

Detailed acceptance for each ticket is tracked in the roadmap and its linked GitHub issue. Future optional extension references do not enable account, device, model or external-service access.
