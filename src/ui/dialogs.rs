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

fn session(a: &mut App, ui: &mut Ui) {
    use crate::app::LoginStatus;
    let en = a.settings.lang == "en";
    let status = a.login_status().label(en);
    if let Some(label) = &status {
        ui.horizontal(|ui| {
            if matches!(a.login_status(), LoginStatus::Connecting(_)) {
                ui.spinner();
            }
            ui.strong(label);
        });
    }
    match a.login_status() {
        LoginStatus::Retrying { error, .. } => {
            ui.label(error);
            small(
                ui,
                if en {
                    "The app will try again automatically."
                } else {
                    "Se volverá a intentar automáticamente."
                },
            );
            if ui
                .button(if en { "Retry now" } else { "Reintentar ahora" })
                .clicked()
            {
                a.restore_browser();
            }
        }
        LoginStatus::Failed(error) => {
            ui.label(error);
        }
        _ => {}
    }
    if a.api.account.active() {
        if let Some(name) = crate::account::browser_name(a.api.account.browser_source()) {
            ui.label(if en {
                format!("Connected to {name}.")
            } else {
                format!("Sesión conectada con {name}.")
            });
        } else {
            ui.label("La cuenta está conectada.");
        }
        if ui.button("Cerrar sesión").clicked() {
            a.logout();
            a.dialog = Dialog::None;
        }
        ui.separator();
    } else if status.is_none() {
        ui.label("Podés mirar videos, seguir canales y guardar playlists en este equipo sin iniciar sesión.");
        if a.youtube_link().is_some() {
            if ui.button("Abrir este video en YouTube ↗").clicked() {
                a.open_in_youtube();
            }
            small(
                ui,
                "Para comentar o dar Me gusta con tu cuenta de YouTube. Se abre fuera de esta app.",
            );
        }
        ui.add_space(4.);
    }
    ui.strong("Conectar con tu navegador");
    ui.label(if en {
        "Choose the browser where you use YouTube. The app will remember it next time."
    } else {
        "Elegí el navegador donde usás YouTube. La app lo recordará la próxima vez."
    });
    ui.horizontal_wrapped(|ui| {
        for (id, name) in [
            ("firefox", "Firefox"),
            ("chrome", "Chrome"),
            ("edge", "Edge"),
            ("brave", "Brave"),
        ] {
            let connecting =
                matches!(a.login_status(), LoginStatus::Connecting(current) if *current == name);
            if ui
                .add_enabled_ui(!connecting, |ui| pill(ui, name, connecting))
                .inner
                .clicked()
            {
                a.login_browser(id.into());
            }
        }
    });
    manual_oauth(a, ui);
    if !a.api.account.active() {
        if !a.settings.browser.is_empty() {
            if ui
                .button(if en {
                    "Forget browser and continue signed out"
                } else {
                    "Olvidar navegador y seguir sin cuenta"
                })
                .clicked()
            {
                a.logout();
            }
        } else if ui.button("Seguir sin cuenta").clicked() {
            if !matches!(a.login_status(), LoginStatus::Idle) {
                a.logout();
            }
            a.dialog = Dialog::None;
        }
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
                let current = a
                    .watch
                    .as_ref()
                    .filter(|w| w.card.id == c.id && a.api.account.active() && l.system == "liked")
                    .and_then(|w| w.info.rating);
                let mut checked = current
                    .map(|vote| vote == Rating::Like)
                    .unwrap_or_else(|| a.db.contains(l.id, &c.id).unwrap_or(false));
                if ui
                    .add_enabled(!a.working, Checkbox::new(&mut checked, &l.name))
                    .changed()
                {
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
            for job in a
                .jobs
                .iter()
                .filter(|j| j.card.id == c.id && j.state != "canceled")
                .take(3)
            {
                let mut label = format!("{} · {}", job.preset, super::library::state(&job.state));
                if let (Some(start), Some(end)) = (job.start, job.end) {
                    label.push_str(&format!(" · {} – {}", clock(start), clock(end)));
                }
                if job.state == "running" && job.progress.total > 0 {
                    label.push_str(&format!(
                        " · {:.0}%",
                        100. * job.progress.bytes as f64 / job.progress.total as f64
                    ));
                }
                small(ui, &label);
            }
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
            let mut range = None;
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
                use crate::downloads::clip_time;
                range = clip_time(&a.from)
                    .zip(clip_time(&a.to))
                    .filter(|(x, y)| y > x);
                if let Some((x, y)) = range {
                    small(ui, &format!("Duración: {:.2} s", y - x));
                    small(
                        ui,
                        "Si falla el corte directo, se descargará el original temporalmente.",
                    );
                } else {
                    small(
                        ui,
                        "Indicá inicio y fin en segundos o m:ss. El fin debe ser posterior.",
                    );
                }
            }
            small(ui, &a.settings.folder.display().to_string());
            if ui
                .add_enabled_ui(!a.range || range.is_some(), |ui| {
                    pill(
                        ui,
                        if a.range {
                            "Descargar fragmento"
                        } else {
                            "Agregar a la cola"
                        },
                        true,
                    )
                })
                .inner
                .clicked()
            {
                let r = a.queue.add(&a.db, &c, &a.preset, &a.settings.folder, range);
                if a.feedback(r).is_some() {
                    a.dialog = Dialog::None;
                    a.refresh_jobs();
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
