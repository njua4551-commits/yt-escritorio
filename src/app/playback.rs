use super::history::Checkpoint;
use super::*;
use crate::extract::sponsors;
use crate::player::VideoQuality;
use eframe::egui::ViewportCommand as V;
use rusqlite::params;
impl App {
    pub fn open_video(&mut self, c: Card, file: Option<String>) {
        self.open_track(c, file, None);
    }
    pub(super) fn open_track(&mut self, c: Card, file: Option<String>, position: Option<f64>) {
        self.trail.push(self.route.clone());
        self.route = Route::Watch(c.id.clone());
        self.epoch += 1;
        self.dialog = Dialog::None;
        self.search_focus = false;
        self.needs_scroll = true;
        self.page_error.clear();
        self.finding_bookmark = false;
        self.start_track(c, file, position);
    }
    pub(super) fn start_video(&mut self, c: Card, file: Option<String>) {
        self.start_track(c, file, None);
    }
    fn start_track(&mut self, mut c: Card, file: Option<String>, position: Option<f64>) {
        let matching = self.prefetch.take_if(|(id, _)| id == &c.id);
        if position.is_some() {
            self.finish_track();
        } else {
            self.stop_video();
        }
        self.prefetch = matching;
        if let Some(source) = &file {
            c.local_source = source.clone();
        }
        let file = file.or_else(|| (!c.local_source.is_empty()).then(|| c.local_source.clone()));
        let start = position.unwrap_or_else(|| self.db.progress(&c.id).unwrap_or_default());
        let offline = file.is_some();
        let id = c.id.clone();
        self.watch = Some(Watching::new(c, start, &self.settings, file));
        if offline {
            return;
        }
        self.resolve(false);
        self.watch_info();
        let serial = self.serial;
        if self.settings.estimate_dislikes
            && self
                .watch
                .as_ref()
                .is_some_and(|w| !w.card.members_only && w.card.public_video_link(0.).is_some())
        {
            let id = id.clone();
            self.task(
                async move {
                    let v = reqwest::Client::new()
                        .get("https://returnyoutubedislikeapi.com/votes")
                        .header(
                            "User-Agent",
                            concat!("YT-Escritorio/", env!("CARGO_PKG_VERSION")),
                        )
                        .header("Accept", "application/json")
                        .query(&[("videoId", &id)])
                        .timeout(Duration::from_secs(6))
                        .send()
                        .await?
                        .error_for_status()?
                        .json::<serde_json::Value>()
                        .await?;
                    Ok(v["dislikes"]
                        .as_u64()
                        .filter(|_| v["id"] == id && v["deleted"] != true))
                },
                move |a, r| {
                    if a.serial == serial
                        && let Some(w) = &mut a.watch
                    {
                        w.dislikes = r.ok().flatten();
                    }
                },
            );
        }
        if self.settings.sponsor {
            let (http, cats) = (self.api.http.clone(), self.settings.categories.clone());
            self.task(
                async move { sponsors(&http, &id, &cats).await },
                move |a, r| {
                    if a.serial == serial {
                        match r {
                            Ok(v) => {
                                if let Some(w) = &mut a.watch {
                                    w.segments = v;
                                }
                            }
                            Err(e) => a.message(e),
                        }
                    }
                },
            );
        }
    }
    pub fn watch_info(&mut self) {
        let Some(w) = &mut self.watch else { return };
        w.info_error.clear();
        let rating_revision = w.rating_revision;
        let account = self.account_revision;
        let (id, api, serial) = (w.card.id.clone(), self.api.clone(), self.serial);
        self.task(async move { api.watch(&id).await }, move |a, r| {
            if a.serial != serial || a.account_revision != account {
                return;
            }
            let Some(w) = &mut a.watch else { return };
            match r {
                Ok(mut info) => {
                    if w.rating_revision != rating_revision {
                        info.rating = w.info.rating;
                        info.rating_error.clone_from(&w.info.rating_error);
                    }
                    w.info = info;
                    if !w.info.comments.is_empty() {
                        let t = w.info.comments.clone();
                        a.load_comments(t, None, false);
                    }
                }
                Err(e) => w.info_error = e,
            }
        });
    }
    pub fn resolve(&mut self, force: bool) {
        let Some(w) = &mut self.watch else { return };
        if let Some(previous) = self.resolution.take() {
            previous.abort();
        }
        if force && let Some((_, preload)) = self.prefetch.take() {
            preload.abort();
        }
        w.error.clear();
        w.media = None;
        w.started = false;
        let account = self.account_revision;
        let (id, p, b, x, serial) = (
            w.card.id.clone(),
            self.paths.clone(),
            self.api.account.browser_source().to_owned(),
            self.extractor.clone(),
            self.serial,
        );
        self.resolution = Some(self.task(
            async move { x.resolve(&p, &id, &b, force).await },
            move |a, r| {
                if a.serial == serial
                    && a.account_revision == account
                    && let Some(w) = &mut a.watch
                {
                    match r {
                        Ok(m) => {
                            let kind = w.card.kind;
                            let members_only = w.card.members_only;
                            let avatar = w.card.avatar.clone();
                            w.card = m.card.clone();
                            w.card.kind = kind;
                            w.card.members_only |= members_only;
                            w.card.avatar = avatar;
                            w.media = Some(m);
                        }
                        Err(e) => w.error = e,
                    }
                }
            },
        ));
    }
    pub fn stop_video(&mut self) {
        self.finish_track();
        self.list_context = None;
        self.playing_list.clear();
    }
    fn finish_track(&mut self) {
        if let Some(task) = self.resolution.take() {
            task.abort();
        }
        if let Some((_, task)) = self.prefetch.take() {
            task.abort();
        }
        self.sync_position(Checkpoint::PausedOrLeaving);
        self.end_history_playback();
        self.save_position();
        self.serial += 1;
        if let Some(mut p) = self.player.take() {
            p.hide();
        }
        self.watch = None;
    }
    fn save_position(&mut self) {
        self.save_list_position();
        if !self.settings.pause_history
            && let (Some(w), Some(p)) = (&self.watch, &self.player)
            && (p.ready || p.ended)
            && p.pos > 0.
        {
            let r = self.db.record(
                &w.card,
                if p.ended { p.duration } else { p.pos },
                p.duration,
            );
            self.feedback(r);
        }
    }
    pub(super) fn tick_video(&mut self, frame: &mut eframe::Frame) {
        let Some(w) = &mut self.watch else { return };
        // The window can be smaller than the display even when maximized.
        let screen_height = self.ctx.input(|i| {
            let size = i
                .viewport()
                .monitor_size
                .unwrap_or_else(|| i.screen_rect().size());
            (size.y * i.pixels_per_point()).round() as u32
        });
        crate::diag::stage(crate::diag::Stage::Player);
        if !w.started && w.error.is_empty() && (w.media.is_some() || w.file.is_some()) {
            let result = (|| -> Result<()> {
                if self.player.is_none() {
                    self.player = Some(Player::new(
                        frame,
                        self.ctx.clone(),
                        &mut self.video_texture,
                        self.settings.music,
                    )?);
                }
                if let Some(p) = &mut self.player {
                    p.set_resume(w.resume_volume, w.resume_paused)?;
                    if let Some(f) = &w.file {
                        p.offline(f, w.start, &self.settings)?;
                    } else if let Some(m) = &w.media {
                        let quality = if w.quality == 0 {
                            VideoQuality::Auto {
                                screen_height,
                                confirmed_kbps: self.bandwidth.confirmed_kbps(Instant::now()),
                            }
                        } else {
                            VideoQuality::Fixed(w.quality)
                        };
                        p.stream(m, quality, w.start, &self.settings, &w.caption)?;
                    }
                }
                Ok(())
            })();
            match result {
                Ok(()) => {
                    w.started = true;
                    w.finished = false;
                    w.loading_since = Some(Instant::now());
                    w.hover = Instant::now();
                }
                Err(e) => {
                    w.error = format!("{e:#}");
                    self.player = None;
                    return;
                }
            }
        }
        let Some(p) = &mut self.player else { return };
        let was_paused = p.paused;
        let clock_reset = p.tick();
        if clock_reset {
            w.progress.reset_clock();
        }
        if (p.forbidden || (w.card.live && p.error.is_some())) && w.file.is_none() && !w.retried {
            w.retried = true;
            w.start = if w.card.live { 0. } else { p.pos };
            w.resume_volume = p.volume;
            w.resume_paused = p.paused;
            self.sync_position(Checkpoint::PausedOrLeaving);
            self.player = None;
            self.resolve(true);
            return;
        }
        if p.error.is_none()
            && w.quality == 0
            && let Some(m) = &w.media
        {
            match p.adapt(
                m,
                screen_height,
                &self.settings,
                &w.caption,
                &mut self.bandwidth,
            ) {
                Ok(true) => {
                    w.start = p.pos;
                    w.resume_volume = p.volume;
                    w.resume_paused = p.paused;
                    w.progress.reset_clock();
                    w.loading_since = Some(Instant::now());
                }
                Err(e) => p.error = Some(format!("{e:#}")),
                Ok(false) => {}
            }
        }
        if let Some(e) = p.error.take() {
            w.error = e;
            w.loading_since = None;
            self.sync_position(Checkpoint::PausedOrLeaving);
            self.player = None;
            return;
        }
        if p.ready {
            w.loading_since = None;
            if self.settings.sponsor
                && let Some(ix) = w
                    .segments
                    .iter()
                    .position(|(a, b)| p.pos >= *a && p.pos < *b)
            {
                let (_, end) = w.segments.remove(ix);
                if let Err(e) = p.seek(end) {
                    w.error = e.to_string();
                }
            }
            let local_due = (p.paused && !was_paused)
                || w.last_save.elapsed() >= Duration::from_secs(5)
                || (clock_reset && self.list_context.is_some() && p.pos > 0.);
            if local_due {
                w.last_save = Instant::now();
            }
            let checkpoint = if p.paused {
                Checkpoint::PausedOrLeaving
            } else {
                Checkpoint::Playing
            };
            self.sync_position(checkpoint);
            if local_due {
                self.save_position();
            }
        } else if p.ended {
            w.finished = true;
            w.loading_since = None;
            self.sync_position(Checkpoint::Ended);
            self.end_history_playback();
            self.save_position();
            self.player = None;
            if self.route == Route::Shorts {
                self.short_step(1);
            } else if !self.playing_list.is_empty() {
                self.next_in_list();
            } else if let Some(c) = self.upcoming().cloned() {
                self.open(c);
            }
            self.ctx.request_repaint();
            return;
        } else if w
            .loading_since
            .is_some_and(|t| t.elapsed() > Duration::from_secs(35))
        {
            w.error = "El reproductor no recibió el contenido a tiempo. Podés reintentar.".into();
            w.loading_since = None;
            self.player = None;
            return;
        }
        if self
            .player
            .as_ref()
            .is_some_and(|p| p.ready && !p.paused && p.pos > 0.)
        {
            self.preload_next();
        }
        #[cfg(any(target_os = "linux", windows))]
        self.sync_media_session(frame, clock_reset);
        self.ctx.request_repaint_after(Duration::from_millis(
            if self.settings.music || self.player.as_ref().is_some_and(|p| p.paused) {
                950
            } else {
                150
            },
        ));
    }
    pub fn control(&mut self, f: impl FnOnce(&mut Player) -> Result<()>) {
        if let Some(p) = &mut self.player {
            let r = f(p);
            self.feedback(r);
        }
    }
    pub fn quality(&mut self, q: u32) {
        if let Some(w) = &mut self.watch {
            w.quality = q;
            self.reload_stream();
        }
    }
    pub fn audio_language_changed(&mut self, previous: &str) {
        if let Some(media) = self.watch.as_ref().and_then(|w| w.media.as_ref()) {
            let track = |lang: &str| media.audio_track(lang).ok().map(|f| &f.url);
            if track(previous) != track(&self.settings.audio_language) {
                self.reload_stream();
            }
        }
    }
    pub fn return_to_live(&mut self) {
        if let Some(w) = &mut self.watch
            && w.card.live
            && w.file.is_none()
        {
            if let Some(p) = &self.player {
                w.resume_volume = p.volume;
            }
            w.start = 0.;
            w.resume_paused = false;
            w.retried = false;
            w.finished = false;
            w.progress.reset_clock();
            self.player = None;
            self.resolve(true);
        }
    }
    fn reload_stream(&mut self) {
        if let (Some(w), Some(p)) = (&mut self.watch, &self.player) {
            if p.ready {
                w.start = p.pos;
                w.resume_volume = p.volume;
                w.resume_paused = p.paused;
            }
            w.progress.reset_clock();
            w.started = false;
        }
    }
    pub fn music_mode(&mut self) {
        let on = !self.settings.music;
        if self.pip {
            self.toggle_pip();
        }
        self.sync_position(Checkpoint::PausedOrLeaving);
        self.save_position();
        if let Some(w) = &mut self.watch {
            if let Some(p) = &mut self.player {
                if p.ready {
                    w.start = p.pos;
                }
                w.resume_volume = p.volume;
                w.resume_paused = p.paused;
                p.hide();
            }
            self.player = None;
            w.started = false;
            w.finished = false;
            w.error.clear();
        }
        self.settings.music = on;
        self.persist();
        self.ctx.request_repaint();
    }
    pub fn fullscreen(&mut self) {
        if self.pip {
            self.toggle_pip();
        }
        self.full = !self.full;
        self.ctx.send_viewport_cmd(V::Fullscreen(self.full));
    }
    pub fn toggle_pip(&mut self) {
        if self.full {
            self.full = false;
            self.ctx.send_viewport_cmd(V::Fullscreen(false));
        }
        self.pip = !self.pip;
        if self.pip {
            self.prev_size = self.ctx.input(|i| i.screen_rect().size());
        }
        let size = if self.pip {
            egui::vec2(440., 248.)
        } else {
            self.prev_size
        };
        self.ctx.send_viewport_cmd(V::MinInnerSize(if self.pip {
            egui::vec2(240., 135.)
        } else {
            egui::vec2(640., 420.)
        }));
        self.ctx.send_viewport_cmd(V::InnerSize(size));
        self.ctx.send_viewport_cmd(V::WindowLevel(if self.pip {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }
    pub fn short_step(&mut self, dir: isize) {
        let Some(ix) = self.short_ix.checked_add_signed(dir) else {
            return;
        };
        if let Some(c) = self.page.items.get(ix).cloned() {
            self.short_ix = ix;
            self.short_move = Instant::now();
            self.start_video(c, None);
        }
        if ix + 2 >= self.page.items.len() {
            self.more();
        }
    }
    pub(super) fn upcoming(&self) -> Option<&Card> {
        if !self.settings.autoplay && self.route != Route::Shorts && self.playing_list.is_empty() {
            return None;
        }
        self.next_track()
    }

    pub fn next_track(&self) -> Option<&Card> {
        if self.route == Route::Shorts {
            self.page.items.get(self.short_ix + 1)
        } else if !self.playing_list.is_empty() {
            self.playing_list.get(self.next_list_index()?)
        } else {
            let w = self.watch.as_ref()?;
            w.info
                .related
                .items
                .iter()
                .find(|c| c.kind == Kind::Video && c.id != w.card.id)
        }
    }

    pub fn skip_next(&mut self) {
        if self.route == Route::Shorts {
            self.short_step(1);
        } else if !self.playing_list.is_empty() {
            self.next_in_list();
        } else if let Some(c) = self.next_track().cloned() {
            self.open(c);
        }
    }
    fn preload_next(&mut self) {
        let next = self
            .upcoming()
            .filter(|c| c.local_source.is_empty())
            .map(|c| c.id.as_str());
        if next == self.prefetch.as_ref().map(|(id, _)| id.as_str()) {
            return;
        }
        let next = next.map(str::to_owned);
        if let Some((_, previous)) = self.prefetch.take() {
            previous.abort();
        }
        if let Some(id) = next {
            let (p, b, x) = (
                self.paths.clone(),
                self.api.account.browser_source().to_owned(),
                self.extractor.clone(),
            );
            let key = id.clone();
            let task = self.rt.spawn(async move {
                let _ = x.resolve(&p, &id, &b, false).await;
            });
            self.prefetch = Some((key, task.abort_handle()));
        }
    }
    pub(super) fn next_list_index(&self) -> Option<usize> {
        let n = self.sequence + 1;
        if n < self.playing_list.len() {
            Some(n)
        } else {
            (self.repeat && !self.playing_list.is_empty()).then_some(0)
        }
    }
    pub(super) fn next_in_list(&mut self) {
        if let Some(n) = self.next_list_index() {
            self.step_list(n);
        }
    }
    pub fn load_comments(&mut self, token: String, parent: Option<String>, append: bool) {
        let Some(w) = &mut self.watch else { return };
        let thread = if let Some(k) = &parent {
            w.replies.entry(k.clone()).or_default()
        } else {
            &mut w.comments
        };
        if thread.busy {
            return;
        }
        thread.busy = true;
        thread.error.clear();
        thread.retry = None;
        let account = self.account_revision;
        let (api, serial) = (self.api.clone(), self.serial);
        let requested = token.clone();
        self.task(
            async move { api.comments(&requested).await },
            move |a, r| {
                if serial != a.serial || account != a.account_revision {
                    return;
                }
                let Some(w) = &mut a.watch else { return };
                let top = parent.is_none();
                let t = if let Some(k) = parent {
                    w.replies.entry(k).or_default()
                } else {
                    &mut w.comments
                };
                t.busy = false;
                match r {
                    Ok(mut v) => {
                        if append {
                            let mut seen: HashSet<_> =
                                t.data.items.iter().map(|c| c.id.clone()).collect();
                            t.data
                                .items
                                .extend(v.items.into_iter().filter(|c| seen.insert(c.id.clone())));
                            t.data.next = if v.next == token {
                                String::new()
                            } else {
                                v.next
                            };
                        } else {
                            if v.sorts.is_empty() {
                                v.sorts = t.data.sorts.clone();
                            }
                            if v.post.is_none() {
                                v.post = t.data.post.clone();
                            }
                            t.data = v;
                        }
                        if top
                            && !append
                            && let Ok(data) = serde_json::to_string(&t.data)
                        {
                            let _ = a.db.0.execute(
                                "INSERT OR REPLACE INTO comments_cache VALUES (?,?,?,unixepoch())",
                                params![w.card.id, w.sort, data],
                            );
                        }
                    }
                    Err(e) => {
                        t.error = e;
                        t.retry = Some((token, append));
                        if top
                            && t.data.items.is_empty()
                            && let Ok(s) = a.db.0.query_row(
                                "SELECT data FROM comments_cache WHERE video_id=? AND sort=?",
                                params![w.card.id, w.sort],
                                |r| r.get::<_, String>(0),
                            )
                            && let Ok(c) = serde_json::from_str(&s)
                        {
                            t.data = c;
                        }
                    }
                }
            },
        );
    }
    pub fn post_comment(&mut self) {
        if !self.api.account.active() {
            self.dialog = Dialog::Session;
            return;
        }
        let Some(w) = &mut self.watch else { return };
        if w.posting || w.draft.trim().is_empty() {
            return;
        }
        w.posting = true;
        let msg = std::mem::take(&mut w.draft);
        w.pending_text = msg.clone();
        let parent = w.replying.as_ref().map(|c| c.id.clone());
        let action = if let Some(c) = &w.replying {
            c.reply.clone()
        } else {
            w.comments.data.post.clone()
        };
        let (api, vid, serial) = (self.api.clone(), w.card.id.clone(), self.serial);
        let account = self.account_revision;
        self.task(
            async move { api.comment(&vid, parent.as_deref(), action, &msg).await },
            move |a, r| {
                if serial != a.serial || account != a.account_revision {
                    return;
                }
                let Some(w) = &mut a.watch else { return };
                w.posting = false;
                let msg = std::mem::take(&mut w.pending_text);
                match r {
                    Ok(()) => {
                        if let Some(c) = w.replying.take() {
                            w.expanded.insert(c.id.clone());
                            if !c.replies.is_empty() {
                                a.load_comments(c.replies, Some(c.id), false);
                            } else {
                                a.watch_info();
                            }
                        } else {
                            let token = w.info.comments.clone();
                            if !token.is_empty() {
                                a.load_comments(token, None, false);
                            }
                        }
                        a.message("Comentario publicado");
                    }
                    Err(e) => {
                        w.draft = msg;
                        a.message(e);
                    }
                }
            },
        );
    }
}
