param(
    [Parameter(Mandatory)][string]$ServerBinary,
    [string]$Model = 'qwen3.5:9b',
    [string]$TextModel = 'qwen3:4b-instruct',
    [ValidateRange(1024,65535)][int]$Port = 43226,
    [ValidateRange(4096,32768)][int]$ContextTokens=4096,
    [ValidateRange(128,8192)][int]$OutputTokens=128,
    [ValidateRange(320,1024)][int]$FixtureSize=320,
    [switch]$DirectOnly
)
$ErrorActionPreference = 'Stop'
if ($Model -notmatch '^[A-Za-z0-9._:/-]+$' -or $TextModel -notmatch '^[A-Za-z0-9._:/-]+$') { throw 'Invalid fixture model name.' }
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) { throw 'Core port is already in use.' }
$ServerBinary = (Resolve-Path -LiteralPath $ServerBinary).Path
$ollama = 'http://127.0.0.1:11434'
$installed = (Invoke-RestMethod "$ollama/api/tags" -TimeoutSec 5).models
if ($installed.name -notcontains $Model -or $installed.name -notcontains $TextModel) { throw 'Both fixture models must already be installed locally.' }
function Model-Info([string]$Name) {
    Invoke-RestMethod "$ollama/api/show" -Method Post -ContentType 'application/json' -Body (@{model=$Name} | ConvertTo-Json) -TimeoutSec 5
}
$vision = Model-Info $Model
$text = Model-Info $TextModel
if ($vision.capabilities -notcontains 'vision' -or $text.capabilities -contains 'vision' -or $vision.remote_host -or $text.remote_host) { throw 'Select a local vision model and a local text-only model.' }
Add-Type -AssemblyName System.Drawing
function New-Fixture([bool]$Readable) {
    $bitmap = [System.Drawing.Bitmap]::new($FixtureSize, $(if($FixtureSize -eq 320){160}else{$FixtureSize}))
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $buffer = [IO.MemoryStream]::new()
    $font = [System.Drawing.Font]::new('Arial',40,[System.Drawing.FontStyle]::Bold)
    try {
        $graphics.Clear([System.Drawing.Color]::LightGray)
        if ($Readable) {
            $graphics.FillRectangle([System.Drawing.Brushes]::Red,10,20,110,110)
            $graphics.DrawString('X7',$font,[System.Drawing.Brushes]::Black,155,40)
        } else {
            $tiny = [System.Drawing.Bitmap]::new(4,2)
            try {
                $tiny.SetPixel(1,0,[System.Drawing.Color]::DarkGray)
                $tiny.SetPixel(2,0,[System.Drawing.Color]::Gray)
                $tiny.SetPixel(1,1,[System.Drawing.Color]::LightGray)
                $tiny.SetPixel(2,1,[System.Drawing.Color]::Gray)
                $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBilinear
                $graphics.DrawImage($tiny,0,0,320,160)
            } finally { $tiny.Dispose() }
        }
        $bitmap.Save($buffer,[System.Drawing.Imaging.ImageFormat]::Png)
        return [Convert]::ToBase64String($buffer.ToArray())
    } finally { $font.Dispose(); $graphics.Dispose(); $bitmap.Dispose(); $buffer.Dispose() }
}
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('xanode-vision-smoke-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$config = Join-Path $scratch 'core.toml'
@"
bind = "127.0.0.1:$Port"
[[profiles]]
id = "vision-fixture"
label = "Vision fixture"
kind = "ollama"
model = "$Model"
endpoint = "$ollama"
context_tokens = $ContextTokens
max_output_tokens = $OutputTokens
reasoning = false
[[profiles]]
id = "text-fixture"
label = "Text fixture"
kind = "ollama"
model = "$TextModel"
endpoint = "$ollama"
context_tokens = 4096
max_output_tokens = 128
reasoning = false
[vision]
delegate_profile = "vision-fixture"
max_dimension = 512
tokens_per_image = 1024
"@ | Set-Content -LiteralPath $config -Encoding utf8
$oldConfig = $env:XANODE_CONFIG
$oldData = $env:XANODE_DATA_DIR
$env:XANODE_CONFIG = $config
$env:XANODE_DATA_DIR = $scratch
$origin = "http://127.0.0.1:$Port"
$server = $null
function Post-Core([string]$Path, $Body) {
    Invoke-RestMethod "$origin/v1$Path" -Method Post -ContentType 'application/json' -Body ($Body | ConvertTo-Json -Depth 8 -Compress) -TimeoutSec 10
}
function Test-ImageTurn([string]$Profile,[bool]$Readable,[string]$Question) {
    $conversation = Post-Core '/conversations' @{title='Synthetic vision';profile_id=$Profile}
    $attachment = Post-Core "/conversations/$($conversation.id)/attachments" @{mime='image/png';data=(New-Fixture $Readable)}
    $turn = Post-Core "/conversations/$($conversation.id)/turns" @{client_message_id=[guid]::NewGuid().ToString();profile_id=$Profile;text=$Question;attachment_ids=@($attachment.id)}
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $allocated=$null
    do {
        Start-Sleep -Milliseconds 500
        if ($null -eq $allocated) {
            $running=(Invoke-RestMethod "$ollama/api/ps" -TimeoutSec 5).models
            $allocated=($running | Where-Object name -eq $Model | Select-Object -First 1).context_length
        }
        $turn = Invoke-RestMethod "$origin/v1/turns/$($turn.id)" -TimeoutSec 5
    } while ($turn.status -eq 'partial' -and $clock.Elapsed.TotalSeconds -lt 150)
    if ($turn.status -ne 'committed') { throw "Vision fixture failed: $($turn.error)" }
    if ($turn.inference_profile_id -ne 'vision-fixture') { throw 'Actual inference profile mismatch.' }
    $history = Invoke-RestMethod "$origin/v1/conversations/$($conversation.id)/messages"
    if ($history.messages[0].attachments[0].id -ne $attachment.id) { throw 'Attachment was not persisted.' }
    Write-Host "Profile $Profile response: $($turn.text)"
    Write-Host ("Usage: "+($turn.usage | ConvertTo-Json -Compress))
    if ($allocated) {Write-Host "Ollama allocated context: $allocated"}
    return $turn
}
try {
    $server = Start-Process -FilePath $ServerBinary -PassThru -WindowStyle Hidden
    $ready = $false
    for ($i=0; $i -lt 40; $i++) {
        try { if ((Invoke-RestMethod "$origin/v1/health" -TimeoutSec 1).status -eq 'ok') { $ready=$true;break } } catch { Start-Sleep -Milliseconds 200 }
    }
    if (!$ready) { throw 'Isolated Core did not start.' }
    $direct = Test-ImageTurn 'vision-fixture' $true 'What is the rectangle color and what two-character code is printed? Answer with only the color and code.'
    if ($direct.text -notmatch '(?i)\bred\b' -or $direct.text -notmatch '(?i)\bX7\b') { throw 'Direct vision response did not match the synthetic fixture.' }
    if (!$DirectOnly) {
        $delegated = Test-ImageTurn 'text-fixture' $false 'Can you reliably read a code in the image? Answer UNKNOWN if no code is legible.'
        if ($delegated.text -notmatch '(?i)\bUNKNOWN\b') { throw 'Vision delegate did not acknowledge the missing evidence.' }
    }
    Write-Output 'Real local vision passed.'
} finally {
    if ($null -ne $server -and !$server.HasExited) { $server.Kill(); $server.WaitForExit() }
    $env:XANODE_CONFIG = $oldConfig
    $env:XANODE_DATA_DIR = $oldData
}
