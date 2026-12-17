//! Desktop media sessions. Only the app thread touches libmpv and the queue.
use super::*;

#[cfg(target_os = "linux")]
#[path = "media/mpris.rs"]
mod platform;
#[cfg(windows)]
#[path = "media/smtc.rs"]
mod platform;

pub(super) struct Session {
    state: State,
    controls: Option<platform::Controls>,
}

struct Track {
    serial: u64,
    title: String,
    artist: String,
    art: Option<String>,
    #[cfg(target_os = "linux")]
    url: Option<String>,
}

#[derive(Clone)]
struct State {
    track: Arc<Track>,
    paused: bool,
    position: f64,
    length: f64,
    rate: f64,
    #[cfg(target_os = "linux")]
    volume: f64,
    #[cfg(windows)]
    music: bool,
    next: bool,
    previous: bool,
    clock: u64,
}

#[derive(Clone)]
struct Remote {
    tx: mpsc::Sender<Delivery>,
    ctx: egui::Context,
}

impl Remote {
    fn send(&self, serial: u64, command: impl FnOnce(&mut App) + Send + 'static) {
        let _ = self.tx.send(Box::new(move |app| {
            // A delayed command from the previous clip must not affect the new one.
            if app.serial == serial && app.player.as_ref().is_some_and(|p| p.ready) {
                command(app);
            }
        }));
        self.ctx.request_repaint();
    }
}

impl App {
    pub(super) fn sync_media_session(&mut self, frame: &eframe::Frame, reset: bool) {
        let (Some(w), Some(p)) = (&self.watch, &self.player) else {
            return;
        };
        if !p.ready {
            return;
        }
        let old = self.media_session.as_ref().map(|s| &s.state);
        let next = self.upcoming().is_some();
        let previous = if self.route == Route::Shorts {
            self.short_ix > 0
        } else {
            !self.playing_list.is_empty() && (self.sequence > 0 || self.repeat)
        };
        let length = if w.card.live { 0. } else { p.duration.max(0.) };
        let rate = self.settings.speed.clamp(0.25, 2.);
        if !reset
            && let Some(s) = old
            && s.track.serial == self.serial
            && s.paused == p.paused
            && s.length == length
            && s.rate == rate
            && s.next == next
            && s.previous == previous
            && (s.position - p.pos).abs() < 0.25
        {
            #[cfg(target_os = "linux")]
            if s.volume == p.volume / 100. {
                return;
            }
            #[cfg(windows)]
            if s.music == self.settings.music {
                return;
            }
        }
        let track = match old {
            Some(s) if s.track.serial == self.serial => s.track.clone(),
            _ => Arc::new(Track {
                serial: self.serial,
                title: w.card.title.clone(),
                artist: w.card.channel.clone(),
                art: w
                    .card
                    .thumb
                    .starts_with("https://")
                    .then(|| w.card.thumb.clone()),
                #[cfg(target_os = "linux")]
                url: w.card.public_video_link(0.),
            }),
        };
        let state = State {
            track,
            paused: p.paused,
            position: p.pos.max(0.),
            length,
            rate,
            next,
            previous,
            #[cfg(target_os = "linux")]
            volume: p.volume / 100.,
            #[cfg(windows)]
            music: self.settings.music,
            clock: old.map_or(0, |s| s.clock + u64::from(reset)),
        };
        if let Some(session) = &mut self.media_session {
            if let Some(controls) = &mut session.controls {
                controls.update(&state, &session.state);
            }
            session.state = state;
        } else {
            let remote = Remote {
                tx: self.tx.clone(),
                ctx: self.ctx.clone(),
            };
            // No session bus / no transport controls: playback still works.
            let controls = platform::Controls::new(frame, &self.rt, remote, &state).ok();
            self.media_session = Some(Session { state, controls });
        }
    }

    fn media_seek(&mut self, seconds: f64, relative: bool) {
        if !seconds.is_finite() || self.watch.as_ref().is_none_or(|w| w.card.live) {
            return;
        }
        self.control(|p| {
            if p.duration <= 0. {
                return Ok(());
            }
            if relative {
                p.seek_by(seconds)
            } else {
                p.seek(seconds.clamp(0., p.duration))
            }
        });
    }

    fn media_step(&mut self, forward: bool) {
        if self.route == Route::Shorts {
            self.short_step(if forward { 1 } else { -1 });
        } else if !self.playing_list.is_empty() {
            if forward {
                self.next_in_list();
            } else if let Some(index) = self
                .sequence
                .checked_sub(1)
                .or_else(|| self.repeat.then(|| self.playing_list.len() - 1))
            {
                self.sequence = index;
                self.open_video(self.playing_list[index].clone(), None);
            }
        } else if forward && let Some(c) = self.upcoming().cloned() {
            self.open(c);
        }
    }

    fn media_stop(&mut self) {
        self.stop_video();
        self.playing_list.clear();
        if self.pip {
            self.toggle_pip();
        }
        if self.full {
            self.fullscreen();
        }
        if matches!(self.route, Route::Watch(_) | Route::Shorts) {
            // Going back one entry can start the previous video in a playlist.
            let route = std::iter::from_fn(|| self.trail.pop())
                .find(|r| !matches!(r, Route::Watch(_) | Route::Shorts))
                .unwrap_or(Route::Home);
            self.enter(route);
        }
    }
}
