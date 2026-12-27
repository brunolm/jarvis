use std::time::{Duration, Instant};

use crate::command::{self, Command, Stop};

const QUESTION_WINDOW: Duration = Duration::from_secs(8);

#[derive(Debug, PartialEq)]
pub enum Action {
    Ask(String),
    Reset,
    Stop(Stop),
    Sleep,
    Wake,
    IncludeChat(bool),
    SetSeriousness(u8),
}

/// Decides what each utterance means given what was said before it.
pub struct Session {
    active: bool,
    question_deadline: Option<Instant>,
}

impl Session {
    pub fn new() -> Self {
        Self {
            active: true,
            question_deadline: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        self.question_deadline = None;
    }

    pub fn is_awaiting_question(&self, now: Instant) -> bool {
        self.question_deadline
            .is_some_and(|deadline| now <= deadline)
    }

    /// Returns what the app should do about this utterance, if anything.
    ///
    /// `started` and `ended` are when the speech itself happened, so a long question that began
    /// inside the window still counts.
    pub fn hear(&mut self, transcript: &str, started: Instant, ended: Instant) -> Option<Action> {
        let command = command::parse(transcript);

        if !self.active {
            if command != Some(Command::Wake) {
                return None;
            }
            self.set_active(true);
            return Some(Action::Wake);
        }

        let was_awaiting = self.is_awaiting_question(started);
        self.question_deadline = None;
        match command {
            Some(Command::Ask(question)) => Some(Action::Ask(question)),
            Some(Command::Address) => {
                self.question_deadline = Some(ended + QUESTION_WINDOW);
                None
            }
            Some(Command::Sleep) => {
                self.set_active(false);
                Some(Action::Sleep)
            }
            Some(Command::Reset) => Some(Action::Reset),
            Some(Command::IncludeChat(include)) => Some(Action::IncludeChat(include)),
            Some(Command::Seriousness(level)) => Some(Action::SetSeriousness(level)),
            Some(Command::Stop(stop)) => Some(Action::Stop(stop)),
            Some(Command::Wake) => None,
            None => was_awaiting.then(|| Action::Ask(transcript.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(session: &mut Session, transcript: &str, at: Instant) -> Option<Action> {
        session.hear(transcript, at, at + Duration::from_secs(1))
    }

    #[test]
    fn sleeping_ignores_everything_but_wake_up() {
        let now = Instant::now();
        let mut session = Session::new();

        assert_eq!(hear(&mut session, "Claude sleep", now), Some(Action::Sleep));
        assert!(!session.is_active());
        assert_eq!(hear(&mut session, "Hey Claude, what day is it?", now), None);
        assert_eq!(hear(&mut session, "Hey Claude", now), None);
        assert!(!session.is_active());

        assert_eq!(
            hear(&mut session, "Claude, wake up", now),
            Some(Action::Wake)
        );
        assert!(session.is_active());
        assert_eq!(
            hear(&mut session, "Hey Claude, what day is it?", now),
            Some(Action::Ask("what day is it?".into()))
        );
    }

    #[test]
    fn question_may_follow_the_greeting_after_a_pause() {
        let now = Instant::now();
        let mut session = Session::new();

        hear(&mut session, "Hey Claude", now);
        let question = hear(
            &mut session,
            "What day is it?",
            now + Duration::from_secs(5),
        );
        assert_eq!(question, Some(Action::Ask("What day is it?".into())));

        let chatter = hear(
            &mut session,
            "Dinner is ready",
            now + Duration::from_secs(6),
        );
        assert_eq!(chatter, None);
    }

    #[test]
    fn resets_only_while_active() {
        let now = Instant::now();
        let mut session = Session::new();

        assert_eq!(
            hear(&mut session, "Claude, reset", now),
            Some(Action::Reset)
        );
        session.set_active(false);
        assert_eq!(hear(&mut session, "Claude, reset", now), None);
    }

    #[test]
    fn greeting_expires() {
        let now = Instant::now();
        let mut session = Session::new();

        hear(&mut session, "Hey Claude", now);
        assert_eq!(
            hear(
                &mut session,
                "Dinner is ready",
                now + Duration::from_secs(30)
            ),
            None
        );
    }

    #[test]
    fn deactivating_cancels_a_pending_greeting() {
        let now = Instant::now();
        let mut session = Session::new();

        hear(&mut session, "Hey Claude", now);
        session.set_active(false);
        session.set_active(true);
        assert_eq!(
            hear(
                &mut session,
                "Dinner is ready",
                now + Duration::from_secs(2)
            ),
            None
        );
    }
}
