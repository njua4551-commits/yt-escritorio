mod quality;
mod render;
mod window;
use crate::{data::Settings, extract::Media};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use mpv::{Mpv, events::Event};
pub use quality::Bandwidth;
use quality::{AdaptiveQuality, BufferSample};
use std::{ffi::CString, time::Instant};

pub enum VideoQuality {
    Auto {
        screen_height: u32,
        confirmed_kbps: Option<f64>,
    },
    Fixed(u32),
}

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
    pub active_height: u32,
    adaptive: Option<AdaptiveQuality>,
    switching: bool,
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
            active_height: 0,
            adaptive: None,
            switching: false,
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
    pub fn switching_quality(&self) -> bool {
        self.switching
    }
    pub fn draw(&mut self, ui: &egui::Ui, r: egui::Rect) -> Result<()> {
        match &mut self.backend {
            Backend::Audio(_) => Ok(()),
            Backend::Render(s) if self.switching => {
                s.paint_frame(ui, r);
                Ok(())
            }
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
    pub fn preview_area(&mut self, ui: &egui::Ui, area: Option<egui::Rect>) {
        if let Backend::Window { host, .. } = &mut self.backend {
            let scale = ui.ctx().pixels_per_point();
            host.preview(area.map(|r| {
                [
                    (r.left() * scale).floor() as i32,
                    (r.top() * scale).floor() as i32,
                    (r.right() * scale).ceil() as i32,
                    (r.bottom() * scale).ceil() as i32,
                ]
            }));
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
        quality: VideoQuality,
        start: f64,
        s: &Settings,
        caption: &str,
    ) -> Result<()> {
        self.adaptive = None;
        let height = match quality {
            VideoQuality::Auto {
                screen_height,
                confirmed_kbps,
            } => {
                self.adaptive =
                    (!s.music).then(|| AdaptiveQuality::new(m, &s.audio_language, Instant::now()));
                self.adaptive.as_ref().map_or(0, |q| {
                    q.initial_height(screen_height, s.speed.clamp(0.25, 2.), confirmed_kbps)
                })
            }
            VideoQuality::Fixed(height) => height,
        };
        // Read VOD in bursts so a full cache doesn't permanently hide spare bandwidth.
        // Older libmpv versions without hysteresis still supply buffer and speed samples.
        let refill = if self.adaptive.is_some() && !m.card.live {
            16.0
        } else {
            0.0
        };
        let _ = self.mpv().set_property("demuxer-hysteresis-secs", refill);
        self.load_stream(m, height, start, s, caption)
    }

    fn load_stream(
        &mut self,
        m: &Media,
        height: u32,
        start: f64,
        s: &Settings,
        caption: &str,
    ) -> Result<()> {
        let (v, a) = if s.music {
            (m.audio_track(&s.audio_language)?, None)
        } else {
            m.pick(height, &s.audio_language, |_| Some(true))?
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
        // Keep a reserve through brief network outages. The byte limit still
        // bounds memory on high-bitrate streams; live playback stays near the edge.
        self.mpv()
            .set_property("cache-secs", if m.card.live { 2. } else { 30. })?;
        // Googlevideo may pace an open-ended response at little more than the
        // selected track's bitrate. Bounded ranges let mpv actually fill its cache
        // and measure the connection. FFmpeg versions without request_size ignore it.
        let ranges = !m.card.live
            && !v.hls
            && url::Url::parse(&v.url).is_ok_and(|url| {
                url.domain()
                    .is_some_and(|host| host.ends_with(".googlevideo.com"))
            });
        let _ = self.mpv().set_property(
            "stream-lavf-o",
            if ranges {
                "request_size=4194304,multiple_requests=1"
            } else {
                ""
            },
        );
        let sub = (!s.music && !caption.is_empty())
            .then(|| m.subs.get(caption))
            .flatten();
        self.duration = m.duration;
        self.active_height = v.height;
        self.load(
            &v.url,
            a.map(|f| f.url.as_str()),
            sub.map(String::as_str),
            (!m.card.live).then_some(start),
            s,
        )
    }
    pub fn adapt(
        &mut self,
        m: &Media,
        cap: u32,
        s: &Settings,
        caption: &str,
        bandwidth: &mut Bandwidth,
    ) -> Result<bool> {
        let now = Instant::now();
        if !self.ready || !self.adaptive.as_ref().is_some_and(|q| q.due(now)) {
            return Ok(false);
        }
        let buffered: Option<f64> = self.mpv().get_property("demuxer-cache-duration").ok();
        let at_end = !m.card.live
            && self.duration > 0.
            && self.duration - self.pos <= (buffered.unwrap_or(0.) + 1.).max(4.);
        if self.paused || at_end || self.mpv().get_property("seeking").unwrap_or(false) {
            if let Some(q) = &mut self.adaptive {
                q.reset_buffer(now);
            }
            return Ok(false);
        }
        let sample = BufferSample {
            buffered,
            kbps: self
                .mpv()
                .get_property::<i64>("cache-speed")
                .ok()
                .map(|b| b as f64 * 0.008),
            buffering: self.mpv().get_property("paused-for-cache").unwrap_or(false),
            idle: self
                .mpv()
                .get_property("demuxer-cache-idle")
                .unwrap_or(false),
        };
        let Some(height) = self.adaptive.as_mut().and_then(|q| {
            q.target(
                now,
                self.active_height,
                cap,
                s.speed.clamp(0.25, 2.),
                sample,
                bandwidth,
            )
        }) else {
            return Ok(false);
        };
        let seekable: bool = self.mpv().get_property("seekable").unwrap_or(true);
        if !seekable && !m.card.live && self.pos > 0. {
            return Ok(false);
        }
        // Live playlists choose their own starting segment in load_stream.
        let start = if seekable { self.pos } else { 0. };
        self.load_stream(m, height, start, s, caption)?;
        self.switching = true;
        Ok(true)
    }
    pub fn offline(&mut self, path: &str, start: f64, s: &Settings) -> Result<()> {
        self.adaptive = None;
        self.active_height = 0;
        self.duration = 0.;
        self.load(path, None, None, Some(start), s)
    }
    fn load(
        &mut self,
        url: &str,
        audio: Option<&str>,
        sub: Option<&str>,
        start: Option<f64>,
        s: &Settings,
    ) -> Result<()> {
        self.error = None;
        self.ready = false;
        self.switching = false;
        self.ended = false;
        self.forbidden = false;
        self.pos = start.unwrap_or_default();
        self.speed(s.speed)?;
        self.style(s)?;
        // Seeking to zero on a sliding HLS playlist can land at the oldest segment.
        let mut options = Vec::new();
        if let Some(start) = start {
            options.push(format!("start={:.3}", start.max(0.)));
        }
        if let Some(audio) = audio {
            // File-local, so the chosen audio starts with the video and cannot carry
            // over to the next one. mpv's %byte-count% quoting keeps the URL intact.
            options.push(format!("audio-files-append=%{}%{audio}", audio.len()));
        }
        if let Some(sub) = sub {
            // mpv treats a missing external subtitle as optional, even on a quality switch.
            options.push(format!("sid=auto,sub-files-append=%{}%{sub}", sub.len()));
        }
        if options.is_empty() {
            self.cmd(&["loadfile", url, "replace"])
        } else {
            self.cmd(&["loadfile", url, "replace", "-1", &options.join(",")])
        }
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
    pub fn step_frame(&self, forward: bool) -> Result<()> {
        self.cmd(&[if forward {
            "frame-step"
        } else {
            "frame-back-step"
        }])
    }
    pub fn pause(&self) -> Result<()> {
        self.set_paused(true)
    }
    pub fn set_paused(&self, paused: bool) -> Result<()> {
        self.mpv().set_property("pause", paused)?;
        Ok(())
    }
    pub fn set_resume(&mut self, volume: f64, paused: bool) -> Result<()> {
        self.volume(volume)?;
        self.set_paused(paused)
    }
    pub fn seek(&self, pos: f64) -> Result<()> {
        self.cmd(&["seek", &pos.max(0.).to_string(), "absolute+exact"])
    }
    pub fn seek_by(&self, seconds: f64) -> Result<()> {
        // Use mpv's clock, not the last UI sample (up to a second old in music mode).
        self.cmd(&["seek", &seconds.to_string(), "relative+exact"])
    }
    /// Returns true when positions sampled on either side are not continuous.
    pub fn tick(&mut self) -> bool {
        let mut clock_reset = false;
        loop {
            let event = match self.mpv().wait_event(0.) {
                Some(Ok(Event::FileLoaded)) => 1,
                Some(Ok(Event::EndFile(0))) => 2,
                Some(Ok(Event::LogMessage { text, .. })) if text.contains("403") => 3,
                Some(Ok(Event::Seek)) => {
                    if let Some(q) = &mut self.adaptive {
                        q.reset_buffer(Instant::now());
                    }
                    clock_reset = true;
                    continue;
                }
                Some(Ok(Event::PlaybackRestart)) => {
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
                    if let Some(q) = &mut self.adaptive {
                        q.reset_buffer(Instant::now());
                    }
                    clock_reset = true;
                    self.switching = false;
                    self.ready = true;
                }
                2 => {
                    self.switching = false;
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
        VideoQuality::Fixed(480),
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
