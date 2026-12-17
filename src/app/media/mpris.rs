use super::{App, Remote, State};
use mpris_server::{
    LoopStatus, Metadata, PlaybackStatus, PlayerInterface, Property, RootInterface, Server, Signal,
    Time, TrackId,
    zbus::{self, fdo},
};
use tokio::sync::watch;

pub(super) struct Controls(watch::Sender<State>);

impl Controls {
    pub(super) fn new(
        _: &eframe::Frame,
        rt: &tokio::runtime::Runtime,
        remote: Remote,
        state: &State,
    ) -> anyhow::Result<Self> {
        let (tx, rx) = watch::channel(state.clone());
        rt.spawn(serve(remote, rx));
        Ok(Self(tx))
    }

    pub(super) fn update(&mut self, state: &State, _: &State) {
        let _ = self.0.send(state.clone());
    }
}

struct Player {
    remote: Remote,
    state: watch::Receiver<State>,
}

impl Player {
    fn send(&self, command: impl FnOnce(&mut App) + Send + 'static) {
        self.remote.send(self.state.borrow().track.serial, command);
    }
}

fn time(seconds: f64) -> Time {
    Time::from_micros((seconds * 1_000_000.) as i64)
}

impl State {
    fn status(&self) -> PlaybackStatus {
        if self.paused {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Playing
        }
    }

    fn track_id(&self) -> TrackId {
        TrackId::try_from(format!("/org/ytescritorio/track/{}", self.track.serial))
            .expect("numeric track path")
    }

    fn metadata(&self) -> Metadata {
        let mut m = Metadata::builder()
            .trackid(self.track_id())
            .title(&self.track.title);
        if !self.track.artist.is_empty() {
            m = m.artist([&self.track.artist]);
        }
        if let Some(url) = &self.track.url {
            m = m.url(url);
        }
        if let Some(art) = &self.track.art {
            m = m.art_url(art);
        }
        if self.length > 0. {
            m = m.length(time(self.length));
        }
        m.build()
    }

    fn changes(&self, old: &Self) -> Vec<Property> {
        use Property::*;
        let mut changed = Vec::new();
        if self.track.serial != old.track.serial || self.length != old.length {
            changed.push(Metadata(self.metadata()));
        }
        if self.paused != old.paused {
            changed.push(PlaybackStatus(self.status()));
        }
        if self.volume != old.volume {
            changed.push(Volume(self.volume));
        }
        if self.rate != old.rate {
            changed.push(Rate(self.rate));
        }
        if self.next != old.next {
            changed.push(CanGoNext(self.next));
        }
        if self.previous != old.previous {
            changed.push(CanGoPrevious(self.previous));
        }
        if (self.length > 0.) != (old.length > 0.) {
            changed.push(CanSeek(self.length > 0.));
        }
        changed
    }
}

async fn serve(remote: Remote, mut state: watch::Receiver<State>) -> zbus::Result<()> {
    let name = format!("ytescritorio.instance{}", std::process::id());
    let mut old = state.borrow_and_update().clone();
    let server = Server::new(
        &name,
        Player {
            remote,
            state: state.clone(),
        },
    )
    .await?;
    while state.changed().await.is_ok() {
        let now = state.borrow_and_update().clone();
        let changed = now.changes(&old);
        if !changed.is_empty() {
            server.properties_changed(changed).await?;
        }
        // MPRIS clients advance Position locally. Only signal discontinuities.
        if now.clock != old.clock || now.track.serial != old.track.serial {
            server
                .emit(Signal::Seeked {
                    position: time(now.position),
                })
                .await?;
        }
        old = now;
    }
    server.release_bus_name().await?;
    Ok(())
}

fn unsupported() -> fdo::Error {
    fdo::Error::NotSupported("Unsupported media control".into())
}

impl RootInterface for Player {
    async fn identity(&self) -> fdo::Result<String> {
        Ok("YT Escritorio".into())
    }
    async fn desktop_entry(&self) -> fdo::Result<String> {
        Ok("yt-escritorio".into())
    }
    async fn can_raise(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn raise(&self) -> fdo::Result<()> {
        self.remote
            .ctx
            .send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
        Ok(())
    }
    async fn can_quit(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn quit(&self) -> fdo::Result<()> {
        Err(unsupported())
    }
    async fn has_track_list(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn can_set_fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn fullscreen(&self) -> fdo::Result<bool> {
        Err(unsupported())
    }
    async fn set_fullscreen(&self, _: bool) -> zbus::Result<()> {
        Err(unsupported().into())
    }
    async fn supported_uri_schemes(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![])
    }
    async fn supported_mime_types(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![])
    }
}

impl PlayerInterface for Player {
    async fn can_control(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_play(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_pause(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_go_next(&self) -> fdo::Result<bool> {
        Ok(self.state.borrow().next)
    }
    async fn can_go_previous(&self) -> fdo::Result<bool> {
        Ok(self.state.borrow().previous)
    }
    async fn can_seek(&self) -> fdo::Result<bool> {
        Ok(self.state.borrow().length > 0.)
    }
    async fn next(&self) -> fdo::Result<()> {
        self.send(|a| a.media_step(true));
        Ok(())
    }
    async fn previous(&self) -> fdo::Result<()> {
        self.send(|a| a.media_step(false));
        Ok(())
    }
    async fn play(&self) -> fdo::Result<()> {
        self.send(|a| a.control(|p| p.set_paused(false)));
        Ok(())
    }
    async fn pause(&self) -> fdo::Result<()> {
        self.send(|a| a.control(|p| p.pause()));
        Ok(())
    }
    async fn play_pause(&self) -> fdo::Result<()> {
        self.send(|a| a.control(|p| p.toggle()));
        Ok(())
    }
    async fn stop(&self) -> fdo::Result<()> {
        self.send(App::media_stop);
        Ok(())
    }
    async fn seek(&self, offset: Time) -> fdo::Result<()> {
        self.send(move |a| a.media_seek(offset.as_micros() as f64 / 1e6, true));
        Ok(())
    }
    async fn set_position(&self, id: TrackId, position: Time) -> fdo::Result<()> {
        let s = self.state.borrow();
        if id == s.track_id() && position >= Time::ZERO && position <= time(s.length) {
            self.remote.send(s.track.serial, move |a| {
                a.media_seek(position.as_micros() as f64 / 1e6, false)
            });
        }
        Ok(())
    }
    async fn metadata(&self) -> fdo::Result<Metadata> {
        Ok(self.state.borrow().metadata())
    }
    async fn playback_status(&self) -> fdo::Result<PlaybackStatus> {
        Ok(self.state.borrow().status())
    }
    async fn position(&self) -> fdo::Result<Time> {
        Ok(time(self.state.borrow().position))
    }
    async fn volume(&self) -> fdo::Result<f64> {
        Ok(self.state.borrow().volume)
    }
    async fn set_volume(&self, value: f64) -> zbus::Result<()> {
        if value.is_finite() {
            self.send(move |a| a.control(|p| p.volume(value.clamp(0., 1.) * 100.)));
        }
        Ok(())
    }
    async fn minimum_rate(&self) -> fdo::Result<f64> {
        Ok(0.25)
    }
    async fn maximum_rate(&self) -> fdo::Result<f64> {
        Ok(2.)
    }
    async fn rate(&self) -> fdo::Result<f64> {
        Ok(self.state.borrow().rate)
    }
    async fn set_rate(&self, value: f64) -> zbus::Result<()> {
        if value == 0. {
            self.pause().await?;
        } else if value.is_finite() {
            self.send(move |a| {
                let speed = value.clamp(0.25, 2.);
                a.settings.speed = speed;
                a.control(|p| p.speed(speed));
            });
        }
        Ok(())
    }
    async fn loop_status(&self) -> fdo::Result<LoopStatus> {
        Err(unsupported())
    }
    async fn set_loop_status(&self, _: LoopStatus) -> zbus::Result<()> {
        Err(unsupported().into())
    }
    async fn shuffle(&self) -> fdo::Result<bool> {
        Err(unsupported())
    }
    async fn set_shuffle(&self, _: bool) -> zbus::Result<()> {
        Err(unsupported().into())
    }
    async fn open_uri(&self, _: String) -> fdo::Result<()> {
        Err(unsupported())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> State {
        State {
            track: super::super::Track {
                serial: 2,
                title: "Video".into(),
                artist: "Canal".into(),
                art: None,
                url: None,
            }
            .into(),
            position: 1.,
            length: 90.,
            rate: 1.,
            volume: 1.,
            paused: false,
            previous: false,
            next: false,
            clock: 0,
        }
    }

    #[tokio::test]
    async fn only_the_current_track_accepts_seeks_in_range() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (_, state) = watch::channel(video());
        let player = Player {
            remote: Remote {
                tx,
                ctx: Default::default(),
            },
            state,
        };
        let id = player.metadata().await.unwrap().trackid().unwrap();
        let stale = TrackId::try_from("/org/ytescritorio/track/1").unwrap();
        player.set_position(stale, time(15.)).await.unwrap();
        player.set_position(id.clone(), time(91.)).await.unwrap();
        player.set_position(id.clone(), time(-1.)).await.unwrap();
        assert!(rx.try_recv().is_err());
        player.set_position(id, time(15.)).await.unwrap();
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn progress_is_silent_but_live_streams_clear_length_and_seek_controls() {
        let old = video();
        let mut now = old.clone();
        now.position += 1.;
        assert!(now.changes(&old).is_empty());
        assert_eq!(now.metadata().length().unwrap().as_micros(), 90_000_000);
        now.length = 0.;
        let changes = now.changes(&old);
        assert!(
            changes
                .iter()
                .any(|p| matches!(p, Property::CanSeek(false)))
        );
        assert!(
            changes
                .iter()
                .any(|p| matches!(p, Property::Metadata(m) if m.length().is_none()))
        );
    }
}
