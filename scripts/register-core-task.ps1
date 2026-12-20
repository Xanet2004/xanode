param(
    [Parameter(Mandatory)][string]$ServerBinary,
    [switch]$Install
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows -and $PSVersionTable.PSEdition -eq 'Core') { throw 'Windows is required.' }
$binary = (Resolve-Path -LiteralPath $ServerBinary).Path
if ([IO.Path]::GetExtension($binary) -ne '.exe') { throw 'A server executable is required.' }
if (-not $Install) { throw 'Specify -Install to register the opt-in task.' }
$name = 'Xanode Core'
if (Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue) { throw 'The Xanode Core task already exists.' }
$identity = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$action = New-ScheduledTaskAction -Execute $binary -WorkingDirectory (Split-Path -Parent $binary)
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $identity
$principal = New-ScheduledTaskPrincipal -UserId $identity -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask -TaskName $name -Action $action -Trigger $trigger -Settings $settings -Principal $principal | Out-Null
Write-Output 'Xanode Core task registered for the current user. Start it explicitly or sign in again.'
