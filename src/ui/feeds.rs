use super::{widgets, *};
use crate::data::Channel;
use egui_extras::{Size, StripBuilder};
pub fn view(a: &mut App, ui: &mut Ui) {
    let restoring = a.route == Route::Home && a.restoring_home();
    if a.route == Route::Home && !restoring {
        ScrollArea::horizontal()
            .id_salt("chips")
            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let choices = if a.page.chips.is_empty() {
                        [
                            "Música",
                            "En vivo",
                            "Videojuegos",
                            "Podcasts",
                            "Noticias",
                            "Deportes",
                            "Cocina",
                            "Tecnología",
                        ]
                        .into_iter()
                        .map(|n| (n.into(), String::new()))
                        .collect()
                    } else {
                        a.page.chips.clone()
                    };
                    if chip(
                        ui,
                        if a.settings.lang == "en" {
                            "All"
                        } else {
                            "Todos"
                        },
                        a.chip.is_empty(),
                    )
                    .clicked()
                    {
                        a.category("", "");
                    }
                    for (name, t) in choices {
                        if chip(ui, &name, a.chip == name).clicked() {
                            a.category(&name, &t);
                        }
                    }
                });
            });
        ui.add_space(12.);
    }
    let mut scroll = ScrollArea::vertical()
        .id_salt(("feed", a.epoch))
        .auto_shrink([false, false]);
    if a.needs_scroll {
        scroll = scroll.vertical_scroll_offset(0.);
        a.needs_scroll = false;
    }
    scroll.show(ui, |ui| {
        match a.route.clone() {
            Route::Home => {
                if restoring {
                    let en = a.settings.lang == "en";
                    ui.horizontal_wrapped(|ui| {
                        if matches!(a.login_status(), crate::app::LoginStatus::Connecting(_)) {
                            ui.spinner();
                        }
                        if let Some(label) = a.login_status().label(en) {
                            ui.label(label);
                        }
                        if ui.link(if en { "Account" } else { "Cuenta" }).clicked() {
                            a.dialog = Dialog::Session;
                        }
                    });
                    return;
                }
                if !a.page.note.is_empty() {
                    ui.heading(if a.page.title.is_empty() {
                        "Explorar"
                    } else {
                        &a.page.title
                    });
                    small(ui, &a.page.note);
                    ui.add_space(8.);
                }
            }
            Route::Search(q, _) => {
                ui.horizontal(|ui| {
                    ui.heading(format!("Resultados para «{q}»"));
                    if pill(
                        ui,
                        format!("{}  Filtros", ic::SLIDERS_HORIZONTAL),
                        a.show_filters,
                    )
                    .clicked()
                    {
                        a.show_filters = !a.show_filters;
                    }
                });
                if a.show_filters {
                    filters(a, ui);
                }
                ui.add_space(9.);
            }
            Route::Channel(id, tab) => {
                if let Some(c) = a.page.channel.clone() {
                    if !c.banner.is_empty() {
                        let (r, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), (ui.available_width() / 6.).min(158.)),
                            Sense::hover(),
                        );
                        image_at(ui, &mut a.images, &c.banner, r, 12);
                        ui.add_space(6.);
                    }
                    ui.horizontal(|ui| {
                        avatar(ui, &mut a.images, &c.avatar, &c.name, 72.);
                        ui.vertical(|ui| {
                            ui.heading(&c.name);
                            small(ui, &format!("{}   {}", c.handle, c.subscribers));
                            subscribe(a, ui, &c);
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (key, label) in [
                            ("videos", "Videos"),
                            ("shorts", "Shorts"),
                            ("streams", "En vivo"),
                            ("playlists", "Playlists"),
                            ("about", "Acerca de"),
                        ] {
                            if ui.selectable_label(key == tab, label).clicked() {
                                a.navigate(Route::Channel(id.clone(), key.into()));
                            }
                        }
                    });
                    ui.separator();
                    if tab == "about" {
                        ui.label(&c.description);
                        return;
                    }
                }
            }
            Route::Subscriptions => {
                ui.heading("Suscripciones");
                ui.horizontal_wrapped(|ui| {
                    if chip(ui, "En este equipo", !a.remote_subs).clicked() {
                        a.remote_subs = false;
                        a.reload();
                    }
                    if a.api.account.active()
                        && chip(ui, "Cuenta de YouTube", a.remote_subs).clicked()
                    {
                        a.remote_subs = true;
                        a.reload();
                    }
                });
                if !a.page.note.is_empty() {
                    small(ui, &a.page.note);
                }
                ui.add_space(8.);
            }
            Route::History => {
                let en = a.settings.lang == "en";
                ui.heading(if en { "Watch history" } else { "Historial" });
                ui.horizontal_wrapped(|ui| {
                    if chip(
                        ui,
                        if en { "On this PC" } else { "En este equipo" },
                        a.history_view == HistoryView::Local,
                    )
                    .clicked()
                    {
                        a.history_view = HistoryView::Local;
                        a.reload();
                    }
                    if chip(
                        ui,
                        if en {
                            "Continue watching"
                        } else {
                            "Continuar viendo"
                        },
                        a.history_view == HistoryView::Continue,
                    )
                    .clicked()
                    {
                        a.history_view = HistoryView::Continue;
                        a.reload();
                    }
                    if a.api.account.web()
                        && chip(
                            ui,
                            if en {
                                "YouTube account"
                            } else {
                                "Cuenta de YouTube"
                            },
                            a.history_view == HistoryView::YouTube,
                        )
                        .clicked()
                    {
                        a.history_view = HistoryView::YouTube;
                        a.reload();
                    }
                    if a.history_view == HistoryView::Local
                        && !a.history.is_empty()
                        && pill(
                            ui,
                            if en {
                                "Clear local history"
                            } else {
                                "Borrar historial local"
                            },
                            false,
                        )
                        .clicked()
                    {
                        a.dialog = Dialog::ClearHistory;
                    }
                });
                ui.add_space(8.);
            }
            Route::List(id) => {
                let name = a
                    .lists
                    .iter()
                    .find(|l| l.id == id)
                    .map(|l| l.name.as_str())
                    .unwrap_or("Playlist");
                ui.heading(name);
                list_controls(a, ui);
            }
            Route::RemoteList { title, .. } => {
                ui.heading(
                    [a.page.title.as_str(), title.as_str()]
                        .into_iter()
                        .find(|s| !s.is_empty())
                        .unwrap_or("Playlist"),
                );
                list_controls(a, ui);
            }
            _ => {}
        }
        if !a.page.items.is_empty() {
            if matches!(
                a.route,
                Route::Home | Route::Channel(..) | Route::Subscriptions
            ) {
                grid(a, ui);
            } else {
                rows(a, ui);
            }
        }
        page_status(a, ui);
        if !a.page.next.is_empty() && !a.page_busy && a.page_error.is_empty() {
            let more = ui.button("Cargar más");
            if more.clicked() || ui.is_rect_visible(more.rect) {
                a.more();
            }
        }
    });
}
pub fn page_status(a: &mut App, ui: &mut Ui) {
    if !a.page_error.is_empty() {
        let offline = [
            "connect",
            "dns",
            "timed out",
            "network",
            "lookup",
            "error sending request",
        ]
        .iter()
        .any(|s| a.page_error.to_lowercase().contains(s));
        empty(
            ui,
            if offline {
                ic::WIFI_SLASH
            } else {
                ic::WARNING_CIRCLE
            },
            if offline {
                "Sin conexión"
            } else {
                "No se pudo cargar esta vista"
            },
            &a.page_error,
        );
        ui.vertical_centered(|ui| {
            if pill(ui, "Reintentar", false).clicked() {
                if a.page.items.is_empty() {
                    a.reload();
                } else {
                    a.more();
                }
            }
            if offline && ui.link("Ver mis descargas").clicked() {
                a.navigate(Route::Downloads);
            }
        });
    } else if a.page_busy {
        if a.page.items.is_empty() {
            skeleton(ui);
        } else {
            ui.spinner();
        }
    } else if a.page.items.is_empty() {
        let (t, d) = match a.route {
            Route::History if a.history_view == HistoryView::Continue => (
                "No hay videos pendientes",
                "Acá aparecen los videos que dejaste a medias en este equipo.",
            ),
            Route::History if a.history_view == HistoryView::YouTube => (
                "No hay videos en el historial de YouTube",
                "Si pausaste el historial en YouTube, los videos nuevos no se guardan en la cuenta.",
            ),
            Route::History => (
                "Todavía no viste videos",
                "Los videos que mires aparecen acá con su progreso.",
            ),
            Route::Subscriptions if a.remote_subs => (
                "No hay suscripciones para mostrar",
                "YouTube no devolvió elementos para esta cuenta.",
            ),
            Route::Subscriptions => (
                "Tus canales, en orden cronológico",
                "Suscribite desde un video o importá tus canales en Ajustes.",
            ),
            Route::Channel(..) => (
                "No hay publicaciones en esta sección",
                "El canal todavía no tiene contenido público en esta pestaña.",
            ),
            Route::List(_) | Route::RemoteList { .. } => (
                "Esta playlist está vacía",
                "Guardá videos desde el botón Guardar.",
            ),
            _ => (
                "No hay resultados",
                "Probá otra búsqueda o cambiá los filtros.",
            ),
        };
        empty(ui, ic::VIDEO, t, d);
    }
}
fn grid(a: &mut App, ui: &mut Ui) {
    let (shorts, videos): (Vec<_>, Vec<_>) =
        a.page.items.iter().partition(|c| c.kind == Kind::Short);
    let mut open = None;
    let mut draw = |ui: &mut Ui, card: &Card, width| {
        if widgets::card(
            ui,
            &mut a.images,
            card,
            width,
            progress(&a.history, &card.id),
            &a.settings.lang,
        ) {
            open = Some(card.clone());
        }
    };
    let wide = GridSize::videos(ui.available_width());
    if shorts.is_empty() {
        wide.show(ui, &videos, &mut draw);
    } else {
        let portrait = GridSize::shorts(ui.available_width());
        if videos.is_empty() {
            if !matches!(&a.route, Route::Channel(_, tab) if tab == "shorts") {
                shorts_heading(ui);
            }
            portrait.show(ui, &shorts, &mut draw);
        } else {
            // Keep a complete video row above the shelf, without changing the
            // source order used by pagination, playlists and the player.
            let split = if videos.len() >= wide.cols {
                wide.cols
            } else {
                0
            };
            wide.show(ui, &videos[..split], &mut draw);
            let offset = shorts_navigation(
                ui,
                a.epoch,
                shorts.len(),
                portrait.cols,
                a.settings.lang == "en",
            );
            portrait.show(
                ui,
                &shorts[offset..(offset + portrait.cols).min(shorts.len())],
                &mut draw,
            );
            ui.add_space(12.);
            wide.show(ui, &videos[split..], &mut draw);
        }
    }
    if let Some(card) = open {
        a.open(card);
    }
}
fn shorts_heading(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        ui.label(
            RichText::new(ic::LIGHTNING)
                .font(FontId::new(25., FontFamily::Name("phosphor-fill".into())))
                .color(style::RED),
        );
        ui.label(
            RichText::new("Shorts").font(FontId::new(21., FontFamily::Name("Negrita".into()))),
        );
    });
}

fn shorts_navigation(ui: &mut Ui, epoch: u64, count: usize, cols: usize, en: bool) -> usize {
    let id = ui.make_persistent_id(("shorts", epoch));
    let end = count.saturating_sub(cols);
    let mut first = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    first = first.min(count.saturating_sub(1)) / cols * cols;
    ui.horizontal(|ui| {
        shorts_heading(ui);
        if end > 0 {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut arrow = |enabled, glyph, label| {
                    ui.add_enabled_ui(enabled, |ui| icon(ui, glyph, label))
                        .inner
                        .clicked()
                };
                let next = if en {
                    "Next Shorts"
                } else {
                    "Siguientes Shorts"
                };
                let prev = if en {
                    "Previous Shorts"
                } else {
                    "Shorts anteriores"
                };
                if arrow(first < end, ic::CARET_RIGHT, next) {
                    first += cols;
                }
                if arrow(first > 0, ic::CARET_LEFT, prev) {
                    first = first.saturating_sub(cols);
                }
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(id, first));
    ui.add_space(5.);
    first.min(end)
}

struct GridSize {
    cols: usize,
    width: f32,
    height: f32,
    gap: f32,
}
impl GridSize {
    fn videos(available: f32) -> Self {
        let cols = ((available + 16.) / 265.).floor().clamp(1., 5.) as usize;
        let width = (available - (cols - 1) as f32 * 16.) / cols as f32;
        Self {
            cols,
            width,
            height: width * 9. / 16. + 88.,
            gap: 16.,
        }
    }
    fn shorts(available: f32) -> Self {
        let cols = ((available + 12.) / 194.).round().max(1.) as usize;
        let width = ((available - (cols - 1) as f32 * 12.) / cols as f32).min(222.);
        Self {
            cols,
            width,
            height: width * 16. / 9. + 78.,
            gap: 12.,
        }
    }
    fn show(&self, ui: &mut Ui, items: &[&Card], mut cell: impl FnMut(&mut Ui, &Card, f32)) {
        for cards in items.chunks(self.cols) {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), self.height), Sense::hover());
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let mut row = ui.new_child(
                UiBuilder::new()
                    .id_salt(("fila", &cards[0].id, cards[0].kind))
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            row.spacing_mut().item_spacing.x = self.gap;
            StripBuilder::new(&mut row)
                .clip(true)
                .sizes(Size::exact(self.width), self.cols)
                .horizontal(|mut strip| {
                    for i in 0..self.cols {
                        strip.cell(|ui| {
                            if let Some(card) = cards.get(i) {
                                cell(ui, card, self.width);
                            }
                        });
                    }
                });
        }
    }
}
fn channel_result(a: &mut App, ui: &mut Ui, index: usize, column: f32) -> bool {
    let width = ui.available_width();
    let compact = width < 720.;
    let column = if compact { 126. } else { column };
    let diameter = if compact {
        88.
    } else {
        (column * 0.42).min(140.)
    };
    let height = if compact { 120. } else { diameter + 32. };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let Some(c) = a.page.items[index].profile.as_deref().cloned() else {
        return false;
    };
    let mut row = ui.new_child(
        UiBuilder::new()
            .id_salt(("canal", &c.id))
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let photo = row
        .allocate_ui_with_layout(
            vec2(column, height),
            Layout::centered_and_justified(Direction::LeftToRight),
            |ui| avatar(ui, &mut a.images, &c.avatar, &c.name, diameter),
        )
        .inner
        .interact(Sense::click());
    let text_width = row.available_width() - if compact { 0. } else { 162. };
    let text_height = if compact {
        96.
    } else if c.description.is_empty() {
        52.
    } else {
        94.
    };
    let name = row
        .allocate_ui_with_layout(
            vec2(text_width, text_height),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = 4.;
                let mut title = text::LayoutJob::default();
                title.append(
                    &c.name,
                    0.,
                    TextFormat::simple(
                        FontId::new(
                            if compact { 18. } else { 21. },
                            FontFamily::Name("Negrita".into()),
                        ),
                        ui.visuals().text_color(),
                    ),
                );
                if c.verified {
                    title.append(
                        ic::CHECK_CIRCLE,
                        5.,
                        TextFormat::simple(
                            FontId::new(16., FontFamily::Name("phosphor-fill".into())),
                            style::muted(ui),
                        ),
                    );
                }
                let name = ui.add(Label::new(title).truncate().sense(Sense::click()));
                let stats = [c.handle.as_str(), c.subscribers.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                if !stats.is_empty() {
                    ui.add(
                        Label::new(RichText::new(stats).size(14.).color(style::muted(ui)))
                            .truncate(),
                    );
                }
                if compact {
                    result_subscription(a, ui, &c);
                } else if !c.description.is_empty() {
                    ui.add_space(4.);
                    let mut description = text::LayoutJob::simple(
                        c.description.clone(),
                        FontId::proportional(14.),
                        style::muted(ui),
                        text_width,
                    );
                    description.wrap.max_rows = 2;
                    ui.label(description);
                }
                name
            },
        )
        .inner;
    if !compact {
        row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            result_subscription(a, ui, &c)
        });
    }
    let hint = format!("Ver canal de {}", c.name);
    photo.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &hint));
    [photo, name].into_iter().any(|r| {
        r.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&hint)
            .clicked()
    })
}

fn result_subscription(a: &mut App, ui: &mut Ui, c: &Channel) {
    let subscribed = c.subscribed || a.db.subscribed(&c.id).unwrap_or(false);
    let button = if subscribed {
        Button::new("Suscrito")
    } else {
        Button::new(RichText::new("Suscribirse").color(ui.visuals().panel_fill))
            .fill(ui.visuals().text_color())
    };
    if ui
        .add(button.min_size(vec2(112., 38.)).corner_radius(19))
        .clicked()
    {
        a.subscribe(c.clone(), !subscribed);
    }
}

fn rows(a: &mut App, ui: &mut Ui) {
    let w = (ui.available_width() * 0.38).clamp(120., 350.);
    let mut open = None;
    let mut remove = None;
    let mut save = None;
    for index in 0..a.page.items.len() {
        let c = &a.page.items[index];
        if matches!(a.route, Route::Search(..)) && c.profile.is_some() {
            if channel_result(a, ui, index, w) {
                open = Some(index);
            }
            continue;
        }
        let size = vec2(ui.available_width(), w * 9. / 16. + 7.);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let mut entry = ui.new_child(
            UiBuilder::new()
                .id_salt((&c.id, c.kind))
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        entry.shrink_clip_rect(rect);
        entry.horizontal_top(|ui| {
            let width = ui.available_width() - 42.;
            ui.allocate_ui_with_layout(
                vec2(width, w * 9. / 16.),
                Layout::top_down(Align::Min),
                |ui| {
                    if row(
                        ui,
                        &mut a.images,
                        c,
                        w,
                        if a.route == Route::History && a.history_view == HistoryView::YouTube {
                            c.resume.fraction(&c.duration)
                        } else if matches!(a.route, Route::List(_) | Route::RemoteList { .. }) {
                            a.list_bookmark
                                .as_ref()
                                .filter(|m| m.video == c.id)
                                .zip(timecode(&c.duration).filter(|d| *d > 0.))
                                .map_or(0., |(m, d)| (m.seconds / d).clamp(0., 1.) as f32)
                        } else {
                            progress(&a.history, &c.id)
                        },
                        &a.settings.lang,
                    ) {
                        open = Some(index);
                    }
                },
            );
            if (a.route == Route::History && a.history_view != HistoryView::YouTube)
                || matches!(a.route, Route::List(_))
            {
                if icon(ui, ic::X, "Quitar").clicked() {
                    remove = Some(c.clone());
                }
            } else if matches!(c.kind, Kind::Video | Kind::Short)
                && icon(ui, ic::BOOKMARK_SIMPLE, "Guardar").clicked()
            {
                save = Some(c.clone());
            }
        });
    }
    if let Some(c) = remove {
        if let Route::List(id) = a.route {
            if let Some(l) = a.lists.iter().find(|l| l.id == id).cloned() {
                a.save_item(l, c, false);
            }
        } else {
            let r = a.db.clear_history(Some(&c.id));
            a.feedback(r);
            a.reload();
        }
    }
    if let Some(c) = save {
        a.dialog = Dialog::Save(c);
    }
    if let Some(index) = open {
        let card = &a.page.items[index];
        if matches!(a.route, Route::List(_) | Route::RemoteList { .. })
            && matches!(card.kind, Kind::Video | Kind::Short)
        {
            if a.list_bookmark.as_ref().is_some_and(|m| m.video == card.id) {
                a.continue_list();
            } else {
                a.start_list(index, false);
            }
        } else {
            a.open(card.clone());
        }
    }
}
pub(super) fn progress(h: &[History], id: &str) -> f32 {
    h.iter()
        .find(|x| x.card.id == id && x.duration > 0.)
        .map_or(0., |v| {
            if v.pos > 0. && v.pos >= v.duration - 2. {
                1.
            } else {
                (v.pos / v.duration) as f32
            }
        })
}
fn filters(a: &mut App, ui: &mut Ui) {
    let old = a.filters.clone();
    ui.horizontal_wrapped(|ui| {
        for (label, v, options) in [
            (
                "Tipo",
                &mut a.filters.kind,
                &["Todos", "Video", "Canal", "Playlist", "Película"][..],
            ),
            (
                "Duración",
                &mut a.filters.duration,
                &["Todas", "Menos de 4 min", "Más de 20 min", "De 4 a 20 min"],
            ),
            (
                "Fecha",
                &mut a.filters.date,
                &[
                    "Cualquiera",
                    "Última hora",
                    "Hoy",
                    "Esta semana",
                    "Este mes",
                    "Este año",
                ],
            ),
            (
                "Orden",
                &mut a.filters.order,
                &["Relevancia", "Fecha", "Vistas", "Calificación"],
            ),
        ] {
            ComboBox::from_label(label)
                .selected_text(options[(*v as usize).min(options.len() - 1)])
                .show_ui(ui, |ui| {
                    for (i, s) in options.iter().enumerate() {
                        ui.selectable_value(v, i as u8, *s);
                    }
                });
        }
    });
    if old != a.filters {
        a.navigate(Route::Search(a.query.clone(), a.filters.clone()));
    }
}
fn list_controls(a: &mut App, ui: &mut Ui) {
    if let Some(mark) = &a.list_bookmark {
        let title = a
            .page
            .items
            .iter()
            .find(|c| c.id == mark.video)
            .map(|c| c.title.clone());
        let label = format!("{}  Continuar · {}", ic::PLAY, clock(mark.seconds));
        ui.horizontal(|ui| {
            if a.finding_bookmark {
                ui.spinner();
                if ui.button("Cancelar búsqueda").clicked() {
                    a.finding_bookmark = false;
                }
            } else if ui
                .add_enabled_ui(!a.page_busy, |ui| pill(ui, label, true))
                .inner
                .clicked()
            {
                a.continue_list();
            }
            if let Some(title) = title {
                ui.add(Label::new(&title).truncate()).on_hover_text(title);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        if pill(ui, format!("{}  Reproducir", ic::PLAY), false).clicked() {
            a.start_list(0, false);
        }
        if pill(ui, format!("{}  Aleatorio", ic::SHUFFLE), false).clicked() {
            a.start_list(0, true);
        }
        ui.checkbox(&mut a.repeat, "Repetir");
    });
    ui.add_space(8.);
}
pub fn subscribe(a: &mut App, ui: &mut Ui, c: &Channel) {
    if c.id.is_empty() {
        return;
    }
    let on = c.subscribed || a.db.subscribed(&c.id).unwrap_or(false);
    ui.horizontal(|ui| {
        if chip(ui, if on { "Suscrito" } else { "Suscribirse" }, !on).clicked() {
            a.subscribe(c.clone(), !on);
        }
        if on {
            bell(a, ui, c);
        }
    });
}

pub(super) fn bell(a: &mut App, ui: &mut Ui, c: &Channel) {
    ui.menu_button(ic::BELL, |ui| {
        for (mode, s) in [(2, "Todas"), (3, "Personalizadas"), (1, "Ninguna")] {
            if ui.button(s).clicked() {
                a.bell(c.clone(), mode);
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scroll_does_not_change_row_height_or_feed_extent() {
        let ctx = Context::default();
        let cards = (0..77)
            .map(|n| Card {
                id: n.to_string(),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let items = cards.iter().collect::<Vec<_>>();
        for width in [1254., 960., 640., 390.] {
            let mut baseline = None;
            for offset in [0., 128., 540., 1200., 128., 0.] {
                let raw = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.))),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let mut rows = Vec::new();
                        let scroll = ScrollArea::vertical()
                            .id_salt(width as u32)
                            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                            .vertical_scroll_offset(offset)
                            .show(ui, |ui| {
                                GridSize::videos(ui.available_width()).show(
                                    ui,
                                    &items,
                                    |col, _, w| {
                                        let top = col.max_rect().top();
                                        if rows.last().is_none_or(|(y, _)| *y != top) {
                                            rows.push((top, w));
                                        }
                                    },
                                );
                            });
                        assert!(rows.len() >= 2);
                        for pair in rows.windows(2) {
                            let stride = pair[1].0 - pair[0].0;
                            let metadata = stride - pair[0].1 * 9. / 16.;
                            assert!((82. ..101.).contains(&metadata), "Fila de {stride} px");
                        }
                        let expected = *baseline.get_or_insert(scroll.content_size.y);
                        assert!((scroll.content_size.y - expected).abs() <= 1.);
                        assert!((scroll.state.offset.y - offset).abs() <= 1.);
                    });
                });
            }
        }
    }
}
