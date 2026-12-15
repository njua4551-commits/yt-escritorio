use crate::data::Settings;
use anyhow::Result;
use eframe::egui::{self, *};
use std::sync::Arc;
pub const RED: Color32 = Color32::from_rgb(255, 0, 0);
pub fn surface(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_gray(39)
    } else {
        Color32::from_gray(242)
    }
}
pub fn muted(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_gray(170)
    } else {
        Color32::from_gray(86)
    }
}
pub fn theme(ctx: &Context, s: &Settings) {
    ctx.set_theme(match s.theme.as_str() {
        "Oscuro" => ThemePreference::Dark,
        "Claro" => ThemePreference::Light,
        _ => ThemePreference::System,
    });
}
pub fn setup(ctx: &Context, s: &Settings) -> Result<[TextureHandle; 2]> {
    let mut fonts = FontDefinitions::default();
    let system = if cfg!(windows) {
        vec![r"C:\Windows\Fonts\segoeui.ttf"]
    } else if cfg!(target_os = "macos") {
        vec!["/System/Library/Fonts/Supplemental/Arial.ttf"]
    } else {
        vec![
            "/usr/share/fonts/Roboto/Roboto-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ]
    };
    if let Some(b) = system.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts
            .font_data
            .insert("Sistema".into(), Arc::new(FontData::from_owned(b)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "Sistema".into());
    }
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    fonts.font_data.insert(
        "phosphor-fill".into(),
        egui_phosphor::Variant::Fill.font_data().into(),
    );
    fonts.families.insert(
        FontFamily::Name("phosphor-fill".into()),
        vec!["phosphor-fill".into()],
    );
    let mut bold = fonts.families[&FontFamily::Proportional].clone();
    let faces = [
        r"C:\Windows\Fonts\seguisb.ttf",
        "/usr/share/fonts/Roboto/Roboto-Bold.ttf",
        "/usr/share/fonts/TTF/Roboto-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    ];
    if let Some(bytes) = faces.iter().find_map(|path| std::fs::read(path).ok()) {
        fonts
            .font_data
            .insert("Negrita".into(), Arc::new(FontData::from_owned(bytes)));
        bold.insert(0, "Negrita".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("Negrita".into()), bold.clone());
    if let Ok(bytes) = std::fs::read("/usr/share/fonts/TTF/RobotoCondensed-Bold.ttf") {
        fonts
            .font_data
            .insert("Titular".into(), Arc::new(FontData::from_owned(bytes)));
        bold.insert(0, "Titular".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("Titular".into()), bold);
    ctx.set_fonts(fonts);
    for t in [Theme::Dark, Theme::Light] {
        let dark = t == Theme::Dark;
        let mut v = if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let bg = Color32::from_gray(if dark { 15 } else { 255 });
        let fg = Color32::from_gray(if dark { 241 } else { 15 });
        let fill = Color32::from_gray(if dark { 39 } else { 242 });
        v.override_text_color = Some(fg);
        v.panel_fill = bg;
        v.window_fill = bg;
        v.extreme_bg_color = bg;
        v.faint_bg_color = fill;
        v.widgets.inactive.bg_fill = fill;
        v.widgets.inactive.weak_bg_fill = fill;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.noninteractive.fg_stroke.color = fg;
        v.widgets.noninteractive.bg_stroke.color = Color32::from_gray(if dark { 56 } else { 219 });
        v.selection.bg_fill = Color32::from_rgb(43, 91, 140);
        v.hyperlink_color = if dark {
            Color32::from_rgb(99, 173, 255)
        } else {
            Color32::from_rgb(6, 95, 212)
        };
        ctx.set_visuals_of(t, v);
    }
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8., 6.);
        s.spacing.button_padding = vec2(10., 5.);
        s.spacing.interact_size.y = 30.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(22.));
    });
    theme(ctx, s);
    let logo = |name, bytes: &[u8]| -> Result<_> {
        let im = image::load_from_memory(bytes)?.to_rgba8();
        Ok(ctx.load_texture(
            name,
            egui::ColorImage::from_rgba_unmultiplied(
                [im.width() as usize, im.height() as usize],
                im.as_raw(),
            ),
            TextureOptions::LINEAR,
        ))
    };
    Ok([
        logo(
            "YouTube claro",
            include_bytes!("../../resources/wordmark-light.png"),
        )?,
        logo(
            "YouTube oscuro",
            include_bytes!("../../resources/wordmark-dark.png"),
        )?,
    ])
}
