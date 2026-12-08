//! Vormgeving in de stijl van rust-ui / shadcn ("neutral"-palet, radius 8 px).
//! Kleuren zijn de hex-benaderingen van de oklch-tokens van rust-ui.com.

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, Rounding, Stroke, TextStyle};

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub foreground: Color32,
    pub card: Color32,
    pub muted: Color32,
    pub muted_fg: Color32,
    pub accent: Color32,
    pub border: Color32,
    pub input: Color32,
    pub primary: Color32,
    pub primary_fg: Color32,
    pub ring: Color32,
    pub destructive: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub info: Color32,
}

pub const DARK: Palette = Palette {
    background: Color32::from_rgb(0x0a, 0x0a, 0x0a),
    foreground: Color32::from_rgb(0xfa, 0xfa, 0xfa),
    card: Color32::from_rgb(0x17, 0x17, 0x17),
    muted: Color32::from_rgb(0x26, 0x26, 0x26),
    muted_fg: Color32::from_rgb(0xa1, 0xa1, 0xa1),
    accent: Color32::from_rgb(0x40, 0x40, 0x40),
    // wit op 10% / 15% over de achtergrond
    border: Color32::from_rgb(0x23, 0x23, 0x23),
    input: Color32::from_rgb(0x2f, 0x2f, 0x2f),
    primary: Color32::from_rgb(0xe5, 0xe5, 0xe5),
    primary_fg: Color32::from_rgb(0x17, 0x17, 0x17),
    ring: Color32::from_rgb(0x73, 0x73, 0x73),
    destructive: Color32::from_rgb(0xdc, 0x26, 0x26),
    success: Color32::from_rgb(0x22, 0xc5, 0x5e),
    warning: Color32::from_rgb(0xf5, 0x9e, 0x0b),
    info: Color32::from_rgb(0x3b, 0x82, 0xf6),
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
    destructive: Color32::from_rgb(0xdc, 0x26, 0x26),
    success: Color32::from_rgb(0x16, 0xa3, 0x4a),
    warning: Color32::from_rgb(0xd9, 0x77, 0x06),
    info: Color32::from_rgb(0x25, 0x63, 0xeb),
};

pub const RADIUS: f32 = 8.0;

/// Actief palet (voor helpers die geen `Ui` hebben); wordt gezet door `apply`.
static DARK_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn palette() -> Palette {
    if DARK_MODE.load(std::sync::atomic::Ordering::Relaxed) {
        DARK
    } else {
        LIGHT
    }
}

/// Lettertypen: Segoe UI (Windows) lijkt sterk op Inter; zonder Segoe blijft de egui-standaard.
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
    // Semibold-familie: valt terug op de proportionele lettertypen (ook voor emoji/iconen).
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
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

pub fn apply(ctx: &egui::Context, dark: bool) {
    DARK_MODE.store(dark, std::sync::atomic::Ordering::Relaxed);
    let p = palette();
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Heading, semibold(20.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();

    let s = &mut style.spacing;
    s.item_spacing = egui::vec2(8.0, 6.0);
    s.button_padding = egui::vec2(12.0, 5.0);
    s.interact_size = egui::vec2(28.0, 28.0);
    s.window_margin = egui::Margin::same(16.0);
    s.menu_margin = egui::Margin::same(6.0);
    s.combo_width = 160.0;
    s.text_edit_width = 220.0;
    s.scroll = egui::style::ScrollStyle::thin();

    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.background;
    v.window_fill = p.card;
    v.extreme_bg_color = if dark { Color32::from_rgb(0x12, 0x12, 0x12) } else { p.muted };
    v.faint_bg_color = if dark { Color32::from_rgb(0x14, 0x14, 0x14) } else { Color32::from_rgb(0xfa, 0xfa, 0xfa) };
    v.code_bg_color = p.muted;
    v.hyperlink_color = p.info;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.destructive;
    v.window_rounding = Rounding::same(RADIUS + 4.0);
    v.menu_rounding = Rounding::same(RADIUS);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if dark { 120 } else { 40 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 12.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if dark { 100 } else { 30 }),
    };
    v.selection.bg_fill = p.primary;
    v.selection.stroke = Stroke::new(1.0_f32, p.primary_fg);
    v.striped = true;

    let r = Rounding::same(RADIUS - 2.0);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, if dark { Color32::from_rgb(0xe5, 0xe5, 0xe5) } else { p.foreground });
    w.noninteractive.rounding = r;

    w.inactive.bg_fill = p.muted;
    w.inactive.weak_bg_fill = p.muted;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.input);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.foreground);
    w.inactive.rounding = r;
    w.inactive.expansion = 0.0;

    w.hovered.bg_fill = p.accent;
    w.hovered.weak_bg_fill = p.accent;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.ring);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, p.foreground);
    w.hovered.rounding = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.accent;
    w.active.bg_stroke = Stroke::new(1.0_f32, p.ring);
    w.active.fg_stroke = Stroke::new(2.0_f32, p.foreground);
    w.active.rounding = r;
    w.active.expansion = 0.0;

    w.open.bg_fill = p.muted;
    w.open.weak_bg_fill = p.muted;
    w.open.bg_stroke = Stroke::new(1.0_f32, p.ring);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.foreground);
    w.open.rounding = r;

    style.visuals = v;
    ctx.set_style(style);
}

// ---------- Componenten ----------

/// Kaart met rand, afgeronde hoeken en optionele titel.
pub fn card<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = palette();
    egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(RADIUS)
        .inner_margin(egui::Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                let r = ui.label(RichText::new(title).font(semibold(15.0)).color(p.foreground));
                if crate::app::demo::active() {
                    crate::app::demo::mark_resp(&format!("card:{title}"), &r);
                }
                ui.add_space(4.0);
            }
            add(ui)
        })
        .inner
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(palette().muted_fg)
}

/// Donkere knop met lichte tekst (licht) of omgekeerd (donker), zoals de primary-knop van shadcn.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(text.into()).color(p.primary_fg).font(semibold(14.0)))
        .fill(p.primary)
        .stroke(Stroke::NONE)
}

pub fn destructive_button(text: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(text.into()).color(Color32::WHITE).font(semibold(14.0)))
        .fill(p.destructive)
        .stroke(Stroke::NONE)
}

/// Knop met alleen een rand (outline).
pub fn outline_button(text: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(text.into()).color(p.foreground))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, p.input))
}

/// Badge (afgeronde pil) met gekleurde rand en tekst.
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    egui::Frame::none()
        .fill(color.gamma_multiply(0.15))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.6)))
        .rounding(999.0)
        .inner_margin(egui::Margin::symmetric(8.0, 1.0))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).wrap(false));
        })
        .response
}

/// Segmented control zoals de tabs van shadcn: een grijze balk met de actieve tab als lichte pil.
pub fn tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, items: &[(T, String)]) -> bool {
    let p = palette();
    let mut changed = false;
    egui::Frame::none()
        .fill(p.muted)
        .rounding(RADIUS)
        .inner_margin(egui::Margin::same(3.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, label) in items {
                    let selected = *current == *value;
                    let (fill, fg) = if selected {
                        (p.background, p.foreground)
                    } else {
                        (Color32::TRANSPARENT, p.muted_fg)
                    };
                    let btn = egui::Button::new(RichText::new(label).color(fg).font(if selected { semibold(14.0) } else { FontId::proportional(14.0) }))
                        .fill(fill)
                        .stroke(if selected { Stroke::new(1.0_f32, p.border) } else { Stroke::NONE })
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

/// Statusbolletje.
pub fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}
