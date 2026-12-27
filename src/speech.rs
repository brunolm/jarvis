use anyhow::{Context, Result};
use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::process::find_nearby;
use crate::whisper::WhisperServer;

pub const SAMPLE_RATE: u32 = 16_000;
/// The detector only accepts windows of exactly this many samples.
pub const VAD_WINDOW: usize = 512;
/// How long a pause ends an utterance. Lower answers sooner but cuts off people who pause mid-sentence.
const END_OF_SPEECH_SECONDS: f32 = 0.7;
pub const MAX_UTTERANCE_SECONDS: f32 = 30.0;

const VAD_MODEL: &str = r"models\silero_vad.onnx";
const WHISPER_MODEL: &str = r"models\ggml-small.en-q5_1.bin";
const WHISPER_SERVER: &str = r"models\whisper-cuda\Release\whisper-server.exe";
/// Without these words the small model hears "Claude" as "plot" or "blood". Larger Whisper models turn
/// background noise into the words listed here, so recheck noise when changing the model.
const EXPECTED_WORDS: &str = "Hey Claude. Hey Jarvis. Claude, stop. Claude, place. Claude, sleep. \
    Jarvis, wake up. Claude, chat off. Claude, seriousness 50%. Destiny, Forsen, Duke Nukem, Hasan.";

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
            whisper: WhisperServer::start(&whisper_server, &whisper_model, EXPECTED_WORDS)?,
            vad_model: vad_model.to_string_lossy().into_owned(),
        })
    }

    pub fn is_running(&mut self) -> bool {
        self.whisper.is_running()
    }

    pub fn voice_detector(&self) -> Result<VoiceActivityDetector> {
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(self.vad_model.clone()),
                threshold: 0.5,
                min_silence_duration: END_OF_SPEECH_SECONDS,
                min_speech_duration: 0.25,
                window_size: VAD_WINDOW as i32,
                max_speech_duration: MAX_UTTERANCE_SECONDS,
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            ..Default::default()
        };
        VoiceActivityDetector::create(&config, MAX_UTTERANCE_SECONDS * 2.0)
            .context("Could not load the voice detection model")
    }

    pub fn transcribe(&self, samples: &[f32]) -> Result<String> {
        self.whisper.transcribe(samples, SAMPLE_RATE)
    }
}
