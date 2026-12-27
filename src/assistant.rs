use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::cancellation::Cancellation;
use crate::chat::Chat;
use crate::claude::{self, Request};
use crate::command::Stop;
use crate::conversation::Conversation;
use crate::phrases::{self, Deck};
use crate::sentences::Sentences;
use crate::session::{Action, Session};
use crate::settings::Settings;
use crate::voice::{self, Voice};
use crate::voices::Sample;
use crate::yelp::Yelp;

const METER_INTERVAL: Duration = Duration::from_millis(100);

pub enum Microphone {
    Starting,
    Listening(String),
    Unavailable(String),
}

pub struct State {
    pub session: Session,
    pub microphone: Microphone,
    pub input_level: f32,
    pub speech_detected: bool,
    pub last_heard: String,
    pub conversation: Conversation,
    pub voice: voice::Status,
    pub settings: Settings,
}

/// State shared by the listener, the Claude workers, and the UI.
pub struct Assistant {
    state: Mutex<State>,
    ui: egui::Context,
    voice: OnceLock<Voice>,
    yelp: Yelp,
    falling_asleep: Mutex<Deck>,
    waking_up: Mutex<Deck>,
    chat: Arc<Chat>,
    /// Questions Claude may still be answering.
    running: Mutex<Vec<Weak<Cancellation>>>,
}

impl Assistant {
    pub fn new(
        ui: egui::Context,
        conversation: Conversation,
        settings: Settings,
        voices: Vec<Sample>,
        chat: Arc<Chat>,
    ) -> Arc<Self> {
        let assistant = Arc::new(Self {
            state: Mutex::new(State {
                session: Session::new(),
                microphone: Microphone::Starting,
                input_level: 0.0,
                speech_detected: false,
                last_heard: String::new(),
                conversation,
                voice: voice::Status::Loading,
                settings,
            }),
            ui,
            voice: OnceLock::new(),
            yelp: Yelp::start(),
            falling_asleep: Mutex::new(Deck::new(phrases::FALLING_ASLEEP)),
            waking_up: Mutex::new(Deck::new(phrases::WAKING_UP)),
            chat,
            running: Mutex::default(),
        });
        let listener = Arc::downgrade(&assistant);
        assistant.voice.get_or_init(|| {
            Voice::start(voices, move |status| {
                if let Some(assistant) = listener.upgrade() {
                    assistant.update(|state| state.voice = status);
                }
            })
        });
        assistant
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn set_microphone(&self, microphone: Microphone) {
        self.update(|state| {
            state.microphone = microphone;
            state.input_level = 0.0;
            state.speech_detected = false;
        });
    }

    pub fn set_input(&self, level: f32, speech_detected: bool) {
        let mut state = self.state();
        state.input_level = level;
        state.speech_detected = speech_detected;
        drop(state);
        self.ui.request_repaint_after(METER_INTERVAL);
    }

    pub fn hear(self: &Arc<Self>, transcript: &str, started: Instant, ended: Instant) {
        if transcript.is_empty() {
            return;
        }
        let action = self.update(|state| {
            let action = state.session.hear(transcript, started, ended);
            // What is said while inactive is never kept or shown.
            state.last_heard = if state.session.is_active() {
                transcript.to_owned()
            } else {
                String::new()
            };
            action
        });
        match action {
            Some(Action::Ask(question)) => self.ask(question),
            Some(Action::Reset) => self.reset(),
            Some(Action::Stop(stop)) => self.obey_stop(stop),
            Some(Action::IncludeChat(include)) => {
                self.update(|state| state.settings.include_chat(include));
            }
            Some(Action::SetSeriousness(level)) => {
                self.update(|state| state.settings.seriousness = level);
            }
            Some(Action::Sleep) => self.fall_asleep(),
            Some(Action::Wake) => self.announce(&self.waking_up),
            None => {}
        }
    }

    pub fn set_active(&self, active: bool) {
        self.update(|state| {
            state.session.set_active(active);
            state.last_heard.clear();
        });
        if active {
            self.announce(&self.waking_up);
        } else {
            self.fall_asleep();
        }
    }

    pub fn reset(&self) {
        self.update(|state| state.conversation.reset());
        self.stop();
    }

    pub fn obey_stop(&self, stop: Stop) {
        self.stop();
        if stop == Stop::WithYelp {
            self.yelp.play();
        }
    }

    /// Abandons any answer in progress and goes quiet immediately.
    fn stop(&self) {
        self.voice().interrupt();
        self.update(|state| state.conversation.stop_answering());
        for question in self.running.lock().unwrap().drain(..) {
            if let Some(cancellation) = question.upgrade() {
                cancellation.cancel();
            }
        }
    }

    fn fall_asleep(&self) {
        self.stop();
        self.announce(&self.falling_asleep);
    }

    /// Says one of the phrases, unless the voice is still loading and would say it much too late.
    fn announce(&self, phrases: &Mutex<Deck>) {
        let state = self.state();
        if matches!(state.voice, voice::Status::Loading) {
            return;
        }
        let voice = state.settings.voice.clone();
        drop(state);
        let phrase = phrases.lock().unwrap().draw();
        let turn = self.voice().interrupt();
        self.voice().say(turn, voice, phrase.to_owned());
    }

    /// Whether there is anything for `stop` to stop.
    pub fn is_busy(&self) -> bool {
        self.voice().is_speaking() || self.state().conversation.is_answering()
    }

    fn voice(&self) -> &Voice {
        self.voice.get().expect("set by new")
    }

    fn ask(self: &Arc<Self>, question: String) {
        let (id, conversation, settings) = self.update(|state| {
            let conversation = state.conversation.context();
            let id = state.conversation.begin(question.clone());
            (id, conversation, state.settings.clone())
        });
        let live_chat = self.chat.log().context(settings.chat_messages);
        let request = Request {
            question,
            conversation,
            live_chat,
            seriousness: settings.seriousness,
            model: settings.model,
            effort: settings.effort,
        };

        let turn = self.voice().interrupt();
        let cancellation = Arc::new(Cancellation::default());
        let mut running = self.running.lock().unwrap();
        running.retain(|question| question.strong_count() > 0);
        running.push(Arc::downgrade(&cancellation));
        drop(running);

        let assistant = Arc::clone(self);
        thread::spawn(move || {
            let mut sentences = Sentences::default();
            let result = claude::ask(&request, &cancellation, |text| {
                assistant.update(|state| state.conversation.append(id, text));
                for sentence in sentences.push(text) {
                    assistant
                        .voice()
                        .say(turn, settings.voice.clone(), sentence);
                }
            });
            if let (Ok(()), Some(rest)) = (&result, sentences.finish()) {
                assistant.voice().say(turn, settings.voice, rest);
            }
            assistant.update(|state| state.conversation.finish(id, result));
        });
    }

    fn update<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        let result = change(&mut self.state());
        self.ui.request_repaint();
        result
    }
}
