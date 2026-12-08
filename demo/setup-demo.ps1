# Zet een losse demo-omgeving klaar voor de productvideo:
#   <Root>\run\      kopie van de wrapper-exe met eigen wrapper_settings.json
#   <Root>\servers\  drie demoservers, afgeleid van een bestaande servermap
# De echte wrapper_settings.json en servers worden niet aangeraakt.
# cfg en tekstbestanden worden gekopieerd; grote bestanden (exe, content) als hardlink gedeeld,
# want de demo schrijft daar niet in.
param(
    [string]$Root = (Join-Path $PSScriptRoot 'env'),
    [string]$Source = (Join-Path (Split-Path $PSScriptRoot -Parent) 'Mettet server AI'),
    [string]$AcFolder = 'C:\Program Files (x86)\Steam\steamapps\common\assettocorsa'
)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $project 'assetto_gui_wrapper\target\release\assetto_gui_wrapper.exe'
if (-not (Test-Path $exe)) { throw "Geen release-build gevonden: $exe (eerst cargo build --release)" }
if (-not (Test-Path (Join-Path $Source 'cfg\server_cfg.ini'))) { throw "Geen servermap: $Source" }

$utf8 = New-Object System.Text.UTF8Encoding($false)
$run = Join-Path $Root 'run'
$servers = Join-Path $Root 'servers'
# Elke keer vers beginnen: de demo past configs aan. Weggooien van hardlinks raakt de bron niet.
if (Test-Path $servers) { Remove-Item -Recurse -Force $servers }
New-Item -ItemType Directory -Force $run, $servers | Out-Null
Copy-Item $exe (Join-Path $run 'assetto_gui_wrapper.exe') -Force

$skipDirs = @('logs', 'cache', 'rubberband_learned')
$copyExt = @('.ini', '.yml', '.yaml', '.txt', '.json', '.cfg')

function Copy-ServerTree([string]$from, [string]$to) {
    Get-ChildItem $from -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($from.Length).TrimStart('\')
        $top = $rel.Split('\')[0]
        if ($skipDirs -contains $top) { return }
        $dest = Join-Path $to $rel
        New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
        if ($top -eq 'cfg' -or $top -eq 'plugins' -or $copyExt -contains $_.Extension.ToLower()) {
            Copy-Item $_.FullName $dest
        } else {
            New-Item -ItemType HardLink -Path $dest -Target $_.FullName | Out-Null
        }
    }
}

function Set-IniValue([string[]]$lines, [string]$section, [string]$key, [string]$value) {
    $cur = ''
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^\s*\[(.+)\]\s*$') { $cur = $Matches[1] }
        elseif ($cur -eq $section -and $lines[$i] -match "^\s*$key\s*=") { $lines[$i] = "$key=$value" }
    }
    return ,$lines
}

# MAX_CLIENTS 16 bij de eerste server: na het toevoegen van slots toont de demo de snelle oplossing.
$demo = @(
    @{ Name = 'Mettet Trackday';  Tcp = 9611; Http = 8111; Max = 16 },
    @{ Name = 'Mettet Club Race'; Tcp = 9612; Http = 8112; Max = 24 },
    @{ Name = 'Mettet Endurance'; Tcp = 9613; Http = 8113; Max = 24 }
)
$refs = @()
foreach ($d in $demo) {
    $dir = Join-Path $servers $d.Name
    Write-Host "Server $($d.Name)"
    Copy-ServerTree $Source $dir
    # Plugins uit de bronmap, zodat de wrapper ze niet als verouderd meldt.
    Get-ChildItem (Join-Path $dir 'plugins') -Directory -ErrorAction SilentlyContinue | ForEach-Object {
        $src = Join-Path $project "plugins\$($_.Name)"
        if (Test-Path $src) {
            Remove-Item -Recurse -Force $_.FullName
            Copy-Item -Recurse $src $_.FullName
        }
    }
    $ini = Join-Path $dir 'cfg\server_cfg.ini'
    $lines = [IO.File]::ReadAllLines($ini)
    $lines = Set-IniValue $lines 'SERVER' 'NAME' $d.Name
    $lines = Set-IniValue $lines '__CM_SERVER' 'NAME' $d.Name
    $lines = Set-IniValue $lines 'SERVER' 'TCP_PORT' $d.Tcp
    $lines = Set-IniValue $lines 'SERVER' 'UDP_PORT' $d.Tcp
    $lines = Set-IniValue $lines 'SERVER' 'HTTP_PORT' $d.Http
    $lines = Set-IniValue $lines 'SERVER' 'MAX_CLIENTS' $d.Max
    $lines = Set-IniValue $lines 'SERVER' 'PASSWORD' ''
    $lines = Set-IniValue $lines 'SERVER' 'ADMIN_PASSWORD' 'demo'
    [IO.File]::WriteAllLines($ini, $lines, $utf8)
    $refs += [ordered]@{ name = $d.Name; folder = $dir }
}

$settings = [ordered]@{
    ac_folder       = $AcFolder
    template_folder = $project
    servers_root    = $servers
    copy_track_kn5  = $true
    link_content    = $false
    servers         = $refs
    dark_mode       = $true
}
[IO.File]::WriteAllText((Join-Path $run 'wrapper_settings.json'), ($settings | ConvertTo-Json -Depth 5), $utf8)
Write-Host "Klaar: $run"
