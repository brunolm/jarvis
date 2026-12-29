use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use serde_json::Value;

use super::{Call, Event, Request};
use crate::control::{INPUT, RESUME_TOOL, SERVERS, Server};
use crate::process::pictures_folder;
use crate::screen::Shot;
use crate::step;

/// Everything that lets Codex act or that slows down its start. A read-only sandbox alone would still
/// let it read files and run commands.
const DISABLED_FEATURES: [&str; 17] = [
    "apps",
    "browser_use",
    "computer_use",
    "goals",
    "hooks",
    "image_generation",
    "in_app_browser",
    "memories",
    "multi_agent",
    "plugins",
    "remote_plugin",
    "shell_tool",
    "skill_search",
    "sleep_tool",
    "tool_suggest",
    "unified_exec",
    "view_image",
];

pub fn call(request: &Request, prompt: &str) -> Result<Call> {
    let choice = &request.choice;
    let mut command = Command::new("codex");
    command
        .args(["exec", "--json", "--ephemeral", "--skip-git-repo-check"])
        .args(["--ignore-user-config", "--ignore-rules"])
        .args(["--sandbox", "read-only"])
        .args(["--model", &choice.model])
        .args(["-c", r#"web_search="disabled""#])
        .arg("-c")
        .arg(format!(
            r#"model_reasoning_effort="{}""#,
            choice.effort.flag()
        ));
    for feature in DISABLED_FEATURES {
        command.args(["--disable", feature]);
    }
    if request.control {
        allow_control(&mut command);
    }
    let pictures = PictureFiles::write(&request.screen)?;
    for file in &pictures.files {
        command.arg("--image").arg(file);
    }
    // Reads the prompt from stdin.
    command.arg("-");
    Ok(Call {
        command,
        input: prompt.to_owned(),
        is_dialog: false,
        additions: None,
        parse_event: Box::new(move |line| {
            // Keeps the files until Codex has ended.
            let _ = &pictures;
            parse_event(line)
        }),
    })
}

fn allow_control(command: &mut Command) {
    for Server { name, url } in SERVERS {
        command
            .arg("-c")
            .arg(format!(r#"mcp_servers.{name}.url="{url}""#))
            // Without this, Codex refuses every tool that would need the user's approval.
            .arg("-c")
            .arg(format!(
                r#"mcp_servers.{name}.default_tools_approval_mode="approve""#
            ));
    }
    command.arg("-c").arg(format!(
        r#"mcp_servers.{}.disabled_tools=["{RESUME_TOOL}"]"#,
        INPUT.name
    ));
}

/// Codex only takes pictures as files. They are deleted as soon as this is dropped.
struct PictureFiles {
    folder: PathBuf,
    files: Vec<PathBuf>,
}

impl PictureFiles {
    fn write(screen: &[Shot]) -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut pictures = Self {
            folder: pictures_folder()?.join(name),
            files: Vec::new(),
        };
        if screen.is_empty() {
            return Ok(pictures);
        }
        fs::create_dir_all(&pictures.folder)?;
        for (index, shot) in screen.iter().enumerate() {
            let file = pictures.folder.join(format!("{}.jpg", index + 1));
            fs::write(&file, &shot.jpeg)?;
            pictures.files.push(file);
        }
        Ok(pictures)
    }
}

impl Drop for PictureFiles {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn parse_event(line: &str) -> Option<Event> {
    let event: Value = serde_json::from_str(line).ok()?;
    match event["type"].as_str()? {
        // Codex reports only whole messages. The line break keeps two of them apart.
        "item.completed" if event["item"]["type"] == "agent_message" => {
            let text = event["item"]["text"].as_str()?;
            Some(Event::Text(format!("{text}\n")))
        }
        "item.started" if event["item"]["type"] == "mcp_tool_call" => {
            let call = &event["item"];
            let tool = format!("{}__{}", call["server"].as_str()?, call["tool"].as_str()?);
            step::describe(&tool, &call["arguments"]).map(Event::Step)
        }
        "turn.completed" => Some(Event::Finished(Ok(()))),
        "turn.failed" => {
            let message = event["error"]["message"].as_str();
            let message = message.unwrap_or("an unknown error");
            Some(Event::Finished(Err(message.to_owned())))
        }
        // "error" is also sent for problems that Codex recovers from.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_answer() {
        assert_eq!(
            parse_event(
                r#"{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"Canberra."}}"#
            ),
            Some(Event::Text("Canberra.\n".into()))
        );
        assert_eq!(
            parse_event(r#"{"type":"turn.completed","usage":{"input_tokens":1}}"#),
            Some(Event::Finished(Ok(())))
        );
    }

    #[test]
    fn reads_a_step() {
        assert_eq!(
            parse_event(
                r#"{"type":"item.started","item":{"id":"item_0","type":"mcp_tool_call","server":"screenshot","tool":"capture_screen","arguments":{},"status":"in_progress"}}"#
            ),
            Some(Event::Step("Looking at the screen".into()))
        );
    }

    #[test]
    fn reads_a_failure() {
        assert_eq!(
            parse_event(r#"{"type":"turn.failed","error":{"message":"Please sign in again."}}"#),
            Some(Event::Finished(Err("Please sign in again.".into())))
        );
    }

    #[test]
    fn ignores_other_lines() {
        for line in [
            r#"{"type":"turn.started"}"#,
            r#"{"type":"error","message":"Reconnecting"}"#,
            r#"{"type":"item.completed","item":{"id":"item_0","type":"error","message":"no metadata"}}"#,
            "not json",
        ] {
            assert_eq!(parse_event(line), None, "{line}");
        }
    }
}
