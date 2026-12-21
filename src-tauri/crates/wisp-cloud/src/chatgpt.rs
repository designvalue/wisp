//! "Continue with ChatGPT": use the person's ChatGPT plan for Wisp's AI tasks,
//! following OpenAI's documented flow for open-source, locally run apps
//! (developers.openai.com/siwc/token-sharing-open-source, checked 2026-12-18):
//!
//! - OIDC + PKCE (S256) in the system browser, callback on `127.0.0.1`.
//! - First sign-in registers with `client_id=dynamic_agent_client`; the
//!   callback returns the issued client id, which is saved and reused.
//! - The ID token is verified (RS256 against OpenAI's JWKS, issuer, audience,
//!   expiry, nonce), and plan use needs the `chatgpt.tokens.use.direct` scope.
//! - Inference: `POST /v1/responses` with `store: false` and `stream: true`,
//!   instructions instead of a system message, no `max_output_tokens`.
//! - Refresh tokens rotate; the newest one replaces the old one.

use std::io::{BufRead, BufReader};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const ISSUER: &str = "https://auth.openai.com";
pub const AUTHORIZE_URL: &str = "https://auth.openai.com/api/accounts/authorize";
pub const TOKEN_URL: &str = "https://auth.openai.com/api/accounts/oauth/token";
pub const DISCOVERY_URL: &str = "https://auth.openai.com/.well-known/openid-configuration";
pub const RESOURCE: &str = "https://api.openai.com/v1";
pub const API: &str = "https://api.openai.com/v1";
pub const FIRST_CLIENT: &str = "dynamic_agent_client";
pub const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
pub const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
pub const APP_NAME: &str = "Wisp";
pub const CALLBACK_PATH: &str = "/auth/callback";
pub const USAGE_URL: &str = "https://chatgpt.com/settings/usage";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn random(n: usize) -> Result<Vec<u8>, String> {
    let mut b = vec![0u8; n];
    SystemRandom::new().fill(&mut b).map_err(|_| "no secure random numbers available".to_string())?;
    Ok(b)
}

/// A random URL-safe token (state, nonce, PKCE verifier).
pub fn token(bytes: usize) -> Result<String, String> {
    Ok(URL_SAFE_NO_PAD.encode(random(bytes)?))
}

/// A stable id for this computer's Wisp: `urn:uuid:<random v4>`.
pub fn new_host_id() -> Result<String, String> {
    let mut b = random(16)?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("urn:uuid:{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]))
}

/// PKCE S256 challenge for a verifier.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()))
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn dec(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One sign-in attempt; keep it until the callback arrives.
#[derive(Debug, Clone)]
pub struct Attempt {
    pub state: String,
    pub nonce: String,
    pub verifier: String,
    pub redirect_uri: String,
    /// The saved issued id for a returning account, or `dynamic_agent_client`.
    pub client_id: String,
}

impl Attempt {
    pub fn new(port: u16, issued_client: Option<&str>) -> Result<Self, String> {
        Ok(Attempt {
            state: token(24)?,
            nonce: token(24)?,
            verifier: token(48)?,
            redirect_uri: format!("http://127.0.0.1:{port}{CALLBACK_PATH}"),
            client_id: issued_client.unwrap_or(FIRST_CLIENT).to_string(),
        })
    }

    pub fn first_time(&self) -> bool {
        self.client_id == FIRST_CLIENT
    }

    pub fn authorize_url(&self, host_id: &str, login_hint: Option<&str>) -> String {
        let mut q = vec![
            ("client_id", self.client_id.clone()),
            ("response_type", "code".into()),
            ("redirect_uri", self.redirect_uri.clone()),
            ("scope", SCOPES.into()),
            ("resource", RESOURCE.into()),
            ("state", self.state.clone()),
            ("nonce", self.nonce.clone()),
            ("code_challenge_method", "S256".into()),
            ("code_challenge", challenge(&self.verifier)),
            ("ext_agent_host_id", host_id.into()),
        ];
        if self.first_time() {
            q.push(("agent_name_hint", APP_NAME.into()));
        } else if let Some(email) = login_hint {
            q.push(("login_hint", email.into()));
        }
        let query: Vec<String> = q.into_iter().map(|(k, v)| format!("{k}={}", enc(&v))).collect();
        format!("{AUTHORIZE_URL}?{}", query.join("&"))
    }

    /// Reads the callback's query string: the code and the client id to use.
    pub fn callback(&self, query: &str) -> Result<(String, String), String> {
        let mut code = None;
        let mut state = None;
        let mut error = None;
        let mut client = None;
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = dec(v);
            match k {
                "code" => code = Some(v),
                "state" => state = Some(v),
                "error" => error = Some(v),
                "client_id" => client = Some(v),
                _ => {}
            }
        }
        if state.as_deref() != Some(self.state.as_str()) {
            return Err("The sign-in reply didn't match this attempt. Try again.".into());
        }
        if let Some(e) = error {
            return Err(if e == "access_denied" { "Sign-in was cancelled, or ChatGPT plan use wasn't allowed.".into() } else { format!("ChatGPT sign-in failed ({e}).") });
        }
        let code = code.ok_or("The sign-in reply had no code. Try again.")?;
        let client_id = if self.first_time() {
            client.filter(|c| c != FIRST_CLIENT && !c.is_empty()).ok_or("ChatGPT didn't finish registering Wisp. Try again.")?
        } else {
            match client {
                Some(c) if c != self.client_id => return Err("The sign-in reply was for a different registration. Try again.".into()),
                _ => self.client_id.clone(),
            }
        };
        Ok((code, client_id))
    }
}

/// The saved credentials for one ChatGPT account (kept in the keychain).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Credentials {
    pub client_id: String,
    pub subject: String,
    pub email: Option<String>,
    pub id_token: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Unix seconds when the access token expires.
    pub expires_at: u64,
    pub scopes: Vec<String>,
}

impl Credentials {
    pub fn plan_allowed(&self) -> bool {
        self.scopes.iter().any(|s| s == PLAN_SCOPE)
    }
    pub fn needs_refresh(&self) -> bool {
        now() + 120 >= self.expires_at
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(600))).build().into()
}

fn form(url: &str, fields: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect();
    let mut resp = agent()
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body.join("&"))
        .map_err(|e| format!("Could not reach ChatGPT: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
}

fn get_json(url: &str, bearer: Option<&str>) -> Result<(u16, Value), String> {
    let mut req = agent().get(url);
    if let Some(t) = bearer {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().map_err(|e| format!("Could not reach ChatGPT: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
}

fn oauth_error(v: &Value) -> String {
    v["error"].as_str().or(v["error"]["code"].as_str()).unwrap_or("unknown").to_string()
}

/// Verifies an ID token and returns its claims.
pub fn verify_id_token(id_token: &str, client_id: &str, nonce: Option<&str>, jwks: &Value, at: u64) -> Result<Value, String> {
    let parts: Vec<&str> = id_token.split('.').collect();
    if parts.len() != 3 {
        return Err("The ChatGPT ID token is malformed.".into());
    }
    let decode = |s: &str| URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).map_err(|_| "The ChatGPT ID token is malformed.".to_string());
    let header: Value = serde_json::from_slice(&decode(parts[0])?).map_err(|e| e.to_string())?;
    let claims: Value = serde_json::from_slice(&decode(parts[1])?).map_err(|e| e.to_string())?;
    if header["alg"] != "RS256" {
        return Err("The ChatGPT ID token uses an unexpected signature.".into());
    }
    let kid = header["kid"].as_str();
    let key = jwks["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|k| k["kty"] == "RSA" && (kid.is_none() || k["kid"].as_str() == kid))
        .ok_or("ChatGPT's signing key wasn't found.")?;
    let n = decode(key["n"].as_str().unwrap_or(""))?;
    let e = decode(key["e"].as_str().unwrap_or(""))?;
    let public = ring::signature::RsaPublicKeyComponents { n: &n, e: &e };
    let signed = format!("{}.{}", parts[0], parts[1]);
    public
        .verify(&ring::signature::RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &decode(parts[2])?)
        .map_err(|_| "The ChatGPT ID token's signature is not valid.".to_string())?;
    if claims["iss"] != ISSUER {
        return Err("The ChatGPT ID token is from an unexpected issuer.".into());
    }
    let aud_ok = match &claims["aud"] {
        Value::String(a) => a == client_id,
        Value::Array(list) => list.iter().any(|a| a == client_id),
        _ => false,
    };
    if !aud_ok {
        return Err("The ChatGPT ID token is for a different app.".into());
    }
    if claims["exp"].as_u64().unwrap_or(0) + 60 < at {
        return Err("The ChatGPT ID token has expired.".into());
    }
    if let Some(n) = nonce {
        if claims["nonce"].as_str() != Some(n) {
            return Err("The ChatGPT ID token doesn't match this sign-in.".into());
        }
    }
    if claims["sub"].as_str().unwrap_or("").is_empty() {
        return Err("The ChatGPT ID token has no account.".into());
    }
    Ok(claims)
}

fn jwks() -> Result<Value, String> {
    let (status, conf) = get_json(DISCOVERY_URL, None)?;
    let url = conf["jwks_uri"].as_str().filter(|_| status == 200).ok_or("Couldn't read ChatGPT's sign-in settings.")?;
    if !url.starts_with("https://") {
        return Err("ChatGPT's key address is not secure.".into());
    }
    let (status, keys) = get_json(url, None)?;
    if status != 200 {
        return Err("Couldn't read ChatGPT's signing keys.".into());
    }
    Ok(keys)
}

fn credentials_from(v: &Value, client_id: &str, nonce: Option<&str>, previous: Option<&Credentials>) -> Result<Credentials, String> {
    let access = v["access_token"].as_str().ok_or("ChatGPT sent no access token.")?.to_string();
    let scopes: Vec<String> = v["scope"]
        .as_str()
        .map(|s| s.split_whitespace().map(str::to_string).collect())
        .or_else(|| previous.map(|p| p.scopes.clone()))
        .unwrap_or_default();
    let refresh = v["refresh_token"].as_str().map(str::to_string).or_else(|| previous.map(|p| p.refresh_token.clone()));
    let refresh = refresh.ok_or("ChatGPT sent no refresh token.")?;
    let (subject, email, id_token) = match v["id_token"].as_str() {
        Some(id) => {
            let keys = match (jwks(), previous) {
                (Ok(k), _) => k,
                // On renewal, a failed key fetch must not lose the rotated
                // tokens: keep the verified identity from before.
                (Err(_), Some(p)) => {
                    return Ok(Credentials {
                        client_id: client_id.to_string(),
                        subject: p.subject.clone(),
                        email: p.email.clone(),
                        id_token: p.id_token.clone(),
                        access_token: access,
                        refresh_token: refresh,
                        expires_at: now() + v["expires_in"].as_u64().unwrap_or(3600),
                        scopes,
                    })
                }
                (Err(e), None) => return Err(e),
            };
            let claims = verify_id_token(id, client_id, nonce, &keys, now())?;
            let sub = claims["sub"].as_str().unwrap_or_default().to_string();
            if let Some(p) = previous {
                if p.subject != sub {
                    return Err("ChatGPT returned a different account. Sign in again.".into());
                }
            }
            (sub, claims["email"].as_str().map(str::to_string), id.to_string())
        }
        None => {
            let p = previous.ok_or("ChatGPT sent no ID token.")?;
            (p.subject.clone(), p.email.clone(), p.id_token.clone())
        }
    };
    Ok(Credentials {
        client_id: client_id.to_string(),
        subject,
        email,
        id_token,
        access_token: access,
        refresh_token: refresh,
        expires_at: now() + v["expires_in"].as_u64().unwrap_or(3600),
        scopes,
    })
}

/// Exchanges the callback's code for credentials (and verifies them).
pub fn exchange(attempt: &Attempt, code: &str, client_id: &str) -> Result<Credentials, String> {
    let (status, v) = form(
        TOKEN_URL,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("code_verifier", &attempt.verifier),
            ("redirect_uri", &attempt.redirect_uri),
            ("resource", RESOURCE),
        ],
    )?;
    if status != 200 {
        return Err(format!("ChatGPT sign-in couldn't finish ({}). Try again.", oauth_error(&v)));
    }
    let c = credentials_from(&v, client_id, Some(&attempt.nonce), None)?;
    if !c.plan_allowed() {
        return Err("You signed in, but ChatGPT plan use wasn't allowed for Wisp.".into());
    }
    Ok(c)
}

/// Why a refresh failed: the sign-in is gone, or try later.
#[derive(Debug)]
pub enum RefreshError {
    SignInAgain(String),
    Later(String),
}

pub fn refresh(c: &Credentials) -> Result<Credentials, RefreshError> {
    let (status, v) = form(
        TOKEN_URL,
        &[("grant_type", "refresh_token"), ("client_id", &c.client_id), ("refresh_token", &c.refresh_token), ("resource", RESOURCE)],
    )
    .map_err(RefreshError::Later)?;
    if status == 200 {
        return credentials_from(&v, &c.client_id, None, Some(c)).map_err(RefreshError::SignInAgain);
    }
    let code = oauth_error(&v);
    let dead = ["invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"];
    if dead.contains(&code.as_str()) || status == 401 {
        Err(RefreshError::SignInAgain("Your ChatGPT sign-in has ended. Continue with ChatGPT again in Settings → AI Models.".into()))
    } else {
        Err(RefreshError::Later(format!("Couldn't renew the ChatGPT sign-in ({code}); try again later.")))
    }
}

/// Ends the renewable session (best effort; local tokens are cleared anyway).
pub fn revoke(c: &Credentials) -> Result<(), String> {
    let (status, conf) = get_json(DISCOVERY_URL, None)?;
    let url = conf["revocation_endpoint"].as_str().filter(|_| status == 200).ok_or("no revocation endpoint")?;
    let (status, _) = form(url, &[("token", &c.refresh_token), ("token_type_hint", "refresh_token"), ("client_id", &c.client_id)])?;
    if status == 200 { Ok(()) } else { Err(format!("revocation returned {status}")) }
}

/// Models the account may use, as (slug, display name), in the server's order.
pub fn models(access_token: &str) -> Result<Vec<(String, String)>, String> {
    let (status, v) = get_json(&format!("{API}/models"), Some(access_token))?;
    if status != 200 {
        return Err(plan_error(status, &v));
    }
    Ok(v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| m["slug"].as_str().map(|s| (s.to_string(), m["display_name"].as_str().unwrap_or(s).to_string())))
        .collect())
}

/// A plain message for a plan-usage error.
pub fn plan_error(status: u16, v: &Value) -> String {
    let code = v["error"]["code"].as_str().or(v["code"].as_str()).unwrap_or("");
    match code {
        "subscription_sharing_usage_limit_exceeded" => format!("You've reached a ChatGPT usage limit for Wisp. Manage usage at {USAGE_URL}."),
        "subscription_sharing_user_not_eligible" => "ChatGPT plan use isn't available for this account or workspace.".into(),
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => "ChatGPT couldn't check your plan just now; try again later.".into(),
        "subscription_sharing_invalid_user" => "Your ChatGPT sign-in isn't valid any more. Continue with ChatGPT again in Settings → AI Models.".into(),
        "" => crate::provider::status_message("ChatGPT", status, &v.to_string()),
        other => format!("ChatGPT couldn't do this ({other})."),
    }
}

pub fn body(model: &str, system: &str, user: &str, name: &str, schema: &Value) -> Value {
    json!({
        "model": model,
        "instructions": system,
        "input": [{"role": "user", "content": user}],
        "store": false,
        "stream": true,
        "text": {"format": {"type": "json_schema", "name": name, "strict": true, "schema": schema}}
    })
}

/// Reads a Responses event stream to its end: (text, finished, tokens in, tokens out).
pub fn read_stream(reader: impl BufRead) -> Result<(String, bool, u64, u64), String> {
    let mut data = String::new();
    for line in reader.lines() {
        let line = line.map_err(|e| format!("The ChatGPT answer was cut off: {e}"))?;
        if let Some(d) = line.strip_prefix("data:") {
            data.push_str(d.trim_start());
            continue;
        }
        if !line.is_empty() || data.is_empty() {
            continue;
        }
        let event: Value = serde_json::from_str(&std::mem::take(&mut data)).unwrap_or(Value::Null);
        match event["type"].as_str() {
            Some("response.completed") => return crate::provider::openai_parse(&event["response"]),
            Some("response.incomplete") => {
                let (t, _, i, o) = crate::provider::openai_parse(&event["response"])?;
                return Ok((t, false, i, o));
            }
            Some("response.failed") => return Err(plan_error(200, &event["response"])),
            Some("error") => return Err(plan_error(200, &json!({"error": event}))),
            _ => {}
        }
    }
    Err("The ChatGPT answer ended before it was complete. Try again.".into())
}

pub fn generate(access_token: &str, model: &str, system: &str, user: &str, name: &str, schema: &Value) -> Result<(String, bool, u64, u64), String> {
    let resp = agent()
        .post(&format!("{API}/responses"))
        .header("Authorization", &format!("Bearer {access_token}"))
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .send_json(body(model, system, user, name, schema))
        .map_err(|e| format!("Could not reach ChatGPT: {e}"))?;
    let status = resp.status().as_u16();
    let mut resp = resp;
    if status != 200 {
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        return Err(plan_error(status, &serde_json::from_str(&text).unwrap_or(Value::Null)));
    }
    read_stream(BufReader::new(resp.into_body().into_reader()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_base64url_sha256() {
        // Expected value computed separately with Python's hashlib + base64.
        assert_eq!(challenge("dBjftJeZ4CVP-1mB92K27uhbUJU1p1r7wW1gFEstjXk"), "WXNkvRIcJfjNDuy6AwELu4M0mjQvPbkN3ZbR2-F2nwo");
    }

    #[test]
    fn first_sign_in_registers_and_later_ones_reuse_the_client() {
        let a = Attempt::new(1455, None).unwrap();
        let url = a.authorize_url("urn:uuid:x", None);
        assert!(url.starts_with(AUTHORIZE_URL));
        for p in ["client_id=dynamic_agent_client", "agent_name_hint=Wisp", "code_challenge_method=S256", "ext_agent_host_id=urn%3Auuid%3Ax",
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback", "resource=https%3A%2F%2Fapi.openai.com%2Fv1", "chatgpt.tokens.use.direct"] {
            assert!(url.contains(p), "{p} in {url}");
        }
        let q = format!("code=abc&state={}&client_id=oaiapp_1&scope=openid", a.state);
        assert_eq!(a.callback(&q).unwrap(), ("abc".into(), "oaiapp_1".into()));
        assert!(a.callback("code=abc&state=wrong&client_id=oaiapp_1").is_err());
        assert!(a.callback(&format!("code=abc&state={}", a.state)).is_err(), "registration needs the issued id");

        let b = Attempt::new(5000, Some("oaiapp_1")).unwrap();
        let url = b.authorize_url("urn:uuid:x", Some("a@b.co"));
        assert!(!url.contains("agent_name_hint") && url.contains("login_hint=a%40b.co"));
        assert_eq!(b.callback(&format!("code=c&state={}", b.state)).unwrap().1, "oaiapp_1");
        assert!(b.callback(&format!("code=c&state={}&client_id=oaiapp_2", b.state)).is_err());
        assert!(b.callback(&format!("error=access_denied&state={}", b.state)).unwrap_err().contains("cancelled"));
    }

    #[test]
    fn host_ids_are_uuid_urns() {
        let id = new_host_id().unwrap();
        assert!(id.starts_with("urn:uuid:") && id.len() == 45 && id.as_bytes()[23] == b'4', "{id}");
    }

    #[test]
    fn id_tokens_must_be_signed() {
        let fake = format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#),
            URL_SAFE_NO_PAD.encode(r#"{"iss":"https://auth.openai.com","aud":"c","sub":"s"}"#),
            ""
        );
        assert!(verify_id_token(&fake, "c", None, &json!({"keys": []}), 0).unwrap_err().contains("unexpected signature"));
        let rs = format!("{}.{}.{}", URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","kid":"k"}"#), URL_SAFE_NO_PAD.encode("{}"), "AAAA");
        assert!(verify_id_token(&rs, "c", None, &json!({"keys": [{"kty":"RSA","kid":"k","n":"AQAB","e":"AQAB"}]}), 0).is_err());
    }

    #[test]
    fn streams_end_only_at_completion() {
        let ok = "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"{}\"}\n\n\
data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"output\":[{\"type\":\"message\",\"content\":[{\"type\":\"output_text\",\"text\":\"{\\\"a\\\":1}\"}]}]}}\n\n";
        assert_eq!(read_stream(ok.as_bytes()).unwrap().0, "{\"a\":1}");
        let cut = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"{\"}\n\n";
        assert!(read_stream(cut.as_bytes()).is_err());
        let limit = "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n\n";
        assert!(read_stream(limit.as_bytes()).unwrap_err().contains("usage limit"));
    }

    #[test]
    fn requests_follow_the_plan_rules() {
        let b = body("m", "sys", "u", "answer", &json!({"type":"object"}));
        assert_eq!(b["store"], false);
        assert_eq!(b["stream"], true);
        assert_eq!(b["instructions"], "sys");
        assert!(b.get("max_output_tokens").is_none() && b.get("temperature").is_none());
    }

    #[test]
    fn query_values_are_decoded() {
        assert_eq!(dec("a%40b.co+x"), "a@b.co x");
        assert_eq!(dec("100%"), "100%");
    }
}
