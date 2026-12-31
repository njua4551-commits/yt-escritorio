mod history;
mod library;
#[cfg(any(target_os = "linux", windows))]
mod media;
mod notifications;
mod playback;
mod playlist;
mod session;
mod updates;
use crate::{
    account::Account,
    api::{Api, LibraryFeed},
    data::*,
    db::Db,
    downloads::{Download, Queue},
    extract::{Extractor, Media},
    images::Images,
    player::{Bandwidth, Player},
    ui,
};
use anyhow::Result;
use eframe::egui;
pub use session::LoginStatus;
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
pub use updates::AppUpdates;

type Delivery = Box<dyn FnOnce(&mut App) + Send>;
pub type Reply<T> = std::result::Result<T, String>;
#[derive(Default)]
pub struct Thread {
    pub data: Comments,
    pub busy: bool,
    pub error: String,
    pub retry: Option<(String, bool)>,
}
pub struct Watching {
    pub card: Card,
    pub info: WatchInfo,
    pub dislikes: Option<u64>,
    rating_revision: u64,
    pub rating_pending: Option<(Rating, Instant)>,
    pub comment_vote: Option<(String, Instant)>,
    pub media: Option<Arc<Media>>,
    pub error: String,
    pub info_error: String,
    pub file: Option<String>,
    pub start: f64,
    pub resume_paused: bool,
    pub resume_volume: f64,
    pub unmute_volume: f64,
    pub retried: bool,
    pub started: bool,
    pub finished: bool,
    progress: history::PlaybackProgress,
    pub loading_since: Option<Instant>,
    pub quality: u32,
    pub caption: String,
    pub comments: Thread,
    pub sort: String,
    pub replies: HashMap<String, Thread>,
    pub expanded: HashSet<String>,
    pub draft: String,
    pub replying: Option<Comment>,
    pub focus_reply: bool,
    pub posting: bool,
    pub pending_text: String,
    pub desc: bool,
    pub segments: Vec<(f64, f64)>,
    pub hover: Instant,
    pub last_save: Instant,
    pub sidebar_open: bool,
    pub short_panel: bool,
}
impl Watching {
    fn new(card: Card, start: f64, s: &Settings, file: Option<String>) -> Self {
        Self {
            card,
            start,
            resume_paused: false,
            resume_volume: 100.,
            unmute_volume: 100.,
            quality: s.quality,
            caption: if s.captions {
                s.caption_lang.clone()
            } else {
                String::new()
            },
            file,
            info: Default::default(),
            rating_revision: 0,
            dislikes: None,
            rating_pending: None,
            comment_vote: None,
            media: None,
            error: String::new(),
            info_error: String::new(),
            retried: false,
            started: false,
            finished: false,
            progress: Default::default(),
            loading_since: None,
            comments: Default::default(),
            sort: String::new(),
            replies: Default::default(),
            expanded: Default::default(),
            draft: String::new(),
            replying: None,
            focus_reply: false,
            posting: false,
            pending_text: String::new(),
            desc: false,
            segments: vec![],
            hover: Instant::now(),
            last_save: Instant::now(),
            sidebar_open: false,
            short_panel: false,
        }
    }
}
#[derive(Clone)]
pub enum Dialog {
    None,
    Session,
    Save(Card),
    Download(Card),
    Create,
    Rename(List),
    Delete(List),
    ClearHistory,
    Restore,
    Report(String),
    Voice,
}
pub struct App {
    pub paths: Paths,
    pub db: Db,
    pub settings: Settings,
    pub updates: AppUpdates,
    pub api: Api,
    login: session::Login,
    account_revision: u64,
    pub rt: tokio::runtime::Runtime,
    pub images: Images,
    pub queue: Queue,
    pub extractor: Extractor,
    history_sync: Option<history::HistorySync>,
    resolution: Option<tokio::task::AbortHandle>,
    prefetch: Option<(String, tokio::task::AbortHandle)>,
    pub player: Option<Player>,
    #[cfg(any(target_os = "linux", windows))]
    media_session: Option<media::Session>,
    bandwidth: Bandwidth,
    video_texture: Option<crate::player::VideoTexture>,
    pub ctx: egui::Context,
    tx: mpsc::Sender<Delivery>,
    rx: mpsc::Receiver<Delivery>,
    pub epoch: u64,
    pub serial: u64,
    pub route: Route,
    trail: Vec<Route>,
    pub page: Page,
    pub page_busy: bool,
    pub page_error: String,
    pub chip: String,
    pub filters: Filters,
    pub show_filters: bool,
    pub watch: Option<Watching>,
    pub query: String,
    pub suggestions: Vec<String>,
    pub recent_count: usize,
    pub suggestion_index: Option<usize>,
    pub suggest_at: Option<Instant>,
    pub search_focus: bool,
    pub collapsed: bool,
    pub theatre: bool,
    pub full: bool,
    pub pip: bool,
    pub prev_size: egui::Vec2,
    pub history: Vec<History>,
    pub lists: Vec<List>,
    pub jobs: Vec<Download>,
    pub status_filter: String,
    pub remote_subs: bool,
    pub history_view: HistoryView,
    pub playing_list: Vec<Card>,
    list_context: Option<(String, bool)>,
    pub list_bookmark: Option<playlist::Bookmark>,
    pub finding_bookmark: bool,
    pub sequence: usize,
    pub repeat: bool,
    pub short_ix: usize,
    pub short_move: Instant,
    pub dialog: Dialog,
    pub input: String,
    pub oauth_id: String,
    pub oauth_secret: String,
    pub working: bool,
    pub preset: String,
    pub range: bool,
    pub from: String,
    pub to: String,
    pub reasons: Vec<(String, String)>,
    pub reason: String,
    pub toast: Option<(String, Instant)>,
    pub inbox: notifications::Inbox,
    pub logo: [egui::TextureHandle; 2],
    pub needs_scroll: bool,
    jobs_at: Instant,
}
impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: Paths,
        db: Db,
        rt: tokio::runtime::Runtime,
    ) -> Result<Self> {
        let mut settings = db.settings()?;
        if settings.folder.as_os_str().is_empty() {
            settings.folder = paths.downloads.clone();
        }
        let ctx = cc.egui_ctx.clone();
        let logo = ui::style::setup(&ctx, &settings)?;
        let api = Api::new(Account::default(), &settings.lang)?;
        let images = Images::new(paths.cache.clone(), api.http.clone(), rt.handle().clone());
        let queue = Queue::new(paths.clone(), ctx.clone(), &rt)?;
        let (tx, rx) = mpsc::channel();
        let mut a = Self {
            paths,
            db,
            settings,
            updates: Default::default(),
            api,
            login: Default::default(),
            account_revision: 0,
            rt,
            images,
            queue,
            extractor: Default::default(),
            history_sync: None,
            resolution: None,
            prefetch: None,
            player: None,
            #[cfg(any(target_os = "linux", windows))]
            media_session: None,
            bandwidth: Bandwidth::default(),
            video_texture: None,
            ctx,
            tx,
            rx,
            epoch: 0,
            serial: 0,
            route: Route::Home,
            trail: vec![],
            page: Default::default(),
            page_busy: false,
            page_error: String::new(),
            chip: String::new(),
            filters: Default::default(),
            show_filters: false,
            watch: None,
            query: String::new(),
            suggestions: vec![],
            recent_count: 0,
            suggestion_index: None,
            suggest_at: None,
            search_focus: false,
            collapsed: true,
            theatre: false,
            full: false,
            pip: false,
            prev_size: egui::vec2(1280., 800.),
            history: vec![],
            lists: vec![],
            jobs: vec![],
            status_filter: String::new(),
            remote_subs: false,
            history_view: HistoryView::Local,
            playing_list: vec![],
            list_context: None,
            list_bookmark: None,
            finding_bookmark: false,
            sequence: 0,
            repeat: false,
            short_ix: 0,
            short_move: Instant::now(),
            dialog: Dialog::None,
            input: String::new(),
            oauth_id: String::new(),
            oauth_secret: String::new(),
            working: false,
            preset: "1080p".into(),
            range: false,
            from: "0:00".into(),
            to: String::new(),
            reasons: vec![],
            reason: String::new(),
            toast: None,
            inbox: Default::default(),
            logo,
            needs_scroll: false,
            jobs_at: Instant::now(),
        };
        a.restore_browser();
        a.reload();
        a.refresh_jobs();
        if a.settings.update {
            a.update_tool(false);
        }
        a.check_app(false);
        Ok(a)
    }
    pub fn task<T, F, C>(&self, future: F, done: C) -> tokio::task::AbortHandle
    where
        T: Send + 'static,
        F: Future<Output = Result<T>> + Send + 'static,
        C: FnOnce(&mut App, Reply<T>) + Send + 'static,
    {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt
            .spawn(async move {
                let r = future.await.map_err(|e| format!("{e:#}"));
                let _ = tx.send(Box::new(move |a| done(a, r)));
                ctx.request_repaint();
            })
            .abort_handle()
    }
    pub fn message(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }
    pub fn feedback<T>(&mut self, r: Result<T>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.message(format!("{e:#}"));
                None
            }
        }
    }
    pub fn persist(&mut self) {
        let r = self.db.save_settings(&self.settings);
        self.feedback(r);
        self.queue.refresh();
    }
    pub fn navigate(&mut self, r: Route) {
        if self.route != r {
            self.trail.push(self.route.clone());
            if self.trail.len() > 80 {
                self.trail.remove(0);
            }
        }
        self.enter(r);
    }
    pub fn back(&mut self) {
        if self.pip {
            self.toggle_pip();
        } else if self.full {
            self.fullscreen();
        } else if let Some(r) = self.trail.pop() {
            self.enter(r);
        }
    }
    fn enter(&mut self, r: Route) {
        if self.settings.music
            && let (Route::Watch(id), Some(w)) = (&r, &self.watch)
            && *id == w.card.id
        {
            self.route = r;
            self.dialog = Dialog::None;
            self.search_focus = false;
            return;
        }
        if !self.settings.music || matches!(r, Route::Watch(_) | Route::Shorts) {
            self.stop_video();
        }
        self.route = r;
        self.chip.clear();
        self.search_focus = false;
        self.suggestions.clear();
        self.suggest_at = None;
        self.dialog = Dialog::None;
        self.needs_scroll = true;
        self.reload();
    }
    pub fn reload(&mut self) {
        self.epoch += 1;
        self.page = Page::default();
        self.finding_bookmark = false;
        let saved = self.db.bookmark(&self.route);
        self.list_bookmark = self.feedback(saved).flatten();
        self.page_error.clear();
        self.page_busy = false;
        match self.db.history(false) {
            Ok(h) => self.history = h,
            Err(e) => self.message(e.to_string()),
        }
        match self.db.lists() {
            Ok(l) => self.lists = l,
            Err(e) => self.message(e.to_string()),
        }
        let api = self.api.clone();
        let route = self.route.clone();
        match &route {
            Route::Home if self.restoring_home() => return,
            Route::Watch(id) => {
                let card = self.db.card(id).ok().flatten().unwrap_or_else(|| Card {
                    id: id.clone(),
                    ..Default::default()
                });
                self.start_video(card, None);
                return;
            }
            Route::History if self.history_view != HistoryView::YouTube => {
                self.page.items = self
                    .history
                    .iter()
                    .filter(|h| {
                        self.history_view == HistoryView::Local
                            || (h.pos > 2. && h.pos < h.duration - 2.)
                    })
                    .map(|h| h.card.clone())
                    .collect();
                return;
            }
            Route::List(id) => {
                match self.db.list(*id) {
                    Ok(items) => self.page.items = items,
                    Err(e) => self.page_error = e.to_string(),
                };
                return;
            }
            Route::Downloads => {
                self.status_filter.clear();
                self.refresh_jobs();
                return;
            }
            Route::Lists if !api.account.active() => return,
            Route::Settings => return,
            Route::Search(q, f) => {
                self.query = q.clone();
                self.filters = f.clone();
            }
            _ => {}
        }
        let remote = self.remote_subs && api.account.active();
        let channels = if route == Route::Subscriptions && !remote {
            match self.db.channels() {
                Ok(v) => v,
                Err(e) => {
                    self.page_error = e.to_string();
                    return;
                }
            }
        } else {
            vec![]
        };
        self.fetch(
            async move {
                if let Some(feed) = LibraryFeed::for_route(&route, remote) {
                    return api.library_page(feed, "").await;
                }
                match route {
                    Route::Home => api.home().await,
                    Route::Search(q, f) => api.search(&q, &f).await,
                    Route::Shorts => api.shorts().await,
                    Route::Channel(id, tab) => api.channel(&id, &tab).await,
                    Route::Subscriptions => api.local_subs(channels).await,
                    Route::History => api.watch_history().await,
                    _ => Ok(Page::default()),
                }
            },
            false,
        );
    }
    pub fn fetch(&mut self, f: impl Future<Output = Result<Page>> + Send + 'static, append: bool) {
        let epoch = self.epoch;
        self.page_busy = true;
        self.page_error.clear();
        self.task(f, move |a, r| {
            if a.epoch != epoch {
                return;
            }
            a.page_busy = false;
            match r {
                Ok(mut p) => {
                    if a.route == Route::Shorts {
                        p.items.retain(|c| c.kind == Kind::Short);
                    }
                    // A direct Shorts link starts playing before the feed arrives.
                    if append || (a.route == Route::Shorts && !a.page.items.is_empty()) {
                        let mut ids: HashSet<_> = a
                            .page
                            .items
                            .iter()
                            .map(|c| (c.kind, c.id.clone()))
                            .collect();
                        a.page.items.extend(
                            p.items
                                .into_iter()
                                .filter(|c| ids.insert((c.kind, c.id.clone()))),
                        );
                        a.page.next_path = p.next_path;
                        a.page.next = if a.page.next == p.next {
                            String::new()
                        } else {
                            p.next
                        };
                    } else {
                        a.page = p;
                    }
                    if a.route == Route::Shorts
                        && a.watch.is_none()
                        && let Some(c) = a.page.items.first().cloned()
                    {
                        a.short_ix = 0;
                        a.start_video(c, None);
                    }
                }
                Err(e) => {
                    a.finding_bookmark = false;
                    a.page_error = e;
                }
            }
            if a.finding_bookmark {
                a.continue_list();
            }
        });
    }
    pub fn more(&mut self) {
        if self.page_busy || self.page.next.is_empty() {
            return;
        }
        let path = self.page.next_path.clone();
        let (api, t) = (self.api.clone(), self.page.next.clone());
        let route = self.route.clone();
        let remote = self.remote_subs && api.account.active();
        self.fetch(
            async move {
                if let Some(feed) = LibraryFeed::for_route(&route, remote) {
                    api.library_page(feed, &t).await
                } else {
                    api.more(&path, &t).await
                }
            },
            true,
        );
    }
    pub fn category(&mut self, name: &str, token: &str) {
        self.epoch += 1;
        self.chip = name.into();
        let api = self.api.clone();
        let value = name.to_string();
        let token = token.to_string();
        if name.is_empty() {
            self.reload();
            return;
        }
        let chips = self.page.chips.clone();
        self.page.items.clear();
        self.page.next.clear();
        self.fetch(
            async move {
                let mut p = if token.is_empty() {
                    api.search(&value, &Filters::default()).await?
                } else {
                    api.more("browse", &token).await?
                };
                p.chips = chips;
                Ok(p)
            },
            false,
        );
    }
    pub fn search(&mut self, q: String) {
        let q = q.trim().to_owned();
        if q.is_empty() {
            return;
        }
        self.search_focus = false;
        self.ctx
            .memory_mut(|m| m.surrender_focus(egui::Id::new("search")));
        if let Some(card) = ui::video_link(&q) {
            self.open(card);
            return;
        }
        let r = self.db.search(&q);
        self.feedback(r);
        self.navigate(Route::Search(q, self.filters.clone()));
    }
    pub fn open(&mut self, c: Card) {
        match c.kind {
            Kind::Channel => self.navigate(Route::Channel(c.id, "videos".into())),
            Kind::Playlist => self.navigate(Route::RemoteList {
                id: c.id,
                title: c.title,
            }),
            Kind::Video => self.open_video(c, None),
            Kind::Short => {
                self.navigate(Route::Shorts);
                self.short_ix = 0;
                self.page.items.push(c.clone());
                self.start_video(c, None);
            }
        }
    }
    pub fn refresh_jobs(&mut self) {
        match crate::downloads::rows(&self.db) {
            Ok(v) => {
                if self.route == Route::Downloads {
                    self.page_error.clear();
                }
                let mut notices = Vec::new();
                for old in self
                    .jobs
                    .iter()
                    .filter(|j| matches!(j.state.as_str(), "queued" | "running"))
                {
                    if let Some(j) = v.iter().find(|j| j.id == old.id) {
                        let kind = if j.start.is_some() {
                            "Fragmento"
                        } else {
                            "Archivo"
                        };
                        match j.state.as_str() {
                            "done" => notices.push(format!("{kind} guardado · {}", j.card.title)),
                            "error" => notices.push(format!(
                                "Falló la descarga de {} · {}",
                                j.card.title,
                                j.error.chars().take(160).collect::<String>()
                            )),
                            _ => (),
                        }
                    }
                }
                if !notices.is_empty() {
                    self.message(notices.join("\n"));
                }
                self.jobs = v;
            }
            Err(e) if self.route == Route::Downloads => self.page_error = e.to_string(),
            Err(_) => (),
        }
        self.jobs_at = Instant::now();
    }
    fn tick(&mut self, frame: &mut eframe::Frame) {
        while let Ok(f) = self.rx.try_recv() {
            f(self);
        }
        self.retry_browser_when_due();
        self.fetch_notices(false);
        self.schedule_update();
        self.images.tick(&self.ctx);
        if self
            .suggest_at
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(230))
        {
            self.suggest_at = None;
            let q = self.query.clone();
            if !q.is_empty() {
                let api = self.api.clone();
                let key = q.clone();
                self.task(async move { api.suggest(&q).await }, move |a, r| {
                    if a.query == key
                        && a.search_focus
                        && let Ok(v) = r
                    {
                        for s in v {
                            if !a.suggestions.contains(&s) {
                                a.suggestions.push(s);
                            }
                        }
                    }
                });
            }
        }
        if self.suggest_at.is_some() {
            self.ctx.request_repaint_after(Duration::from_millis(240));
        }
        if self
            .jobs
            .iter()
            .any(|d| matches!(d.state.as_str(), "queued" | "running"))
        {
            if self.jobs_at.elapsed() > Duration::from_millis(120) {
                self.refresh_jobs();
            }
            self.ctx.request_repaint_after(Duration::from_millis(150));
        }
        self.tick_video(frame);
        #[cfg(any(target_os = "linux", windows))]
        if self
            .watch
            .as_ref()
            .is_none_or(|w| w.finished || !w.error.is_empty())
        {
            self.media_session = None;
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(7))
        {
            self.toast = None;
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        crate::diag::stage(crate::diag::Stage::Tick);
        self.tick(frame);
        crate::diag::stage(crate::diag::Stage::Draw);
        ui::draw(self, ctx);
        self.images.release_unused(ctx);
        crate::diag::end(self.player.as_ref().is_some_and(|p| p.ready && !p.paused));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stop_video();
        self.finish_history_sync();
    }
}
