# Development guide

## Prerequisites

- Git, Rust 1.100.1 with rustfmt and Clippy (the repository pins this toolchain), Node.js 24 or 26 LTS, and pnpm 11.25.0.
- Windows 11: MSVC C++ build tools, Windows SDK and Microsoft Edge WebView2 Runtime.
- Linux: native compiler, pkg-config, WebKitGTK 4.1, OpenSSL, xdo, AppIndicator and librsvg development packages. On Ubuntu 24.04, install the packages below. For other distributions, consult the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libwebkit2gtk-4.1-dev \
  libssl-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev
```

Install Rust with [rustup](https://rust-lang.org/tools/install/) and Node from the [official Node.js distributions](https://nodejs.org/en/download). With Node available, install the pinned pnpm version and check the tools.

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

Avoid concurrent sync and Git operations on one working tree. Keep active databases, cache, logs, models and personal data outside synchronized roots. No real data is created by the foundation server.

## Build and run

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

The default endpoint is `http://127.0.0.1:3210/v1/health`. Opening `/health` is also supported. Both return `{"status":"ok","version":"0.0.1"}`. Stop the Core with Ctrl+C.

To provide an alternate configuration, copy `config.example.toml` to the OS-local Xanode configuration directory (`config.toml`), or set `XANODE_CONFIG` to the absolute path of a configuration file outside the synchronized checkout. The default configuration directory is derived from the OS application directories. The foundation permits loopback bindings only. The client uses the fixed default port for this milestone.

For the browser client, run in a second terminal and open `http://127.0.0.1:5173`.

```text
pnpm dev
```

The production web preview is available at `http://127.0.0.1:4173` with `pnpm preview` after building. Start the desktop proof of concept in a separate terminal after building the web assets.

```text
cargo run -p xanode-desktop --locked
```

The two clients share the same interface. Start and stop the Core to verify the online/offline indicator and Core version. The refresh button requests an immediate check, and the UI also polls periodically. The desktop client is a standalone executable for development testing; installers and automatic service startup are planned for later work.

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
