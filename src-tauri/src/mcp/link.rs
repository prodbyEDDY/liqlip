//! The way from an agent's process to the app: a named pipe on Windows, a socket elsewhere. One
//! connection is one question and one answer, a line of JSON each; the app never waits for work
//! here, the agent's process asks again. No network port is opened.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::model::{TranscriptError, TranscriptSegment, TranscriptState};

/// An app that hangs must not hang the agent. Longer than a busy computer needs to answer.
const PATIENCE: Duration = Duration::from_secs(15);
/// Nothing asked here is longer than a path.
const LONGEST: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    Start { path: String },
    /// `text` = with what was recognised
    Look { id: String, text: bool },
    Stop { id: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// `fresh` = this question put it into the queue; else it was there already
    Started { id: String, fresh: bool },
    File(File),
    Stopped,
    /// Switched off in the settings.
    Off,
    /// No such file: removed by the user, or the app was restarted.
    Unknown,
    /// The app is another version and does not know the question.
    Puzzled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    pub state: TranscriptState,
    pub error: Option<TranscriptError>,
    pub done_ms: i64,
    pub duration_ms: i64,
    /// files to be worked off before it
    pub ahead: usize,
    pub segments: Vec<TranscriptSegment>,
}

#[derive(Debug, PartialEq)]
pub enum Fault {
    NotRunning,
    /// It runs, but this process may not talk to it (one of the two is elevated).
    Denied,
    Broken(String),
}

/// Blocking, at most [`PATIENCE`].
pub fn ask(question: &Ask) -> Result<Answer, Fault> {
    let line = serde_json::to_string(question).map_err(|e| Fault::Broken(e.to_string()))? + "\n";
    let (tx, rx) = mpsc::channel();
    // A read of a pipe has no timeout of its own; a thread that is left behind ends with the process.
    std::thread::spawn(move || {
        let _ = tx.send(exchange(&line));
    });
    match rx.recv_timeout(PATIENCE) {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(e)) => Err(match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => Fault::NotRunning,
            io::ErrorKind::PermissionDenied => Fault::Denied,
            _ => Fault::Broken(e.to_string()),
        }),
        Err(_) => Err(Fault::Broken("no answer".into())),
    }
}

fn exchange(line: &str) -> io::Result<Answer> {
    let end = system::connect()?;
    (&end).write_all(line.as_bytes())?;
    let mut answer = String::new();
    BufReader::new(&end).read_line(&mut answer)?;
    Ok(serde_json::from_str(&answer)?)
}

/// The app: answers from now on, on threads of its own.
pub fn listen(answer: impl Fn(Ask) -> Answer + Send + Sync + 'static) -> io::Result<()> {
    let answer = Arc::new(answer);
    system::listen(move |end| {
        let answer = answer.clone();
        let spawned = std::thread::Builder::new().name("liqlip-mcp-answer".into()).spawn(move || {
            if serve(&end, &*answer).is_ok() {
                system::finish(&end);
            }
        });
        if let Err(e) = spawned {
            crate::logx::warn("mcp", &format!("thread: {e}"));
        }
    })
}

fn serve<S>(end: &S, answer: &(dyn Fn(Ask) -> Answer + Send + Sync)) -> io::Result<()>
where
    for<'a> &'a S: Read + Write,
{
    let mut line = String::new();
    if BufReader::new(end.take(LONGEST)).read_line(&mut line)? == 0 {
        return Ok(()); // somebody only looked whether we are here
    }
    let reply = serde_json::from_str(&line).map_or(Answer::Puzzled, answer);
    let mut end = end;
    end.write_all((serde_json::to_string(&reply)? + "\n").as_bytes())
}

/// The data folder of the app, for a process without Tauri (`app_data_dir` of `lib.rs`).
pub fn data_dir() -> Option<PathBuf> {
    const ID: &str = "com.liqlip.app";
    #[cfg(windows)]
    return std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(ID));
    #[cfg(target_os = "macos")]
    return std::env::home_dir().map(|h| h.join("Library/Application Support").join(ID));
    #[cfg(not(any(windows, target_os = "macos")))]
    return std::env::home_dir().map(|h| h.join(".local/share").join(ID));
}

/// https://learn.microsoft.com/windows/win32/ipc/named-pipes
#[cfg(windows)]
mod system {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::FromRawHandle;
    use std::time::{Duration, Instant};

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::GetCurrentProcessId;

    /// Pipes are shared by everybody who is signed in, Liqlip runs once for each of them.
    fn name() -> String {
        let mut session = 0;
        // SAFETY: a plain call that fills `session`; on failure it stays 0 on both sides.
        let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
        // A test must not meet the Liqlip of the developer.
        let test = if cfg!(test) { format!(".test{}", std::process::id()) } else { String::new() };
        format!(r"\\.\pipe\com.liqlip.app.mcp.{session}{test}")
    }

    pub fn connect() -> io::Result<File> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            // Whoever is at the other end may know who we are, not act for us.
            match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name()) {
                // Between a caller and the next free end.
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                other => return other,
            }
        }
    }

    /// The default rights of a pipe: the user, administrators and the system. Everybody else may at
    /// most read, and there is nothing to read without a question.
    fn end(name: &[u16], first: bool) -> io::Result<File> {
        let access = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
        let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // SAFETY: `name` ends with a zero and lives through the call.
        let handle = unsafe { CreateNamedPipeW(PCWSTR(name.as_ptr()), access, mode, PIPE_UNLIMITED_INSTANCES, 64 * 1024, 4 * 1024, 0, None) };
        if handle.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the handle is ours alone; the file closes it.
        Ok(unsafe { File::from_raw_handle(handle.0) })
    }

    pub fn listen(taken: impl Fn(File) + Send + 'static) -> io::Result<()> {
        let name: Vec<u16> = name().encode_utf16().chain([0]).collect();
        let mut free = end(&name, true)?;
        std::thread::Builder::new().name("liqlip-mcp".into()).spawn(move || loop {
            use std::os::windows::io::AsRawHandle;
            // SAFETY: a handle that is open for as long as `free` lives; blocking, no OVERLAPPED.
            let came = unsafe { ConnectNamedPipe(HANDLE(free.as_raw_handle()), None) };
            // Somebody who came before the call, or came and went, is served like anybody else.
            let ok = came.is_ok() || came.is_err_and(|e| [ERROR_PIPE_CONNECTED, ERROR_NO_DATA].iter().any(|c| e.code() == c.to_hresult()));
            let next = loop {
                match end(&name, false) {
                    Ok(next) => break next,
                    Err(e) => {
                        crate::logx::warn("mcp", &format!("pipe: {e}"));
                        std::thread::sleep(Duration::from_secs(5));
                    }
                }
            };
            let caller = std::mem::replace(&mut free, next);
            if ok {
                taken(caller);
            }
        })?;
        Ok(())
    }

    /// Closing a pipe throws away what the other side has not read yet; this waits for it
    /// (`FlushFileBuffers`).
    pub fn finish(end: &File) {
        let _ = end.sync_all();
    }
}

#[cfg(unix)]
mod system {
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::time::Duration;

    fn path() -> io::Result<PathBuf> {
        super::data_dir().map(|d| d.join("mcp.sock")).ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    pub fn connect() -> io::Result<UnixStream> {
        UnixStream::connect(path()?)
    }

    pub fn listen(taken: impl Fn(UnixStream) + Send + 'static) -> io::Result<()> {
        let path = path()?;
        // Left by the last run: the app runs once, so nobody is behind it.
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        std::thread::Builder::new().name("liqlip-mcp".into()).spawn(move || loop {
            match listener.accept() {
                Ok((caller, _)) => taken(caller),
                Err(e) => {
                    crate::logx::warn("mcp", &format!("socket: {e}"));
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        })?;
        Ok(())
    }

    pub fn finish(_: &UnixStream) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_question_one_answer() {
        let there = Answer::Started { id: "a-1".into(), fresh: true };
        let (reply, asked) = (there.clone(), Arc::new(parking_lot::Mutex::new(Vec::new())));
        let seen = asked.clone();
        let answer = move |q: Ask| {
            seen.lock().push(q);
            reply.clone()
        };
        let mut wire = Wire::new("{\"start\":{\"path\":\"C:\\\\Видео\\\\a.mp4\"}}\n");
        serve(&wire, &answer).unwrap();
        assert_eq!(*asked.lock(), [Ask::Start { path: r"C:\Видео\a.mp4".into() }]);
        assert_eq!(serde_json::from_slice::<Answer>(&wire.written()).unwrap(), there);

        let mut wire = Wire::new("{\"dance\":{}}\n");
        serve(&wire, &answer).unwrap();
        assert_eq!(serde_json::from_slice::<Answer>(&wire.written()).unwrap(), Answer::Puzzled, "a newer agent process");
        let mut wire = Wire::new("");
        serve(&wire, &answer).unwrap();
        assert!(wire.written().is_empty());
    }

    struct Wire(parking_lot::Mutex<(io::Cursor<Vec<u8>>, Vec<u8>)>);
    impl Wire {
        fn new(input: &str) -> Wire {
            Wire(parking_lot::Mutex::new((io::Cursor::new(input.into()), Vec::new())))
        }
        fn written(&mut self) -> Vec<u8> {
            self.0.get_mut().1.clone()
        }
    }
    impl Read for &Wire {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.lock().0.read(buf)
        }
    }
    impl Write for &Wire {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().1.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// The real pipe (or socket): several callers at once, an answer larger than its buffer.
    #[test]
    #[cfg(windows)]
    fn callers_do_not_wait_for_each_other() {
        let long = "я".repeat(200_000);
        let file = File {
            name: long.clone(),
            state: TranscriptState::Done,
            error: None,
            done_ms: 1,
            duration_ms: 1,
            ahead: 0,
            segments: Vec::new(),
        };
        assert_eq!(ask(&Ask::Stop { id: String::new() }), Err(Fault::NotRunning));
        listen(move |_| Answer::File(file.clone())).unwrap();
        let callers: Vec<_> = (0..12).map(|_| std::thread::spawn(|| ask(&Ask::Look { id: "a-1".into(), text: true }))).collect();
        for c in callers {
            let Ok(Answer::File(f)) = c.join().unwrap() else { panic!("no answer") };
            assert_eq!(f.name, long);
        }
        assert!(listen(|_| Answer::Off).is_err(), "the name is taken");
    }
}
