use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::process::Helper;

const STARTUP_TIMEOUT: Duration = Duration::from_secs(60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const BOUNDARY: &str = "jarvis-form-boundary";

/// A private whisper.cpp server that keeps the model loaded between utterances.
pub struct WhisperServer {
    helper: Mutex<Helper>,
    url: String,
}

impl WhisperServer {
    /// Returns once the model is loaded and has answered a first request.
    pub fn start(executable: &Path, model: &Path) -> Result<Self> {
        let port = free_port()?;
        let mut command = Command::new(executable);
        command
            .arg("--model")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--language", "en", "--no-timestamps", "--flash-attn"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let server = Self {
            helper: Mutex::new(
                Helper::spawn(&mut command)
                    .context("Could not start the speech recognition server")?,
            ),
            url: format!("http://127.0.0.1:{port}/inference"),
        };
        server.wait_until_ready()?;
        Ok(server)
    }

    pub fn is_running(&self) -> bool {
        self.helper.lock().unwrap().is_running()
    }

    /// `expected_words` steers recognition towards words it would otherwise mishear.
    pub fn transcribe(
        &self,
        samples: &[f32],
        sample_rate: u32,
        expected_words: &str,
    ) -> Result<String> {
        let response = ureq::post(&self.url)
            .config()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build()
            .content_type(format!("multipart/form-data; boundary={BOUNDARY}"))
            .send(&form_body(&encode_wav(samples, sample_rate), expected_words)[..])
            .context("Speech recognition stopped responding")?
            .body_mut()
            .read_to_string()?;
        let response: Value = serde_json::from_str(&response)?;
        let text = response["text"]
            .as_str()
            .context("Speech recognition returned no text")?;
        Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    fn wait_until_ready(&self) -> Result<()> {
        const SAMPLE_RATE: u32 = 16_000;
        let silence = vec![0.0; SAMPLE_RATE as usize];
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        while Instant::now() < deadline {
            if self.transcribe(&silence, SAMPLE_RATE, "").is_ok() {
                return Ok(());
            }
            if !self.is_running() {
                bail!("The speech recognition server closed during startup");
            }
            thread::sleep(Duration::from_millis(200));
        }
        bail!("The speech recognition server took too long to start")
    }
}

fn free_port() -> Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

fn form_body(wav: &[u8], expected_words: &str) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\njson\r\n\
         --{BOUNDARY}\r\nContent-Disposition: form-data; name=\"prompt\"\r\n\r\n{expected_words}\r\n\
         --{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\n\
         Content-Type: audio/wav\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

/// Encodes mono samples as a 16-bit PCM WAV file.
fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    const HEADER_AFTER_SIZE: u32 = 36;
    let data_size = samples.len() as u32 * 2;
    let mut wav = Vec::with_capacity(44 + data_size as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(HEADER_AFTER_SIZE + data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());
    for sample in samples {
        let pcm = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_a_valid_wav() {
        let wav = encode_wav(&[0.0, 1.0, -2.0], 16_000);
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(&wav[4..8], &42u32.to_le_bytes());
        assert_eq!(&wav[40..44], &6u32.to_le_bytes());
        assert_eq!(&wav[46..48], &i16::MAX.to_le_bytes());
        assert_eq!(&wav[48..50], &(-i16::MAX).to_le_bytes());
    }
}
