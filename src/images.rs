use eframe::egui::{self, ColorImage, TextureHandle};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use tokio::{runtime::Handle, sync::Semaphore};

struct Cached {
    texture: Option<TextureHandle>,
    last_used: Instant,
    pass: Option<u64>,
}
struct Stats {
    value: Arc<std::sync::OnceLock<(String, String)>>,
    requested: Instant,
}

pub struct Images {
    root: PathBuf,
    http: reqwest::Client,
    rt: Handle,
    limit: Arc<Semaphore>,
    pending: HashSet<String>,
    tx: mpsc::Sender<(String, Option<ColorImage>)>,
    rx: mpsc::Receiver<(String, Option<ColorImage>)>,
    loaded: HashMap<String, Cached>,
    stats: HashMap<String, Stats>,
    stats_limit: Arc<Semaphore>,
}
impl Images {
    pub fn new(root: PathBuf, http: reqwest::Client, rt: Handle) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            root,
            http,
            rt,
            limit: Arc::new(Semaphore::new(3)),
            pending: Default::default(),
            tx,
            rx,
            loaded: Default::default(),
            stats: Default::default(),
            stats_limit: Arc::new(Semaphore::new(2)),
        }
    }
    pub fn stats(&mut self, id: &str, ctx: &egui::Context) -> Option<&(String, String)> {
        if self.stats.get(id).is_none_or(|entry| {
            let failed = entry
                .value
                .get()
                .is_some_and(|(v, d)| v.is_empty() && d.is_empty());
            entry.requested.elapsed().as_secs() >= if failed { 60 } else { 1800 }
        }) {
            // Only visible cards compete for slots; scrolling never queues a backlog.
            let permit = self.stats_limit.clone().try_acquire_owned().ok()?;
            if self.stats.len() >= 256
                && let Some(old) = self
                    .stats
                    .iter()
                    .min_by_key(|(_, v)| v.requested)
                    .map(|(k, _)| k.clone())
            {
                self.stats.remove(&old);
            }
            let value = Arc::new(std::sync::OnceLock::new());
            self.stats.insert(
                id.to_owned(),
                Stats {
                    value: value.clone(),
                    requested: Instant::now(),
                },
            );
            let (http, ctx, id) = (self.http.clone(), ctx.clone(), id.to_owned());
            self.rt.spawn(async move {
                let _ = value.set(
                    crate::api::public_stats(&http, &id)
                        .await
                        .unwrap_or_default(),
                );
                drop(permit);
                ctx.request_repaint();
            });
        }
        self.stats.get(id)?.value.get()
    }
    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok((url, img)) = self.rx.try_recv() {
            self.pending.remove(&url);
            self.loaded.insert(
                url,
                Cached {
                    texture: img.map(|img| {
                        ctx.load_texture("Miniatura", img, egui::TextureOptions::LINEAR)
                    }),
                    last_used: Instant::now(),
                    pass: None,
                },
            );
        }
    }
    pub fn release_unused(&mut self, ctx: &egui::Context) {
        let pass = ctx.cumulative_pass_nr();
        let mut next = None;
        self.loaded.retain(|_, entry| {
            if entry.pass == Some(pass) {
                return true;
            }
            let lifetime = Duration::from_secs(if entry.texture.is_some() { 2 } else { 45 });
            let remaining = lifetime.saturating_sub(entry.last_used.elapsed());
            if !remaining.is_zero() && entry.texture.is_some() {
                next = Some(next.map_or(remaining, |n: Duration| n.min(remaining)));
            }
            !remaining.is_zero()
        });
        if let Some(delay) = next {
            ctx.request_repaint_after(delay);
        }
    }
    pub fn get(&mut self, url: &str, ctx: &egui::Context) -> Option<egui::load::SizedTexture> {
        self.load(url, ctx, (640, 480))
    }
    pub fn storyboard(
        &mut self,
        url: &str,
        ctx: &egui::Context,
    ) -> Option<egui::load::SizedTexture> {
        self.load(url, ctx, (1024, 1024))
    }
    fn load(
        &mut self,
        url: &str,
        ctx: &egui::Context,
        (width, height): (u32, u32),
    ) -> Option<egui::load::SizedTexture> {
        if let Some(entry) = self.loaded.get_mut(url) {
            if entry.texture.is_some() {
                entry.last_used = Instant::now();
                entry.pass = Some(ctx.cumulative_pass_nr());
            }
            return entry
                .texture
                .as_ref()
                .map(egui::load::SizedTexture::from_handle);
        }
        if !url.starts_with("https://")
            || self.pending.len() >= 14
            || !self.pending.insert(url.into())
        {
            return None;
        }
        let (url, http, root, limit, tx, ctx) = (
            url.to_owned(),
            self.http.clone(),
            self.root.clone(),
            self.limit.clone(),
            self.tx.clone(),
            ctx.clone(),
        );
        self.rt.spawn(async move {
            let img = async {
                let _permit = limit.acquire().await.ok()?;
                let path = root.join(format!("{:x}", Sha256::digest(url.as_bytes())));
                let bytes = match tokio::fs::read(&path).await {
                    Ok(b) => b,
                    Err(_) => {
                        let mut r = http.get(&url).send().await.ok()?.error_for_status().ok()?;
                        const MAX_BYTES: usize = 12 << 20;
                        if r.content_length().unwrap_or(0) > MAX_BYTES as u64 {
                            return None;
                        }
                        let mut b = Vec::new();
                        while let Some(chunk) = r.chunk().await.ok()? {
                            if b.len() + chunk.len() > MAX_BYTES {
                                return None;
                            }
                            b.extend_from_slice(&chunk);
                        }
                        let _ = tokio::fs::write(&path, &b).await;
                        b
                    }
                };
                let decoded = tokio::task::spawn_blocking(move || {
                    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                        .with_guessed_format()
                        .ok()?;
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(8192);
                    limits.max_image_height = Some(8192);
                    limits.max_alloc = Some(48 << 20);
                    reader.limits(limits);
                    let im = reader.decode().ok()?;
                    let im = if im.width() > width || im.height() > height {
                        im.thumbnail(width, height)
                    } else {
                        im
                    };
                    let size = [im.width() as usize, im.height() as usize];
                    Some(match im.as_rgb8() {
                        Some(rgb) => ColorImage::from_rgb(size, rgb.as_raw()),
                        None => ColorImage::from_rgba_unmultiplied(size, im.into_rgba8().as_raw()),
                    })
                })
                .await
                .ok()?;
                if decoded.is_none() {
                    let _ = tokio::fs::remove_file(path).await;
                }
                decoded
            }
            .await;
            let _ = tx.send((url, img));
            ctx.request_repaint();
        });
        None
    }
}
