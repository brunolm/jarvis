use serde_json::Value;

use crate::control::{INPUT, SCREENSHOT};

/// Says in a few words what an AI does with a tool, or nothing if that would not mean anything to the user.
/// Tools of MCP servers are named `server__tool`, with or without `mcp__` before it.
pub fn describe(tool: &str, input: &Value) -> Option<String> {
    let text = |key: &str| input[key].as_str().filter(|text| !text.trim().is_empty());
    let step = match tool {
        "ToolSearch" | "TodoWrite" => return None,
        "WebSearch" => format!("Searching the web for “{}”", text("query")?),
        "WebFetch" => format!("Reading {}", site(text("url")?)),
        "Agent" | "Task" => format!("Started a helper: {}", text("description")?),
        "Bash" | "PowerShell" => match text("description") {
            Some(description) => format!("Running a command: {description}"),
            None => "Running a command".to_owned(),
        },
        "Read" => format!("Reading {}", file_name(text("file_path")?)),
        "Edit" | "Write" => format!("Changing {}", file_name(text("file_path")?)),
        "Grep" | "Glob" => format!("Searching files for “{}”", text("pattern")?),
        "Skill" => format!("Using the skill {}", text("skill")?),
        _ => match tool.trim_start_matches("mcp__").split_once("__") {
            Some((server, tool)) => describe_server_tool(server, tool, input),
            None => format!("Using {}", words(tool)),
        },
    };
    Some(shorten(&step))
}

fn describe_server_tool(server: &str, tool: &str, input: &Value) -> String {
    if server == INPUT.name {
        return "Using the mouse and keyboard".to_owned();
    }
    if server == SCREENSHOT.name {
        return match input["target"].as_str() {
            Some(target) => format!("Looking for {target}"),
            None => "Looking at the screen".to_owned(),
        };
    }
    if let Some(url) = input["url"].as_str() {
        return format!("Reading {}", site(url));
    }
    let server = words(server);
    match input["query"].as_str() {
        Some(query) => format!("Searching {server} for “{query}”"),
        None => format!("Using {server}: {}", words(tool)),
    }
}

fn site(url: &str) -> &str {
    let address = url.split_once("://").map_or(url, |(_, address)| address);
    let host = address.split(['/', '?', '#']).next().unwrap_or(address);
    host.trim_start_matches("www.")
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn words(name: &str) -> String {
    name.replace(['_', '-'], " ")
}

/// Keeps it to about one line.
fn shorten(text: &str) -> String {
    const MAX_CHARS: usize = 110;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= MAX_CHARS {
        return text;
    }
    let start: String = text.chars().take(MAX_CHARS).collect();
    format!("{}…", start.trim_end())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn describes_what_tools_do() {
        for (tool, input, step) in [
            (
                "WebSearch",
                json!({ "query": "rust version" }),
                "Searching the web for “rust version”",
            ),
            (
                "WebFetch",
                json!({ "url": "https://www.python.org/downloads/?a=b" }),
                "Reading python.org",
            ),
            (
                "Agent",
                json!({ "description": "Compare prices", "prompt": "Long" }),
                "Started a helper: Compare prices",
            ),
            ("Bash", json!({ "command": "ls" }), "Running a command"),
            (
                "Read",
                json!({ "file_path": r"C:\notes\todo.md" }),
                "Reading todo.md",
            ),
            (
                "mcp__stealth-fetch__fetch",
                json!({ "url": "https://example.com" }),
                "Reading example.com",
            ),
            (
                "mcp__toggl__list_projects",
                json!({}),
                "Using toggl: list projects",
            ),
            (
                "input__input_click",
                json!({ "x": 1, "y": 2 }),
                "Using the mouse and keyboard",
            ),
            (
                "screenshot__find_on_screen",
                json!({ "target": "the New Tab button" }),
                "Looking for the New Tab button",
            ),
        ] {
            assert_eq!(describe(tool, &input).as_deref(), Some(step), "{tool}");
        }
    }

    #[test]
    fn leaves_out_what_means_nothing_to_the_user() {
        assert_eq!(describe("ToolSearch", &json!({ "query": "x" })), None);
        assert_eq!(describe("WebSearch", &json!({})), None);
    }

    #[test]
    fn keeps_steps_short() {
        let step = describe("WebSearch", &json!({ "query": "é\n".repeat(300) })).unwrap();
        assert!(step.chars().count() <= 111 && step.ends_with('…'));
        assert!(!step.contains('\n'));
    }
}
