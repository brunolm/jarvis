use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::playback::{Queue, Speaker};

const WAV: &[u8] = include_bytes!("../assets/yelp.wav");
const WAV_HEADER: usize = 44;
const SAMPLE_RATE: u32 = 24_000;
const SPEAKER_CHECK_INTERVAL: Duration = Duration::from_secs(2);

/// Yelps like a dog without waiting for the voice, which may be loading or busy.
pub struct Yelp {
    requests: Sender<()>,
}

impl Yelp {
    pub fn start() -> Self {
        let (requests, pending) = mpsc::channel();
        thread::spawn(move || play_on_request(&pending));
        Self { requests }
    }

    pub fn play(&self) {
        // Sending fails only if the thread is gone, and a sound effect is not worth an error.
        let _ = self.requests.send(());
    }
}

/// Keeps the speakers open in silence, because they take long enough to wake up to swallow a sound
/// this short.
fn play_on_request(requests: &Receiver<()>) {
    let samples = samples();
    let queue = Arc::new(Mutex::new(Queue::new()));
    let mut speaker: Option<Speaker> = None;
    loop {
        if !speaker.as_ref().is_some_and(Speaker::is_usable) {
            speaker = Speaker::open(&queue, SAMPLE_RATE).ok();
        }
        match requests.recv_timeout(SPEAKER_CHECK_INTERVAL) {
            Ok(()) => {
                if let Some(speaker) = &speaker {
                    let turn = queue.lock().unwrap().next_turn();
                    speaker.begin_sentence(turn, 0.0);
                    speaker.play(turn, &samples);
                    speaker.complete_sentence(turn);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn samples() -> Vec<f32> {
    WAV[WAV_HEADER..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| f32::from(i16::from_le_bytes(*bytes)) / 32_768.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recording_matches_the_expected_format() {
        assert_eq!(&WAV[36..40], b"data");
        assert_eq!(WAV[22..24], 1u16.to_le_bytes());
        assert_eq!(WAV[24..28], SAMPLE_RATE.to_le_bytes());
        assert_eq!(WAV[34..36], 16u16.to_le_bytes());
    }
}
