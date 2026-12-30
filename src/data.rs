use anyhow::Context;
use anyhow::Result;
use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone)]
pub struct Paths {
    pub db: PathBuf,
    pub cache: PathBuf,
    pub tools: PathBuf,
    pub downloads: PathBuf,
}
impl Paths {
    pub fn discover() -> Result<Self> {
        let p = ProjectDirs::from("org", "Escritorio", "YT Escritorio")
            .context("Directorio de usuario no disponible")?;
        let home = p.data_local_dir();
        let tools = home.join("bin");
        let cache = p.cache_dir().join("miniaturas");
        for dir in [&tools, &cache] {
            std::fs::create_dir_all(dir)?;
        }
        let downloads = UserDirs::new()
            .and_then(|p| p.download_dir().map(ToOwned::to_owned))
            .unwrap_or_else(|| home.to_owned())
            .join("YT Escritorio");
        Ok(Self {
            db: home.join("biblioteca.sqlite3"),
            cache,
            tools,
            downloads,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum Kind {
    #[default]
    Video,
    Short,
    Channel,
    Playlist,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub channel: String,
    pub channel_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Box<Channel>>,
    pub avatar: String,
    pub thumb: String,
    pub duration: String,
    pub views: String,
    pub date: String,
    pub live: bool,
    pub members_only: bool,
    /// From this account's current web response, never from the local history.
    #[serde(skip)]
    pub resume: YouTubeResume,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub local_source: String,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct YouTubeResume {
    pub seconds: Option<u32>,
    pub percent: Option<u8>,
}
impl YouTubeResume {
    pub fn fraction(self, duration: &str) -> f32 {
        if let Some(percent) = self.percent {
            return f32::from(percent) / 100.;
        }
        self.seconds
            .zip(timecode(duration))
            .filter(|(_, total)| *total > 0.)
            .map_or(0., |(s, total)| (f64::from(s) / total).clamp(0., 1.) as f32)
    }

    pub fn confirms(self, seconds: f64, duration: f64, ended: bool) -> bool {
        // Completed videos may show a full bar or no resume action at all.
        // Presence alone never confirms a partial checkpoint.
        if ended
            && (self.percent == Some(100) || (self.seconds.is_none() && self.percent.is_none()))
        {
            return true;
        }
        if let Some(start) = self.seconds {
            return (f64::from(start) - seconds).abs() <= 3.;
        }
        self.percent
            .is_some_and(|p| (f64::from(p) - 100. * seconds / duration).abs() <= 1.1)
    }
}
impl Card {
    pub fn local(source: String, title: String) -> Self {
        use sha2::{Digest, Sha256};
        Self {
            id: format!("local-{:x}", Sha256::digest(source.as_bytes())),
            title,
            local_source: source,
            ..Self::default()
        }
    }
    pub fn link(&self) -> String {
        let path = match self.kind {
            Kind::Video => "watch?v=",
            Kind::Short => "shorts/",
            Kind::Playlist => "playlist?list=",
            Kind::Channel => "channel/",
        };
        format!("https://www.youtube.com/{path}{}", self.id)
    }
    pub fn public_video_link(&self, position: f64) -> Option<String> {
        if !self.local_source.is_empty()
            || !matches!(self.kind, Kind::Video | Kind::Short)
            || self.id.len() != 11
            || !valid_id(&self.id)
        {
            return None;
        }
        let mut link = self.link();
        if self.kind == Kind::Video && !self.live && position.is_finite() && position >= 1. {
            link.push_str(&format!("&t={}s", position as u64));
        }
        Some(link)
    }
}
pub fn watch(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}
pub fn clock(seconds: f64) -> String {
    let n = seconds.max(0.) as u64;
    if n >= 3600 {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    } else {
        format!("{}:{:02}", n / 60, n % 60)
    }
}
pub fn timecode(s: &str) -> Option<f64> {
    let s = s.trim_matches(|c: char| !c.is_ascii_digit() && c != ':');
    if !s.contains(':') {
        return None;
    }
    s.split(':')
        .try_fold(0u32, |n, p| {
            n.checked_mul(60)?.checked_add(p.parse::<u32>().ok()?)
        })
        .map(f64::from)
}
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 150
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Filters {
    pub kind: u8,
    pub duration: u8,
    pub date: u8,
    pub order: u8,
}
impl Filters {
    pub fn encoded(&self) -> Option<String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let mut inner = Vec::new();
        for (tag, v) in [(8, self.date), (16, self.kind), (24, self.duration)] {
            if v > 0 {
                inner.extend([tag, v]);
            }
        }
        let mut out = Vec::new();
        if self.order > 0 {
            out.extend([8, self.order]);
        }
        if !inner.is_empty() {
            out.extend([18, inner.len() as u8]);
            out.extend(inner);
        }
        (!out.is_empty()).then(|| STANDARD.encode(out))
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    Search(String, Filters),
    Shorts,
    Watch(String),
    Channel(String, String),
    RemoteList { id: String, title: String },
    Lists,
    List(i64),
    Subscriptions,
    History,
    Downloads,
    Settings,
}
#[derive(Clone, Debug, Default)]
pub struct Notice {
    pub key: String,
    pub card: Card,
    pub read: bool,
    pub link: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Page {
    pub items: Vec<Card>,
    pub next: String,
    #[serde(default)]
    pub next_path: String,
    pub title: String,
    pub note: String,
    pub chips: Vec<(String, String)>,
    pub channel: Option<Channel>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub avatar: String,
    pub banner: String,
    pub handle: String,
    pub subscribers: String,
    pub description: String,
    pub subscribed: bool,
    #[serde(default)]
    pub verified: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Action {
    pub path: String,
    pub body: serde_json::Value,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub author: String,
    #[serde(default)]
    pub channel_id: String,
    pub avatar: String,
    pub text: String,
    pub date: String,
    pub likes: String,
    pub liked: bool,
    pub replies: String,
    pub like: Option<Action>,
    pub unlike: Option<Action>,
    pub reply: Option<Action>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Comments {
    pub items: Vec<Comment>,
    pub next: String,
    pub sorts: Vec<(String, String)>,
    pub post: Option<Action>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Like,
    Dislike,
    None,
}
impl Rating {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "like" | "LIKE" => Some(Self::Like),
            "dislike" | "DISLIKE" => Some(Self::Dislike),
            "none" | "INDIFFERENT" => Some(Self::None),
            _ => None,
        }
    }
    pub fn api_value(self) -> &'static str {
        match self {
            Self::Like => "like",
            Self::Dislike => "dislike",
            Self::None => "none",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct WatchInfo {
    pub related: Page,
    pub comments: String,
    pub owner: Channel,
    pub byline: String,
    pub collaborators: Vec<Channel>,
    pub membership: bool,
    pub likes: String,
    pub rating: Option<Rating>,
    pub rating_error: String,
    pub description: String,
    pub date: String,
    pub title: String,
    pub views: String,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub lang: String,
    pub quality: u32,
    pub audio_language: String,
    pub speed: f64,
    pub music: bool,
    pub autoplay: bool,
    pub captions: bool,
    pub caption_lang: String,
    pub sub_size: i64,
    pub sub_color: String,
    pub sponsor: bool,
    pub estimate_dislikes: bool,
    pub categories: Vec<String>,
    pub concurrency: usize,
    pub folder: PathBuf,
    pub pause_history: bool,
    pub sync_history: bool,
    pub browser: String,
    pub update: bool,
    pub update_app: bool,
    pub whisper_model: PathBuf,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Sistema".into(),
            lang: "es".into(),
            quality: 0,
            audio_language: "es".into(),
            speed: 1.,
            music: false,
            autoplay: true,
            captions: false,
            caption_lang: "es".into(),
            sub_size: 44,
            sub_color: "#FFFFFF".into(),
            sponsor: false,
            estimate_dislikes: true,
            categories: vec!["sponsor".into()],
            concurrency: 2,
            folder: PathBuf::new(),
            pause_history: false,
            sync_history: true,
            browser: String::new(),
            update: true,
            update_app: true,
            whisper_model: PathBuf::new(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct History {
    pub card: Card,
    pub pos: f64,
    pub duration: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HistoryView {
    Local,
    Continue,
    YouTube,
}
#[derive(Clone, Debug)]
pub struct List {
    pub id: i64,
    pub name: String,
    pub system: String,
    pub count: usize,
    pub remote: Option<String>,
}
