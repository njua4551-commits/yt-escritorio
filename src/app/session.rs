use super::*;
use crate::account::{OAuth, browser_name};
use tokio::task::AbortHandle;

#[derive(Default)]
pub enum LoginStatus {
    #[default]
    Idle,
    Connecting(&'static str),
    Retrying {
        browser: &'static str,
        error: String,
        at: Instant,
        attempt: usize,
    },
    Failed(String),
}

impl LoginStatus {
    pub fn label(&self, en: bool) -> Option<String> {
        match self {
            Self::Connecting(name) => Some(if en {
                format!("Connecting to {name}…")
            } else {
                format!("Conectando con {name}…")
            }),
            Self::Retrying { browser, .. } => Some(if en {
                format!("Reconnecting to {browser}")
            } else {
                format!("Reconectando con {browser}")
            }),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Login {
    status: LoginStatus,
    task: Option<AbortHandle>,
    generation: u64,
}

impl Login {
    // Aborting the worker alone does not invalidate a result already in the UI queue.
    fn cancel(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.generation += 1;
        self.status = LoginStatus::Idle;
    }
}

impl App {
    pub fn login_status(&self) -> &LoginStatus {
        &self.login.status
    }

    pub fn restoring_home(&self) -> bool {
        !self.api.account.active()
            && !self.settings.browser.is_empty()
            && matches!(
                self.login.status,
                LoginStatus::Connecting(_) | LoginStatus::Retrying { .. }
            )
    }

    pub fn restore_browser(&mut self) {
        if browser_name(&self.settings.browser).is_some() {
            self.start_browser(self.settings.browser.clone(), Some(0));
        }
    }

    pub fn login_browser(&mut self, browser: String) {
        if browser_name(&browser) == browser_name(&self.settings.browser) {
            self.start_browser(self.settings.browser.clone(), None);
        } else {
            self.start_browser(browser, None);
        }
    }

    fn start_browser(&mut self, source: String, attempt: Option<usize>) {
        let Some(browser) = browser_name(&source) else {
            return;
        };
        let paths = self.paths.clone();
        let lang = self.settings.lang.clone();
        self.connect(browser, attempt, async move {
            let account = Account::browser(&paths, &source).await?;
            let api = Api::new(account, &lang)?;
            let home = api.home_page().await?;
            Ok((api, Some(home)))
        });
    }

    fn login_failed(&mut self, error: String, attempt: Option<usize>) {
        if !matches!(self.dialog, Dialog::Session) && attempt.is_none() {
            self.message(&error);
        }
        self.login.status = if !self.api.account.active()
            && let Some(browser) = browser_name(&self.settings.browser)
        {
            const DELAYS: [u64; 4] = [3, 15, 60, 300];
            let attempt = attempt.unwrap_or(0);
            let delay = DELAYS[attempt.min(DELAYS.len() - 1)];
            LoginStatus::Retrying {
                browser,
                error,
                at: Instant::now() + Duration::from_secs(delay),
                attempt: attempt.saturating_add(1),
            }
        } else {
            LoginStatus::Failed(error)
        };
    }

    pub(super) fn retry_browser_when_due(&mut self) {
        if let LoginStatus::Retrying { at, attempt, .. } = self.login.status {
            let wait = at.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                self.start_browser(self.settings.browser.clone(), Some(attempt));
            } else {
                self.ctx.request_repaint_after(wait);
            }
        }
    }

    pub fn login_oauth(&mut self) {
        let (http, id, secret, lang) = (
            self.api.http.clone(),
            self.oauth_id.trim().to_owned(),
            std::mem::take(&mut self.oauth_secret),
            self.settings.lang.clone(),
        );
        self.connect("Google", None, async move {
            Ok((
                Api::new(OAuth::login(&http, id, secret).await?, &lang)?,
                None,
            ))
        });
    }

    fn connect(
        &mut self,
        name: &'static str,
        attempt: Option<usize>,
        request: impl Future<Output = Result<(Api, Option<Page>)>> + Send + 'static,
    ) {
        self.login.cancel();
        self.login.status = LoginStatus::Connecting(name);
        let generation = self.login.generation;
        self.login.task = Some(self.task(request, move |a, result| {
            if a.login.generation != generation {
                return;
            }
            a.login.task = None;
            match result {
                Ok((api, home)) => a.use_session(api, home),
                Err(error) => a.login_failed(error, attempt),
            }
        }));
    }

    fn use_session(&mut self, mut api: Api, home: Option<Page>) {
        self.login.status = LoginStatus::Idle;
        self.stop_history_sync();
        let same_language = api.lang == self.settings.lang;
        if !same_language {
            let Some(localized) = self.feedback(Api::new(api.account.clone(), &self.settings.lang))
            else {
                return;
            };
            api = localized;
        }
        self.remote_subs = api.account.active();
        self.history_view = if api.account.web() {
            HistoryView::YouTube
        } else {
            HistoryView::Local
        };
        let remember = self.settings.browser != api.account.browser_source();
        if remember {
            self.settings.browser = api.account.browser_source().to_owned();
        }
        self.account_revision += 1;
        self.inbox = Default::default();
        self.api = api;
        if let Some((_, task)) = self.prefetch.take() {
            task.abort();
        }
        self.extractor = Extractor::default();
        if matches!(self.dialog, Dialog::Session) {
            self.dialog = Dialog::None;
        }
        if self.route == Route::Home
            && same_language
            && let Some(page) = home
        {
            self.epoch += 1;
            self.chip.clear();
            self.page = page;
            self.page_busy = false;
            self.page_error.clear();
            if self.page.items.is_empty() {
                let api = self.api.clone();
                self.fetch(async move { api.explore().await }, false);
            }
        } else if !matches!(self.route, Route::Watch(_)) || self.watch.is_none() {
            self.reload();
            if self.route == Route::Shorts
                && let Some(w) = &self.watch
            {
                // Keep playing the current Short while the new account's feed loads.
                self.short_ix = 0;
                self.page.items.push(w.card.clone());
            }
        }
        if let Some(w) = &mut self.watch
            && w.file.is_none()
        {
            w.comments = Thread::default();
            w.replies.clear();
            w.expanded.clear();
            w.replying = None;
            if w.posting {
                w.draft = std::mem::take(&mut w.pending_text);
                w.posting = false;
            }
            w.info = WatchInfo::default();
            w.rating_pending = None;
            w.comment_vote = None;
            if !w.started && w.media.is_none() && (w.error.is_empty() || self.api.account.web()) {
                self.resolve(false);
            }
            self.watch_info();
        }
        self.message(if self.api.account.active() {
            "Sesión conectada"
        } else {
            "Sesión cerrada"
        });
        if remember {
            self.persist();
        }
    }

    pub fn logout(&mut self) {
        self.login.cancel();
        if let Some(api) = self.feedback(Api::new(Account::default(), &self.settings.lang)) {
            self.use_session(api, None);
        }
    }
}
