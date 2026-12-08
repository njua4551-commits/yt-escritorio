use super::*;
use crate::{downloads::PRESETS, resources};
pub fn show(a: &mut App, ctx: &Context) {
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
    let mut opened = true;
    Window::new(title).id(Id::new("dialog")).open(&mut opened).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER,Vec2::ZERO).default_width(380.).show(ctx,|ui|{
        ui.set_max_width(460.);ui.add_enabled_ui(!a.working,|ui|match d{
            Dialog::None=>{},
            Dialog::Session=>{if a.api.account.active(){ui.label("La cuenta está conectada.");if ui.button("Cerrar sesión").clicked(){a.logout();a.dialog=Dialog::None;}ui.separator();}
                if cfg!(target_os="android") {
                    ui.label("Elegí un archivo de cookies de YouTube en formato Netscape. Se guarda en el espacio privado de la aplicación.");
                    if pill(ui,"Importar archivo de sesión",true).clicked(){a.login_browser("import".into());}
                }else{
                ui.label("Usá la sesión de YouTube de tu navegador.");ComboBox::from_label("Navegador").selected_text(&a.browser).show_ui(ui,|ui|{for b in ["firefox","chrome","edge","brave"]{ui.selectable_value(&mut a.browser,b.into(),b);}});
                if pill(ui,"Importar sesión",true).clicked(){a.login_browser(a.browser.clone());}
                }
                CollapsingHeader::new("Conectar con Google OAuth").show(ui,|ui|{ui.label("Credencial de aplicación de escritorio con YouTube Data API v3 habilitada.");
                    ui.add(TextEdit::singleline(&mut a.oauth_id).hint_text("ID de cliente"));ui.add(TextEdit::singleline(&mut a.oauth_secret).password(true).hint_text("Secreto de cliente"));
                    if ui.button("Autorizar con Google").clicked(){a.login_oauth();}});
            }
            Dialog::Save(c)=>{for l in a.lists.clone(){let mut checked=a.db.contains(l.id,&c.id).unwrap_or(false);
                if ui.checkbox(&mut checked,&l.name).changed(){a.save_item(l,c.clone(),checked);}}
                ui.separator();if ui.button("Crear playlist").clicked(){a.input.clear();a.dialog=Dialog::Create;}}
            Dialog::Download(c)=>{ui.strong(&c.title);if let Some(m)=a.watch.as_ref().and_then(|w|w.media.as_ref()) && m.card.id==c.id && m.size>0{small(ui,&format!("Tamaño estimado del formato original: {:.1} MiB",m.size as f64/1048576.));}
                ComboBox::from_label("Formato").selected_text(&a.preset).show_ui(ui,|ui|{for p in PRESETS{ui.selectable_value(&mut a.preset,p.into(),p);}});
                ui.checkbox(&mut a.range,"Descargar solo un fragmento");if a.range{ui.horizontal(|ui|{ui.label("Desde");ui.add(TextEdit::singleline(&mut a.from).desired_width(60.).hint_text("0:00"));ui.label("Hasta");ui.add(TextEdit::singleline(&mut a.to).desired_width(60.).hint_text("1:30"));});}
                small(ui,&a.settings.folder.display().to_string());if pill(ui,"Agregar a la cola",true).clicked(){
                    let range=if a.range{let parse=|x:&str|timecode(x).or_else(||x.parse().ok());match(parse(&a.from),parse(&a.to)){(Some(x),Some(y))=>Some((x,y)),_=>{a.message("Ingresá inicio y fin en segundos o m:ss");return;}}}else{None};
                    let r=a.queue.add(&a.db,&c,&a.preset,&a.settings.folder,range);if a.feedback(r).is_some(){a.dialog=Dialog::None;a.message("Video agregado a Descargas");}
                }}
            Dialog::Create|Dialog::Rename(_)=>{ui.label("Nombre");ui.text_edit_singleline(&mut a.input);if ui.add_enabled(!a.input.trim().is_empty(),Button::new("Guardar")).clicked(){a.edit_list(if let Dialog::Rename(l)=d{Some(l)}else{None},false);}}
            Dialog::Delete(l)=>{ui.label(format!("¿Querés borrar «{}»? Los archivos descargados se conservan.",l.name));if ui.button("Borrar playlist").clicked(){a.edit_list(Some(l),true);}}
            Dialog::ClearHistory=>{ui.label("Se borrarán los videos vistos y sus posiciones de reanudación en este equipo.");if ui.button("Borrar historial local").clicked(){let r=a.db.clear_history(None);if a.feedback(r).is_some(){a.history.clear();a.reload();a.dialog=Dialog::None;}}}
            Dialog::Restore=>{ui.label("La copia reemplazará la biblioteca y los ajustes de este equipo.");if ui.button("Elegir copia para restaurar").clicked(){a.dialog=Dialog::None;a.file_action("restore");}}
            Dialog::Report(id)=>{ui.label("Elegí el motivo de tu denuncia.");for(k,label)in &a.reasons{ui.radio_value(&mut a.reason,k.clone(),label);}
                if ui.add_enabled(!a.reason.is_empty(),Button::new("Enviar denuncia")).clicked(){let(api,reason)=(a.api.clone(),a.reason.clone());a.operation(async move{api.report(&id,&reason).await?;Ok("Denuncia enviada".into())});a.dialog=Dialog::None;}}
            Dialog::Voice=>{ui.label("Grabá hasta seis segundos. La transcripción se procesa en tu equipo.");small(ui,"La primera vez se descarga el modelo multilingüe de Whisper (74 MiB).");
                if ui.button("Grabar búsqueda").clicked(){let(p,h,s)=(a.paths.clone(),a.api.http.clone(),a.settings.clone());a.working=true;
                    a.task(async move{resources::dictate(&p,&h,&s).await},|a,r|{a.working=false;match r{Ok(q)=>{a.dialog=Dialog::None;a.search(q);},Err(e)=>a.message(e)}});}}
        });if a.working{ui.horizontal(|ui|{ui.spinner();ui.label("Procesando…");});}
    });
    if !opened {
        a.dialog = Dialog::None;
    }
}
