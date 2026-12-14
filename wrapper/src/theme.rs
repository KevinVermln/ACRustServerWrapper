//! Vormgeving: "pitmuur en timingscherm". Grafiet-neutralen voor alle vlakken en tekst, één
//! accent (ijsblauw, `signal`) voor selectie en de actieve tab, rustige statuskleuren, en
//! cijfers in monospace. Iconen komen uit Phosphor (`ph`); emoji in de taalbestanden worden bij
//! het laden omgezet (`iconize`).

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, Rounding, Stroke, TextStyle};

/// Phosphor-iconen (regular), bijvoorbeeld `ph::TRASH`.
pub use egui_phosphor::regular as ph;

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub foreground: Color32,
    pub card: Color32,
    pub muted: Color32,
    pub muted_fg: Color32,
    /// Vlak onder de muis (hover), geen merkkleur.
    pub accent: Color32,
    pub border: Color32,
    pub input: Color32,
    pub primary: Color32,
    pub primary_fg: Color32,
    pub ring: Color32,
    /// IJsblauw: selectie, actieve tab, de Start-knop, het ene getal dat ertoe doet. Spaarzaam.
    pub signal: Color32,
    pub destructive: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub info: Color32,
}

// Kleuren en maten volgen Rust/UI (rust-ui.com, shadcn "neutral"): grijs zonder tint, randen als wit
// met lage dekking, gebroken wit als primaire knop. IJsblauw (signal) blijft voor selectie en focus.
pub const DARK: Palette = Palette {
    background: Color32::from_rgb(0x0a, 0x0a, 0x0a),
    foreground: Color32::from_rgb(0xfa, 0xfa, 0xfa),
    card: Color32::from_rgb(0x17, 0x17, 0x17),
    muted: Color32::from_rgb(0x26, 0x26, 0x26),
    muted_fg: Color32::from_rgb(0xa1, 0xa1, 0xa1),
    accent: Color32::from_rgb(0x40, 0x40, 0x40),
    // wit 10 % en 15 % (premultiplied), zoals --border en --input
    border: Color32::from_rgba_premultiplied(26, 26, 26, 26),
    input: Color32::from_rgba_premultiplied(38, 38, 38, 38),
    primary: Color32::from_rgb(0xe5, 0xe5, 0xe5),
    primary_fg: Color32::from_rgb(0x17, 0x17, 0x17),
    ring: Color32::from_rgb(0x73, 0x73, 0x73),
    signal: Color32::from_rgb(0x6e, 0xc1, 0xf0),
    destructive: Color32::from_rgb(0xff, 0x64, 0x67),
    success: Color32::from_rgb(0x3f, 0xb4, 0x6a),
    warning: Color32::from_rgb(0xe8, 0x83, 0x3a),
    info: Color32::from_rgb(0x5b, 0x8d, 0xef),
};

const LIGHT: Palette = Palette {
    background: Color32::from_rgb(0xff, 0xff, 0xff),
    foreground: Color32::from_rgb(0x0a, 0x0a, 0x0a),
    card: Color32::from_rgb(0xff, 0xff, 0xff),
    muted: Color32::from_rgb(0xf5, 0xf5, 0xf5),
    muted_fg: Color32::from_rgb(0x73, 0x73, 0x73),
    accent: Color32::from_rgb(0xf5, 0xf5, 0xf5),
    border: Color32::from_rgb(0xe5, 0xe5, 0xe5),
    input: Color32::from_rgb(0xe5, 0xe5, 0xe5),
    primary: Color32::from_rgb(0x17, 0x17, 0x17),
    primary_fg: Color32::from_rgb(0xfa, 0xfa, 0xfa),
    ring: Color32::from_rgb(0xa1, 0xa1, 0xa1),
    signal: Color32::from_rgb(0x1f, 0x6f, 0xa8),
    destructive: Color32::from_rgb(0xe7, 0x00, 0x0b),
    success: Color32::from_rgb(0x1f, 0x8a, 0x4c),
    warning: Color32::from_rgb(0xc2, 0x62, 0x1d),
    info: Color32::from_rgb(0x2f, 0x63, 0xd6),
};

/// Radius van knoppen en velden (rounded-md).
pub const RADIUS: f32 = 8.0;
/// Radius van kaarten en vensters (rounded-xl).
pub const CARD_RADIUS: f32 = 14.0;

/// Vlak van knoppen en velden in donker thema: wit 4,5 % (bg-input/30); bij hover 7,5 % (bg-input/50).
fn control_fill(dark: bool, hover: bool) -> Color32 {
    match (dark, hover) {
        (true, false) => Color32::from_rgba_premultiplied(11, 11, 11, 11),
        (true, true) => Color32::from_rgba_premultiplied(19, 19, 19, 19),
        (false, false) => Color32::WHITE,
        (false, true) => Color32::from_rgb(0xf5, 0xf5, 0xf5),
    }
}

fn is_dark() -> bool {
    DARK_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Emoji in teksten (taalbestanden) en het Phosphor-icoon dat ervoor in de plaats komt.
/// Typografische tekens zoals → en − blijven tekst.
const ICONS: &[(&str, &str)] = &[
    ("✔", ph::CHECK),
    ("✖", ph::X),
    ("✕", ph::X),
    ("🏁", ph::FLAG_CHECKERED),
    ("🗑", ph::TRASH),
    ("⚠", ph::WARNING),
    ("🚗", ph::CAR_PROFILE),
    ("🚙", ph::CAR_PROFILE),
    ("🚘", ph::CAR),
    ("📋", ph::COPY),
    ("➕", ph::PLUS),
    ("⬇", ph::DOWNLOAD_SIMPLE),
    ("⬆", ph::UPLOAD_SIMPLE),
    ("🛠", ph::WRENCH),
    ("📂", ph::FOLDER_OPEN),
    ("📁", ph::FOLDER),
    ("📦", ph::PACKAGE),
    ("▶", ph::PLAY),
    ("⏹", ph::STOP),
    ("↻", ph::ARROW_CLOCKWISE),
    ("🔄", ph::ARROWS_CLOCKWISE),
    ("↺", ph::ARROW_COUNTER_CLOCKWISE),
    ("⟲", ph::ARROW_COUNTER_CLOCKWISE),
    ("🗺", ph::MAP_TRIFOLD),
    ("↗", ph::ARROW_SQUARE_OUT),
    ("💾", ph::FLOPPY_DISK),
    ("⚙", ph::GEAR),
    ("🌍", ph::GLOBE_HEMISPHERE_WEST),
    ("🌐", ph::GLOBE),
    ("☀", ph::SUN),
    ("🌙", ph::MOON),
    ("☰", ph::LIST),
    ("▦", ph::SQUARES_FOUR),
    ("🎨", ph::PALETTE),
    ("⧉", ph::COPY),
    ("⏷", ph::CARET_DOWN),
    ("🚫", ph::PROHIBIT),
    ("🔥", ph::FIRE),
    ("🔗", ph::LINK),
    ("📝", ph::NOTE_PENCIL),
    ("➡", ph::ARROW_RIGHT),
    ("⬅", ph::ARROW_LEFT),
];

/// Zet de emoji uit `ICONS` om naar Phosphor-iconen (een variatieteken erachter valt weg).
pub fn iconize(text: &str) -> String {
    if text.is_ascii() {
        return text.to_string();
    }
    let mut out = text.replace('\u{fe0f}', "");
    for (emoji, icon) in ICONS {
        if out.contains(emoji) {
            out = out.replace(emoji, icon);
        }
    }
    out
}

/// Actief palet (voor helpers die geen `Ui` hebben); wordt gezet door `apply`.
static DARK_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn palette() -> Palette {
    if DARK_MODE.load(std::sync::atomic::Ordering::Relaxed) {
        DARK
    } else {
        LIGHT
    }
}

/// Lettertypen: Segoe UI (Windows), Consolas voor cijfers en logs, Phosphor voor iconen.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::Path::new(r"C:\Windows\Fonts");
    let mut add = |name: &str, file: &str, family: FontFamily, front: bool| {
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            fonts.font_data.insert(name.to_string(), FontData::from_owned(bytes));
            let list = fonts.families.entry(family).or_default();
            if front {
                list.insert(0, name.to_string());
            } else {
                list.push(name.to_string());
            }
            true
        } else {
            false
        }
    };
    add("segoe", "segoeui.ttf", FontFamily::Proportional, true);
    let has_sb = add("segoe_sb", "seguisb.ttf", FontFamily::Name("semibold".into()), true);
    add("consolas", "consola.ttf", FontFamily::Monospace, true);
    // Display-letter voor paginatitels en de hoofdnavigatie (Barlow Condensed, SIL OFL, assets/fonts/OFL.txt).
    fonts.font_data.insert("display".into(), FontData::from_static(include_bytes!("../assets/fonts/BarlowCondensed-SemiBoldItalic.ttf")));
    // Phosphor-iconen achteraan de proportionele lijst; de semibold-familie neemt ze hieronder over.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    // Semibold-familie: valt terug op de proportionele lettertypen (ook voor emoji/iconen).
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut display = vec!["display".to_string()];
    display.extend(fallback.iter().cloned());
    fonts.families.insert(FontFamily::Name("display".into()), display);
    let sb = fonts.families.entry(FontFamily::Name("semibold".into())).or_default();
    if !has_sb {
        sb.clear();
    }
    for f in fallback {
        if !sb.contains(&f) {
            sb.push(f);
        }
    }
    ctx.set_fonts(fonts);
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Smalle, schuine display-letter (Barlow Condensed): paginatitels en de hoofdnavigatie, in hoofdletters.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}


pub fn apply(ctx: &egui::Context, dark: bool) {
    DARK_MODE.store(dark, std::sync::atomic::Ordering::Relaxed);
    let p = palette();
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Heading, display(28.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();

    // 4px-raster: ruimte binnen een groep kleiner dan tussen groepen.
    let s = &mut style.spacing;
    s.item_spacing = egui::vec2(8.0, 8.0);
    s.button_padding = egui::vec2(12.0, 6.0);
    // Knoppen en velden 32 px hoog (h-8).
    s.interact_size = egui::vec2(32.0, 32.0);
    s.window_margin = egui::Margin::same(20.0);
    s.menu_margin = egui::Margin::same(4.0);
    s.combo_width = 160.0;
    s.text_edit_width = 220.0;
    s.slider_width = 160.0;
    s.scroll = egui::style::ScrollStyle::thin();

    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.background;
    v.window_fill = p.card;
    v.extreme_bg_color = if dark { Color32::from_rgb(0x12, 0x12, 0x12) } else { p.card };
    v.faint_bg_color = if dark { Color32::from_rgba_premultiplied(5, 5, 5, 5) } else { Color32::from_rgb(0xfa, 0xfa, 0xfa) };
    v.code_bg_color = p.muted;
    v.hyperlink_color = p.info;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.destructive;
    v.window_rounding = Rounding::same(CARD_RADIUS);
    v.menu_rounding = Rounding::same(RADIUS);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    // Diepte komt uit vlakstappen en haarlijnen; alleen zwevende vensters houden een zachte schaduw.
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if dark { 110 } else { 28 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 12.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if dark { 90 } else { 22 }),
    };
    // Selectie (tekst, gekozen chips) in ijsblauw, gedempt zodat de tekst leesbaar blijft.
    v.selection.bg_fill = p.signal.gamma_multiply(if dark { 0.28 } else { 0.22 });
    v.selection.stroke = Stroke::new(1.0_f32, p.foreground);
    v.striped = true;

    let r = Rounding::same(RADIUS);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.foreground);
    w.noninteractive.rounding = r;

    w.inactive.bg_fill = control_fill(dark, false);
    w.inactive.weak_bg_fill = control_fill(dark, false);
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.input);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.foreground);
    w.inactive.rounding = r;
    w.inactive.expansion = 0.0;

    w.hovered.bg_fill = control_fill(dark, true);
    w.hovered.weak_bg_fill = control_fill(dark, true);
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.input);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.foreground);
    w.hovered.rounding = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = control_fill(dark, true);
    w.active.weak_bg_fill = control_fill(dark, true);
    // Focus: ring-kleur, zoals focus-visible:ring.
    w.active.bg_stroke = Stroke::new(1.0_f32, p.ring);
    w.active.fg_stroke = Stroke::new(1.0_f32, p.foreground);
    w.active.rounding = r;
    w.active.expansion = 0.0;

    w.open.bg_fill = control_fill(dark, true);
    w.open.weak_bg_fill = control_fill(dark, true);
    w.open.bg_stroke = Stroke::new(1.0_f32, p.ring);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.foreground);
    w.open.rounding = r;

    style.visuals = v;
    ctx.set_style(style);
}

// ---------- Componenten ----------

/// Kaart met haarlijn, radius 12 en optionele titel.
pub fn card<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = palette();
    egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(CARD_RADIUS)
        .inner_margin(egui::Margin::same(20.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                let r = ui.label(RichText::new(title).font(semibold(16.0)).color(p.foreground));
                if crate::app::demo::active() {
                    crate::app::demo::mark_resp(&format!("card:{title}"), &r);
                }
                ui.add_space(4.0);
            }
            add(ui)
        })
        .inner
}

/// Hoogte van een samenvattingstegel.
pub const SUMMARY_TILE_H: f32 = 76.0;

/// Eén regel tekst, afgekapt met … op `max_w`.
fn paint_line(ui: &egui::Ui, pos: egui::Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = ui.fonts(|f| f.layout_job(job));
    let h = galley.size().y;
    ui.painter().galley(pos, galley, color);
    h
}

/// Samenvattingstegel: icoon en label, waarde, detail. Vaste maat, zodat een rij tegels altijd gelijk staat.
pub fn summary_tile(ui: &mut egui::Ui, width: f32, icon: &str, label: &str, value: &str, detail: &str) -> egui::Response {
    let p = palette();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, SUMMARY_TILE_H), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let stroke = Stroke::new(1.0_f32, if resp.hovered() { p.ring } else { p.border });
        ui.painter().rect(rect, CARD_RADIUS, p.card, stroke);
        let inner = rect.shrink2(egui::vec2(14.0, 12.0));
        let x = inner.left();
        let mut y = inner.top();
        let icon_w = ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_TOP, icon, FontId::proportional(13.0), p.muted_fg).width();
        y += paint_line(ui, egui::pos2(x + icon_w + 6.0, y), label, FontId::proportional(12.0), p.muted_fg, inner.width() - icon_w - 6.0) + 4.0;
        y += paint_line(ui, egui::pos2(x, y), value, semibold(15.0), p.foreground, inner.width()) + 2.0;
        paint_line(ui, egui::pos2(x, y), detail, FontId::proportional(12.0), p.muted_fg, inner.width());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(palette().muted_fg)
}

/// Primaire knop (variant default): gebroken wit vlak met donkere tekst. De ene hoofdactie van een scherm.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(text.into()).color(p.primary_fg).font(semibold(14.0)))
        .fill(p.primary)
        .stroke(Stroke::NONE)
}

/// Verwijderen en dergelijke (variant destructive): rood vlak met witte tekst.
pub fn destructive_button(text: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    let fill = if is_dark() { p.destructive.gamma_multiply(0.6) } else { p.destructive };
    egui::Button::new(RichText::new(text.into()).color(Color32::WHITE).font(semibold(14.0)))
        .fill(fill)
        .stroke(Stroke::NONE)
}

/// Knop met rand (variant outline): licht vlak, haarlijn in de invoerkleur.
pub fn outline_button(text: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(text.into()).color(p.foreground))
        .fill(control_fill(is_dark(), false))
        .stroke(Stroke::new(1.0_f32, p.input))
}

/// Badge (variant outline): kleine omrande pil met een bolletje in de statuskleur.
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let p = palette();
    egui::Frame::none()
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(6.0)
        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            // Een horizontale rij begint op interact_size (32 px); een badge is maar één tekstregel hoog.
            ui.spacing_mut().interact_size.y = 16.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, color);
                ui.add(egui::Label::new(RichText::new(text).font(semibold(12.0)).color(p.foreground)).wrap(false));
            });
        })
        .response
}

/// Tabs (TabsList): grijze balk, de actieve tab als vlakje met rand; geen streep eronder.
pub fn tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, items: &[(T, String)]) -> bool {
    let p = palette();
    let dark = is_dark();
    let mut changed = false;
    egui::Frame::none()
        .fill(p.muted)
        .rounding(RADIUS + 2.0)
        .inner_margin(egui::Margin::same(3.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().interact_size.y = 26.0;
                ui.spacing_mut().button_padding = egui::vec2(10.0, 3.0);
                for (value, label) in items {
                    let selected = *current == *value;
                    let (fill, fg, stroke) = if !selected {
                        (Color32::TRANSPARENT, p.muted_fg, Stroke::NONE)
                    } else if dark {
                        (control_fill(true, false), p.foreground, Stroke::new(1.0_f32, p.input))
                    } else {
                        (p.background, p.foreground, Stroke::new(1.0_f32, p.border))
                    };
                    let btn = egui::Button::new(RichText::new(label).color(fg).font(semibold(14.0)))
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(RADIUS - 2.0);
                    let resp = ui.add(btn);
                    if crate::app::demo::active() {
                        crate::app::demo::mark_resp(&format!("tab:{label}"), &resp);
                    }
                    if resp.clicked() && !selected {
                        *current = *value;
                        changed = true;
                    }
                }
            });
        });
    changed
}


/// Knoppengroep: aaneengesloten knoppen in een grijze balk (zoals tabs, maar zonder vaste keuze).
/// Geeft per knop de response terug.
pub fn button_group(ui: &mut egui::Ui, labels: &[&str]) -> Vec<egui::Response> {
    let p = palette();
    let mut out = Vec::new();
    egui::Frame::none()
        .fill(p.muted)
        .rounding(RADIUS + 2.0)
        .inner_margin(egui::Margin::same(3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().interact_size.y = 26.0;
                ui.spacing_mut().button_padding = egui::vec2(10.0, 3.0);
                for l in labels {
                    let btn = egui::Button::new(RichText::new(*l).color(p.foreground).font(semibold(13.0)))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .rounding(RADIUS - 2.0);
                    out.push(ui.add(btn));
                }
            });
        });
    out
}

/// Hoofdnavigatie: woorden in de display-letter, in hoofdletters, zonder balk; de actieve krijgt een
/// blauwe streep eronder. Voor de tabs van een server; keuzes binnen een scherm gebruiken `tabs`.
pub fn nav_tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, items: &[(T, String)]) -> bool {
    let p = palette();
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        for (value, label) in items {
            let selected = *current == *value;
            let text = RichText::new(label.to_uppercase()).font(display(18.0)).color(if selected { p.foreground } else { p.muted_fg });
            let resp = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let r = resp.rect;
            if selected {
                ui.painter().line_segment([egui::pos2(r.left(), r.bottom() + 3.0), egui::pos2(r.right(), r.bottom() + 3.0)], Stroke::new(2.0_f32, p.signal));
            } else if resp.hovered() {
                ui.painter().line_segment([egui::pos2(r.left(), r.bottom() + 3.0), egui::pos2(r.right(), r.bottom() + 3.0)], Stroke::new(1.0_f32, p.ring));
            }
            if crate::app::demo::active() {
                crate::app::demo::mark_resp(&format!("tab:{label}"), &resp);
            }
            if resp.clicked() && !selected {
                *current = *value;
                changed = true;
            }
        }
    });
    // Haarlijn onder de navigatie, over de hele breedte.
    let y = ui.min_rect().bottom() + 4.0;
    ui.painter().hline(ui.min_rect().x_range(), y, Stroke::new(1.0_f32, p.border));
    ui.add_space(6.0);
    changed
}

/// Statusbolletje.
pub fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iconize_swaps_emoji_and_keeps_text() {
        assert_eq!(iconize("🗑\u{fe0f} Delete"), format!("{} Delete", ph::TRASH));
        assert_eq!(iconize("AI ✔ · 3 → 4"), format!("AI {} · 3 → 4", ph::CHECK));
        assert_eq!(iconize("plain"), "plain");
    }
}
