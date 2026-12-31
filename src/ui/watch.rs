use super::*;
use crate::app::Watching;
mod byline;
pub fn view(a: &mut App, ui: &mut Ui) {
    if a.watch.is_none() {
        return;
    }
    let width = ui.available_width();
    let side = width >= 860. && !a.theatre && a.watch.as_ref().is_some_and(|w| w.file.is_none());
    let rw = if width >= 1160. { 400. } else { 300. };
    let lw = if side { width - rw - 20. } else { width };
    ScrollArea::vertical()
        .id_salt(("watch", a.serial))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 20.;
                ui.allocate_ui_with_layout(vec2(lw, 0.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(lw);
                    player(
                        a,
                        ui,
                        vec2(
                            lw,
                            if a.settings.music {
                                156.
                            } else {
                                (lw * 9. / 16.)
                                    .min(ui.ctx().input(|i| i.screen_rect().height() * 0.81))
                            },
                        ),
                    );
                    details(a, ui);
                    comments(a, ui);
                });
                if side {
                    ui.allocate_ui_with_layout(vec2(rw, 0.), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(rw);
                        related(a, ui);
                    });
                }
            });
            if !side {
                related(a, ui);
            }
        });
}
pub fn player(a: &mut App, ui: &mut Ui, size: Vec2) {
    let size = size.max(vec2(1., 1.));
    let (r, res) = ui.allocate_exact_size(size, Sense::click_and_drag());
    ui.painter()
        .rect_filled(r, if a.full || a.pip { 0 } else { 10 }, Color32::BLACK);
    let Some(w) = &mut a.watch else { return };
    let short = a.route == Route::Shorts;
    let inside = ui.rect_contains_pointer(r);
    if inside && ui.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_down()) {
        w.hover = Instant::now();
    }
    let controls = a.settings.music
        || w.hover.elapsed() < Duration::from_secs(2)
        || Popup::is_any_open(ui.ctx())
        || ui.ctx().dragged_id().is_some()
        || a.player.as_ref().is_none_or(|p| p.paused);
    let panel = if controls {
        if size.x < 590. { 65. } else { 74. }
    } else {
        0.
    };
    let err = w.error.clone();
    // Keep the last frame and controls in place during a quick automatic switch.
    let show_player = a.player.as_ref().is_some_and(|p| {
        p.ready
            || (p.switching_quality()
                && w.loading_since
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(1)))
    });
    if !err.is_empty() || !show_player {
        if let Some(p) = &mut a.player {
            p.hide();
        }
        let area = Rect::from_center_size(
            r.center(),
            vec2((r.width() - 24.).clamp(60., 520.), r.height().min(120.)),
        );
        let offline = w.file.is_some();
        let mut retry = false;
        {
            let mut overlay = ui.new_child(
                UiBuilder::new()
                    .max_rect(area)
                    .layout(Layout::top_down(Align::Center)),
            );
            let ui = &mut overlay;
            ui.visuals_mut().override_text_color = Some(Color32::WHITE);
            if w.finished && err.is_empty() {
                ui.label(if w.card.live {
                    "Terminó la transmisión"
                } else {
                    "El video terminó"
                });
                if w.card.live {
                    retry = pill(ui, "Reconectar", false).clicked();
                } else if pill(ui, "Volver a reproducir", false).clicked() {
                    w.start = 0.;
                    w.started = false;
                    w.finished = false;
                }
            } else if err.is_empty() {
                ui.spinner();
                ui.label(if offline {
                    "Abriendo archivo…"
                } else if w.card.live {
                    if w.retried {
                        "Reconectando al directo…"
                    } else {
                        "Conectando al directo…"
                    }
                } else if a.settings.music {
                    "Preparando el audio…"
                } else {
                    "Preparando el video…"
                });
            } else {
                ui.label(RichText::new("No se pudo reproducir").strong());
                ui.label(&err);
                retry = ui.button("Reintentar").clicked();
            }
        }
        if retry {
            if offline {
                w.error.clear();
                w.started = false;
            } else {
                if w.card.live {
                    a.return_to_live();
                } else {
                    a.resolve(true);
                }
            }
        }
        return;
    }
    let Some(p) = &mut a.player else { return };
    if a.full && inside && !controls && matches!(a.dialog, Dialog::None) {
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
    let movie = if p.native_window() {
        Rect::from_min_max(
            r.min,
            pos2(r.right(), (r.bottom() - panel).max(r.top() + 1.)),
        )
    } else {
        r
    };
    if a.settings.music {
        ui.painter().text(
            pos2(r.center().x, r.top() + (r.height() - panel) * 0.5),
            Align2::CENTER_CENTER,
            format!("{}   Modo música", ic::HEADPHONES),
            FontId::proportional(20.),
            Color32::WHITE,
        );
    } else if !matches!(a.dialog, Dialog::None) && p.native_window() {
        p.hide();
    } else if ui.is_rect_visible(r) {
        if let Err(e) = p.draw(ui, movie) {
            w.error = e.to_string();
        }
    } else {
        p.hide();
    }
    if res.double_clicked() {
        a.fullscreen();
        return;
    }
    let over_bar = controls
        && ui.input(|i| {
            i.pointer
                .interact_pos()
                .is_some_and(|pt| pt.y >= r.bottom() - panel)
        });
    if res.clicked() && !over_bar {
        a.control(|p| p.toggle());
    }
    if a.pip && res.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if short && res.drag_stopped() {
        let travel = ui.input(|i| Some(i.pointer.interact_pos()?.y - i.pointer.press_origin()?.y));
        if let Some(dy) = travel.filter(|v| v.abs() > 32.) {
            a.short_step(if dy < 0. { 1 } else { -1 });
            return;
        }
    }
    if !ui.ctx().wants_keyboard_input()
        && matches!(a.dialog, Dialog::None)
        && !Popup::is_any_open(ui.ctx())
    {
        shortcuts(a, ui, short);
    }
    let mut preview = None;
    if controls {
        let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - panel), r.max);
        ui.painter()
            .rect_filled(bar, 3, Color32::from_black_alpha(207));
        let pos = bar.min + vec2(10., 3.);
        let rect = Rect::from_min_max(pos, bar.max - vec2(10., 1.));
        {
            let mut overlay = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            let ui = &mut overlay;
            ui.visuals_mut().override_text_color = Some(Color32::WHITE);
            ui.spacing_mut().item_spacing = vec2(3., 1.);
            let live = a
                .watch
                .as_ref()
                .is_some_and(|w| w.card.live && w.file.is_none());
            if live {
                ui.add_space(18.);
            } else {
                preview = seek(a, ui, r);
            }
            ui.horizontal(|ui| {
                let Some(p) = &a.player else { return };
                let (paused, volume, now, total) = (p.paused, p.volume, p.pos, p.duration);
                if icon(
                    ui,
                    if paused { ic::PLAY } else { ic::PAUSE },
                    "Reproducir / Pausar (K)",
                )
                .clicked()
                {
                    a.control(|p| p.toggle());
                }
                if !short {
                    super::next_button(a, ui);
                }
                if size.x >= 380.
                    && icon(
                        ui,
                        if volume <= 0. {
                            ic::SPEAKER_SLASH
                        } else {
                            ic::SPEAKER_HIGH
                        },
                        if volume > 0. {
                            "Silenciar (M)"
                        } else {
                            "Activar sonido (M)"
                        },
                    )
                    .clicked()
                {
                    toggle_sound(a);
                }
                if size.x >= 590. {
                    let mut vol = volume;
                    ui.spacing_mut().slider_width = 55.;
                    if ui
                        .add(Slider::new(&mut vol, 0.0..=100.).show_value(false))
                        .on_hover_text("Volumen")
                        .changed()
                    {
                        a.control(|p| p.volume(vol));
                    }
                    if size.x >= 680. {
                        ui.add_sized(
                            [45., 20.],
                            Label::new(RichText::new(format!("{vol:.0}%")).size(12.)).extend(),
                        );
                        ui.add_space(6.);
                    }
                }
                if live {
                    let text = if paused { "Volver al vivo" } else { "EN VIVO" };
                    if ui
                        .button(
                            RichText::new(text)
                                .color(if paused {
                                    Color32::WHITE
                                } else {
                                    Color32::LIGHT_RED
                                })
                                .strong(),
                        )
                        .on_hover_text("Reconectar al punto actual de la transmisión")
                        .clicked()
                    {
                        a.return_to_live();
                    }
                } else if size.x >= 350. {
                    ui.label(RichText::new(format!("{} / {}", clock(now), clock(total))).size(12.));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(
                        ui,
                        if a.full {
                            ic::CORNERS_IN
                        } else {
                            ic::CORNERS_OUT
                        },
                        "Pantalla completa (F)",
                    )
                    .clicked()
                    {
                        a.fullscreen();
                    }
                    if !short
                        && !a.settings.music
                        && icon(ui, ic::PICTURE_IN_PICTURE, "Ventana flotante").clicked()
                    {
                        a.toggle_pip();
                    }
                    if size.x > 520.
                        && !short
                        && !a.pip
                        && icon(ui, ic::RECTANGLE, "Modo teatro").clicked()
                    {
                        a.theatre = !a.theatre;
                    }
                    if size.x >= 720. && !live {
                        ui.menu_button(format!("{}×", a.settings.speed), |ui| {
                            ui.visuals_mut().override_text_color = None;
                            speed_options(a, ui);
                        })
                        .response
                        .on_hover_text("Velocidad (< / >)");
                    }
                    ui.menu_button(RichText::new(ic::GEAR).size(20.), |ui| {
                        ui.visuals_mut().override_text_color = None;
                        if let Some(w) = &mut a.watch {
                            w.hover = Instant::now();
                        }
                        player_menu(a, ui);
                    })
                    .response
                    .on_hover_text(if a.settings.lang == "en" {
                        "Playback settings"
                    } else {
                        "Ajustes de reproducción"
                    });
                    if size.x > 450.
                        && !a.settings.music
                        && a.watch
                            .as_ref()
                            .is_some_and(|w| w.media.as_ref().is_some_and(|m| !m.subs.is_empty()))
                    {
                        ui.menu_button(RichText::new(ic::CLOSED_CAPTIONING).size(21.), |ui| {
                            ui.visuals_mut().override_text_color = None;
                            captions(a, ui);
                        })
                        .response
                        .on_hover_text("Subtítulos");
                    }
                });
            });
        }
    }
    if let Some(p) = &mut a.player {
        p.preview_area(ui, a.inbox.area.or(preview));
    }
}
fn seek(a: &mut App, ui: &mut Ui, player: Rect) -> Option<Rect> {
    let p = a.player.as_ref()?;
    let (total, now) = (p.duration, p.pos);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 17.), Sense::click_and_drag());
    let res = res.on_hover_cursor(CursorIcon::PointingHand);
    let y = r.center().y;
    let track = Rect::from_min_max(pos2(r.left(), y - 1.7), pos2(r.right(), y + 1.7));
    ui.painter().rect_filled(track, 1, Color32::from_gray(110));
    if total <= 0. || r.width() <= 0. {
        return None;
    }
    let active = res.dragged() || res.drag_stopped() || res.clicked();
    let pointer = (active || res.hovered())
        .then(|| ui.input(|i| i.pointer.interact_pos()))
        .flatten()
        .map(|pt| pt.x.clamp(r.left(), r.right()));
    let elapsed = r.left() + r.width() * (now / total).clamp(0., 1.) as f32;
    let x = pointer.filter(|_| active).unwrap_or(elapsed);
    ui.painter().rect_filled(
        Rect::from_min_max(track.min, pos2(x, track.bottom())),
        1,
        style::RED,
    );
    if let Some(m) = a.watch.as_ref().and_then(|w| w.media.as_ref()) {
        for (start, _) in &m.chapters {
            let x = r.left() + r.width() * (*start / total) as f32;
            ui.painter()
                .vline(x, track.y_range(), Stroke::new(2_f32, Color32::BLACK));
        }
    }
    let pointer = pointer?;
    ui.painter().circle_filled(pos2(x, y), 5., style::RED);
    let t = f64::from((pointer - r.left()) / r.width()) * total;
    // Scrub through thumbnails without restarting the stream on every mouse move.
    if res.clicked() || res.drag_stopped() {
        a.control(|p| p.seek(t));
    }
    if a.inbox.area.is_some() {
        return None;
    }
    let bottom = r.top() - 10.;
    let bounds = player.intersect(ui.clip_rect()).shrink(6.);
    if bounds.width() < 82. || bottom - bounds.top() < 30. {
        return None;
    }
    let frame = a
        .watch
        .as_ref()?
        .media
        .as_ref()
        .and_then(|m| m.board.as_ref())
        .and_then(|b| {
            let (url, index) = b.frame(t);
            let sheet = a.images.storyboard(url, ui.ctx())?;
            let [x, y, w, h] = b.crop(index, [sheet.size.x as usize, sheet.size.y as usize])?;
            let tile = vec2(w as f32, h as f32);
            let uv = Rect::from_min_size(
                ((vec2(x as f32, y as f32) + Vec2::splat(0.5)) / sheet.size).to_pos2(),
                (tile - Vec2::splat(1.)) / sheet.size,
            );
            let scale = ((bounds.width() - 4.).min(212.) / tile.x)
                .min((bottom - bounds.top() - 30.).min(120.) / tile.y);
            (scale * tile.y > 28.).then_some((sheet.id, uv, tile * scale))
        });
    let mut size = frame.map_or(vec2(82., 28.), |(_, _, v)| {
        vec2((v.x + 4.).max(82.), v.y + 30.)
    });
    let mut label = clock(t);
    if let Some(media) = a.watch.as_ref()?.media.as_ref()
        && let Some((_, title)) = media.chapters.iter().rev().find(|(start, _)| *start <= t)
        && !title.is_empty()
    {
        size.x = size.x.max(bounds.width().min(260.));
        label.push_str(" · ");
        label.push_str(title);
    }
    let left =
        (pointer - size.x * 0.5).clamp(bounds.left(), (bounds.right() - size.x).max(bounds.left()));
    let area = Rect::from_min_size(pos2(left, bottom - size.y), size);
    let painter = ui.painter();
    painter.rect_filled(area, 5, Color32::from_gray(18));
    painter.rect_stroke(
        area,
        5,
        Stroke::new(1_f32, Color32::from_gray(165)),
        StrokeKind::Inside,
    );
    if let Some((id, uv, size)) = frame {
        let image = Rect::from_center_size(area.center_top() + vec2(0., 2. + size.y / 2.), size);
        painter.image(id, image, uv, Color32::WHITE);
    }
    let mut job =
        text::LayoutJob::simple_singleline(label, FontId::proportional(15.), Color32::WHITE);
    job.wrap = text::TextWrapping::truncate_at_width(size.x - 10.);
    let line = painter.layout_job(job);
    painter.galley(
        area.center_bottom() - vec2(line.size().x / 2., 14. + line.size().y / 2.),
        line,
        Color32::WHITE,
    );
    Some(area)
}
fn toggle_sound(a: &mut App) {
    let (Some(w), Some(p)) = (&mut a.watch, &a.player) else {
        return;
    };
    let next = if p.volume > 0. {
        w.unmute_volume = p.volume;
        0.
    } else {
        w.unmute_volume
    };
    a.control(|p| p.volume(next));
}

fn chapter_target(chapters: &[(f64, String)], pos: f64, forward: bool) -> Option<f64> {
    let index = chapters.partition_point(|(start, _)| *start <= pos);
    let target = if forward {
        index
    } else {
        index.saturating_sub(2)
    };
    chapters.get(target).map(|c| c.0)
}

#[test]
fn chapter_keys_respect_boundaries() {
    let chapters = [
        (0., "Inicio".into()),
        (20., "Medio".into()),
        (60., "Final".into()),
    ];
    assert_eq!(chapter_target(&chapters, 19., true), Some(20.));
    assert_eq!(chapter_target(&chapters, 20., true), Some(60.));
    assert_eq!(chapter_target(&chapters, 60., false), Some(20.));
    assert_eq!(chapter_target(&chapters, 63., true), None);
    assert_eq!(chapter_target(&[], 3., false), None);
}

fn shortcuts(a: &mut App, ui: &Ui, short: bool) {
    use Key::*;
    let (Some(w), Some(p)) = (&mut a.watch, &a.player) else {
        return;
    };
    // Use the typed symbol: < and > have their own key on Spanish keyboards.
    if !w.card.live
        && let Some(delta) = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Text(s) if s == "<" => Some(-0.25),
                Event::Text(s) if s == ">" => Some(0.25),
                _ => None,
            })
        })
    {
        w.hover = Instant::now();
        set_speed(a, (a.settings.speed + delta).clamp(0.25, 2.));
        return;
    }
    let Some((key, mods)) = ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                repeat,
                ..
            } if !repeat || matches!(key, ArrowUp | ArrowDown | ArrowLeft | ArrowRight | J | L) => {
                Some((*key, *modifiers))
            }
            _ => None,
        })
    }) else {
        return;
    };
    let seekable = !w.card.live && p.duration > 0.;
    if mods.any() {
        if mods.ctrl
            && !mods.alt
            && !mods.shift
            && seekable
            && matches!(key, ArrowLeft | ArrowRight)
            && let Some(m) = &w.media
            && let Some(t) = chapter_target(&m.chapters, p.pos, key == ArrowRight)
        {
            w.hover = Instant::now();
            a.control(|p| p.seek(t));
        }
        return;
    }
    const DIGITS: [Key; 10] = [Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9];
    match key {
        Space | K => a.control(|p| p.toggle()),
        M => toggle_sound(a),
        F => a.fullscreen(),
        Period | Comma if seekable && p.paused && !a.settings.music => {
            a.control(|p| p.step_frame(key == Period));
        }
        ArrowUp | ArrowDown if !short => a.control(|p| {
            p.volume((p.volume + if key == ArrowUp { 5. } else { -5. }).clamp(0., 100.))
        }),
        ArrowLeft | ArrowRight | J | L if seekable => {
            let delta = match key {
                ArrowLeft => -5.,
                ArrowRight => 5.,
                J => -10.,
                _ => 10.,
            };
            a.control(|p| p.seek_by(delta));
        }
        _ if seekable => {
            let Some(n) = DIGITS.iter().position(|k| *k == key) else {
                return;
            };
            a.control(|p| p.seek(p.duration * n as f64 / 10.));
        }
        _ => return,
    }
    if let Some(w) = &mut a.watch {
        w.hover = Instant::now();
    }
}
fn set_speed(a: &mut App, s: f64) {
    if a.settings.speed == s {
        return;
    }
    if let Some(p) = &a.player
        && let Err(e) = p.speed(s)
    {
        a.message(e.to_string());
        return;
    }
    a.settings.speed = s;
    a.persist();
}
fn speed_options(a: &mut App, ui: &mut Ui) {
    for s in [0.25, 0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.] {
        if ui
            .selectable_label(a.settings.speed == s, format!("{s}×"))
            .clicked()
        {
            set_speed(a, s);
            ui.close();
        }
    }
}
fn captions(a: &mut App, ui: &mut Ui) {
    let Some(w) = &a.watch else { return };
    let selected = w.caption.clone();
    let langs = w.media.as_ref().map(|m| m.subs.clone()).unwrap_or_default();
    if langs.is_empty() {
        ui.label("Sin pistas de subtítulos disponibles");
        return;
    }
    let mut choose = None;
    ScrollArea::vertical().max_height(250.).show(ui, |ui| {
        if ui
            .selectable_label(selected.is_empty(), "Desactivados")
            .clicked()
        {
            choose = Some((String::new(), None));
        }
        for (k, u) in langs {
            if ui.selectable_label(k == selected, &k).clicked() {
                choose = Some((k, Some(u)));
            }
        }
    });
    if let Some((lang, url)) = choose {
        a.control(|p| p.caption(url.as_deref()));
        if let Some(w) = &mut a.watch {
            w.caption = lang;
        }
        ui.close();
    }
}
fn player_menu(a: &mut App, ui: &mut Ui) {
    if ui
        .selectable_label(a.settings.music, "Modo música · Solo audio")
        .clicked()
    {
        a.music_mode();
        ui.close();
    }
    audio::player_menu(a, ui);
    if !a.settings.music {
        let en = a.settings.lang == "en";
        ui.menu_button(if en { "Quality" } else { "Calidad" }, |ui| {
            let Some(w) = &a.watch else { return };
            let q = w.quality;
            let hs = w.media.as_ref().map(|m| m.heights()).unwrap_or_default();
            if hs.is_empty() {
                ui.label(if en {
                    "Original file quality"
                } else {
                    "Calidad del archivo original"
                });
            } else {
                let auto = if en { "Auto" } else { "Automática" };
                let playing = a.player.as_ref().filter(|p| p.ready && p.active_height > 0);
                for h in std::iter::once(0).chain(hs) {
                    let label = if h == 0 {
                        match playing {
                            Some(p) if q == 0 => format!("{auto} ({}p)", p.active_height),
                            _ => auto.into(),
                        }
                    } else {
                        format!("{h}p")
                    };
                    if ui.selectable_label(q == h, label).clicked() {
                        if q != h {
                            a.quality(h);
                        }
                        ui.close();
                        break;
                    }
                }
            }
        });
    }
    ui.menu_button("Velocidad", |ui| speed_options(a, ui));
    if !a.settings.music
        && a.watch
            .as_ref()
            .is_some_and(|w| w.media.as_ref().is_some_and(|m| !m.subs.is_empty()))
    {
        ui.menu_button("Subtítulos", |ui| captions(a, ui));
    }
    let chapters = a
        .watch
        .as_ref()
        .and_then(|w| w.media.as_ref())
        .map(|m| m.chapters.clone())
        .unwrap_or_default();
    if !chapters.is_empty() {
        ui.menu_button("Capítulos", |ui| {
            for (t, s) in chapters {
                if ui.button(format!("{}  {s}", clock(t))).clicked() {
                    a.control(|p| p.seek(t));
                    ui.close();
                }
            }
        });
    }
}
fn owner(w: &Watching) -> Channel {
    let mut c = w.info.owner.clone();
    if c.id.is_empty() {
        c.id = w.card.channel_id.clone();
    }
    if c.name.is_empty() {
        c.name = w.card.channel.clone();
    }
    if c.avatar.is_empty() {
        c.avatar = w.card.avatar.clone();
    }
    c
}

/// Only move the thumb; keep the hit box and count fixed.
fn vote_button(
    ui: &mut Ui,
    up: bool,
    label: &str,
    selected: bool,
    pending: Option<Instant>,
    joined: bool,
) -> Response {
    let (icon, action) = match (up, selected) {
        (true, true) => (ic::THUMBS_UP, "Quitar Me gusta"),
        (true, false) => (ic::THUMBS_UP, "Me gusta"),
        (false, true) => (ic::THUMBS_DOWN, "Quitar No me gusta"),
        (false, false) => (
            ic::THUMBS_DOWN,
            "No me gusta · YouTube no publica este contador",
        ),
    };
    let action = if !up && !label.is_empty() {
        "No me gusta · Estimación de Return YouTube Dislike"
    } else {
        action
    };
    let fg = if selected && !joined {
        ui.visuals().panel_fill
    } else {
        ui.visuals().text_color()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(14.), fg);
    let size = if joined {
        vec2(
            if up || !label.is_empty() {
                galley.size().x + 54.
            } else {
                48.
            },
            40.,
        )
    } else if label.is_empty() {
        vec2(34., 34.)
    } else {
        vec2(galley.size().x + 49., 33.)
    };
    let mut corners = CornerRadius::same(20);
    if joined {
        if up {
            corners.ne = 0;
            corners.se = 0;
        } else {
            corners.nw = 0;
            corners.sw = 0;
        }
    }
    let mut button = Button::new("").min_size(size).corner_radius(corners);
    if selected && !joined {
        button = button.fill(ui.visuals().text_color());
    }
    let response = ui.add(button);
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::Button, ui.is_enabled(), selected, action)
    });
    // Keep animating even if the server answers before the gesture ends.
    let motion = ui.style().animation_time > 0.;
    let progress = if motion {
        let clicked = response.clicked() && pending.is_none();
        ui.data_mut(|d| {
            let id = response.id.with("thumb");
            if clicked {
                d.insert_temp(id, Instant::now());
            }
            d.get_temp::<Instant>(id)
                .map_or(1., |t| (t.elapsed().as_secs_f32() / 0.36).min(1.))
        })
    } else {
        1.
    };
    let impulse = 4. * progress * (1. - progress).powi(2);
    let center = response.rect.center();
    let origin = pos2(
        if label.is_empty() {
            center.x
        } else {
            response.rect.left() + if joined { 22. } else { 19. }
        },
        center.y,
    );
    let icon_center = origin + vec2(0., if up { -5. } else { 5. }) * impulse;
    let icon_size = if joined {
        23.
    } else if label.is_empty() {
        21.
    } else {
        18.
    };
    ui.painter().text(
        icon_center,
        Align2::CENTER_CENTER,
        icon,
        FontId::new(
            icon_size + 7. * impulse,
            if selected && joined {
                FontFamily::Name("phosphor-fill".into())
            } else {
                FontFamily::Proportional
            },
        ),
        fg,
    );
    if !label.is_empty() {
        ui.painter().galley(
            pos2(
                response.rect.left() + if joined { 40. } else { 36. },
                center.y - galley.size().y * 0.5,
            ),
            galley,
            fg,
        );
    }
    if progress < 1. {
        let ray_color = fg.linear_multiply(1. - progress);
        for i in 0..6 {
            let unit = Vec2::angled(i as f32 * std::f32::consts::TAU / 6.);
            let from = origin + unit * (11. + progress * 4.);
            ui.painter()
                .line_segment([from, from + unit * 3.], Stroke::new(1.5_f32, ray_color));
        }
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
    if let Some(at) = pending {
        let elapsed = at.elapsed();
        let delay = Duration::from_millis(450);
        if elapsed < delay {
            ui.ctx().request_repaint_after(delay - elapsed);
        } else {
            let angle = if motion {
                ui.ctx().request_repaint_after(Duration::from_millis(40));
                elapsed.as_secs_f32() * 5.
            } else {
                0.
            };
            let points = (0..=10)
                .map(|i| origin + Vec2::angled(angle + i as f32 * 0.18) * 14.)
                .collect();
            ui.painter()
                .add(Shape::line(points, Stroke::new(1.5_f32, fg)));
            return response.on_hover_text("Guardando en YouTube…");
        }
    }
    response.on_hover_text(action)
}

fn details(a: &mut App, ui: &mut Ui) {
    let Some(w) = &a.watch else { return };
    let c = w.card.clone();
    let info = w.info.clone();
    let channel = owner(w);
    let offline = w.file.is_some();
    let desc = if info.description.is_empty() {
        w.media
            .as_ref()
            .map(|m| m.description.clone())
            .unwrap_or_default()
    } else {
        info.description.clone()
    };
    let likes = if info.likes.is_empty() {
        w.media
            .as_ref()
            .map(|m| m.likes.clone())
            .unwrap_or_default()
    } else {
        info.likes.clone()
    };
    ui.add_space(5.);
    let title = if info.title.is_empty() {
        &c.title
    } else {
        &info.title
    };
    ui.add(
        Label::new(RichText::new(title).font(FontId::new(20., FontFamily::Name("Titular".into()))))
            .wrap(),
    );
    let error = if w.info_error.is_empty() {
        &info.rating_error
    } else {
        &w.info_error
    };
    let pending = w.rating_pending;
    let dislikes = w
        .dislikes
        .filter(|_| a.settings.estimate_dislikes)
        .map(|n| {
            let mut digits = n.to_string();
            for i in (1..digits.len()).rev().skip(2).step_by(3) {
                digits.insert(i, '\u{202f}');
            }
            digits
        })
        .unwrap_or_default();
    if !error.is_empty() {
        small(ui, error);
        if ui.link("Volver a cargar información").clicked() {
            a.watch_info();
        }
    }
    ui.add_space(2.);
    byline::Bar {
        card: &c,
        channel: &channel,
        info: &info,
        likes: &likes,
        dislikes: &dislikes,
        offline,
        pending,
    }
    .show(a, ui);
    if desc.is_empty()
        && info.views.is_empty()
        && c.views.is_empty()
        && info.date.is_empty()
        && c.date.is_empty()
    {
        return;
    }
    ui.add_space(5.);
    Frame::NONE
        .fill(style::surface(ui))
        .corner_radius(12)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_min_width((ui.available_width() - 1.).max(1.));
            ui.label(
                RichText::new(format!(
                    "{}   {}",
                    if info.views.is_empty() {
                        &c.views
                    } else {
                        &info.views
                    },
                    if info.date.is_empty() {
                        &c.date
                    } else {
                        &info.date
                    }
                ))
                .strong(),
            );
            if let Some(w) = &mut a.watch
                && !desc.is_empty()
            {
                if w.desc {
                    text_links(a, ui, &desc);
                } else {
                    ui.add(
                        Label::new(desc.lines().take(2).collect::<Vec<_>>().join(" ")).truncate(),
                    );
                }
                if ui
                    .link(if a.watch.as_ref().is_some_and(|w| w.desc) {
                        "Mostrar menos"
                    } else {
                        "Mostrar más"
                    })
                    .clicked()
                    && let Some(w) = &mut a.watch
                {
                    w.desc = !w.desc;
                }
            }
        });
}
fn text_links(a: &mut App, ui: &mut Ui, s: &str) {
    for line in s.lines() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            for word in line.split_whitespace() {
                if word.starts_with("https://") || word.starts_with("http://") {
                    if ui.link(word).clicked() {
                        if let Some(c) = video_link(word) {
                            a.open(c);
                        } else {
                            ui.ctx().copy_text(word.into());
                            a.message("Enlace externo copiado");
                        }
                    }
                } else if let Some(t) = timecode(word) {
                    if ui.link(word).clicked() {
                        a.control(|p| p.seek(t));
                    }
                } else {
                    ui.label(word);
                }
            }
        });
    }
}
fn related(a: &mut App, ui: &mut Ui) {
    let Some(w) = &a.watch else { return };
    if w.file.is_some() {
        return;
    }
    let items = w.info.related.items.clone();
    let t = w.info.related.next.clone();
    ui.horizontal(|ui| {
        ui.heading("Relacionados");
        if ui.checkbox(&mut a.settings.autoplay, "Autoplay").changed() {
            a.persist();
        }
    });
    ui.add_space(6.);
    let width = (ui.available_width() * 0.44).clamp(118., 174.);
    for c in items {
        if row(
            ui,
            &mut a.images,
            &c,
            width,
            super::feeds::progress(&a.history, &c.id),
            &a.settings.lang,
        ) {
            a.open(c);
            return;
        }
    }
    if !t.is_empty() && ui.button("Más relacionados").clicked() {
        let (api, serial) = (a.api.clone(), a.serial);
        a.task(async move { api.more("next", &t).await }, move |a, r| {
            if a.serial == serial {
                match r {
                    Ok(p) => {
                        if let Some(w) = &mut a.watch {
                            w.info.related.items.extend(p.items);
                            w.info.related.next = p.next;
                        }
                    }
                    Err(e) => a.message(e),
                }
            }
        });
    }
}
fn comments(a: &mut App, ui: &mut Ui) {
    let Some(w) = &mut a.watch else { return };
    if w.file.is_some() {
        return;
    }
    ui.add_space(14.);
    let sorts = w.comments.data.sorts.clone();
    let mut select = None;
    ui.horizontal_wrapped(|ui| {
        ui.heading("Comentarios");
        if !sorts.is_empty() && !w.comments.busy && !w.posting {
            let sort = if w.sort.is_empty() {
                "Ordenar por"
            } else {
                &w.sort
            };
            ui.menu_button(format!("{}  {sort}", ic::LIST), |ui| {
                for (label, t) in sorts {
                    if ui.button(&label).clicked() {
                        select = Some((label, t));
                        ui.close();
                    }
                }
            });
        }
    });
    if let Some((label, t)) = select {
        w.sort = label;
        w.comments.data.items.clear();
        w.comments.data.next.clear();
        a.load_comments(t, None, false);
        return;
    }
    if !a.api.account.active() {
        ui.horizontal_wrapped(|ui| {
            if a.youtube_link().is_some()
                && ui
                    .link("Comentar en YouTube ↗")
                    .on_hover_text("Abrir este video en YouTube con tu cuenta")
                    .clicked()
            {
                a.open_in_youtube();
            }
            if ui.link("Conectar cuenta aquí").clicked() {
                a.dialog = Dialog::Session;
            }
        });
    } else {
        if let Some(c) = &w.replying {
            ui.strong(format!("Respuesta a {}", c.author));
            ui.add(Label::new(RichText::new(&c.text).weak()).truncate());
        }
        let editor = ui.add_enabled(
            !w.posting,
            TextEdit::multiline(&mut w.draft)
                .hint_text("Agregá un comentario…")
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut w.focus_reply) && w.replying.is_some() {
            editor.request_focus();
            editor.scroll_to_me(Some(Align::Center));
        }
        let len = w.draft.trim().chars().count();
        let can_post = !w.posting && (1..=10000).contains(&len);
        let label = if w.posting {
            "Enviando…"
        } else if w.replying.is_some() {
            "Responder"
        } else {
            "Publicar"
        };
        let submit =
            editor.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
        if len > 9500 {
            ui.label(format!("{len} / 10 000 caracteres"));
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    can_post,
                    Button::new(label)
                        .corner_radius(16)
                        .min_size(vec2(92., 32.)),
                )
                .on_hover_text("Enviar con Ctrl+Enter")
                .clicked()
                || (can_post && submit)
            {
                a.post_comment();
            }
            if a.watch
                .as_ref()
                .is_some_and(|w| w.replying.is_some() && !w.posting)
                && ui.button("Cancelar respuesta").clicked()
                && let Some(w) = &mut a.watch
            {
                w.replying = None;
            }
        });
    }
    let Some(w) = &a.watch else { return };
    if w.posting {
        ui.label(format!("{}  ·  Enviando…", w.pending_text));
    }
    let busy = w.comments.busy;
    let err = w.comments.error.clone();
    let next = w.comments.data.next.clone();
    let initial = w.info.comments.clone();
    let comments = w.comments.data.items.clone();
    if !err.is_empty() {
        ui.label(&err);
        if let Some((token, append)) = &w.comments.retry
            && ui.link("Reintentar comentarios").clicked()
        {
            a.load_comments(token.clone(), None, *append);
        }
    }
    if comments.is_empty() && !busy && err.is_empty() {
        small(
            ui,
            if initial.is_empty() {
                "Este video no ofrece comentarios disponibles."
            } else {
                "Todavía no hay comentarios."
            },
        );
    }
    for c in comments {
        comment(a, ui, &c, None);
        if !c.replies.is_empty() {
            let expanded = a.watch.as_ref().is_some_and(|w| w.expanded.contains(&c.id));
            if ui
                .indent(("thread", &c.id), |ui| {
                    ui.link(if expanded {
                        format!("{}  Ocultar respuestas", ic::CARET_UP)
                    } else {
                        format!("{}  Ver respuestas", ic::CARET_DOWN)
                    })
                    .clicked()
                })
                .inner
                && let Some(w) = &mut a.watch
            {
                if expanded {
                    w.expanded.remove(&c.id);
                } else {
                    w.expanded.insert(c.id.clone());
                    if !w.replies.contains_key(&c.id) {
                        a.load_comments(c.replies.clone(), Some(c.id.clone()), false);
                    }
                }
            }
            if expanded && let Some(t) = a.watch.as_ref().and_then(|w| w.replies.get(&c.id)) {
                let retry = t.retry.clone();
                let (rows, more, err, busy) = (
                    t.data.items.clone(),
                    t.data.next.clone(),
                    t.error.clone(),
                    t.busy,
                );
                ui.indent(&c.id, |ui| {
                    for reply in rows {
                        comment(a, ui, &reply, Some(&c));
                    }
                    if busy {
                        ui.spinner();
                    } else if !err.is_empty() {
                        ui.label(err);
                        if let Some((token, append)) = retry
                            && ui.link("Reintentar respuestas").clicked()
                        {
                            a.load_comments(token, Some(c.id.clone()), append);
                        }
                    } else if !more.is_empty() && ui.link("Más respuestas").clicked() {
                        a.load_comments(more, Some(c.id.clone()), true);
                    }
                });
            }
        }
        ui.add_space(6.);
    }
    if busy {
        ui.spinner();
    } else if err.is_empty() && !next.is_empty() && ui.button("Más comentarios").clicked() {
        a.load_comments(next, None, true);
    }
}
fn comment(a: &mut App, ui: &mut Ui, c: &Comment, parent: Option<&Comment>) {
    let linked = !c.channel_id.is_empty();
    let mut open_channel = false;
    ui.horizontal_top(|ui| {
        let photo = avatar(ui, &mut a.images, &c.avatar, &c.author, 32.);
        if linked {
            let photo = photo.interact(Sense::click());
            photo.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::Button,
                    true,
                    format!("Ver canal de {}", c.author),
                )
            });
            open_channel = photo
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Ver canal")
                .clicked();
        }
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                if linked {
                    let author = ui
                        .add(Label::new(RichText::new(&c.author).strong()).sense(Sense::click()))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Ver canal");
                    if author.hovered() || author.has_focus() {
                        ui.painter().hline(
                            author.rect.x_range(),
                            author.rect.bottom(),
                            Stroke::new(1_f32, ui.visuals().text_color()),
                        );
                    }
                    open_channel |= author.clicked();
                } else {
                    ui.strong(&c.author);
                }
                small(ui, &c.date);
            });
            let mut job = egui::text::LayoutJob::default();
            for word in c.text.split_inclusive(char::is_whitespace) {
                let t = word.trim_end();
                let mut f = TextFormat {
                    font_id: FontId::proportional(14.),
                    color: ui.visuals().text_color(),
                    ..Default::default()
                };
                let marked = t.len() > 2
                    && ((t.starts_with('*') && t.ends_with('*'))
                        || (t.starts_with('_') && t.ends_with('_'))
                        || (t.starts_with('-') && t.ends_with('-')));
                if marked {
                    f.italics = t.starts_with('_');
                    if t.starts_with('-') {
                        f.strikethrough = Stroke::new(1_f32, f.color);
                    }
                    if t.starts_with('*') {
                        f.font_id.size = 15.;
                    }
                    job.append(&t[1..t.len() - 1], 0., f.clone());
                    job.append(&word[t.len()..], 0., f);
                } else {
                    job.append(word, 0., f);
                }
            }
            let long = c.text.lines().count() > 4 || c.text.chars().count() > 350;
            let key = ui.make_persistent_id(("comment-body", &c.id));
            let expanded = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
            if long && !expanded {
                job.wrap.max_rows = 4;
            }
            ui.add(Label::new(job).wrap());
            if long
                && ui
                    .link(if expanded {
                        "Mostrar menos"
                    } else {
                        "Mostrar más"
                    })
                    .clicked()
            {
                ui.data_mut(|d| d.insert_temp(key, !expanded));
            }
            ui.horizontal(|ui| {
                let pending = a
                    .watch
                    .as_ref()
                    .and_then(|w| w.comment_vote.as_ref())
                    .filter(|(id, _)| *id == c.id)
                    .map(|(_, at)| *at);
                if vote_button(
                    ui,
                    true,
                    &c.likes,
                    c.liked ^ pending.is_some(),
                    pending,
                    false,
                )
                .clicked()
                {
                    a.comment_like(c.clone());
                }
                if ui
                    .add_enabled(
                        !a.watch.as_ref().is_some_and(|w| w.posting),
                        Button::new("Responder").frame(false),
                    )
                    .clicked()
                {
                    if a.api.account.active() {
                        if let Some(w) = &mut a.watch {
                            let mut target = c.clone();
                            if let Some(root) = parent {
                                target.id = root.id.clone();
                                target.replies = root.replies.clone();
                                if target.reply.is_none() {
                                    target.reply = root.reply.clone();
                                }
                                if w.draft.is_empty() && c.author.starts_with('@') {
                                    w.draft = format!("{} ", c.author);
                                }
                            }
                            w.replying = Some(target);
                            w.focus_reply = true;
                        }
                    } else {
                        a.dialog = Dialog::Session;
                    }
                }
            });
        });
    });
    if open_channel {
        a.navigate(Route::Channel(c.channel_id.clone(), "videos".into()));
    }
}
pub fn shorts(a: &mut App, ui: &mut Ui) {
    if a.watch.is_none() {
        feeds::page_status(a, ui);
        return;
    }
    let area = ui.available_size();
    let wide = area.x >= 720.;
    let panel = a.watch.as_ref().is_some_and(|w| w.short_panel);
    let h = area.y.max(150.);
    let pw = (h * 9. / 16.).min((area.x - if wide && panel { 320. } else { 80. }).max(150.));
    let side = if wide && panel { 285. } else { 0. };
    let gap = ((area.x - pw - 60. - side) / 2.).max(0.);
    ui.horizontal_top(|ui| {
        ui.add_space(gap);
        player(a, ui, vec2(pw, h));
        ui.vertical(|ui| {
            if icon(ui, ic::CARET_UP, "Short anterior").clicked() {
                a.short_step(-1);
            }
            if icon(ui, ic::CARET_DOWN, "Short siguiente").clicked() {
                a.short_step(1);
            }
            let (liked, pending) = a
                .watch
                .as_ref()
                .map(|w| {
                    let rating = w.rating_pending.map(|(r, _)| r).or(w.info.rating);
                    (
                        rating == Some(Rating::Like),
                        w.rating_pending.map(|(_, at)| at),
                    )
                })
                .unwrap_or((false, None));
            if vote_button(ui, true, "", liked, pending, false).clicked() {
                a.rate(Rating::Like);
            }
            if icon(ui, ic::CHAT_CIRCLE, "Detalles y comentarios").clicked()
                && let Some(w) = &mut a.watch
            {
                w.short_panel = !w.short_panel;
            }
            if let Some(w) = &a.watch {
                let c = w.card.clone();
                if icon(ui, ic::SHARE_FAT, "Compartir").clicked() {
                    ui.ctx().copy_text(c.link());
                    a.message("Enlace copiado");
                }
                if icon(ui, ic::DOWNLOAD_SIMPLE, "Descargar").clicked() {
                    a.dialog = Dialog::Download(c);
                }
            }
        });
        if panel && wide {
            ui.allocate_ui_with_layout(vec2(side, h), Layout::top_down(Align::Min), |ui| {
                ScrollArea::vertical().id_salt("short-info").show(ui, |ui| {
                    details(a, ui);
                    comments(a, ui);
                });
            });
        }
    });
    if panel && !wide {
        Window::new("Detalles del Short")
            .id(Id::new("short-panel"))
            .collapsible(false)
            .vscroll(true)
            .show(ui.ctx(), |ui| {
                if ui.button("Cerrar panel").clicked()
                    && let Some(w) = &mut a.watch
                {
                    w.short_panel = false;
                }
                details(a, ui);
                comments(a, ui);
            });
    }
    if !ui.ctx().wants_keyboard_input()
        && !Popup::is_any_open(ui.ctx())
        && a.short_move.elapsed() > Duration::from_millis(380)
    {
        let dir = ui.input(|i| {
            let wheel = i.raw_scroll_delta.y;
            let over = i
                .pointer
                .hover_pos()
                .is_some_and(|p| p.x < ui.min_rect().left() + gap + pw + 65.);
            if i.key_pressed(Key::ArrowDown) || (over && wheel < -3.) {
                1
            } else if i.key_pressed(Key::ArrowUp) || (over && wheel > 3.) {
                -1
            } else {
                0
            }
        });
        if dir != 0 {
            a.short_step(dir);
        }
    }
}
