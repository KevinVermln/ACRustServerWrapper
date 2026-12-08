# Maakt een distributie van de wrapper: oude versie weg, nieuwe release-build,
# en een zip met alles wat een ontvanger nodig heeft.
#
# Gebruik (vanuit deze map):
#   .\build-dist.ps1               wrapper bouwen en zippen
#   .\build-dist.ps1 -WithPlugin   eerst ook de RubberbandPlugin opnieuw bouwen
#
# Resultaat: dist\ACServerWrapper\ (uitgepakte map) en dist\ACServerWrapper-<versie>.zip
# Jouw eigen instellingen (wrapper_settings.json) en thumbnails gaan niet mee.

param([switch]$WithPlugin)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$app = Join-Path $root 'assetto_gui_wrapper'
$dist = Join-Path $root 'dist'
$out = Join-Path $dist 'ACServerWrapper'

# Versie uit Cargo.toml
$version = (Select-String -Path (Join-Path $app 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value

# De versie moet in de changelog staan, anders weet niemand wat erin zit.
$changelog = Join-Path $root 'CHANGELOG.md'
if (-not (Select-String -Path $changelog -Pattern "^## $([regex]::Escape($version))\b" -Quiet)) {
    throw "Versie $version staat niet in CHANGELOG.md. Voeg een kop '## $version (...)' toe of verhoog de versie in Cargo.toml."
}
if (Select-String -Path $changelog -Pattern "^## $([regex]::Escape($version)) \(nog niet uitgebracht\)" -Quiet) {
    Write-Warning "In CHANGELOG.md staat $version nog als 'nog niet uitgebracht'. Zet er de datum bij."
}

if ($WithPlugin) {
    Write-Host '== RubberbandPlugin bouwen'
    & (Join-Path $root 'plugins-src\RubberbandPlugin\build.ps1')
    if ($LASTEXITCODE -ne 0) { throw 'Plugin-build mislukt' }
}

Write-Host "== Wrapper $version bouwen (release)"
Push-Location $app
try {
    # cargo schrijft voortgang naar stderr; dat is geen fout (alleen de exitcode telt).
    $ErrorActionPreference = 'Continue'
    cargo build --release 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($code -ne 0) { throw 'cargo build mislukt' }
} finally {
    Pop-Location
}

Write-Host '== Oude distributie verwijderen'
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null

Write-Host '== Bestanden verzamelen'
Copy-Item (Join-Path $app 'target\release\assetto_gui_wrapper.exe') $out
# AssettoServer + dll's uit de bronmap (de hoofdmap van dit project)
Copy-Item (Join-Path $root 'AssettoServer.exe') $out
Copy-Item (Join-Path $root 'CHANGELOG.md') $out
Get-ChildItem $root -Filter *.dll -File | Copy-Item -Destination $out
foreach ($d in 'plugins', 'utils') {
    $src = Join-Path $root $d
    if (Test-Path $src) { Copy-Item $src (Join-Path $out $d) -Recurse }
}

@"
AC Server Wrapper $version

Starten
- Pak deze map uit op een plek waar je mag schrijven (dus niet in Program Files).
- Start assetto_gui_wrapper.exe.
- Controleer bij Instellingen de Assetto Corsa-map. Het standaard Steam-pad wordt vanzelf gevonden.
- Nieuwe servers komen standaard in de submap 'servers'.

Inhoud
- assetto_gui_wrapper.exe: de wrapper
- AssettoServer.exe, dll's, plugins\ en utils\: worden naar elke nieuwe server gekopieerd

AssettoServer is open source: https://github.com/compujuckel/AssettoServer
"@ | Set-Content (Join-Path $out 'LEESMIJ.txt') -Encoding utf8

Write-Host '== Zip maken'
$zip = Join-Path $dist "ACServerWrapper-$version.zip"
Compress-Archive -Path $out -DestinationPath $zip -CompressionLevel Optimal

$size = '{0:N1} MB' -f ((Get-Item $zip).Length / 1MB)
Write-Host "Klaar: $zip ($size)"
