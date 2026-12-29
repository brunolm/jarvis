use anyhow::{Context, Result};
use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::process::find_nearby;
use crate::whisper::WhisperServer;

pub const SAMPLE_RATE: u32 = 16_000;
/// The detector only accepts windows of exactly this many samples.
pub const VAD_WINDOW: usize = 512;

const VAD_MODEL: &str = r"models\silero_vad.onnx";
const WHISPER_MODEL: &str = r"models\ggml-small.en-q5_1.bin";
const WHISPER_SERVER: &str = r"models\whisper-cuda\Release\whisper-server.exe";
/// Steers recognition towards the commands and towards names it would otherwise mishear. Larger Whisper
/// models turn background noise into the words listed here, so recheck noise when changing the model.
const EXPECTED_WORDS: &str = "Sleep. Wake up. Stop. Reset. Go to sleep. Mute. Unmute. Start transcribing. Stop transcribing. \
    Reset transcribing. Start watching my screen. Focus. Unfocus. Claude, place. Chat on. Chat off. Seriousness 50%. \
    Jarvis, Claude, ChatGPT, Grok, \
    TypeScript, JavaScript, React, Node.js, Nullstack, C#, GitHub, VS Code, Docker, PostgreSQL.";

/// How speech is cut into utterances.
#[derive(Clone, Copy)]
pub struct Pauses {
    pub end_of_speech_seconds: f32,
    pub max_utterance_seconds: f32,
}

/// On-device speech recognition; audio never leaves the machine.
pub struct SpeechEngine {
    whisper: WhisperServer,
    vad_model: String,
}

impl SpeechEngine {
    pub fn load() -> Result<Self> {
        const MISSING: &str =
            "Speech models not found. Run scripts\\get-models.ps1 to download them.";
        let vad_model = find_nearby(VAD_MODEL).context(MISSING)?;
        let whisper_model = find_nearby(WHISPER_MODEL).context(MISSING)?;
        let whisper_server = find_nearby(WHISPER_SERVER).context(MISSING)?;
        Ok(Self {
            whisper: WhisperServer::start(&whisper_server, &whisper_model)?,
            vad_model: vad_model.to_string_lossy().into_owned(),
        })
    }

    pub fn is_running(&self) -> bool {
        self.whisper.is_running()
    }

    pub fn voice_detector(&self, pauses: Pauses) -> Result<VoiceActivityDetector> {
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(self.vad_model.clone()),
                threshold: 0.5,
                min_silence_duration: pauses.end_of_speech_seconds,
                // A crisp "sleep" or "stop" counts as barely a tenth of a second of speech.
                min_speech_duration: 0.1,
                window_size: VAD_WINDOW as i32,
                max_speech_duration: pauses.max_utterance_seconds,
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            ..Default::default()
        };
        VoiceActivityDetector::create(&config, pauses.max_utterance_seconds * 2.0)
            .context("Could not load the voice detection model")
    }

    pub fn transcribe(&self, samples: &[f32]) -> Result<String> {
        self.whisper.transcribe(samples, SAMPLE_RATE, "")
    }

    /// Transcribes the user, whose commands and vocabulary are known.
    pub fn transcribe_user(&self, samples: &[f32]) -> Result<String> {
        self.whisper
            .transcribe(samples, SAMPLE_RATE, EXPECTED_WORDS)
    }
}

pub fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}
