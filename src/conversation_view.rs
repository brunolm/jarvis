use std::time::Duration;

use eframe::egui::{
    Align, CollapsingHeader, Frame, Id, Label, Layout, Margin, RichText, ScrollArea, Spinner,
    Stroke, Ui,
};

use crate::conversation::{Exchange, Progress};
use crate::copy_button::copy_button;
use crate::theme::{ACCENT_TEXT, CARD, CARD_BORDER, ERROR, MUTED, RADIUS};

pub fn show(ui: &mut Ui, exchanges: &[Exchange]) {
    if exchanges.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Try “Wake up”, then ask me anything")
                    .size(18.0)
                    .color(MUTED),
            );
        });
        return;
    }
    ScrollArea::vertical()
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for exchange in exchanges {
                exchange_card(ui, exchange);
                ui.add_space(12.0);
            }
        });
}

fn exchange_card(ui: &mut Ui, exchange: &Exchange) {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, CARD_BORDER))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(&exchange.question)
                    .size(14.0)
                    .color(ACCENT_TEXT),
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new(&exchange.answered_by).size(12.0).color(MUTED));
                if exchange.answer.is_empty() {
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    copy_button(ui, Id::unique(("copy", exchange.id)), &exchange.answer);
                });
            });
            ui.add_space(6.0);
            if !exchange.answer.is_empty() {
                ui.label(RichText::new(&exchange.answer).size(18.0));
            }
            match &exchange.progress {
                Progress::Answering => {
                    latest_steps(ui, exchange);
                    return;
                }
                Progress::Failed(reason) => {
                    ui.label(RichText::new(reason).color(ERROR));
                }
                Progress::Stopped => {
                    ui.label(RichText::new("Stopped").color(MUTED));
                }
                Progress::Done => {}
            }
            all_steps(ui, exchange);
        });
}

/// Shows that the AI is still busy, for how long, and with what.
fn latest_steps(ui: &mut Ui, exchange: &Exchange) {
    const SHOWN: usize = 4;
    ui.horizontal(|ui| {
        ui.add(Spinner::new().color(MUTED));
        let time = clock(exchange.time_taken());
        ui.label(
            RichText::new(format!("Working… {time}"))
                .size(14.0)
                .color(MUTED),
        );
    });
    let hidden = exchange.steps.len().saturating_sub(SHOWN);
    if hidden > 0 {
        step(ui, &format!("{hidden} earlier"), false);
    }
    let shown = &exchange.steps[hidden..];
    for (index, text) in shown.iter().enumerate() {
        step(ui, text, index + 1 == shown.len());
    }
}

/// Everything the AI did for an answer, folded away until it is clicked.
fn all_steps(ui: &mut Ui, exchange: &Exchange) {
    if exchange.steps.is_empty() {
        return;
    }
    let steps = match exchange.steps.len() {
        1 => "1 step".to_owned(),
        count => format!("{count} steps"),
    };
    let title = format!("{steps} in {}", clock(exchange.time_taken()));
    ui.add_space(6.0);
    CollapsingHeader::new(RichText::new(title).size(12.0).color(MUTED))
        .id_salt(("steps", exchange.id))
        .show(ui, |ui| {
            for text in &exchange.steps {
                step(ui, text, false);
            }
        });
}

fn step(ui: &mut Ui, text: &str, is_latest: bool) {
    let color = if is_latest { ACCENT_TEXT } else { MUTED };
    ui.add(Label::new(RichText::new(text).size(13.0).color(color)).truncate());
}

fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
