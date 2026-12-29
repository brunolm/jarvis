use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::computer::Included;
use crate::process::data_folder;

const DEFAULT_CHAT_MESSAGES: usize = 150;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Claude,
    ChatGpt,
    Grok,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::Claude, Self::ChatGpt, Self::Grok];

    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::ChatGpt => "ChatGPT",
            Self::Grok => "Grok",
        }
    }

    /// What can be picked, starting with the replacement for models that are no longer offered.
    pub fn models(self) -> &'static [Model] {
        match self {
            Self::Claude => &CLAUDE_MODELS,
            Self::ChatGpt => &CHATGPT_MODELS,
            Self::Grok => &GROK_MODELS,
        }
    }

    /// Whether pictures of the screen are saved in the pictures folder while it answers, instead of only
    /// being kept in memory.
    pub fn saves_pictures(self) -> bool {
        match self {
            Self::ChatGpt => true,
            Self::Claude | Self::Grok => false,
        }
    }

    /// Whether `Settings::full_access` applies to it.
    pub fn supports_full_access(self) -> bool {
        match self {
            Self::Claude | Self::Grok => true,
            Self::ChatGpt => false,
        }
    }
}

pub struct Model {
    /// The name that the provider's command-line tool expects.
    pub id: &'static str,
    /// The name with how it compares to the provider's other models.
    pub label: &'static str,
    pub efforts: &'static [Effort],
}

/// Claude Code's aliases always point to the latest version of each model.
const CLAUDE_MODELS: [Model; 4] = [
    Model {
        id: "haiku",
        label: "Haiku (fastest, least usage)",
        efforts: &Effort::ALL,
    },
    Model {
        id: "sonnet",
        label: "Sonnet (fast)",
        efforts: &Effort::ALL,
    },
    Model {
        id: "opus",
        label: "Opus (slower, smarter)",
        efforts: &Effort::ALL,
    },
    Model {
        id: "fable",
        label: "Fable (slowest, most usage)",
        efforts: &Effort::ALL,
    },
];

/// Codex accepts different models depending on the ChatGPT plan. `codex debug models` lists them.
const CHATGPT_MODELS: [Model; 3] = [
    Model {
        id: "gpt-6-luna",
        label: "GPT-6 Luna (fastest)",
        efforts: &Effort::ALL,
    },
    Model {
        id: "gpt-5.6-terra",
        label: "GPT-5.6 Terra (slower, smarter)",
        efforts: &Effort::ALL,
    },
    Model {
        id: "gpt-5.6-luna",
        label: "GPT-5.6 Luna (older)",
        efforts: &Effort::ALL,
    },
];

const GROK_MODELS: [Model; 3] = [
    Model {
        id: "grok-4.7",
        label: "Grok 4.7 (newest)",
        efforts: &[Effort::Low, Effort::Medium, Effort::High, Effort::XHigh],
    },
    Model {
        id: "grok-4.6",
        label: "Grok 4.6",
        efforts: &[Effort::Low, Effort::Medium, Effort::High, Effort::XHigh],
    },
    Model {
        id: "grok-4.5",
        label: "Grok 4.5 (oldest)",
        efforts: &[Effort::Low, Effort::Medium, Effort::High],
    },
];

/// The offered values of `voice_speed`. Speech is hard to follow beyond them.
pub const SPEEDS: RangeInclusive<f32> = 0.5..=2.0;

/// How long a model may think before answering.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::XHigh, Self::Max];

    /// The value that all three command-line tools expect.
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

/// The model and effort last picked for a provider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub model: String,
    pub effort: Effort,
}

impl Choice {
    pub fn default_for(provider: Provider) -> Self {
        let (model, effort) = match provider {
            Provider::Claude => ("opus", Effort::Medium),
            Provider::ChatGpt => ("gpt-6-luna", Effort::Low),
            Provider::Grok => ("grok-4.7", Effort::Low),
        };
        Self {
            model: model.to_owned(),
            effort,
        }
    }

    /// Replaces a model that is no longer offered, and lowers an effort that the model does not support.
    pub fn make_valid(&mut self, provider: Provider) -> &'static Model {
        let models = provider.models();
        let model = models
            .iter()
            .find(|model| model.id == self.model)
            .unwrap_or(&models[0]);
        self.model = model.id.to_owned();
        if !model.efforts.contains(&self.effort) {
            self.effort = *model.efforts.last().expect("every model has an effort");
        }
        model
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The name of the sample whose voice reads answers aloud.
    pub voice: String,
    /// How fast answers are read out, where 1 is normal.
    pub voice_speed: f32,
    /// How loud answers are read out, from 0 to 1.
    pub voice_volume: f32,
    /// Whether the window stays above all others.
    pub always_on_top: bool,
    pub provider: Provider,
    /// 0 is pure comedy, 100 is brief and strictly factual.
    pub seriousness: u8,
    /// How many of the latest live chat messages to send with each question.
    pub chat_messages: usize,
    /// What `chat_messages` returns to when chat is turned back on.
    chat_messages_when_on: usize,
    /// Whether Claude and Grok have everything that they have in their own apps. Off at first, because
    /// anybody in the live chat could try to make use of it.
    pub full_access: bool,
    /// How many of the latest lines of computer audio to send with each question.
    pub caption_lines: usize,
    /// Whether those lines include what the user said.
    pub caption_own_lines: bool,
    /// Whether to write down what the user says along with the computer audio.
    pub caption_listen: bool,
    /// How many pictures of the screen to send with each question.
    pub screen_pictures: usize,
    claude: Choice,
    chatgpt: Choice,
    grok: Choice,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            voice: "Forsen".to_owned(),
            voice_speed: 1.0,
            voice_volume: 1.0,
            always_on_top: false,
            provider: Provider::default(),
            seriousness: 100,
            chat_messages: DEFAULT_CHAT_MESSAGES,
            chat_messages_when_on: DEFAULT_CHAT_MESSAGES,
            full_access: false,
            caption_lines: 200,
            caption_own_lines: false,
            caption_listen: true,
            screen_pictures: 12,
            claude: Choice::default_for(Provider::Claude),
            chatgpt: Choice::default_for(Provider::ChatGpt),
            grok: Choice::default_for(Provider::Grok),
        }
    }
}

impl Settings {
    /// Falls back to the defaults when nothing usable is saved.
    pub fn load() -> Self {
        let saved = file().and_then(|file| Ok(fs::read_to_string(file)?));
        let mut settings: Self = saved
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        for provider in Provider::ALL {
            settings.choice_for(provider).make_valid(provider);
        }
        settings.voice_speed = settings.voice_speed.clamp(*SPEEDS.start(), *SPEEDS.end());
        settings.voice_volume = settings.voice_volume.clamp(0.0, 1.0);
        settings
    }

    /// The model and effort for the selected provider.
    pub fn choice(&mut self) -> &mut Choice {
        self.choice_for(self.provider)
    }

    pub fn included_captions(&self) -> Included {
        Included {
            lines: self.caption_lines,
            own: self.caption_own_lines,
        }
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

    fn choice_for(&mut self, provider: Provider) -> &mut Choice {
        match provider {
            Provider::Claude => &mut self.claude,
            Provider::ChatGpt => &mut self.chatgpt,
            Provider::Grok => &mut self.grok,
        }
    }
}

fn file() -> Result<PathBuf> {
    Ok(data_folder()?.join("settings.json"))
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

    #[test]
    fn defaults_are_offered() {
        for provider in Provider::ALL {
            let default = Choice::default_for(provider);
            let mut valid = default.clone();
            valid.make_valid(provider);
            assert_eq!(valid, default);
        }
    }

    #[test]
    fn each_provider_keeps_its_own_choice() {
        let mut settings = Settings::default();
        settings.choice().model = "haiku".into();
        settings.provider = Provider::Grok;
        assert_eq!(settings.choice().model, "grok-4.7");
        settings.provider = Provider::Claude;
        assert_eq!(settings.choice().model, "haiku");
    }

    #[test]
    fn a_choice_the_provider_does_not_offer_is_corrected() {
        let mut choice = Choice {
            model: "grok-4.5".into(),
            effort: Effort::Max,
        };
        choice.make_valid(Provider::Grok);
        assert_eq!(choice.effort, Effort::High);

        choice.model = "retired".into();
        choice.make_valid(Provider::Grok);
        assert_eq!(choice.model, "grok-4.7");
    }
}
