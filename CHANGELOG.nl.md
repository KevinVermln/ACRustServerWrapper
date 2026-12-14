# Changelog

Alle wijzigingen aan de AC Server Wrapper en de RubberbandPlugin. Nieuwste bovenaan.
Alles tot en met 0.4.0 is achteraf opgesteld uit de ontwikkelsessies. Die builds heetten toen allemaal 0.1.0.

Versienummers: **groot.middel.klein**
- **klein** omhoog bij elke release, ook bij nieuwe functies;
- **middel** alleen omhoog bij een grote stap, zoals een nieuw onderdeel van de app of een grote AI-ombouw;
- **groot** gaat naar 1 zodra de wrapper stabiel genoeg is om breed te delen.

Wrapper en RubberbandPlugin delen één versienummer (uit Cargo.toml). De wrapper toont het onderaan de zijbalk, de plugin in het serverlog.
Engelse versie: CHANGELOG.md. Nieuwe punten komen in beide bestanden.

## 0.7.0 (2026-12-14)

Grote stap: een nieuwe vormgeving voor de hele app (in de stijl van Rust/UI, samenvattingstegels, filterkolommen in de kiezers, Geavanceerd als instellingenpagina, een 3D-weergave van de AI-lijn), één AI-tab met een eenvoudige en een geavanceerde weergave, UPnP voor de poorten en eigen namen voor de AI-auto's.

### Nieuw
- Eigen namen voor de AI-auto's: in de tab Rubberband AI (kaart Coureurs) vul je per server één naam per regel in. De plugin verdeelt ze op volgorde van de entry list, in plaats van AssettoServers "Traffic 5", "Traffic 6".
- Poorten openzetten via UPnP: een nieuwe knop onder de poortcheck (tab Server, kaart Netwerk) vraagt je router om de poorten van de server naar deze pc door te sturen. Hij kijkt ook hoe je router op internet zit: deelt je provider één publiek IP tussen klanten (CGNAT) of zit de router achter een tweede router, dan zegt de app dat en wat je kunt doen, want doorsturen werkt dan niet.
- Twee nieuwe AI-waarschuwingen bij opslaan of starten: minder AI-plekken dan AiPerPlayerTargetCount per speler vraagt (dan blijft de AI bij één speler als er meerdere rijden), en TrafficDensity boven 1.
- "Kopieer wat spelers nodig hebben" noemt nu ook de minimale Custom Shaders Patch-versie als de server die eist, want met een oudere CSP zegt de game niet waarom joinen mislukt.
- Onder de invite-link: een korte uitleg dat de link met je publieke IP vaak niet werkt vanuit je eigen netwerk (NAT loopback), terwijl vrienden buiten wel kunnen joinen.
- Eén tab AI in plaats van twee (AI-verkeer en Rubberband AI), met een weergave Eenvoudig en Geavanceerd. Eenvoudig is één kaart: kies Geen AI, Verkeer of Tegenstanders. Verkeer: aantal AI-auto's, drukte (rustig, druk, chaos) en tweerichtingsverkeer. Tegenstanders: aantal AI-auto's, soort sessie (begint op Race), moeilijkheid, hoe ver vóór je de AI verschijnt, inhaalstroken (2 extra rijlijnen, meteen gemaakt of bij het starten van de server) en AI-namen. Het aantal AI-auto's zet ook AI per speler, zodat alle AI rond je rijdt. Een checklist (plugin, AI aan, AI-plekken, rijlijn) eindigt met de tip dat AI verschijnt zodra je de pit uitrijdt. Geavanceerd heeft alle instellingen in twee delen: Verkeer en plekken, en Rubberband.
- De consoletab legt uit wanneer de Rubberband AI niets doet: AI staat uit, of hij ziet geen actieve AI-auto's terwijl er een speler verbonden is (zonder speler spawnt AssettoServer geen AI, dat is normaal).
- Nieuwe vormgeving, stap 1: grafiet-neutralen met één ijsblauwe accentkleur voor de selectie, de actieve tab en de Start-knop, paginatitels en de hoofdtabs in Barlow Condensed (SIL OFL), Phosphor-lijniconen in plaats van emoji, rustige statuslabels (een bolletje met grijze tekst) in plaats van gekleurde pillen, een verwijderknop met rode rand in plaats van een rood vlak, kaarten met 12 px radius en ruimte op een raster van 4 px, en de velden onder Geavanceerd in nette rijen (sleutel, invoer, herstel, Ã©Ã©n regel uitleg; een ongeldig getal wordt rood).
- Nieuwe vormgeving, stap 2: een rij samenvattingstegels bovenaan Server (auto's, baan, tijd en weer, sessies, AI); één klik opent het juiste scherm. De serverkop houdt Start en Opslaan in beeld; de overige acties staan onder een menu Meer.
- Nieuwe vormgeving, stap 3: Geavanceerd is nu een instellingenpagina. Links de categorieën met het aantal opties (een blauw bolletje waar iets gewijzigd is), zoeken op naam en uitleg, "Alleen gewijzigd (n)", en per optie een leesbare titel met de sleutel klein erachter, één regel uitleg en de invoer rechts. Gewijzigde waarden krijgen een blauwe streep.
- Nieuwe vormgeving, stap 4: de auto- en baankiezer hebben links een filterkolom. Elke waarde toont hoeveel auto's of layouts binnen de andere filters overblijven; waarden zonder treffers blijven grijs staan. Maximaal 8 waarden per filter, daarna "Toon N meer". Actieve filters staan als chips boven de tegels, met "Alles wissen". De baankiezer krijgt filters voor AI-lijn, land, pitboxen, bron en locatie van de baan (dit vervangt de legenda en het vakje "Alleen met AI-spline"). Autotegels zijn kleiner en tonen de klasse als label; data.acd staat er alleen nog bij als hij ontbreekt.
- Nieuwe vormgeving, stap 5: de spline-check op het tabblad AI heeft een 3D-weergave van de AI-lijn, gekleurd op hoogte (slepen om te draaien, scrollen om te zoomen, dubbelklik om te herstellen; op vlakke banen wordt de hoogte automatisch overdreven). Eronder een hoogteprofiel met het hoogteverschil en de steilste klim en afdaling; met de muis erover zie je afstand en hoogte, en het punt wordt in 3D gemarkeerd.
- Nieuwe vormgeving, stap 6: kleuren en bedieningselementen volgen Rust/UI (rust-ui.com): neutraal grijs zonder tint, randen als wit met lage dekking, een gebroken witte hoofdknop, omrande knoppen met een licht vlak, een rood vlak voor verwijderen, bedieningselementen van 32 px hoog, tabs met de actieve als verhoogd vlakje, badges als omrande pil en kaarten met radius 14. IJsblauw blijft voor selectie.
- De baankaart op tab Server is rustiger: een grotere preview met naam, map en kenmerken en de knop Baan kiezen eronder; daaronder één raster met vaste labelkolom voor track params, Custom Shaders Patch en handmatig invullen (nu ingeklapt). Badges zijn weer één tekstregel hoog en labels staan op één lijn met hun velden.
- Entry list: het selectiedeel is een nette werkbalk. Een kop met het aantal slots en een korte samenvatting, een MAX_CLIENTS-melding alleen als die niet klopt, één knoppengroep om te selecteren, en een actieregel (AI none/auto/fixed, Andere auto, Skins verdelen, Dupliceren, Verwijderen) die pas verschijnt als er iets geselecteerd is.

### Opgelost
- Layout na de nieuwe vormgeving: de samenvattingstegels op tab Server zetten hun tekst weer onder elkaar en zijn even hoog; de auto- en baankiezer krimpen niet meer tot een smal venster met tegels erbuiten; tab Geavanceerd zet de instellingen weer onder elkaar in plaats van naast elkaar; lange categorienamen lopen niet meer over het aantal heen; het kaartfilter in de baankiezer wordt afgekapt in plaats van buiten beeld te lopen; pitboxfilters staan op grootte. Samenvattingstegels hebben een vaste maat; de weertegel toont een leesbare naam ("Clear", "Rain (WeatherFX)") in plaats van de ruwe waarde; op brede schermen blijven de tabs Server, AI, Plugins en Spelers maximaal 1200 px breed.
- Baan bleef leeg met Rubberband AI aan: aanzetten (Race) zette de plugin aan, maar niet AI zelf of AI-plekken. Nu zet hij AI aan en maakt hij AI-plekken als die er niet zijn, en blijft de plugin uit als installeren mislukt. Een server starten met Rubberband AI maar zonder AI is nu een fout met een knop "AI aanzetten".
- Eigen datum (WeatherFX) werd genegeerd: AssettoServer 0.0.54 zet de datum bij het starten op vandaag. De wrapper stuurt nu setweather via afstandsbediening (RCON) zodra de server online is, waarna de eigen datum blijft staan. Vereist RCON aan (tab Spelers).
- Elke servermap had een eigen kopie van 100 MB van AssettoServer.exe. Dat is nu een hardlink naar de bronmap (één bestand op schijf, op dezelfde schijf); bestaande kopieën worden omgezet bij het starten van de wrapper.
- Rubberband AI remde plots als een speler dichtbij was: met een speler naast zich, zelfs half erachter, zakte de AI in één keer naar 85% van de snelheid van de speler, waardoor een speler schuin erachter erop botste. Nu geldt bij racen (blauwe vlag uit) een speler naast of achter de AI als tegenstander, en houdt de AI lijn en snelheid. Op een trackday (blauwe vlag aan) gaat de AI opzij voor een snellere speler en gaat hij rustig van het gas zolang de speler naast hem zit. Voor een speler vóór zich in zijn spoor (ook iets naast het midden, zoals in een bocht) remt de AI geleidelijk en komt hij een paar meter achter de speler uit op diens snelheid, in plaats van op het laatste moment zo hard mogelijk te remmen. Gevonden in een serverlog: 32 van de 33 botsingen met AI kwamen direct na dit remmen.
- Extra AI-rijlijnen waren hoekig waar de baan smaller wordt: de lijn schoof in en uit langs een rechte helling met een knik aan beide uiteinden (tot 6,5° per punt op Mettet). Dat schuiven wordt nu, na het begrenzen op de baanranden, afgevlakt tot een zachte S-bocht (grootste knikken op Mettet nu 0,34°, bijna gelijk aan de ideale lijn zelf). Genereer de extra rijlijnen opnieuw voor de vloeiende versie.

## 0.6.2 (2026-12-13)

### Nieuw
- Join-dokter in de tab Console: elke join uit het serverlog met de uitkomst (rijdt, netjes vertrokken, game stopte tijdens laden, bestand wijkt af, DLC ontbreekt, Steam-controle mislukt, gekickt, geweigerd...) en bij een probleem de oorzaak in gewone taal met wat je kunt doen. Leest het eigen logbestand van de server, met ook de debugregels, zodat een nette afmelding en een wegvallende game uit elkaar te houden zijn. Stopt een game tijdens het laden, dan noemt hij de DLC- en modcontent van de sessie, ook die van AI-auto's.
- "Kopieer wat spelers nodig hebben": een lijst met de baan en elke auto in de sessie (ook AI-auto's) met basisspel, DLC of mod, om in Discord te plakken voordat mensen joinen.
- Tab Spelers: wie er online is (slot, auto, hoe lang, CSP-versie), met Kick en Ban (eventueel met reden) en een link naar het Steam-profiel. Chat: de serverchat meelezen en berichten aan iedereen sturen. Banlijst uit blacklist.txt met Ban opheffen. Werkt via de afstandsbediening (RCON) van AssettoServer, getest tegen 0.0.54; "Afstandsbediening aanzetten" zet een vrije RconPort, en het adminwachtwoord dient om in te loggen.
- Tab AI opnieuw opgebouwd. "Soort AI" bovenaan laat zien of de AI verkeer is of race-modus (Rubberband AI), met een knop naar de tab Rubberband AI. Snel instellen met drie verkeerspresets: Rustig verkeer, Druk verkeer en Chaos (racen is de race-modus op de tab Rubberband AI, zodat dat op één plek staat); de actieve preset staat erbij, en verander je iets, dan wordt het je eigen instelling. "Geavanceerd: elke AI-instelling" toont elke AiParams-optie van AssettoServer in groepen, met uitleg, zoeken, "alleen gewijzigd", reset per instelling en "Alles naar standaard". "Per automodel": AI-instellingen voor één automodel (snelheid door bochten, remmen, afstanden, rijstroken en meer); alleen wat je toevoegt wordt weggeschreven.
- Tab AI en Rubberband AI stellen niet meer op twee plekken hetzelfde in. In race-modus verbergt de tab AI de verkeerspresets, grijst max snelheid en extra snelheid rechterstrook uit, en markeert elke instelling die Rubberband AI bepaalt met 🏁 (snelheid, verschijnen, de zone rond spelers, en met "auto-fysica aanpassen" ook optrekken, remmen en bochten). "AI-auto's per speler" stel je alleen nog op de tab AI in; de tab Rubberband AI toont de waarde. Duidelijkere namen: "AssettoServer-instellingen per automodel" (tab AI) en "Prestaties per auto (Rubberband)".
- AI vult lege plekken: toont hoeveel plekken alleen voor spelers, auto of altijd AI zijn, met één klik om AI alle vrije spelersplekken te laten vullen (spelers kunnen ze nog steeds nemen), en "Max spelers" om plekken voor AI vrij te houden.
- Spline-check: tekent de AI-lijn over de baankaart van de gekozen layout en zegt of hij past. Hij vangt een spline van een andere layout (getest: de club-spline van Vallelunga op de classic-layout wordt gemeld) en layouts waar delen geen AI hebben.
- Server dupliceren: "⧉ Dupliceren" kopieert een server naar een nieuwe map met eigen naam en vrije poorten (TCP/UDP, HTTP en afstandsbediening). Instellingen, entry list, AI, plugins, Rubberband AI-instellingen, wat hij geleerd heeft en de ban- en adminlijsten gaan mee; logs, cache en gedeelde content-zips niet. Baan en auto's worden opnieuw klaargezet uit je AC-installatie, net als bij een nieuwe server. Niet-opgeslagen wijzigingen worden eerst opgeslagen.
- WeatherFX-weer, zoals in Content Manager: per weer kies je Basis of WeatherFX, met alle 33 CSP-weertypes (regen, sneeuw, mist, onweer en meer) en een specifieke datum, te kiezen in een kalender. Spelers zonder CSP krijgen vanzelf het basisweer dat er het meest op lijkt. De lijst bij Basis toont eerst het weer van Assetto Corsa en daarna apart het weer van mods (zoals Sol), omdat spelers die ook moeten hebben. De WeatherFX-schakelaar (EnableWeatherFx) staat nu bij Condities, met een waarschuwing als er WeatherFX-weer is terwijl hij uit staat. Presets van Content Manager worden in hetzelfde formaat gelezen en geschreven. Een eigen begintijd per weer uit Content Manager wordt gemeld: AssettoServer 0.0.54 negeert die en gebruikt de kaart Tijd. Kies je een datum, dan gaat LockServerDate uit, anders houdt die de server op de datum van vandaag.
- Dank aan Roman voor de feedback die leidde tot het WeatherFX-weer en de eigen datum.

### Verbeterd
- De wrapper heeft een eigen icoon: in de taakbalk, de titelbalk, Alt-Tab, en op de exe in Verkenner en snelkoppelingen.

## 0.6.1 (2026-12-10)

### Nieuw
- Updater: bij het starten kijkt de wrapper op GitHub of er een nieuwere release is. Een balk bovenin biedt "Nu bijwerken", "Wat is er nieuw", "Deze versie overslaan" en "Later". Bijwerken downloadt de releasezip, controleert zijn SHA256-controlegetal van GitHub, vervangt de exe en de meegeleverde bestanden (RubberbandPlugin, changelog, licentie) in de huidige map en biedt daarna een herstart aan. Instellingen, servers en thumbnails blijven staan. Bijwerken wacht tot er geen server draait en niets onopgeslagen is. In Instellingen staan "Bij het starten op een nieuwe versie checken" en "Nu checken". Werkt vanaf deze versie; 0.6.0 en ouder moet je één keer met de hand bijwerken.
- Poortcheck in Server > Main, kaart Netwerk: "Poorten checken" test vanaf internet (via ifconfig.co) of spelers de TCP-poort, de HTTP-poort en de downloadpoort van content delen (8090) kunnen bereiken. Een poort waar nog niets op luistert, houdt de check zolang zelf open, zodat het ook werkt als de server uit staat. Per poort zie je open of dicht, of hij op deze pc in gebruik is, je publieke IP, en wat je moet doen bij dichte poorten (doorsturen in de router, Windows Firewall). UDP is van buitenaf niet te testen; de kaart herinnert je eraan die ook door te sturen.
- Poortcheck: bij een dichte poort test "Zoek een open poort" tot 16 andere poorten vanaf internet (eerst de buren van poorten die al open staan, daarna gangbare) en biedt de bereikbare, vrije poorten aan. "Gebruik poort …" neemt hem over voor de server of voor content delen.

### Verbeterd
- Content delen hapert niet meer zodra er zips zijn. De tab controleerde elk frame, per gedeeld item, alle bestanden van de auto- of baanmap (ruim 1000 voor de Nordschleife) om te zien of de zip nog actueel was. Die uitkomst blijft nu bewaard tot de zip verandert of er een minuut voorbij is, en mapgegevens worden hooguit elke 2 seconden gelezen.
- Demomodus: `WRAPPER_DEMO_LANG=en` draait de demo in het Engels (de Nederlandse labels in het script worden onderweg vertaald) en `WRAPPER_DEMO_CLEAN=1` laat bijschriften, titelkaarten en de muis weg, voor schone screenshots.

## 0.6.0 (2026-12-09)

### Nieuw
- Eén schakelaar voor AI: Server > Main begint nu met "Wie rijdt er?", met "Alleen spelers" en "Spelers en AI". Alleen spelers zet AI uit, maakt van elke AI-slot een spelersslot en zet de RubberbandPlugin uit. De wrapper onthoudt welke slots AI waren (cfg/wrapper_ai_off.json), dus terugschakelen zet ze terug. Met AI aan toont de kaart het aantal AI-auto's (instelbaar), of AI als verkeer rijdt of racet, en of de baan een AI-spline heeft.
- De kop van de server toont "AI aan" of "Alleen spelers".

### Opgelost
- Tegels in de entry list: een lange autonaam (zoals "- AiO.v2 - GravyGarage BMW E36 Touring") maakte de autoknop breder dan de tegel, waardoor skin, AI-keuze en knoppen buiten de tegel schoven. Lange auto- en skinnamen worden nu ingekort met "…"; de volledige naam staat in de hover.
- Tegels in de entry list: de onderste rij knoppen viel half onder de rand van de tegel. De hoogte van de tegel groeit nu mee met de inhoud, ook bij een ander lettertype of een andere schermschaal.

## 0.5.1 (2026-12-09)

### Verbeterd
- Engels is nu de eerste taal: de wrapper start in het Engels, ook op een Nederlandse Windows, en ontbrekende teksten vallen terug op Engels. Nederlands kies je in Instellingen. Een eerder opgeslagen taalkeuze blijft staan.
- De changelog is er in het Engels (`CHANGELOG.md`, ook de releasetekst op GitHub) en in het Nederlands (`CHANGELOG.nl.md`). De wrapper toont de changelog in de taal die je gekozen hebt.

## 0.5.0 (2026-12-09)

### Nieuw
- Rubberband AI: het karakter van de AI staat nu in de wrapper en geldt voor alle servers (`ai_character` in `wrapper_settings.json`):
  - verschil tussen coureurs, agressie × en coureurstypes;
  - standaardkarakter per soort auto (raceauto, straatauto, driftauto, klassieker), soort uit `ui_car.json`;
  - per automodel een eigen karakter (agressie, voorzichtigheid, tempo) dat voor de soort gaat;
  - de wrapper zet het in de plugin-config bij het openen van de tab en bij Start, ook voor servers waarvan je de tab niet opent.
- RubberbandPlugin: per auto `Category`, `AggressionOffset`, `CautionOffset` en `SkillOffsetPercent`; het karakter van een coureur hangt nu ook af van zijn auto. Het serverlog toont per auto het karakter.
- Changelog: dit bestand, ook te lezen in de wrapper via de link onderaan de zijbalk.
- Taalkeuze Nederlands of English in Instellingen, direct actief zonder herstart. Alle schermen zijn vertaald: zijbalk, wizard, Server, Entry list, AI-verkeer, Geavanceerd, Plugins, Content delen, Rubberband AI, controles met herstelknoppen, meldingen en consoleregels van de wrapper. Configbestanden, de demovideo en de testset-commentaarregels blijven ongewijzigd.
- Broncode openbaar op GitHub (KevinVermln/ACRustServerWrapper) onder de AGPL-3.0, dezelfde licentie als AssettoServer, met een Engelse README. Alle README's (hoofdmap, plugin, demo) zijn er in het Engels (`README.md`) en Nederlands (`README.nl.md`), met bovenaan een link naar de andere taal.
- Welkomstscherm bij de eerste start als AssettoServer ontbreekt: de wrapper downloadt AssettoServer 0.0.54 zelf van de officiële GitHub-release (47 MB, met voortgangsbalk), controleert de SHA256 en pakt hem uit naast de exe. Of kies een map waar hij al staat, of volg de stappen voor handmatig installeren. Later terug te vinden via Instellingen (knop "Downloaden…" bij de sjabloonmap).
- Releases op GitHub: `release.ps1` draait de tests, bouwt de zip en publiceert na bevestiging tag en release, met het stuk uit deze changelog als releasetekst (`-DryRun`, `-Prerelease`). Secties met "alleen lokaal" in de kop blijven uit de releasetekst. `build-dist.ps1` zet nu alleen eigen werk in de zip (wrapper, RubberbandPlugin, licentie, changelog, tweetalige README.txt); AssettoServer, zijn plugins en FastLaneUtils komen via het welkomstscherm.
- Versienummers voor wrapper en plugin. De plugin meldt zijn versie in het serverlog. `build-dist.ps1` stopt als de versie niet in de changelog staat.
- Productvideo: verborgen demomodus (`WRAPPER_DEMO=1`, standaard uit) die zelf door de schermen loopt met muis, klikken en bijschriften en elk frame naar ffmpeg stuurt. `demo\make-video.ps1` maakt `demo\ac-server-wrapper-demo.mp4` met een losse kopie van de exe en eigen demoservers.

### Verbeterd
- De exe heet nu `ACServerWrapper.exe` (was `assetto_gui_wrapper.exe`) en de broncode staat in de map `wrapper\`. Je instellingen blijven werken: die horen bij de map, niet bij de exe-naam.
- Profielen Track day, Race en Hotlap zetten geen persoonlijkheid meer (verschil tussen coureurs, agressie ×); die komt uit het globale AI-karakter.
- Interne opbouw van de wrapper herzien, zonder ander gedrag:
  - `app.rs` (3.700 regels) opgesplitst in `app/` met instellingen, controles en serveracties apart, en elk scherm in `app/ui/`;
  - overige modules gegroepeerd in `content/`, `server/` en `ai/`;
  - dode code weg, 0 clippy-waarschuwingen.
- Tests uitgebreid van 43 naar 127, waaronder een controle dat elke plugin-instelling die de wrapper schrijft ook in de plugin bestaat.

### Opgelost
- Serverlijst kon verdwijnen: een ontbrekend veld in `wrapper_settings.json` maakte het hele bestand onleesbaar en de volgende opslag overschreef het. Ontbrekende velden krijgen nu een standaardwaarde; een echt kapot bestand wordt eerst bewaard als `.bak`, met een melding.
- Servernaam: alleen een los ` x:<id>` aan het eind wordt weggehaald. Een naam als "Max:power" blijft staan, maar krijgt een melding, want AssettoServer weigert die ook.
- Coördinaten: alleen S/South en W/West maken een getal negatief ("4.65 East" was -4,65).
- Entry list: secties die geen `CAR_n` zijn, blijven bewaard. Een onleesbare RESTRICTOR of BALLAST blijft staan zolang je hem niet aanpast.
- ini-bestanden: commentaar, lege regels en commentaar achter een waarde blijven bewaard. "True", "yes" en "on" tellen als aan.
- yaml-bestanden: commentaar achter een waarde hoort niet meer bij de waarde. Quotes worden correct gelezen. BOM en Windows-regeleindes blijven behouden.
- Plugin-config: commentaar boven een plugin en lege regels tussen plugins blijven staan.
- Content-sync: een bestand geldt pas als bijgewerkt als grootte én datum kloppen. `surfaces.ini` wordt bijgewerkt als hij afwijkt. De layout-spline wordt in één keer geschreven.
- Deellink: een parameter zonder `=` laat het uitlezen niet meer mislukken.
- Content delen: de map `cfg/` wordt eerst aangemaakt.
- Tab Rubberband AI opende soms halverwege: hij deelde zijn scrollpositie met de andere tabs. Hij heeft nu een eigen scrollpositie.
- Tab Rubberband AI: waarden worden ook bij het inlezen begrensd. Gewicht met een duizendtalscheiding ("1.210kg") wordt goed gelezen.

### Experimenteel: AI extend (alleen lokaal, verborgen in releases)
- Eén schakelaar "AI extend" op de tab Rubberband AI, standaard uit. Uit is precies het oude gedrag. In de release-exe is de kaart verborgen; zichtbaar met `WRAPPER_DEV=1`, in een debug-build of als AI extend in de config al aan staat.
- Veilig rijden:
  - regel tegen achterop rijden: meer dan 15 km/h sneller binnen 20 m betekent direct remmen;
  - volgafstand in seconden, korter bij agressieve coureurs;
  - AI spawnt op de snelheid van de speler;
  - geen afremmen voor AI binnen 150 m van de speler;
  - op een recht stuk nooit meer dan 20 km/h trager dan de speler.
- Racen:
  - per AI een toestand: Rijden, Volgen, Druk zetten, Aanvallen, Verdedigen, Opzij, Herstellen;
  - zijwaarts inhalen zonder extra rijlijn (de AI schuift zelf opzij);
  - binnendoor alleen met overlap, +5 % snelheid bij zijwaarts inhalen;
  - rust in de remzone, een autobreedte ruimte bij terugkeren, lijntrouw.
- Fouten met herstel: na een remfout gaat de AI wijd en komt trager de bocht uit.
- Vier coureurstypes: late remmer, soepel, voorzichtig, agressief.
- Rubberband via vaardigheid: eerst bochten en remmen (±3 à 5 %), pas daarna de topsnelheid.
- Debug-overlay voor CSP-clients (toestand, type en doelpositie per AI). Nog niet in de game getest.
- Racedirecteur: de AI spreekt onderling af wie aanvalt en wie verdedigt.
  - Elke tick een racevolgorde van alle auto's (AI en spelers) langs de baan, met groepen (gat onder 1,5 s).
  - Inhaalmomenten worden herkend aan plekwissels in die volgorde, ook bij spelers en bij inhalen via een rijlijn.
  - Eén aanvaller per auto, standaard één aanvaller per groep.
  - Alleen de auto die echt aangevallen wordt, verdedigt.
  - Maximaal 2 AI tegelijk druk op dezelfde speler; de rest volgt rustig.
  - Een AI-groep zonder speler vlak achter blijft iets bij elkaar (maximaal 2 %).
- Inhaalplekken leren: per baan onthouden waar inhalen lukt.
  - Opslag per 10 m en per kant, beslissing per bocht (recht stuk plus remzone tot de apex).
  - Inhaalacties van spelers tellen mee.
  - Een slechte plek slaat de AI vaker over, behalve agressieve coureurs; soms toch proberen (verkennen). Op een goede plek valt hij eerder aan. Bij zijwaarts inhalen kiest hij de kant die het best werkt.
  - Bewaard in `rubberband_learned\<baan>\_overtakes.rbo`; oude tellingen wegen per serverstart iets minder.
  - Wissen kan met een knop op de tab Rubberband AI (gaat naar de Prullenbak).
- 9 nieuwe instellingen in het AI extend-blok, met een sectie "Racedirecteur en inhaalplekken" op de tab Rubberband AI. Elke inhaalactie kan direct in het serverlog (`DirectorEventLog`).
- Serverlog: elke 10 s een regel `director:` met claims, weigeringen, inhaalmomenten en de stand van de geleerde plekken.
- Testset: `.\testset.ps1 -AiExtend`, en `-NoDirector` om zonder racedirecteur te vergelijken.
- Bekend: zijwaarts inhalen breekt nog vaak af (3 van 38 gelukt in een echte rit).

## 0.4.0 (22 november 2026, middag)

### Nieuw
- Verdedigen tegen spelers als schuif (0 tot 100 %, standaard 60 %), met een aparte, kleinere kans tegen andere AI (standaard 25 %).
- Druk zetten na inhalen: een ingehaalde AI jaagt je tot 30 s na, met extra boost (+20 %) en bochtsnelheid (+6 %), tot 150 m achterstand.
- Schuif "Scherpte" (−50 tot +100 %) die elk moeilijkheidsniveau verder opschroeft of terugzet.
- Schuif "AI-auto's per speler" en "AI achter je verdwijnt na": de spawnzone is nu een pizzapunt, achter je verdwijnt AI eerder.
- Telemetrie in het serverlog: spawn- en despawnafstand, naderingssnelheid, gat achter de speler, achtervolgingen, verdedigacties.
- Testset met 2 spelers op tegenovergestelde plekken van de baan.

### Verbeterd
- Alle moeilijkheidsniveaus een halve stap scherper (tempo, boost, bochten, agressie).
- Extra rijlijnen en de vrije zijpositie volgen de dwarshelling van het wegdek. De AI zweeft of zakt niet meer door de grond.

## 0.3.0 (22 november 2026, ochtend)

### Nieuw
- Laadscherm bij het opstarten met voortgangsbalk.
- Hardlinks voor content: app-brede instelling met precheck per map, plus knop "Bestaande kopieën omzetten". Scheelt dubbele bestanden.
- Filters in de autokiezer met meerkeuze: klasse, DLC of bron, merk, land en tags, met aantallen.
- Meerdere auto's tegelijk kiezen bij Slots toevoegen ("Alles in beeld kiezen").

### Verbeterd
- Opstarten veel sneller: banen en auto's worden parallel ingelezen, plugincheck gecachet, rescan alleen als de AC-map echt verandert.

## 0.2.0 (22 november 2026, nacht)

### Nieuw
- Server-tab ingedeeld zoals Content Manager: subtabs zoals Main, Regels, Condities en Content delen.
- Content delen: spelers kunnen ontbrekende auto's en de baan downloaden via de wrapper of een downloadlink. Zips per stuk of allemaal verwijderen.
- `build-dist.ps1`: in één stap oude dist weg, release bouwen en zippen.
- Extra rijlijnen blijven binnen de baanranden uit `fast_lane.ai`.
- Correcte remcurve voor bochten (omweg voor een rekenfout in AssettoServer 0.0.54).
- Rijstrookwissels vloeiend en trager (instelbaar per snelheid), met knipperlicht.
- Uit-elkaar-check: twee AI rijden niet meer door elkaar heen.
- Geleerde profielen per baan en auto worden bewaard en bij de volgende start geladen.
- Blauwe vlag met instelbare kant (Optimaal kijkt naar de volgende bocht).
- AI gebruikt `ai_hints.ini` (snelheidshints en gevaarzones) en `side_l/side_r.csv` uit de data-map van de baan.
- Knop "Baan controleren" met aanbevolen waarden.
- Vrije zijpositie: de AI kan naast zijn lijn rijden, voor de blauwe vlag, verdedigen en uit elkaar blijven.
- AI mag sneller door een bocht als spelers laten zien dat het kan.
- Testset voor ontwikkeling: 5 banen (3 Kunos, Nordschleife, 1 mod) met een testclient.

### Opgelost
- Server startte niet als de plugin in de servermap ouder was dan de config. De wrapper vergelijkt de plugin nu en werkt hem bij Start bij.
- Spawnvenster terug naar het oude gedrag; het smalle venster gaf onrealistisch snelle AI.
- Gevaarzones over bijna de hele ronde (zoals bij Assen) blokkeren geen wissels meer.

### Opgeruimd
- Werkmap van ruim 5 GB naar ongeveer 0,2 GB.
- Visual C++ runtime zit in de exe.

## 0.1.0 (21 november 2026)

### Nieuw
- Eerste werkende wrapper: servers aanmaken, starten en stoppen, met cfg, content en vrije poort automatisch geregeld.
- Meerdere servers tegelijk, met live console.
- Deellink in het formaat van Content Manager, met kopieerknop.
- Trackkiezer en autokiezer als tegels met preview, plus een interactieve wereldbol.
- Entry list als tegels of tabel, met selectie en bulkacties (AI-modus, andere auto, skins verdelen, dupliceren, verwijderen).
- Vormgeving in de stijl van rust-ui, donker en licht thema.
- Tab Plugins: plugins aan en uit zetten, installeren en bijwerken.
- RubberbandPlugin met eigen tab: moeilijkheid van Easy tot Impossible, tempo per auto uit vermogen, gewicht en grip.
- Modus per server (Free roam of Race), spawnafstand, beter letten op de speler.
- Experimenteel: extra rijlijnen (0 tot 3) en Smarter AI (inhalen, slipstream, fouten).
- Persoonlijkheid per coureur, blauwe vlag, eigen rijlijn, rem- en tractiefouten, profielen Track day, Race en Hotlap.
- Release-build zonder consolevenster.

### Opgelost
- Content Manager-ID in de servernaam wordt automatisch verwijderd (AssettoServer weigerde te starten).
- Track params zonder geotags: terugval op het midden van het land met de juiste tijdzone.
- Auto zonder data.acd: duidelijke melding en knop "Checksums negeren".
- AI-spline van een layout wordt gekopieerd naar de plek waar AssettoServer 0.0.54 zoekt.
- Previews die eigenlijk JPEG zijn, worden goed herkend.
