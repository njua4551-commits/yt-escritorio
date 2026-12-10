use super::*;
use tokio::{sync::mpsc as channel, task::JoinHandle};

pub(super) struct HistorySync {
    videos: channel::Sender<String>,
    worker: JoinHandle<()>,
}

impl Drop for HistorySync {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

impl Watching {
    pub(super) fn finished_online_id(&self) -> Option<&str> {
        (self.finished
            && self.played
            && self.file.is_none()
            && !self.card.live
            && matches!(self.card.kind, Kind::Video | Kind::Short)
            && self.card.local_source.is_empty())
        .then_some(self.card.id.as_str())
    }
}

impl App {
    pub fn stop_history_sync(&mut self) {
        self.history_sync = None;
    }

    pub(super) fn sync_finished_video(&mut self, id: String) {
        if self.settings.pause_history || !self.settings.sync_history || !self.api.account.web() {
            return;
        }
        let sync = self.history_sync.get_or_insert_with(|| {
            let (videos, mut pending) = channel::channel::<String>(32);
            let (api, paths) = (self.api.clone(), self.paths.clone());
            let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
            let worker = self.rt.spawn(async move {
                while let Some(id) = pending.recv().await {
                    if let Err(e) = api.record_watch(&paths, &id).await {
                        let message = format!("Historial de YouTube: {e}");
                        let _ = tx.send(Box::new(move |a| a.message(message)));
                        ctx.request_repaint();
                    }
                }
            });
            HistorySync { videos, worker }
        });
        if sync.videos.try_send(id).is_err() {
            self.message(
                "El historial de YouTube está ocupado. La posición se guarda en este equipo.",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_completed_online_playback_can_reach_the_account() {
        let id = "jNQXAC9IVRw";
        let mut w = Watching::new(
            Card {
                id: id.into(),
                ..Default::default()
            },
            0.,
            &Settings::default(),
            None,
        );
        assert_eq!(w.finished_online_id(), None);
        w.finished = true;
        assert_eq!(w.finished_online_id(), None);
        w.finished = false;
        w.played = true;
        assert_eq!(w.finished_online_id(), None);
        w.finished = true;
        assert_eq!(w.finished_online_id(), Some(id));
        w.file = Some("download.mp4".into());
        assert_eq!(w.finished_online_id(), None);
        w.file = None;
        w.card.live = true;
        assert_eq!(w.finished_online_id(), None);
    }
}
