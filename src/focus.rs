use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use wasapi::initialize_mta;

use crate::app_volumes::{self, AppVolume, Level};

/// How much of their volume other apps keep.
const KEPT: f32 = 0.14;

/// Turns every other app down while on, and back to how it was afterwards.
#[derive(Default)]
pub struct Focus {
    on: AtomicBool,
    error: Mutex<Option<String>>,
    worker: Mutex<Option<Worker>>,
}

struct Worker {
    changed: Sender<()>,
    thread: JoinHandle<()>,
}

impl Focus {
    /// The volumes to go back to are kept in `file`, so that a crash cannot leave apps turned down.
    pub fn start(file: Option<PathBuf>) -> Arc<Self> {
        let focus = Arc::new(Self::default());
        let (changed, changes) = mpsc::channel();
        let shared = Arc::clone(&focus);
        let thread = thread::spawn(move || shared.run(file, &changes));
        *focus.worker.lock().unwrap() = Some(Worker { changed, thread });
        focus
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    pub fn set(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
        if let Some(worker) = &*self.worker.lock().unwrap() {
            let _ = worker.changed.send(());
        }
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    /// Makes up for the lower volume in audio captured from other apps.
    pub fn compensate(&self, samples: &mut [f32]) {
        if self.is_on() {
            amplify(samples);
        }
    }

    /// Turns the other apps back up and waits until that is done.
    pub fn close(&self) {
        self.set(false);
        let Some(Worker { changed, thread }) = self.worker.lock().unwrap().take() else {
            return;
        };
        drop(changed);
        let _ = thread.join();
    }

    fn run(&self, file: Option<PathBuf>, changes: &Receiver<()>) {
        /// How soon an app that starts playing is turned down.
        const WHILE_ON: Duration = Duration::from_millis(300);
        /// How soon an app that was closed while turned down is turned back up once it is reopened.
        const WHILE_OFF: Duration = Duration::from_secs(5);

        let _ = initialize_mta();
        let (mut ledger, mut error) = match Ledger::open(file.clone()) {
            Ok(ledger) => (ledger, None),
            Err(error) => (Ledger::new(file), Some(error)),
        };
        loop {
            let on = self.is_on();
            error = ledger.update(on, is_other_app).err().or(error);
            *self.error.lock().unwrap() = error.take().map(|error| format!("{error:#}"));

            let next = if on {
                changes.recv_timeout(WHILE_ON)
            } else if ledger.entries.is_empty() {
                changes.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                changes.recv_timeout(WHILE_OFF)
            };
            if next == Err(RecvTimeoutError::Disconnected) {
                return;
            }
        }
    }
}

/// The apps that are turned down, including those closed since.
struct Ledger {
    entries: Vec<Entry>,
    file: Option<PathBuf>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Entry {
    instance: String,
    app: String,
    original: f32,
    lowered: f32,
}

/// Which app to change, by its place in the list, and its new volume.
type Change = (usize, f32);

impl Ledger {
    fn new(file: Option<PathBuf>) -> Self {
        Self {
            entries: Vec::new(),
            file,
        }
    }

    fn open(file: Option<PathBuf>) -> Result<Self> {
        let mut ledger = Self::new(file);
        let Some(file) = &ledger.file else {
            return Ok(ledger);
        };
        let text = match fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(ledger),
            Err(error) => return Err(error).context("Could not open the saved volumes"),
        };
        ledger.entries = serde_json::from_str(&text).context("Could not read the saved volumes")?;
        Ok(ledger)
    }

    fn update(&mut self, on: bool, includes: impl Fn(&AppVolume) -> bool) -> Result<()> {
        if !on && self.entries.is_empty() {
            return Ok(());
        }
        let mut apps = app_volumes::list().context("Could not read the volume of other apps")?;
        apps.retain(includes);
        let levels: Vec<Level> = apps.iter().map(|app| app.level.clone()).collect();
        let before = self.entries.clone();
        let changes = if on {
            self.lower(&levels)
        } else {
            self.restore(&levels)
        };
        // On disk, an app must count as turned down from before it is until after it no longer is.
        if on {
            let saved = self.save_if_changed(&before);
            apply(&apps, &changes).and(saved)
        } else {
            apply(&apps, &changes)?;
            self.save_if_changed(&before)
        }
    }

    fn lower(&mut self, apps: &[Level]) -> Vec<Change> {
        let mut changes = Vec::new();
        for (index, app) in apps.iter().enumerate() {
            if self.entry_of(app).is_some() {
                continue;
            }
            // An app that was closed and reopened starts at the volume it was turned down to.
            let earlier = self.closed_entry_of(app).map(|entry| entry.original);
            let lowered = match earlier {
                Some(_) => app.volume,
                None => app.volume * KEPT,
            };
            self.entries.push(Entry {
                instance: app.instance.clone(),
                app: app.app.clone(),
                original: earlier.unwrap_or(app.volume),
                lowered,
            });
            if earlier.is_none() {
                changes.push((index, lowered));
            }
        }
        changes
    }

    /// Leaves apps alone whose volume was changed by someone else in the meantime.
    fn restore(&mut self, apps: &[Level]) -> Vec<Change> {
        let changes = apps
            .iter()
            .enumerate()
            .filter_map(|(index, app)| {
                let entry = self.entry_of(app).or_else(|| self.closed_entry_of(app))?;
                is_same(entry.lowered, app.volume).then_some((index, entry.original))
            })
            .collect();
        self.entries
            .retain(|entry| !apps.iter().any(|app| app.app == entry.app));
        changes
    }

    fn entry_of(&self, app: &Level) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.instance == app.instance)
    }

    fn closed_entry_of(&self, app: &Level) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.app == app.app && is_same(entry.lowered, app.volume))
    }

    fn save_if_changed(&self, before: &[Entry]) -> Result<()> {
        let Some(file) = self.file.as_ref().filter(|_| self.entries != before) else {
            return Ok(());
        };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, serde_json::to_vec_pretty(&self.entries)?)
            .context("Could not save the volumes to go back to")
    }
}

fn apply(apps: &[AppVolume], changes: &[Change]) -> Result<()> {
    let mut result = Ok(());
    for (index, volume) in changes {
        result = result.and(apps[*index].set(*volume));
    }
    result.context("Could not change the volume of an app")
}

fn is_other_app(app: &AppVolume) -> bool {
    app.process != std::process::id()
}

fn is_same(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.002
}

/// Stops short of distorting apps that are louder than expected, such as one turned back up by hand.
fn amplify(samples: &mut [f32]) {
    let peak = samples.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
    let gain = (1.0 / KEPT).min(1.0 / peak).max(1.0);
    for sample in samples {
        *sample *= gain;
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::Instant;

    use super::*;
    use crate::process::Helper;

    fn level(instance: &str, app: &str, volume: f32) -> Level {
        Level {
            instance: instance.into(),
            app: app.into(),
            volume,
        }
    }

    fn change(apps: &mut [Level], changes: &[Change]) {
        for (index, volume) in changes {
            apps[*index].volume = *volume;
        }
    }

    #[test]
    fn turns_apps_down_once_and_back_to_what_they_were() {
        let mut ledger = Ledger::new(None);
        let mut apps = vec![level("a1", "a", 1.0), level("b1", "b", 0.5)];
        let changes = ledger.lower(&apps);
        change(&mut apps, &changes);
        assert_eq!([apps[0].volume, apps[1].volume], [KEPT, 0.5 * KEPT]);
        assert!(ledger.lower(&apps).is_empty());

        apps.push(level("c1", "c", 0.8));
        assert_eq!(ledger.lower(&apps).len(), 1);

        assert_eq!(ledger.restore(&apps[..2]), [(0, 1.0), (1, 0.5)]);
        assert_eq!(ledger.entries.len(), 1);
    }

    #[test]
    fn leaves_apps_alone_that_the_user_changed() {
        let mut ledger = Ledger::new(None);
        ledger.lower(&[level("a1", "a", 1.0)]);
        let changed = [level("a1", "a", 0.6)];
        assert!(ledger.lower(&changed).is_empty());
        assert!(ledger.restore(&changed).is_empty());
        assert!(ledger.entries.is_empty());
    }

    #[test]
    fn remembers_apps_that_were_closed_while_turned_down() {
        let mut ledger = Ledger::new(None);
        ledger.lower(&[level("a1", "a", 1.0)]);
        let reopened = [level("a2", "a", KEPT)];
        assert!(ledger.lower(&reopened).is_empty());
        assert!(ledger.restore(&[]).is_empty());
        assert_eq!(ledger.restore(&reopened), [(0, 1.0)]);

        ledger.lower(&[level("a3", "a", 1.0)]);
        assert!(ledger.restore(&[]).is_empty());
        assert_eq!(ledger.restore(&[level("a4", "a", KEPT)]), [(0, 1.0)]);
        assert!(ledger.entries.is_empty());
    }

    #[test]
    fn survives_a_crash() {
        let file = std::env::temp_dir().join(format!("jarvis-focus-{}.json", std::process::id()));
        let mut ledger = Ledger::open(Some(file.clone())).unwrap();
        ledger.lower(&[level("a1", "a", 0.7)]);
        ledger.save_if_changed(&[]).unwrap();
        let mut reopened = Ledger::open(Some(file.clone())).unwrap();
        fs::remove_file(file).unwrap();
        let changes = reopened.restore(&[level("a1", "a", 0.7 * KEPT)]);
        assert_eq!(changes, [(0, 0.7)]);
    }

    #[test]
    fn amplifies_without_distorting() {
        let mut quiet = [0.1, -0.1];
        amplify(&mut quiet);
        assert_eq!(quiet, [0.1 * (1.0 / KEPT), -0.1 * (1.0 / KEPT)]);
        let mut loud = [0.5, -0.25];
        amplify(&mut loud);
        assert_eq!(loud, [1.0, -0.5]);
        let mut silent = [0.0];
        amplify(&mut silent);
        assert_eq!(silent, [0.0]);
    }

    /// Plays a faint tone and only changes the volume of the program that plays it.
    #[test]
    #[ignore = "plays a sound"]
    fn changes_the_volume_of_a_real_app() {
        const SCRIPT: &str = "import io,math,struct,wave,winsound\n\
            b=io.BytesIO(); w=wave.open(b,'wb'); w.setparams((1,2,48000,0,'NONE','')); \
            w.writeframes(b''.join(struct.pack('<h',int(600*math.sin(i/20))) for i in range(48000*8))); \
            w.close(); winsound.PlaySound(b.getvalue(),winsound.SND_MEMORY)";
        let player = Helper::spawn(Command::new("python").args(["-c", SCRIPT])).unwrap();
        // The program that was started can be a launcher for the one that plays.
        let _ = initialize_mta();
        let known: Vec<u32> = app_volumes::list()
            .unwrap()
            .iter()
            .map(|app| app.process)
            .collect();
        let deadline = Instant::now() + Duration::from_secs(5);
        let process = loop {
            assert!(Instant::now() < deadline, "nothing started playing");
            thread::sleep(Duration::from_millis(100));
            let apps = app_volumes::list().unwrap();
            let new = apps.iter().find(|app| {
                !known.contains(&app.process) && app.level.app.to_lowercase().contains("python")
            });
            if let Some(app) = new {
                break app.process;
            }
        };
        let is_player = |app: &AppVolume| app.process == process;
        let volume = || {
            let apps = app_volumes::list().unwrap();
            apps.iter().find(|app| is_player(app)).unwrap().level.volume
        };
        // An open copy of the app that is focused turns new programs down once, and then leaves them alone if
        // their volume is changed.
        thread::sleep(Duration::from_millis(700));
        let original = 1.0;
        let apps = app_volumes::list().unwrap();
        let app = apps.iter().find(|app| is_player(app)).unwrap();
        app.set(original).unwrap();
        let mut ledger = Ledger::new(None);
        let loud = crate::computer_audio::loudness_of(process);
        ledger.update(true, is_player).unwrap();
        assert!(is_same(volume(), original * KEPT));
        let quiet = crate::computer_audio::loudness_of(process);
        let started = Instant::now();
        ledger.update(true, is_player).unwrap();
        println!(
            "captured {loud} then {quiet}; checking takes {:?}",
            started.elapsed()
        );
        ledger.update(false, is_player).unwrap();
        assert!(is_same(volume(), original));
        drop(player);
        assert!((quiet / loud - KEPT).abs() < 0.05, "{}", quiet / loud);
    }
}
