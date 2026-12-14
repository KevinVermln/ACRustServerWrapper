//! Demomodus voor de productvideo. Standaard uit; alleen actief met `WRAPPER_DEMO=1`.
//!
//! De app speelt dan zelf een vast script af: een nagebootste muis met echte klikken
//! (via `raw_input_hook`), bijschriften en titelkaarten. Met `WRAPPER_DEMO_OUT=<pad.mp4>` en
//! `WRAPPER_DEMO_FFMPEG=<ffmpeg.exe>` gaat elk frame ook naar ffmpeg. De klok loopt dan virtueel
//! (vaste stap per frame), zodat de video vloeiend is, hoe traag het opnemen ook gaat.
//!
//! Schermen geven met [`mark`] door waar een knop staat; het script mikt de muis daarop.
//! Buiten de demomodus doet [`mark`] niets.

use crate::app::{Tab, WrapperApp};
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

static ACTIVE: OnceLock<bool> = OnceLock::new();
/// (sleutel, plek, frame) van alles wat schermen markeren.
static MARKS: Mutex<Vec<(String, Rect, u64)>> = Mutex::new(Vec::new());

/// Staat de demomodus aan (`WRAPPER_DEMO=1`)?
pub(crate) fn active() -> bool {
    *ACTIVE.get_or_init(|| std::env::var("WRAPPER_DEMO").map(|v| v.trim() == "1").unwrap_or(false))
}

/// Schermtaal van de demo: Nederlands, of Engels met `WRAPPER_DEMO_LANG=en`.
pub(crate) fn lang() -> crate::i18n::Lang {
    match std::env::var("WRAPPER_DEMO_LANG") {
        Ok(v) if v.trim().eq_ignore_ascii_case("en") => crate::i18n::Lang::En,
        _ => crate::i18n::Lang::Nl,
    }
}

/// `WRAPPER_DEMO_CLEAN=1`: niets over de app heen tekenen (voor screenshots).
fn clean() -> bool {
    static C: OnceLock<bool> = OnceLock::new();
    *C.get_or_init(|| std::env::var("WRAPPER_DEMO_CLEAN").map(|v| v.trim() == "1").unwrap_or(false))
}

/// Onthoudt waar een element staat, zodat het script erheen kan bewegen. Doet niets buiten de demomodus.
pub(crate) fn mark(ctx: &egui::Context, key: &str, rect: Rect) {
    if !active() {
        return;
    }
    let f = ctx.frame_nr();
    let mut m = MARKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = m.iter_mut().find(|e| e.0 == key) {
        e.1 = rect;
        e.2 = f;
    } else {
        m.push((key.to_string(), rect, f));
    }
}

/// [`mark`] voor een widget.
pub(crate) fn mark_resp(key: &str, r: &egui::Response) {
    mark(&r.ctx, key, r.rect);
}

/// Plek van een element uit dit of het vorige frame: eerst exacte sleutel, anders de eerste die ermee begint.
fn find(ctx: &egui::Context, prefix: &str) -> Option<Rect> {
    // Het script noemt Nederlandse labels; in een andere taal die delen vertalen.
    let translated: String = prefix
        .split(':')
        .map(|part| crate::i18n::from_nl(part).unwrap_or(part))
        .collect::<Vec<_>>()
        .join(":");
    let prefix = translated.as_str();
    let now = ctx.frame_nr();
    let m = MARKS.lock().unwrap_or_else(|e| e.into_inner());
    let fresh = |e: &&(String, Rect, u64)| e.2 + 2 >= now;
    if let Some(e) = m.iter().filter(fresh).find(|e| e.0 == prefix) {
        return Some(e.1);
    }
    m.iter().filter(fresh).filter(|e| e.0.starts_with(prefix)).min_by(|a, b| a.0.cmp(&b.0)).map(|e| e.1)
}

/// Waar de muis heen moet.
#[derive(Clone, Copy)]
enum Target {
    /// Midden van een gemarkeerd element.
    Mark(&'static str),
    /// Punt binnen een element, als fractie van breedte en hoogte.
    In(&'static str, f32, f32),
    /// Punt op het scherm, als fractie.
    Screen(f32, f32),
}

#[derive(Clone, Copy)]
enum Act {
    /// Wacht tot het laadscherm weg is.
    WaitLoaded,
    /// Bijschrift onderin (blijft staan tot het volgende).
    Caption(&'static str, &'static str),
    NoCaption,
    /// Titelkaart over het hele scherm, zoveel seconden.
    Title(&'static str, &'static str, f32),
    Wait(f32),
    Move(Target, f32),
    Click,
    Type(&'static str),
    Key(egui::Key),
    /// Scrollen onder de muis: punten (negatief = omlaag) over zoveel seconden.
    Scroll(f32, f32),
    /// Slepen vanaf de muis: verplaatsing over zoveel seconden.
    Drag(f32, f32, f32),
    /// Scrollen (onder de muis) tot de bovenkant van een element netjes in beeld staat.
    Reveal(&'static str),
    Run(fn(&mut WrapperApp)),
    /// Iets in de egui-staat zetten (zoals een gekozen weergave).
    RunCtx(fn(&egui::Context)),
}

use Act::*;
use Target::*;

/// Rondleiding langs elk scherm, voor screenshots ter controle (`WRAPPER_DEMO_SCRIPT=tour`).
fn tour() -> Vec<Act> {
    use crate::server::cm_forms::ServerSub;
    vec![
        WaitLoaded,
        NoCaption,
        Run(|a| a.tab = Tab::Server),
        Wait(1.5),
        Reveal("pick_track"),
        Wait(1.5),
        Run(|a| a.server_sub = ServerSub::Rules),
        Wait(1.5),
        Run(|a| a.server_sub = ServerSub::Conditions),
        Wait(1.5),
        Run(|a| a.server_sub = ServerSub::Sessions),
        Wait(1.5),
        Run(|a| a.server_sub = ServerSub::Other),
        Wait(1.5),
        Run(|a| a.server_sub = ServerSub::Content),
        Wait(1.5),
        Run(|a| a.server_sub = ServerSub::Main),
        Run(|a| a.picker = Some(crate::app::PickTarget::Server(0))),
        Wait(2.5),
        Run(|a| a.picker = None),
        Run(|a| a.car_picker = Some(crate::app::CarPickTarget::Bulk)),
        Wait(2.5),
        Run(|a| a.car_picker = None),
        Run(|a| a.tab = Tab::EntryList),
        Wait(1.5),
        Move(Mark("sel:AI"), 0.4),
        Click,
        Wait(1.5),
        Run(|a| a.tab = Tab::Ai),
        RunCtx(|c| c.data_mut(|d| d.insert_persisted(egui::Id::new("ai_view_advanced"), true))),
        Wait(1.5),
        Reveal("spline_check"),
        Move(Mark("spline_check"), 0.4),
        Click,
        Wait(1.5),
        Reveal("t3d_toggle"),
        Move(Mark("t3d_toggle"), 0.4),
        Click,
        Wait(2.0),
        Run(|a| a.tab = Tab::Plugins),
        Wait(1.5),
        Run(|a| a.tab = Tab::Advanced),
        Wait(1.5),
        Run(|a| a.tab = Tab::Players),
        Wait(1.5),
        Run(|a| a.tab = Tab::Log),
        Wait(1.5),
        Run(|a| a.show_settings = true),
        Wait(1.5),
        Run(|a| a.show_settings = false),
        Run(|a| a.tab = Tab::Server),
        Move(Mark("new_server"), 0.4),
        Click,
        Wait(2.0),
    ]
}

/// Het script van de productvideo.
fn script() -> Vec<Act> {
    vec![
        Caption("Laadscherm", "Banen en auto's uit je AC-installatie worden parallel ingelezen"),
        WaitLoaded,
        NoCaption,
        Title("AC Server Wrapper", "AssettoServer-servers beheren zonder ini-bestanden", 3.2),
        // Serverlijst
        Caption("Al je servers in één lijst", "Status, poorten en per server een eigen map. Starten en stoppen met één klik"),
        Move(Mark("server:1"), 0.9),
        Click,
        Wait(1.2),
        Move(Mark("server:2"), 0.6),
        Click,
        Wait(1.0),
        Move(Mark("server:0"), 0.6),
        Click,
        Wait(1.2),
        // Nieuwe server
        Caption("Nieuwe server in één venster", "Naam, track, spelers- en AI-slots; de wrapper zet de servermap voor je klaar"),
        Move(Mark("new_server"), 0.8),
        Click,
        Wait(2.6),
        Run(|a| a.wizard = None),
        Wait(0.3),
        // Server-tab: Main en trackkiezer
        Caption("Tab Server, ingedeeld zoals Content Manager", "Main, Regels, Condities, Sessies, Overig en Content delen"),
        Move(Mark("tab:Server"), 0.7),
        Click,
        Wait(1.6),
        Move(Screen(0.62, 0.62), 0.6),
        Scroll(-700.0, 1.0),
        Wait(0.3),
        Caption("Trackkiezer met wereldbol", "Elke baan op de kaart; groen betekent een layout met AI-spline"),
        Move(Mark("pick_track"), 0.8),
        Click,
        Wait(1.2),
        Move(In("globe", 0.62, 0.45), 0.7),
        Drag(-170.0, 30.0, 1.4),
        Wait(0.5),
        Caption("Zoeken draait de bol mee", "Typ een naam, map of land; de bol vliegt naar de eerste treffer"),
        Move(Mark("track_search"), 0.7),
        Click,
        Type("monza"),
        Wait(2.2),
        Move(In("globe", 0.5, 0.5), 0.6),
        Scroll(160.0, 0.8),
        Wait(0.6),
        Click,
        Wait(2.0),
        Run(|a| {
            a.picker = None;
            a.picker_filter.clear();
        }),
        Wait(0.4),
        // Subtabs
        Caption("Regels, condities en sessies", "Alles in server_cfg.ini, met schuiven in plaats van losse getallen"),
        Move(Mark("tab:Regels"), 0.7),
        Click,
        Wait(1.4),
        Move(Mark("tab:Condities"), 0.5),
        Click,
        Wait(1.4),
        Move(Mark("tab:Sessies"), 0.5),
        Click,
        Wait(1.4),
        Caption("Content delen", "Spelers downloaden ontbrekende auto's en de baan via de wrapper of een downloadlink"),
        Move(Mark("tab:Content delen"), 0.6),
        Click,
        Wait(2.6),
        Move(Mark("tab:Main"), 0.6),
        Click,
        Wait(0.4),
        // Entry list
        Caption("Entry list als tegels", "Elke slot met preview, skin en AI-modus"),
        Move(Mark("tab:Entry list"), 0.7),
        Click,
        Wait(1.8),
        Caption("Autokiezer met filters en meerkeuze", "Klasse, DLC of bron, merk, land en tags, met aantallen zoals in Content Manager"),
        Move(Mark("bulk_pick"), 0.8),
        Click,
        Wait(1.2),
        Move(Mark("facet:Merk"), 0.7),
        Click,
        Wait(0.6),
        Move(Mark("facet_val:Merk:BMW"), 0.6),
        Click,
        Wait(0.5),
        Key(egui::Key::Escape),
        Move(Mark("car_search"), 0.6),
        Click,
        Type("racing"),
        Wait(0.6),
        Move(Mark("car:ks_bmw_m235i_racing"), 0.7),
        Click,
        Wait(0.6),
        Run(|a| a.car_filter.clear()),
        Move(Mark("car_search"), 0.6),
        Click,
        Type("dtm"),
        Wait(0.6),
        Move(Mark("car:bmw_m3_e30_dtm"), 0.7),
        Click,
        Wait(0.8),
        Move(Mark("car_pick_done"), 0.6),
        Click,
        Wait(0.6),
        Caption("Meerdere auto's tegelijk toevoegen", "Elke gekozen auto krijgt zijn eigen slots, skins worden verdeeld"),
        Move(Mark("bulk_add"), 0.7),
        Click,
        Wait(1.2),
        Move(Screen(0.62, 0.72), 0.6),
        Scroll(-420.0, 1.2),
        Wait(1.0),
        Caption("Bulkacties op een selectie", "AI-modus, andere auto, skins verdelen, dupliceren of verwijderen in één keer"),
        Scroll(420.0, 0.6),
        Move(Mark("sel:AI"), 0.7),
        Click,
        Wait(1.2),
        Move(Mark("bulk:skins"), 0.7),
        Click,
        Wait(1.4),
        Caption("Controles met snelle oplossing", "De wrapper ziet wat de server laat struikelen en biedt een knop om het op te lossen"),
        Move(Mark("fix:"), 0.8),
        Wait(1.6),
        Click,
        Wait(1.4),
        Run(|a| {
            a.slot_sel.clear();
            a.car_filters = Default::default();
        }),
        // Overige tabs
        Caption("En verder", "Plugins, AI-verkeer, alle YAML-instellingen en de serverconsole"),
        Move(Mark("tab:Plugins"), 0.7),
        Click,
        Wait(1.3),
        Run(|a| a.tab = Tab::Ai),
        Wait(1.3),
        Move(Mark("tab:Geavanceerd"), 0.5),
        Click,
        Wait(1.3),
        Run(|a| a.tab = Tab::Server),
        // Instellingen
        Caption("Hardlinks: geen dubbele content", "Banen en auto's delen met de AC-installatie, met precheck per map"),
        Move(Mark("settings_btn"), 0.8),
        Click,
        Wait(0.8),
        Move(Mark("set_hardlinks"), 0.8),
        Wait(2.6),
        Run(|a| a.show_settings = false),
        // Changelog
        Caption("Changelog in de app", "Wat er nieuw is in de wrapper en de RubberbandPlugin, onderaan de zijbalk"),
        Move(Mark("changelog_link"), 0.8),
        Click,
        Wait(1.0),
        Move(Screen(0.5, 0.5), 0.5),
        Scroll(-500.0, 1.6),
        Wait(1.0),
        Run(|a| a.show_changelog = false),
        // Rubberband AI: de kern van de app, als finale.
        NoCaption,
        Title("Rubberband AI", "Racen tegen AI die zich aanpast aan jouw tempo", 3.0),
        Caption("Eigen plugin voor AssettoServer", "Standaard rijdt AI als verkeer. De RubberbandPlugin maakt er tegenstanders van die met je meevechten"),
        Run(|a| a.tab = Tab::Ai),
        Wait(2.4),
        Caption("Van verkeer naar race in één klik", "Free roam is gewoon AssettoServer-verkeer. Race zet de plugin aan met race-instellingen; terug zet je oude instellingen terug"),
        Move(Mark("tab:Free roam"), 0.7),
        Click,
        Wait(1.8),
        Move(Mark("tab:Race (rubberband)"), 0.6),
        Click,
        Wait(2.2),
        Caption("Profielen voor elk soort avond", "Track day, Race of Hotlap: één klik zet moeilijkheid, karakters, blauwe vlag, fouten en spawn-afstand"),
        Move(Mark("rb_profile:Track day"), 0.7),
        Click,
        Wait(2.2),
        Move(Mark("rb_profile:Hotlap"), 0.6),
        Click,
        Wait(2.2),
        Move(Mark("rb_profile:Race"), 0.6),
        Click,
        Wait(2.2),
        Caption("Moeilijkheid van Easy tot Impossible", "Bij elk niveau staat wat de AI doet: tempo, inhaalboost, bochtsnelheid en remmen"),
        Move(Mark("rb_diff:Easy"), 0.7),
        Click,
        Wait(1.6),
        Move(Mark("rb_diff:Hard"), 0.5),
        Click,
        Wait(1.6),
        Move(Mark("rb_diff:Expert"), 0.5),
        Click,
        Wait(1.6),
        Caption("Het elastiek", "Ligt de AI achter, dan krijgt hij boost. Ligt hij voor, dan houdt hij in. Zo blijft er altijd iemand om mee te vechten"),
        Move(In("rb_tempo", 0.35, 0.5), 0.8),
        Wait(3.6),
        Caption("Scherpte", "Schroeft elk niveau verder op of terug; +100 % is ongeveer één niveau hoger"),
        Move(In("rb_sharp", 0.18, 0.5), 0.7),
        Drag(36.0, 0.0, 1.2),
        Wait(1.6),
        Move(Screen(0.62, 0.55), 0.6),
        Reveal("card:Druk zetten na inhalen"),
        Caption("Druk zetten na inhalen", "Een AI die je net inhaalde, hangt aan je bumper: extra boost, later remmen, sneller door de bocht"),
        Move(In("rb_chase_secs", 0.2, 0.5), 0.7),
        Drag(14.0, 0.0, 0.8),
        Wait(2.6),
        Move(Screen(0.62, 0.55), 0.5),
        Reveal("card:Coureurs"),
        Caption("Elke AI een eigen karakter", "Eigen tempo, agressie en voorzichtigheid per coureur: de één remt laat, de ander maakt minder fouten"),
        Move(In("rb_spread", 0.2, 0.5), 0.7),
        Drag(12.0, 0.0, 0.8),
        Wait(2.6),
        Move(Screen(0.62, 0.55), 0.5),
        Reveal("card:Spawnen"),
        Caption("Slim spawnen", "AI verschijnt vóór je en verdwijnt sneller achter je, zodat er steeds nieuwe tegenstanders voor je rijden"),
        Wait(3.6),
        Reveal("card:Letten op de speler"),
        Caption("Respect voor de speler", "AI remt voor spelers naast en schuin vóór zich, en maakt bij de blauwe vlag baan voor wie sneller is"),
        Wait(3.6),
        Reveal("card:Rijstrookwissel en remmen"),
        Caption("Rijden als een coureur", "Vloeiend van lijn wisselen, op tijd remmen voor bochten en de AI-hints van de baan gebruiken"),
        Wait(3.6),
        Reveal("card:Leren van spelers"),
        Caption("Leren van spelers", "De AI onthoudt per stuk baan hoe hard spelers daar rijden, en weet dat bij de volgende start nog"),
        Wait(3.6),
        Caption("Alles direct in de plugin-config", "Geen YAML met de hand: de wrapper schrijft het weg en controleert dat elke instelling in de plugin bestaat"),
        Wait(3.2),
        NoCaption,
        Move(Screen(0.92, 0.9), 0.6),
        Title("AC Server Wrapper", "Servers, auto's, tracks en race-AI op één plek", 3.4),
    ]
}

/// Opname naar ffmpeg op een eigen thread.
struct Capture {
    tx: Option<SyncSender<Arc<egui::ColorImage>>>,
    handle: Option<JoinHandle<Result<usize, String>>>,
    fps: f64,
}

impl Capture {
    /// `video`: (ffmpeg, uitvoer-mp4). `shots`: map voor een PNG per seconde (ter controle).
    fn start(video: Option<(PathBuf, PathBuf)>, shots: Option<PathBuf>, fps: u32) -> Self {
        // Begrensde wachtrij: het tekenen wacht op ffmpeg in plaats van het geheugen te vullen.
        let (tx, rx) = sync_channel::<Arc<egui::ColorImage>>(4);
        let handle = std::thread::spawn(move || -> Result<usize, String> {
            let mut child: Option<(std::process::Child, [usize; 2])> = None;
            let mut n = 0;
            for img in rx {
                if let Some(dir) = &shots {
                    if n % fps as usize == 0 {
                        let _ = std::fs::create_dir_all(dir);
                        let [w, h] = img.size;
                        let path = dir.join(format!("{:04}.png", n / fps as usize));
                        if let Err(e) = image::save_buffer(&path, img.as_raw(), w as u32, h as u32, image::ExtendedColorType::Rgba8) {
                            log::warn!("demo: {} niet opgeslagen: {e}", path.display());
                        }
                    }
                }
                let Some((ffmpeg, out)) = &video else {
                    n += 1;
                    continue;
                };
                if child.is_none() {
                    let [w, h] = img.size;
                    let log = std::fs::File::create(out.with_extension("ffmpeg.log")).map_err(|e| e.to_string())?;
                    let mut cmd = std::process::Command::new(ffmpeg);
                    cmd.args(["-y", "-hide_banner", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
                        .arg(format!("{w}x{h}"))
                        .args(["-framerate", &fps.to_string(), "-i", "-"])
                        .args(["-vf", "scale=1920:1080:flags=lanczos,format=yuv420p"])
                        .args(["-c:v", "libx264", "-preset", "slow", "-crf", "18", "-movflags", "+faststart"])
                        .arg(out)
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::null())
                        .stderr(log);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
                    }
                    let c = cmd.spawn().map_err(|e| format!("ffmpeg starten mislukt: {e}"))?;
                    log::info!("demo: opname {w}x{h} @ {fps} fps naar {}", out.display());
                    child = Some((c, img.size));
                }
                let (c, size) = child.as_mut().unwrap();
                if img.size != *size {
                    continue; // venster van grootte veranderd; frame overslaan
                }
                c.stdin.as_mut().unwrap().write_all(img.as_raw()).map_err(|e| e.to_string())?;
                n += 1;
            }
            if let Some((mut c, _)) = child {
                drop(c.stdin.take());
                let st = c.wait().map_err(|e| e.to_string())?;
                if !st.success() {
                    return Err(format!("ffmpeg stopte met {st}"));
                }
            }
            Ok(n)
        });
        Self { tx: Some(tx), handle: Some(handle), fps: fps as f64 }
    }

    fn finish(&mut self) {
        drop(self.tx.take());
        if let Some(h) = self.handle.take() {
            match h.join() {
                Ok(Ok(n)) => log::info!("demo: {n} frames opgenomen"),
                Ok(Err(e)) => log::error!("demo: opname mislukt: {e}"),
                Err(_) => log::error!("demo: opnamethread gecrasht"),
            }
        }
    }
}

pub(crate) struct Demo {
    script: Vec<Act>,
    idx: usize,
    /// Tijd binnen de huidige stap.
    act_t: f64,
    /// Stap net begonnen (voor eenmalige voorbereiding).
    fresh: bool,
    /// Totale scripttijd, voor overgangen.
    clock: f64,
    cursor: Pos2,
    from: Pos2,
    to: Option<Pos2>,
    pending: Vec<egui::Event>,
    sub: u32,
    caption: Option<(&'static str, &'static str, f64)>,
    caption_out: Option<(&'static str, &'static str, f64)>,
    ripple: Option<(Pos2, f64)>,
    capture: Option<Capture>,
    /// Virtuele egui-tijd (alleen bij opnemen, na het laden).
    vtime: Option<f64>,
    real_start: std::time::Instant,
    real_frames: u64,
    frame: u64,
    /// Na het script: nog zoveel frames voor de laatste screenshot.
    ending: Option<u32>,
}

impl Demo {
    /// Nieuwe demo als `WRAPPER_DEMO=1`.
    pub(crate) fn from_env() -> Option<Box<Self>> {
        if !active() {
            return None;
        }
        let fps: u32 = std::env::var("WRAPPER_DEMO_FPS").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
        let video = match (std::env::var_os("WRAPPER_DEMO_FFMPEG"), std::env::var_os("WRAPPER_DEMO_OUT")) {
            (Some(ff), Some(out)) => Some((PathBuf::from(ff), PathBuf::from(out))),
            _ => None,
        };
        let shots = std::env::var_os("WRAPPER_DEMO_SHOTS").map(PathBuf::from);
        let capture = (video.is_some() || shots.is_some()).then(|| Capture::start(video, shots, fps));
        Some(Box::new(Self {
            script: if std::env::var("WRAPPER_DEMO_SCRIPT").is_ok_and(|v| v.trim() == "tour") { tour() } else { script() },
            idx: 0,
            act_t: 0.0,
            fresh: true,
            clock: 0.0,
            cursor: egui::pos2(760.0, 430.0),
            from: Pos2::ZERO,
            to: None,
            pending: Vec::new(),
            sub: 0,
            caption: None,
            caption_out: None,
            ripple: None,
            capture,
            vtime: None,
            real_start: std::time::Instant::now(),
            real_frames: 0,
            frame: 0,
            ending: None,
        }))
    }

    /// Voor elk frame: eigen invoer erin, echte muis en toetsen eruit, screenshots naar ffmpeg.
    pub(crate) fn input_hook(&mut self, raw: &mut egui::RawInput) {
        let mut shots = Vec::new();
        raw.events.retain(|e| match e {
            egui::Event::Screenshot { image, .. } => {
                shots.push(image.clone());
                false
            }
            egui::Event::PointerMoved(_)
            | egui::Event::PointerButton { .. }
            | egui::Event::PointerGone
            | egui::Event::Scroll(_)
            | egui::Event::MouseWheel { .. }
            | egui::Event::Zoom(_)
            | egui::Event::Text(_)
            | egui::Event::Key { .. } => false,
            _ => true,
        });
        if let Some(tx) = self.capture.as_ref().and_then(|c| c.tx.as_ref()) {
            for s in shots {
                let _ = tx.send(s);
            }
        }
        if let Some(t) = self.vtime {
            raw.time = Some(t);
            raw.predicted_dt = (1.0 / self.fps()) as f32;
        }
        raw.events.push(egui::Event::PointerMoved(self.cursor));
        raw.events.append(&mut self.pending);
    }

    fn fps(&self) -> f64 {
        self.capture.as_ref().map(|c| c.fps).unwrap_or(30.0)
    }

    /// Na het tekenen van de app: script verder, overlay tekenen, frame opnemen.
    pub(crate) fn frame(&mut self, app: &mut WrapperApp, ctx: &egui::Context) {
        self.frame += 1;
        // Venster op een vaste 1536×864 punten en 1920×1080 pixels zetten.
        // WRAPPER_DEMO_PPP en WRAPPER_DEMO_SIZE (bijv. 2000x1080): ander schermformaat voor controle-screenshots.
        let target_ppp: f32 = std::env::var("WRAPPER_DEMO_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.25);
        let size = std::env::var("WRAPPER_DEMO_SIZE")
            .ok()
            .and_then(|v| v.split_once('x').and_then(|(w, h)| Some(egui::vec2(w.parse().ok()?, h.parse().ok()?))))
            .unwrap_or(egui::vec2(1536.0, 864.0));
        if self.frame == 1 {
            ctx.set_zoom_factor(target_ppp / ctx.native_pixels_per_point().unwrap_or(1.0));
        }
        if self.frame == 3 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
        let loading = app.loading.is_some();
        let recording = self.capture.is_some();
        if recording && !loading && self.vtime.is_none() && self.frame > 6 {
            self.vtime = Some(ctx.input(|i| i.time) + 1.0 / self.fps());
        }
        let dt = if self.vtime.is_some() { 1.0 / self.fps() } else { (ctx.input(|i| i.stable_dt) as f64).min(0.1) };
        if let Some(t) = &mut self.vtime {
            *t += dt;
        }
        self.clock += dt;
        if self.ending.is_none() {
            self.run(app, ctx, dt, loading);
        }
        self.paint(ctx);

        // Opnemen: tijdens het laden op echte tijd, daarna elk frame.
        if let Some(n) = &mut self.ending {
            if *n == 0 {
                if let Some(c) = &mut self.capture {
                    c.finish();
                }
                self.capture = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            *n -= 1;
        } else if recording && self.frame > 6 {
            let due = if self.vtime.is_some() {
                true
            } else {
                let el = self.real_start.elapsed().as_secs_f64();
                if el * self.fps() >= self.real_frames as f64 {
                    self.real_frames = (el * self.fps()) as u64 + 1;
                    true
                } else {
                    false
                }
            };
            if due {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
        }
        ctx.request_repaint();
    }

    fn next(&mut self) {
        self.idx += 1;
        self.act_t = 0.0;
        self.fresh = true;
        self.sub = 0;
        self.to = None;
    }

    fn resolve(ctx: &egui::Context, t: Target) -> Option<Pos2> {
        let screen = ctx.screen_rect();
        match t {
            Mark(k) => find(ctx, k).map(|r| r.center()),
            In(k, fx, fy) => find(ctx, k).map(|r| r.min + egui::vec2(r.width() * fx, r.height() * fy)),
            Screen(fx, fy) => Some(screen.min + egui::vec2(screen.width() * fx, screen.height() * fy)),
        }
    }

    fn press(&mut self, pressed: bool) {
        self.pending.push(egui::Event::PointerButton {
            pos: self.cursor,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }

    fn run(&mut self, app: &mut WrapperApp, ctx: &egui::Context, dt: f64, loading: bool) {
        self.act_t += dt;
        // Meerdere directe stappen per frame mogen; stappen met duur stoppen de lus.
        for _ in 0..32 {
            let Some(act) = self.script.get(self.idx).copied() else {
                self.ending = Some(3);
                return;
            };
            let fresh = std::mem::take(&mut self.fresh);
            let done = match act {
                WaitLoaded => !loading,
                Caption(t, s) => {
                    if let Some((a, b, _)) = self.caption.take() {
                        self.caption_out = Some((a, b, self.clock));
                    }
                    self.caption = Some((t, s, self.clock));
                    true
                }
                NoCaption => {
                    if let Some((a, b, _)) = self.caption.take() {
                        self.caption_out = Some((a, b, self.clock));
                    }
                    true
                }
                Title(_, _, secs) | Wait(secs) => self.act_t >= secs as f64,
                Move(t, secs) => {
                    if fresh || self.to.is_none() {
                        self.from = self.cursor;
                        self.to = Self::resolve(ctx, t);
                        if self.to.is_none() {
                            // Nog niet in beeld: even wachten, daarna overslaan.
                            self.fresh = true;
                            if self.act_t > 3.0 {
                                log::warn!("demo: doel niet gevonden in stap {}", self.idx);
                                self.next();
                                continue;
                            }
                            return;
                        }
                        self.act_t = 0.0;
                    }
                    let k = ease((self.act_t / secs as f64).min(1.0)) as f32;
                    let to = self.to.unwrap();
                    self.cursor = self.from + (to - self.from) * k;
                    self.act_t >= secs as f64
                }
                Click => {
                    if fresh {
                        self.press(true);
                        self.ripple = Some((self.cursor, self.clock));
                        self.sub = 1;
                    } else if self.sub == 1 && self.act_t >= 0.07 {
                        self.press(false);
                        self.sub = 2;
                    }
                    self.sub == 2 && self.act_t >= 0.25
                }
                Type(text) => {
                    let n = text.chars().count();
                    let due = ((self.act_t / 0.09) as usize + 1).min(n);
                    while (self.sub as usize) < due {
                        let c = text.chars().nth(self.sub as usize).unwrap();
                        self.pending.push(egui::Event::Text(c.to_string()));
                        self.sub += 1;
                    }
                    self.sub as usize >= n && self.act_t >= n as f64 * 0.09 + 0.2
                }
                Key(key) => {
                    for pressed in [true, false] {
                        self.pending.push(egui::Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    true
                }
                Scroll(dy, secs) => {
                    if self.act_t - dt < secs as f64 {
                        self.pending.push(egui::Event::Scroll(egui::vec2(0.0, (dy as f64 * dt / secs as f64) as f32)));
                    }
                    self.act_t >= secs as f64
                }
                Drag(dx, dy, secs) => {
                    if fresh {
                        self.from = self.cursor;
                        self.press(true);
                    }
                    let k = ease((self.act_t / secs as f64).min(1.0)) as f32;
                    self.cursor = self.from + egui::vec2(dx, dy) * k;
                    let done = self.act_t >= secs as f64;
                    if done {
                        self.pending.push(egui::Event::PointerMoved(self.cursor));
                        self.press(false);
                    }
                    done
                }
                Run(f) => {
                    f(app);
                    true
                }
                RunCtx(f) => {
                    f(ctx);
                    true
                }
                Reveal(key) => match find(ctx, key) {
                    None => {
                        if self.act_t > 3.0 {
                            log::warn!("demo: doel niet gevonden in stap {}", self.idx);
                            true
                        } else {
                            false
                        }
                    }
                    Some(r) => {
                        // Doel: bovenkant van het element op ongeveer een kwart van het scherm.
                        let target = ctx.screen_rect().top() + 250.0;
                        let diff = target - r.top();
                        let moved = (r.top() - self.from.y).abs() > 0.5;
                        self.from.y = r.top();
                        if moved || fresh {
                            self.sub = 0;
                        } else {
                            self.sub += 1;
                        }
                        // Klaar als het staat, of als het niet verder kan (einde van de lijst).
                        let done = diff.abs() < 6.0 || self.sub > 12 || self.act_t > 8.0;
                        if !done {
                            let step = (diff * 0.12).clamp(-38.0, 38.0);
                            let step = if step.abs() < 3.0 { 3.0 * step.signum() } else { step };
                            self.pending.push(egui::Event::Scroll(egui::vec2(0.0, step)));
                        }
                        done
                    }
                },
            };
            if !done {
                return;
            }
            self.next();
        }
    }

    /// Muis, klik-rimpel, bijschrift en titelkaart over de app heen.
    fn paint(&self, ctx: &egui::Context) {
        // Schone screenshots: geen bijschrift, titelkaart, rimpel of muis.
        if clean() {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, egui::Id::new("demo_overlay")));
        let screen = ctx.screen_rect();
        let p = theme::palette();

        // Bijschrift onderin, met in- en uitfaden.
        let fade = 0.35;
        let draw_caption = |title: &str, sub: &str, alpha: f32| {
            if alpha <= 0.0 {
                return;
            }
            let a = |c: Color32| c.gamma_multiply(alpha);
            let wrap = 860.0;
            let tg = painter.layout(title.to_string(), theme::semibold(22.0), a(Color32::WHITE), wrap);
            let sg = painter.layout(sub.to_string(), egui::FontId::proportional(15.0), a(Color32::from_gray(200)), wrap);
            let w = tg.size().x.max(sg.size().x) + 48.0;
            let h = tg.size().y + sg.size().y + 30.0;
            let lift = (1.0 - alpha) * 10.0;
            let rect = Rect::from_center_size(
                egui::pos2(screen.center().x + 110.0, screen.bottom() - 62.0 - h / 2.0 + lift),
                egui::vec2(w, h),
            );
            painter.rect(rect, 12.0, Color32::from_rgba_unmultiplied(14, 16, 22, (232.0 * alpha) as u8), egui::Stroke::new(1.0_f32, a(Color32::from_gray(70))));
            painter.rect_filled(
                Rect::from_min_size(rect.min + egui::vec2(0.0, 10.0), egui::vec2(4.0, h - 20.0)),
                2.0,
                a(p.primary),
            );
            painter.galley(rect.min + egui::vec2(24.0, 13.0), tg.clone(), Color32::WHITE);
            painter.galley(rect.min + egui::vec2(24.0, 17.0 + tg.size().y), sg, Color32::WHITE);
        };
        if let Some((t, s, at)) = self.caption_out {
            let k = 1.0 - ((self.clock - at) / fade).min(1.0) as f32;
            draw_caption(t, s, k);
        }
        if let Some((t, s, at)) = self.caption {
            // Na een vorig bijschrift eerst dat laten verdwijnen.
            let delay = if self.caption_out.is_some_and(|(_, _, out)| out == at) { fade } else { 0.0 };
            let k = ((self.clock - at - delay) / fade).clamp(0.0, 1.0) as f32;
            draw_caption(t, s, k);
        }

        // Titelkaart.
        if let Some(Title(title, sub, secs)) = self.script.get(self.idx).copied() {
            let t = self.act_t as f32;
            let alpha = (t / 0.5).min(1.0).min(((secs - t) / 0.5).max(0.0));
            if alpha > 0.0 {
                let a = |c: Color32| c.gamma_multiply(alpha);
                painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(10, 12, 16, (238.0 * alpha) as u8));
                let c = screen.center();
                let rise = (1.0 - alpha) * 12.0;
                painter.text(c + egui::vec2(0.0, -78.0 + rise), egui::Align2::CENTER_CENTER, "\u{EB15}", egui::FontId::proportional(54.0), a(Color32::WHITE));
                painter.text(c + egui::vec2(0.0, -10.0 + rise), egui::Align2::CENTER_CENTER, title, theme::semibold(48.0), a(Color32::WHITE));
                painter.text(c + egui::vec2(0.0, 44.0 + rise), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(21.0), a(Color32::from_gray(190)));
                painter.rect_filled(
                    Rect::from_center_size(c + egui::vec2(0.0, 84.0 + rise), egui::vec2(64.0 * alpha, 3.0)),
                    1.5,
                    a(p.primary),
                );
            }
        }

        // Klik-rimpel.
        if let Some((pos, at)) = self.ripple {
            let k = ((self.clock - at) / 0.45) as f32;
            if (0.0..1.0).contains(&k) {
                painter.circle_stroke(pos, 6.0 + 22.0 * k, egui::Stroke::new(2.5_f32, p.primary.gamma_multiply(1.0 - k)));
            }
        }

        // Muis: een pijl uit twee convexe delen, eerst donker (rand), dan wit. Niet op een titelkaart.
        if matches!(self.script.get(self.idx), Some(Title(..))) {
            return;
        }
        let o = self.cursor;
        let pts = |v: &[(f32, f32)], grow: f32| -> Vec<Pos2> {
            let c = v.iter().fold(Vec2::ZERO, |s, p| s + egui::vec2(p.0, p.1)) / v.len() as f32;
            v.iter().map(|p| o + egui::vec2(p.0, p.1) + (egui::vec2(p.0, p.1) - c).normalized() * grow).collect()
        };
        let head = [(0.0, 0.0), (0.0, 17.0), (12.0, 12.0)];
        let tail = [(4.2, 11.5), (7.6, 10.2), (10.6, 17.6), (7.2, 19.0)];
        let shadow = egui::vec2(1.5, 2.0);
        for part in [&head[..], &tail[..]] {
            let s: Vec<Pos2> = pts(part, 1.6).into_iter().map(|q| q + shadow).collect();
            painter.add(egui::Shape::convex_polygon(s, Color32::from_black_alpha(70), egui::Stroke::NONE));
        }
        for part in [&head[..], &tail[..]] {
            painter.add(egui::Shape::convex_polygon(pts(part, 1.4), Color32::from_gray(15), egui::Stroke::NONE));
        }
        for part in [&head[..], &tail[..]] {
            painter.add(egui::Shape::convex_polygon(pts(part, 0.0), Color32::WHITE, egui::Stroke::NONE));
        }
    }
}

fn ease(t: f64) -> f64 {
    // smoothstep: rustig vertrekken en aankomen.
    t * t * (3.0 - 2.0 * t)
}
