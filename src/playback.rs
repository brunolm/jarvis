use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{DeviceId, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use sherpa_onnx::LinearResampler;

/// Identifies one answer being spoken. Starting a new turn silences the earlier one.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Turn(u64);

/// Audio waiting to be played, at the output device's sample rate.
#[derive(Default)]
pub struct Queue {
    turn: Turn,
    samples: VecDeque<f32>,
}

impl Queue {
    /// Drops everything still waiting to be heard.
    pub fn next_turn(&mut self) -> Turn {
        self.samples.clear();
        self.turn = Turn(self.turn.0 + 1);
        self.turn
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn is_current(&self, turn: Turn) -> bool {
        self.turn == turn
    }

    fn push(&mut self, turn: Turn, samples: Vec<f32>) {
        if self.is_current(turn) {
            self.samples.extend(samples);
        }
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

    /// Queues audio without waiting for it to be heard.
    pub fn play(&self, turn: Turn, samples: &[f32]) {
        let samples = self.resampler.resample(samples, false);
        self.queue.lock().unwrap().push(turn, samples);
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
            for frame in output.chunks_exact_mut(channels) {
                let sample = queue.samples.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0);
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
        let mut queue = Queue::default();
        let first = queue.next_turn();
        queue.push(first, vec![0.1, 0.2]);

        let second = queue.next_turn();
        queue.push(first, vec![0.3]);
        queue.push(second, vec![0.4]);
        assert_eq!(queue.samples, [0.4]);
    }
}
