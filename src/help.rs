use eframe::egui::{RichText, ScrollArea, Ui};

use crate::theme::{ACCENT_TEXT, MUTED, heading};

struct Group {
    title: &'static str,
    commands: &'static [(&'static str, &'static str)],
}

const GROUPS: [Group; 5] = [
    Group {
        title: "Conversation",
        commands: &[
            ("Wake up", "start listening"),
            ("Sleep", "stop listening"),
            ("Mute / unmute", "your mic"),
            ("Stop", "stop answering"),
            ("Claude, place", "stop, with a dog yelp"),
            ("Reset", "start a new one"),
            ("Seriousness 50%", "0% jokes, 100% precise"),
        ],
    },
    Group {
        title: "Live chat",
        commands: &[("Chat on / off", "include it in questions")],
    },
    Group {
        title: "Other apps",
        commands: &[("Focus", "turn them down"), ("Unfocus", "back to normal")],
    },
    Group {
        title: "Screen",
        commands: &[("Start / stop watching", "screens")],
    },
    Group {
        title: "Computer audio",
        commands: &[
            ("Start / stop transcribing", "audio"),
            ("Reset transcribing", "clear it"),
        ],
    },
];

pub fn show(ui: &mut Ui) {
    // Only needed in a very small window.
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        heading(ui, "Voice commands");
        for group in GROUPS {
            ui.add_space(10.0);
            ui.label(RichText::new(group.title).size(12.0).color(MUTED));
            for (phrase, effect) in group.commands {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(*phrase).size(14.0).color(ACCENT_TEXT));
                    ui.label(RichText::new(*effect).size(13.0));
                });
            }
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new("Say a command on its own. You can talk over an answer.")
                .size(12.0)
                .color(MUTED),
        );
    });
}
