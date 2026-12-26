//! The finished file. It always lies in the screenshot folder; from there it goes the way of a
//! screenshot: history, clipboard, the card in the corner.

use crate::model::{DragOutcome, RecordFileAction};
use crate::paste::{dragout, writer};
use parking_lot::Mutex;
use std::path::PathBuf;
use tauri::AppHandle;

/// The recordings of this run: a page names one by its number, never by a path.
static FILES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

#[derive(Clone)]
struct Entry {
    path: PathBuf,
    clip: Option<i64>,
}

#[cfg(windows)]
pub fn deliver(app: &AppHandle, ctx: &crate::screenshot::session::Context, monitor: &str, film: super::Film) {
    use crate::model::{HudKind, ShotAdded, ShotAfterCapture, ShotVideo};
    use crate::screenshot::{commit, files, qao};
    use crate::{logx, picker};

    let path = film.path.to_string_lossy().into_owned();
    // The clipboard first, as with a screenshot: Ctrl+V at once gives the film.
    if ctx.settings.copy {
        if let Err(e) = copy(&path) {
            logx::warn("record", &format!("clipboard: {e}"));
            picker::hud::show(app, HudKind::CopyFailed, None);
        }
    }
    let clip = crate::capture::store_file(app, &path, ctx.source.clone()).unwrap_or_else(|e| {
        logx::warn("record", &format!("history: {e}"));
        None
    });
    let id = {
        let mut files = FILES.lock();
        files.push(Entry { path: film.path, clip });
        files.len() as i64
    };
    if ctx.settings.after_capture == ShotAfterCapture::None {
        return;
    }
    let still = commit::encode_png(film.still.width, film.still.height, &film.still.rgba).and_then(|png| files::write_temp(&png));
    let temp_path = still.map_err(|e| logx::warn("record", &format!("still: {e}"))).ok();
    let video = ShotVideo { id, path: path.clone(), duration_ms: film.duration_ms, width: film.width, height: film.height };
    qao::show_added(app, ShotAdded { clip: None, saved_path: Some(path), temp_path, monitor: monitor.to_string(), error: None, video: Some(video) });
}

fn copy(path: &str) -> Result<(), String> {
    writer::write(&writer::encode_files(&[path.to_string()])).map_err(|e| e.to_command_error())
}

pub async fn act(app: AppHandle, id: i64, action: RecordFileAction) -> Result<Option<DragOutcome>, String> {
    use tauri_plugin_opener::OpenerExt;
    let entry = usize::try_from(id - 1).ok().and_then(|i| FILES.lock().get(i).cloned()).ok_or_else(|| format!("not_found: recording {id}"))?;
    if !entry.path.is_file() {
        return Err("not_found: the file is gone".into());
    }
    let path = entry.path.to_string_lossy().into_owned();
    match action {
        RecordFileAction::Copy => copy(&path)?,
        RecordFileAction::Open => app.opener().open_path(path, None::<&str>).map_err(|e| format!("failed: {e}"))?,
        RecordFileAction::Reveal => app.opener().reveal_item_in_dir(path).map_err(|e| format!("failed: {e}"))?,
        RecordFileAction::Delete => {
            recycle(&path)?;
            if let Some(clip) = entry.clip {
                crate::store::commands::clips_delete(app, vec![clip]).await?;
            }
        }
        RecordFileAction::Drag => return dragout::drag_out(app, dragout::DragContent::Paths { paths: vec![path], image: false }).await.map(Some),
    }
    Ok(None)
}

/// Into the Recycle Bin: a recording cannot be made again.
#[cfg(windows)]
fn recycle(path: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // A list of names: each ends with a zero, the list with another one.
    let from: Vec<u16> = path.encode_utf16().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    // SAFETY: the structure and the list live through the call.
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(format!("failed: delete: {r:#x}"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn recycle(path: &str) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| format!("failed: {e}"))
}
