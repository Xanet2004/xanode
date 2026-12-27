# Portable Xanode installation

## Published v0.8.1 portable baseline

Extract the complete package together. Use `launch-xanode.cmd` on Windows or `./launch-xanode.sh` on Linux. Wait for the desktop and Core labels to show 0.8.1. Complete outstanding work first. Legacy unmanaged servers require an explicit stop; a busy managed Core refuses replacement. The schema 016 upgrade preserves v0.7 project tasks and saves verified SQLite snapshots on version change. Keep the existing configuration and avoid opening upgraded storage with a legacy executable.

Select or create a conversation and choose an available profile. Expand **Agent tasks** and **New plan**, enter a title and one text step per line, then save. Expand the pending plan to review its instructions and limits before choosing **Run plan**. The manual editor produces sequential text tasks. Tool-capable models can propose hierarchical plans when a substantial request warrants it. Inspect the graph before starting. External operations still need a scoped one-time approval. **Cancel plan** signals cancellation; wait for its recorded state. Conversation history contains the actual step outputs and approval activity. Opening the same conversation again recovers progress. Interrupted execution after a Core restart remains blocked for review; current software does not replay interrupted operations. Plans are local to the owner and selected workspace.

## Windows 11 x64

1. Download the Windows x64/MSVC archive and its `.sha256` file from the approved release assets. Verify the archive using PowerShell `Get-FileHash <archive.zip> -Algorithm SHA256` and compare the reported hash with the checksum file.
2. Extract into a normal local directory. Run `launch-xanode.cmd` to open the native desktop and start or reuse its compatible local Core. Windows Defender or SmartScreen may show a prompt for an unsigned executable. The portable package does not install a system service.
3. Keep the existing Ollama or Strata server running. Xanode discovers installed local models and can start inference through the provider API without `ollama run`. Use **Refresh models** and **Model settings** to configure endpoints or budgets. No automatic model download occurs.

Rust, Cargo, pnpm and Visual Studio Build Tools are not required to run an MSVC archive. Windows 11 normally includes the required system graphics and UCRT components; if the host reports a missing MSVC runtime, install the official Microsoft Visual C++ x64 Redistributable. The native egui client uses OpenGL, so a supported graphics driver is required.

## Linux x86_64

Verify `sha256sum -c <archive.tar.gz.sha256>`, extract with `tar -xzf <archive.tar.gz>` and run `./launch-xanode.sh`. The hosted build targets Ubuntu 24.04 x86_64 (glibc 2.39 or compatible newer distribution). Install the distribution's OpenGL/EGL, X11/Wayland, xkbcommon, OpenSSL and system font runtime libraries if required. On Ubuntu 24.04 these are normally available through `libgl1`, `libegl1`, `libx11-6`, `libwayland-client0`, `libxkbcommon0`, `libssl3t64`, `libfontconfig1` and `libasound2t64`. No development toolchain is required. Linux native GUI and other distribution runtime compatibility still require actual acceptance.

## Core lifecycle and configuration

The launcher invokes the adjacent native binary with `--start-core`. It verifies the package version, adjacent Core build and running Core identity through `/v1/build`, reuses the matching version, and requests authenticated cooperative shutdown only from an older locally managed Core. Active requests, voice sessions, generation, project and device jobs cause a busy response. Legacy, externally managed or unidentified listeners require explicit operator action. A newer Core is refused. Selecting a remote origin prevents local Core auto-start or replacement. The desktop and web clients display a version mismatch and disable normal chat actions until a matching Core is selected. The Core continues independently when the desktop closes; use Stop local Core for a managed instance or the documented local administrative shutdown mechanism for an externally managed instance. For a managed launch, content-free Core messages are appended to `core-launch.log` in the OS-local Xanode data directory. On Windows this is `%LOCALAPPDATA%/Xanode/data`; on Linux use the OS application data directory (`$XDG_DATA_HOME` or `~/.local/share`). The database and configuration stay outside the application folder. See the startup diagnostic and log if the desktop is offline.

The archive contains the native desktop, Core, inference worker, read-only Device Agent and compiled browser assets. With the default local Core listener and packaged `web` directory, open `http://127.0.0.1:3210/`. For remote access, configure the existing private TLS listener and device pairing. The package does not include model weights, Python or an inference engine. Optional E5 embeddings require separate local configuration. See the repository's [memory setup](memory-development.md), [tools setup](tools-development.md) and [remote setup](remote-development.md).

For v0.4.0, stop any older Core and create a verified SQLite snapshot before starting the new Core against an existing installation. The existing OS-local data directory remains in use, and migrations are applied on startup. The optional network archive is disabled until configured. The bundled `config.example.toml`, `synology` deployment directory and [network archive guide](synology-storage.md) explain how to enable it and recover data.

v0.5.0 adds local image attachments and vision. Follow the [vision guide](vision-development.md) to select a compatible model and configure an optional delegate. On Linux, native file selection requires a supported XDG desktop portal backend and libdbus or Zenity, depending on the desktop environment. Windows uses the native file dialog.

For the first upgrade from a legacy Core (v0.7.0 or earlier), finish active work and stop that Core explicitly before reopening the new package. Future managed upgrades request a safe stop and the new Core creates and verifies a SQLite snapshot in `upgrade-backups` before opening existing storage. The version marker guards against downgrades by lifecycle-aware versions; legacy binaries cannot enforce that marker. Settings remain in the existing configuration, with new compatible defaults applied by the Core. The optional tools, Device Agent, terminal and MCP configuration is documented in [tools-development.md](tools-development.md).

## Packaging workflow

The repository CI builds optimized native Core, worker and desktop executables on Windows/MSVC and Linux x86_64. A manual workflow dispatch additionally generates platform archives and SHA-256 files through `scripts/package-release.ps1` and uploads them as workflow artifacts after the mandatory checks. Download those artifacts for acceptance before attaching the verified archive and checksum to an approved GitHub release. Public binary redistribution remains subject to project licensing and third-party notice review (ADR-021). The GNU platform option is for local packaging tests only. No release is published automatically.

Projects, reviewed coding tasks and text attachments are described in [project development](project-development.md). When launching the portable package, use its own "launch-xanode.cmd" after closing the previous Core and desktop.

Optional voice calls are disabled until configured. Install the pinned speech dependencies and authorized local model files in an isolated Python environment outside synchronized storage, then enable `[voice]` and set `[voice.worker]` paths in the existing Core configuration. See [local voice development](voice-development.md). The package includes the optional worker and requirements; it does not redistribute speech libraries, model/voice weights or personal config. Use Voice settings to select/preview a voice, then Start call and explicitly grant microphone access. Leave Save voice transcript off for ephemeral calls. Use Hang up or Interrupt voice to stop audio. Text chat remains usable when speech assets or devices are unavailable.

## Local v0.8.2 portable acceptance

The Windows GNU candidate is in the local portable folder under the user's local app data. Run the new package directly:

~~~powershell
& "$env:LOCALAPPDATA\XanodePortable\v0.8.2-local\app\launch-xanode.cmd"
~~~

Verify **Desktop 0.8.2** and **Core 0.8.2**. An active lease or authorization may defer an upgrade. Stop unmanaged older processes explicitly. Migration 017 preserves the existing database and plan revisions. Never point older binaries at upgraded storage. Review the verified snapshot before any owner-authorized recovery.

Use New plan in the task panel. Choose attempts, idle and runtime limits. Pause after a step, wait until the state changes, then resume after reconnect or restart. The current model is retained unless an eligible replacement is explicitly chosen. Stop cancels active work. A tool whose result is unknown is blocked for human reconciliation. A pending action still requires fresh approval. Repeated tool rounds and idle inference can block before the plan deadline. Budget meters use actual counts where reported and label missing values. Text-only results cannot prove a file change or a passed test. See the [API contract](06-contratos-api.md) for scoped checks.
