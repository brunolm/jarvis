use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result};
use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat, initialize_mta};

use crate::speech::SAMPLE_RATE;

pub struct Chunk {
    pub captured: Instant,
    /// Mono samples at `SAMPLE_RATE`, or none if nothing was playing.
    pub samples: Vec<f32>,
}

/// Captures everything the computer plays, except for the sound of this app itself.
///
/// Chunks keep arriving while nothing is playing. Capture stops when the receiver is dropped.
pub fn capture() -> Receiver<Result<Chunk>> {
    let (sender, chunks) = mpsc::channel();
    thread::spawn(move || {
        let everything_else = (std::process::id(), false);
        if let Err(error) = capture_into(&sender, everything_else) {
            let error = error.context("Could not listen to what the computer plays");
            let _ = sender.send(Err(error));
        }
    });
    chunks
}

/// Captures either only the given process or everything but it.
fn capture_into(sender: &Sender<Result<Chunk>>, (process, include): (u32, bool)) -> Result<()> {
    const TICK_MILLISECONDS: u32 = 100;
    const BYTES_PER_SAMPLE: usize = 4;

    initialize_mta().ok()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, SAMPLE_RATE as usize, 1, None);
    let mut client = AudioClient::new_application_loopback_client(process, include)?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client.initialize_client(&format, Direction::Capture, mode, None)?;
    let arrived = client.set_get_eventhandle()?;
    let device = client.get_audiocaptureclient()?;
    client.start_stream()?;

    let mut bytes: VecDeque<u8> = VecDeque::new();
    loop {
        // Windows sends no events while nothing is playing, so running out of time is normal.
        let _ = arrived.wait_for_event(TICK_MILLISECONDS);
        while device.get_next_packet_size()?.unwrap_or(0) > 0 {
            device.read_from_device_to_deque(&mut bytes)?;
        }
        let complete = bytes.len() - bytes.len() % BYTES_PER_SAMPLE;
        let bytes: Vec<u8> = bytes.drain(..complete).collect();
        let samples = bytes
            .as_chunks::<BYTES_PER_SAMPLE>()
            .0
            .iter()
            .map(|sample| f32::from_le_bytes(*sample))
            .collect();
        let chunk = Chunk {
            captured: Instant::now(),
            samples,
        };
        if sender.send(Ok(chunk)).is_err() {
            return client.stop_stream().context("Could not stop capturing");
        }
    }
}

/// How loud half a second of a program's sound is, as captured.
#[cfg(test)]
pub fn loudness_of(process: u32) -> f32 {
    let (sender, chunks) = mpsc::channel();
    thread::spawn(move || capture_into(&sender, (process, true)));
    let mut samples = Vec::new();
    while samples.len() < SAMPLE_RATE as usize {
        samples.extend(chunks.recv().unwrap().unwrap().samples);
    }
    crate::speech::rms(&samples[samples.len() / 2..])
}
