//! Previewafbeeldingen van tracks als kleine thumbnails.
//! Decoderen gebeurt in achtergrondthreads (preview.png is vaak 4+ MB) en het
//! resultaat wordt als kleine PNG op schijf bewaard voor de volgende keer.

use eframe::egui;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

const THUMB_W: u32 = 320;
const THUMB_H: u32 = 180;
const WORKERS: usize = 3;

enum Thumb {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

type Queue = Arc<(Mutex<Vec<PathBuf>>, Condvar)>;

pub struct Thumbs {
    queue: Queue,
    rx: Receiver<(PathBuf, Option<egui::ColorImage>)>,
    map: HashMap<PathBuf, Thumb>,
}

impl Thumbs {
    pub fn new(ctx: egui::Context, cache_dir: PathBuf) -> Self {
        let queue: Queue = Arc::new((Mutex::new(Vec::new()), Condvar::new()));
        let (tx, rx) = channel();
        let _ = std::fs::create_dir_all(&cache_dir);
        for _ in 0..WORKERS {
            spawn_worker(queue.clone(), tx.clone(), ctx.clone(), cache_dir.clone());
        }
        Self {
            queue,
            rx,
            map: HashMap::new(),
        }
    }

    /// Verwerkt klaar gezette thumbnails; elke frame aanroepen.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((path, img)) = self.rx.try_recv() {
            let state = match img {
                Some(img) => Thumb::Ready(ctx.load_texture(
                    path.to_string_lossy(),
                    img,
                    egui::TextureOptions::LINEAR,
                )),
                None => Thumb::Failed,
            };
            self.map.insert(path, state);
        }
    }

    /// Geeft de texture als die klaar is; vraagt hem anders aan.
    pub fn get(&mut self, path: &Path) -> Option<&egui::TextureHandle> {
        if !self.map.contains_key(path) {
            self.map.insert(path.to_path_buf(), Thumb::Loading);
            let (lock, cv) = &*self.queue;
            if let Ok(mut q) = lock.lock() {
                q.push(path.to_path_buf());
                cv.notify_one();
            }
            return None;
        }
        match self.map.get(path) {
            Some(Thumb::Ready(t)) => Some(t),
            _ => None,
        }
    }

    pub fn failed(&self, path: &Path) -> bool {
        matches!(self.map.get(path), Some(Thumb::Failed))
    }
}

fn spawn_worker(
    queue: Queue,
    tx: Sender<(PathBuf, Option<egui::ColorImage>)>,
    ctx: egui::Context,
    cache_dir: PathBuf,
) {
    std::thread::spawn(move || loop {
        let path = {
            let (lock, cv) = &*queue;
            let mut q = match lock.lock() {
                Ok(q) => q,
                Err(_) => return,
            };
            while q.is_empty() {
                q = match cv.wait(q) {
                    Ok(q) => q,
                    Err(_) => return,
                };
            }
            // Laatst aangevraagd eerst: dat zijn de tegels die nu in beeld staan.
            q.pop().unwrap()
        };
        let img = load_thumb(&path, &cache_dir);
        if tx.send((path, img)).is_err() {
            return;
        }
        ctx.request_repaint();
    });
}

fn cache_name(path: &Path) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    if let Ok(m) = std::fs::metadata(path) {
        m.len().hash(&mut h);
        if let Ok(t) = m.modified() {
            t.hash(&mut h);
        }
    }
    format!("{:016x}.png", h.finish())
}

fn load_thumb(path: &Path, cache_dir: &Path) -> Option<egui::ColorImage> {
    let cached = cache_dir.join(cache_name(path));
    let img = match image::open(&cached) {
        Ok(img) => img,
        Err(_) => {
            // Formaat herkennen aan de inhoud: sommige mods hebben een JPEG met .png-extensie.
            let full = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
            let small = full.thumbnail(THUMB_W, THUMB_H);
            let _ = small.save(&cached);
            small
        }
    };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
