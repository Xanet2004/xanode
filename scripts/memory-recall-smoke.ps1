param(
    [Parameter(Mandatory)][string]$ServerBinary,
    [ValidateRange(1024,65535)][int]$Port = 43217
)
$ErrorActionPreference = 'Stop'
$ServerBinary = (Resolve-Path -LiteralPath $ServerBinary).Path
$origin = "http://127.0.0.1:$Port"
$ollama = 'http://127.0.0.1:11434'
$installed = (Invoke-RestMethod "$ollama/api/tags").models.name
$models = @(@('huihui_ai/qwen3.5-abliterated:9b', 'qwen3:4b-instruct') | Where-Object { $_ -in $installed })
if (-not $models) { throw 'Neither existing test model is installed.' }
$listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $Port)
try { $listener.Start() } finally { $listener.Stop() }

$scratch = Join-Path ([IO.Path]::GetTempPath()) ('xanode-memory-smoke-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$config = Join-Path $scratch 'config.toml'
$profiles = for ($index = 0; $index -lt $models.Count; $index++) {
    @"
[[profiles]]
id = "fixture-$index"
label = "Fixture $index"
kind = "ollama"
endpoint = "$ollama"
model = "$($models[$index])"
context_tokens = 4096
max_output_tokens = 512
reasoning = false
"@
}
Set-Content -LiteralPath $config -Value ((@("bind = `"127.0.0.1:$Port`"") + @($profiles)) -join "`n")
$previousConfig = $env:XANODE_CONFIG
$previousData = $env:XANODE_DATA_DIR
$env:XANODE_CONFIG = $config
$env:XANODE_DATA_DIR = $scratch
$server = $null

function Request([string]$Path, [string]$Method = 'GET', $Body = $null) {
    $params = @{ Uri = "$origin/v1/$Path"; Method = $Method; TimeoutSec = 10 }
    if ($null -ne $Body) { $params.ContentType = 'application/json'; $params.Body = ($Body | ConvertTo-Json -Compress) }
    Invoke-RestMethod @params
}

function Start-TestCore {
    $script:server = Start-Process -FilePath $ServerBinary -PassThru -WindowStyle Hidden
    for ($attempt = 0; $attempt -lt 40; $attempt++) {
        if ($script:server.HasExited) { throw 'Test Core exited.' }
        try { if ((Request 'health').status -eq 'ok') { return } } catch { Start-Sleep -Milliseconds 250 }
    }
    throw 'Test Core did not become ready.'
}

function Stop-TestCore {
    if ($null -ne $script:server -and -not $script:server.HasExited) {
        $script:server.Kill()
        $script:server.WaitForExit()
    }
}

function Ask-Age([int]$Index) {
    $profile = "fixture-$Index"
    $conversation = Request 'conversations' 'POST' @{ title = 'Synthetic memory acceptance'; profile_id = $profile }
    $id = [guid]::NewGuid().ToString()
    $null = Request "conversations/$($conversation.id)/turns" 'POST' @{ client_message_id = $id; profile_id = $profile; text = 'How old am I?' }
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Seconds 1
        $turn = Request "turns/$id"
    } while ($turn.status -eq 'partial' -and $deadline.Elapsed.TotalSeconds -lt 180)
    if ($turn.status -ne 'committed') { throw "Test turn failed: $($turn.status) $($turn.error)" }
    $diagnostic = Request "turns/$id/memory"
    [pscustomobject]@{ model = $models[$Index]; answer = $turn.text; decision = $diagnostic.decision; references = @($diagnostic.references) }
}

try {
    Start-TestCore
    $missing = Ask-Age 0
    $missing | ConvertTo-Json -Depth 4 -Compress
    if ($missing.decision -ne 'no_match' -or $missing.references.Count -ne 0) { throw 'Missing-memory diagnostics are incorrect.' }
    $memory = Request 'memory' 'POST' @{ text = 'user has 22 years' }
    Stop-TestCore
    Start-TestCore
    if ((Request 'memory').items[0].id -ne $memory.id) { throw 'Memory did not survive Core restart.' }
    $failed = $missing.answer -notmatch '(?i)\b(do not know|don''t know|unknown|not enough information)\b' -or $missing.answer -match '(?i)\b(you are|you''re|your age is)\s+\d{1,3}\b'
    for ($index = 0; $index -lt $models.Count; $index++) {
        $result = Ask-Age $index
        $result | ConvertTo-Json -Depth 4 -Compress
        if ($result.decision -ne 'searched' -or $result.references.Count -ne 1 -or $result.references[0].id -ne $memory.id -or $result.references[0].version -ne $memory.version) { throw 'Incorrect retrieved memory reference.' }
        if ($result.answer -notmatch '\b22\b' -or $result.answer -match '\b27\b') { $failed = $true }
    }
    if ($failed) { throw 'At least one probabilistic model answer failed the synthetic age expectation.' }
} finally {
    Stop-TestCore
    $env:XANODE_CONFIG = $previousConfig
    $env:XANODE_DATA_DIR = $previousData
}
