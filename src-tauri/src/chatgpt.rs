//! "Continue with ChatGPT" in the app: the browser sign-in, where the tokens
//! are kept, renewing them, and signing out (protocol in `wisp_cloud::chatgpt`).
//!
//! - Tokens live only in the system keychain (`provider:chatgpt`), never in the
//!   database, logs or URLs.
//! - The issued client id, this computer's host id and the last email (a sign-in
//!   hint) are kept in settings so a later sign-in reuses the registration.
//! - Renewals are serialized so two jobs never race a rotating refresh token.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use wisp_cloud::chatgpt::{self, Attempt, Credentials, RefreshError};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const PROVIDER_ID: &str = "chatgpt";
const SETTINGS_KEY: &str = "cloud.chatgpt";
const KEYCHAIN_SERVICE: &str = "org.wisp.desktop";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

static RENEW: Mutex<()> = Mutex::new(());
/// Bumped by each new sign-in so an older one stops waiting.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

/// Not secret: kept in settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Registration {
    host_id: String,
    client_id: Option<String>,
    email: Option<String>,
    welcomed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub signed_in: bool,
    pub email: Option<String>,
    /// Whether the "You're using your ChatGPT plan" note was shown once.
    pub welcomed: bool,
    pub usage_url: &'static str,
}

fn registration(state: &AppState) -> Registration {
    state
        .db()
        .ok()
        .and_then(|db| db.get_setting(SETTINGS_KEY).ok().flatten())
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn save_registration(state: &AppState, r: &Registration) -> AppResult<()> {
    state.db()?.set_setting(SETTINGS_KEY, &serde_json::to_value(r).map_err(|e| AppError::msg(e.to_string()))?)?;
    Ok(())
}

fn entry() -> AppResult<keyring::Entry> {
    keyring::Entry::new(KEYCHAIN_SERVICE, &format!("provider:{PROVIDER_ID}")).map_err(|e| AppError::msg(e.to_string()))
}

fn load() -> Option<Credentials> {
    let text = Zeroizing::new(entry().ok()?.get_password().ok()?);
    serde_json::from_str(&text).ok()
}

fn store(c: &Credentials) -> AppResult<()> {
    let text = Zeroizing::new(serde_json::to_string(c).map_err(|e| AppError::msg(e.to_string()))?);
    entry()?.set_password(&text).map_err(|e| AppError::msg(format!("Could not save the ChatGPT sign-in in the keychain: {e}")))
}

fn clear() -> AppResult<()> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::msg(format!("Could not remove the ChatGPT sign-in: {e}"))),
    }
}

/// The signed-in ChatGPT account (its subject), if any.
pub fn account() -> Option<String> {
    load().map(|c| c.subject)
}

pub fn signed_in() -> bool {
    load().is_some()
}

pub fn status(state: &AppState) -> Status {
    let r = registration(state);
    let c = load();
    Status { signed_in: c.is_some(), email: c.and_then(|c| c.email).or(r.email), welcomed: r.welcomed, usage_url: chatgpt::USAGE_URL }
}

pub fn mark_welcomed(state: &AppState) -> AppResult<()> {
    let mut r = registration(state);
    r.welcomed = true;
    save_registration(state, &r)
}

/// A current access token, renewed first when it is about to expire.
pub fn access_token(state: &AppState) -> AppResult<Zeroizing<String>> {
    let _one_at_a_time = RENEW.lock().unwrap_or_else(|e| e.into_inner());
    let c = load().ok_or_else(|| AppError::msg("Continue with ChatGPT in Settings → AI Models first."))?;
    if !c.needs_refresh() {
        return Ok(Zeroizing::new(c.access_token));
    }
    match chatgpt::refresh(&c) {
        Ok(fresh) => {
            store(&fresh)?;
            Ok(Zeroizing::new(fresh.access_token))
        }
        Err(RefreshError::SignInAgain(msg)) => {
            clear()?;
            if let Ok(db) = state.db() {
                let _ = db.log_privacy_event("cloud_key", None, Some("ChatGPT sign-in ended; tokens removed from the keychain"));
            }
            Err(AppError::msg(msg))
        }
        Err(RefreshError::Later(msg)) => Err(AppError::msg(msg)),
    }
}

/// Opens ChatGPT's usage settings (a fixed address).
pub fn manage_usage() -> AppResult<()> {
    open_in_browser(chatgpt::USAGE_URL)
}

fn open_in_browser(url: &str) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(url).spawn().map(|_| ()).map_err(|e| AppError::msg(format!("Could not open the browser: {e}")))
}

fn reply(stream: &mut TcpStream, status: &str, body: &str) {
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Wisp</title><body style=\"font:15px system-ui;margin:3em;max-width:32em\"><p>{body}</p></body>"
    );
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
}

/// Waits on the loopback listener for the browser's callback; returns its query.
fn has_state(query: &str, expected: &str) -> bool {
    query.split('&').any(|pair| pair.strip_prefix("state=") == Some(expected))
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

fn wait_for_callback(listener: &TcpListener, my_attempt: u64, expected_state: &str) -> AppResult<(String, TcpStream)> {
    listener.set_nonblocking(true).map_err(|e| AppError::msg(e.to_string()))?;
    let deadline = Instant::now() + SIGN_IN_TIMEOUT;
    loop {
        if ATTEMPT.load(Ordering::SeqCst) != my_attempt {
            return Err(AppError::msg("Sign-in was replaced by a newer one."));
        }
        if Instant::now() > deadline {
            return Err(AppError::msg("ChatGPT sign-in timed out. Try again."));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let head = read_head(&mut stream);
                let target = head.lines().next().and_then(|l| l.strip_prefix("GET ")).and_then(|l| l.split(' ').next()).unwrap_or("");
                match target.split_once('?') {
                    Some((path, query)) if path == chatgpt::CALLBACK_PATH && has_state(query, expected_state) => return Ok((query.to_string(), stream)),
                    Some((path, _)) if path == chatgpt::CALLBACK_PATH => reply(&mut stream, "400 Bad Request", "This sign-in link doesn't match. Go back to Wisp."),
                    _ => reply(&mut stream, "404 Not Found", "Not found."),
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(AppError::msg(format!("Sign-in listener failed: {e}"))),
        }
    }
}

/// The whole browser sign-in. Blocking: run it off the UI thread.
pub fn sign_in(state: &AppState) -> AppResult<Status> {
    let my_attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
    let mut reg = registration(state);
    if reg.host_id.is_empty() {
        reg.host_id = chatgpt::new_host_id().map_err(AppError::msg)?;
        save_registration(state, &reg)?;
    }
    // Only 127.0.0.1 with a free port; OpenAI accepts any port on this path.
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| AppError::msg(format!("Could not start sign-in: {e}")))?;
    let port = listener.local_addr().map_err(|e| AppError::msg(e.to_string()))?.port();
    let attempt = Attempt::new(port, reg.client_id.as_deref()).map_err(AppError::msg)?;
    open_in_browser(&attempt.authorize_url(&reg.host_id, reg.email.as_deref()))?;

    let (query, mut stream) = wait_for_callback(&listener, my_attempt, &attempt.state)?;
    let result = attempt.callback(&query).and_then(|(code, client_id)| chatgpt::exchange(&attempt, &code, &client_id));
    match &result {
        Ok(_) => reply(&mut stream, "200 OK", "You're signed in. You can close this tab and go back to Wisp."),
        Err(e) => reply(&mut stream, "200 OK", &format!("Sign-in didn't finish: {}. Go back to Wisp to try again.", html_escape(e))),
    }
    let creds = match result {
        Ok(c) => c,
        Err(e) => {
            // A returning registration that no longer works: register again next time.
            if !attempt.first_time() && e.contains("invalid_client") {
                reg.client_id = None;
                save_registration(state, &reg)?;
            }
            return Err(AppError::msg(e));
        }
    };
    {
        // Not while a renewal is writing the old sign-in back.
        let _one_at_a_time = RENEW.lock().unwrap_or_else(|e| e.into_inner());
        store(&creds)?;
    }
    reg.client_id = Some(creds.client_id.clone());
    reg.email = creds.email.clone();
    save_registration(state, &reg)?;

    // Pick the account's first listed model if none was chosen yet.
    let mut s = crate::cloud::settings(state);
    if let Some(p) = s.providers.iter_mut().find(|p| p.id == PROVIDER_ID) {
        if p.model.trim().is_empty() {
            if let Some((slug, _)) = chatgpt::models(&creds.access_token).ok().and_then(|m| m.into_iter().next()) {
                p.model = slug;
                let _ = crate::cloud::save_settings(state, s);
            }
        }
    }
    state.db()?.log_privacy_event("cloud_key", None, Some("Signed in with ChatGPT; tokens saved in the system keychain"))?;
    Ok(status(state))
}

/// Signs out: ends the renewable session if possible and removes the tokens.
/// Returns whether ChatGPT confirmed the session ended.
pub fn sign_out(state: &AppState) -> AppResult<bool> {
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
    let _one_at_a_time = RENEW.lock().unwrap_or_else(|e| e.into_inner());
    let confirmed = match load() {
        Some(c) => chatgpt::revoke(&c).is_ok(),
        None => true,
    };
    clear()?;
    let detail = if confirmed { "Signed out of ChatGPT; tokens removed" } else { "Signed out of ChatGPT locally; ChatGPT did not confirm the session ended" };
    state.db()?.log_privacy_event("cloud_key", None, Some(detail))?;
    Ok(confirmed)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_listener_ignores_other_paths() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let me = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
        let client = std::thread::spawn(move || {
            let mut a = TcpStream::connect(("127.0.0.1", port)).unwrap();
            a.write_all(b"GET /favicon.ico HTTP/1.1\r\n\r\n").unwrap();
            let mut out = String::new();
            let _ = a.read_to_string(&mut out);
            assert!(out.starts_with("HTTP/1.1 404"));
            let mut b = TcpStream::connect(("127.0.0.1", port)).unwrap();
            b.write_all(b"GET /auth/callback?code=x&state=wrong HTTP/1.1\r\n\r\n").unwrap();
            let mut out = String::new();
            let _ = b.read_to_string(&mut out);
            assert!(out.starts_with("HTTP/1.1 400"), "a wrong state doesn't end the sign-in");
            let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
            c.write_all(b"GET /auth/callback?code=x&state=y HTTP/1.1\r\n\r\n").unwrap();
        });
        let (query, _) = wait_for_callback(&listener, me, "y").unwrap();
        assert_eq!(query, "code=x&state=y");
        client.join().unwrap();
    }

    #[test]
    fn error_pages_are_escaped() {
        assert_eq!(html_escape("<b>&"), "&lt;b&gt;&amp;");
    }
}
