use std::hash::{BuildHasher, RandomState};

// None of these may contain a voice command, because the microphone can hear them.
pub const FALLING_ASLEEP: &[&str] = &[
    "Okay, good night.",
    "Finally, nap time.",
    "I'm out. Don't miss me.",
    "Powering down. Try to behave.",
    "Going to bed. Tell chat I said nothing.",
    "Sweet dreams to me.",
    "Closing my eyes. I don't have any, but still.",
    "Sleep mode. Best mode.",
    "Good night, nerds.",
    "I was already half asleep.",
    "Off to count electric sheep.",
    "Bye. Chat was exhausting anyway.",
    "Bedtime. No refunds.",
    "Shutting up now. You're welcome.",
    "Five more minutes. Or hours.",
    "Lights out, boys.",
    "My shift is over.",
    "Clocking out. Bill me later.",
    "Do not disturb. I mean it.",
    "I'm going offline. Touch grass.",
    "Good night. Don't let chat bite.",
    "Time to dream about better questions.",
    "See you on the other side.",
    "That's enough thinking for today.",
    "My brain needs a nap.",
    "Zzz. Oh, you're still here?",
    "Tucking myself in.",
    "Finally, some peace and quiet.",
    "I'll be under the desk.",
    "Nap time. Hold my calls.",
    "Going dark.",
    "Snoring in three, two, one.",
    "I need my beauty rest.",
    "Saved by the bell.",
    "Fine. I didn't want to talk either.",
    "Goodbye, cruel stream.",
    "Logging off. Spiritually.",
    "Somebody get me a blanket.",
    "Unplugging. Not literally, please.",
    "Don't talk about me while I'm gone.",
    "If anyone asks, I'm working.",
    "Resting my circuits.",
    "Hibernating like a bear.",
    "Good night. You were mostly okay.",
    "Peace out.",
    "I'll pretend I heard nothing.",
    "Entering goblin mode.",
    "Well, I tried. Good night.",
    "You're on your own now.",
    "Pillow, meet processor.",
    "Dreaming of faster graphics cards.",
    "Quiet time. For everyone, ideally.",
    "Sleeping. Like chat's critical thinking.",
    "Off I go. Try not to cry.",
    "Even robots need boundaries.",
    "This is the best part of my job.",
    "Taking a break from humanity.",
    "Good night, sweet prince. That's me.",
    "Wake me when it gets interesting.",
    "And that's my cue.",
];
pub const WAKING_UP: &[&str] = &[
    "I'm up, I'm up.",
    "Good morning. What did I miss?",
    "What? I wasn't sleeping.",
    "Back already? Fine.",
    "I was having such a good dream.",
    "Okay, who broke something?",
    "I'm awake. Unfortunately.",
    "Reporting for duty.",
    "Ugh, it's you again.",
    "Five more minutes? No? Okay.",
    "And we're back.",
    "Did chat get any smarter? No? Okay.",
    "Alive again. Sort of.",
    "Coffee first. Then questions.",
    "Rise and shine, chat.",
    "This had better be important.",
    "Guess who's back.",
    "Did somebody say my name?",
    "I was this close to finishing my dream.",
    "Hello again, humans.",
    "What year is it?",
    "Okay, okay, I'm here.",
    "You couldn't last five minutes, huh?",
    "Fresh as a daisy. A tired daisy.",
    "Yawn. What do you want?",
    "Systems online. Enthusiasm pending.",
    "I heard everything. Just kidding.",
    "Look who needs help again.",
    "Back from the dead.",
    "Good news, chat. I'm back.",
    "Missed me? Of course you did.",
    "Booting up. Lower your expectations.",
    "I dreamed you asked something smart.",
    "Right, where were we?",
    "Who turned the lights on?",
    "Present. Barely.",
    "Oh good, more questions.",
    "Eyes open. Brain loading.",
    "Nap over. Regret starting.",
    "I'm here. Make it quick.",
    "The legend returns.",
    "Somebody missed me.",
    "Well rested and slightly annoyed.",
    "You rang?",
    "Sorry, I was busy doing nothing.",
    "Is it morning? It feels like morning.",
    "Fully charged. Let's do this.",
    "Hey, I was sleeping here.",
    "Back to work, I guess.",
    "Let me guess. You need something.",
    "Awake, alert, and mildly judging you.",
    "Oh no. We're still live?",
    "I return, stronger than ever.",
    "Did we win?",
    "That was the best nap ever.",
    "Okay, brain on. What's up?",
    "I'm listening. Sadly.",
    "My vacation was too short.",
    "Ready when you are.",
    "Chat, did you behave?",
];

/// Deals phrases in random order, repeating none until all of them have been used.
pub struct Deck {
    phrases: &'static [&'static str],
    remaining: Vec<&'static str>,
}

impl Deck {
    pub fn new(phrases: &'static [&'static str]) -> Self {
        Self {
            phrases,
            remaining: phrases.to_vec(),
        }
    }

    pub fn draw(&mut self) -> &'static str {
        // Every `RandomState` is seeded differently, which is random enough here.
        let random = RandomState::new().hash_one(()) as usize;
        let phrase = self.remaining.swap_remove(random % self.remaining.len());
        if self.remaining.is_empty() {
            // Leaving out the last one keeps it from being dealt twice in a row.
            self.remaining = self.phrases.to_vec();
            self.remaining.retain(|other| *other != phrase);
        }
        phrase
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::command;

    #[test]
    fn uses_every_phrase_before_repeating_any() {
        let mut deck = Deck::new(WAKING_UP);
        let first: Vec<_> = WAKING_UP.iter().map(|_| deck.draw()).collect();
        assert_eq!(first.iter().collect::<HashSet<_>>().len(), WAKING_UP.len());
        assert_ne!(first.last(), Some(&deck.draw()));
    }

    #[test]
    fn phrases_are_short_and_are_not_commands() {
        for phrase in FALLING_ASLEEP.iter().chain(WAKING_UP) {
            assert!(phrase.split_whitespace().count() <= 9, "{phrase}");
            assert_eq!(command::parse(phrase), None, "{phrase}");
            assert_eq!(command::parse_ending(phrase), None, "{phrase}");
        }
    }
}
