use std::sync::{Mutex, MutexGuard};

use crate::process::Helper;

/// Lets another thread end a program, even if it asks before the program has started.
#[derive(Default)]
pub struct Cancellation {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    cancelled: bool,
    program: Option<Helper>,
}

impl Cancellation {
    pub fn cancel(&self) {
        let mut state = self.lock();
        state.cancelled = true;
        state.program = None;
    }

    pub fn guard(&self, program: Helper) {
        let mut state = self.lock();
        if !state.cancelled {
            state.program = Some(program);
        }
    }

    /// Takes the program back once its output has ended, unless it was cancelled.
    pub fn release(&self) -> Option<Helper> {
        self.lock().program.take()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::process::{ChildStdout, Command, Stdio};
    use std::time::{Duration, Instant};

    use super::*;

    /// A program that starts another one, as the command-line tools do.
    fn slow_program() -> (Helper, ChildStdout) {
        let mut command = Command::new("cmd");
        command
            .args(["/c", "ping -n 20 127.0.0.1"])
            .stdout(Stdio::piped());
        let mut program = Helper::spawn(&mut command).unwrap();
        let output = program.child.stdout.take().unwrap();
        (program, output)
    }

    /// The output only closes once every process that could write to it is gone.
    fn assert_ends_quickly(mut output: ChildStdout) {
        let started = Instant::now();
        output.read_to_end(&mut Vec::new()).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn ends_a_running_program_and_what_it_started() {
        let cancellation = Cancellation::default();
        let (program, output) = slow_program();
        cancellation.guard(program);
        cancellation.cancel();
        assert_ends_quickly(output);
        assert!(cancellation.release().is_none());
    }

    #[test]
    fn ends_a_program_that_starts_after_cancelling() {
        let cancellation = Cancellation::default();
        cancellation.cancel();
        let (program, output) = slow_program();
        cancellation.guard(program);
        assert_ends_quickly(output);
    }
}
