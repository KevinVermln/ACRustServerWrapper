//! Tab AI: AssettoServer-AI-instellingen.

use crate::server::ServerFiles;
use eframe::egui::{self, Color32, RichText};

pub(crate) fn ai_tab(ui: &mut egui::Ui, f: &mut ServerFiles) -> bool {
    let mut c = false;
    let has_spline = f.has_ai_spline();
    let spline_dir = f.ai_spline_dir();
    let mut preset: Option<bool> = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t!("ai.preset")).strong());
        if ui.button(t!("ai.preset_traffic")).on_hover_text(t!("ai.preset_traffic_hover")).clicked() {
            preset = Some(false);
        }
        if ui
            .button(t!("ai.preset_race"))
            .on_hover_text(t!("ai.preset_race_hover"))
            .clicked()
        {
            preset = Some(true);
        }
    });
    ui.label(
        RichText::new(t!("ai.note_traffic")).weak(),
    );
    if let Some(race) = preset {
        crate::server::advanced::apply_ai_preset(f, race);
        c = true;
    }
    ui.separator();
    let a = &mut f.ai;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        c |= ui.checkbox(&mut a.enable_ai, RichText::new(t!("ai.enable")).strong()).changed();
        if has_spline {
            ui.label(t!("ai.spline_found", dir = spline_dir.display()));
        } else {
            ui.colored_label(
                Color32::from_rgb(230, 180, 60),
                t!("ai.spline_missing", dir = spline_dir.display()),
            );
        }
        ui.add_space(6.0);
        ui.label(RichText::new(t!("ai.slots_help")).weak());
        ui.add_space(8.0);

        egui::Grid::new("ai_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("MaxPlayerCount:").on_hover_text(t!("ai.max_player_count_hover"));
            c |= ui.add(egui::DragValue::new(&mut a.max_player_count).clamp_range(0..=255)).changed();
            ui.end_row();
            ui.label(t!("ai.per_player"));
            c |= ui.add(egui::DragValue::new(&mut a.ai_per_player_target_count).clamp_range(0..=100)).changed();
            ui.end_row();
            ui.label(t!("ai.max_total"));
            c |= ui.add(egui::DragValue::new(&mut a.max_ai_target_count).clamp_range(0..=2000)).changed();
            ui.end_row();
            ui.label(t!("ai.safety_distance"));
            ui.horizontal(|ui| {
                c |= ui.add(egui::DragValue::new(&mut a.min_ai_safety_distance).clamp_range(0.0..=500.0).speed(0.5)).changed();
                c |= ui.add(egui::DragValue::new(&mut a.max_ai_safety_distance).clamp_range(0.0..=500.0).speed(0.5)).changed();
            });
            ui.end_row();
            ui.label(t!("ai.max_speed"));
            c |= ui.add(egui::DragValue::new(&mut a.max_speed_kph).clamp_range(0.0..=400.0)).changed();
            ui.end_row();
            ui.label(t!("ai.right_lane_offset"));
            c |= ui.add(egui::DragValue::new(&mut a.right_lane_offset_kph).clamp_range(0.0..=200.0)).changed();
            ui.end_row();
            ui.label(t!("ai.traffic_density"));
            c |= ui.add(egui::DragValue::new(&mut a.traffic_density).clamp_range(0.0..=2.0).speed(0.05)).changed();
            ui.end_row();
            ui.label(t!("ai.name_prefix"));
            c |= ui.text_edit_singleline(&mut a.name_prefix).changed();
            ui.end_row();
            ui.label(t!("ai.options"));
            ui.vertical(|ui| {
                c |= ui.checkbox(&mut a.two_way_traffic, t!("ai.two_way")).changed();
                c |= ui.checkbox(&mut a.hide_ai_cars, t!("ai.hide_ai")).changed();
                c |= ui.checkbox(&mut a.ignore_missing_car_checksums, t!("ai.ignore_checksums")).changed();
                c |= ui.checkbox(&mut a.ignore_missing_track_params, t!("ai.ignore_track_params")).changed();
            });
            ui.end_row();
        });
    });
    c
}
