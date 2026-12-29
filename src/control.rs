use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::json;

/// A local MCP server whose tools the AI may use while it is in control of the computer.
pub struct Server {
    pub name: &'static str,
    pub url: &'static str,
}

pub const INPUT: Server = Server {
    name: "input",
    url: "http://127.0.0.1:47805/mcp",
};
pub const SCREENSHOT: Server = Server {
    name: "screenshot",
    url: "http://127.0.0.1:47806/mcp",
};
pub const SERVERS: [Server; 2] = [INPUT, SCREENSHOT];

/// The tool that lets input continue after the user touched the mouse or keyboard. The AI never gets it,
/// because it could then overrule the user.
pub const RESUME_TOOL: &str = "input_resume";

/// Lets input continue after an earlier interruption. Only for a new request by the user.
pub fn rearm() -> Result<()> {
    const TIMEOUT: Duration = Duration::from_secs(5);
    let call = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": RESUME_TOOL, "arguments": {} },
    });
    ureq::post(INPUT.url)
        .config()
        .timeout_global(Some(TIMEOUT))
        .build()
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .send(call.to_string())
        .with_context(|| {
            format!(
                "Could not reach the input MCP server at {}. Is it running?",
                INPUT.url
            )
        })?;
    Ok(())
}
