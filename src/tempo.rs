/// Plays speech faster or slower without changing its pitch, by skipping or repeating short stretches where the
/// sound wave lines up with itself (WSOLA).
pub struct Tempo {
    input: Vec<f32>,
    /// Where the audio goes on from what was last returned.
    next: usize,
    /// Where the audio should be by now at the wanted speed.
    target: f64,
    block: usize,
    overlap: usize,
    /// How far from `target` to look for a matching wave. Both ways together, it covers a period of a low voice.
    search: usize,
}

impl Tempo {
    pub fn new(sample_rate: u32) -> Self {
        let milliseconds = |count: u32| (sample_rate * count / 1000) as usize;
        Self {
            input: Vec::new(),
            next: 0,
            target: 0.0,
            block: milliseconds(30),
            overlap: milliseconds(10),
            search: milliseconds(10),
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.input.extend_from_slice(samples);
    }

    pub fn is_empty(&self) -> bool {
        self.next == self.input.len()
    }

    /// Returns the next few milliseconds, or nothing if there is no more audio yet.
    pub fn next_block(&mut self, speed: f32) -> Vec<f32> {
        let target = self.target as usize;
        let needed = (self.next + self.block).max(target + self.search + self.block);
        if speed == 1.0 || needed > self.input.len() {
            return self.continue_normally();
        }
        let start = self.best_match(target);
        let mut output = self.input[start..start + self.block].to_vec();
        let ending = &self.input[self.next..];
        for (index, (sample, old)) in output.iter_mut().zip(ending).take(self.overlap).enumerate() {
            let weight = (index as f32 + 0.5) / self.overlap as f32;
            *sample = old + (*sample - old) * weight;
        }
        self.next = start + self.block;
        self.target += f64::from(speed) * self.block as f64;
        self.forget_used();
        output
    }

    fn continue_normally(&mut self) -> Vec<f32> {
        let end = (self.next + self.block).min(self.input.len());
        let output = self.input[self.next..end].to_vec();
        self.next = end;
        self.target = end as f64;
        self.forget_used();
        output
    }

    /// Finds where the audio near `target` looks most like what would normally come next.
    fn best_match(&self, target: usize) -> usize {
        let expected = &self.input[self.next..self.next + self.overlap];
        let similarity = |start: usize| {
            let candidate = &self.input[start..start + self.overlap];
            let (product, energy) = candidate
                .iter()
                .zip(expected)
                .fold((0.0, 1e-6), |(product, energy), (a, b)| {
                    (product + a * b, energy + a * a)
                });
            product / f32::sqrt(energy)
        };
        (target.saturating_sub(self.search)..=target + self.search)
            .map(|start| (start, similarity(start)))
            .max_by(|(_, one), (_, other)| one.total_cmp(other))
            .map_or(target, |(start, _)| start)
    }

    fn forget_used(&mut self) {
        const WORTH_MOVING: usize = 1 << 16;
        let used = self
            .next
            .min((self.target as usize).saturating_sub(self.search));
        if used > WORTH_MOVING {
            self.input.drain(..used);
            self.next -= used;
            self.target -= used as f64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn play(input: &[f32], speed: f32) -> Vec<f32> {
        let mut tempo = Tempo::new(RATE);
        let mut output = Vec::new();
        for chunk in input.chunks(20_000) {
            tempo.push(chunk);
            // Leaves some audio unplayed, as when more keeps arriving in time.
            while tempo.input.len() - tempo.next > 6_000 {
                output.extend(tempo.next_block(speed));
            }
        }
        while !tempo.is_empty() {
            output.extend(tempo.next_block(speed));
        }
        output
    }

    #[test]
    fn changes_the_length_but_not_the_pitch() {
        let tone: Vec<f32> = (0..RATE * 4).map(|i| (i as f32 * 0.02).sin()).collect();
        let crossings = |samples: &[f32]| {
            let count = samples
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
                .count();
            count as f32 / samples.len() as f32
        };
        for speed in [0.5, 0.8, 1.25, 1.5, 2.0] {
            let output = play(&tone, speed);
            let length = output.len() as f32 / tone.len() as f32;
            assert!((length * speed - 1.0).abs() < 0.04, "{speed}: {length}");
            let pitch = crossings(&output) / crossings(&tone);
            assert!((pitch - 1.0).abs() < 0.01, "{speed}: {pitch}");
            let largest_step = output
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max);
            assert!(largest_step < 0.03, "{speed}: clicks, {largest_step}");
        }
    }

    #[test]
    fn normal_speed_changes_nothing() {
        let noise: Vec<f32> = (0..100_000).map(|i| (i as f32 * i as f32).sin()).collect();
        assert_eq!(play(&noise, 1.0), noise);
    }
}
