use chrono::{DateTime, Local};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Color32, FontId, Frame, Label, Margin, RichText, ScrollArea, Slider, Ui, WidgetText, vec2,
};

use crate::chat::{ChatMessage, Connection, Line, Log, MAX_CONTEXT_MESSAGES};
use crate::theme::{ACCENT, ACCENT_TEXT, ERROR, MUTED, TEXT, heading};

const TEXT_SIZE: f32 = 14.0;
const GUTTER: i8 = 12;
const DOT_RADIUS: f32 = 3.0;

/// Name colors by chat feature, the first match winning.
const NICK_COLORS: [(&str, Color32); 10] = [
    ("admin", Color32::from_rgb(0xee, 0x1f, 0x1f)),
    ("moderator", Color32::from_rgb(0xdb, 0x4c, 0x1c)),
    ("bot", Color32::from_rgb(0x00, 0x88, 0xcc)),
    ("flair8", Color32::from_rgb(0xdd, 0x29, 0xd2)),
    ("flair3", Color32::from_rgb(0x4d, 0xb5, 0x24)),
    ("flair1", Color32::from_rgb(0x2a, 0xdd, 0xc8)),
    ("flair13", Color32::from_rgb(0x59, 0xae, 0xea)),
    ("flair9", Color32::from_rgb(0x59, 0xae, 0xea)),
    ("subscriber", Color32::from_rgb(0x59, 0xae, 0xea)),
    ("vip", Color32::from_rgb(0xc6, 0x78, 0xdd)),
];
const RAINBOW_FEATURES: [&str; 2] = ["flair42", "flair33"];
const RAINBOW: [Color32; 6] = [
    Color32::from_rgb(0xff, 0x61, 0x88),
    Color32::from_rgb(0xfc, 0x98, 0x67),
    Color32::from_rgb(0xff, 0xd8, 0x66),
    Color32::from_rgb(0xa9, 0xdc, 0x76),
    Color32::from_rgb(0x78, 0xdc, 0xe8),
    Color32::from_rgb(0xab, 0x9d, 0xf2),
];

/// Marks the latest `included` messages, which would accompany a question. `can_act` is whether the AI that
/// gets them can do more than answer.
pub fn show(ui: &mut Ui, log: &Log, included: &mut usize, can_act: bool) {
    let included_from = log.context_start(*included);
    heading(ui, "Live chat");
    match &log.connection {
        Connection::Connecting => {
            ui.label(RichText::new("Connecting…").color(MUTED));
        }
        Connection::Lost(reason) => {
            ui.label(RichText::new(format!("{reason}. Reconnecting…")).color(ERROR));
        }
        Connection::Connected => {
            let sent = log.lines.range(included_from..);
            let count = sent.filter(|line| is_message(line)).count();
            let summary = if *included == 0 {
                "Not included in prompts".to_owned()
            } else {
                format!("{count} messages included in prompts")
            };
            marked(
                ui,
                *included > 0,
                RichText::new(summary).size(12.0).color(MUTED),
            );
        }
    }
    included_slider(ui, included);
    if can_act && *included > 0 {
        ui.label(
            RichText::new(
                "Viewers could try to make the AI act on your computer. Say “chat off” to be safe.",
            )
            .size(12.0)
            .color(ERROR),
        );
    }
    ui.add_space(8.0);

    ScrollArea::vertical()
        .id_salt("chat")
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (index, line) in log.lines.iter().enumerate() {
                let text = match line {
                    Line::Message(message) => message_text(message),
                    Line::Notice(text) => {
                        let mut job = LayoutJob::default();
                        append(&mut job, text, ACCENT_TEXT);
                        job
                    }
                };
                marked(ui, index >= included_from && is_message(line), text);
            }
        });
}

fn included_slider(ui: &mut Ui, included: &mut usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Include last").size(14.0));
        ui.spacing_mut().slider_width = 90.0;
        ui.add(
            Slider::new(included, 0..=MAX_CONTEXT_MESSAGES)
                .suffix(" messages")
                .trailing_fill(true),
        )
        .on_hover_text("How many of the latest chat messages to send along with each question");
    });
}

fn is_message(line: &Line) -> bool {
    matches!(line, Line::Message(_))
}

/// Shows text beside a gutter, which has a dot in it when `included`.
fn marked(ui: &mut Ui, included: bool, text: impl Into<WidgetText>) {
    let row = Frame::new()
        .inner_margin(Margin {
            left: GUTTER,
            ..Margin::ZERO
        })
        .show(ui, |ui| ui.add(Label::new(text).wrap()));
    if included {
        let first_line = row.response.rect.left_top() + vec2(DOT_RADIUS, TEXT_SIZE * 0.6);
        ui.painter().circle_filled(first_line, DOT_RADIUS, ACCENT);
    }
}

fn message_text(message: &ChatMessage) -> LayoutJob {
    let mut job = LayoutJob::default();
    if let Some(time) = DateTime::from_timestamp_millis(message.timestamp) {
        let time = time.with_timezone(&Local).format("%H:%M ").to_string();
        append(&mut job, &time, MUTED);
    }
    append_nick(&mut job, message);
    append(&mut job, ": ", MUTED);
    append(&mut job, &message.text, TEXT);
    job
}

fn append_nick(job: &mut LayoutJob, message: &ChatMessage) {
    let has = |feature: &str| message.features.iter().any(|f| f == feature);
    if RAINBOW_FEATURES.into_iter().any(has) {
        for (letter, color) in message.nick.chars().zip(RAINBOW.into_iter().cycle()) {
            append(job, &letter.to_string(), color);
        }
        return;
    }
    let color = NICK_COLORS
        .into_iter()
        .find(|(feature, _)| has(feature))
        .map_or(Color32::WHITE, |(_, color)| color);
    append(job, &message.nick, color);
}

fn append(job: &mut LayoutJob, text: &str, color: Color32) {
    let format = TextFormat::simple(FontId::proportional(TEXT_SIZE), color);
    job.append(text, 0.0, format);
}
