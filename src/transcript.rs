use crate::command::words;

/// Removes descriptions of sounds, such as "[BLANK_AUDIO]" and "(typing)", from what Whisper wrote.
/// Returns nothing when no words worth answering are left.
pub fn clean(transcript: &str) -> Option<String> {
    const NOT_WORTH_ANSWERING: [&str; 13] = [
        "ah", "eh", "er", "erm", "hm", "hmm", "huh", "mhm", "mm", "oh", "uh", "um", "you",
    ];
    let mut depth = 0_usize;
    let mut spoken = String::new();
    for character in transcript.chars() {
        match character {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            '♪' | '*' => {}
            _ if depth == 0 => spoken.push(character),
            _ => {}
        }
    }
    let meaningful = words(&spoken)
        .iter()
        .any(|word| !NOT_WORTH_ANSWERING.contains(&word.as_str()));
    meaningful.then(|| spoken.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_what_is_not_speech() {
        for noise in [
            "[BLANK_AUDIO]",
            "(water running)",
            "...",
            "",
            "Um, hmm.",
            "you",
        ] {
            assert_eq!(clean(noise), None, "{noise}");
        }
    }

    #[test]
    fn keeps_what_was_said() {
        assert_eq!(
            clean("[typing] Um, what day is it?  "),
            Some("Um, what day is it?".into())
        );
        assert_eq!(clean("Sleep."), Some("Sleep.".into()));
    }
}
