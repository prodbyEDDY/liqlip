//! The app's side: answers the processes of the agents and keeps Liqlip in their settings.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use tauri::{AppHandle, Manager};

use super::link::{self, Answer, Ask, File};
use super::agents;
use crate::model::{McpAgent, McpAgentLink, McpStatus};
use crate::{logx, settings, transcribe};

/// The start of the app has better things to do.
const FIRST: Duration = Duration::from_secs(5);
/// An agent installed meanwhile gets Liqlip without a restart of either.
const EVERY: Duration = Duration::from_secs(30 * 60);

pub fn start(app: &AppHandle) {
    let handle = app.clone();
    if let Err(e) = link::listen(move |question| answer(&handle, question)) {
        logx::warn("mcp", &format!("listen: {e}"));
    }

    let (tx, rx) = mpsc::channel();
    settings::subscribe(app, move |old, new| {
        if old.mcp != new.mcp || old.general.onboarding_done != new.general.onboarding_done {
            let _ = tx.send(());
        }
    });
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("liqlip-mcp-agents".into()).spawn(move || {
        let mut wait = FIRST;
        while rx.recv_timeout(wait) != Err(RecvTimeoutError::Disconnected) {
            connect(&app, None);
            wait = EVERY;
        }
    });
    if let Err(e) = spawned {
        logx::warn("mcp", &format!("thread: {e}"));
    }
}

fn answer(app: &AppHandle, question: Ask) -> Answer {
    if !settings::get(app).mcp.enabled {
        return Answer::Off;
    }
    match question {
        Ask::Start { path } => {
            let (id, fresh) = transcribe::add_for_agent(app, PathBuf::from(path));
            Answer::Started { id: told(id), fresh }
        }
        Ask::Look { id, text } => match meant(&id).and_then(|id| transcribe::look(id, text)) {
            Some((t, ahead)) => Answer::File(File {
                name: t.name,
                state: t.state,
                error: t.error,
                done_ms: t.done_ms,
                duration_ms: t.duration_ms,
                ahead,
                segments: t.segments,
            }),
            None => Answer::Unknown,
        },
        Ask::Stop { id } => match meant(&id) {
            Some(id) => {
                transcribe::stop(app, id);
                Answer::Stopped
            }
            None => Answer::Unknown,
        },
    }
}

/// Files are counted from 1 in every run of the app; an agent that comes back after a restart must
/// not get the text of another file.
fn run() -> &'static str {
    static RUN: OnceLock<String> = OnceLock::new();
    RUN.get_or_init(|| format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())))
}

fn told(id: u32) -> String {
    format!("{}-{id}", run())
}

fn meant(id: &str) -> Option<u32> {
    id.strip_prefix(run())?.strip_prefix('-')?.parse().ok()
}

/// One pass over the agents. `again` = the user wants Liqlip back in this one.
fn connect(app: &AppHandle, again: Option<McpAgent>) -> Vec<McpAgentLink> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock();
    let s = settings::get(app);
    let (Some(homes), Ok(data), Some(exe)) = (agents::Homes::of_user(), app.path().app_data_dir(), exe()) else {
        logx::warn("mcp", "no home folder or program path");
        return Vec::new();
    };
    #[cfg(target_os = "macos")]
    let stays = crate::autostart::in_place();
    #[cfg(not(target_os = "macos"))]
    let stays = true;
    // The onboarding comes first; a debug build is not what the agents should start.
    let look_only = cfg!(debug_assertions) || !stays || !s.general.onboarding_done;
    agents::sync(&homes, &data, &agents::Wish { on: s.mcp.enabled, look_only, again, exe: &exe })
}

fn exe() -> Option<String> {
    std::env::current_exe().ok()?.into_os_string().into_string().ok()
}

async fn status(app: AppHandle, again: Option<McpAgent>) -> Result<McpStatus, String> {
    let work = move || McpStatus { agents: connect(&app, again), config: agents::sample(&exe().unwrap_or_default()) };
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| format!("failed: {e}"))
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// Looks at the agents, and connects what has to be connected.
#[tauri::command]
pub async fn mcp_status(app: AppHandle) -> Result<McpStatus, String> {
    status(app, None).await
}

/// Puts Liqlip back into the settings of an agent it was taken out of.
#[tauri::command]
pub async fn mcp_connect(app: AppHandle, agent: McpAgent) -> Result<McpStatus, String> {
    status(app, Some(agent)).await
}
