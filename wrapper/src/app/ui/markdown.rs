//! Changelog-venster en eenvoudige markdown-weergave.

use crate::app::WrapperApp;
use crate::theme;
use eframe::egui::{self, RichText};

/// Changelogs uit de projectmap, bij het bouwen in de exe gezet: Engels (standaard) en Nederlands.
const CHANGELOG_EN: &str = include_str!("../../../../CHANGELOG.md");
const CHANGELOG_NL: &str = include_str!("../../../../CHANGELOG.nl.md");

/// Toont de eenvoudige markdown van de changelog: koppen (#, ##, ###), opsommingen (- en ingesprongen -),
/// **vet** en `code` binnen een regel, en gewone alinea's.
fn render_markdown(ui: &mut egui::Ui, text: &str) {
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim().is_empty() {
            ui.add_space(4.0);
            continue;
        }
        if let Some(h) = line.strip_prefix("# ") {
            ui.label(RichText::new(h).font(theme::semibold(22.0)));
            ui.add_space(4.0);
        } else if let Some(h) = line.strip_prefix("## ") {
            ui.add_space(10.0);
            ui.label(RichText::new(h).font(theme::semibold(18.0)));
            ui.separator();
        } else if let Some(h) = line.strip_prefix("### ") {
            ui.add_space(4.0);
            ui.label(RichText::new(h).font(theme::semibold(15.0)));
        } else {
            let indent = line.len() - line.trim_start().len();
            let t = line.trim_start();
            if let Some(item) = t.strip_prefix("- ") {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(8.0 + indent as f32 * 8.0);
                    ui.label(if indent > 0 { "◦" } else { "•" });
                    inline_markdown(ui, item);
                });
            } else {
                ui.horizontal_wrapped(|ui| inline_markdown(ui, t));
            }
        }
    }
}

/// Eén regel met **vet** en `code`.
fn inline_markdown(ui: &mut egui::Ui, text: &str) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let mut job = egui::text::LayoutJob::default();
    let style = ui.style().clone();
    let color = ui.visuals().text_color();
    let body = egui::TextStyle::Body.resolve(&style);
    let mono = egui::TextStyle::Monospace.resolve(&style);
    let bold = theme::semibold(body.size);
    let (mut is_bold, mut is_code) = (false, false);
    let mut buf = String::new();
    let flush = |job: &mut egui::text::LayoutJob, buf: &mut String, b: bool, c: bool| {
        if buf.is_empty() {
            return;
        }
        let font = if c { mono.clone() } else if b { bold.clone() } else { body.clone() };
        let mut fmt = egui::TextFormat::simple(font, color);
        if c {
            fmt.background = ui.visuals().code_bg_color;
        }
        job.append(buf, 0.0, fmt);
        buf.clear();
    };
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '`' {
            flush(&mut job, &mut buf, is_bold, is_code);
            is_code = !is_code;
        } else if ch == '*' && !is_code && chars.peek() == Some(&'*') {
            chars.next();
            flush(&mut job, &mut buf, is_bold, is_code);
            is_bold = !is_bold;
        } else {
            buf.push(ch);
        }
    }
    flush(&mut job, &mut buf, is_bold, is_code);
    job.wrap.max_width = ui.available_width();
    ui.label(job);
}

impl WrapperApp {
    /// Changelog in de gekozen taal (ingebakken in de exe) als eenvoudig opgemaakte tekst.
    pub(crate) fn changelog_window(&mut self, ctx: &egui::Context) {
        if !self.show_changelog {
            return;
        }
        let mut open = true;
        egui::Window::new("Changelog")
            .open(&mut open)
            .default_width(720.0)
            .default_height(560.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let text = if crate::i18n::current() == crate::i18n::Lang::Nl { CHANGELOG_NL } else { CHANGELOG_EN };
                    render_markdown(ui, text);
                });
            });
        if !open {
            self.show_changelog = false;
        }
    }
}
