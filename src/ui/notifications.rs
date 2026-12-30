use super::*;

pub(super) fn bell(a: &mut App, ui: &mut Ui) {
    let count = a.inbox.unread();
    let bell = icon(ui, ic::BELL, &format!("Notificaciones · {count} sin leer"));
    if count > 0 {
        let center = bell.rect.center() + vec2(9., -9.);
        let badge = Rect::from_center_size(center, vec2(if count > 9 { 24. } else { 17. }, 17.));
        ui.painter()
            .rect_filled(badge, 9, Color32::from_rgb(202, 0, 24));
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            if count > 99 {
                "99+".into()
            } else {
                count.to_string()
            },
            FontId::proportional(12.),
            Color32::WHITE,
        );
    }
    let width = (ui.ctx().screen_rect().width() - 40.).clamp(240., 462.);
    let height = (ui.ctx().screen_rect().height() - 232.).clamp(90., 510.);
    let popup = Popup::from_toggle_button_response(&bell)
        .align(RectAlign::BOTTOM_END)
        .width(width)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(width);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Notificaciones");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon(ui, ic::X, "Cerrar").clicked() {
                            ui.close();
                        }
                        if a.api.account.web() {
                            if a.inbox.loading {
                                ui.spinner();
                            } else if icon(ui, ic::ARROW_CLOCKWISE, "Actualizar").clicked() {
                                a.fetch_notices(true);
                            }
                            if icon(ui, ic::GEAR, "Preferencias en YouTube").clicked() {
                                ui.ctx().open_url(OpenUrl::new_tab(
                                    "https://www.youtube.com/account_notifications",
                                ));
                                ui.close();
                            }
                        }
                    });
                });
                ui.separator();
                if !a.api.account.web() {
                    ui.label(
                        "Conectá tu sesión del navegador para recibir notificaciones de YouTube.",
                    );
                    if ui.button("Conectar cuenta").clicked() {
                        a.dialog = Dialog::Session;
                        ui.close();
                    }
                    return;
                }
                if bell.clicked() && !a.inbox.failed {
                    a.fetch_notices(true);
                }
                if a.inbox.failed {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("No se pudo actualizar. Revisá la conexión o la sesión.");
                        if ui.button("Reintentar").clicked() {
                            a.fetch_notices(true);
                        }
                    });
                }
                if a.inbox.items.is_empty() {
                    if !a.inbox.failed {
                        ui.label(if a.inbox.loading {
                            "Buscando notificaciones…"
                        } else {
                            "Todavía no hay notificaciones."
                        });
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    if pill(ui, "Todas", !a.inbox.unread_only).clicked() {
                        a.inbox.unread_only = false;
                    }
                    if pill(ui, "Sin leer", a.inbox.unread_only).clicked() {
                        a.inbox.unread_only = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if count > 0
                            && icon(ui, ic::CHECKS, "Marcar todas como leídas en esta sesión")
                                .clicked()
                        {
                            for n in &mut a.inbox.items {
                                n.read = true;
                            }
                        }
                    });
                });
                if a.inbox.unread_only && a.inbox.unread() == 0 {
                    ui.label("Estás al día.");
                }
                let mut open = None;
                let rows = if a.inbox.unread_only {
                    a.inbox.unread()
                } else {
                    a.inbox.items.len()
                };
                ui.set_min_height(
                    (rows as f32 * (86. + ui.spacing().item_spacing.y)).min(height)
                        + ui.min_size().y,
                );
                ScrollArea::vertical()
                    .max_height(height)
                    .id_salt(("avisos", a.inbox.unread_only))
                    .show(ui, |ui| {
                        for item in &mut a.inbox.items {
                            if a.inbox.unread_only && item.read {
                                continue;
                            }
                            let c = &item.card;
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 86.),
                                Sense::click(),
                            );
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                            resp.widget_info(|| {
                                WidgetInfo::labeled(WidgetType::Button, true, &c.title)
                            });
                            if resp.hovered() || resp.has_focus() {
                                ui.painter().rect_filled(
                                    r,
                                    8,
                                    ui.visuals().widgets.hovered.bg_fill,
                                );
                            }
                            if !item.read {
                                ui.painter().circle_filled(
                                    r.left_center() + vec2(7., 0.),
                                    4.,
                                    ui.visuals().hyperlink_color,
                                );
                            }
                            let photo =
                                Rect::from_min_size(r.min + vec2(19., 13.), Vec2::splat(42.));
                            image_at(ui, &mut a.images, &c.avatar, photo, 21);
                            if c.avatar.is_empty() {
                                ui.painter().text(
                                    photo.center(),
                                    Align2::CENTER_CENTER,
                                    ic::BELL,
                                    FontId::proportional(20.),
                                    style::muted(ui),
                                );
                            }
                            let mut text = r.shrink2(vec2(6., 8.));
                            text.min.x = photo.right() + 11.;
                            if !c.thumb.is_empty() && r.width() > 330. {
                                let thumb = Rect::from_min_size(
                                    pos2(text.right() - 92., photo.top()),
                                    vec2(92., 52.),
                                );
                                image_at(ui, &mut a.images, &c.thumb, thumb, 7);
                                text.max.x = thumb.left() - 10.;
                            }
                            let mut job = egui::text::LayoutJob::simple(
                                c.title.clone(),
                                FontId::proportional(14.),
                                ui.visuals().text_color(),
                                text.width(),
                            );
                            job.wrap.max_rows = 3;
                            let label = ui.fonts(|f| f.layout_job(job));
                            ui.painter()
                                .galley(text.min, label.clone(), ui.visuals().text_color());
                            ui.painter().text(
                                text.min + vec2(0., label.size().y + 4.),
                                Align2::LEFT_TOP,
                                &c.date,
                                FontId::proportional(12.),
                                style::muted(ui),
                            );
                            if resp.clicked() {
                                item.read = true;
                                if let Some(url) = &item.link {
                                    ui.ctx().open_url(OpenUrl::new_tab(url));
                                    ui.close();
                                } else if !c.id.is_empty() {
                                    open = Some(c.clone());
                                    ui.close();
                                }
                            }
                            if item.link.is_none() && c.id.is_empty() {
                                resp.on_hover_text(if item.read {
                                    "Sin enlace disponible"
                                } else {
                                    "Marcar como leída en esta sesión"
                                });
                            } else if item.link.is_some() {
                                resp.on_hover_text("Abrir en YouTube");
                            } else if label.elided {
                                resp.on_hover_text(&c.title);
                            }
                        }
                    });
                if let Some(card) = open {
                    a.open(card);
                }
            });
        });
    a.inbox.area = popup.map(|p| p.response.rect);
}
