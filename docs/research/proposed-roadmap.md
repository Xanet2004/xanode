# Proposed roadmap after F00-07

This proposal is subordinate to owner approval and does not replace [the official roadmap](../07-roadmap.md). Keep every requirement and ticket intent; merge only overlapping implementation work after acceptance criteria are mapped. Architecture remains a modular monolith with optional isolated workers.

| Version | Proposed delivery and dependencies |
|---|---|
| 0.0.1 | F00-01–07 foundations and research. Approve architecture and UI quality gate; preserve Tauri fallback; if egui approved, migrate only health client and rerun Windows/Linux foundation CI, smoke, resource and platform checks. No chat/inference yet. |
| 0.1.0 | F-01/02/32: Rust history, provider contracts and streaming, cancellation, local Strata/Ollama, error/retry, chat UI. Reuse audited provider metadata patterns; add explicit worker/API threat model and license manifest, no executable agent tools. F01-01–07 remain individually verifiable. |
| 0.2.0 | F-03/04: device link/revoke, TLS, remote Core, worker leases; early isolated-worker mock and policy-broker fail-closed checks. Only when verified, test Hermes read-only mock loop; no generic host execution. |
| 0.3.0 | F-05/06: selective, source-bearing workspace memory, budgets, summaries and histories. Reuse context compression and retrieval concepts; validate any Hermes adapter against selective access and deletion. |
| 0.4.0 | F-07/08/34/27 base: isolation, revocable sharing, NAS async archival/cache/restore, deletion/export neutral format; private workspace foundations and failure/recovery tests. |
| 0.5.0 | F-09: attachment and local vision capability contracts, image size, provenance and privacy; provider adapter reuse. |
| 0.6.0 | F-10/11: tool registry, confirmation, audit and Device Agent. Mandatory adversarial OS isolation and broker tests before any executable Hermes skill, MCP, file, terminal, delegation or external actions. If not achieved, use narrowly authorized native adapters. Skill parser can be reused earlier without execution. |
| 0.7.0 | F-12/13: project/index/git/test context, coding adapter and mediated delegation; reuse Hermes/OpenCode behavior if verified. |
| 0.8.0 | F-14/15: voice, local STT/VAD/TTS, audio streams, barge-in, configurable voices; reusable speech adapter patterns, latency/quality hardware tests. |
| 0.9.0 | F-16/17: ambient audio events, initiative, cooldown and privacy. Independent event classification and user controls. |
| 0.10.0 | F-18/19/20: ComfyUI queue/workflow validation, local outputs/media and global resource leases; reuse local ComfyUI skill interfaces but implement admission, approval and cancellation. |
| 0.11.0 | F-21/22: locked private fiction, separate world/character memories, narrative, encrypted data and trace-free views/logs. |
| 0.12.0 | F-23/24 and F-25 when separately scheduled: Google own OAuth/direct APIs, consent and external writes; scheduler/notifications/dedup; optional Timeline export import only. Reuse skill/API patterns and cron semantics; no Portal requirement. |
| 0.13.0 | F-26: React/Tauri Android candidate plus browser fallback; pair/revoke, chat, file, audio, notification and task sync on real devices. |
| 1.0.0 | F-27/32/33/34 and all NF: Windows/Linux relocation with single writer, export/restore, documentation, management panel, feature toggles and retention; verify all acceptance criteria and performance/cost/security, platform and accessibility gates. |
| 1.x | Preserve optional F-28 fitness, F-29 Home Assistant/MQTT, F-30 object localization, F-31 games and F-25 Timeline as documented. No dependency of 1.0 unless already required. |

Potential simplification: merge duplicated provider/skill schema implementation into single adapters and reuse tested upstream orchestration once sandboxed; consolidate scheduler recurrence parsing and Google/ComfyUI client wrappers when their licenses and exact contracts are verified. No task can be deleted solely because a Hermes feature name matches. Earlier deliveries are pure parsing/profile behavior and mock worker contracts. User-facing tools, private mode, audio, ComfyUI, Android and integrations retain their original ordering. New tasks are worker package/SBOM, versioned protocol and capability negotiation, adversarial isolation, broker failure/revocation, resource benchmarks for the initialized worker and upstream upgrade CI. Platform/quality acceptance remains mandatory.
