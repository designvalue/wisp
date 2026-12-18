//! Provider kinds, request bodies and response parsing (pure: no network).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Anthropic,
    OpenAi,
    Gemini,
    /// Any server that speaks OpenAI Chat Completions (a base URL).
    Compatible,
    /// The person's ChatGPT plan, through "Continue with ChatGPT".
    ChatGpt,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Anthropic => "Claude (Anthropic)",
            Kind::OpenAi => "OpenAI",
            Kind::Gemini => "Gemini (Google)",
            Kind::Compatible => "OpenAI-compatible",
            Kind::ChatGpt => "ChatGPT plan",
        }
    }

    /// Suggested model when the user has not picked one.
    pub fn default_model(self) -> &'static str {
        match self {
            Kind::Anthropic => "claude-opus-5-5",
            Kind::OpenAi => "gpt-6.3-astra",
            Kind::Gemini => "gemini-4-hydrogen",
            Kind::Compatible | Kind::ChatGpt => "",
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Kind::Anthropic => "https://api.anthropic.com",
            Kind::OpenAi => "https://api.openai.com/v1",
            Kind::Gemini => "https://generativelanguage.googleapis.com/v1",
            Kind::Compatible => "",
            Kind::ChatGpt => "https://api.openai.com/v1",
        }
    }
}

/// One configured provider (the key lives in the system keychain, not here).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    /// Stable id, e.g. "anthropic", "openai", "gemini", "compatible".
    pub id: String,
    pub kind: Kind,
    pub model: String,
    /// Only for `Compatible` (and optional overrides for testing).
    #[serde(default)]
    pub base_url: String,
    /// Optional prices in US$ per million tokens, entered by the user.
    #[serde(default)]
    pub price_in: Option<f64>,
    #[serde(default)]
    pub price_out: Option<f64>,
}

impl ProviderConfig {
    pub fn base_url(&self) -> String {
        // Only a compatible server has its own address; the others always use theirs.
        let url = if self.kind != Kind::Compatible || self.base_url.trim().is_empty() { self.kind.default_base_url() } else { self.base_url.trim() };
        url.trim_end_matches('/').to_string()
    }

    /// The model, or the suggested one.
    pub fn model(&self) -> String {
        if self.model.trim().is_empty() { self.kind.default_model().to_string() } else { self.model.trim().to_string() }
    }

    /// A base URL must be https, except a server on this computer.
    pub fn check_base_url(&self) -> Result<(), String> {
        let url = self.base_url();
        if url.is_empty() {
            return Err("Enter the server's address, like https://example.com/v1".into());
        }
        let bad = || "The address must start with https:// (or http://localhost for a server on this computer).".to_string();
        let parsed = url::Url::parse(&url).map_err(|_| bad())?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err("Leave the user name and password out of the address; use the key field.".into());
        }
        let local = matches!(
            parsed.host(),
            Some(url::Host::Domain("localhost")) | Some(url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST)) | Some(url::Host::Ipv6(std::net::Ipv6Addr::LOCALHOST))
        );
        match parsed.scheme() {
            "https" if parsed.host().is_some() => Ok(()),
            "http" if local => Ok(()),
            _ => Err(bad()),
        }
    }
}

/// Room the cloud models get for their answer: they may also think before
/// answering, which counts against the same limit.
pub fn output_budget(requested: u32) -> u32 {
    (requested.saturating_mul(4)).clamp(4_000, 32_000)
}

// ---- OpenAI Responses API ------------------------------------------------------------

pub fn openai_body(model: &str, system: &str, user: &str, name: &str, schema: &Value, max_tokens: u32) -> Value {
    json!({
        "model": model,
        "instructions": system,
        "input": [{"role": "user", "content": user}],
        "max_output_tokens": output_budget(max_tokens),
        "store": false,
        "text": {"format": {"type": "json_schema", "name": name, "strict": true, "schema": schema}}
    })
}

/// Reads the text of a Responses API answer; `finished` is false when it was
/// cut off at the token limit.
pub fn openai_parse(v: &Value) -> Result<(String, bool, u64, u64), String> {
    if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
        return Err(api_error("OpenAI", e));
    }
    let mut text = String::new();
    for item in v["output"].as_array().into_iter().flatten() {
        if item["type"] != "message" {
            continue;
        }
        for part in item["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("output_text") => text.push_str(part["text"].as_str().unwrap_or("")),
                Some("refusal") => return Err("OpenAI declined this request.".into()),
                _ => {}
            }
        }
    }
    let finished = v["status"] != "incomplete";
    let usage = &v["usage"];
    Ok((text, finished, usage["input_tokens"].as_u64().unwrap_or(0), usage["output_tokens"].as_u64().unwrap_or(0)))
}

// ---- Gemini Interactions API ---------------------------------------------------------

pub fn gemini_body(model: &str, system: &str, user: &str, schema: &Value, max_tokens: u32) -> Value {
    json!({
        "model": model,
        "system_instruction": system,
        "input": user,
        "store": false,
        "generation_config": {"max_output_tokens": output_budget(max_tokens)},
        "response_format": {"type": "text", "mime_type": "application/json", "schema": schema}
    })
}

pub fn gemini_parse(v: &Value) -> Result<(String, bool, u64, u64), String> {
    if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
        return Err(api_error("Gemini", e));
    }
    match v["status"].as_str() {
        Some("failed") => return Err("Gemini could not complete this request.".into()),
        Some("cancelled") => return Err("Gemini cancelled this request.".into()),
        _ => {}
    }
    let mut text = String::new();
    for step in v["steps"].as_array().into_iter().flatten() {
        if step["type"] != "model_output" {
            continue;
        }
        for part in step["content"].as_array().into_iter().flatten() {
            if part["type"] == "text" {
                text.push_str(part["text"].as_str().unwrap_or(""));
            }
        }
    }
    let finished = v["status"] != "incomplete";
    let usage = &v["usage"];
    Ok((text, finished, usage["total_input_tokens"].as_u64().unwrap_or(0), usage["total_output_tokens"].as_u64().unwrap_or(0)))
}

// ---- OpenAI-compatible Chat Completions ----------------------------------------------

pub fn compatible_body(model: &str, system: &str, user: &str, name: &str, schema: Option<&Value>, max_tokens: u32) -> Value {
    let mut body = json!({
        "model": model,
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
        "max_tokens": output_budget(max_tokens),
        "stream": false
    });
    if let Some(schema) = schema {
        body["response_format"] = json!({"type": "json_schema", "json_schema": {"name": name, "strict": true, "schema": schema}});
    }
    body
}

pub fn compatible_parse(v: &Value) -> Result<(String, bool, u64, u64), String> {
    if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
        return Err(api_error("The server", e));
    }
    let choice = &v["choices"][0];
    if let Some(r) = choice["message"]["refusal"].as_str().filter(|r| !r.is_empty()) {
        return Err(format!("The model declined this request: {r}"));
    }
    let text = choice["message"]["content"].as_str().ok_or("The server's answer had no text.")?.to_string();
    let finished = choice["finish_reason"] != "length";
    let usage = &v["usage"];
    Ok((text, finished, usage["prompt_tokens"].as_u64().unwrap_or(0), usage["completion_tokens"].as_u64().unwrap_or(0)))
}

/// Answers with a list at the top were sent wrapped as `{"items": [...]}`.
pub fn unwrap_items(text: &str) -> String {
    let start = text.find('{');
    let end = text.rfind('}');
    if let (Some(s), Some(e)) = (start, end) {
        if s >= e {
            return text.to_string();
        }
        if let Ok(v) = serde_json::from_str::<Value>(&text[s..=e]) {
            if let Some(items) = v.get("items") {
                return items.to_string();
            }
        }
    }
    text.to_string()
}

fn api_error(who: &str, e: &Value) -> String {
    let msg = e["message"].as_str().or(e.as_str()).unwrap_or("unknown error");
    format!("{who} returned an error: {msg}")
}

/// A plain message for an HTTP error status.
/// Masks anything that looks like a key or token in a provider's error text.
pub fn scrub(text: &str) -> String {
    static KEYISH: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = KEYISH.get_or_init(|| regex::Regex::new(r"\b(sk|sess|AIza|eyJ)[A-Za-z0-9_\-.*]{8,}").unwrap());
    let short: String = text.chars().take(300).collect();
    re.replace_all(&short, "[hidden]").into_owned()
}

pub fn status_message(who: &str, status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().or(v["error"].as_str()).or(v["message"].as_str()).map(str::to_string))
        .map(|d| scrub(&d))
        .unwrap_or_default();
    let what = match status {
        401 => "the API key was not accepted".to_string(),
        403 => "this key may not use that model".to_string(),
        404 => "the model or address was not found".to_string(),
        429 => "too many requests or no credit left; try again later".to_string(),
        500..=599 => "the service is having problems; try again later".to_string(),
        _ => format!("error {status}"),
    };
    if detail.is_empty() { format!("{who}: {what}.") } else { format!("{who}: {what} ({detail}).") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Value {
        serde_json::from_str(wisp_llm::ask::ASK_SCHEMA).unwrap()
    }

    #[test]
    fn openai_request_and_answer() {
        let b = openai_body("m", "sys", "hello", "answer", &schema(), 700);
        assert_eq!(b["instructions"], "sys");
        assert_eq!(b["store"], false);
        assert_eq!(b["text"]["format"]["type"], "json_schema");
        assert_eq!(b["text"]["format"]["strict"], true);
        assert_eq!(b["max_output_tokens"], 4000);
        let v = json!({"status":"completed","output":[{"type":"reasoning"},{"type":"message","content":[{"type":"output_text","text":"{\"a\":1}"}]}],
            "usage":{"input_tokens":10,"output_tokens":5}});
        assert_eq!(openai_parse(&v).unwrap(), ("{\"a\":1}".into(), true, 10, 5));
        let cut = json!({"status":"incomplete","output":[]});
        assert!(!openai_parse(&cut).unwrap().1);
        let refused = json!({"output":[{"type":"message","content":[{"type":"refusal","refusal":"no"}]}]});
        assert!(openai_parse(&refused).is_err());
    }

    #[test]
    fn gemini_request_and_answer() {
        let b = gemini_body("g", "sys", "hello", &schema(), 100);
        assert_eq!(b["system_instruction"], "sys");
        assert_eq!(b["response_format"]["mime_type"], "application/json");
        let v = json!({"status":"completed","steps":[{"type":"user_input","content":[{"type":"text","text":"hello"}]},
            {"type":"model_output","content":[{"type":"text","text":"{}"}]}],"usage":{"total_input_tokens":7,"total_output_tokens":2}});
        assert_eq!(gemini_parse(&v).unwrap(), ("{}".into(), true, 7, 2));
        assert!(gemini_parse(&json!({"status":"failed"})).is_err());
    }

    #[test]
    fn compatible_request_and_answer() {
        let b = compatible_body("x", "s", "u", "answer", Some(&schema()), 10);
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        assert!(compatible_body("x", "s", "u", "n", None, 10).get("response_format").is_none());
        let v = json!({"choices":[{"message":{"content":"[]"},"finish_reason":"length"}]});
        assert!(!compatible_parse(&v).unwrap().1);
    }

    #[test]
    fn wrapped_lists_are_unwrapped() {
        assert_eq!(unwrap_items("{\"items\":[{\"id\":\"S1\",\"text\":\"hola\"}]}"), "[{\"id\":\"S1\",\"text\":\"hola\"}]");
        assert_eq!(unwrap_items("not json"), "not json");
    }

    #[test]
    fn base_urls_must_be_https_unless_local() {
        let mut c = ProviderConfig { id: "c".into(), kind: Kind::Compatible, model: "m".into(), base_url: "http://example.com".into(), price_in: None, price_out: None };
        assert!(c.check_base_url().is_err());
        c.base_url = "http://localhost:11434/v1".into();
        assert!(c.check_base_url().is_ok());
        c.base_url = "https://example.com/v1/".into();
        assert_eq!(c.base_url(), "https://example.com/v1");
        for sneaky in ["http://localhost.evil.com/v1", "http://localhost@evil.com/v1", "http://127.0.0.1.nip.io", "https://user:pw@example.com", "ftp://localhost", "localhost:1234"] {
            c.base_url = sneaky.into();
            assert!(c.check_base_url().is_err(), "{sneaky}");
        }
        for ok in ["http://127.0.0.1:8080/v1", "http://[::1]:8080/v1", "https://llm.example.org"] {
            c.base_url = ok.into();
            assert!(c.check_base_url().is_ok(), "{ok}");
        }
        // Other providers ignore a stored address.
        let o = ProviderConfig { kind: Kind::OpenAi, base_url: "http://evil.example".into(), ..c };
        assert_eq!(o.base_url(), "https://api.openai.com/v1");
    }

    #[test]
    fn odd_answers_do_not_panic() {
        assert_eq!(unwrap_items("} ok {"), "} ok {");
        assert_eq!(unwrap_items("x {\"items\": [1]} y"), "[1]");
    }

    #[test]
    fn error_statuses_read_plainly() {
        assert!(status_message("OpenAI", 401, "{\"error\":{\"message\":\"bad key\"}}").contains("not accepted (bad key)"));
        assert!(status_message("Gemini", 429, "").contains("try again later"));
        let leaked = status_message("OpenAI", 401, "{\"error\":{\"message\":\"Incorrect API key provided: sk-proj-abc123****wxyz\"}}");
        assert!(!leaked.contains("abc123") && leaked.contains("[hidden]"), "{leaked}");
    }
}
