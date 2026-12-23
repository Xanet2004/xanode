# Portable Xanode installation

## Windows 11 x64

1. Download the Windows x64/MSVC archive and its `.sha256` file from the approved release assets. Verify the archive using PowerShell `Get-FileHash <archive.zip> -Algorithm SHA256` and compare the reported hash with the checksum file.
2. Extract into a normal local directory. Run `launch-xanode.cmd` to open the native desktop and start a local Core only if its default loopback address is free. Windows Defender or SmartScreen may show a prompt for an unsigned executable. The portable package does not install a system service.
3. Keep the existing Ollama or Strata server running. Xanode discovers installed local models and can start inference through the provider API without `ollama run`. Use **Refresh models** and **Model settings** to configure endpoints or budgets. No automatic model download occurs.

Rust, Cargo, pnpm and Visual Studio Build Tools are not required to run an MSVC archive. Windows 11 normally includes the required system graphics and UCRT components; if the host reports a missing MSVC runtime, install the official Microsoft Visual C++ x64 Redistributable. The native egui client uses OpenGL, so a supported graphics driver is required.

## Linux x86_64

Verify `sha256sum -c <archive.tar.gz.sha256>`, extract with `tar -xzf <archive.tar.gz>` and run `./launch-xanode.sh`. The hosted build targets Ubuntu 24.04 x86_64 (glibc 2.39 or compatible newer distribution). Install the distribution's OpenGL/EGL, X11/Wayland, xkbcommon, OpenSSL and system font runtime libraries if required. On Ubuntu 24.04 these are normally available through `libgl1`, `libegl1`, `libx11-6`, `libwayland-client0`, `libxkbcommon0`, `libssl3t64`, `libfontconfig1` and `libasound2t64`. No development toolchain is required. Linux native GUI and other distribution runtime compatibility still require actual acceptance.

## Core lifecycle and configuration

The launcher invokes the adjacent native binary with `--start-core`. Existing listeners on the default Core port are reused or left alone. Selecting a remote origin prevents local Core auto-start. The Core continues independently when the desktop closes; start `xanode-server` directly for console diagnostics or stop it through the documented local administrative shutdown mechanism. For a managed launch, content-free Core messages are appended to `core-launch.log` in the OS-local Xanode data directory. On Windows this is `%LOCALAPPDATA%/Xanode/data`; on Linux use the OS application data directory (`$XDG_DATA_HOME` or `~/.local/share`). The database and configuration stay outside the application folder. See the startup log and health endpoint if the desktop is offline.

The archive contains the native desktop, Core, inference worker, read-only Device Agent and compiled browser assets. With the default local Core listener and packaged `web` directory, open `http://127.0.0.1:3210/`. For remote access, configure the existing private TLS listener and device pairing. The package does not include model weights, Python or an inference engine. Optional E5 embeddings require separate local configuration. See the repository's [memory setup](memory-development.md), [tools setup](tools-development.md) and [remote setup](remote-development.md).

For v0.4.0, stop any older Core and create a verified SQLite snapshot before starting the new Core against an existing installation. The existing OS-local data directory remains in use, and migrations are applied on startup. The optional network archive is disabled until configured. The bundled `config.example.toml`, `synology` deployment directory and [network archive guide](synology-storage.md) explain how to enable it and recover data.

v0.5.0 adds local image attachments and vision. Follow the [vision guide](vision-development.md) to select a compatible model and configure an optional delegate. On Linux, native file selection requires a supported XDG desktop portal backend and libdbus or Zenity, depending on the desktop environment. Windows uses the native file dialog.

For v0.8.0 upgrades, stop the older Core first and make a verified SQLite snapshot before launching the new executable. If the previous Core is still listening on port 3210, the desktop will connect to that instance and show its older version. The optional tools, Device Agent, terminal and MCP configuration is documented in [tools-development.md](tools-development.md).

## Packaging workflow

The repository CI builds optimized native Core, worker and desktop executables on Windows/MSVC and Linux x86_64. A manual workflow dispatch additionally generates platform archives and SHA-256 files through `scripts/package-release.ps1` and uploads them as workflow artifacts after the mandatory checks. Download those artifacts for acceptance before attaching the verified archive and checksum to an approved GitHub release. Public binary redistribution remains subject to project licensing and third-party notice review (ADR-021). The GNU platform option is for local packaging tests only. No release is published automatically.

Projects, reviewed coding tasks and text attachments are described in [project development](project-development.md). When launching the portable package, use its own "launch-xanode.cmd" after closing the previous Core and desktop.

Optional voice calls are disabled until configured. Install the pinned speech dependencies and authorized local model files in an isolated Python environment outside synchronized storage, then enable `[voice]` and set `[voice.worker]` paths in the existing Core configuration. See [local voice development](voice-development.md). The package includes the optional worker and requirements; it does not redistribute speech libraries, model/voice weights or personal config. Use Voice settings to select/preview a voice, then Start call and explicitly grant microphone access. Leave Save voice transcript off for ephemeral calls. Use Hang up or Interrupt voice to stop audio. Text chat remains usable when speech assets or devices are unavailable.