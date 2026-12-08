# RubberbandPlugin (AssettoServer 0.0.54)

[English](README.md) · **Nederlands**

Laat AI-auto's racen in plaats van verkeer spelen: AI vóór de speler wacht, AI achter de speler komt terug. Met een moeilijkheidsgraad van Easy tot Impossible, en realistische verschillen tussen auto's (vermogen, gewicht, grip).

## Via de wrapper (aanbevolen)

- Tab **Plugins**: alle plugins aan/uit, installeren of bijwerken vanuit de bronmap (`<projectroot>/plugins/`).
- Tab **🏁 Rubberband AI**:
  - **Modus** per server: *Free roam (verkeer)* = plugin uit, je eigen verkeersinstellingen. *Race (rubberband)* = plugin aan + race-AiParams (`advanced::RACE_PRESET`) + spawn-afstand. Bij overschakelen naar race bewaart de wrapper je verkeerswaarden als commentaarregel `# wrapper-traffic: K=V;…` in de plugin-config; terug naar free roam zet ze terug.
  - **Profiel** Track day / Race / Hotlap: zet moeilijkheid, coureurs, blauwe vlag, fouten, inhalen, eigen rijlijn en spawn-afstand in één keer (zie "Profielen"). Pas je daarna iets aan, dan toont de tab "aangepast".
  - **Moeilijkheid** Easy / Medium / Hard / Expert / Impossible / Custom
  - **Coureurs**: verschil tussen coureurs (`PersonalitySpread`) en agressie × (`AggressionMultiplier`)
  - **Blauwe vlag**: AI maakt baan voor snellere spelers van achteren
  - **Spawnen**: schuifje "AI verschijnt vanaf zoveel meter vóór je" (30–400 m). Zet `MinSpawnDistancePoints` (= afstand ÷ meters per splinepunt), `MaxSpawnDistancePoints` (×3), `SpawnSafetyDistanceToPlayerMeters` (70%) en `PlayerRadiusMeters`. Meters per punt leest de wrapper uit de fast_lane.ai van de server.
  - **Letten op de speler**: bredere detectie (zie hieronder)
  - **Smarter AI** (experimenteel, per optie): inhalen, eigen rijlijn per coureur, slipstream, fouten (rem/tractie)
  - **Extra rijlijnen** (experimenteel): 0–3 offset-kopieën van de spline
  - **Auto's**: automatisch uit `ui/ui_car.json` (pk, kg, topsnelheid, grip uit tags), per auto aan te passen, plus tabel "Verwacht AI-tempo"
  - geavanceerd: afstanden, nearest/groepsgemiddelde, snelheidsgrenzen, wachttijd/ruimte bij inhalen
- Een ingeschakelde plugin die niet in de servermap staat geeft een foutmelding met de knop "Plugins installeren".

## Letten op de speler

AssettoServer ziet een speler alleen in een kegel van ±14° recht vooruit (`FindClosestPlayerObstacle`, `GetAngleToCar` 166–194°). Neem je de binnenbocht, dan rijdt de AI erop in. De plugin kijkt breder: een zone van `AwarenessWidthMeters` links/rechts, vooruit tot `6 m + naderingssnelheid × AwarenessLookaheadSeconds + remweg`, en ook naast de AI (overlap). Zit je daarin en is de AI sneller, dan zet de plugin de doelsnelheid **direct** (zonder rate-limit) op jouw snelheid langs de rijrichting (×0,85 dichtbij, ×0,95 verder weg). Naast je: de AI trekt niet op.

- Werkt: remmen en niet doordrukken. Getest: de testclient rijdt 2,5 m naast de spline (binnenlijn); de zone grijpt in zodra AI hem nadert.
- Werkt niet: uitwijken of ruimte geven. AI rijdt op een vaste lijn; zijwaarts bewegen kan alleen via een rijbaanwissel (zie inhalen).
- Met extra rijlijnen wordt de breedte begrensd op 85% van de tussenafstand, anders remt AI op de buurlijn onnodig.
- Reactietijd: plugin-tick 50 ms + obstacle-detectie van AssettoServer (~100 ms).

## Coureurs (persoonlijkheid)

Elke AI krijgt bij elke (re)spawn (herkend via `SpawnCounter`) een eigen karakter, met spreiding `PersonalitySpread` (0 = iedereen gelijk, 1 = grote verschillen; driehoeksverdeling, de meesten zitten dicht bij het midden):

| | Spreiding bij 1,0 | Midden | Effect |
|---|---|---|---|
| Skill | ±6% | 1,0 | vermenigvuldigt het tempo (`skill × autoverhouding`); hoge skill = iets minder fouten |
| Agressie | ±0,35 | per moeilijkheid × `AggressionMultiplier` | agressief: minder marge bij remmen voor spelers (0,85/0,95 ± 0,05), minder afremmen als hij voorligt (slowdown × 1,3 − 0,6·agressie), kortere inhaal-cooldown, eerder "vast" achter een AI, minder inhouden bij blauwe vlag |
| Voorzichtigheid | ±0,35 | per moeilijkheid | voorzichtig: spelerzone breder en verder vooruit (× 0,8 + 0,4·voorzichtigheid), minder fouten (× 1,5 − voorzichtigheid) |

Midden agressie/voorzichtigheid: Easy 0,30/0,75 · Medium 0,45/0,60 · Hard 0,60/0,50 · Expert 0,70/0,40 · Impossible 0,85/0,30 · Custom 0,5/0,5. Staat in `Difficulty.cs` en `rubberband.rs` (`Difficulty::personality`).

Getest: bij elke spawn een nieuw karakter (logteller `newPersonalities`), gemiddelden volgen de instellingen (Easy × 0,5 → gemiddelde agressie 0,15). Of het verschil in een echte client voelbaar is: niet getest.

### Karakter per auto en globaal in de wrapper

Het karakter staat in de wrapper, niet per server: `ai_character` in `wrapper_settings.json` (code: `assetto_gui_wrapper/src/ai/character.rs`). De tab Rubberband AI toont het in de kaart **Coureurs** met de badge "geldt voor alle servers". De rest van de tab blijft per server.

- Globaal: `PersonalitySpread`, `AggressionMultiplier`, `DriverTypes`.
- Per soort auto (uit `ui_car.json`, zelfde indeling als de grip-schatting): Race +0,15 agressie / −0,05 voorzichtigheid, Street −0,10 / +0,10, Drift +0,10 / −0,10, Vintage −0,05 / +0,15. Aanpasbaar.
- Per automodel een eigen karakter (agressie, voorzichtigheid, tempo %) dat voor de soort gaat.
- De wrapper schrijft het per auto in `Cars` (`Category`, `AggressionOffset` −0,5..0,5, `CautionOffset` −0,5..0,5, `SkillOffsetPercent` −10..10) bij het openen van de tab en bij Start. Profielen (Track day, Race, Hotlap) laten de persoonlijkheid staan.
- In de plugin: agressie-midden = (moeilijkheid + `AggressionOffset`) × `AggressionMultiplier`, voorzichtigheid-midden = moeilijkheid + `CautionOffset`, tempo × (1 + `SkillOffsetPercent`/100). Daarna komt de spreiding en, als `DriverTypes` aan staat, het coureurstype.
- Oude configs zonder `Category`: de soort wordt geschat uit `GripFactor`.
- Getest: server accepteert de velden, het log toont per auto `character Race aggression +0.40 caution -0.20 pace +3.0%`. Een auto die niet in `Cars` staat krijgt geen karakter (de wrapper zet alle auto's van de server erin).

## Blauwe vlag (`Yielding`)

Speler achter de AI (tot `YieldDistanceMeters`, tot naast de AI, < 10 m zijwaarts, zelfde richting) en minstens `YieldSpeedDifferenceKph` sneller (0 = altijd): de AI zakt naar `YieldSlowdownPercent` onder zijn doelsnelheid (× kalmte, dus agressieve coureurs houden minder in). Dat houdt 1,5 s aan nadat de speler weg is. Met extra rijlijnen en `YieldLaneChange` wisselt de AI naar de buurlijn die verder van de speler af ligt.

Insluiten voorkomen: een wissel (elk type) gaat alleen door als er geen speler op de doellijn rijdt (zijwaarts < 0,8 × rijlijnafstand, van 25 m erachter tot 1,5 × vrije ruimte ervoor) en er geen speler binnen `OvertakeClearanceMeters` van het doelpunt zit (uitgezonderd de speler voor wie de AI opzij gaat, zolang die niet op de doellijn rijdt). Naast een speler blijft de bestaande spelerzone gelden: de AI trekt niet op.

- Getest met 2 extra rijlijnen: yield-starts en yield-wissels in de log, 0 mislukt. Zonder rijlijnen: alleen inhouden, 0 wissels.
- Niet getest: of het met een echte client prettig voelt; de zijwaartse wissel is een sprong van één rijlijn.

## Smarter AI (experimenteel)

| Optie | Hoe | Werkt | Werkt niet / let op |
|---|---|---|---|
| **Inhalen** (`SmartOvertaking`) | AI die vastzit (`ClosestAiObstacleDistance` 0–35 m; -1 = geen voorligger, telde eerder per ongeluk ook als vast, nu gerepareerd) en > 10% onder zijn doelsnelheid (± agressie) springt naar een vrije buur-rijlijn (`SplinePoint.LeftId/RightId`, zelfde richting). Via reflection: private setter van `CurrentSplinePointId` (werkt `SlowestAiStates` bij), `_currentVecLength/_currentVecProgress`, `_junctionEvaluator.Clear()`, `CalculateTangents()`. Uitgevoerd in `ACServer.Update` (zelfde thread als `AiState.Update`). Vrij = geen AI binnen `OvertakeClearanceMeters`, geen speler binnen 1,3× die afstand. | Getest (na de fix): enkele wissels per minuut met 2 extra lijnen, 0 mislukt. De oude 14–15/min kwam grotendeels door de -1-bug. | Alleen met extra rijlijnen. In de client verspringt de auto zijwaarts (één rijlijn) binnen 1–2 positie-updates: geen stuurbeweging. Spelers worden niet ingehaald via wissels (alleen AI). Niet met een echte client bekeken. |
| **Eigen rijlijn** (`PreferredLanes`) | Bij de eerste keer dat er meer rijlijnen zijn kiest elke coureur willekeurig een voorkeurslijn (index van links: basislijn of een `fast_lane_rbN.ai`). Na `ReturnToLaneSeconds` sinds de laatste wissel, zonder AI binnen 50 m vóór zich, niet in een bocht en niet tijdens blauwe vlag, schuift hij één lijn richting die voorkeur (vrij-check zoals hierboven). Bij inhalen probeert hij eerst de kant van zijn voorkeur. | Getest: logteller `returnToLane` loopt op, 0 mislukt. Zonder extra rijlijnen doet het niets (getest: 0 wissels). | Elke stap is een zijwaartse sprong; met korte wachttijd ziet het veld er onrustig uit. Lijnen buiten de baan (smalle stukken) gelden ook als voorkeurslijn. |
| **Slipstream** | Op rechte stukken (radius > 250 m) binnen `SlipstreamDistanceMeters` achter een auto (AI of speler, < 1,8 m zijwaarts): +`SlipstreamBoostPercent`. | Getest: grijpt in. | Zonder extra rijlijnen loopt AI in maar remt dan voor de voorganger (AssettoServer). |
| **Fouten** (`Mistakes`, met `BrakeMistakes` / `TractionMistakes`) | Twee types, één worp per bocht per type. Kans per bocht = moeilijkheidsfactor (Easy 1,2 · Medium 0,6 · Hard 0,3 · Expert 0,12 · Impossible 0) × `MistakeFrequency` ÷ 10 × (1,5 − voorzichtigheid) × skillfactor, max 90%. Bocht = splinepunt met `Radius` < `CornerRadiusMeters` (90). **Remfout**: komt er binnen 1,5 s rijden (25–90 m) een bochtpunt en is de AI > 54 km/h, dan zakt hij 0,9–1,8 s naar 55–72% van zijn snelheid. **Tractiefout**: bij het verlaten van een bocht (straal weer > 1,5 × grens) groeit de snelheid 1,5–2,8 s lang maar met 25–50% van `AiAcceleration`, vanaf 93% van de snelheid. | Getest: beide tellers lopen op (Mettet: 1197 van 4344 punten zijn "bocht"). | Alleen tijdverlies. Over de limiet gaan, van de baan raken of spinnen kan niet: AI volgt de spline zonder fysica en de bochtsnelheid begrenst AssettoServer zelf. Alleen als er een speler in bereik is. |

## AI extend (experimenteel, `AiExtend`, standaard uit)

Eén schakelaar voor een proeflaag. Uit = de plugin werkt exact zoals zonder deze laag. Code: `AiExtend.cs` (zijwaarts inhalen), `AiExtendLayers.cs` (lagen), `AiExtendOverlay.cs` (debug-overlay). Reservekopie van de basis: `backups/ai-extend-basis-2026-11-22/`.

| Onderdeel | Sleutels | Wat |
|---|---|---|
| Achteropregel | `AntiRearEnd`, `RearEndClosingKph` (15), `RearEndDistanceMeters` (20) | Auto in onze lijn (±1,6 m) binnen Y m en we naderen sneller dan X: direct remmen naar zijn snelheid. |
| Volgafstand | `FollowSeconds` (0,5) | Gap in seconden × (1,2 − 0,4 × agressie), 0,3–1 s. Niet tijdens aanval of achtervolgen. |
| Spawnen op spelersnelheid | `SpawnAtPlayerSpeed`, `SpawnMatchSeconds` (6) | Nieuwe AI start (via CurrentSpeed-setter) en rijdt N s op 95–100% van de dichtstbijzijnde speler in dezelfde richting. |
| Niet wachten, niet te traag | `NoSlowdownMeters` (150), `MaxApproachKph` (20) | Geen rubberband-afremmen voor AI vóór een speler binnen 150 m; binnen 300 m op een recht stuk nooit trager dan speler − 20 km/h. |
| Toestandsmodel | (altijd) | Rijden, Volgen, DrukZetten, Aanvallen, Verdedigen, OpzijGaan, Herstellen per AI. Geen acties tijdens Herstellen, niet verdedigen tijdens Aanvallen. Telemetrie per toestand. |
| Overlap | `RequireOverlap` | Zijwaartse aanval aan de binnenkant: vlak voor insturen moet de neus ter hoogte van de spiegel zijn (≤ halve autolengte achter zijn neus), anders afbreken en terugzakken. |
| Zijwaarts inhalen | `ObstacleSideClearanceMeters` (2,2), `SideAttackBoostPercent` (5), `PlayersInTrackSpace` | +5% zodra hij vrij naast de ander rijdt, tot 30 s tijd, terugmarge 12 m (minder als hij wegrijdt). Spelers in de check langs en naast de baan. |
| Remzone | `NoMoveUnderBraking` | Geen zijwaartse beweging, wissel of verdediging zodra de remcurve onder de snelheid zakt; bij terugkeren een autobreedte vrij. |
| Lijntrouw | `LineDisciplinePercent` (100) | ≥ 50%: terug naar de rijlijn die het dichtst bij de basislijn ligt (rubberband_track.txt) i.p.v. een willekeurige voorkeurslijn; sneller terug. |
| Fouten met herstel | `MistakeRecovery` | Na een remfout 1–2 m wijd (binnen de baanranden) en een trage uitgang (40–60% acceleratie), dan terug. |
| Coureurstypes | `DriverTypes` | Late remmer (remmen 1,06×, fouten 1,3×), Soepel (0,98×, 0,6×), Voorzichtig (0,94×, 0,8×, bochten 0,97×), Agressief (1,03×, 1,2×, +0,3 agressie). |
| Rubberband via vaardigheid | `SkillRubberband`, `RubberbandVisibility` (0,5) | Eerst bochtsnelheid en remmen ±3–5%, de rest op topsnelheid; volle werking op 150 m. |
| Debug-overlay | `DebugOverlay` | Lua-script via `CSPServerScriptProvider.AddScript`, data via een OnlineEvent (`rbExtendDebug`) elke 250 ms: toestand, type en doelzijpositie boven elke AI. Vereist `EnableClientMessages: true`. |

Logregels: `RubberbandPlugin AI extend layers: ...` (bij start) en per periode `RubberbandPlugin aiExtend states: ...` en `RubberbandPlugin aiExtend: active=...`. Testset: `.\testset.ps1 -AiExtend`.

### Zijwaarts inhalen: obstakels in baanruimte

AssettoServer ziet een AI op dezelfde rijlijn altijd als obstakel (`AiState.SplineLookahead` pakt `SlowestAiStates[punt]`), ook als hij er met de vrije zijpositie naast rijdt. Daardoor kon een AI niet inhalen door alleen opzij te gaan.

- Harmony werkt hier niet: AssettoServer.exe is een single-file app met de JIT ingebakken, en Harmony (MonoMod) zoekt een losse `clrjit.dll` ("Could not locate clrjit library", getest met Lib.Harmony 2.4.2). Daarom zonder patch, via reflection (`AiExtend.cs`).
- Tijdens een zijwaartse aanval doet de plugin de obstakelcheck in baanruimte: dezelfde spline-walk over `SlowestAiStates` en hetzelfde bereik als AssettoServer (s), en d = verschil van de zij-offsets (nu én doel). Is elke auto in bereik meer dan `ObstacleSideClearanceMeters` (2,2 m) opzij, dan zet de plugin `AiState._ignoreObstaclesUntil` een paar ticks vooruit (elke tick vernieuwd) en bepaalt hij zelf `MaxSpeed`: normale doelsnelheid, remcurve voor bochten en een spelercheck zoals die van AssettoServer (kegel ±14°). Staat er wel een auto in de weg, dan stopt het vernieuwen en neemt AssettoServer het binnen een paar ticks weer over.
- Inhalen: geen vrije rijlijn bij een aanval op een AI → zijwaartse aanval (`TrySideAttack`): naar de binnenkant van de volgende bocht, anders de kant met ruimte, binnen de baanranden hier en 60 m verder. De AI houdt die positie tot de ingehaalde auto ruim 12 m achter hem rijdt (AssettoServer remt hard binnen 8–12 m) en gaat dan terug naar de lijn. Lukt het niet in de geplande tijd, dan laat hij zich eerst terugzakken.
- `AiSeparation` gebruikt bij AI extend de kleinste van `AiSideGapMeters` en de zijafstand, en rekent de zij-doelen mee.
- Spelers (`FindClosestPlayerObstacle`, kegel ±14°) zijn niet aangepast.
- Ontbreken de interne velden (andere AssettoServer-versie), dan staat er een waarschuwing in de log en rijdt de AI zoals voorheen.
- Logregel: `RubberbandPlugin aiExtend: active=True ignoredObstacleTicks=… ignoredObstacleCars=… bypassBlocked=… sideOvertakes=… sidePasses=… sideGiveUps=… sideNoRoom=… | total …`.

### Racedirecteur en inhaalplekken (`Director.cs`, `OvertakeSpots.cs`)

Alles op de timer-thread, elke tick (standaard 50 ms).

- **Racevolgorde**: alle auto's (AI en spelers) gesorteerd op baanpositie in meters langs de basislijn (de meest linkse rijlijn in deze richting; spelers via `WorldToSpline`), met rondte-overgang. Per AI: gat voor en achter in seconden, groep (opeenvolgende auto's met gat onder `DirectorGroupGapSeconds`).
- **Inhaalmomenten**: twee buren die van plek wisselen (beide binnen 30 m, 2 m hysterese) = een inhaalactie. Werkt voor AI, spelers en rijlijnwissels.
- **Aanvalsclaim** (`DirectorEnabled`): voor een aanval (rijlijn of zijwaarts) vraagt de AI toestemming. Nee als een andere AI dat doel al aanvalt of de groep al `DirectorMaxAttackersPerGroup` aanvallers heeft. De claim vervalt bij inhalen, opgeven, timeout (rijlijn: nog tot 20 s zolang hij binnen 15 m zit) of respawn.
- **Verdedigen**: alleen met een claim op deze auto of een speler binnen 1 s erachter.
- **Druk op de speler**: maximaal `DirectorPressureCars` AI tegelijk in Druk zetten, Aanvallen of Achtervolgen binnen 80 m achter dezelfde speler; de rest rijdt niet harder dan de speler en valt hem niet aan.
- **Groep bij elkaar**: zonder speler in of vlak achter de groep krijgt een achterblijver tot +`DirectorCohesionPercent` en de kop tot hetzelfde minder. Volgafstand en achteropregel gaan voor.
- **Inhaalplekken** (`LearnOvertakeSpots`): pogingen (claims) en geslaagd (inhaalmoment met claim, telt in het vakje waar de aanval begon) per vakje van 10 m en per kant. Inhaalacties van spelers tellen als poging en geslaagd. Zones: recht stuk plus remzone vóór een bocht tot de apex (bochten uit de splinestraal, minder dan 30 m uit elkaar samengevoegd); de laatste 120 m voor de bocht weegt dubbel. Score (geslaagd + 1) / (pogingen + 2).
  - Slechte zone (score onder 0,5, minstens 3 pogingen): kans tot `OvertakeSpotInfluencePercent` dat de AI daar niet aanvalt, één keer per zone bepaald; agressieve coureurs negeren dat, `OvertakeExplorePercent` probeert toch.
  - Goede zone: aanvalsbereik tot +50 % (bij 100 % invloed).
  - Zijwaarts inhalen: de kant met de beste score vanaf 5 pogingen.
  - Bestand `rubberband_learned\<baan>[-layout]\_overtakes.rbo` (magic `RBO1`, per vakje wereldpositie + tellers), alleen met `PersistLearning`, opslaan elke 60 s en bij stoppen. Bij laden terug via `WorldToSpline`, tellingen × 0,98.
- `DirectorEventLog`: elke inhaalactie en mislukte aanval direct in het log (`director event: ...`).
- Logregel elke periode: `RubberbandPlugin director: enabled=… groups=… attackClaims=… claimsDenied=… (target=… group=… spot=…) claimsFailed=… defendsDenied=… pressureCapped=… cohesion=… swaps=… claimedPasses=… playerPasses=… | total … | spots learning=… zones=… bins=… attempts=… learned=… scoredZones=… avgScore=… explore=… skips=…`.
- Testset: `.\testset.ps1 -AiExtend` (met directeur, events aan) en `.\testset.ps1 -AiExtend -NoDirector`.

## Profielen (alleen in de wrapper)

Knoppen in de tab; ze zetten waarden, de plugin kent geen profielveld.

| | Track day | Race | Hotlap |
|---|---|---|---|
| Moeilijkheid | Easy | Medium | Easy |
| Blauwe vlag | aan: 120 m, +3 km/h, -25% | uit | aan: 200 m, altijd (0 km/h), -40% |
| Fouten | aan | aan | uit |
| Slipstream | uit | aan | uit |
| Inhalen / eigen rijlijn | aan / aan | aan / aan | aan / uit |
| Spawn-afstand | 150 m | 80 m | 300 m |

Gemeenschappelijk: `MistakeFrequency` 1, rem- en tractiefouten aan, opzij bij blauwe vlag aan, `Strength` 1. Het actieve profiel herkent de tab door het profiel op een kopie toe te passen en te vergelijken.

## Extra rijlijnen (experimenteel)

AssettoServer 0.0.54 laadt alle `fast_lane*.ai` uit `<track>/ai/` (niet als er een `fast_lane.aip` ligt) en koppelt punten die `LaneWidthMeters` (±2 m) naast elkaar liggen als buur-rijbanen (`AdjacentLaneDetector`). De wrapper (`src/ai_lanes.rs`) maakt `fast_lane_rbN.ai` (formaat versie -1) op +d, −d, +2d … en zet `LaneWidthMeters = d`.

- Bestanden komen in `<track>/ai/` én, bij een layout, in `<track>/<layout>/ai/`. Zo blijft `provision::mirror_layout_ai` in sync en verwijdert die ze niet.
- De lijnen volgen de ideale lijn op vaste afstand, ook waar de baan smal is (gras/grind). In krappe bochten (radius < offset) kan een lijn vervormen.
- Ook in free roam rijdt verkeer dan over die lijnen. Verwijderen: aantal 0 en "Rijlijnen verwijderen".
- Na genereren de server herstarten (nieuwe spline-cache).

## Handmatig

1. Kopieer `bin/RubberbandPlugin/` naar `<server>/plugins/RubberbandPlugin/` (naast de `AssettoServer.exe` die draait).
2. `EnablePlugins: [RubberbandPlugin]` in `cfg/extra_cfg.yml`.
3. Config onderaan `extra_cfg.yml`, **inclusief `---`** (zonder config gelden de standaardwaarden):
   ```yaml
   ---
   !RubberbandConfiguration
   Difficulty: Hard            # Easy, Medium, Hard, Expert, Impossible, Custom
   Mode: Nearest               # of GroupAverage
   CarPerformanceWeight: 1     # 0 = alle auto's gelijk, 1 = realistisch
   AdjustCarPhysics: true      # optrekken/remmen/bocht per auto en moeilijkheid
   Cars:
   - Model: ks_mazda_mx5_cup
     PowerHp: 160
     WeightKg: 908
     TopSpeedKph: 0            # 0 = schatten uit pk/kg
     GripFactor: 1.15          # 1.0 straat, 1.15 semi-slicks/race, 1.3 slicks
   ```
   Overige opties staan in [RubberbandConfiguration.cs](RubberbandConfiguration.cs). Een config van een uitgeschakelde plugin mag blijven staan; de server start dan gewoon.

## Moeilijkheid

| | Tempo (gelijke auto) | AI achter: sneller tot | AI voor: langzamer tot | Volgt spelersnelheid | Bocht / optrekken / remmen |
|---|---|---|---|---|---|
| Easy | 88% | +10% | -40% | 40% | ×0.92 / ×0.90 / ×0.90 |
| Medium | 96% | +20% | -25% | 60% | ×1.00 / ×1.00 / ×1.00 |
| Hard | 103% | +30% | -12% | 80% | ×1.06 / ×1.10 / ×1.10 |
| Expert | 108% | +40% | -5% | 90% | ×1.12 / ×1.20 / ×1.20 |
| Impossible | 118% | +60% | 0% | 100% | ×1.25 / ×1.40 / ×1.40 |

Presets staan in [Difficulty.cs](Difficulty.cs) en (voor de UI) in `assetto_gui_wrapper/src/rubberband.rs`. Houd die gelijk.

## Hoe het werkt

- **Tempo per AI-auto**: `doel = referentie × skill × autoverhouding × (1 + correctie)`.
  - referentie = normale AI-snelheid, opgeschoven naar de spelersnelheid (volgt spelersnelheid).
  - autoverhouding = (pk/kg AI ÷ pk/kg speler)^⅓ × √(grip AI ÷ grip speler), tot de macht `CarPerformanceWeight`. Rechte stukken zijn luchtweerstand-gelimiteerd (derdemachtswortel), bochten grip-gelimiteerd (wortel).
  - correctie = boost of rem op basis van de afstand langs de rijrichting (deadzone → volle correctie).
  - begrensd door de topsnelheid van de AI-auto (spec of schatting `200 × (pk/kg ÷ 0.176)^⅓` km/h).
- Technisch: AssettoServer gebruikt `AiState.InitialMaxSpeed` elke tick als basis-doelsnelheid. De plugin zet die via reflection (private setter). Respawn wordt herkend via `SpawnCounter`.
- **Fysica per AI-slot**: `EntryCar.AiAcceleration`, `AiDeceleration` en `AiCorneringSpeedFactor` (publiek) worden geschaald met moeilijkheid, √(pk/kg ÷ gemiddelde) en grip. De gemiddelde auto op Medium houdt de waarden uit `extra_cfg.yml`. Bij stoppen zet de plugin alles terug.

Voorbeeld uit de test (speler in MX5 Cup, AI in Fiesta ST/Alfa 155 zonder data → gemiddelde auto):

- Easy: tempo 103% (skill 88% × auto 1,17), AI vóór je remt tot -40%
- Impossible: tempo 138%, nooit afremmen, tot +45 km/h boven normaal

## Logregels

```
RubberbandPlugin started: Difficulty=Hard (skill 103 %, boost +30%, slowdown -12%, blend 0.8) ...
RubberbandPlugin car ks_mazda_mx5_cup: 0.176 hp/kg, grip 1.15, top 200 km/h
RubberbandPlugin [Hard]: players=1 samples=200 inRange=150 faster=95 slower=32 avgDelta=+7.2 km/h avgPace=1.21 factorRange=[-0.12..0.30]
RubberbandPlugin spline: 4344 points, 1197 in corners (radius < 90 m), 4344 with an adjacent lane
RubberbandPlugin drivers: newPersonalities=4 avgSkill=1.004 avgAggression=0.14 avgCaution=0.77 brakeMistakes=1 tractionMistakes=0 yieldStarts=3 yieldSamples=196 laneChanges overtake=0 yield=1 returnToLane=1 failed=0
```

Tellers per logperiode (`LogIntervalSeconds`): `newPersonalities` (spawns), `brakeMistakes`/`tractionMistakes`, `yieldStarts` (nieuwe blauwe-vlagmomenten) en `yieldSamples` (ticks × AI in yield), wissels per type en mislukte wissels.

## Beperkingen

- Afhankelijk van interne namen in 0.0.54 (`AiState.InitialMaxSpeed`, `SpawnCounter`, `EntryCar.GetInitializedStates`). Na een AssettoServer-update opnieuw bouwen en testen.
- "Voor/achter" is een rechte lijn langs de rijrichting, niet langs de spline. Verklein `MaxRangeMeters` op circuits met parallelle stukken.
- Fysica geldt per entry-slot (alle AI-auto's van dat slot), tempo per AI-auto.
- Grip uit tags is een schatting. Pas `GripFactor` aan als een auto te snel of te traag aanvoelt.

## Bouwen (zonder .NET SDK)

```powershell
.\build.ps1
```

Compileert met `csc.exe` uit Visual Studio Build Tools tegen de .NET 8-runtime en assemblies uit `..\..\AssettoServer.exe` (via `tools/Extract.cs`). Output in `bin/RubberbandPlugin/`, en kopie naar `..\..\plugins\RubberbandPlugin\` (bronmap van de wrapper).

## Testen zonder Assetto Corsa

`tools/FakeClient.cs` is een testclient: verbindt, stuurt geldige checksums en rijdt over de AI-spline in fases (`"130:40,40:40"`). Nodig omdat AI alleen rond spelers spawnt. Hoort niet bij de plugin.
