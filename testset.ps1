# Debug-testset voor AI en extra rijlijnen op 5 vaste banen (3 Kunos, Nordschleife, 1 mod).
# Alleen voor ontwikkeling, niet voor de hele AC-installatie.
#
# Gebruik (vanuit deze map, wrapper hoeft niet dicht):
#   .\testset.ps1                 statische controle + auto's + proefrit per baan (~10 min)
#   .\testset.ps1 -StaticOnly     alleen statische controle en auto's (seconden)
#   .\testset.ps1 -Seconds 150    langere proefrit per baan
#
# Resultaat in testset\out\: rapport.md (alles), banen.md/csv, autos.md, plots\*.png, logs\*.log
# Nodig: testset\cfg (servercfg-sjabloon), testset\fakeclient (testclient), plugin gebouwd in plugins\.

#   .\testset.ps1 -AiExtend       zelfde, met AI extend aan in de plugin (experimentele laag), incl. racedirecteur en inhaalplekken
#   .\testset.ps1 -AiExtend -NoDirector   AI extend aan, racedirecteur en inhaalplekken uit (vergelijken)

param([int]$Seconds = 100, [switch]$StaticOnly, [int]$Clients = 2, [switch]$AiExtend, [switch]$NoDirector)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$app = Join-Path $root 'assetto_gui_wrapper'
$ts = Join-Path $root 'testset'
$out = Join-Path $ts 'out'
$srv = Join-Path $ts 'server'
$fake = Join-Path $ts 'fakeclient'
$cfg = Join-Path $ts 'cfg'
$Tracks = @('monza:', 'spa:', 'imola:', 'ks_nordschleife:nordschleife', 'aa_assen_2001:')
$Car = 'ford_focus_st_2006'

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $out, (Join-Path $out 'logs') | Out-Null

function Invoke-CargoTest([string]$name) {
    Push-Location $app
    try {
        $ErrorActionPreference = 'Continue'
        $lines = cargo test --release "testset::$name" -- --ignored --nocapture --exact 2>&1 | ForEach-Object { "$_" }
        $code = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($code -ne 0) { $lines | Select-Object -Last 30 | Write-Host; throw "cargo test $name mislukt" }
        return $lines
    } finally { Pop-Location }
}

$cars = ((Select-String -Path (Join-Path $cfg 'server_cfg.ini') -Pattern '^CARS=(.*)').Matches[0].Groups[1].Value) -replace ';', ','
$env:TESTSET_OUT = $out
$env:TESTSET_TRACKS = $Tracks -join ','
$env:TESTSET_CARS = $cars

Write-Host '== Statische baancontrole'
Invoke-CargoTest 'testset_static' | Where-Object { $_ -match 'banen/layouts' } | Write-Host
Write-Host "== Auto's"
Invoke-CargoTest 'testset_cars' | Where-Object { $_ -match "auto's" } | Write-Host

# Testclient (opnieuw) bouwen als de bron nieuwer is
$fcSrc = Join-Path $root 'plugins-src\RubberbandPlugin\tools\FakeClient.cs'
$fcDll = Join-Path $fake 'FakeClient.dll'
if (-not $StaticOnly -and ((-not (Test-Path $fcDll)) -or (Get-Item $fcSrc).LastWriteTime -gt (Get-Item $fcDll).LastWriteTime)) {
    Write-Host '== Testclient bouwen'
    $csc = Get-ChildItem 'C:\Program Files*\Microsoft Visual Studio\*\*\MSBuild\Current\Bin\Roslyn\csc.exe' -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
    $fw = Get-ChildItem 'C:\Program Files\dotnet\shared\Microsoft.NETCore.App\8.*' | Sort-Object Name -Descending | Select-Object -First 1
    $fwRefs = Get-ChildItem "$($fw.FullName)\*.dll" | Where-Object { $_.Name -notmatch 'Native|clrjit|coreclr|hostpolicy|mscordaccore|mscordbi|mscorrc|clrgc|DiaSymReader|clretwrc|msquic' } | ForEach-Object { "-r:$($_.FullName)" }
    $refs = Join-Path $root 'plugins-src\RubberbandPlugin\obj\refs'
    & $csc.FullName -nologo -nostdlib -noconfig -langversion:latest -nullable:disable -optimize+ -target:exe "-out:$fcDll" $fwRefs "-r:$refs\AssettoServer.dll" "-r:$refs\AssettoServer.Shared.dll" $fcSrc
    if ($LASTEXITCODE -ne 0) { throw 'Testclient bouwen mislukt' }
}

$rows = @()
if (-not $StaticOnly) {
    if (-not (Test-Path (Join-Path $root 'plugins\RubberbandPlugin\RubberbandPlugin.dll'))) { throw 'Plugin niet gebouwd (plugins-src\RubberbandPlugin\build.ps1)' }
    foreach ($entry in $Tracks) {
        $track, $layout = $entry.Split(':')
        $label = if ($layout) { "$track ($layout)" } else { $track }
        Write-Host "== Proefrit $label"
        $env:TESTSET_SERVER = $srv
        $env:TESTSET_BIN = $root
        $env:TESTSET_CFG = $cfg
        $env:TESTSET_TRACK = $track
        $env:TESTSET_LAYOUT = $layout
        $prep = Invoke-CargoTest 'testset_prepare'
        $prepInfo = ($prep | Where-Object { $_ -match '^(rijlijnen|hints|waarschuwing):' }) -join ' | '
        if ($AiExtend) {
            # AI extend aan: sleutel in het plugin-document van de testserver (testset\cfg blijft ongewijzigd)
            $xcfg = Join-Path $srv 'cfg\extra_cfg.yml'
            $lines = Get-Content $xcfg
            $at = ($lines | Select-String -Pattern '^!RubberbandConfiguration').LineNumber
            if (-not $at) { throw 'RubberbandConfiguration niet gevonden in extra_cfg.yml' }
            $lines = @($lines | Where-Object { $_ -notmatch '^(AiExtend|DebugOverlay|DirectorEnabled|LearnOvertakeSpots|DirectorEventLog):' })
            # debug-overlay ook aan: controleert dat het clientscript geregistreerd wordt (zonder client messages geen data)
            $extra = @('AiExtend: true', 'DebugOverlay: true', 'DirectorEventLog: true')
            if ($NoDirector) { $extra += 'DirectorEnabled: false', 'LearnOvertakeSpots: false' }
            $lines = $lines[0..($at - 1)] + $extra + $lines[$at..($lines.Count - 1)]
            [IO.File]::WriteAllLines($xcfg, [string[]]$lines, (New-Object Text.UTF8Encoding($false)))
        }

        $log = Join-Path $out "logs\$track.log"
        $flog = Join-Path $out "logs\$track.fakeclient.log"
        $p = Start-Process -FilePath (Join-Path $srv 'AssettoServer.exe') -WorkingDirectory $srv -RedirectStandardOutput $log -RedirectStandardError "$log.err" -PassThru -WindowStyle Hidden
        $ready = $false
        for ($i = 0; $i -lt 240 -and -not $p.HasExited; $i++) {
            Start-Sleep -Milliseconds 500
            if ((Get-Content $log -Raw -ErrorAction SilentlyContinue) -match 'Starting update loop') { $ready = $true; break }
        }
        $f = $null; $f2 = $null
        $flog2 = Join-Path $out "logs\$track.fakeclient2.log"
        if ($ready) {
            $rest = [Math]::Max(10, $Seconds - 70)
            $f = Start-Process -FilePath 'dotnet' -ArgumentList "`"$fake\FakeClient.dll`" `"$fake\bundle`" `"$srv`" 9600 $Car 150:40,90:30,170:$rest 0 0 1" -RedirectStandardOutput $flog -RedirectStandardError "$flog.err" -PassThru -WindowStyle Hidden
            if ($Clients -ge 2) {
                # tweede speler op de andere helft van de baan; even wachten zodat de UDP-koppeling niet door elkaar loopt
                Start-Sleep -Seconds 4
                $rest2 = [Math]::Max(10, $rest - 4)
                $f2 = Start-Process -FilePath 'dotnet' -ArgumentList "`"$fake\FakeClient.dll`" `"$fake\bundle`" `"$srv`" 9600 $Car 150:40,90:30,170:$rest2 0 0.5 2" -RedirectStandardOutput $flog2 -RedirectStandardError "$flog2.err" -PassThru -WindowStyle Hidden
                Start-Sleep -Seconds ($Seconds + 1)
            } else {
                Start-Sleep -Seconds ($Seconds + 5)
            }
        }
        foreach ($c in @($f, $f2)) { if ($c -and -not $c.HasExited) { Stop-Process -Id $c.Id -Force; $c.WaitForExit(15000) | Out-Null } }
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
        # wachten tot de exe echt dicht is, anders kan de volgende baan hem niet overschrijven
        $p.WaitForExit(30000) | Out-Null
        Start-Sleep -Seconds 2

        # ---- log uitlezen
        $text = Get-Content $log -ErrorAction SilentlyContinue
        $sum = @{ errors = 0; overtake = 0; yield = 0; ret = 0; defend = 0; failed = 0; danger = 0; sep = 0; corner = 0; boost = 0; yellow = 0; samples = 0; pace = @(); learned = 0; collisions = 0 }
        $hints = '-'; $spline = '-'
        $around = @{}; $chaseStarts = 0; $chaseSamples = 0; $intervals = @{}
        $tel = @{ spawn = @(); closing = @(); catch = @(); follow = @(); defP = 0; defA = 0; spawnAhead = 0; spawnBehind = 0 }
        $inv = [Globalization.CultureInfo]::InvariantCulture
        $ext = @{ on = $false; st = @(@(), @(), @(), @(), @(), @(), @()); rear = 0; follow = 0; spawn = 0; spawnDiff = @(); floor = 0; ok = 0; abort = 0; outside = 0; rec = 0; side = '-' }
        $dir = @{ on = '-'; claims = 0; denied = 0; dT = 0; dG = 0; dS = 0; failed = 0; defDenied = 0; capped = 0; coh = 0; swaps = 0; claimed = 0; player = 0; groups = @(); spots = '-'; loaded = '-'; events = 0 }
        foreach ($l in $text) {
            if ($l -match 'AI extend layers:') { $ext.on = $true }
            if ($l -match 'aiExtend states: driving=(\d+)% following=(\d+)% pressuring=(\d+)% attacking=(\d+)% defending=(\d+)% yielding=(\d+)% recovering=(\d+)% \| rearEnd=(\d+) follow=(\d+) spawnMatched=(\d+) spawnSpeedDiff=(-?[\d.]+|-) km/h approachFloor=(\d+).*overlap ok=(\d+) aborted=(\d+) outside=(\d+).*recoveries=(\d+)') {
                for ($k = 0; $k -lt 7; $k++) { $ext.st[$k] += [int]$Matches[$k + 1] }
                $ext.rear += [int]$Matches[8]; $ext.follow += [int]$Matches[9]; $ext.spawn += [int]$Matches[10]
                if ($Matches[11] -ne '-') { $ext.spawnDiff += [double]::Parse($Matches[11], $inv) }
                $ext.floor += [int]$Matches[12]; $ext.ok += [int]$Matches[13]; $ext.abort += [int]$Matches[14]; $ext.outside += [int]$Matches[15]; $ext.rec += [int]$Matches[16]
            }
            if ($l -match 'aiExtend: active=\S+ .*\| total ignoredTicks=(\d+) ignoredCars=(\d+) sideOvertakes=(\d+) sidePasses=(\d+) sideGiveUps=(\d+)') {
                $ext.side = "zijwaarts $($Matches[3]) (gelukt $($Matches[4]), opgegeven $($Matches[5])), obstakel genegeerd $($Matches[1]) ticks / $($Matches[2]) auto's"
            }
            if ($l -match 'director: enabled=(\S+) groups=([\d.]+) attackClaims=(\d+) claimsDenied=(\d+) \(target=(\d+) group=(\d+) spot=(\d+)\) claimsFailed=(\d+) defendsDenied=(\d+) pressureCapped=(\d+) cohesion=(\d+) swaps=(\d+) claimedPasses=(\d+) playerPasses=(\d+) .*\| (spots .*)$') {
                $dir.on = $Matches[1]; $dir.groups += [double]::Parse($Matches[2], $inv); $dir.claims += [int]$Matches[3]; $dir.denied += [int]$Matches[4]
                $dir.dT += [int]$Matches[5]; $dir.dG += [int]$Matches[6]; $dir.dS += [int]$Matches[7]; $dir.failed += [int]$Matches[8]; $dir.defDenied += [int]$Matches[9]
                $dir.capped += [int]$Matches[10]; $dir.coh += [int]$Matches[11]; $dir.swaps += [int]$Matches[12]; $dir.claimed += [int]$Matches[13]; $dir.player += [int]$Matches[14]; $dir.spots = $Matches[15]
            }
            if ($l -match 'overtake spots loaded from .*: (\d+)/(\d+) bins') { $dir.loaded = "$($Matches[1])/$($Matches[2]) vakjes" }
            if ($l -match 'director event:') { $dir.events++ }
            if ($l -match 'telemetry: spawn dist=(-?[\d.]+|-).*? ahead=(\d+) behind=(\d+).*closing@50-150m=(-?[\d.]+|-).*closing@catch\(50m\)=(-?[\d.]+|-).*aiBehindGap=(-?[\d.]+|-).*defend vsPlayer=(\d+) vsAi=(\d+)') {
                if ($Matches[1] -ne '-') { $tel.spawn += [double]::Parse($Matches[1], $inv) }
                $tel.spawnAhead += [int]$Matches[2]; $tel.spawnBehind += [int]$Matches[3]
                if ($Matches[4] -ne '-') { $tel.closing += [double]::Parse($Matches[4], $inv) }
                if ($Matches[5] -ne '-') { $tel.catch += [double]::Parse($Matches[5], $inv) }
                if ($Matches[6] -ne '-') { $tel.follow += [double]::Parse($Matches[6], $inv) }
                $tel.defP += [int]$Matches[7]; $tel.defA += [int]$Matches[8]
            }
            if ($l -match 'around (\S+): ai300m avg=([\d.]+) min=(\d+) max=(\d+) ai100m avg=([\d.]+) ahead=(\d+)% chaseStarts=(\d+) chasingSamples=(\d+)') {
                $who = $Matches[1]
                $intervals[$who] = 1 + [int]$intervals[$who]
                # eerste 20 s overslaan: dan zijn de spelers nog aan het verbinden en spawnt de AI nog
                if ($intervals[$who] -gt 2) {
                    if (-not $around.ContainsKey($who)) { $around[$who] = @{ avg = @(); min = 999; max = 0; near = @(); ahead = @() } }
                    $a = $around[$who]
                    $a.avg += [double]::Parse($Matches[2], [Globalization.CultureInfo]::InvariantCulture)
                    $a.min = [Math]::Min($a.min, [int]$Matches[3]); $a.max = [Math]::Max($a.max, [int]$Matches[4])
                    $a.near += [double]::Parse($Matches[5], [Globalization.CultureInfo]::InvariantCulture)
                    $a.ahead += [int]$Matches[6]
                }
                # de tellers zijn voor de hele server: alleen van speler 1 optellen, anders dubbel
                if ($who -eq 'RubberbandTester') { $chaseStarts += [int]$Matches[7]; $chaseSamples += [int]$Matches[8] }
            }
            if ($l -match '\[\d\d:\d\d:\d\d (ERR|FTL)\]' -or $l -match 'Exception') { $sum.errors++ }
            if ($l -match 'Collision between') { $sum.collisions++ }
            if ($l -match 'track hints: (\d+) speed section\(s\), (\d+) danger') { $hints = "$($Matches[1]) snelheid, $($Matches[2]) gevaar" }
            if ($l -match 'RubberbandPlugin spline: (\d+) points, (\d+) in corners.*, (\d+) with an adjacent lane') { $spline = "$($Matches[1]) pt, $($Matches[3]) met buurlijn" }
            if ($l -match 'samples=(\d+).*avgPace=([\d.]+).*cornerBrake=(\d+) cornerBoost=(\d+) separation=(\d+) yellow=(\d+) learnedPoints=(\d+)') {
                $sum.samples += [int]$Matches[1]; $sum.corner += [int]$Matches[3]; $sum.boost += [int]$Matches[4]; $sum.sep += [int]$Matches[5]; $sum.yellow += [int]$Matches[6]; $sum.learned = [int]$Matches[7]
                if ([double]$Matches[2] -gt 0) { $sum.pace += [double]::Parse($Matches[2], [Globalization.CultureInfo]::InvariantCulture) }
            }
            if ($l -match 'overtake=(\d+) yield=(\d+) returnToLane=(\d+) defend=(\d+) (?:defendSide=(\d+) )?failed=(\d+) postponed=\d+ dangerBlocked=(\d+)') {
                $sum.overtake += [int]$Matches[1]; $sum.yield += [int]$Matches[2]; $sum.ret += [int]$Matches[3]; $sum.defend += [int]$Matches[4] + [int]$Matches[5]; $sum.failed += [int]$Matches[6]; $sum.danger += [int]$Matches[7]
            }
        }
        $connected = (Get-Content $flog -Raw -ErrorAction SilentlyContinue) -match 'handshake response id=0x3E'
        if ($Clients -ge 2) { $connected = $connected -and ((Get-Content $flog2 -Raw -ErrorAction SilentlyContinue) -match 'handshake response id=0x3E') }
        $perPlayer = @($around.Keys | Sort-Object | ForEach-Object {
            $a = $around[$_]
            '{0}: {1:N1} ({2}-{3}), binnen 100 m {4:N1}, {5:N0}% voor' -f ($_ -replace 'RubberbandTester', 'speler'), ($a.avg | Measure-Object -Average).Average, $a.min, $a.max, ($a.near | Measure-Object -Average).Average, ($a.ahead | Measure-Object -Average).Average
        }) -join '<br>'
        if (-not $perPlayer) { $perPlayer = '-' }
        $saved = @(Get-ChildItem (Join-Path $srv 'rubberband_learned') -Recurse -Filter '_all.rbl' -ErrorAction SilentlyContinue |
            Where-Object { $_.LastWriteTime -gt (Get-Date).AddSeconds(-$Seconds - 30) }).Count -gt 0
        $pace = if ($sum.pace.Count) { '{0:N2}' -f (($sum.pace | Measure-Object -Average).Average) } else { '-' }
        $cornerPct = if ($sum.samples) { '{0:N0}%' -f (100.0 * $sum.corner / $sum.samples) } else { '-' }
        $sepPct = if ($sum.samples) { '{0:N1}%' -f (100.0 * $sum.sep / $sum.samples) } else { '-' }
        $verdict = if (-not $ready) { 'server niet gestart' } elseif (-not $connected) { 'testclient niet verbonden' } elseif ($sum.errors -gt 0) { 'fouten' } elseif ($sum.samples -eq 0) { 'geen AI' } elseif ($sum.failed -gt 0) { 'mislukte wissels' } else { 'ok' }
        $rows += [pscustomobject]@{
            Baan = $label; Oordeel = $verdict; Fouten = $sum.errors; Spline = $spline; Hints = $hints
            Wissels = "inhalen $($sum.overtake), opzij $($sum.yield), verdedigen $($sum.defend), terug $($sum.ret), mislukt $($sum.failed), gevaar $($sum.danger)"; Racecraft = "bochtboost $($sum.boost), geel $($sum.yellow)"
            Separation = $sepPct; Bochtrem = $cornerPct; Botsingen = $sum.collisions; Pace = $pace
            Geleerd = "$($sum.learned) pt, opgeslagen: $(if ($saved) { 'ja' } else { 'nee' })"; Voorbereiding = $prepInfo
            PerSpeler = $perPlayer; Achtervolgen = "$chaseStarts keer, $chaseSamples samples"
            Telemetrie = ('spawn {0} m ({1} voor, {2} achter), naderen {3} km/h, bij 50 m {4} km/h, AI achter je {5} s, verdedigen speler {6} / AI {7}' -f `
                $(if ($tel.spawn.Count) { '{0:N0}' -f ($tel.spawn | Measure-Object -Average).Average } else { '-' }), $tel.spawnAhead, $tel.spawnBehind,
                $(if ($tel.closing.Count) { '{0:N0}' -f ($tel.closing | Measure-Object -Average).Average } else { '-' }),
                $(if ($tel.catch.Count) { '{0:N0}' -f ($tel.catch | Measure-Object -Average).Average } else { '-' }),
                $(if ($tel.follow.Count) { '{0:N2}' -f ($tel.follow | Measure-Object -Average).Average } else { '-' }), $tel.defP, $tel.defA)
            Extend = $(if (-not $ext.on) { 'uit' } else {
                $names = 'rijden', 'volgen', 'druk', 'aanval', 'verdedig', 'opzij', 'herstel'
                $st = @(for ($k = 0; $k -lt 7; $k++) { if ($ext.st[$k].Count) { '{0} {1:N0}%' -f $names[$k], ($ext.st[$k] | Measure-Object -Average).Average } }) -join ', '
                "toestanden: $st<br>achteropregel $($ext.rear), volgafstand $($ext.follow), spawn op spelersnelheid $($ext.spawn) (verschil vooraf $(if ($ext.spawnDiff.Count) { '{0:N0}' -f ($ext.spawnDiff | Measure-Object -Average).Average } else { '-' }) km/h), naderingsvloer $($ext.floor)<br>overlap ok $($ext.ok) / afgebroken $($ext.abort) / buitenom $($ext.outside), herstel na fout $($ext.rec)<br>$($ext.side)<br>racedirecteur $($dir.on): groepen $(if ($dir.groups.Count) { '{0:N1}' -f ($dir.groups | Measure-Object -Average).Average } else { '-' }), claims $($dir.claims), geweigerd $($dir.denied) (doel $($dir.dT) / groep $($dir.dG) / plek $($dir.dS)), mislukt $($dir.failed), verdedigen geweigerd $($dir.defDenied), druk begrensd $($dir.capped), cohesie $($dir.coh)<br>inhaalmomenten $($dir.swaps) (met claim $($dir.claimed), door spelers $($dir.player)), events $($dir.events), geladen $($dir.loaded)<br>$($dir.spots)"
            })
        }
        Write-Host "   $verdict"
    }
}

# ---- rapport
$md = @("# Testset $(Get-Date -Format 'yyyy-MM-dd HH:mm')", '', "Banen: $($Tracks -join ', ')", '')
if ($rows.Count) {
    $md += '## Proefritten', '', "Testclient in $Car, $Seconds s per baan (150 / 90 / 170 km/h).", ''
    $md += '| Baan | Oordeel | Fouten | Spline | Hints | Wissels | Racecraft | Afstandscheck | Bochtrem | Botsingen | Pace | Geleerd |'
    $md += '|---|---|---|---|---|---|---|---|---|---|---|---|'
    foreach ($r in $rows) { $md += "| $($r.Baan) | $($r.Oordeel) | $($r.Fouten) | $($r.Spline) | $($r.Hints) | $($r.Wissels) | $($r.Racecraft) | $($r.Separation) | $($r.Bochtrem) | $($r.Botsingen) | $($r.Pace) | $($r.Geleerd) |" }
    $md += '', "### AI rond elke speler ($Clients testclients, op 0 % en 50 % van de ronde; doel AiPerPlayerTargetCount uit testset\cfg)", ''
    $md += '| Baan | AI binnen 300 m: gemiddeld (min-max) | Achtervolgen na ingehaald worden | Telemetrie (gemiddelden) |'
    $md += '|---|---|---|---|'
    foreach ($r in $rows) { $md += "| $($r.Baan) | $($r.PerSpeler) | $($r.Achtervolgen) | $($r.Telemetrie) |" }
    $md += '', "### AI extend ($(if ($AiExtend) { if ($NoDirector) { 'aan, racedirecteur uit' } else { 'aan' } } else { 'uit' }))", ''
    $md += '| Baan | AI extend |'
    $md += '|---|---|'
    foreach ($r in $rows) { $md += "| $($r.Baan) | $($r.Extend) |" }
    $md += '', '### Voorbereiding', ''
    foreach ($r in $rows) { $md += "- **$($r.Baan)**: $($r.Voorbereiding)" }
    $md += ''
}
$md += (Get-Content (Join-Path $out 'banen.md') | Select-Object -Skip 1 | ForEach-Object { $_ -replace '^# ', '## ' })
$md += '', (Get-Content (Join-Path $out 'autos.md') | ForEach-Object { $_ -replace '^# ', '## ' })
$md | Set-Content (Join-Path $out 'rapport.md') -Encoding utf8
Write-Host "Klaar: $(Join-Path $out 'rapport.md')"
