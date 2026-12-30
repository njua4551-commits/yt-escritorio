mod actions;
mod comments;
mod history;
mod library;
pub use history::{HistoryPending, PlaybackHistory};
pub use library::LibraryFeed;
pub mod renderers;
use crate::{account::Account, data::*};
use anyhow::{Context, Result, bail, ensure};
use renderers::*;
use serde::Deserialize;
use serde_json::{Value as V, json};
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::sync::RwLock;

const BASE: &str = "https://www.youtube.com";
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";
const REELS: &str = "reel/reel_watch_sequence";
fn check_browser_session(page: &V) -> Result<()> {
    ensure!(
        page.pointer("/responseContext/mainAppWebResponseContext/loggedOut")
            .and_then(V::as_bool)
            != Some(true),
        "YouTube no reconoció tu sesión. Comprobá que hayas iniciado sesión en YouTube en ese navegador."
    );
    Ok(())
}

#[derive(Default)]
struct Contexts {
    latest: Option<Arc<V>>,
    continuations: VecDeque<(String, Arc<V>)>,
}
impl Contexts {
    fn remember(&mut self, response: &V, context: Arc<V>) {
        for key in nodes(response, "continuationCommand")
            .into_iter()
            .filter_map(|c| c["token"].as_str())
            .chain(response.get("sequenceContinuation").and_then(V::as_str))
        {
            self.continuations
                .push_back((key.to_owned(), context.clone()));
        }
        while self.continuations.len() > 512 {
            self.continuations.pop_front();
        }
        self.latest = Some(context);
    }
    fn for_request(&self, body: &V) -> Option<Arc<V>> {
        let token = body["continuation"]
            .as_str()
            .or(body["sequenceParams"].as_str());
        self.continuations
            .iter()
            .rev()
            .find(|(k, _)| Some(k.as_str()) == token)
            .map(|(_, ctx)| ctx.clone())
            .or_else(|| self.latest.clone())
    }
}
#[derive(Clone)]
pub struct Api {
    pub http: reqwest::Client,
    pub account: Account,
    context: Arc<RwLock<Contexts>>,
    pub lang: String,
}
impl Api {
    pub fn new(account: Account, lang: &str) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(UA)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(22))
            .build()?;
        Ok(Self {
            http,
            account,
            context: Default::default(),
            lang: lang.into(),
        })
    }
    async fn document_html(&self, path: &str, query: &[(&str, &str)]) -> Result<String> {
        ensure!(
            path.starts_with('/') && !path.starts_with("//"),
            "Ruta no válida"
        );
        Ok(self
            .http
            .get(format!("{BASE}{path}"))
            .query(&[("hl", self.lang.as_str()), ("gl", "AR")])
            .query(query)
            .headers(self.account.headers()?)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?)
    }
    async fn document(&self, path: &str, query: &[(&str, &str)]) -> Result<V> {
        let body = self.document_html(path, query).await?;
        let v = initial_data(&body)?;
        verify(&v)?;
        if path == "/" && self.account.web() {
            check_home_session(&v, &body)?;
        }
        if let Some(ctx) = embedded(&body, "\"INNERTUBE_CONTEXT\":") {
            self.context.write().await.remember(&v, Arc::new(ctx));
        }
        Ok(v)
    }
    pub(super) async fn post(&self, path: &str, mut body: V) -> Result<V> {
        if self.context.read().await.latest.is_none() {
            self.document("/", &[]).await?;
        }
        let ctx = self
            .context
            .read()
            .await
            .for_request(&body)
            .context("No hay contexto de YouTube")?;
        let c = &ctx["client"];
        let mut req = self
            .http
            .post(format!("{BASE}/youtubei/v1/{path}?prettyPrint=false"))
            .header("origin", BASE)
            .header("referer", format!("{BASE}/"))
            .header("x-youtube-client-name", "1")
            .header("x-youtube-client-version", s(&c["clientVersion"]))
            .header("user-agent", c["userAgent"].as_str().unwrap_or(UA))
            .headers(self.account.headers()?);
        if let Some(visitor) = c["visitorData"].as_str() {
            req = req.header("x-goog-visitor-id", visitor);
        }
        body["context"] = (*ctx).clone();
        let res = req.json(&body).send().await?;
        let code = res.status();
        let v: V = res.json().await.context("YouTube respondió sin JSON")?;
        verify(&v).with_context(|| format!("YouTube ({path}, {code})"))?;
        ensure!(code.is_success(), "YouTube respondió {code}");
        self.context.write().await.remember(&v, ctx);
        Ok(v)
    }
    pub async fn home(&self) -> Result<Page> {
        let p = self.home_page().await?;
        if p.items.is_empty() {
            return self.explore().await;
        }
        Ok(p)
    }
    pub async fn home_page(&self) -> Result<Page> {
        Ok(page(&self.document("/", &[]).await?["contents"]))
    }
    pub async fn explore(&self) -> Result<Page> {
        let mut p = self
            .search("música popular Argentina", &Filters::default())
            .await?;
        p.note = "YouTube todavía no ofrece recomendaciones. Estás viendo una selección de búsqueda: música popular en Argentina.".into();
        p.title = "Explorar".into();
        Ok(p)
    }
    pub async fn search(&self, q: &str, f: &Filters) -> Result<Page> {
        let sp = f.encoded();
        let mut q = vec![("search_query", q)];
        if let Some(sp) = &sp {
            q.push(("sp", sp));
        }
        let v = self.document("/results", &q).await?;
        let mut p = page(&v["contents"]);
        p.next_path = "search".into();
        Ok(p)
    }
    pub async fn more(&self, path: &str, token: &str) -> Result<Page> {
        let path = if path.is_empty() { "browse" } else { path };
        ensure!(
            matches!(path, "browse" | "search" | "next" | REELS),
            "Continuación desconocida"
        );
        if path == REELS {
            return match self.post(path, json!({"continuation": token})).await {
                Ok(v) => Ok(reel_page(&v)),
                Err(e) if e.to_string().contains("400 Bad Request") => self.short_search().await,
                Err(e) => Err(e),
            };
        }
        let v = self.post(path, json!({"continuation":token})).await?;
        let mut p = page(&v);
        p.next_path = path.into();
        Ok(p)
    }
    pub async fn suggest(&self, q: &str) -> Result<Vec<String>> {
        let v: V = self
            .http
            .get("https://suggestqueries.google.com/complete/search")
            .query(&[
                ("client", "firefox"),
                ("ds", "yt"),
                ("hl", self.lang.as_str()),
                ("q", q),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(v[1]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
            .take(8)
            .map(str::to_owned)
            .collect())
    }
    pub async fn watch(&self, id: &str) -> Result<WatchInfo> {
        let page = self.document("/watch", &[("v", id)]).await?;
        let mut info = watch_info(&page);
        if self.account.oauth.is_some() {
            match self.rating(id).await {
                Ok(rating) => info.rating = Some(rating),
                Err(error) => {
                    info.rating = None;
                    info.rating_error = format!("No se pudo leer tu valoración: {error}");
                }
            }
        } else if self.account.web()
            && let Err(error) = check_browser_session(&page)
        {
            info.rating = None;
            info.rating_error = error.to_string();
        }
        Ok(info)
    }
    pub async fn comments(&self, t: &str) -> Result<Comments> {
        Ok(comments::parse(
            &self.post("next", json!({"continuation":t})).await?,
        ))
    }
    pub async fn channel(&self, id: &str, tab: &str) -> Result<Page> {
        ensure!(valid_id(id), "ID de canal no válido");
        let v = self.document(&format!("/channel/{id}/{tab}"), &[]).await?;
        let mut p = page(&v["contents"]);
        p.channel = Some(channel(&v, id));
        Ok(p)
    }
    pub async fn playlist(&self, id: &str) -> Result<Page> {
        let v = self.document("/playlist", &[("list", id)]).await?;
        let mut p = page(&v["contents"]);
        p.title = text(&first(&v, "playlistMetadataRenderer")["title"]);
        Ok(p)
    }
    pub async fn feed(&self, name: &str) -> Result<Page> {
        Ok(page(
            &self.document(&format!("/feed/{name}"), &[]).await?["contents"],
        ))
    }
    pub async fn watch_history(&self) -> Result<Page> {
        ensure!(
            self.account.web(),
            "Conectá el navegador para ver tu historial de YouTube."
        );
        let doc = self.document("/feed/history", &[]).await?;
        check_browser_session(&doc)?;
        let tab = nodes(&doc["contents"], "tabRenderer")
            .into_iter()
            .find(|t| {
                t["selected"] == true
                    && (t["tabIdentifier"] == "FEhistory" || t["tabIdentifier"].is_null())
            })
            .context("YouTube no devolvió el historial de la cuenta.")?;
        Ok(page(&tab["content"]))
    }
    pub async fn shorts(&self) -> Result<Page> {
        let v = self.document("/shorts", &[]).await?;
        let mut feed = reel_page(&v);
        if let Some(t) = v["sequenceContinuation"].as_str() {
            let sequence = match self.post(REELS, json!({"sequenceParams": t})).await {
                Err(e) if e.to_string().contains("400 Bad Request") => {
                    self.post(REELS, json!({"continuation": t})).await
                }
                result => result,
            };
            if let Ok(sequence) = sequence {
                let following = reel_page(&sequence);
                for c in following.items {
                    if !feed.items.iter().any(|item| item.id == c.id) {
                        feed.items.push(c);
                    }
                }
                feed.next = following.next;
            }
        }
        if feed.items.len() < 2 && feed.next.is_empty() {
            return self.short_search().await;
        }
        Ok(feed)
    }
    async fn short_search(&self) -> Result<Page> {
        let mut p = self
            .search(
                "#shorts",
                &Filters {
                    kind: 9,
                    ..Default::default()
                },
            )
            .await?;
        p.items.retain(|c| c.kind == Kind::Short);
        p.note = "YouTube no ofreció una secuencia. Se muestran resultados de Shorts.".into();
        Ok(p)
    }
    pub async fn local_subs(&self, channels: Vec<(String, String)>) -> Result<Page> {
        use futures_util::{StreamExt, stream};
        let mut results = stream::iter(channels.into_iter().map(|(id, _)| {
            let http = self.http.clone();
            async move {
                let xml = http
                    .get("https://www.youtube.com/feeds/videos.xml")
                    .query(&[("channel_id", &id)])
                    .send()
                    .await?
                    .error_for_status()?
                    .text()
                    .await?;
                let feed: Atom = quick_xml::de::from_str(&xml)?;
                Ok::<_, anyhow::Error>(
                    feed.entry
                        .into_iter()
                        .map(move |e| {
                            let short = e.link.href.contains("/shorts/");
                            Card {
                                id: e.video_id.clone(),
                                kind: if short { Kind::Short } else { Kind::Video },
                                title: e.title,
                                channel: e.author.name,
                                channel_id: id.clone(),
                                thumb: format!(
                                    "https://i.ytimg.com/vi/{}/mqdefault.jpg",
                                    e.video_id
                                ),
                                date: e.published,
                                ..Default::default()
                            }
                        })
                        .collect::<Vec<_>>(),
                )
            }
        }))
        .buffer_unordered(6);
        let mut p = Page::default();
        let mut errors = vec![];
        while let Some(r) = results.next().await {
            match r {
                Ok(mut rows) => p.items.append(&mut rows),
                Err(e) => errors.push(e.to_string()),
            }
        }
        if !errors.is_empty() {
            if p.items.is_empty() {
                bail!("No se pudo leer el feed: {}", errors[0]);
            }
            p.note = format!("{} canales no respondieron", errors.len());
        }
        p.items.sort_by(|a, b| b.date.cmp(&a.date));
        Ok(p)
    }
    pub async fn notifications(&self) -> Result<Vec<Notice>> {
        ensure!(
            self.account.web(),
            "Importá una sesión del navegador para ver las notificaciones"
        );
        let v = self
            .post(
                "notification/get_notification_menu",
                json!({"notificationsMenuRequestType":"NOTIFICATIONS_MENU_REQUEST_TYPE_INBOX"}),
            )
            .await?;
        notification_menu(&v)
    }
}

fn notification_menu(v: &V) -> Result<Vec<Notice>> {
    check_browser_session(v)?;
    let mut notices = Vec::new();
    for n in nodes(v, "notificationRenderer") {
        let ep = &n["navigationEndpoint"];
        let path = ep
            .pointer("/commandMetadata/webCommandMetadata/url")
            .and_then(V::as_str)
            .unwrap_or_default();
        let link = (path.starts_with("/post/")
            || path.starts_with("/watch?") && path.contains("lc=")
            || path.starts_with("/playlist?")
            || path.starts_with("/@"))
        .then(|| format!("{BASE}{path}"));
        let (id, kind) = [
            (s(&first(ep, "reelWatchEndpoint")["videoId"]), Kind::Short),
            (s(&first(ep, "watchEndpoint")["videoId"]), Kind::Video),
            (s(&first(ep, "browseEndpoint")["browseId"]), Kind::Channel),
        ]
        .into_iter()
        .find(|(id, k)| valid_id(id) && (*k != Kind::Channel || id.starts_with("UC")))
        .unwrap_or_default();
        let title = text(&n["shortMessage"]);
        let mut key = s(&n["notificationId"]);
        if key.is_empty() {
            // Relative timestamps change between polls. Distinguish repeated
            // messages by occurrence, without turning each minute into a new event.
            let prefix = format!("anonymous:{id}:{path}:{title}:");
            let index = notices
                .iter()
                .filter(|other: &&Notice| other.key.starts_with(&prefix))
                .count();
            key = format!("{prefix}{index}");
        }
        if title.is_empty() || notices.iter().any(|item: &Notice| item.key == key) {
            continue;
        }
        notices.push(Notice {
            key,
            link,
            read: n["read"].as_bool().unwrap_or(false),
            card: Card {
                id,
                kind,
                title,
                avatar: thumb(&n["thumbnail"]),
                date: text(&n["sentTimeText"]),
                thumb: thumb(&n["videoThumbnail"]),
                ..Default::default()
            },
        });
        if notices.len() == 100 {
            break;
        }
    }
    ensure!(
        !notices.is_empty()
            || first(v, "multiPageMenuRenderer")["sections"]
                .as_array()
                .is_some_and(Vec::is_empty),
        "YouTube no devolvió el menú de notificaciones"
    );
    Ok(notices)
}

#[test]
fn notifications_distinguish_events_and_empty_menus() {
    let event = |id: &str| json!({"notificationRenderer":{"shortMessage":{"simpleText":"Respuesta"},"notificationId":id,"navigationEndpoint":{"watchEndpoint":{"videoId":"abcdefghijk"}}}});
    let list=notification_menu(&json!([event("a"),event("b"),event("a"),{"notificationRenderer":{"shortMessage":{"simpleText":"Novedad"},"read":true}}])).unwrap();
    assert_eq!(list.len(), 3);
    assert!(list[2].read && list[2].card.id.is_empty());
    assert!(notification_menu(&json!({})).is_err());
    assert!(
        notification_menu(&json!({"messageRenderer":{"text":{"simpleText":"Error"}}})).is_err()
    );
    let anonymous = |age: &str| json!({"notificationRenderer":{"shortMessage":{"simpleText":"Respuesta"},"sentTimeText":{"simpleText":age}}});
    assert_eq!(
        notification_menu(&json!([anonymous("1 min"), anonymous("2 min")]))
            .unwrap()
            .len(),
        2
    );
    assert!(
        notification_menu(&json!({"multiPageMenuRenderer":{"sections":[]}}))
            .unwrap()
            .is_empty()
    );
}
fn reel_page(v: &V) -> Page {
    let mut p = Page {
        next_path: REELS.into(),
        next: token(&v["continuationEndpoint"]),
        ..Default::default()
    };
    for e in nodes(v, "reelWatchEndpoint") {
        let id = s(&e["videoId"]);
        if valid_id(&id) && !p.items.iter().any(|c| c.id == id) {
            p.items.push(Card {
                id,
                kind: Kind::Short,
                thumb: thumb(&e["thumbnail"]),
                ..Default::default()
            });
        }
    }
    p
}
// Anonymous read only: no account headers, playback or watch tracking.
pub async fn public_stats(http: &reqwest::Client, id: &str) -> Option<(String, String)> {
    let mut response = http
        .get("https://www.youtube.com/watch")
        .query(&[("v", id), ("hl", "es")])
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    let player = embedded(
        std::str::from_utf8(&bytes).ok()?,
        "var ytInitialPlayerResponse =",
    )?;
    let video = &player["videoDetails"];
    if video["videoId"] != id {
        return None;
    }
    let count = s(&video["viewCount"]);
    let published = &player["microformat"]["playerMicroformatRenderer"]["publishDate"];
    let date = published
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|at| {
            let elapsed = chrono::Utc::now().signed_duration_since(at);
            match elapsed.num_days() {
                d if d >= 365 => format!("hace {} a", d / 365),
                d if d >= 30 => format!("hace {} mes{}", d / 30, if d >= 60 { "es" } else { "" }),
                d if d > 0 => format!("hace {d} d"),
                _ if elapsed.num_hours() > 0 => format!("hace {} h", elapsed.num_hours()),
                _ => format!("hace {} min", elapsed.num_minutes().max(0)),
            }
        })
        .unwrap_or_default();
    Some((count, date))
}

fn embedded(html: &str, marker: &str) -> Option<V> {
    let (_, tail) = html.split_once(marker)?;
    serde_json::Deserializer::from_str(tail.trim_start())
        .into_iter::<V>()
        .next()?
        .ok()
}
fn initial_data(html: &str) -> Result<V> {
    embedded(html, "var ytInitialData =")
        .or_else(|| embedded(html, "window[\"ytInitialData\"] ="))
        .context("YouTube no entregó los datos de esta página. Comprobá la conexión o la sesión.")
}
fn check_home_session(page: &V, html: &str) -> Result<()> {
    check_browser_session(page)?;
    // Some Home responses omit loggedOut when false but still declare
    // LOGGED_IN in the web client configuration.
    let logged_out = page
        .pointer("/responseContext/mainAppWebResponseContext/loggedOut")
        .and_then(V::as_bool);
    let logged_in = embedded(html, "\"LOGGED_IN\":").and_then(|v| v.as_bool());
    ensure!(
        logged_in != Some(false) && (logged_out == Some(false) || logged_in == Some(true)),
        "No se pudo confirmar la sesión de YouTube en ese navegador."
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn restoring_home_requires_a_positive_sign_in_signal() {
    let state =
        |out: bool| json!({"responseContext":{"mainAppWebResponseContext":{"loggedOut":out}}});
    let config = r#"ytcfg.set({"LOGGED_IN":true});"#;
    assert!(check_home_session(&state(false), "").is_ok());
    assert!(check_home_session(&V::Null, config).is_ok());
    assert!(check_home_session(&V::Null, "").is_err());
    assert!(check_home_session(&state(true), config).is_err());
    assert!(check_home_session(&state(false), r#"{"LOGGED_IN":false}"#).is_err());
}
fn verify(v: &V) -> Result<()> {
    if let Some(m) = v.pointer("/error/message").and_then(V::as_str) {
        bail!("{m}");
    }
    for alert in nodes(&v["alerts"], "alertRenderer") {
        if alert["type"] == "ERROR" {
            bail!("{}", text(&alert["text"]));
        }
    }
    Ok(())
}
#[derive(Deserialize)]
struct Atom {
    #[serde(default)]
    entry: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "videoId")]
    video_id: String,
    title: String,
    published: String,
    author: Author,
    link: Link,
}
#[derive(Deserialize)]
struct Author {
    name: String,
}
#[derive(Deserialize)]
struct Link {
    #[serde(rename = "@href")]
    href: String,
}
