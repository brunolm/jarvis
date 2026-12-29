use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};

use anyhow::{Context, Result};
use win32job::{ExtendedLimitInfo, Job};

/// A helper program that never outlives the app: Windows kills it when the job closes, even after a crash.
pub struct Helper {
    pub child: Child,
    _job: Job,
}

impl Helper {
    pub fn spawn(command: &mut Command) -> Result<Self> {
        hide_console(command);
        let job = Job::create_with_limit_info(ExtendedLimitInfo::new().limit_kill_on_job_close())?;
        let child = command.spawn()?;
        job.assign_process(child.as_raw_handle() as isize)?;
        Ok(Self { child, _job: job })
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Where settings, the conversation, and logs are kept.
pub fn data_folder() -> Result<PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(folder).join("Jarvis"))
}

/// Where pictures are while a program that cannot be sent them directly reads them.
pub fn pictures_folder() -> Result<PathBuf> {
    Ok(data_folder()?.join("pictures"))
}

/// Starts a program that may outlive the app.
pub fn spawn_detached(command: &mut Command) -> io::Result<()> {
    hide_console(command);
    command.spawn().map(drop)
}

/// Keeps a console window from flashing up when a GUI app starts a command-line program.
fn hide_console(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Looks for a path in the working directory, the executable's directory, and all their parents,
/// so that running from `target\release` works.
pub fn find_nearby(relative: &str) -> io::Result<PathBuf> {
    [std::env::current_dir(), std::env::current_exe()]
        .iter()
        .flatten()
        .flat_map(|start| start.ancestors())
        .map(|dir| dir.join(relative))
        .find(|path| path.exists())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{relative} not found")))
}
