# Publiceert een release op GitHub: tests, build-dist, tag en release met de zip.
#
# Gebruik (vanuit deze map):
#   .\release.ps1              alles controleren, bouwen en na bevestiging publiceren
#   .\release.ps1 -DryRun      alles controleren en bouwen, niets publiceren
#   .\release.ps1 -Prerelease  publiceren als pre-release (bijvoorbeeld een beta voor testers)
#
# Voorwaarden:
# - alles gecommit en gepusht naar origin/main;
# - versie uit wrapper\Cargo.toml heeft nog geen tag v<versie>;
# - in CHANGELOG.md en CHANGELOG.nl.md staat '## <versie> (<datum>)', niet meer '(unreleased)' of '(nog niet uitgebracht)'.
# De releasetekst is het stuk van die versie uit de Engelse CHANGELOG.md.

param([switch]$DryRun, [switch]$Prerelease)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Set-Location $root

$gh = (Get-Command gh -ErrorAction SilentlyContinue).Source
if (-not $gh) { $gh = 'C:\Program Files\GitHub CLI\gh.exe' }
if (-not (Test-Path $gh)) { throw 'GitHub CLI (gh) niet gevonden.' }

function Invoke-Native([scriptblock]$cmd) {
    # Native tools schrijven voortgang naar stderr; alleen de exitcode telt.
    $ErrorActionPreference = 'Continue'
    $out = & $cmd 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    return @{ Out = $out; Code = $code }
}

# ---- Versie en tag
$version = (Select-String -Path (Join-Path $root 'wrapper\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
$tag = "v$version"
Write-Host "== Release $tag"

# ---- Git: schoon, op main, gelijk met origin
$status = git status --porcelain
if ($status) { throw "Er zijn niet-gecommitte wijzigingen:`n$($status -join "`n")" }
$branch = git rev-parse --abbrev-ref HEAD
if ($branch -ne 'main') { throw "Je staat op '$branch'; releases gaan vanaf main." }
Invoke-Native { git fetch origin main } | Out-Null
if ((git rev-parse HEAD) -ne (git rev-parse origin/main)) { throw 'main is niet gelijk aan origin/main. Eerst pushen (of pullen).' }
if (git tag -l $tag) { throw "Tag $tag bestaat al. Verhoog de versie in wrapper\Cargo.toml." }

# ---- Changelog
foreach ($name in 'CHANGELOG.md', 'CHANGELOG.nl.md') {
    $head = Select-String -Path (Join-Path $root $name) -Pattern "^## $([regex]::Escape($version))(\s|$)" | Select-Object -First 1
    if (-not $head) { throw "Versie $version staat niet in $name." }
    if ($head.Line -match 'unreleased|nog niet uitgebracht') {
        throw "Zet de datum bij '$($head.Line)' in $name, bijvoorbeeld '## $version ($(Get-Date -Format 'yyyy-MM-dd'))'. Commit en push, en start opnieuw."
    }
}
$lines = Get-Content (Join-Path $root 'CHANGELOG.md') -Encoding utf8
$start = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match "^## $([regex]::Escape($version))\b") { $start = $i; break }
}
if ($start -lt 0) { throw "Versie $version staat niet in CHANGELOG.md." }
$end = $lines.Count
for ($i = $start + 1; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match '^## ') { $end = $i; break }
}
# Secties met 'local only' (of 'alleen lokaal') in de kop (bv. AI extend) horen niet in de releasetekst.
$kept = @()
$skip = $false
foreach ($l in $lines[($start + 1)..($end - 1)]) {
    if ($l -match '^### ') { $skip = $l -match 'local only|alleen lokaal' }
    if (-not $skip) { $kept += $l }
}
$notes = ($kept -join "`n").Trim()
$notes += "`n`n---`nDownload ``ACServerWrapper-$version.zip``, extract it and start ``ACServerWrapper.exe``. " +
    "On first start the wrapper fetches AssettoServer 0.0.54 itself.`n" +
    "Nederlands: pak de zip uit en start ``ACServerWrapper.exe``; kies Nederlands in Settings. Changelog in het Nederlands: ``CHANGELOG.nl.md``."

# ---- Tests
Write-Host '== Tests'
Push-Location (Join-Path $root 'wrapper')
try {
    $r = Invoke-Native { cargo test --release }
    if ($r.Code -ne 0) { $r.Out | Select-Object -Last 30 | Write-Host; throw 'Tests mislukt.' }
    $r.Out | Where-Object { $_ -match '^test result' } | Write-Host
} finally { Pop-Location }

# ---- Bouwen
& (Join-Path $root 'build-dist.ps1') -WithPlugin
$zip = Join-Path $root "dist\ACServerWrapper-$version.zip"
if (-not (Test-Path $zip)) { throw "Zip niet gevonden: $zip" }
$size = '{0:N1} MB' -f ((Get-Item $zip).Length / 1MB)

$notesFile = Join-Path $env:TEMP "acwrap-release-$version.md"
[IO.File]::WriteAllText($notesFile, $notes, (New-Object Text.UTF8Encoding $false))

Write-Host ''
Write-Host "== Klaar om te publiceren: $tag$(if ($Prerelease) { ' (pre-release)' })"
Write-Host "   Zip:   $zip ($size)"
Write-Host "   Tekst: $notesFile"
Write-Host ''
Write-Host $notes
Write-Host ''

if ($DryRun) { Write-Host '-DryRun: niets gepubliceerd.'; return }

$answer = Read-Host "Publiceren op GitHub als $tag? (j/n)"
if ($answer -notin 'j', 'ja', 'y', 'yes') { Write-Host 'Niet gepubliceerd.'; return }

$ghArgs = @('release', 'create', $tag, $zip, '--target', 'main', '--title', "AC Server Wrapper $version", '--notes-file', $notesFile)
if ($Prerelease) { $ghArgs += '--prerelease' }
$r = Invoke-Native { & $gh @ghArgs }
$r.Out | Write-Host
if ($r.Code -ne 0) { throw 'gh release create mislukt.' }
Invoke-Native { git fetch --tags origin } | Out-Null
Write-Host "Gepubliceerd: $tag"
