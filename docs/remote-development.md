# Remote connectivity and inference workers (v0.2.0)

## Local-first setup

The default Core still binds `127.0.0.1:3210`, preserving the existing local clients and database. Desktop, browser and Core are independent processes. A second listener is opt-in and accepts TLS only on a specific loopback, RFC 1918, carrier-grade NAT or IPv6 unique-local address. Do not expose either listener, provider engines or SQLite through router forwarding. Use an existing authenticated private network or OpenVPN. The remote URL must match the certificate subject alternative name, including any IP address used by clients. Use a certificate issued by a CA already trusted by the clients, or a privately administered CA whose trust is established separately. Keep the private key, configuration, tokens and data outside synchronized storage with owner-only access. Never disable certificate validation.

Extend the existing local `config.toml` (keep existing model profiles):

```toml
[remote]
bind = "192.168.1.10:3443"
origin = "https://xanode.home.example:3443"
cert_file = "/absolute/local/path/core-cert.pem"
key_file = "/absolute/local/path/core-key.pem"
# Optional: serve the production React client at the same HTTPS origin.
web_root = "/absolute/local/path/web/dist"
```

On Windows, use absolute paths with forward slashes or TOML literal strings. Replace example addresses and hostname with the actual LAN/VPN address and DNS record. Set `XANODE_ADMIN_TOKEN` in the Core process environment using at least 32 cryptographically random bytes encoded as hex. Generate and store it privately, for example use PowerShell `[Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))` or Linux `openssl rand -hex 32`. Remote configuration fails closed without an admin token or valid certificate. The single Core process retains its exclusive database lock. Run `cargo run --locked -p xanode-server` and `cargo run --locked -p xanode-desktop`; build the web client with `pnpm build`.

## Device enrollment

The administration API exists only on the local loopback listener and requires its separate admin bearer token. No worker/client token grants administration. A code is valid for five minutes and at most five guesses; it is consumed after successful submission. Pending enrollment expires after another five minutes, and approval is required before one-time token issuance. Device tokens expire after 24 hours, are stored as SHA-256 digests, and can be revoked before expiry. Tokens are transmitted only in authorization headers over HTTPS. The clients retain tokens in memory for the session; server origins persist. Obtain a fresh token after expiry or application restart if the token is not available in a private credential store.

The following examples use PowerShell 7 or later with variables already set from private prompts. On Linux, equivalent HTTP requests may be made with `curl` using environment variables and JSON bodies. Avoid putting real tokens into shell history or logs.

```powershell
$adminHeaders = @{ Authorization = "Bearer $env:XANODE_ADMIN_TOKEN" }
$local = 'http://127.0.0.1:3210/v1'
$remote = 'https://xanode.home.example:3443/v1'
$code = Invoke-RestMethod -Method Post "$local/pair/start" -Headers $adminHeaders -ContentType 'application/json' -Body '{"scope":"client"}'
# On the client, submit the code received privately from the administrator.
$pending = Invoke-RestMethod -Method Post "$remote/pair/finish" -ContentType 'application/json' -Body (@{code=$code.code;label='My device'} | ConvertTo-Json)
# On the Core host, inspect pending enrollment and approve the intended ID.
Invoke-RestMethod "$local/pair/pending" -Headers $adminHeaders
Invoke-RestMethod -Method Post "$local/pair/$($pending.id)/approve" -Headers $adminHeaders
# On the client, claim the approved token and copy it privately into the client connection panel.
$session = Invoke-RestMethod -Method Post "$remote/pair/$($pending.id)/claim" -ContentType 'application/json' -Body (@{claim_token=$pending.claim_token} | ConvertTo-Json)
# On the Core host, inspect or revoke by device ID.
Invoke-RestMethod "$local/devices" -Headers $adminHeaders
Invoke-RestMethod -Method Post "$local/devices/$($session.device.id)/revoke" -Headers $adminHeaders
```

Open the native client's Server connection panel or the browser connection form; enter the HTTPS origin (without `/v1`) and the device token. The production web build can be served by Core at that same origin. On lost connectivity clients reload the current conversation and resume from a durable turn snapshot; retries preserve the client message ID during the session. A revoked or expired token must be replaced. Mobile browser text is experimental; background streaming and Android native runtime require separate device acceptance.

## Optional start at sign-in

Use the release server executable stored outside synced directories. Neither option is installed automatically.

- Windows: run `pwsh -File scripts/register-core-task.ps1 -ServerBinary <absolute-executable-path> -Install`. The task uses the current user's interactive session, limited privileges and ignores duplicate starts. `Start-ScheduledTask -TaskName 'Xanode Core'` starts it. For clean shutdown, call `POST /v1/admin/shutdown` on loopback with the admin token; when the task has exited, start it again. Obtain the admin token from a private user environment configuration for remote access. Disable the task using Task Scheduler before preventing future sign-in launches.
- Linux: install the executable into `~/.local/bin/xanode-server`, copy `scripts/xanode-core.service.example` into `~/.config/systemd/user/xanode-core.service`, and create the optional `~/.config/xanode/core.env` mode 0600 for environment configuration. Adapt `ExecStart` if required. Run `systemctl --user daemon-reload` and `systemctl --user enable --now xanode-core.service`. Use `systemctl --user restart xanode-core.service` or `systemctl --user disable --now xanode-core.service`. SIGTERM triggers clean Core shutdown.

These are user service configurations. They need no elevated system service, router rule or unattended system setup. Scheduled task and systemd activation require owner/manual platform acceptance.

## Inference worker

Pair the worker with `scope = "worker"` using the enrollment flow. The Core administrator explicitly maps a model profile to its approved device ID and local worker profile. The worker's separate local `config.toml` contains the real loopback provider endpoint and credentials. Example Core-side profile (place before `[remote]`):

```toml
[[profiles]]
id = "worker-mock"
label = "Worker mock"
kind = "mock"
model = "fixture"
context_tokens = 4096
max_output_tokens = 256
worker_id = "00000000-0000-0000-0000-000000000000"
worker_profile = "mock"
```

Replace the placeholder by the issued worker device ID and keep at least one local profile. Restart Core after configuration changes. On the worker machine set `XANODE_CORE_URL` to the verified HTTPS origin, `XANODE_WORKER_TOKEN` to the worker token, and optionally `XANODE_CONFIG` to its provider configuration. `XANODE_CA_FILE` may point to a privately trusted CA PEM for that worker process. Run `cargo run --locked -p xanode-server --bin xanode-worker`. Worker polling and heartbeat use authenticated HTTPS, no proxy and no redirects. A worker receives the bounded whole-turn context for its assigned job, so pair only machines authorized for the conversation. The worker has no history, admin, credentials or tools API; Core is the only database writer and commits terminal results. The worker advertises its model capabilities, receives one job at a time, and posts bounded sequenced deltas. Each process has a separate session UUID; use one paired device token per worker process. Revocation, cancellation, process replacement, heartbeat expiry or the bounded job deadline releases the job; disconnected work fails without disabling local profiles. No model is downloaded and no tensor-parallel compute is attempted.

Hermes reuse decision: inspected pinned `364f6582025d4c9c85690e1030924699f175b02d` (`agent/managed_worker.py` bounded bootstrap/result framing and `tools/delegate_task_tool.py` task restrictions) and the existing [F00-07 register](research/hermes-agent-evaluation.md). Adapted the boundary and result-validation concepts in an independent Rust text worker using the existing provider interface. No upstream source copied, Python runtime launched or Hermes agent tools enabled. Any future Hermes adapter must still satisfy ADR-023 OS isolation, authorization and provenance gates. See upstream [managed worker](https://github.com/NousResearch/hermes-agent/blob/364f6582025d4c9c85690e1030924699f175b02d/agent/managed_worker.py) and [delegation schema](https://github.com/NousResearch/hermes-agent/blob/364f6582025d4c9c85690e1030924699f175b02d/tools/delegate_task_tool.py).

## Manual acceptance checklist

- [ ] v0.1.0: verify existing local Strata/Ollama, native and web send/stop/retry, persisted history after restart.
- [ ] Configure trusted LAN/VPN TLS and confirm invalid certificates fail; verify no listener or engines exposed publicly.
- [ ] Pair native desktop and mobile/browser on another physical device, approve locally, send/stream, switch conversations and retry after network interruption.
- [ ] Revoke device during a turn and reconnect using a new enrollment; confirm old token and worker-scope token are denied.
- [ ] Start and cleanly restart Windows scheduled task and Linux user service; confirm one Core and preserved history.
- [ ] Connect an approved external inference worker, stream a whole turn, interrupt network and confirm local chat still works. Record RTT and time to first text separately for LAN and OpenVPN.
- [ ] Linux native GUI/Wayland, mobile browser touch/keyboard and future Android native acceptance remain platform-specific pending checks.

The owner is away; these manual steps are pending and should be recorded with actual device and network results when available.
