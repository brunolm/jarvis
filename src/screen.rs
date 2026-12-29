use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use jpeg_encoder::{ColorType, Encoder};

use crate::screen_capture::{Area, Monitor, Picture, capture, monitors};

const KEPT_FOR: Duration = Duration::from_secs(60);
const INTERVAL: Duration = Duration::from_millis(500);
const MAX_KEPT_PER_MONITOR: usize = (KEPT_FOR.as_millis() / INTERVAL.as_millis()) as usize;
/// More than this can exceed what a single question may contain, in size for Claude and in length for
/// ChatGPT and Grok.
const MAX_KEPT: usize = 180;
/// Claude refuses larger pictures when a question has more than 20.
const MAX_EDGE: i32 = 2000;

/// A picture of a monitor or a part of one, ready to send.
#[derive(Clone)]
pub struct Shot {
    /// What it shows, such as "screen 1 of 3 from the left".
    pub screen: Arc<str>,
    pub area: Area,
    pub at: DateTime<Local>,
    /// Whether the monitor still looks like this.
    pub is_current: bool,
    pub jpeg: Arc<[u8]>,
}

#[derive(Default)]
pub struct Recording {
    /// Whether to take pictures, and to send them along with questions.
    pub enabled: bool,
    pub error: Option<String>,
    monitors: usize,
    /// How each monitor looks now, in full detail.
    current: Vec<Current>,
    /// How the monitors looked when something changed on them, oldest first and in less detail.
    earlier: VecDeque<Earlier>,
}

struct Current {
    shot: Shot,
    overview: Arc<[u8]>,
    fingerprint: Vec<u8>,
    since: Instant,
}

struct Earlier {
    shot: Shot,
    until: Instant,
}

impl Recording {
    /// The most pictures that are ever kept, given the connected monitors.
    pub fn max_kept(&self) -> usize {
        (self.monitors * MAX_KEPT_PER_MONITOR).min(MAX_KEPT)
    }

    /// The pictures to send with a question, oldest first: how every monitor looks now, and with what
    /// is left of `limit`, the latest earlier pictures.
    pub fn pick(&self, limit: usize) -> Vec<Shot> {
        if !self.enabled {
            return Vec::new();
        }
        let mut current: Vec<&Current> = self.current.iter().collect();
        current.sort_by_key(|current| std::cmp::Reverse(current.since));
        current.truncate(limit);
        current.reverse();

        let skipped = self.earlier.len().saturating_sub(limit - current.len());
        self.earlier
            .range(skipped..)
            .map(|earlier| &earlier.shot)
            .chain(current.iter().map(|current| &current.shot))
            .cloned()
            .collect()
    }

    /// How far back the pictures that `pick` returns go. While off, this assumes that only one monitor is
    /// changing all the time.
    pub fn covers(&self, limit: usize) -> Duration {
        let earlier = limit.saturating_sub(self.monitors);
        if !self.enabled {
            return (INTERVAL * earlier as u32).min(KEPT_FOR);
        }
        if earlier == 0 {
            return Duration::ZERO;
        }
        let Some(skipped) = self.earlier.len().checked_sub(earlier + 1) else {
            return KEPT_FOR;
        };
        self.earlier[skipped].until.elapsed().min(KEPT_FOR)
    }

    fn add(
        &mut self,
        index: usize,
        name: &str,
        area: Area,
        picture: &Picture,
        now: Instant,
    ) -> Result<()> {
        let half = halve(picture);
        let fingerprint = fingerprint(&half);
        let previous = self.current.get(index);
        if previous.is_some_and(|previous| looks_same(&previous.fingerprint, &fingerprint)) {
            return Ok(());
        }

        let current = Current {
            shot: Shot {
                screen: name.into(),
                area,
                at: Local::now(),
                is_current: true,
                jpeg: encode(picture)?,
            },
            overview: encode(&half)?,
            fingerprint,
            since: now,
        };
        if index >= self.current.len() {
            self.current.push(current);
            return Ok(());
        }
        let replaced = std::mem::replace(&mut self.current[index], current);
        self.earlier.push_back(Earlier {
            shot: Shot {
                is_current: false,
                jpeg: replaced.overview,
                ..replaced.shot
            },
            until: now,
        });
        if self.current.len() + self.earlier.len() > self.max_kept() {
            self.earlier.pop_front();
        }
        Ok(())
    }

    fn forget_old(&mut self, now: Instant) {
        while let Some(oldest) = self.earlier.front()
            && now.duration_since(oldest.until) > KEPT_FOR
        {
            self.earlier.pop_front();
        }
    }

    fn clear(&mut self) {
        self.current.clear();
        self.earlier.clear();
    }
}

/// Keeps the last moments of what the monitors showed, in memory only.
pub struct Screen {
    recording: Mutex<Recording>,
}

impl Screen {
    pub fn start() -> Arc<Self> {
        let recording = Recording {
            monitors: monitors().len(),
            ..Recording::default()
        };
        let screen = Arc::new(Self {
            recording: Mutex::new(recording),
        });
        let recorder = Arc::downgrade(&screen);
        thread::spawn(move || record(&recorder));
        screen
    }

    pub fn recording(&self) -> MutexGuard<'_, Recording> {
        self.recording.lock().unwrap()
    }

    fn take_pictures(&self) -> Result<()> {
        let monitors = monitors();
        for (index, monitor) in monitors.iter().enumerate() {
            let picture = capture(monitor, MAX_EDGE)?;
            let name = name(index, monitor, monitors.len());
            let mut recording = self.recording();
            // It may have been turned off while the picture was taken.
            if recording.enabled {
                recording.add(index, &name, monitor.area, &picture, Instant::now())?;
            }
        }
        let mut recording = self.recording();
        recording.monitors = monitors.len();
        recording.current.truncate(monitors.len());
        Ok(())
    }
}

/// Runs until the screen is no longer needed.
fn record(screen: &Weak<Screen>) {
    while let Some(screen) = screen.upgrade() {
        let started = Instant::now();
        let enabled = {
            let mut recording = screen.recording();
            recording.forget_old(started);
            if !recording.enabled {
                recording.clear();
            }
            recording.enabled
        };
        if enabled {
            let error = screen.take_pictures().err();
            screen.recording().error = error.map(|error| format!("{error:#}"));
        }
        drop(screen);
        thread::sleep(INTERVAL.saturating_sub(started.elapsed()));
    }
}

pub fn name(index: usize, monitor: &Monitor, count: usize) -> String {
    let main = if monitor.is_main {
        ", the main one"
    } else {
        ""
    };
    match count {
        1 => "the only screen".to_owned(),
        _ => format!("screen {} of {count} from the left{main}", index + 1),
    }
}

fn halve(picture: &Picture) -> Picture {
    let (width, height) = (picture.width / 2, picture.height / 2);
    let stride = picture.width * 4;
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let upper = &picture.pixels[y * 2 * stride..][..stride];
        let lower = &picture.pixels[(y * 2 + 1) * stride..][..stride];
        for (a, b) in upper
            .as_chunks::<8>()
            .0
            .iter()
            .zip(lower.as_chunks::<8>().0)
        {
            for channel in 0..4 {
                let sum = [a[channel], a[channel + 4], b[channel], b[channel + 4]]
                    .map(u32::from)
                    .iter()
                    .sum::<u32>();
                pixels.push((sum / 4) as u8);
            }
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

/// The average brightness of each part of the picture.
fn fingerprint(picture: &Picture) -> Vec<u8> {
    const COLUMNS: usize = 64;
    const ROWS: usize = 36;
    let mut sums = [0_u32; COLUMNS * ROWS];
    let mut counts = [0_u32; COLUMNS * ROWS];
    for (y, row) in picture.pixels.chunks_exact(picture.width * 4).enumerate() {
        let row_start = y * ROWS / picture.height * COLUMNS;
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            let cell = row_start + x * COLUMNS / picture.width;
            sums[cell] += u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2]);
            counts[cell] += 3;
        }
    }
    sums.iter()
        .zip(counts)
        .map(|(sum, count)| (sum / count.max(1)) as u8)
        .collect()
}

fn looks_same(a: &[u8], b: &[u8]) -> bool {
    /// Enough to notice a few typed letters, but not a blinking text cursor.
    const TOLERANCE: u8 = 2;
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= TOLERANCE)
}

pub fn encode(picture: &Picture) -> Result<Arc<[u8]>> {
    const QUALITY: u8 = 75;
    let mut jpeg = Vec::new();
    Encoder::new(&mut jpeg, QUALITY)
        .encode(
            &picture.pixels,
            picture.width as u16,
            picture.height as u16,
            ColorType::Bgra,
        )
        .context("Could not compress a picture of the screen")?;
    Ok(jpeg.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area {
        left: 0,
        top: 0,
        width: 128,
        height: 72,
    };

    fn picture(brightness: u8) -> Picture {
        Picture {
            width: 128,
            height: 72,
            pixels: vec![brightness; 128 * 72 * 4],
        }
    }

    fn names(shots: &[Shot]) -> Vec<(&str, bool)> {
        shots
            .iter()
            .map(|shot| (&*shot.screen, shot.is_current))
            .collect()
    }

    #[test]
    fn never_keeps_more_than_the_limit() {
        let mut recording = Recording {
            enabled: true,
            monitors: 1,
            ..Recording::default()
        };
        for step in 0..150 {
            let brightness = if step % 2 == 0 { 0 } else { 200 };
            recording
                .add(0, "left", AREA, &picture(brightness), Instant::now())
                .unwrap();
        }
        assert_eq!(recording.pick(usize::MAX).len(), recording.max_kept());
    }

    #[test]
    fn keeps_only_changes_and_forgets_them_in_time() {
        let mut recording = Recording {
            enabled: true,
            monitors: 2,
            ..Recording::default()
        };
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        for (second, brightness) in [(0, 10), (1, 10), (2, 200), (3, 200), (20, 90)] {
            recording
                .add(0, "left", AREA, &picture(brightness), at(second))
                .unwrap();
        }
        assert_eq!(recording.pick(10).len(), 3);

        recording.forget_old(at(63));
        assert_eq!(recording.pick(10).len(), 2);
        recording.forget_old(at(500));
        assert_eq!(names(&recording.pick(10)), [("left", true)]);
    }

    #[test]
    fn every_monitor_comes_before_earlier_pictures() {
        let mut recording = Recording {
            enabled: true,
            monitors: 2,
            ..Recording::default()
        };
        let now = Instant::now();
        recording.add(0, "left", AREA, &picture(0), now).unwrap();
        for step in 1..=20 {
            let later = now + Duration::from_secs(step);
            recording
                .add(1, "right", AREA, &picture(step as u8 * 10), later)
                .unwrap();
        }
        assert_eq!(
            names(&recording.pick(4)),
            [
                ("right", false),
                ("right", false),
                ("left", true),
                ("right", true)
            ]
        );
        assert_eq!(names(&recording.pick(1)), [("right", true)]);
        assert_eq!(recording.pick(30).len(), 21);
        assert!(recording.pick(0).is_empty());
        let latest = recording.pick(3);
        assert!(Arc::ptr_eq(
            &latest[0].jpeg,
            &recording.earlier[18].shot.jpeg
        ));

        recording.enabled = false;
        assert!(recording.pick(4).is_empty());
    }

    #[test]
    fn covers_as_much_time_as_the_pictures_go_back() {
        let mut recording = Recording {
            monitors: 1,
            ..Recording::default()
        };
        let seconds = |recording: &Recording, limit| recording.covers(limit).as_secs();
        assert_eq!(seconds(&recording, 0), 0);
        assert_eq!(seconds(&recording, 31), 15);
        assert_eq!(seconds(&recording, 500), 60);

        recording.enabled = true;
        for step in 0..20_u8 {
            let at = Instant::now() - Duration::from_secs(20 - u64::from(step));
            recording
                .add(0, "left", AREA, &picture(step * 10), at)
                .unwrap();
        }
        assert_eq!(seconds(&recording, 1), 0);
        assert_eq!(seconds(&recording, 6), 6);
        assert_eq!(seconds(&recording, 20), 60);
    }

    #[test]
    #[ignore = "takes pictures of the real screens"]
    fn takes_pictures_quickly() {
        for monitor in monitors() {
            let started = Instant::now();
            let picture = capture(&monitor, MAX_EDGE).unwrap();
            let captured = started.elapsed();
            let half = halve(&picture);
            fingerprint(&half);
            let sizes = (
                encode(&picture).unwrap().len(),
                encode(&half).unwrap().len(),
            );
            println!(
                "{}x{} {captured:?}, {:?} in total, {sizes:?} bytes",
                picture.width,
                picture.height,
                started.elapsed()
            );
            assert!(started.elapsed() < INTERVAL);
        }
    }
}
