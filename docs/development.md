# Development guide

## Prerequisites

- Git, Rust 1.100.1 with rustfmt and Clippy (the repository pins this toolchain), Node.js 24 or 26 LTS, and pnpm 11.25.0.
- Windows 11: MSVC C++ build tools and Windows SDK; Microsoft Edge WebView2 Runtime for the retained Tauri fallback.
- Linux: native compiler, pkg-config, Wayland/X11, fontconfig and OpenGL libraries; WebKitGTK and associated libraries for the fallback. On Ubuntu 24.04, use the following packages. For the fallback, consult the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libwebkit2gtk-4.1-dev \
  libssl-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev \
  libxkbcommon-dev libwayland-dev libgl1-mesa-dev libegl1-mesa-dev libfontconfig1-dev
```

Install Rust with [rustup](https://rust-lang.org/tools/install/) and Node from the [official Node.js distributions](https://nodejs.org/en/download). With Node available, install the pinned pnpm version and check the tools.

On Windows, reopen PowerShell after Rust installation or temporarily add the standard rustup executable directory to the current session with `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`.

```text
npm install --global pnpm@11.25.0
rustup toolchain install 1.100.1 --profile minimal --component rustfmt --component clippy
rustc --version
cargo --version
node --version
pnpm --version
```

Use a local development checkout outside cloud or NAS synchronization for dependencies and build outputs. The original source repository can remain where it is. To prepare a separate checkout of the current committed local source, run one of these examples from the repository root, choosing a new destination outside synchronized directories.

```powershell
$developmentPath = Join-Path $env:LOCALAPPDATA 'XanodeDev'
git clone --no-hardlinks . $developmentPath
Set-Location $developmentPath
```

```bash
mkdir -p "$HOME/.local/src"
git clone --no-hardlinks . "$HOME/.local/src/xanode-dev"
cd "$HOME/.local/src/xanode-dev"
```

Avoid concurrent sync and Git operations on one working tree. Keep active databases, cache, logs, models and personal data outside synchronized roots. Use a separate temporary data directory for tests.

## Build and run

### Local chat (v0.1.0)

Run the Core and desktop/browser independently as described below. The default configuration contains a deterministic mock for exercising history, recovery and streaming without a model. To use a real local model, copy `config.example.toml` to the OS-local Xanode configuration directory (or choose it with `XANODE_CONFIG`) and uncomment a profile. Set the actual installed model ID and loopback endpoint. Strata uses its OpenAI-compatible base URL (typically `http://127.0.0.1:8080/v1` for the installed CLI); Ollama uses the server root `http://127.0.0.1:11434`. Start the existing provider separately. Xanode never downloads or starts models. If an endpoint requires authentication, configure an environment variable name in `api_key_env` and set its value privately in the Core process environment.

### Model discovery and generation (v0.3.0)

Ordinary OS-local Core startup now discovers already installed Ollama models at `http://127.0.0.1:11434` and Strata models at `http://127.0.0.1:8080/v1`. Open **Model settings** and choose **Save and discover** to edit the discovery endpoints or enable discovery. **Refresh models** refreshes availability and discovers additional models when enabled. No inference provider is started and no model downloaded automatically. Start the existing Ollama application or `ollama serve` if its API is offline; a separate `ollama run` is unnecessary. The provider may load a selected model on demand.

Newly discovered Ollama profiles with recognizable 4B or 9B model names start at 16,384 context tokens and 4,096 output tokens; Qwen3.5 small profiles start with 8,192 output tokens for thinking. Strata and unclassified models start conservatively at 8,192 context and 2,048 output tokens. These are editable initial values, not runtime ceilings or hardware-capacity estimates. Existing persisted profiles retain their values; use **Model settings** to adjust context, output and supported thinking controls independently. A 32,768 context is an option for small models when their actual context capability and available memory permit it. Large CPU/GPU-offloaded models should keep a lower context and be adjusted explicitly. No model is loaded to determine available capacity.

Core intersects the profile context with reported provider capability, reserves the configured generation budget and the complete system message, and uses conservative UTF-8 byte accounting for the retained conversation and memory excerpts; an exact cross-provider tokenizer is not available. Ollama receives `num_ctx`, `num_predict` and the selected `think` value. Strata receives the OpenAI-compatible `max_tokens`; its server-side model context is configured in Strata itself, and Core limits the supplied history using the configured and advertised context. A paired worker receives the context and output limits, subject to its own local cap. The clients display provider-reported prompt/output totals and separated reasoning/response counts when the provider supplies the reasoning split. Missing counts remain unavailable, including for interrupted streams. Usage is persisted with the assistant message via migration 006. See [Ollama chat API](https://docs.ollama.com/api/chat) and [OpenAI-compatible streaming usage](https://developers.openai.com/api/reference/resources/chat).

Migration 004 stores profiles and discovery settings in the existing local Core database. Stable discovered IDs derive from provider, endpoint and model. Existing configured IDs are imported without replacing stored settings. To import a previous custom TOML file, start v0.3.0 once with its `XANODE_CONFIG` path; future default starts retain those profiles through the local database. Use the local model settings panel for subsequent edits. Explicit config files without a `[discovery]` section preserve deterministic development behavior; add `[discovery] enabled = true` or enable it in the local UI. Local model settings do not expose credentials or grant remote clients authority to edit provider endpoints. HTTP providers remain loopback-only; authenticated remote workers use the existing TLS bridge.

For Ollama models with reasoning capability, select the model default, enabled or disabled, or a supported named value advertised by `/api/show`. Reasoning consumes output tokens too. A model reaching `done_reason=length` produces `output_token_limit` and preserves any visible partial answer; increase the configured output budget or choose an appropriate reasoning setting. The Core observes reasoning progress without storing or displaying private reasoning text. `empty_provider_response`, `invalid_provider_response`, `provider_disconnected`, `provider_timeout`, provider rejection and model unavailability remain distinct. Loading is not inferred from silence or final loading-duration metadata; the UI displays waiting, processing, observed reasoning, streaming and terminal status. Failed message histories expose their safe error code. Core logs failure codes and provider kind without conversation text, credentials or tokens. The exclusive SQLite writer policy intentionally prevents arbitrary external readers; no database lock was established as the cause of the reported model failures.

The Core prepends a concise system message by default. It describes Xanode, the requested model/provider, local history, current memory state/scope and available permissions/tools (none). Optional `system_context = false` and `assistant_role = "..."` in the Core configuration control this behavior. The system prompt counts against the configured context budget and is never persisted as an original user message. The model may still make inaccurate statements; provider text has no authority to alter Core permissions.

For portable binaries and managed Core startup see [installation](installation.md). The optional E5 setup stays in [memory development](memory-development.md).

Core stores `xanode.sqlite` and SQLite journal files in its OS-local application data directory. Use `XANODE_DATA_DIR` only for an explicitly local, absolute test directory outside synchronized/network storage. Do not copy a running database. A single Core owns writes. The conversation manager preserves original text when budgeting context and prevents cross-conversation retrieval. Removing a conversation hides it; coordinated physical purging is later work.

The health endpoint reports the running Core version (0.3.0 in the current local milestone). Run the independent deterministic smoke and latency sample:

```text
python scripts/chat-smoke.py --server /absolute/path/to/xanode-server
```

For a real installed model, add `--provider ollama --endpoint http://127.0.0.1:11434 --model MODEL_ID` or `--provider strata --endpoint http://127.0.0.1:8080/v1 --model MODEL_ID`. The script starts its own Core with a private temporary data directory, verifies two conversations, streaming, cancellation and restart, and reports anonymized timings. The mock's first artificial chunk delay is 40 ms; report actual inference separately.

MSVC is the standard Windows CI toolchain. If unavailable, the Windows GNU Rust 1.100.1 host toolchain with an existing compatible MinGW-w64 compiler can build the local Core, native desktop and Tauri fallback; this alternative was verified in v0.1.0. Keep its build target outside synchronized storage. No change to the standard CI targets is required.

From the local development checkout, install the locked dependencies and build the web production assets. Build the Rust workspace afterward because the Tauri executable embeds the web assets.

```text
pnpm install --frozen-lockfile
pnpm build
cargo build --workspace --locked
```

Start the Core in one terminal.

```text
cargo run -p xanode-server --locked
```

The default endpoint is `http://127.0.0.1:3210/v1/health`. Opening `/health` is also supported. Both return `{"status":"ok","version":"0.1.0"}`. Stop the Core with Ctrl+C.

To provide an alternate configuration, copy `config.example.toml` to the OS-local Xanode configuration directory (`config.toml`), or set `XANODE_CONFIG` to the absolute path of a configuration file outside the synchronized checkout. The default configuration directory is derived from the OS application directories. The foundation permits loopback bindings only. The client uses the fixed default port for this milestone.

For the browser client, run in a second terminal and open `http://127.0.0.1:5173`.

```text
pnpm dev
```

The production web preview is available at `http://127.0.0.1:4173` with `pnpm preview` after building. Start the native desktop in a separate terminal. It does not require the web assets.

```text
cargo run -p xanode-desktop --release --locked
```

Both clients use the same health contract. Start and stop the Core to verify the online/offline indicator and Core version. The native refresh button requests an asynchronous check, and the UI polls every five seconds when visible. Closing the client leaves Core running. The retained Tauri fallback can be started with `cargo run -p xanode-desktop-tauri --locked` after building the web assets. Installers and automatic service startup remain planned for later work.

The separate synthetic chat preview uses the existing F00-06 Markdown fixture. Launch with `cargo run -p xanode-desktop --release --locked --example visual_preview -- chat`. To capture a rendered application viewport, supply an absolute PNG output path after `chat`, `health-dark` or `health-light`. Health previews optionally accept an expected state (`online`, `offline`, `error`).

## Quality checks

Run the local resource preflight from the checkout to report OS, memory, filesystem capacity and available GPU adapter names. It uses standard OS probes, including optional Linux PCI/DRM discovery. GPU discovery is best-effort and does not require NVIDIA tooling or model downloads. The report is printed locally and may indicate unavailable metrics.

```text
node scripts/preflight.mjs
```

```text
pnpm typecheck
pnpm lint
pnpm test
pnpm build
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
```

Browser tests start the web preview and exercise the UI with synthetic responses and a real Core binary. Make sure the development server and Core are stopped before running them. Install Chromium using Playwright (`--with-deps` on Linux) or set `XANODE_BROWSER_CHANNEL=msedge` to use an installed Edge browser on Windows. Set `XANODE_SERVER_BIN` to the absolute path of the built Core executable to enable the real server lifecycle test.

```powershell
pnpm --filter @xanode/web exec playwright install chromium
$env:XANODE_SERVER_BIN = (Resolve-Path target/debug/xanode-server.exe).Path
pnpm test:e2e
```

```bash
pnpm --filter @xanode/web exec playwright install --with-deps chromium
XANODE_SERVER_BIN="$PWD/target/debug/xanode-server" pnpm test:e2e
```

If the binary environment variable is absent, the live test is skipped and the synthetic UI test still runs. For full milestone verification, supply the binary and confirm no tests were skipped. Use Gitleaks 8.30.1 and actionlint 1.7.12 from their official releases with verified checksums to scan the repository and validate `.github/workflows/ci.yml` locally. CI runs both checks and the Windows/Linux build matrix when the revision becomes available remotely.

If the default test preview port 4173 is already allocated, set `XANODE_E2E_PORT=5173` when that port is free. Both ports are already in the Core's explicit loopback development-origin allowlist.

On Windows, run the native UI smoke using Windows PowerShell with the two release binaries and port 3210 free:

```powershell
powershell.exe -NoProfile -File scripts/desktop-smoke.ps1 -DesktopBinary target/release/xanode-desktop.exe -ServerBinary target/release/xanode-server.exe
```

The script opens only the test application, invokes its accessible buttons, resizes the window, starts and stops its own Core and confirms the Core survives closing the client. The release health-only resource comparison reuses the process-tree sampler from F00-06:

```powershell
& experiments/ui-frameworks/benchmark.ps1 -BuildRoot $buildRoot -Output $outputPath -Repetitions 2 -Seconds 5 -Candidates @('health-egui','health-tauri') -OnlyScenarios @('idle-online')
```

Use an outside-sync build root containing the workspace release binaries in `target/release` and an outside-sync output path. The earlier rich UI benchmark remains independent.
