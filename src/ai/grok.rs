use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};

use serde_json::{Value, json};

use super::additions::Format;
use super::{Call, Event, Request, aims_with_pictures, to_base64};
use crate::control::{INPUT, RESUME_TOOL, SERVERS};
use crate::process::spawn_detached;
use crate::screen::Shot;
use crate::screen_capture::Area;
use crate::step;

/// Makes Grok load the servers set up for Claude Code.
const CLAUDE_SERVERS: &str = "GROK_CLAUDE_MCPS_ENABLED";
/// Grok loads the servers, hooks, and skills set up for Claude Code and Cursor. They are of no use here
/// and add seconds to every answer, unless the user wants full access.
const SKIPPED_EXTRAS: [&str; 11] = [
    "GROK_CLAUDE_AGENTS_ENABLED",
    "GROK_CLAUDE_HOOKS_ENABLED",
    CLAUDE_SERVERS,
    "GROK_CLAUDE_RULES_ENABLED",
    "GROK_CLAUDE_SKILLS_ENABLED",
    "GROK_CURSOR_AGENTS_ENABLED",
    "GROK_CURSOR_HOOKS_ENABLED",
    "GROK_CURSOR_MCPS_ENABLED",
    "GROK_CURSOR_RULES_ENABLED",
    "GROK_CURSOR_SKILLS_ENABLED",
    "GROK_MANAGED_MCPS_ENABLED",
];

const INITIALIZE: u64 = 1;
const NEW_SESSION: u64 = 2;
const PROMPT: u64 = 3;
const INTERJECT: u64 = 4;

/// Talks to Grok through the Agent Client Protocol (version 1), the only way to give it pictures of this
/// size.
///
/// `prompt` must include the instructions, because Grok ignores a replaced system prompt on some accounts.
pub fn call(request: &Request, prompt: &str) -> Call {
    let choice = &request.choice;
    let mut command = Command::new("grok");
    if request.full_access {
        use_own_setup(&mut command, request.control);
    } else {
        restrict(&mut command, request.control);
    }
    command
        .args(["agent", "--no-leader", "--model", &choice.model])
        .args(["--reasoning-effort", choice.effort.flag(), "stdio"])
        .env("GROK_DISABLE_AUTOUPDATER", "1")
        // Grok also runs the hooks of Claude Code. The answer is spoken, so none need announce it too.
        .env("CLAUDE_STOP_NOTIFY_DISABLED", "1");

    let abilities = json!({ "fs": { "readTextFile": false, "writeTextFile": false } });
    let input = [
        call_method(
            INITIALIZE,
            "initialize",
            json!({ "protocolVersion": 1, "clientCapabilities": abilities }),
        ),
        call_method(
            NEW_SESSION,
            "session/new",
            json!({ "cwd": std::env::temp_dir(), "mcpServers": [] }),
        ),
    ]
    .concat();
    let session = Arc::new(OnceLock::new());
    let mut dialog = Dialog {
        content: content(request, prompt),
        session: Arc::clone(&session),
        has_answered: false,
        has_waiting: false,
    };
    Call {
        command,
        input,
        is_dialog: true,
        additions: request.has_tools().then(|| interject(session)),
        parse_event: Box::new(move |line| dialog.hear(line)),
    }
}

/// Leaves the user's settings, instructions, servers, and tools as they are in Grok and approves whatever it
/// does, except that the mouse and keyboard follow `control`.
fn use_own_setup(command: &mut Command, control: bool) {
    // Nobody can approve a plan here.
    command.args(["--always-approve", "--no-plan"]);
    let denied = if control { RESUME_TOOL } else { "*" };
    deny_input(command, denied);
}

fn restrict(command: &mut Command, control: bool) {
    command
        // An empty `--tools` leaves every tool on. Naming a harmless one removes the others, and the
        // deny rules block whatever is left.
        .args(["--tools", "todo_write"])
        .args(["--permission-mode", "dontAsk", "--disable-web-search"])
        .args(["--no-subagents", "--no-plan", "--no-memory"]);
    if control {
        allow_control(command);
    } else {
        command.args(["--deny", "*"]);
    }
    for extra in SKIPPED_EXTRAS {
        let needed = control && extra == CLAUDE_SERVERS;
        command.env(extra, needed.to_string());
    }
}

/// Grok ignores servers passed to a session, so it uses the ones that Claude Code has under the same names.
/// The other servers are loaded along with them, and may be used if the user's own Grok settings approve
/// everything.
///
/// A deny rule beats every allow rule, so everything else has to be denied by name.
fn allow_control(command: &mut Command) {
    const DENIED: [&str; 8] = [
        "Bash",
        "Read",
        "Edit",
        "Write",
        "Grep",
        "Glob",
        "WebFetch",
        "WebSearch",
    ];
    for tool in DENIED {
        command.args(["--deny", tool]);
    }
    deny_input(command, RESUME_TOOL);
    for server in SERVERS {
        command
            .arg("--allow")
            .arg(format!("MCPTool({}__*)", server.name));
    }
}

/// A deny rule holds even when everything is approved.
fn deny_input(command: &mut Command, tool: &str) {
    command
        .arg("--deny")
        .arg(format!("MCPTool({}__{tool})", INPUT.name));
}

fn content(request: &Request, prompt: &str) -> Value {
    let aims = aims_with_pictures(request);
    let mut content = Vec::new();
    for shot in &request.screen {
        // Far from its picture, this gets mixed up with that of another monitor.
        if aims && shot.is_current {
            content.push(json!({ "type": "text", "text": place(shot) }));
        }
        content.push(
            json!({ "type": "image", "mimeType": "image/jpeg", "data": to_base64(&shot.jpeg) }),
        );
    }
    content.push(json!({ "type": "text", "text": prompt }));
    content.into()
}

/// Uses fractions, because Grok finds those more exactly than pixels of a picture that was shrunk.
fn place(shot: &Shot) -> String {
    let Area {
        left,
        top,
        width,
        height,
    } = shot.area;
    format!(
        "The next picture shows {} now. A point that is a fraction u across it from its left edge and v \
         down it from its top edge (0 to 1) is at desktop x = {left} + {width} * u, y = {top} + {height} * v.",
        shot.screen
    )
}

/// An ordinary prompt would wait until the answer is finished.
fn interject(session: Arc<OnceLock<String>>) -> Format {
    let encode = move |text: &str| {
        let params = json!({ "sessionId": session.get()?, "text": text });
        Some(call_method(INTERJECT, "_x.ai/interject", params))
    };
    Format {
        encode: Box::new(encode),
        confirms: false,
    }
}

fn call_method(id: u64, method: &str, params: Value) -> String {
    let call = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    format!("{call}\n")
}

struct Dialog {
    content: Value,
    session: Arc<OnceLock<String>>,
    /// Whether the question itself has been answered.
    has_answered: bool,
    /// Whether something was added too late for the current answer, so that Grok answers it next.
    has_waiting: bool,
}

impl Dialog {
    fn hear(&mut self, line: &str) -> Option<Event> {
        let message: Value = serde_json::from_str(line).ok()?;
        let update = &message["params"]["update"]["sessionUpdate"];
        if message["method"] == "_x.ai/queue/changed" {
            let waiting = message["params"]["entries"].as_array()?;
            self.has_waiting = !waiting.is_empty();
            return None;
        }
        if self.has_answered && update == "turn_completed" {
            return Some(self.finish());
        }
        if let Some(method) = message["method"].as_str() {
            return hear_method(method, &message);
        }
        if !message["error"].is_null() {
            let error = &message["error"];
            let reason = error["data"].as_str().or(error["message"].as_str());
            let reason = reason.unwrap_or("an unknown error").to_owned();
            return Some(Event::Finished(Err(reason)));
        }
        match message["id"].as_u64()? {
            NEW_SESSION => {
                let session = message["result"]["sessionId"].as_str()?;
                let _ = self.session.set(session.to_owned());
                let params = json!({ "sessionId": session, "prompt": self.content.take() });
                Some(Event::Reply(call_method(PROMPT, "session/prompt", params)))
            }
            PROMPT => {
                self.has_answered = true;
                Some(self.finish())
            }
            _ => None,
        }
    }

    fn finish(&self) -> Event {
        if self.has_waiting {
            return Event::Text("\n".into());
        }
        Event::Finished(Ok(()))
    }
}

/// Grok has no way to keep a question out of its history, which would fill up with pictures of the screen.
impl Drop for Dialog {
    fn drop(&mut self) {
        let Some(session) = self.session.get() else {
            return;
        };
        let mut command = Command::new("grok");
        command
            .args(["sessions", "delete", session])
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = spawn_detached(&mut command);
    }
}

fn hear_method(method: &str, message: &Value) -> Option<Event> {
    let update = &message["params"]["update"];
    if method == "session/update" {
        return match update["sessionUpdate"].as_str()? {
            "agent_message_chunk" => {
                let text = update["content"]["text"].as_str()?;
                Some(Event::Text(text.to_owned()))
            }
            // Keeps what is said before and after using a tool or thinking apart.
            "tool_call" | "agent_thought_chunk" => Some(Event::Text("\n".into())),
            // Comes when a tool starts and, with a status, when it ends.
            "tool_call_update" if update["status"].is_null() => {
                describe_call(update).map(Event::Step)
            }
            _ => None,
        };
    }
    // Grok waits for an answer to anything it asks, such as for permission. Nothing is ever allowed.
    let id = message.get("id")?;
    let error = json!({ "code": -32601, "message": "Not available" });
    let refusal = json!({ "jsonrpc": "2.0", "id": id, "error": error });
    Some(Event::Reply(format!("{refusal}\n")))
}

/// Translates Grok's own tools to the names that `step::describe` knows.
fn describe_call(update: &Value) -> Option<String> {
    let input = &update["rawInput"];
    match input["variant"].as_str() {
        Some("SearchTool") => None,
        Some("ReadFile") => step::describe("Read", &json!({ "file_path": input["target_file"] })),
        Some("SearchReplace") => step::describe("Edit", input),
        Some("ListDir") => Some("Looking through a folder".to_owned()),
        Some("MCPTool") | None if input["tool_name"].is_string() => {
            step::describe(input["tool_name"].as_str()?, &input["tool_input"])
        }
        Some(tool) => step::describe(tool, input),
        None => match update["kind"].as_str()? {
            "search" => step::describe("WebSearch", input),
            // Only the title says which page it is.
            "fetch" => step::describe("WebFetch", &json!({ "url": update["title"] })),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Choice, Provider};

    fn arguments(full_access: bool, control: bool) -> String {
        let request = Request {
            question: String::new(),
            conversation: String::new(),
            computer_audio: String::new(),
            live_chat: String::new(),
            seriousness: 100,
            screen: Vec::new(),
            control,
            full_access,
            provider: Provider::Grok,
            choice: Choice::default_for(Provider::Grok),
        };
        let command = call(&request, "").command;
        let arguments: Vec<_> = command
            .get_args()
            .filter_map(|part| part.to_str())
            .collect();
        arguments.join(" ")
    }

    #[test]
    fn only_full_access_approves_everything() {
        for control in [false, true] {
            assert!(arguments(true, control).contains("--always-approve"));
            assert!(!arguments(false, control).contains("--always-approve"));
        }
    }

    #[test]
    fn the_mouse_and_keyboard_follow_control_even_with_full_access() {
        assert!(arguments(true, false).contains("--deny MCPTool(input__*)"));
        assert!(!arguments(true, true).contains("--deny MCPTool(input__*)"));
        assert!(arguments(true, true).contains("--deny MCPTool(input__input_resume)"));
    }

    fn dialog() -> Dialog {
        Dialog {
            content: json!([{ "type": "text", "text": "Why?" }]),
            session: Arc::default(),
            has_answered: false,
            has_waiting: false,
        }
    }

    #[test]
    fn says_where_current_pictures_are_right_before_them() {
        let shot = |is_current| Shot {
            screen: "screen 1 of 2 from the left".into(),
            area: Area {
                left: -3840,
                top: 0,
                width: 3840,
                height: 2160,
            },
            at: chrono::Local::now(),
            is_current,
            jpeg: Vec::new().into(),
        };
        let mut request = Request {
            question: String::new(),
            conversation: String::new(),
            computer_audio: String::new(),
            live_chat: String::new(),
            seriousness: 100,
            screen: vec![shot(false), shot(true)],
            control: true,
            full_access: false,
            provider: Provider::Grok,
            choice: Choice::default_for(Provider::Grok),
        };
        let types = |request: &Request| -> Vec<String> {
            let content = content(request, "Click it.");
            let blocks = content.as_array().unwrap().iter();
            blocks
                .map(|block| block["type"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(types(&request), ["image", "text", "image", "text"]);
        let place = content(&request, "")[1]["text"].to_string();
        assert!(place.contains("x = -3840 + 3840 * u, y = 0 + 2160 * v"));

        request.control = false;
        assert_eq!(types(&request), ["image", "image", "text"]);
    }

    #[test]
    fn asks_once_the_session_has_started() {
        let mut dialog = dialog();
        assert_eq!(dialog.hear(r#"{"id":1,"result":{}}"#), None);
        let Some(Event::Reply(reply)) = dialog.hear(r#"{"id":2,"result":{"sessionId":"abc"}}"#)
        else {
            panic!("no question");
        };
        assert!(reply.contains("session/prompt") && reply.contains("Why?"));
        let session = Arc::get_mut(&mut dialog.session).unwrap().take();
        assert_eq!(session, Some("abc".into()));
    }

    #[test]
    fn reads_the_answer_and_its_end() {
        let mut dialog = dialog();
        let text = r#"{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Can"}}}}"#;
        assert_eq!(dialog.hear(text), Some(Event::Text("Can".into())));
        let thought = r#"{"method":"session/update","params":{"update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"The"}}}}"#;
        assert_eq!(dialog.hear(thought), Some(Event::Text("\n".into())));
        let end = r#"{"id":3,"result":{"stopReason":"end_turn"}}"#;
        assert_eq!(dialog.hear(end), Some(Event::Finished(Ok(()))));
        let error = r#"{"id":2,"error":{"code":-32000,"message":"Not signed in"}}"#;
        assert_eq!(
            dialog.hear(error),
            Some(Event::Finished(Err("Not signed in".into())))
        );
    }

    #[test]
    fn reads_a_step_when_a_tool_starts() {
        let update = |status: Value| {
            let input = json!({ "tool_name": "input__input_click", "tool_input": { "x": 1 } });
            let update =
                json!({ "sessionUpdate": "tool_call_update", "rawInput": input, "status": status });
            json!({ "method": "session/update", "params": { "update": update } }).to_string()
        };
        let step = Event::Step("Using the mouse and keyboard".into());
        assert_eq!(dialog().hear(&update(Value::Null)), Some(step));
        assert_eq!(dialog().hear(&update("completed".into())), None);
    }

    #[test]
    fn describes_its_own_tools() {
        for (update, step) in [
            (
                json!({ "kind": "search", "rawInput": { "query": "rust news" } }),
                Some("Searching the web for “rust news”"),
            ),
            (
                json!({ "kind": "fetch", "title": "https://example.com", "rawInput": null }),
                Some("Reading example.com"),
            ),
            (
                json!({ "kind": "other", "rawInput": { "variant": "SearchTool", "query": "WebFetch" } }),
                None,
            ),
            (
                json!({ "rawInput": { "variant": "Bash", "command": "echo hi", "description": "Say hi" } }),
                Some("Running a command: Say hi"),
            ),
            (
                json!({ "rawInput": { "variant": "ReadFile", "target_file": r"C:\notes\todo.md" } }),
                Some("Reading todo.md"),
            ),
            (
                json!({ "rawInput": { "variant": "MCPTool", "tool_name": "stealth-fetch__fetch", "tool_input": { "url": "https://example.com" } } }),
                Some("Reading example.com"),
            ),
        ] {
            assert_eq!(describe_call(&update).as_deref(), step, "{update}");
        }
    }

    #[test]
    fn finishes_once_nothing_is_waiting_for_an_answer() {
        let queue = |entries: Value| {
            json!({ "method": "_x.ai/queue/changed", "params": { "entries": entries } }).to_string()
        };
        let update = json!({ "sessionUpdate": "turn_completed" });
        let completed =
            json!({ "method": "_x.ai/session_notification", "params": { "update": update } })
                .to_string();
        let mut dialog = dialog();
        assert_eq!(dialog.hear(&queue(json!([{ "text": "Also this" }]))), None);
        let gap = Some(Event::Text("\n".into()));
        assert_eq!(dialog.hear(r#"{"id":3,"result":{}}"#), gap);
        assert_eq!(dialog.hear(&queue(json!([]))), None);
        assert_eq!(dialog.hear(&completed), Some(Event::Finished(Ok(()))));
    }

    #[test]
    fn refuses_whatever_grok_asks_for() {
        let request = r#"{"id":"7","method":"session/request_permission","params":{}}"#;
        let Some(Event::Reply(reply)) = dialog().hear(request) else {
            panic!("no refusal");
        };
        assert!(reply.contains("error") && reply.contains(r#""id":"7""#));
    }
}
