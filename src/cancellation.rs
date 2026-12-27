use std::process::Child;
use std::sync::{Mutex, MutexGuard};

/// Lets another thread kill a program, even if it asks before the program has started.
#[derive(Default)]
pub struct Cancellation {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    cancelled: bool,
    child: Option<Child>,
}

impl Cancellation {
    pub fn cancel(&self) {
        let mut state = self.lock();
        state.cancelled = true;
        if let Some(child) = &mut state.child {
            let _ = child.kill();
        }
    }

    pub fn guard(&self, mut child: Child) {
        let mut state = self.lock();
        if state.cancelled {
            let _ = child.kill();
        }
        state.child = Some(child);
    }

    /// Takes the program back once its output has ended, to wait for it.
    pub fn release(&self) -> Option<Child> {
        self.lock().child.take()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::*;

    fn slow_program() -> Child {
        Command::new("ping")
            .args(["-n", "20", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    fn assert_stops_quickly(cancellation: &Cancellation) {
        let started = Instant::now();
        cancellation.release().unwrap().wait().unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn kills_a_running_program() {
        let cancellation = Cancellation::default();
        cancellation.guard(slow_program());
        cancellation.cancel();
        assert_stops_quickly(&cancellation);
    }

    #[test]
    fn kills_a_program_that_starts_after_cancelling() {
        let cancellation = Cancellation::default();
        cancellation.cancel();
        cancellation.guard(slow_program());
        assert_stops_quickly(&cancellation);
    }
}
