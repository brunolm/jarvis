use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{DeviceId, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use sherpa_onnx::LinearResampler;

use crate::sentence_buffer::SentenceBuffer;
use crate::tempo::Tempo;

/// Identifies one answer being spoken. Starting a new turn silences the earlier one.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Turn(u64);

/// Audio waiting to be played, at the output device's sample rate.
pub struct Queue {
    turn: Turn,
    arriving: SentenceBuffer,
    waiting: Tempo,
    /// Already at the wanted speed.
    ready: VecDeque<f32>,
    speed: f32,
    /// From 0 to 1.
    volume: f32,
    /// How many seconds of audio the voice makes per second.
    production_rate: f32,
    sample_rate: u32,
    started: bool,
    held: bool,
    paused: bool,
    last_played: Option<Instant>,
}

impl Queue {
    pub fn new() -> Self {
        const UNTIL_A_SPEAKER_IS_OPEN: u32 = 48_000;
        Self {
            turn: Turn::default(),
            arriving: SentenceBuffer::default(),
            waiting: Tempo::new(UNTIL_A_SPEAKER_IS_OPEN),
            ready: VecDeque::new(),
            speed: 1.0,
            volume: 1.0,
            production_rate: 1.0,
            sample_rate: UNTIL_A_SPEAKER_IS_OPEN,
            started: false,
            held: false,
            paused: false,
            last_played: None,
        }
    }

    /// Drops everything still waiting to be heard.
    pub fn next_turn(&mut self) -> Turn {
        self.clear();
        self.started = false;
        self.turn = Turn(self.turn.0 + 1);
        self.turn
    }

    pub fn is_playing(&self) -> bool {
        self.started && !self.paused && !self.is_empty()
    }

    pub fn has_started(&self) -> bool {
        self.started
    }

    pub fn last_played(&self) -> Option<Instant> {
        self.last_played
    }

    /// While held, a turn that has not started yet stays silent. One that has started plays on.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// While paused, nothing is played, and nothing is lost either.
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Takes effect right away, also for what is being spoken.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
    }

    /// Takes effect right away, like the speed.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
    }

    pub fn set_production_rate(&mut self, rate: f32) {
        self.production_rate = rate;
    }

    pub fn is_current(&self, turn: Turn) -> bool {
        self.turn == turn
    }

    fn push(&mut self, turn: Turn, samples: &[f32]) {
        if self.is_current(turn) {
            self.arriving.push(samples);
        }
    }

    /// Returns the next sample to play, or nothing for silence.
    fn next_sample(&mut self) -> Option<f32> {
        if self.paused || self.held && !self.started {
            return None;
        }
        if self.ready.is_empty() {
            self.refill();
        }
        let sample = self.ready.pop_front()?;
        self.started = true;
        Some(sample * self.volume)
    }

    fn refill(&mut self) {
        self.waiting
            .push(&self.arriving.take(self.production_rate / self.speed));
        self.ready.extend(self.waiting.next_block(self.speed));
        if self.ready.is_empty() {
            self.arriving.ran_out();
        }
    }

    fn is_empty(&self) -> bool {
        self.ready.is_empty() && self.waiting.is_empty() && self.arriving.is_empty()
    }

    fn set_sample_rate(&mut self, sample_rate: u32) {
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            self.clear();
        }
    }

    fn clear(&mut self) {
        self.arriving = SentenceBuffer::default();
        self.waiting = Tempo::new(self.sample_rate);
        self.ready.clear();
    }
}

/// Plays the queue on what was the default output device when it was opened.
pub struct Speaker {
    queue: Arc<Mutex<Queue>>,
    resampler: LinearResampler,
    failed: Arc<AtomicBool>,
    device: DeviceId,
    _stream: Stream,
}

impl Speaker {
    pub fn open(queue: &Arc<Mutex<Queue>>, voice_sample_rate: u32) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No speakers found")?;
        let supported = device.default_output_config()?;
        let config = supported.config();
        let resampler =
            LinearResampler::create(voice_sample_rate as i32, config.sample_rate as i32)
                .context("Could not convert the voice's sample rate")?;

        queue.lock().unwrap().set_sample_rate(config.sample_rate);
        let failed = Arc::new(AtomicBool::new(false));
        let (source, flag) = (Arc::clone(queue), Arc::clone(&failed));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_stream::<f32>(&device, config, source, flag),
            SampleFormat::I16 => build_stream::<i16>(&device, config, source, flag),
            SampleFormat::I32 => build_stream::<i32>(&device, config, source, flag),
            other => bail!("Unsupported speaker sample format: {other}"),
        }?;
        stream.play()?;

        Ok(Self {
            queue: Arc::clone(queue),
            resampler,
            failed,
            device: device.id()?,
            _stream: stream,
        })
    }

    pub fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Whether it still works and is still the default output device.
    pub fn is_usable(&self) -> bool {
        let default = cpal::default_host()
            .default_output_device()
            .and_then(|device| device.id().ok());
        !self.has_failed() && default.as_ref() == Some(&self.device)
    }

    /// `seconds` is roughly how long the sentence will be.
    pub fn begin_sentence(&self, turn: Turn, seconds: f32) {
        let mut queue = self.queue.lock().unwrap();
        if queue.is_current(turn) {
            let expected = (seconds * queue.sample_rate as f32) as usize;
            queue.arriving.begin(expected);
        }
    }

    pub fn complete_sentence(&self, turn: Turn) {
        let mut queue = self.queue.lock().unwrap();
        if queue.is_current(turn) {
            queue.arriving.complete();
        }
    }

    /// Queues audio without waiting for it to be heard.
    pub fn play(&self, turn: Turn, samples: &[f32]) {
        let samples = self.resampler.resample(samples, false);
        self.queue.lock().unwrap().push(turn, &samples);
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    queue: Arc<Mutex<Queue>>,
    failed: Arc<AtomicBool>,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels);
    device.build_output_stream(
        config,
        move |output: &mut [T], _: &_| {
            let mut queue = queue.lock().unwrap();
            if queue.is_playing() {
                queue.last_played = Some(Instant::now());
            }
            for frame in output.chunks_exact_mut(channels) {
                let sample = queue.next_sample().unwrap_or(0.0).clamp(-1.0, 1.0);
                frame.fill(T::from_sample(sample));
            }
        },
        move |error| {
            let harmless = matches!(
                error.kind(),
                ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied
            );
            if !harmless {
                failed.store(true, Ordering::Relaxed);
            }
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_turn_silences_the_previous_one() {
        let mut queue = Queue::new();
        let first = queue.next_turn();
        queue.arriving.begin(0);
        queue.push(first, &[0.1, 0.2]);
        assert_eq!(queue.next_sample(), Some(0.1));

        let second = queue.next_turn();
        queue.arriving.begin(0);
        queue.push(first, &[0.3]);
        queue.push(second, &[0.4]);
        assert_eq!(queue.next_sample(), Some(0.4));
        assert_eq!(queue.next_sample(), None);
    }

    #[test]
    fn the_volume_changes_what_is_already_being_spoken() {
        let mut queue = Queue::new();
        let turn = queue.next_turn();
        queue.arriving.begin(0);
        queue.push(turn, &[0.5, 0.5, 0.5]);
        assert_eq!(queue.next_sample(), Some(0.5));

        queue.set_volume(0.5);
        assert_eq!(queue.next_sample(), Some(0.25));
        queue.set_volume(0.0);
        assert_eq!(queue.next_sample(), Some(0.0));
    }

    #[test]
    fn a_paused_turn_goes_on_where_it_was() {
        let mut queue = Queue::new();
        let turn = queue.next_turn();
        queue.arriving.begin(0);
        queue.push(turn, &[0.1, 0.2]);
        assert_eq!(queue.next_sample(), Some(0.1));

        queue.pause(true);
        assert_eq!(queue.next_sample(), None);
        assert!(!queue.is_playing());

        queue.pause(false);
        assert_eq!(queue.next_sample(), Some(0.2));
    }

    #[test]
    fn a_held_turn_waits_unless_it_has_started() {
        let mut queue = Queue::new();
        let turn = queue.next_turn();
        queue.arriving.begin(0);
        queue.push(turn, &[0.1, 0.2]);

        queue.hold(true);
        assert_eq!(queue.next_sample(), None);
        assert!(!queue.is_playing());

        queue.hold(false);
        assert_eq!(queue.next_sample(), Some(0.1));
        queue.hold(true);
        assert_eq!(queue.next_sample(), Some(0.2));
    }
}
