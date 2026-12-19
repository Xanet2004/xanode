param(
    [Parameter(Mandatory)][string]$BuildRoot,
    [Parameter(Mandatory)][string]$Output,
    [ValidateRange(1,10)][int]$Repetitions = 2,
    [ValidateRange(2,120)][int]$Seconds = 4,
    [ValidateRange(10,600)][int]$ExtendedSeconds = 30,
    [string[]]$Candidates = @('baseline','tauri','egui'),
    [string[]]$OnlyScenarios = @()
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This process-tree sampler requires Windows PowerShell 7 or later.' }
$BuildRoot = (Resolve-Path -LiteralPath $BuildRoot).Path
$bin = Join-Path $BuildRoot 'target/release'
$core = Join-Path $bin 'xanode-server.exe'
$executables = @{ baseline = 'xanode-desktop.exe'; tauri = 'ui-study-tauri.exe'; egui = 'ui-study-egui.exe'; 'health-egui' = 'xanode-desktop.exe'; 'health-tauri' = 'xanode-desktop-tauri.exe' }
$sandbox = Join-Path $BuildRoot ('runs-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $sandbox | Out-Null
$config = Join-Path $sandbox 'core.toml'
Set-Content -LiteralPath $config -Value 'bind = "127.0.0.1:3210"' -Encoding utf8
if (Get-NetTCPConnection -LocalPort 3210 -State Listen -ErrorAction SilentlyContinue) { throw 'Port 3210 is already occupied. Stop the existing Core before running the isolated study.' }

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class StudyWindow {
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hWnd, int command);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
}
'@

function Get-TreeSample([int]$RootId, [string]$Profile) {
    $nodes = @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name)
    $ids = [System.Collections.Generic.HashSet[int]]::new()
    $null = $ids.Add($RootId)
    # A fresh WebView2 data folder identifies this run's browser broker even if reparented.
    if ($Profile) {
        foreach ($broker in (Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" -Property ProcessId,CommandLine)) {
            if ($broker.CommandLine -and $broker.CommandLine.Contains($Profile, [StringComparison]::OrdinalIgnoreCase)) { $null = $ids.Add([int]$broker.ProcessId) }
        }
    }
    do {
        $changed = $false
        foreach ($record in $nodes) {
            if ($ids.Contains([int]$record.ParentProcessId) -and $ids.Add([int]$record.ProcessId)) { $changed = $true }
        }
    } while ($changed)
    $processes = @(Get-Process -Id @($ids) -ErrorAction SilentlyContinue)
    $cpu = @{}
    foreach ($process in $processes) { $cpu[[string]$process.Id] = [double]$process.CPU }
    [pscustomobject]@{
        processes = $processes.Count
        privateMiB = [math]::Round((($processes | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB), 2)
        summedWorkingSetMiB = [math]::Round((($processes | Measure-Object WorkingSet64 -Sum).Sum / 1MB), 2)
        cpu = $cpu
    }
}

function Stop-OwnedProcess($Process) {
    if ($null -ne $Process -and -not $Process.HasExited) {
        if ($Process.MainWindowHandle -ne 0) { $null = $Process.CloseMainWindow(); $null = $Process.WaitForExit(2000) }
        if (-not $Process.HasExited) { $Process.Kill(); $Process.WaitForExit() }
    }
}

$scenarios = @(
    @{id='startup';mode='idle';count=0;rate=0;rich=$false;online=$true},
    @{id='idle-online';mode='idle';count=100;rate=0;rich=$false;online=$true},
    @{id='idle-offline';mode='idle';count=100;rate=0;rich=$false;online=$false},
    @{id='messages-100';mode='scroll';count=100;rate=0;rich=$false;online=$true},
    @{id='messages-1000';mode='scroll';count=1000;rate=0;rich=$false;online=$true},
    @{id='messages-10000';mode='scroll';count=10000;rate=0;rich=$false;online=$true},
    @{id='stream-20';mode='idle';count=100;rate=20;rich=$false;online=$true},
    @{id='stream-50';mode='idle';count=100;rate=50;rich=$false;online=$true},
    @{id='stream-100';mode='idle';count=100;rate=100;rich=$false;online=$true},
    @{id='markdown';mode='scroll';count=1000;rate=0;rich=$true;online=$true},
    @{id='minimized';mode='idle';count=100;rate=0;rich=$false;online=$true;extended=$true;minimize=$true},
    @{id='background-hidden';mode='idle';count=100;rate=0;rich=$false;online=$true;extended=$true;hide=$true},
    @{id='switch';mode='switch';count=10000;rate=0;rich=$false;online=$true;extended=$true},
    @{id='clear';mode='clear';count=10000;rate=0;rich=$false;online=$true;extended=$true},
    @{id='resize-stream';mode='resize';count=1000;rate=100;rich=$true;online=$true;resize=$true}
)

$runs = [System.Collections.Generic.List[object]]::new()
$report = [ordered]@{ schemaVersion=1; os='Windows'; kernel=[Environment]::OSVersion.Version.ToString(); logicalProcessors=[Environment]::ProcessorCount; repetitions=$Repetitions; seconds=$Seconds; extendedSeconds=$ExtendedSeconds; gpuMemory='unavailable'; installedSize='unavailable (no installer built)'; runs=$runs }
foreach ($candidate in $Candidates) {
    if (-not $executables.ContainsKey($candidate)) { throw "Unknown candidate: $candidate" }
    $exe = Join-Path $bin $executables[$candidate]
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { Write-Warning "Skipping missing release executable: $candidate"; continue }
    $healthOnly = $candidate -in @('baseline','health-egui','health-tauri')
    $native = $candidate -in @('egui','health-egui')
    $profile = if (-not $native) { Join-Path $sandbox "$candidate-profile" } else { '' }
    foreach ($scenario in $scenarios) {
        if ($OnlyScenarios.Count -and $scenario.id -notin $OnlyScenarios) { continue }
        if ($healthOnly -and $scenario.id -notin @('startup','idle-online','idle-offline','minimized','background-hidden')) { continue }
        for ($rep=1; $rep -le $Repetitions; $rep++) {
            if (-not $native) {
                $profile = if ($scenario.id -eq 'startup' -and $rep -gt 2) { Join-Path $sandbox "$candidate-profile-pair-$([math]::Ceiling($rep/2))" } else { Join-Path $sandbox "$candidate-profile" }
            }
            $server = $null; $app = $null
            $timer = [Diagnostics.Stopwatch]::StartNew(); $marker = Join-Path $sandbox "$candidate-$($scenario.id)-$rep.ready"
            $metrics = Join-Path $sandbox "$candidate-$($scenario.id)-$rep.metrics.json"
            $samples = [System.Collections.Generic.List[object]]::new()
            $row = [ordered]@{candidate=$candidate;scenario=$scenario.id;repetition=$rep;profileState=if($native){'no app profile; OS caches unchanged'}elseif($scenario.id -eq 'startup' -and $rep%2 -eq 1){'fresh app profile, OS caches unchanged'}else{'reused profile where applicable'};executableMiB=[math]::Round((Get-Item -LiteralPath $exe).Length/1MB,2);status='failed';startupMs=$null;interactiveMarkerMs=$null;samples=$samples}
            try {
                if ($scenario.online) {
                    $server = Start-Process -FilePath $core -WindowStyle Hidden -PassThru -Environment @{XANODE_CONFIG=$config}
                    $ready = $false
                    for ($attempt=0;$attempt -lt 40;$attempt++) { if ($server.HasExited) { throw 'Core exited' }; try { $health=Invoke-RestMethod 'http://127.0.0.1:3210/v1/health' -TimeoutSec 1; if ($health.status -eq 'ok') { $ready=$true; break } } catch { Start-Sleep -Milliseconds 100 } }
                    if (-not $ready) { throw 'Core did not respond' }
                }
                $environment=@{XANODE_UI_COUNT=[string]$scenario.count; XANODE_UI_RATE=[string]$scenario.rate; XANODE_UI_RICH=if($scenario.rich){'1'}else{'0'}; XANODE_UI_MODE=$scenario.mode; XANODE_UI_READY=$marker; XANODE_UI_METRICS=$metrics}
                if ($profile) { $environment.WEBVIEW2_USER_DATA_FOLDER=$profile }
                $timer.Restart()
                $app = Start-Process -FilePath $exe -PassThru -WindowStyle Normal -Environment $environment
                while ($timer.ElapsedMilliseconds -lt 25000) {
                    if ($app.HasExited) { throw 'Client exited before showing a window' }
                    $app.Refresh()
                    if ($app.MainWindowHandle -ne 0 -and $null -eq $row.startupMs) { $row.startupMs = $timer.ElapsedMilliseconds }
                    if ($null -eq $row.interactiveMarkerMs -and (Test-Path -LiteralPath $marker)) { $row.interactiveMarkerMs = $timer.ElapsedMilliseconds }
                    if ($null -ne $row.startupMs -and $null -ne $row.interactiveMarkerMs) { break }
                    if ($healthOnly -and $row.startupMs) { break }
                    Start-Sleep -Milliseconds 30
                }
                if (-not $row.startupMs -and $app.MainWindowHandle -ne 0) { $row.startupMs=$timer.ElapsedMilliseconds }
                if (-not $healthOnly -and $null -eq $row.interactiveMarkerMs) { throw 'Interactive marker not received' }
                if ($null -eq $row.startupMs) { throw 'Window not observed' }
                $windowHandle = $app.MainWindowHandle
                if ($scenario.minimize) {
                    $null=[StudyWindow]::ShowWindowAsync($windowHandle,6)
                    Start-Sleep -Milliseconds 200
                    if (-not [StudyWindow]::IsIconic($windowHandle)) { throw 'Minimize operation was not observed' }
                    $row.windowStateVerified = 'minimized'
                }
                if ($scenario.hide) {
                    $null=[StudyWindow]::ShowWindowAsync($windowHandle,0)
                    Start-Sleep -Milliseconds 200
                    if ([StudyWindow]::IsWindowVisible($windowHandle)) { throw 'Hide operation was not observed' }
                    $row.windowStateVerified = 'hidden'
                }
                $measurement=[Diagnostics.Stopwatch]::StartNew(); $prior=Get-TreeSample $app.Id $profile; $previousTime=$measurement.Elapsed.TotalSeconds
                $duration=if($scenario.extended){$ExtendedSeconds}else{$Seconds}
                while ($measurement.Elapsed.TotalSeconds -lt $duration) {
                    Start-Sleep -Milliseconds 900
                    if ($app.HasExited) { throw 'Client exited during sampling' }
                    if ($scenario.resize) { $width=if([math]::Floor($measurement.Elapsed.TotalSeconds)%2){760}else{1000}; $null=[StudyWindow]::SetWindowPos($app.MainWindowHandle,[IntPtr]::Zero,0,0,$width,720,0x0006) }
                    $sample=Get-TreeSample $app.Id $profile; $now=$measurement.Elapsed.TotalSeconds; $delta=0.0
                    foreach($id in $sample.cpu.Keys){if($prior.cpu.ContainsKey($id)){$delta+=[math]::Max(0,$sample.cpu[$id]-$prior.cpu[$id])}}
                    $samples.Add([pscustomobject]@{second=[math]::Round($now,2);processes=$sample.processes;privateMiB=$sample.privateMiB;summedWorkingSetMiB=$sample.summedWorkingSetMiB;cpuCorePercent=[math]::Round(100*$delta/[math]::Max(0.001,$now-$previousTime),2)})
                    $prior=$sample; $previousTime=$now
                }
                $row.frameIntervals = $null
                if (Test-Path -LiteralPath $metrics) { try { $row.frameIntervals=Get-Content -LiteralPath $metrics -Raw | ConvertFrom-Json } catch { } }
                if ($healthOnly -and $scenario.online) {
                    $app.Refresh()
                    $row.clientClosedNormally = $app.CloseMainWindow() -and $app.WaitForExit(5000)
                    if (-not $row.clientClosedNormally) { Stop-OwnedProcess $app }
                    $health = Invoke-RestMethod 'http://127.0.0.1:3210/v1/health' -TimeoutSec 2
                    if ($server.HasExited -or $health.status -ne 'ok') { throw 'Core stopped when the client closed' }
                    $row.coreIndependent = $true
                }
                $row.status='measured'
            } catch { $row.error = $_.Exception.Message } finally { Stop-OwnedProcess $app; Stop-OwnedProcess $server }
            $runs.Add([pscustomobject]$row)
            $report | ConvertTo-Json -Depth 9 | Set-Content -LiteralPath $Output -Encoding utf8
            Write-Host "$candidate $($scenario.id) $rep $($row.status)"
            Start-Sleep -Milliseconds 300
        }
    }
}
