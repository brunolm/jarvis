use eframe::egui::{RichText, ScrollArea, Ui};

use crate::theme::{ACCENT_TEXT, MUTED, heading};

const COMMANDS: [(&str, &str); 8] = [
    (
        "Hey Claude, …",
        "Ask anything, for example “Hey Claude, what day is today?”",
    ),
    (
        "Hey Claude",
        "Say it alone, then ask your question within 8 seconds.",
    ),
    (
        "Claude, stop",
        "Stop answering and talking right away. “Claude, place” also yelps like a dog.",
    ),
    (
        "Claude, sleep",
        "Say good night and sleep. Everything except “Claude, wake up” is ignored.",
    ),
    ("Claude, wake up", "Say hello and listen again."),
    (
        "Claude, reset",
        "Forget the conversation and start a new one.",
    ),
    (
        "Claude, chat on / off",
        "Include recent chat messages with your questions, or leave them out.",
    ),
    (
        "Claude, seriousness 50%",
        "From 0% (only jokes) to 100% (brief and precise).",
    ),
];

pub fn show(ui: &mut Ui) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        heading(ui, "Voice commands");
        ui.add_space(12.0);
        for (phrase, effect) in COMMANDS {
            ui.label(RichText::new(phrase).size(15.0).color(ACCENT_TEXT));
            ui.label(RichText::new(effect).size(13.0));
            ui.add_space(10.0);
        }
        ui.label(
            RichText::new("“Jarvis” works in place of “Claude” everywhere. The controls at the top do the same as the spoken commands.")
                .size(12.0)
                .color(MUTED),
        );
    });
}
