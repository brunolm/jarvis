use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const DEFAULT_CHAT_MESSAGES: usize = 150;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    #[default]
    Haiku,
    Sonnet,
    Opus,
    Fable,
}

impl Model {
    pub const ALL: [Self; 4] = [Self::Haiku, Self::Sonnet, Self::Opus, Self::Fable];

    /// The Claude Code alias, which always points to the latest version of the model.
    pub fn alias(self) -> &'static str {
        match self {
            Self::Haiku => "haiku",
            Self::Sonnet => "sonnet",
            Self::Opus => "opus",
            Self::Fable => "fable",
        }
    }

    /// The name with how its speed and usage compare to the others.
    pub fn label(self) -> &'static str {
        match self {
            Self::Haiku => "Haiku (fastest, least usage)",
            Self::Sonnet => "Sonnet (fast)",
            Self::Opus => "Opus (slower, smarter)",
            Self::Fable => "Fable (slowest, most usage)",
        }
    }
}

/// How long Claude may think before answering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[default]
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::XHigh, Self::Max];

    /// The value Claude Code expects.
    pub fn flag(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low (fastest)",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::XHigh => "Extra high",
            Self::Max => "Max (slowest)",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The name of the sample whose voice reads answers aloud.
    pub voice: String,
    pub model: Model,
    pub effort: Effort,
    /// 0 is pure comedy, 100 is brief and strictly factual.
    pub seriousness: u8,
    /// How many of the latest live chat messages to send with each question.
    pub chat_messages: usize,
    /// What `chat_messages` returns to when chat is turned back on.
    chat_messages_when_on: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            voice: "Forsen".to_owned(),
            model: Model::default(),
            effort: Effort::default(),
            seriousness: 100,
            chat_messages: DEFAULT_CHAT_MESSAGES,
            chat_messages_when_on: DEFAULT_CHAT_MESSAGES,
        }
    }
}

impl Settings {
    /// Falls back to the defaults when nothing usable is saved.
    pub fn load() -> Self {
        let saved = file().and_then(|file| Ok(fs::read_to_string(file)?));
        saved
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn include_chat(&mut self, include: bool) {
        if include && self.chat_messages == 0 {
            self.chat_messages = self.chat_messages_when_on;
        }
        if !include && self.chat_messages > 0 {
            self.chat_messages_when_on = self.chat_messages;
            self.chat_messages = 0;
        }
    }

    pub fn save(&self) -> Result<()> {
        let file = file()?;
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, serde_json::to_vec_pretty(self)?).context("Could not save the settings")
    }
}

fn file() -> Result<PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(folder).join(r"Jarvis\settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_chat_back_on_restores_the_count() {
        let mut settings = Settings {
            chat_messages: 40,
            ..Settings::default()
        };
        settings.include_chat(false);
        settings.include_chat(false);
        assert_eq!(settings.chat_messages, 0);
        settings.include_chat(true);
        assert_eq!(settings.chat_messages, 40);
    }
}
