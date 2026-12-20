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
    ui.add(
        Label::new(RichText::new(a.settings.folder.display().to_string()).color(style::muted(ui)))
            .truncate(),
    )
    .on_hover_text(a.settings.folder.display().to_string());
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
            let count = a
                .jobs
                .iter()
                .filter(|j| key.is_empty() || j.state == key)
                .count();
            let caption = if count > 0 {
                format!("{label}  {count}")
            } else {
                label.to_owned()
            };
            if chip(ui, &caption, a.status_filter == key).clicked() {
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
            if a.jobs.is_empty() {
                "Debajo del video, elegí … → Descargar para verlo sin conexión."
            } else {
                "Elegí Todas para ver el resto de las descargas."
            },
        );
        return;
    }
    let wide = ui.available_width() >= 710.;
    let compact = ui.available_width() < 550.;
    let status = if compact { 104. } else { 192. };
    let actions = if wide { 148. } else { 80. };
    // A remainder column remembers the previous title width after a resize.
    let title = ui.available_width()
        - status
        - actions
        - 2. * ui.spacing().item_spacing.x
        - ui.spacing().scroll.allocated_width();
    TableBuilder::new(ui)
        .column(Column::exact(title.max(64.)))
        .column(Column::exact(status))
        .column(Column::exact(actions))
        .header(30., |mut h| {
            for label in ["Video", "Estado", "Acciones"] {
                h.col(|ui| {
                    ui.strong(label);
                });
            }
        })
        .body(|body| {
            body.rows(100., jobs.len(), |mut row| {
                let j = &jobs[row.index()];
                row.col(|ui| {
                    ui.horizontal_top(|ui| {
                        if wide && !j.card.thumb.is_empty() {
                            thumb(
                                ui,
                                &mut a.images,
                                &j.card,
                                if j.card.kind == Kind::Short {
                                    vec2(45., 80.)
                                } else {
                                    vec2(144., 81.)
                                },
                                0.,
                                &a.settings.lang,
                            );
                        }
                        ui.vertical(|ui| {
                            ui.add(
                                Label::new(RichText::new(&j.card.title).strong().size(15.))
                                    .truncate(),
                            )
                            .on_hover_text(&j.card.title);
                            let mut info = j.preset.clone();
                            if !j.card.channel.is_empty() {
                                info.push_str("  ·  ");
                                info.push_str(&j.card.channel);
                            }
                            ui.add(
                                Label::new(RichText::new(&info).color(style::muted(ui))).truncate(),
                            )
                            .on_hover_text(info);
                            if let Some(file) = &j.file {
                                let name = std::path::Path::new(file)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy();
                                ui.add(
                                    Label::new(
                                        RichText::new(name.as_ref())
                                            .small()
                                            .color(style::muted(ui)),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(file);
                            }
                            if let (Some(x), Some(y)) = (j.start, j.end) {
                                small(ui, &format!("{} – {}", clock(x), clock(y)));
                            }
                        });
                    });
                });
                row.col(|ui| {
                    ui.vertical(|ui| {
                        let (glyph, color) = match j.state.as_str() {
                            "done" => (
                                ic::CHECK_CIRCLE,
                                if ui.visuals().dark_mode {
                                    Color32::from_rgb(84, 211, 145)
                                } else {
                                    Color32::from_rgb(10, 112, 61)
                                },
                            ),
                            "running" => (ic::DOWNLOAD_SIMPLE, ui.visuals().hyperlink_color),
                            "error" => (ic::WARNING_CIRCLE, ui.visuals().error_fg_color),
                            "paused" => (ic::PAUSE, style::muted(ui)),
                            "canceled" => (ic::X, style::muted(ui)),
                            _ => (ic::CLOCK, style::muted(ui)),
                        };
                        let ratio = j.progress.ratio().unwrap_or_default();
                        let status_text = state(j);
                        ui.add(
                            Label::new(
                                RichText::new(format!("{glyph}  {status_text}"))
                                    .color(color)
                                    .strong(),
                            )
                            .truncate(),
                        );
                        if j.state == "running" || j.state == "paused" {
                            let p = &j.progress;
                            ui.add(ProgressBar::new(ratio).desired_height(7.));
                            if p.bytes > 0 {
                                let mut size = format!("{:.1}", mib(p.bytes as f64));
                                if !compact && p.total > 0 {
                                    size.push_str(&format!(" de {:.1}", mib(p.total as f64)));
                                }
                                small(ui, &format!("{size} MiB"));
                            }
                            if j.state == "running" && p.speed > 0. {
                                let mut speed = format!("{:.1} MiB/s", mib(p.speed));
                                if !compact && p.eta > 0. {
                                    speed.push_str(&format!(" · faltan {}", clock(p.eta)));
                                }
                                small(ui, &speed);
                            }
                        }
                        if j.state == "error" {
                            ui.add(Label::new(&j.error).truncate())
                                .on_hover_text(&j.error);
                        }
                    });
                });
                row.col(|ui| {
                    job_actions(a, ui, j, wide);
                });
            });
        });
}
fn mib(n: f64) -> f64 {
    n / 1048576.
}
pub(super) fn state(job: &Download) -> String {
    let label = match job.state.as_str() {
        "running" => job.progress.label(),
        "queued" => "En cola",
        "paused" => "Pausada",
        "canceled" => "Cancelada",
        "done" => "Descargado",
        "error" => "Error",
        s => s,
    };
    match job.state.as_str() {
        "done" => format!("100 % · {label}"),
        "running" | "paused" => {
            format!(
                "{:.0} % · {label}",
                job.progress.ratio().unwrap_or_default() * 100.
            )
        }
        _ => label.to_owned(),
    }
}
fn job_actions(a: &mut App, ui: &mut Ui, j: &Download, wide: bool) {
    let mut change = None;
    ui.horizontal(|ui| {
        if j.state == "done" {
            let play = if wide {
                pill(ui, format!("{}  Reproducir", ic::PLAY), false)
            } else {
                icon(ui, ic::PLAY, "Reproducir sin conexión")
            };
            if play.clicked()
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
