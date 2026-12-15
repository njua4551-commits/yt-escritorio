use super::*;
use crate::api::{HistoryPending, PlaybackHistory};
use tokio::{
    sync::{mpsc as channel, watch},
    task::JoinHandle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Checkpoint {
    Playing,
    PausedOrLeaving,
    Ended,
}

#[derive(Clone, Copy)]
struct Position {
    seconds: f64,
    duration: f64,
    checkpoint: Checkpoint,
}

#[derive(Default)]
pub(super) struct PlaybackProgress {
    sample: Option<(Instant, f64, bool)>,
    played_to: Option<f64>,
    played_seconds: f64,
    sent: Option<(Instant, Position)>,
}

impl PlaybackProgress {
    pub(super) fn reset_clock(&mut self) {
        self.sample = None;
    }

    fn observe(&mut self, now: Instant, pos: f64, paused: bool) {
        if !pos.is_finite() || pos < 0. {
            return;
        }
        if let Some((when, previous, false)) = self.sample.replace((now, pos, paused)) {
            let advance = pos - previous;
            // The player supports up to 2×. A seek or a restored start time
            // isn't playback; wait for the clock to advance at the new point.
            if advance > 0. && advance <= (now - when).as_secs_f64() * 2.1 + 0.35 {
                self.played_to = Some(pos);
                self.played_seconds += advance;
            }
        }
    }

    fn position(
        &self,
        now: Instant,
        duration: f64,
        mut checkpoint: Checkpoint,
    ) -> Option<Position> {
        let played = self.played_to?;
        if !duration.is_finite() || duration <= 0. {
            return None;
        }
        // An early end of a truncated stream isn't the end of the video.
        if checkpoint == Checkpoint::Ended && played + 3. < duration {
            checkpoint = Checkpoint::PausedOrLeaving;
        }
        let seconds = if checkpoint == Checkpoint::Ended {
            duration
        } else {
            played.min(duration)
        };
        if let Some((when, previous)) = self.sent {
            if checkpoint == Checkpoint::Playing && now - when < Duration::from_secs(30) {
                return None;
            }
            if (previous.seconds - seconds).abs() < 0.5
                && (previous.checkpoint == checkpoint || checkpoint == Checkpoint::Playing)
            {
                return None;
            }
        } else if checkpoint == Checkpoint::Playing && self.played_seconds < 5. {
            return None;
        }
        Some(Position {
            seconds,
            duration,
            checkpoint,
        })
    }
}

impl Watching {
    fn online_history(&self) -> bool {
        self.file.is_none()
            && !self.card.live
            && self.card.local_source.is_empty()
            && self.card.id.len() == 11
            && valid_id(&self.card.id)
            && matches!(self.card.kind, Kind::Video | Kind::Short)
    }
}

pub(super) struct HistorySync {
    queue: channel::Sender<(String, watch::Receiver<Position>)>,
    current: Option<(u64, watch::Sender<Position>)>,
    worker: JoinHandle<()>,
}

impl HistorySync {
    fn start(app: &App) -> Self {
        let (queue, mut waiting) = channel::channel::<(String, watch::Receiver<Position>)>(32);
        let (api, paths) = (app.api.clone(), app.paths.clone());
        let (tx, ctx, account) = (app.tx.clone(), app.ctx.clone(), app.account_revision);
        let worker = app.rt.spawn(async move {
            while let Some((id, mut updates)) = waiting.recv().await {
                let mut session = None;
                let mut warned = false;
                loop {
                    // A slow connection sees the newest checkpoint for this playback.
                    let point = *updates.borrow_and_update();
                    match send_position(&api, &paths, &id, &mut session, point).await {
                        Ok(()) => warned = false,
                        // The history feed can lag behind an accepted checkpoint.
                        Err(error) if error.is::<HistoryPending>() => {}
                        Err(error) if !warned => {
                            warned = true;
                            let message = format!("Historial de YouTube: {error}");
                            let _ = tx.send(Box::new(move |a| {
                                if a.account_revision == account
                                    && a.settings.sync_history
                                    && !a.settings.pause_history
                                {
                                    a.message(message);
                                }
                            }));
                            ctx.request_repaint();
                        }
                        Err(_) => {}
                    }
                    if updates.changed().await.is_err() {
                        break;
                    }
                }
            }
        });
        Self {
            queue,
            current: None,
            worker,
        }
    }

    fn submit(&mut self, serial: u64, id: &str, point: Position) -> bool {
        if let Some((current, update)) = &self.current
            && *current == serial
        {
            return update.send(point).is_ok();
        }
        let (update, latest) = watch::channel(point);
        if self.queue.try_send((id.to_owned(), latest)).is_err() {
            return false;
        }
        self.current = Some((serial, update));
        true
    }
}

async fn send_position(
    api: &Api,
    paths: &Paths,
    id: &str,
    session: &mut Option<PlaybackHistory>,
    point: Position,
) -> Result<()> {
    let ended = point.checkpoint == Checkpoint::Ended;
    let first = session.is_none();
    let history = match session {
        Some(history) => history,
        None => match api.playback_history(id).await {
            Ok(history) => session.insert(history),
            // Keep the existing completion path for a video whose web player
            // doesn't offer resume tracking. Never use it for a partial watch.
            Err(_) if ended => return api.record_watch(paths, id, point.duration).await,
            Err(error) => return Err(error),
        },
    };
    let last = point.checkpoint != Checkpoint::Playing;
    let result = history.save(api, point.seconds, last).await;
    if last || result.is_err() {
        // A final checkpoint closes this playback; resuming obtains fresh URLs.
        *session = None;
    }
    result?;
    if first || last {
        api.confirm_watch_position(id, point.seconds, point.duration, ended)
            .await?;
    }
    Ok(())
}

impl App {
    pub fn stop_history_sync(&mut self) {
        if let Some(sync) = self.history_sync.take() {
            sync.worker.abort();
        }
        if let Some(w) = &mut self.watch {
            w.progress = PlaybackProgress::default();
        }
    }

    pub(super) fn sync_position(&mut self, checkpoint: Checkpoint) {
        if self.settings.pause_history || !self.settings.sync_history || !self.api.account.web() {
            return;
        }
        let (Some(w), Some(p)) = (&mut self.watch, &self.player) else {
            return;
        };
        if !w.online_history() {
            return;
        }
        let now = Instant::now();
        if p.ready {
            w.progress.observe(now, p.pos, p.paused);
        }
        let Some(point) = w.progress.position(now, p.duration, checkpoint) else {
            return;
        };
        let id = w.card.id.clone();
        if self.history_sync.is_none() {
            self.history_sync = Some(HistorySync::start(self));
        }
        if self
            .history_sync
            .as_mut()
            .is_some_and(|sync| sync.submit(self.serial, &id, point))
        {
            if let Some(w) = &mut self.watch {
                w.progress.sent = Some((now, point));
            }
        } else {
            self.message("El historial de YouTube está ocupado. Se conserva el punto en esta PC.");
        }
    }

    pub(super) fn end_history_playback(&mut self) {
        if let Some(sync) = &mut self.history_sync {
            sync.current = None;
        }
        if let Some(w) = &mut self.watch {
            w.progress = PlaybackProgress::default();
        }
    }

    pub(super) fn finish_history_sync(&mut self) {
        if let Some(HistorySync {
            queue,
            current,
            mut worker,
        }) = self.history_sync.take()
        {
            drop(current);
            drop(queue);
            self.rt.block_on(async {
                if tokio::time::timeout(Duration::from_secs(8), &mut worker)
                    .await
                    .is_err()
                {
                    worker.abort();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoints_follow_actual_playback_and_flush_when_paused() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut progress = PlaybackProgress::default();
        for s in 0..5 {
            progress.observe(at(s), s as f64, false);
            assert!(
                progress
                    .position(at(s), 120., Checkpoint::Playing)
                    .is_none()
            );
        }
        for s in [5, 35] {
            progress.observe(at(s), s as f64, false);
            let point = progress.position(at(s), 120., Checkpoint::Playing).unwrap();
            assert_eq!(point.seconds, s as f64);
            progress.sent = Some((at(s), point));
            assert!(
                progress
                    .position(at(s + 1), 120., Checkpoint::Playing)
                    .is_none()
            );
        }
        progress.observe(at(60), 60., true);
        let halfway = progress
            .position(at(60), 120., Checkpoint::PausedOrLeaving)
            .unwrap();
        assert_eq!(halfway.seconds, 60.);
        assert_eq!(halfway.checkpoint, Checkpoint::PausedOrLeaving);
        progress.sent = Some((at(60), halfway));
        // Paused frames and closing the same paused video don't send it twice.
        assert!(
            progress
                .position(at(95), 120., Checkpoint::PausedOrLeaving)
                .is_none()
        );
    }

    #[test]
    fn restore_seek_and_premature_eof_do_not_invent_playback() {
        let now = Instant::now();
        let at = |s| now + Duration::from_secs(s);
        let mut p = PlaybackProgress::default();
        p.observe(now, 40., true);
        assert!(p.position(now, 100., Checkpoint::PausedOrLeaving).is_none());
        p.observe(at(1), 40., false);
        p.observe(at(2), 41., false);
        p.reset_clock();
        p.observe(at(4), 98., true);
        let partial = p.position(at(4), 100., Checkpoint::Ended).unwrap();
        assert_eq!(partial.checkpoint, Checkpoint::PausedOrLeaving);
        assert_eq!(partial.seconds, 41.);
        p.observe(at(5), 98., false);
        p.observe(at(6), 99., false);
        let end = p.position(at(7), 100., Checkpoint::Ended).unwrap();
        assert_eq!(end.checkpoint, Checkpoint::Ended);
        assert_eq!(end.seconds, 100.);
    }

    #[test]
    fn history_excludes_downloads_local_files_and_livestreams() {
        let mut w = Watching::new(
            Card {
                id: "jNQXAC9IVRw".into(),
                ..Default::default()
            },
            0.,
            &Settings::default(),
            None,
        );
        assert!(w.online_history());
        w.card.kind = Kind::Short;
        assert!(w.online_history());
        w.file = Some("download.mp4".into());
        assert!(!w.online_history());
        w.file = None;
        w.card.local_source = "video.mp4".into();
        assert!(!w.online_history());
        w.card.local_source.clear();
        w.card.live = true;
        assert!(!w.online_history());
    }

    #[tokio::test]
    async fn switching_videos_keeps_the_last_unsent_position_for_each() {
        let (queue, mut waiting) = channel::channel(2);
        let mut sync = HistorySync {
            queue,
            current: None,
            worker: tokio::spawn(async {}),
        };
        let mut p = Position {
            seconds: 5.,
            duration: 120.,
            checkpoint: Checkpoint::Playing,
        };
        assert!(sync.submit(1, "first", p));
        let (id, mut first) = waiting.recv().await.unwrap();
        assert_eq!(id, "first");
        assert_eq!(first.borrow_and_update().seconds, 5.);
        p.seconds = 35.;
        assert!(sync.submit(1, "first", p));
        p.seconds = 60.;
        p.checkpoint = Checkpoint::PausedOrLeaving;
        assert!(sync.submit(1, "first", p));
        p.seconds = 7.;
        assert!(sync.submit(2, "next", p));
        first.changed().await.unwrap();
        assert_eq!(first.borrow_and_update().seconds, 60.);
        assert!(first.changed().await.is_err());
        let (id, next) = waiting.recv().await.unwrap();
        assert_eq!(id, "next");
        assert_eq!(next.borrow().seconds, 7.);
    }
}
