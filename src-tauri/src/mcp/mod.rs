//! Files to text for the AI agents on this computer (docs/mcp.md): an MCP server over stdio.
//!
//! An agent starts `liqlip --mcp` by itself, one process for each session (`server`). That process
//! answers what the agent asks about the tools; a file goes to the app through `link`, which puts
//! it into the queue of `transcribe` (`host`). The app is started when it is not running
//! (`launch`). `agents` writes Liqlip into the settings of the agents, so nobody has to.

mod agents;
pub mod host;
mod launch;
mod link;
mod server;
mod text;

pub use host::start;

/// `liqlip --mcp`: the process of an agent.
const FLAG: &str = "--mcp";
/// `liqlip --mcp-forget`: the uninstaller takes Liqlip out of the settings of the agents
/// (`windows/hooks.nsh`).
const FORGET: &str = "--mcp-forget";
/// The app is started for an agent: when it turns out to be running already, no window opens.
const BACKGROUND: &str = "--background";

/// `true` when this process was started for one of the two and has done its work.
pub fn run_if_asked() -> bool {
    match std::env::args().nth(1).as_deref() {
        Some(FLAG) => server::main(),
        Some(FORGET) => agents::forget(),
        _ => return false,
    }
    true
}

/// A second launch that wants nothing but the app to be there.
pub fn is_background(args: &[String]) -> bool {
    args.iter().any(|a| a == BACKGROUND)
}
