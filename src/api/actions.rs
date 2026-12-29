use super::{Api, check_browser_session, renderers::*};
use crate::data::{Action, Paths, Rating, valid_id, watch};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::Method;
use serde_json::{Value as V, json};

fn confirm_comment(v: &V) -> Result<()> {
    check_browser_session(v)?;
    ensure!(
        v["id"].as_str().is_some_and(|id| !id.is_empty())
            || first(v, "commentId")
                .as_str()
                .is_some_and(|id| !id.is_empty())
            || [
                "createCommentAction",
                "createCommentReplyAction",
                "createCommentReplyCommand"
            ]
            .iter()
            .any(|key| first(v, key).is_object())
            || nodes(v, "actionResult").iter().any(|r| r
                .as_str()
                .is_some_and(|s| s.ends_with("_SUCCEEDED") || s == "SUCCESS")),
        "YouTube no confirmó el envío. Conservamos tu texto. Revisá el hilo antes de reenviar."
    );
    Ok(())
}
#[test]
fn posting_requires_confirmation() {
    assert!(confirm_comment(&json!({"responseContext":{}})).is_err());
    assert!(
        confirm_comment(&json!({"actions":[{"createCommentReplyAction":{"commentId":"abc"}}]}))
            .is_ok()
    );
    assert!(confirm_comment(&json!({"id":"abc"})).is_ok());
    assert!(
        confirm_comment(
            &json!({"responseContext":{"mainAppWebResponseContext":{"loggedOut":true}},"id":"abc"})
        )
        .is_err()
    );
}
impl Api {
    pub async fn record_watch(&self, paths: &Paths, id: &str, duration: f64) -> Result<()> {
        use std::{process::Stdio, time::Duration};
        ensure!(valid_id(id) && id.len() == 11, "ID de video no válido");
        let cookies = self.account.youtube_cookie_file()?;
        let mut command = crate::resources::ytdlp(paths)?;
        command
            .args([
                "--no-playlist",
                "--simulate",
                "--ignore-no-formats-error",
                "--mark-watched",
                "--cookies",
            ])
            .arg(cookies.as_os_str())
            .arg("--")
            .arg(watch(id))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let result = tokio::time::timeout(Duration::from_secs(75), command.status()).await;
        drop(cookies);
        if let Ok(Err(error)) = result {
            return Err(error).context("No se pudo iniciar yt-dlp");
        }
        // YouTube may save the mark even when subsequent format extraction fails.
        // Confirm against the account instead of trusting the helper's exit code.
        self.confirm_watch_position(id, duration, duration, true)
            .await
    }

    async fn rating_document(&self, id: &str) -> Result<V> {
        ensure!(self.account.web(), "Iniciá sesión para valorar el video.");
        let page = self.document("/watch", &[("v", id)]).await?;
        check_browser_session(&page)?;
        Ok(page)
    }

    pub async fn rating(&self, id: &str) -> Result<Rating> {
        if let Some(o) = &self.account.oauth {
            let reply = o
                .call(
                    &self.http,
                    Method::GET,
                    "videos/getRating",
                    &[("id", id)],
                    None,
                )
                .await?;
            return reply["items"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|item| item["videoId"] == id)
                .and_then(|item| item["rating"].as_str())
                .and_then(Rating::parse)
                .context("YouTube no devolvió tu valoración del video.");
        }
        watch_rating(&self.rating_document(id).await?)
            .context("YouTube no mostró tu valoración del video.")
    }

    pub async fn rate(&self, id: &str, rating: Rating) -> Result<()> {
        ensure!(id.len() == 11 && valid_id(id), "ID de video no válido");
        if let Some(o) = &self.account.oauth {
            o.call(
                &self.http,
                Method::POST,
                "videos/rate",
                &[("id", id), ("rating", rating.api_value())],
                None,
            )
            .await?;
        } else {
            let page = self.rating_document(id).await?;
            if watch_rating(&page) == Some(rating) {
                return Ok(());
            }
            let (path, param) = match rating {
                Rating::Like => ("like/like", "likeParams"),
                Rating::Dislike => ("like/dislike", "dislikeParams"),
                Rating::None => ("like/removelike", "removeLikeParams"),
            };
            let primary = first(&page, "videoPrimaryInfoRenderer");
            let endpoint = nodes(&primary["videoActions"], "likeEndpoint")
                .into_iter()
                .find(|endpoint| {
                    endpoint["target"]["videoId"] == id
                        && endpoint["status"].as_str().and_then(Rating::parse) == Some(rating)
                })
                .context("YouTube no ofreció esta acción para el video.")?;
            let mut body = json!({"target": {"videoId": id}});
            if let Some(value) = endpoint.get(param) {
                body[param] = value.clone();
            }
            self.signed(path, body).await?;
        }
        // The watch page can briefly return the previous vote. Only retry
        // reads: sending the action a second time could undo it.
        for delay in [0, 1, 3] {
            if delay != 0 {
                tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
            }
            if self.rating(id).await? == rating {
                return Ok(());
            }
        }
        bail!(
            "YouTube todavía no confirmó el voto. Volvé a cargar la información para comprobarlo."
        )
    }
    async fn signed(&self, path: &str, b: V) -> Result<V> {
        ensure!(
            self.account.web(),
            "Iniciá sesión para realizar esta acción"
        );
        let v = self.post(path, b).await?;
        for k in ["text", "message"] {
            for a in nodes(&v["actions"], "alertRenderer") {
                if a["type"] == "ERROR" {
                    bail!("{}", text(&a[k]));
                }
            }
        }
        for r in nodes(&v, "actionResult") {
            if r.as_str()
                .is_some_and(|s| !s.ends_with("SUCCEEDED") && !s.ends_with("SUCCESS"))
            {
                bail!("YouTube rechazó la acción: {}", text(r));
            }
        }
        Ok(v)
    }
    pub async fn subscribe(&self, id: &str, on: bool) -> Result<()> {
        if let Some(o) = &self.account.oauth {
            if on {
                o.call(
                    &self.http,
                    Method::POST,
                    "subscriptions",
                    &[("part", "snippet")],
                    Some(
                        json!({"snippet":{"resourceId":{"kind":"youtube#channel","channelId":id}}}),
                    ),
                )
                .await?;
            } else {
                let v = o
                    .call(
                        &self.http,
                        Method::GET,
                        "subscriptions",
                        &[("part", "id"), ("mine", "true"), ("forChannelId", id)],
                        None,
                    )
                    .await?;
                if let Some(sub) = v.pointer("/items/0/id").and_then(V::as_str) {
                    o.call(
                        &self.http,
                        Method::DELETE,
                        "subscriptions",
                        &[("id", sub)],
                        None,
                    )
                    .await?;
                }
            }
        } else {
            self.signed(
                if on {
                    "subscription/subscribe"
                } else {
                    "subscription/unsubscribe"
                },
                json!({"channelIds":[id]}),
            )
            .await?;
        }
        Ok(())
    }
    pub async fn bell(&self, id: &str, mode: u8) -> Result<()> {
        let mut wire = vec![10, id.len() as u8];
        wire.extend(id.bytes());
        wire.extend([18, 2, 8, mode, 24, 0, 32, 4]);
        self.signed(
            "notification/modify_channel_preference",
            json!({"params":encoded(wire)}),
        )
        .await?;
        Ok(())
    }
    pub async fn comment(
        &self,
        video: &str,
        parent: Option<&str>,
        action: Option<Action>,
        msg: &str,
    ) -> Result<()> {
        let msg = msg.trim();
        ensure!(
            (1..=10000).contains(&msg.chars().count()),
            "El comentario debe tener entre 1 y 10 000 caracteres."
        );
        let response = if let Some(o) = &self.account.oauth {
            if let Some(id) = parent {
                o.call(
                    &self.http,
                    Method::POST,
                    "comments",
                    &[("part", "snippet")],
                    Some(json!({"snippet":{"parentId":id,"textOriginal":msg}})),
                )
                .await?
            } else {
                o.call(&self.http,Method::POST,"commentThreads",&[("part","snippet")],Some(json!({"snippet":{"videoId":video,"topLevelComment":{"snippet":{"textOriginal":msg}}}}))).await?
            }
        } else if let Some(mut a) = action {
            ensure!(
                a.path
                    == if parent.is_some() {
                        "comment/create_comment_reply"
                    } else {
                        "comment/create_comment"
                    }
                    && a.body.is_object(),
                "La acción de comentario caducó. Volvé a abrir el video."
            );
            a.body["commentText"] = json!(msg);
            self.signed(&a.path, a.body).await?
        } else if parent.is_none() {
            let mut w = vec![18, video.len() as u8];
            w.extend(video.bytes());
            w.extend([42, 0, 80, 7]);
            self.signed(
                "comment/create_comment",
                json!({"createCommentParams":encoded(w),"commentText":msg}),
            )
            .await?
        } else {
            bail!("YouTube no habilitó respuestas para este comentario");
        };
        confirm_comment(&response)
    }
    pub async fn comment_like(&self, a: Action) -> Result<()> {
        self.signed(&a.path, a.body).await?;
        Ok(())
    }
    pub async fn new_list(&self, name: &str) -> Result<String> {
        if let Some(o) = &self.account.oauth {
            let v = o
                .call(
                    &self.http,
                    Method::POST,
                    "playlists",
                    &[("part", "snippet,status")],
                    Some(json!({"snippet":{"title":name},"status":{"privacyStatus":"private"}})),
                )
                .await?;
            return Ok(v["id"]
                .as_str()
                .context("Google no devolvió el ID de la playlist")?
                .into());
        }
        let v = self
            .signed(
                "playlist/create",
                json!({"title":name,"privacyStatus":"PRIVATE"}),
            )
            .await?;
        Ok(v["playlistId"]
            .as_str()
            .context("YouTube no devolvió el ID de la playlist")?
            .into())
    }
    pub async fn edit_list(&self, id: &str, name: Option<&str>) -> Result<()> {
        if let Some(o) = &self.account.oauth {
            if let Some(n) = name {
                o.call(
                    &self.http,
                    Method::PUT,
                    "playlists",
                    &[("part", "snippet")],
                    Some(json!({"id":id,"snippet":{"title":n}})),
                )
                .await?;
            } else {
                o.call(&self.http, Method::DELETE, "playlists", &[("id", id)], None)
                    .await?;
            }
        } else if let Some(n) = name {
            self.signed("browse/edit_playlist",json!({"playlistId":id,"actions":[{"action":"ACTION_SET_PLAYLIST_NAME","playlistName":n}]})).await?;
        } else {
            self.signed("playlist/delete", json!({"playlistId":id}))
                .await?;
        }
        Ok(())
    }
    pub async fn list_item(&self, list: &str, video: &str, on: bool) -> Result<()> {
        if let Some(o) = &self.account.oauth {
            if on {
                o.call(&self.http,Method::POST,"playlistItems",&[("part","snippet")],Some(json!({"snippet":{"playlistId":list,"resourceId":{"kind":"youtube#video","videoId":video}}}))).await?;
            } else {
                let v = o
                    .call(
                        &self.http,
                        Method::GET,
                        "playlistItems",
                        &[("part", "id"), ("playlistId", list), ("videoId", video)],
                        None,
                    )
                    .await?;
                if let Some(id) = v.pointer("/items/0/id").and_then(V::as_str) {
                    o.call(
                        &self.http,
                        Method::DELETE,
                        "playlistItems",
                        &[("id", id)],
                        None,
                    )
                    .await?;
                }
            }
        } else {
            let action = if on {
                json!({"action":"ACTION_ADD_VIDEO","addedVideoId":video})
            } else {
                let mut v = self.document("/playlist", &[("list", list)]).await?;
                let mut seen = std::collections::HashSet::new();
                loop {
                    if let Some(id) = nodes(&v, "playlistVideoRenderer")
                        .into_iter()
                        .find(|r| r["videoId"] == video)
                        .and_then(|r| r["setVideoId"].as_str())
                    {
                        break json!({"action":"ACTION_REMOVE_VIDEO","setVideoId":id});
                    }
                    let t = super::renderers::page(v.get("contents").unwrap_or(&v)).next;
                    if t.is_empty() || !seen.insert(t.clone()) {
                        return Ok(());
                    }
                    v = self.post("browse", json!({"continuation":t})).await?;
                }
            };
            self.signed(
                "browse/edit_playlist",
                json!({"playlistId":list,"actions":[action]}),
            )
            .await?;
        }
        Ok(())
    }
    pub async fn report_reasons(&self) -> Result<Vec<(String, String)>> {
        let o = self.account.oauth.as_ref().context(
            "Para reportar, conectá Google OAuth en Ajustes; YouTube Data API valida tu denuncia.",
        )?;
        let v = o
            .call(
                &self.http,
                Method::GET,
                "videoAbuseReportReasons",
                &[("part", "snippet"), ("hl", &self.lang)],
                None,
            )
            .await?;
        Ok(v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| (s(&x["id"]), s(&x["snippet"]["label"])))
            .collect())
    }
    pub async fn report(&self, id: &str, reason: &str) -> Result<()> {
        self.account
            .oauth
            .as_ref()
            .context("Hace falta OAuth")?
            .call(
                &self.http,
                Method::POST,
                "videos/reportAbuse",
                &[],
                Some(json!({"videoId":id,"reasonId":reason})),
            )
            .await?;
        Ok(())
    }
}
fn encoded(w: Vec<u8>) -> String {
    url::form_urlencoded::byte_serialize(STANDARD.encode(w).as_bytes()).collect()
}
