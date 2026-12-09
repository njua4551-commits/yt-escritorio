mod dialogs;
mod feeds;
mod library;
mod settings;
pub mod style;
mod watch;
mod widgets;
use crate::{
    app::{App, Dialog},
    data::*,
};
use eframe::egui::{self, *};
use egui_phosphor::regular as ic;
use std::time::{Duration, Instant};
use widgets::*;

pub fn video_link(input: &str) -> Option<Card> {
    let u = url::Url::parse(input).ok()?;
    let host = u.host_str()?;
    let path: Vec<_> = u.path_segments()?.collect();
    let (kind, id) = match host {
        "youtu.be" => (Kind::Video, path.first()?.to_string()),
        "www.youtube.com" | "youtube.com" | "m.youtube.com" => match *path.first()? {
            "watch" => (
                Kind::Video,
                u.query_pairs().find(|(k, _)| k == "v")?.1.into_owned(),
            ),
            "playlist" => (
                Kind::Playlist,
                u.query_pairs().find(|(k, _)| k == "list")?.1.into_owned(),
            ),
            "shorts" => (Kind::Short, path.get(1)?.to_string()),
            "channel" => (Kind::Channel, path.get(1)?.to_string()),
            _ => return None,
        },
        _ => return None,
    };
    valid_id(&id).then_some(Card {
        id,
        kind,
        ..Default::default()
    })
}
pub fn draw(a: &mut App, ctx: &Context) {
    #[cfg(target_os = "android")]
    if reserve_system_bars(ctx) {
        // Android's compositor owns the live video and transport controls in PiP.
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |_| {});
        return;
    }
    let safe = ctx.available_rect();
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        if !matches!(a.dialog, Dialog::None) {
            a.dialog = Dialog::None;
        } else if a.search_focus {
            a.search_focus = false;
        } else if a.full || a.pip {
            a.back();
        }
    }
    if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowLeft)) {
        a.back();
    }
    if !a.full && !a.pip {
        let compact = safe.width() < 600.;
        TopBottomPanel::top("top")
            .exact_height(56.)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                if compact {
                    compact_header(a, ui);
                } else {
                    header(a, ui);
                }
            });
        #[cfg(target_os = "android")]
        if !matches!(a.route, Route::Watch(_) | Route::Shorts | Route::Settings)
            && let Some(version) = a.updates.ready.clone()
            && a.updates.later.as_ref() != Some(&version)
        {
            let en = a.settings.lang == "en";
            TopBottomPanel::top("actualización disponible").show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 48.;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !a.updates.busy,
                            Button::new(format!(
                                "{} {version}",
                                if en {
                                    "Install update"
                                } else {
                                    "Instalar actualización"
                                }
                            )),
                        )
                        .clicked()
                    {
                        a.install_app();
                    }
                    if ui.button(if en { "Later" } else { "Más tarde" }).clicked() {
                        a.updates.later = Some(version);
                    }
                });
            });
        }
        if compact {
            TopBottomPanel::bottom("navegación")
                .exact_height(56.)
                .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
                .show(ctx, |ui| compact_navigation(a, ui));
        }
        if a.settings.music
            && !matches!(a.route, Route::Watch(_) | Route::Shorts)
            && let Some(w) = &a.watch
        {
            let (title, id) = (w.card.title.clone(), w.card.id.clone());
            TopBottomPanel::bottom("audio")
                .exact_height(48.)
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        let paused = a.player.as_ref().is_some_and(|p| p.paused);
                        if icon(
                            ui,
                            if paused { ic::PLAY } else { ic::PAUSE },
                            "Reproducir o pausar",
                        )
                        .clicked()
                        {
                            a.control(|p| p.toggle());
                        }
                        if icon(ui, ic::X, "Cerrar reproductor").clicked() {
                            a.stop_video();
                        }
                        if ui
                            .add(
                                egui::Label::new(format!("{}  {title}", ic::HEADPHONES))
                                    .truncate()
                                    .sense(Sense::click()),
                            )
                            .clicked()
                        {
                            a.navigate(Route::Watch(id));
                        }
                    });
                });
        }
        if !compact
            && !matches!(a.route, Route::Watch(_))
            && !(a.route == Route::Shorts && ctx.input(|i| i.screen_rect().width() < 860.))
        {
            let mini = a.collapsed || ctx.input(|i| i.screen_rect().width() < 1000.);
            SidePanel::left("menu")
                .resizable(false)
                .exact_width(if mini { 72. } else { 240. })
                .show_separator_line(false)
                .frame(
                    Frame::NONE
                        .fill(ctx.style().visuals.panel_fill)
                        .inner_margin(Margin::symmetric(if mini { 4 } else { 12 }, 8)),
                )
                .show(ctx, |ui| sidebar(a, ui, mini));
        }
    }
    let immersive = a.full || a.pip;
    CentralPanel::default()
        .frame(
            Frame::NONE
                .fill(ctx.style().visuals.panel_fill)
                .inner_margin(if immersive {
                    Margin::ZERO
                } else {
                    Margin::symmetric(16, 8)
                }),
        )
        .show(ctx, |ui| {
            if immersive && a.watch.is_some() {
                watch::player(a, ui, ui.available_size());
                return;
            }
            match a.route.clone() {
                Route::Watch(_) => watch::view(a, ui),
                Route::Shorts => watch::shorts(a, ui),
                Route::Settings => settings::view(a, ui),
                Route::Downloads => library::downloads(a, ui),
                Route::Lists => library::lists(a, ui),
                _ => feeds::view(a, ui),
            }
        });
    dialogs::show(a, ctx, safe);
    if let Some((msg, _)) = &a.toast {
        Area::new(Id::new("estado"))
            .order(Order::Tooltip)
            .constrain_to(safe)
            .anchor(Align2::LEFT_BOTTOM, vec2(20., -18.))
            .show(ctx, |ui| {
                Frame::popup(ui.style()).inner_margin(12).show(ui, |ui| {
                    ui.set_max_width((safe.width() - 68.).clamp(1., 550.));
                    ui.label(msg);
                });
            });
        ctx.request_repaint_after(Duration::from_secs(7));
    }
}
#[cfg(target_os = "android")]
fn reserve_system_bars(ctx: &Context) -> bool {
    let Ok(insets) = crate::android::call("insets", "") else {
        return false;
    };
    if insets == "pinned" {
        return true;
    }
    let scale = ctx.pixels_per_point();
    let mut values = insets
        .split(',')
        .map(|s| s.parse::<f32>().unwrap_or_default() / scale);
    let [left, top, right, bottom] = std::array::from_fn(|_| values.next().unwrap_or_default());
    let frame = Frame::NONE.fill(ctx.style().visuals.panel_fill);
    for (panel, height) in [
        (TopBottomPanel::top("barra de estado"), top),
        (TopBottomPanel::bottom("barra del sistema"), bottom),
    ] {
        if height > 0.0 {
            panel
                .exact_height(height)
                .frame(frame)
                .show_separator_line(false)
                .show(ctx, |_| {});
        }
    }
    for (panel, width) in [
        (SidePanel::left("margen izquierdo"), left),
        (SidePanel::right("margen derecho"), right),
    ] {
        if width > 0.0 {
            panel
                .exact_width(width)
                .frame(frame)
                .show_separator_line(false)
                .show(ctx, |_| {});
        }
    }
    false
}
fn compact_header(a: &mut App, ui: &mut Ui) {
    ui.horizontal_centered(|ui| {
        if matches!(
            a.route,
            Route::Watch(_) | Route::Channel(_, _) | Route::RemoteList { .. } | Route::List(_)
        ) && icon(ui, ic::ARROW_LEFT, "Volver").clicked()
        {
            a.back();
        }
        ui.menu_button(RichText::new(ic::LIST).size(23.), |ui| {
            for (name, r) in [
                ("Inicio", Route::Home),
                ("Historial", Route::History),
                ("Playlists", Route::Lists),
                ("Notificaciones", Route::Notifications),
                ("Ajustes", Route::Settings),
            ] {
                if ui.button(name).clicked() {
                    a.navigate(r);
                    ui.close();
                }
            }
            if ui.button("Cuenta de YouTube").clicked() {
                a.dialog = Dialog::Session;
                ui.close();
            }
        });
        let edit = ui.add_sized(
            [ui.available_width() - 44., 38.],
            TextEdit::singleline(&mut a.query)
                .id(Id::new("search"))
                .hint_text("Buscar en YouTube"),
        );
        if edit.changed() {
            a.search_focus = true;
            a.suggest_at = Some(Instant::now());
        }
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            || icon(ui, ic::MAGNIFYING_GLASS, "Buscar").clicked()
        {
            a.search(a.query.clone());
        }
        if a.search_focus && !a.suggestions.is_empty() {
            Area::new(Id::new("sugerencias-compactas"))
                .order(Order::Foreground)
                .fixed_pos(edit.rect.left_bottom())
                .show(ui.ctx(), |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(edit.rect.width() - 12.);
                        for s in a.suggestions.clone().into_iter().take(6) {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 40.],
                                    Button::new(&s).frame(false),
                                )
                                .clicked()
                            {
                                a.search(s);
                            }
                        }
                    });
                });
        }
    });
}
fn compact_navigation(a: &mut App, ui: &mut Ui) {
    let en = a.settings.lang == "en";
    ui.spacing_mut().item_spacing.x = 0.;
    let width = ui.available_width() / 4.;
    ui.horizontal(|ui| {
        for (glyph, label, route) in [
            (ic::HOUSE, if en { "Home" } else { "Inicio" }, Route::Home),
            (ic::LIGHTNING, "Shorts", Route::Shorts),
            (
                ic::STACK,
                if en { "Subscriptions" } else { "Suscripciones" },
                Route::Subscriptions,
            ),
            (
                ic::DOWNLOAD_SIMPLE,
                if en { "Library" } else { "Biblioteca" },
                Route::Downloads,
            ),
        ] {
            let selected = a.route == route;
            let (rect, response) = ui.allocate_exact_size(vec2(width, 56.), Sense::click());
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, label)
            });
            if selected || response.has_focus() || response.hovered() {
                let bg = Rect::from_center_size(
                    pos2(rect.center().x, rect.top() + 17.),
                    vec2(48_f32.min(width), 27.),
                );
                ui.painter().rect_filled(bg, 14, style::surface(ui));
            }
            let color = ui.visuals().text_color();
            ui.painter().text(
                pos2(rect.center().x, rect.top() + 17.),
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(21.),
                color,
            );
            let label_font = FontId::proportional(11.5);
            let label = if route == Route::Subscriptions
                && ui
                    .painter()
                    .layout_no_wrap(label.into(), label_font.clone(), color)
                    .size()
                    .x
                    > width - 4.
            {
                if en { "Subs" } else { "Suscritos" }
            } else {
                label
            };
            ui.painter().text(
                pos2(rect.center().x, rect.top() + 40.),
                Align2::CENTER_CENTER,
                label,
                label_font,
                color,
            );
            if response.clicked() {
                a.navigate(route);
            }
        }
    });
}
fn header(a: &mut App, ui: &mut Ui) {
    let r = ui.max_rect();
    let w = r.width();
    let left = if w > 920. { 192. } else { 148. };
    let right = if w > 1050. { 305. } else { 170. };
    let response = ui.interact(r, Id::new("title-drag"), Sense::click_and_drag());
    if response.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if response.double_clicked() {
        maximize(ui.ctx());
    }
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(
                r.min + vec2(12., 0.),
                vec2(left - 12., 56.),
            ))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if icon(
                ui,
                if matches!(a.route, Route::Watch(_)) {
                    ic::ARROW_LEFT
                } else {
                    ic::LIST
                },
                "Menú / Volver",
            )
            .clicked()
            {
                if matches!(a.route, Route::Watch(_)) {
                    a.back();
                } else {
                    a.collapsed = !a.collapsed;
                }
            }
            let t = &a.logo[usize::from(ui.visuals().dark_mode)];
            if ui
                .add(Image::new((t.id(), vec2(93., 20.))).sense(Sense::click()))
                .on_hover_text("Inicio")
                .clicked()
            {
                a.navigate(Route::Home);
            }
        },
    );
    let sw = (w - left - right).clamp(120., 660.);
    let sx = (r.center().x - sw / 2.).clamp(r.left() + left, r.right() - right - sw + 1.);
    let sr = Rect::from_min_size(pos2(sx, r.center().y - 19.), vec2(sw, 38.));
    let mic = w > 805.;
    let field = Rect::from_min_max(
        sr.min,
        pos2(sr.max.x - if mic { 49. } else { 0. }, sr.max.y),
    );
    ui.painter().rect_filled(field, 20, ui.visuals().panel_fill);
    ui.painter().rect_stroke(
        field,
        20,
        Stroke::new(1_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        StrokeKind::Inside,
    );
    let split = field.right() - 49.;
    let br = Rect::from_min_max(pos2(split, field.top() + 1.), field.max - vec2(1., 1.));
    ui.painter().rect_filled(
        br,
        CornerRadius {
            nw: 0,
            sw: 0,
            ne: 19,
            se: 19,
        },
        style::surface(ui),
    );
    ui.painter().vline(
        split,
        field.y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    let edit = Rect::from_min_max(
        field.min + vec2(15., 4.),
        pos2(split - 5., field.bottom() - 4.),
    );
    let er = ui.put(
        edit,
        TextEdit::singleline(&mut a.query)
            .id(Id::new("search"))
            .frame(false)
            .vertical_align(Align::Center)
            .hint_text(if a.settings.lang == "en" {
                "Search"
            } else {
                "Buscar"
            })
            .font(FontId::proportional(16.)),
    );
    if er.clicked() || er.changed() {
        a.search_focus = true;
        a.suggestions = a.db.searches(a.query.trim()).unwrap_or_default();
        a.suggest_at = Some(Instant::now());
    }
    if er.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        a.search(a.query.clone());
    }
    if ui
        .put(
            br,
            Button::new(RichText::new(ic::MAGNIFYING_GLASS).size(20.)).frame(false),
        )
        .on_hover_text("Buscar")
        .clicked()
    {
        a.search(a.query.clone());
    }
    if mic {
        let mr = Rect::from_min_size(pos2(field.right() + 10., sr.top()), vec2(38., 38.));
        if ui
            .put(
                mr,
                Button::new(RichText::new(ic::MICROPHONE).size(21.)).corner_radius(20),
            )
            .on_hover_text("Buscar por voz")
            .clicked()
        {
            a.dialog = Dialog::Voice;
        }
    }
    if a.search_focus && !a.suggestions.is_empty() {
        let mut pick = None;
        Area::new(Id::new("sugerencias"))
            .order(Order::Foreground)
            .fixed_pos(field.left_bottom() + vec2(0., 5.))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).corner_radius(12).show(ui, |ui| {
                    ui.set_width(field.width() - 14.);
                    for s in a.suggestions.iter().take(8) {
                        if ui
                            .add_sized(
                                [ui.available_width(), 31.],
                                Button::new(format!("{}   {s}", ic::MAGNIFYING_GLASS)).frame(false),
                            )
                            .clicked()
                        {
                            pick = Some(s.clone());
                        }
                    }
                });
            });
        if let Some(s) = pick {
            a.search(s);
        } else if ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|p| {
                    !Rect::from_min_max(field.min, field.max + vec2(0., 295.)).contains(p)
                })
        }) {
            a.search_focus = false;
        }
    }
    let rr = Rect::from_min_max(pos2(r.right() - right + 3., r.top()), r.right_bottom());
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rr)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            if icon(ui, ic::X, "Cerrar").clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            if icon(ui, ic::SQUARE, "Maximizar").clicked() {
                maximize(ui.ctx());
            }
            if icon(ui, ic::MINUS, "Minimizar").clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            if w > 950. {
                if a.api.account.active() {
                    if icon(ui, ic::USER_CIRCLE, "Cuenta").clicked() {
                        a.dialog = Dialog::Session;
                    }
                } else if ui
                    .add(
                        Button::new(
                            RichText::new(format!(
                                "{}  {}",
                                ic::USER_CIRCLE,
                                if a.settings.lang == "en" {
                                    "Sign in"
                                } else {
                                    "Iniciar sesión"
                                }
                            ))
                            .color(ui.visuals().hyperlink_color),
                        )
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .corner_radius(17),
                    )
                    .clicked()
                {
                    a.dialog = Dialog::Session;
                }
                if icon(ui, ic::BELL, "Notificaciones").clicked() {
                    a.navigate(Route::Notifications);
                }
                if icon(ui, ic::PLUS, "Crear playlist").clicked() {
                    a.input.clear();
                    a.dialog = Dialog::Create;
                }
            } else if icon(ui, ic::USER_CIRCLE, "Iniciar sesión").clicked() {
                a.dialog = Dialog::Session;
            }
        },
    );
}
fn maximize(ctx: &Context) {
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
}
fn sidebar(a: &mut App, ui: &mut Ui, mini: bool) {
    let en = a.settings.lang == "en";
    let items = [
        (ic::HOUSE, "Inicio", "Home", Route::Home),
        (ic::LIGHTNING, "Shorts", "Shorts", Route::Shorts),
        (
            ic::STACK,
            "Suscripciones",
            "Subscriptions",
            Route::Subscriptions,
        ),
        (
            ic::CLOCK_COUNTER_CLOCKWISE,
            "Historial",
            "History",
            Route::History,
        ),
        (
            ic::DOWNLOAD_SIMPLE,
            "Descargas",
            "Downloads",
            Route::Downloads,
        ),
        (ic::QUEUE, "Playlists", "Playlists", Route::Lists),
        (ic::GEAR, "Ajustes", "Settings", Route::Settings),
    ];
    for (ix, (glyph, es, english, r)) in items.into_iter().enumerate() {
        if ix == 3 || ix == 6 {
            ui.add_space(8.);
            ui.separator();
            ui.add_space(8.);
            if !mini {
                ui.label(
                    RichText::new(if ix == 3 {
                        if en { "You" } else { "Vos" }
                    } else if en {
                        "More"
                    } else {
                        "Más"
                    })
                    .strong()
                    .size(16.),
                );
                ui.add_space(3.);
            }
        }
        let label = if en { english } else { es };
        let selected = a.route == r;
        let (rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), if mini { 48. } else { 40. }),
            Sense::click(),
        );
        if selected || response.hovered() {
            ui.painter().rect_filled(rect, 9, style::surface(ui));
        }
        let color = ui.visuals().text_color();
        let x = if mini {
            rect.center().x
        } else {
            rect.left() + 24.
        };
        ui.painter().text(
            pos2(x, rect.center().y),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(23.),
            color,
        );
        if !mini {
            ui.painter().text(
                pos2(rect.left() + 56., rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                color,
            );
        }
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, label)
        });
        if response.on_hover_text(label).clicked() {
            a.navigate(r);
        }
        ui.add_space(-5.);
    }
}
