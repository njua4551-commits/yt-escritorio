use super::{Remote, State};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
        SystemMediaTransportControls as Transport, SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
        SystemMediaTransportControlsTimelineProperties as Timeline,
    },
    Storage::Streams::RandomAccessStreamReference,
    Win32::{Foundation::HWND, System::WinRT::ISystemMediaTransportControlsInterop},
    core::{HSTRING, Result, factory},
};

pub(super) struct Controls {
    transport: Transport,
    serial: Arc<AtomicU64>,
    button: i64,
    seek: Option<i64>,
}

impl Controls {
    pub(super) fn new(
        frame: &eframe::Frame,
        _: &tokio::runtime::Runtime,
        remote: Remote,
        state: &State,
    ) -> anyhow::Result<Self> {
        let RawWindowHandle::Win32(window) = frame.window_handle()?.as_raw() else {
            anyhow::bail!("Se necesita una ventana Win32");
        };
        let interop = factory::<Transport, ISystemMediaTransportControlsInterop>()?;
        // The eframe window owns the session, even in audio-only mode.
        let transport: Transport = unsafe { interop.GetForWindow(HWND(window.hwnd.get() as _))? };
        let serial = Arc::new(AtomicU64::new(state.track.serial));
        let current = serial.clone();
        let buttons = remote.clone();
        let button = transport.ButtonPressed(&TypedEventHandler::<Transport, Pressed>::new(
            move |_, args| {
                let button = args.ok()?.Button()?;
                buttons.send(current.load(Ordering::Relaxed), move |app| match button {
                    Button::Play => app.control(|p| p.set_paused(false)),
                    Button::Pause => app.control(|p| p.pause()),
                    Button::Stop => app.media_stop(),
                    Button::Next => app.media_step(true),
                    Button::Previous => app.media_step(false),
                    Button::FastForward => app.media_seek(10., true),
                    Button::Rewind => app.media_seek(-10., true),
                    _ => (),
                });
                Ok(())
            },
        ))?;
        let current = serial.clone();
        let seek = transport
            .PlaybackPositionChangeRequested(&TypedEventHandler::<
                Transport,
                PlaybackPositionChangeRequestedEventArgs,
            >::new(move |_, args| {
                let ticks = args.ok()?.RequestedPlaybackPosition()?.Duration;
                remote.send(current.load(Ordering::Relaxed), move |app| {
                    app.media_seek(ticks as f64 / 10_000_000., false)
                });
                Ok(())
            }))
            .ok();
        let controls = Self {
            transport,
            serial,
            button,
            seek,
        };
        controls.transport.SetIsPlayEnabled(true)?;
        controls.transport.SetIsPauseEnabled(true)?;
        controls.transport.SetIsStopEnabled(true)?;
        controls.transport.SetIsEnabled(true)?;
        controls.publish(state, None)?;
        Ok(controls)
    }

    pub(super) fn update(&mut self, state: &State, old: &State) {
        let _ = self.publish(state, Some(old));
    }

    fn publish(&self, s: &State, old: Option<&State>) -> Result<()> {
        let t = &self.transport;
        let changed = old.is_none_or(|o| o.track.serial != s.track.serial || o.music != s.music);
        if changed {
            self.serial.store(s.track.serial, Ordering::Relaxed);
            let _ = self.metadata(s);
        }
        if old.is_none_or(|o| o.paused != s.paused) {
            t.SetPlaybackStatus(if s.paused {
                MediaPlaybackStatus::Paused
            } else {
                MediaPlaybackStatus::Playing
            })?;
        }
        if old.is_none_or(|o| o.previous != s.previous || o.next != s.next) {
            t.SetIsPreviousEnabled(s.previous)?;
            t.SetIsNextEnabled(s.next)?;
        }
        if old.is_none_or(|o| o.rate != s.rate) {
            let _ = t.SetPlaybackRate(s.rate);
        }
        if old.is_none_or(|o| o.length != s.length) {
            t.SetIsFastForwardEnabled(s.length > 0.)?;
            t.SetIsRewindEnabled(s.length > 0.)?;
        }
        if changed
            || old.is_none_or(|o| {
                o.length != s.length
                    || o.clock != s.clock
                    || o.paused != s.paused
                    || o.position.floor() != s.position.floor()
            })
        {
            // A system without timeline support can still route media keys.
            let _ = self.timeline(s);
        }
        Ok(())
    }

    fn metadata(&self, s: &State) -> Result<()> {
        let display = self.transport.DisplayUpdater()?;
        display.ClearAll()?;
        let title = HSTRING::from(&s.track.title);
        let channel = HSTRING::from(&s.track.artist);
        if s.music {
            display.SetType(MediaPlaybackType::Music)?;
            let fields = display.MusicProperties()?;
            fields.SetTitle(&title)?;
            fields.SetArtist(&channel)?;
        } else {
            display.SetType(MediaPlaybackType::Video)?;
            let fields = display.VideoProperties()?;
            fields.SetTitle(&title)?;
            fields.SetSubtitle(&channel)?;
        }
        if let Some(url) = &s.track.art
            && let Ok(uri) = Uri::CreateUri(&HSTRING::from(url))
            && let Ok(image) = RandomAccessStreamReference::CreateFromUri(&uri)
        {
            let _ = display.SetThumbnail(&image);
        }
        display.Update()
    }

    fn timeline(&self, s: &State) -> Result<()> {
        let span = |seconds: f64| TimeSpan {
            Duration: (seconds * 10_000_000.) as i64,
        };
        let line = Timeline::new()?;
        line.SetEndTime(span(s.length))?;
        line.SetMaxSeekTime(span(s.length))?;
        line.SetPosition(span(s.position.min(s.length)))?;
        self.transport.UpdateTimelineProperties(&line)
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        let _ = self.transport.RemoveButtonPressed(self.button);
        if let Some(token) = self.seek {
            let _ = self.transport.RemovePlaybackPositionChangeRequested(token);
        }
        let _ = self
            .transport
            .SetPlaybackStatus(MediaPlaybackStatus::Stopped);
        let _ = self.transport.SetIsEnabled(false);
    }
}
