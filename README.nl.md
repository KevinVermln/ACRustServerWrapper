# AC Server Wrapper

[English](README.md) · **Nederlands**

Een Windows-desktopapp (Rust, egui) om servers met
[AssettoServer](https://github.com/compujuckel/AssettoServer) 0.0.54 voor Assetto Corsa op te zetten en te draaien,
plus **RubberbandPlugin**, een AssettoServer-plugin die de AI op de server tegen je laat racen
in plaats van als verkeer te laten rijden.

> Status: versie 0.5.0, in actieve ontwikkeling. Alleen gebouwd en getest op Windows.
> De app is in het Nederlands en Engels te gebruiken (keuze in Instellingen). De meeste codecommentaren zijn Nederlands.

## Functies

### Wrapper (`wrapper/`)
- Serverlijst met een wizard voor nieuwe servers; één map per server.
- Baankiezer met wereldbol en baanchecks; autokiezer met filters en meervoudige selectie.
- Entry list als tegels, bulkacties, slotbeheer.
- Controle van `server_cfg.ini`, `entry_list.ini` en `extra_cfg.yml`, met herstel in één klik.
- Bewerkt ini- en yaml-bestanden ter plekke: commentaar, lege regels, BOM en CRLF blijven staan.
- Content synchroniseren vanuit je Assetto Corsa-installatie (kopieën of hardlinks), plus content delen via een downloadlink.
- Pluginbeheer: AssettoServer-plugins installeren, bijwerken, aan- en uitzetten.
- Server starten en stoppen, met een live logtab.
- Een tab **Rubberband AI** om de plugin in te stellen: moeilijkheid, profielen, karakter van de coureurs, spawnen, blauwe vlag en de experimentele opties van "AI extend".
- Ingebouwde changelog (link onderaan de zijbalk).
- Taalkeuze Nederlands of English.

### RubberbandPlugin (`plugins-src/RubberbandPlugin/`)
- AI vóór de speler wacht, AI erachter haalt in (rubberband), met vijf niveaus van Easy tot Impossible.
- Realistische verschillen tussen auto's op basis van vermogen, gewicht en grip.
- Een karakter per AI-coureur (skill, agressie, voorzichtigheid), per autotype en per automodel.
- Bredere spelerdetectie dan standaard in AssettoServer, blauwe vlag, slipstream, en rem- en tractiefouten.
- Optionele extra rijlijnen, zodat de AI kan inhalen door van baan te wisselen.
- **AI extend** (experimenteel, standaard uit): zijwaarts inhalen zonder extra rijlijnen, een toestandsmodel per AI (volgen, druk zetten, aanvallen, verdedigen), een racedirecteur die bepaalt wie aanvalt en wie verdedigt, en per baan leren waar inhalen lukt.

De plugin gebruikt reflection op interne onderdelen van AssettoServer 0.0.54. Andere versies van AssettoServer worden niet ondersteund.

## Indeling van de repository

| Pad | Inhoud |
|---|---|
| `wrapper/` | De wrapper (Rust, egui/eframe 0.27) |
| `plugins-src/RubberbandPlugin/` | Broncode van de plugin (C#), buildscript en een testclient |
| `testset.ps1`, `testset/cfg/` | Automatische testrun: echte server, testclients, rapport |
| `demo/` | Scripts die met de demomodus van de wrapper een productvideo opnemen |
| `build-dist.ps1` | Bouwt een map en zip om te verspreiden (alleen eigen werk) |
| `release.ps1` | Test, bouwt en publiceert een GitHub-release |
| `CHANGELOG.md`, `CHANGELOG.nl.md` | Alle wijzigingen, nieuwste eerst (Engels, Nederlands) |

Niet in deze repository: `AssettoServer.exe` en bijbehorende bestanden, plugins van derden, `FastLaneUtils.exe`,
ffmpeg en servers of content. Zet die zelf in de projectmap (zie hieronder).

## Bouwen

Nodig: Windows, een Rust-toolchain (MSVC), en Visual Studio Build Tools voor de plugin
(die wordt met `csc.exe` gecompileerd tegen de .NET 8-runtime, geen .NET SDK nodig).

```powershell
# Wrapper
cd wrapper
cargo build --release
cargo test --release

# Plugin (heeft AssettoServer.exe 0.0.54 in de projectmap nodig)
cd plugins-src\RubberbandPlugin
.\build.ps1
```

De pluginbuild schrijft naar `plugins-src/RubberbandPlugin/bin/` en kopieert het resultaat naar `plugins/RubberbandPlugin/`,
waar de wrapper het oppikt.

Verwachte projectmap naast de broncode:

```
AssettoServer.exe (+ bijbehorende dll's)
plugins/          AssettoServer-plugins (de wrapper installeert ze hiervandaan)
utils/            FastLaneUtils.exe
```

## Testen

- `cargo test --release` draait de unittests van de wrapper, inclusief een controle dat elke plugininstelling die de wrapper schrijft ook in de plugin bestaat.
- `.\testset.ps1` start een echte server op een kleine set banen met testclients zonder beeld en schrijft een rapport naar `testset/out/rapport.md`. Gebruik `-AiExtend` om de experimentele laag te testen en `-NoDirector` om te vergelijken zonder racedirecteur.

## Versies

Wrapper en plugin delen één versienummer, uit `wrapper/Cargo.toml`.
Kleine stappen: het patchnummer gaat bij elke release omhoog, ook bij nieuwe functies. Het minornummer gaat alleen omhoog bij een grote stap.

## Releases

Download de nieuwste `ACServerWrapper-<versie>.zip` bij [Releases](https://github.com/KevinVermln/ACRustServerWrapper/releases), pak uit op een plek waar je mag
schrijven (niet Program Files) en start `ACServerWrapper.exe`. De zip bevat alleen dit project: de wrapper, de
RubberbandPlugin en de licentie. Bij de eerste start biedt de wrapper aan om AssettoServer 0.0.54 te downloaden van
de officiële GitHub-release (47 MB), controleert de SHA256 en pakt hem uit naast de exe. Je kunt ook een bestaande
map aanwijzen of hem met de hand installeren.

Een release maken: zet de datum bij de versiekop in `CHANGELOG.md` en `CHANGELOG.nl.md`, commit en push, en draai `.\release.ps1`
(`-DryRun` om te bouwen zonder te publiceren, `-Prerelease` voor een beta). Het script draait de tests, bouwt de zip
en maakt na bevestiging tag `v<versie>` en de GitHub-release, met het stuk uit de changelog als releasetekst.

## Licentie

Copyright (C) 2026 Kevin Vermeulen.

Dit project valt onder de **GNU Affero General Public License v3.0** (AGPL-3.0),
dezelfde licentie als AssettoServer. Zie [LICENSE](LICENSE).

Kort gezegd: je mag deze code gebruiken, aanpassen en delen, ook commercieel. Verspreid je hem,
of draai je een aangepaste versie als server waar anderen mee verbinden, dan moet je de broncode
van jouw versie beschikbaar maken onder dezelfde licentie.

AssettoServer, Assetto Corsa en alle andere software en content van derden zijn geen onderdeel van
deze repository en houden hun eigen licentie.
