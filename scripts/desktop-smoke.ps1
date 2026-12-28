param(
    [Parameter(Mandatory)][string]$DesktopBinary,
    [Parameter(Mandatory)][string]$ServerBinary,
    [ValidateRange(1024,65535)][int]$Port = 3210
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class NativeSmokeWindow {
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
}
'@
$DesktopBinary = (Resolve-Path -LiteralPath $DesktopBinary).Path
$ServerBinary = (Resolve-Path -LiteralPath $ServerBinary).Path
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) { throw 'Core port is already in use.' }
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('xanode-desktop-smoke-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$config = Join-Path $scratch 'core.toml'
$origin = "http://127.0.0.1:$Port"
Set-Content -LiteralPath $config -Value "bind = `"127.0.0.1:$Port`""
$previousConfig = $env:XANODE_CONFIG
$previousData = $env:XANODE_DATA_DIR
$previousDesktopServer = $env:XANODE_DESKTOP_SERVER_FILE
$env:XANODE_CONFIG = $config
$env:XANODE_DATA_DIR = $scratch
$env:XANODE_DESKTOP_SERVER_FILE = Join-Path $scratch 'desktop-server.txt'
Set-Content -LiteralPath $env:XANODE_DESKTOP_SERVER_FILE -Value $origin
$desktop = $null
$server = $null

function Find-Element([string]$Name) {
    $desktop.Refresh()
    if ($desktop.HasExited) { throw 'Desktop exited unexpectedly.' }
    if ($desktop.MainWindowHandle -eq 0) { return $null }
    $window = [Windows.Automation.AutomationElement]::FromHandle($desktop.MainWindowHandle)
    $condition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::NameProperty, $Name)
    return $window.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
}

function Wait-Element([string]$Name) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 12) {
        $element = Find-Element $Name
        if ($null -ne $element) { return $element }
        Start-Sleep -Milliseconds 100
    }
    $window = [Windows.Automation.AutomationElement]::FromHandle($desktop.MainWindowHandle)
    $names = $window.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }
    Write-Verbose ($names -join ' | ')
    throw "Accessible element not found: $Name"
}

function Assert-ComposerVisible {
    $window = [Windows.Automation.AutomationElement]::FromHandle($desktop.MainWindowHandle)
    $condition = [Windows.Automation.AndCondition]::new(
        [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Message'),
        [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Edit))
    $editor = $window.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
    if ($null -eq $editor) { throw 'Message composer could not be located.' }
    $bounds = $editor.Current.BoundingRectangle
    $windowBounds = $window.Current.BoundingRectangle
    if ($editor.Current.IsOffscreen -or $bounds.IsEmpty -or $bounds.Bottom -gt $windowBounds.Bottom) { throw "Message composer outside visible window: editor=$bounds; window=$windowBounds; offscreen=$($editor.Current.IsOffscreen)." }
}

function Assert-TaskLayout([string]$TaskName) {
    $condition = [Windows.Automation.AndCondition]::new(
        [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Message'),
        [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Edit))
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $window = [Windows.Automation.AutomationElement]::FromHandle($desktop.MainWindowHandle)
        $edit = $window.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
        $row = Find-Element $TaskName
        if ($null -ne $edit -and $null -ne $row) {
            $inputRect = $edit.Current.BoundingRectangle
            $taskRect = $row.Current.BoundingRectangle
            $bounds = $window.Current.BoundingRectangle
            if (-not $inputRect.IsEmpty -and -not $taskRect.IsEmpty -and $taskRect.Left -ge $inputRect.Right - 1 -and $taskRect.Right -le $bounds.Right + 1 -and $inputRect.Bottom -le $bounds.Bottom) { return }
        }
        Start-Sleep -Milliseconds 100
    } while ($clock.Elapsed.TotalSeconds -lt 6)
    throw "Chat and task columns overlap or overflow: composer=$inputRect task=$taskRect window=$bounds."
}

function Invoke-Button([string]$Name) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $button = Wait-Element $Name
        if ($button.Current.IsEnabled) { break }
        Start-Sleep -Milliseconds 100
    } while ($clock.Elapsed.TotalSeconds -lt 12)
    if (-not $button.Current.IsEnabled) { throw "Button did not become enabled: $Name" }
    $pattern = $null
    if ($button.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) {
        $pattern.Invoke()
    } elseif ($button.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$pattern)) {
        if ($pattern.Current.ExpandCollapseState -eq [Windows.Automation.ExpandCollapseState]::Expanded) { $pattern.Collapse() }
        else { $pattern.Expand() }
    } elseif ($button.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$pattern)) {
        $pattern.Toggle()
    } else { throw "Accessible control has no supported action: $Name" }
}

function Set-Message([string]$Text, [string]$Label = 'Message') {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $condition = [Windows.Automation.AndCondition]::new(
        [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $Label),
        [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Edit))
    while ($clock.Elapsed.TotalSeconds -lt 12) {
        $window = [Windows.Automation.AutomationElement]::FromHandle($desktop.MainWindowHandle)
        $editor = $window.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
        if ($null -ne $editor) {
            $value = $editor.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
            $value.SetValue($Text)
            return
        }
        Start-Sleep -Milliseconds 100
    }
    throw "Accessible editor not found: $Label"
}

try {
    $desktop = Start-Process -FilePath $DesktopBinary -PassThru -WindowStyle Normal
    $null = Wait-Element 'Offline'
    Invoke-Button 'Settings'
    Invoke-Button 'Light theme'
    $null = Wait-Element 'Dark theme'
    Invoke-Button 'Dark theme'
    $null = Wait-Element 'Light theme'
    Invoke-Button 'Close settings'
    if (-not [NativeSmokeWindow]::SetWindowPos($desktop.MainWindowHandle, [IntPtr]::Zero, 0, 0, 650, 625, 0x0006)) { throw 'Resize failed.' }
    $null = Wait-Element 'Refresh status'
    $server = Start-Process -FilePath $ServerBinary -PassThru -WindowStyle Hidden
    $ready = $false
    for ($i = 0; $i -lt 30; $i++) {
        try {
            if ((Invoke-RestMethod "$origin/v1/health" -TimeoutSec 1).status -eq 'ok') { $ready = $true; break }
        } catch { Start-Sleep -Milliseconds 100 }
    }
    if (-not $ready) { throw 'Core did not start.' }
    Invoke-Button 'Refresh status'
    $null = Wait-Element 'Online'
    $version = (Get-Content -LiteralPath (Join-Path (Split-Path -Parent $PSScriptRoot) 'package.json') -Raw | ConvertFrom-Json).version
    Invoke-Button 'Settings'
    $null = Wait-Element "Core $version"
    $null = Wait-Element "Desktop $version"
    Invoke-Button 'Close settings'
    Set-Message 'Synthetic native conversation' 'Title'
    Invoke-Button 'New conversation'
    Invoke-Button 'Chat settings'
    Invoke-Button 'Delete chat'
    Invoke-Button 'Cancel'
    Invoke-Button 'Close chat settings'
    Invoke-Button 'Start call'
    $null = Wait-Element 'Voice is disabled or unavailable on this Core.'
    Invoke-Button 'Close call'
    Set-Message 'Synthetic native chat message'
    Invoke-Button 'Send'
    $null = Wait-Element 'This is a deterministic local mock response.'
    Invoke-Button 'Core activity'
    $activityClock = [Diagnostics.Stopwatch]::StartNew()
    $activityRequested = $false
    while ($null -eq (Find-Element 'turn · committed') -and $activityClock.Elapsed.TotalSeconds -lt 12) {
        if (-not $activityRequested -and $null -ne (Find-Element 'Load activity')) {
            Invoke-Button 'Load activity'
            $activityRequested = $true
        }
        Start-Sleep -Milliseconds 100
    }
    $null = Wait-Element 'turn · committed'
    Assert-ComposerVisible
    Invoke-Button 'Memory retrieval (Core)'
    $null = Wait-Element 'not_requested · 0 references'
    Invoke-Button 'Hide conversations'
    $null = Wait-Element 'Message'
    Invoke-Button 'Show conversations'
    Invoke-Button 'Settings'
    Invoke-Button 'Workspaces'
    $null = Wait-Element 'Load workspaces'
    Set-Message 'Synthetic native project' 'Workspace title'
    Invoke-Button 'Create workspace'
    $workspaceCreated=$false
    for ($i=0; $i -lt 30; $i++) {
        $workspaces=Invoke-RestMethod "$origin/v1/workspaces"
        if ($workspaces.title -contains 'Synthetic native project') { $workspaceCreated=$true; break }
        Start-Sleep -Milliseconds 100
    }
    if (!$workspaceCreated) { throw 'Native workspace creation failed.' }
    Invoke-Button 'Settings'
    Invoke-Button 'Workspaces'
    if (-not [NativeSmokeWindow]::SetWindowPos($desktop.MainWindowHandle, [IntPtr]::Zero, 0, 0, 950, 780, 0x0006)) { throw 'Resize failed.' }
    if ($null -eq (Find-Element 'Load projects')) { Invoke-Button 'Projects' }
    Invoke-Button 'Load projects'
    Invoke-Button 'Synthetic native project'
    $null = Wait-Element 'Workspace: Synthetic native project'
    Invoke-Button 'Personal'
    $null = Wait-Element 'Workspace: Personal'
    Invoke-Button 'Hide projects'
    $history = Invoke-RestMethod "$origin/v1/conversations"
    if ($history.Count -ne 1) { throw 'Personal conversation missing after project navigation.' }
    Invoke-Button 'Synthetic native conversation'
    Invoke-Button 'Settings'
    Invoke-Button 'Memories'
    Set-Message 'Synthetic native memory' 'New memory'
    Invoke-Button 'Save memory'
    $null = Wait-Element 'Synthetic native memory'
    Invoke-Button 'Settings'
    Invoke-Button 'Memories'
    Invoke-Button 'Settings'
    Invoke-Button 'Model settings'
    Invoke-Button 'Load model settings'
    $null = Wait-Element 'Save profile'
    Invoke-Button 'Settings'
    Invoke-Button 'Model settings'
    $null = Wait-Element 'Message'
    Add-Type -AssemblyName System.Drawing
    $bitmap = [System.Drawing.Bitmap]::new(32,16)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $buffer = [IO.MemoryStream]::new()
    try {
        $graphics.Clear([System.Drawing.Color]::Red)
        $bitmap.Save($buffer,[System.Drawing.Imaging.ImageFormat]::Png)
        $imageData = [Convert]::ToBase64String($buffer.ToArray())
    } finally { $graphics.Dispose(); $bitmap.Dispose(); $buffer.Dispose() }
    $conversation = @(Invoke-RestMethod "$origin/v1/conversations")[0].id
    $longTitle = 'Prepare the React catalog, validate controller responses and connect the Spring Boot application'
    $draftPlan = @{title=$longTitle;objective='Prepare synthetic output';conversation_id=$conversation;profile_id='mock';steps=@(
        @{id='group';title='Native group';instruction='Group output'},
        @{id='draft';title='Native draft';instruction='Return a synthetic draft';parent='group'},
        @{id='review';title='Native review';instruction='Review the synthetic draft';parent='group';dependencies=@('draft')}
    )} | ConvertTo-Json -Depth 6
    $plan = Invoke-RestMethod "$origin/v1/agent/plans" -Method Post -ContentType 'application/json' -Body $draftPlan
    $snapshot = @(Invoke-RestMethod "$origin/v1/agent/plans?conversation=$conversation")
    if ($snapshot[0].id -ne $plan.id) { throw 'Scoped native plan fixture is unavailable.' }
    # A new plan must appear without manual refresh.
    $null = Wait-Element "$longTitle · pending · r1"
    $null = Wait-Element 'Native group · pending'
    foreach ($width in @(1200, 900, 1100)) {
        if (-not [NativeSmokeWindow]::SetWindowPos($desktop.MainWindowHandle, [IntPtr]::Zero, 0, 0, $width, 810, 0x0006)) { throw 'Resize failed.' }
        Start-Sleep -Milliseconds 300
        Assert-TaskLayout ("$longTitle " + [char]0xb7 + " pending " + [char]0xb7 + " r1")
        Assert-ComposerVisible
    }
    # Run a single leaf from the composer. The second leaf must stay pending.
    Set-Message 'haz la tarea 1.1'
    Invoke-Button 'Send'
    $null = Wait-Element ("Native draft " + [char]0xb7 + " completed")
    $null = Wait-Element ("Native review " + [char]0xb7 + " pending")
    $intermediate=Invoke-RestMethod "$origin/v1/agent/plans/$($plan.id)"
    if ($intermediate.state -ne 'paused' -or $intermediate.steps[2].attempts -ne 0) { throw 'Scoped chat command advanced beyond the selected leaf.' }
    Set-Message 'haz la subtarea 1.2'
    Invoke-Button 'Send'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $actual = Invoke-RestMethod "$origin/v1/agent/plans/$($plan.id)"
        if ($actual.state -eq 'completed') { break }
        Start-Sleep -Milliseconds 100
    } while ($clock.Elapsed.TotalSeconds -lt 12)
    if ($actual.state -ne 'completed' -or !$actual.steps[1].turn_id) { throw 'Native plan execution did not produce evidence.' }
    $null = Wait-Element "$longTitle · completed · r$($actual.revision)"
    if ($null -eq (Find-Element 'Native group · completed')) { Invoke-Button "$longTitle · completed · r$($actual.revision)" }
    if ($null -eq (Find-Element 'Native draft · completed')) { Invoke-Button 'Native group · completed' }
    $null = Wait-Element 'Native draft · completed'
    $null = Wait-Element ('Native review ' + [char]0xb7 + ' completed')
    if (!$actual.steps[2].turn_id -or $actual.steps[2].turn_id -eq $actual.steps[1].turn_id) { throw 'Expected independent receipts for both automatic steps.' }
    Invoke-Button 'Agent tasks'
    $attachmentPath = "$origin/v1/conversations/$conversation/attachments"
    $imageBody = @{mime='image/png';data=$imageData} | ConvertTo-Json -Compress
    $null = Wait-Element '+'
    $null = Invoke-RestMethod $attachmentPath -Method Post -ContentType 'application/json' -Body $imageBody
    $null = Invoke-RestMethod $attachmentPath -Method Post -ContentType 'application/json' -Body $imageBody
    Invoke-Button 'Chat settings'
    Invoke-Button 'Reload attachments'
    Invoke-Button 'Close chat settings'
    $null = Wait-Element 'Remove image'
    Assert-ComposerVisible
    # Explicit JSON array handling also works with PowerShell versions that wrap an empty REST array.
    function Get-DraftCount { @((Invoke-WebRequest -Uri $attachmentPath).Content | ConvertFrom-Json).Count }
    foreach ($remaining in @(1, 0)) {
        Invoke-Button 'Remove image'
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ((Get-DraftCount) -ne $remaining -and $clock.Elapsed.TotalSeconds -lt 12) { Start-Sleep -Milliseconds 100 }
        if ((Get-DraftCount) -ne $remaining) { throw 'Native draft removal failed.' }
    }
    $null = Invoke-RestMethod $attachmentPath -Method Post -ContentType 'application/json' -Body $imageBody
    Invoke-Button 'Chat settings'
    Invoke-Button 'Reload attachments'
    Invoke-Button 'Close chat settings'
    $null = Wait-Element 'Remove image'
    Set-Message 'Synthetic native image'
    Invoke-Button 'Send'
    $null = Wait-Element 'This model cannot process images. Select a vision-capable model or configure a local vision delegate.'
    $null = Wait-Element 'View image'
    Invoke-Button 'View image'
    # A scrolled conversation with image controls must fit after reopening the panel.
    Invoke-Button 'Agent tasks'
    $null = Wait-Element "$longTitle · completed · r$($actual.revision)"
    Assert-TaskLayout "$longTitle · completed · r$($actual.revision)"
    Assert-ComposerVisible
    Invoke-Button 'Agent tasks'
    Assert-ComposerVisible
    $server.Kill()
    $server.WaitForExit()
    $null = Wait-Element 'Offline'
    $server = Start-Process -FilePath $ServerBinary -PassThru -WindowStyle Hidden
    $null = Wait-Element 'Online'
    if (-not $desktop.CloseMainWindow() -or -not $desktop.WaitForExit(5000)) { throw 'Desktop did not close normally.' }
    if ($server.HasExited -or (Invoke-RestMethod "$origin/v1/health").status -ne 'ok') { throw 'Core stopped when the desktop closed.' }
    $history = Invoke-RestMethod "$origin/v1/conversations"
    if ($history.Count -ne 1) { throw 'Saved native conversation was not restored.' }
    $messages = Invoke-RestMethod "$origin/v1/conversations/$($history[0].id)/messages"
    if ($messages.messages.Count -ne 8 -or $messages.messages[1].status -ne 'committed' -or $messages.messages[3].status -ne 'committed' -or $messages.messages[5].status -ne 'committed' -or $messages.messages[6].attachments.Count -ne 1 -or $messages.messages[7].error -ne 'vision_unavailable') { throw 'Native chat, plan and image history were not restored.' }
    $memory = Invoke-RestMethod "$origin/v1/memory"
    if ($memory.items.Count -ne 1 -or $memory.items[0].text -ne 'Synthetic native memory') { throw 'Native memory was not restored.' }
    Write-Output 'Native UI smoke passed: labels, themes, resize, refresh, chat, disabled voice fallback, project navigation, memory, image preview/removal and unsupported model error, restart persistence, offline/reconnect, Core independence.'
} finally {
    foreach ($process in @($desktop, $server)) {
        if ($null -ne $process -and -not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    }
    $env:XANODE_CONFIG = $previousConfig
    $env:XANODE_DATA_DIR = $previousData
    $env:XANODE_DESKTOP_SERVER_FILE = $previousDesktopServer
}
