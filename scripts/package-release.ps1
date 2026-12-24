param(
    [Parameter(Mandatory)][string]$BinaryDir,
    [Parameter(Mandatory)][string]$OutputDir,
    [Parameter(Mandatory)][ValidateSet('windows-x64-msvc','linux-x64','windows-x64-gnu')][string]$Platform
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$version = (Get-Content -LiteralPath (Join-Path $repo 'package.json') -Raw | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid package version.' }
$binary = (Resolve-Path -LiteralPath $BinaryDir).Path
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$output = (Resolve-Path -LiteralPath $OutputDir).Path
$stage = Join-Path $output ('stage-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
$windows = $Platform.StartsWith('windows-')
$suffix = if ($windows) { '.exe' } else { '' }
try {
    foreach ($name in @('xanode-server','xanode-desktop','xanode-worker','xanode-device')) {
        Copy-Item -LiteralPath (Join-Path $binary ($name + $suffix)) -Destination $stage
    }
    $launcher = if ($windows) { 'launch-xanode.cmd' } else { 'launch-xanode.sh' }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $launcher) -Destination $stage
    Set-Content -LiteralPath (Join-Path $stage 'version.txt') -Value $version -Encoding ascii
    Copy-Item -LiteralPath (Join-Path $repo 'docs/installation.md') -Destination (Join-Path $stage 'INSTALL.md')
    Copy-Item -LiteralPath (Join-Path $repo 'config.example.toml') -Destination $stage
    foreach ($document in @('remote-development.md','memory-development.md','synology-storage.md','vision-development.md','tools-development.md','project-development.md','voice-development.md')) { Copy-Item -LiteralPath (Join-Path (Join-Path $repo 'docs') $document) -Destination $stage }
    $deployment = Join-Path $stage 'synology'
    New-Item -ItemType Directory -Path $deployment | Out-Null
    foreach ($file in @('compose.yaml','.env.example','start.sh','init.sh','001-schema.sql','backup.sh','restore.sh','validate.ps1','validate.sh')) { Copy-Item -LiteralPath (Join-Path (Join-Path $repo 'deploy/synology') $file) -Destination $deployment }
    $optionalScripts = Join-Path $stage 'scripts'
    New-Item -ItemType Directory -Path $optionalScripts | Out-Null
    foreach ($file in @('e5-embed.py','requirements-memory.txt','register-core-task.ps1','xanode-core.service.example','vision-smoke.ps1','voice-worker.py','requirements-voice.txt','voice-smoke.py')) { Copy-Item -LiteralPath (Join-Path $PSScriptRoot $file) -Destination $optionalScripts }
    $web = Join-Path $repo 'apps/web/dist'
    if (-not (Test-Path -LiteralPath (Join-Path $web 'index.html'))) { throw 'Production web build is missing.' }
    Copy-Item -LiteralPath $web -Destination (Join-Path $stage 'web') -Recurse
    $name = "xanode-$version-$Platform"
    if ($windows) {
        $archive = Join-Path $output "$name.zip"
        if (Test-Path -LiteralPath $archive) { throw 'Archive already exists.' }
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $archive
    } else {
        $archive = Join-Path $output "$name.tar.gz"
        if (Test-Path -LiteralPath $archive) { throw 'Archive already exists.' }
        foreach ($file in @('xanode-server','xanode-desktop','xanode-worker','xanode-device',$launcher)) { & chmod +x (Join-Path $stage $file); if ($LASTEXITCODE -ne 0) { throw 'Unable to set executable mode.' } }
        & tar -czf $archive -C $stage .
        if ($LASTEXITCODE -ne 0) { throw 'Archive creation failed.' }
    }
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $([IO.Path]::GetFileName($archive))" | Set-Content -LiteralPath "$archive.sha256" -Encoding ascii
    Write-Output "Created $([IO.Path]::GetFileName($archive)) and SHA-256 checksum."
} finally {
    $resolved = (Resolve-Path -LiteralPath $stage).Path
    if ([IO.Path]::GetDirectoryName($resolved) -eq $output -and [IO.Path]::GetFileName($resolved).StartsWith('stage-')) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
