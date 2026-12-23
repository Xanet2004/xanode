# Project and coding development

## Project workspace

Create a project workspace in either client. A project has its own existing memory scope and conversations, plus local task plans, owner-recorded decisions and optional appearance preferences. A task edit uses its exact revision. Workspaces of another kind cannot access these endpoints.

The owner configures the project's local root with `[[device_roots]]` in the Core configuration. Set `workspace_id` to the project ID, choose a distinct root ID and absolute directory, and set `writable = true` only when reviewed file changes are needed. Restart the Core after changing its root configuration. A project's root list exposes the device, access mode, Git branch and commit, and bounded `AGENTS.md` contents. Root paths and repository credentials are omitted. Git inspection cannot use linked worktrees, external object stores, configuration includes or symbolic/hard links within the Git metadata. Such repositories report metadata unavailable. The project root and its Git metadata must remain under the owner's control.

`GET /v1/project` uses the selected workspace header and returns root metadata, preferences, tasks and decisions. The local owner API supports project preferences, task creation and revision-bound editing, and recording decisions. Existing remote Device Agent grants remain read-only and separate from local project file access.

## Reuse

The pinned Hermes v1.0.7 source (`364f6582025d4c9c85690e1030924699f175b02d`) provides useful guidance in `agent/coding_context.py` (bounded repository detection and coding posture), `agent/tool_executor.py`, and `tools/terminal_tool.py` (bounded, isolated execution). Retain the existing Rust root capabilities, Core policy, approval broker and storage. No Hermes source or runtime is imported. The local Git integration uses `git2` 0.21.0 (MIT/Apache-2.0) with network transports disabled, backed by libgit2 (GPL-2.0 with linking exception). Its interface is isolated to authorized repository metadata; removal or replacement leaves stored tasks and decisions usable. See the [official Rust bindings](https://github.com/rust-lang/git2-rs) and [libgit2 license](https://github.com/libgit2/libgit2/blob/main/COPYING).
