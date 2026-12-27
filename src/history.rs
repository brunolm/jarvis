/// The most recent samples of a stream, addressed by their position since the stream began.
pub struct History {
    samples: Vec<f32>,
    start: usize,
    capacity: usize,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: Vec::new(),
            start: 0,
            capacity,
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.samples.extend_from_slice(samples);
        // Trimming only at twice the capacity keeps the shifting cost negligible.
        if self.samples.len() >= self.capacity * 2 {
            let excess = self.samples.len() - self.capacity;
            self.samples.drain(..excess);
            self.start += excess;
        }
    }

    /// Total number of samples ever pushed.
    pub fn end(&self) -> usize {
        self.start + self.samples.len()
    }

    /// Samples from `from` to `to`, widened by `margin` on both sides as far as audio is available.
    pub fn around(&self, from: usize, to: usize, margin: usize) -> &[f32] {
        let to = (to + margin).clamp(self.start, self.end());
        let from = from.saturating_sub(margin).clamp(self.start, to);
        &self.samples[from - self.start..to - self.start]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widens_within_available_audio() {
        let mut history = History::new(100);
        history.push(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(history.around(2, 4, 1), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(history.around(1, 5, 10), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    }

    #[test]
    fn positions_survive_trimming() {
        let mut history = History::new(4);
        for sample in 0..21u8 {
            history.push(&[f32::from(sample)]);
        }
        assert_eq!(history.end(), 21);
        assert_eq!(history.around(18, 20, 0), [18.0, 19.0]);
        assert!(history.around(0, 2, 0).is_empty());
    }
}
