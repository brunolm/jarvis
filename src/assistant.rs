use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::ai::{self, Additions, Request, Update};
use crate::background::Background;
use crate::cancellation::Cancellation;
use crate::chat::Chat;
use crate::command::{self, Command};
use crate::computer::Computer;
use crate::conversation::Conversation;
use crate::focus::Focus;
use crate::phrases::{self, Deck};
use crate::playback::Turn;
use crate::screen::Screen;
use crate::sentences::Sentences;
use crate::session::{Action, Session};
use crate::settings::Settings;
use crate::transcript;
use crate::voice::{self, Voice};
use crate::voices::Sample;
use crate::yelp::Yelp;

const METER_INTERVAL: Duration = Duration::from_millis(100);
/// How long the microphone may still pick up the voice after the last sound was sent to the speakers.
const ECHO_TAIL: Duration = Duration::from_millis(500);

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
    /// Whether the AI may use the mouse and keyboard. Always off at first.
    pub control: bool,
    /// The question whose answer belongs to the voice's current turn.
    latest_question: Option<Question>,
}

impl State {
    /// Whether the selected AI can do more than answer.
    pub fn can_act(&self) -> bool {
        let settings = &self.settings;
        self.control || settings.full_access && settings.provider.supports_full_access()
    }
}

struct Question {
    id: u64,
    additions: Arc<Additions>,
}

/// State shared by the listener, the AI workers, and the UI.
pub struct Assistant {
    state: Mutex<State>,
    ui: egui::Context,
    voice: OnceLock<Voice>,
    yelp: Yelp,
    last_yelp: Mutex<Option<Instant>>,
    background: Mutex<Background>,
    falling_asleep: Mutex<Deck>,
    waking_up: Mutex<Deck>,
    computer: Arc<Computer>,
    screen: Arc<Screen>,
    focus: Arc<Focus>,
    chat: Arc<Chat>,
    /// Questions that may still be being answered.
    running: Mutex<Vec<Weak<Cancellation>>>,
}

impl Assistant {
    #[expect(clippy::too_many_arguments, reason = "called once, by the window")]
    pub fn new(
        ui: egui::Context,
        conversation: Conversation,
        settings: Settings,
        voices: Vec<Sample>,
        computer: Arc<Computer>,
        screen: Arc<Screen>,
        focus: Arc<Focus>,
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
                control: false,
                latest_question: None,
            }),
            ui,
            voice: OnceLock::new(),
            yelp: Yelp::start(),
            last_yelp: Mutex::default(),
            background: Mutex::default(),
            falling_asleep: Mutex::new(Deck::new(phrases::FALLING_ASLEEP)),
            waking_up: Mutex::new(Deck::new(phrases::WAKING_UP)),
            computer,
            screen,
            focus,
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

    /// Keeps an answer from starting while the user is still talking. A video that the microphone picks up
    /// would otherwise hold it up for as long as it plays.
    pub fn hold_voice(&self, held: bool) {
        let attentive = self.state().session.is_attentive();
        self.voice()
            .hold(held && attentive && !self.computer.is_playing());
        if !held || !attentive {
            self.voice().pause(false);
        }
    }

    /// Pauses the voice for a user who keeps talking over it, until `hold_voice` is told that they are done.
    /// Both texts cover the last moments, and tell the user apart from the voice and the computer.
    pub fn give_way(&self, transcript: &str, computer_said: &str) {
        if !self.state().session.is_attentive() {
            return;
        }
        let Some(transcript) = transcript::clean(transcript) else {
            return;
        };
        self.background.lock().unwrap().set_computer(computer_said);
        if self.interpret_over_background(transcript, true).is_some() {
            self.voice().pause(true);
        }
    }

    pub fn set_voice_speed(&self, speed: f32) {
        self.voice().set_speed(speed);
    }

    pub fn set_voice_volume(&self, volume: f32) {
        self.voice().set_volume(volume);
    }

    pub fn is_speaking(&self) -> bool {
        self.voice().is_speaking()
    }

    /// Obeys an order to go quiet as soon as it is heard, because the voice can keep an utterance from
    /// ever ending. The same words are heard again as part of the finished utterance.
    pub fn hear_over_voice(self: &Arc<Self>, transcript: &str) {
        let (active, muted) = {
            let session = &self.state().session;
            (session.is_active(), session.is_muted())
        };
        if !active {
            return;
        }
        if muted {
            if self.command_over_background(transcript) == Some(Command::Mute(false)) {
                self.set_muted(false);
            }
            return;
        }
        let told_to_stop = {
            let background = self.background.lock().unwrap();
            command::words(transcript).iter().any(|word| word == "stop")
                && !background.includes("stop")
        };
        if told_to_stop {
            self.stop();
            return;
        }
        match self.command_over_background(transcript) {
            Some(Command::Sleep) => self.set_active(false),
            Some(Command::Mute(true)) => self.set_muted(true),
            Some(Command::Place) => self.stop_with_yelp(),
            _ => {}
        }
    }

    /// `computer_said` is what the computer was playing in the meantime, which the microphone may have
    /// picked up.
    pub fn hear(self: &Arc<Self>, transcript: &str, computer_said: &str, started: Instant) {
        let Some(mut transcript) = transcript::clean(transcript) else {
            return;
        };
        let over_voice = self
            .voice()
            .last_heard()
            .is_some_and(|heard| heard + ECHO_TAIL >= started);
        self.background.lock().unwrap().set_computer(computer_said);
        if over_voice || !computer_said.is_empty() {
            match self.interpret_over_background(transcript, over_voice) {
                Some(meant) => transcript = meant,
                None => return,
            }
        }

        let action = self.update(|state| {
            let action = state.session.hear(&transcript);
            // What is said while asleep or muted is not shown here.
            state.last_heard = if state.session.is_attentive() {
                transcript.clone()
            } else {
                String::new()
            };
            action
        });
        match action {
            Some(Action::Ask(question)) => {
                self.ask(question.clone());
                // Added only now, so that the question is not also in the transcript sent with it.
                self.write_down(question);
            }
            Some(Action::WriteDown(text)) => self.write_down(text),
            Some(Action::Reset) => self.reset(),
            Some(Action::Stop) => self.stop(),
            Some(Action::StopWithYelp) => {
                let last_yelp = *self.last_yelp.lock().unwrap();
                // Already obeyed if it was heard over the voice, before the utterance ended.
                if last_yelp.is_none_or(|yelped| yelped < started) {
                    self.stop_with_yelp();
                }
            }
            Some(Action::IncludeChat(on)) => {
                self.update(|state| state.settings.include_chat(on));
            }
            Some(Action::SetSeriousness(level)) => {
                self.update(|state| state.settings.seriousness = level);
            }
            Some(Action::Transcribe(on)) => self.computer.captions().enabled = on,
            Some(Action::Watch(on)) => self.screen.recording().enabled = on,
            Some(Action::Focus(on)) => self.focus.set(on),
            Some(Action::ClearTranscript) => self.computer.captions().lines.clear(),
            Some(Action::Sleep) => self.fall_asleep(),
            Some(Action::Wake) => self.announce(&self.waking_up),
            Some(Action::Mute(_)) | None => {}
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

    /// An answer in progress goes on.
    pub fn set_muted(&self, muted: bool) {
        self.update(|state| {
            state.session.set_muted(muted);
            state.last_heard.clear();
        });
    }

    pub fn reset(&self) {
        self.update(|state| state.conversation.reset());
        self.stop();
    }

    /// Abandons any answer in progress and goes quiet immediately.
    pub fn stop(&self) {
        self.begin_turn();
        self.update(|state| {
            state.conversation.stop_answering();
            state.latest_question = None;
        });
        self.cancel_running();
    }

    fn stop_with_yelp(&self) {
        self.stop();
        self.yelp.play();
        *self.last_yelp.lock().unwrap() = Some(Instant::now());
    }

    /// Adds what the user said to the transcript of computer audio, unless they turned that off.
    fn write_down(&self, said: String) {
        let listen = self.state().settings.caption_listen;
        if listen {
            self.computer.captions().push_user(said);
        }
    }

    /// What the user meant while something else was audible, or nothing if the microphone only picked that
    /// up, or a passing remark to the voice such as "right".
    fn interpret_over_background(&self, transcript: String, over_voice: bool) -> Option<String> {
        const MIN_WORDS: usize = 3;
        if let Some(command) = self.command_over_background(&transcript) {
            return Some(command.phrase().into_owned());
        }
        let is_echo = self.background.lock().unwrap().is_echo(&transcript);
        let is_remark = over_voice && command::words(&transcript).len() < MIN_WORDS;
        (!is_echo && !is_remark).then_some(transcript)
    }

    /// Finds a command that is said alone, or right after words from the background.
    fn command_over_background(&self, transcript: &str) -> Option<Command> {
        let (before, command) = command::parse_ending(transcript)?;
        let background = self.background.lock().unwrap();
        let is_background = background.is_echo(&command.phrase());
        let is_alone = before.is_empty() || background.is_echo(&before);
        (is_alone && !is_background).then_some(command)
    }

    fn ask(self: &Arc<Self>, question: String) {
        if self.add_to_running(&question) {
            return;
        }
        let continued = self.withdraw_unheard();
        // Ends an answer that the user talked over.
        self.cancel_running();
        let turn = self.begin_turn();

        let question = match continued {
            Some(beginning) => format!("{beginning} {question}"),
            None => question,
        };
        let (captions, pictures, chat_messages) = {
            let settings = &self.state().settings;
            (
                settings.included_captions(),
                settings.screen_pictures,
                settings.chat_messages,
            )
        };
        let live_chat = self.chat.log().context(chat_messages);
        let screen = self.screen.recording().pick(pictures);
        let computer_audio = self.computer.context(captions);
        let additions = Arc::new(Additions::default());
        let (id, request, voice) = self.update(|state| {
            state.conversation.stop_answering();
            let conversation = state.conversation.context();
            let provider = state.settings.provider;
            let choice = state.settings.choice().clone();
            let answered_by = format!("{} ({})", provider.label(), choice.model);
            let id = state.conversation.begin(question.clone(), answered_by);
            state.latest_question = Some(Question {
                id,
                additions: Arc::clone(&additions),
            });
            let request = Request {
                question,
                conversation,
                computer_audio,
                live_chat,
                seriousness: state.settings.seriousness,
                screen,
                control: state.control,
                full_access: state.settings.full_access,
                provider,
                choice,
            };
            (id, request, state.settings.voice.clone())
        });

        let cancellation = Arc::new(Cancellation::default());
        self.running
            .lock()
            .unwrap()
            .push(Arc::downgrade(&cancellation));

        let assistant = Arc::clone(self);
        thread::spawn(move || {
            let request = request.with_closeups();
            let mut sentences = Sentences::default();
            let result = ai::ask(&request, &cancellation, &additions, |update| {
                let text = match update {
                    Update::Text(text) => text,
                    Update::Step(step) => {
                        assistant.update(|state| state.conversation.add_step(id, step));
                        return;
                    }
                };
                assistant.update(|state| state.conversation.append(id, text));
                for sentence in sentences.push(text) {
                    assistant.say(turn, &voice, sentence);
                }
            });
            if let (Ok(()), Some(rest)) = (&result, sentences.finish()) {
                assistant.say(turn, &voice, rest);
            }
            assistant.update(|state| state.conversation.finish(id, result));
        });
    }

    /// Lets the AI go on with what it is working on, so that nothing it has found is lost.
    fn add_to_running(&self, text: &str) -> bool {
        let (id, additions) = {
            let state = self.state();
            let Some(latest) = &state.latest_question else {
                return false;
            };
            if !state.conversation.is_working_on(latest.id) {
                return false;
            }
            (latest.id, Arc::clone(&latest.additions))
        };
        let is_added = additions.add(text);
        if is_added {
            self.update(|state| state.conversation.add_to_question(id, text));
        }
        is_added
    }

    /// Takes back the latest question if its answer has not been heard yet: the user paused and then
    /// went on, so both parts belong together.
    fn withdraw_unheard(&self) -> Option<String> {
        let has_started = self.voice().has_started();
        self.update(|state| {
            let will_be_heard = matches!(state.voice, voice::Status::Ready);
            if has_started || !(will_be_heard || state.conversation.is_answering()) {
                return None;
            }
            state
                .conversation
                .withdraw(state.latest_question.as_ref()?.id)
        })
    }

    fn cancel_running(&self) {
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
        let turn = self.begin_turn();
        self.say(turn, &voice, phrase.to_owned());
    }

    fn begin_turn(&self) -> Turn {
        self.background.lock().unwrap().begin();
        self.voice().interrupt()
    }

    fn say(&self, turn: Turn, voice: &str, text: String) {
        self.background.lock().unwrap().push(&text);
        self.voice().say(turn, voice.to_owned(), text);
    }

    fn voice(&self) -> &Voice {
        self.voice.get().expect("set by new")
    }

    fn update<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        let result = change(&mut self.state());
        self.ui.request_repaint();
        result
    }
}
