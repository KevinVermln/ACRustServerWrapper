# RubberbandPlugin (AssettoServer 0.0.54)

**English** · [Nederlands](README.nl.md)

Makes AI cars race instead of driving like traffic: AI ahead of the player waits, AI behind the player catches up. With difficulty levels from Easy to Impossible, and realistic differences between cars (power, weight, grip).

## Via the wrapper (recommended)

- **Plugins** tab: enable or disable every plugin, install or update them from the source folder (`<project root>/plugins/`).
- **🏁 Rubberband AI** tab:
  - **Mode** per server: *Free roam (traffic)* = plugin off, your own traffic settings. *Race (rubber band)* = plugin on + race AiParams (`advanced::RACE_PRESET`) + spawn distance. When switching to race, the wrapper stores your traffic values as a comment line `# wrapper-traffic: K=V;…` in the plugin config; switching back to free roam restores them.
  - **Profile** Track day / Race / Hotlap: sets difficulty, drivers, blue flag, mistakes, overtaking, own driving line and spawn distance in one go (see "Profiles"). If you change anything afterwards, the tab shows "custom".
  - **Difficulty** Easy / Medium / Hard / Expert / Impossible / Custom
  - **Drivers**: spread between drivers (`PersonalitySpread`) and aggression × (`AggressionMultiplier`)
  - **Blue flag**: AI makes room for faster players coming from behind
  - **Spawning**: slider "AI appears from this many metres ahead of you" (30–400 m). Sets `MinSpawnDistancePoints` (= distance ÷ metres per spline point), `MaxSpawnDistancePoints` (×3), `SpawnSafetyDistanceToPlayerMeters` (70%) and `PlayerRadiusMeters`. The wrapper reads metres per point from the server's fast_lane.ai.
  - **Player awareness**: wider detection (see below)
  - **Smarter AI** (experimental, per option): overtaking, own driving line per driver, slipstream, mistakes (braking/traction)
  - **Extra driving lines** (experimental): 0–3 offset copies of the spline
  - **Cars**: read automatically from `ui/ui_car.json` (hp, kg, top speed, grip from tags), adjustable per car, plus an "Expected AI pace" table
  - advanced: distances, nearest/group average, speed limits, wait time/room when overtaking
- An enabled plugin that is missing from the server folder gives an error with an "Install plugins" button.

## Player awareness

AssettoServer only sees a player in a cone of ±14° straight ahead (`FindClosestPlayerObstacle`, `GetAngleToCar` 166–194°). If you take the inside line, the AI drives into you. The plugin looks wider: a zone of `AwarenessWidthMeters` left and right, ahead up to `6 m + closing speed × AwarenessLookaheadSeconds + braking distance`, and also beside the AI (overlap). If you are in that zone and the AI is faster, the plugin sets its target speed **immediately** (no rate limit) to your speed along the driving direction (×0.85 close by, ×0.95 further away). Beside you, the AI does not accelerate.

- Works: braking and not pushing on. Tested: the test client drives 2.5 m beside the spline (inside line); the zone kicks in as soon as an AI approaches it.
- Does not work: swerving or giving room. AI drives on a fixed line; moving sideways is only possible via a lane change (see overtaking).
- With extra driving lines, the width is limited to 85% of the line spacing, otherwise AI on the neighbouring line brakes needlessly.
- Reaction time: plugin tick 50 ms + AssettoServer's obstacle detection (~100 ms).

## Drivers (personality)

Every AI gets its own character at every (re)spawn (detected via `SpawnCounter`), with spread `PersonalitySpread` (0 = everyone the same, 1 = large differences; triangular distribution, most drivers stay close to the middle):

| | Spread at 1.0 | Middle | Effect |
|---|---|---|---|
| Skill | ±6% | 1.0 | multiplies the pace (`skill × car ratio`); high skill = slightly fewer mistakes |
| Aggression | ±0.35 | per difficulty × `AggressionMultiplier` | aggressive: less margin when braking for players (0.85/0.95 ± 0.05), less slowing down when ahead (slowdown × 1.3 − 0.6·aggression), shorter overtake cooldown, sooner "stuck" behind an AI, less holding back for a blue flag |
| Caution | ±0.35 | per difficulty | cautious: player zone wider and further ahead (× 0.8 + 0.4·caution), fewer mistakes (× 1.5 − caution) |

Middle aggression/caution: Easy 0.30/0.75 · Medium 0.45/0.60 · Hard 0.60/0.50 · Expert 0.70/0.40 · Impossible 0.85/0.30 · Custom 0.5/0.5. Defined in `Difficulty.cs` and `rubberband.rs` (`Difficulty::personality`).

Tested: a new character at every spawn (log counter `newPersonalities`), averages follow the settings (Easy × 0.5 → average aggression 0.15). Whether the difference is noticeable in a real client: not tested.

### Character per car and globally in the wrapper

The character lives in the wrapper, not per server: `ai_character` in `wrapper_settings.json` (code: `assetto_gui_wrapper/src/ai/character.rs`). The Rubberband AI tab shows it in the **Drivers** card with the badge "applies to all servers". The rest of the tab stays per server.

- Global: `PersonalitySpread`, `AggressionMultiplier`, `DriverTypes`.
- Per car type (from `ui_car.json`, same classification as the grip estimate): Race +0.15 aggression / −0.05 caution, Street −0.10 / +0.10, Drift +0.10 / −0.10, Vintage −0.05 / +0.15. Adjustable.
- Per car model, a character of its own (aggression, caution, pace %) that overrides the car type.
- The wrapper writes it per car in `Cars` (`Category`, `AggressionOffset` −0.5..0.5, `CautionOffset` −0.5..0.5, `SkillOffsetPercent` −10..10) when the tab opens and on Start. Profiles (Track day, Race, Hotlap) leave the personality alone.
- In the plugin: aggression middle = (difficulty + `AggressionOffset`) × `AggressionMultiplier`, caution middle = difficulty + `CautionOffset`, pace × (1 + `SkillOffsetPercent`/100). Then the spread is applied and, if `DriverTypes` is on, the driver type.
- Old configs without `Category`: the type is estimated from `GripFactor`.
- Tested: the server accepts the fields, the log shows per car `character Race aggression +0.40 caution -0.20 pace +3.0%`. A car that is not in `Cars` gets no character (the wrapper puts all of the server's cars in it).

## Blue flag (`Yielding`)

Player behind the AI (up to `YieldDistanceMeters`, up to beside the AI, < 10 m sideways, same direction) and at least `YieldSpeedDifferenceKph` faster (0 = always): the AI drops to `YieldSlowdownPercent` below its target speed (× calmness, so aggressive drivers hold back less). This lasts 1.5 s after the player has gone. With extra driving lines and `YieldLaneChange`, the AI moves to the neighbouring line further away from the player.

Preventing boxing in: a lane change (of any type) only happens if no player drives on the target line (sideways < 0.8 × line spacing, from 25 m behind to 1.5 × free space ahead) and no player is within `OvertakeClearanceMeters` of the target point (except the player the AI moves aside for, as long as that player is not on the target line). Beside a player, the existing player zone still applies: the AI does not accelerate.

- Tested with 2 extra driving lines: yield starts and yield lane changes in the log, 0 failed. Without lines: holding back only, 0 lane changes.
- Not tested: whether it feels good with a real client; the sideways change is a jump of one line.

## Smarter AI (experimental)

| Option | How | Works | Does not work / note |
|---|---|---|---|
| **Overtaking** (`SmartOvertaking`) | An AI that is stuck (`ClosestAiObstacleDistance` 0–35 m; -1 = no car ahead, which by mistake also counted as stuck, now fixed) and > 10% below its target speed (± aggression) jumps to a free neighbouring line (`SplinePoint.LeftId/RightId`, same direction). Via reflection: private setter of `CurrentSplinePointId` (updates `SlowestAiStates`), `_currentVecLength/_currentVecProgress`, `_junctionEvaluator.Clear()`, `CalculateTangents()`. Executed in `ACServer.Update` (same thread as `AiState.Update`). Free = no AI within `OvertakeClearanceMeters`, no player within 1.3× that distance. | Tested (after the fix): a few lane changes per minute with 2 extra lines, 0 failed. The old 14–15/min was mostly caused by the -1 bug. | Only with extra driving lines. In the client the car shifts sideways (one line) within 1–2 position updates: no steering movement. Players are not overtaken via lane changes (AI only). Not checked with a real client. |
| **Own driving line** (`PreferredLanes`) | The first time there are more driving lines, every driver randomly picks a preferred line (index from the left: base line or a `fast_lane_rbN.ai`). After `ReturnToLaneSeconds` since the last lane change, without AI within 50 m ahead, not in a corner and not during a blue flag, it moves one line towards that preference (same free check as above). When overtaking, it tries its preferred side first. | Tested: log counter `returnToLane` increases, 0 failed. Without extra driving lines it does nothing (tested: 0 lane changes). | Every step is a sideways jump; with a short wait time the field looks restless. Lines off the track (narrow sections) also count as preferred lines. |
| **Slipstream** | On straights (radius > 250 m) within `SlipstreamDistanceMeters` behind a car (AI or player, < 1.8 m sideways): +`SlipstreamBoostPercent`. | Tested: kicks in. | Without extra driving lines, the AI closes in but then brakes for the car ahead (AssettoServer). |
| **Mistakes** (`Mistakes`, with `BrakeMistakes` / `TractionMistakes`) | Two types, one roll per corner per type. Chance per corner = difficulty factor (Easy 1.2 · Medium 0.6 · Hard 0.3 · Expert 0.12 · Impossible 0) × `MistakeFrequency` ÷ 10 × (1.5 − caution) × skill factor, max 90%. Corner = spline point with `Radius` < `CornerRadiusMeters` (90). **Braking mistake**: if a corner point comes up within 1.5 s of driving (25–90 m) and the AI is > 54 km/h, it drops to 55–72% of its speed for 0.9–1.8 s. **Traction mistake**: when leaving a corner (radius back above 1.5 × the limit), speed builds up for 1.5–2.8 s with only 25–50% of `AiAcceleration`, from 93% of the speed. | Tested: both counters increase (Mettet: 1197 of 4344 points are "corner"). | Time loss only. Going over the limit, leaving the track or spinning is impossible: AI follows the spline without physics, and AssettoServer itself limits corner speed. Only when a player is in range. |

## AI extend (experimental, `AiExtend`, off by default)

One switch for a trial layer. Off = the plugin works exactly as without this layer. Code: `AiExtend.cs` (side-by-side overtaking), `AiExtendLayers.cs` (layers), `AiExtendOverlay.cs` (debug overlay). Backup of the base: `backups/ai-extend-basis-2026-11-22/` (local only).

| Part | Keys | What |
|---|---|---|
| Anti rear-end rule | `AntiRearEnd`, `RearEndClosingKph` (15), `RearEndDistanceMeters` (20) | Car in our line (±1.6 m) within Y m and we close in faster than X: brake to its speed immediately. |
| Following distance | `FollowSeconds` (0.5) | Gap in seconds × (1.2 − 0.4 × aggression), 0.3–1 s. Not while attacking or chasing. |
| Spawn at player speed | `SpawnAtPlayerSpeed`, `SpawnMatchSeconds` (6) | A new AI starts (via the CurrentSpeed setter) and drives at 95–100% of the nearest player in the same direction for N s. |
| No waiting, not too slow | `NoSlowdownMeters` (150), `MaxApproachKph` (20) | No rubber-band slowdown for AI ahead of a player within 150 m; within 300 m on a straight never slower than player − 20 km/h. |
| State model | (always) | Driving, Following, Pressuring, Attacking, Defending, Yielding, Recovering per AI. No actions while Recovering, no defending while Attacking. Telemetry per state. |
| Overlap | `RequireOverlap` | Side attack on the inside: just before turn-in, the nose must be level with the mirror (≤ half a car length behind its nose), otherwise abort and drop back. |
| Side-by-side overtaking | `ObstacleSideClearanceMeters` (2.2), `SideAttackBoostPercent` (5), `PlayersInTrackSpace` | +5% as soon as it drives freely beside the other car, up to 30 s, return margin 12 m (less if it pulls away). Players included in the check along and beside the track. |
| Braking zone | `NoMoveUnderBraking` | No sideways movement, lane change or defending once the braking curve drops below the speed; a car width of room when returning. |
| Line discipline | `LineDisciplinePercent` (100) | ≥ 50%: back to the driving line closest to the base line (rubberband_track.txt) instead of a random preferred line; returns sooner. |
| Mistakes with recovery | `MistakeRecovery` | After a braking mistake 1–2 m wide (within the track edges) and a slow exit (40–60% acceleration), then back. |
| Driver types | `DriverTypes` | Late braker (braking 1.06×, mistakes 1.3×), Smooth (0.98×, 0.6×), Cautious (0.94×, 0.8×, corners 0.97×), Aggressive (1.03×, 1.2×, +0.3 aggression). |
| Rubber band via skill | `SkillRubberband`, `RubberbandVisibility` (0.5) | Corner speed and braking ±3–5% first, the rest on top speed; full effect at 150 m. |
| Debug overlay | `DebugOverlay` | Lua script via `CSPServerScriptProvider.AddScript`, data via an OnlineEvent (`rbExtendDebug`) every 250 ms: state, type and target side position above every AI. Requires `EnableClientMessages: true`. |

Log lines: `RubberbandPlugin AI extend layers: ...` (at start) and per period `RubberbandPlugin aiExtend states: ...` and `RubberbandPlugin aiExtend: active=...`. Testset: `.\testset.ps1 -AiExtend`.

### Side-by-side overtaking: obstacles in track space

AssettoServer always sees an AI on the same driving line as an obstacle (`AiState.SplineLookahead` takes `SlowestAiStates[point]`), even when it drives beside it with the free side position. Because of that, an AI could not overtake just by moving aside.

- Harmony does not work here: AssettoServer.exe is a single-file app with the JIT built in, and Harmony (MonoMod) looks for a separate `clrjit.dll` ("Could not locate clrjit library", tested with Lib.Harmony 2.4.2). Hence no patch, but reflection (`AiExtend.cs`).
- During a side attack, the plugin does the obstacle check in track space: the same spline walk over `SlowestAiStates` and the same range as AssettoServer (s), with d = difference of the side offsets (current and target). If every car in range is more than `ObstacleSideClearanceMeters` (2.2 m) to the side, the plugin moves `AiState._ignoreObstaclesUntil` a few ticks ahead (renewed every tick) and sets `MaxSpeed` itself: normal target speed, braking curve for corners and a player check like AssettoServer's (cone ±14°). If a car is in the way, the renewal stops and AssettoServer takes over again within a few ticks.
- Overtaking: no free driving line when attacking an AI → side attack (`TrySideAttack`): to the inside of the next corner, otherwise the side with room, within the track edges here and 60 m further. The AI holds that position until the overtaken car is well over 12 m behind (AssettoServer brakes hard within 8–12 m) and then returns to the line. If it does not succeed in the planned time, it first drops back.
- `AiSeparation` with AI extend uses the smaller of `AiSideGapMeters` and the side distance, and includes the side targets.
- Players (`FindClosestPlayerObstacle`, cone ±14°) are unchanged.
- If the internal fields are missing (another AssettoServer version), the log shows a warning and the AI drives as before.
- Log line: `RubberbandPlugin aiExtend: active=True ignoredObstacleTicks=… ignoredObstacleCars=… bypassBlocked=… sideOvertakes=… sidePasses=… sideGiveUps=… sideNoRoom=… | total …`.

### Race director and overtake spots (`Director.cs`, `OvertakeSpots.cs`)

Everything on the timer thread, every tick (50 ms by default).

- **Race order**: all cars (AI and players) sorted by track position in metres along the base line (the leftmost driving line in this direction; players via `WorldToSpline`), with lap wrap-around. Per AI: gap ahead and behind in seconds, group (consecutive cars with a gap below `DirectorGroupGapSeconds`).
- **Overtake moments**: two neighbours swapping places (both within 30 m, 2 m hysteresis) = an overtake. Works for AI, players and lane changes.
- **Attack claim** (`DirectorEnabled`): before an attack (lane or side), the AI asks for permission. No if another AI is already attacking that target or the group already has `DirectorMaxAttackersPerGroup` attackers. The claim ends on a pass, giving up, timeout (lane: up to 20 s as long as it is within 15 m) or respawn.
- **Defending**: only with a claim on this car or a player within 1 s behind.
- **Pressure on the player**: at most `DirectorPressureCars` AI at the same time in Pressuring, Attacking or Chasing within 80 m behind the same player; the rest drives no faster than the player and does not attack.
- **Group cohesion**: without a player in or just behind the group, a straggler gets up to +`DirectorCohesionPercent` and the leader up to the same amount less. Following distance and the anti rear-end rule take precedence.
- **Overtake spots** (`LearnOvertakeSpots`): attempts (claims) and successes (overtake moment with a claim, counted in the bin where the attack started) per 10 m bin and per side. Player overtakes count as an attempt and a success. Zones: straight plus braking zone before a corner up to the apex (corners from the spline radius, merged when less than 30 m apart); the last 120 m before the corner counts double. Score (successes + 1) / (attempts + 2).
  - Bad zone (score below 0.5, at least 3 attempts): a chance of up to `OvertakeSpotInfluencePercent` that the AI does not attack there, decided once per zone; aggressive drivers ignore that, `OvertakeExplorePercent` tries anyway.
  - Good zone: attack range up to +50% (at 100% influence).
  - Side-by-side overtaking: the side with the best score from 5 attempts.
  - File `rubberband_learned\<track>[-layout]\_overtakes.rbo` (magic `RBO1`, per bin world position + counters), only with `PersistLearning`, saved every 60 s and on stop. On load mapped back via `WorldToSpline`, counts × 0.98.
- `DirectorEventLog`: every overtake and failed attack directly in the log (`director event: ...`).
- Log line every period: `RubberbandPlugin director: enabled=… groups=… attackClaims=… claimsDenied=… (target=… group=… spot=…) claimsFailed=… defendsDenied=… pressureCapped=… cohesion=… swaps=… claimedPasses=… playerPasses=… | total … | spots learning=… zones=… bins=… attempts=… learned=… scoredZones=… avgScore=… explore=… skips=…`.
- Testset: `.\testset.ps1 -AiExtend` (with director, events on) and `.\testset.ps1 -AiExtend -NoDirector`.

## Profiles (wrapper only)

Buttons in the tab; they set values, the plugin has no profile field.

| | Track day | Race | Hotlap |
|---|---|---|---|
| Difficulty | Easy | Medium | Easy |
| Blue flag | on: 120 m, +3 km/h, -25% | off | on: 200 m, always (0 km/h), -40% |
| Mistakes | on | on | off |
| Slipstream | off | on | off |
| Overtaking / own driving line | on / on | on / on | on / off |
| Spawn distance | 150 m | 80 m | 300 m |

Shared: `MistakeFrequency` 1, braking and traction mistakes on, move aside for a blue flag on, `Strength` 1. The tab recognises the active profile by applying the profile to a copy and comparing.

## Extra driving lines (experimental)

AssettoServer 0.0.54 loads all `fast_lane*.ai` from `<track>/ai/` (not when there is a `fast_lane.aip`) and links points that are `LaneWidthMeters` (±2 m) apart as neighbouring lanes (`AdjacentLaneDetector`). The wrapper (`src/ai/ai_lanes.rs`) creates `fast_lane_rbN.ai` (format version -1) at +d, −d, +2d … and sets `LaneWidthMeters = d`.

- Files go into `<track>/ai/` and, with a layout, into `<track>/<layout>/ai/`. That keeps `provision::mirror_layout_ai` in sync, and it does not delete them.
- The lines follow the ideal line at a fixed distance, also where the track is narrow (grass/gravel). In tight corners (radius < offset) a line can get distorted.
- Traffic in free roam also uses those lines. To remove them: count 0 and "Remove driving lines".
- Restart the server after generating (new spline cache).

## Manual installation

1. Copy `bin/RubberbandPlugin/` to `<server>/plugins/RubberbandPlugin/` (next to the `AssettoServer.exe` that runs).
2. `EnablePlugins: [RubberbandPlugin]` in `cfg/extra_cfg.yml`.
3. Config at the bottom of `extra_cfg.yml`, **including `---`** (without a config the defaults apply):
   ```yaml
   ---
   !RubberbandConfiguration
   Difficulty: Hard            # Easy, Medium, Hard, Expert, Impossible, Custom
   Mode: Nearest               # or GroupAverage
   CarPerformanceWeight: 1     # 0 = all cars equal, 1 = realistic
   AdjustCarPhysics: true      # acceleration/braking/cornering per car and difficulty
   Cars:
   - Model: ks_mazda_mx5_cup
     PowerHp: 160
     WeightKg: 908
     TopSpeedKph: 0            # 0 = estimate from hp/kg
     GripFactor: 1.15          # 1.0 street, 1.15 semi-slicks/race, 1.3 slicks
   ```
   Other options are in [RubberbandConfiguration.cs](RubberbandConfiguration.cs). The config of a disabled plugin may stay in place; the server then starts normally.

## Difficulty

| | Pace (equal car) | AI behind: faster up to | AI ahead: slower up to | Follows player speed | Corner / acceleration / braking |
|---|---|---|---|---|---|
| Easy | 88% | +10% | -40% | 40% | ×0.92 / ×0.90 / ×0.90 |
| Medium | 96% | +20% | -25% | 60% | ×1.00 / ×1.00 / ×1.00 |
| Hard | 103% | +30% | -12% | 80% | ×1.06 / ×1.10 / ×1.10 |
| Expert | 108% | +40% | -5% | 90% | ×1.12 / ×1.20 / ×1.20 |
| Impossible | 118% | +60% | 0% | 100% | ×1.25 / ×1.40 / ×1.40 |

Presets are in [Difficulty.cs](Difficulty.cs) and (for the UI) in `assetto_gui_wrapper/src/ai/rubberband.rs`. Keep them in sync.

## How it works

- **Pace per AI car**: `target = reference × skill × car ratio × (1 + correction)`.
  - reference = normal AI speed, shifted towards the player's speed (follows player speed).
  - car ratio = (hp/kg AI ÷ hp/kg player)^⅓ × √(grip AI ÷ grip player), to the power of `CarPerformanceWeight`. Straights are limited by air resistance (cube root), corners by grip (square root).
  - correction = boost or slowdown based on the distance along the driving direction (dead zone → full correction).
  - limited by the AI car's top speed (spec or estimate `200 × (hp/kg ÷ 0.176)^⅓` km/h).
- Technically: AssettoServer uses `AiState.InitialMaxSpeed` every tick as the base target speed. The plugin sets it via reflection (private setter). Respawns are detected via `SpawnCounter`.
- **Physics per AI slot**: `EntryCar.AiAcceleration`, `AiDeceleration` and `AiCorneringSpeedFactor` (public) are scaled with difficulty, √(hp/kg ÷ average) and grip. The average car on Medium keeps the values from `extra_cfg.yml`. On stop, the plugin restores everything.

Example from the test (player in MX5 Cup, AI in Fiesta ST/Alfa 155 without data → average car):

- Easy: pace 103% (skill 88% × car 1.17), AI ahead of you slows down to -40%
- Impossible: pace 138%, never slows down, up to +45 km/h above normal

## Log lines

```
RubberbandPlugin started: Difficulty=Hard (skill 103 %, boost +30%, slowdown -12%, blend 0.8) ...
RubberbandPlugin car ks_mazda_mx5_cup: 0.176 hp/kg, grip 1.15, top 200 km/h
RubberbandPlugin [Hard]: players=1 samples=200 inRange=150 faster=95 slower=32 avgDelta=+7.2 km/h avgPace=1.21 factorRange=[-0.12..0.30]
RubberbandPlugin spline: 4344 points, 1197 in corners (radius < 90 m), 4344 with an adjacent lane
RubberbandPlugin drivers: newPersonalities=4 avgSkill=1.004 avgAggression=0.14 avgCaution=0.77 brakeMistakes=1 tractionMistakes=0 yieldStarts=3 yieldSamples=196 laneChanges overtake=0 yield=1 returnToLane=1 failed=0
```

Counters per log period (`LogIntervalSeconds`): `newPersonalities` (spawns), `brakeMistakes`/`tractionMistakes`, `yieldStarts` (new blue-flag moments) and `yieldSamples` (ticks × AI yielding), lane changes per type and failed lane changes.

## Limitations

- Depends on internal names in 0.0.54 (`AiState.InitialMaxSpeed`, `SpawnCounter`, `EntryCar.GetInitializedStates`). After an AssettoServer update, rebuild and test.
- "Ahead/behind" is a straight line along the driving direction, not along the spline. Reduce `MaxRangeMeters` on circuits with parallel sections.
- Physics apply per entry slot (all AI cars of that slot), pace per AI car.
- Grip from tags is an estimate. Adjust `GripFactor` if a car feels too fast or too slow.

## Building (without the .NET SDK)

```powershell
.\build.ps1
```

Compiles with `csc.exe` from Visual Studio Build Tools against the .NET 8 runtime and assemblies from `..\..\AssettoServer.exe` (via `tools/Extract.cs`). Output in `bin/RubberbandPlugin/`, plus a copy to `..\..\plugins\RubberbandPlugin\` (the wrapper's source folder).

## Testing without Assetto Corsa

`tools/FakeClient.cs` is a test client: it connects, sends valid checksums and drives over the AI spline in phases (`"130:40,40:40"`). Needed because AI only spawns around players. Not part of the plugin.
