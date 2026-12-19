# Architecture reassessment and decision matrix

The existing local-first, headless Core, sovereign storage, replaceable providers, private workspace boundaries and explicit device/tool authorization remain valid. Backend language and the desktop toolkit are replaceable implementation decisions. [Source audit](hermes-agent-evaluation.md), [coverage](hermes-requirements-coverage.md), [benchmarks](backend-architecture-comparison.md) and [UI review](ui-product-quality-review.md) support this proposal.

## Proposal B — Rust authority with optional isolated Hermes worker

```mermaid
flowchart TD
  EU["egui desktop"] --> API["Rust Axum Core API"]
  WEB["React browser / Tauri Android"] --> API
  API --> STORE["SQLite / selective memory / job ledger"]
  API --> POLICY["Core policy and tool broker"]
  API --> PROVIDER["Local inference adapters"]
  API --> LEASES["Resource leases and worker registry"]
  POLICY --> HERMES["Isolated optional Hermes runtime"]
  POLICY --> TOOLS["Approved device and external adapters"]
  LEASES --> WORKERS["Voice / ComfyUI / remote workers"]
  STORE --> ARCHIVE["Coherent snapshots to NAS"]
```

Core is a modular Rust monolith with SQLite and neutral exports. Embeddings and retrieval remain opt-in, scoped and replaceable. When approved and tested, one optional version-pinned Python Hermes worker can propose turns, skills, compression, tool requests and delegation through a constrained RPC/event adapter; Core remains the only history writer and action authority. Core directly uses provider protocols for text chat even when Hermes is absent. Existing local inference, voice and ComfyUI stay separate native workers; the GPU manager grants resource leases, and remote workers authenticate through scoped job channels. NAS receives verified snapshots only. Run Core independently and close UIs without stopping it. Deliver separate signed/verified worker packages as needed and upgrade independently with contract/policy tests and rollback.

Advantages: grants upstream reuse while keeping low idle cost and an existing typed boundary; no mandatory worker or cloud account. Disadvantages: dual runtime packaging, IPC and policy complexity, uncertain full Hermes footprint, need for robust Windows/Linux isolation. Use source-derived adapters where simpler than worker activation. Browser and Android keep React; desktop egui contingent on quality gate. Proposed operational architecture only, Hermes execution remains blocked pending policy verification.

## Proposal D — Sovereign Python Core with selected upstream helpers

```mermaid
flowchart TD
  UI["egui desktop / React browser / Tauri Android"] --> CORE["FastAPI sovereign Core"]
  CORE --> DB["SQLite / scoped retrieval / jobs"]
  CORE --> POLICY["Policy authority"]
  CORE --> HELPERS["Audited pure Hermes components"]
  CORE --> MODEL["Local provider protocols"]
  POLICY --> ISOLATED["Optional isolated tool / agent worker"]
  POLICY --> CONNECT["Device and connector adapters"]
  CORE --> RESOURCE["GPU leases and voice / remote / ComfyUI workers"]
  DB --> NAS["Verified NAS snapshots"]
```

Python hosts the authoritative API and persistence contracts, using pure modules with fixed dependencies and selective imports. Avoid initializing Hermes agent inside this process; any executable agent still needs a sandbox. Keep memory, workspace access, credentials, permissions, skills and job ledger in Core; access inference/voice/graphics through native external services. Same egui/React/Tauri clients and NAS architecture. Manage Python lock and environment, use explicit update tests, and pin provenance for copied files. Faster Python-native integration, broad libraries and fewer language boundaries within Python; measured equivalent Python overhead ~43 MiB more private memory than Rust, dynamic internal coupling and migration/reverification costs. Linux packaging and Android client remain unverified. A useful fallback only if measured integration cost of Rust materially exceeds its benefits and Python authority remains independent.

## Proposal F — Rust with selective pure reuse, no agent runtime dependency

```mermaid
flowchart TD
  CLIENT["egui desktop / React browser / Tauri Android"] --> CORE["Rust Axum Core + modular agent loop"]
  CORE --> DB["SQLite, scoped memory and jobs"]
  CORE --> POLICY["Core policy and broker"]
  CORE --> PROVIDER["Local provider protocols"]
  CORE --> SKILL["Validated skills and schemas"]
  POLICY --> TOOLS["Isolated approved tool adapters"]
  CORE --> SCHED["GPU manager, voice and remote workers"]
  DB --> NAS["Verified NAS snapshots"]
```

Reuse upstream documented schema/behavior and small audited pure helpers where practical, plus established protocol libraries; implement orchestration and validated tool sequencing within Core. No persistent Python dependency required; specialized workers only when features warrant them. Maintain one versioned API, local SQLite and optional scoped retrieval, independent credential store, audited tool broker, resource reservations and NAS backup. Lowest measured idle budget, less integration risk and simpler upgrades; more agent development and maintenance, extensive product work remains. This is the immediately viable baseline and fallback if B's sandbox, license, performance or maintenance gate fails.

## Weighted matrix

Scores 1–5, higher is better, planning judgments rather than measured end-to-end outcomes. Criteria and weights match the research request. Options use identical approved UI strategy assumptions for a fair backend comparison. B's security score assumes a successful mandatory sandbox gate; it is not operational acceptance.

| Option | Resource 25% | Reuse/effort 25% | Quality 15% | Platforms 15% | Maintenance 10% | Security 10% | Weighted |
|---|---:|---:|---:|---:|---:|---:|---:|
| A independent Rust | 5 | 2 | 4 | 4 | 4 | 5 | 3.85 |
| B Rust + isolated worker | 4 | 5 | 4 | 4 | 4 | 4 | 4.25 |
| C Python wraps Hermes | 2 | 5 | 4 | 3 | 2 | 1 | 3.10 |
| D Python selective | 3 | 4 | 4 | 4 | 3 | 4 | 3.65 |
| E full fork | 2 | 5 | 4 | 3 | 1 | 1 | 3.00 |
| F Rust selective | 5 | 3 | 4 | 4 | 4 | 5 | 4.10 |

Justification: A/F get 5 resource from Rust fixture private memory and no permanent worker; A has minimal agent reuse (2), F reuses schemas/selected helpers (3). B's optional process tree costs more only when active (4), broad upstream coverage (5), and a bounded adapter plus pinned upgrades (4 maintenance, 4 conditional security). C/E inherit broad dependency footprint and actual cost unverified (2), high reuse (5), internal coupling and merge/release complexity (2/1), and fail the whole-process authority gate (1). D's measured Python overhead supports 3 resource, selective reuse 4 and mixed upstream/API maintenance 3. All share potential rich-client quality (4), with accessibility acceptance still outstanding. A/B/D/F have conventional portable Core/worker APIs (4 platforms) while C/E inherit upstream host-specific dependencies and UI/deployment uncertainty (3). A/F control authority and dependency graph (5 security conceptually); D requires audited pure dependencies and independent worker isolation (4). These are relative estimates, not evidence that any architecture is already secure or cross-platform verified.

| Sensitivity (resource/reuse/quality/platform/maintenance/security weights) | A | B | C | D | E | F |
|---|---:|---:|---:|---:|---:|---:|
| 40/15/15/10/10/10 | 4.20 | 4.15 | 2.75 | 3.50 | 2.65 | 4.35 |
| 15/40/15/10/10/10 | 3.45 | 4.40 | 3.50 | 3.75 | 3.40 | 3.85 |
| 20/20/15/10/25/10 | 3.90 | 4.20 | 2.90 | 3.55 | 2.65 | 4.10 |

Resource-heavy weighting favors F, reuse-heavy and maintenance-heavy favor B. Hard gates override numerical scores. A/F have no new Hermes execution or redistribution dependency, existing hosted CI and Linux verification still outstanding. B fails current operational gate until real sandbox enforcement, policy bypass tests and dependency/license review pass. C/E disqualified as unrestricted in-process/host execution; a fundamentally different confined deployment would be evaluated as B/D. D requires a full migration, package/license check and platform verification. All client strategies require Linux and Android runtime tests before release claims.

## Migration and approval sequence

1. Owner approves or rejects the proposed decisions; no production change in F00-07.
2. Keep Cargo workspace, Axum server, health contract, config, logging, preflight, GitHub CI, browser UI and Tauri as verified fallback. Create isolated egui prototype quality gate, extend CI only after approved native client adoption. Preserve API compatibility and verify all v0.0.1 exit criteria before release.
3. Implement local chat and Core-owned storage/provider/event tests in v0.1 from phase's original scope. Define worker contract, threat model and licensing gate early; defer executable tools to their original feature phases.
4. Prove worker OS enforcement and adverse tests with fixtures before integrating Hermes. Compare fully initialized worker and direct Core on identical workloads, including startup, idle, memory growth, real local model and cancellation. If gate fails, proceed with F, using independently audited pure components.
5. Add future features incrementally; upgrade Hermes by pinned versions, contract and safety checks, rollback on incompatibility. No migration of personal data exists at this foundation stage.

Primary target B conditional on gates; operational baseline and fallback F. D is the alternative language migration if evidence changes. No approval is implied.
