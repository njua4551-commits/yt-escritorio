use super::*;

#[derive(Default)]
pub struct Inbox {
    pub items: Vec<Notice>,
    pub loading: bool,
    pub failed: bool,
    pub unread_only: bool,
    pub area: Option<egui::Rect>,
    last: Option<Instant>,
    initialized: bool,
    recent: std::collections::VecDeque<(String, bool)>,
}

impl Inbox {
    pub fn unread(&self) -> usize {
        self.items.iter().filter(|n| !n.read).count()
    }

    fn accept(&mut self, result: Reply<Vec<Notice>>) -> usize {
        self.loading = false;
        self.last = Some(Instant::now());
        self.failed = result.is_err();
        let Ok(mut items) = result else { return 0 };
        for old in &self.items {
            self.recent.retain(|(key, _)| key != &old.key);
            self.recent.push_front((old.key.clone(), old.read));
        }
        self.recent.truncate(400);
        let mut new = 0;
        for n in &mut items {
            if let Some((_, read)) = self.recent.iter().find(|(key, _)| *key == n.key) {
                n.read |= *read;
            } else if self.initialized && !n.read {
                new += 1;
            }
        }
        self.initialized = true;
        self.items = items;
        new
    }
}

impl App {
    pub fn fetch_notices(&mut self, force: bool) {
        if !self.api.account.web() || self.inbox.loading {
            return;
        }
        if !force && let Some(last) = self.inbox.last {
            let delay = Duration::from_secs(60);
            if let Some(left) = delay.checked_sub(last.elapsed()) {
                self.ctx.request_repaint_after(left);
                return;
            }
        }
        self.inbox.loading = true;
        let revision = self.account_revision;
        let api = self.api.clone();
        self.task(
            async move { api.notifications().await },
            move |a, result| {
                if a.account_revision != revision {
                    return;
                }
                let count = a.inbox.accept(result);
                if count > 0 && a.toast.is_none() {
                    a.message(if count == 1 {
                        "Tenés una notificación nueva".into()
                    } else {
                        format!("Tenés {count} notificaciones nuevas")
                    });
                }
            },
        );
    }
}

#[test]
fn only_new_unread_events_alert_after_recovery() {
    let mut inbox = Inbox::default();
    let item = |key: &str| Notice {
        key: key.into(),
        ..Default::default()
    };
    assert_eq!(inbox.accept(Ok(vec![item("old")])), 0);
    inbox.items[0].read = true;
    assert_eq!(inbox.accept(Err("offline".into())), 0);
    assert!(inbox.failed && inbox.items[0].read);
    assert_eq!(inbox.accept(Ok(vec![item("new"), item("old")])), 1);
    assert_eq!(inbox.unread(), 1);
    assert_eq!(inbox.accept(Ok(vec![item("new"), item("old")])), 0);
    assert_eq!(inbox.accept(Ok(vec![item("new")])), 0);
    assert_eq!(inbox.accept(Ok(vec![item("old"), item("new")])), 0);
    assert_eq!(inbox.unread(), 1);
}
