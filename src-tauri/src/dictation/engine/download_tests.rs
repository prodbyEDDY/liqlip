//! Downloads against a small local HTTP server that misbehaves on request.

use super::*;
use crate::dictation::engine::catalog::{Arch, RemoteFile};
use crate::model::SttFamily;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(windows)]
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const BIG: usize = 3 << 20;

#[derive(Clone, Copy)]
enum Act {
    Serve,
    /// Send this many bytes of the body, then hang up.
    Drop(usize),
    Status(u16),
    IgnoreRange,
    Corrupt,
    /// 64 KB every 10 ms.
    Slow,
}

struct Server {
    url: String,
    /// (path, start of the range)
    log: Arc<Mutex<Vec<(String, usize)>>>,
    open: Arc<AtomicUsize>,
    most_open: Arc<AtomicUsize>,
}

fn body(path: &str) -> Vec<u8> {
    let (seed, size) = if path.ends_with("tokens.txt") { (7u64, 900) } else { (path.len() as u64, BIG) };
    let mut x = seed + 1;
    (0..size)
        .map(|_| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (x >> 56) as u8
        })
        .collect()
}

/// `act(n, path)` — what to do with the n-th request (from 0).
fn serve(act: impl Fn(usize, &str) -> Act + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let s = Server { url, log: Arc::default(), open: Arc::default(), most_open: Arc::default() };
    let (log, open, most, act) = (s.log.clone(), s.open.clone(), s.most_open.clone(), Arc::new(act));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (log, open, most, act) = (log.clone(), open.clone(), most.clone(), act.clone());
            std::thread::spawn(move || {
                most.fetch_max(open.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                let _ = answer(stream, &log, &*act);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    s
}

fn answer(mut stream: TcpStream, log: &Mutex<Vec<(String, usize)>>, act: &dyn Fn(usize, &str) -> Act) -> std::io::Result<()> {
    let mut path = String::new();
    let mut range = None;
    for line in BufReader::new(stream.try_clone()?).lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some(rest) = line.strip_prefix("GET ") {
            path = rest.split(' ').next().unwrap().to_string();
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
            range = value.trim_end_matches('-').parse::<usize>().ok();
        }
    }
    let n = {
        let mut log = log.lock();
        log.push((path.clone(), range.unwrap_or(0)));
        log.len() - 1
    };
    let act = act(n, &path);
    if let Act::Status(code) = act {
        return write!(stream, "HTTP/1.1 {code} X\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    }
    let mut data = body(&path);
    let total = data.len();
    let from = if matches!(act, Act::IgnoreRange) { 0 } else { range.unwrap_or(0) };
    if matches!(act, Act::Corrupt) {
        data[total / 2] ^= 1;
    }
    let rest = &data[from..];
    if from > 0 {
        write!(stream, "HTTP/1.1 206 X\r\nContent-Range: bytes {from}-{}/{total}\r\n", total - 1)?;
    } else {
        write!(stream, "HTTP/1.1 200 X\r\n")?;
    }
    write!(stream, "Content-Length: {}\r\nConnection: close\r\n\r\n", rest.len())?;
    match act {
        Act::Drop(bytes) => stream.write_all(&rest[..bytes.min(rest.len())]),
        Act::Slow => rest.chunks(64 << 10).try_for_each(|c| {
            std::thread::sleep(Duration::from_millis(10));
            stream.write_all(c)
        }),
        _ => stream.write_all(rest),
    }
}

struct Kit {
    dir: PathBuf,
    downloads: Arc<Downloads>,
    catalog: &'static [Entry],
    events: Arc<Mutex<Vec<SttModelProgress>>>,
}

impl Drop for Kit {
    fn drop(&mut self) {
        self.downloads.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn entry(url: &str, id: &'static str) -> Entry {
    let files = ["model.onnx", "tokenizer/tokens.txt"].map(|name| {
        let path = format!("/{id}/{name}");
        let data = body(&path);
        let mut h = Sha256::new();
        h.update(&data);
        RemoteFile { name, url: leak(format!("{url}{path}")), sha256: leak(download::hex(h)), size: data.len() as u64 }
    });
    Entry {
        id,
        name: id,
        family: SttFamily::Other,
        arch: Arch::NemoCtc,
        files: Box::leak(Box::new(files)),
        languages: &["en"],
        language_count: 1,
        takes_language: false,
        streaming: false,
        punctuation: false,
        recommended: false,
        accuracy: 3,
        speed: 3,
        license: "MIT",
        source_url: "https://example.com",
        note_en: "",
        note_ru: "",
    }
}

/// Models `m1`…`m4` in a folder with a Cyrillic name; Liquid Tools' folder is next to it.
fn kit(server: &Server) -> Kit {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("liqlip модели {}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let catalog: &'static [Entry] = Box::leak(["m1", "m2", "m3", "m4"].map(|id| entry(&server.url, id)).into());
    let mut kit = Kit { downloads: Downloads::new(dir.join("models"), None, catalog, Box::new(|_| ())), dir, catalog, events: Arc::default() };
    kit.restart();
    kit
}

impl Kit {
    fn root(&self) -> PathBuf {
        self.dir.join("models")
    }

    fn partial(&self, name: &str) -> PathBuf {
        files::partial_dir(&self.root(), "m1").join(name)
    }

    /// A new process over the same folder.
    fn restart(&mut self) {
        let events = self.events.clone();
        self.downloads = Downloads::new(self.root(), Some(self.dir.join("liquid")), self.catalog, Box::new(move |p| events.lock().push(p.clone())));
    }

    fn get(&self, id: &str) -> SttModel {
        self.downloads.list().into_iter().find(|m| m.id == id).unwrap()
    }

    fn wait(&self, id: &str, what: &str, ok: impl Fn(&SttModel) -> bool) -> SttModel {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let m = self.get(id);
            if ok(&m) {
                return m;
            }
            assert!(Instant::now() < until, "{id} never became {what}: {:?} {} {:?}", m.state, m.received_bytes, m.error);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn run(&self, id: &str) -> SttModel {
        self.downloads.download(id).unwrap();
        self.wait(id, "finished", |m| matches!(m.state, SttModelState::Ready | SttModelState::Error))
    }

    fn idle(&self) {
        let until = Instant::now() + Duration::from_secs(20);
        while self.downloads.inner.lock().running > 0 {
            assert!(Instant::now() < until, "threads never stopped");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn assert_intact(&self, id: &str) {
        for name in ["model.onnx", "tokenizer/tokens.txt"] {
            assert!(std::fs::read(self.root().join(id).join(name)).unwrap() == body(&format!("/{id}/{name}")), "{id}/{name}");
        }
        assert!(!files::partial_dir(&self.root(), id).exists());
    }
}

#[test]
fn downloads_and_becomes_ready() {
    let s = serve(|_, _| Act::Serve);
    let k = kit(&s);
    assert_eq!(k.get("m1").state, SttModelState::None);
    let m = k.run("m1");
    assert_eq!((m.state, m.error, m.reused), (SttModelState::Ready, None, false));
    assert_eq!(m.received_bytes, m.size_bytes);
    k.assert_intact("m1");
    let left: Vec<_> = std::fs::read_dir(k.root().join("m1")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 3, "no marks left behind: {left:?}");
    k.idle();
    assert_eq!(k.events.lock().last().unwrap().state, SttModelState::Ready);
    // Once more is a no-op.
    k.downloads.download("m1").unwrap();
    assert_eq!(s.log.lock().len(), 2);
    assert!(k.downloads.download("nope").is_err());
}

#[test]
fn continues_after_dropped_connections() {
    let s = serve(|n, _| if n < 3 { Act::Drop(700_000) } else { Act::Serve });
    let k = kit(&s);
    assert_eq!(k.run("m1").state, SttModelState::Ready);
    k.assert_intact("m1");
    let starts: Vec<_> = s.log.lock().iter().take(4).map(|(_, from)| *from).collect();
    assert_eq!(starts, [0, 700_000, 1_400_000, 2_100_000]);
}

#[test]
fn an_unfinished_download_is_paused_after_a_restart() {
    let s = serve(|_, _| Act::Serve);
    let k = kit(&s);
    std::fs::create_dir_all(k.partial("")).unwrap();
    std::fs::write(k.partial("model.onnx"), &body("/m1/model.onnx")[..1_000_000]).unwrap();
    let m = k.get("m1");
    assert_eq!((m.state, m.received_bytes), (SttModelState::Paused, 1_000_000));
    assert_eq!(k.run("m1").state, SttModelState::Ready);
    k.assert_intact("m1");
    assert_eq!(s.log.lock()[0].1, 1_000_000);
}

#[test]
fn a_damaged_prefix_is_downloaded_again() {
    let s = serve(|_, _| Act::Serve);
    let k = kit(&s);
    std::fs::create_dir_all(k.partial("")).unwrap();
    std::fs::write(k.partial("model.onnx"), vec![0u8; 1_000_000]).unwrap();
    assert_eq!(k.run("m1").state, SttModelState::Ready);
    k.assert_intact("m1");
    let starts: Vec<_> = s.log.lock().iter().map(|(_, from)| *from).collect();
    assert_eq!(starts, [1_000_000, 0, 0]);
}

#[test]
fn a_wrong_hash_is_an_error_and_can_be_retried() {
    let s = serve(|n, _| if n == 0 { Act::Corrupt } else { Act::Serve });
    let k = kit(&s);
    let m = k.run("m1");
    assert_eq!((m.state, m.error.as_deref()), (SttModelState::Error, Some("checksum")));
    assert!(!k.partial("model.onnx").exists() && !k.root().join("m1").exists());
    assert_eq!(k.run("m1").state, SttModelState::Ready);
    k.assert_intact("m1");
}

#[test]
fn a_server_that_ignores_ranges_restarts_the_file() {
    let s = serve(|n, _| if n == 0 { Act::Drop(500_000) } else { Act::IgnoreRange });
    let k = kit(&s);
    assert_eq!(k.run("m1").state, SttModelState::Ready);
    k.assert_intact("m1");
}

#[test]
fn busy_servers_are_retried_and_missing_files_are_not() {
    let s = serve(|n, path| match n {
        _ if path.starts_with("/m2") => Act::Status(404),
        _ if path.starts_with("/m3") => Act::Status(500),
        0 => Act::Status(429),
        1 => Act::Status(503),
        _ => Act::Serve,
    });
    let k = kit(&s);
    assert_eq!(k.run("m1").state, SttModelState::Ready);
    let before = s.log.lock().len();
    assert_eq!(k.run("m2").error.as_deref(), Some("http_404"));
    assert_eq!(s.log.lock().len(), before + 1);
    assert_eq!(k.run("m3").error.as_deref(), Some("http_500"));
}

#[test]
fn no_server_is_a_network_error() {
    let s = serve(|_, _| Act::Drop(0));
    let k = kit(&s);
    assert_eq!(k.run("m1").error.as_deref(), Some("network"));
}

#[test]
fn pauses_resumes_and_cancels() {
    let s = serve(|_, _| Act::Slow);
    let mut k = kit(&s);
    k.downloads.download("m1").unwrap();
    k.wait("m1", "under way", |m| m.received_bytes > 200_000);
    k.downloads.pause("m1").unwrap();
    assert_eq!(k.get("m1").state, SttModelState::Paused);
    k.idle();
    let got = k.get("m1").received_bytes;
    assert!(got > 200_000 && got < BIG as i64);

    // Paused survives a restart; resuming before a thread has stopped does not lose anything.
    k.restart();
    assert_eq!((k.get("m1").state, k.get("m1").received_bytes), (SttModelState::Paused, got));
    k.downloads.download("m1").unwrap();
    k.downloads.pause("m1").unwrap();
    k.downloads.download("m1").unwrap();
    assert_eq!(k.wait("m1", "ready", |m| m.state == SttModelState::Ready).error, None);
    k.assert_intact("m1");
    assert!(s.log.lock().iter().any(|(_, from)| *from as i64 == got));

    k.downloads.download("m2").unwrap();
    k.wait("m2", "under way", |m| m.received_bytes > 100_000);
    k.downloads.cancel("m2").unwrap();
    assert_eq!(k.get("m2").state, SttModelState::None);
    k.idle();
    assert_eq!((k.get("m2").state, k.get("m2").received_bytes), (SttModelState::None, 0));
    assert!(!files::partial_dir(&k.root(), "m2").exists());

    // Cancel, then change one's mind at once.
    k.downloads.download("m3").unwrap();
    k.wait("m3", "under way", |m| m.received_bytes > 100_000);
    k.downloads.cancel("m3").unwrap();
    k.downloads.download("m3").unwrap();
    k.wait("m3", "ready", |m| m.state == SttModelState::Ready);
    k.assert_intact("m3");
}

#[test]
fn two_at_once_and_the_rest_wait() {
    let s = serve(|_, _| Act::Slow);
    let k = kit(&s);
    for id in ["m1", "m2", "m3", "m4"] {
        k.downloads.download(id).unwrap();
        assert_eq!(k.get(id).state, SttModelState::Downloading);
    }
    // One in line can be cancelled without having started.
    k.downloads.cancel("m4").unwrap();
    for id in ["m1", "m2", "m3"] {
        k.wait(id, "ready", |m| m.state == SttModelState::Ready);
        k.assert_intact(id);
    }
    assert_eq!(s.most_open.load(Ordering::SeqCst), 2);
    assert_eq!(k.get("m4").state, SttModelState::None);
    // At most five events a second per model, plus the changes of state.
    let events = k.events.lock().iter().filter(|p| p.id == "m1").count();
    assert!(events < 20, "{events} events");
}

fn install_liquid_tools(k: &Kit, name: &str, data: &[u8]) -> PathBuf {
    let dir = k.dir.join("liquid").join("some-model").join("int8");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), data).unwrap();
    std::fs::write(dir.join(".complete"), "rev").unwrap();
    dir.join(name)
}

#[test]
fn takes_the_files_of_liquid_tools() {
    let s = serve(|_, _| Act::Serve);
    let k = kit(&s);
    let theirs = install_liquid_tools(&k, "encoder-model.int8.onnx", &body("/m1/model.onnx"));
    let m = k.run("m1");
    assert_eq!((m.state, m.reused), (SttModelState::Ready, true));
    k.assert_intact("m1");
    assert_eq!(s.log.lock().iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["/m1/tokenizer/tokens.txt"], "only the missing file");
    k.downloads.delete("m1").unwrap();
    assert_eq!(k.get("m1").state, SttModelState::None);
    assert!(!k.root().join("m1").exists());
    assert!(std::fs::read(theirs).unwrap() == body("/m1/model.onnx"));
}

#[test]
fn a_different_file_of_the_same_size_is_not_taken() {
    let s = serve(|_, _| Act::Serve);
    let k = kit(&s);
    let theirs = install_liquid_tools(&k, "model.onnx", &vec![1u8; BIG]);
    let m = k.run("m1");
    assert_eq!((m.state, m.reused), (SttModelState::Ready, false));
    k.assert_intact("m1");
    assert!(std::fs::read(theirs).unwrap() == vec![1u8; BIG]);
}

/// Without `FILE_SHARE_DELETE`, as an antivirus or a memory-mapped model holds it.
#[cfg(windows)]
fn hold(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap()
}

#[cfg(windows)]
#[test]
fn a_model_in_use_is_deleted_at_the_next_start() {
    let s = serve(|_, _| Act::Serve);
    let mut k = kit(&s);
    k.run("m1");
    let held = hold(&k.root().join("m1").join("model.onnx"));
    k.downloads.delete("m1").unwrap();
    assert_eq!(k.get("m1").state, SttModelState::None);
    drop(held);
    k.restart();
    assert!(!k.root().join("m1").exists());
}

#[cfg(windows)]
#[test]
fn a_file_held_for_a_moment_does_not_break_the_download() {
    let s = serve(|_, _| Act::Slow);
    let k = kit(&s);
    k.downloads.download("m1").unwrap();
    k.wait("m1", "under way", |m| m.received_bytes > 100_000);
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(3).open(k.partial("model.onnx")).unwrap()
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1200));
        drop(held);
    });
    assert_eq!(k.wait("m1", "finished", |m| m.state != SttModelState::Downloading).state, SttModelState::Ready);
    k.assert_intact("m1");
}

#[test]
fn checks_the_disk_before_downloading() {
    let s = serve(|_, _| Act::Serve);
    let file: &'static [RemoteFile] = Box::leak(Box::new([RemoteFile { name: "model.onnx", url: leak(format!("{}/x", s.url)), sha256: "", size: 1 << 50 }]));
    let dir = std::env::temp_dir().join(format!("liqlip-full-{}", std::process::id()));
    let r = download::fetch(&download::client().unwrap(), file, &dir, &Control::new(), &mut |_, _| ());
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(r, Err(Fail::DiskFull));
    assert!(s.log.lock().is_empty());
}
