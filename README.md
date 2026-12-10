# AC Server Wrapper

**English** · [Nederlands](README.nl.md)

A Windows desktop app (Rust, egui) for setting up and running
[AssettoServer](https://github.com/compujuckel/AssettoServer) 0.0.54 servers for Assetto Corsa,
plus **RubberbandPlugin**, an AssettoServer plugin that makes the server AI race against you
instead of driving like traffic.

> Status: version 0.5.0, in active development. Built and tested on Windows only.
> The in-app texts and most code comments are in Dutch.

## Features

### Wrapper (`wrapper/`)
- Server list with a wizard for new servers; one folder per server.
- Track picker with a world globe and track checks; car picker with filters and multi-select.
- Entry list as tiles, bulk actions, slot management.
- Validation of `server_cfg.ini`, `entry_list.ini` and `extra_cfg.yml`, with one-click fixes.
- Edits ini and yaml files in place: comments, blank lines, BOM and CRLF are kept.
- Content sync from your Assetto Corsa install (copies or hardlinks), plus content sharing via a download link.
- Plugin management: install, update, enable and disable AssettoServer plugins.
- Start and stop the server, with a live log tab.
- A **Rubberband AI** tab to configure the plugin: difficulty, profiles, driver character, spawning, blue flags and the experimental "AI extend" options.
- Built-in changelog viewer (link at the bottom of the sidebar).

### RubberbandPlugin (`plugins-src/RubberbandPlugin/`)
- AI ahead of the player waits, AI behind catches up (rubber band), with five difficulty levels from Easy to Impossible.
- Realistic differences between cars from power, weight and grip.
- A personality per AI driver (skill, aggression, caution), per car type and per car model.
- Wider player awareness than AssettoServer's default, blue flags, slipstream, and braking and traction mistakes.
- Optional extra driving lines, so the AI can overtake by changing lanes.
- **AI extend** (experimental, off by default): side-by-side overtaking without extra lanes, a state model per AI (follow, pressure, attack, defend), a race director that decides who attacks and who defends, and per-track learning of where overtaking works.

The plugin uses reflection on AssettoServer 0.0.54 internals. Other AssettoServer versions are not supported.

## Repository layout

| Path | Contents |
|---|---|
| `wrapper/` | The wrapper (Rust, egui/eframe 0.27) |
| `plugins-src/RubberbandPlugin/` | Plugin source (C#), build script and a test client |
| `testset.ps1`, `testset/cfg/` | Automated test run: real server, test clients, report |
| `demo/` | Scripts that record a product video using the wrapper's demo mode |
| `build-dist.ps1` | Builds a distributable folder and zip (own work only) |
| `release.ps1` | Tests, builds and publishes a GitHub release |
| `CHANGELOG.md`, `CHANGELOG.nl.md` | All changes, newest first (English, Dutch) |

Not in this repository: `AssettoServer.exe` and its files, third-party plugins, `FastLaneUtils.exe`,
ffmpeg and any servers or content. Place those in the project root yourself (see below).

## Building

Requirements: Windows, a Rust toolchain (MSVC), and Visual Studio Build Tools for the plugin
(it is compiled with `csc.exe` against the .NET 8 runtime, no .NET SDK needed).

```powershell
# Wrapper
cd wrapper
cargo build --release
cargo test --release

# Plugin (needs AssettoServer.exe 0.0.54 in the project root)
cd plugins-src\RubberbandPlugin
.\build.ps1
```

The plugin build writes to `plugins-src/RubberbandPlugin/bin/` and copies the result to `plugins/RubberbandPlugin/`,
where the wrapper picks it up.

Expected project root next to the sources:

```
AssettoServer.exe (+ its dlls)
plugins/          AssettoServer plugins (the wrapper installs them from here)
utils/            FastLaneUtils.exe
```

## Testing

- `cargo test --release` runs the wrapper unit tests, including a check that every plugin setting the wrapper writes exists in the plugin.
- `.\testset.ps1` starts a real server on a small set of tracks with headless test clients and writes a report to `testset/out/rapport.md`. Use `-AiExtend` to test the experimental layer and `-NoDirector` to compare without the race director.

## Versioning

Wrapper and plugin share one version number, taken from `wrapper/Cargo.toml`.
Small steps: the patch number goes up with every release, also for new features. The minor number only goes up for a big step.

## Releases

Download the latest `ACServerWrapper-<version>.zip` from [Releases](https://github.com/KevinVermln/ACRustServerWrapper/releases), extract it somewhere you can write to
(not Program Files) and start `ACServerWrapper.exe`. The zip only contains this project: the wrapper, the
RubberbandPlugin and the license. On first start the wrapper offers to download AssettoServer 0.0.54 from its
official GitHub release (47 MB), checks the SHA256 and extracts it next to the exe. You can also point it to an
existing folder or install it by hand.

Making a release: set the date on the version heading in `CHANGELOG.md` and `CHANGELOG.nl.md`, commit and push, then run `.\release.ps1`
(`-DryRun` to build without publishing, `-Prerelease` for a beta). It runs the tests, builds the zip, and after
confirmation creates tag `v<version>` and the GitHub release with the changelog section as release notes.

## License

Copyright (C) 2026 Kevin Vermeulen.

This project is licensed under the **GNU Affero General Public License v3.0** (AGPL-3.0),
the same license as AssettoServer. See [LICENSE](LICENSE).

In short: you may use, modify and share this code, also commercially. If you distribute it,
or run a modified version as a server that others connect to, you must make the source code
of your version available under the same license.

AssettoServer, Assetto Corsa and all other third-party software and content are not part of
this repository and keep their own licenses.
