use std::fs;
use std::path::{Path, PathBuf};

use crate::process::find_nearby;

const FOLDER: &str = "voices";
const UNCATEGORIZED: &str = "Other";

/// A recording whose voice can be cloned, named after its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub name: String,
    pub category: String,
    pub recording: PathBuf,
}

/// Lists the recordings that have a transcript next to them, by category and name. Each folder within the
/// voices folder is a category, and recordings outside of one come last. A number at the start of a folder's
/// name only sets its place.
pub fn installed() -> Vec<Sample> {
    find_nearby(FOLDER)
        .map(|folder| samples_in(&folder))
        .unwrap_or_default()
}

fn samples_in(folder: &Path) -> Vec<Sample> {
    let mut categories: Vec<PathBuf> = entries(folder).filter(|path| path.is_dir()).collect();
    categories.sort();
    let mut samples: Vec<Sample> = categories
        .iter()
        .flat_map(|category| recordings(category, &category_name(category)))
        .collect();
    samples.extend(recordings(folder, UNCATEGORIZED));
    samples
}

fn category_name(folder: &Path) -> String {
    let name = name_of(folder);
    let unnumbered = name.trim_start_matches(|c: char| c.is_ascii_digit());
    unnumbered.strip_prefix(' ').unwrap_or(&name).to_owned()
}

fn recordings(folder: &Path, category: &str) -> Vec<Sample> {
    let mut samples: Vec<Sample> = entries(folder)
        .filter(|path| path.extension().is_some_and(|extension| extension == "wav"))
        .filter(|path| path.with_extension("txt").exists())
        .map(|recording| Sample {
            name: name_of(&recording),
            category: category.to_owned(),
            recording,
        })
        .collect();
    samples.sort_by(|a, b| a.name.cmp(&b.name));
    samples
}

fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path())
}

fn name_of(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_categories_and_the_rest_comes_last() {
        let folder = std::env::temp_dir().join(format!("jarvis-voices-{}", std::process::id()));
        for category in ["1 Zoo", "2 Farm", "90s"] {
            fs::create_dir_all(folder.join(category)).unwrap();
        }
        for name in [
            "Bob",
            "Al",
            "1 Zoo/Cat",
            "1 Zoo/Ape",
            "2 Farm/Cow",
            "90s/Disc",
        ] {
            fs::write(folder.join(format!("{name}.wav")), "").unwrap();
            fs::write(folder.join(format!("{name}.txt")), "").unwrap();
        }
        fs::write(folder.join("No transcript.wav"), "").unwrap();
        let samples = samples_in(&folder);
        fs::remove_dir_all(folder).unwrap();
        let found: Vec<_> = samples
            .iter()
            .map(|sample| (sample.category.as_str(), sample.name.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("Zoo", "Ape"),
                ("Zoo", "Cat"),
                ("Farm", "Cow"),
                ("90s", "Disc"),
                ("Other", "Al"),
                ("Other", "Bob")
            ]
        );
    }
}
