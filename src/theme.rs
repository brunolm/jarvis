use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Sense,
    Stroke, Style, Ui, Visuals, style::WidgetVisuals, vec2,
};

/// Colors and shapes of destiny.gg.
pub const BACKGROUND: Color32 = Color32::from_rgb(0x11, 0x11, 0x13);
pub const SURFACE: Color32 = Color32::from_rgb(0x18, 0x19, 0x1b);
pub const SURFACE_HOVERED: Color32 = Color32::from_rgb(0x27, 0x2a, 0x2d);
pub const BORDER: Color32 = Color32::from_rgb(0x43, 0x48, 0x4e);
pub const CARD: Color32 = Color32::from_rgb(0x11, 0x19, 0x27);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x20, 0x5d, 0x9e);
pub const TEXT: Color32 = Color32::from_rgb(0xed, 0xee, 0xf0);
pub const MUTED: Color32 = Color32::from_rgb(0xaf, 0xb3, 0xba);
pub const ACCENT: Color32 = Color32::from_rgb(0x00, 0x90, 0xff);
/// The accent is too dark to read as text.
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0x70, 0xb8, 0xff);
pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x95, 0x92);
pub const RADIUS: CornerRadius = CornerRadius::same(10);

const DIVIDER: Color32 = Color32::from_rgb(0x2e, 0x31, 0x35);
const HEADING_FONT: &str = "Poppins";

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(visuals());
}

pub fn heading_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(HEADING_FONT.into()))
}

/// A title underlined with a bar.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let title = ui.label(RichText::new(text).font(heading_font(17.0)));
    let (bar, _) = ui.allocate_exact_size(vec2(title.rect.width() * 0.6, 3.0), Sense::hover());
    ui.painter().rect_filled(bar, 1.5, ACCENT);
    ui.spacing_mut().item_spacing.y = Style::default().spacing.item_spacing.y;
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let inter = FontData::from_static(include_bytes!("../assets/fonts/Inter.ttf"));
    let poppins = FontData::from_static(include_bytes!("../assets/fonts/Poppins-SemiBold.ttf"));
    fonts.font_data.insert("Inter".into(), Arc::new(inter));
    fonts
        .font_data
        .insert(HEADING_FONT.into(), Arc::new(poppins));

    // The fonts that come with egui stay as fallbacks, for emoji and symbols.
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "Inter".into());
    let mut heading = proportional.clone();
    heading.insert(0, HEADING_FONT.into());
    fonts
        .families
        .insert(FontFamily::Name(HEADING_FONT.into()), heading);
    fonts
}

fn visuals() -> Visuals {
    let mut visuals = Visuals {
        panel_fill: BACKGROUND,
        window_fill: SURFACE,
        window_stroke: Stroke::new(1.0, BORDER),
        extreme_bg_color: SURFACE,
        override_text_color: Some(TEXT),
        ..Visuals::dark()
    };
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_TEXT);

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, DIVIDER);
    paint(&mut widgets.inactive, SURFACE_HOVERED, BORDER);
    paint(&mut widgets.hovered, DIVIDER, ACCENT_TEXT);
    paint(&mut widgets.active, DIVIDER, ACCENT);
    paint(&mut widgets.open, DIVIDER, ACCENT);
    visuals
}

fn paint(widget: &mut WidgetVisuals, fill: Color32, border: Color32) {
    widget.bg_fill = fill;
    widget.weak_bg_fill = fill;
    widget.bg_stroke = Stroke::new(1.0, border);
    widget.corner_radius = RADIUS;
}
