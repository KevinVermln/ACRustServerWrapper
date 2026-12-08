//! Welkomstscherm bij de eerste start: AssettoServer ontbreekt nog.
//!
//! Drie wegen: de wrapper downloadt AssettoServer zelf (met SHA256-controle), je wijst een map aan
//! waar hij al staat, of je doet het met de hand via de GitHub-pagina.

use crate::app::WrapperApp;
use crate::server::assetto_download::{self as dl, Phase, Progress};
use crate::server::provision;
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;

#[derive(Default)]
pub(crate) struct Onboarding {
    job: Option<Job>,
    error: Option<String>,
    manual: bool,
}

struct Job {
    progress: Arc<Progress>,
    handle: JoinHandle<Result<usize, String>>,
}

/// Map naast de exe: daar komt AssettoServer, zodat de wrapper hem bij elke start vanzelf vindt.
fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl WrapperApp {
    pub(crate) fn onboarding_window(&mut self, ctx: &egui::Context) {
        let Some(ob) = &mut self.onboarding else { return };

        // Achtergrondtaak klaar?
        let mut finished: Option<Result<usize, String>> = None;
        if ob.job.as_ref().is_some_and(|j| j.handle.is_finished()) {
            let job = ob.job.take().unwrap();
            finished = Some(job.handle.join().unwrap_or_else(|_| Err(t!("dl.err_crash").into())));
        }
        if let Some(r) = finished {
            match r {
                Ok(n) => {
                    self.use_template(exe_dir(), t!("onb.done", n = n, dir = exe_dir().display()));
                    return;
                }
                Err(e) => ob.error = Some(e),
            }
        }

        let busy = ob.job.is_some();
        let mut start = false;
        let mut pick = false;
        let mut later = false;
        let mut recheck = false;

        egui::Window::new(t!("onb.title"))
            .id(egui::Id::new("onboarding_window"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.label(RichText::new(t!("onb.heading")).heading());
                ui.add_space(6.0);
                ui.label(t!("onb.explain", version = dl::VERSION));
                ui.add_space(10.0);

                if let Some(job) = &ob.job {
                    let p = &job.progress;
                    let mb = |b: u64| format!("{:.1}", b as f64 / 1_048_576.0);
                    let text = match p.phase() {
                        Phase::Download => t!(
                            "onb.phase_download",
                            done = mb(p.done.load(std::sync::atomic::Ordering::Relaxed)),
                            total = mb(p.total.load(std::sync::atomic::Ordering::Relaxed))
                        ),
                        Phase::Verify => t!("onb.phase_verify").to_string(),
                        Phase::Extract => t!("onb.phase_extract").to_string(),
                    };
                    let frac = if p.phase() == Phase::Download { p.fraction() } else { 1.0 };
                    ui.add(egui::ProgressBar::new(frac).desired_width(540.0).text(text).animate(true));
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    ui.add_space(8.0);
                }

                ui.add_enabled_ui(!busy, |ui| {
                    if ui
                        .add_sized([540.0, 34.0], egui::Button::new(RichText::new(t!("onb.download", version = dl::VERSION)).strong()))
                        .on_hover_text(t!("onb.download_hover", dir = exe_dir().display()))
                        .clicked()
                    {
                        start = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button(t!("onb.have_it")).on_hover_text(t!("onb.have_it_hover")).clicked() {
                            pick = true;
                        }
                        if ui.selectable_label(ob.manual, t!("onb.manual")).clicked() {
                            ob.manual = !ob.manual;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(t!("onb.later")).on_hover_text(t!("onb.later_hover")).clicked() {
                                later = true;
                            }
                        });
                    });
                });

                if ob.manual {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.label(t!("onb.manual_steps", version = dl::VERSION, dir = exe_dir().display()));
                    ui.horizontal(|ui| {
                        if ui.button(t!("onb.open_page")).clicked() {
                            let _ = std::process::Command::new("explorer").arg(dl::RELEASE_PAGE).spawn();
                        }
                        if ui.button(t!("onb.open_folder")).clicked() {
                            let _ = std::process::Command::new("explorer").arg(exe_dir()).spawn();
                        }
                        if ui.button(t!("onb.recheck")).clicked() {
                            recheck = true;
                        }
                    });
                }

                if let Some(e) = &ob.error {
                    ui.add_space(8.0);
                    ui.colored_label(Color32::from_rgb(230, 90, 90), e);
                }
                ui.add_space(6.0);
                ui.label(theme::muted(t!("onb.license")));
            });

        if start {
            let dir = exe_dir();
            if !dl::is_writable(&dir) {
                ob.error = Some(t!("onb.not_writable", dir = dir.display()));
                ob.manual = true;
            } else {
                ob.error = None;
                let progress = Arc::new(Progress::default());
                let p = progress.clone();
                let c = ctx.clone();
                let handle = std::thread::spawn(move || {
                    let r = dl::download_and_install(&dir, &p);
                    c.request_repaint();
                    r
                });
                ob.job = Some(Job { progress, handle });
            }
        }
        if pick {
            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                if provision::is_valid_template(&p) {
                    self.use_template(p.clone(), t!("onb.found", dir = p.display()));
                    return;
                }
                ob.error = Some(t!("onb.not_found", dir = p.display()));
            }
        }
        if recheck {
            match provision::find_template_folder() {
                Some(p) => {
                    self.use_template(p.clone(), t!("onb.found", dir = p.display()));
                    return;
                }
                None => ob.error = Some(t!("onb.still_missing", dir = exe_dir().display())),
            }
        }
        if later {
            self.onboarding = None;
            self.show_settings = true;
        }
    }

    /// Sjabloonmap instellen, opslaan en het welkomstscherm sluiten.
    fn use_template(&mut self, dir: PathBuf, msg: String) {
        self.settings.template_folder = dir.to_string_lossy().to_string();
        if self.settings.servers_root.trim().is_empty() {
            self.settings.servers_root = dir.join("servers").to_string_lossy().to_string();
        }
        self.save_settings();
        self.onboarding = None;
        self.issues_cache = None;
        self.ok(msg);
        if !self.ac.is_valid() {
            self.show_settings = true;
        }
    }
}
