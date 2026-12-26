# Xanode

> Product specification and development plan · December 18, 2026

**Xanode** (Xa + node) is a modular, local-first personal AI platform. A self-hosted server governs memory, permissions, tools and automation. Clients connect from Windows, Linux, Android or the web, and models run on available compute nodes. The design allows users to change models, computers or operating systems while preserving their data.

**Status:** [v0.8.0 voice and safe portable launch](https://github.com/Xanet2004/xanode/releases/tag/v0.8.0) is published. The local v0.8.1 candidate adds durable agent plans and verified task execution. See [project status](docs/STATUS.md), [installation](docs/installation.md), [task API](docs/06-contratos-api.md#local-owner-task-graph-v081), [voice setup](docs/voice-development.md), [project setup](docs/project-development.md), [tools setup](docs/tools-development.md), [vision setup](docs/vision-development.md), [memory setup](docs/memory-development.md), [remote setup](docs/remote-development.md) and [Synology storage](docs/synology-storage.md). Physical NAS/LAN/VPN, audio, Linux native GUI/Wayland and Android runtime verification remain pending.

The approved architecture uses Rust/Axum for the sovereign Core, egui for desktop with the Tauri fallback, React/TypeScript for browser, and React/Tauri 2 for Android subject to future testing. v0.1.0 uses local SQLite and replaceable local inference providers. Hermes Agent is a primary technical reuse reference and an optional isolated Python worker candidate; all authorization and data ownership remain in Core. See [ADR-023](docs/research/adr-023-hermes-architecture-proposal.md), [ADR-024](docs/research/adr-024-desktop-strategy-reassessment.md) and [ADR-025](docs/09-decisiones-riesgos.md).

## Goals

- Everyday multimodal chat with selective memory and low-latency voice conversations.
- A programming environment with persistent knowledge of each repository, controlled operations and tests.
- A private interactive fiction mode with characters, worlds, voice, multimedia generation and isolated storage and permissions.
- A proactive assistant that maintains reminders, consults authorized sources and delivers useful notifications at a manageable frequency.
- Distribute work across laptops, remote PCs and future devices. NAS resources serve as data storage; models run on compute nodes.
- Support future extensions (fitness, smart home, object finding and games) through modular interfaces.

## Documentation

| Document | Contents |
|---|---|
| [Vision and requirements](docs/01-producto-requisitos.md) | Scope, user stories, traceable requirements, limits and criteria |
| [Architecture](docs/02-arquitectura.md) | Components, transport, flows, nodes, compatibility and execution |
| [Data and memory](docs/03-datos-memoria.md) | Selective RAG, databases, NAS, migrations and separation |
| [Security and privacy](docs/04-seguridad-privacidad.md) | Authority, permissions, isolation, credentials and threats |
| [Modules and integrations](docs/05-modulos-integraciones.md) | Voice, vision, projects, fiction, ComfyUI, assistant and extensions |
| [Technical contracts](docs/06-contratos-api.md) | Conceptual API, streaming, events, tools and errors |
| [Roadmap](docs/07-roadmap.md) | Phases, dependencies, tickets, acceptance tests and exit criteria |
| [Development and quality](docs/08-desarrollo-calidad.md) | Stack, structure, Git, CI, tests, metrics and development workflow |
| [Development guide](docs/development.md) | Prerequisites, exact build and run commands, and quality checks |
| [Portable installation](docs/installation.md) | Launch, runtime requirements, archives and checksums |
| [Remote development](docs/remote-development.md) | Opt-in TLS, device pairing, user service and inference worker setup |
| [Memory development](docs/memory-development.md) | Scoped memory, consent, optional CPU embeddings, evaluation and reindexing |
| [Vision development](docs/vision-development.md) | Local image input, attachment persistence, provider capabilities and resource budgets |
| [Decisions and risks](docs/09-decisiones-riesgos.md) | Initial ADRs, assumptions, alternatives and open questions |
| [Official references](docs/10-referencias.md) | Primary sources and aspects requiring verification |
| [Project status](docs/STATUS.md) | Concise status and session handoff |
| [AGENTS.md](AGENTS.md) | Repository development rules |

## Getting started

1. Use the existing public `xanode` GitHub repository and a local checkout.
2. Keep the product documentation under version control. Exclude conversations, secrets, models, generated files and personal data.
3. Read `AGENTS.md`, `docs/STATUS.md` and the active roadmap phase.
4. Implement one ticket at a time, beginning with the foundations in v0.0.1. The first planned functional product is v0.1.0. Add dependencies only when required by the active ticket.
5. Validate each platform and record actual results in `docs/STATUS.md` before continuing.

The roadmap defines the planned order and may be revised through a recorded decision. Advance through releases only after verifying their exit criteria.

## Name and repository

**Name:** Xanode. **Slug:** `xanode`. **Proposed description:** `Local-first personal AI platform with modular agents, on-demand memory, voice, private workspaces and distributed inference across your devices.`

Alternative names considered: XaCore (personal core), XaMesh (distribution), XaLink (connection), Xaia (Xa + AI), Lúmina, Nodal and Aster. Domain and trademark availability still require verification before adopting the name as a definitive brand.

Repository visibility is **Public** (ADR-021). The initial license remains unselected, so public visibility does not grant an open-source license. Use Git's default SHA-1 object format for compatibility. Changes to the remote, including pushes and releases, require owner authorization. Follow English Conventional Commits for all revisions.
