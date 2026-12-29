use std::f32::consts::TAU;

use eframe::egui::{
    Align2, Color32, CursorIcon, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

use crate::theme::{ACCENT, BORDER, SURFACE, SURFACE_HOVERED, TEXT, heading_font};

const DIAMETER: f32 = 44.0;

pub enum Icon {
    Chat,
    Gear,
    Question,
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
    let painter = ui.painter();
    painter.circle(
        rect.center(),
        DIAMETER / 2.0 - 1.0,
        fill,
        Stroke::new(1.0, border),
    );
    match icon {
        Icon::Chat => draw_speech_bubble(painter, rect.center(), color, fill),
        Icon::Gear => draw_gear(painter, rect.center(), color),
        Icon::Question => {
            let font = heading_font(18.0);
            painter.text(rect.center(), Align2::CENTER_CENTER, "?", font, color);
        }
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn draw_speech_bubble(painter: &Painter, center: Pos2, color: Color32, dots: Color32) {
    let bubble = Rect::from_center_size(center - vec2(0.0, 1.5), vec2(20.0, 14.0));
    painter.rect_filled(bubble, 4.0, color);
    let tail = [(3.0, -1.0), (9.0, -1.0), (3.0, 5.0)]
        .map(|(x, y)| pos2(bubble.left() + x, bubble.bottom() + y));
    painter.add(Shape::convex_polygon(tail.to_vec(), color, Stroke::NONE));
    for x in [-5.0, 0.0, 5.0] {
        painter.circle_filled(bubble.center() + vec2(x, 0.0), 1.4, dots);
    }
}

/// Drawn by hand because the gear in the fonts is a small colored emoji.
fn draw_gear(painter: &Painter, center: Pos2, color: Color32) {
    const TEETH: u8 = 8;
    for tooth in 0..TEETH {
        let direction = Vec2::angled(TAU * f32::from(tooth) / f32::from(TEETH));
        let ends = [center + direction * 6.0, center + direction * 11.0];
        painter.line_segment(ends, Stroke::new(3.5, color));
    }
    painter.circle_stroke(center, 5.5, Stroke::new(3.0, color));
}
