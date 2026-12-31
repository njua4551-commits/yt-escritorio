use super::*;
use crate::resources;
use anyhow::{Context, ensure};
use rusqlite::params;
impl App {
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
    fn show_rating(&mut self, serial: u64, id: &str, rating: Rating) {
        if let Some(w) = &mut self.watch
            && self.serial == serial
            && w.card.id == id
        {
            w.info.rating = Some(rating);
            w.info.rating_error.clear();
            w.rating_pending = None;
            w.rating_revision += 1;
        }
    }

    fn rating_failed(&mut self, serial: u64, id: &str, message: String) {
        if let Some(w) = &mut self.watch
            && self.serial == serial
            && w.card.id == id
        {
            w.rating_pending = None;
            w.info.rating_error.clone_from(&message);
            w.rating_revision += 1;
        }
        self.message(message);
    }

    pub fn rate(&mut self, rating: Rating) {
        if !self.api.account.active() {
            self.dialog = Dialog::Session;
            return;
        }
        let Some(w) = &mut self.watch else { return };
        if self.working || w.rating_pending.is_some() {
            return;
        }
        let card = w.card.clone();
        let serial = self.serial;
        let account = self.account_revision;
        let value = if w.info.rating == Some(rating) {
            Rating::None
        } else {
            rating
        };
        let api = self.api.clone();
        let db = self.paths.db.clone();
        let id = card.id.clone();
        self.working = true;
        w.rating_pending = Some((value, Instant::now()));
        self.ctx.request_repaint();
        self.task(
            async move {
                api.rate(&card.id, value).await?;
                // A local write failure cannot undo a confirmed YouTube vote.
                Ok(Db::open(&db).and_then(|db| {
                    let liked = db.0.query_row(
                        "SELECT id FROM playlists WHERE system='liked'", [], |r| r.get(0)
                    )?;
                    db.in_list(liked, &card, value == Rating::Like)
                }))
            },
            move |a, r| {
                a.working = false;
                if a.account_revision != account {
                    return;
                }
                match r {
                    Ok(local) => {
                        a.show_rating(serial, &id, value);
                        if local.is_err() {
                            a.message("YouTube confirmó el voto, pero no se pudo actualizar la lista local");
                        }
                    }
                    Err(e) => a.rating_failed(serial, &id, e),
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
                    && let Some(channel) = std::iter::once(&mut w.info.owner)
                        .chain(&mut w.info.collaborators)
                        .find(|channel| channel.id == id)
                {
                    channel.subscribed = on;
                }
                if let Some(c) = &mut a.page.channel
                    && c.id == id
                {
                    c.subscribed = on;
                }
                for c in a
                    .page
                    .items
                    .iter_mut()
                    .filter_map(|item| item.profile.as_mut())
                {
                    if c.id == id {
                        c.subscribed = on;
                    }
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
        if self.working || self.watch.as_ref().is_none_or(|w| w.comment_vote.is_some()) {
            return;
        }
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
        let account = self.account_revision;
        if let Some(w) = &mut self.watch {
            w.comment_vote = Some((c.id.clone(), Instant::now()));
        }
        self.ctx.request_repaint();
        self.working = true;
        self.task(
            async move { api.comment_like(action).await },
            move |a, r| {
                a.working = false;
                if a.serial != serial || a.account_revision != account {
                    return;
                }
                let Some(w) = &mut a.watch else { return };
                w.comment_vote = None;
                if let Err(e) = r {
                    a.message(e);
                    return;
                }
                for t in std::iter::once(&mut w.comments).chain(w.replies.values_mut()) {
                    if let Some(row) = t.data.items.iter_mut().find(|r| r.id == c.id) {
                        row.liked = !c.liked;
                        if let Ok(n) = row.likes.parse::<i64>() {
                            row.likes = (n + if c.liked { -1 } else { 1 }).max(0).to_string();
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
                        let tx = db.0.unchecked_transaction()?;
                        tx.execute("DELETE FROM playlists WHERE id=?", [list.id])?;
                        tx.execute(
                            "DELETE FROM settings WHERE key=?",
                            [format!("playlist:local:{}", list.id)],
                        )?;
                        tx.commit()?;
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
        if self.working {
            return;
        }
        let (api, path) = (self.api.clone(), self.paths.db.clone());
        let rating = (list.system == "liked" && api.account.active()).then_some(if on {
            Rating::Like
        } else {
            Rating::None
        });
        let video_id = c.id.clone();
        let serial = self.serial;
        let account = self.account_revision;
        self.working = true;
        self.task(
            async move {
                if let Some(rating) = rating {
                    api.rate(&c.id, rating).await?;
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
            move |a, r| {
                a.working = false;
                if a.account_revision != account {
                    return;
                }
                match r {
                    Ok(()) => {
                        if let Some(rating) = rating {
                            a.show_rating(serial, &video_id, rating);
                        }
                        if matches!(a.route, Route::List(_)) {
                            a.reload();
                        }
                        a.message("Playlist actualizada");
                    }
                    Err(e) if rating.is_some() => a.rating_failed(serial, &video_id, e),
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
                let result = tokio::task::spawn_blocking(move || -> Result<_> {
                    let mut db = Db::open(&p)?;
                    Ok(match action {
                        "export" => {
                            db.export(&path)?;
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
                            a.logout();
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
