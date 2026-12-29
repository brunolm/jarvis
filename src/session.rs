use crate::command::{self, Command};

#[derive(Debug, PartialEq)]
pub enum Action {
    Ask(String),
    /// Said while asleep: only for the transcript, and never answered.
    WriteDown(String),
    Reset,
    Stop,
    StopWithYelp,
    Sleep,
    Wake,
    Mute(bool),
    Transcribe(bool),
    ClearTranscript,
    Watch(bool),
    Focus(bool),
    IncludeChat(bool),
    SetSeriousness(u8),
}

/// Decides what each utterance means given whether the assistant is awake and the user is muted.
pub struct Session {
    active: bool,
    /// Only ever set while awake.
    muted: bool,
}

impl Session {
    /// Starts asleep, because everything said while awake is sent to an AI provider.
    pub fn new() -> Self {
        Self {
            active: false,
            muted: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        self.muted = false;
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    /// Ignores the user until unmuted, without ending an answer as sleeping does.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted && self.active;
    }

    /// Whether what the user says gets a response.
    pub fn is_attentive(&self) -> bool {
        self.active && !self.muted
    }

    /// Returns what the app should do about this utterance, if anything.
    pub fn hear(&mut self, transcript: &str) -> Option<Action> {
        let command = command::parse(transcript);
        if !self.active {
            return match command {
                Some(Command::Wake) => {
                    self.active = true;
                    Some(Action::Wake)
                }
                Some(Command::Focus(on)) => Some(Action::Focus(on)),
                Some(_) => None,
                None => Some(Action::WriteDown(transcript.to_owned())),
            };
        }
        if self.muted && command != Some(Command::Mute(false)) {
            return None;
        }
        match command {
            Some(Command::Mute(on)) => {
                self.muted = on;
                Some(Action::Mute(on))
            }
            Some(Command::Sleep) => {
                self.active = false;
                Some(Action::Sleep)
            }
            Some(Command::Reset) => Some(Action::Reset),
            Some(Command::Stop) => Some(Action::Stop),
            Some(Command::Place) => Some(Action::StopWithYelp),
            Some(Command::IncludeChat(on)) => Some(Action::IncludeChat(on)),
            Some(Command::Seriousness(level)) => Some(Action::SetSeriousness(level)),
            Some(Command::Transcribe(on)) => Some(Action::Transcribe(on)),
            Some(Command::Watch(on)) => Some(Action::Watch(on)),
            Some(Command::Focus(on)) => Some(Action::Focus(on)),
            Some(Command::ClearTranscript) => Some(Action::ClearTranscript),
            Some(Command::Wake) => None,
            None => Some(Action::Ask(transcript.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asleep_it_answers_nothing() {
        let mut session = Session::new();
        for said in ["What day is it?", "When should I wake up?"] {
            assert_eq!(session.hear(said), Some(Action::WriteDown(said.into())));
        }
        assert_eq!(session.hear("Reset"), None);
        assert_eq!(session.hear("Focus."), Some(Action::Focus(true)));
        assert_eq!(session.hear("Unfocus."), Some(Action::Focus(false)));
        assert!(!session.is_active());

        assert_eq!(session.hear("Wake up."), Some(Action::Wake));
        assert!(session.is_active());
    }

    #[test]
    fn awake_it_answers_everything_until_told_to_sleep() {
        let mut session = Session::new();
        session.set_active(true);
        for said in ["What day is it?", "Tell me more.", "And tomorrow?"] {
            assert_eq!(session.hear(said), Some(Action::Ask(said.into())));
        }
        assert_eq!(session.hear("Wake up"), None);
        assert_eq!(session.hear("Focus"), Some(Action::Focus(true)));
        assert_eq!(session.hear("Stop"), Some(Action::Stop));
        assert_eq!(session.hear("Claude, place"), Some(Action::StopWithYelp));
        assert_eq!(session.hear("Chat off"), Some(Action::IncludeChat(false)));
        assert_eq!(
            session.hear("Seriousness 50%"),
            Some(Action::SetSeriousness(50))
        );
        assert_eq!(session.hear("Reset"), Some(Action::Reset));

        assert_eq!(session.hear("Sleep."), Some(Action::Sleep));
        assert_eq!(
            session.hear("Tell me more."),
            Some(Action::WriteDown("Tell me more.".into()))
        );
    }

    #[test]
    fn muted_it_only_obeys_unmute() {
        let mut session = Session::new();
        assert_eq!(session.hear("Mute"), None);
        session.set_active(true);
        assert_eq!(session.hear("Mute."), Some(Action::Mute(true)));
        for said in ["What day is it?", "Stop", "Sleep", "Reset", "Focus"] {
            assert_eq!(session.hear(said), None, "{said}");
        }
        assert!(session.is_active() && !session.is_attentive());

        assert_eq!(session.hear("Unmute."), Some(Action::Mute(false)));
        assert!(session.is_attentive());
    }

    #[test]
    fn waking_up_never_starts_muted() {
        let mut session = Session::new();
        session.set_muted(true);
        assert!(!session.is_muted());
        session.set_active(true);
        session.set_muted(true);
        session.set_active(false);
        session.set_active(true);
        assert!(session.is_attentive());
    }
}
