mod audio;
mod dialogs;
mod feeds;
mod library;
mod notifications;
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
fn next_button(a: &mut App, ui: &mut Ui) {
    let Some(next) = a.next_track() else { return };
    let hint = format!("Siguiente (Mayús + N): {}", next.title);
    if icon(ui, ic::SKIP_FORWARD, &hint).clicked() {
        a.skip_next();
    }
}

pub fn draw(a: &mut App, ctx: &Context) {
    a.inbox.area = None;
    if a.watch.is_some()
        && !ctx.wants_keyboard_input()
        && !a.search_focus
        && matches!(a.dialog, Dialog::None)
        && !Popup::is_any_open(ctx)
        && ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, Event::Key {
            key: Key::N, pressed: true, repeat: false, modifiers, ..
        } if *modifiers == Modifiers::SHIFT)
            })
        })
    {
        a.skip_next();
    }
    let safe = ctx.available_rect();
    if !Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(Key::Escape)) {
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
        let player_menu = a.watch.is_some()
            && (matches!(a.route, Route::Watch(_))
                || (a.route == Route::Shorts && safe.width() < 860.));
        TopBottomPanel::top("top")
            .exact_height(56.)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                if compact {
                    compact_header(a, ui);
                } else {
                    header(a, ui, player_menu);
                }
            });
        if compact {
            TopBottomPanel::bottom("navegación")
                .exact_height(56.)
                .frame(Frame::NONE.fill(ctx.style().visuals.panel_fill))
                .show(ctx, |ui| compact_navigation(a, ui));
        }
        if a.route != Route::Downloads
            && let Some(job) = a
                .jobs
                .iter()
                .find(|j| j.state == "running")
                .or_else(|| a.jobs.iter().find(|j| j.state == "queued"))
        {
            let p = &job.progress;
            let mut status = if job.state == "queued" {
                "En cola".to_owned()
            } else {
                p.label().to_owned()
            };
            if job.state == "running" {
                let r = p.ratio().unwrap_or_default();
                status.push_str(&format!(" · {:.0} %", 100. * r));
                if p.eta > 0. && !compact {
                    status.push_str(&format!(" · faltan {}", clock(p.eta)));
                }
            }
            let title = job.card.title.clone();
            let ratio = p.ratio().filter(|_| job.state == "running");
            TopBottomPanel::bottom("descarga_activa")
                .exact_height(38.)
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        if ui.button("Descargas").clicked() {
                            a.navigate(Route::Downloads);
                        }
                        if let Some(r) = ratio {
                            ui.add(
                                ProgressBar::new(r)
                                    .desired_width(if compact { 48. } else { 118. })
                                    .desired_height(7.),
                            );
                        } else {
                            ui.spinner();
                        }
                        ui.strong(status);
                        if !compact {
                            ui.add(Label::new(title).truncate());
                        }
                    });
                });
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
                        next_button(a, ui);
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
        let narrow = safe.width() < 1000.;
        let visible = if player_menu {
            a.watch.as_ref().is_some_and(|w| w.sidebar_open)
        } else {
            !narrow || !a.collapsed
        };
        if !compact && visible {
            let mini = !player_menu && (a.collapsed || narrow);
            SidePanel::left("menu")
                .resizable(false)
                .exact_width(if mini { 72. } else { 240. })
                .show_separator_line(false)
                .frame(
                    Frame::NONE
                        .fill(ctx.style().visuals.panel_fill)
                        .inner_margin(Margin::symmetric(if mini { 4 } else { 12 }, 8)),
                )
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| sidebar(a, ui, mini));
                });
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
fn compact_header(a: &mut App, ui: &mut Ui) {
    ui.horizontal_centered(|ui| {
        ui.menu_button(RichText::new(ic::LIST).size(23.), |ui| {
            for (name, r) in [
                ("Inicio", Route::Home),
                ("Historial", Route::History),
                ("Playlists", Route::Lists),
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
            [ui.available_width() - 88., 38.],
            TextEdit::singleline(&mut a.query)
                .id(Id::new("search"))
                .hint_text("Buscar en YouTube"),
        );
        suggestions(a, ui, &edit, edit.rect);
        if icon(ui, ic::MAGNIFYING_GLASS, "Buscar").clicked() {
            a.search(a.query.clone());
        }
        notifications::bell(a, ui);
    });
}
fn suggestions(a: &mut App, ui: &Ui, edit: &Response, field: Rect) {
    if edit.clicked() || edit.changed() || edit.gained_focus() {
        a.search_focus = true;
        a.suggestions = a.db.searches(a.query.trim()).unwrap_or_default();
        a.recent_count = a.suggestions.len();
        a.suggestion_index = None;
        a.suggest_at = Some(Instant::now());
    }
    let room = ui.ctx().screen_rect().bottom() - field.bottom() - 24.;
    let n = a.suggestions.len().min(8).min((room / 40.) as usize);
    let mut index = a.suggestion_index.filter(|&i| i < n && a.search_focus);
    if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        let q = index.map_or(&a.query, |i| &a.suggestions[i]);
        a.search(q.clone());
        return;
    }
    if !a.search_focus || n == 0 {
        return;
    }
    if edit.has_focus() {
        if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
            index = Some(index.map_or(0, |i| (i + 1) % n));
        } else if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
            index = Some(index.map_or(n - 1, |i| (i + n - 1) % n));
        }
    }
    a.suggestion_index = index;
    let mut pick = None;
    let popup = Area::new(Id::new("sugerencias"))
        .order(Order::Foreground)
        .fixed_pos(field.left_bottom() + vec2(0., 5.))
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style())
                .corner_radius(15)
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.set_width(field.width() - 14.);
                    ui.spacing_mut().item_spacing.y = 0.;
                    for (i, s) in a.suggestions.iter().take(n).enumerate() {
                        let recent = i < a.recent_count;
                        let glyph = if recent {
                            ic::CLOCK_COUNTER_CLOCKWISE
                        } else {
                            ic::MAGNIFYING_GLASS
                        };
                        let (rect, r) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::click());
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, s));
                        if r.hovered() || r.has_focus() || index == Some(i) {
                            ui.painter().rect_filled(rect, 9, style::surface(ui));
                        }
                        ui.painter().text(
                            rect.left_center() + vec2(20., 0.),
                            Align2::CENTER_CENTER,
                            glyph,
                            FontId::proportional(19.),
                            style::muted(ui),
                        );
                        let text =
                            Rect::from_min_max(rect.min + vec2(42., 0.), rect.max - vec2(10., 0.));
                        ui.scope_builder(
                            UiBuilder::new()
                                .max_rect(text)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| {
                                ui.add(
                                    Label::new(RichText::new(s).size(15.))
                                        .sense(Sense::hover())
                                        .truncate(),
                                );
                            },
                        );
                        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            pick = Some(s.clone());
                        }
                    }
                });
        });
    if let Some(q) = pick {
        a.search(q);
    } else if !edit.has_focus() && !popup.response.contains_pointer() {
        a.search_focus = false;
    }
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
                if en { "Downloads" } else { "Descargas" },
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
fn header(a: &mut App, ui: &mut Ui, player_menu: bool) {
    let r = ui.max_rect();
    let w = r.width();
    let left = if w > 920. { 192. } else { 148. };
    let right = if w > 950. { 305. } else { 185. };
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
            if icon(ui, ic::LIST, "Menú").clicked() {
                if player_menu {
                    if let Some(w) = &mut a.watch {
                        w.sidebar_open = !w.sidebar_open;
                    }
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
        if ui.memory(|m| m.has_focus(Id::new("search"))) {
            Stroke::new(1.5_f32, ui.visuals().hyperlink_color)
        } else {
            Stroke::new(1_f32, ui.visuals().widgets.noninteractive.bg_stroke.color)
        },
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
        pos2(
            split - if a.query.is_empty() { 5. } else { 36. },
            field.bottom() - 4.,
        ),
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
    if !a.query.is_empty()
        && ui
            .put(
                Rect::from_center_size(pos2(split - 18., field.center().y), vec2(30., 30.)),
                Button::new(ic::X).frame(false),
            )
            .on_hover_text("Borrar búsqueda")
            .clicked()
    {
        a.query.clear();
        er.request_focus();
        a.search_focus = false;
    }
    suggestions(a, ui, &er, field);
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
            let session_status = a.login_status().label(a.settings.lang == "en");
            let account_label = session_status
                .as_deref()
                .unwrap_or(if a.api.account.active() {
                    "Cuenta"
                } else {
                    "Iniciar sesión"
                });
            if w > 950. {
                if a.api.account.active() || session_status.is_some() {
                    if icon(ui, ic::USER_CIRCLE, account_label).clicked() {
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
                notifications::bell(a, ui);
                if icon(ui, ic::PLUS, "Crear playlist").clicked() {
                    a.input.clear();
                    a.dialog = Dialog::Create;
                }
            } else {
                if icon(ui, ic::USER_CIRCLE, account_label).clicked() {
                    a.dialog = Dialog::Session;
                }
                notifications::bell(a, ui);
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
            vec2(ui.available_width(), if mini { 62. } else { 40. }),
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
            pos2(x, rect.center().y - if mini { 9. } else { 0. }),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(23.),
            color,
        );
        if mini {
            let short = if r == Route::Subscriptions {
                if en { "Subs" } else { "Suscritos" }
            } else {
                label
            };
            ui.painter().text(
                pos2(x, rect.center().y + 14.),
                Align2::CENTER_CENTER,
                short,
                FontId::proportional(10.5),
                color,
            );
        } else {
            ui.painter().text(
                pos2(rect.left() + 56., rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                color,
            );
        }
        if r == Route::Downloads {
            let count = a
                .jobs
                .iter()
                .filter(|j| matches!(j.state.as_str(), "running" | "queued"))
                .count();
            if count > 0 {
                let center = if mini {
                    rect.center() + vec2(13., -17.)
                } else {
                    rect.right_center() - vec2(20., 0.)
                };
                ui.painter()
                    .circle_filled(center, 10., Color32::from_rgb(198, 22, 35));
                ui.painter().text(
                    center,
                    Align2::CENTER_CENTER,
                    count.min(99).to_string(),
                    FontId::proportional(11.),
                    Color32::WHITE,
                );
            }
        }
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, label)
        });
        if response.on_hover_text(label).clicked() {
            a.navigate(r);
            a.collapsed = true;
        }
        ui.add_space(-5.);
    }
}
