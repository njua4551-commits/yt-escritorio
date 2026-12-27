use super::*;

pub(super) struct Bar<'a> {
    pub card: &'a Card,
    pub channel: &'a Channel,
    pub info: &'a WatchInfo,
    pub likes: &'a str,
    pub dislikes: &'a str,
    pub offline: bool,
    pub pending: Option<(Rating, Instant)>,
}

fn round(icon: &str) -> Button<'_> {
    Button::new(RichText::new(icon).size(22.))
        .min_size(Vec2::splat(40.))
        .corner_radius(20)
}

impl Bar<'_> {
    pub fn show(&self, a: &mut App, ui: &mut Ui) {
        let width = ui.available_width();
        let layout = Layout::left_to_right(Align::Center);
        let likes = if self.likes.is_empty() {
            "Me gusta"
        } else {
            self.likes
        };
        let label_width = ui
            .painter()
            .layout_no_wrap(
                likes.to_owned(),
                FontId::proportional(14.),
                ui.visuals().text_color(),
            )
            .size()
            .x;
        let likes = if label_width > 110. || width < 360. {
            ""
        } else {
            likes
        };
        let extra = if self.dislikes.is_empty() || width < 360. {
            0.
        } else {
            6. + ui
                .painter()
                .layout_no_wrap(
                    self.dislikes.to_owned(),
                    FontId::proportional(14.),
                    ui.visuals().text_color(),
                )
                .size()
                .x
        };
        let vote_width = if self.offline {
            0.
        } else {
            110. + extra + if likes.is_empty() { 0. } else { label_width }
        };
        let share = !self.card.id.starts_with("local-");
        let actions = vote_width + if share { 48. } else { 0. } + 40.;
        let separate = width - actions
            < if self.info.collaborators.is_empty() {
                335.
            } else {
                435.
            }
            && !self.channel.name.is_empty();
        let left = if separate {
            width
        } else {
            width - actions - 16.
        };
        let join = !self.offline && self.info.membership && valid_id(&self.channel.id);
        let inline_join = join && left >= 535.;
        let row = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            ui.spacing_mut().button_padding.x = 8.;
        };
        if !self.channel.name.is_empty() {
            ui.allocate_ui_with_layout(vec2(width, 40.), layout, |ui| {
                row(ui);
                self.identity(a, ui, left, inline_join);
                if !separate {
                    ui.add_space((ui.available_width() - actions).max(0.));
                    self.actions(a, ui, likes, share, join && !inline_join);
                }
            });
        }
        if separate || self.channel.name.is_empty() {
            ui.allocate_ui_with_layout(vec2(width, 40.), layout, |ui| {
                row(ui);
                self.actions(a, ui, likes, share, join && !inline_join);
            });
        }
    }

    fn identity(&self, a: &mut App, ui: &mut Ui, width: f32, join: bool) {
        let c = self.channel;
        let others = &self.info.collaborators;
        let can_subscribe = !self.offline && !c.id.is_empty();
        let subscribed = can_subscribe && (c.subscribed || a.db.subscribed(&c.id).unwrap_or(false));
        let mut reserved = if can_subscribe { 132. } else { 0. };
        if subscribed && others.is_empty() {
            reserved += 48.;
        }
        if join {
            reserved += 88.;
        }
        let name = if self.info.byline.is_empty() {
            &c.name
        } else {
            &self.info.byline
        };
        let fg = ui.visuals().text_color();
        let mut job = text::LayoutJob::default();
        let label = TextFormat::simple(FontId::new(16., FontFamily::Name("Negrita".into())), fg);
        if c.verified {
            let suffix = name.strip_prefix(&c.name).unwrap_or("");
            job.append(
                if suffix.is_empty() { name } else { &c.name },
                0.,
                label.clone(),
            );
            job.append(
                ic::CHECK_CIRCLE,
                4.,
                TextFormat::simple(
                    FontId::new(15., FontFamily::Name("phosphor-fill".into())),
                    style::muted(ui),
                ),
            );
            job.append(suffix, 0., label);
        } else {
            job.append(name, 0., label);
        }
        job.wrap = text::TextWrapping::truncate_at_width((width - reserved - 52.).max(42.));
        let title = ui.fonts(|fonts| fonts.layout_job(job));
        let sub = (!c.subscribers.is_empty()).then(|| {
            let mut job = text::LayoutJob::simple_singleline(
                c.subscribers.clone(),
                FontId::proportional(12.),
                style::muted(ui),
            );
            job.wrap = text::TextWrapping::truncate_at_width((width - reserved - 52.).max(42.));
            ui.fonts(|fonts| fonts.layout_job(job))
        });
        let text_width = title.size().x.max(sub.as_ref().map_or(0., |s| s.size().x));
        let (rect, channel) = ui.allocate_exact_size(vec2(52. + text_width, 40.), Sense::click());
        let photo = Rect::from_min_size(rect.min, Vec2::splat(40.));
        if let Some(other) = others.first().filter(|other| !other.avatar.is_empty()) {
            let back = Rect::from_min_size(photo.min, Vec2::splat(28.));
            let front = Rect::from_min_size(photo.max - Vec2::splat(25.), Vec2::splat(25.));
            image_at(ui, &mut a.images, &c.avatar, back, 14);
            ui.painter()
                .circle_filled(front.center(), 14.5, ui.visuals().panel_fill);
            image_at(ui, &mut a.images, &other.avatar, front, 13);
        } else {
            image_at(ui, &mut a.images, &c.avatar, photo, 20);
            if c.avatar.is_empty() {
                ui.painter().text(
                    photo.center(),
                    Align2::CENTER_CENTER,
                    c.name.chars().next().unwrap_or_default(),
                    FontId::proportional(18.),
                    fg,
                );
            }
        }
        let x = rect.left() + 52.;
        let top = rect.center().y - (title.size().y + sub.as_ref().map_or(0., |s| s.size().y)) / 2.;
        if let Some(sub) = sub {
            ui.painter().galley(pos2(x, top + title.size().y), sub, fg);
        }
        ui.painter().galley(pos2(x, top), title, fg);
        channel.widget_info(|| WidgetInfo::labeled(WidgetType::Button, !c.id.is_empty(), name));
        let mut channel = channel
            .on_hover_text(name)
            .on_hover_cursor(CursorIcon::PointingHand);
        if can_subscribe {
            ui.add_space(12.);
        }
        if join
            && ui
                .add(
                    Button::new("Unirme")
                        .min_size(vec2(80., 40.))
                        .corner_radius(20),
                )
                .on_hover_text("Ver membresías en YouTube")
                .clicked()
        {
            self.join(ui);
        }
        if can_subscribe {
            let button = if subscribed {
                Button::new("Suscrito")
            } else {
                Button::new(RichText::new("Suscribirse").color(ui.visuals().panel_fill)).fill(fg)
            };
            let subscribe = ui.add(button.min_size(vec2(112., 40.)).corner_radius(20));
            if others.is_empty() {
                if subscribe.clicked() {
                    a.subscribe(c.clone(), !subscribed);
                }
                if subscribed {
                    feeds::bell(a, ui, c);
                }
            } else {
                channel = channel.union(subscribe.on_hover_text("Elegir canal"));
            }
        }
        if others.is_empty() {
            if channel.clicked() && !c.id.is_empty() {
                a.navigate(Route::Channel(c.id.clone(), "videos".into()));
            }
        } else {
            Popup::menu(&channel).show(|ui| {
                for creator in std::iter::once(c).chain(others) {
                    ui.horizontal(|ui| {
                        avatar(ui, &mut a.images, &creator.avatar, &creator.name, 32.);
                        if ui
                            .add_sized([178., 34.], Button::new(&creator.name).truncate())
                            .on_hover_text(&creator.name)
                            .clicked()
                        {
                            a.navigate(Route::Channel(creator.id.clone(), "videos".into()));
                            ui.close();
                        }
                        if can_subscribe {
                            feeds::subscribe(a, ui, creator);
                        }
                    });
                }
            });
        }
    }

    fn join(&self, ui: &Ui) {
        ui.ctx().open_url(OpenUrl::new_tab(format!(
            "https://www.youtube.com/channel/{}/join",
            self.channel.id
        )));
    }

    fn actions(&self, a: &mut App, ui: &mut Ui, likes: &str, share: bool, join: bool) {
        if !self.offline {
            let active = self.pending.map(|(r, _)| r).or(self.info.rating);
            let saving = |button| {
                self.pending.and_then(|(vote, at)| {
                    (vote == button || (vote == Rating::None && self.info.rating == Some(button)))
                        .then_some(at)
                })
            };
            ui.spacing_mut().item_spacing.x = 0.;
            let up = vote_button(
                ui,
                true,
                likes,
                active == Some(Rating::Like),
                saving(Rating::Like),
                true,
            );
            if up.clicked() {
                a.rate(Rating::Like);
            }
            ui.spacing_mut().item_spacing.x = 8.;
            let down = vote_button(
                ui,
                false,
                if likes.is_empty() { "" } else { self.dislikes },
                active == Some(Rating::Dislike),
                saving(Rating::Dislike),
                true,
            );
            if down.clicked() {
                a.rate(Rating::Dislike);
            }
            ui.painter().vline(
                up.rect.right(),
                up.rect.y_range().shrink(8.),
                Stroke::new(1_f32, style::muted(ui).gamma_multiply(0.5)),
            );
        }
        if share
            && ui
                .add(round(ic::SHARE_FAT))
                .on_hover_text("Compartir · Copiar enlace")
                .clicked()
        {
            ui.ctx().copy_text(self.card.link());
            a.message("Enlace copiado");
        }
        let more = ui.add(round(ic::DOTS_THREE)).on_hover_text("Más acciones");
        Popup::menu(&more).show(|ui| {
            if join
                && ui
                    .button(format!("{}  Unirme en YouTube", ic::ARROW_SQUARE_OUT))
                    .clicked()
            {
                ui.close();
                self.join(ui);
            }
            if ui
                .selectable_label(a.settings.music, format!("{}  Modo música", ic::HEADPHONES))
                .clicked()
            {
                ui.close();
                a.music_mode();
            }
            if ui
                .button(format!("{}  Guardar", ic::BOOKMARK_SIMPLE))
                .clicked()
            {
                ui.close();
                a.dialog = Dialog::Save(self.card.clone());
            }
            if !self.offline {
                let download = a
                    .jobs
                    .iter()
                    .find(|j| j.card.id == self.card.id && j.state != "canceled");
                let caption = match download.map(|j| j.state.as_str()) {
                    Some("running") => "Descarga en curso",
                    Some("queued") => "Descarga en cola",
                    Some("paused") => "Descarga pausada",
                    Some("done") => "Descargar otra versión",
                    _ => "Descargar",
                };
                if ui
                    .button(format!("{}  {caption}", ic::DOWNLOAD_SIMPLE))
                    .clicked()
                {
                    ui.close();
                    a.dialog = Dialog::Download(self.card.clone());
                }
                if ui.button(format!("{}  Reportar video", ic::FLAG)).clicked() {
                    ui.close();
                    a.report_dialog(self.card.id.clone());
                }
            }
        });
    }
}
