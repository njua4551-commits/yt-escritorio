use super::*;
use crate::{account::OAuth, resources};
use anyhow::{Context, ensure};
use rusqlite::params;
impl App {
    #[cfg(target_os = "android")]
    pub fn open_browser_library(&self, section: &'static str) {
        self.task(
            async move {
                tokio::task::spawn_blocking(move || crate::android::call("browserLibrary", section))
                    .await?
            },
            |a, result| {
                if let Err(error) = result {
                    a.message(error);
                }
            },
        );
    }

    #[cfg(not(target_os = "android"))]
    pub fn youtube_link(&self) -> Option<String> {
        let w = self.watch.as_ref()?;
        if !matches!(self.route, Route::Watch(_) | Route::Shorts) || w.file.is_some() {
            return None;
        }
        let pos = self
            .player
            .as_ref()
            .filter(|p| p.ready)
            .map_or(w.start, |p| p.pos);
        w.card.public_video_link(pos)
    }

    #[cfg(not(target_os = "android"))]
    pub fn open_in_youtube(&mut self) {
        let Some(link) = self.youtube_link() else {
            return;
        };
        let serial = self.serial;
        let was_paused = self
            .watch
            .as_mut()
            .is_some_and(|w| std::mem::replace(&mut w.resume_paused, true));
        self.dialog = Dialog::None;
        self.task(
            async move {
                tokio::task::spawn_blocking(move || -> Result<()> {
                    webbrowser::open(&link)
                        .context("No se pudo abrir el navegador predeterminado")?;
                    Ok(())
                })
                .await?
            },
            move |a, result| match result {
                Ok(()) if a.serial == serial => a.control(|p| p.pause()),
                Err(e) => {
                    if a.serial == serial
                        && let Some(w) = &mut a.watch
                    {
                        w.resume_paused = was_paused;
                    }
                    a.message(e);
                }
                _ => {}
            },
        );
    }

    pub fn open_local_file(&self) {
        self.task(
            async {
                #[cfg(target_os = "android")]
                let selected = tokio::task::spawn_blocking(|| -> Result<Option<Card>> {
                    let uri = crate::android::call("document", "media")?;
                    if uri.is_empty() {
                        return Ok(None);
                    }
                    let name = crate::android::call("mediaName", &uri)?;
                    Ok(Some(Card::local(uri, name)))
                })
                .await??;
                #[cfg(not(target_os = "android"))]
                let selected = rfd::AsyncFileDialog::new()
                    .add_filter(
                        "Audio y video",
                        &[
                            "mp4", "webm", "mkv", "mov", "m4a", "mp3", "ogg", "opus", "flac", "wav",
                        ],
                    )
                    .pick_file()
                    .await
                    .map(|f| {
                        let path = f.path();
                        Card::local(
                            path.to_string_lossy().into(),
                            path.file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into(),
                        )
                    });
                Ok(selected)
            },
            |a, r| match r {
                Ok(Some(card)) => a.open(card),
                Err(e) => a.message(e),
                Ok(None) => {}
            },
        );
    }
    pub fn update_tool(&self, explicit: bool) {
        let (p, http) = (self.paths.clone(), self.api.http.clone());
        let check = p.tools.join("ultima-actualizacion");
        if !explicit
            && std::fs::metadata(&check)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|t| t < Duration::from_secs(86400))
        {
            return;
        }
        self.task(
            async move {
                let version = resources::update(&p, &http).await?;
                tokio::fs::write(check, &version).await?;
                Ok(version)
            },
            move |a, r| {
                if explicit {
                    a.message(r.unwrap_or_else(|e| e));
                } else if let Err(e) = r {
                    eprintln!("Actualizador: {e}");
                }
            },
        );
    }
    #[cfg(not(target_os = "android"))]
    pub fn provider(&mut self) {
        let (p, h) = (self.paths.clone(), self.api.http.clone());
        self.operation(async move { resources::provider(&p, &h).await });
    }
    pub fn operation(&mut self, f: impl Future<Output = Result<String>> + Send + 'static) {
        if self.working {
            return;
        }
        self.working = true;
        self.task(f, |a, r| {
            a.working = false;
            a.message(r.unwrap_or_else(|e| e));
        });
    }
    pub fn login_browser(&mut self, b: String) {
        if self.working {
            return;
        }
        self.working = true;
        let p = self.paths.clone();
        let name = if cfg!(target_os = "android") {
            "archivo".into()
        } else {
            b.clone()
        };
        self.task(
            async move { Account::browser(&p, &b).await },
            move |a, r| a.session(r, name),
        );
    }
    #[cfg(target_os = "android")]
    pub fn login_google(&mut self) {
        if self.working {
            return;
        }
        self.working = true;
        self.google_error = None;
        let http = self.api.http.clone();
        self.task(async move { OAuth::connect(&http).await }, |a, result| {
            a.working = false;
            match result {
                Ok(Some(account)) => a.session(Ok(account), String::new()),
                Ok(None) => {}
                Err(error) => a.google_error = Some(error),
            }
        });
    }

    #[cfg(not(target_os = "android"))]
    pub fn login_oauth(&mut self) {
        if self.working {
            return;
        }
        self.working = true;
        let (h, id, secret) = (
            self.api.http.clone(),
            self.oauth_id.trim().to_string(),
            std::mem::take(&mut self.oauth_secret),
        );
        self.task(async move { OAuth::login(&h, id, secret).await }, |a, r| {
            a.session(r, String::new())
        });
    }
    fn session(&mut self, r: Reply<Account>, browser: String) {
        self.working = false;
        match r {
            Ok(account) => match Api::new(account, &self.settings.lang) {
                Ok(api) => {
                    #[cfg(target_os = "android")]
                    if let Some(google) = &api.account.oauth {
                        if crate::android::call("googleRemember", &google.account).is_err() {
                            self.google_error =
                                Some("No se pudo guardar la cuenta en este teléfono.".into());
                            return;
                        }
                        if self.api.account.web() {
                            let _ = std::fs::remove_file(self.paths.tools.join("session.txt"));
                        }
                    }
                    self.remote_subs = api.account.active();
                    self.api = api;
                    self.settings.browser = browser;
                    self.persist();
                    if matches!(self.dialog, Dialog::Session) {
                        self.dialog = Dialog::None;
                    }
                    self.reload();
                    self.message("Sesión conectada");
                }
                Err(e) => self.message(e.to_string()),
            },
            Err(e) => self.message(e),
        }
    }
    pub fn logout(&mut self) {
        #[cfg(target_os = "android")]
        let google = self.api.account.oauth.clone();
        self.clear_session();
        #[cfg(target_os = "android")]
        if let Some(grant) = google {
            self.working = true;
            self.task(async move {
                tokio::task::spawn_blocking(move || crate::android::call("googleRevoke", &grant.account)).await?
            }, |a, result| {
                a.working = false;
                if result.is_err() {
                    a.message("La sesión se cerró en este teléfono. Para retirar también el permiso, entrá en tu cuenta de Google → Conexiones.");
                }
            });
        }
    }
    fn clear_session(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.google_error = None;
            let _ = crate::android::call("googleForget", "");
            let _ = std::fs::remove_file(self.paths.tools.join("session.txt"));
        }
        if let Ok(api) = Api::new(Account::default(), &self.settings.lang) {
            self.api = api;
            self.settings.browser.clear();
            self.persist();
            self.remote_subs = false;
            self.reload();
            self.message("Sesión cerrada");
        }
    }
    pub fn rate(&mut self, rating: &str) {
        if !self.api.account.active() {
            self.dialog = Dialog::Session;
            return;
        }
        let Some(w) = &self.watch else { return };
        if self.working {
            return;
        }
        let card = w.card.clone();
        let current = w.info.rating.to_lowercase();
        let value = if current == rating { "none" } else { rating }.to_owned();
        let api = self.api.clone();
        let db = self.paths.db.clone();
        let id = card.id.clone();
        let new = value.to_uppercase();
        self.working = true;
        self.task(
            async move {
                api.rate(&card.id, &value).await?;
                let db = Db::open(&db)?;
                let liked =
                    db.0.query_row("SELECT id FROM playlists WHERE system='liked'", [], |r| {
                        r.get(0)
                    })?;
                db.in_list(liked, &card, value == "like")
            },
            move |a, r| {
                a.working = false;
                match r {
                    Ok(()) => {
                        if let Some(w) = &mut a.watch
                            && w.card.id == id
                        {
                            w.info.rating = new;
                        }
                    }
                    Err(e) => a.message(e),
                }
            },
        );
    }
    pub fn subscribe(&mut self, c: Channel, on: bool) {
        if self.working {
            return;
        }
        let remote = self.api.account.active();
        let api = self.api.clone();
        let db = self.paths.db.clone();
        let id = c.id.clone();
        self.working = true;
        self.task(
            async move {
                if remote {
                    api.subscribe(&c.id, on).await?;
                }
                Db::open(&db)?.subscribe(&c, on)
            },
            move |a, r| {
                a.working = false;
                if let Err(e) = r {
                    a.message(e);
                    return;
                }
                if let Some(w) = &mut a.watch
                    && w.info.owner.id == id
                {
                    w.info.owner.subscribed = on;
                }
                if let Some(c) = &mut a.page.channel
                    && c.id == id
                {
                    c.subscribed = on;
                }
                a.message(if on {
                    "Suscripción guardada"
                } else {
                    "Suscripción quitada"
                });
            },
        );
    }
    pub fn bell(&mut self, c: Channel, mode: u8) {
        let (api, db) = (self.api.clone(), self.paths.db.clone());
        self.operation(async move {
            if api.account.active() {
                api.bell(&c.id, mode).await?;
            }
            let db = Db::open(&db)?;
            db.subscribe(&c, true)?;
            db.0.execute(
                "UPDATE subscriptions SET bell=? WHERE channel_id=?",
                params![mode.to_string(), c.id],
            )?;
            Ok("Preferencia de notificaciones guardada".into())
        });
    }
    pub fn comment_like(&mut self, c: Comment) {
        if !self.api.account.web() {
            self.dialog = Dialog::Session;
            return;
        }
        let action = if c.liked { c.unlike } else { c.like };
        let Some(action) = action else {
            self.message("YouTube no ofreció esta acción para el comentario");
            return;
        };
        let api = self.api.clone();
        let serial = self.serial;
        self.working = true;
        self.task(
            async move { api.comment_like(action).await },
            move |a, r| {
                a.working = false;
                if let Err(e) = r {
                    a.message(e);
                    return;
                }
                if a.serial == serial
                    && let Some(w) = &mut a.watch
                {
                    for t in std::iter::once(&mut w.comments).chain(w.replies.values_mut()) {
                        if let Some(row) = t.data.items.iter_mut().find(|r| r.id == c.id) {
                            row.liked = !c.liked;
                            if let Ok(n) = row.likes.parse::<i64>() {
                                row.likes = (n + if c.liked { -1 } else { 1 }).max(0).to_string();
                            }
                        }
                    }
                }
            },
        );
    }
    pub fn edit_list(&mut self, target: Option<List>, delete: bool) {
        let (api, path, name) = (
            self.api.clone(),
            self.paths.db.clone(),
            self.input.trim().to_owned(),
        );
        self.working = true;
        self.task(
            async move {
                ensure!(delete || !name.is_empty(), "Ingresá un nombre");
                if let Some(list) = target {
                    ensure!(list.system.is_empty(), "Esta playlist pertenece al sistema");
                    if let Some(id) = &list.remote {
                        ensure!(api.account.active(), "Conectá la cuenta de la playlist");
                        api.edit_list(id, (!delete).then_some(name.as_str()))
                            .await?;
                    }
                    let db = Db::open(&path)?;
                    if delete {
                        db.0.execute("DELETE FROM playlists WHERE id=?", [list.id])?;
                    } else {
                        db.0.execute(
                            "UPDATE playlists SET name=? WHERE id=?",
                            params![name, list.id],
                        )?;
                    }
                } else {
                    let remote = if api.account.active() {
                        Some(api.new_list(&name).await?)
                    } else {
                        None
                    };
                    Db::open(&path)?.create_list(&name, remote.as_deref())?;
                }
                Ok(())
            },
            |a, r| {
                a.working = false;
                match r {
                    Ok(()) => {
                        a.dialog = Dialog::None;
                        a.input.clear();
                        if a.route == Route::Lists {
                            a.reload();
                        } else if let Ok(l) = a.db.lists() {
                            a.lists = l;
                        }
                        a.message("Playlist actualizada");
                    }
                    Err(e) => a.message(e),
                }
            },
        );
    }
    pub fn save_item(&mut self, list: List, c: Card, on: bool) {
        let (api, path) = (self.api.clone(), self.paths.db.clone());
        self.working = true;
        self.task(
            async move {
                if list.system == "liked" && api.account.active() {
                    api.rate(&c.id, if on { "like" } else { "none" }).await?;
                } else if let Some(id) = list
                    .remote
                    .as_deref()
                    .or_else(|| (list.system == "later" && api.account.web()).then_some("WL"))
                {
                    ensure!(api.account.active(), "Conectá la cuenta de la playlist");
                    api.list_item(id, &c.id, on).await?;
                }
                Db::open(&path)?.in_list(list.id, &c, on)
            },
            |a, r| {
                a.working = false;
                match r {
                    Ok(()) => {
                        if matches!(a.route, Route::List(_)) {
                            a.reload();
                        }
                        a.message("Playlist actualizada");
                    }
                    Err(e) => a.message(e),
                }
            },
        );
    }
    pub fn report_dialog(&mut self, id: String) {
        let api = self.api.clone();
        self.task(
            async move { api.report_reasons().await },
            move |a, r| match r {
                Ok(list) => {
                    a.reason = list.first().map(|x| x.0.clone()).unwrap_or_default();
                    a.reasons = list;
                    a.dialog = Dialog::Report(id);
                }
                Err(e) => a.message(e),
            },
        );
    }
    pub fn file_action(&mut self, action: &'static str) {
        if self.working {
            return;
        }
        if action == "restore" && self.queue.busy() {
            self.message("Pausá las descargas antes de restaurar");
            return;
        }
        self.working = true;
        let p = self.paths.db.clone();
        self.task(
            async move {
                #[cfg(not(target_os = "android"))]
                let path = {
                    let dialog = rfd::AsyncFileDialog::new();
                    let file = match action {
                        "folder" => dialog.pick_folder().await,
                        "export" => dialog.set_file_name("biblioteca.sqlite3").save_file().await,
                        "whisper" => {
                            dialog
                                .add_filter("Modelo Whisper", &["bin"])
                                .pick_file()
                                .await
                        }
                        "import" => {
                            dialog
                                .add_filter(
                                    "Suscripciones",
                                    &["json", "db", "csv", "zip", "ndjson"],
                                )
                                .pick_file()
                                .await
                        }
                        _ => {
                            dialog
                                .add_filter("Biblioteca", &["sqlite3", "sqlite", "db"])
                                .pick_file()
                                .await
                        }
                    };
                    let Some(file) = file else {
                        return Ok(None);
                    };
                    file.path().to_owned()
                };
                #[cfg(target_os = "android")]
                let Some(path) = crate::android::document(action).await? else {
                    return Ok(None);
                };
                let result = tokio::task::spawn_blocking(move || -> Result<_> {
                    let mut db = Db::open(&p)?;
                    Ok(match action {
                        "export" => {
                            db.export(&path)?;
                            #[cfg(target_os = "android")]
                            crate::android::call("finishExport", &path.to_string_lossy())?;
                            "Copia guardada".into()
                        }
                        "restore" => {
                            db.restore(&path)?;
                            "Biblioteca restaurada".into()
                        }
                        "import" => {
                            format!("Se importaron {} suscripciones", db.import_channels(&path)?)
                        }
                        _ => path.to_str().context("Ruta inválida")?.into(),
                    })
                })
                .await??;
                Ok(Some(result))
            },
            move |a, r| {
                a.working = false;
                match r {
                    Ok(Some(v)) => match action {
                        "folder" => {
                            a.settings.folder = v.into();
                            a.persist();
                        }
                        "whisper" => {
                            a.settings.whisper_model = v.into();
                            a.persist();
                        }
                        "restore" => {
                            if let Ok(s) = a.db.settings() {
                                a.settings = s;
                                a.settings.browser.clear();
                                a.persist();
                            }
                            a.clear_session();
                            a.message(v);
                        }
                        _ => a.message(v),
                    },
                    Ok(None) => {}
                    Err(e) => a.message(e),
                }
            },
        );
    }
}
