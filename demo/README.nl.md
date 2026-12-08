# Productvideo AC Server Wrapper

[English](README.md) · **Nederlands**

`ac-server-wrapper-demo.mp4`: 1920×1080, 30 fps, ongeveer 2 minuten 49. Laat zien:
laadscherm, serverlijst, nieuwe server, Server-tab met subtabs, trackkiezer met wereldbol,
content delen, entry list als tegels, autokiezer met filters en meerkeuze, slots toevoegen,
bulkacties, controle met snelle oplossing, overige tabs, hardlinks-instelling en het
changelog-venster. Als finale een uitgebreid hoofdstuk Rubberband AI (ruim een minuut):
free roam of race, profielen, moeilijkheid, het elastiek, scherpte, druk zetten na inhalen,
coureurs, spawnen, letten op de speler en blauwe vlag, rijden als een coureur en leren van spelers.

## Opnieuw maken

```powershell
.\demo\make-video.ps1
```

Wat er gebeurt:
1. `cargo build --release` (overslaan met `-NoBuild`);
2. `setup-demo.ps1` zet `demo\env\` vers klaar: een kopie van de exe in `env\run\` met een eigen
   `wrapper_settings.json`, en drie demoservers in `env\servers\` op basis van `Mettet server AI`.
   cfg, plugins en tekstbestanden worden gekopieerd, exe en content als hardlink gedeeld;
3. de exe start in demomodus, speelt het script af en sluit zelf. Duur: ongeveer een minuut.
   Laat het venster met rust; echte muis en toetsenbord worden in de demomodus genegeerd.

Je echte `wrapper_settings.json` en servers worden niet gebruikt of aangepast.

Opties: `-Out <pad.mp4>`, `-Fps 60`, `-Root <map>` (andere plek voor de demo-omgeving, bijvoorbeeld
een pad zonder je gebruikersnaam, want de servermappen staan in beeld), `-Shots <map>` (elke seconde
een PNG, handig om het script te controleren).

## Hoe het werkt

- `assetto_gui_wrapper\src\app\demo.rs`: de demomodus. Staat alleen aan met `WRAPPER_DEMO=1`.
  Het script (`fn script()`) is een lijst stappen: bijschrift, muis naar een element, klikken,
  typen, scrollen, slepen. Schermen melden met `demo::mark` waar hun knoppen staan; buiten de
  demomodus doet dat niets.
- Klikken zijn echte egui-invoer (via `raw_input_hook`), dus de app reageert zoals bij een gebruiker.
- Bij opnemen loopt de klok virtueel (vaste stap per frame). De video is daardoor vloeiend,
  ook al duurt het opnemen van een frame langer.
- Omgevingsvariabelen: `WRAPPER_DEMO`, `WRAPPER_DEMO_FFMPEG`, `WRAPPER_DEMO_OUT`,
  `WRAPPER_DEMO_FPS`, `WRAPPER_DEMO_SHOTS`.

Script aanpassen: bewerk `fn script()` in `demo.rs` en draai `make-video.ps1` opnieuw.
Gaat een stap mis (element niet gevonden), dan staat dat in `demo\env\run\demo.log`.

## Bestanden

- `tools\ffmpeg\`: ffmpeg 9.1 essentials build van gyan.dev (de Windows-build die ffmpeg.org
  aanraadt), SHA-256 gecontroleerd. Licentie in `tools\ffmpeg\LICENSE`.
- `env\`: wegwerp-omgeving; mag weg, `make-video.ps1` maakt hem opnieuw.
- Niet in beeld: een draaiende server met deellink (de demo start geen echte server).
