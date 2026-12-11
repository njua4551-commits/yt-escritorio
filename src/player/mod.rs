mod render;
mod window;
use crate::{data::Settings, extract::Media};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use mpv::{Mpv, events::Event};
use std::ffi::CString;

enum Backend {
    Audio(Mpv),
    Window { mpv: Mpv, host: Box<window::Host> },
    Render(render::Surface),
}
pub struct Player {
    backend: Backend,
    pub pos: f64,
    pub duration: f64,
    pub paused: bool,
    pub volume: f64,
    pub ready: bool,
    pub ended: bool,
    pub error: Option<String>,
    pub forbidden: bool,
    pending_sub: Option<String>,
}
pub type VideoTexture = (egui::TextureId, eframe::glow::Texture);
impl Player {
    pub fn native_window(&self) -> bool {
        matches!(self.backend, Backend::Window { .. })
    }
    pub fn new(
        frame: &mut eframe::Frame,
        ctx: egui::Context,
        texture: &mut Option<VideoTexture>,
        music: bool,
    ) -> Result<Self> {
        let host = if music {
            None
        } else {
            window::Host::new(frame)?
        };
        let m = Mpv::with_initializer(|i| {
            for (k, v) in [
                ("config", "no"),
                ("terminal", "no"),
                (
                    "vo",
                    if music {
                        "null"
                    } else if host.is_some() {
                        "gpu"
                    } else {
                        "libmpv"
                    },
                ),
                ("vid", if music { "no" } else { "auto" }),
                ("audio-display", "no"),
                ("hwdec", "auto-safe"),
                ("ytdl", "no"),
                ("osc", "no"),
                ("input-default-bindings", "no"),
                ("input-vo-keyboard", "no"),
                ("idle", "yes"),
                ("keep-open", "no"),
                ("demuxer-max-bytes", if music { "2MiB" } else { "20MiB" }),
                (
                    "demuxer-max-back-bytes",
                    if music { "256KiB" } else { "3MiB" },
                ),
                ("network-timeout", "15"),
            ] {
                i.set_option(k, v)?;
            }
            if let Some(h) = &host {
                i.set_option("wid", h.id)?;
            }
            Ok(())
        })
        .context("No se pudo inicializar libmpv")?;
        unsafe {
            libmpv2_sys::mpv_request_log_messages(m.ctx.as_ptr(), c"warn".as_ptr());
        }
        let backend = match host {
            None if music => Backend::Audio(m),
            Some(host) => Backend::Window {
                mpv: m,
                host: Box::new(host),
            },
            None => Backend::Render(render::Surface::new(m, frame, ctx, texture)?),
        };
        Ok(Self::from_backend(backend))
    }
    fn from_backend(backend: Backend) -> Self {
        Self {
            backend,
            pos: 0.,
            duration: 0.,
            paused: false,
            volume: 100.,
            ready: false,
            ended: false,
            error: None,
            forbidden: false,
            pending_sub: None,
        }
    }
    fn mpv(&self) -> &Mpv {
        match &self.backend {
            Backend::Audio(mpv) => mpv,
            Backend::Window { mpv, .. } => mpv,
            Backend::Render(s) => &s.mpv,
        }
    }
    fn cmd(&self, args: &[&str]) -> Result<()> {
        let words = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut ptrs: Vec<_> = words.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let code = unsafe {
            libmpv2_sys::mpv_command_async(self.mpv().ctx.as_ptr(), 0, ptrs.as_ptr().cast_mut())
        };
        ensure!(code >= 0, "libmpv no aceptó el comando ({code})");
        Ok(())
    }
    pub fn draw(&mut self, ui: &egui::Ui, r: egui::Rect) -> Result<()> {
        match &mut self.backend {
            Backend::Audio(_) => Ok(()),
            Backend::Render(s) => s.draw(ui, r),
            Backend::Window { host, .. } => {
                let p = ui.ctx().pixels_per_point();
                let r = r.intersect(ui.clip_rect());
                host.place([
                    (r.min.x * p).round() as i32,
                    (r.min.y * p).round() as i32,
                    (r.width() * p).round() as i32,
                    (r.height() * p).round() as i32,
                ]);
                Ok(())
            }
        }
    }
    pub fn hide(&mut self) {
        if let Backend::Window { host, .. } = &mut self.backend {
            host.place([0; 4]);
        }
    }
    pub fn stream(
        &mut self,
        m: &Media,
        quality: u32,
        start: f64,
        s: &Settings,
        caption: &str,
    ) -> Result<()> {
        let (v, a) = if s.music {
            (m.audio_track(&s.audio_language)?, None)
        } else {
            m.pick(quality, &s.audio_language, |_| Some(true))?
        };
        let headers = v
            .headers
            .iter()
            .filter(|(k, _)| {
                !matches!(
                    k.to_lowercase().as_str(),
                    "accept-encoding" | "user-agent" | "cookie" | "authorization"
                )
            })
            // mpv treats commas as list separators, including commas inside Accept.
            .map(|(k, v)| format!("{k}: {}", v.replace('\\', "\\\\").replace(',', "\\,")))
            .collect::<Vec<_>>()
            .join(",");
        self.mpv()
            .set_property("http-header-fields", headers.as_str())?;
        if let Some(ua) = v.headers.get("User-Agent") {
            self.mpv().set_property("user-agent", ua.as_str())?;
        }
        self.mpv()
            .set_property("cache-secs", if m.card.live { 2. } else { 15. })?;
        self.pending_sub = if !caption.is_empty() && !s.music {
            m.subs.get(caption).cloned()
        } else {
            None
        };
        self.duration = m.duration;
        self.load(&v.url, a.map(|f| f.url.as_str()), start, s)
    }
    pub fn offline(&mut self, path: &str, start: f64, s: &Settings) -> Result<()> {
        self.pending_sub = None;
        self.duration = 0.;
        self.load(path, None, start, s)
    }
    fn load(&mut self, url: &str, audio: Option<&str>, start: f64, s: &Settings) -> Result<()> {
        self.error = None;
        self.ready = false;
        self.ended = false;
        self.forbidden = false;
        self.pos = start;
        self.speed(s.speed)?;
        self.style(s)?;
        let mut options = format!("start={:.3}", start.max(0.));
        if let Some(audio) = audio {
            // File-local, so the chosen audio starts with the video and cannot carry
            // over to the next one. mpv's %byte-count% quoting keeps the URL intact.
            options.push_str(&format!(",audio-files-append=%{}%{audio}", audio.len()));
        }
        self.cmd(&["loadfile", url, "replace", "-1", &options])
    }
    pub fn caption(&self, url: Option<&str>) -> Result<()> {
        if let Some(u) = url {
            self.cmd(&["sub-add", u, "select"])
        } else {
            self.mpv().set_property("sid", "no")?;
            Ok(())
        }
    }
    pub fn style(&self, s: &Settings) -> Result<()> {
        self.mpv()
            .set_property("sub-font-size", s.sub_size as f64)?;
        self.mpv().set_property("sub-color", s.sub_color.as_str())?;
        Ok(())
    }
    pub fn speed(&self, s: f64) -> Result<()> {
        self.mpv().set_property("speed", s.clamp(0.25, 2.))?;
        Ok(())
    }
    pub fn volume(&mut self, v: f64) -> Result<()> {
        self.mpv().set_property("volume", v)?;
        self.volume = v;
        Ok(())
    }
    pub fn toggle(&self) -> Result<()> {
        self.cmd(&["cycle", "pause"])
    }
    pub fn pause(&self) -> Result<()> {
        self.mpv().set_property("pause", true)?;
        Ok(())
    }
    pub fn set_resume(&mut self, volume: f64, paused: bool) -> Result<()> {
        self.volume(volume)?;
        self.mpv().set_property("pause", paused)?;
        Ok(())
    }
    pub fn seek(&self, pos: f64) -> Result<()> {
        self.cmd(&["seek", &pos.max(0.).to_string(), "absolute+exact"])
    }
    /// Returns true when positions sampled on either side are not continuous.
    pub fn tick(&mut self) -> bool {
        let mut clock_reset = false;
        loop {
            let event = match self.mpv().wait_event(0.) {
                Some(Ok(Event::FileLoaded)) => 1,
                Some(Ok(Event::EndFile(0))) => 2,
                Some(Ok(Event::LogMessage { text, .. })) if text.contains("403") => 3,
                Some(Ok(Event::Seek | Event::PlaybackRestart)) => {
                    clock_reset = true;
                    continue;
                }
                Some(Err(e)) => {
                    self.error = Some(match e {
                        mpv::Error::Raw(-13) => "No se pudo abrir el contenido. Comprobá la conexión o que el archivo siga disponible.".into(),
                        mpv::Error::Raw(-17) => "El reproductor no reconoce este formato.".into(),
                        mpv::Error::Raw(-14) => "No hay una salida de audio disponible.".into(),
                        mpv::Error::Raw(-15) => "No se pudo iniciar la salida de video.".into(),
                        mpv::Error::Raw(-16) => "No se encontró una pista reproducible.".into(),
                        other => format!("Error del reproductor: {other}"),
                    });
                    continue;
                }
                Some(_) => continue,
                None => break,
            };
            match event {
                1 => {
                    clock_reset = true;
                    self.ready = true;
                    if let Some(u) = self.pending_sub.take()
                        && let Err(e) = self.caption(Some(&u))
                    {
                        self.error = Some(e.to_string());
                    }
                }
                2 => {
                    self.ended = true;
                    self.ready = false;
                }
                3 => self.forbidden = true,
                _ => {}
            }
        }
        if self.ready {
            self.pos = self.mpv().get_property("time-pos").unwrap_or(self.pos);
            self.duration = self.mpv().get_property("duration").unwrap_or(self.duration);
            self.paused = self.mpv().get_property("pause").unwrap_or(self.paused);
        }
        clock_reset
    }
}

#[cfg(test)]
pub(crate) fn check_stream(media: &Media, music: bool) -> Result<()> {
    use std::time::{Duration, Instant};
    let m = Mpv::with_initializer(|i| {
        i.set_option("config", "no")?;
        i.set_option("ytdl", "no")?;
        i.set_option("vo", "null")?;
        i.set_option("ao", "null")?;
        i.set_option("vid", if music { "no" } else { "auto" })
    })?;
    let mut player = Player::from_backend(Backend::Audio(m));
    player.stream(
        media,
        480,
        0.,
        &Settings {
            music,
            ..Default::default()
        },
        "",
    )?;
    let until = Instant::now() + Duration::from_secs(25);
    while Instant::now() < until {
        player.tick();
        if let Some(error) = player.error.take() {
            anyhow::bail!(error);
        }
        if player.pos > 0.3 && player.mpv().get_property::<i64>("aid").is_ok() {
            ensure!(
                player.mpv().get_property::<i64>("vid").is_ok() != music,
                "Pista de video incorrecta"
            );
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    anyhow::bail!("libmpv no comenzó a reproducir el stream público")
}
