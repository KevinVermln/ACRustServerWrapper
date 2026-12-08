# Maakt een distributie van de wrapper: oude versie weg, nieuwe release-build,
# en een zip met alleen eigen werk (wrapper, RubberbandPlugin, licentie). AssettoServer
# downloadt de wrapper bij de eerste start zelf, zie wrapper\src\server\assetto_download.rs.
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
$app = Join-Path $root 'wrapper'
$dist = Join-Path $root 'dist'
$out = Join-Path $dist 'ACServerWrapper'

# Versie uit Cargo.toml
$version = (Select-String -Path (Join-Path $app 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value

# De versie moet in beide changelogs staan, anders weet niemand wat erin zit.
foreach ($name in 'CHANGELOG.md', 'CHANGELOG.nl.md') {
    $changelog = Join-Path $root $name
    if (-not (Select-String -Path $changelog -Pattern "^## $([regex]::Escape($version))\b" -Quiet)) {
        throw "Versie $version staat niet in $name. Voeg een kop '## $version (...)' toe of verhoog de versie in Cargo.toml."
    }
    if (Select-String -Path $changelog -Pattern "^## $([regex]::Escape($version)) \((unreleased|nog niet uitgebracht)\)" -Quiet) {
        Write-Warning "In $name staat $version nog zonder datum. Zet er de datum bij."
    }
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
# Alleen eigen werk: wrapper, RubberbandPlugin, licentie en changelog.
# AssettoServer (met zijn plugins en utils) downloadt de wrapper bij de eerste start zelf.
Copy-Item (Join-Path $app 'target\release\ACServerWrapper.exe') $out
Copy-Item (Join-Path $root 'CHANGELOG.md') $out
Copy-Item (Join-Path $root 'CHANGELOG.nl.md') $out
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $out 'LICENSE.txt')
$plugin = Join-Path $root 'plugins\RubberbandPlugin'
if (-not (Test-Path (Join-Path $plugin 'RubberbandPlugin.dll'))) {
    throw "RubberbandPlugin ontbreekt in $plugin. Bouw hem eerst (.\build-dist.ps1 -WithPlugin)."
}
New-Item -ItemType Directory -Force (Join-Path $out 'plugins') | Out-Null
Copy-Item $plugin (Join-Path $out 'plugins\RubberbandPlugin') -Recurse

@"
AC Server Wrapper $version

[Nederlands]
1. Pak deze map uit op een plek waar je mag schrijven, bijvoorbeeld Documenten (niet in Program Files).
2. Start ACServerWrapper.exe.
3. Bij de eerste start vraagt de wrapper om AssettoServer 0.0.54. Klik op 'Download': de wrapper haalt hem
   van GitHub (47 MB), controleert de versie en zet hem in deze map. Of kies 'Handmatig' en volg de stappen.
4. Controleer bij Instellingen de Assetto Corsa-map. Het standaard Steam-pad wordt vanzelf gevonden.
Nieuwe servers komen standaard in de submap 'servers'.

[English]
1. Extract this folder somewhere you can write to, for example Documents (not Program Files).
2. Start ACServerWrapper.exe.
3. On first start the wrapper asks for AssettoServer 0.0.54. Click 'Download': the wrapper fetches it
   from GitHub (47 MB), checks the version and puts it in this folder. Or choose 'Manual' and follow the steps.
4. Check the Assetto Corsa folder in Settings. The default Steam path is found automatically.
New servers go into the 'servers' subfolder by default.

Contents / Inhoud
- ACServerWrapper.exe: the wrapper / de wrapper
- plugins\RubberbandPlugin: AI that races instead of driving like traffic / AI die racet in plaats van verkeer
- LICENSE.txt: GNU AGPL-3.0
- CHANGELOG.md (English), CHANGELOG.nl.md (Nederlands)

Source / Broncode: https://github.com/KevinVermln/ACRustServerWrapper
AssettoServer: https://github.com/compujuckel/AssettoServer
"@ | Set-Content (Join-Path $out 'README.txt') -Encoding utf8

Write-Host '== Zip maken'
$zip = Join-Path $dist "ACServerWrapper-$version.zip"
Compress-Archive -Path $out -DestinationPath $zip -CompressionLevel Optimal

$size = '{0:N1} MB' -f ((Get-Item $zip).Length / 1MB)
Write-Host "Klaar: $zip ($size)"
