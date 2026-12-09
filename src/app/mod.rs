mod library;
mod playback;
mod updates;
use crate::{
    account::Account,
    api::{Api, LibraryFeed},
    data::*,
    db::Db,
    downloads::{Download, Queue},
    extract::{Extractor, Media},
    images::Images,
    player::Player,
    ui,
};
use anyhow::Result;
use eframe::egui;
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
}
pub struct Watching {
    pub card: Card,
    pub info: WatchInfo,
    pub media: Option<Arc<Media>>,
    pub error: String,
    pub info_error: String,
    pub file: Option<String>,
    pub start: f64,
    pub resume_paused: bool,
    pub resume_volume: f64,
    pub retried: bool,
    pub started: bool,
    pub finished: bool,
    pub loading_since: Option<Instant>,
    pub quality: u32,
    pub caption: String,
    pub comments: Thread,
    pub sort: String,
    pub replies: HashMap<String, Thread>,
    pub expanded: HashSet<String>,
    pub draft: String,
    pub replying: Option<Comment>,
    pub posting: bool,
    pub pending_text: String,
    pub desc: bool,
    pub segments: Vec<(f64, f64)>,
    pub hover: Instant,
    pub last_save: Instant,
    pub short_panel: bool,
}
impl Watching {
    fn new(card: Card, start: f64, s: &Settings, file: Option<String>) -> Self {
        Self {
            card,
            start,
            resume_paused: false,
            resume_volume: 100.,
            quality: s.quality,
            caption: if s.captions {
                s.caption_lang.clone()
            } else {
                String::new()
            },
            file,
            info: Default::default(),
            media: None,
            error: String::new(),
            info_error: String::new(),
            retried: false,
            started: false,
            finished: false,
            loading_since: None,
            comments: Default::default(),
            sort: String::new(),
            replies: Default::default(),
            expanded: Default::default(),
            draft: String::new(),
            replying: None,
            posting: false,
            pending_text: String::new(),
            desc: false,
            segments: vec![],
            hover: Instant::now(),
            last_save: Instant::now(),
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
    pub rt: tokio::runtime::Runtime,
    pub images: Images,
    pub queue: Queue,
    pub extractor: Extractor,
    resolution: Option<tokio::task::AbortHandle>,
    prefetch: Option<(String, tokio::task::AbortHandle)>,
    pub player: Option<Player>,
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
    pub suggest_at: Option<Instant>,
    pub search_focus: bool,
    pub collapsed: bool,
    pub theatre: bool,
    pub full: bool,
    pub pip: bool,
    #[cfg(not(target_os = "android"))]
    pub prev_size: egui::Vec2,
    pub history: Vec<History>,
    pub lists: Vec<List>,
    pub jobs: Vec<Download>,
    pub status_filter: String,
    pub remote_subs: bool,
    pub playing_list: Vec<Card>,
    pub sequence: usize,
    pub repeat: bool,
    pub short_ix: usize,
    pub short_move: Instant,
    pub dialog: Dialog,
    pub input: String,
    #[cfg(not(target_os = "android"))]
    pub oauth_id: String,
    #[cfg(not(target_os = "android"))]
    pub oauth_secret: String,
    #[cfg(target_os = "android")]
    pub google_error: Option<String>,
    pub working: bool,
    pub preset: String,
    pub range: bool,
    pub from: String,
    pub to: String,
    pub reasons: Vec<(String, String)>,
    pub reason: String,
    pub toast: Option<(String, Instant)>,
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
        #[cfg(not(target_os = "android"))]
        let account = Account::default();
        #[cfg(target_os = "android")]
        let (account, google_error) = match crate::account::OAuth::remembered() {
            Ok(Some(account)) => {
                settings.browser.clear();
                (account, None)
            }
            Ok(None) => (Account::default(), None),
            Err(_) => (
                Account::default(),
                Some("No se pudo leer la cuenta guardada. Volvé a conectarla.".into()),
            ),
        };
        let remote_subs = cfg!(target_os = "android") && account.active();
        let api = Api::new(account, &settings.lang)?;
        let images = Images::new(paths.cache.clone(), api.http.clone(), rt.handle().clone());
        let queue = Queue::new(paths.clone(), ctx.clone(), &rt)?;
        let (tx, rx) = mpsc::channel();
        let mut a = Self {
            paths,
            db,
            settings,
            updates: Default::default(),
            api,
            rt,
            images,
            queue,
            extractor: Default::default(),
            resolution: None,
            prefetch: None,
            player: None,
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
            suggest_at: None,
            search_focus: false,
            collapsed: false,
            theatre: false,
            full: false,
            pip: false,
            #[cfg(not(target_os = "android"))]
            prev_size: egui::vec2(1280., 800.),
            history: vec![],
            lists: vec![],
            jobs: vec![],
            status_filter: String::new(),
            remote_subs,
            playing_list: vec![],
            sequence: 0,
            repeat: false,
            short_ix: 0,
            short_move: Instant::now(),
            dialog: Dialog::None,
            input: String::new(),
            #[cfg(not(target_os = "android"))]
            oauth_id: String::new(),
            #[cfg(not(target_os = "android"))]
            oauth_secret: String::new(),
            #[cfg(target_os = "android")]
            google_error,
            working: false,
            preset: "1080p".into(),
            range: false,
            from: "0:00".into(),
            to: String::new(),
            reasons: vec![],
            reason: String::new(),
            toast: None,
            logo,
            needs_scroll: false,
            jobs_at: Instant::now(),
        };
        a.reload();
        if !a.api.account.active() && !a.settings.browser.is_empty() {
            let browser = a.settings.browser.clone();
            a.login_browser(browser);
        }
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
            Route::Watch(id) => {
                let card = self.db.card(id).ok().flatten().unwrap_or_else(|| Card {
                    id: id.clone(),
                    ..Default::default()
                });
                self.start_video(card, None);
                return;
            }
            Route::History => {
                self.page.items = self.history.iter().map(|h| h.card.clone()).collect();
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
                    Route::Notifications => api.notifications().await,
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
                Err(e) => a.page_error = e,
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
        self.playing_list.clear();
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
            Ok(v) => self.jobs = v,
            Err(e) => self.page_error = e.to_string(),
        }
        self.jobs_at = Instant::now();
    }
    fn tick(&mut self, frame: &mut eframe::Frame) {
        #[cfg(target_os = "android")]
        if let Ok(link) = crate::android::call("shared", "")
            && !link.trim().is_empty()
        {
            if link.starts_with("content://") {
                self.task(
                    async move {
                        let name = tokio::task::spawn_blocking({
                            let uri = link.clone();
                            move || crate::android::call("mediaName", &uri)
                        })
                        .await??;
                        Ok(Card::local(link, name))
                    },
                    |a, r| match r {
                        Ok(c) => a.open(c),
                        Err(e) => a.message(e),
                    },
                );
            } else {
                self.search(link);
            }
        }
        while let Ok(f) = self.rx.try_recv() {
            f(self);
        }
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
        if self.route == Route::Downloads && self.jobs_at.elapsed() > Duration::from_millis(450) {
            self.refresh_jobs();
        }
        if self.route == Route::Downloads
            && self
                .jobs
                .iter()
                .any(|d| matches!(d.state.as_str(), "queued" | "running"))
        {
            self.ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.tick_video(frame);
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
        #[cfg(not(target_os = "android"))]
        crate::diag::stage(crate::diag::Stage::Tick);
        self.tick(frame);
        #[cfg(not(target_os = "android"))]
        crate::diag::stage(crate::diag::Stage::Draw);
        ui::draw(self, ctx);
        self.images.release_unused(ctx);
        #[cfg(not(target_os = "android"))]
        crate::diag::end(self.player.as_ref().is_some_and(|p| p.ready && !p.paused));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stop_video();
    }
}
