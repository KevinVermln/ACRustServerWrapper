# Maakt de productvideo demo\ac-server-wrapper-demo.mp4.
# 1. bouwt de release (tenzij -NoBuild),
# 2. zet met setup-demo.ps1 een losse demo-omgeving klaar (exe-kopie + demoservers),
# 3. start de exe in demomodus; die speelt het script af en stuurt elk frame naar ffmpeg.
# Het venster gaat vanzelf dicht als de video klaar is (ongeveer een minuut).
param(
    [switch]$NoBuild,
    [string]$Out = (Join-Path $PSScriptRoot 'ac-server-wrapper-demo.mp4'),
    [string]$Root = (Join-Path $PSScriptRoot 'env'),
    [string]$Ffmpeg = (Join-Path $PSScriptRoot 'tools\ffmpeg\ffmpeg.exe'),
    [int]$Fps = 30,
    # Ter controle: elke seconde ook een PNG in deze map.
    [string]$Shots = ''
)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
if (-not (Test-Path $Ffmpeg)) { throw "ffmpeg niet gevonden: $Ffmpeg" }

if (-not $NoBuild) {
    Push-Location (Join-Path $project 'assetto_gui_wrapper')
    # cargo schrijft voortgang naar stderr; in Windows PowerShell telt dat anders als fout.
    $ErrorActionPreference = 'Continue'
    try {
        cmd /c 'cargo build --release 2>&1' | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'cargo build mislukt' }
    } finally { Pop-Location; $ErrorActionPreference = 'Stop' }
}

& (Join-Path $PSScriptRoot 'setup-demo.ps1') -Root $Root
$run = Join-Path $Root 'run'

$env:WRAPPER_DEMO = '1'
$env:WRAPPER_DEMO_FFMPEG = $Ffmpeg
$env:WRAPPER_DEMO_OUT = $Out
$env:WRAPPER_DEMO_FPS = "$Fps"
$env:RUST_LOG = 'assetto_gui_wrapper=info'
if ($Shots) { $env:WRAPPER_DEMO_SHOTS = $Shots } else { Remove-Item Env:WRAPPER_DEMO_SHOTS -ErrorAction SilentlyContinue }
try {
    $log = Join-Path $run 'demo.log'
    $p = Start-Process (Join-Path $run 'assetto_gui_wrapper.exe') -WorkingDirectory $run -RedirectStandardError $log -PassThru
    Write-Host 'Demo loopt; laat het venster met rust tot het vanzelf sluit.'
    $p.WaitForExit()
} finally {
    'WRAPPER_DEMO', 'WRAPPER_DEMO_FFMPEG', 'WRAPPER_DEMO_OUT', 'WRAPPER_DEMO_FPS', 'WRAPPER_DEMO_SHOTS', 'RUST_LOG' |
        ForEach-Object { Remove-Item "Env:$_" -ErrorAction SilentlyContinue }
}
Get-Content $log | Select-String 'demo:'
if (Test-Path $Out) {
    $len = & (Join-Path (Split-Path $Ffmpeg) 'ffprobe.exe') -v error -show_entries format=duration -of csv=p=0 $Out
    Write-Host ("Klaar: {0} ({1:N1} MB, {2:N0} s)" -f $Out, ((Get-Item $Out).Length / 1MB), [double]$len)
} else {
    Write-Warning "Geen video gemaakt; zie $log en $([IO.Path]::ChangeExtension($Out, 'ffmpeg.log'))"
}
