use super::*;
use crate::updates;
use semver::Version;
use std::sync::atomic::{AtomicU8, Ordering};

pub struct AppUpdates {
    next: Instant,
    progress: Arc<AtomicU8>,
    pub busy: bool,
    pub checked: bool,
    pub ready: Option<Version>,
    pub error: Option<String>,
    #[cfg(target_os = "android")]
    pub later: Option<Version>,
}

impl Default for AppUpdates {
    fn default() -> Self {
        Self {
            next: Instant::now(),
            progress: Default::default(),
            busy: false,
            checked: false,
            ready: None,
            error: None,
            #[cfg(target_os = "android")]
            later: None,
        }
    }
}

impl AppUpdates {
    pub fn progress(&self) -> u8 {
        self.progress.load(Ordering::Relaxed)
    }
}

impl App {
    pub(super) fn schedule_update(&mut self) {
        if self.settings.update_app && !self.updates.busy {
            let wait = self.updates.next.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                self.check_app(false);
            } else {
                self.ctx.request_repaint_after(wait);
            }
        }
    }

    pub fn check_app(&mut self, explicit: bool) {
        if self.updates.busy {
            return;
        }
        self.updates.busy = true;
        self.updates.error = None;
        self.updates.progress.store(0, Ordering::Relaxed);
        self.task(
            updates::check(
                self.paths.clone(),
                self.api.http.clone(),
                if explicit {
                    updates::Check::Manual
                } else if self.settings.update_app {
                    updates::Check::Automatic
                } else {
                    updates::Check::Cached
                },
                self.updates.progress.clone(),
            ),
            |a, result| {
                a.updates.busy = false;
                match result {
                    Ok(checked) => {
                        a.updates.next = Instant::now() + checked.next;
                        a.updates.checked = !checked.next.is_zero();
                        #[cfg(not(target_os = "android"))]
                        if let Some(v) = &checked.ready
                            && checked.ready != a.updates.ready
                        {
                            a.message(format!(
                                "YT Escritorio {v} se abrirá la próxima vez que inicies la app."
                            ));
                        }
                        a.updates.ready = checked.ready;
                    }
                    Err(e) => {
                        a.updates.next = Instant::now() + updates::RETRY;
                        a.updates.error = Some(e);
                    }
                }
            },
        );
    }

    #[cfg(target_os = "android")]
    pub fn install_app(&mut self) {
        if self.updates.busy {
            return;
        }
        self.updates.busy = true;
        self.task(
            async {
                Ok(
                    tokio::task::spawn_blocking(|| crate::android::call("installUpdate", ""))
                        .await??,
                )
            },
            |a, result| {
                a.updates.busy = false;
                if let Err(e) = result {
                    a.message(&e);
                    a.updates.error = Some(e);
                }
            },
        );
    }
}
