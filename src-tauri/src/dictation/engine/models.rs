//! The model list: catalog + state on disk + the download queue, and its commands.

use super::catalog::{self, Entry};
use super::download::{self, Control, Fail, Want};
use super::files;
use crate::model::{SttModel, SttModelProgress, SttModelState};
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;

const PARALLEL: usize = 2;
/// `dictation:model` at most five times a second per model.
const EMIT_EVERY: Duration = Duration::from_millis(200);

type Emit = Box<dyn Fn(&SttModelProgress) + Send + Sync>;

pub struct Downloads {
    root: PathBuf,
    liquid_tools: Option<PathBuf>,
    catalog: &'static [Entry],
    emit: Emit,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// Only models with something to say beyond the disk: queued, running, paused or failed.
    jobs: HashMap<&'static str, Job>,
    queue: VecDeque<&'static str>,
    running: usize,
}

struct Job {
    control: Arc<Control>,
    /// Has a thread, which may still be winding down after a pause or a cancel.
    running: bool,
    state: SttModelState,
    received: u64,
    speed: u64,
    error: Option<String>,
}

impl Downloads {
    pub fn new(root: PathBuf, liquid_tools: Option<PathBuf>, catalog: &'static [Entry], emit: Emit) -> Arc<Self> {
        files::sweep(&root);
        Arc::new(Self { root, liquid_tools, catalog, emit, inner: Mutex::default() })
    }

    fn entry(&self, id: &str) -> Result<&'static Entry, String> {
        self.catalog.iter().find(|e| e.id == id).ok_or_else(|| "unknown_model".into())
    }

    pub fn progress(&self, entry: &Entry) -> SttModelProgress {
        let make = |state, received: u64, speed: u64, error| SttModelProgress {
            id: entry.id.into(),
            state,
            received_bytes: received as i64,
            size_bytes: entry.size() as i64,
            bytes_per_sec: speed as i64,
            error,
        };
        if let Some(j) = self.inner.lock().jobs.get(entry.id) {
            return make(j.state, j.received, j.speed, j.error.clone());
        }
        if files::is_ready(&self.root, entry) {
            return make(SttModelState::Ready, entry.size(), 0, None);
        }
        match files::received(&files::partial_dir(&self.root, entry.id), entry.files) {
            0 => make(SttModelState::None, 0, 0, None),
            n => make(SttModelState::Paused, n, 0, None),
        }
    }

    pub fn list(&self) -> Vec<SttModel> {
        let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
        self.catalog
            .iter()
            .map(|e| {
                let p = self.progress(e);
                SttModel {
                    id: p.id,
                    name: e.name.into(),
                    family: e.family,
                    languages: own(e.languages),
                    language_count: e.language_count,
                    size_bytes: p.size_bytes,
                    streaming: e.streaming,
                    punctuation: e.punctuation,
                    gpu: e.arch.gpu(),
                    recommended: e.recommended,
                    accuracy: e.accuracy,
                    speed: e.speed,
                    license: e.license.into(),
                    source_url: e.source_url.into(),
                    note_en: e.note_en.into(),
                    note_ru: e.note_ru.into(),
                    reused: p.state == SttModelState::Ready && files::is_reused(&self.root, e.id),
                    state: p.state,
                    received_bytes: p.received_bytes,
                    bytes_per_sec: p.bytes_per_sec,
                    error: p.error,
                }
            })
            .collect()
    }

    fn tell(&self, entry: &Entry) {
        (self.emit)(&self.progress(entry));
    }

    /// Start, resume or retry. Two models download at once, the others wait in line.
    pub fn download(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let entry = self.entry(id)?;
        {
            let mut inner = self.inner.lock();
            let received = files::received(&files::partial_dir(&self.root, entry.id), entry.files);
            let ready = files::is_ready(&self.root, entry);
            match inner.jobs.get_mut(entry.id) {
                // The thread has not stopped yet (or never had to): it goes on, or `settle`
                // starts it again.
                Some(j) if j.running => {
                    j.control.set(Want::Run);
                    if matches!(j.state, SttModelState::Paused | SttModelState::None) {
                        j.state = SttModelState::Downloading;
                    }
                }
                Some(j) if j.state == SttModelState::Downloading => {}
                _ if ready => {}
                _ => {
                    let job = Job {
                        control: Arc::new(Control::new()),
                        running: false,
                        state: SttModelState::Downloading,
                        received,
                        speed: 0,
                        error: None,
                    };
                    inner.jobs.insert(entry.id, job);
                    inner.queue.push_back(entry.id);
                    self.pump(&mut inner);
                }
            }
        }
        self.tell(entry);
        Ok(())
    }

    /// Keep the partial files.
    pub fn pause(&self, id: &str) -> Result<(), String> {
        let entry = self.entry(id)?;
        {
            let mut inner = self.inner.lock();
            inner.queue.retain(|q| *q != entry.id);
            if let Some(j) = inner.jobs.get_mut(entry.id).filter(|j| j.error.is_none()) {
                j.control.set(Want::Pause);
                j.state = SttModelState::Paused;
                j.speed = 0;
            }
        }
        self.tell(entry);
        Ok(())
    }

    /// Stop and delete the partial files.
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let entry = self.entry(id)?;
        let mut mine = true;
        {
            let mut inner = self.inner.lock();
            inner.queue.retain(|q| *q != entry.id);
            match inner.jobs.get_mut(entry.id) {
                // The thread deletes them once it has closed the file.
                Some(j) if j.running => {
                    j.control.set(Want::Cancel);
                    (j.state, j.received, j.speed) = (SttModelState::None, 0, 0);
                    mine = false;
                }
                _ => {
                    inner.jobs.remove(entry.id);
                }
            }
        }
        let removed = if mine { files::remove_partial(&self.root, entry.id) } else { Ok(()) };
        self.tell(entry);
        removed.map_err(|_| "io".into())
    }

    /// Delete a downloaded model; the caller has unloaded it.
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let entry = self.entry(id)?;
        let removed = files::remove(&self.root, entry.id);
        self.tell(entry);
        removed.map_err(|_| "io".into())
    }

    /// App exit: ask every thread to stop. Partial files are valid at any moment, so nobody waits.
    pub fn stop(&self) {
        let mut inner = self.inner.lock();
        inner.queue.clear();
        for j in inner.jobs.values() {
            j.control.set(Want::Pause);
        }
    }

    fn pump(self: &Arc<Self>, inner: &mut Inner) {
        while inner.running < PARALLEL {
            let Some(id) = inner.queue.pop_front() else { return };
            let (Some(job), Ok(entry)) = (inner.jobs.get_mut(id), self.entry(id)) else { continue };
            let (me, control) = (self.clone(), job.control.clone());
            let thread = std::thread::Builder::new().name("model-download".into()).spawn(move || {
                let work = std::panic::AssertUnwindSafe(|| me.run(entry, &control));
                let result = std::panic::catch_unwind(work).unwrap_or(Err(Fail::Io));
                me.settle(entry, &control, result);
            });
            if thread.is_ok() {
                job.running = true;
                inner.running += 1;
            } else {
                (job.state, job.error) = (SttModelState::Error, Some(Fail::Io.code()));
            }
        }
    }

    fn run(&self, entry: &'static Entry, control: &Control) -> Result<(), Fail> {
        let mut last = Instant::now();
        let mut mark: Option<(Instant, u64)> = None;
        let mut speed = 0u64;
        let mut was_verifying = false;
        let mut on = |received: u64, verifying: bool| {
            let now = Instant::now();
            // Bytes read back from the disk are not download speed.
            match mark {
                Some((since, from)) if !verifying && received >= from => {
                    let elapsed = now - since;
                    if elapsed >= Duration::from_secs(1) {
                        let current = ((received - from) as f64 / elapsed.as_secs_f64()) as u64;
                        speed = if speed == 0 { current } else { (speed + current) / 2 };
                        mark = Some((now, received));
                    }
                }
                _ => mark = (!verifying).then_some((now, received)),
            }
            if now - last < EMIT_EVERY && verifying == was_verifying {
                return;
            }
            (last, was_verifying) = (now, verifying);
            {
                let mut inner = self.inner.lock();
                let Some(j) = inner.jobs.get_mut(entry.id).filter(|_| control.get() == Want::Run) else { return };
                j.state = if verifying { SttModelState::Verifying } else { SttModelState::Downloading };
                (j.received, j.speed) = (received, if verifying { 0 } else { speed });
            }
            self.tell(entry);
        };

        let partial = files::partial_dir(&self.root, entry.id);
        std::fs::create_dir_all(&partial)?;
        let reused = match &self.liquid_tools {
            Some(dir) => files::reuse(dir, entry, &partial, control, &mut on)?,
            None => false,
        };
        download::fetch(&download::client()?, entry.files, &partial, control, &mut on)?;
        files::finish(&self.root, entry, reused)?;
        Ok(())
    }

    /// The thread is done. What the user asked for last wins over how it ended.
    fn settle(self: &Arc<Self>, entry: &'static Entry, control: &Control, result: Result<(), Fail>) {
        let mut cleaned = false;
        loop {
            if !cleaned && (control.get() == Want::Cancel || result == Err(Fail::Cancelled)) {
                let removed = if result.is_ok() { files::remove(&self.root, entry.id) } else { files::remove_partial(&self.root, entry.id) };
                if let Err(e) = removed {
                    crate::logx::warn("models", &format!("{}: partial files stay ({:?})", entry.id, e.raw_os_error()));
                }
                cleaned = true;
            }
            let mut inner = self.inner.lock();
            let want = control.get();
            if want == Want::Cancel && !cleaned {
                continue;
            }
            inner.running -= 1;
            let received = files::received(&files::partial_dir(&self.root, entry.id), entry.files);
            let mut again = false;
            if let Some(j) = inner.jobs.get_mut(entry.id) {
                j.running = false;
                (j.received, j.speed) = (received, 0);
                match result {
                    _ if want == Want::Cancel => j.state = SttModelState::None,
                    Ok(()) if !cleaned => j.state = SttModelState::Ready,
                    // Resumed or started anew before the thread had noticed the stop.
                    Ok(()) | Err(Fail::Paused | Fail::Cancelled) if want == Want::Run => {
                        j.state = SttModelState::Downloading;
                        again = true;
                    }
                    Err(fail) if want == Want::Run => {
                        crate::logx::warn("models", &format!("{}: {}", entry.id, fail.code()));
                        (j.state, j.error) = (SttModelState::Error, Some(fail.code()));
                    }
                    _ => j.state = SttModelState::Paused,
                }
                if matches!(j.state, SttModelState::Ready | SttModelState::None) {
                    inner.jobs.remove(entry.id);
                }
            }
            if again {
                inner.queue.push_back(entry.id);
            }
            self.pump(&mut inner);
            break;
        }
        self.tell(entry);
    }
}

static DOWNLOADS: OnceLock<Arc<Downloads>> = OnceLock::new();

fn downloads(app: &AppHandle) -> Result<Arc<Downloads>, String> {
    if let Some(d) = DOWNLOADS.get() {
        return Ok(d.clone());
    }
    let root = files::models_root(app).ok_or("failed: no data folder")?;
    let handle = app.clone();
    let emit: Emit = Box::new(move |p| crate::events::dictation_model(&handle, p));
    Ok(DOWNLOADS.get_or_init(|| Downloads::new(root, files::liquid_tools_models(app), catalog::CATALOG, emit)).clone())
}

/// Where a model is now. Touches the disk.
pub fn state(app: &AppHandle, entry: &Entry) -> SttModelState {
    downloads(app).map_or(SttModelState::None, |d| d.progress(entry).state)
}

/// Start or go on with a download.
pub fn start(app: &AppHandle, entry: &Entry) -> Result<(), String> {
    downloads(app)?.download(entry.id)
}

/// App exit: stop the downloads, keeping the partial files (called from `engine::stop`).
pub fn stop() {
    if let Some(d) = DOWNLOADS.get() {
        d.stop();
    }
}

/// Everything here touches the disk: off the async workers.
async fn on_disk<T: Send + 'static>(app: AppHandle, f: impl FnOnce(Arc<Downloads>) -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || downloads(&app).map(f)).await.map_err(|e| format!("failed: {e}"))?
}

// ── Commands (ARCHITECTURE §9.6) ────────────────────────────────────────────

/// The catalog with the state on disk.
#[tauri::command]
pub async fn dictation_models(app: AppHandle) -> Result<Vec<SttModel>, String> {
    on_disk(app, |d| d.list()).await
}

/// Start or resume a download.
#[tauri::command]
pub async fn dictation_model_download(app: AppHandle, id: String) -> Result<(), String> {
    on_disk(app, move |d| d.download(&id)).await?
}

/// Pause, keeping partial files.
#[tauri::command]
pub async fn dictation_model_pause(app: AppHandle, id: String) -> Result<(), String> {
    on_disk(app, move |d| d.pause(&id)).await?
}

/// Stop and delete partial files.
#[tauri::command]
pub async fn dictation_model_cancel(app: AppHandle, id: String) -> Result<(), String> {
    on_disk(app, move |d| d.cancel(&id)).await?
}

/// Delete a downloaded model.
#[tauri::command]
pub async fn dictation_model_delete(app: AppHandle, id: String) -> Result<(), String> {
    // The loaded model keeps its files open.
    if super::dictation_engine_status(app.clone()).await.is_ok_and(|s| s.model.as_deref() == Some(id.as_str())) {
        super::dictation_engine_unload(app.clone()).await?;
    }
    on_disk(app, move |d| d.delete(&id)).await?
}

/// Open the models folder.
#[tauri::command]
pub async fn dictation_models_folder(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = files::models_root(&app).ok_or("failed: no data folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("failed: {e}"))?;
    app.opener().open_path(dir.to_string_lossy().into_owned(), None::<&str>).map_err(|e| format!("failed: {e}"))
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
