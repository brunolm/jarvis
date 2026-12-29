use std::collections::VecDeque;

/// Holds sentences back until they can be played without running out of audio halfway.
#[derive(Default)]
pub struct SentenceBuffer {
    sentences: VecDeque<Sentence>,
}

struct Sentence {
    samples: Vec<f32>,
    /// How many samples are probably still to come.
    expected: usize,
    is_complete: bool,
    is_playing: bool,
}

impl SentenceBuffer {
    /// `expected` is roughly how many samples the sentence will have.
    pub fn begin(&mut self, expected: usize) {
        self.complete();
        self.sentences.push_back(Sentence {
            samples: Vec::new(),
            expected,
            is_complete: false,
            is_playing: false,
        });
    }

    pub fn push(&mut self, samples: &[f32]) {
        if let Some(sentence) = self.sentences.back_mut() {
            sentence.samples.extend_from_slice(samples);
            sentence.expected = sentence.expected.saturating_sub(samples.len());
        }
    }

    /// Ends the latest sentence.
    pub fn complete(&mut self) {
        if let Some(sentence) = self.sentences.back_mut() {
            sentence.is_complete = true;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sentences
            .iter()
            .all(|sentence| sentence.samples.is_empty())
    }

    /// Call when everything taken so far has been played, to build up a reserve again.
    pub fn ran_out(&mut self) {
        if let Some(sentence) = self.sentences.front_mut() {
            sentence.is_playing = false;
        }
    }

    /// Takes the audio that can be played now. `lead` is how many times faster audio is made than played.
    pub fn take(&mut self, lead: f32) -> Vec<f32> {
        let mut taken = Vec::new();
        while let Some(sentence) = self.sentences.front_mut() {
            let total = sentence.samples.len() + sentence.expected;
            let reserve = total as f32 * (1.0 - lead).max(0.0);
            sentence.is_playing |= sentence.is_complete
                || !sentence.samples.is_empty() && sentence.samples.len() as f32 >= reserve;
            if !sentence.is_playing {
                break;
            }
            taken.append(&mut sentence.samples);
            if !sentence.is_complete {
                break;
            }
            self.sentences.pop_front();
        }
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a sentence made in chunks and returns when it starts and how often it is interrupted.
    fn play(length: usize, expected: usize, lead: f32) -> (usize, usize) {
        const CHUNK: usize = 50;
        let mut buffer = SentenceBuffer::default();
        buffer.begin(expected);
        let (mut made, mut ready, mut played) = (0.0, 0, 0);
        let (mut start, mut gaps, mut silent) = (None, 0, true);
        for time in 0.. {
            let chunks = made as usize / CHUNK;
            made = (made + lead).min(length as f32);
            for _ in chunks..made as usize / CHUNK {
                buffer.push(&[0.0; CHUNK]);
            }
            if made as usize == length {
                buffer.complete();
            }
            ready += buffer.take(lead).len();
            if ready > 0 {
                start.get_or_insert(time);
                gaps += usize::from(silent);
                ready -= 1;
                played += 1;
                silent = false;
            } else if !silent {
                buffer.ran_out();
                silent = true;
            }
            if played == length {
                return (start.unwrap(), gaps - 1);
            }
        }
        unreachable!()
    }

    #[test]
    fn starts_right_away_when_audio_is_made_fast_enough() {
        assert_eq!(play(1000, 1000, 1.3), (38, 0));
    }

    #[test]
    fn waits_just_long_enough_to_play_without_gaps() {
        for lead in [0.5, 0.7, 0.9] {
            let (start, gaps) = play(1000, 1100, lead);
            assert_eq!(gaps, 0, "{lead}");
            let ideal = 1000.0 / lead - 1000.0;
            assert!(
                (start as f32) < ideal + 260.0,
                "{lead}: {start} instead of {ideal}"
            );
        }
    }

    #[test]
    fn a_complete_sentence_is_played_with_the_next_one() {
        let mut buffer = SentenceBuffer::default();
        buffer.begin(100);
        buffer.push(&[0.1; 10]);
        assert!(buffer.take(0.5).is_empty());
        buffer.begin(100);
        buffer.push(&[0.2; 60]);
        assert_eq!(buffer.take(0.5).len(), 70);
        assert!(buffer.is_empty());
    }
}
