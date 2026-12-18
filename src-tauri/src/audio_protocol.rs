//! `wisp-audio://localhost/<recording id>`: plays a recording in the app.
//! Recordings are encrypted on disk, so the webview can't read the files
//! directly; this decrypts the requested byte range on the fly and serves it
//! as WAV. Only the main window may use it, and only recordings known to the
//! database (by id, so no path from the page ever reaches the file system).

use std::io::{Read, Seek, SeekFrom};

use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

pub const SCHEME: &str = "wisp-audio";
/// Most bytes returned for one range request; the player asks for more.
const MAX_RANGE: u64 = 1024 * 1024;

fn plain(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Vec::new())
        .expect("static response")
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Parses `bytes=a-b`, `bytes=a-` or `bytes=-n` against `len`.
fn parse_range(h: &str, len: u64) -> Option<(u64, u64)> {
    let spec = h.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || len == 0 {
        return None; // one range only
    }
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (len.saturating_sub(n), len - 1)
        }
        (a, "") => (a.parse().ok()?, len - 1),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(len - 1)),
    };
    (start <= end && start < len).then_some((start, end))
}

pub fn serve(app: &AppHandle, webview: &str, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    if webview != "main" || req.method() != tauri::http::Method::GET || crate::applock::is_locked() {
        return plain(StatusCode::FORBIDDEN);
    }
    let id = req.uri().path().trim_start_matches('/');
    if !is_id(id) {
        return plain(StatusCode::BAD_REQUEST);
    }
    let Some(state) = app.try_state::<AppState>() else { return plain(StatusCode::SERVICE_UNAVAILABLE) };
    let rec = match state.db().ok().and_then(|db| db.get_recording(id).ok()) {
        Some(r) if r.retained => r,
        _ => return plain(StatusCode::NOT_FOUND),
    };
    let mut audio = match wisp_crypto::open_audio(std::path::Path::new(&rec.path)) {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!(recording = %rec.id, error = %e, "could not open recording for playback");
            return plain(StatusCode::NOT_FOUND);
        }
    };
    let Ok(len) = audio.wav_len() else { return plain(StatusCode::INTERNAL_SERVER_ERROR) };
    let range = req.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
    let (start, end, status) = match range {
        Some(h) => match parse_range(h, len) {
            Some((s, e)) => (s, e.min(s + MAX_RANGE - 1), StatusCode::PARTIAL_CONTENT),
            None => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                    .body(Vec::new())
                    .expect("static response")
            }
        },
        // No range: the start, as a partial response the player continues.
        None if len > MAX_RANGE => (0, MAX_RANGE - 1, StatusCode::PARTIAL_CONTENT),
        None => (0, len.saturating_sub(1), StatusCode::OK),
    };
    let mut body = vec![0u8; if len == 0 { 0 } else { (end - start + 1) as usize }];
    if audio.seek(SeekFrom::Start(start)).and_then(|_| audio.read_exact(&mut body)).is_err() {
        return plain(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut res = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "audio/wav")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, body.len())
        .header(header::CACHE_CONTROL, "no-store");
    if status == StatusCode::PARTIAL_CONTENT {
        res = res.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    res.body(body).unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=100-", 100), None);
        assert_eq!(parse_range("bytes=5-1", 100), None);
        assert_eq!(parse_range("bytes=0-1,5-6", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
        assert!(is_id("0fddb61e-1437-4d98-a53e-88d53ec322f3"));
        assert!(!is_id("../wisp.db") && !is_id("") && !is_id("a/b"));
    }
}
