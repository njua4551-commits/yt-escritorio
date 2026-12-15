mod audio;
use crate::{data::*, resources::ytdlp};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value as V;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};
use thiserror::Error;
use tokio::sync::Mutex;

#[derive(Error, Debug)]
pub enum ExtractError {
    #[error("YouTube pide verificar la sesión. Importá tu sesión en Ajustes y reintentá.")]
    Session,
    #[error(
        "Solo para miembros de este canal. Para verlo, conectá un navegador con una membresía activa de este canal."
    )]
    MembersOnly,
    #[error("El extractor tardó demasiado en responder.")]
    Timeout,
    #[error("yt-dlp: {0}")]
    Other(String),
}
#[derive(Clone, Debug)]
pub struct Format {
    pub url: String,
    pub height: u32,
    pub bitrate_kbps: Option<f64>,
    pub audio: bool,
    pub video: bool,
    pub language: String,
    language_preference: i64,
    pub mime: &'static str,
    pub hls: bool,
    pub headers: BTreeMap<String, String>,
    score: i64,
}
#[derive(Clone, Debug)]
pub struct Board {
    cols: usize,
    rows: usize,
    pub tile: [usize; 2],
    frames: usize,
    fps: f64,
    sheets: Vec<String>,
}
impl Board {
    fn parse(f: &V, duration: f64) -> Option<Self> {
        let dimension = |key: &str| {
            usize::try_from(f[key].as_u64()?)
                .ok()
                .filter(|v| (1..=1024).contains(v))
        };
        let cols = dimension("columns")?;
        let rows = dimension("rows")?;
        let tile = [dimension("width")?, dimension("height")?];
        let fps = f["fps"].as_f64().filter(|v| *v > 0.)?;
        let sheets = f["fragments"]
            .as_array()?
            .iter()
            .map(|v| {
                v["url"]
                    .as_str()
                    .filter(|u| u.starts_with("https://"))
                    .map(str::to_owned)
            })
            .collect::<Option<Vec<_>>>()?;
        let frames = ((duration * fps).round() as usize).min(sheets.len() * cols * rows);
        (frames > 0 && cols * tile[0] <= 1024 && rows * tile[1] <= 1024).then_some(Self {
            cols,
            rows,
            tile,
            frames,
            fps,
            sheets,
        })
    }

    pub fn frame(&self, seconds: f64) -> (&str, usize) {
        let index = ((seconds * self.fps) as usize).min(self.frames - 1);
        let per_sheet = self.cols * self.rows;
        (&self.sheets[index / per_sheet], index % per_sheet)
    }

    // YouTube crops the last sheet to the occupied rows and sometimes columns.
    pub fn crop(&self, index: usize, [width, height]: [usize; 2]) -> Option<[usize; 4]> {
        let [w, h] = self.tile;
        let cols = width.checked_div(w)?.max(1);
        let (x, y) = (index % cols * w, index / cols * h);
        (x + w <= width && y + h <= height).then_some([x, y, w, h])
    }
}

#[test]
fn preview_uses_actual_sheet_dimensions_and_clamps_the_end() {
    let mut format = serde_json::json!({
        "width":320, "height":180,"columns":3,"rows":3,"fps":0.2,
        "fragments":[{"url":"https://example.org/a"},{"url":"https://example.org/b"}]
    });
    let b = Board::parse(&format, 70.).unwrap();
    assert_eq!(b.frame(44.9), ("https://example.org/a", 8));
    assert_eq!(b.frame(45.), ("https://example.org/b", 0));
    assert_eq!(b.frame(70.1).1, 4);
    assert_eq!(b.crop(4, [960, 360]), Some([320, 180, 320, 180]));
    assert_eq!(b.crop(0, [320, 180]), Some([0, 0, 320, 180]));
    assert_eq!(b.crop(5, [320, 180]), None);
    format["columns"] = 0.into();
    assert!(Board::parse(&format, 70.).is_none());
}
#[derive(Clone, Debug)]
pub struct Media {
    pub card: Card,
    pub formats: Vec<Format>,
    original_language: String,
    pub subs: BTreeMap<String, String>,
    pub chapters: Vec<(f64, String)>,
    pub duration: f64,
    pub description: String,
    pub likes: String,
    pub board: Option<Board>,
    pub size: u64,
}
impl Media {
    pub fn pick(
        &self,
        quality: u32,
        preferred_audio: &str,
        decoder: impl Fn(&str) -> Option<bool>,
    ) -> Result<(&Format, Option<&Format>)> {
        let audio = self.audio_track(preferred_audio).ok();
        let carries_audio = |f: &Format| f.audio && audio.is_some_and(|a| a.language == f.language);
        let v = self
            .formats
            .iter()
            .filter(|f| f.video)
            .filter_map(|f| Some((f, decoder(f.mime)?)))
            .max_by_key(|(f, hardware)| {
                let fits = quality == 0 || f.height <= quality;
                let height = i64::from(f.height);
                (
                    fits,
                    self.card.live && f.hls,
                    if fits { height } else { -height },
                    *hardware,
                    f.mime == "video/avc",
                    carries_audio(f),
                    !f.audio,
                    !f.hls,
                    f.score,
                )
            })
            .map(|(f, _)| f)
            .context("No hay una pista de video compatible con los decodificadores del equipo")?;
        Ok((v, audio.filter(|_| !carries_audio(v))))
    }
    pub fn heights(&self) -> Vec<u32> {
        let mut r: Vec<_> = self
            .formats
            .iter()
            .filter_map(|f| (f.video && f.height > 0).then_some(f.height))
            .collect();
        r.sort_unstable_by(|a, b| b.cmp(a));
        r.dedup();
        r
    }
}
type Cache = HashMap<(String, String), (Instant, Arc<Media>)>;
#[derive(Clone, Default)]
pub struct Extractor {
    cache: Arc<Mutex<Cache>>,
    worker: Arc<Mutex<()>>,
}
impl Extractor {
    pub async fn resolve(
        &self,
        p: &Paths,
        id: &str,
        browser: &str,
        force: bool,
    ) -> Result<Arc<Media>> {
        ensure!(valid_id(id), "ID de video no válido");
        let key = (id.to_owned(), browser.to_owned());
        let mut cache = self.cache.lock().await;
        cache.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(4 * 3600));
        if !force && let Some((_, m)) = cache.get(&key) {
            return Ok(m.clone());
        }
        drop(cache);
        // A Short being prefetched may also be opened before its URLs are ready.
        let _worker = self.worker.lock().await;
        if !force
            && let Some((at, media)) = self.cache.lock().await.get(&key)
            && at.elapsed() < Duration::from_secs(4 * 3600)
        {
            return Ok(media.clone());
        }
        let mut last = String::new();
        let mut members_only = false;
        for (client, cookies) in [(None, ""), (Some("web_safari"), ""), (None, browser)] {
            if cookies.is_empty() && (members_only || (client.is_none() && !last.is_empty())) {
                continue;
            }
            let mut cmd = ytdlp(p)?;
            cmd.args(["--no-playlist", "--dump-single-json", "--no-warnings"]);
            if let Some(c) = client {
                cmd.args(["--extractor-args", &format!("youtube:player_client={c}")]);
            }
            if !cookies.is_empty() {
                crate::resources::session_args(&mut cmd, cookies, p);
            }
            let out = tokio::time::timeout(
                Duration::from_secs(90),
                cmd.arg("--").arg(watch(id)).output(),
            )
            .await
            .map_err(|_| ExtractError::Timeout)?
            .context("No se pudo ejecutar yt-dlp")?;
            if out.status.success() {
                let m = Arc::new(parse(&serde_json::from_slice(&out.stdout)?)?);
                let mut c = self.cache.lock().await;
                if c.len() >= 16
                    && let Some(old) = c.iter().min_by_key(|(_, x)| x.0).map(|(k, _)| k.clone())
                {
                    c.remove(&old);
                }
                c.insert(key, (Instant::now(), m.clone()));
                return Ok(m);
            }
            last = String::from_utf8_lossy(&out.stderr)
                .lines()
                .last()
                .unwrap_or("El extractor falló")
                .to_owned();
            let reason = last.to_lowercase();
            members_only = reason.contains("members-only content")
                || reason.contains("members on level")
                || reason.contains("exclusivo para miembros");
            if !members_only
                && !["403", "Sign in", "bot", "age", "members", "format"]
                    .iter()
                    .any(|s| last.contains(s))
            {
                break;
            }
        }
        if members_only {
            bail!(ExtractError::MembersOnly);
        } else if last.contains("Sign in") || last.contains("not a bot") {
            bail!(ExtractError::Session);
        }
        bail!(ExtractError::Other(last))
    }
}
fn string(v: &V, k: &str) -> String {
    v[k].as_str().unwrap_or("").into()
}
fn parse(v: &V) -> Result<Media> {
    let duration = v["duration"].as_f64().unwrap_or_default();
    let id = v["id"].as_str().context("El extractor omitió el ID")?;
    let card = Card {
        id: id.into(),
        title: string(v, "title"),
        channel: string(v, "channel"),
        channel_id: string(v, "channel_id"),
        thumb: string(v, "thumbnail"),
        duration: clock(duration),
        views: v["view_count"]
            .as_u64()
            .map(|n| format!("{n} vistas"))
            .unwrap_or_default(),
        date: string(v, "upload_date"),
        live: v["is_live"].as_bool().unwrap_or(false),
        members_only: v["availability"] == "subscriber_only",
        ..Default::default()
    };
    let mut formats = Vec::new();
    let mut board: Option<Board> = None;
    for (i, f) in v["formats"].as_array().into_iter().flatten().enumerate() {
        let protocol = string(f, "protocol");
        if protocol == "mhtml" {
            if let Some(candidate) = Board::parse(f, duration)
                && board.as_ref().is_none_or(|b| b.tile[0] < candidate.tile[0])
            {
                board = Some(candidate);
            }
            continue;
        }
        let Some(url) = f["url"]
            .as_str()
            .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        else {
            continue;
        };
        if !matches!(protocol.as_str(), "https" | "http" | "m3u8" | "m3u8_native") {
            continue;
        }
        let video = f["vcodec"].as_str().is_some_and(|s| s != "none");
        let audio = f["acodec"].as_str().map_or(!video, |s| s != "none");
        let mime = match f["vcodec"]
            .as_str()
            .unwrap_or_default()
            .split('.')
            .next()
            .unwrap_or_default()
        {
            "h264" | "avc1" | "avc3" => "video/avc",
            "av01" | "av1" => "video/av01",
            "vp9" | "vp09" => "video/x-vnd.on2.vp9",
            "vp8" | "vp08" => "video/x-vnd.on2.vp8",
            "hvc1" | "hev1" | "hevc" => "video/hevc",
            "mp4v" => "video/mp4v-es",
            _ => "",
        };
        formats.push(Format {
            url: url.into(),
            height: f["height"].as_u64().unwrap_or(0) as u32,
            // yt-dlp reports tbr in kilobits/s, including audio for muxed formats.
            bitrate_kbps: f["tbr"].as_f64().filter(|rate| *rate > 0.).or_else(|| {
                let bytes = f["filesize"]
                    .as_u64()
                    .or_else(|| f["filesize_approx"].as_u64())?;
                (bytes > 0 && duration > 0.).then(|| bytes as f64 * 0.008 / duration)
            }),
            video,
            mime,
            audio,
            language: audio::language_code(f["language"].as_str()),
            language_preference: f["language_preference"].as_i64().unwrap_or(-1),
            hls: protocol.starts_with("m3u8"),
            score: i as i64,
            headers: f["http_headers"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into())))
                .collect(),
        });
    }
    ensure!(
        formats.iter().any(|f| f.video),
        "YouTube no entregó formatos de video compatibles"
    );
    let mut subs = BTreeMap::new();
    for k in ["automatic_captions", "subtitles"] {
        for (lang, tracks) in v[k].as_object().into_iter().flatten() {
            if let Some(t) = tracks.as_array().and_then(|a| {
                a.iter()
                    .find(|t| t["ext"] == "vtt")
                    .or_else(|| a.iter().find(|t| t["ext"] == "ttml"))
            }) && let Some(u) = t["url"].as_str()
            {
                subs.insert(lang.clone(), u.into());
            }
        }
    }
    let chapters = v["chapters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some((c["start_time"].as_f64()?, string(c, "title"))))
        .collect();
    let original_language = formats
        .iter()
        .find(|f| f.audio && f.language_preference == audio::ORIGINAL && !f.language.is_empty())
        .map(|f| f.language.clone())
        .unwrap_or_else(|| audio::language_code(v["language"].as_str()));
    Ok(Media {
        card,
        formats,
        original_language,
        subs,
        chapters,
        duration,
        description: string(v, "description"),
        likes: v["like_count"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        board,
        size: v["filesize_approx"]
            .as_u64()
            .or(v["filesize"].as_u64())
            .unwrap_or(0),
    })
}
pub async fn sponsors(
    http: &reqwest::Client,
    id: &str,
    cats: &[String],
) -> Result<Vec<(f64, f64)>> {
    let r = http
        .get("https://sponsor.ajay.app/api/skipSegments")
        .query(&[
            ("videoID", id),
            ("categories", &serde_json::to_string(cats)?),
        ])
        .send()
        .await?;
    if r.status() == 404 {
        return Ok(vec![]);
    }
    let j: V = r.error_for_status()?.json().await?;
    Ok(j.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| Some((v["segment"][0].as_f64()?, v["segment"][1].as_f64()?)))
        .collect())
}
