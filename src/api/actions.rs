use super::{Api, renderers::*};
use crate::data::{Action, Card, Kind, Page};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::Method;
use serde_json::{Value as V, json};

impl Api {
    pub async fn rate(&self, id: &str, rating: &str) -> Result<()> {
        if let Some(o) = &self.account.oauth {
            o.call(
                &self.http,
                Method::POST,
                "videos/rate",
                &[("id", id), ("rating", rating)],
                None,
            )
            .await?;
        } else {
            self.signed(
                match rating {
                    "like" => "like/like",
                    "dislike" => "like/dislike",
                    _ => "like/removelike",
                },
                json!({"target":{"videoId":id}}),
            )
            .await?;
        }
        Ok(())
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
        if let Some(o) = &self.account.oauth {
            if let Some(id) = parent {
                o.call(
                    &self.http,
                    Method::POST,
                    "comments",
                    &[("part", "snippet")],
                    Some(json!({"snippet":{"parentId":id,"textOriginal":msg}})),
                )
                .await?;
            } else {
                o.call(&self.http,Method::POST,"commentThreads",&[("part","snippet")],Some(json!({"snippet":{"videoId":video,"topLevelComment":{"snippet":{"textOriginal":msg}}}}))).await?;
            }
        } else if let Some(mut a) = action {
            a.body["commentText"] = json!(msg);
            self.signed(&a.path, a.body).await?;
        } else if parent.is_none() {
            let mut w = vec![18, video.len() as u8];
            w.extend(video.bytes());
            w.extend([42, 0, 80, 7]);
            self.signed(
                "comment/create_comment",
                json!({"createCommentParams":encoded(w),"commentText":msg}),
            )
            .await?;
        } else {
            bail!("YouTube no habilitó respuestas para este comentario");
        }
        Ok(())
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
    pub async fn own_lists(&self) -> Result<Page> {
        if let Some(o) = &self.account.oauth {
            let mut p = Page::default();
            let mut t = String::new();
            loop {
                let v = o
                    .call(
                        &self.http,
                        Method::GET,
                        "playlists",
                        &[
                            ("part", "snippet"),
                            ("mine", "true"),
                            ("maxResults", "50"),
                            ("pageToken", &t),
                        ],
                        None,
                    )
                    .await?;
                for i in v["items"].as_array().into_iter().flatten() {
                    p.items.push(Card {
                        id: s(&i["id"]),
                        title: s(&i["snippet"]["title"]),
                        kind: Kind::Playlist,
                        thumb: s(&i["snippet"]["thumbnails"]["medium"]["url"]),
                        ..Default::default()
                    });
                }
                t = s(&v["nextPageToken"]);
                if t.is_empty() {
                    break;
                }
            }
            Ok(p)
        } else {
            self.feed("playlists").await
        }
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
