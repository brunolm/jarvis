use std::collections::HashSet;

use crate::command::words;

/// What the microphone may pick up besides the user: what the voice has said lately, and what the
/// computer was playing.
#[derive(Default)]
pub struct Background {
    current: Vec<String>,
    previous: Vec<String>,
    computer: Vec<String>,
}

impl Background {
    pub fn begin(&mut self) {
        self.previous = std::mem::take(&mut self.current);
    }

    pub fn push(&mut self, text: &str) {
        self.current.extend(words(text));
    }

    /// Sets the words that were playing while the microphone heard what is about to be checked.
    pub fn set_computer(&mut self, text: &str) {
        self.computer = words(text);
    }

    /// Whether the voice itself has just used this word.
    pub fn includes(&self, word: &str) -> bool {
        self.current.iter().any(|spoken| spoken == word)
    }

    /// Whether a transcript is the background being heard, perhaps with some words misheard.
    ///
    /// Pairs of words tell this apart from an unrelated sentence, which shares many single words with
    /// any answer but hardly any pairs.
    pub fn is_echo(&self, transcript: &str) -> bool {
        const MIN_SHARED_PAIRS: f32 = 0.25;
        let heard = words(transcript);
        if let [word] = heard.as_slice() {
            return self.includes(word) || self.computer.contains(word);
        }
        let spoken: HashSet<_> = [&self.current, &self.previous, &self.computer]
            .into_iter()
            .flat_map(|source| pairs(source))
            .collect();
        let shared = pairs(&heard).filter(|pair| spoken.contains(pair)).count();
        shared as f32 >= heard.len().saturating_sub(1) as f32 * MIN_SHARED_PAIRS && shared > 0
    }
}

fn pairs(words: &[String]) -> impl Iterator<Item = (&str, &str)> {
    words
        .windows(2)
        .map(|pair| (pair[0].as_str(), pair[1].as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spoken(text: &str) -> Background {
        let mut spoken = Background::default();
        spoken.begin();
        spoken.push(text);
        spoken
    }

    #[test]
    fn recognizes_its_own_voice_despite_misheard_words() {
        let mut background =
            spoken("The capital of Australia is Canberra, not Sydney as many expect.");
        assert!(background.is_echo("the capital of Australia is Canberra not sidney as many"));
        assert!(background.is_echo("Capitol of Australia is Canberra"));
        assert!(background.is_echo("Canberra."));

        background.begin();
        background.push("I'm listening.");
        assert!(background.is_echo("not Sydney as many expect"));
    }

    #[test]
    fn recognizes_what_the_computer_plays() {
        let mut background = Background::default();
        background.set_computer("Today we are looking at the new graphics card from Nvidia.");
        assert!(background.is_echo("we're looking at the new graphics card"));
        assert!(!background.is_echo("How much does that one cost?"));

        background.set_computer("");
        assert!(!background.is_echo("we're looking at the new graphics card"));
    }

    #[test]
    fn somebody_else_talking_is_not_an_echo() {
        let background = spoken("The capital of Australia is Canberra, not Sydney as many expect.");
        assert!(!background.is_echo("And what is the population of New Zealand?"));
        assert!(!background.is_echo("Stop"));
        assert!(!Background::default().is_echo("Hello there"));
    }
}
