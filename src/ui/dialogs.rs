use super::*;
use crate::{downloads::PRESETS, resources};

fn panel(
    ctx: &Context,
    safe: Rect,
    title: &str,
    contents: impl FnOnce(&mut Ui),
) -> egui::ModalResponse<bool> {
    let gutter = 16.;
    let frame = Frame::popup(&ctx.style())
        .corner_radius(16)
        .inner_margin(16);
    let margins = frame.total_margin().sum();
    let width = (safe.width() - 2. * gutter - margins.x).clamp(1., 406.);
    let height = (safe.height() - 2. * gutter - margins.y).max(1.);
    let id = Id::new(("diálogo", title));
    let area = Modal::default_area(id)
        .constrain_to(safe)
        .default_width(width + margins.x);
    Modal::new(id).area(area).frame(frame).show(ctx, |ui| {
        ui.set_width(width);
        // An Area remembers its previous height; allow the form to grow when OAuth opens.
        ui.set_max_height(height);
        ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
        let header = ui.horizontal(|ui| {
            let title_width = (width - 48. - ui.spacing().item_spacing.x).max(1.);
            ui.allocate_ui_with_layout(
                vec2(title_width, 48.),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(title_width);
                    ui.add(Label::new(RichText::new(title).size(20.).strong()).wrap());
                },
            );
            let close = ui.add_sized(
                [48., 48.],
                Button::new(RichText::new(ic::X).size(21.)).frame(false),
            );
            close.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Cerrar"));
            close.on_hover_text("Cerrar").clicked()
        });
        let available_height = height - header.response.rect.height() - ui.spacing().item_spacing.y;
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .min_scrolled_height(0.)
            .max_height(available_height.max(1.))
            .show(ui, |ui| {
                ui.spacing_mut().text_edit_width = ui.available_width();
                contents(ui);
            });
        header.inner
    })
}

pub fn show(a: &mut App, ctx: &Context, safe: Rect) {
    let d = a.dialog.clone();
    let title = match &d {
        Dialog::None => return,
        Dialog::Session => "Cuenta de YouTube",
        Dialog::Save(_) => "Guardar en playlist",
        Dialog::Download(_) => "Descargar",
        Dialog::Create => "Crear playlist",
        Dialog::Rename(_) => "Cambiar nombre",
        Dialog::Delete(_) => "Borrar playlist",
        Dialog::ClearHistory => "Borrar historial",
        Dialog::Restore => "Restaurar biblioteca",
        Dialog::Report(_) => "Reportar video",
        Dialog::Voice => "Buscar por voz",
    };
    let response = panel(ctx, safe, title, |ui| {
        ui.add_enabled_ui(!a.working, |ui| body(a, d, ui));
        if a.working {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Procesando…");
            });
        }
    });
    if response.inner || response.should_close() {
        a.dialog = Dialog::None;
    }
}

const MOBILE_SESSION_HELP: &str = "Elegí un archivo de cookies de YouTube en formato Netscape. Se guarda en el espacio privado de la aplicación.";

fn session(a: &mut App, ui: &mut Ui) {
    if a.api.account.active() {
        ui.label("La cuenta está conectada.");
        if ui.button("Cerrar sesión").clicked() {
            a.logout();
            a.dialog = Dialog::None;
        }
        ui.separator();
    } else {
        ui.label("Podés mirar videos, seguir canales y guardar playlists en este equipo sin iniciar sesión.");
        if a.youtube_link().is_some() {
            if ui.button("Abrir este video en YouTube ↗").clicked() {
                a.open_in_youtube();
            }
            small(
                ui,
                "Para comentar o dar Me gusta con tu cuenta de YouTube. Se abre fuera de esta app.",
            );
        } else if cfg!(target_os = "android") {
            if ui
                .add(Button::new("Abrir mi biblioteca en YouTube ↗").min_size(vec2(0., 48.)))
                .clicked()
            {
                a.open_in_youtube();
            }
            small(
                ui,
                "Se abre YouTube con la cuenta que uses allí. Tu sesión no se copia a YT Escritorio.",
            );
        }
        ui.add_space(4.);
    }
    if cfg!(target_os = "android") {
        CollapsingHeader::new("Conectar una sesión dentro de la app").show(ui, |ui| {
            ui.add(Label::new(MOBILE_SESSION_HELP).wrap());
            if ui
                .add(Button::new("Importar archivo de sesión").min_size(vec2(0., 48.)))
                .clicked()
            {
                a.login_browser("import".into());
            }
            manual_oauth(a, ui);
        });
    } else {
        ui.strong("Conectar con tu navegador");
        ui.label("Elegí el navegador donde ya iniciaste sesión en YouTube. La app usará esa sesión en este equipo.");
        ui.horizontal_wrapped(|ui| {
            for (id, name) in [
                ("firefox", "Firefox"),
                ("chrome", "Chrome"),
                ("edge", "Edge"),
                ("brave", "Brave"),
            ] {
                if pill(ui, name, false).clicked() {
                    a.login_browser(id.into());
                }
            }
        });
        manual_oauth(a, ui);
    }
    if !a.api.account.active() && ui.button("Seguir sin cuenta").clicked() {
        a.dialog = Dialog::None;
    }
}

fn manual_oauth(a: &mut App, ui: &mut Ui) {
    CollapsingHeader::new("Conectar con Google OAuth").show(ui, |ui| {
        ui.label("Necesitás una credencial de aplicación de escritorio con YouTube Data API v3 habilitada.");
        let width = ui.available_width();
        ui.add(TextEdit::singleline(&mut a.oauth_id).desired_width(width).hint_text("ID de cliente"));
        ui.add(TextEdit::singleline(&mut a.oauth_secret).desired_width(width).password(true).hint_text("Secreto de cliente"));
        if ui.add_enabled(!a.oauth_id.trim().is_empty(), Button::new("Autorizar con Google")).clicked() {
            a.login_oauth();
        }
    });
}

fn body(a: &mut App, d: Dialog, ui: &mut Ui) {
    match d {
        Dialog::None => {}
        Dialog::Session => session(a, ui),
        Dialog::Save(c) => {
            for l in a.lists.clone() {
                let mut checked = a.db.contains(l.id, &c.id).unwrap_or(false);
                if ui.checkbox(&mut checked, &l.name).changed() {
                    a.save_item(l, c.clone(), checked);
                }
            }
            ui.separator();
            if ui.button("Crear playlist").clicked() {
                a.input.clear();
                a.dialog = Dialog::Create;
            }
        }
        Dialog::Download(c) => {
            ui.strong(&c.title);
            if let Some(m) = a.watch.as_ref().and_then(|w| w.media.as_ref())
                && m.card.id == c.id
                && m.size > 0
            {
                small(
                    ui,
                    &format!(
                        "Tamaño estimado del formato original: {:.1} MiB",
                        m.size as f64 / 1048576.
                    ),
                );
            }
            ComboBox::from_label("Formato")
                .selected_text(&a.preset)
                .show_ui(ui, |ui| {
                    for p in PRESETS {
                        ui.selectable_value(&mut a.preset, p.into(), p);
                    }
                });
            ui.checkbox(&mut a.range, "Descargar solo un fragmento");
            if a.range {
                ui.horizontal(|ui| {
                    ui.label("Desde");
                    ui.add(
                        TextEdit::singleline(&mut a.from)
                            .desired_width(60.)
                            .hint_text("0:00"),
                    );
                    ui.label("Hasta");
                    ui.add(
                        TextEdit::singleline(&mut a.to)
                            .desired_width(60.)
                            .hint_text("1:30"),
                    );
                });
            }
            small(ui, &a.settings.folder.display().to_string());
            if pill(ui, "Agregar a la cola", true).clicked() {
                let range = if a.range {
                    let parse = |x: &str| timecode(x).or_else(|| x.parse().ok());
                    match (parse(&a.from), parse(&a.to)) {
                        (Some(x), Some(y)) => Some((x, y)),
                        _ => {
                            a.message("Ingresá inicio y fin en segundos o m:ss");
                            return;
                        }
                    }
                } else {
                    None
                };
                let r = a.queue.add(&a.db, &c, &a.preset, &a.settings.folder, range);
                if a.feedback(r).is_some() {
                    a.dialog = Dialog::None;
                    a.message("Video agregado a Descargas");
                }
            }
        }
        Dialog::Create | Dialog::Rename(_) => {
            ui.label("Nombre");
            ui.text_edit_singleline(&mut a.input);
            if ui
                .add_enabled(!a.input.trim().is_empty(), Button::new("Guardar"))
                .clicked()
            {
                a.edit_list(
                    if let Dialog::Rename(l) = d {
                        Some(l)
                    } else {
                        None
                    },
                    false,
                );
            }
        }
        Dialog::Delete(l) => {
            ui.label(format!(
                "¿Querés borrar «{}»? Los archivos descargados se conservan.",
                l.name
            ));
            if ui.button("Borrar playlist").clicked() {
                a.edit_list(Some(l), true);
            }
        }
        Dialog::ClearHistory => {
            ui.label(
                "Se borrarán los videos vistos y sus posiciones de reanudación en este equipo.",
            );
            if ui.button("Borrar historial local").clicked() {
                let r = a.db.clear_history(None);
                if a.feedback(r).is_some() {
                    a.history.clear();
                    a.reload();
                    a.dialog = Dialog::None;
                }
            }
        }
        Dialog::Restore => {
            ui.label("La copia reemplazará la biblioteca y los ajustes de este equipo.");
            if ui.button("Elegir copia para restaurar").clicked() {
                a.dialog = Dialog::None;
                a.file_action("restore");
            }
        }
        Dialog::Report(id) => {
            ui.label("Elegí el motivo de tu denuncia.");
            for (k, label) in &a.reasons {
                ui.radio_value(&mut a.reason, k.clone(), label);
            }
            if ui
                .add_enabled(!a.reason.is_empty(), Button::new("Enviar denuncia"))
                .clicked()
            {
                let (api, reason) = (a.api.clone(), a.reason.clone());
                a.operation(async move {
                    api.report(&id, &reason).await?;
                    Ok("Denuncia enviada".into())
                });
                a.dialog = Dialog::None;
            }
        }
        Dialog::Voice => {
            ui.label("Grabá hasta seis segundos. La transcripción se procesa en tu equipo.");
            small(
                ui,
                "La primera vez se descarga el modelo multilingüe de Whisper (74 MiB).",
            );
            if ui.button("Grabar búsqueda").clicked() {
                let (p, h, s) = (a.paths.clone(), a.api.http.clone(), a.settings.clone());
                a.working = true;
                a.task(
                    async move { resources::dictate(&p, &h, &s).await },
                    |a, r| {
                        a.working = false;
                        match r {
                            Ok(q) => {
                                a.dialog = Dialog::None;
                                a.search(q);
                            }
                            Err(e) => a.message(e),
                        }
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_dialog_stays_inside_the_visible_phone_area() {
        let ctx = Context::default();
        let mut client_id = String::new();
        for (width, height, left, top, right, bottom) in [
            (390., 800., 0., 24., 0., 24.),
            (320., 640., 0., 24., 0., 24.),
            (280., 640., 0., 24., 0., 355.),
            (720., 320., 36., 0., 24., 20.),
        ] {
            let safe = Rect::from_min_max(pos2(left, top), pos2(width - right, height - bottom));
            // The same open modal is relaid out on rotation and on keyboard resize.
            for pass in 0..4 {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    let mut fields = Vec::new();
                    let response = panel(ctx, safe, "Cuenta de YouTube", |ui| {
                        fields.push(ui.add(Label::new(MOBILE_SESSION_HELP).wrap()).rect);
                        fields.push(ui.button("Importar archivo de sesión").rect);
                        CollapsingHeader::new("Conectar con Google OAuth")
                            .default_open(true)
                            .show(ui, |ui| {
                                fields.push(
                                    ui.add(
                                        TextEdit::singleline(&mut client_id)
                                            .desired_width(ui.available_width()),
                                    )
                                    .rect,
                                );
                            });
                    });
                    if pass == 3 {
                        let outer = response.response.rect;
                        assert!(
                            safe.shrink(15.).contains_rect(outer),
                            "Diálogo {outer:?}, área visible {safe:?}"
                        );
                        assert!((outer.center() - safe.center()).length() < 2.);
                        assert_eq!(fields.len(), 3);
                        for field in fields {
                            assert!(
                                field.left() >= outer.left() + 15.
                                    && field.right() <= outer.right() - 15.,
                                "Control {field:?}, diálogo {outer:?}"
                            );
                            if safe.height() > 400. {
                                assert!(
                                    outer.shrink(12.).contains_rect(field),
                                    "Control recortado {field:?}, diálogo {outer:?}"
                                );
                            }
                        }
                    }
                });
            }
        }
    }
}
