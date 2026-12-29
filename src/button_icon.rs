use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{Atom, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};

const SIZE: f32 = 14.0;
const LINE: f32 = 1.5;

/// The small pictures beside the text of buttons, drawn by hand because the fonts have no matching set.
#[derive(Clone, Copy)]
pub enum ButtonIcon {
    Focus,
    Pin,
    Stop,
    Reset,
}

impl ButtonIcon {
    /// Goes before a button's text, in the same color.
    pub fn atom(self) -> Atom<'static> {
        Atom::paint(Vec2::splat(SIZE), move |ui, args| {
            let draw = match self {
                Self::Focus => draw_target,
                Self::Pin => draw_pin,
                Self::Stop => draw_square,
                Self::Reset => draw_circular_arrow,
            };
            draw(ui.painter(), args.rect.center(), args.fallback_text_color);
        })
    }
}

fn draw_target(painter: &Painter, center: Pos2, color: Color32) {
    painter.circle_stroke(center, 6.0, Stroke::new(LINE, color));
    painter.circle_filled(center, 2.5, color);
}

fn draw_pin(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(LINE, color);
    let line = |from: Vec2, to: Vec2| painter.line_segment([center + from, center + to], stroke);
    line(vec2(-3.5, -6.0), vec2(3.5, -6.0));
    line(vec2(-5.0, 1.5), vec2(5.0, 1.5));
    line(vec2(0.0, 1.5), vec2(0.0, 7.0));
    let body = [
        vec2(-2.5, -6.0),
        vec2(2.5, -6.0),
        vec2(3.5, 1.5),
        vec2(-3.5, 1.5),
    ];
    let body = body.map(|corner| center + corner).to_vec();
    painter.add(Shape::convex_polygon(body, color, Stroke::NONE));
}

fn draw_square(painter: &Painter, center: Pos2, color: Color32) {
    let square = Rect::from_center_size(center, Vec2::splat(10.0));
    painter.rect_filled(square, 2.0, color);
}

fn draw_circular_arrow(painter: &Painter, center: Pos2, color: Color32) {
    const RADIUS: f32 = 5.0;
    const SEGMENTS: u8 = 24;
    const SWEEP: f32 = TAU * 0.78;
    let arc = (0..=SEGMENTS)
        .map(|step| {
            let angle = -FRAC_PI_2 + SWEEP * f32::from(step) / f32::from(SEGMENTS);
            center + RADIUS * Vec2::angled(angle)
        })
        .collect();
    painter.add(Shape::line(arc, Stroke::new(LINE, color)));
    let top = center - vec2(0.0, RADIUS);
    let head = vec![
        top + vec2(-4.0, 0.0),
        top + vec2(0.5, -3.0),
        top + vec2(0.5, 3.0),
    ];
    painter.add(Shape::convex_polygon(head, color, Stroke::NONE));
}
