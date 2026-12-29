use std::convert::Infallible;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use eframe::egui;
use sherpa_onnx::LinearResampler;

use crate::assistant::{Assistant, Microphone};
use crate::audio::{Capture, Source};
use crate::computer::Computer;
use crate::history::History;
use crate::speech::{Pauses, SAMPLE_RATE, SpeechEngine, VAD_WINDOW, rms};

/// A shorter pause gets answers sooner, but cuts off people who pause mid-sentence.
const PAUSES: Pauses = Pauses {
    end_of_speech_seconds: 0.7,
    max_utterance_seconds: 30.0,
};
const RETRY_DELAY: Duration = Duration::from_secs(2);
const STALLED_AFTER: Duration = Duration::from_secs(5);
/// The voice detector reports speech slightly late, which clips the first consonant and turns
/// "stop" into "top". This much audio is restored on each side of an utterance.
const UTTERANCE_MARGIN: usize = SAMPLE_RATE as usize * 3 / 10;
const HISTORY: usize = SAMPLE_RATE as usize * (PAUSES.max_utterance_seconds as usize + 10);
/// How often recent speech is checked for an order to go quiet while the voice is talking.
const STOP_CHECK_INTERVAL: usize = SAMPLE_RATE as usize / 2;
const STOP_CHECK_LENGTH: usize = SAMPLE_RATE as usize * 2;
/// How long the user has to talk over the voice before it pauses. Noticing takes up to half a second more,
/// so it goes quiet after about two seconds.
const GIVE_WAY_AFTER: usize = SAMPLE_RATE as usize * 3 / 2;

pub fn spawn(
    assistant: Arc<Assistant>,
    computer: Arc<Computer>,
    source: Source,
    ui: egui::Context,
) {
    thread::spawn(move || {
        loop {
            let Err(error) = run(&assistant, &computer, &source, &ui);
            assistant.set_microphone(Microphone::Unavailable(format!("{error:#}")));
            thread::sleep(RETRY_DELAY);
        }
    });
}

fn run(
    assistant: &Arc<Assistant>,
    computer: &Arc<Computer>,
    source: &Source,
    ui: &egui::Context,
) -> Result<Infallible> {
    let engine = Arc::new(SpeechEngine::load()?);
    let (follower, shared, ui) = (Arc::clone(computer), Arc::downgrade(&engine), ui.clone());
    thread::spawn(move || follower.listen(&shared, &ui));

    loop {
        let Err(error) = listen(assistant, computer, &engine, source);
        if !engine.is_running() {
            return Err(error);
        }
        assistant.set_microphone(Microphone::Unavailable(format!("{error:#}")));
        thread::sleep(RETRY_DELAY);
    }
}

fn listen(
    assistant: &Arc<Assistant>,
    computer: &Computer,
    engine: &SpeechEngine,
    source: &Source,
) -> Result<Infallible> {
    let detector = engine.voice_detector(PAUSES)?;
    let capture = Capture::open(source)?;
    let resampler = LinearResampler::create(capture.sample_rate as i32, SAMPLE_RATE as i32)
        .context("Could not convert the microphone's sample rate")?;
    assistant.set_microphone(Microphone::Listening(capture.name.clone()));

    let mut pending: Vec<f32> = Vec::new();
    let mut history = History::new(HISTORY);
    let mut next_stop_check = 0;
    let mut talking_since = None;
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
        if detector.detected() {
            assistant.hold_voice(true);
            talking_since.get_or_insert(end);
        } else {
            talking_since = None;
        }
        if end >= next_stop_check && detector.detected() && assistant.is_speaking() {
            next_stop_check = end + STOP_CHECK_INTERVAL;
            let recent = history.around(end.saturating_sub(STOP_CHECK_LENGTH), end, 0);
            let transcript = engine.transcribe_user(recent)?;
            assistant.hear_over_voice(&transcript);
            if talking_since.is_some_and(|since| end - since >= GIVE_WAY_AFTER) {
                let now = Instant::now();
                let started = now - samples_to_duration(STOP_CHECK_LENGTH);
                let computer_said = transcribe_computer(engine, computer, started, now)?;
                assistant.give_way(&transcript, &computer_said);
            }
        }

        while let Some(segment) = detector.front() {
            let from = segment.start().max(0) as usize;
            let to = from + segment.samples().len();
            let ended = Instant::now() - samples_to_duration(history.end().saturating_sub(to));
            let started = ended - samples_to_duration(to - from);

            let transcript = engine.transcribe_user(history.around(from, to, UTTERANCE_MARGIN))?;
            detector.pop();
            let computer_said = transcribe_computer(engine, computer, started, ended)?;
            assistant.hear(&transcript, &computer_said, started);
        }
        // Released only now, so that an answer cannot start while the last words are being transcribed.
        assistant.hold_voice(detector.detected());
    }
}

fn transcribe_computer(
    engine: &SpeechEngine,
    computer: &Computer,
    started: Instant,
    ended: Instant,
) -> Result<String> {
    match computer.played(started, ended) {
        Some(samples) => engine.transcribe(&samples),
        None => Ok(String::new()),
    }
}

fn samples_to_duration(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / f64::from(SAMPLE_RATE))
}
