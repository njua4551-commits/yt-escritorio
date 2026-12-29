use super::style::*;
use crate::{
    data::{Card, Kind},
    images::Images,
};
use eframe::egui::{self, *};
use egui_phosphor::regular as ic;
pub fn icon(ui: &mut Ui, glyph: &str, label: &str) -> Response {
    let r = ui.add_sized(
        [34., 34.],
        Button::new(RichText::new(glyph).size(21.))
            .frame(false)
            .corner_radius(17),
    );
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    r.on_hover_text(label)
}
pub fn pill(ui: &mut Ui, label: impl Into<WidgetText>, selected: bool) -> Response {
    let mut b = Button::new(label).corner_radius(18).min_size(vec2(0., 33.));
    if selected {
        b = b.fill(ui.visuals().widgets.hovered.bg_fill);
    }
    ui.add(b)
}
pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let fg = ui.visuals().text_color();
    let bg = ui.visuals().panel_fill;
    ui.add(
        Button::new(
            RichText::new(label)
                .color(if selected { bg } else { fg })
                .size(14.)
                .strong(),
        )
        .corner_radius(8)
        .fill(if selected { fg } else { surface(ui) })
        .min_size(vec2(0., 32.)),
    )
}
pub fn small(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).color(muted(ui)).size(13.));
}
pub fn image_at(ui: &Ui, images: &mut Images, url: &str, r: Rect, round: u8) {
    if !ui.is_rect_visible(r) {
        return;
    }
    ui.painter().rect_filled(r, round, surface(ui));
    if let Some(tex) = images.get(url, ui.ctx()) {
        let scale = (r.width() / tex.size.x).max(r.height() / tex.size.y);
        let visible = r.size() / (tex.size * scale);
        Image::new(tex)
            .uv(Rect::from_center_size(pos2(0.5, 0.5), visible))
            .corner_radius(round)
            .paint_at(ui, r);
    }
}
pub fn avatar(ui: &mut Ui, images: &mut Images, url: &str, name: &str, size: f32) -> Response {
    let (r, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    image_at(ui, images, url, r, (size / 2.) as u8);
    if url.is_empty() {
        let initial = name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| ic::USER.into());
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            initial,
            FontId::proportional(size * 0.47),
            muted(ui),
        );
    }
    response
}
fn thumbnail_badge(ui: &Ui, thumbnail: Rect, align: Align2, text: &str, background: Color32) {
    let galley =
        ui.painter()
            .layout_no_wrap(text.into(), FontId::proportional(12.), Color32::WHITE);
    let padding = vec2(4., 2.);
    let rect = align.align_size_within_rect(galley.size() + 2. * padding, thumbnail.shrink(5.));
    ui.painter().rect_filled(rect, 4, background);
    ui.painter()
        .galley(rect.min + padding, galley, Color32::WHITE);
}

pub fn thumb(
    ui: &mut Ui,
    images: &mut Images,
    c: &Card,
    size: Vec2,
    progress: f32,
    lang: &str,
) -> Response {
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    let membership = if lang == "en" {
        "Members only"
    } else {
        "Solo para miembros"
    };
    if ui.is_rect_visible(r) {
        image_at(ui, images, &c.thumb, r, 9);
        if c.members_only {
            let label = if lang != "en" && size.x < 120. {
                "Solo miembros"
            } else {
                membership
            };
            thumbnail_badge(
                ui,
                r,
                Align2::LEFT_TOP,
                label,
                Color32::from_black_alpha(230),
            );
        }
        let badge = if c.live {
            "EN VIVO"
        } else if c.kind == Kind::Short {
            ""
        } else {
            &c.duration
        };
        if !badge.is_empty() {
            thumbnail_badge(
                ui,
                r,
                Align2::RIGHT_BOTTOM,
                badge,
                if c.live {
                    RED
                } else {
                    Color32::from_black_alpha(210)
                },
            );
        }
        let progress = progress.max(c.resume.fraction(&c.duration));
        if progress > 0. && !c.live {
            let bar = Rect::from_min_max(
                pos2(r.left() + 3., r.bottom() - 4.),
                r.right_bottom() - vec2(3., 0.),
            );
            ui.painter().rect_filled(bar, 1, Color32::from_gray(105));
            ui.painter().rect_filled(
                Rect::from_min_size(bar.min, vec2(bar.width() * progress.clamp(0., 1.), 4.)),
                1,
                RED,
            );
        }
    }
    res.widget_info(|| {
        let label = if c.members_only {
            format!("{} · {membership}", c.title)
        } else {
            c.title.clone()
        };
        WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label)
    });
    res.on_hover_cursor(CursorIcon::PointingHand)
}
fn title(ui: &mut Ui, s: &str, size: f32, width: f32) -> Response {
    let mut job = egui::text::LayoutJob::simple(
        s.to_owned(),
        FontId::proportional(size),
        ui.visuals().text_color(),
        width,
    );
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = false;
    ui.add(Label::new(job).wrap().sense(Sense::click()))
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn card(ui: &mut Ui, images: &mut Images, c: &Card, w: f32, progress: f32, lang: &str) -> bool {
    if c.kind == Kind::Short {
        let mut click = thumb(ui, images, c, vec2(w, w * 16. / 9.), progress, lang).clicked();
        ui.add_space(3.);
        ui.spacing_mut().item_spacing.y = 3.;
        click |= title(ui, &c.title, 15., w).clicked();
        let caption = if c.views.is_empty() {
            &c.channel
        } else {
            &c.views
        };
        if !caption.is_empty() {
            ui.add(Label::new(RichText::new(caption).color(muted(ui)).size(13.)).truncate());
        }
        return click;
    }
    let mut click = thumb(ui, images, c, vec2(w, w * 9. / 16.), progress, lang).clicked();
    ui.add_space(3.);
    ui.horizontal_top(|ui| {
        if !c.avatar.is_empty() {
            avatar(ui, images, &c.avatar, &c.channel, 34.);
        }
        ui.vertical(|ui| {
            let width = ui.available_width().min(w);
            click |= title(ui, &c.title, 15., width).clicked();
            ui.spacing_mut().item_spacing.y = 0.;
            let stats = if c.kind == Kind::Video
                && !c.live
                && !c.members_only
                && c.id.len() == 11
                && crate::data::valid_id(&c.id)
                && c.local_source.is_empty()
                && (c.views.is_empty() || c.date.is_empty())
            {
                images.stats(&c.id, ui.ctx())
            } else {
                None
            };
            metadata(ui, c, true, stats);
        });
    });
    click
}
fn compact_views(raw: &str) -> String {
    let mut value = raw.trim();
    for suffix in [" visualizaci", " vista", " view"] {
        if let Some((count, _)) = value.split_once(suffix) {
            value = count;
            break;
        }
    }
    let digits = value.replace(['.', ',', '\u{a0}', ' '], "");
    if let Ok(n) = digits.parse::<u64>() {
        for (factor, unit) in [(1_000_000_000, "B"), (1_000_000, "M"), (1000, "K")] {
            if n >= factor {
                return format!(
                    "{} {unit}",
                    format!("{:.1}", n as f64 / factor as f64).trim_end_matches(".0")
                );
            }
        }
    }
    if let Some(n) = value.strip_suffix(" mil") {
        return format!("{n} K");
    }
    value.to_owned()
}
fn metadata(ui: &mut Ui, c: &Card, channel: bool, stats: Option<&(String, String)>) {
    let mut count = c.views.as_str();
    let mut date = c.date.as_str();
    if let Some((v, d)) = stats {
        if count.is_empty() {
            count = v;
        }
        if date.is_empty() {
            date = d;
        }
    }
    let views = if c.kind == Kind::Video && !c.live {
        compact_views(count)
    } else {
        count.to_owned()
    };
    let short_date = date
        .replace(" días", " d")
        .replace(" día", " d")
        .replace(" horas", " h")
        .replace(" hora", " h")
        .replace(" semanas", " sem")
        .replace(" años", " a");
    let views = if views.is_empty() || c.kind == Kind::Playlist {
        views.to_owned()
    } else {
        format!("{} {views}", if c.live { ic::EYE } else { ic::PLAY })
    };
    let meta = [views.as_str(), short_date.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let color = muted(ui);
    let font = FontId::proportional(13.);
    let width = ui
        .painter()
        .layout_no_wrap(meta.clone(), font.clone(), color)
        .size()
        .x;
    let show_channel = channel && !c.channel.is_empty();
    let inline = show_channel && !meta.is_empty() && width + 82. <= ui.available_width();
    if inline {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let left = (ui.available_width() - width - 16.).max(1.);
            ui.add_sized(
                [
                    left.min(
                        ui.painter()
                            .layout_no_wrap(c.channel.clone(), font, color)
                            .size()
                            .x
                            .ceil(),
                    ),
                    18.,
                ],
                Label::new(RichText::new(&c.channel).size(13.).color(color)).truncate(),
            )
            .on_hover_text(&c.channel);
            ui.label(RichText::new(format!("· {meta}")).color(color).size(13.))
                .on_hover_text(format!("{count} · {date}"));
        });
        return;
    }
    if show_channel {
        ui.add(Label::new(RichText::new(&c.channel).color(color).size(13.)).truncate())
            .on_hover_text(&c.channel);
    }
    if !meta.is_empty() {
        ui.add(Label::new(RichText::new(&meta).color(muted(ui)).size(12.)).truncate())
            .on_hover_text(meta);
    }
}
pub fn row(
    ui: &mut Ui,
    images: &mut Images,
    c: &Card,
    width: f32,
    progress: f32,
    lang: &str,
) -> bool {
    let mut click = false;
    ui.horizontal_top(|ui| {
        let height = width * 9. / 16.;
        let short = c.kind == Kind::Short;
        let size = vec2(if short { height * 9. / 16. } else { width }, height);
        click = thumb(ui, images, c, size, progress, lang).clicked();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            click |= title(
                ui,
                &c.title,
                if width > 200. { 18. } else { 14. },
                ui.available_width(),
            )
            .clicked();
            if short {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    ui.label(RichText::new(ic::LIGHTNING).color(RED));
                    small(ui, "Shorts");
                    if !c.channel.is_empty() {
                        ui.add(
                            Label::new(
                                RichText::new(format!("· {}", c.channel))
                                    .size(13.)
                                    .color(muted(ui)),
                            )
                            .truncate(),
                        );
                    }
                });
            }
            metadata(ui, c, !short, None);
        });
    });
    click
}
pub fn skeleton(ui: &mut Ui) {
    let cols = (ui.available_width() / 245.).floor().clamp(1., 4.) as usize;
    let w = (ui.available_width() - 16. * (cols - 1) as f32) / cols as f32;
    for _ in 0..2 {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            for _ in 0..cols {
                ui.vertical(|ui| {
                    for size in [
                        vec2(w, w * 9. / 16.),
                        vec2(w * 0.85, 11.),
                        vec2(w * 0.54, 9.),
                    ] {
                        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                        ui.painter().rect_filled(r, 7, surface(ui));
                    }
                });
            }
        });
        ui.add_space(15.);
    }
}
pub fn empty(ui: &mut Ui, glyph: &str, title: &str, detail: &str) {
    ui.add_space(36.);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(glyph).size(42.).color(muted(ui)));
        ui.add_space(5.);
        ui.heading(title);
        small(ui, detail);
    });
}
