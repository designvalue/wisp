//! Runs the `wisp-llm` engine as a child process and talks to it over the
//! JSON-lines protocol. Implements [`Backend`] so the harness can use it.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::harness::{Backend, Generated};
use crate::protocol::{EngineSettings, Message, Request, Response};

pub const CRASHED: &str = "The AI engine stopped unexpectedly (it may have run out of memory). Try a smaller AI model in Settings → AI Models.";

/// File name of the engine next to the Wisp executable.
pub const ENGINE_FILE: &str = if cfg!(windows) { "wisp-llm.exe" } else { "wisp-llm" };

/// Kills the engine from another thread (cancel, quit).
#[derive(Clone)]
pub struct Killer(Arc<Mutex<Child>>);

impl Killer {
    pub fn kill(&self) {
        if let Ok(mut c) = self.0.lock() {
            let _ = c.kill();
        }
    }
}

/// Called with the engine's loading stage, done and total.
pub type StageFn = Box<dyn FnMut(&str, u32, u32) + Send>;

pub struct EngineProcess {
    child: Arc<Mutex<Child>>,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    model: PathBuf,
    settings: EngineSettings,
    /// Loading/reading/writing progress of the current call.
    pub on_stage: Option<StageFn>,
}

impl EngineProcess {
    pub fn spawn(exe: &Path, model: PathBuf, settings: EngineSettings) -> Result<Self, String> {
        let mut child = Command::new(exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("could not start the AI engine ({}): {e}", exe.display()))?;
        let stdin = child.stdin.take().ok_or("the AI engine has no input")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("the AI engine has no output")?);
        Ok(Self { child: Arc::new(Mutex::new(child)), stdin, stdout, model, settings, on_stage: None })
    }

    pub fn killer(&self) -> Killer {
        Killer(self.child.clone())
    }

    fn call(&mut self, req: &Request, progress: &mut dyn FnMut(u32, u32)) -> Result<Response, String> {
        let line = serde_json::to_string(req).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{line}").and_then(|_| self.stdin.flush()).map_err(|_| CRASHED.to_string())?;
        loop {
            let mut buf = String::new();
            let n = self.stdout.read_line(&mut buf).map_err(|_| CRASHED.to_string())?;
            if n == 0 {
                return Err(CRASHED.into());
            }
            match serde_json::from_str::<Response>(buf.trim()) {
                Ok(Response::Progress { stage, done, total }) => {
                    if stage == "writing" {
                        progress(done, total);
                    }
                    if let Some(f) = self.on_stage.as_mut() {
                        f(&stage, done, total);
                    }
                }
                Ok(Response::Error { message }) => return Err(message),
                Ok(other) => return Ok(other),
                Err(_) => {} // not protocol output
            }
        }
    }
}

impl EngineProcess {
    /// Embeddings from a search model, which the engine keeps loaded beside
    /// the chat model.
    pub fn embed(&mut self, model: &Path, texts: &[String], dims: u32, max_tokens: u32) -> Result<Vec<Vec<f32>>, String> {
        let req = Request::Embed { model: model.to_path_buf(), gpu: self.settings.gpu, texts: texts.to_vec(), dims, max_tokens };
        match self.call(&req, &mut |_, _| {})? {
            Response::Embedded { vectors, .. } if vectors.len() == texts.len() => Ok(vectors),
            _ => Err("unexpected reply from the AI engine".into()),
        }
    }
}

impl Backend for EngineProcess {
    fn count_tokens(&mut self, texts: &[String]) -> Result<Vec<u32>, String> {
        match self.call(&Request::CountTokens { model: self.model.clone(), texts: texts.to_vec() }, &mut |_, _| {})? {
            Response::Counts { counts } if counts.len() == texts.len() => Ok(counts),
            _ => Err("unexpected reply from the AI engine".into()),
        }
    }

    fn generate(
        &mut self,
        system: &str,
        user: &str,
        output: &crate::harness::Output,
        max_tokens: u32,
        temperature: f32,
        seed: u32,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<Generated, String> {
        let req = Request::Generate {
            model: self.model.clone(),
            settings: self.settings,
            messages: vec![Message::system(system), Message::user(user)],
            grammar: Some(output.grammar.to_string()),
            max_tokens,
            temperature,
            seed,
        };
        match self.call(&req, progress)? {
            Response::Generated { text, finished, .. } => Ok(Generated { text, finished }),
            _ => Err("unexpected reply from the AI engine".into()),
        }
    }
}

impl Drop for EngineProcess {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
