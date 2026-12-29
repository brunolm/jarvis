use eframe::egui::{
    Align, Color32, CornerRadius, CursorIcon, Layout, Response, Role, Sense, StrokeKind, Ui,
    WidgetInfo, lerp, pos2, vec2,
};

use crate::theme::{ACCENT, BORDER, heading};

/// A section's title with a switch beside it, which `effect` explains. `extra` goes right after the title.
pub fn titled_toggle(
    ui: &mut Ui,
    title: &str,
    on: &mut bool,
    effect: &str,
    extra: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| heading(ui, title));
        extra(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let switch = toggle(ui, *on, title, ACCENT, BORDER).on_hover_text(effect);
            if switch.clicked() {
                *on = !*on;
            }
        });
    });
}

/// A sliding on/off switch. `label` is what screen readers announce.
pub fn toggle(
    ui: &mut Ui,
    on: bool,
    label: &str,
    on_color: Color32,
    off_color: Color32,
) -> Response {
    let size = vec2(60.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), on, label));

    let position = ui.ctx().animate_bool_responsive(response.id, on);
    let radius = rect.height() / 2.0;
    let track = off_color.lerp_to_gamma(on_color, position);
    let knob_x = lerp(rect.left() + radius..=rect.right() - radius, position);

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(radius as u8), track);
    painter.circle_filled(pos2(knob_x, rect.center().y), radius - 4.0, Color32::WHITE);
    if response.has_focus() {
        let outline = ui.visuals().selection.stroke;
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius as u8),
            outline,
            StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}
