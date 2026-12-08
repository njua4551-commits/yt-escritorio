use super::*;
use crate::{api::Api, downloads::Download};
use egui_extras::{Column, TableBuilder};
pub fn lists(a: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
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
                if a.api.account.web()
                    && let Some(id) = l.remote.clone().or_else(|| match l.system.as_str() {
                        "later" => Some("WL".into()),
                        "liked" => Some("LL".into()),
                        _ => None,
                    })
                    && ui.link("Ver en la cuenta").clicked()
                {
                    a.navigate(Route::RemoteList(id));
                }
            });
            ui.separator();
        }
        if a.api.account.active() {
            ui.add_space(10.);
            ui.heading("En tu cuenta");
            let items = a.page.items.clone();
            for c in items {
                if c.kind == Kind::Playlist && row(ui, &mut a.images, &c, 142., 0.) {
                    a.open(c);
                }
            }
            if a.page_busy {
                ui.spinner();
            }
            if !a.page_error.is_empty() {
                ui.label(&a.page_error);
                if ui.button("Reintentar").clicked() {
                    a.reload();
                }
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
                            thumb(ui, &mut a.images, &j.card, vec2(96., 54.), 0.);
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
pub fn settings(a: &mut App, ui: &mut Ui) {
    let en = a.settings.lang == "en";
    ui.heading(if en { "Settings" } else { "Ajustes" });
    ui.add_space(8.);
    ScrollArea::vertical().id_salt("ajustes").auto_shrink([false,false]).show(ui,|ui|{
        ui.set_max_width(860.);let old=serde_json::to_string(&a.settings).unwrap_or_default();
        let captions=(a.settings.sub_size,a.settings.sub_color.clone());
        section(ui,if en{"Appearance"}else{"Apariencia"});
        ui.horizontal_wrapped(|ui|{
            ComboBox::from_label(if en{"Theme"}else{"Tema"}).selected_text(&a.settings.theme).show_ui(ui,|ui|{for t in ["Sistema","Claro","Oscuro"]{ui.selectable_value(&mut a.settings.theme,t.into(),t);}});
            let lang=a.settings.lang.clone();ComboBox::from_label(if en{"Language"}else{"Idioma"}).selected_text(if en{"English"}else{"Español (Argentina)"}).show_ui(ui,|ui|{
                ui.selectable_value(&mut a.settings.lang,"es".into(),"Español (Argentina)");ui.selectable_value(&mut a.settings.lang,"en".into(),"English");});
            if a.settings.lang!=lang && let Ok(api)=Api::new(a.api.account.clone(),&a.settings.lang){a.api=api;}
        });
        section(ui,if en{"Playback"}else{"Reproducción"});
        if ui.selectable_label(a.settings.music,format!("{}  {}",ic::HEADPHONES,if en{"Music mode · Audio only"}else{"Modo música · Solo audio"})).clicked(){a.music_mode();}
        ui.horizontal_wrapped(|ui|{
            ComboBox::from_label("Calidad por defecto").selected_text(quality(a.settings.quality)).show_ui(ui,|ui|{for h in [0,2160,1440,1080,720,480,360,240,144]{ui.selectable_value(&mut a.settings.quality,h,quality(h));}});
            ComboBox::from_label("Velocidad").selected_text(format!("{}×",a.settings.speed)).show_ui(ui,|ui|{for s in [0.25,0.5,0.75,1.,1.25,1.5,1.75,2.]{ui.selectable_value(&mut a.settings.speed,s,format!("{s}×"));}});
        });ui.checkbox(&mut a.settings.autoplay,"Reproducir el siguiente video automáticamente");ui.checkbox(&mut a.settings.captions,"Activar subtítulos al abrir un video");
        ui.horizontal_wrapped(|ui|{ui.label("Idioma de subtítulos");ui.add(TextEdit::singleline(&mut a.settings.caption_lang).desired_width(52.));
            ui.add(Slider::new(&mut a.settings.sub_size,16..=86).text("Tamaño"));ComboBox::from_label("Color").selected_text(&a.settings.sub_color).show_ui(ui,|ui|{
                for(hex,n)in[("#FFFFFF","Blanco"),("#FFFF00","Amarillo"),("#00FFFF","Cian"),("#00FF00","Verde")]{ui.selectable_value(&mut a.settings.sub_color,hex.into(),n);}});});
        ui.checkbox(&mut a.settings.sponsor,"Saltar segmentos de SponsorBlock");if a.settings.sponsor{ui.horizontal_wrapped(|ui|{
            for(k,n)in[("sponsor","Patrocinios"),("intro","Introducciones"),("outro","Créditos"),("selfpromo","Autopromoción"),("interaction","Interacción"),("preview","Avances"),("music_offtopic","Interludios"),("filler","Relleno")]{
                let mut checked=a.settings.categories.iter().any(|v|v==k);if ui.checkbox(&mut checked,n).changed(){a.settings.categories.retain(|v|v!=k);if checked{a.settings.categories.push(k.into());}}}
        });}
        section(ui,if en{"Downloads"}else{"Descargas"});ui.horizontal_wrapped(|ui|{ui.label(a.settings.folder.display().to_string());if pill(ui,"Cambiar carpeta",false).clicked(){a.file_action("folder");}});
        ui.add(Slider::new(&mut a.settings.concurrency,1..=8).text("Descargas simultáneas"));
        section(ui,if en{"Account and privacy"}else{"Cuenta y privacidad"});ui.horizontal_wrapped(|ui|{
            if pill(ui,if a.api.account.active(){"Administrar sesión"}else{"Iniciar sesión"},false).clicked(){a.dialog=Dialog::Session;}
            ui.checkbox(&mut a.settings.pause_history,"Pausar historial de reproducción");});
        ui.horizontal_wrapped(|ui|{if ui.button("Borrar búsquedas locales").clicked(){let r=a.db.0.execute("DELETE FROM searches",[]);match r{Ok(_)=>{a.suggestions.clear();a.message("Búsquedas borradas");},Err(e)=>a.message(e.to_string())}}
            if ui.button("Borrar historial de reproducción").clicked(){a.dialog=Dialog::ClearHistory;}});
        section(ui,if en{"Library"}else{"Biblioteca"});ui.horizontal_wrapped(|ui|{if ui.button("Importar suscripciones").clicked(){a.file_action("import");}
            if ui.button("Exportar biblioteca").clicked() {
                a.file_action("export");
            }
            if ui.button("Restaurar copia").clicked() {
                a.dialog = Dialog::Restore;
            }
        });
        small(ui,"FreeTube, NewPipe y Google Takeout (JSON, DB, CSV o ZIP). La copia de biblioteca no incluye archivos de video ni credenciales.");
        section(ui,if en{"Tools"}else{"Herramientas"});ui.checkbox(&mut a.settings.update,"Actualizar yt-dlp automáticamente");
        ui.horizontal_wrapped(|ui|{if ui.button("Buscar actualización de yt-dlp").clicked(){a.update_tool(true);}
            #[cfg(not(target_os="android"))]{
                if ui.add_enabled(!a.working,Button::new("Instalar proveedor de integridad")).clicked(){a.provider();}
                if ui.button("Elegir modelo de voz").clicked(){a.file_action("whisper");}
            }
        });if a.working{ui.spinner();}
        if captions!=(a.settings.sub_size,a.settings.sub_color.clone()) && let Some(p)=&a.player {
            let result=p.style(&a.settings); a.feedback(result);
        }
        if serde_json::to_string(&a.settings).unwrap_or_default()!=old{style::theme(ui.ctx(),&a.settings);a.persist();}
    });
}
fn quality(h: u32) -> String {
    if h == 0 {
        "Automática".into()
    } else {
        format!("{h}p")
    }
}
fn section(ui: &mut Ui, s: &str) {
    ui.add_space(12.);
    ui.separator();
    ui.add_space(4.);
    ui.label(RichText::new(s).strong().size(18.));
    ui.add_space(4.);
}
