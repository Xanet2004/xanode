# ADR-023 — Keep sovereign Rust authority and conditionally reuse Hermes

Status: accepted by the project owner in F00-08. Optional Hermes runtime remains gated by OS isolation, Core authorization, licensing, resource and platform verification; no agent runtime is introduced in v0.0.1.

Context: Hermes v1.0.7 contains reusable agent, provider, skill, context, persistence and integration code, but its documented security boundary is whole-process OS isolation and the pre-tool hook cannot solely enforce policy. Equivalent mock Rust uses 1.71 MiB private idle versus 44.61 MiB Python and 47.14 MiB with two Hermes module imports. Full runtime resource cost is unverified.

Decision proposal: retain Rust/Axum for authoritative Core, local SQLite and provider interfaces. Use selected pure components and independent contracts first. Permit an optional pinned external Hermes worker only after full policy, sandbox, licensing, Windows/Linux and resource verification. Keep Core-owned permissions, history, private memory, credentials, job ledger and storage independent of worker implementation. No default automatic tool/plugin discovery or unrestricted host execution. No full fork, permanent Python requirement, or hosted dependency. Fallback to selective reuse without Hermes execution; consider selective Python Core only with new evidence.

Consequences: cross-runtime adapter and sandbox work, independent updates and rollback, continued custom product/UI/data development. Avoid premature multi-service deployment. See [evaluation](architecture-reassessment.md) and [roadmap proposal](proposed-roadmap.md).
