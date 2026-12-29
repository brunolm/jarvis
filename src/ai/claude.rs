use std::process::Command;

use serde_json::{Map, Value, json};

use super::additions::Format;
use super::{Call, Event, Request, to_base64};
use crate::control::{INPUT, RESUME_TOOL, SERVERS};
use crate::step;

/// Runs without tools or user customizations, which also keeps startup fast, unless the request allows them.
pub fn call(request: &Request, instructions: &str, prompt: &str) -> Call {
    let choice = &request.choice;
    let mut command = Command::new("claude");
    command
        .args(["-p", "--model", &choice.model])
        .args(["--effort", choice.effort.flag()])
        .arg("--no-session-persistence")
        .args(["--input-format", "stream-json"])
        .args(["--output-format", "stream-json"])
        .args(["--include-partial-messages", "--verbose"])
        // The answer is spoken, so the user's own Stop hook need not announce it too.
        .env("CLAUDE_STOP_NOTIFY_DISABLED", "1");
    if request.full_access {
        use_own_setup(&mut command, request.control);
        command.args(["--append-system-prompt", instructions]);
    } else {
        command
            .args(["--strict-mcp-config", "--tools", ""])
            .args(["--system-prompt", instructions]);
        if request.control {
            allow_only_control(&mut command);
        } else {
            command.arg("--safe-mode");
        }
    }
    let takes_additions = request.has_tools();
    if takes_additions {
        // Tells when Claude has read a message.
        command.arg("--replay-user-messages");
    }
    let mut dialog = Dialog::default();
    Call {
        command,
        input: input(request, prompt),
        is_dialog: takes_additions,
        additions: takes_additions.then(|| Format {
            encode: Box::new(|text| Some(message(json!([{ "type": "text", "text": text }])))),
            confirms: true,
        }),
        parse_event: Box::new(move |line| dialog.hear(line)),
    }
}

/// Leaves the user's settings, instructions, servers, and permissions as they are in Claude Code, except that
/// the mouse and keyboard follow `control`.
fn use_own_setup(command: &mut Command, control: bool) {
    // Nobody can answer a permission prompt here.
    command.args(["--permission-prompts", "none"]);
    if control {
        allow_control(command);
    } else {
        command
            .arg("--disallowedTools")
            .arg(format!("mcp__{}", INPUT.name));
    }
}

/// Safe mode would turn off these servers too, so the user's customizations are left out one by one.
fn allow_only_control(command: &mut Command) {
    command
        .args(["--setting-sources", "", "--disable-slash-commands"])
        .args(["--permission-mode", "dontAsk"]);
    allow_control(command);
}

fn allow_control(command: &mut Command) {
    let servers: Map<String, Value> = SERVERS
        .iter()
        .map(|server| {
            let connection = json!({ "type": "http", "url": server.url });
            (server.name.to_owned(), connection)
        })
        .collect();
    let allowed = SERVERS.map(|server| format!("mcp__{}", server.name));
    command
        .arg("--mcp-config")
        .arg(json!({ "mcpServers": servers }).to_string())
        .args(["--allowedTools", &allowed.join(",")])
        .arg("--disallowedTools")
        .arg(format!("mcp__{}__{RESUME_TOOL}", INPUT.name));
}

fn input(request: &Request, prompt: &str) -> String {
    let mut content: Vec<Value> = request
        .screen
        .iter()
        .map(|shot| {
            let data = to_base64(&shot.jpeg);
            let source = json!({ "type": "base64", "media_type": "image/jpeg", "data": data });
            json!({ "type": "image", "source": source })
        })
        .collect();
    content.push(json!({ "type": "text", "text": prompt }));
    message(content.into())
}

fn message(content: Value) -> String {
    let message = json!({ "role": "user", "content": content });
    format!("{}\n", json!({ "type": "user", "message": message }))
}

#[derive(Default)]
struct Dialog {
    /// Whether subagents are still working in the background. Claude goes on when they are done.
    has_helpers: bool,
}

impl Dialog {
    fn hear(&mut self, line: &str) -> Option<Event> {
        let event: Value = serde_json::from_str(line).ok()?;
        if event["subtype"] == "background_tasks_changed" {
            let mut tasks = event["tasks"].as_array()?.iter();
            // A command in the background, such as a server, may never end.
            self.has_helpers = tasks.any(|task| task["task_type"] != "local_bash");
            return None;
        }
        match parse_event(&event)? {
            Event::Finished(Ok(())) if self.has_helpers => Some(Event::Text("\n".into())),
            event => Some(event),
        }
    }
}

fn parse_event(event: &Value) -> Option<Event> {
    match event["type"].as_str()? {
        // What a subagent writes is for Claude, not for the user.
        "stream_event" if event["parent_tool_use_id"].is_string() => None,
        "stream_event" => {
            let event = &event["event"];
            // Keeps what is said before and after using a tool apart.
            if event["content_block"]["type"] == "tool_use" {
                return Some(Event::Text("\n".into()));
            }
            let text = event["delta"]["text"].as_str()?;
            Some(Event::Text(text.to_owned()))
        }
        // Comes as soon as a tool is called, by Claude or by a subagent.
        "assistant" => {
            let content = event["message"]["content"].as_array()?;
            let call = content.iter().find(|block| block["type"] == "tool_use")?;
            step::describe(call["name"].as_str()?, &call["input"]).map(Event::Step)
        }
        "user" if event["isReplay"] == true => {
            let content = event["message"]["content"].as_array()?;
            let texts: Vec<_> = content
                .iter()
                .filter_map(|part| part["text"].as_str())
                .collect();
            Some(Event::Read(texts.join("\n")))
        }
        "result" if event["is_error"] == true => {
            let message = event["result"].as_str().unwrap_or("an unknown error");
            Some(Event::Finished(Err(message.to_owned())))
        }
        "result" => Some(Event::Finished(Ok(()))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Choice, Provider};

    fn parse_event(line: &str) -> Option<Event> {
        Dialog::default().hear(line)
    }

    #[test]
    fn silences_the_stop_hook_with_every_kind_of_access() {
        for (full_access, control) in [(false, false), (false, true), (true, false), (true, true)] {
            let request = Request {
                question: String::new(),
                conversation: String::new(),
                computer_audio: String::new(),
                live_chat: String::new(),
                seriousness: 100,
                screen: Vec::new(),
                control,
                full_access,
                provider: Provider::Claude,
                choice: Choice::default_for(Provider::Claude),
            };
            let command = call(&request, "", "").command;
            let silenced = command.get_envs().any(|(name, value)| {
                name == "CLAUDE_STOP_NOTIFY_DISABLED" && value.is_some_and(|value| value == "1")
            });
            assert!(silenced, "full access: {full_access}, control: {control}");
        }
    }

    #[test]
    fn reads_streamed_text() {
        let line = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"4"}}}"#;
        assert_eq!(parse_event(line), Some(Event::Text("4".into())));
    }

    #[test]
    fn ignores_subagents() {
        let line = r#"{"type":"stream_event","parent_tool_use_id":"toolu_1","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"4"}}}"#;
        assert_eq!(parse_event(line), None);
    }

    #[test]
    fn reads_steps_of_claude_and_of_subagents() {
        for parent in ["null", r#""toolu_1""#] {
            let line = format!(
                r#"{{"type":"assistant","parent_tool_use_id":{parent},"message":{{"content":[{{"type":"tool_use","name":"WebSearch","input":{{"query":"news"}}}}]}}}}"#
            );
            let step = Event::Step("Searching the web for “news”".into());
            assert_eq!(parse_event(&line), Some(step));
        }
    }

    #[test]
    fn reads_the_outcome() {
        assert_eq!(
            parse_event(r#"{"type":"result","is_error":false,"result":"4"}"#),
            Some(Event::Finished(Ok(())))
        );
        assert_eq!(
            parse_event(r#"{"type":"result","is_error":true,"result":"Not logged in"}"#),
            Some(Event::Finished(Err("Not logged in".into())))
        );
    }

    #[test]
    fn is_not_finished_while_subagents_work() {
        let tasks = |tasks: Value| {
            json!({ "type": "system", "subtype": "background_tasks_changed", "tasks": tasks })
                .to_string()
        };
        let result = r#"{"type":"result","is_error":false,"result":"4"}"#;
        let mut dialog = Dialog::default();
        dialog.hear(&tasks(json!([{ "task_type": "local_agent" }])));
        assert_eq!(dialog.hear(result), Some(Event::Text("\n".into())));
        dialog.hear(&tasks(json!([{ "task_type": "local_bash" }])));
        assert_eq!(dialog.hear(result), Some(Event::Finished(Ok(()))));
    }

    #[test]
    fn notices_what_claude_has_read() {
        let replay = r#"{"type":"user","isReplay":true,"message":{"content":[{"type":"text","text":"Also this"}]}}"#;
        assert_eq!(parse_event(replay), Some(Event::Read("Also this".into())));
    }

    #[test]
    fn ignores_other_lines() {
        assert_eq!(parse_event("Warning: not json"), None);
        assert_eq!(parse_event(r#"{"type":"system","subtype":"init"}"#), None);
    }
}
