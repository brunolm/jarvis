use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    Align, Button, CentralPanel, Color32, Frame, IntoAtoms, Label, Layout, Margin, Panel,
    ProgressBar, RichText, Separator, Ui, ViewportCommand, WindowLevel,
};

use crate::assistant::{Assistant, Microphone, State};
use crate::audio::Source;
use crate::button_icon::ButtonIcon;
use crate::caption_panel;
use crate::chat::Chat;
use crate::chat_panel;
use crate::computer::Computer;
use crate::conversation::Conversation;
use crate::conversation_view;
use crate::focus::Focus;
use crate::help;
use crate::icon_button::{Icon, icon_button};
use crate::left_panels::{LeftPanel, LeftPanels};
use crate::listener;
use crate::process::data_folder;
use crate::screen::Screen;
use crate::screen_panel;
use crate::settings::Settings;
use crate::settings_row;
use crate::theme::{self, ACCENT, ACCENT_TEXT, BACKGROUND, BORDER, ERROR, MUTED, RADIUS, SURFACE};
use crate::toggle::toggle;
use crate::voice;
use crate::voices::{self, Sample};

const LEFT_WIDTH: f32 = 320.0;
/// Less than this, and the panels on the left take turns.
const MIN_CONVERSATION_WIDTH: f32 = 340.0;
const HELP_WIDTH: f32 = 240.0;
const FLOATING_BUTTONS_WIDTH: f32 = 62.0;

pub struct App {
    assistant: Arc<Assistant>,
    computer: Arc<Computer>,
    screen: Arc<Screen>,
    focus: Arc<Focus>,
    chat: Arc<Chat>,
    voices: Vec<Sample>,
    saved_settings: Settings,
    settings_error: Option<String>,
    left_panels: LeftPanels,
    help_open: bool,
    is_on_top: bool,
}

enum Click {
    SetActive(bool),
    SetMuted(bool),
    Stop,
    Reset,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, source: Source) -> Self {
        theme::apply(&cc.egui_ctx);
        let voices = voices::installed();
        let mut settings = Settings::load();
        if let Some(first) = voices.first()
            && !voices.iter().any(|voice| voice.name == settings.voice)
        {
            settings.voice = first.name.clone();
        }
        let focus = Focus::start(saved_file(&source, "volumes.json"));
        let computer = Arc::new(Computer::new(Arc::clone(&focus)));
        let screen = Screen::start();
        let chat = Arc::new(Chat::connect(cc.egui_ctx.clone()));
        let assistant = Assistant::new(
            cc.egui_ctx.clone(),
            open_conversation(&source),
            settings.clone(),
            voices.clone(),
            Arc::clone(&computer),
            Arc::clone(&screen),
            Arc::clone(&focus),
            Arc::clone(&chat),
        );
        listener::spawn(
            Arc::clone(&assistant),
            Arc::clone(&computer),
            source,
            cc.egui_ctx.clone(),
        );
        Self {
            assistant,
            computer,
            screen,
            focus,
            chat,
            voices,
            saved_settings: settings,
            settings_error: None,
            left_panels: LeftPanels::default(),
            help_open: true,
            is_on_top: false,
        }
    }
}

impl App {
    /// Saves changes from the controls and from voice commands, once a slider drag has ended.
    fn save_settings(&mut self, ui: &Ui, settings: Settings) {
        let dragging = ui.input(|input| input.pointer.any_down());
        if settings == self.saved_settings || dragging {
            return;
        }
        self.settings_error = settings.save().err().map(|error| format!("{error:#}"));
        self.saved_settings = settings;
    }

    fn keep_on_top(&mut self, ui: &Ui, on_top: bool) {
        if on_top == self.is_on_top {
            return;
        }
        let level = if on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        ui.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        self.is_on_top = on_top;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let speaking = self.assistant.is_speaking();
        let mut state = self.assistant.state();
        let panel = Frame::new().fill(BACKGROUND).inner_margin(Margin::same(18));

        let mut clicked = Panel::top("header")
            .frame(panel)
            .show(ui, |ui| header(ui, &mut state, &self.focus, speaking))
            .inner;
        Panel::top("settings")
            .frame(panel.inner_margin(Margin::symmetric(18, 10)))
            .show(ui, |ui| {
                let error = self.settings_error.clone().or_else(|| self.focus.error());
                settings_row::show(ui, &mut state.settings, &self.voices, error.as_deref());
            });
        Panel::bottom("microphone")
            .frame(panel)
            .show(ui, |ui| microphone_bar(ui, &state));
        let others = FLOATING_BUTTONS_WIDTH + if self.help_open { HELP_WIDTH } else { 0.0 };
        let room = ui.available_width() - others - MIN_CONVERSATION_WIDTH;
        self.left_panels.fit_both = room >= 2.0 * LEFT_WIDTH;
        let panels = &self.left_panels;
        if panels.shows(LeftPanel::Chat) {
            Panel::left("chat")
                .frame(panel)
                .default_size(LEFT_WIDTH)
                .show(ui, |ui| {
                    let can_act = state.can_act();
                    let included = &mut state.settings.chat_messages;
                    chat_panel::show(ui, &self.chat.log(), included, can_act);
                });
        }
        if panels.shows(LeftPanel::Abilities) {
            Panel::left("abilities")
                .frame(panel)
                .default_size(LEFT_WIDTH)
                .show(ui, |ui| {
                    let had_control = state.control;
                    ui.horizontal(|ui| permissions(ui, &mut state));
                    if had_control && !state.control {
                        clicked = Some(Click::Stop);
                    }
                    ui.add_space(18.0);
                    let mut recording = self.screen.recording();
                    let saves_pictures = state.settings.provider.saves_pictures();
                    let included = &mut state.settings.screen_pictures;
                    screen_panel::show(ui, &mut recording, included, saves_pictures);
                    drop(recording);
                    ui.add_space(24.0);
                    let mut captions = self.computer.captions();
                    let mut included = state.settings.included_captions();
                    caption_panel::show(
                        ui,
                        &mut captions,
                        &mut included,
                        &mut state.settings.caption_listen,
                    );
                    state.settings.caption_lines = included.lines;
                    state.settings.caption_own_lines = included.own;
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
                floating_buttons(ui, &mut self.left_panels, &mut self.help_open);
            });
        if self.help_open {
            Panel::right("help")
                .frame(panel)
                .resizable(false)
                .exact_size(HELP_WIDTH)
                .show(ui, help::show);
        }
        CentralPanel::default().frame(panel).show(ui, |ui| {
            conversation_view::show(ui, state.conversation.exchanges())
        });
        let settings = state.settings.clone();
        drop(state);
        self.assistant.set_voice_speed(settings.voice_speed);
        self.assistant.set_voice_volume(settings.voice_volume);
        self.keep_on_top(ui, settings.always_on_top);
        self.save_settings(ui, settings);

        match clicked {
            Some(Click::SetActive(active)) => self.assistant.set_active(active),
            Some(Click::SetMuted(muted)) => self.assistant.set_muted(muted),
            Some(Click::Stop) => self.assistant.stop(),
            Some(Click::Reset) => self.assistant.reset(),
            None => {}
        }
    }

    fn on_exit(&mut self) {
        self.focus.close();
    }
}

fn open_conversation(source: &Source) -> Conversation {
    match saved_file(source, "conversation.json") {
        Some(file) => Conversation::open(file),
        None => Conversation::unsaved(),
    }
}

/// Replayed test audio must not change what the user's own copy of the app has saved.
fn saved_file(source: &Source, name: &str) -> Option<PathBuf> {
    match source {
        Source::Microphone => Some(data_folder().ok()?.join(name)),
        Source::Files(_) => None,
    }
}

/// Returns the clicked button instead of acting on it, because acting needs the lock that `state` holds.
fn header(ui: &mut Ui, state: &mut State, focus: &Focus, speaking: bool) -> Option<Click> {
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
                ("Awake", "Click to stop listening")
            } else {
                ("Sleeping", "Click to start listening")
            };
            let switch = toggle(ui, active, "Awake", ACCENT, BORDER).on_hover_text(hint);
            if switch.clicked() {
                clicked = Some(Click::SetActive(!active));
            }
            // A fixed width keeps the other buttons still when the text changes.
            ui.add_sized([70.0, 40.0], Label::new(RichText::new(label).size(15.0)));

            let muted = state.session.is_muted();
            let mute = ui
                .add_enabled_ui(active, |ui| toggle(ui, muted, "Mute", ERROR, BORDER))
                .inner
                .on_hover_text("Ignore the microphone without ending an answer")
                .on_disabled_hover_text("Only while awake");
            if mute.clicked() {
                clicked = Some(Click::SetMuted(!muted));
            }
            ui.add_sized([50.0, 40.0], Label::new(RichText::new("Mute").size(15.0)));

            let has_conversation = !state.conversation.exchanges().is_empty();
            let reset = ui
                .add_enabled(
                    has_conversation,
                    secondary_button((ButtonIcon::Reset.atom(), button_text("Reset"))),
                )
                .on_hover_text("Forget this conversation and start a new one");
            if reset.clicked() {
                clicked = Some(Click::Reset);
            }
            let busy = speaking || state.conversation.is_answering();
            let stop = ui
                .add_enabled(
                    busy,
                    secondary_button((ButtonIcon::Stop.atom(), button_text("Stop"))),
                )
                .on_hover_text("Stop answering and talking");
            if stop.clicked() {
                clicked = Some(Click::Stop);
            }
            // Sets what changes the window and other apps apart from what changes the conversation.
            ui.add_sized([12.0, 28.0], Separator::default().vertical());
            let on_top = &mut state.settings.always_on_top;
            let pin = ui
                .add(switch_button(
                    (ButtonIcon::Pin.atom(), button_text("Pin")),
                    *on_top,
                ))
                .on_hover_text("Always on top: keep this window above all others");
            if pin.clicked() {
                *on_top = !*on_top;
            }
            let focused = focus.is_on();
            let focus_button = ui
                .add(switch_button(
                    (ButtonIcon::Focus.atom(), button_text("Focus")),
                    focused,
                ))
                .on_hover_text("Turn every other app down to 14% of its volume until you unfocus");
            if focus_button.clicked() {
                focus.set(!focused);
            }
        });
    });
    clicked
}

/// A button that stays highlighted while it is on.
fn switch_button<'a>(content: impl IntoAtoms<'a>, on: bool) -> Button<'a> {
    let fill = if on { ACCENT } else { SURFACE };
    secondary_button(content).fill(fill)
}

fn secondary_button<'a>(content: impl IntoAtoms<'a>) -> Button<'a> {
    Button::new(content)
        .fill(SURFACE)
        .corner_radius(RADIUS)
        .min_size([64.0, 40.0].into())
}

fn button_text(text: &str) -> RichText {
    RichText::new(text).size(14.0)
}

fn status(state: &State) -> (&'static str, Color32) {
    match state.microphone {
        Microphone::Starting => return ("Loading speech recognition…", MUTED),
        Microphone::Unavailable(_) => return ("Not listening", ERROR),
        Microphone::Listening(_) => {}
    }
    if !state.session.is_active() {
        return ("Sleeping. Say “wake up” to start talking", MUTED);
    }
    if state.session.is_muted() {
        return ("Muted. Say “unmute” to go on talking", ERROR);
    }
    (
        "Listening. Just talk, and say “sleep” when you are done",
        ACCENT_TEXT,
    )
}

/// What the AI may do besides answering.
fn permissions(ui: &mut Ui, state: &mut State) {
    const SIZE: [f32; 2] = [64.0, 30.0];
    let supported = state.settings.provider.supports_full_access();
    let full_access = &mut state.settings.full_access;
    let control = &mut state.control;
    let access = ui
        .add_enabled(
            supported,
            switch_button(button_text("Full access"), *full_access && supported).min_size(SIZE.into()),
        )
        .on_hover_text(
            "Give Claude or Grok the web, your MCP servers, files, commands, and instructions, as in \
             their own apps. Grok may do anything without asking. Answers are faster when off.",
        )
        .on_disabled_hover_text("Only for Claude and Grok");
    if access.clicked() {
        *full_access = !*full_access;
    }
    let mouse = ui
        .add(switch_button(button_text("Control computer"), *control).min_size(SIZE.into()))
        .on_hover_text("Let the AI use your mouse and keyboard when you ask it to do something");
    if mouse.clicked() {
        *control = !*control;
    }
}

fn floating_buttons(ui: &mut Ui, panels: &mut LeftPanels, help_open: &mut bool) {
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        if icon_button(ui, Icon::Question, *help_open, "Voice commands").clicked() {
            *help_open = !*help_open;
        }
        for (icon, panel, label) in [
            (
                Icon::Gear,
                LeftPanel::Abilities,
                "What it can do, see, and hear",
            ),
            (Icon::Chat, LeftPanel::Chat, "Live chat"),
        ] {
            if icon_button(ui, icon, panels.shows(panel), label).clicked() {
                panels.toggle(panel);
            }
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
