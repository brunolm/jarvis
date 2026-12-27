use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use sherpa_onnx::Wave;

type Chunk = Result<Vec<f32>, cpal::Error>;

pub enum Source {
    Microphone,
    /// Plays WAV files in real time as if they were spoken into the microphone.
    Files(Vec<PathBuf>),
}

/// A running audio source. Capture stops when this is dropped.
pub struct Capture {
    pub name: String,
    pub sample_rate: u32,
    /// Mono samples in `-1.0..=1.0`.
    pub chunks: Receiver<Chunk>,
    _stream: Option<Stream>,
}

impl Capture {
    pub fn open(source: &Source) -> Result<Self> {
        match source {
            Source::Microphone => open_microphone(),
            Source::Files(paths) => open_files(paths),
        }
    }
}

fn open_microphone() -> Result<Capture> {
    let device = cpal::default_host()
        .default_input_device()
        .context("No microphone found")?;
    let supported = device.default_input_config()?;
    let config = supported.config();
    let sample_rate = config.sample_rate;
    let (sender, chunks) = mpsc::channel();

    let stream = match supported.sample_format() {
        SampleFormat::F32 => build_stream::<f32>(&device, config, sender),
        SampleFormat::I16 => build_stream::<i16>(&device, config, sender),
        SampleFormat::I32 => build_stream::<i32>(&device, config, sender),
        other => bail!("Unsupported microphone sample format: {other}"),
    }?;
    stream.play()?;

    Ok(Capture {
        name: device.to_string(),
        sample_rate,
        chunks,
        _stream: Some(stream),
    })
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    sender: Sender<Chunk>,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let errors = sender.clone();
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            let mono = data
                .chunks_exact(channels)
                .map(|frame| {
                    let sum: f32 = frame
                        .iter()
                        .map(|&s| cpal::Sample::to_sample::<f32>(s))
                        .sum();
                    sum / channels as f32
                })
                .collect();
            let _ = sender.send(Ok(mono));
        },
        move |error| {
            if !is_harmless(error.kind()) {
                let _ = errors.send(Err(error));
            }
        },
        None,
    )
}

fn is_harmless(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied
    )
}

fn open_files(paths: &[PathBuf]) -> Result<Capture> {
    const SAMPLE_RATE: u32 = 16_000;
    const CHUNK: usize = SAMPLE_RATE as usize / 50;
    let gap = vec![0.0; SAMPLE_RATE as usize * 2];

    let mut samples = gap.clone();
    for path in paths {
        let wave = Wave::read(&path.to_string_lossy())
            .ok_or_else(|| anyhow!("Could not read {}", path.display()))?;
        if wave.sample_rate() != SAMPLE_RATE as i32 {
            bail!("{} must be a 16 kHz WAV file", path.display());
        }
        samples.extend_from_slice(wave.samples());
        samples.extend_from_slice(&gap);
    }

    let (sender, chunks) = mpsc::channel();
    thread::spawn(move || {
        let silence = [0.0; CHUNK];
        for chunk in samples.chunks(CHUNK).chain(std::iter::repeat(&silence[..])) {
            if sender.send(Ok(chunk.to_vec())).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    });

    Ok(Capture {
        name: "Replay".into(),
        sample_rate: SAMPLE_RATE,
        chunks,
        _stream: None,
    })
}
