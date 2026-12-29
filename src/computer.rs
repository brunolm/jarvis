use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use eframe::egui;
use sherpa_onnx::VoiceActivityDetector;

use crate::computer_audio;
use crate::focus::Focus;
use crate::speech::{Pauses, SpeechEngine, VAD_WINDOW, rms};
use crate::timeline::Timeline;
use crate::transcript;

/// The most lines that can be picked to send with a question.
pub const MAX_CONTEXT_LINES: usize = MAX_CAPTIONS;
/// Enough for that many lines of usual length, while still fitting in what the AI can read at once.
/// Beyond this, it stops seeing the oldest captions.
const MAX_CONTEXT_CHARS: usize = 300_000;
/// About three hours of talking.
const MAX_CAPTIONS: usize = 5_000;
/// Marks the user's lines for the AI, which would take "You" for itself.
const PROMPT_USER: &str = "User";
const HISTORY_SECONDS: usize = 45;
/// Videos rarely pause, so long stretches are cut to keep the captions close behind.
const PAUSES: Pauses = Pauses {
    end_of_speech_seconds: 0.35,
    max_utterance_seconds: 8.0,
};
const RETRY_DELAY: Duration = Duration::from_secs(2);
const STALLED_AFTER: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq)]
pub enum Speaker {
    Computer,
    User,
}

pub struct Caption {
    pub at: DateTime<Local>,
    pub speaker: Speaker,
    pub text: String,
}

impl Caption {
    /// The caption with its time, and with `user` before what the user said.
    pub fn line(&self, user: &str) -> String {
        let speaker = match self.speaker {
            Speaker::Computer => String::new(),
            Speaker::User => format!("{user}: "),
        };
        format!("[{}] {speaker}{}\n", self.at.format("%H:%M:%S"), self.text)
    }
}

/// Which of the captions to send with a question.
#[derive(Clone, Copy)]
pub struct Included {
    /// How many of the latest lines to send at most.
    pub lines: usize,
    /// Whether what the user said is sent too. Otherwise those lines do not count either.
    pub own: bool,
}

impl Included {
    pub fn allows(self, caption: &Caption) -> bool {
        self.own || caption.speaker == Speaker::Computer
    }
}

#[derive(Default)]
pub struct Captions {
    /// Whether to write down what the computer plays and the user says, and to send it along with
    /// questions.
    pub enabled: bool,
    pub lines: VecDeque<Caption>,
    pub error: Option<String>,
    /// Why the last attempt to save the lines failed.
    pub save_error: Option<String>,
}

impl Captions {
    /// Where the lines to send with a question start. Some after it may still not be allowed.
    pub fn context_start(&self, included: Included) -> usize {
        if !self.enabled {
            return self.lines.len();
        }
        let mut remaining = MAX_CONTEXT_CHARS;
        self.lines
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, caption)| included.allows(caption))
            .take(included.lines)
            .take_while(|(_, caption)| {
                let length = caption.line(PROMPT_USER).len();
                let fits = length <= remaining;
                remaining = remaining.saturating_sub(length);
                fits
            })
            .last()
            .map_or(self.lines.len(), |(index, _)| index)
    }

    /// The lines to send with a question, oldest first, or none when turned off.
    pub fn sent(&self, included: Included) -> impl Iterator<Item = &Caption> {
        self.lines
            .range(self.context_start(included)..)
            .filter(move |caption| included.allows(caption))
    }

    /// Writes down what the user said, if turned on.
    pub fn push_user(&mut self, text: String) {
        if self.enabled {
            self.push(Speaker::User, text);
        }
    }

    fn context(&self, included: Included) -> String {
        self.sent(included)
            .map(|caption| caption.line(PROMPT_USER))
            .collect()
    }

    fn push(&mut self, speaker: Speaker, text: String) {
        if self.lines.len() == MAX_CAPTIONS {
            self.lines.pop_front();
        }
        let at = Local::now();
        self.lines.push_back(Caption { at, speaker, text });
    }
}

/// What the computer is playing. It is always listened to, so that the microphone picking it up is not
/// mistaken for the user, but only written down when captions are enabled.
pub struct Computer {
    focus: Arc<Focus>,
    captions: Mutex<Captions>,
    timeline: Mutex<Option<Timeline>>,
}

impl Computer {
    pub fn new(focus: Arc<Focus>) -> Self {
        Self {
            focus,
            captions: Mutex::default(),
            timeline: Mutex::default(),
        }
    }

    pub fn captions(&self) -> MutexGuard<'_, Captions> {
        self.captions.lock().unwrap()
    }

    pub fn context(&self, included: Included) -> String {
        self.captions().context(included)
    }

    pub fn is_playing(&self) -> bool {
        const RECENTLY: Duration = Duration::from_millis(500);
        let timeline = self.timeline.lock().unwrap();
        timeline
            .as_ref()
            .is_some_and(|timeline| is_audible(timeline.latest(RECENTLY)))
    }

    /// What was playing during that time, or nothing if it was quiet.
    pub fn played(&self, from: Instant, to: Instant) -> Option<Vec<f32>> {
        let timeline = self.timeline.lock().unwrap();
        let samples = timeline.as_ref()?.between(from, to);
        is_audible(samples).then(|| samples.to_vec())
    }

    /// Runs until the speech engine is gone.
    pub fn listen(&self, engine: &Weak<SpeechEngine>, ui: &egui::Context) {
        while engine.strong_count() > 0 {
            if let Err(error) = self.follow(engine, ui) {
                self.captions().error = Some(format!("{error:#}"));
                ui.request_repaint();
            }
            thread::sleep(RETRY_DELAY);
        }
    }

    fn follow(&self, engine: &Weak<SpeechEngine>, ui: &egui::Context) -> Result<()> {
        let chunks = computer_audio::capture();
        *self.timeline.lock().unwrap() = Some(Timeline::new(HISTORY_SECONDS, Instant::now()));
        let mut transcriber: Option<Transcriber> = None;
        loop {
            let mut chunk = chunks
                .recv_timeout(STALLED_AFTER)
                .context("The computer's audio stopped arriving")??;
            let Some(engine) = engine.upgrade() else {
                return Ok(());
            };
            self.focus.compensate(&mut chunk.samples);
            let (added, end) = {
                let mut timeline = self.timeline.lock().unwrap();
                let timeline = timeline.as_mut().expect("set above");
                let added = timeline.push(&chunk.samples, chunk.captured);
                (added, timeline.history().end())
            };
            self.captions().error = None;

            if !self.captions().enabled {
                transcriber = None;
                continue;
            }
            if transcriber.is_none() {
                transcriber = Some(Transcriber::new(&engine, end - added.len())?);
            }
            let transcriber = transcriber.as_mut().expect("set above");
            for (from, to) in transcriber.push(&added) {
                let samples = {
                    let timeline = self.timeline.lock().unwrap();
                    let history = timeline.as_ref().expect("set above").history();
                    history.around(from, to, Transcriber::MARGIN).to_vec()
                };
                if let Some(text) = transcript::clean(&engine.transcribe(&samples)?) {
                    self.captions().push(Speaker::Computer, text);
                    ui.request_repaint();
                }
            }
        }
    }
}

/// Finds the stretches of speech in what is playing.
struct Transcriber {
    detector: VoiceActivityDetector,
    /// Where in the timeline the detector started.
    offset: usize,
    pending: Vec<f32>,
}

impl Transcriber {
    const MARGIN: usize = crate::speech::SAMPLE_RATE as usize / 5;

    fn new(engine: &SpeechEngine, offset: usize) -> Result<Self> {
        Ok(Self {
            detector: engine.voice_detector(PAUSES)?,
            offset,
            pending: Vec::new(),
        })
    }

    /// Returns where finished stretches of speech start and end in the timeline.
    fn push(&mut self, samples: &[f32]) -> Vec<(usize, usize)> {
        self.pending.extend_from_slice(samples);
        let complete = self.pending.len() - self.pending.len() % VAD_WINDOW;
        for window in self.pending[..complete].as_chunks::<VAD_WINDOW>().0 {
            self.detector.accept_waveform(window);
        }
        self.pending.drain(..complete);

        let mut finished = Vec::new();
        while let Some(segment) = self.detector.front() {
            let from = self.offset + segment.start().max(0) as usize;
            finished.push((from, from + segment.samples().len()));
            self.detector.pop();
        }
        finished
    }
}

fn is_audible(samples: &[f32]) -> bool {
    const QUIET: f32 = 0.001;
    !samples.is_empty() && rms(samples) > QUIET
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_is_only_given_while_enabled() {
        let mut captions = Captions::default();
        captions.push(Speaker::Computer, "Hello and welcome.".into());
        assert_eq!(captions.context(latest(10)), "");

        captions.enabled = true;
        assert!(
            captions
                .context(latest(10))
                .ends_with("] Hello and welcome.\n")
        );
    }

    #[test]
    fn context_includes_only_as_many_lines_as_picked() {
        let mut captions = Captions {
            enabled: true,
            ..Captions::default()
        };
        for text in ["One.", "Two.", "Three."] {
            captions.push(Speaker::Computer, text.into());
        }
        assert_eq!(captions.context(latest(0)), "");
        assert_eq!(captions.context_start(latest(2)), 1);
        let context = captions.context(latest(2));
        assert!(
            !context.contains("One.") && context.contains("Two.") && context.contains("Three.")
        );
        assert_eq!(captions.context(latest(10)).lines().count(), 3);
    }

    #[test]
    fn what_the_user_says_is_kept_but_only_sent_if_picked() {
        let mut captions = Captions::default();
        captions.push_user("Not written down.".into());
        assert!(captions.lines.is_empty());

        captions.enabled = true;
        captions.push(Speaker::Computer, "One.".into());
        captions.push_user("What was that?".into());
        captions.push(Speaker::Computer, "Two.".into());
        captions.push_user("And that?".into());

        assert_eq!(captions.lines.len(), 4);
        assert!(
            captions.lines[1]
                .line("You")
                .ends_with("] You: What was that?\n")
        );
        let context = captions.context(latest(2));
        assert!(context.contains("One.") && context.contains("Two."));
        assert!(!context.contains("that?"));
        assert_eq!(captions.sent(latest(1)).count(), 1);

        let own = Included {
            lines: 3,
            own: true,
        };
        let context = captions.context(own);
        assert!(!context.contains("One."));
        assert!(context.contains("] User: What was that?\n") && context.contains("Two."));
        assert!(context.ends_with("] User: And that?\n"));
    }

    #[test]
    fn context_keeps_the_latest_captions() {
        let mut captions = Captions {
            enabled: true,
            ..Captions::default()
        };
        captions.push(Speaker::Computer, "x".repeat(MAX_CONTEXT_CHARS));
        captions.push(Speaker::Computer, "The end.".into());
        let context = captions.context(latest(10));
        assert!(context.ends_with("The end.\n"));
        assert!(!context.contains('x'));
    }

    fn latest(lines: usize) -> Included {
        Included { lines, own: false }
    }
}
