use super::{Api, BASE, check_home_session, embedded, initial_data};
use crate::data::{valid_id, watch};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use std::time::Duration;
use url::Url;

#[derive(Debug, thiserror::Error)]
#[error("Posición de reproducción pendiente de confirmación")]
pub struct HistoryPending;

/// YouTube issues these URLs for one video, browser account and playback.
pub struct PlaybackHistory {
    start: Option<Url>,
    watchtime: Url,
    nonce: String,
    referer: String,
}

impl Api {
    pub async fn playback_history(&self, id: &str) -> Result<PlaybackHistory> {
        ensure!(
            self.account.web(),
            "Conectá tu navegador para sincronizar el historial."
        );
        ensure!(id.len() == 11 && valid_id(id), "ID de video no válido");
        let body = self.document_html("/watch", &[("v", id)]).await?;
        check_home_session(&initial_data(&body)?, &body)?;
        let player = embedded(&body, "var ytInitialPlayerResponse =")
            .or_else(|| embedded(&body, "window[\"ytInitialPlayerResponse\"] ="))
            .context("YouTube no ofreció el reproductor de este video.")?;
        ensure!(
            player["videoDetails"]["videoId"] == id
                && player["playabilityStatus"]["status"] == "OK",
            "YouTube no habilitó el historial de este video para la cuenta."
        );
        let tracking = &player["playbackTracking"];
        Ok(PlaybackHistory {
            start: Some(tracking_url(
                &tracking["videostatsPlaybackUrl"],
                id,
                "/api/stats/playback",
            )?),
            watchtime: tracking_url(
                &tracking["videostatsWatchtimeUrl"],
                id,
                "/api/stats/watchtime",
            )?,
            nonce: URL_SAFE_NO_PAD.encode(rand::random::<[u8; 12]>()),
            referer: watch(id),
        })
    }

    pub async fn confirm_watch_position(
        &self,
        id: &str,
        seconds: f64,
        duration: f64,
        ended: bool,
    ) -> Result<()> {
        for delay in [0, 3, 5] {
            if delay != 0 {
                tokio::time::sleep(Duration::from_secs(delay)).await;
            }
            if self
                .watch_history()
                .await?
                .items
                .iter()
                .any(|c| c.id == id && c.resume.confirms(seconds, duration, ended))
            {
                return Ok(());
            }
        }
        Err(HistoryPending.into())
    }
}

fn tracking_url(data: &Value, id: &str, path: &str) -> Result<Url> {
    let source = data["baseUrl"]
        .as_str()
        .context("YouTube no ofreció guardar el progreso.")?;
    let url = Url::parse(source)?;
    ensure!(
        url.scheme() == "https"
            && matches!(
                url.host_str(),
                Some("s.youtube.com" | "www.youtube.com" | "youtube.com")
            )
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == path
            && url
                .query_pairs()
                .filter(|(key, _)| key == "docid")
                .map(|(_, value)| value)
                .eq([id]),
        "YouTube no devolvió una dirección de historial válida para este video."
    );
    // Send the connected browser's headers only to the same www origin as /watch.
    let mut target = Url::parse(BASE)?.join(path)?;
    target.query_pairs_mut().extend_pairs(
        url.query_pairs().filter(|(key, _)| {
            !matches!(key.as_ref(), "cpn" | "cmt" | "st" | "et" | "ver" | "final")
        }),
    );
    Ok(target)
}

impl PlaybackHistory {
    pub async fn save(&mut self, api: &Api, seconds: f64, last: bool) -> Result<()> {
        ensure!(
            seconds.is_finite() && seconds > 0.,
            "Posición de reproducción no válida."
        );
        let time = format!("{seconds:.3}");
        if let Some(url) = &self.start {
            self.send(api, url, &[("cmt", &time)]).await?;
            self.start = None;
        }
        // A resume point, not a claim that every second from zero was watched.
        // Seeking, resuming, or skipping a sponsor must not invent watched ranges.
        let mut point = vec![("cmt", time.as_str()), ("st", &time), ("et", &time)];
        if last {
            point.push(("final", "1"));
        }
        self.send(api, &self.watchtime, &point).await
    }

    async fn send(&self, api: &Api, url: &Url, point: &[(&str, &str)]) -> Result<()> {
        let response = api
            .http
            .get(url.clone())
            .query(&[("ver", "2"), ("cpn", self.nonce.as_str())])
            .query(point)
            .headers(api.account.headers()?)
            .header("referer", &self.referer)
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        ensure!(
            response.status().is_success()
                && response.url().path() == url.path()
                && response.url().origin() == url.origin(),
            "YouTube no aceptó la posición de reproducción ({}).",
            response.status()
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tracking_urls_must_belong_to_youtube_and_to_the_current_video() {
        let id = "jNQXAC9IVRw";
        let path = "/api/stats/watchtime";
        let source = format!("https://s.youtube.com{path}?docid={id}&ei=abc&st=20&et=40&final=1");
        let parse = |s: &str| tracking_url(&json!({"baseUrl":s}), id, path);
        let url = parse(&source).unwrap();
        assert_eq!(url.host_str(), Some("www.youtube.com"));
        assert_eq!(url.query().unwrap(), "docid=jNQXAC9IVRw&ei=abc");
        assert!(parse(&source.replace("s.youtube.com", "example.org")).is_err());
        assert!(parse(&source.replace(id, "other-video")).is_err());
        assert!(parse(&format!("{source}&docid={id}")).is_err());
        assert!(parse(&source.replace("watchtime", "playback")).is_err());
    }
}
