# Changelog

All changes to the AC Server Wrapper and the RubberbandPlugin. Newest first.
Everything up to and including 0.4.0 was written afterwards from the development sessions. Those builds were all called 0.1.0 at the time.

Version numbers: **major.minor.patch**
- **patch** goes up with every release, also for new features;
- **minor** goes up only for a big step, such as a new part of the app or a large AI rework;
- **major** goes to 1 once the wrapper is stable enough to share widely.

Wrapper and RubberbandPlugin share one version number (from Cargo.toml). The wrapper shows it at the bottom of the sidebar, the plugin in the server log.
Dutch version: CHANGELOG.nl.md. New entries go into both files.

## 0.7.0 (2026-12-14)

Big step: a new look for the whole app (Rust/UI style, summary tiles, filter columns in the pickers, Advanced as a settings page, a 3D view of the AI line), one AI tab with an Easy and an Advanced view, UPnP for the ports, and own names for the AI cars.

### Added
- Own names for the AI cars: in the Rubberband AI tab (Drivers card) you enter one name per line per server. The plugin gives them out in entry list order instead of AssettoServer's "Traffic 5", "Traffic 6".
- Open ports via UPnP: a new button under the port check (Server tab, Network card) asks your router to forward the ports of the server to this PC. It also checks how your router is connected: if your provider shares one public IP between customers (CGNAT) or the router sits behind a second router, the app says so and what to do, because port forwarding cannot work then.
- Two new AI warnings when saving or starting: fewer AI slots than AiPerPlayerTargetCount asks per player (then the AI stays with one player when several drive), and TrafficDensity above 1.
- "Copy what players need" now also names the minimum Custom Shaders Patch version when the server requires one, because with an older CSP the game does not say why joining fails.
- Under the invite link: a short note that the link with your public IP often does not work from your own network (NAT loopback), while friends outside can join.
- One AI tab instead of two (AI traffic and Rubberband AI), with an Easy and an Advanced view. Easy is one card: pick No AI, Traffic or Opponents. Traffic: number of AI cars, how busy (quiet, busy, chaos) and two-way traffic. Opponents: number of AI cars, kind of session (starts on Race), difficulty, how far ahead AI appears, overtaking lanes (2 extra AI lines, made right away or when the server starts) and AI names. The number of AI cars also sets AI per player, so all AI drives around you. A checklist (plugin, AI on, AI slots, AI line) ends with a tip that AI appears once you drive out of the pits. Advanced has every setting in two parts: Traffic and slots, and Rubberband.
- Console tab explains when the Rubberband AI does nothing: AI is off, or it sees no active AI cars while a player is connected (without a player AssettoServer spawns no AI, so that is normal).
- New look, step 1: graphite neutrals with one ice-blue accent for the selection, the active tab and the Start button, page titles and the main tabs in Barlow Condensed (SIL OFL), Phosphor line icons instead of emoji, quiet status labels (a dot with grey text) instead of coloured pills, a delete button outlined in red instead of a red block, cards with a 12 px radius and spacing on a 4 px grid, and the Advanced fields in aligned rows (key, input, reset, one line of help; invalid numbers turn red).
- New look, step 2: a row of summary tiles at the top of Server (cars, track, time and weather, sessions, AI); one click opens the right screen. The server header keeps Start and Save in view; the other actions moved to a More menu.
- New look, step 3: Advanced is now a settings page. Categories on the left with the number of options (a blue dot where something changed), search over names and descriptions, "Changed only (n)", and per option a readable title with the key in small type, one line of help and the input on the right. Changed values get a blue bar.
- New look, step 4: the car and track pickers have a filter column on the left. Every value shows how many cars or layouts match the other filters; values with none stay visible in grey. Up to 8 values per filter, then "Show N more". Active filters appear as chips above the tiles with "Clear all". The track picker gets filters for AI line, country, pit boxes, source and track location (this replaces the legend and the "Only with AI spline" box). Car tiles are smaller and show the class as a label; data.acd is only shown when it is missing.
- New look, step 5: the spline check on the AI tab has a 3D view of the AI line, coloured by height (drag to rotate, scroll to zoom, double-click to reset; height is exaggerated automatically on flat tracks). Below it an elevation profile with the height difference and the steepest climb and descent; hover over it to see distance and height, with the point marked in 3D.
- New look, step 6: colours and controls follow Rust/UI (rust-ui.com): neutral grey without tint, borders as white at low opacity, an off-white primary button, outline buttons with a light fill, a red fill for delete, 32 px high controls, tabs with the active one as a raised tile, badges as outlined pills and cards with radius 14. Ice blue stays for selection.
- Track card on the Server tab is tidier: a larger preview with name, folder and badges and the Choose track button under it; below that one grid with a fixed label column for track params, Custom Shaders Patch and manual entry (now folded away). Badges are one text line high again and labels line up with their fields.
- Entry list: the selection part is a tidy toolbar. A header with the slot count and a short summary, a MAX_CLIENTS warning only when it does not match, one button group to select, and an action row (AI none/auto/fixed, Change car, Spread skins, Duplicate, Delete) that only appears once something is selected.

### Fixed
- Layout after the redesign: summary tiles on the Server tab now stack their text and have equal heights; the car and track pickers no longer shrink to a narrow window with tiles spilling outside it; the Advanced tab lists settings under each other again instead of side by side; long category names no longer run into the count; the map filter in the track picker is cut off instead of running off screen; pit box filters are in size order. Summary tiles have a fixed size; the weather tile shows a readable name ("Clear", "Rain (WeatherFX)") instead of the raw value; on wide screens the Server, AI, Plugins and Players tabs stay at most 1200 px wide.
- Track stayed empty with Rubberband AI on: turning it on (Race) switched on the plugin but not AI itself or AI slots. Now it turns on AI and creates AI slots when there are none, and does not switch the plugin on if installing it fails. Starting a server with Rubberband AI but without AI is now an error with a "Turn on AI" button.
- Custom date (WeatherFX) was ignored: AssettoServer 0.0.54 resets the date to today when it starts. The wrapper now sends setweather via remote control (RCON) once the server is online, which keeps the custom date. Needs RCON on (Players tab).
- Each server folder had its own 100 MB copy of AssettoServer.exe. It is now a hard link to the source folder (one file on disk, on the same drive); existing copies are converted when the wrapper starts.
- Rubberband AI braked suddenly when a player was close: with a player beside it, even half behind it, the AI dropped to 85% of the player's speed in one go, so a player diagonally behind ran into it. Now, when racing (blue flag off), a player beside or behind is a rival and the AI keeps its line and speed. On a trackday (blue flag on) the AI moves aside for a faster player and lifts off the gas gently while the player is beside it. For a player ahead in its path (also a bit off-centre, as in a bend) the AI brakes smoothly to end up at the player's speed a few meters behind, instead of braking as hard as it can at the last moment. Found in a server log: 32 of 33 AI collisions came right after this braking.
- Extra AI lanes were angular where the track narrows: the lane slid in and out along a straight slope with a kink at both ends (up to 6.5° per point at Mettet). The slide is now smoothed into a gentle S-curve after limiting it to the track edges (largest kinks at Mettet now 0.34°, close to the ideal line itself). Generate the extra lanes again to get the smooth version.

## 0.6.2 (2026-12-13)

### Added
- Join doctor in the Console tab: every join from the server log with its outcome (driving, left normally, game stopped while loading, file differs, missing DLC, Steam check failed, kicked, refused...) and, for problems, the cause in plain language with what to do. Reads the server's own log file, which also has the debug lines, so a normal exit and a dropped game can be told apart. When a game stops while loading, it lists the DLC and mod content of the session, AI cars included.
- "Copy what players need": a list of the track and every car in the session (AI cars too) with base game, DLC or mod, to paste in Discord before people join.
- Players tab: who is online (slot, car, how long, CSP version), with Kick and Ban (optionally with a reason) and a link to the Steam profile. Chat: read the server chat and send messages to everyone. Banned list from blacklist.txt with Unban. Works through AssettoServer's remote control (RCON, tested against 0.0.54); "Turn on remote control" sets a free RconPort, and the admin password is used to log in.
- AI tab rebuilt. "Kind of AI" at the top shows whether the AI is traffic or Race mode (Rubberband AI), with a button to the Rubberband AI tab. Quick setup with three traffic presets: Quiet traffic, Busy traffic and Chaos (racing is Race mode on the Rubberband AI tab, so there is one place for it); the active preset is shown, and changing anything makes it your own setup. "Advanced: every AI setting" lists every AiParams option of AssettoServer in groups, with its explanation, search, "only changed", reset per setting and "Reset all". "Per car model": AI settings for one car model (speed through corners, braking, distances, lanes and more); only what you add is written.
- AI tab and Rubberband AI no longer set the same things in two places. In Race mode the AI tab hides the traffic presets, greys out max speed and right lane speed, and marks every setting Rubberband AI controls with 🏁 (speed, spawning, the keep zone around players, and with "adjust car physics" also acceleration, braking and cornering). "AI cars per player" is now only set on the AI tab; the Rubberband AI tab shows the value. Clearer names: "AssettoServer settings per car model" (AI tab) and "Car performance (Rubberband)".
- AI fills empty seats: shows how many seats are players only, auto or always AI, with one click to let AI fill all free player seats (players can still take them), and "Max players" to keep a number of seats for AI.
- Spline check: draws the AI line over the track map of the chosen layout and says whether it fits. It catches a spline from another layout (tested: the Vallelunga club spline on the classic layout is flagged) and layouts where parts have no AI.
- Duplicate a server: "⧉ Duplicate" copies a server to a new folder with its own name and free ports (TCP/UDP, HTTP and remote control). Settings, entry list, AI, plugins, Rubberband AI settings, what it learned, ban and admin lists come along; logs, cache and shared content zips do not. Track and cars are set up again from your AC installation, like for a new server. Unsaved changes are saved first.
- WeatherFX weather, like in Content Manager: per weather choose Basic or WeatherFX, with all 33 CSP weather types (rain, snow, fog, storms and more) and a specific date, picked from a calendar. Players without CSP automatically get the most similar basic weather. The Basic list shows the Assetto Corsa weathers first and mod weathers (such as Sol) apart, since players need those installed too. The WeatherFX switch (EnableWeatherFx) is now on the Conditions tab, with a warning when WeatherFX weather is used while it is off. Content Manager presets are read and written in the same format. A per-weather start time from Content Manager is flagged: AssettoServer 0.0.54 ignores it and uses the Time card. Choosing a date turns off LockServerDate, which would otherwise keep the server on today's date.
- Thanks to Roman for the feedback that led to WeatherFX weather and the custom date.

### Improved
- The wrapper has its own icon: in the taskbar, the title bar, Alt-Tab, and on the exe in Explorer and shortcuts.

## 0.6.1 (2026-12-10)

### Added
- Updater: at startup the wrapper checks GitHub for a newer release. A bar at the top offers "Update now", "What's new", "Skip this version" and "Later". Updating downloads the release zip, checks its SHA256 checksum from GitHub, replaces the exe and the bundled files (RubberbandPlugin, changelog, licence) in the current folder and then offers a restart. Settings, servers and thumbnails stay. Updating waits until no server is running and nothing is unsaved. Settings has "Check for a new version at startup" and "Check now". Works from this version on; 0.6.0 and older have to be updated by hand once.
- Port check in Server > Main, card Network: "Check ports" tests from the internet (via ifconfig.co) whether players can reach the TCP port, the HTTP port and the download port of content sharing (8090). A port that nothing listens on yet is held open during the check, so it also works while the server is stopped. Per port you see open or closed, whether it is in use on this PC, your public IP, and what to do for closed ports (router forwarding, Windows Firewall). UDP cannot be tested from outside; the card reminds you to forward it too.
- Port check: when a port is closed, "Find an open port" tests up to 16 other ports from the internet (first the neighbours of ports that are already open, then common ones) and offers the ones that are reachable and free. "Use port …" takes it over for the server or for content sharing.

### Improved
- Content sharing no longer stutters once zips exist. The tab checked every frame, for every shared item, all files of the car or track folder (over 1000 for the Nordschleife) to see if the zip was still up to date. That result is now kept until the zip changes or a minute passes, and folder info is read at most every 2 seconds.
- Demo mode: `WRAPPER_DEMO_LANG=en` runs the demo in English (the script's Dutch labels are translated on the fly) and `WRAPPER_DEMO_CLEAN=1` leaves out captions, title cards and the mouse, for clean screenshots.

## 0.6.0 (2026-12-09)

### Added
- One switch for AI: Server > Main now starts with "Who drives?", with "Players only" and "Players and AI". Players only turns AI off, makes every AI slot a player slot and turns off the RubberbandPlugin. The wrapper remembers which slots were AI (cfg/wrapper_ai_off.json), so switching back restores them. With AI on, the card shows the number of AI cars (adjustable), whether AI drives as traffic or races, and whether the track has an AI spline.
- The server header shows "AI on" or "Players only".

### Fixed
- Entry list tiles: a long car name (such as "- AiO.v2 - GravyGarage BMW E36 Touring") made the car button wider than the tile, pushing the skin, AI choice and buttons outside it. Long car and skin names are now shortened with "…"; the full name shows on hover.
- Entry list tiles: the bottom row of buttons fell partly below the tile edge. The tile height now follows its content, also with another font size or display scale.

## 0.5.1 (2026-12-09)

### Improved
- English is now the primary language: the wrapper starts in English, also on a Dutch Windows, and missing texts fall back to English. Dutch can be chosen in Settings. A language you saved earlier is kept.
- The changelog is available in English (`CHANGELOG.md`, also used for the GitHub release notes) and Dutch (`CHANGELOG.nl.md`). The wrapper shows the changelog in the language you picked.

## 0.5.0 (2026-12-09)

### New
- Rubberband AI: the AI character now lives in the wrapper and applies to all servers (`ai_character` in `wrapper_settings.json`):
  - spread between drivers, aggression × and driver types;
  - default character per kind of car (race car, street car, drift car, classic), kind taken from `ui_car.json`;
  - per car model a character of its own (aggression, caution, pace) that overrides the kind;
  - the wrapper writes it to the plugin config when the tab opens and on Start, also for servers whose tab you never open.
- RubberbandPlugin: per car `Category`, `AggressionOffset`, `CautionOffset` and `SkillOffsetPercent`; a driver's character now also depends on their car. The server log shows the character per car.
- Changelog: this file, also readable in the wrapper via the link at the bottom of the sidebar.
- Language choice English or Dutch in Settings, active immediately without a restart. All screens are translated: sidebar, wizard, Server, Entry list, AI traffic, Advanced, Plugins, Content sharing, Rubberband AI, checks with fix buttons, messages and the wrapper's own console lines. Config files, the demo video and the test set comment lines are unchanged.
- Source code public on GitHub (KevinVermln/ACRustServerWrapper) under the AGPL-3.0, the same license as AssettoServer, with an English README. All READMEs (root, plugin, demo) exist in English (`README.md`) and Dutch (`README.nl.md`), with a link to the other language at the top.
- Welcome screen on first start when AssettoServer is missing: the wrapper downloads AssettoServer 0.0.54 itself from the official GitHub release (47 MB, with a progress bar), checks the SHA256 and extracts it next to the exe. Or pick a folder where it already is, or follow the steps to install it by hand. Available later from Settings ("Download…" button next to the template folder).
- Releases on GitHub: `release.ps1` runs the tests, builds the zip and, after confirmation, publishes the tag and release with this version's section of the changelog as release notes (`-DryRun`, `-Prerelease`). Sections marked "local only" in their heading are left out of the release notes. `build-dist.ps1` now puts only our own work in the zip (wrapper, RubberbandPlugin, license, changelog, bilingual README.txt); AssettoServer, its plugins and FastLaneUtils come via the welcome screen.
- Version numbers for wrapper and plugin. The plugin reports its version in the server log. `build-dist.ps1` stops if the version is not in the changelog.
- Product video: hidden demo mode (`WRAPPER_DEMO=1`, off by default) that walks through the screens by itself with mouse, clicks and captions and sends every frame to ffmpeg. `demo\make-video.ps1` creates `demo\ac-server-wrapper-demo.mp4` with a separate copy of the exe and its own demo servers.

### Improved
- The exe is now called `ACServerWrapper.exe` (was `assetto_gui_wrapper.exe`) and the source code lives in the `wrapper\` folder. Your settings keep working: they belong to the folder, not to the exe name.
- The Track day, Race and Hotlap profiles no longer set the personality (spread between drivers, aggression ×); that comes from the global AI character.
- Internal structure of the wrapper reworked, without changing behaviour:
  - `app.rs` (3,700 lines) split into `app/` with settings, checks and server actions separate, and every screen in `app/ui/`;
  - other modules grouped into `content/`, `server/` and `ai/`;
  - dead code removed, 0 clippy warnings.
- Tests extended from 43 to 127, including a check that every plugin setting the wrapper writes also exists in the plugin.

### Fixed
- The server list could disappear: a missing field in `wrapper_settings.json` made the whole file unreadable and the next save overwrote it. Missing fields now get a default value; a truly broken file is first kept as `.bak`, with a message.
- Server name: only a separate ` x:<id>` at the end is removed. A name like "Max:power" is kept, but gets a warning, because AssettoServer refuses it too.
- Coordinates: only S/South and W/West make a number negative ("4.65 East" used to be -4.65).
- Entry list: sections that are not `CAR_n` are kept. An unreadable RESTRICTOR or BALLAST stays as it is until you change it.
- ini files: comments, blank lines and comments after a value are kept. "True", "yes" and "on" count as on.
- yaml files: a comment after a value is no longer part of the value. Quotes are read correctly. BOM and Windows line endings are kept.
- Plugin config: comments above a plugin and blank lines between plugins are kept.
- Content sync: a file only counts as up to date when both size and date match. `surfaces.ini` is updated when it differs. The layout spline is written in one go.
- Invite link: a parameter without `=` no longer makes reading it fail.
- Content sharing: the `cfg/` folder is created first.
- The Rubberband AI tab sometimes opened halfway down: it shared its scroll position with the other tabs. It now has its own scroll position.
- Rubberband AI tab: values are also clamped when reading. Weight with a thousands separator ("1.210kg") is read correctly.

### Experimental: AI extend (local only, hidden in releases)
- One switch "AI extend" on the Rubberband AI tab, off by default. Off is exactly the old behaviour. In the release exe the card is hidden; it shows with `WRAPPER_DEV=1`, in a debug build, or when AI extend is already on in the config.
- Safe driving:
  - anti rear-end rule: more than 15 km/h faster within 20 m means braking immediately;
  - following distance in seconds, shorter for aggressive drivers;
  - AI spawns at the player's speed;
  - no slowing down for AI within 150 m of the player;
  - on a straight never more than 20 km/h slower than the player.
- Racing:
  - a state per AI: Driving, Following, Pressuring, Attacking, Defending, Yielding, Recovering;
  - side-by-side overtaking without an extra driving line (the AI moves aside by itself);
  - inside line only with overlap, +5% speed when overtaking side by side;
  - calm in the braking zone, a car width of room when returning, line discipline.
- Mistakes with recovery: after a braking mistake the AI runs wide and exits the corner slower.
- Four driver types: late braker, smooth, cautious, aggressive.
- Rubber band via skill: corners and braking first (±3 to 5%), only then top speed.
- Debug overlay for CSP clients (state, type and target position per AI). Not yet tested in game.
- Race director: the AI agrees among itself who attacks and who defends.
  - Every tick a race order of all cars (AI and players) along the track, with groups (gap under 1.5 s).
  - Overtakes are detected from position swaps in that order, also for players and for overtakes via a driving line.
  - One attacker per car, one attacker per group by default.
  - Only the car that is really being attacked defends.
  - At most 2 AI at a time pressuring the same player; the rest follows calmly.
  - An AI group without a player just behind stays together a little (at most 2%).
- Learning overtake spots: per track, remember where overtaking works.
  - Stored per 10 m and per side, decided per corner (straight plus braking zone up to the apex).
  - Player overtakes count too.
  - The AI skips a bad spot more often, except aggressive drivers; it sometimes tries anyway (exploring). At a good spot it attacks sooner. When overtaking side by side it picks the side that works best.
  - Stored in `rubberband_learned\<track>\_overtakes.rbo`; old counts weigh a little less after each server start.
  - Can be cleared with a button on the Rubberband AI tab (goes to the Recycle Bin).
- 9 new settings in the AI extend block, with a section "Race director and overtake spots" on the Rubberband AI tab. Every overtake can be written straight to the server log (`DirectorEventLog`).
- Server log: every 10 s a `director:` line with claims, refusals, overtakes and the state of the learned spots.
- Test set: `.\testset.ps1 -AiExtend`, and `-NoDirector` to compare without the race director.
- Known: side-by-side overtaking still often aborts (3 of 38 succeeded in a real drive).

## 0.4.0 (22 November 2026, afternoon)

### New
- Defending against players as a slider (0 to 100%, default 60%), with a separate, smaller chance against other AI (default 25%).
- Pressure after being overtaken: an overtaken AI chases you for up to 30 s, with extra boost (+20%) and corner speed (+6%), up to 150 m behind.
- "Sharpness" slider (−50 to +100%) that pushes every difficulty level further up or back down.
- Sliders "AI cars per player" and "AI behind you disappears after": the spawn zone is now a pizza slice, AI behind you disappears sooner.
- Telemetry in the server log: spawn and despawn distance, closing speed, gap behind the player, chases, defending actions.
- Test set with 2 players at opposite points of the track.

### Improved
- All difficulty levels half a step sharper (pace, boost, corners, aggression).
- Extra driving lines and the free side position follow the camber of the road. The AI no longer floats or sinks into the ground.

## 0.3.0 (22 November 2026, morning)

### New
- Loading screen with a progress bar at startup.
- Hardlinks for content: app-wide setting with a precheck per folder, plus a "Convert existing copies" button. Saves duplicate files.
- Multi-select filters in the car picker: class, DLC or source, brand, country and tags, with counts.
- Pick several cars at once when adding slots ("Pick everything shown").

### Improved
- Much faster startup: tracks and cars are read in parallel, the plugin check is cached, rescan only when the AC folder really changes.

## 0.2.0 (22 November 2026, night)

### New
- Server tab laid out like Content Manager: sub-tabs such as Main, Rules, Conditions and Content sharing.
- Content sharing: players can download missing cars and the track via the wrapper or a download link. Delete zips one by one or all at once.
- `build-dist.ps1`: remove the old dist, build the release and zip it in one step.
- Extra driving lines stay within the track edges from `fast_lane.ai`.
- Correct braking curve for corners (workaround for a calculation bug in AssettoServer 0.0.54).
- Lane changes smooth and slower (adjustable per speed), with indicator.
- Separation check: two AI no longer drive through each other.
- Learned profiles per track and car are saved and loaded at the next start.
- Blue flag with adjustable side (Optimal looks at the next corner).
- AI uses `ai_hints.ini` (speed hints and danger zones) and `side_l/side_r.csv` from the track's data folder.
- "Check track" button with recommended values.
- Free side position: the AI can drive beside its line, for the blue flag, defending and keeping apart.
- AI may go faster through a corner when players show it can be done.
- Development test set: 5 tracks (3 Kunos, Nordschleife, 1 mod) with a test client.

### Fixed
- The server did not start when the plugin in the server folder was older than the config. The wrapper now compares the plugin and updates it on Start.
- Spawn window back to the old behaviour; the narrow window gave unrealistically fast AI.
- Danger zones covering almost the whole lap (as at Assen) no longer block lane changes.

### Cleaned up
- Working folder from over 5 GB to about 0.2 GB.
- The Visual C++ runtime is built into the exe.

## 0.1.0 (21 November 2026)

### New
- First working wrapper: create, start and stop servers, with cfg, content and a free port handled automatically.
- Several servers at once, with a live console.
- Invite link in Content Manager's format, with a copy button.
- Track picker and car picker as tiles with previews, plus an interactive world globe.
- Entry list as tiles or a table, with selection and bulk actions (AI mode, other car, spread skins, duplicate, delete).
- Styling in the rust-ui style, dark and light theme.
- Plugins tab: enable and disable, install and update plugins.
- RubberbandPlugin with its own tab: difficulty from Easy to Impossible, pace per car from power, weight and grip.
- Mode per server (Free roam or Race), spawn distance, better awareness of the player.
- Experimental: extra driving lines (0 to 3) and Smarter AI (overtaking, slipstream, mistakes).
- Personality per driver, blue flag, own driving line, braking and traction mistakes, profiles Track day, Race and Hotlap.
- Release build without a console window.

### Fixed
- The Content Manager ID in the server name is removed automatically (AssettoServer refused to start).
- Track params without geotags: fall back to the centre of the country with the right time zone.
- Car without data.acd: clear message and a "Ignore checksums" button.
- A layout's AI spline is copied to where AssettoServer 0.0.54 looks for it.
- Previews that are really JPEG are recognised correctly.
