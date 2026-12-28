# Project mode: linked conversations and coordinated models

Status: proposed for future work. This document does not enable execution or change the current approval rules.

## Owner workflow

The project conversation records the owner's decisions about mechanics, constraints, interfaces, exclusions and acceptance tests in a versioned specification. The lead model proposes a dependency graph, task owners, suggested model profiles and an integration order. The owner can change these before starting work. A simple task may remain in the main conversation.

Starting a substantial task opens a linked chat. Subtasks normally share that thread. Split out a subtask when it needs independent context, a separate profile or a different permission boundary. Each child receives its approved objective, relevant specification revision, allowed files and tools, dependencies, expected output and acceptance tests. It can ask questions or request escalation. Only the Core can grant access.

## Shared state and coordination

- Extend the existing scoped Core graph, event log, checkpoints and receipts. Keep original transcripts and link summaries to their evidence. Record the last event the lead consumed. Feed subsequent decisions, changes, blockers, test results and outstanding questions to the lead before it answers or dispatches work. No always-running coordinator model. Show the last synchronized revision and flag stale data while offline.
- Restrict each reader to its authorized project. Never import another workspace's history or private memory into a project summary. A child suggestion cannot change a shared contract. Surface conflicts to the owner, version accepted decisions and revalidate affected work before continuing.
- Assign profiles per task, including local and approved remote workers. The Core schedules only dependency-ready independent work. Reserve RAM, VRAM and context for active jobs. Queue large models on constrained hardware. Persist progress before unloading or switching a model.
- Require isolated working copies or equivalent conflict-safe staging. Enforce scoped write ownership, serialize shared edits and check base revisions before integration. Pause conflicting work. Keep secrets and existing user edits outside agent changes. Show real diffs, generated artifacts, verification evidence and integration status separately. Never silently commit, revert or publish.
- The task panel links to each thread and shows model, current step, remaining work, blockers, receipts and test results. Support interruption, approval, cancellation, recovery and review from both the main chat and the task view, subject to the same policy.

## Future acceptance scenario

Agree on an API contract in the main thread. Assign a React UI and Spring Boot service to separate profiles. Confirm independent execution when resources permit and sequential execution when only one model fits. Change a field during execution, verify both agents see the new revision, stop conflicting edits, recover after a restart without replaying writes, and require integration checks and owner review. The lead must identify what is proposed, generated, verified and integrated using scoped evidence. Test isolation with an unrelated private conversation. Run all fixtures on disposable projects.
