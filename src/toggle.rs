use eframe::egui::{
    Color32, CornerRadius, CursorIcon, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, lerp,
    pos2, vec2,
};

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
