use std::fs;
use std::path::PathBuf;

use crate::process::find_nearby;

const FOLDER: &str = "voices";

/// A recording whose voice can be cloned, named after its file.
#[derive(Clone)]
pub struct Sample {
    pub name: String,
    pub recording: PathBuf,
}

/// Lists the recordings that have a transcript next to them, by name.
pub fn installed() -> Vec<Sample> {
    let files = find_nearby(FOLDER).and_then(fs::read_dir);
    let mut samples: Vec<Sample> = files
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "wav"))
        .filter(|path| path.with_extension("txt").exists())
        .filter_map(|recording| {
            let name = recording.file_stem()?.to_string_lossy().into_owned();
            Some(Sample { name, recording })
        })
        .collect();
    samples.sort_by(|a, b| a.name.cmp(&b.name));
    samples
}
