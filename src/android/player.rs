use crate::{
    android::call,
    data::{Card, Settings},
    extract::Media,
};
use anyhow::Result;
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};

pub type VideoTexture = ();
pub struct Player {
    pub pos: f64,
    pub duration: f64,
    pub paused: bool,
    pub volume: f64,
    pub ready: bool,
    pub ended: bool,
    pub stopped: bool,
    pub error: Option<String>,
    pub forbidden: bool,
    serial: u64,
    bounds: [i32; 4],
    ended_reported: bool,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct State {
    serial: u64,
    pos: f64,
    duration: f64,
    paused: bool,
    ready: bool,
    ended: bool,
    stopped: bool,
    error: String,
    volume: f64,
}
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
impl Player {
    pub fn new(
        _: &mut eframe::Frame,
        _: egui::Context,
        _: &mut Option<VideoTexture>,
        _: bool,
    ) -> Result<Self> {
        Ok(Self {
            pos: 0.,
            duration: 0.,
            paused: false,
            volume: 100.,
            ready: false,
            ended: false,
            stopped: false,
            error: None,
            forbidden: false,
            serial: 0,
            bounds: [0; 4],
            ended_reported: false,
        })
    }
    pub fn native_window(&self) -> bool {
        true
    }
    pub fn stream(&mut self, m: &Media, quality: u32, start: f64, s: &Settings) -> Result<()> {
        let (v, a) = if s.music {
            (m.audio_track()?, None)
        } else {
            let codecs: std::collections::HashMap<String, bool> =
                serde_json::from_str(&call("decoders", "")?)?;
            m.pick(quality, |mime| codecs.get(mime).copied())?
        };
        let mut data = json!({"url":v.url,"hls":v.hls,"headers":v.headers,"audio":a.map(|a| &a.url),
            "caption":if s.captions && !s.music {m.subs.get(&s.caption_lang)}else{None}});
        self.duration = m.duration;
        self.load(&mut data, &m.card, start, s)
    }
    pub fn offline_card(
        &mut self,
        path: &str,
        card: &Card,
        start: f64,
        s: &Settings,
    ) -> Result<()> {
        self.load(&mut json!({"url":path}), card, start, s)
    }
    fn load(&mut self, data: &mut Value, card: &Card, start: f64, s: &Settings) -> Result<()> {
        self.serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        data["serial"] = self.serial.into();
        data["card"] = serde_json::to_value(card)?;
        data["start"] = start.into();
        data["volume"] = self.volume.into();
        data["paused"] = self.paused.into();
        data["music"] = s.music.into();
        data["speed"] = s.speed.into();
        data["history"] = (!s.pause_history).into();
        data["size"] = s.sub_size.into();
        data["color"] = s.sub_color.clone().into();
        self.ready = false;
        self.ended = false;
        self.stopped = false;
        self.ended_reported = false;
        self.error = None;
        self.forbidden = false;
        self.pos = start;
        call("load", &data.to_string())?;
        Ok(())
    }
    pub fn draw(&mut self, ui: &egui::Ui, r: egui::Rect) -> Result<()> {
        let r = r.intersect(ui.clip_rect());
        let scale = ui.ctx().pixels_per_point();
        let b = [r.left(), r.top(), r.width(), r.height()].map(|n| (n * scale).round() as i32);
        if self.bounds != b {
            self.bounds = b;
            call("bounds", &serde_json::to_string(&b)?)?;
        }
        Ok(())
    }
    pub fn hide(&mut self) {
        if self.bounds != [0; 4] {
            let _ = call("bounds", "[0,0,0,0]");
            self.bounds = [0; 4];
        }
    }
    pub fn toggle(&self) -> Result<()> {
        call("toggle", "")?;
        Ok(())
    }
    pub fn pause(&self) -> Result<()> {
        call("pause", "")?;
        Ok(())
    }
    pub fn set_resume(&mut self, volume: f64, paused: bool) -> Result<()> {
        self.volume = volume;
        self.paused = paused;
        Ok(())
    }
    pub fn volume(&mut self, v: f64) -> Result<()> {
        self.volume = v;
        call("volume", &v.to_string())?;
        Ok(())
    }
    pub fn seek(&self, v: f64) -> Result<()> {
        call("seek", &v.max(0.).to_string())?;
        Ok(())
    }
    pub fn speed(&self, v: f64) -> Result<()> {
        call("speed", &v.to_string())?;
        Ok(())
    }
    pub fn caption(&self, v: Option<&str>) -> Result<()> {
        call("caption", v.unwrap_or(""))?;
        Ok(())
    }
    pub fn style(&self, s: &Settings) -> Result<()> {
        call(
            "style",
            &json!({"size":s.sub_size,"color":s.sub_color}).to_string(),
        )?;
        Ok(())
    }
    pub fn tick(&mut self) {
        match call("state", "").and_then(|s| Ok(serde_json::from_str::<State>(&s)?)) {
            Ok(s) if s.serial == self.serial => {
                self.ready = s.ready;
                self.paused = s.paused;
                self.volume = s.volume;
                if s.duration > 0. {
                    self.duration = s.duration;
                }
                if s.ready || s.ended {
                    self.pos = s.pos;
                }
                self.ended = s.ended && !self.ended_reported;
                self.stopped = s.stopped;
                self.ended_reported |= s.ended;
                if !s.error.is_empty() {
                    self.forbidden = s.error.contains("403");
                    self.error = Some(s.error);
                }
            }
            Err(e) => self.error = Some(e.to_string()),
            _ => {}
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        if self.serial != 0 && !self.stopped {
            let _ = call("stop", &self.serial.to_string());
        }
    }
}
