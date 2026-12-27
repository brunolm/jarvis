use crate::percent;

#[derive(Debug, PartialEq)]
pub enum Command {
    Ask(String),
    /// "Hey Claude" with nothing after it: the question is expected in the next utterance.
    Address,
    Sleep,
    Wake,
    Reset,
    Stop(Stop),
    IncludeChat(bool),
    Seriousness(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    Quietly,
    WithYelp,
}

/// Finds a spoken command in a transcript. Every other command must be the entire utterance, so that
/// "Hey Claude, why do cats sleep so much?" stays a question.
pub fn parse(transcript: &str) -> Option<Command> {
    let original: Vec<&str> = transcript.split_whitespace().collect();
    let words: Vec<String> = original.iter().map(|word| normalize(word)).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();

    if let Some(command) = parse_control(&words) {
        return Some(command);
    }

    let greeting = words
        .windows(2)
        .position(|pair| is_hey(pair[0]) && is_name(pair[1]))?;
    let question = original[greeting + 2..].join(" ");
    if !question.contains(char::is_alphanumeric) {
        return Some(Command::Address);
    }
    Some(Command::Ask(question))
}

/// Finds an order to stop anywhere in the transcript, for when Jarvis's own voice surrounds it.
pub fn find_stop(transcript: &str) -> Option<Stop> {
    let words: Vec<String> = transcript.split_whitespace().map(normalize).collect();
    words
        .windows(2)
        .filter(|pair| is_name(&pair[0]))
        .find_map(|pair| parse_stop(&pair[1]))
}

fn parse_control(words: &[&str]) -> Option<Command> {
    let words = match words {
        [first, rest @ ..] if is_hey(first) => rest,
        _ => words,
    };
    let [name, action @ ..] = words else {
        return None;
    };
    if !is_name(name) {
        return None;
    }
    if let [word] = action
        && let Some(stop) = parse_stop(word)
    {
        return Some(Command::Stop(stop));
    }
    match action {
        ["sleep" | "sleeve"] | ["go", "to", "sleep"] => Some(Command::Sleep),
        ["wake", "up"] | ["wakeup"] => Some(Command::Wake),
        ["reset"] | ["reset", "conversation"] | ["reset", "the", "conversation"] => {
            Some(Command::Reset)
        }
        ["chat", "on"] | ["turn", "chat", "on"] | ["turn", "on", "chat"] => {
            Some(Command::IncludeChat(true))
        }
        // "of" is a common mishearing of "off".
        ["chat", "off" | "of"] | ["turn", "chat", "off" | "of"] | ["turn", "off", "chat"] => {
            Some(Command::IncludeChat(false))
        }
        ["set", rest @ ..] => parse_seriousness(rest),
        _ => parse_seriousness(action),
    }
}

fn parse_seriousness(words: &[&str]) -> Option<Command> {
    let words = match words {
        ["seriousness" | "serious", "level", "to", rest @ ..]
        | ["seriousness" | "serious", "level" | "to", rest @ ..]
        | ["seriousness" | "serious", rest @ ..] => rest,
        _ => return None,
    };
    percent::parse(words).map(Command::Seriousness)
}

fn normalize(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn parse_stop(word: &str) -> Option<Stop> {
    match word {
        "stop" => Some(Stop::Quietly),
        // "place" is also heard as "please" or "pause".
        "place" | "please" | "pause" => Some(Stop::WithYelp),
        _ => None,
    }
}

fn is_hey(word: &str) -> bool {
    matches!(word, "hey" | "hay")
}

/// Accepts "Claude" and "Jarvis", and what speech recognition makes of them through a distant or noisy microphone.
/// Callers only check it next to a command word, where the real words are implausible.
fn is_name(word: &str) -> bool {
    const HEARD_AS: [&str; 18] = [
        "claude", "claud", "clawd", "clawed", "claw", "clod", "clog", "clot", "cloth", "cloud",
        "jarvis", "javis", "jervis", "kwa", "plaud", "qua", "quad", "quoth",
    ];
    HEARD_AS.contains(&word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(question: &str) -> Option<Command> {
        Some(Command::Ask(question.into()))
    }

    #[test]
    fn extracts_the_question_with_its_original_text() {
        assert_eq!(
            parse("Hey Claude, what day is today?"),
            ask("what day is today?")
        );
        assert_eq!(parse("hey cloud who is Ada?"), ask("who is Ada?"));
        assert_eq!(parse("Hey Jarvis, who is Ada?"), ask("who is Ada?"));
        assert_eq!(parse("Um, hey Claude. What's 2+2?"), ask("What's 2+2?"));
    }

    #[test]
    fn greeting_alone_waits_for_the_question() {
        assert_eq!(parse("Hey Claude."), Some(Command::Address));
        assert_eq!(parse("Hey, Claude ..."), Some(Command::Address));
    }

    #[test]
    fn recognizes_sleep_and_wake() {
        assert_eq!(parse("Claude Sleep."), Some(Command::Sleep));
        assert_eq!(parse("Hey Claude, go to sleep"), Some(Command::Sleep));
        assert_eq!(parse("Claude, wake up!"), Some(Command::Wake));
        assert_eq!(parse("Claude wake-up"), Some(Command::Wake));
        assert_eq!(parse("Cloth. Sleeve."), Some(Command::Sleep));
        assert_eq!(parse("Jarvis, sleep."), Some(Command::Sleep));
        assert_eq!(parse("Jarvis, wake up."), Some(Command::Wake));
    }

    #[test]
    fn recognizes_reset() {
        assert_eq!(parse("Claude, reset."), Some(Command::Reset));
        assert_eq!(
            parse("Hey Claude, reset the conversation"),
            Some(Command::Reset)
        );
        assert_eq!(
            parse("Hey Claude, reset my router how?"),
            ask("reset my router how?")
        );
    }

    #[test]
    fn recognizes_stop() {
        assert_eq!(parse("Claude, stop!"), Some(Command::Stop(Stop::Quietly)));
        assert_eq!(parse("Jarvis place"), Some(Command::Stop(Stop::WithYelp)));
        assert_eq!(
            parse("Hey Claude, stop."),
            Some(Command::Stop(Stop::Quietly))
        );
        assert_eq!(
            parse("Hey Claude, stop signs are red, why?"),
            ask("stop signs are red, why?")
        );
    }

    #[test]
    fn finds_stop_within_other_speech() {
        assert_eq!(
            find_stop("and the capital is Claude, stop. Canberra"),
            Some(Stop::Quietly)
        );
        assert_eq!(find_stop("the capital Claude, place"), Some(Stop::WithYelp));
        assert_eq!(find_stop("Claude said the bus will stop"), None);
    }

    #[test]
    fn recognizes_settings() {
        assert_eq!(parse("Claude, chat on."), Some(Command::IncludeChat(true)));
        assert_eq!(parse("Jarvis chat off"), Some(Command::IncludeChat(false)));
        assert_eq!(
            parse("Claude, turn off chat."),
            Some(Command::IncludeChat(false))
        );
        assert_eq!(
            parse("Claude, seriousness 100%."),
            Some(Command::Seriousness(100))
        );
        assert_eq!(
            parse("Hey Jarvis, set seriousness to twenty-five percent"),
            Some(Command::Seriousness(25))
        );
        assert_eq!(
            parse("Hey Claude, seriousness is overrated"),
            ask("seriousness is overrated")
        );
        assert_eq!(
            parse("Hey Claude, chat on Twitch is wild"),
            ask("chat on Twitch is wild")
        );
    }

    #[test]
    fn questions_that_mention_sleep_or_waking_are_questions() {
        assert_eq!(
            parse("Hey Claude sleep is important, why?"),
            ask("sleep is important, why?")
        );
        assert_eq!(
            parse("Hey Claude, when should I wake up?"),
            ask("when should I wake up?")
        );
    }

    #[test]
    fn ignores_other_speech() {
        assert_eq!(
            parse("I was reading about cloud computing yesterday."),
            None
        );
        assert_eq!(parse("Claude is a nice name"), None);
        assert_eq!(parse("The cloth sleeve is torn"), None);
        assert_eq!(parse("hey"), None);
        assert_eq!(parse(""), None);
    }
}
