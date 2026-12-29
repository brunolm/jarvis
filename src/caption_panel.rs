use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Button, Color32, FontId, Frame, Label, Layout, Margin, RichText, ScrollArea, Slider, Ui,
    vec2,
};

use crate::caption_file;
use crate::computer::{Caption, Captions, Included, MAX_CONTEXT_LINES, Speaker};
use crate::theme::{ACCENT, ERROR, MUTED, TEXT};
use crate::toggle::titled_toggle;

const TEXT_SIZE: f32 = 14.0;

/// Marks the lines that would accompany a question.
pub fn show(ui: &mut Ui, captions: &mut Captions, included: &mut Included, listen: &mut bool) {
    titled_toggle(
        ui,
        "Computer audio",
        &mut captions.enabled,
        "Transcribe what the computer plays, such as a video, and what you say meanwhile",
        |_| {},
    );
    let sent = captions.sent(*included).count();
    status(ui, captions, sent);
    if let Some(error) = &captions.save_error {
        ui.label(RichText::new(error).size(12.0).color(ERROR));
    }
    included_slider(ui, &mut included.lines);
    ui.checkbox(listen, RichText::new("Listen to me").size(14.0))
        .on_hover_text(
            "Write down what you say here too, even while asleep. When off, your questions are still answered",
        );
    ui.checkbox(
        &mut included.own,
        RichText::new("Include what I say").size(14.0),
    )
    .on_hover_text(
        "Send your own lines along with each question too, such as for a report about a meeting. They are \
         shown and saved either way",
    );
    ui.add_space(8.0);

    if captions.lines.is_empty() {
        let hint = if captions.enabled {
            "Play something, and what is said in it appears here."
        } else {
            "Turn this on while watching a video, then ask questions about it."
        };
        ui.label(RichText::new(hint).size(14.0).color(MUTED));
        return;
    }
    let sent_from = captions.context_start(*included);
    ScrollArea::vertical()
        .id_salt("captions")
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (index, caption) in captions.lines.iter().enumerate() {
                let sent = index >= sent_from && included.allows(caption);
                caption_row(ui, caption, sent);
            }
        });
}

fn status(ui: &mut Ui, captions: &mut Captions, sent: usize) {
    if let Some(error) = &captions.error {
        ui.label(RichText::new(error).size(12.0).color(ERROR));
        return;
    }
    ui.horizontal(|ui| {
        let status = match (captions.enabled, sent) {
            (false, _) => "Off, and not included in prompts".to_owned(),
            (true, 0) => "Not included in prompts".to_owned(),
            (true, 1) => "1 line included in prompts".to_owned(),
            (true, sent) => format!("{sent} lines included in prompts"),
        };
        ui.label(RichText::new(status).size(12.0).color(MUTED));
        if captions.lines.is_empty() {
            return;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clear = ui.add(Button::new(RichText::new("Clear").size(12.0)));
            if clear.clicked() {
                captions.lines.clear();
            }
            let save = ui
                .add(Button::new(RichText::new("Save").size(12.0)))
                .on_hover_text(
                    "Save all of this text, not only the lines included in prompts, in \
                     Documents\\Jarvis and show the file",
                );
            if save.clicked() {
                let saved = caption_file::save(captions);
                captions.save_error = saved.err().map(|error| format!("{error:#}"));
            }
        });
    });
}

fn included_slider(ui: &mut Ui, included: &mut usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Include last").size(14.0));
        ui.spacing_mut().slider_width = 90.0;
        ui.add(
            Slider::new(included, 0..=MAX_CONTEXT_LINES)
                .logarithmic(true)
                .suffix(" lines")
                .trailing_fill(true),
        )
        .on_hover_text("How many of the latest lines to send along with each question");
    });
}

/// Shows a caption beside a gutter, which has a dot in it when `sent` with questions.
fn caption_row(ui: &mut Ui, caption: &Caption, sent: bool) {
    const GUTTER: i8 = 12;
    const DOT_RADIUS: f32 = 3.0;
    let row = Frame::new()
        .inner_margin(Margin {
            left: GUTTER,
            ..Margin::ZERO
        })
        .show(ui, |ui| ui.add(Label::new(caption_text(caption)).wrap()));
    if sent {
        let first_line = row.response.rect.left_top() + vec2(DOT_RADIUS, TEXT_SIZE * 0.6);
        ui.painter().circle_filled(first_line, DOT_RADIUS, ACCENT);
    }
}

fn caption_text(caption: &Caption) -> LayoutJob {
    let mut job = LayoutJob::default();
    let time = caption.at.format("%H:%M:%S  ").to_string();
    append(&mut job, &time, 12.0, MUTED);
    if caption.speaker == Speaker::User {
        append(&mut job, "You: ", TEXT_SIZE, ACCENT);
    }
    append(&mut job, &caption.text, TEXT_SIZE, TEXT);
    job
}

fn append(job: &mut LayoutJob, text: &str, size: f32, color: Color32) {
    job.append(
        text,
        0.0,
        TextFormat::simple(FontId::proportional(size), color),
    );
}
