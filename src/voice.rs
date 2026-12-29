use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result};
use serde_json::json;

use crate::playback::{Queue, Speaker, Turn};
use crate::process::{Helper, data_folder, find_nearby};
use crate::voices::Sample;

const MODEL: &str = "Qwen/Qwen3-TTS-12Hz-1.7B-Base";
const PYTHON: &str = r"voice-env\Scripts\python.exe";
const SERVER: &str = r"scripts\voice_server.py";

pub enum Status {
    Loading,
    Ready,
    Failed(String),
}

struct Sentence {
    turn: Turn,
    voice: String,
    text: String,
}

/// Speaks text in cloned voices, in the background and in order.
pub struct Voice {
    queue: Arc<Mutex<Queue>>,
    sentences: Sender<Sentence>,
}

impl Voice {
    pub fn start(samples: Vec<Sample>, on_status: impl Fn(Status) + Send + 'static) -> Self {
        let queue = Arc::new(Mutex::new(Queue::new()));
        let (sentences, pending) = mpsc::channel();

        let output = Arc::clone(&queue);
        thread::spawn(move || {
            if let Err(error) = speak_all(&samples, &pending, &output, &on_status) {
                on_status(Status::Failed(format!("Voice stopped: {error:#}")));
            }
        });

        Self { queue, sentences }
    }

    /// Silences anything being spoken and starts a new turn.
    pub fn interrupt(&self) -> Turn {
        self.queue.lock().unwrap().next_turn()
    }

    pub fn is_speaking(&self) -> bool {
        self.queue.lock().unwrap().is_playing()
    }

    /// Whether any of the current turn has been heard.
    pub fn has_started(&self) -> bool {
        self.queue.lock().unwrap().has_started()
    }

    /// When the voice was last audible.
    pub fn last_heard(&self) -> Option<Instant> {
        self.queue.lock().unwrap().last_played()
    }

    /// Keeps a turn from starting while the user is still talking.
    pub fn hold(&self, held: bool) {
        self.queue.lock().unwrap().hold(held);
    }

    /// Interrupts the current turn without dropping the rest of it.
    pub fn pause(&self, paused: bool) {
        self.queue.lock().unwrap().pause(paused);
    }

    /// 1 is the normal speed.
    pub fn set_speed(&self, speed: f32) {
        self.queue.lock().unwrap().set_speed(speed);
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.queue.lock().unwrap().set_volume(volume);
    }

    /// `voice` is the name of a sample.
    pub fn say(&self, turn: Turn, voice: String, text: String) {
        // Sending fails only after the voice stopped, which has already been reported.
        let _ = self.sentences.send(Sentence { turn, voice, text });
    }
}

fn speak_all(
    samples: &[Sample],
    sentences: &Receiver<Sentence>,
    queue: &Arc<Mutex<Queue>>,
    on_status: &impl Fn(Status),
) -> Result<()> {
    let first = samples
        .first()
        .context(r"no recordings found; the README explains what to put in the voices folder")?;
    on_status(Status::Loading);
    let mut server = VoiceServer::start(samples)?;
    on_status(Status::Ready);

    // Reopened for each turn, so that a change of default speakers is picked up.
    let mut speaker: Option<(Turn, Speaker)> = None;
    let mut pace = Pace::default();
    for Sentence { turn, voice, text } in sentences {
        if !queue.lock().unwrap().is_current(turn) {
            continue;
        }
        let sample = samples.iter().find(|sample| sample.name == voice);
        let recording = &sample.unwrap_or(first).recording;
        let mut has_begun = false;
        pace.begin();
        server.speak(&text, recording, |samples, sample_rate| {
            pace.add(samples.len() as f32 / sample_rate as f32);
            let reusable = speaker
                .as_ref()
                .is_some_and(|(opened_for, speaker)| *opened_for == turn && !speaker.has_failed());
            if !reusable {
                has_begun = false;
                speaker = match Speaker::open(queue, sample_rate) {
                    Ok(opened) => {
                        on_status(Status::Ready);
                        Some((turn, opened))
                    }
                    Err(error) => {
                        on_status(Status::Failed(format!("{error:#}")));
                        None
                    }
                };
            }
            if let Some((_, speaker)) = &speaker {
                if !has_begun {
                    speaker.begin_sentence(turn, spoken_seconds(&text));
                    has_begun = true;
                }
                speaker.play(turn, samples);
            }
        })?;
        if let Some((_, speaker)) = &speaker {
            speaker.complete_sentence(turn);
        }
        if let Some(rate) = pace.finish() {
            queue.lock().unwrap().set_production_rate(rate);
        }
    }
    Ok(())
}

/// Measures how fast audio is made.
#[derive(Default)]
struct Pace {
    /// When the first chunk arrived. Waiting for it is not part of the pace.
    first: Option<Instant>,
    seconds: f32,
}

impl Pace {
    fn begin(&mut self) {
        *self = Self::default();
    }

    fn add(&mut self, seconds: f32) {
        if self.first.is_none() {
            self.first = Some(Instant::now());
        } else {
            self.seconds += seconds;
        }
    }

    /// Returns the seconds of audio made per second, a little lower to be safe, unless there was too little
    /// audio to tell.
    fn finish(&self) -> Option<f32> {
        const ENOUGH: f32 = 1.0;
        const SAFETY: f32 = 0.9;
        let elapsed = self.first?.elapsed().as_secs_f32();
        (self.seconds >= ENOUGH).then(|| SAFETY * self.seconds / elapsed)
    }
}

/// Assumes slow speech, because expecting too little audio could leave gaps.
fn spoken_seconds(text: &str) -> f32 {
    const CHARACTERS_PER_SECOND: f32 = 14.0;
    0.5 + text.chars().count() as f32 / CHARACTERS_PER_SECOND
}

struct VoiceServer {
    input: ChildStdin,
    output: ChildStdout,
    _helper: Helper,
}

impl VoiceServer {
    /// Returns once the model is loaded.
    fn start(samples: &[Sample]) -> Result<Self> {
        let mut helper = Helper::spawn(
            Command::new(find_nearby(PYTHON)?)
                .arg(find_nearby(SERVER)?)
                .arg(MODEL)
                .args(samples.iter().map(|sample| &sample.recording))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(log_file()?),
        )
        .context("Could not start the voice server")?;

        let mut server = Self {
            input: helper.child.stdin.take().context("voice has no stdin")?,
            output: helper.child.stdout.take().context("voice has no stdout")?,
            _helper: helper,
        };
        server.read_frame()?;
        Ok(server)
    }

    /// Calls `on_audio` with samples and their sample rate as they are generated.
    fn speak(
        &mut self,
        text: &str,
        recording: &Path,
        mut on_audio: impl FnMut(&[f32], u32),
    ) -> Result<()> {
        let request = json!({ "text": text, "reference": recording });
        writeln!(self.input, "{request}")?;
        self.input.flush()?;
        loop {
            let (samples, sample_rate) = self.read_frame()?;
            if samples.is_empty() {
                return Ok(());
            }
            on_audio(&samples, sample_rate);
        }
    }

    fn read_frame(&mut self) -> Result<(Vec<f32>, u32)> {
        let sample_rate = self.read_u32()?;
        let count = self.read_u32()?;
        let mut bytes = vec![0; count as usize * 4];
        self.output.read_exact(&mut bytes)?;
        let samples = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect();
        Ok((samples, sample_rate))
    }

    fn read_u32(&mut self) -> Result<u32> {
        let mut bytes = [0; 4];
        self.output
            .read_exact(&mut bytes)
            .context(r"the voice server closed; see %LOCALAPPDATA%\Jarvis\voice.log")?;
        Ok(u32::from_le_bytes(bytes))
    }
}

fn log_file() -> Result<File> {
    let folder = data_folder()?;
    fs::create_dir_all(&folder)?;
    Ok(File::create(folder.join("voice.log"))?)
}
