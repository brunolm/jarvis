/// Too short a piece sounds clipped, and this also keeps "Dr. " from ending a sentence.
const MIN_LENGTH: usize = 12;

/// Cuts streamed text into sentences so that speaking can start before the answer is complete.
#[derive(Default)]
pub struct Sentences {
    pending: String,
}

impl Sentences {
    /// Adds text and returns the sentences it completed.
    pub fn push(&mut self, text: &str) -> Vec<String> {
        self.pending.push_str(text);
        let mut complete = Vec::new();
        while let Some(end) = sentence_end(&self.pending) {
            let rest = self.pending.split_off(end);
            complete.push(std::mem::replace(&mut self.pending, rest).trim().to_owned());
        }
        complete
    }

    /// Returns whatever is left once the answer has ended.
    pub fn finish(self) -> Option<String> {
        let rest = self.pending.trim();
        (!rest.is_empty()).then(|| rest.to_owned())
    }
}

/// A sentence ends only once whitespace follows it, which keeps "3.5" and a half-received "..." whole.
fn sentence_end(text: &str) -> Option<usize> {
    let mut previous = ' ';
    for (index, current) in text.char_indices() {
        if current.is_whitespace() && matches!(previous, '.' | '!' | '?') && index >= MIN_LENGTH {
            return Some(index);
        }
        previous = current;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_streamed_answer() {
        let mut sentences = Sentences::default();
        assert!(sentences.push("It costs about 3.").is_empty());
        assert!(sentences.push("5 dollars.").is_empty());
        assert_eq!(
            sentences.push(" Dr. Smith agrees"),
            ["It costs about 3.5 dollars."]
        );
        assert_eq!(sentences.finish().as_deref(), Some("Dr. Smith agrees"));
    }

    #[test]
    fn has_nothing_left_after_an_empty_answer() {
        assert_eq!(Sentences::default().finish(), None);
    }
}
