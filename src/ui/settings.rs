use super::*;
use crate::api::Api;

enum Action {
    Music,
    Session,
    ClearHistory,
    Restore,
    File(&'static str),
    ClearSearches,
    CheckApp,
    Update,
    Provider,
}

pub fn view(a: &mut App, ui: &mut Ui) {
    let before = a.settings.clone();
    ui.heading(if before.lang == "en" {
        "Settings"
    } else {
        "Ajustes"
    });
    ui.add_space(8.);
    let has_session = a.api.account.active() || a.restoring_home();
    let action = form(ui, &mut a.settings, has_session, a.working, &a.updates).inner;
    if before != a.settings {
        if before.audio_language != a.settings.audio_language {
            a.audio_language_changed(&before.audio_language);
        }
        if a.settings.pause_history || !a.settings.sync_history {
            a.stop_history_sync();
        }
        if before.theme != a.settings.theme {
            style::theme(ui.ctx(), &a.settings);
        }
        if before.lang != a.settings.lang
            && let Some(api) = a.feedback(Api::new(a.api.account.clone(), &a.settings.lang))
        {
            a.api = api;
        }
        if (before.sub_size != a.settings.sub_size || before.sub_color != a.settings.sub_color)
            && let Some(p) = &a.player
        {
            let result = p.style(&a.settings);
            a.feedback(result);
        }
        a.persist();
    }
    match action {
        Some(Action::Music) => a.music_mode(),
        Some(Action::Session) => a.dialog = Dialog::Session,
        Some(Action::ClearHistory) => a.dialog = Dialog::ClearHistory,
        Some(Action::Restore) => a.dialog = Dialog::Restore,
        Some(Action::File(op)) => a.file_action(op),
        Some(Action::ClearSearches) => {
            let result = a.db.0.execute("DELETE FROM searches", []);
            match result {
                Ok(_) => {
                    a.suggestions.clear();
                    a.message("Búsquedas borradas");
                }
                Err(e) => a.message(e.to_string()),
            }
        }
        Some(Action::Update) => a.update_tool(true),
        Some(Action::CheckApp) => a.check_app(true),
        Some(Action::Provider) => a.provider(),
        None => {}
    }
}

fn form(
    ui: &mut Ui,
    s: &mut Settings,
    connected: bool,
    working: bool,
    updates: &crate::app::AppUpdates,
) -> scroll_area::ScrollAreaOutput<Option<Action>> {
    let en = s.lang == "en";
    ScrollArea::vertical()
        .id_salt("ajustes")
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            // The viewport already excludes system insets, panel padding and the scrollbar.
            let width = viewport.width().min(860.);
            ui.set_width(width);
            ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
            let narrow = width < 560.;
            if narrow {
                ui.spacing_mut().interact_size.y = 48.;
            }
            let mut action = None;
            section(ui, if en { "Appearance" } else { "Apariencia" });
            group(ui, narrow, |ui| {
                ComboBox::from_label(if en { "Theme" } else { "Tema" })
                    .selected_text(&s.theme)
                    .show_ui(ui, |ui| {
                        for theme in ["Sistema", "Claro", "Oscuro"] {
                            ui.selectable_value(&mut s.theme, theme.into(), theme);
                        }
                    });
                ComboBox::from_label(if en { "Language" } else { "Idioma" })
                    .selected_text(if en { "English" } else { "Español (Argentina)" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.lang, "es".into(), "Español (Argentina)");
                        ui.selectable_value(&mut s.lang, "en".into(), "English");
                    });
            });
            if let Some(selected) = app_updates(ui, s, updates) { action = Some(selected); }
            section(ui, if en { "Playback" } else { "Reproducción" });
            if ui.selectable_label(s.music, format!("{}  {}", ic::HEADPHONES, if en { "Music mode · Audio only" } else { "Modo música · Solo audio" })).clicked() {
                action = Some(Action::Music);
            }
            playback(ui, s, narrow);
            section(ui, if en { "Downloads" } else { "Descargas" });
            ui.label("Carpeta de descargas");
            ui.add(Label::new(RichText::new(s.folder.to_string_lossy()).color(style::muted(ui))).wrap().selectable(true));
            if ui.button("Cambiar carpeta").clicked() {
                action = Some(Action::File("folder"));
            }
            slider(ui, "Descargas simultáneas", Slider::new(&mut s.concurrency, 1..=8));

            section(ui, if en { "Account and privacy" } else { "Cuenta y privacidad" });
            group(ui, narrow, |ui| {
                if pill(ui, if connected { "Administrar sesión" } else { "Iniciar sesión" }, false).clicked() {
                    action = Some(Action::Session);
                }
                ui.checkbox(&mut s.pause_history, "Pausar historial de reproducción");
            });
            ui.add_enabled(!s.pause_history, Checkbox::new(&mut s.sync_history, if en {
                "Sync playback progress with YouTube"
            } else {
                "Sincronizar el progreso con YouTube"
            }));
            small(ui, if en { "Your connected browser account remembers where you paused or left a video. This PC also keeps a local position." } else {
                "La cuenta del navegador conectado recuerda dónde pausaste o dejaste un video. Esta PC también guarda el punto de reproducción."
            });
            group(ui, narrow, |ui| {
                if ui.button("Borrar búsquedas locales").clicked() {
                    action = Some(Action::ClearSearches);
                }
                if ui.button("Borrar historial local").clicked() {
                    action = Some(Action::ClearHistory);
                }
            });
            section(ui, if en { "Library" } else { "Biblioteca" });
            group(ui, narrow, |ui| {
                if ui.button("Importar suscripciones").clicked() {
                    action = Some(Action::File("import"));
                }
                if ui.button("Exportar biblioteca").clicked() {
                    action = Some(Action::File("export"));
                }
                if ui.button("Restaurar copia").clicked() {
                    action = Some(Action::Restore);
                }
            });
            small(ui, "FreeTube, NewPipe y Google Takeout (JSON, DB, CSV o ZIP). La copia de biblioteca no incluye videos ni credenciales.");
            section(ui, if en { "Tools" } else { "Herramientas" });
            ui.checkbox(&mut s.update, "Actualizar yt-dlp automáticamente");
            group(ui, narrow, |ui| {
                if ui.button("Buscar actualización de yt-dlp").clicked() {
                    action = Some(Action::Update);
                }
                if ui.add_enabled(!working, Button::new("Instalar proveedor de integridad")).clicked() {
                    action = Some(Action::Provider);
                }
                if ui.button("Elegir modelo de voz").clicked() {
                    action = Some(Action::File("whisper"));
                }
            });
            if working {
                ui.spinner();
            }
            action
        })
}

fn playback(ui: &mut Ui, s: &mut Settings, narrow: bool) {
    let quality = |h: u32| {
        if h == 0 {
            "Automática".into()
        } else {
            format!("{h}p")
        }
    };
    group(ui, narrow, |ui| {
        ComboBox::from_label("Calidad por defecto")
            .selected_text(quality(s.quality))
            .show_ui(ui, |ui| {
                for h in [0, 2160, 1440, 1080, 720, 480, 360, 240, 144] {
                    ui.selectable_value(&mut s.quality, h, quality(h));
                }
            });
        ComboBox::from_label("Velocidad")
            .selected_text(format!("{}×", s.speed))
            .show_ui(ui, |ui| {
                for speed in [0.25, 0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.] {
                    ui.selectable_value(&mut s.speed, speed, format!("{speed}×"));
                }
            });
    });
    audio::settings(ui, s);
    ui.checkbox(
        &mut s.autoplay,
        "Reproducir el siguiente video automáticamente",
    );
    ui.checkbox(&mut s.captions, "Activar subtítulos al abrir un video");
    ui.horizontal(|ui| {
        let label = ui.label("Idioma de subtítulos");
        ui.add(TextEdit::singleline(&mut s.caption_lang).desired_width(52.))
            .labelled_by(label.id);
    });
    slider(
        ui,
        "Tamaño de subtítulos",
        Slider::new(&mut s.sub_size, 16..=86),
    );
    let colors = [
        ("#FFFFFF", "Blanco"),
        ("#FFFF00", "Amarillo"),
        ("#00FFFF", "Cian"),
        ("#00FF00", "Verde"),
    ];
    let selected = colors
        .iter()
        .find(|(hex, _)| *hex == s.sub_color)
        .map_or(s.sub_color.as_str(), |(_, name)| *name);
    ComboBox::from_label("Color de subtítulos")
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (hex, name) in colors {
                ui.selectable_value(&mut s.sub_color, hex.into(), name);
            }
        });
    ui.checkbox(&mut s.estimate_dislikes, "Mostrar «No me gusta» estimados")
        .on_hover_text(
            "Al abrir un video se consulta su ID en Return YouTube Dislike sin enviar tu cuenta.",
        );
    ui.checkbox(&mut s.sponsor, "Saltar segmentos de SponsorBlock");
    if s.sponsor {
        ui.horizontal_wrapped(|ui| {
            for (key, label) in [
                ("sponsor", "Patrocinios"),
                ("intro", "Introducciones"),
                ("outro", "Créditos"),
                ("selfpromo", "Autopromoción"),
                ("interaction", "Interacción"),
                ("preview", "Avances"),
                ("music_offtopic", "Interludios"),
                ("filler", "Relleno"),
            ] {
                let mut checked = s.categories.iter().any(|v| v == key);
                if ui.checkbox(&mut checked, label).changed() {
                    s.categories.retain(|v| v != key);
                    if checked {
                        s.categories.push(key.into());
                    }
                }
            }
        });
    }
}

fn app_updates(
    ui: &mut Ui,
    settings: &mut Settings,
    updates: &crate::app::AppUpdates,
) -> Option<Action> {
    let en = settings.lang == "en";
    section(ui, if en { "App updates" } else { "Actualizaciones" });
    small(ui, concat!("YT Escritorio ", env!("CARGO_PKG_VERSION")));
    ui.checkbox(
        &mut settings.update_app,
        if en {
            "Download new versions automatically"
        } else {
            "Descargar nuevas versiones automáticamente"
        },
    );
    if updates.busy {
        let progress = updates.progress();
        let text = match progress {
            0 => if en {
                "Checking for updates…"
            } else {
                "Buscando actualizaciones…"
            }
            .to_owned(),
            1..=101 => format!(
                "{} {} %",
                if en { "Downloading" } else { "Descargando" },
                progress - 1
            ),
            _ => if en {
                "Preparing the update…"
            } else {
                "Preparando la actualización…"
            }
            .to_owned(),
        };
        ui.label(text);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(350));
        return None;
    }
    if let Some(error) = &updates.error {
        ui.label(error);
    }
    if let Some(version) = &updates.ready {
        ui.label(if en {
            format!("Version {version} is ready. Reopen the app to use it.")
        } else {
            format!("La versión {version} está lista. Cerrá y volvé a abrir la app para usarla.")
        });
    } else if updates.checked && updates.error.is_none() {
        ui.label(if en {
            "You’re up to date."
        } else {
            "Tenés la última versión."
        });
    }
    ui.button(if en {
        "Check for updates"
    } else {
        "Buscar actualización"
    })
    .clicked()
    .then_some(Action::CheckApp)
}

fn group(ui: &mut Ui, narrow: bool, contents: impl FnOnce(&mut Ui)) {
    if narrow {
        ui.vertical(contents);
    } else {
        ui.horizontal_wrapped(contents);
    }
}

fn slider(ui: &mut Ui, label: &str, slider: Slider<'_>) {
    let label = ui.label(label);
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 76.).clamp(1., 240.);
        ui.add(slider).labelled_by(label.id);
    });
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(12.);
    ui.separator();
    ui.add_space(4.);
    ui.label(RichText::new(title).strong().size(18.));
    ui.add_space(4.);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_controls_fit_the_viewport_after_resize_and_scroll() {
        let ctx = Context::default();
        let mut settings = Settings {
            sponsor: true,
            folder: format!("/home/usuario/Descargas/{}", "subcarpeta".repeat(28)).into(),
            ..Default::default()
        };
        for (width, height) in [
            (390., 780.),
            (320., 640.),
            (280., 330.),
            (720., 320.),
            (1100., 800.),
        ] {
            for offset in [0., 550., 1500.] {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE.inner_margin(16))
                        .show(ctx, |ui| {
                            let available = ui.available_rect_before_wrap();
                            let out = form(ui, &mut settings, true, false, &Default::default());
                            assert!(
                                out.content_size.x <= (available.width().min(860.) + 1.),
                                "Contenido: {:?}, área: {available:?}",
                                out.content_size
                            );
                            assert!(out.inner_rect.right() <= available.right() + 1.);
                            let mut state = out.state;
                            state.offset.y = offset;
                            state.store(ctx, out.id);
                        });
                });
            }
        }
    }
}
