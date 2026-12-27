# Project status and handoff

Last reviewed: 2026-12-27 · v0.8.2 local work, v0.8.1 published.

| Field | Status |
|---|---|
| Name / slug | Xanode / `xanode` |
| Last released version | [v0.8.1](https://github.com/Xanet2004/xanode/releases/tag/v0.8.1) |
| Released commit | 647b4fd (annotated tag) |
| Last locally implemented milestone | v0.8.2 Windows local candidate; v0.8.1 published |
| Milestone implementation | Workspace-scoped plans, bounded Core execution, conditional proposals, revisions and task trees in both clients |
| Release gate | [v0.8.1 Windows/MSVC, Ubuntu and repository quality passed](https://github.com/Xanet2004/xanode/actions/runs/52022506054). Source published; issues #83, #113–115 and #120 and milestone 16 closed. |
| Next step | Local owner acceptance only. Publication requires a separate decision. |
| Implementation | Rust Core with offline SQLite, scoped FTS5 and optional E5 retrieval, PostgreSQL/pgvector archive over TLS, image attachments and local vision, Core-approved tools, directory capabilities, isolated optional terminal/MCP, remote read-only Device Agent, factual activity, scoped project metadata and source indexing, reviewed sandbox tests, text attachments, optional local voice worker, egui and React; Tauri fallback retained |
| Application tests | Windows GNU release 100 passing Rust tests, including no-progress detection. 12 web unit tests, four preflight checks and three live Edge tests passed. |
| Platforms | Local Windows GNU, Edge, containerized Linux/amd64, hosted Windows/MSVC and Ubuntu for the published v0.8.1 only. |
| Models verified by Xanode | Existing Strata/Ollama text models (v0.1.0), Qwen3.5 9B Ollama text/vision (v0.3.0/v0.5.0), multilingual E5 Small CPU ONNX (v0.3.0), Qwen3 4B Instruct actual memory tool calling (v0.6.0), Faster Whisper Tiny/Kokoro and Qwen3 4B synthetic voice round trip (v0.8.0) |

## v0.8.2 — Context renewal and resumable execution (local)

Windows x64 GNU package source: `e6cd01f`. The following local documentation and fixture corrections do not change these executables. No branch push, hosted v0.8.2 run, tag or release. Issues remain open for owner acceptance. Actual package SHA-256: `c38ce35c8063dd525a5f0964c8d2583a18a13e64080f473e92d11930337e8440`.

- F082-01 (#90): migration 017 adds source-linked working revisions and tool outputs to scoped SQLite storage and includes them in archived turn envelopes. Graph revisions retain task state. Startup reconciles committed turns and verified operation receipts. Ambiguous execution blocks. Interrupted approval references survive but cannot authorize a fresh operation. See ADR-036.
- F082-02 (#118): reconstruct capped excerpts from original committed messages. Explicit prompt admission, image and tool reserve, actual usage and provider completion reasons where supplied. A single smaller input retry is allowed before effects, reasoning or output. The original 4K over-budget prompt failed at admission. This is separate from the 8K acceptance run and does not establish a model failure.
- F082-03 (#116): opt-in step-boundary pause, safe explicit restore and eligible model handoff, immediate cooperative stop, total/idle/retry limits and scoped per-step receipts. Eight agent integration scenarios passed, including authorization, idle stall, cancellation, retry exhaustion, transient recovery after explicit budget extension and preservation of completed work. Interrupted receipt, unknown-effect and pending-review tests used isolated databases.
- F082-04 (#117): local synthetic Python addition fixture, Qwen3 4B Instruct then Qwen3.5 9B via loopback Ollama. With an 8192 effective window, 384 output cap and 13 turns, 16901 cumulative tokens were reported across turns, including repeated input, with 12 compaction events. The paused graph survived Core termination and reopening. The resumed plan matched the original argument names, corrected the operator and produced two valid arithmetic assertions. Each of three steps ran once. No model code was executed. A prior test oracle rejected legitimate inline assertion messages. The revised check admitted the separator and verified distinct inputs including a negative integer.
- A separate 4B run generated an answer without the required call. The Core blocked it. The first successful read with no approval table row exposed a missing read receipt. A completed dispatch is now necessary and sufficient for narrowly enumerated memory reads, with no error or competing receipt. A fresh explicit search/list pair produced two scoped read receipts, confirmed again in portable acceptance. Multiple operations were read-only. Mutation approval, interrupted and uncertain outcomes were exercised in controlled fixtures. No generated patch was applied to a real project.

### Local acceptance and owner checks

- The Windows release suite caught a missing compatibility label on the working summary. The label was restored without changing original messages or relaxing the assertion. All 100 Rust tests, strict Clippy, formatting, 12 web tests, four preflight checks, type checking, ESLint, web build, audit, actionlint, git integrity and redacted Gitleaks source/history checks passed. Local TLS PostgreSQL/pgvector and Linux container terminal/project fixtures passed separately. No NAS was contacted. Evidence-specific physical archive transfer is still pending.
- The extracted package passed archive checksum verification, byte comparison for all four executables, launcher checks, native UI Automation and three live Edge scenarios. The real managed portable upgrade from v0.8.1 retained a synthetic graph and ran it once. The verified schema 16 backup and upgraded schema 17 database passed integrity checks. An older launcher could not replace the upgraded Core.
- Context selection is deterministic and lossy in the working window. Sources and reviewable receipts remain durable. Counts are conservative estimates before dispatch and actual provider numbers where reported. Handoff across different real providers, offloaded 35B, the physical NAS/VPN, remote hardware, Linux GUI/audio, microphone, speakers, echo, interruption, Android and accessibility still need physical validation. Hosted MSVC/Linux checks for v0.8.2 require future authorization. No scheduled job, coding IDE or later-phase capability was started.

### Reproduce the isolated test

Use the extracted Windows Core and loopback Ollama with the installed Qwen3 4B Instruct model. The opt-in second profile uses the installed Qwen3.5 9B after an explicit pause and restart. Leave the switch unset for single-model checks. This smoke test uses synthetic chat, a miniature addition fixture, Core receipts and read-only scoped memory calls. It checks generated output with a fixed arithmetic oracle without importing or executing it. No model downloads, user configuration or application databases are needed.

~~~powershell
$env:XANODE_SERVER_BIN = Join-Path $env:LOCALAPPDATA 'XanodePortable\v0.8.2-local\app\xanode-server.exe'
$env:XANODE_ACCEPT_SWITCH = '1'
python scripts/limited-context-smoke.py
~~~

## Release review and future scope

The documented priority is coding, then isolated narrative continuity, then proactive assistance. See ADR-035. The historical v0.8.1 build contains all functional changes through the published tag (documentation only). The unstaged native voice experiment changes full-queue handling, filters some CPAL errors by text and adds debug output. Its baseline backup matches HEAD. Two intermediate backups are distinct. All four files remain local and excluded from packaging, pending physical validation in F13-06.

Local final review: isolated loopback Core and empty temporary SQLite stores, Ollama Qwen3 4B Instruct and Qwen3.5 9B (reasoning off on 9B), 8192 context and 1024 output. Each greeting committed without a plan. Each synthetic Rust addition and unit-test request yielded a proposal and two completed text steps, one attempt per step with turn references. These runs verified planning and response persistence, not compilation of generated code. Approval refusal, workspace denial, unavailable tools and interrupted execution are covered by isolated release fixtures. No physical voice claim.

## v0.8.1 — Universal orchestration (published)

The Windows x64 GNU portable ZIP built by `scripts/package-release.ps1` passed SHA-256 and executable comparisons. A stale desktop artifact from a shared target directory was rejected by the build identity gate. Rebuilding the native client from the isolated checkout corrected the mismatch. Use the verified extract under `%LOCALAPPDATA%\XanodePortable\v0.8.1-local\app\launch-xanode.cmd`. Both versions should show 0.8.1. The release includes documentation updates after the portable build.

`scripts/launcher-smoke.py` and `scripts/desktop-smoke.ps1` passed against the extracted executables. A separate isolated upgrade from the actual managed 0.8.0 package retained a synthetic chat turn, verified SQLite integrity on the schema 15 backup and schema 16 live database after shutdown, and refused the old launcher while the new Core was running. No personal database was used. A legacy unmanaged Core requires an explicit stop before switching versions. Physical microphone, speakers, echo, interruption, Linux GUI/audio, Android, NAS/VPN and physical provider acceptance remain pending.

Owner-approved intermediate milestones are [v0.8.1](https://github.com/Xanet2004/xanode/milestone/16), [v0.8.2](https://github.com/Xanet2004/xanode/milestone/17) and [v0.8.3](https://github.com/Xanet2004/xanode/milestone/18). Existing issues #83 and #90 moved from F10-09 and F11-07 instead of duplicating them; 11 new issues #113â€“123 cover the remaining scope. The roadmap, ADR-030â€“032, requirements and [traceability matrix](requirements-traceability.md) preserve later media, narrative, assistant, Android, accessibility and extensions. ADR-035 supersedes the earlier downstream assignments. GitHub milestones 10â€“14 retained their issue histories. Milestone 19 separates advanced dynamics (#124â€“126 and #87). #127 covers call optimization. v0.8.1 was released. v0.8.2 remains local and later milestones are documentation only.

Reviewed pinned Hermes `364f6582025d4c9c85690e1030924699f175b02d` (`tools/todo_tool.py`) and MIT OpenCode v1.2.0 `ffc000de8e446c63d41a2e352d119d9ff43530d0` ([session todo](https://github.com/anomalyco/opencode/blob/ffc000de8e446c63d41a2e352d119d9ff43530d0/packages/opencode/src/session/todo.ts), [tool](https://github.com/anomalyco/opencode/blob/ffc000de8e446c63d41a2e352d119d9ff43530d0/packages/opencode/src/tool/todo.ts), [plan](https://github.com/anomalyco/opencode/blob/ffc000de8e446c63d41a2e352d119d9ff43530d0/packages/opencode/src/tool/plan.ts)). Adopt bounded task lists, monotonic revisions, parent relationships, transactional update/event publication and explicit owner approval as design behaviors. Hermes keeps session-local todo state and OpenCode replaces per-session lists; Xanode requires durable per-workspace evidence, dependency validation and Core-owned transitions. Reuse existing Core project task storage, turn/provider and approval infrastructure; no upstream code or dependency is copied or installed. Optional external workers remain gated by ADR-023.

| Ticket | Issue | Status |
|---|---|---|
| F081-01 | [#83](https://github.com/Xanet2004/xanode/issues/83) | Migration 016 extends existing project task rows with scoped orchestration and immutable revision snapshots; validated hierarchy/dependencies, old task adoption, optimistic revisions and interrupted status. Three focused release tests passed (cycles/scope/restart and migration/adoption) and strict Core Clippy passed. |
| F081-02 | [#113](https://github.com/Xanet2004/xanode/issues/113) | Core executes eligible leaves through existing scoped chat/provider and approval infrastructure; records actual turn and completed tool request IDs, dependency failure, cancellation and deadline, read-only transient retries only, no automatic retry of required operations. Four release integration tests and strict server Clippy passed (actual mock turns, scope, missing tool/cancel, HTTP Ollama fixture with approved/denied memory receipt, bounded offline retries). Targeted cancellation regression passed again after pre-start cancellation check. |
| F081-03 | [#115](https://github.com/Xanet2004/xanode/issues/115) | Bounded conditional plan/replan tools exposed to capable providers on substantial requests, no additional classifier/model call, simple chat bypass, one saved proposal per turn, validated idempotent scope/revision, no-op/attempted-evidence guards, and factual planning receipt. Plans await explicit owner Start. Five release integration tests and strict server Clippy passed, including HTTP provider plan/replan, simple bypass and preservation of completed receipts. Models without tool calling can use manual plan creation. |
| F081-04 | [#114](https://github.com/Xanet2004/xanode/issues/114) | Scoped snapshots and durable SSE replay with conversation filtering, expandable native/React trees, factual states, limits, Run/Cancel, turn and tool receipt references. Five server integration tests including replay and scope denial passed. All three live Edge scenarios passed including execution and reload. The first native check found an inaccessible expansion action; explicit buttons fixed it and the full Windows UI Automation smoke passed including the hierarchy and execution. Web typecheck, lint, production build and strict Clippy passed. |
| F081-05 | [#120](https://github.com/Xanet2004/xanode/issues/120) | Local acceptance on Windows GNU at `ccaf106`. The conversation lease prevents concurrent plans, unrelated turns and deletion during execution. Replanning cannot convert a completed leaf into a group. |

From the clean candidate, run `cargo test --release --locked -p xanode-core -p xanode-server -p xanode-desktop` with the local Docker and archive fixtures. The original fixture certificate expired. An isolated loopback PostgreSQL/pgvector instance with fresh test TLS certificates passed, as did the Docker project fixture. Real voice and model fixtures were not repeated. The planning tests used deterministic mock and HTTP provider fixtures. Formatting, strict release Clippy, preflight, web checks, dependency audit, workflow lint, clean source and history secret scans and Git integrity checks passed. The working directory scan also flagged generated Rust dependency metadata under ignored target directories. Those files are outside the candidate.

## v0.8.0 â€” voice and portable lifecycle (published)

Release verification: the original launcher accepted any listener at the default port, and local clients displayed any semantic version. The corrected portable package validates the adjacent build and active Core identity, reuses compatible versions, safely requests authorized idle managed shutdown, checks storage versions and creates verified upgrade snapshots. The local package's build was verified in a clean checkout before the Linux-only warning correction; its archive SHA-256 is `ebbda1cad4690b66a5e33f3e7efa5a970e3a8e05b3177411e04d783a28e216a0`. The existing local launcher now forwards to the corrected package. No live user data or active processes were used for regression testing. Legacy Cores must be stopped explicitly once. The hosted release candidate incorporated the Linux fix `a208cb8`; all three CI jobs, including the actual portable launcher smoke and Linux Docker fixtures, passed. Issues #64â€“69 and [#112](https://github.com/Xanet2004/xanode/issues/112), and milestone 9 were closed. Source-only release published. No voice benchmark was repeated; earlier warm mock 2.316 s and real Qwen3 4B 18.995 s first-audio evidence still applies. Physical audio, AEC/acoustic barge-in, Linux GUI/audio, Android, Synology, OpenVPN and Strata remain pending. WebRTC/Opus and Smart Turn remain deferred.

The original planning pass approved ADR-030â€“032 and requirements F-35â€“41 and created seven milestones and 48 issues (#64â€“111). The owner has since approved three intermediate milestones; their detailed reconciliation belongs to the v0.8.1 planning change.

| Ticket | Issue | Local status |
|---|---|---|
| F08-01 | [#64](https://github.com/Xanet2004/xanode/issues/64) | Bounded local PCM WebSocket fallback, scoped single-call lease and explicit microphone permission, CPAL native capture and browser AudioWorklet. Two focused Rust unit tests, real loopback WebSocket scope/consent test, strict release Clippy, TypeScript, lint and web build passed on Windows GNU. Physical microphone, Linux audio and WebRTC/Opus remain unverified. |
| F08-02 | [#65](https://github.com/Xanet2004/xanode/issues/65) | Optional local Faster Whisper Tiny CPU INT8 and Silero VAD worker, bounded JSON/PCM, partial windows, automatic trailing-silence boundaries and explicit End speech. Actual synthesized English/Spanish phrases were recognized with expected keywords, silence and low noise produced no transcript; no device recording or raw audio file. Strict Clippy and real WebSocket regression passed. Smart Turn and physical audio remain unverified. |
| F08-03 | [#66](https://github.com/Xanet2004/xanode/issues/66) | Scoped provider generation with short budgets, Kokoro CPU sentence synthesis, stable English/Spanish voice profiles, preview/speed/volume and native/Web Audio playback. Actual isolated Core WebSocket fixture with real Whisper/Kokoro and mock LLM passed preview, completed response, interruption and ephemeral transcript handling; first audio 12.405 s cold and 7.089 s warm. Strict Clippy, TypeScript, lint, 12 web and four preflight tests, build passed. Physical playback and aspirational latency remain pending. |
| F08-04 | [#67](https://github.com/Xanet2004/xanode/issues/67) | Explicit push-to-talk start/end, mute, hangup, playback interruption and stale acknowledgement rejection. Final STT can be cancelled by the socket; provider/worker cancellation discards queued audio and restarts the isolated worker. Four focused Rust unit checks and two loopback voice integration tests passed, including actual Whisper/Kokoro interrupted during STT and playback, then successful recovery. Native/Web controls compile; physical microphone, AEC and audible barge-in remain manual. |
| F08-05 | [#68](https://github.com/Xanet2004/xanode/issues/68) | Voice disabled by default, explicit scoped consent, no raw audio storage, optional transcript retention and local-only API. Seven focused Rust unit checks passed, including SQLite restart, cross-scope denial, text-only archive payloads and remote route rejection. All three live Edge scenarios passed with disabled voice fallback and simulated microphone permission denial; existing text chat continued. Real ephemeral/retained call fixtures passed in F08-03/04. Physical device permission and audio release remain manual. |
| F08-06 | [#69](https://github.com/Xanet2004/xanode/issues/69) | Final optimized Windows GNU candidate. Ten retained synthetic Core turns with real speech engines and mock LLM (nine complete, one interrupted), pre-STT cancellation and an additional ephemeral automatic-VAD Qwen3 4B Ollama turn passed. Cold first audio 5.634 s, warm p50 2.316 s/p95 2.432 s, interrupt acknowledgement 4.576 ms. Actual Qwen first audio 18.995 s. Ten backend turns in English/Spanish across four voices passed, including silence/noise rejection. Physical call and latency acceptance remain outstanding. |
| F08-07 | [#112](https://github.com/Xanet2004/xanode/issues/112) | Version/build-aware launcher, safe cooperative managed stop, explicit legacy/remote/conflict handling, snapshots, downgrade guard and version diagnostics. 85 Rust tests, launcher lifecycle smoke, three Edge scenarios, desktop smoke, lint, formatting and hosted CI passed. |

Final verification used `cargo test --release -p xanode-core -p xanode-server -p xanode-desktop --locked` (37 Core, nine native, 36 server tests with temporary TLS PostgreSQL/pgvector and Docker fixtures), then the separately enabled `--test voice -- --nocapture` fixture with real local speech engines and the existing Qwen3 4B model. `cargo fmt --all -- --check`, strict release Clippy, native/server release build, web typecheck/lint/test/build, three actual Edge browser scenarios, and the final native desktop smoke including disabled voice fallback passed. Python syntax checks, `pip check`, pip-audit (after upgrading isolated pip to 26.3.1), pnpm audit, actionlint and Gitleaks passed. The fixtures used temporary synthetic data; the temporary database and Docker Desktop were stopped after testing.

See [voice development](voice-development.md) and [measured results](research/voice-local-results.json) for the actual timing arrays and speech-worker CPU/RSS sample. The 0.5â€“2 s latency target is aspirational and unmet. Voice is opt-in and its optional local assets and Python environment stay outside Git and the portable archive. PCM is bounded and intentionally not persisted. Physical acceptance remains pending as documented above.

The local Windows GNU portable archive was assembled with `scripts/package-release.ps1` and extracted for use. Each of its four executables was matched to the optimized build using SHA-256; launcher, production web audio worklet, worker source and optional requirements were present. Archive SHA-256: `a9e71c3bd3875acef61333d84f08d87fb95bc567acc4b3650480b8749bde3b73`. No model weights, user configuration or databases were bundled. The local example configuration is outside Git and requires explicit owner activation.

## v0.7.0 â€” project and coding mode (published)

| Ticket | Issue | Status |
|---|---|---|
| F07-01 | [#56](https://github.com/Xanet2004/xanode/issues/56) | Scoped project metadata, authorized roots, Git HEAD and project instructions, revision-bound durable tasks and decisions. Three focused Windows release tests passed (persistence, Git fixture, scoped API); both clients compile/typecheck. |
| F07-02 | [#57](https://github.com/Xanet2004/xanode/issues/57) | Authorized bounded project source snapshots, nested gitignore matching, scoped checksum-incremental FTS, symbol/text search, paged tree and line-range evidence. Four focused Windows release tests and strict Core/server Clippy passed. |
| F07-03 | [#58](https://github.com/Xanet2004/xanode/issues/58) | Scoped Git HEAD comparison and unified diff, Core-confirmed task plans and exact snapshot-bound isolated command execution with durable actual results. Five focused Windows release tests passed, including actual Docker failing/passing tests and strict Clippy. |
| F07-04 | [#59](https://github.com/Xanet2004/xanode/issues/59) | Hermes pinned source and OpenCode permission/agent/MCP documentation reviewed. Native Core broker selected; optional external runtime trial deferred because the restricted model channel and fail-closed authorization boundary are not verified. |
| F07-05 | [#60](https://github.com/Xanet2004/xanode/issues/60) | Actual synthetic Docker project workflow passed on Windows GNU: failing exit 1, exact approved fix, intervening user edit preserved, stale snapshot rejected, passing exit 0, unrelated file and second root unchanged, scope rejection and restart persistence. Separate real Git fixture verified HEAD and modified/deleted diff. |
| F07-06 | [#61](https://github.com/Xanet2004/xanode/issues/61) | Lightweight native and web project task/plan, Git diff, confirmed test output and decision panels; explicit memory promotion and existing workspace grants. Strict Windows Clippy, TypeScript, lint, production web build and live Edge task/decision/remember smoke passed. Native interactive project panel and Linux GUI remain manual. |
| F07-07 | [#62](https://github.com/Xanet2004/xanode/issues/62) | Scoped UTF-8 text/source attachment storage and mixed image/file ordering, original-byte archival, text-provider context budgeting, draft/history controls, explicit unsupported format errors. Four focused Rust release tests, strict Clippy, TypeScript, lint, web build and live Edge file selection/removal/send/history/reuse smoke passed. Physical clipboard and drag/drop acceptance remains manual. |
| F07-08 | [#63](https://github.com/Xanet2004/xanode/issues/63) | Scoped project appearance, expandable sidebar navigation in both clients, local-owner directory launch request and bounded web syntax highlighting. Strict Windows GNU release Clippy, TypeScript, lint, 12 web and four preflight tests, build, frontend audit, workflow and secret checks passed. All 73 Rust release tests and three live Edge scenarios passed, including project preferences and project navigation. Native sidebar smoke exposed an accessibility activation problem; an explicit button toggle corrected it, and four focused native tests, strict Clippy, release build and the complete native UI smoke passed afterwards. Actual file manager interaction remains manual. |

Full-suite preparation exposed an outdated migration regression fixture that set "user_version" to 10 on a database already containing later tables. The fixture now constructs an actual v10 schema and verifies the migration to v15, including duplicate retirement and revision preservation. The separate local PostgreSQL test certificate expired during verification; it was renewed exclusively in the isolated temporary fixture, with TLS verification retained.

### Local milestone verification

The mandatory roadmap exit fixture passed: a real Git-backed synthetic project was inspected, an exact reviewed edit was applied, the isolated test executed and returned its authentic failure and subsequent success, concurrent user edits were preserved, an unrelated file and another repository remained unchanged, and the task, decision and run results survived restart. The Core denied cross-scope access and stale snapshot execution. Both clients expose the project workflow; the native navigation and browser task controls were exercised against a real isolated Core. No automatic commit or push capability was added.

Windows GNU verification: 73 optimized Rust tests (35 Core, eight native and 30 server), including actual TLS PostgreSQL/pgvector with mixed original attachments, isolated Docker terminal/MCP and coding workflow, and loopback TLS Device Agent. Twelve web and four preflight tests, all three Edge integration scenarios, strict release Clippy, release builds, frontend audit, actionlint, Gitleaks source/history and Git integrity checks passed. After the native navigation correction, four focused native tests, strict Clippy, optimized builds and the native UI smoke passed, including project switching and conversation restoration. Docker Desktop and the PostgreSQL fixture were stopped after testing.

The local Windows GNU portable archive was rebuilt and each of the four extracted executables verified against the optimized build. SHA-256: `6ca6e6bd0a735f1cf319a4950b9bc828a563b752e32fcf4ae797b5e1041cc655`. The package includes the project guide, web bundle and the Highlight.js redistribution license. Generated artifacts are outside the repository. See [installation](installation.md) and [project development](project-development.md).

Pending: physical NAS/Synology and OpenVPN, actual Strata tools/vision, Linux GUI/Wayland, Android, native file manager launch, native coding panel and physical attachment interaction. The optional OpenCode runtime trial remains deferred behind the existing authorization gate. No production user database or physical NAS was accessed. The owner authorized publication. Hosted Foundations CI run 51376950464 passed all three jobs (Windows/MSVC, Ubuntu 24.04 and repository quality), including the Tauri fallback workspace checks and Linux Docker project fixture. Main was fast-forwarded and the annotated tag points to the exact checked commit. Issues #56â€“#63 and milestone 8 were closed. The source-only [GitHub release](https://github.com/Xanet2004/xanode/releases/tag/v0.7.0) is published. No generated binaries are attached.
## v0.6.0 â€” tools, permissions and activity (published)

The [v0.6.0 milestone](https://github.com/Xanet2004/xanode/milestone/7) was published at `3255ecb` after all mandatory checks passed. See [ADR-028](09-decisiones-riesgos.md), ADR-029 and [tools development](tools-development.md).

| Ticket | Issue | Implementation |
|---|---|---|
| F06-01 | [#46](https://github.com/Xanet2004/xanode/issues/46) | Core function schemas, deny-by-default dispatch, scoped pending requests, exact digest/nonce/expiry, atomic claim, durable status and bounded factual audit; restart and replay gates |
| F06-02 | [#47](https://github.com/Xanet2004/xanode/issues/47) | Per-workspace local root capabilities and separate authenticated read-only Device Agent job transport, root/device/workspace grants and one-use leases |
| F06-03 | [#48](https://github.com/Xanet2004/xanode/issues/48) | Exact file preview and checksum, owner approval, local before image, guarded atomic replacement/no-clobber creation, confirmed deletion and separately approved rollback |
| F06-04 | [#49](https://github.com/Xanet2004/xanode/issues/49) | Optional verified Docker isolation for tightly allowlisted input-only text commands, non-root/no host volumes/no network, bounded output and timeout; no arbitrary shell |
| F06-05 | [#50](https://github.com/Xanet2004/xanode/issues/50) | Ollama NDJSON and Strata SSE tool rounds with actual results, cancellation, local approval controls and context/output bounds |
| F06-06 | [#51](https://github.com/Xanet2004/xanode/issues/51) | Optional OS GUI consent prototype remains pending (roadmap priority S); no GUI control advertised |
| F06-07 | [#52](https://github.com/Xanet2004/xanode/issues/52) | Scoped memory search/list/get, confirmed create/update/delete, revision and provenance retention, exact normalized retired digests and existing archive outbox |
| F06-08 | [#53](https://github.com/Xanet2004/xanode/issues/53) | Allowlisted loopback MCP metadata, isolated stdio MCP list/call, read-only Agent Skills standard metadata and instructions; unrestricted Hermes/skill script execution gated |
| F06-09 | [#54](https://github.com/Xanet2004/xanode/issues/54) | Shared structured activity, explicit temporary provider reasoning display, local approvals, basic Markdown, code-block copy and existing image attachments |
| F06-10 | [#55](https://github.com/Xanet2004/xanode/issues/55) | Personal recall normalization and exact fact responses, revision-safe deduplication, bounded memory tool exchanges, verified receipts and provider completion reasons; local and hosted verification passed |

F06-10 reliability investigation: the existing 9B profile actually specifies a 10,240-token context and 8,192-token output target. The Core now reserves tool schemas, current prompt, evidence and tool round capacity within the effective provider window, and reports the provider's final completion reason and applied per-round budget. Historical generic `memory_operation_failed` errors do not establish which failure occurred; scoped test fixtures reproduce stale revision, equivalent duplicate, retired record and disabled memory rejection. Migration 011 disables equivalent active personal facts by scoped normalized identity while preserving revisions, provenance and archive synchronization. Explicit personal fact lookups use the verified Core value when unambiguous and request clarification for conflicting values. General recall and tool calling remain provider-driven. No live user conversation or personal memory was used in testing.

The first real-model trials showed that Qwen3 4B could confuse the subject even with one correct memory hit and the 9B could make repeated or invalid tool requests. The Core correction prevents a false success receipt and stops repeated denied mutations within the same turn. This evidence motivated exact Core responses for narrow personal fact questions. Model-specific tool adherence remains subject to real inference validation. Deferred permission dialogs, application settings, keyboard settings and project/attachment navigation are recorded under F14-07.

Final synthetic model verification: the installed Qwen3 4B profile (32,768 context, 4,096 output) returned the exact approved fact for a Spanish personal-name question through Core lookup, then generated the same correct fact for a general recall prompt (1,121 prompt tokens, three output tokens, provider `stop`). The installed Qwen3.5 Abliterated 9B profile (10,240 configured context, 8,192 requested output, thinking disabled for this fixture) completed real `memory_get` and owner-approved `memory_update` rounds, returned an explicit verified receipt, and stored revision 2. Final provider usage was 1,588 prompt tokens, 43 output tokens, effective per-round output 2,617, and `stop`. No new weights or user records were used. Tests with general prompts and reasoning-enabled profiles remain model-specific.

F06-10 local verification: 66 optimized Rust tests (31 Core, 8 native, 27 server) including live loopback TLS PostgreSQL and Docker sandbox/MCP, strict Clippy, release builds, web typecheck and lint, 11 web and four preflight tests, Vite build, actionlint, Gitleaks and frontend dependency audit. Rebuilt portable Windows GNU archive and verified each extracted executable against the build. Archive SHA-256: `1d5c2e0c79591e2ac059392400271433ff87cf82493cdc18699d74deddda54bf`. Hosted Windows/MSVC and Linux checks passed before publication. The release tag contains source; CI portable packaging requires a separate workflow dispatch.

Migration 010 preserves old SQLite data, device tokens, approved memory scope and existing archive behavior. No physical NAS has been contacted. The remote Device Agent currently supports manual owner-initiated read/list/search; remote writes, unrestricted command execution and private vault functionality remain unavailable. Linux GUI, Android, actual Strata tools/vision, DS925+, OpenVPN, physical-device and prior manual acceptance remain pending. The local Docker sandbox fixture exercises a narrowly scoped terminal and synthetic MCP server; production external images and skill scripts are not automatically installed or launched.

Verification on Windows GNU: 61 Rust release tests (29 Core, 8 native and 24 server), including isolated PostgreSQL/pgvector with TLS, scope/revision/tombstone denial, hard-link and junction denial, file diff/rollback, approval expiry and replay, Ollama and Strata tool HTTP fixtures, scoped MCP HTTP metadata, actual Docker terminal timeout and isolated stdio MCP list/call, and the actual Device Agent binary over verified loopback TLS. Strict Clippy, release builds, web typecheck/lint, 11 web and four preflight tests, production web build, three Edge browser smoke tests including real Core approval and Markdown, actionlint, Gitleaks directory scan and frontend audit passed. The PostgreSQL fixture and Docker Desktop started for testing were stopped afterwards.

Final focused regressions passed for confirmed file deletion and restoration, native Markdown and shortcuts. The native Windows UI smoke passed against the final optimized executables, including the accessible activity button, actual recorded completion, chat, memory, image removal and unsupported-model handling, restart persistence and Core independence. The smoke fixture's empty REST array handling was corrected for PowerShell. A Windows GNU portable ZIP was generated, extracted and SHA-256 verified against all four final native binaries. Archive SHA-256: `6dfe557c798977501a2fa4875c089dbeaa1b9a07f4ba87e2ac92a794cc63a00c`. Hosted Windows/MSVC and Linux CI, Linux Docker native-host execution and Tauri fallback build/tests subsequently passed for the published candidate. The optional GUI control prototype (F06-06, priority S) remains pending under the documented exit rule; no unrestricted GUI control is advertised.

Real model acceptance: `qwen3:4b-instruct`, configured context 16,384, output 512 and thinking disabled, ran through an isolated Ollama listener and isolated Core database. The question requested `memory_list` and the automatic recall diagnostic was `not_requested`. Core recorded the actual tool execution as completed and returned its result; the model committed `R7-ORANGE`, the synthetic stored code. The final request reported 864 prompt tokens, six generated tokens and an effective remaining output ceiling of 496. No personal memory, model download, or external provider was used. Strata tool handling is verified against the mock SSE fixture only.

Chat corrective pass: the Core explicitly distinguishes enabled memory from retrieved evidence, instructs models to avoid invented facts, IDs and actions, to state uncertainty and to respond in the user's language. Fiction or intentional invention remains opt-in. The isolated Qwen3 4B Instruct test for `no me mientas` completed in Spanish with zero retrieved references and no invented memory IDs or personal facts. The desktop compositor is anchored to the bottom of the window, with a compact attachment button and a horizontally scrolling draft-image strip; generic file attachments remain deferred. Targeted memory-context tests, strict Clippy and the native UI smoke passed, including visibility in a resized window after opening activity and adding two images.

## v0.5.0 â€” vision and image attachments (published)

Owner corrective pass F05-06 ([#45](https://github.com/Xanet2004/xanode/issues/45)): the installed Qwen3.5 9B Abliterated profile reported a configured/effective context of 10,240 with 8,192 output tokens. After the 1,024 image reserve and 64 framing allowance only 960 conservative text-budget units remained, which could exclude the complete mandatory system and current message before inference. Image preprocessing also enlarged small images to the configured upper bound. The correction avoids upscaling, accounts for reported encoder geometry with a configurable reserve, preserves complete mandatory context by bounding the effective generation ceiling, records effective limits alongside actual provider counts, and supports explicit historical reanalysis and configurable send shortcuts. Existing profile settings and original attachments are retained. The provider language-model context metadata reports a 262,144-token architectural maximum. A real isolated 500Ã—500 synthetic fixture with the installed Abliterated model, thinking disabled and original profile limits, committed `red X7`. The persisted usage reported 509 prompt tokens, five output tokens, 10,240 effective context, 7,830 effective output and 1,024 reserved image tokens; the local runner log showed `n_ctx=10240`. No model was downloaded or production conversation read. Initial hosted CI passed Rust and repository security but its browser fixture attempted file input before the composer was ready; the regression now waits for the enabled control.

Milestone [v0.5.0](https://github.com/Xanet2004/xanode/milestone/6) is closed. The exact candidate `d1da0bc3841bf29ae892728aefa8d31775862bcb` passed [CI run 51120192421](https://github.com/Xanet2004/xanode/actions/runs/51120192421) on Windows/MSVC, Ubuntu and repository-quality, including browser/Core smoke tests and secret scanning. The annotated tag and [GitHub release](https://github.com/Xanet2004/xanode/releases/tag/v0.5.0) are published.

| Ticket | Issue | Implementation and evidence |
|---|---|---|
| F05-01 | [#42](https://github.com/Xanet2004/xanode/issues/42) | Migration 009, scoped original image storage, MIME and size validation, bound/draft lifecycle, atomic idempotent turns, previews and original-image archive payload; SQLite persistence, migration and real PostgreSQL offline/reconnection tests passed |
| F05-02 | [#43](https://github.com/Xanet2004/xanode/issues/43) | Local Ollama/Strata capability detection and native image payloads, optional local delegate, persisted inference-profile provenance, explicit text-only rejection; deterministic HTTP fixtures passed |
| F05-03 | [#40](https://github.com/Xanet2004/xanode/issues/40) | Configurable resize and image context reservation, stripped metadata, egui and React attachment controls, draft/history previews, removal and retry; Edge UI tests, native portable preview/removal and image encoder unit test passed |
| F05-04 | [#44](https://github.com/Xanet2004/xanode/issues/44) | Synthetic malformed/oversize and metadata-stripping tests, scoped binding and access denial, persisted rejection, no image bytes in SSE, actual TLS PostgreSQL archive replay; real local vision correctly read color/text and abstained for a blurred image |
| F05-05 | [#41](https://github.com/Xanet2004/xanode/issues/41) | Local Windows GNU optimized Core/worker/desktop and React package, actual installed Ollama vision model and delegated turn verified from the extracted portable, reproducible vision test script and manual acceptance checklist |

The existing local provider adapters and SQLite/PostgreSQL outbox are reused. Originals remain scoped and unchanged; thumbnails and inference inputs are decoded within limits, resized and re-encoded to strip metadata. PostgreSQL uses the existing message revision and scope policy. No remote schema migration, inference worker image payload, cloud image service or NAS inference is introduced. One optional local vision delegate can answer an entire image turn on demand, and the Core waits for competing text turns. Configurable image context reserves preserve the text and memory budget. Previous images remain in history and are not resent automatically. See [vision configuration, limits, Hermes reuse and test instructions](vision-development.md) and [API contract](06-contratos-api.md).

Verification: Windows GNU optimized Rust suite passed 50 tests (25 Core including actual TLS PostgreSQL/pgvector, six native, 19 server); the additional v0.4 archive digest/migration test passed separately. Strict Clippy and optimized native/Core/worker builds, web typecheck, lint, ten unit and four preflight tests, build, two Edge browser smoke tests, native UI automation using the extracted portable (draft preview/removal, unsupported model error and restart persistence), PowerShell syntax checks, actionlint, Gitleaks source/history and frontend audit passed. The Windows file dialog opened during automation; the automated filename control did not expose a focusable editor, so actual Windows file selection, OS clipboard paste and drag/drop remain manual. The clipboard image encoder itself passed its synthetic test.

Real model acceptance: `scripts/vision-smoke.ps1` passed with the installed Qwen3.5 9B Ollama profile, 4096 context, 128 maximum output tokens, thinking disabled, 512 maximum image dimension and 1024 reserved tokens per image. The direct answer to a synthetic red rectangle with printed code was `red X7`. The text-only Qwen3 4B profile delegated the blurred-image question to the same vision profile and returned `UNKNOWN` with an explanation that no code was legible. The script verified the actual inference profile and persisted attachment IDs for both turns. The test used the extracted portable Core, isolated data, an available local vision model and no new model downloads. The actual Strata image adapter remains an HTTP fixture verification only.

New direct libraries reuse `image` 0.25.10 and `base64` 0.23.1 (MIT/Apache-2.0) from the existing dependency graph and add `rfd` 0.18.0 (MIT) for native file selection. The portable Windows GNU ZIP was created and SHA-256 verified, including deployment/configuration files and the synthetic vision test script. No production data was used. Hosted Windows/MSVC and Linux CI passed. Linux GUI/Wayland, Android, physical Synology/LAN/OpenVPN, actual Strata vision with its installed encoder and previously deferred physical acceptance remain pending.

## v0.4.0 â€” workspaces and network archive

Milestone [v0.4.0](https://github.com/Xanet2004/xanode/milestone/5) is closed. ADR-027 records the owner-approved network storage decision. The local candidate covers all six tickets:

| Ticket | Issue | Implementation and local evidence |
|---|---|---|
| F04-01 | [#34](https://github.com/Xanet2004/xanode/issues/34) | Migration 007, isolated global/personal/project/story workspaces, scoped ownership, read-only grants and revocation; server negative fixtures and browser scope switching passed |
| F04-02 | [#35](https://github.com/Xanet2004/xanode/issues/35) | Migration 008, durable outbox, stable archive owner/key, revisions, digest verification, original-history retention and optional verified-cache eviction; restart and lost-acknowledgement fixtures passed |
| F04-03 | [#36](https://github.com/Xanet2004/xanode/issues/36) | TLS PostgreSQL/pgvector, least-privilege scoped records, bounded synchronization and retry, verified remote vector search, conflicts and tombstones; live database integration passed |
| F04-04 | [#37](https://github.com/Xanet2004/xanode/issues/37) | Pinned Container Manager Compose project, TLS/SCRAM, schema, restricted application role, health check, backup/restore and Windows/Arch validation scripts; local container and restored database verified |
| F04-05 | [#38](https://github.com/Xanet2004/xanode/issues/38) | Live isolated Core, PostgreSQL outage, offline write and chat, Core restart, reconnection, verified updated payload, deletion, clean SQLite snapshot recovery and PostgreSQL backup restoration passed |
| F04-06 | [#39](https://github.com/Xanet2004/xanode/issues/39) | egui and React workspace selection, management, grant controls and archive status; Windows native UI and Edge smoke passed; portable Windows GNU package with deployment files and checksum verified |

The Core is authoritative for local writes and grants. PostgreSQL replicates the current scoped revision and memory provenance, using conditional writes and verified readback to acknowledge transfers. Each Core archive identity has a single writer; conflicting remote state remains flagged for explicit recovery. Remote history lookup validates the current local revision and digest. Automatic eviction can remove verified remote-derived cache entries only and defaults to disabled; original local conversation and memory records are retained. The encrypted private vault and separate device-specific workspace access remain unavailable. Local retrieval and offline chat remain functional. No models or inference run on the NAS. See [the deployment and manual acceptance guide](synology-storage.md) and [API contract](06-contratos-api.md).

Local verification: 46 release Rust tests passed (23 Core, five native, 18 server) under Windows GNU with `XANODE_TEST_ARCHIVE_CONFIG` pointing to an isolated loopback TLS PostgreSQL 16.16/pgvector 1.0.0 container on linux/amd64. The actual database test included lost acknowledgements, normalized synthetic vectors, RLS scope denial, conflicting revisions and tombstones. An additional live scenario stopped the database during Core operation, edited a memory and chatted offline, restarted Core, then restored PostgreSQL and verified queued updates and deletion. The SQLite snapshot CLI produced and verified an independent snapshot; PostgreSQL dump checksum and restoration into a new database passed. Strict Rust Clippy, release native/Core/worker builds, web typecheck, lint, ten unit and four preflight tests, production build, two Edge/real Core smoke tests, native UI automation including workspace creation, actionlint, Gitleaks source and history scans and `git diff --check` passed. No existing user database was accessed or migrated for validation. The Windows GNU portable package was extracted and its SHA-256 verified.

New direct archive dependencies are `tokio-postgres` 0.7.19 and `postgres-native-tls` 0.5.3 (MIT/Apache-2.0); the existing `native-tls` stack is used. `pnpm audit --audit-level high` reported no known vulnerabilities. Physical DS925+ deployment, DSM firewall and TLS, real LAN/OpenVPN access, production-data migration, Arch validation script execution, Linux GUI, Android, actual Strata 35B and prior manual acceptance remain pending. The unchanged Tauri fallback was built in hosted CI.

Published source release: the exact commit 4723b082ea7e60339dbec8a59489b01be3fbb0fc passed [CI run 50835276773](https://github.com/Xanet2004/xanode/actions/runs/50835276773) on Windows/MSVC, Ubuntu and repository-quality. The first run exposed a worker package selection error after Rust tests passed; the correction builds both server binaries through their server package. Main was fast-forwarded, the annotated tag was verified remotely, and the [release](https://github.com/Xanet2004/xanode/releases/tag/v0.4.0), issues #34â€“#39 and milestone 5 were published/closed. Physical DS925+, LAN/OpenVPN, actual Strata 35B, Linux GUI and Android remain deferred. The NAS was not contacted.

## v0.3.0 â€” selective memory and history

Published v0.3.0: the exact candidate `851123ea8376c49337afce280a1aa220adc932da` passed [Foundations CI run 50791574182](https://github.com/Xanet2004/xanode/actions/runs/50791574182) on Windows 2025/MSVC, Ubuntu 24.04 and repository-quality (actionlint and Gitleaks). Local whole-history and directory secret scans and Git integrity checks also passed. Main was fast-forwarded, the annotated tag was verified remotely against the candidate, the [source release](https://github.com/Xanet2004/xanode/releases/tag/v0.3.0) was published, and issues #22â€“#33 plus milestone 4 were closed. Deferred acceptance: real Strata 35B inference, broader reasoning-enabled tests, E5 on a second platform, Linux GUI, Android, physical LAN/VPN, mobile browser and installed service tests. The owner explicitly authorized proceeding without physical-device acceptance.

Additional installed-model memory acceptance: four Ollama profiles (Qwen3 4B Instruct, Qwen3.5 9B, Qwen3.5 9B Abliterated and a locally named 9.7B profile) each passed four short synthetic turns using the updated Windows GNU portable Core with 16,384 context, 4,096 maximum output and thinking disabled. For each profile, a fresh isolated database first contained no age fact, then two approved facts were stored and Core was restarted. All four models acknowledged missing age evidence, recalled the approved synthetic age and unrelated color correctly in independent conversations, and returned the corrected age after revision. All 16 responses matched the intended facts or abstention, and Core diagnostics confirmed the correct reference and revision for each of the 12 positive recalls, with zero references in the four missing-evidence cases. Original response history and provider token usage were checked for each turn. No direct SQL access or fabricated database execution was claimed. No personal database was used. Strata was offline; real-model Strata acceptance and broader reasoning-enabled/physical-device testing remain pending.

F03-12 ([#33](https://github.com/Xanet2004/xanode/issues/33)): model-specific initial profiles use 16,384 context and 4,096 output for identifiable small Ollama models, 8,192 output for small Qwen3.5 profiles, and a conservative 8,192/2,048 starting point for Strata and unclassified models. Existing saved settings are preserved and remain independently editable; reported provider and worker limits constrain effective budgets. Ollama receives context/output options and supported thinking, while Strata receives the compatible output limit with Core-controlled context assembly. The mandatory system message is reserved in full, and selected memory exclusions have an explicit diagnostic. Migration 006 stores optional provider token usage with turn history, with reasoning/response separation only when supported. Reviewed pinned Hermes `364f6582025d4c9c85690e1030924699f175b02d` (`agent/auxiliary_client.py`): retained the existing Rust provider adapter and adapted profile-specific forwarding principles without adding a runtime dependency. See [development guidance](development.md#model-discovery-and-generation-v030) for hardware considerations and provider contracts.

Verification: 42 release Rust tests passed (including provider payloads, usage-only terminal SSE, capability clamp, settings persistence, memory scope and usage restart persistence); strict Clippy passed after moving the catalog test module. The final web typecheck, lint, ten unit tests, four preflight tests, Vite build, rustfmt, actionlint and changed-file secret scan passed. A single isolated live Qwen3 4B Instruct Ollama turn with effective context 16,384 and output limit 4,096 returned `Ready`; the provider reported 193 prompt tokens and two output tokens, and the persisted usage label was verified in the Windows native client. Ollama does not report a separate reasoning count through this API. Large offloaded Strata inference was deliberately not run; its payload and usage are covered by the deterministic HTTP adapter fixture, and actual engine acceptance remains pending. No existing data or models were modified. The updated Windows GNU portable archive was generated, SHA-256 verified and extracted (`f86f255f17a3f12f39c88dcd18a8faa7be2d681724e0ee6774f34f1ce078ba36`). Hosted CI and owner acceptance remain pending. No push or release.

Follow-up manual acceptance found an active synthetic age fact retrievable from the memory manager but absent from automatic recall. The original intent heuristic omitted direct personal age questions; its lexical vocabulary also did not connect `old`/`age` to `years`. The original common context described storage without explicitly denying direct database access, which permitted misleading model-generated claims. The corrective implementation adds bilingual personal-age recall, relevance filtering, a bounded follow-up lookup using the preceding eligible user question, exact injected-reference diagnostics (migration 005), quoted evidence, explicit missing/conflicting-evidence instructions and common model/provider/date/permission context. The same provider adapters and scoped SQLite indexes are retained. The egui conversation sidebar is collapsible and the memory, model and device settings use independent closable scrolling windows; React adds the Core-origin diagnostic without a layout redesign. The pinned Hermes context-fencing approach was reviewed again; existing Rust Core ownership and JSON-quoted evidence were used without adding the Hermes runtime.

Targeted verification on Windows GNU: all 41 optimized Rust tests passed, including actual captured Strata and Ollama HTTP payloads containing the selected age memory and common system context, exact revision references, disabled and missing memories, private-scope rejection, migrations and context budgeting. Strict Clippy, TypeScript, ESLint, ten web tests, four preflight tests, Vite release build, rustfmt, actionlint, PowerShell syntax and secret scans of changed files passed. `scripts/memory-recall-smoke.ps1` passed with a separate temporary database and Ollama: the 9B profile acknowledged the missing age; after storing the synthetic age fact and restarting Core, both Qwen3.5 9B Abliterated and Qwen3 4B Instruct answered 22, with the expected Core reference and revision. The initial 128-token limit was insufficient for one run; 512 tokens restored completion. Model wording remains probabilistic: one missing-evidence run supplied hypothetical examples despite acknowledging the fact was unknown. No direct database access was claimed in the observed responses. The final Windows UI Automation smoke passed the expandable Core diagnostic, sidebar, model/memory settings, theme, chat and restart checks after the diagnostic control was changed to an accessible button. The owner's personal database and running Core were excluded from automated test fixtures.

Updated optimized Windows GNU portable archive `xanode-0.3.0-windows-x64-gnu.zip` was generated, checksum-verified and extracted outside synchronized storage. SHA-256: `b60255e009899aa79abf1e4944357ee03613a80908481ed039a48d0af5d4e3ad`. Close the previous desktop and stop its older Core before running the new portable launcher so it can start the corrected server. The unchanged launcher reuses an existing healthy Core. Hosted Windows/MSVC and Linux CI, Linux GUI, Android, physical networking and owner acceptance remain pending; no release or push has been performed.

| Ticket | Issue | Implementation and evidence |
|---|---|---|
| F03-01 | [#22](https://github.com/Xanet2004/xanode/issues/22) | Non-destructive SQLite migration 003: separate scope identity, memory item/source/revision/chunk/embedding/job and summary/diagnostic records; configurable context budgets and bounded extractive excerpts. Original v0.1/v0.2 history and device data preserved |
| F03-02 | [#23](https://github.com/Xanet2004/xanode/issues/23) | SQLite FTS5, scope-bound exact cosine adapter and optional pinned CPU E5 ONNX worker; validated batch embeddings and reindex. sqlite-vec 0.1.6 partition KNN prototype verified on Windows; portable production fallback decision in ADR-026 |
| F03-03 | [#26](https://github.com/Xanet2004/xanode/issues/26) | Conditional bilingual recall heuristic, scope-only FTS plus semantic ranking, normalized similarity threshold, bounded top-k and context bytes, explicit search; one recall per turn; no always-running classifier |
| F03-04 | [#24](https://github.com/Xanet2004/xanode/issues/24) | Durable explicit candidate queue after committed user text, pending approval, normalized duplicate prevention, optimistic revisions, enable/disable/pin/delete and source metadata in React and egui |
| F03-05 | [#25](https://github.com/Xanet2004/xanode/issues/25) | Synthetic English/Spanish evaluation and negative cross-scope FTS/vector tests, unknown query, correction, persistent source and revision deletion checks |
| F03-06 | [#27](https://github.com/Xanet2004/xanode/issues/27) | Scope-bound content-free recall diagnostics, current-user-message preservation, exact context budget and long transcript regression; original history retained |
| F03-07 | [#28](https://github.com/Xanet2004/xanode/issues/28) | Separate Ollama thinking progress and visible answer; output-token exhaustion and empty/malformed/disconnected response errors; compatible per-model reasoning controls |
| F03-08 | [#30](https://github.com/Xanet2004/xanode/issues/30) | Local model discovery, stable persisted profiles and provider settings in migration 004, local editing and refresh in both clients |
| F03-09 | [#32](https://github.com/Xanet2004/xanode/issues/32) | Observable waiting, processing, reasoning and streaming phases; terminal status and safe error codes available in history and content-free logs |
| F03-10 | [#31](https://github.com/Xanet2004/xanode/issues/31) | Portable launcher, packaged browser assets, optimized CI binaries and manual-dispatch archives with SHA-256 checksums |
| F03-11 | [#29](https://github.com/Xanet2004/xanode/issues/29) | Concise configurable Core-owned system message with requested model/provider, local history, current memory scope and actual permissions; included in context budget |

Owner manual v0.2.0 Windows 11 acceptance reported successful Qwen3 4B instruct turns, intermittent Qwen3.5 9B reasoning-model failures with empty assistant text and `invalid_provider_response`, healthy Core, and functioning direct Ollama with thinking disabled. The owner observed a request exceeding the 1,024-token generation budget. A separate local synthetic reproduction on the existing affected Ollama model confirmed thinking support and `think=true` with 64 output tokens returned zero visible characters, 204 reasoning characters, `done_reason=length`, 64 evaluated tokens (12.5 s). With `think=false`, the same short prompt returned visible text, `stop`, two evaluated tokens (14.0 s). The old decoder discarded thinking and never interpreted terminal length, collapsing legitimate token exhaustion into the generic empty-response error. The mechanism is reproduced; the exact reasons of individual historical failures were not captured. No model or personal conversation was downloaded or read. The correction retains provider defaults, configurable reasoning, observable reasoning progress and safe terminal errors. The SQLite exclusive writer lock remains intentional; no evidence linked a read-only diagnostic lock to inference failures.

The pinned Hermes implementation was consulted again at `364f6582025d4c9c85690e1030924699f175b02d` (`agent/agent_runtime_helpers.py`, `agent/auxiliary_client.py`, `agent/context_compressor.py`). Adapted the separate reasoning/content and terminal-reason handling principles through the existing Rust adapter and SSE contract; no source copied or runtime agent executed. Official local Ollama [thinking contract](https://docs.ollama.com/capabilities/thinking) documents per-model controls. See [generation and discovery](development.md#model-discovery-and-generation-v030) and [portable installation](installation.md).

Corrected live Core smoke on Windows with the same installed Ollama model: automatic discovery reported boolean reasoning controls; `think=true`, output 64, reported observed waiting/processing/reasoning and terminal `output_token_limit` with zero visible characters. With `think=false`, the model committed a visible six-character answer mentioning Xanode to a synthetic identity question; observed waiting/processing/streaming/completion. The Core remained operational; test-only provider/Core processes were stopped. Regression tests separately verified malformed, disconnected, empty and length cases, persistent profile changes, cloud exclusion, Strata-compatible system messages, and v0.2 conversation/device migration. The existing user's database was untouched.

Final corrective verification: Rust workspace release build (Core, worker, egui and Tauri fallback), strict Clippy and rustfmt passed; 40 Rust tests passed (19 Core, five native, 16 server). Ten web tests, four preflight tests, two Edge/live Core E2E tests, TypeScript, lint, production build and pnpm audit passed. Browser E2E edited a persistent model profile and verified memory/history, Windows native UI Automation opened model settings and verified chat, memory, theme, resize, reconnection and lifecycle. A locally generated Windows GNU portable archive was checksum-verified and extracted outside synchronized storage. Its launcher started one Core, a second desktop reused the same Core process, packaged web assets and same-origin conversation creation worked, both desktop windows closed leaving Core running, and the Core shut down cleanly. The hosted MSVC/Linux archives are prepared through the manual-dispatch workflow but have not been built or tested for v0.3.0 because publication is not authorized. Actionlint, Gitleaks and launcher shell syntax passed. The original memory implementation and actual E5 measurements below remain valid; lexical and isolation regressions were rerun without repeating the E5 benchmark.

Hermes pinned v1.0.7 commit `364f6582025d4c9c85690e1030924699f175b02d` memory provider, manager, context compressor and context modules reviewed. Reused the scoped-provider, deferred write/recall, failure isolation and bounded compression principles; independent Rust SQLite authority and isolated one-shot Python ONNX adapter. No Hermes runtime or unauthorized tools, future workspace grants, NAS or private story features added. See [memory development](memory-development.md), [ADR-026](09-decisiones-riesgos.md) and [API contract](06-contratos-api.md).

Synthetic evaluation on Windows GNU: lexical baseline recall@5 20/20 labeled requests; actual E5 hybrid recall@5 20/20 and cross-language 4/4 additional questions; 12/12 direct prompts skipped recall (100% in fixture); scoped lexical/vector negative tests passed. E5 normalized 384-dimensional batches (ten passages and 24 queries) completed in 3.09â€“3.65 s including process startup and model loading; 20 scoped hybrid searches over precomputed query vectors took 3.27â€“3.68 ms total. These are small synthetic fixtures, not a general model-quality or performance guarantee. E5 revision `614241f622f53c4eeff9890bdc4f31cfecc418b3` and local ONNX Runtime 1.23.2, tokenizers 0.22.1, NumPy 2.3.5 were verified outside Synology Drive; model and runtime artifacts are not tracked. The final process test also passed with Core credentials removed from the child environment. sqlite-vec 0.1.6 test-only probe passed; Linux/other CPU semantic runtime remains pending. Model is MIT; runtime libraries use permissive licenses. No Rust runtime crate was added beyond existing dependencies/features.

Local Rust workspace formatting, strict Clippy, release build including the Tauri fallback and 37 tests passed (17 Core, five native, 15 server). Ten web tests, four preflight tests, two Edge/live Core E2E tests (memory creation, pinning, search and restart persistence), TypeScript, lint, production build and pnpm audit passed. A separate live Core with the real E5 worker retrieved a synthetic English memory from a Spanish query. Windows native UI Automation passed chat, memory creation and restart persistence, labels, themes, resize, refresh, automatic offline/reconnect and Core independence after correcting the memory panel's accessible opening control. Pinned actionlint and Gitleaks source/history scans passed. The owner has authorized local development only; hosted Windows/MSVC and Linux CI for v0.3.0, native remote/mobile, physical LAN/VPN, external inference worker and manual memory behavior remain pending. The [manual checklist](memory-development.md#deferred-manual-acceptance) preserves earlier outstanding tests. No production database was migrated for tests.

## v0.2.0 â€” secure remote connectivity and workers

| Ticket | Issue | Implementation and evidence |
|---|---|---|
| F02-01 | [#16](https://github.com/Xanet2004/xanode/issues/16) | Local loopback unchanged; explicit private TLS listener, short single-use pairing code, local admin approval, hashed scoped device credentials, expiry and persistent revocation; verified trusted/untrusted TLS, role denial and revocation of active SSE |
| F02-02 | [#17](https://github.com/Xanet2004/xanode/issues/17) | Independent desktop/browser, persisted server origin, session-only token, verified HTTPS transport, reconnect from durable SSE snapshots, existing idempotent retry; web and native URL validation tests |
| F02-03 | [#18](https://github.com/Xanet2004/xanode/issues/18) | Opt-in Windows scheduled task and Linux systemd user unit; authenticated loopback shutdown or OS signal; tested clean shutdown, legacy migration and exclusive local SQLite writer; service activation remains manual |
| F02-04 | [#19](https://github.com/Xanet2004/xanode/issues/19) | Authenticated whole-turn inference worker with model capabilities, per-process session, heartbeat lease, bounded sequenced stream and cancellation; real worker executable used with the deterministic provider in TLS integration; expired lease and revoked worker failure tested |
| F02-05 | [#20](https://github.com/Xanet2004/xanode/issues/20) | Concurrent client idempotency, active turn conflict, cursor and retry history retention, worker/client/admin isolation, SSE reconnection and local chat after worker revocation; no NAS required |
| F02-06 | [#21](https://github.com/Xanet2004/xanode/issues/21) | Verified loopback HTTPS synthetic chat and worker; physical LAN/OpenVPN and mobile browser testing remain pending because the owner is away |

Migration 002 adds device metadata and token hashes while preserving the original v0.1.0 database; a legacy database migration test verifies existing conversation IDs and the single-writer rule. No provider engine, database, administration endpoint or paid service is exposed remotely. The approved sovereign Core and provider interface remain unchanged in authority. The pinned Hermes worker and delegation implementations were inspected; independent version-bounded Rust inference messages reuse framing and job-boundary principles. No Hermes runtime, unrestricted tool access or future memory feature is enabled. See [remote setup, API examples and pending manual checklist](remote-development.md) and [remote contract](06-contratos-api.md).

Local verification on the existing official Rust Windows GNU toolchain: 32 Rust tests passed (14 Core, five native, 13 server including real TLS and worker subprocess); ten web unit tests, four preflight tests, two Edge/real Core browser tests passed. Rust workspace release build (including Tauri fallback), rustfmt, Clippy with warnings denied, frontend TypeScript/lint/build and pnpm audit passed. Native Windows UI Automation passed labels, themes, resize, refresh, actual mock chat, persistence across restart, automatic offline/reconnect and closing the UI without stopping Core. The Windows startup script parsed and its required scheduled-task cmdlets are available. TLS loopback samples observed 0.40â€“0.52 ms health RTT and 48â€“58 ms first mock delta (includes deterministic delay; no physical LAN/VPN inference); final sample 0.48 ms and 55.82 ms. No actual real model worker, Linux/MSVC v0.2.0 hosted CI, Android, physical LAN/VPN, mobile browser or installed service verification is claimed. These are deferred checks, documented in the manual checklist; publication requires separate owner approval.

Dependency review: direct new TLS/hash libraries use permissive licenses (axum-server/tower-http MIT, sha2/native-tls/rcgen MIT or Apache-2.0, subtle BSD-3-Clause, rustls Apache-2.0/ISC/MIT, ring Apache-2.0 and ISC). Existing reqwest/ureq/url/directories retain MIT/Apache-2.0; rcgen is test-only. Cargo lockfile updated. Full Rust advisory database and binary redistribution audits remain pending. Pre-existing Tauri fallback retained for local use. All builds, SQLite fixtures and ephemeral certificates remained outside Synology Drive or in temporary test directories. Gitleaks history and source scans, actionlint, and PowerShell startup script syntax passed.

### Published v0.2.0 release

Main was fast-forwarded to `7029b1269de8a67bc49b01cb00a4fb75097ee54f`. [CI run 50649250516](https://github.com/Xanet2004/xanode/actions/runs/50649250516) completed all required jobs successfully: Windows 2025/MSVC, Ubuntu 24.04 and repository-quality. The tag-triggered run `50650484105` also passed. Git integrity and tracked-path checks passed. Issues #16â€“#21 and milestone 3 were closed. The annotated tag was verified remotely against the exact CI candidate, and [v0.2.0](https://github.com/Xanet2004/xanode/releases/tag/v0.2.0) was published as source only. Previous manual physical LAN/VPN, external-model worker, installed-service, mobile browser and native platform checks remain pending by owner agreement. See the [manual checklist](remote-development.md).

## v0.1.0 â€” local chatbot

The approved architecture remains sovereign Rust Core, native egui, React browser and retained Tauri fallback. The owner requested future independently isolated global, assistant, project and story/universe memory scopes. [ADR-025](09-decisiones-riesgos.md) and data, security, module and roadmap documentation define logical isolation by default, explicit grants, original history retention, character/world/event lineage and future NAS archive/caching. Only an internal personal workspace and ordinary text conversation data are implemented now.

| Ticket | Issue | Implementation |
|---|---|---|
| F01-01 | [#10](https://github.com/Xanet2004/xanode/issues/10) | Versioned local SQLite, workspace ownership, stable IDs, durable messages/turn attempts, restart recovery and list removal without physical history deletion |
| F01-02 | [#9](https://github.com/Xanet2004/xanode/issues/9) | Profile configuration, replaceable provider trait, deterministic streaming mock, bounded context/output and offline/timeout/error states |
| F01-03 | [#12](https://github.com/Xanet2004/xanode/issues/12) | Direct OpenAI-compatible Strata HTTP and SSE adapter, real installed model smoke |
| F01-04 | [#11](https://github.com/Xanet2004/xanode/issues/11) | Native Ollama tags/show/chat APIs and NDJSON streaming, profile context and reported capabilities, real installed model smoke |
| F01-05 | [#13](https://github.com/Xanet2004/xanode/issues/13) | Versioned loopback API, client UUID idempotency, scoped history, reconnectable SSE snapshot/deltas, cancellation and retry preserving original user message |
| F01-06 | [#14](https://github.com/Xanet2004/xanode/issues/14) | Working browser/egui chat views, conversation creation/selection/removal, profile selector, paginated history, stop/retry and error state; health retained |
| F01-07 | [#15](https://github.com/Xanet2004/xanode/issues/15) | Bounded recent context without deleting original history, restart, synthetic smoke and measured provider behavior |

Hermes reuse: inspected the pinned v1.0.7 commit `364f6582025d4c9c85690e1030924699f175b02d`, `providers/base.py` (profile metadata), `agent/agent_init_ollama.py` (explicit context cap), `agent/context_compressor.py`, and `persistence/conversation/{sessions,messages}.py` (repository boundaries). Reused the audited interface and capability/context principles through small independent Rust adapters and Core-owned SQLite. Direct Python runtime reuse would add coupling and a second process without solving this text-only protocol task. No upstream source copied, agent loop executed, or new Hermes dependency introduced. Keep ADR-023 isolation and licensing gates for future agent execution.

### Real local provider verification

Used existing local models only, with synthetic greetings, isolated Core databases, loopback and no downloads or personal access. Provider processes started for this test were stopped afterward. The direct HTTP adapters also passed mocked provider contract tests.

| Workload | Result |
|---|---|
| Deterministic mock (five runs, Core restart and cancellation) | First text p50 60.15 ms, p95 74.10 ms; nominal mock delay 40 ms; median total 351.11 ms. Includes loopback/API and fixture delay, excludes real inference and UI paint |
| Existing Ollama model (2.33 GiB installed) | Core stream committed, first text 36.09 s, total 36.30 s, 34 visible characters. Separate direct synthetic request: 78.85 provider tokens/s from Ollama eval counters; advertised streaming, tool and reasoning support, no vision, structured JSON unknown |
| Existing Strata quantized 35B profile | Core stream committed, first text 9.56 s, total 12.15 s, 27 visible characters. Strata engine log samples 2.6â€“4.0 tok/s (not an aggregate output rate); listing did not advertise tool, vision, reasoning or structured JSON flags, so they remain unknown |

The provider times include initialization and model work and are not comparable as a benchmark of engines or models. Only text behavior was exercised; no tool/vision capability was activated. The script [chat-smoke.py](../scripts/chat-smoke.py) reproduces the synthetic requests, restart, cancellation and latency sampling. All real-provider logs, credentials and model files remain outside Git. No GPU/VRAM claim.

Windows MSVC linker was unavailable; the official Build Tools 2022 installer exited with code 1602. The existing MinGW compiler and the official Rust 1.100.1 Windows GNU host toolchain were used for local verification. The default pinned MSVC/Linux CI workflow remains unchanged and cannot be run remotely until the owner authorizes a push. Linux and Android runtime remain unverified.

Local checks: release builds for Core/server, egui and Tauri fallback passed; Rust formatting and strict Clippy for all four crates passed after correcting warnings. All 22 Rust tests passed (ten Core, eight server, four native; Tauri has no unit tests). pnpm typecheck, lint, production build, seven web unit tests and four preflight tests passed; both Edge Playwright tests passed, including actual Core chat persistence across restart. Windows UI Automation of the native executable passed labels, themes, resize, refresh, actual mock chat input and response, restart persistence, recovery and independent Core shutdown. All tests used temporary or in-memory databases. Tauri build verified, graphical runtime not re-exercised.

Preflight, actionlint, Gitleaks history and working-file scans, frozen JavaScript install, pnpm audit and Git integrity checks passed. New Rust dependencies were reviewed through their installed manifests: rusqlite and bundled libsqlite3-sys, async-stream and tokio-util declare MIT; reqwest, async-trait and futures-util declare MIT/Apache-2.0 alternatives. No full Rust advisory database audit was run; license obligations for distributed binaries remain a packaging gate. WSL lists only Docker Desktop; no general-purpose Linux test environment was available. No generated dependency, build, model, database or benchmark log is tracked.

Local implementation commits: `50cf383` (`docs(architecture): define future scoped memory ownership`) and `a705cad` (`feat(chat): implement persistent local chatbot and provider adapters`). The smoke script was subsequently verified again with one deterministic run after tightening pagination and failure exit handling. At that verification point the issues and milestone remained open pending publication and required hosted checks.

### Published release verification

Required [CI run 50643773039](https://github.com/Xanet2004/xanode/actions/runs/50643773039) completed successfully on the exact candidate `7bfe488`: repository-quality (actionlint and Gitleaks), Windows 2025/MSVC and Ubuntu 24.04 (Rust formatting, Clippy, tests and native build, web checks, preflight and Chromium smoke). The tag-triggered run `50644866686` and documentation follow-up run `50644990366` also passed. Git integrity and tracked-path checks passed. Issues #9â€“#15 and milestone 2 were closed. The annotated tag was verified remotely and [v0.1.0](https://github.com/Xanet2004/xanode/releases/tag/v0.1.0) published as a source-only release. The owner explicitly deferred manual acceptance without blocking development or automated release approval.

Pending owner acceptance: start Core and both clients on the home machine; exercise real Strata and Ollama text chat, stop, retry and switch profiles; restart Core and confirm original conversation history; check native GUI/Wayland where available and basic accessibility. Android runtime, full DPI/accessibility, GPU and Linux native GUI remain unverified.

The following sections retain the historical v0.0.1 release evidence.

## F00-01 â€” repository and development environment

The requested name and slug match the existing public GitHub repository, with `main` as its default branch. The owner confirmed public visibility and authorized the first local documentation commit and creation of the v0.0.1 issues. ADR-021 records the change from the original private-repository proposal. The documentation baseline is now present on `origin/main`; none of the foundation implementation commits have been pushed.

| Acceptance criterion | Evidence |
|---|---|
| Confirm the project name and slug | Confirmed from the development request and existing remote name. |
| Public GitHub repository | Confirmed by owner and GitHub repository metadata. |
| First documentation revision | Recorded in the first local commit, `docs: define Xanode architecture and roadmap`. |
| Create issues for the active phase | All five issues created (see below). |
| Maintain `docs/STATUS.md` | Updated with inspection results and outstanding checks. |

Reviewed `AGENTS.md`, `README.md`, this file, the v0.0.1 roadmap, development and quality guidance, and the directly relevant requirements and data-storage rules. No application scaffolding, dependencies, models or services were added. The README and development rules are in English. Existing product and architecture specifications are preserved in their original language, with the affected repository guidance and new technical documentation in English.

Changes in this ticket:

- `.gitignore`: English comments and additional exclusions for SQLite rollback journals, private certificates, pnpm and build artifacts, and Synology metadata. Example environment files and lockfiles remain versionable.
- `.gitattributes`: consistent LF text across Windows and Linux, with CRLF for Windows batch and command scripts.
- `AGENTS.md` and `README.md`: English baseline, public repository policy and consistent Conventional Commits.
- `docs/09-decisiones-riesgos.md`: added ADR-021 covering public repository visibility and commit conventions; corrected existing whitespace findings.
- `docs/07-roadmap.md` and `docs/08-desarrollo-calidad.md`: aligned the repository requirement and Git conventions with ADR-021.

### Phase issues

| Ticket | GitHub issue |
|---|---|
| F00-01 | [#1 Establish the repository and documentation baseline](https://github.com/Xanet2004/xanode/issues/1) |
| F00-02 | [#2 Implement the minimal Rust Core and health server](https://github.com/Xanet2004/xanode/issues/2) |
| F00-03 | [#3 Build the web health client and evaluate Tauri desktop](https://github.com/Xanet2004/xanode/issues/3) |
| F00-04 | [#4 Configure cross-platform CI and development quality checks](https://github.com/Xanet2004/xanode/issues/4) |
| F00-05 | [#5 Record resource preflight and platform smoke tests](https://github.com/Xanet2004/xanode/issues/5) |
| F00-06 | [#6 Evaluate desktop UI frameworks and cross-platform strategy](https://github.com/Xanet2004/xanode/issues/6) |
| F00-07 | [#7 Evaluate Hermes Agent reuse and reassess Xanode architecture](https://github.com/Xanet2004/xanode/issues/7) |
| F00-08 | [#8 Adopt egui desktop client and finalize architecture](https://github.com/Xanet2004/xanode/issues/8) |

### Environment inventory

| Component | Observed result |
|---|---|
| Windows / PowerShell | x64, Windows build 26300 (26H2), PowerShell 7.7.0 |
| Git / ripgrep | Git 2.52.0.windows.1, ripgrep 15.2.0 |
| Git configuration | SHA-1, `core.autocrlf=true`, `core.filemode=false`, `main` upstream configured, global `user.name` and `user.email` present. Configured a repository-local GitHub noreply author email to protect the existing global email. Verify account attribution before publishing. |
| Rust | `rustup`, `rustc` and `cargo` unavailable on PATH and in the default Cargo binary directory. Needed for F00-02. |
| Windows native tools | Visual Studio 18.4.11620.152 detected with MSVC x64 tools, developer shell available, Windows SDK 10.0.26100.0 headers present. Compiler not exercised. |
| Node.js / npm / pnpm | Node v26.14.0 (reported LTS codename Lithium), npm 11.21.3, pnpm 11.25.0. |
| WebView2 | Runtime directory version 159.0.4402.55 present; no desktop build or runtime test yet. |
| Python | Python 3.14.3 runs; the `py` launcher could not be started. Python workers are out of scope. |
| Optional utilities | CMake 4.3.0, Ninja 1.12.0, `winget` and Docker CLI present; `gh` and `corepack` not on PATH. No additional utilities needed for this audit. |
| Linux | `wsl --list --quiet` failed with `Wsl/E_ACCESSDENIED`; no Linux environment was exercised. |

### Synology Drive

The checkout is within a Synology Drive synchronized directory. Git ignore rules control versioning only; they do not prevent the sync client from copying files. Avoid concurrent Git and sync operations against the same working tree and `.git` metadata. Before builds or runtime data are introduced, prefer a development checkout on a non-synchronized local disk, keeping a separately managed code backup. Keep active databases, SQLite sidecars, logs, environments, build outputs, models and other application data in OS-local paths outside synchronized roots; the NAS receives only coherent snapshots and verified objects as specified in the data architecture. The current directory and sync configuration were not moved or changed.

### Checks performed

| Check | Result |
|---|---|
| `git status --short --branch`, `git ls-files`, `git log -1`, `git rev-parse --show-object-format`, selected Git configuration queries | Initial repository state inspected; no committed/tracked files or local branch history. |
| `git fsck --full --no-reflogs` | Passed; Git reported the expected unborn branch and no default references. |
| GitHub repository metadata and issue search | Existing repository found; public visibility, size zero before issue creation. Five active-phase issues created. |
| Tool version commands and Windows SDK / WebView2 inspection | Results recorded above; no installers executed. |
| Local Markdown link inspection | 13 relative links checked; no broken targets. |
| `git check-ignore --no-index` with synthetic paths | Passed: 50 expected exclusions, 14 expected versionable paths, zero mismatches. An initial PowerShell stdin invocation was corrected by passing paths as arguments. |
| `git check-attr text eol` | Passed: LF for Markdown, Rust and TypeScript paths; CRLF for `.bat` and `.cmd`. |
| Common credential and personal-path pattern scan (`rg` / PowerShell) | No credential or actual personal-path matches in the reviewed starter files. This is a limited pattern check. |
| `git diff --cached --check` | Passed after correcting starter Markdown whitespace. |
| `git ls-files --eol` | All 15 staged files are LF in the index and working tree. |
| `git commit -m "docs: define Xanode architecture and roadmap"` | Initial local documentation commit authorized by the owner. The earlier attempt was blocked by automatic permission review before authorization. |
| Build, format, lint and application tests | Not run; no source code or build manifest exists. |

## F00-02 â€” minimal Core and health server

- Rust stable 1.100.1, Cargo 1.100.1, rustfmt and Clippy installed from the official Rust distribution after verifying the installer SHA-256. The pinned toolchain matches the installed stable version; local commands used `+stable` to reuse it without duplicating the installation.
- Cargo workspace with `crates/core` and `crates/server`, lockfile, Tokio/Axum HTTP server, Serde/TOML configuration, OS application directories via `directories`, structured tracing, UUID error request IDs and shared JSON health fixture.
- Both `/health` and `/v1/health` return the minimal status and version. Unknown paths and unsupported methods return normalized JSON errors. Configuration defaults to `127.0.0.1:3210`, resolves OS-local paths, accepts an explicit `XANODE_CONFIG` file and rejects non-loopback or zero-port bindings. Startup errors exclude paths and file contents. Graceful shutdown uses Ctrl+C and Unix termination signals.
- Local generated Rust build artifacts were placed in a temporary directory outside Synology Drive using `CARGO_TARGET_DIR`; no application data or database was created.

| Verification on Windows x64 | Result |
|---|---|
| `cargo +stable fmt --all -- --check` | Passed |
| `cargo +stable clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| `cargo +stable test --workspace` | 10 passed (six Core, four server), including live HTTP, graceful listener shutdown, configuration defaults/errors and startup-log redaction |
| `cargo +stable build --workspace --locked` | Passed |
| Execute the server binary with synthetic config | `/health` and `/v1/health` responded with status `ok` and version `0.0.1`; test process stopped afterward |

F00-02 meets the local implementation and verification criteria. The GitHub issue remains open because the commit has not been pushed. Linux execution and cross-platform CI remain pending. The next ticket is F00-03.

## F00-03 â€” web and desktop health client

- React 19.3.1, TypeScript 5.9.3, Vite 8.4.4 and pnpm 11.25.0 with a committed workspace lockfile. Package scripts ran on pnpm's Node 24.24.0 runtime; both Node 24 and 26 LTS lines are accepted by the project.
- The web and Tauri 2.13.1 desktop clients reuse the same React UI, shared health fixture and typed response validation. The view reports checking, online or offline, displays the Core version, retries on demand and polls with a bounded timeout. English and Spanish messages are available based on the client locale.
- Web servers bind loopback only; the Rust health CORS policy allows the specific local Vite and Tauri origins, GET only, without credentials or wildcard origins. The desktop CSP permits the local health endpoint and has no capabilities or extra native commands. Bundling/installers remain outside this proof of concept.
- The web and Rust builds and package stores were exercised in temporary local directories outside Synology Drive. Only lockfiles and source are versioned. Playwright 1.65.0 was selected instead of the just-published 1.66.1, which triggered pnpm's minimum-release-age policy; the final lockfile passed without age exclusions.

| Verification on Windows x64 | Result |
|---|---|
| `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` | Passed; seven unit tests |
| `pnpm test:e2e` using existing Microsoft Edge and `XANODE_SERVER_BIN` | Passed; two browser tests including actual server start/health/stop and offline recovery. Corrected Node ESM JSON fixture imports before rerunning. |
| `cargo +stable build -p xanode-desktop -p xanode-server` | Passed with installed MSVC, Windows SDK and WebView2 |
| `cargo +stable test --workspace --locked`, `cargo +stable clippy --workspace --all-targets --locked -- -D warnings`, `cargo +stable fmt --all -- --check` | Passed; 11 Rust tests, including the additional CORS allow/deny test |
| Run Tauri executable and inspect its UI | Passed on Windows: offline without Core, online and version 0.0.1 with the real Core running, offline after stopping the server. Confirmed rendered layout and accessible text, then closed the client. |
| Linux environment discovery | WSL lists only a stopped Docker Desktop backend. Docker Engine was not running. No Linux build or desktop runtime test performed. |

F00-03 is implemented and verified on the available Windows platform; Linux native Tauri remains to be verified. The GitHub issue is deliberately open because its commit is local. Continue with F00-04.

## F00-04 â€” CI and quality checks

- `.github/workflows/ci.yml` defines Windows 2025 and Ubuntu 24.04 jobs for frozen pnpm installation, TypeScript, ESLint, web unit tests/build, Rust formatting/Clippy/tests/build, Chromium installation and the live Core browser test. The separate repository-quality job runs actionlint and Gitleaks against history and files, with read-only permissions. Checkout and Node actions are pinned to verified official commit SHAs. Tool releases and Linux scanner SHA-256 sums are pinned.
- Gitleaks 8.30.1 and actionlint 1.7.12 were downloaded from their official release assets, checked against published Windows SHA-256 sums, and run locally. Both passed; no secrets were reported in history or the current files. No scanner license key or SonarQube service is required.
- Added `config.example.toml` and the [development guide](development.md), including Windows/Linux prerequisites and exact setup, build, run and test commands. Both lockfiles are tracked and generated dependency, build and test outputs are ignored.

| Verification | Result |
|---|---|
| actionlint 1.7.12 | Workflow static validation passed |
| `gitleaks git --log-opts=--all --redact=100 --no-banner .`, `gitleaks dir --redact=100 --no-banner .` | Passed; no leaks reported |
| Clean staged export via `git checkout-index --all --prefix=...` outside synchronization | Passed with `pnpm install --frozen-lockfile`, TypeScript, ESLint, seven web tests, web build, Rust fmt, Clippy, 11 Rust tests and workspace build, all with the verified Windows toolchains |
| Live web smoke in the same clean export | Two Playwright tests passed with Edge, including the actual Core lifecycle |
| GitHub Actions Windows/Linux execution | Pending: current changes are local and the owner has prohibited a push. Workflow validation and local checks are verified; hosted CI results remain unavailable. |

F00-04 is implemented and locally verified. Cross-platform hosted CI remains a mandatory milestone gate, so the issue stays open. Proceed with the independent local preflight and final smoke checks in F00-05.

## F00-05 â€” resource preflight and final milestone verification

- `scripts/preflight.mjs` reports the OS/kernel, architecture, RAM, filesystem capacity and available GPU adapter names using built-in Node OS/filesystem APIs, Windows CIM and optional Linux PCI/DRM discovery. Unavailable GPU and disk metrics degrade safely. No NVIDIA-specific tooling or model download is required. `pnpm preflight` prints the report locally; CI also runs the probe. Individual adapter names and current free resource measurements were reported to the owner rather than stored in repository data.
- Windows x64 preflight returned valid RAM and disk readings and detected both integrated and discrete graphics. The probe and four automated tests passed. Linux PCI parsing and missing-probe behavior were tested with synthetic fixtures; the Linux OS and hardware probe itself has not been exercised.
- A fresh staged-source export outside Synology Drive passed the complete available test suite with frozen pnpm dependencies and locked Cargo dependencies. The web production assets and both Rust binaries built successfully. No active databases, models, personal data or build artifacts were introduced into the source checkout.

| Final local check (Windows x64) | Result |
|---|---|
| `pnpm install --frozen-lockfile` and `pnpm preflight` | Passed; resource discovery returned valid readings |
| `pnpm typecheck`, `pnpm lint`, `pnpm build` | Passed; TypeScript, ESLint, Node syntax checks and Vite production build |
| `pnpm test` | 11 passed (seven Vitest tests, four Node preflight tests) |
| `cargo +stable fmt --all -- --check`, `cargo +stable clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| `cargo +stable test --workspace --locked` | 11 passed (six Core, five server) |
| `cargo +stable build --workspace --locked` | Passed; server and Tauri desktop binaries |
| `pnpm test:e2e` using Edge and the actual Core binary | Two passed, zero skipped; both synthetic and actual online/offline transitions |
| Native desktop runtime smoke | Passed in F00-03 on the unchanged UI/server implementation; actual WebView2 showed offline, online/version 0.0.1, then offline |
| `pnpm audit --audit-level high` | Passed; npm reported no known vulnerabilities in the locked JavaScript dependencies |
| actionlint 1.7.12 and Gitleaks 8.30.1 | Passed; no leaks reported in history or working files |
| Tracked file and repository integrity checks | Passed; no forbidden generated/secret artifact paths, no Git integrity errors |

### Platform matrix

| Verification | Windows 11 x64 | Linux x86-64 |
|---|---|---|
| Core build and runtime | Passed locally | Pending |
| Rust automated tests, formatting and Clippy | Passed locally | Pending |
| Web build, lint, typecheck and unit tests | Passed locally | Pending |
| Browser live Core smoke | Passed with Edge locally | Pending |
| Native Tauri build/runtime | Passed with WebView2 locally | Pending (WebKitGTK) |
| Resource preflight | Passed locally | Synthetic PCI parser tested; runtime pending |
| Hosted clean CI | Configured, not executed on these commits | Configured, not executed on these commits |

The local host has no general-purpose WSL Linux distribution available. Its only registered distribution is the stopped Docker Desktop backend, and the engine is unavailable. No Linux distro, container infrastructure or desktop environment was introduced in this milestone. Linux CI is configured for Ubuntu 24.04 with the official Tauri build prerequisites; the browser is the fallback where native desktop support is unavailable.

### v0.0.1 release gate at F00-05 handoff (historical)

| Roadmap exit criterion | Status |
|---|---|
| Clean checkout builds in hosted CI on Windows and Linux | **Pending** â€” workflow implemented and validated; remote `main` still points to the documentation baseline |
| `/health` responds | Passed locally; `/v1/health` also tested |
| Client shows online/offline | Passed in actual web and Tauri runtime tests on Windows |
| No tracked secrets or generated artifacts | Passed; Gitleaks and tracked-path checks |
| Local smoke test documented | Passed; see results above and the [development guide](development.md) |

All foundation tasks are implemented and the available local checks have passed. The milestone remains unreleased until the mandatory hosted CI gate succeeds. F00-02 through F00-05 remain open on GitHub because their commits exist locally only. The release tag `v0.0.1` has not been created. The owner has prohibited pushing these commits, so hosted CI and closing those issues remain pending authorization. No work on v0.1.0 has started.

## F00-06 â€” desktop UI evaluation and cross-platform strategy

The owner extended v0.0.1 with the independent evaluation in [the roadmap](07-roadmap.md). Research source, synthetic fixtures and release benchmark tooling are under `experiments/ui-frameworks`. Official capabilities were reviewed for Tauri, Slint, Iced, egui and GPUI; Tauri and egui were selected for comparable experiments. The 64 principal and 18 supplemental Windows release runs all succeeded. The measured idle-online private memory medians were 160.88 MiB for the Tauri rich study and 46.37 MiB for egui; rich Markdown scrolling measured 278.42 and 59.70 MiB, respectively. See [evaluation](research/ui-framework-evaluation.md), [principal results](research/ui-framework-results.json), [supplement](research/ui-framework-supplement.json) and [proposed ADR-022](research/adr-022-ui-strategy-proposal.md).

The recommendation is to retain the shared React/Tauri and browser frontend, with measured native alternatives considered only where their resource benefit justifies the duplicated UI. The estimated weighted results are 3.75/5 for Tauri and 3.65/5 for egui desktop with React web/mobile. This is a proposed decision, not an accepted ADR. Rust release builds, the shared fixture test, Rust formatter, TypeScript build, two Python summary tests and PowerShell syntax checks passed. The owner requested concluding with the available measurements. Linux/Wayland/Android runtime, GPU/VRAM, independent rich-client visual/assistive review, installed package size, individual clean build durations and long-duration memory behavior remain unverified. Computer-use permission for separate rich visual inspection was unavailable. The production client remains unchanged, and no release/tag/push or future-phase work was performed.

## F00-07 â€” Hermes Agent reuse and architecture reassessment

The owner requested an independent architecture review before v0.1.0. Audited stable Hermes Agent v1.0.7, commit `364f6582025d4c9c85690e1030924699f175b02d`, its source, tests, official documentation, licensing and dependency manifests. Added the research task to the official v0.0.1 roadmap, preserving future milestones. The proposal maps all 34 functional and 16 non-functional requirements, evaluates six reuse strategies, includes three complete architecture proposals, a weighted matrix and sensitivity analysis, a proposed revised roadmap and two ADRs.

| Deliverable | Evidence/status |
|---|---|
| Source, security and license audit | [Hermes evaluation](research/hermes-agent-evaluation.md); unrestricted agent execution disqualified pending verified whole-process isolation and Core authorization |
| Requirements coverage | [All 50 requirements](research/hermes-requirements-coverage.md) |
| Reproducible backend experiment | [Comparison and reproduction](research/backend-architecture-comparison.md); isolated Rust and Python fixture implementations in `experiments/hermes-reassessment`, locked dependencies |
| Measured results | [12 serial Windows runs](research/backend-benchmark-results.json); all passed; Rust fixture 1.71 MiB private idle, Python 44.61 MiB, Python with two actual upstream components 47.14 MiB |
| UI quality | [Reassessment](research/ui-product-quality-review.md), reusing F00-06 measured results; comparable new screenshots unavailable, visual/assistive and platform acceptance remain incomplete |
| Architecture and roadmap | [Decision matrix and migration](research/architecture-reassessment.md), [proposed roadmap](research/proposed-roadmap.md), [ADR-023](research/adr-023-hermes-architecture-proposal.md), [ADR-024](research/adr-024-desktop-strategy-reassessment.md) |

Checks: Rust release build, rustfmt and release Clippy with warnings denied passed. Python syntax parsing and benchmark JSON assertions passed. All nine equivalent-workload runs passed mock streaming, cancellation, allowed echo, denied tool/workspace/history access, and persistence across restart; three runs also verified actual upstream provider profile and skill frontmatter parsing. The remaining three health-only baseline runs passed. Four additional smoke runs passed after strengthening process-tree cleanup; their results are excluded from the primary comparison. The requirement matrix has 34 functional and 16 non-functional rows, and all 13 new research relative links resolve. A limited personal-path/private-key pattern scan found no matches. Python 3.14.3, uv, FastAPI and related pinned libraries were used only in an outside-sync experimental environment. No full Hermes loop, real provider/model, OAuth account, cross-platform runtime, full transitive redistribution audit or simultaneous UI/backend run was verified. No complete Hermes memory cost can be inferred. Free disk was monitored, approximately 16.5 GiB remained after builds. No experiment binaries or credentials were added to Git.

Recommendation: keep the Rust sovereign Core and adopt only pure reusable techniques/components immediately after approval. An optional isolated Hermes Python worker is the conditional target once its OS boundary, enforced broker, licensing and resource requirements pass. The fallback is a Rust Core with independent orchestration and selective reuse. Prefer egui on desktop subject to a product-quality and accessibility gate, keep React for browser and evaluate React/Tauri for Android; retain Tauri desktop as fallback. F00-07 research conclusions are delivered, but screenshot and full-runtime evidence remain outstanding. Issue #7 stays open. Production is unchanged, and the owner must approve the architecture before migration or v0.1.0.

## F00-08 â€” Native desktop and accepted architecture

The owner accepted ADR-023 and conditionally accepted ADR-024. The official architecture, development rules, roadmap, modules, privacy and ADR index record Rust/Axum authority, egui desktop, React browser, React/Tauri Android subject to future device tests, SQLite and replaceable providers. Hermes remains a primary reuse reference and optional isolated worker subject to its future gates. No agent runtime, model, inference, production chat or new database was introduced.

The native package `xanode-desktop` uses eframe/egui 0.37.0 with Glow/OpenGL, AccessKit, clipboard and system fonts. The retained Tauri package is `xanode-desktop-tauri`. The client checks the existing loopback endpoint with a bounded background request (three-second timeout, no redirects/proxy, limited response size); prevents overlapping checks, validates the response, schedules a five-second poll unless minimized and requests repaint on completion. It distinguishes loading, offline, invalid response and online/version. The native viewport has a responsive theme and widgets, light/dark palettes, descriptive labels and keyboard focus. The Core remains a separate process. The visual preview is a separate example reusing the research Markdown fixture and uses only synthetic chat.

### Windows verification

| Check | Result |
|---|---|
| Rust release workspace build, rustfmt, Clippy all targets with warnings denied | Passed on Windows; both native and Tauri fallback built |
| Rust release workspace tests | 15 passed (six Core, five server, four native client); health contract, invalid HTTP/data, network failure/recovery, keyboard activation of theme and refresh |
| React typecheck, lint, production build, seven web tests | Passed |
| Resource preflight and four tests | Passed; Windows x64, 15.6 GiB visible RAM, discrete and integrated GPUs detected without measuring utilization |
| Playwright Edge E2E | Two passed, including real Core lifecycle. Port 4173 was occupied by another process; used the existing allowlisted 5173 port instead of interrupting it |
| Native Windows UI Automation | Actual app passed accessible element labels, theme toggles, resize, refresh, automatic offline/reconnect and closing UI while Core remains online (`scripts/desktop-smoke.ps1`). No screen-reader certification |
| Viewport capture | Online/dark, offline/light resized to 520Ã—500 logical points, and synthetic Markdown/code/input chat captured using egui's own viewport screenshot API. Corrected initial sidebar overlap and narrow clipping, then inspected recaptured output |
| Release resource comparison | Four final serial runs passed; both clients closed normally and Core remained online in each |
| CI syntax and secret scan | actionlint 1.7.12 passed; Gitleaks 8.30.1 passed for Git history and working files. The official cached archives matched the published SHA-256 checksums |

Targeted health-only benchmark on the F00-06 Windows machine: two launches per candidate with the same online Core, five-second sampling after each window is observed. Private memory is the mean of per-run sample means, working sets are summed by associated process IDs (shared pages may repeat), CPU is active delta over the short sample window and can round to zero. The visible-window startup proxy varied across launches and is not time-to-interactive. Both clients are optimized release builds.

| Metric | egui | Tauri fallback |
|---|---:|---:|
| Mean private memory (MiB) | 44.68 | 147.48 |
| Mean summed working set (MiB) | 90.17 | 337.26 |
| Mean sampled idle CPU (percent of one core) | 0.00 | 0.00 |
| Startup to window (ms, two observations) | 209, 34 | 626, 40 |
| Process count | 1 | 7 |

Approximately 69.7% less private memory than the Tauri health client; see [raw runs](research/desktop-health-results.json). The first benchmark attempt collected samples but sometimes failed its normal-window-close check. Refreshed the process handle and separated normal closure from measurement status; all four final runs verified normal closure and independent Core. The prior 82 rich-client results remain the chat workload evidence. No reliable GPU/VRAM, long-duration or unique resident memory measurement is claimed.

Dependency review: `cargo metadata --filter-platform x86_64-pc-windows-msvc --locked --offline` resolved 395 package records, including four local unlicensed workspace crates; all 391 registry packages declared license expressions. The graph includes MPL-2.0 packages, a dual Apache-2.0/GPL option, and the bundled egui font obligations (OFL-1.1 and Ubuntu-font-1.0); preserve applicable notices, attribution and MPL source obligations before distributing binaries. Review actual Linux and packaged dependencies before distribution. The project license remains undecided (ADR-021); no third-party source was copied and no binary redistribution is authorized. The locked JavaScript audit reported no known vulnerabilities; a Rust advisory database audit was unavailable. The new native production dependencies are locked and the Markdown/image libraries are development-only.

Builds and dependencies ran outside Synology Drive; disk usage was monitored and only an old project-owned Cargo debug cache was removed to recover space. Production Core/browser contracts remain unchanged. The owner subsequently approved the screenshots and migration. Linux GUI/Wayland, per-monitor DPI, complete assistive technology and Android remain unverified. Hosted compilation and tests are verified in the final release record below. Android and feature-specific accessibility tests retain their planned milestone.

## Release candidate verification

The owner approved F00-08, native egui migration and publication of v0.0.1. The foundation commits were pushed without force-pushing. GitHub [milestone v0.0.1](https://github.com/Xanet2004/xanode/milestone/1) groups F00-01â€“F00-08. The official exit criteria require clean hosted builds/tests on Windows and Linux, documented local health and native/browser smoke, and no tracked secrets/generated artifacts. The retained Tauri fallback and outstanding Linux GUI/Wayland, accessibility, GPU and Android limitations remain documented.

The [first hosted run](https://github.com/Xanet2004/xanode/actions/runs/50492010753) on `042dbf4` passed repository quality, but both OS debug test suites failed at the keyboard input test because the headless egui context dropped unapplied texture updates. The test now explicitly clears these updates because no renderer is used. Production rendering and health logic are unchanged. Local formatting and the targeted release keyboard test passed on Windows.

The corrected commit `628271a3ecdc2e404b97e6656ed38554ff7b3543` passed [Foundations CI run 2](https://github.com/Xanet2004/xanode/actions/runs/50492663793). The workflow and all three required jobs completed with success.

| Hosted job | Verification |
|---|---|
| Windows 2025 | Rust format, Clippy, 15 Rust tests, workspace debug build, egui release build, TypeScript, lint, seven web tests, four preflight tests, production web build and two Chromium E2E tests passed |
| Ubuntu 24.04 | Same checks and test counts passed; the Linux browser exercised the real Core. Desktop GUI execution was not performed |
| Repository quality | Pinned actionlint and Gitleaks workflow/history/source scans passed |

The release candidate working tree was clean, remote main matched the candidate, Git integrity and tracked-path checks passed, and no existing tag was overwritten. F00-01â€“F00-08 (issues #1â€“#8) were individually confirmed closed and milestone v0.0.1 was closed. The annotated tag points to the exact candidate that passed CI and was pushed without force. [Xanode v0.0.1](https://github.com/Xanet2004/xanode/releases/tag/v0.0.1) was published on 2026-12-20 as a source-only release with no installers or uploaded binary assets. All mandatory foundation exit criteria are satisfied. Linux native GUI/Wayland, full accessibility/DPI, GPU/VRAM, Android and actual Hermes execution remain unverified. Tauri stays available as fallback.

## Decisions and next steps

The approved direction is a modular Rust/Axum Core, native egui desktop, React browser, React/Tauri Android candidate and optional isolated Python/Rust workers, with local SQLite and NAS archive. The initial providers are Strata and Ollama. The Tauri desktop remains a fallback while native Linux GUI acceptance remains outstanding. Hermes execution requires the future ADR-023 isolation and authorization gates.

- The foundation release is complete. Its annotated tag remains fixed at the verified commit; this handoff record follows publication on main. Future pushes and releases require owner approval. Use English Conventional Commits.
- Keep code, build outputs, models and personal data subject to the existing synchronization and storage rules. Inference and optional embeddings run locally under the approved boundaries.
- v0.2.0 is published as recorded above. The owner authorized local v0.3.0 development; hosted CI and publication require subsequent approval. Physical-device acceptance remains pending.

## Handoff template

- Date / version / ticket
- Changes and rationale
- Main files
- Checks and results
- Outstanding OS, hardware or network checks
- New decisions / ADRs
- Risks or debt
- Next ticket and acceptance criteria
