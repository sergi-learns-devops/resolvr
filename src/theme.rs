//! Sistema de diseño de la GUI: paletas (oscura/clara), tipografías, estilo global y tarjetas.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontFamily, FontId, Margin, RichText, Shadow, Stroke,
    TextStyle, Theme, Ui, vec2,
};
use std::sync::Arc;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
const fn rgba(hex: u32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, a)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub card: Color32,
    pub card_stroke: Color32,
    pub input_bg: Color32,
    pub input_border: Color32,
    pub text: Color32,
    pub text_2: Color32,
    pub text_muted: Color32,
    pub btn: Color32,
    pub btn_hover: Color32,
    pub btn_active: Color32,
    pub selection: Color32,
    pub focus: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
}

pub const DARK: Palette = Palette {
    bg: rgb(0x121821),
    card: rgb(0x1B2433),
    card_stroke: rgb(0x2B3648),
    input_bg: rgb(0x0F1520),
    input_border: rgb(0x5B6A84),
    text: rgb(0xE6EAF2),
    text_2: rgb(0xA3AEC2),
    text_muted: rgb(0x8A97AE),
    btn: rgb(0x263247),
    btn_hover: rgb(0x2F3D56),
    btn_active: rgb(0x1F2A3D),
    selection: rgba(0x2563EB, 110),
    focus: rgb(0x6EA0FF),
    ok: rgb(0x4ADE80),
    warn: rgb(0xFBBF24),
    err: rgb(0xF87171),
};

pub const LIGHT: Palette = Palette {
    bg: rgb(0xF3F5F9),
    card: rgb(0xFFFFFF),
    card_stroke: rgb(0xDDE3EC),
    input_bg: rgb(0xFFFFFF),
    input_border: rgb(0x8895A7),
    text: rgb(0x111827),
    text_2: rgb(0x4B5563),
    text_muted: rgb(0x5F6B7D),
    btn: rgb(0xE8ECF3),
    btn_hover: rgb(0xDCE3EE),
    btn_active: rgb(0xCED7E5),
    selection: rgba(0x2563EB, 45),
    focus: rgb(0x1D4ED8),
    ok: rgb(0x15803D),
    warn: rgb(0x92400E),
    err: rgb(0xB91C1C),
};

pub fn palette(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Llamar una vez al crear la app.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    for (theme, p, dark) in [(Theme::Dark, DARK, true), (Theme::Light, LIGHT, false)] {
        ctx.style_mut_of(theme, |style| apply(style, &p, dark));
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let load = |file: &str| -> Option<Arc<FontData>> {
        let path = crate::dns::fonts_dir()?.join(file);
        Some(Arc::new(FontData::from_owned(std::fs::read(path).ok()?)))
    };
    if let Some(d) = load("segoeui.ttf") {
        fonts.font_data.insert("segoe-ui".into(), d);
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe-ui".into());
    }
    // La familia "semibold" debe existir siempre (si no, FontFamily::Name fallaría).
    let mut semi = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(d) = load("seguisb.ttf") {
        fonts.font_data.insert("segoe-ui-semibold".into(), d);
        semi.insert(0, "segoe-ui-semibold".into());
    }
    fonts.families.insert(semibold(), semi);
    if let Some(d) = load("consola.ttf") {
        fonts.font_data.insert("consolas".into(), d);
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "consolas".into());
    }
    ctx.set_fonts(fonts);
}

fn apply(style: &mut egui::Style, p: &Palette, dark: bool) {
    style.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, semibold())),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::new(14.0, semibold())),
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Monospace, FontId::monospace(14.0)),
    ]
    .into();

    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(14.0, 6.0);
    style.spacing.interact_size = vec2(40.0, 32.0);
    style.spacing.combo_width = 200.0;
    style.interaction.selectable_labels = false;
    style.animation_time = 0.12;

    let shadow = Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 120 } else { 40 }),
    };
    let v = &mut style.visuals;
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.card_stroke);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v.extreme_bg_color = p.input_bg;
    v.text_edit_bg_color = Some(p.input_bg);
    v.faint_bg_color = p.card_stroke.gamma_multiply(0.35);
    v.weak_text_color = Some(p.text_muted);
    v.hyperlink_color = p.focus;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.err;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.5, p.focus);
    v.text_cursor.stroke = Stroke::new(2.0, p.focus);
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);

    let cr = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.card_stroke);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    for (s, fill, border) in [
        (&mut w.inactive, p.btn, Stroke::new(1.0, p.input_border)),
        (&mut w.hovered, p.btn_hover, Stroke::new(1.0, p.text_2)),
        // `active` también se usa con foco de teclado => anillo de foco visible
        (&mut w.active, p.btn_active, Stroke::new(2.0, p.focus)),
        (&mut w.open, p.btn_active, Stroke::new(1.0, p.input_border)),
    ] {
        s.weak_bg_fill = fill;
        s.bg_fill = fill;
        s.bg_stroke = border;
        s.fg_stroke = Stroke::new(1.0, p.text);
        s.corner_radius = cr;
        s.expansion = 0.0;
    }
    w.noninteractive.corner_radius = cr;
}

/// Tarjeta con título en versalitas. Ocupa todo el ancho disponible.
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui);
    let shadow = if ui.visuals().dark_mode {
        Shadow::NONE
    } else {
        Shadow { offset: [0, 1], blur: 6, spread: 0, color: Color32::from_black_alpha(18) }
    };
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.card_stroke))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
        .shadow(shadow)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title.to_uppercase())
                    .font(FontId::new(11.5, semibold()))
                    .extra_letter_spacing(0.8)
                    .color(p.text_muted),
            );
            ui.add_space(8.0);
            add(ui)
        })
        .inner
}
