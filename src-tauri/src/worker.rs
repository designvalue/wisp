//! Speech engine worker process (FR-07.07 restartable workers, FR-07.15).
//!
//! whisper.cpp and ONNX Runtime run in a child process: the Wisp executable
//! started with `--wisp-worker`. The app sends one JSON request per line on
//! stdin and reads JSON responses (progress, then a result or an error) on
//! stdout. If native code crashes or runs out of memory, only the worker
//! dies: the app reports it, retries the job once, and keeps recording.
//! Cancelling kills the worker; its memory is returned to the system as soon
//! as it exits.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use wisp_transcription::diarize::{Diarization, Diarizer};
use wisp_transcription::{Options, Transcriber, Transcript};

use crate::error::{AppError, AppResult};

pub const WORKER_ARG: &str = "--wisp-worker";

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    /// Transcribe `[from_ms, to_ms)` of a WAV (to the end when `to_ms` is None).
    Transcribe { model: PathBuf, audio: PathBuf, from_ms: i64, to_ms: Option<i64>, options: Options },
    /// Speaker turns for a whole WAV.
    Diarize { segmentation: PathBuf, embedding: PathBuf, audio: PathBuf, num_speakers: Option<i32> },
    /// The master key for reading sealed recordings (hex). Sent first, over
    /// the private pipe, never on the command line or in the environment.
    Unlock { key: SecretHex },
}

/// A key in hex that never shows up in debug output or logs.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretHex(String);

impl std::fmt::Debug for SecretHex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("…")
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Response {
    Progress { percent: i32 },
    Transcript { transcript: Transcript },
    Turns { diarization: Diarization },
    Unlocked,
    Error { message: String },
}

// ---- child side ----------------------------------------------------------------

/// The protocol channel. On Unix it is a private copy of the original stdout,
/// and fd 1 is pointed at stderr, so nothing a native library prints can
/// corrupt a reply line.
static PROTOCOL: std::sync::OnceLock<Mutex<Box<dyn Write + Send>>> = std::sync::OnceLock::new();

fn protocol_out() -> Box<dyn Write + Send> {
    #[cfg(unix)]
    unsafe {
        use std::os::fd::FromRawFd;
        let fd = libc::dup(1);
        if fd >= 0 && libc::dup2(2, 1) >= 0 {
            return Box::new(std::fs::File::from_raw_fd(fd));
        }
    }
    Box::new(std::io::stdout())
}

fn send(resp: &Response) {
    let Some(out) = PROTOCOL.get() else { return };
    if let (Ok(line), Ok(mut out)) = (serde_json::to_string(resp), out.lock()) {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

/// Entry point of the worker process. Returns the exit code.
pub fn worker_main() -> i32 {
    // Keep models loaded between requests of one session (live transcription
    // sends a request every few seconds).
    let mut transcribers: HashMap<PathBuf, Transcriber> = HashMap::new();
    let _ = PROTOCOL.set(Mutex::new(protocol_out()));
    // Requests are read on their own thread so the worker notices at once when
    // Wisp goes away (its end of the pipe closes) and exits, even mid-job.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
        // Skip exit handlers: they would tear down whisper.cpp / ONNX Runtime
        // state while the main thread may still be using it.
        #[cfg(unix)]
        unsafe {
            libc::_exit(0)
        }
        #[cfg(not(unix))]
        std::process::exit(0);
    });
    for line in rx {
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Request>(&line) {
            Err(_) => Response::Error { message: "bad request".into() },
            Ok(Request::Unlock { key }) => match wisp_crypto::Key::from_hex(&key.0) {
                Some(k) if wisp_crypto::install(k.clone()) => Response::Unlocked,
                _ => Response::Error { message: "invalid key".into() },
            },
            Ok(Request::Transcribe { model, audio, from_ms, to_ms, mut options }) => (|| {
                let samples = wisp_transcription::load_audio_range_16k(&audio, from_ms, to_ms)?;
                if !transcribers.contains_key(&model) {
                    transcribers.clear(); // one model at a time
                    transcribers.insert(model.clone(), Transcriber::load(&model)?);
                }
                options.offset_ms = from_ms;
                let t = transcribers[&model].transcribe(
                    &samples,
                    &options,
                    |percent| send(&Response::Progress { percent }),
                    Arc::new(AtomicBool::new(false)),
                )?;
                Ok::<_, wisp_transcription::TranscriptionError>(Response::Transcript { transcript: t })
            })()
            .unwrap_or_else(|e| Response::Error { message: e.to_string() }),
            Ok(Request::Diarize { segmentation, embedding, audio, num_speakers }) => (|| {
                let samples = wisp_transcription::load_audio_16k(&audio)?;
                let d = Diarizer::load(&segmentation, &embedding, num_speakers)?;
                let diarization = d.run(&samples, |percent| send(&Response::Progress { percent }))?;
                Ok::<_, wisp_transcription::TranscriptionError>(Response::Turns { diarization })
            })()
            .unwrap_or_else(|e| Response::Error { message: e.to_string() }),
        };
        send(&resp);
    }
    0
}

// ---- app side ----------------------------------------------------------------

/// Kills a worker from another thread (cancel).
#[derive(Clone)]
pub struct Killer(Arc<Mutex<Child>>);

impl Killer {
    pub fn kill(&self) {
        if let Ok(mut c) = self.0.lock() {
            let _ = c.kill();
        }
    }
}

pub struct Worker {
    child: Arc<Mutex<Child>>,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

pub const CRASHED: &str = "The speech engine stopped unexpectedly (it may have run out of memory). Your recording is safe.";

impl Worker {
    pub fn spawn() -> AppResult<Self> {
        let exe = std::env::current_exe().map_err(|e| AppError::msg(format!("cannot find Wisp itself: {e}")))?;
        let mut child = Command::new(exe)
            .arg(WORKER_ARG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| AppError::msg(format!("could not start the speech engine: {e}")))?;
        let stdin = child.stdin.take().ok_or_else(|| AppError::msg("speech engine has no input"))?;
        let stdout = BufReader::new(child.stdout.take().ok_or_else(|| AppError::msg("speech engine has no output"))?);
        let mut w = Self { child: Arc::new(Mutex::new(child)), stdin, stdout };
        if let Some(key) = wisp_crypto::installed() {
            match w.call(&Request::Unlock { key: SecretHex(key.to_hex()) }, |_| {})? {
                Response::Unlocked => {}
                _ => return Err(AppError::msg("the speech engine couldn't read encrypted recordings")),
            }
        }
        Ok(w)
    }

    pub fn killer(&self) -> Killer {
        Killer(self.child.clone())
    }

    fn call(&mut self, req: &Request, mut progress: impl FnMut(i32)) -> AppResult<Response> {
        let line = serde_json::to_string(req).map_err(|e| AppError::msg(e.to_string()))?;
        writeln!(self.stdin, "{line}").and_then(|_| self.stdin.flush()).map_err(|_| AppError::msg(CRASHED))?;
        loop {
            let mut buf = String::new();
            let n = self.stdout.read_line(&mut buf).map_err(|_| AppError::msg(CRASHED))?;
            if n == 0 {
                return Err(AppError::msg(CRASHED));
            }
            match serde_json::from_str::<Response>(buf.trim()) {
                Ok(Response::Progress { percent }) => progress(percent),
                Ok(Response::Error { message }) => return Err(AppError::msg(message)),
                Ok(other) => return Ok(other),
                // Stray output from a native library; not part of the protocol.
                Err(_) => tracing::debug!(line = buf.trim(), "ignored worker output"),
            }
        }
    }

    pub fn transcribe(
        &mut self,
        model: PathBuf,
        audio: PathBuf,
        range: (i64, Option<i64>),
        options: Options,
        progress: impl FnMut(i32),
    ) -> AppResult<Transcript> {
        let req = Request::Transcribe { model, audio, from_ms: range.0, to_ms: range.1, options };
        match self.call(&req, progress)? {
            Response::Transcript { transcript } => Ok(transcript),
            _ => Err(AppError::msg("unexpected reply from the speech engine")),
        }
    }

    pub fn diarize(
        &mut self,
        segmentation: PathBuf,
        embedding: PathBuf,
        audio: PathBuf,
        num_speakers: Option<i32>,
        progress: impl FnMut(i32),
    ) -> AppResult<Diarization> {
        match self.call(&Request::Diarize { segmentation, embedding, audio, num_speakers }, progress)? {
            Response::Turns { diarization } => Ok(diarization),
            _ => Err(AppError::msg("unexpected reply from the speech engine")),
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Closing stdin ends the worker's loop; kill in case it is mid-job.
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_round_trips_in_camel_case() {
        let req = Request::Transcribe {
            model: "m.bin".into(),
            audio: "a.wav".into(),
            from_ms: 5,
            to_ms: None,
            options: Options::default(),
        };
        let line = serde_json::to_string(&req).unwrap();
        assert!(line.contains("\"type\":\"transcribe\"") && line.contains("\"fromMs\":5"), "{line}");
        assert!(matches!(serde_json::from_str::<Request>(&line).unwrap(), Request::Transcribe { from_ms: 5, .. }));
        let resp = serde_json::to_string(&Response::Progress { percent: 40 }).unwrap();
        assert_eq!(resp, r#"{"type":"progress","percent":40}"#);
    }
}
