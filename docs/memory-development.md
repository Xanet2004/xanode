# Selective memory (v0.3.0)

## Use and ownership

Open **Memories** in the React or egui client. Load, add, search, edit, pin, enable, disable or delete the current personal assistant's memories. Explicitly asking `Remember that ...` or `Recuerda que ...` creates a pending candidate after a committed chat turn. Review and approve it before it can enter retrieval. Candidate extraction uses only explicit user text; no model-inferred facts are committed. Common credential phrases are excluded from candidate generation, but the filter cannot identify all sensitive data. Avoid storing secrets in ordinary memories.

Each item has an opaque ID, scope, revision, source and current state. Corrections create revisions and rebuild derived indexes. Duplicate normalized text within a scope resolves to the same item. Deleting a memory removes its revisions, sources, chunks, FTS rows and vector records. Original conversations deliberately remain available, including messages that a memory once referenced. Extractive summaries are conversation-local derived history, never global facts. Local SQLite remains the sole authority, outside NAS and synchronized storage.

The only public scope in this milestone is the existing personal assistant. Schema identity is separate from conversations and supports additional workspace-owned scope kinds; no global/project/story grant or private vault UI is exposed. Core binds scope on the server, and all memory, provenance, index and diagnostic access uses that scope. A client cannot supply an alternate scope ID. Future workspace grants, NAS archive/cache and story features retain their own milestones.

Automatic recall is enabled by default; disable it without deleting memories. Explicit management search remains available. A lightweight bilingual heuristic triggers at most one recall when prior context, preferences or an explicit search is requested. Greetings, ordinary arithmetic and supplied-text transformations skip retrieval. No classifier, extra daemon or model calls are needed for direct turns. Relevant results are bounded by a configurable top-k and byte budget; E5 results must pass the configured similarity threshold. Pinned items receive a small ranking preference only when relevant. Context uses a conservative UTF-8 byte budget, reserves output, preserves the latest user message and optionally includes bounded extractive excerpts from earlier messages. Retrieved memory is clearly delimited as data, and no tools are authorized by its content.

## Optional CPU semantic embeddings

Text retrieval with SQLite FTS5 works without Python or model files. To enable semantic search, use the pinned official [multilingual E5 Small model](https://huggingface.co/intfloat/multilingual-e5-small/tree/614241f622f53c4eeff9890bdc4f31cfecc418b3/onnx) (MIT, 384 dimensions). Install a Python 3.12 virtual environment outside Synology Drive with `python -m venv <local-venv>` and run its Python executable with `-m pip install -r scripts/requirements-memory.txt`. The worker runs on demand, CPU only, one process at a time, and exits after each bounded request. It uses no network clients or model downloads at runtime.

Download these pinned files from the official model repository into a local model directory. Rename the quantized ONNX file to `model.onnx` and create `revision.txt` containing the revision below (plain UTF-8). The tested artifact uses AVX512-VNNI quantization; CPU compatibility beyond the tested Windows host remains pending. If unsupported, leave semantic configuration absent and use FTS. An alternate ONNX artifact requires its own model identity and index version.

| File in upstream `onnx/` | SHA-256 of tested download |
|---|---|
| `model_qint8_avx512_vnni.onnx` | `dd476dd0c2514e9b9be83aeb3853fac0763e0bdf4a71645407587d77c48a2d88` |
| `tokenizer.json` | `0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39` |

Revision: `614241f622f53c4eeff9890bdc4f31cfecc418b3`. Verify SHA-256 with `Get-FileHash` (PowerShell) or `sha256sum` (Linux). Keep model files and the Python environment outside the Git repository. The model worker uses the approved local script, E5 `query:`/`passage:` prefixes, masked mean pooling and L2 normalization. The Core validates shape, finite values and normalization before storing vectors.

Add the following to the existing Core `config.toml` (paths must be absolute; use forward slashes on Windows):

```toml
[memory]
top_k = 5
context_bytes = 1200
summary_bytes = 600
semantic_threshold_percent = 78

[memory.embedding]
python = "/absolute/local/venv/bin/python"
script = "/absolute/trusted/xanode/scripts/e5-embed.py"
model_dir = "/absolute/local/models/e5-small"
```

Use the Windows venv `Scripts/python.exe` path where applicable. Restart Core after editing configuration. Approved memory writes schedule a bounded index batch; **Index next batch** handles existing items or retries. `POST /v1/memory/reindex` with `{"reset":true}` clears only rebuildable vectors and begins the next batch; repeat until `pending` is false. Missing/failed embeddings degrade to FTS without preventing chat. The production vector adapter uses exact cosine over the already scoped SQLite vectors, with a 2,000-item initial per-scope ceiling; the optional sqlite-vec prototype is documented in ADR-026. No vector database process is required.

### Reproducing evaluation

Run the Rust test `cargo test -p xanode-core synthetic_retrieval_corpus -- --nocapture`. With no environment variables it measures the lexical baseline. To exercise the real E5 worker, set `XANODE_TEST_E5_PYTHON`, `XANODE_TEST_E5_SCRIPT`, and `XANODE_TEST_E5_MODEL` to the corresponding absolute paths and repeat. The test uses synthetic English and Spanish facts, labeled recall and direct queries; no personal history or models are added to Git. `scripts/memory-vector-probe.py` independently verifies the optional sqlite-vec partition KNN prototype with `sqlite-vec==0.1.6` installed only in a test environment.

The Core stores content-free per-turn diagnostics (`decision`, `hits`, `context_bytes`, `references`) retrievable through `GET /v1/turns/{id}/memory`. The reference list contains the opaque item ID and exact revision included in the provider context. Open **Memory retrieval (Core)** under a completed response to inspect it. Diagnostics are scoped and contain no memory text or source content. An older stored diagnostic may have a hit count and no references because those revisions were not recorded at the time. See [API contracts](06-contratos-api.md).

Personal age questions in English or Spanish trigger recall, expand to age-related lexical aliases, and filter results to likely user-age facts. Follow-up requests to check memory reuse the most recent eligible user question. This bounded heuristic is not a general natural-language fact classifier; the optional semantic adapter remains available for broader paraphrases. Only active revisions are eligible. Multiple relevant approved records are supplied as data, and the assistant is instructed to report conflicts rather than invent a resolution. A recall with no context references reports its status and instructs the assistant to acknowledge missing evidence. Model compliance remains probabilistic.

Core supplies the selected model and provider, UTC date, personal workspace, enabled memory scope, actual chat permissions, and configured assistant role in the common system message. Memory text is JSON-quoted as untrusted evidence. The model has no direct database, file, or tool access; only Core retrieves memory and records the references. The existing system-context configuration still controls the common identity message.

On Windows, run `scripts/memory-recall-smoke.ps1 -ServerBinary <absolute-path-to-xanode-server.exe>` with Ollama already running and either of the existing Qwen3 4B Instruct or Qwen3.5 9B Abliterated models installed. The script starts a separate Core on port 43217 (overridable), uses only synthetic data and checks actual references, abstention and restart persistence. The deterministic provider adapter tests run with `cargo test -p xanode-server --locked` and require no model.

## Hermes reuse decision

Reviewed pinned Hermes `364f6582025d4c9c85690e1030924699f175b02d` (`agent/memory_provider.py`, `agent/memory_manager.py`, `agent/context_compressor.py`, `agent/memory_context.py`). Adapted the scoped provider binding, deferred sync/recall, failure isolation and bounded compression principles; implemented small Rust-owned SQLite interfaces and an independent Python ONNX adapter. Hermes's full manager couples to agent identities, lifecycle hooks and external providers. Direct execution would duplicate Core's authority and require additional isolation gates. No upstream source copied, agents executed or Hermes runtime dependency added; ADR-023 still governs any future worker integration. Upgrade or rollback by changing the model/version identity and rebuilding derived vectors; original transcripts remain authoritative. See [Hermes upstream](https://github.com/NousResearch/hermes-agent/tree/364f6582025d4c9c85690e1030924699f175b02d/agent).

## Deferred manual acceptance

- [ ] Complete the previous [physical-device acceptance checklist](remote-development.md).
- [ ] With existing Strata/Ollama text models, approve a synthetic fact, ask about it in another conversation, correct it and confirm the correction; disable recall and verify the distinction.
- [ ] Inspect and remove a memory and confirm the original conversation remains accessible after restarting Core.
- [ ] Enable the pinned E5 CPU model on a second platform; verify retrieval, CPU compatibility and that no process remains active after the request.
- [ ] Verify native and mobile browser memory access on the physical LAN/VPN, including revocation and UI accessibility.
