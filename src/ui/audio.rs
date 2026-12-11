use super::*;
use std::collections::BTreeSet;

const LANGUAGES: &[(&str, &str, &str)] = &[
    ("es", "Español", "Spanish"),
    ("en", "Inglés", "English"),
    ("ar", "Árabe", "Arabic"),
    ("bn", "Bengalí", "Bengali"),
    ("zh", "Chino", "Chinese"),
    ("ko", "Coreano", "Korean"),
    ("de", "Alemán", "German"),
    ("fr", "Francés", "French"),
    ("hi", "Hindi", "Hindi"),
    ("id", "Indonesio", "Indonesian"),
    ("it", "Italiano", "Italian"),
    ("ja", "Japonés", "Japanese"),
    ("nl", "Neerlandés", "Dutch"),
    ("pl", "Polaco", "Polish"),
    ("pt", "Portugués", "Portuguese"),
    ("ru", "Ruso", "Russian"),
    ("ta", "Tamil", "Tamil"),
    ("tr", "Turco", "Turkish"),
    ("uk", "Ucraniano", "Ukrainian"),
    ("vi", "Vietnamita", "Vietnamese"),
];

fn label(tag: &str, en: bool) -> String {
    if tag.is_empty() {
        return if en {
            "Original audio"
        } else {
            "Audio original"
        }
        .into();
    }
    let (base, region) = tag.split_once('-').unwrap_or((tag, ""));
    let Some(&(_, spanish, english)) = LANGUAGES.iter().find(|(code, ..)| *code == base) else {
        return tag.to_owned();
    };
    let name = if en { english } else { spanish };
    if region.is_empty() {
        name.to_owned()
    } else {
        format!("{name} ({})", region.to_ascii_uppercase())
    }
}

fn choices<'a>(
    ui: &mut Ui,
    preference: &'a str,
    languages: impl Iterator<Item = &'a str>,
    en: bool,
) -> Option<String> {
    let tags: BTreeSet<_> = languages.chain([preference, "es", ""]).collect();
    let mut items: Vec<_> = tags
        .into_iter()
        .map(|tag| (!tag.is_empty(), label(tag, en), tag))
        .collect();
    items.sort_unstable();
    for (_, name, tag) in items {
        if ui.selectable_label(tag == preference, name).clicked() {
            ui.close();
            return Some(tag.to_owned());
        }
    }
    None
}

pub(super) fn settings(ui: &mut Ui, s: &mut Settings) {
    let en = s.lang == "en";
    ComboBox::from_label(if en {
        "Preferred audio language"
    } else {
        "Idioma de audio preferido"
    })
    .selected_text(label(&s.audio_language, en))
    .show_ui(ui, |ui| {
        if let Some(tag) = choices(
            ui,
            &s.audio_language,
            LANGUAGES.iter().map(|&(code, ..)| code),
            en,
        ) {
            s.audio_language = tag;
        }
    });
    small(
        ui,
        if en {
            "If that language is unavailable, the original audio plays."
        } else {
            "Si el video no ofrece ese idioma, se reproduce el audio original."
        },
    );
}

pub(super) fn player_menu(a: &mut App, ui: &mut Ui) {
    let Some(media) = a.watch.as_ref().and_then(|w| w.media.as_ref()) else {
        return;
    };
    let en = a.settings.lang == "en";
    let menu = ui.menu_button(if en { "Audio track" } else { "Pista de audio" }, |ui| {
        let preferred = &a.settings.audio_language;
        if let Ok(track) = media.audio_track(preferred) {
            let name = label(&track.language, en);
            ui.label(if en {
                format!("Playing: {name}")
            } else {
                format!("En este video: {name}")
            });
        }
        ui.separator();
        small(
            ui,
            if en {
                "Use by default:"
            } else {
                "Usar por defecto:"
            },
        );
        ScrollArea::vertical()
            .max_height(250.)
            .show(ui, |ui| {
                choices(ui, preferred, media.audio_languages().into_iter(), en)
            })
            .inner
    });
    if let Some(tag) = menu.inner.flatten()
        && tag != a.settings.audio_language
    {
        let previous = std::mem::replace(&mut a.settings.audio_language, tag);
        a.audio_language_changed(&previous);
        a.persist();
    }
}
