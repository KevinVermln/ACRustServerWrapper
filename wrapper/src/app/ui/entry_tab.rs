//! Tab Entry list: tabel en tegels, bulkacties.

use crate::content::ac_content::AcContent;
use crate::app::{BulkAdd, CarPickTarget};
use crate::app::helpers::{add_slots, spread_skins};
use crate::app::ui::widgets::{GOOD, BAD, ai_combo, pill, acd_pill, thumb_or_placeholder, car_button, skin_combo};
use crate::server::{AiMode, EntrySlot, ServerFiles};
use crate::theme;
use eframe::egui::{self, RichText};

enum RowAction {
    Up(usize),
    Down(usize),
    Duplicate(usize),
    Delete(usize),
}

/// Wat de entry list naast de serverbestanden van de app gebruikt.
pub(crate) struct EntryCtx<'a> {
    pub(crate) ac: &'a mut AcContent,
    pub(crate) thumbs: &'a mut crate::content::thumbs::Thumbs,
    /// Index van de server in de serverlijst (voor de autokiezer).
    pub(crate) server_idx: usize,
    pub(crate) pick: &'a mut Option<CarPickTarget>,
    /// Geselecteerde slots.
    pub(crate) sel: &'a mut std::collections::BTreeSet<usize>,
}

pub(crate) fn entry_tab(ui: &mut egui::Ui, f: &mut ServerFiles, bulk: &mut BulkAdd, tiles: &mut bool, cx: EntryCtx<'_>) -> bool {
    let EntryCtx { ac, thumbs, server_idx, pick, sel } = cx;
    let mut c = false;
    let p = theme::palette();
    ac.car_cards();
    sel.retain(|&i| i < f.entries.len());

    // Slots toevoegen
    theme::card(ui, t!("entry.add_slots"), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::DragValue::new(&mut bulk.count).clamp_range(1..=200).suffix(" ×"));
            let btn = if bulk.models.len() > 1 {
                let p = theme::palette();
                ui.add_sized(
                    [300.0, 28.0],
                    egui::Button::new(RichText::new(t!("entry.n_cars_chosen", n = bulk.models.len())).color(p.foreground)).wrap(false),
                )
                .on_hover_text(
                    bulk.models
                        .iter()
                        .map(|m| ac.car_card(m).map(|c| c.name.clone()).unwrap_or_else(|| m.clone()))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            } else {
                car_button(ui, ac, bulk.models.first().map(String::as_str).unwrap_or(""), 300.0)
            };
            crate::app::demo::mark_resp("bulk_pick", &btn);
            if btn.clicked() {
                *pick = Some(CarPickTarget::Bulk);
            }
            ai_combo(ui, "bulk_ai", &mut bulk.ai, false);
            let total = bulk.count as usize * bulk.models.len();
            let label = if bulk.models.len() > 1 { t!("entry.add_n_slots", total = total) } else { t!("entry.add").to_string() };
            let add = ui.add_enabled(!bulk.models.is_empty(), theme::primary_button(&label));
            crate::app::demo::mark_resp("bulk_add", &add);
            if add.clicked() {
                for m in bulk.models.clone() {
                    add_slots(&mut f.entries, ac, &m, bulk.count, bulk.ai);
                }
                c = true;
            }
        });
        if bulk.models.len() > 1 {
            ui.label(theme::muted(t!("entry.per_car_hint", n = bulk.count)).size(12.0));
        }
    });
    ui.add_space(8.0);

    // Beheer: selectie en bulkacties
    let n = f.entries.len();
    let fixed = f.entries.iter().filter(|e| e.ai == AiMode::Fixed).count();
    let auto = f.entries.iter().filter(|e| e.ai == AiMode::Auto).count();
    let mut bulk_action: Option<BulkAction> = None;
    theme::card(ui, "", |ui| {
        // Kop: aantal slots met samenvatting, rechts de weergave.
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("entry.n_slots", n = n)).font(theme::semibold(16.0)));
            ui.add_space(4.0);
            for (txt, col) in [
                (t!("entry.n_players", n = n - fixed - auto), p.muted_fg),
                (t!("entry.n_fixed", n = fixed), p.info),
                (t!("entry.n_auto", n = auto), p.warning),
            ] {
                let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 3.0, col);
                ui.label(theme::muted(txt).size(13.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut t = *tiles;
                theme::tabs(ui, &mut t, &[(false, t!("entry.view_table").to_string()), (true, t!("entry.view_tiles").to_string())]);
                *tiles = t;
            });
        });
        if f.settings.max_clients != n as u32 {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} {}", crate::theme::ph::WARNING, t!("entry.max_clients_mismatch", m = f.settings.max_clients, n = n))).color(p.warning).size(13.0));
                if ui.add(theme::outline_button(t!("entry.set_max_clients", n = n.max(1)))).clicked() {
                    f.settings.max_clients = n.max(1) as u32;
                    c = true;
                }
            });
        }
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        // Selecteren: één knoppengroep.
        ui.horizontal(|ui| {
            ui.label(theme::muted(t!("entry.select").trim_end_matches(':')));
            let r = theme::button_group(
                ui,
                &[t!("entry.select_all"), t!("entry.select_none"), t!("entry.select_players"), "AI", t!("entry.select_no_acd"), t!("entry.select_invert")],
            );
            crate::app::demo::mark_resp("sel:AI", &r[3]);
            if r[0].clicked() {
                *sel = (0..n).collect();
            }
            if r[1].clicked() {
                sel.clear();
            }
            if r[2].clicked() {
                *sel = (0..n).filter(|&i| f.entries[i].ai == AiMode::None).collect();
            }
            if r[3].clicked() {
                *sel = (0..n).filter(|&i| f.entries[i].ai != AiMode::None).collect();
            }
            if r[4].clicked() {
                *sel = (0..n)
                    .filter(|&i| !ac.car_card(&f.entries[i].model).map(|c| c.has_acd).unwrap_or(false))
                    .collect();
            }
            if r[5].clicked() {
                *sel = (0..n).filter(|i| !sel.contains(i)).collect();
            }
        });

        // Acties op de selectie; zonder selectie alleen de uitleg.
        let k = sel.len();
        ui.add_space(4.0);
        if k == 0 {
            ui.label(theme::muted(t!("entry.select_hint")).size(13.0));
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t!("entry.n_selected", k = k)).font(theme::semibold(14.0)));
                ui.add_space(8.0);
                ui.label(theme::muted("AI"));
                let labels: Vec<&str> = AiMode::ALL.iter().map(|m| m.short()).collect();
                for (m, r) in AiMode::ALL.into_iter().zip(theme::button_group(ui, &labels)) {
                    if r.on_hover_text(m.label()).clicked() {
                        bulk_action = Some(BulkAction::SetAi(m));
                    }
                }
                ui.add_space(8.0);
                if ui.add(theme::outline_button(t!("entry.other_car"))).clicked() {
                    *pick = Some(CarPickTarget::Selection(server_idx));
                }
                let skins = ui.add(theme::outline_button(t!("entry.spread_skins")));
                crate::app::demo::mark_resp("bulk:skins", &skins);
                if skins.on_hover_text(t!("entry.spread_skins_hover")).clicked() {
                    bulk_action = Some(BulkAction::SpreadSkins);
                }
                if ui.add(theme::outline_button(t!("entry.duplicate_btn"))).clicked() {
                    bulk_action = Some(BulkAction::Duplicate);
                }
                if ui.add(theme::destructive_button(t!("entry.delete_n", k = k))).clicked() {
                    bulk_action = Some(BulkAction::Delete);
                }
            });
        }
    });
    ui.add_space(8.0);

    if let Some(a) = bulk_action {
        let idx: Vec<usize> = sel.iter().copied().collect();
        match a {
            BulkAction::SetAi(m) => {
                for &i in &idx {
                    f.entries[i].ai = m;
                }
            }
            BulkAction::SpreadSkins => spread_skins(f, ac, &idx),
            BulkAction::Duplicate => {
                let copies: Vec<EntrySlot> = idx.iter().map(|&i| f.entries[i].clone()).collect();
                let start = f.entries.len();
                f.entries.extend(copies);
                *sel = (start..f.entries.len()).collect();
            }
            BulkAction::Delete => {
                let mut i = 0;
                f.entries.retain(|_| {
                    let keep = !sel.contains(&i);
                    i += 1;
                    keep
                });
                sel.clear();
            }
        }
        c = true;
    }

    let mut row_action = None;
    if *tiles {
        let cx = EntryCtx { ac: &mut *ac, thumbs: &mut *thumbs, server_idx, pick: &mut *pick, sel: &mut *sel };
        c |= entry_tiles(ui, f, cx, &mut row_action);
    } else {
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("entry_grid").striped(true).num_columns(11).spacing([8.0, 6.0]).show(ui, |ui| {
                for h in ["", "#", t!("entry.col_car"), "Skin", "AI", t!("entry.col_ballast"), t!("entry.col_restrictor"), t!("entry.col_driver"), t!("entry.col_team"), "GUID", ""] {
                    ui.label(theme::muted(h).size(12.0));
                }
                ui.end_row();
                let n = f.entries.len();
                for (idx, e) in f.entries.iter_mut().enumerate() {
                    let mut checked = sel.contains(&idx);
                    if ui.checkbox(&mut checked, "").changed() {
                        if checked {
                            sel.insert(idx);
                        } else {
                            sel.remove(&idx);
                        }
                    }
                    ui.label(theme::muted(format!("CAR_{idx}")));
                    ui.horizontal(|ui| {
                        if car_button(ui, ac, &e.model.clone(), 240.0).clicked() {
                            *pick = Some(CarPickTarget::Row(server_idx, idx));
                        }
                        acd_pill(ui, ac, &e.model);
                    });
                    let skins = ac.skins(&e.model).to_vec();
                    c |= skin_combo(ui, ("skin", idx), &mut e.skin, &skins, 170.0);
                    c |= ai_combo(ui, ("ai", idx), &mut e.ai, true);
                    c |= ui.add(egui::DragValue::new(&mut e.ballast).clamp_range(0..=300)).changed();
                    c |= ui.add(egui::DragValue::new(&mut e.restrictor).clamp_range(0..=100)).changed();
                    c |= ui.add(egui::TextEdit::singleline(&mut e.driver_name).desired_width(110.0)).changed();
                    c |= ui.add(egui::TextEdit::singleline(&mut e.team).desired_width(90.0)).changed();
                    c |= ui.add(egui::TextEdit::singleline(&mut e.guid).desired_width(150.0)).changed();
                    row_buttons(ui, idx, n, &mut row_action);
                    ui.end_row();
                }
            });
            if f.entries.is_empty() {
                ui.label(theme::muted(t!("entry.no_slots")));
            }
        });
    }

    if let Some(a) = row_action {
        match a {
            RowAction::Up(i) => f.entries.swap(i, i - 1),
            RowAction::Down(i) => f.entries.swap(i, i + 1),
            RowAction::Duplicate(i) => {
                let copy = f.entries[i].clone();
                f.entries.insert(i + 1, copy);
            }
            RowAction::Delete(i) => {
                f.entries.remove(i);
            }
        }
        sel.clear();
        c = true;
    }
    c
}

#[derive(Clone, Copy)]
enum BulkAction {
    SetAi(AiMode),
    SpreadSkins,
    Duplicate,
    Delete,
}

fn row_buttons(ui: &mut egui::Ui, idx: usize, n: usize, row_action: &mut Option<RowAction>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if ui.add_enabled(idx > 0, egui::Button::new("\u{E953}").small()).on_hover_text(t!("entry.move_up")).clicked() {
            *row_action = Some(RowAction::Up(idx));
        }
        if ui.add_enabled(idx + 1 < n, egui::Button::new("\u{E95C}").small()).on_hover_text(t!("entry.move_down")).clicked() {
            *row_action = Some(RowAction::Down(idx));
        }
        if ui.small_button("\u{EA6B}").on_hover_text(t!("entry.duplicate")).clicked() {
            *row_action = Some(RowAction::Duplicate(idx));
        }
        if ui.small_button("\u{ED8A}").on_hover_text(t!("entry.delete")).clicked() {
            *row_action = Some(RowAction::Delete(idx));
        }
    });
}

/// Entry list als tegels: per slot de skin-preview, auto, skin, AI-modus en acties.
fn entry_tiles(ui: &mut egui::Ui, f: &mut ServerFiles, cx: EntryCtx<'_>, row_action: &mut Option<RowAction>) -> bool {
    let EntryCtx { ac, thumbs, server_idx, pick, sel } = cx;
    let mut c = false;
    let p = theme::palette();
    if f.entries.is_empty() {
        ui.label(theme::muted(t!("entry.no_slots")));
        return false;
    }
    // De hoogte groeit mee met de inhoud (lettertype, schermschaal): elke tegel meet na het tekenen
    // hoeveel ruimte hij nodig had, en de grootste waarde geldt vanaf het volgende frame voor alle tegels.
    let h_id = egui::Id::new("entry_tile_height");
    let card_w = 244.0;
    let card_h: f32 = ui.ctx().data(|d| d.get_temp(h_id)).unwrap_or(316.0);
    let mut needed_h = card_h;
    let gap = ui.spacing().item_spacing.x;
    let cols = ((ui.available_width() + gap) / (card_w + gap)).floor().max(1.0) as usize;
    let n = f.entries.len();
    let rows = n.div_ceil(cols);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, card_h, rows, |ui, range| {
        for r in range {
            ui.horizontal(|ui| {
                for (idx, e) in f.entries.iter_mut().enumerate().take(((r + 1) * cols).min(n)).skip(r * cols) {
                    let model = e.model.clone();
                    let skins = ac.skins(&model).to_vec();
                    let preview = ac.skin_preview(&model, &e.skin);
                    let title = ac.car_card(&model).map(|cc| cc.name.clone()).unwrap_or_else(|| model.clone());
                    let has_acd = ac.car_card(&model).map(|cc| cc.has_acd).unwrap_or(false);
                    let selected = sel.contains(&idx);

                    let (rect, _) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let accent = match e.ai {
                        AiMode::None => p.border,
                        AiMode::Auto => p.warning.gamma_multiply(0.7),
                        AiMode::Fixed => p.info.gamma_multiply(0.7),
                    };
                    let stroke = if selected { egui::Stroke::new(2.0_f32, p.primary) } else { egui::Stroke::new(1.0_f32, accent) };
                    ui.painter().rect(rect, theme::RADIUS, p.card, stroke);
                    let mut child = ui.child_ui(rect.shrink(10.0), egui::Layout::top_down(egui::Align::Min));
                    // Niets buiten de tegel tekenen, ook niet als een onderdeel toch te breed is.
                    child.set_clip_rect(rect.intersect(ui.clip_rect()));
                    child.spacing_mut().item_spacing.y = 6.0;
                    let img_w = card_w - 20.0;

                    // Preview; klikken (de)selecteert
                    let img_rect = egui::Rect::from_min_size(child.cursor().min, egui::vec2(img_w, img_w * 9.0 / 16.0));
                    thumb_or_placeholder(&mut child, preview.as_ref(), thumbs, img_rect.size());
                    let img_resp = child.interact(img_rect, egui::Id::new(("tile_img", idx)), egui::Sense::click());
                    if img_resp.clicked() {
                        if selected {
                            sel.remove(&idx);
                        } else {
                            sel.insert(idx);
                        }
                    }
                    // Badges over de preview
                    let painter = child.painter();
                    let (ai_text, ai_col) = match e.ai {
                        AiMode::None => (t!("entry.tile_player"), p.muted_fg),
                        AiMode::Auto => (t!("entry.tile_ai_auto"), p.warning),
                        AiMode::Fixed => (t!("entry.tile_ai_fixed"), p.info),
                    };
                    let galley = painter.layout_no_wrap(ai_text.to_string(), egui::FontId::proportional(11.0), egui::Color32::WHITE);
                    let badge_rect = egui::Rect::from_min_size(img_rect.min + egui::vec2(6.0, 6.0), galley.size() + egui::vec2(12.0, 4.0));
                    painter.rect_filled(badge_rect, 999.0, ai_col.gamma_multiply(0.85));
                    painter.galley(badge_rect.min + egui::vec2(6.0, 2.0), galley, egui::Color32::WHITE);
                    if selected {
                        let c_pos = egui::pos2(img_rect.right() - 14.0, img_rect.top() + 14.0);
                        painter.circle_filled(c_pos, 10.0, p.primary);
                        painter.text(c_pos, egui::Align2::CENTER_CENTER, "\u{EA30}", egui::FontId::proportional(12.0), p.primary_fg);
                    }

                    child.horizontal(|ui| {
                        let mut checked = selected;
                        if ui.checkbox(&mut checked, "").changed() {
                            if checked {
                                sel.insert(idx);
                            } else {
                                sel.remove(&idx);
                            }
                        }
                        ui.add(egui::Label::new(RichText::new(format!("CAR_{idx} · {title}")).font(theme::semibold(13.0))).truncate(true))
                            .on_hover_text(&model);
                    });
                    if car_button(&mut child, ac, &model, img_w).clicked() {
                        *pick = Some(CarPickTarget::Row(server_idx, idx));
                    }
                    c |= skin_combo(&mut child, ("tile_skin", idx), &mut e.skin, &skins, img_w - 8.0);
                    child.horizontal(|ui| {
                        egui::ComboBox::from_id_source(("tile_ai", idx))
                            .selected_text(format!("AI: {}", e.ai.short()))
                            .width(118.0)
                            .show_ui(ui, |ui| {
                                for m in AiMode::ALL {
                                    if ui.selectable_label(e.ai == m, m.label()).clicked() {
                                        e.ai = m;
                                        c = true;
                                    }
                                }
                            });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if has_acd {
                                pill(ui, "acd \u{EA30}", GOOD).on_hover_text(t!("entry.acd_ok_hover"));
                            } else if !model.is_empty() {
                                pill(ui, "acd \u{EDDB}", BAD).on_hover_text(t!("entry.acd_missing_hover"));
                            }
                        });
                    });
                    row_buttons(&mut child, idx, n, row_action);
                    needed_h = needed_h.max(child.min_rect().bottom() - rect.top() + 10.0);
                }
            });
        }
    });
    if needed_h > card_h + 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(h_id, needed_h.ceil()));
        ui.ctx().request_repaint();
    }
    c
}
