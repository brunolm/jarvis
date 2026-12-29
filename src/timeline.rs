use std::time::{Duration, Instant};

use crate::history::History;
use crate::speech::SAMPLE_RATE;

/// Recent audio that can be looked up by when it was heard. Stretches without any audio count as silence.
pub struct Timeline {
    history: History,
    origin: Instant,
}

impl Timeline {
    pub fn new(seconds: usize, now: Instant) -> Self {
        Self {
            history: History::new(seconds * SAMPLE_RATE as usize),
            origin: now,
        }
    }

    /// Adds audio that ended at `captured`, and returns it along with any silence before it.
    pub fn push(&mut self, samples: &[f32], captured: Instant) -> Vec<f32> {
        /// Audio arrives slightly irregularly, which must not be mistaken for silence.
        const TOLERANCE: usize = SAMPLE_RATE as usize / 5;
        const LONGEST_SILENCE: usize = SAMPLE_RATE as usize * 2;

        let end = self.history.end() + samples.len();
        let missing = self.position(captured).saturating_sub(end);
        let mut added = Vec::new();
        if missing > TOLERANCE {
            let silence = missing.min(LONGEST_SILENCE);
            // After a long gap, such as the computer sleeping, the rest is skipped instead of filled.
            self.origin += to_duration(missing - silence);
            added.resize(silence, 0.0);
        }
        added.extend_from_slice(samples);
        self.history.push(&added);
        added
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn between(&self, from: Instant, to: Instant) -> &[f32] {
        self.history
            .around(self.position(from), self.position(to), 0)
    }

    pub fn latest(&self, length: Duration) -> &[f32] {
        let end = self.history.end();
        let length = (length.as_secs_f64() * f64::from(SAMPLE_RATE)) as usize;
        self.history.around(end.saturating_sub(length), end, 0)
    }

    fn position(&self, at: Instant) -> usize {
        let elapsed = at.saturating_duration_since(self.origin);
        (elapsed.as_secs_f64() * f64::from(SAMPLE_RATE)) as usize
    }
}

fn to_duration(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / f64::from(SAMPLE_RATE))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = SAMPLE_RATE as usize;

    #[test]
    fn fills_gaps_with_silence() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut timeline = Timeline::new(60, start);

        assert_eq!(timeline.push(&vec![0.5; SECOND], at(1)).len(), SECOND);
        let added = timeline.push(&vec![0.5; SECOND], at(3));
        assert_eq!(added.len(), SECOND * 2);
        assert_eq!((added[0], added[SECOND]), (0.0, 0.5));

        assert!(timeline.between(at(0), at(1)).iter().all(|s| *s == 0.5));
        assert!(timeline.between(at(1), at(2)).iter().all(|s| *s == 0.0));
        assert_eq!(timeline.latest(Duration::from_secs(1)), vec![0.5; SECOND]);
    }

    #[test]
    fn stays_aligned_after_a_long_gap() {
        let start = Instant::now();
        let hour = Duration::from_secs(3600);
        let mut timeline = Timeline::new(60, start);

        let added = timeline.push(&vec![0.5; SECOND], start + hour);
        assert_eq!(added.len(), SECOND * 3);
        let last_second = timeline.between(start + hour - Duration::from_secs(1), start + hour);
        assert_eq!(last_second.len(), SECOND);
        assert!(last_second.iter().all(|sample| *sample == 0.5));
    }
}
