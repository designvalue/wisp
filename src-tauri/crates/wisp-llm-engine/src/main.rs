//! `wisp-llm`: Wisp's local language-model engine (llama.cpp, GGUF).
//!
//! Runs as a child process of Wisp and speaks the JSON-lines protocol in
//! `wisp_llm::protocol`. Keeps one model loaded between requests; exits as
//! soon as Wisp closes its end of the pipe. Nothing here touches the network.

use std::io::{BufRead, Write};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use llama_cpp_2::context::params::{LlamaContextParams, LlamaPoolingType};
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::sampling::LlamaSampler;
use wisp_llm::protocol::{chatml_parts, EngineSettings, Message, Request, Response};

static PROTOCOL: std::sync::OnceLock<Mutex<Box<dyn Write + Send>>> = std::sync::OnceLock::new();

/// A private copy of stdout for replies; fd 1 then points at stderr so native
/// prints cannot corrupt the protocol (Unix).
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

fn progress(stage: &str, done: u32, total: u32) {
    send(&Response::Progress { stage: stage.into(), done, total });
}

struct Loaded {
    path: PathBuf,
    gpu: bool,
    model: LlamaModel,
}

struct Engine {
    backend: LlamaBackend,
    loaded: Option<Loaded>,
    /// The search (embedding) model, kept apart from the chat model: it is
    /// small, and Ask AI needs both for one question.
    embedder: Option<Loaded>,
}

type Res<T> = Result<T, String>;

impl Engine {
    fn model(&mut self, path: &PathBuf, gpu: bool) -> Res<&LlamaModel> {
        let reuse = self.loaded.as_ref().is_some_and(|l| &l.path == path && l.gpu == gpu);
        if !reuse {
            self.loaded = None; // one model at a time; frees memory first
            progress("loading", 0, 100);
            // llama.cpp reports many times per percent; send each step once.
            let last = std::sync::atomic::AtomicU32::new(0);
            let params = LlamaModelParams::default()
                .with_n_gpu_layers(if gpu { 999 } else { 0 })
                .with_progress_callback(move |p| {
                    let pct = ((p * 100.0) as u32).min(100);
                    if last.swap(pct, std::sync::atomic::Ordering::Relaxed) != pct {
                        progress("loading", pct, 100);
                    }
                    true
                });
            let model = LlamaModel::load_from_file(&self.backend, path, &params)
                .map_err(|e| format!("could not load the AI model: {e}"))?;
            self.loaded = Some(Loaded { path: path.clone(), gpu, model });
        }
        Ok(&self.loaded.as_ref().expect("just loaded").model)
    }

    fn embed(&mut self, path: &PathBuf, gpu: bool, texts: &[String], dims: u32, max_tokens: u32) -> Res<Response> {
        let started = Instant::now();
        let gpu = gpu && cfg!(target_os = "macos");
        if !self.embedder.as_ref().is_some_and(|l| &l.path == path && l.gpu == gpu) {
            self.embedder = None;
            let params = LlamaModelParams::default().with_n_gpu_layers(if gpu { 999 } else { 0 });
            let model = LlamaModel::load_from_file(&self.backend, path, &params)
                .map_err(|e| format!("could not load the search model: {e}"))?;
            self.embedder = Some(Loaded { path: path.clone(), gpu, model });
        }
        let model = &self.embedder.as_ref().expect("just loaded").model;
        let max_tokens = max_tokens.clamp(16, 2048) as usize;
        let n = (max_tokens + 8) as u32;
        let threads = std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(4).clamp(1, 8);
        let ctx_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(n))
            .with_n_batch(n)
            .with_n_ubatch(n)
            .with_n_threads(threads)
            .with_n_threads_batch(threads)
            .with_embeddings(true)
            .with_pooling_type(LlamaPoolingType::Last);
        let mut ctx = model
            .new_context(&self.backend, ctx_params)
            .map_err(|e| format!("not enough memory for the search model: {e}"))?;
        let eos = model.vocab().tokenize(b"<|endoftext|>", false, true);
        let mut vectors = Vec::with_capacity(texts.len());
        let mut batch = LlamaBatch::new(n as usize, 1);
        for (i, text) in texts.iter().enumerate() {
            let mut tokens = model.vocab().tokenize(text.as_bytes(), false, false);
            tokens.truncate(max_tokens);
            // Qwen3-Embedding pools the end-of-text token.
            tokens.extend(eos.iter().copied());
            ctx.clear_kv_cache();
            batch.clear();
            let last = tokens.len() - 1;
            for (pos, t) in tokens.iter().enumerate() {
                batch.add(*t, pos as i32, &[0], pos == last).map_err(|e| e.to_string())?;
            }
            ctx.decode(&mut batch).map_err(|e| format!("the search model failed: {e}"))?;
            let full = ctx.embeddings_seq_ith(0).map_err(|e| format!("the search model gave no result: {e}"))?;
            let mut v: Vec<f32> = full[..(dims as usize).min(full.len())].to_vec();
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-12);
            v.iter_mut().for_each(|x| *x /= norm);
            vectors.push(v);
            if texts.len() > 4 {
                progress("embedding", i as u32 + 1, texts.len() as u32);
            }
        }
        Ok(Response::Embedded { vectors, millis: started.elapsed().as_millis() as u64 })
    }

    fn count(&mut self, path: &PathBuf, texts: &[String]) -> Res<Vec<u32>> {
        let gpu = self.loaded.as_ref().map(|l| l.gpu).unwrap_or(cfg!(target_os = "macos"));
        let model = self.model(path, gpu)?;
        let vocab = model.vocab();
        Ok(texts.iter().map(|t| vocab.tokenize(t.as_bytes(), false, false).len() as u32).collect())
    }

    #[allow(clippy::too_many_arguments)]
    fn generate(
        &mut self,
        path: &PathBuf,
        settings: EngineSettings,
        messages: &[Message],
        grammar: Option<&str>,
        max_tokens: u32,
        temperature: f32,
        seed: u32,
    ) -> Res<Response> {
        let started = Instant::now();
        let threads = if settings.threads > 0 {
            settings.threads
        } else {
            std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(4).clamp(1, 8)
        };
        let gpu = settings.gpu && cfg!(target_os = "macos");
        // Borrow the model, then build everything that needs the backend.
        let backend: *const LlamaBackend = &self.backend;
        let model = self.model(path, gpu)?;
        let backend = unsafe { &*backend };
        let n_ctx = settings.ctx_size.clamp(1024, model.n_ctx_train().max(1024));
        let ctx_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(n_ctx))
            .with_n_batch(512)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let mut ctx = model
            .new_context(backend, ctx_params)
            .map_err(|e| format!("not enough memory for the AI model's working space: {e}"))?;

        // Markup is read as special tokens; message content never is.
        let mut tokens = Vec::new();
        for (i, (piece, special)) in chatml_parts(messages, true).iter().enumerate() {
            tokens.extend(model.vocab().tokenize(piece.as_bytes(), i == 0, *special));
        }
        let prompt_tokens = tokens.len() as u32;
        if prompt_tokens + max_tokens.min(256) > n_ctx {
            return Err(format!("the text is too long for the AI model ({prompt_tokens} tokens, room for {n_ctx})"));
        }
        let room = n_ctx - prompt_tokens;
        let max_tokens = max_tokens.min(room);

        // Read the prompt in batches; only the last token needs logits.
        let mut batch = LlamaBatch::new(512, 1);
        let last = tokens.len() - 1;
        for (start, chunk) in tokens.chunks(512).enumerate().map(|(i, c)| (i * 512, c)) {
            batch.clear();
            for (j, t) in chunk.iter().enumerate() {
                let pos = start + j;
                batch.add(*t, pos as i32, &[0], pos == last).map_err(|e| e.to_string())?;
            }
            ctx.decode(&mut batch).map_err(|e| format!("the AI model failed while reading: {e}"))?;
            progress("reading", (start + chunk.len()) as u32, prompt_tokens);
        }

        let mut samplers = Vec::new();
        if let Some(g) = grammar {
            samplers.push(LlamaSampler::grammar(model, g, "root").map_err(|e| format!("invalid answer format: {e:?}"))?);
        }
        if temperature <= 0.0 {
            samplers.push(LlamaSampler::greedy());
        } else {
            // Qwen3 non-thinking recommendations, slightly cooler for extraction.
            samplers.push(LlamaSampler::top_k(20));
            samplers.push(LlamaSampler::top_p(0.8, 1));
            samplers.push(LlamaSampler::temp(temperature));
            samplers.push(LlamaSampler::dist(seed));
        }
        let mut sampler = LlamaSampler::chain_simple(samplers);

        let vocab = model.vocab();
        let mut out: Vec<u8> = Vec::new();
        let mut pos = tokens.len() as i32;
        let mut idx = batch.n_tokens() - 1;
        let mut produced = 0u32;
        let mut finished = false;
        while produced < max_tokens {
            let token = sampler.sample(&ctx, idx);
            if vocab.is_eog(token) {
                finished = true;
                break;
            }
            out.extend(vocab.token_to_piece(token, false, None));
            produced += 1;
            if produced.is_multiple_of(16) {
                progress("writing", produced, max_tokens);
            }
            batch.clear();
            batch.add(token, pos, &[0], true).map_err(|e| e.to_string())?;
            pos += 1;
            idx = 0;
            ctx.decode(&mut batch).map_err(|e| format!("the AI model failed while writing: {e}"))?;
        }
        Ok(Response::Generated {
            text: String::from_utf8_lossy(&out).into_owned(),
            prompt_tokens,
            output_tokens: produced,
            millis: started.elapsed().as_millis() as u64,
            finished,
        })
    }
}

/// Ends the process without running exit handlers. `exit()` would tear down
/// llama.cpp's global state (backends, Metal) while the main thread may still
/// be using it, which can crash instead of exiting.
fn quit_now() -> ! {
    #[cfg(unix)]
    unsafe {
        libc::_exit(0)
    }
    #[cfg(not(unix))]
    std::process::exit(0)
}

fn main() {
    let _ = PROTOCOL.set(Mutex::new(protocol_out()));
    let mut backend = match LlamaBackend::init() {
        Ok(b) => b,
        Err(e) => {
            send(&Response::Error { message: format!("could not start the AI engine: {e}") });
            std::process::exit(1);
        }
    };
    if std::env::var_os("WISP_LLAMA_LOG").is_none() {
        backend.void_logs();
    }
    let mut engine = Engine { backend, loaded: None, embedder: None };

    // Read requests on their own thread so the engine exits at once when Wisp
    // goes away (its end of the pipe closes), even in the middle of a job.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
        quit_now();
    });

    for line in rx {
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Request>(&line) {
            Err(e) => Response::Error { message: format!("bad request: {e}") },
            Ok(Request::CountTokens { model, texts }) => match engine.count(&model, &texts) {
                Ok(counts) => Response::Counts { counts },
                Err(message) => Response::Error { message },
            },
            Ok(Request::Generate { model, settings, messages, grammar, max_tokens, temperature, seed }) => engine
                .generate(&model, settings, &messages, grammar.as_deref(), max_tokens, temperature, seed)
                .unwrap_or_else(|message| Response::Error { message }),
            Ok(Request::Embed { model, gpu, texts, dims, max_tokens }) => {
                engine.embed(&model, gpu, &texts, dims, max_tokens).unwrap_or_else(|message| Response::Error { message })
            }
        };
        send(&resp);
    }
}
