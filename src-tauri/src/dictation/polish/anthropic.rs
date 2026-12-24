//! Anthropic Messages API over blocking reqwest. One client for the whole app keeps the TLS
//! connection warm. Requests run on their own threads: the caller polls, so Escape and the
//! deadline never wait for the network.
//!
//! Neither the text, the answer nor the key is ever logged or put into an error.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use reqwest::blocking::{Client, ClientBuilder};
use reqwest::header::HeaderValue;
use serde_json::{json, Value};

const BASE_URL: &str = "https://api.anthropic.com";
const API_VERSION: &str = "2026-10-21";
/// Parallel requests for one dictation.
const LANES: usize = 8;
const POLL: Duration = Duration::from_millis(15);
/// A retry with less time left than this cannot succeed.
const MIN_ATTEMPT: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudError {
    Key,
    Forbidden,
    Model,
    Credits,
    RateLimited,
    Overloaded,
    Network,
    Timeout,
    /// The request was refused by the API (400, 413).
    Request,
    /// 5xx.
    Server,
    /// An answer that cannot be used: garbage, cut off, a refusal, a comment.
    Answer,
    Cancelled,
}

impl CloudError {
    /// The code for the UI and the log.
    pub fn code(self) -> &'static str {
        match self {
            CloudError::Key => "invalid: key",
            CloudError::Forbidden => "failed: forbidden",
            CloudError::Model => "failed: model",
            CloudError::Credits => "failed: credits",
            CloudError::RateLimited => "busy: rate_limited",
            CloudError::Overloaded => "busy: overloaded",
            CloudError::Network => "failed: network",
            CloudError::Timeout => "failed: timeout",
            CloudError::Request => "failed: request",
            CloudError::Server => "failed: server",
            CloudError::Answer => "failed: answer",
            CloudError::Cancelled => "failed: cancelled",
        }
    }
}

/// What all parts of one dictation share.
pub struct Request {
    pub key: String,
    pub model: String,
    pub system: String,
}

/// One user message and the longest answer to it.
pub struct Part {
    pub user: String,
    pub max_tokens: u32,
}

#[derive(Clone)]
pub struct Api {
    client: Client,
    base: String,
}

fn builder() -> ClientBuilder {
    // No redirects: the key header must not follow one to another host.
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(4))
        .pool_idle_timeout(Duration::from_secs(300))
        .tcp_keepalive(Duration::from_secs(30))
}

/// The shared client. Not on an async runtime thread (reqwest blocking).
pub fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let client = builder().https_only(true).build().ok()?;
        Some(Api { client, base: BASE_URL.into() })
    })
    .as_ref()
}

impl Api {
    /// Open the connection ahead of the request: no key, no text, no tokens. Repeated calls
    /// within a minute do nothing.
    pub fn prewarm(&self) {
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        {
            let mut last = LAST.lock();
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
                return;
            }
            *last = Some(Instant::now());
        }
        if self.connect().is_err() {
            *LAST.lock() = None;
        }
    }

    fn connect(&self) -> reqwest::Result<()> {
        // Any status will do; HEAD has no body, so the connection goes back to the pool.
        self.client.head(&self.base).timeout(Duration::from_secs(5)).send().map(drop)
    }

    /// Answers to all parts, in order, or the first error. Blocks up to `timeout`; returns
    /// within milliseconds once `cancelled` (requests under way are abandoned).
    pub fn ask(
        &self,
        request: Request,
        parts: Vec<Part>,
        timeout: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<String>, CloudError> {
        let deadline = Instant::now() + timeout;
        let total = parts.len();
        let request = Arc::new(request);
        let stop = Arc::new(AtomicBool::new(false));
        let queue = Arc::new(Mutex::new(parts.into_iter().enumerate()));
        let (tx, rx) = mpsc::channel();
        for _ in 0..total.min(LANES) {
            let (api, request, stop, queue, tx) =
                (self.clone(), request.clone(), stop.clone(), queue.clone(), tx.clone());
            std::thread::Builder::new()
                .name("liqlip-polish".into())
                .spawn(move || loop {
                    let next = queue.lock().next();
                    let Some((i, part)) = next.filter(|_| !stop.load(Ordering::Relaxed)) else { return };
                    let result = api.ask_one(&request, &part, deadline, &stop);
                    if tx.send((i, result)).is_err() {
                        return;
                    }
                })
                .map_err(|_| CloudError::Network)?;
        }
        drop(tx);

        let mut answers = vec![String::new(); total];
        let mut left = total;
        let result = loop {
            if left == 0 {
                break Ok(answers);
            }
            if cancelled() {
                break Err(CloudError::Cancelled);
            }
            if Instant::now() >= deadline {
                break Err(CloudError::Timeout);
            }
            match rx.recv_timeout(POLL) {
                Ok((i, Ok(text))) => {
                    answers[i] = text;
                    left -= 1;
                }
                Ok((_, Err(e))) => break Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(CloudError::Answer),
            }
        };
        stop.store(true, Ordering::Relaxed);
        result
    }

    /// One request with at most one quick retry (429, 5xx, a broken connection).
    fn ask_one(&self, request: &Request, part: &Part, deadline: Instant, stop: &AtomicBool) -> Result<String, CloudError> {
        let body = body(request, part);
        let left = || deadline.saturating_duration_since(Instant::now());
        let first = match self.post(&request.key, &body, left()) {
            Ok(v) => return answer(&v),
            Err(f) => f,
        };
        let Some(delay) = first.retry_in.filter(|d| *d + MIN_ATTEMPT < left()) else { return Err(first.error) };
        let until = Instant::now() + delay;
        while Instant::now() < until {
            if stop.load(Ordering::Relaxed) {
                return Err(CloudError::Cancelled);
            }
            std::thread::sleep(POLL.min(until.saturating_duration_since(Instant::now())));
        }
        answer(&self.post(&request.key, &body, left()).map_err(|f| f.error)?)
    }

    /// Check the key, the credit and the model: `max_tokens: 0` processes a one-word prompt and
    /// generates nothing.
    pub fn check(&self, key: &str, model: &str, timeout: Duration) -> Result<(), CloudError> {
        let body = json!({ "model": model, "max_tokens": 0, "messages": [{ "role": "user", "content": "Hi" }] });
        self.post(key, &body, timeout).map(drop).map_err(|f| f.error)
    }

    fn post(&self, key: &str, body: &Value, timeout: Duration) -> Result<Value, Failure> {
        let mut secret = HeaderValue::from_str(key).map_err(|_| Failure::last(CloudError::Key))?;
        secret.set_sensitive(true);
        let response = self
            .client
            .post(format!("{}/v1/messages", self.base))
            .header("x-api-key", secret)
            .header("anthropic-version", API_VERSION)
            .timeout(timeout)
            .json(body)
            .send()
            .map_err(|e| Failure::transport(&e))?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|s| (0.0..3600.0).contains(s))
            .map(Duration::from_secs_f32);
        let bytes = response.bytes().map_err(|e| Failure::transport(&e))?;
        let value: Option<Value> = serde_json::from_slice(&bytes).ok();
        if (200..300).contains(&status) {
            return value.ok_or(Failure::last(CloudError::Answer));
        }
        Err(Failure::status(status, value.as_ref(), retry_after))
    }
}

struct Failure {
    error: CloudError,
    /// `None` = a retry cannot help.
    retry_in: Option<Duration>,
}

impl Failure {
    fn last(error: CloudError) -> Failure {
        Failure { error, retry_in: None }
    }

    fn transport(e: &reqwest::Error) -> Failure {
        if e.is_timeout() {
            // A connection that cannot be opened is "no network", not a slow answer.
            Failure::last(if e.is_connect() { CloudError::Network } else { CloudError::Timeout })
        } else {
            Failure { error: CloudError::Network, retry_in: Some(Duration::from_millis(100)) }
        }
    }

    /// platform.claude.com/docs/en/api/errors: by status and `error.details.error_code`,
    /// never by the message.
    fn status(status: u16, body: Option<&Value>, retry_after: Option<Duration>) -> Failure {
        let code = body.and_then(|b| b.pointer("/error/details/error_code")).and_then(Value::as_str);
        let kind = body.and_then(|b| b.pointer("/error/type")).and_then(Value::as_str);
        let soon = Some(retry_after.unwrap_or(Duration::from_millis(400)));
        match status {
            _ if kind == Some("billing_error") => Failure::last(CloudError::Credits),
            401 => Failure::last(CloudError::Key),
            402 => Failure::last(CloudError::Credits),
            403 => Failure::last(CloudError::Forbidden),
            404 => Failure::last(CloudError::Model),
            // The monthly spend cap is a 429 that no retry will lift.
            429 if code == Some("enforced_spend_limit_reached") => Failure::last(CloudError::Credits),
            429 => Failure { error: CloudError::RateLimited, retry_in: soon },
            529 => Failure { error: CloudError::Overloaded, retry_in: soon },
            500.. => Failure { error: CloudError::Server, retry_in: soon },
            _ => Failure::last(CloudError::Request),
        }
    }
}

fn body(request: &Request, part: &Part) -> Value {
    let mut body = json!({
        "model": request.model,
        "max_tokens": part.max_tokens,
        // Cached when long enough (512 tokens on Haiku 5.5); a shorter prefix is ignored.
        "system": [{ "type": "text", "text": request.system, "cache_control": { "type": "ephemeral" } }],
        "messages": [{ "role": "user", "content": part.user }],
    });
    // Thinking is on by default and counts as output; `low` lets the model skip it here.
    if supports_effort(&request.model) {
        body["output_config"] = json!({ "effort": "low" });
    }
    body
}

/// These models answer `effort` with a 400.
fn supports_effort(model: &str) -> bool {
    !["claude-3", "claude-haiku-4", "claude-sonnet-4-5", "claude-sonnet-4-0", "claude-opus-4-0", "claude-opus-4-1"]
        .iter()
        .any(|p| model.starts_with(p))
}

/// The text of a finished message. Blocks are read by type: `thinking` may come first.
fn answer(v: &Value) -> Result<String, CloudError> {
    if !matches!(v["stop_reason"].as_str(), Some("end_turn" | "stop_sequence")) {
        return Err(CloudError::Answer); // max_tokens, refusal, …
    }
    let blocks = v["content"].as_array().ok_or(CloudError::Answer)?;
    Ok(blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect())
}

/// A scripted HTTP server on 127.0.0.1 in place of the API.
#[cfg(test)]
pub mod mock {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::AtomicUsize;

    pub enum Reply {
        Status(u16, &'static str, String),
        /// Keep the connection open and say nothing.
        Hang,
        /// Close without an answer.
        Drop,
    }

    pub struct Server {
        pub api: Api,
        pub requests: Arc<Mutex<Vec<String>>>,
        pub connections: Arc<AtomicUsize>,
    }

    /// `reply(n, request)` — n counts from 0.
    pub fn serve(reply: impl Fn(usize, &str) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let connections = Arc::new(AtomicUsize::new(0));
        let reply = Arc::new(reply);
        let (seen, count) = (requests.clone(), connections.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                count.fetch_add(1, Ordering::SeqCst);
                let (seen, reply) = (seen.clone(), reply.clone());
                std::thread::spawn(move || connection(stream, &seen, &*reply));
            }
        });
        let client = builder().no_proxy().build().unwrap();
        Server { api: Api { client, base }, requests, connections }
    }

    fn connection(mut s: TcpStream, seen: &Mutex<Vec<String>>, reply: &dyn Fn(usize, &str) -> Reply) {
        while let Some(request) = read_request(&mut s) {
            let n = {
                let mut seen = seen.lock();
                seen.push(request.clone());
                seen.len() - 1
            };
            match reply(n, &request) {
                Reply::Status(code, headers, body) => {
                    let head = request.starts_with("HEAD");
                    let text = format!(
                        "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n{headers}\r\n{}",
                        body.len(),
                        if head { "" } else { &body }
                    );
                    if s.write_all(text.as_bytes()).is_err() {
                        return;
                    }
                }
                Reply::Hang => std::thread::sleep(Duration::from_secs(20)),
                Reply::Drop => return,
            }
        }
    }

    fn read_request(s: &mut TcpStream) -> Option<String> {
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
                let len = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .map_or(0, |v| v.trim().parse::<usize>().unwrap());
                if data.len() >= end + 4 + len {
                    return Some(String::from_utf8_lossy(&data).into_owned());
                }
            }
            match s.read(&mut buf) {
                Ok(n) if n > 0 => data.extend_from_slice(&buf[..n]),
                _ => return None,
            }
        }
    }

    pub fn message(text: &str, stop: &str) -> Reply {
        let body = json!({
            "type": "message", "role": "assistant", "stop_reason": stop,
            "content": [{ "type": "thinking", "thinking": "", "signature": "x" }, { "type": "text", "text": text }],
        });
        Reply::Status(200, "", body.to_string())
    }

    pub fn error(status: u16, headers: &'static str, kind: &str, code: Option<&str>) -> Reply {
        let details = code.map_or(Value::Null, |c| json!({ "error_code": c }));
        let body = json!({ "type": "error", "error": { "type": kind, "message": "m", "details": details } });
        Reply::Status(status, headers, body.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::mock::*;
    use super::*;

    const NEVER: &dyn Fn() -> bool = &|| false;

    fn request() -> Request {
        Request { key: "test-key".into(), model: "claude-haiku-5-5".into(), system: "SYS".into() }
    }

    fn part(user: &str) -> Part {
        Part { user: user.into(), max_tokens: 2100 }
    }

    fn ask(s: &Server, secs: f32) -> Result<Vec<String>, CloudError> {
        s.api.ask(request(), vec![part("hello")], Duration::from_secs_f32(secs), NEVER)
    }

    #[test]
    fn sends_a_valid_request_and_reads_text_blocks() {
        let s = serve(|_, _| message("Привет.", "end_turn"));
        assert_eq!(ask(&s, 5.0), Ok(vec!["Привет.".into()]));
        let raw = s.requests.lock()[0].clone();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        let head = head.to_lowercase();
        assert!(head.starts_with("post /v1/messages http/1.1"));
        assert!(head.contains("x-api-key: test-key"));
        assert!(head.contains("anthropic-version: 2026-10-21"));
        assert!(head.contains("content-type: application/json"));
        let v: Value = serde_json::from_str(body).unwrap();
        assert_eq!(v["model"], "claude-haiku-5-5");
        assert_eq!(v["max_tokens"], 2100);
        assert_eq!(v["output_config"]["effort"], "low");
        assert_eq!(v["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(v["messages"], json!([{ "role": "user", "content": "hello" }]));
        for removed in ["temperature", "top_p", "top_k", "thinking"] {
            assert!(v.get(removed).is_none());
        }
    }

    #[test]
    fn older_models_get_no_effort() {
        assert!(supports_effort("claude-haiku-5-5") && supports_effort("claude-sonnet-5-6"));
        assert!(!supports_effort("claude-haiku-4-5"));
    }

    #[test]
    fn the_connection_is_reused_after_prewarm() {
        let s = serve(|_, r| if r.starts_with("HEAD") { Reply::Status(404, "", "x".into()) } else { message("ok", "end_turn") });
        s.api.connect().unwrap();
        assert!(!s.requests.lock()[0].to_lowercase().contains("x-api-key"));
        ask(&s, 5.0).unwrap();
        ask(&s, 5.0).unwrap();
        assert_eq!(s.connections.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn final_errors_are_not_retried() {
        for (status, kind, code, want) in [
            (401, "authentication_error", None, CloudError::Key),
            (402, "billing_error", None, CloudError::Credits),
            (403, "permission_error", None, CloudError::Forbidden),
            (404, "not_found_error", None, CloudError::Model),
            (400, "invalid_request_error", None, CloudError::Request),
            (429, "rate_limit_error", Some("enforced_spend_limit_reached"), CloudError::Credits),
        ] {
            let s = serve(move |_, _| error(status, "", kind, code));
            assert_eq!(ask(&s, 5.0), Err(want), "{status}");
            assert_eq!(s.requests.lock().len(), 1, "{status}");
        }
    }

    #[test]
    fn one_quick_retry() {
        for status in [429, 529, 500] {
            let s = serve(move |n, _| if n == 0 { error(status, "", "x", None) } else { message("ok", "end_turn") });
            assert_eq!(ask(&s, 5.0), Ok(vec!["ok".into()]), "{status}");
        }
        for (status, want) in [(429, CloudError::RateLimited), (529, CloudError::Overloaded), (503, CloudError::Server)] {
            let s = serve(move |_, _| error(status, "", "x", None));
            assert_eq!(ask(&s, 5.0), Err(want));
            assert_eq!(s.requests.lock().len(), 2, "exactly one retry");
        }
    }

    #[test]
    fn no_retry_that_would_not_fit() {
        let s = serve(|_, _| error(429, "retry-after: 30\r\n", "rate_limit_error", None));
        let t = Instant::now();
        assert_eq!(ask(&s, 5.0), Err(CloudError::RateLimited));
        assert!(t.elapsed() < Duration::from_secs(2));
        assert_eq!(s.requests.lock().len(), 1);
    }

    #[test]
    fn a_broken_connection_is_retried() {
        let s = serve(|n, _| if n == 0 { Reply::Drop } else { message("ok", "end_turn") });
        assert_eq!(ask(&s, 5.0), Ok(vec!["ok".into()]));
        let s = serve(|_, _| Reply::Drop);
        assert_eq!(ask(&s, 5.0), Err(CloudError::Network));
    }

    #[test]
    fn nobody_listens() {
        let mut s = serve(|_, _| Reply::Drop);
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        s.api.base = format!("http://{free}");
        assert_eq!(ask(&s, 6.0), Err(CloudError::Network));
    }

    #[test]
    fn timeout_covers_everything() {
        let s = serve(|_, _| Reply::Hang);
        let t = Instant::now();
        assert_eq!(ask(&s, 0.6), Err(CloudError::Timeout));
        assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
    }

    #[test]
    fn cancel_does_not_wait() {
        let s = serve(|_, _| Reply::Hang);
        let t = Instant::now();
        let cancelled = || t.elapsed() > Duration::from_millis(150);
        let r = s.api.ask(request(), vec![part("x")], Duration::from_secs(10), &cancelled);
        assert_eq!(r, Err(CloudError::Cancelled));
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    }

    #[test]
    fn unusable_answers() {
        let s = serve(|_, _| Reply::Status(200, "", "<html>proxy login</html>".into()));
        assert_eq!(ask(&s, 5.0), Err(CloudError::Answer));
        let s = serve(|_, _| Reply::Status(200, "", "{\"stop_reason\":\"end_turn\"}".into()));
        assert_eq!(ask(&s, 5.0), Err(CloudError::Answer));
        for stop in ["max_tokens", "refusal", "something_new"] {
            let s = serve(move |_, _| message("half of the te", stop));
            assert_eq!(ask(&s, 5.0), Err(CloudError::Answer), "{stop}");
        }
        let s = serve(|_, _| Reply::Status(502, "", "<html>bad gateway</html>".into()));
        assert_eq!(ask(&s, 5.0), Err(CloudError::Server));
        // A redirect is not followed: the key stays with this host.
        let s = serve(|_, _| Reply::Status(302, "location: http://127.0.0.1:9/\r\n", String::new()));
        assert_eq!(ask(&s, 5.0), Err(CloudError::Request));
    }

    #[test]
    fn parts_run_in_parallel_and_keep_their_order() {
        let s = serve(|_, r| {
            std::thread::sleep(Duration::from_millis(300));
            let v: Value = serde_json::from_str(r.split_once("\r\n\r\n").unwrap().1).unwrap();
            message(v["messages"][0]["content"].as_str().unwrap(), "end_turn")
        });
        let names: Vec<String> = (0..10).map(|i| format!("part {i}")).collect();
        let t = Instant::now();
        let r = s.api.ask(request(), names.iter().map(|n| part(n)).collect(), Duration::from_secs(10), NEVER);
        assert_eq!(r, Ok(names));
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    }

    #[test]
    fn key_check_generates_nothing() {
        let s = serve(|_, _| Reply::Status(200, "", "{\"content\":[],\"stop_reason\":\"max_tokens\"}".into()));
        assert_eq!(s.api.check("k", "claude-haiku-5-5", Duration::from_secs(5)), Ok(()));
        assert!(s.requests.lock()[0].contains("\"max_tokens\":0"));
        assert_eq!(s.api.check("k\n", "m", Duration::from_secs(5)), Err(CloudError::Key));
        let s = serve(|_, _| error(401, "", "authentication_error", None));
        assert_eq!(s.api.check("k", "m", Duration::from_secs(5)), Err(CloudError::Key));
    }
}
