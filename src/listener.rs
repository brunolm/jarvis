use std::convert::Infallible;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use sherpa_onnx::LinearResampler;

use crate::assistant::{Assistant, Microphone};
use crate::audio::{Capture, Source};
use crate::command;
use crate::history::History;
use crate::speech::{MAX_UTTERANCE_SECONDS, SAMPLE_RATE, SpeechEngine, VAD_WINDOW};

const RETRY_DELAY: Duration = Duration::from_secs(2);
const STALLED_AFTER: Duration = Duration::from_secs(5);
/// The voice detector reports speech slightly late, which clips the first consonant and turns
/// "Claude" into "flood" or "plot". This much audio is restored on each side of an utterance.
const UTTERANCE_MARGIN: usize = SAMPLE_RATE as usize * 3 / 10;
const HISTORY: usize = SAMPLE_RATE as usize * (MAX_UTTERANCE_SECONDS as usize + 10);
/// While Jarvis is answering, recent speech is checked this often for "stop", because its own voice
/// can keep an utterance from ever ending.
const STOP_CHECK_INTERVAL: usize = SAMPLE_RATE as usize / 2;
const STOP_CHECK_LENGTH: usize = SAMPLE_RATE as usize * 2;

pub fn spawn(assistant: Arc<Assistant>, source: Source) {
    thread::spawn(move || {
        loop {
            let Err(error) = run(&assistant, &source);
            assistant.set_microphone(Microphone::Unavailable(format!("{error:#}")));
            thread::sleep(RETRY_DELAY);
        }
    });
}

fn run(assistant: &Arc<Assistant>, source: &Source) -> Result<Infallible> {
    let mut engine = SpeechEngine::load()?;
    loop {
        let Err(error) = listen(assistant, &engine, source);
        if !engine.is_running() {
            return Err(error);
        }
        assistant.set_microphone(Microphone::Unavailable(format!("{error:#}")));
        thread::sleep(RETRY_DELAY);
    }
}

fn listen(
    assistant: &Arc<Assistant>,
    engine: &SpeechEngine,
    source: &Source,
) -> Result<Infallible> {
    let detector = engine.voice_detector()?;
    let capture = Capture::open(source)?;
    let resampler = LinearResampler::create(capture.sample_rate as i32, SAMPLE_RATE as i32)
        .context("Could not convert the microphone's sample rate")?;
    assistant.set_microphone(Microphone::Listening(capture.name.clone()));

    let mut pending: Vec<f32> = Vec::new();
    let mut history = History::new(HISTORY);
    let mut next_stop_check = 0;
    // Set when the utterance in progress held an order to stop, so that it is not obeyed twice.
    let mut already_obeyed = false;
    loop {
        let chunk = capture
            .chunks
            .recv_timeout(STALLED_AFTER)
            .context("The microphone stopped sending audio")??;
        pending.extend(resampler.resample(&chunk, false));

        let complete = pending.len() - pending.len() % VAD_WINDOW;
        for window in pending[..complete].as_chunks::<VAD_WINDOW>().0 {
            detector.accept_waveform(window);
            assistant.set_input(rms(window), detector.detected());
        }
        history.push(&pending[..complete]);
        pending.drain(..complete);

        let end = history.end();
        if end >= next_stop_check && detector.detected() && assistant.is_busy() {
            next_stop_check = end + STOP_CHECK_INTERVAL;
            let recent = history.around(end.saturating_sub(STOP_CHECK_LENGTH), end, 0);
            if let Some(stop) = command::find_stop(&engine.transcribe(recent)?) {
                assistant.obey_stop(stop);
                already_obeyed = true;
            }
        }

        while let Some(segment) = detector.front() {
            if std::mem::take(&mut already_obeyed) {
                detector.pop();
                continue;
            }
            let from = segment.start().max(0) as usize;
            let to = from + segment.samples().len();
            let ended = Instant::now() - samples_to_duration(history.end().saturating_sub(to));
            let started = ended - samples_to_duration(to - from);

            let transcript = engine.transcribe(history.around(from, to, UTTERANCE_MARGIN))?;
            detector.pop();
            assistant.hear(&transcript, started, ended);
        }
    }
}

fn samples_to_duration(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / f64::from(SAMPLE_RATE))
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}
