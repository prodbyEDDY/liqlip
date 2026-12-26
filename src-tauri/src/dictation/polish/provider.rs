//! What differs from one service to another: address, headers, body, answer, errors. Anthropic has
//! an API of its own, the other four speak the Chat Completions of OpenAI, each with its accent.
//! Everything here is from the documentation of the services (docs/dictation.md §7.3).

use reqwest::blocking::RequestBuilder;
use reqwest::header::HeaderValue;
use serde_json::{json, Value};

use super::api::{CloudError, Part, Request};
use crate::model::{PolishProvider, PolishSettings};

const ANTHROPIC_VERSION: &str = "2026-10-21";

/// The model of these settings: the user's own choice or the one meant for the service.
pub fn model(p: &PolishSettings) -> String {
    if p.model.is_empty() { default_model(p.provider).into() } else { p.model.clone() }
}

/// Small and fast: people wait for the answer. The page names them too (`logic.ts` SERVICES).
pub fn default_model(provider: PolishProvider) -> &'static str {
    match provider {
        PolishProvider::Anthropic => "claude-haiku-5-5",
        PolishProvider::Openai => "gpt-6-luna",
        PolishProvider::Gemini => "gemini-3.5-flash-lite",
        PolishProvider::Deepseek => "deepseek-flash",
        PolishProvider::Openrouter => "google/gemini-3.5-flash-lite",
    }
}

pub fn base(provider: PolishProvider) -> &'static str {
    match provider {
        PolishProvider::Anthropic => "https://api.anthropic.com",
        PolishProvider::Openai => "https://api.openai.com/v1",
        PolishProvider::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
        PolishProvider::Deepseek => "https://api.deepseek.com",
        PolishProvider::Openrouter => "https://openrouter.ai/api/v1",
    }
}

pub fn path(provider: PolishProvider) -> &'static str {
    match provider {
        PolishProvider::Anthropic => "/v1/messages",
        _ => "/chat/completions",
    }
}

/// The key as a header that is never printed.
pub fn auth(provider: PolishProvider, request: RequestBuilder, key: &str) -> Result<RequestBuilder, CloudError> {
    let secret = |value: &str| {
        let mut v = HeaderValue::from_str(value).map_err(|_| CloudError::Key)?;
        v.set_sensitive(true);
        Ok(v)
    };
    Ok(match provider {
        PolishProvider::Anthropic => request.header("x-api-key", secret(key)?).header("anthropic-version", ANTHROPIC_VERSION),
        _ => request.header("authorization", secret(&format!("Bearer {key}"))?),
    })
}

pub fn body(provider: PolishProvider, request: &Request, part: &Part) -> Value {
    if provider == PolishProvider::Anthropic {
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
        return body;
    }
    let messages = json!([{ "role": "system", "content": request.system }, { "role": "user", "content": part.user }]);
    chat(provider, &request.model, messages, part.max_tokens)
}

/// The cheapest request that proves the key, the money and the model.
pub fn check_body(provider: PolishProvider, model: &str) -> Value {
    let messages = json!([{ "role": "user", "content": "Hi" }]);
    match provider {
        // Reads the prompt and generates nothing.
        PolishProvider::Anthropic => json!({ "model": model, "max_tokens": 0, "messages": messages }),
        _ => chat(provider, model, messages, 16),
    }
}

/// Thinking would only cost time here. Gemini Flash-Lite hardly thinks by default, and it is also
/// the default model of OpenRouter: nothing is sent, so that any other model works there as well.
fn chat(provider: PolishProvider, model: &str, messages: Value, max_tokens: u32) -> Value {
    let mut body = json!({ "model": model, "messages": messages });
    match provider {
        PolishProvider::Openai => {
            body["max_completion_tokens"] = json!(max_tokens); // `max_tokens` is refused
            body["reasoning_effort"] = json!("none");
            body["store"] = json!(false);
        }
        PolishProvider::Deepseek => {
            body["max_tokens"] = json!(max_tokens);
            body["thinking"] = json!({ "type": "disabled" });
        }
        _ => body["max_tokens"] = json!(max_tokens),
    }
    if provider == PolishProvider::Openrouter {
        // Only hosts that do not keep the text to train on it.
        body["provider"] = json!({ "data_collection": "deny" });
    }
    body
}

/// These models answer `effort` with a 400.
fn supports_effort(model: &str) -> bool {
    !["claude-3", "claude-haiku-4", "claude-sonnet-4-5", "claude-sonnet-4-0", "claude-opus-4-0", "claude-opus-4-1"]
        .iter()
        .any(|p| model.starts_with(p))
}

/// The text of a finished message; one that was cut off or refused is an error.
pub fn answer(provider: PolishProvider, v: &Value) -> Result<String, CloudError> {
    if provider == PolishProvider::Anthropic {
        if !matches!(v["stop_reason"].as_str(), Some("end_turn" | "stop_sequence")) {
            return Err(CloudError::Answer); // max_tokens, refusal, …
        }
        // Blocks are read by type: `thinking` may come first.
        let blocks = v["content"].as_array().ok_or(CloudError::Answer)?;
        return Ok(blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect());
    }
    let choice = &v["choices"][0];
    if choice["finish_reason"] != "stop" || choice["message"]["refusal"].is_string() {
        return Err(CloudError::Answer); // length, content_filter, error, …
    }
    choice["message"]["content"].as_str().map(str::to_string).ok_or(CloudError::Answer)
}

/// OpenRouter reports a failure of the model behind it with a 200 and an `error` in the body.
pub fn hidden_error(provider: PolishProvider, v: &Value) -> Option<CloudError> {
    let e = v.get("error").filter(|e| provider != PolishProvider::Anthropic && e.is_object())?;
    let status = e["code"].as_u64().and_then(|c| u16::try_from(c).ok()).filter(|c| *c >= 400).unwrap_or(500);
    Some(error(provider, status, Some(v)))
}

/// By the status and the codes in the body. The message is read in one case only (Gemini).
pub fn error(provider: PolishProvider, status: u16, body: Option<&Value>) -> CloudError {
    // Gemini wraps the error in a list.
    let e = body.map(|b| b.get(0).unwrap_or(b)).and_then(|b| b.get("error"));
    let field = |path: &str| e.and_then(|e| e.pointer(path)).and_then(Value::as_str).unwrap_or_default();
    match provider {
        PolishProvider::Anthropic => {
            // The monthly spend cap is a 429 that no retry will lift.
            if field("/type") == "billing_error" || (status == 429 && field("/details/error_code") == "enforced_spend_limit_reached") {
                return CloudError::Credits;
            }
        }
        PolishProvider::Openai => {
            let limit = ["credit_balance_exhausted", "_spend_limit_exceeded", "_usage_limit_exceeded", "insufficient_quota"];
            if status == 429 && (field("/type") == "insufficient_quota" || limit.iter().any(|l| field("/code").ends_with(l))) {
                return CloudError::Credits;
            }
        }
        PolishProvider::Gemini if status == 400 => {
            // The country has no free tier and the project has no billing.
            if field("/status") == "FAILED_PRECONDITION" {
                return CloudError::Forbidden;
            }
            // A wrong key is a 400 like any other: "Please pass a valid API key", "Invalid Auth key."
            let message = field("/message").to_lowercase();
            if message.contains("valid") && (message.contains("api key") || message.contains("auth key")) {
                return CloudError::Key;
            }
        }
        _ => {}
    }
    match status {
        401 => CloudError::Key,
        402 => CloudError::Credits,
        403 => CloudError::Forbidden,
        404 => CloudError::Model,
        429 => CloudError::RateLimited,
        503 if provider != PolishProvider::Anthropic => CloudError::Overloaded,
        529 => CloudError::Overloaded,
        408 | 500.. => CloudError::Server,
        _ => CloudError::Request,
    }
}

#[cfg(test)]
mod tests {
    use super::super::api::mock::{serve_as, Reply, Server};
    use super::*;
    use std::time::Duration;
    use PolishProvider::*;

    const CHAT: [PolishProvider; 4] = [Openai, Gemini, Deepseek, Openrouter];

    fn reply(content: &str, finish: &str) -> Reply {
        let body = json!({ "choices": [{ "index": 0, "finish_reason": finish, "message": { "role": "assistant", "content": content, "refusal": null } }] });
        Reply::Status(200, "", body.to_string())
    }

    fn ask(s: &Server, provider: PolishProvider) -> Result<Vec<String>, CloudError> {
        let request = Request { key: "test-key".into(), model: default_model(provider).into(), system: "SYS".into() };
        s.api.ask(request, vec![Part { user: "hello".into(), max_tokens: 2100 }], Duration::from_secs(5), &|| false)
    }

    #[test]
    fn chat_completions_of_each_service() {
        for provider in CHAT {
            let s = serve_as(provider, |_, _| reply("Привет.", "stop"));
            assert_eq!(ask(&s, provider), Ok(vec!["Привет.".into()]));
            let raw = s.requests.lock()[0].clone();
            let (head, body) = raw.split_once("\r\n\r\n").unwrap();
            let head = head.to_lowercase();
            assert!(head.starts_with("post /chat/completions http/1.1"), "{head}");
            assert!(head.contains("authorization: bearer test-key") && !head.contains("x-api-key"));
            let v: Value = serde_json::from_str(body).unwrap();
            assert_eq!(v["model"], default_model(provider));
            assert_eq!(v["messages"], json!([{ "role": "system", "content": "SYS" }, { "role": "user", "content": "hello" }]));
            let (limit, other) = if provider == Openai { ("max_completion_tokens", "max_tokens") } else { ("max_tokens", "max_completion_tokens") };
            assert_eq!(v[limit], 2100);
            assert!(v.get(other).is_none() && v.get("temperature").is_none());
            assert_eq!(v.get("reasoning_effort").is_some(), provider == Openai);
            assert_eq!(v.get("thinking").is_some(), provider == Deepseek);
            assert_eq!(v["provider"]["data_collection"] == "deny", provider == Openrouter);
        }
    }

    #[test]
    fn half_an_answer_is_no_answer() {
        for finish in ["length", "content_filter", "error", "insufficient_system_resource"] {
            let s = serve_as(Deepseek, move |_, _| reply("half of the te", finish));
            assert_eq!(ask(&s, Deepseek), Err(CloudError::Answer), "{finish}");
        }
        let refused = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": null, "refusal": "no" } }] });
        assert_eq!(answer(Openai, &refused), Err(CloudError::Answer));
        assert_eq!(answer(Gemini, &json!({ "choices": [{ "finish_reason": "stop" }] })), Err(CloudError::Answer));
    }

    #[test]
    fn errors_of_each_service() {
        let e = |provider, status, body: Value| error(provider, status, Some(&body));
        // OpenAI: no money looks like too many requests.
        assert_eq!(e(Openai, 429, json!({ "error": { "type": "insufficient_quota", "code": null } })), CloudError::Credits);
        assert_eq!(e(Openai, 429, json!({ "error": { "code": "project_spend_limit_exceeded" } })), CloudError::Credits);
        assert_eq!(e(Openai, 429, json!({ "error": { "code": "slow_down" } })), CloudError::RateLimited);
        assert_eq!(e(Openai, 403, json!({ "error": { "code": "unsupported_country_region_territory" } })), CloudError::Forbidden);
        // Gemini: both answers to a wrong key are real ones.
        for message in ["Please pass a valid API key", "Invalid Auth key."] {
            assert_eq!(e(Gemini, 400, json!([{ "error": { "code": 400, "message": message, "status": "INVALID_ARGUMENT" } }])), CloudError::Key);
        }
        assert_eq!(e(Gemini, 400, json!([{ "error": { "message": "x", "status": "FAILED_PRECONDITION" } }])), CloudError::Forbidden);
        assert_eq!(e(Gemini, 400, json!([{ "error": { "message": "Invalid value", "status": "INVALID_ARGUMENT" } }])), CloudError::Request);
        assert_eq!(e(Deepseek, 402, json!({})), CloudError::Credits);
        assert_eq!(e(Deepseek, 422, json!({})), CloudError::Request);
        assert_eq!(e(Openrouter, 503, json!({})), CloudError::Overloaded);
        assert_eq!(error(Openrouter, 502, None), CloudError::Server);
    }

    #[test]
    fn an_error_inside_a_200() {
        let s = serve_as(Openrouter, |_, _| Reply::Status(200, "", json!({ "error": { "code": 402, "message": "m" } }).to_string()));
        assert_eq!(ask(&s, Openrouter), Err(CloudError::Credits));
        assert_eq!(s.requests.lock().len(), 1);
        let s = serve_as(Openrouter, |n, _| if n == 0 { Reply::Status(200, "", "{\"error\":{\"code\":502}}".into()) } else { reply("ok", "stop") });
        assert_eq!(ask(&s, Openrouter), Ok(vec!["ok".into()]));
    }

    #[test]
    fn the_key_check_is_short() {
        for provider in CHAT {
            let s = serve_as(provider, |_, _| reply("Hello! How can", "length"));
            assert_eq!(s.api.check("k", default_model(provider), Duration::from_secs(5)), Ok(()));
        }
        assert_eq!(check_body(Openai, "m")["max_completion_tokens"], 16);
    }

    #[test]
    fn older_claude_models_get_no_effort() {
        assert!(supports_effort("claude-haiku-5-5") && supports_effort("claude-sonnet-5-6"));
        assert!(!supports_effort("claude-haiku-4-5"));
    }

    #[test]
    fn the_model_of_the_service_unless_there_is_another() {
        let mut p = PolishSettings { provider: Openai, ..Default::default() };
        assert_eq!(model(&p), "gpt-6-luna");
        p.model = "gpt-6.2-sol".into();
        assert_eq!(model(&p), "gpt-6.2-sol");
    }
}
