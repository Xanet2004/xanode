# Backend architecture and resource comparison

## Measured Windows experiment

The [raw results](backend-benchmark-results.json) comprise twelve serial runs, three per candidate, from Windows x64 on the study machine described in [F00-06](ui-framework-evaluation.md). Rust 1.100.1 stable release, Axum 0.8.9, rusqlite 0.44 bundled SQLite, Python 3.14.3, FastAPI 0.168.3, Uvicorn 0.58.0 and psutil 7.2.2 were used. The existing release Core at 6ca3634 serves health only. The three other candidates serve identical health, NDJSON simulated chat, cancel, fixture-only echo, denied tool/workspace/history access, and SQLite restart persistence. The third equivalent case loads real pinned Hermes provider metadata and skill parsing, not the agent loop. No real inference, GPU workload, account, agent tools, production UI connection or untrusted code was executed.

Each run launches in a fresh temporary profile, polls health every 25 ms, samples 0.6 seconds of idle, issues 20 health requests, then five eight-token replies at 20 tokens/s and an interrupted turn. Restart verifies persisted conversation counts. Repeated start uses the same profile; OS caches are not flushed. The sampler sums private committed bytes and separately per-process resident working set; the latter can count shared pages more than once. Python includes its launcher/child process. CPU is percent of a logical core over the measured interval; the short interval and timer granularity limit idle comparisons. Results are medians, with min–max ranges for primary metrics.

| Metric | Rust health only | Rust equivalent | Python equivalent | Python + Hermes components |
|---|---:|---:|---:|---:|
| Processes | 1 | 1 | 2 | 2 |
| Idle private MiB | 2.48 (2.47–2.50) | 1.71 (1.68–1.76) | 44.61 (43.89–45.11) | 47.14 (46.77–47.24) |
| Idle summed WS MiB | 10.26 | 6.72 | 58.54 | 61.89 |
| First launch ms | 525.64 (524.64–539.50) | 545.27 (530.90–825.16) | 2595 (2565.85–3632.16) | 3137.25 (3088.55–3597.93) |
| Repeat launch ms | 512.23 | 522.01 | 2586.10 | 3602.29 |
| Health median ms | 1.63 | 1.92 | 2.63 | 2.64 |
| First token median ms | — | 2.10 (2.03–2.21) | 3.93 (3.19–21.78) | 3.44 (3.30–4.20) |
| Stream median ms | — | 510.99 | 512.25 | 515.36 |
| Idle CPU % | 0 | 0 | 0 | 0 |
| Request CPU % | 31.15 | 1.71 | 8.92 | 7.89 |
| Post-work private MiB | 2.67 | 1.81 | 47.98 | 52.56 |
| Post-work summed WS MiB | 10.37 | 7.03 | 62.70 | 67.73 |
| Policy/cancel/restart checks | — | 3/3 | 3/3 | 3/3 |

Baseline request CPU has a much shorter denominator (health only); compare only the equivalent three. Rust saves approximately 43 MiB private compared with minimal FastAPI and 45 MiB compared with narrow Hermes imports. The equivalent Rust service has fewer initialized components than production health, so its smaller memory result does not imply that added features reduce memory. The Python services were run without reload or multiple Uvicorn workers. The release executables were 1,753,088 bytes (foundation server) and 3,220,992 bytes (equivalent Rust). The shared experimental Python environment has 16 pinned Python packages and 563 files totaling 12,694,508 logical bytes in site-packages, excluding the Python interpreter, standard library and upstream clone. This is not a physical allocation or installed application size. Full Hermes standalone and service integration must await verified isolation; their resource and complete dependency costs remain unknown. No GPU/VRAM, long-duration/background growth, unique physical resident memory, p95 end-to-end UI latency or Linux/Android runtime claim is made.

### Combined estimates

Adding measured private-byte medians from separate studies gives illustrative steady idle budgets without model, GPU or shared-page assumptions: existing health Core + rich egui 48.85 MiB, + rich Tauri 163.36 MiB. Equivalent Rust + egui 48.08 MiB, Python + egui 90.98 MiB, Python with two Hermes imports + egui 93.51 MiB. Rust plus narrow Python worker plus egui would be about 95.22 MiB with both fixtures resident. Tauri counterparts are 162.59, 205.49, 208.02 and 209.73 MiB respectively. These are arithmetic estimates from separate runs, not simultaneous process trees or full production architecture. An unloaded optional worker would avoid its resident cost. No complete Hermes runtime figure can be inferred.

## Workload-specific language comparison

| Workload | Rust | Python/Hermes |
|---|---|---|
| HTTP/SSE/WebSocket | Axum mature async, low resident footprint; explicit typed contracts | FastAPI async convenient, measured health and first token also fast |
| Agent orchestration and scheduling | More custom state-machine/adapter code | Hermes loop, delegation and cron can reduce implementation effort; dynamic behavior and broad initialization require containment |
| Database | SQLite bundled and typed access; ownership/transaction rules explicit | Python SQLite and Hermes repositories convenient; migration and Core authority still necessary |
| Inference/embeddings | Native/GPU providers outside Core; Rust orchestration does not speed model kernels inherently | Same local native/GPU engines; no need to run LLM inside Python |
| Audio, media and file processing | Efficient native integration, streaming and OS paths | Broad ecosystem and worker libraries; native kernels already do heavy work |
| Tools/OS integration/background | Low resident always-on Core, clear typed policy, portable interfaces | Rapid integration of existing skills, but host tool permissions and isolation mandatory |

No evidence justifies PyO3 or Maturin. Revisit only for a profiled hot path where an isolated native extension is demonstrably better than existing libraries.

## Six reuse strategies

| Option | Delivery and reuse | Runtime, security and maintenance |
|---|---|---|
| A Rust independent | Keep Core and implement orchestration, reusing protocol libraries and individual ideas | Lowest measured fixture cost; maximum custom agent work, strongest control over dependencies; no Hermes execution risk |
| B Rust + external Hermes | Keep authoritative Core and add optional pinned Python worker through bounded API | One extra process tree when active; actual Hermes cost unknown; strong boundary possible only with OS isolation and broker, independent deploy/test |
| C Python wraps Hermes | Replace Core with FastAPI, compose upstream agent and repositories | Fewer language boundaries but internal coupling; measured Python fixture cost, full cost unknown; sharing a process with unrestricted Hermes fails gate |
| D Python selective source | Sovereign FastAPI Core plus small audited components or separate worker | Less startup coupling than full Hermes, significant reimplementation and license/provenance maintenance; migration of existing server |
| E full fork | Fastest access to broad upstream behavior initially | Large dependency/update and security merge burden, high lock-in; unrestricted stock tools fail gate and UI/product still needs work |
| F Rust with selective pure reuse | Keep Core, adopt documented provider or skill schemas and testable pure helper behavior; defer worker | No additional permanent runtime, limits upstream coupling; less agent-loop reuse than B, ideal interim/fallback |

Estimated engineering effort (one developer, person-days, excluding inference/voice tuning, platform access and acceptance testing beyond listed work). These are planning estimates inferred from source coverage, not measured development time.

| Work package | Independent implementation | Adapt existing Hermes behavior behind broker |
|---|---:|---:|
| Provider profiles, streaming/cancel and errors | 8–15 | 5–10 |
| Context compression, session/retrieval adapters | 10–20 | 6–14 |
| Agent loop, schemas, delegation, skill/MCP integration | 25–45 | 12–25 |
| Scheduler and selected integrations (Google/ComfyUI) | 16–30 | 9–18 |
| Worker containment, broker and adversarial tests | 0 extra for Hermes; normal Core policy still required | 12–25 extra |
| Upstream update/compatibility handling | 0 extra | 3–7 initial |
| Total of these packages | 59–110 | 47–99 |

Midpoint planning estimate: roughly 12 person-days saved initially after additional isolation/maintenance work, with substantial uncertainty (ranges overlap). Longer-term reuse could save more if upstream interfaces remain stable; integration risk could erase savings. Privacy/workspaces, resource scheduling, storage, UI, device pairing, voice experience and product verification remain significant in every option. A Python Core rewrite may add 5–10 days for feature parity and CI/tooling before any Hermes savings; full fork maintenance is not bounded by the initial estimate. Avoid a percentage without time-tracking evidence.

## Reproduce

Use Python 3.14, uv, the Rust toolchain from the project, Git, and OS prerequisites. On Windows run from PowerShell in a scratch directory outside synchronized storage; use analogous temporary directory and executable paths on Linux (not exercised).

```powershell
$source = (Get-Location).Path
$study = Join-Path ([System.IO.Path]::GetTempPath()) "xanode-hermes-study"
New-Item -ItemType Directory -Force $study | Out-Null
Copy-Item -Recurse "$source/experiments/hermes-reassessment" "$study/experiment"
git clone --branch v1.0.7 --depth 1 https://github.com/NousResearch/hermes-agent.git "$study/hermes"
git -C "$study/hermes" rev-parse HEAD
# Expected: 364f6582025d4c9c85690e1030924699f175b02d
git clone --no-hardlinks "$source" "$study/baseline"
git -C "$study/baseline" checkout --detach 6ca3634
uv venv --python 3.14 "$study/venv"
$python = "$study/venv/Scripts/python.exe"
uv pip sync --python $python "$study/experiment/requirements.txt"
$env:CARGO_TARGET_DIR = "$study/target"
$env:PATH = "$env:USERPROFILE/.cargo/bin;$env:PATH"
cargo +stable build --release --locked --manifest-path "$study/baseline/Cargo.toml" -p xanode-server
cargo +stable fmt --manifest-path "$study/experiment/rust/Cargo.toml" --check
cargo +stable build --release --locked --manifest-path "$study/experiment/rust/Cargo.toml"
& $python -B "$study/experiment/benchmark.py" --baseline "$study/target/release/xanode-server.exe" --rust "$study/target/release/xanode-backend-study.exe" --hermes "$study/hermes" --output "$study/results.json" --repetitions 3
```

The study asserts successful streaming, echo, cancellation, denials, skill metadata and persisted history. It demonstrates an API available to clients, not a React/egui integration test. The fixture uses a single authorized workspace string and loopback, without real identity or durable idempotency; callers must use distinct turn IDs. It is not a production permission boundary. The complete runtime must be exercised separately in a verified boundary with deterministic mock inference first. Use a fresh scratch directory per study and remove only owned experiment outputs after verifying paths.
