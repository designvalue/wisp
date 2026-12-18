//! Browser sign-in for Google and Microsoft calendars: OAuth 2.0 with PKCE
//! (RFC 7636) and a loopback redirect on 127.0.0.1 (RFC 8252). Wisp is a
//! public client; tokens go to the system keychain (the app does that).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::{CalendarError, Result};

const TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// The redirect is the loopback root: Microsoft matches the path exactly and
/// ignores the port only for `http://localhost`, so that one registered URI
/// covers every port.
const CALLBACK_PATH: &str = "/";
/// Bumped by each new sign-in so an older one stops waiting.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

/// One provider's OAuth endpoints and app registration.
#[derive(Debug, Clone)]
pub struct Provider {
    pub name: &'static str,
    pub authorize_url: &'static str,
    pub token_url: &'static str,
    pub client_id: String,
    /// Google's "desktop app" clients have a secret that isn't secret
    /// (it ships in every copy); Microsoft public clients have none.
    pub client_secret: Option<String>,
    pub scopes: &'static str,
    pub extra: &'static [(&'static str, &'static str)],
    /// Host in the redirect URI: `127.0.0.1` (Google) or `localhost`
    /// (Microsoft, whose port wildcard covers only that name).
    pub redirect_host: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: i64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Deserialize)]
struct TokenError {
    error: Option<String>,
    error_description: Option<String>,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Tokens {
    pub fn fresh(&self) -> bool {
        self.expires_at > now() + 120
    }
}

fn token_request(p: &Provider, form: &[(&str, &str)]) -> Result<Tokens> {
    let mut fields: Vec<(&str, &str)> = vec![("client_id", p.client_id.as_str())];
    if let Some(s) = &p.client_secret {
        fields.push(("client_secret", s.as_str()));
    }
    fields.extend_from_slice(form);
    let mut resp = crate::agent().post(p.token_url).send_form(fields).map_err(crate::http_err)?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(crate::http_err)?;
    if status != 200 {
        let err: Option<TokenError> = serde_json::from_str(&body).ok();
        let code = err.as_ref().and_then(|e| e.error.clone()).unwrap_or_default();
        if code == "invalid_grant" {
            return Err(CalendarError::Unauthorized);
        }
        let detail = err.and_then(|e| e.error_description).unwrap_or(code);
        return Err(CalendarError::Http(format!("{} sign-in failed ({status}): {}", p.name, crate::clean(&detail, 200))));
    }
    let t: TokenResponse = serde_json::from_str(&body).map_err(|e| CalendarError::Parse(e.to_string()))?;
    Ok(Tokens { access_token: t.access_token, refresh_token: t.refresh_token, expires_at: now() + t.expires_in.unwrap_or(3600) })
}

/// A new access token from a refresh token. Keeps the old refresh token
/// when the provider doesn't rotate it.
pub fn refresh(p: &Provider, tokens: &Tokens) -> Result<Tokens> {
    let rt = tokens.refresh_token.as_deref().ok_or(CalendarError::Unauthorized)?;
    let mut form = vec![("grant_type", "refresh_token"), ("refresh_token", rt)];
    if p.client_secret.is_none() {
        form.push(("scope", p.scopes));
    }
    let mut t = token_request(p, &form)?;
    if t.refresh_token.is_none() {
        t.refresh_token = tokens.refresh_token.clone();
    }
    Ok(t)
}

pub fn authorize_url(p: &Provider, redirect: &str, state: &str, challenge: &str) -> String {
    let mut u = Url::parse(p.authorize_url).expect("authorize url");
    {
        let mut q = u.query_pairs_mut();
        q.append_pair("client_id", &p.client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect)
            .append_pair("scope", p.scopes)
            .append_pair("state", state)
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256");
        for (k, v) in p.extra {
            q.append_pair(k, v);
        }
    }
    u.to_string()
}

fn reply(stream: &mut TcpStream, status: &str, body: &str) {
    let page = format!("<!doctype html><meta charset=utf-8><title>Wisp</title><body style=\"font:15px system-ui;margin:3em;max-width:32em\"><p>{body}</p></body>");
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
}

fn read_head(stream: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while buf.len() < 16 * 1024 && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// The callback's query parameters, when the state matches.
fn callback_params(target: &str, expected_state: &str) -> Option<Vec<(String, String)>> {
    let u = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if u.path() != CALLBACK_PATH {
        return None;
    }
    let params: Vec<(String, String)> = u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    params.iter().any(|(k, v)| k == "state" && v == expected_state).then_some(params)
}

/// The whole browser sign-in; blocking (run it off the UI thread).
/// `open` opens the authorize URL in the user's browser.
pub fn sign_in(p: &Provider, open: impl FnOnce(&str) -> std::result::Result<(), String>) -> Result<Tokens> {
    let mine = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| CalendarError::Other(format!("Couldn't start sign-in: {e}")))?;
    let port = listener.local_addr().map_err(|e| CalendarError::Other(e.to_string()))?.port();
    let mut listeners = vec![listener];
    // `localhost` may resolve to ::1 first; listen there too when possible.
    if p.redirect_host == "localhost" {
        if let Ok(v6) = TcpListener::bind(("::1", port)) {
            listeners.push(v6);
        }
    }
    let redirect = format!("http://{}:{port}", p.redirect_host);
    let verifier = wisp_cloud::chatgpt::token(48).map_err(CalendarError::Other)?;
    let state = wisp_cloud::chatgpt::token(24).map_err(CalendarError::Other)?;
    open(&authorize_url(p, &redirect, &state, &wisp_cloud::chatgpt::challenge(&verifier))).map_err(CalendarError::Other)?;

    for l in &listeners {
        l.set_nonblocking(true).map_err(|e| CalendarError::Other(e.to_string()))?;
    }
    let deadline = Instant::now() + TIMEOUT;
    let (params, mut stream) = 'wait: loop {
        if ATTEMPT.load(Ordering::SeqCst) != mine {
            return Err(CalendarError::Other("Sign-in was replaced by a newer one.".into()));
        }
        if Instant::now() > deadline {
            return Err(CalendarError::Other(format!("{} sign-in timed out. Try again.", p.name)));
        }
        let mut idle = true;
        for l in &listeners {
            match l.accept() {
                Ok((mut stream, _)) => {
                    idle = false;
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let head = read_head(&mut stream);
                    let target = head.lines().next().and_then(|l| l.strip_prefix("GET ")).and_then(|l| l.split(' ').next()).unwrap_or("");
                    match callback_params(target, &state) {
                        Some(params) => break 'wait (params, stream),
                        None if target.starts_with("/?") => reply(&mut stream, "400 Bad Request", "This sign-in link doesn't match. Go back to Wisp."),
                        None => reply(&mut stream, "404 Not Found", "Not found."),
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(CalendarError::Other(format!("Sign-in listener failed: {e}"))),
            }
        }
        if idle {
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let get = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let result = match (get("code"), get("error")) {
        (Some(code), _) => token_request(p, &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &redirect), ("code_verifier", &verifier)]),
        (None, Some(err)) if err == "access_denied" => Err(CalendarError::Other("Sign-in was cancelled.".into())),
        (None, err) => Err(CalendarError::Other(format!("{} sign-in failed: {}", p.name, crate::clean(&err.unwrap_or_default(), 100)))),
    };
    match &result {
        Ok(_) => reply(&mut stream, "200 OK", "Your calendar is connected. You can close this tab and go back to Wisp."),
        Err(_) => reply(&mut stream, "200 OK", "The calendar wasn't connected. Go back to Wisp to try again."),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> Provider {
        Provider {
            name: "Test",
            authorize_url: "https://auth.example.com/authorize",
            token_url: "https://auth.example.com/token",
            client_id: "abc".into(),
            client_secret: None,
            scopes: "a b",
            extra: &[("prompt", "consent")],
            redirect_host: "127.0.0.1",
        }
    }

    #[test]
    fn authorize_url_has_pkce_and_state() {
        let u = authorize_url(&provider(), "http://127.0.0.1:5000", "st", "ch");
        assert!(u.starts_with("https://auth.example.com/authorize?client_id=abc&response_type=code&redirect_uri=http%3A%2F%2F127.0.0.1%3A5000&scope=a+b&state=st&code_challenge=ch&code_challenge_method=S256&prompt=consent"));
    }

    #[test]
    fn callback_needs_path_and_state() {
        assert!(callback_params("/?code=x&state=st", "st").is_some());
        assert!(callback_params("/?code=x&state=other", "st").is_none());
        assert!(callback_params("/favicon.ico?state=st", "st").is_none());
    }
}
