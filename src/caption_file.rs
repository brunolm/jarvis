use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

use crate::computer::Captions;
use crate::process::spawn_detached;

/// Saves every line as a text file in the user's documents, and shows it in File Explorer.
pub fn save(captions: &Captions) -> Result<()> {
    let folder = documents_folder()?.join("Jarvis");
    let file = write(&folder, captions, Local::now()).context("Could not save the text")?;
    show_in_explorer(&file).context("Saved, but could not open File Explorer")
}

/// Asks Windows, because OneDrive and the user can move the folder.
fn documents_folder() -> Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None)
            .context("Could not find the Documents folder")?;
        let copy = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(copy?.into())
    }
}

fn write(folder: &Path, captions: &Captions, now: DateTime<Local>) -> Result<PathBuf> {
    let name = now.format("Computer audio %Y-%m-%d %H.%M.%S.txt");
    let file = folder.join(name.to_string());
    let text: String = captions
        .lines
        .iter()
        .map(|caption| caption.line("You"))
        .collect();
    fs::create_dir_all(folder)?;
    fs::write(&file, text)?;
    Ok(file)
}

fn show_in_explorer(file: &Path) -> Result<()> {
    // Explorer only understands quotes around the path alone, not around the whole argument.
    let selection = format!("/select,\"{}\"", file.display());
    spawn_detached(Command::new("explorer").raw_arg(selection))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::{Caption, Speaker};

    #[test]
    fn saves_every_line_even_while_turned_off() {
        let now = Local::now();
        let lines = [
            (Speaker::Computer, "It costs $700."),
            (Speaker::User, "Is that a lot?"),
        ]
        .map(|(speaker, text)| Caption {
            at: now,
            speaker,
            text: text.into(),
        });
        let captions = Captions {
            lines: lines.into(),
            ..Captions::default()
        };
        let folder = std::env::temp_dir().join(format!("jarvis-captions-{}", std::process::id()));

        let file = write(&folder, &captions, now).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        fs::remove_dir_all(&folder).unwrap();

        let time = now.format("%H:%M:%S");
        assert_eq!(
            text,
            format!("[{time}] It costs $700.\n[{time}] You: Is that a lot?\n")
        );
    }

    #[test]
    fn finds_the_documents_folder() {
        assert!(documents_folder().unwrap().is_dir());
    }
}
