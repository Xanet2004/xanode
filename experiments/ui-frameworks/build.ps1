param([Parameter(Mandatory)][string]$BuildRoot)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'The benchmark build helper currently targets Windows.' }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$BuildRoot = [IO.Path]::GetFullPath($BuildRoot)
if (Test-Path -LiteralPath $BuildRoot) { throw 'Choose a new build directory outside the synchronized checkout.' }
if ($BuildRoot.StartsWith($repo + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Choose a build directory outside the source checkout.' }
New-Item -ItemType Directory -Path $BuildRoot | Out-Null
$baseline = Join-Path $BuildRoot 'baseline'
$study = Join-Path $BuildRoot 'study'
$sourceCommit = '6ca3634'
git clone --no-hardlinks --quiet $repo $baseline
if ($LASTEXITCODE) { exit $LASTEXITCODE }
git -C $baseline checkout --detach $sourceCommit
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Copy-Item -LiteralPath $PSScriptRoot -Destination $study -Recurse
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:CARGO_TARGET_DIR = Join-Path $BuildRoot 'target'
$toolchain = if ((rustc +stable --version) -match '^rustc 1\.100\.1 ') { '+stable' } else { '+1.100.1' }
Push-Location (Join-Path $study 'web')
try {
    pnpm install --frozen-lockfile
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    pnpm build
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
} finally { Pop-Location }
Push-Location $baseline
try {
    pnpm install --frozen-lockfile
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    pnpm build
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $start = [Diagnostics.Stopwatch]::StartNew()
    cargo $toolchain build -p xanode-server -p xanode-desktop --release --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    Write-Host "Baseline and Core release build seconds: $($start.Elapsed.TotalSeconds)"
} finally { Pop-Location }
Push-Location $study
try {
    $start = [Diagnostics.Stopwatch]::StartNew()
    cargo $toolchain build --release --workspace --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    Write-Host "Research workspace release build seconds: $($start.Elapsed.TotalSeconds)"
    cargo $toolchain test -p ui-study-common --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    cargo $toolchain fmt --all -- --check
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
} finally { Pop-Location }
