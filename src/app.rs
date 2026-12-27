use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    Align, Button, CentralPanel, Color32, ComboBox, Frame, Label, Layout, Margin, Panel,
    ProgressBar, RichText, ScrollArea, Slider, Spinner, Stroke, Ui,
};

use crate::assistant::{Assistant, Microphone, State};
use crate::audio::Source;
use crate::chat::{Chat, MAX_CONTEXT_MESSAGES};
use crate::chat_panel;
use crate::conversation::{Conversation, Exchange, Progress};
use crate::help;
use crate::icon_button::{Icon, icon_button};
use crate::listener;
use crate::settings::{Effort, Model, Settings};
use crate::space_between::space_between;
use crate::theme::{
    self, ACCENT, ACCENT_TEXT, BACKGROUND, BORDER, CARD, CARD_BORDER, ERROR, MUTED, RADIUS, SURFACE,
};
use crate::toggle::toggle;
use crate::voice;
use crate::voices;

const HELP_WIDTH: f32 = 240.0;
const CHAT_WIDTH: f32 = 320.0;
const FLOATING_BUTTONS_WIDTH: f32 = 62.0;

pub struct JarvisApp {
    assistant: Arc<Assistant>,
    chat: Arc<Chat>,
    voice_names: Vec<String>,
    saved_settings: Settings,
    settings_error: Option<String>,
    chat_open: bool,
    help_open: bool,
}

enum Click {
    SetActive(bool),
    Reset,
}

impl JarvisApp {
    pub fn new(cc: &eframe::CreationContext<'_>, source: Source) -> Self {
        theme::apply(&cc.egui_ctx);
        let chat = Arc::new(Chat::connect(cc.egui_ctx.clone()));
        let voices = voices::installed();
        let voice_names: Vec<_> = voices.iter().map(|voice| voice.name.clone()).collect();
        let mut settings = Settings::load();
        if let Some(first) = voice_names.first()
            && !voice_names.contains(&settings.voice)
        {
            settings.voice = first.clone();
        }
        let assistant = Assistant::new(
            cc.egui_ctx.clone(),
            open_conversation(&source),
            settings.clone(),
            voices,
            Arc::clone(&chat),
        );
        listener::spawn(Arc::clone(&assistant), source);
        Self {
            assistant,
            chat,
            voice_names,
            saved_settings: settings,
            settings_error: None,
            chat_open: true,
            help_open: true,
        }
    }
}

impl JarvisApp {
    /// Saves changes from the controls and from voice commands, once a slider drag has ended.
    fn save_settings(&mut self, ui: &Ui, settings: Settings) {
        let dragging = ui.input(|input| input.pointer.any_down());
        if settings == self.saved_settings || dragging {
            return;
        }
        self.settings_error = settings.save().err().map(|error| format!("{error:#}"));
        self.saved_settings = settings;
    }
}

impl eframe::App for JarvisApp {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let mut state = self.assistant.state();
        let panel = Frame::new().fill(BACKGROUND).inner_margin(Margin::same(18));

        let clicked = Panel::top("header")
            .frame(panel)
            .show(ui, |ui| header(ui, &mut state, &self.voice_names))
            .inner;
        Panel::top("settings")
            .frame(panel.inner_margin(Margin::symmetric(18, 10)))
            .show(ui, |ui| {
                settings_row(ui, &mut state.settings, self.settings_error.as_deref());
            });
        Panel::bottom("microphone")
            .frame(panel)
            .show(ui, |ui| microphone_bar(ui, &state));
        if self.chat_open {
            Panel::left("chat")
                .frame(panel)
                .default_size(CHAT_WIDTH)
                .show(ui, |ui| {
                    chat_panel::show(ui, &self.chat.log(), state.settings.chat_messages)
                });
        }
        // Kept in a strip of their own, so that they never cover any text.
        Panel::right("floating buttons")
            .frame(panel.inner_margin(Margin {
                left: 0,
                ..Margin::same(18)
            }))
            .resizable(false)
            .show_separator_line(false)
            .exact_size(FLOATING_BUTTONS_WIDTH)
            .show(ui, |ui| {
                floating_buttons(ui, &mut self.chat_open, &mut self.help_open);
            });
        if self.help_open {
            Panel::right("help")
                .frame(panel)
                .resizable(false)
                .exact_size(HELP_WIDTH)
                .show(ui, help::show);
        }
        CentralPanel::default()
            .frame(panel)
            .show(ui, |ui| conversation(ui, state.conversation.exchanges()));
        let settings = state.settings.clone();
        drop(state);
        self.save_settings(ui, settings);

        match clicked {
            Some(Click::SetActive(active)) => self.assistant.set_active(active),
            Some(Click::Reset) => self.assistant.reset(),
            None => {}
        }
    }
}

/// Replayed test audio must not end up in the user's real conversation.
fn open_conversation(source: &Source) -> Conversation {
    match (source, std::env::var_os("LOCALAPPDATA")) {
        (Source::Microphone, Some(folder)) => {
            Conversation::open(PathBuf::from(folder).join(r"Jarvis\conversation.json"))
        }
        _ => Conversation::unsaved(),
    }
}

/// Returns the clicked button instead of acting on it, because acting needs the lock that `state` holds.
fn header(ui: &mut Ui, state: &mut State, voices: &[String]) -> Option<Click> {
    let mut clicked = None;
    let active = state.session.is_active();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Jarvis").font(theme::heading_font(24.0)));
            let (status, color) = status(state);
            ui.label(RichText::new(status).size(14.0).color(color));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (label, hint) = if active {
                ("Awake", "Click to put Jarvis to sleep")
            } else {
                ("Sleeping", "Click to wake Jarvis up")
            };
            let switch = toggle(ui, active, "Awake", ACCENT, BORDER).on_hover_text(hint);
            if switch.clicked() {
                clicked = Some(Click::SetActive(!active));
            }
            // A fixed width keeps the other buttons still when the text changes.
            ui.add_sized([70.0, 40.0], Label::new(RichText::new(label).size(15.0)));

            let has_conversation = !state.conversation.exchanges().is_empty();
            let reset = ui
                .add_enabled(has_conversation, secondary_button("Reset"))
                .on_hover_text("Forget this conversation and start a new one");
            if reset.clicked() {
                clicked = Some(Click::Reset);
            }
            if !voices.is_empty() {
                ui.add_space(8.0);
                voice_picker(ui, &mut state.settings.voice, voices);
            }
        });
    });
    clicked
}

/// Added from right to left, like everything beside it.
fn voice_picker(ui: &mut Ui, selected: &mut String, voices: &[String]) {
    ComboBox::from_id_salt("voice")
        .width(130.0)
        .selected_text(selected.as_str())
        .show_ui(ui, |ui| {
            for voice in voices {
                ui.selectable_value(selected, voice.clone(), voice);
            }
        });
    ui.label(RichText::new("Voice").size(14.0));
}

fn settings_row(ui: &mut Ui, settings: &mut Settings, error: Option<&str>) {
    const ROW_HEIGHT: f32 = 32.0;
    let Settings {
        chat_messages,
        model,
        effort,
        seriousness,
        ..
    } = settings;

    space_between(
        ui,
        ROW_HEIGHT,
        [
            &mut |ui| chat_slider(ui, chat_messages),
            &mut |ui| {
                picker(ui, "Model", 200.0, model, &Model::ALL, Model::label);
                ui.add_space(8.0);
                picker(ui, "Effort", 110.0, effort, &Effort::ALL, Effort::label);
            },
            &mut |ui| {
                ui.label(RichText::new("Seriousness").size(14.0));
                ui.spacing_mut().slider_width = 100.0;
                ui.add(
                    Slider::new(seriousness, 0..=100)
                        .suffix("%")
                        .trailing_fill(true),
                )
                .on_hover_text("0% only jokes around. 100% is brief and precise.");
            },
        ],
    );
    if let Some(error) = error {
        ui.label(RichText::new(error).color(ERROR));
    }
}

fn chat_slider(ui: &mut Ui, messages: &mut usize) {
    ui.label(RichText::new("Include chat").size(14.0));
    ui.spacing_mut().slider_width = 100.0;
    ui.add(
        Slider::new(messages, 0..=MAX_CONTEXT_MESSAGES)
            .suffix(" messages")
            .trailing_fill(true),
    )
    .on_hover_text("How many of the latest chat messages to send along with each question");
}

fn picker<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    width: f32,
    selected: &mut T,
    options: &[T],
    label: fn(T) -> &'static str,
) {
    ui.label(RichText::new(name).size(14.0));
    ComboBox::from_id_salt(name)
        .width(width)
        .selected_text(label(*selected))
        .show_ui(ui, |ui| {
            for option in options {
                ui.selectable_value(selected, *option, label(*option));
            }
        });
}

fn secondary_button(label: &str) -> Button<'_> {
    Button::new(RichText::new(label).size(14.0))
        .fill(SURFACE)
        .corner_radius(RADIUS)
        .min_size([64.0, 40.0].into())
}

fn status(state: &State) -> (&'static str, Color32) {
    match state.microphone {
        Microphone::Starting => return ("Loading speech recognition…", MUTED),
        Microphone::Unavailable(_) => return ("Not listening", ERROR),
        Microphone::Listening(_) => {}
    }
    if !state.session.is_active() {
        return ("Sleeping. Say “Claude, wake up”", MUTED);
    }
    if state.session.is_awaiting_question(Instant::now()) {
        return ("Go ahead, I'm listening…", ACCENT_TEXT);
    }
    ("Say “Hey Claude” or “Hey Jarvis” and your question", MUTED)
}

fn floating_buttons(ui: &mut Ui, chat_open: &mut bool, help_open: &mut bool) {
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        if icon_button(ui, Icon::Help, *help_open, "Voice commands").clicked() {
            *help_open = !*help_open;
        }
        if icon_button(ui, Icon::Chat, *chat_open, "Live chat").clicked() {
            *chat_open = !*chat_open;
        }
    });
}

fn microphone_bar(ui: &mut Ui, state: &State) {
    if let Some(error) = &state.conversation.storage_error {
        ui.label(RichText::new(error).color(ERROR));
    }
    match &state.voice {
        voice::Status::Loading => caption(ui, "Loading voice…"),
        voice::Status::Failed(reason) => {
            ui.label(RichText::new(reason).color(ERROR));
        }
        voice::Status::Ready => {}
    }
    let device = match &state.microphone {
        Microphone::Starting => return,
        Microphone::Unavailable(reason) => {
            ui.label(RichText::new(reason).color(ERROR));
            return;
        }
        Microphone::Listening(device) => device,
    };

    let color = if state.speech_detected {
        ACCENT
    } else {
        BORDER
    };
    let level = (state.input_level.sqrt() * 2.0).min(1.0);
    ui.add(ProgressBar::new(level).desired_height(4.0).fill(color));
    caption(ui, &format!("Microphone: {device}"));
    if !state.last_heard.is_empty() {
        caption(ui, &format!("Heard: {}", state.last_heard));
    }
}

fn caption(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).size(12.0).color(MUTED)).truncate());
}

fn conversation(ui: &mut Ui, exchanges: &[Exchange]) {
    if exchanges.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Try “Hey Claude, what day is today?”")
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
            ui.add_space(6.0);
            if !exchange.answer.is_empty() {
                ui.label(RichText::new(&exchange.answer).size(18.0));
            }
            match &exchange.progress {
                Progress::Answering if exchange.answer.is_empty() => {
                    ui.add(Spinner::new().color(MUTED));
                }
                Progress::Failed(reason) => {
                    ui.label(RichText::new(reason).color(ERROR));
                }
                Progress::Stopped => {
                    ui.label(RichText::new("Stopped").color(MUTED));
                }
                Progress::Answering | Progress::Done => {}
            }
        });
}
