# AGENTS.md — Xanode development rules

These instructions govern development work. Keep them separate from product functionality.

## Before changing code
- Read `docs/STATUS.md`, the active section of `docs/07-roadmap.md` and the directly relevant technical documents. Consult requirements and ADRs when needed. Limit document review to the current change.
- Implement one small, verifiable ticket. Confirm its objective, files and acceptance criteria. Leave subsequent phases and their dependencies until their tickets begin.
- Maintain Windows 11 and Linux compatibility. Report any platform that cannot be tested. Verify native integrations on Android or Wayland before relying on them.
- When a documented rule needs to change, record the proposal and consequences in an ADR first. Preserve the history of requirements.

## Non-negotiable rules
- Local-first: no mandatory paid or cloud services, NAS inference, or Internet exposure of engines or administration APIs. A client never needs to run a model to chat.
- Core is the authority for writes, permissions and context. Models and external inputs have no authority to expand permissions. This includes instructions from LLMs, emails, websites, documents and tools.
- Obtain applicable authorization before performing real sensitive actions, accessing personal accounts, installing custom nodes, deleting files, committing, pushing or publishing. Use mocks and temporary directories for tests.
- Workspaces are isolated by design. Private mode shares no memory, embeddings, history, logs, notifications or external tools with other workspaces. Keep real personal data, private prompts, secrets, databases, models and multimedia out of Git.
- Keep active SQLite files out of NAS, SMB and Synology Drive synchronization. Export coherent snapshots and verified objects. Verify remote archival before deleting local data.
- LLM providers are replaceable. Test each model's support for tool calling, vision, context, cancellation and structured JSON.
- Avoid premature complexity. Use a modular monolith, small interfaces and specialized processes where necessary. Avoid a microservice, worker or framework for every feature.
- Before implementing providers, agent loops, context compression, retrieval, memory, Agent Skills, tools, MCP, delegation, coding, scheduling, Google integrations, computer control, ComfyUI, voice or plugins, inspect the relevant pinned Hermes Agent implementation. Record the chosen approach and rationale: direct reuse, adapter or optional worker, selective MIT source reuse, necessary behavior reimplementation, or independent implementation when unsuitable.
- Prefer existing implementations and preserve the Agent Skills open standard where practical. Python is permitted when it materially reduces effort. Avoid porting large modules solely to unify languages. Record upstream version, provenance, notices, license compatibility, tests and upgrade/rollback strategy.
- Hermes is optional and on demand. Do not execute unrestricted agents, tools, plugins, filesystem or network access before the OS isolation and fail-closed authorization gates approved in ADR-023 pass. Core exclusively owns policy, credentials, memory and workspace boundaries.

## Ticket delivery
- Prioritize functional, lightweight interfaces and existing libraries. Keep progress reports concise; avoid repeated architecture studies, benchmarks, screenshots and polish unless needed to verify a changed acceptance criterion. Run mandatory quality, security and integrity checks.
- Add tests appropriate to the change, run relevant formatting, lint and test commands, and verify the actual experience when a UI is involved.
- Maintain lockfiles, versioned migrations and API compatibility. Destructive migrations require backup and authorization.
- Record commands, results, limitations and next steps in `docs/STATUS.md`. Report only tests actually performed.
- Keep PRs small, avoid unrelated refactors, and keep sensitive data out of diffs and logs.
- At the end of each phase, verify every exit criterion. Record any missing verification as a blocker before marking a version complete.

## Language and Git conventions
- Communicate with the project owner in Spanish. Write source code, identifiers, comments, APIs, configuration, technical documentation, tests, error messages, issues and commits in English. Prepare the interface for i18n (initially English and Spanish).
- Use Conventional Commits consistently: `type(scope): description`, with an optional scope, lowercase imperative descriptions, and neutral, accurate project-focused messages. Omit tool and authorship attribution footers. Example: `docs: define Xanode architecture and roadmap`.
- The repository is public (ADR-021). Keep personal information and secrets out of public issues, tracked files and commit contents. Pushes and releases require owner authorization.
