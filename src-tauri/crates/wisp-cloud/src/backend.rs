//! [`CloudBackend`]: one provider behind the harness `Backend` trait.

use std::time::Duration;

use serde_json::Value;
use wisp_llm::harness::{Backend, Generated, Output};
use zeroize::Zeroizing;

use crate::provider::{self, Kind, ProviderConfig};
use crate::redact::Redactor;

/// Tokens and requests used so far (for the privacy log and the estimate).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub requests: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

pub struct CloudBackend {
    config: ProviderConfig,
    key: Zeroizing<String>,
    redactor: Redactor,
    agent: ureq::Agent,
    /// Claude only: the SDK is async, so it gets a private runtime.
    claude: Option<(tokio::runtime::Runtime, anthropic::Client)>,
    pub usage: Usage,
}

/// Rough count for planning and the estimate shown before sending: about
/// 3.5 characters per token for English, fewer for other scripts.
pub fn estimate_tokens(text: &str) -> u32 {
    let ascii = text.bytes().filter(u8::is_ascii).count();
    let other = text.chars().count().saturating_sub(ascii);
    (ascii as f64 / 3.5 + other as f64 / 1.5).ceil() as u32
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into()
}

impl CloudBackend {
    pub fn new(config: ProviderConfig, key: Zeroizing<String>, redactor: Redactor) -> Result<Self, String> {
        if config.kind == Kind::Compatible {
            config.check_base_url()?;
        } else if key.trim().is_empty() && config.kind == Kind::ChatGpt {
            return Err("Continue with ChatGPT in Settings → AI Models first.".into());
        } else if key.trim().is_empty() {
            return Err(format!("Add your {} API key in Settings → AI Models first.", config.kind.label()));
        }
        if config.model().is_empty() {
            return Err("Choose a model for this provider in Settings → AI Models.".into());
        }
        let claude = if config.kind == Kind::Anthropic {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
            let client = anthropic::Client::builder()
                .api_key(key.trim().to_string())
                .timeout(Duration::from_secs(600))
                .max_retries(2)
                .build()
                .map_err(|e| format!("Claude: {e}"))?;
            Some((rt, client))
        } else {
            None
        };
        Ok(CloudBackend { config, key, redactor, agent: agent(), claude, usage: Usage::default() })
    }

    pub fn config(&self) -> &ProviderConfig {
        &self.config
    }

    fn post(&self, url: &str, body: &Value) -> Result<Value, String> {
        let who = self.config.kind.label();
        let mut req = self.agent.post(url).header("Content-Type", "application/json");
        match self.config.kind {
            Kind::Gemini => req = req.header("x-goog-api-key", self.key.trim()),
            _ if !self.key.trim().is_empty() => req = req.header("Authorization", &format!("Bearer {}", self.key.trim())),
            _ => {}
        }
        let mut resp = req.send_json(body).map_err(|e| format!("Could not reach {who}: {e}"))?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().map_err(|e| format!("{who}: {e}"))?;
        if !(200..300).contains(&status) {
            return Err(provider::status_message(who, status, &text));
        }
        serde_json::from_str(&text).map_err(|_| format!("{who} sent an answer Wisp could not read."))
    }

    fn generate_claude(&mut self, system: &str, user: &str, schema: Value, max_tokens: u32) -> Result<(String, bool, u64, u64), String> {
        use anthropic::types::beta::messages::{
            BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig, BetaStopReason,
            MessageCreateParams,
        };
        let (rt, client) = self.claude.as_ref().ok_or("Claude is not set up")?;
        let params = MessageCreateParams::new(self.config.model(), [BetaMessageParam::user(user)], i64::from(provider::output_budget(max_tokens)))
            .system(system)
            .output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium).format(BetaJsonOutputFormat::new(schema)))
            // If a safety check declines, the service retries on a fallback model.
            .add_beta("server-side-fallback-2026-07-01")
            .fallbacks(BetaFallbacksParam::Default);
        let message = rt.block_on(client.beta().messages().create(params).send()).map_err(claude_error)?;
        if matches!(message.stop_reason, Some(BetaStopReason::Refusal)) {
            return Err("Claude declined this request.".into());
        }
        let finished = !matches!(message.stop_reason, Some(BetaStopReason::MaxTokens));
        let (input, output) = (message.usage.input_tokens as u64, message.usage.output_tokens as u64);
        Ok((message.text(), finished, input, output))
    }

    /// Checks the key and lists the models it may use.
    pub fn list_models(&self) -> Result<Vec<String>, String> {
        let who = self.config.kind.label();
        let mut models: Vec<String> = match self.config.kind {
            Kind::Anthropic => {
                let (rt, client) = self.claude.as_ref().ok_or("Claude is not set up")?;
                let page = rt
                    .block_on(client.models().list(anthropic::types::models::ModelListParams::new()).send())
                    .map_err(claude_error)?;
                page.data.iter().map(|m| m.id.clone()).collect()
            }
            Kind::Gemini => {
                let mut resp = self
                    .agent
                    .get(&format!("{}/models", self.config.base_url()))
                    .header("x-goog-api-key", self.key.trim())
                    .call()
                    .map_err(|e| format!("Could not reach {who}: {e}"))?;
                let status = resp.status().as_u16();
                let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
                if status != 200 {
                    return Err(provider::status_message(who, status, &text));
                }
                let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                v["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|m| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string()))
                    .filter(|n| n.starts_with("gemini"))
                    .collect()
            }
            Kind::ChatGpt => crate::chatgpt::models(self.key.trim())?.into_iter().map(|(slug, _)| slug).collect(),
            Kind::OpenAi | Kind::Compatible => {
                let mut req = self.agent.get(&format!("{}/models", self.config.base_url()));
                if !self.key.trim().is_empty() {
                    req = req.header("Authorization", &format!("Bearer {}", self.key.trim()));
                }
                let mut resp = req.call().map_err(|e| format!("Could not reach {who}: {e}"))?;
                let status = resp.status().as_u16();
                let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
                if status != 200 {
                    return Err(provider::status_message(who, status, &text));
                }
                let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_string)).collect()
            }
        };
        models.sort();
        models.dedup();
        Ok(models)
    }
}

fn claude_error(e: anthropic::CallError) -> String {
    use anthropic::{ApiErrorKind, CallError};
    match &e {
        CallError::Api(api) => match api.kind() {
            ApiErrorKind::Authentication => "Claude: the API key was not accepted.".into(),
            ApiErrorKind::PermissionDenied => "Claude: this key may not use that model.".into(),
            ApiErrorKind::NotFound => "Claude: that model was not found.".into(),
            ApiErrorKind::RateLimit => "Claude: too many requests; try again later.".into(),
            ApiErrorKind::PaymentRequired => "Claude: the account has no credit left.".into(),
            _ => format!("Claude returned an error: {api}"),
        },
        CallError::Timeout(_) => "Claude took too long to answer; try again.".into(),
        CallError::Connection(_) => "Could not reach Claude. Check your internet connection.".into(),
        _ => format!("Claude: {e}"),
    }
}

impl Backend for CloudBackend {
    fn count_tokens(&mut self, texts: &[String]) -> Result<Vec<u32>, String> {
        Ok(texts.iter().map(|t| estimate_tokens(t)).collect())
    }

    fn generate(
        &mut self,
        system: &str,
        user: &str,
        output: &Output,
        max_tokens: u32,
        _temperature: f32,
        _seed: u32,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<Generated, String> {
        let schema: Value = serde_json::from_str(output.schema).map_err(|e| e.to_string())?;
        let (system, user) = if self.redactor.is_active() {
            (self.redactor.redact(system), self.redactor.redact(user))
        } else {
            (system.to_string(), user.to_string())
        };
        progress(0, 1);
        let model = self.config.model();
        let (text, finished, input, out) = match self.config.kind {
            Kind::Anthropic => self.generate_claude(&system, &user, schema, max_tokens)?,
            Kind::OpenAi => {
                let body = provider::openai_body(&model, &system, &user, output.name, &schema, max_tokens);
                provider::openai_parse(&self.post(&format!("{}/responses", self.config.base_url()), &body)?)?
            }
            Kind::Gemini => {
                let body = provider::gemini_body(&model, &system, &user, &schema, max_tokens);
                provider::gemini_parse(&self.post(&format!("{}/interactions", self.config.base_url()), &body)?)?
            }
            Kind::ChatGpt => crate::chatgpt::generate(self.key.trim(), &model, &system, &user, output.name, &schema)?,
            Kind::Compatible => {
                let url = format!("{}/chat/completions", self.config.base_url());
                let body = provider::compatible_body(&model, &system, &user, output.name, Some(&schema), max_tokens);
                match self.post(&url, &body) {
                    Ok(v) => provider::compatible_parse(&v)?,
                    // Some servers do not take a schema; the prompt still asks for JSON.
                    Err(e) if e.contains("error 400") || e.contains("error 422") => {
                        let plain = provider::compatible_body(&model, &system, &user, output.name, None, max_tokens);
                        provider::compatible_parse(&self.post(&url, &plain)?)?
                    }
                    Err(e) => return Err(e),
                }
            }
        };
        self.usage.requests += 1;
        self.usage.input_tokens += if input > 0 { input } else { estimate_tokens(&(system.clone() + &user)) as u64 };
        self.usage.output_tokens += if out > 0 { out } else { estimate_tokens(&text) as u64 };
        progress(1, 1);
        let text = if output.array_root { provider::unwrap_items(&text) } else { text };
        let text = if self.redactor.is_active() { self.redactor.restore(&text) } else { text };
        Ok(Generated { text, finished })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_are_rough_but_sane() {
        assert_eq!(estimate_tokens(""), 0);
        let n = estimate_tokens(&"word ".repeat(100));
        assert!((120..=160).contains(&n), "{n}");
        assert!(estimate_tokens("வணக்கம் நண்பர்களே") > 8);
    }

    #[test]
    fn needs_a_key_except_for_local_servers() {
        let cfg = |kind, url: &str| ProviderConfig { id: "x".into(), kind, model: "m".into(), base_url: url.into(), price_in: None, price_out: None };
        assert!(CloudBackend::new(cfg(Kind::OpenAi, ""), Zeroizing::new(String::new()), Redactor::default()).is_err());
        assert!(CloudBackend::new(cfg(Kind::Compatible, "http://localhost:1234/v1"), Zeroizing::new(String::new()), Redactor::default()).is_ok());
        assert!(CloudBackend::new(cfg(Kind::Compatible, "http://evil.example"), Zeroizing::new(String::new()), Redactor::default()).is_err());
    }
}
