use std::time::Duration;

use eframe::egui::{Button, Id, Response, RichText, Ui};

/// A small button that copies `text` and says so for a moment. `id` must be unique in the window.
pub fn copy_button(ui: &mut Ui, id: Id, text: &str) -> Response {
    const CONFIRMATION: Duration = Duration::from_millis(1500);
    let now = ui.input(|input| input.time);
    let copied_at: Option<f64> = ui.data(|data| data.get_temp(id));
    let is_copied = copied_at.is_some_and(|at| now - at < CONFIRMATION.as_secs_f64());

    let label = if is_copied { "Copied" } else { "Copy" };
    let response = ui.add(Button::new(RichText::new(label).size(12.0)));
    if response.clicked() {
        ui.ctx().copy_text(text.to_owned());
        ui.data_mut(|data| data.insert_temp(id, now));
        ui.ctx().request_repaint_after(CONFIRMATION);
    }
    response.on_hover_text("Copy this answer")
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, Event, Modifiers, OutputCommand, PointerButton, Pos2, RawInput};

    use super::*;

    #[test]
    fn a_click_copies_the_text() {
        let ctx = Context::default();
        let mut position = Pos2::ZERO;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                position = copy_button(ui, Id::unique("answer"), "It costs $700.")
                    .rect
                    .center();
            });
            output.textures_delta.clear();
            (position, output.platform_output.commands)
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };

        let (pos, commands) = frame(vec![]);
        assert!(commands.is_empty());
        frame(vec![Event::PointerMoved(pos)]);
        frame(vec![press(pos, true)]);
        let (_, commands) = frame(vec![press(pos, false)]);
        assert!(
            matches!(commands.as_slice(), [OutputCommand::CopyText(text)] if text == "It costs $700.")
        );
    }
}
