use eframe::egui::{
    Align2, Color32, CursorIcon, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui,
    WidgetInfo, pos2, vec2,
};

use crate::theme::{ACCENT, BORDER, SURFACE, SURFACE_HOVERED, TEXT, heading_font};

const DIAMETER: f32 = 44.0;

pub enum Icon {
    Chat,
    Help,
}

/// A round button that shows whether the panel it toggles is open.
pub fn icon_button(ui: &mut Ui, icon: Icon, open: bool, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(DIAMETER, DIAMETER), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), open, label));

    let highlighted = response.hovered() || response.has_focus();
    let (fill, border) = match (open, highlighted) {
        (true, false) => (ACCENT, ACCENT),
        (true, true) => (ACCENT, TEXT),
        (false, false) => (SURFACE, BORDER),
        (false, true) => (SURFACE_HOVERED, TEXT),
    };
    let color = if open { Color32::WHITE } else { TEXT };
    let center = rect.center();
    let painter = ui.painter();
    painter.circle(center, DIAMETER / 2.0 - 1.0, fill, Stroke::new(1.0, border));
    match icon {
        Icon::Chat => speech_bubble(painter, center, color, fill),
        Icon::Help => {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                "?",
                heading_font(21.0),
                color,
            );
        }
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn speech_bubble(painter: &Painter, center: Pos2, color: Color32, dots: Color32) {
    let bubble = Rect::from_center_size(center - vec2(0.0, 1.5), vec2(20.0, 14.0));
    painter.rect_filled(bubble, 4.0, color);
    let tail = [(3.0, -1.0), (9.0, -1.0), (3.0, 5.0)]
        .map(|(x, y)| pos2(bubble.left() + x, bubble.bottom() + y));
    painter.add(Shape::convex_polygon(tail.to_vec(), color, Stroke::NONE));
    for x in [-5.0, 0.0, 5.0] {
        painter.circle_filled(bubble.center() + vec2(x, 0.0), 1.4, dots);
    }
}
