use super::*;
use crate::downloads::Download;
use egui_extras::{Column, TableBuilder};
pub fn lists(a: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.heading("Playlists");
        if pill(ui, format!("{}  Crear playlist", ic::PLUS), false).clicked() {
            a.input.clear();
            a.dialog = Dialog::Create;
        }
    });
    ui.add_space(8.);
    ScrollArea::vertical().show(ui, |ui| {
        for l in a.lists.clone() {
            ui.horizontal(|ui| {
                let glyph = match l.system.as_str() {
                    "later" => ic::CLOCK,
                    "liked" => ic::THUMBS_UP,
                    _ => ic::QUEUE,
                };
                ui.label(RichText::new(glyph).size(30.));
                ui.vertical(|ui| {
                    if ui
                        .add(Button::new(RichText::new(&l.name).size(17.).strong()).frame(false))
                        .clicked()
                    {
                        a.navigate(Route::List(l.id));
                    }
                    small(
                        ui,
                        &format!(
                            "{} videos · {}",
                            l.count,
                            if l.remote.is_some() {
                                "YouTube"
                            } else {
                                "Biblioteca local"
                            }
                        ),
                    );
                });
                if l.system.is_empty() {
                    ui.menu_button(ic::DOTS_THREE, |ui| {
                        if ui.button("Cambiar nombre").clicked() {
                            a.input = l.name.clone();
                            a.dialog = Dialog::Rename(l.clone());
                            ui.close();
                        }
                        if ui.button("Borrar playlist").clicked() {
                            a.dialog = Dialog::Delete(l.clone());
                            ui.close();
                        }
                    });
                }
                if a.api.account.active()
                    && let Some(id) =
                        l.remote
                            .as_deref()
                            .or(match (a.api.account.web(), l.system.as_str()) {
                                (true, "later") => Some("WL"),
                                (_, "liked") => Some("LL"),
                                _ => None,
                            })
                    && ui.link("Ver en la cuenta").clicked()
                {
                    a.navigate(Route::RemoteList {
                        id: id.to_owned(),
                        title: l.name.clone(),
                    });
                }
            });
            ui.separator();
        }
        if a.api.account.active() {
            ui.add_space(10.);
            ui.heading("En tu cuenta");
            let items = a.page.items.clone();
            for c in items {
                if c.kind == Kind::Playlist
                    && row(ui, &mut a.images, &c, 142., 0., &a.settings.lang)
                {
                    a.open(c);
                }
            }
            if a.page_busy {
                ui.spinner();
            } else if !a.page_error.is_empty() {
                ui.label(&a.page_error);
                if ui.button("Reintentar").clicked() {
                    if a.page.next.is_empty() {
                        a.reload();
                    } else {
                        a.more();
                    }
                }
            } else if !a.page.next.is_empty() {
                if ui.button("Cargar más playlists").clicked() {
                    a.more();
                }
            } else if a.page.items.is_empty() {
                small(ui, "YouTube no devolvió playlists para esta cuenta.");
            }
        }
    });
}
pub fn downloads(a: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.heading("Descargas");
        if pill(ui, format!("{}  Abrir archivo", ic::FOLDER_OPEN), false).clicked() {
            a.open_local_file();
        }
    });
    ui.add_space(4.);
    small(ui, &a.settings.folder.display().to_string());
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui| {
        for (key, label) in [
            ("", "Todas"),
            ("running", "En curso"),
            ("queued", "En cola"),
            ("paused", "Pausadas"),
            ("done", "Completas"),
            ("error", "Con error"),
            ("canceled", "Canceladas"),
        ] {
            if chip(ui, label, a.status_filter == key).clicked() {
                a.status_filter = key.into();
            }
        }
    });
    ui.add_space(10.);
    if !a.page_error.is_empty() {
        ui.label(&a.page_error);
        if ui.button("Reintentar").clicked() {
            a.refresh_jobs();
        }
        return;
    }
    let jobs: Vec<_> = a
        .jobs
        .iter()
        .filter(|d| a.status_filter.is_empty() || a.status_filter == d.state)
        .cloned()
        .collect();
    if jobs.is_empty() {
        empty(
            ui,
            ic::DOWNLOAD_SIMPLE,
            "No hay descargas en esta vista",
            "Elegí Descargar debajo de un video para verlo sin conexión.",
        );
        return;
    }
    let wide = ui.available_width() >= 660.;
    TableBuilder::new(ui)
        .column(Column::remainder().at_least(125.))
        .column(Column::exact(if wide { 184. } else { 107. }))
        .column(Column::exact(if wide { 108. } else { 79. }))
        .header(30., |mut h| {
            for label in ["Video", "Estado", "Acciones"] {
                h.col(|ui| {
                    ui.strong(label);
                });
            }
        })
        .body(|body| {
            body.rows(79., jobs.len(), |mut row| {
                let j = &jobs[row.index()];
                row.col(|ui| {
                    ui.horizontal_top(|ui| {
                        if wide {
                            thumb(
                                ui,
                                &mut a.images,
                                &j.card,
                                if j.card.kind == Kind::Short {
                                    vec2(36., 64.)
                                } else {
                                    vec2(96., 54.)
                                },
                                0.,
                                &a.settings.lang,
                            );
                        }
                        ui.vertical(|ui| {
                            ui.add(Label::new(&j.card.title).truncate());
                            small(ui, &j.preset);
                            if let (Some(x), Some(y)) = (j.start, j.end) {
                                small(ui, &format!("{} – {}", clock(x), clock(y)));
                            }
                        });
                    });
                });
                row.col(|ui| {
                    ui.vertical(|ui| {
                        ui.label(state(&j.state));
                        if j.state == "running" || j.state == "paused" {
                            let p = &j.progress;
                            ui.add(
                                ProgressBar::new(if p.total == 0 {
                                    0.
                                } else {
                                    p.bytes as f32 / p.total as f32
                                })
                                .show_percentage(),
                            );
                            small(
                                ui,
                                &format!(
                                    "{:.1}/{:.1} MiB · {:.1} MiB/s · {}",
                                    mib(p.bytes as f64),
                                    mib(p.total as f64),
                                    mib(p.speed),
                                    clock(p.eta)
                                ),
                            );
                        }
                        if j.state == "error" {
                            ui.add(Label::new(&j.error).truncate())
                                .on_hover_text(&j.error);
                        }
                    });
                });
                row.col(|ui| {
                    job_actions(a, ui, j);
                });
            });
        });
}
fn mib(n: f64) -> f64 {
    n / 1048576.
}
fn state(s: &str) -> &str {
    match s {
        "running" => "En curso",
        "queued" => "En cola",
        "paused" => "Pausada",
        "canceled" => "Cancelada",
        "done" => "Completa",
        "error" => "Error",
        _ => s,
    }
}
fn job_actions(a: &mut App, ui: &mut Ui, j: &Download) {
    let mut change = None;
    ui.horizontal(|ui| {
        if j.state == "done" {
            if icon(ui, ic::PLAY, "Reproducir sin conexión").clicked()
                && let Some(f) = &j.file
            {
                if std::path::Path::new(f).is_file() {
                    a.open_video(j.card.clone(), Some(f.clone()));
                } else {
                    a.message("No se encontró el archivo. Volvé a descargar el video.");
                }
            }
        } else {
            if matches!(j.state.as_str(), "running" | "queued") {
                if icon(ui, ic::PAUSE, "Pausar descarga").clicked() {
                    change = Some("paused");
                }
            } else if icon(ui, ic::ARROW_CLOCKWISE, "Reanudar o reintentar").clicked() {
                change = Some("queued");
            }
            if j.state != "canceled" && icon(ui, ic::X, "Cancelar descarga").clicked() {
                change = Some("canceled");
            }
        }
    });
    if let Some(s) = change {
        let r = a.queue.state(&a.db, j.id, s);
        a.feedback(r);
        a.refresh_jobs();
    }
}
