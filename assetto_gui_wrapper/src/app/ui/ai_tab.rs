//! Tab AI: AssettoServer-AI-instellingen.

use crate::server::ServerFiles;
use eframe::egui::{self, Color32, RichText};

pub(crate) fn ai_tab(ui: &mut egui::Ui, f: &mut ServerFiles) -> bool {
    let mut c = false;
    let has_spline = f.has_ai_spline();
    let spline_dir = f.ai_spline_dir();
    let mut preset: Option<bool> = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Rijgedrag-preset:").strong());
        if ui.button("🚗 Verkeer (standaard)").on_hover_text("Zet snelheid, bochten, afstanden en spawnen terug naar de standaard van AssettoServer").clicked() {
            preset = Some(false);
        }
        if ui
            .button("🏁 Race-achtig")
            .on_hover_text(
                "Sneller (160 km/u), sneller door bochten, later en harder remmen, sneller optrekken, \
                 spawnt dichter vóór je en blijft langer in de buurt. Fijnafstemmen kan op de tab Geavanceerd.",
            )
            .clicked()
        {
            preset = Some(true);
        }
    });
    ui.label(
        RichText::new(
            "Let op: AssettoServer-AI is verkeer op de spline. Echt rubberbanden (AI past snelheid aan de speler aan) \
             kan niet met instellingen; daarvoor is een eigen serverplugin nodig.",
        )
        .weak(),
    );
    if let Some(race) = preset {
        crate::server::advanced::apply_ai_preset(f, race);
        c = true;
    }
    ui.separator();
    let a = &mut f.ai;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        c |= ui.checkbox(&mut a.enable_ai, RichText::new("AI-verkeer inschakelen (EnableAi)").strong()).changed();
        if has_spline {
            ui.label(format!("✔ AI-spline gevonden in {}", spline_dir.display()));
        } else {
            ui.colored_label(
                Color32::from_rgb(230, 180, 60),
                format!("⚠ Geen fast_lane.ai(p) in {}", spline_dir.display()),
            );
        }
        ui.add_space(6.0);
        ui.label(RichText::new(
            "Welke slots AI zijn stel je in op de tab Entry list:\n\
             • fixed: altijd AI, spelers kunnen dit slot niet kiezen\n\
             • auto: AI zolang er geen speler in zit (gebruik dan MaxPlayerCount)\n\
             • none: alleen spelers\n\
             Meer slots in de entry list geeft drukker verkeer.",
        ).weak());
        ui.add_space(8.0);

        egui::Grid::new("ai_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("MaxPlayerCount:").on_hover_text("Zachte spelerlimiet; houdt auto-slots vrij voor AI. 0 = uit.");
            c |= ui.add(egui::DragValue::new(&mut a.max_player_count).clamp_range(0..=255)).changed();
            ui.end_row();
            ui.label("AI per speler:");
            c |= ui.add(egui::DragValue::new(&mut a.ai_per_player_target_count).clamp_range(0..=100)).changed();
            ui.end_row();
            ui.label("Max AI totaal:");
            c |= ui.add(egui::DragValue::new(&mut a.max_ai_target_count).clamp_range(0..=2000)).changed();
            ui.end_row();
            ui.label("Afstand tussen AI (min / max m):");
            ui.horizontal(|ui| {
                c |= ui.add(egui::DragValue::new(&mut a.min_ai_safety_distance).clamp_range(0.0..=500.0).speed(0.5)).changed();
                c |= ui.add(egui::DragValue::new(&mut a.max_ai_safety_distance).clamp_range(0.0..=500.0).speed(0.5)).changed();
            });
            ui.end_row();
            ui.label("Max snelheid (km/u):");
            c |= ui.add(egui::DragValue::new(&mut a.max_speed_kph).clamp_range(0.0..=400.0)).changed();
            ui.end_row();
            ui.label("Extra snelheid rechterbaan:");
            c |= ui.add(egui::DragValue::new(&mut a.right_lane_offset_kph).clamp_range(0.0..=200.0)).changed();
            ui.end_row();
            ui.label("Verkeersdichtheid:");
            c |= ui.add(egui::DragValue::new(&mut a.traffic_density).clamp_range(0.0..=2.0).speed(0.05)).changed();
            ui.end_row();
            ui.label("Naamprefix AI:");
            c |= ui.text_edit_singleline(&mut a.name_prefix).changed();
            ui.end_row();
            ui.label("Opties:");
            ui.vertical(|ui| {
                c |= ui.checkbox(&mut a.two_way_traffic, "Tweerichtingsverkeer").changed();
                c |= ui.checkbox(&mut a.hide_ai_cars, "AI verbergen op minimap/nametags").changed();
                c |= ui.checkbox(&mut a.ignore_missing_car_checksums, "Ontbrekende data.acd negeren (minder anti-cheat)").changed();
                c |= ui.checkbox(&mut a.ignore_missing_track_params, "Ontbrekende track params negeren").changed();
            });
            ui.end_row();
        });
    });
    c
}
