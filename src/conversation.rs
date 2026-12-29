use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// How much earlier conversation accompanies a question. Beyond this, the AI stops seeing the
/// oldest exchanges, which keeps answers fast.
const MAX_CONTEXT_CHARS: usize = 40_000;

#[derive(Debug, PartialEq)]
pub enum Progress {
    Answering,
    Done,
    Failed(String),
    Stopped,
}

pub struct Exchange {
    pub id: u64,
    pub question: String,
    pub answer: String,
    /// Which AI is answering.
    pub answered_by: String,
    pub progress: Progress,
    /// What the AI has done for the answer, oldest first. Not saved.
    pub steps: Vec<String>,
    began: Instant,
    ended: Option<Instant>,
}

impl Exchange {
    /// How long the answer took, or has been taking so far.
    pub fn time_taken(&self) -> Duration {
        self.ended.unwrap_or_else(Instant::now) - self.began
    }

    fn end(&mut self, progress: Progress) {
        self.progress = progress;
        self.ended = Some(Instant::now());
    }
}

#[derive(Serialize, Deserialize)]
struct SavedExchange {
    question: String,
    answer: String,
    /// Missing in conversations from before there was a choice.
    #[serde(default = "only_claude")]
    answered_by: String,
}

fn only_claude() -> String {
    "Claude".to_owned()
}

/// The conversation so far, saved after every answer so that it survives a restart.
pub struct Conversation {
    exchanges: Vec<Exchange>,
    next_id: u64,
    file: Option<PathBuf>,
    pub storage_error: Option<String>,
}

impl Conversation {
    pub fn open(file: PathBuf) -> Self {
        let mut conversation = Self::unsaved();
        match load(&file) {
            Ok(saved) => {
                for saved in saved {
                    let id = conversation.begin(saved.question, saved.answered_by);
                    conversation.append(id, &saved.answer);
                    conversation.set_progress(id, Progress::Done);
                }
            }
            Err(error) => conversation.storage_error = Some(format!("{error:#}")),
        }
        conversation.file = Some(file);
        conversation
    }

    pub fn unsaved() -> Self {
        Self {
            exchanges: Vec::new(),
            next_id: 0,
            file: None,
            storage_error: None,
        }
    }

    pub fn exchanges(&self) -> &[Exchange] {
        &self.exchanges
    }

    /// Adds a question and returns the id that later updates refer to it by.
    pub fn begin(&mut self, question: String, answered_by: String) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.exchanges.push(Exchange {
            id,
            question,
            answer: String::new(),
            answered_by,
            progress: Progress::Answering,
            steps: Vec::new(),
            began: Instant::now(),
            ended: None,
        });
        id
    }

    /// Whether the AI is using tools for the answer, which can take long.
    pub fn is_working_on(&self, id: u64) -> bool {
        self.exchanges.iter().any(|exchange| {
            exchange.id == id
                && exchange.progress == Progress::Answering
                && !exchange.steps.is_empty()
        })
    }

    /// Adds what the user said while the AI was working. Does nothing if the answer was stopped or the
    /// conversation was reset in the meantime.
    pub fn add_to_question(&mut self, id: u64, text: &str) {
        if let Some(exchange) = self.find_answering(id) {
            exchange.question.push('\n');
            exchange.question.push_str(text);
        }
    }

    /// Does nothing if the answer was stopped or the conversation was reset in the meantime.
    pub fn append(&mut self, id: u64, text: &str) {
        if let Some(exchange) = self.find_answering(id) {
            let at_line_start = exchange.answer.is_empty() || exchange.answer.ends_with('\n');
            let text = if at_line_start {
                text.trim_start_matches('\n')
            } else {
                text
            };
            exchange.answer.push_str(text);
        }
    }

    /// Does nothing if the answer was stopped or the conversation was reset in the meantime.
    pub fn add_step(&mut self, id: u64, step: String) {
        if let Some(exchange) = self.find_answering(id)
            && exchange.steps.last() != Some(&step)
        {
            exchange.steps.push(step);
        }
    }

    /// Does nothing if the answer was stopped or the conversation was reset in the meantime.
    pub fn finish(&mut self, id: u64, result: Result<()>) {
        let progress = match result {
            Ok(()) => {
                self.trim_answer(id);
                Progress::Done
            }
            Err(error) => Progress::Failed(format!("{error:#}")),
        };
        if self.set_progress(id, progress) {
            self.save();
        }
    }

    /// Takes back the latest question, along with its answer, unless it failed, was stopped, or took work that
    /// would have to be done again.
    pub fn withdraw(&mut self, id: u64) -> Option<String> {
        let latest = self.exchanges.pop_if(|exchange| {
            exchange.id == id
                && match exchange.progress {
                    Progress::Answering => true,
                    Progress::Done => exchange.steps.is_empty(),
                    Progress::Failed(_) | Progress::Stopped => false,
                }
        })?;
        self.save();
        Some(latest.question)
    }

    pub fn is_answering(&self) -> bool {
        self.exchanges
            .iter()
            .any(|exchange| exchange.progress == Progress::Answering)
    }

    pub fn stop_answering(&mut self) {
        for exchange in &mut self.exchanges {
            if exchange.progress == Progress::Answering {
                exchange.end(Progress::Stopped);
            }
        }
    }

    pub fn reset(&mut self) {
        self.exchanges.clear();
        self.save();
    }

    /// The most recent exchanges as text, oldest first. Answers that were cut off are included, because
    /// the user may refer to what they did hear.
    pub fn context(&self) -> String {
        let mut remaining = MAX_CONTEXT_CHARS;
        let mut recent: Vec<String> = self
            .exchanges
            .iter()
            .filter(|exchange| {
                exchange.progress == Progress::Done
                    || exchange.progress == Progress::Stopped && !exchange.answer.is_empty()
            })
            .rev()
            .map(|exchange| format!("User: {}\nYou: {}\n", exchange.question, exchange.answer))
            .take_while(|text| {
                let fits = text.len() <= remaining;
                remaining = remaining.saturating_sub(text.len());
                fits
            })
            .collect();
        recent.reverse();
        recent.concat()
    }

    fn trim_answer(&mut self, id: u64) {
        if let Some(exchange) = self.find_answering(id) {
            exchange.answer.truncate(exchange.answer.trim_end().len());
        }
    }

    fn answered(&self) -> impl DoubleEndedIterator<Item = &Exchange> {
        self.exchanges
            .iter()
            .filter(|exchange| exchange.progress == Progress::Done)
    }

    fn find_answering(&mut self, id: u64) -> Option<&mut Exchange> {
        self.exchanges
            .iter_mut()
            .find(|exchange| exchange.id == id && exchange.progress == Progress::Answering)
    }

    fn set_progress(&mut self, id: u64, progress: Progress) -> bool {
        let Some(exchange) = self.find_answering(id) else {
            return false;
        };
        exchange.end(progress);
        true
    }

    fn save(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        let saved = self
            .answered()
            .map(|exchange| SavedExchange {
                question: exchange.question.clone(),
                answer: exchange.answer.clone(),
                answered_by: exchange.answered_by.clone(),
            })
            .collect();
        self.storage_error = store(file, saved).err().map(|error| format!("{error:#}"));
    }
}

fn load(file: &PathBuf) -> Result<Vec<SavedExchange>> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).context("Could not open the saved conversation"),
    };
    serde_json::from_str(&text).context("Could not read the saved conversation")
}

/// Replaces the file in one step, so a crash cannot leave a half-written conversation.
fn store(file: &PathBuf, exchanges: Vec<SavedExchange>) -> Result<()> {
    const FAILED: &str = "Could not save the conversation";
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).context(FAILED)?;
    }
    let partial = file.with_extension("partial");
    fs::write(&partial, serde_json::to_vec_pretty(&exchanges)?).context(FAILED)?;
    fs::rename(&partial, file).context(FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(conversation: &mut Conversation, question: &str, answer: &str) {
        let id = conversation.begin(question.into(), "AI".into());
        conversation.append(id, answer);
        conversation.finish(id, Ok(()));
    }

    fn temp_file(name: &str) -> PathBuf {
        let file = std::env::temp_dir().join(format!("jarvis-{}-{name}.json", std::process::id()));
        let _ = fs::remove_file(&file);
        file
    }

    #[test]
    fn survives_a_restart_until_reset() {
        let file = temp_file("restart");
        answer(&mut Conversation::open(file.clone()), "Who?", "Ada.");

        let mut reopened = Conversation::open(file.clone());
        assert_eq!(reopened.context(), "User: Who?\nYou: Ada.\n");

        reopened.reset();
        assert!(Conversation::open(file.clone()).exchanges().is_empty());
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn opens_a_conversation_that_does_not_say_who_answered() {
        let file = temp_file("older");
        fs::write(&file, r#"[{"question":"Who?","answer":"Ada."}]"#).unwrap();
        let conversation = Conversation::open(file.clone());
        fs::remove_file(file).unwrap();
        assert!(conversation.storage_error.is_none());
        assert_eq!(conversation.exchanges()[0].answered_by, "Claude");
    }

    #[test]
    fn reports_an_unreadable_file() {
        let file = temp_file("unreadable");
        fs::write(&file, "{").unwrap();
        assert!(Conversation::open(file.clone()).storage_error.is_some());
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn an_answer_arriving_after_a_reset_is_dropped() {
        let mut conversation = Conversation::unsaved();
        let stale = conversation.begin("Old?".into(), "AI".into());
        conversation.reset();
        let current = conversation.begin("New?".into(), "AI".into());
        conversation.append(stale, "old");
        conversation.finish(stale, Ok(()));
        conversation.append(current, "new");

        assert_eq!(conversation.exchanges().len(), 1);
        assert_eq!(conversation.exchanges()[0].answer, "new");
        assert_eq!(conversation.exchanges()[0].progress, Progress::Answering);
    }

    #[test]
    fn a_stopped_answer_stays_stopped() {
        let mut conversation = Conversation::unsaved();
        let id = conversation.begin("Why?".into(), "AI".into());
        conversation.append(id, "Because");
        conversation.stop_answering();
        conversation.append(id, " of late text");
        conversation.finish(id, Ok(()));

        assert!(!conversation.is_answering());
        assert_eq!(conversation.exchanges()[0].answer, "Because");
        assert_eq!(conversation.exchanges()[0].progress, Progress::Stopped);
        assert_eq!(conversation.context(), "User: Why?\nYou: Because\n");
    }

    #[test]
    fn context_keeps_only_recent_answered_exchanges() {
        let mut conversation = Conversation::unsaved();
        answer(&mut conversation, "Oldest?", &"x".repeat(MAX_CONTEXT_CHARS));
        answer(&mut conversation, "Recent?", "Yes.");
        let failed = conversation.begin("Failed?".into(), "AI".into());
        conversation.finish(failed, Err(anyhow::anyhow!("offline")));
        conversation.begin("Pending?".into(), "AI".into());

        assert_eq!(conversation.context(), "User: Recent?\nYou: Yes.\n");
    }

    #[test]
    fn no_empty_lines_from_separate_pieces() {
        let mut conversation = Conversation::unsaved();
        let id = conversation.begin("Open it".into(), "AI".into());
        for piece in ["\n", "Opening it.", "\n", "\n", "Done."] {
            conversation.append(id, piece);
        }
        assert_eq!(conversation.exchanges()[0].answer, "Opening it.\nDone.");
    }

    #[test]
    fn keeps_the_steps_of_an_answer_until_it_ends() {
        let mut conversation = Conversation::unsaved();
        let id = conversation.begin("Research it".into(), "AI".into());
        for step in ["Searching", "Searching", "Reading", "Searching"] {
            conversation.add_step(id, step.into());
        }
        conversation.finish(id, Ok(()));
        conversation.add_step(id, "Too late".into());

        let exchange = &conversation.exchanges()[0];
        assert_eq!(exchange.steps, ["Searching", "Reading", "Searching"]);
        assert_eq!(exchange.time_taken(), exchange.time_taken());
    }

    #[test]
    fn a_question_can_be_added_to_while_the_ai_works() {
        let mut conversation = Conversation::unsaved();
        let id = conversation.begin("Find a laptop".into(), "AI".into());
        assert!(!conversation.is_working_on(id));
        conversation.add_step(id, "Searching".into());
        assert!(conversation.is_working_on(id));
        conversation.add_to_question(id, "Under 1000 dollars");
        conversation.append(id, "This one.");
        conversation.finish(id, Ok(()));

        assert!(!conversation.is_working_on(id));
        assert_eq!(
            conversation.context(),
            "User: Find a laptop\nUnder 1000 dollars\nYou: This one.\n"
        );
        assert_eq!(conversation.withdraw(id), None);
    }

    #[test]
    fn only_the_latest_question_can_be_withdrawn() {
        let mut conversation = Conversation::unsaved();
        let first = conversation.begin("First?".into(), "AI".into());
        let second = conversation.begin("Second?".into(), "AI".into());
        assert_eq!(conversation.withdraw(first), None);
        assert_eq!(conversation.withdraw(second), Some("Second?".into()));

        conversation.stop_answering();
        assert_eq!(conversation.withdraw(first), None);
        assert_eq!(conversation.exchanges().len(), 1);
    }
}
