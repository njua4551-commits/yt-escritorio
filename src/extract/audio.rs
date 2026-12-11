use super::{Format, Media};
use anyhow::{Context, Result};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

// yt-dlp assigns 10 to the original YouTube track and 5 to the client's default.
// Those can be different languages on the same video.
pub(super) const ORIGINAL: i64 = 10;

pub(super) fn language_code(raw: Option<&str>) -> String {
    match raw.unwrap_or("").trim() {
        "und" | "zxx" => String::new(),
        tag => tag.to_ascii_lowercase().replace('_', "-"),
    }
}

fn affinity(tag: &str, preferred: &str) -> u8 {
    if preferred.is_empty() || tag.is_empty() {
        return 0;
    }
    if tag == preferred && preferred.contains('-') {
        return 2;
    }
    u8::from(tag.split('-').next() == preferred.split('-').next())
}

impl Media {
    pub fn audio_track(&self, preferred: &str) -> Result<&Format> {
        self.formats
            .iter()
            .filter(|f| f.audio)
            .max_by_key(|f| {
                (
                    !f.language.ends_with("-desc"),
                    affinity(&f.language, preferred),
                    f.language_preference == ORIGINAL,
                    affinity(&f.language, &self.original_language),
                    f.language_preference == 5,
                    f.language.is_empty(),
                    !f.video,
                    Reverse(f.height),
                    f.score,
                )
            })
            .context("El contenido no ofrece una pista de audio")
    }

    /// Offer a language once per video, with regional choices when there are alternatives.
    pub fn audio_languages(&self) -> BTreeSet<&str> {
        let mut regions = BTreeMap::<&str, BTreeSet<&str>>::new();
        for f in self
            .formats
            .iter()
            .filter(|f| f.audio && !f.language.is_empty() && !f.language.ends_with("-desc"))
        {
            let tag = f.language.as_str();
            let (base, variant) = tag.split_once('-').unwrap_or((tag, ""));
            let variants = regions.entry(base).or_default();
            if !variant.is_empty() {
                variants.insert(tag);
            }
        }
        let mut choices = BTreeSet::new();
        for (base, variants) in regions {
            choices.insert(base);
            if variants.len() > 1 {
                choices.extend(variants);
            }
        }
        choices
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use anyhow::Result;
    use serde_json::json;

    #[test]
    fn plays_preferred_dub_or_original_in_video_and_music() -> Result<()> {
        let mut info = json!({"id":"sample", "language":"en", "formats":[
            {"url":"https://example.org/video","protocol":"https","vcodec":"h264","acodec":"aac","height":720,"language":"fr"},
            {"url":"https://example.org/fr","protocol":"https","vcodec":"none","acodec":"aac","language":"fr","language_preference":10},
            {"url":"https://example.org/en","protocol":"https","vcodec":"none","acodec":"aac","language":"en","language_preference":5},
            {"url":"https://example.org/es","protocol":"https","vcodec":"none","acodec":"aac","language":"es-US"}
        ]});
        let media = parse(&info)?;
        let (v, a) = media.pick(720, "es", |_| Some(true))?;
        assert!(v.audio, "the video already contains the original audio");
        assert_eq!(a.unwrap().language, "es-us");
        assert_eq!(media.audio_track("es-mx")?.language, "es-us");
        assert_eq!(media.audio_track("")?.language, "fr");
        assert!(media.pick(720, "", |_| Some(true))?.1.is_none());

        let formats = info["formats"].as_array_mut().unwrap();
        formats.last_mut().unwrap()["language"] = json!("es-US-desc");
        let without_dub = parse(&info)?;
        assert_eq!(without_dub.audio_track("es")?.language, "fr");
        assert!(without_dub.pick(720, "es", |_| Some(true))?.1.is_none());
        assert!(!without_dub.audio_languages().contains("es"));
        Ok(())
    }

    #[test]
    fn distinguishes_regional_dubs_and_handles_untagged_or_silent_videos() -> Result<()> {
        let mut info = json!({"id":"sample", "formats":[
            {"url":"https://example.org/video","protocol":"https","vcodec":"h264","acodec":"none"},
            {"url":"https://example.org/mx","protocol":"https","vcodec":"none","acodec":"aac","language":"es-MX"},
            {"url":"https://example.org/es","protocol":"https","vcodec":"none","acodec":"aac","language":"es-ES"}
        ]});
        let media = parse(&info)?;
        assert_eq!(media.audio_track("es-mx")?.language, "es-mx");
        assert_eq!(
            media.audio_languages().into_iter().collect::<Vec<_>>(),
            ["es", "es-es", "es-mx"]
        );
        info["formats"].as_array_mut().unwrap().truncate(1);
        let silent = parse(&info)?;
        assert!(silent.pick(480, "es", |_| Some(true))?.1.is_none());
        assert!(silent.audio_track("es").is_err());
        info["formats"][0]["acodec"] = json!("aac");
        let untagged = parse(&info)?;
        assert!(untagged.audio_track("es")?.language.is_empty());
        assert!(untagged.pick(480, "es", |_| Some(true))?.1.is_none());
        Ok(())
    }
}
