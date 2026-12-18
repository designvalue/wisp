//! Model registry and verified downloads (FR-02.05, FR-07.05, FR-07.17).
//!
//! The registry (`models/registry.json`) is compiled in. Every model is pinned
//! to an upstream revision and SHA-256. Downloads go to `<file>.part`, resume
//! with HTTP range requests, and are only renamed into place after the
//! checksum matches, so a model on disk is always a verified model.
//! Network access happens only when the user asks for a download.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const REGISTRY_JSON: &str = include_str!("../../../../models/registry.json");

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("unknown model '{0}'")]
    Unknown(String),
    #[error("download failed: {0}")]
    Network(String),
    #[error("download cancelled")]
    Cancelled,
    #[error("the downloaded file did not match its checksum and was removed; please try again")]
    ChecksumMismatch,
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid model registry: {0}")]
    Registry(String),
}

pub type Result<T> = std::result::Result<T, ModelError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub description: String,
    pub file: String,
    pub url: String,
    pub source: String,
    pub revision: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub license: String,
    pub license_url: String,
    pub attribution: String,
    pub multilingual: bool,
    pub min_ram_gb: u32,
}

#[derive(Deserialize)]
struct RegistryFile {
    models: Vec<RawSpec>,
}

/// registry.json uses snake_case; the app/UI uses camelCase.
#[derive(Deserialize)]
struct RawSpec {
    id: String,
    kind: String,
    name: String,
    description: String,
    file: String,
    url: String,
    source: String,
    revision: String,
    sha256: String,
    size_bytes: u64,
    license: String,
    license_url: String,
    attribution: String,
    multilingual: bool,
    min_ram_gb: u32,
}

/// Licenses allowed in the default bundle (PRD §24.4).
const PERMISSIVE: &[&str] = &["MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "Unlicense", "CC0-1.0"];

pub fn registry() -> Result<Vec<ModelSpec>> {
    let file: RegistryFile =
        serde_json::from_str(REGISTRY_JSON).map_err(|e| ModelError::Registry(e.to_string()))?;
    let mut out = Vec::new();
    for r in file.models {
        if !PERMISSIVE.contains(&r.license.as_str()) {
            return Err(ModelError::Registry(format!("{} has non-permissive license {}", r.id, r.license)));
        }
        if r.sha256.len() != 64 || !r.url.contains(&r.revision) {
            return Err(ModelError::Registry(format!("{} must pin a revision and sha256", r.id)));
        }
        out.push(ModelSpec {
            id: r.id,
            kind: r.kind,
            name: r.name,
            description: r.description,
            file: r.file,
            url: r.url,
            source: r.source,
            revision: r.revision,
            sha256: r.sha256.to_lowercase(),
            size_bytes: r.size_bytes,
            license: r.license,
            license_url: r.license_url,
            attribution: r.attribution,
            multilingual: r.multilingual,
            min_ram_gb: r.min_ram_gb,
        });
    }
    Ok(out)
}

pub fn find(id: &str) -> Result<ModelSpec> {
    registry()?.into_iter().find(|m| m.id == id).ok_or_else(|| ModelError::Unknown(id.into()))
}

/// The most capable speech model whose RAM tier fits this machine (PRD §11 / §24.3).
pub fn recommend_speech(total_ram_bytes: u64) -> Option<String> {
    let gb = (total_ram_bytes as f64 / 1024f64.powi(3)).round() as u32;
    let mut models = registry().ok()?.into_iter().filter(|m| m.kind == "speech").collect::<Vec<_>>();
    models.sort_by_key(|m| m.min_ram_gb);
    models
        .iter()
        .rev()
        .find(|m| m.min_ram_gb <= gb)
        .or_else(|| models.first())
        .map(|m| m.id.clone())
}

/// The most capable AI (language) model whose RAM tier fits (PRD §24.3:
/// 8 GB → 1.7B, 16 GB → 4B, 32 GB → 8B, 48 GB+ → 14B).
pub fn recommend_llm(total_ram_bytes: u64) -> Option<String> {
    let gb = (total_ram_bytes as f64 / 1024f64.powi(3)).round() as u32;
    let mut models = registry().ok()?.into_iter().filter(|m| m.kind == "llm").collect::<Vec<_>>();
    models.sort_by_key(|m| m.min_ram_gb);
    models.iter().rev().find(|m| m.min_ram_gb <= gb).or_else(|| models.first()).map(|m| m.id.clone())
}

/// Support models that make transcripts better: voice detection and the two
/// speaker-diarization models. Downloaded together as one add-on.
pub const ADDON_KINDS: &[&str] = &["vad", "segmentation", "embedding"];

pub fn addons() -> Result<Vec<ModelSpec>> {
    Ok(registry()?.into_iter().filter(|m| ADDON_KINDS.contains(&m.kind.as_str())).collect())
}

/// The installed model of a kind, if any (add-ons have one model per kind).
pub fn installed_of_kind(store: &ModelStore, kind: &str) -> Option<ModelSpec> {
    registry().ok()?.into_iter().find(|m| m.kind == kind && store.state(m) == ModelState::Installed)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum ModelState {
    Missing,
    Partial { downloaded_bytes: u64 },
    Installed,
}

/// Where models live on disk.
#[derive(Debug, Clone)]
pub struct ModelStore {
    dir: PathBuf,
}

impl ModelStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn path(&self, spec: &ModelSpec) -> PathBuf {
        self.dir.join(&spec.file)
    }

    fn part_path(&self, spec: &ModelSpec) -> PathBuf {
        self.dir.join(format!("{}.part", spec.file))
    }

    /// A model counts as installed when the final file exists with the right size
    /// (its checksum was verified before it was renamed into place).
    pub fn state(&self, spec: &ModelSpec) -> ModelState {
        if fs::metadata(self.path(spec)).map(|m| m.len() == spec.size_bytes).unwrap_or(false) {
            return ModelState::Installed;
        }
        match fs::metadata(self.part_path(spec)) {
            Ok(m) if m.len() > 0 => ModelState::Partial { downloaded_bytes: m.len() },
            _ => ModelState::Missing,
        }
    }

    pub fn delete(&self, spec: &ModelSpec) -> Result<()> {
        for p in [self.path(spec), self.part_path(spec)] {
            match fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// Downloads (or resumes) a model, verifying its SHA-256.
    /// `progress(downloaded, total)` is called as bytes arrive.
    pub fn download(
        &self,
        spec: &ModelSpec,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        let final_path = self.path(spec);
        if self.state(spec) == ModelState::Installed {
            return Ok(final_path);
        }
        let part = self.part_path(spec);
        let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if have > spec.size_bytes {
            fs::remove_file(&part)?;
            have = 0;
        }

        // Hash what we already have so a resumed download is still fully verified.
        let mut hasher = Sha256::new();
        if have > 0 {
            hash_file_into(&part, &mut hasher)?;
        }

        if have < spec.size_bytes {
            let mut req = ureq::get(&spec.url);
            if have > 0 {
                req = req.header("Range", format!("bytes={have}-"));
            }
            let resp = req.call().map_err(|e| ModelError::Network(e.to_string()))?;
            let status = resp.status().as_u16();
            if have > 0 && status == 200 {
                // Server ignored the range: start over.
                tracing::info!(model = %spec.id, "server ignored range request; restarting download");
                have = 0;
                hasher = Sha256::new();
            } else if have > 0 && status != 206 {
                return Err(ModelError::Network(format!("unexpected HTTP status {status}")));
            }
            let mut file = OpenOptions::new().create(true).write(true).append(have > 0).truncate(have == 0).open(&part)?;
            let mut reader = resp.into_body().into_reader();
            let mut buf = vec![0u8; 256 * 1024];
            let mut done = have;
            progress(done, spec.size_bytes);
            loop {
                if cancel.load(Ordering::Relaxed) {
                    file.flush()?;
                    return Err(ModelError::Cancelled);
                }
                let n = reader.read(&mut buf).map_err(|e| ModelError::Network(e.to_string()))?;
                if n == 0 {
                    break;
                }
                if done + n as u64 > spec.size_bytes {
                    drop(file);
                    let _ = fs::remove_file(&part);
                    return Err(ModelError::ChecksumMismatch);
                }
                file.write_all(&buf[..n])?;
                hasher.update(&buf[..n]);
                done += n as u64;
                progress(done, spec.size_bytes);
            }
            file.flush()?;
            if done != spec.size_bytes {
                return Err(ModelError::Network(format!(
                    "connection closed early ({done} of {} bytes); try again to resume",
                    spec.size_bytes
                )));
            }
        }

        let digest = hex::encode(hasher.finalize());
        if digest != spec.sha256 {
            let _ = fs::remove_file(&part);
            return Err(ModelError::ChecksumMismatch);
        }
        fs::rename(&part, &final_path)?;
        Ok(final_path)
    }
}

impl ModelStore {
    /// Installs a model shipped with the app (the offline installer) from
    /// `src`: checks its size and SHA-256, then hard-links it into the store
    /// (no second copy on the same disk) or copies it. Returns `false` when
    /// the model was already installed.
    pub fn install_bundled(&self, spec: &ModelSpec, src: &Path) -> Result<bool> {
        if self.state(spec) == ModelState::Installed {
            return Ok(false);
        }
        if fs::metadata(src)?.len() != spec.size_bytes {
            return Err(ModelError::ChecksumMismatch);
        }
        let mut hasher = Sha256::new();
        hash_file_into(src, &mut hasher)?;
        if hex::encode(hasher.finalize()) != spec.sha256 {
            return Err(ModelError::ChecksumMismatch);
        }
        fs::create_dir_all(&self.dir)?;
        let dst = self.path(spec);
        let part = self.part_path(spec);
        let _ = fs::remove_file(&part);
        if fs::hard_link(src, &part).is_err() {
            fs::copy(src, &part)?;
        }
        fs::rename(&part, &dst)?;
        Ok(true)
    }
}

fn hash_file_into(path: &Path, hasher: &mut Sha256) -> Result<()> {
    let mut f = File::open(path)?;
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        hasher.update(&buf[..n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_valid_pinned_and_permissive() {
        let models = registry().unwrap();
        assert!(models.len() >= 3);
        for m in &models {
            assert!(m.url.starts_with("https://"), "{}", m.id);
            assert!(m.url.contains(&m.revision), "{} url must pin the revision", m.id);
            assert_eq!(m.sha256.len(), 64);
            assert!(m.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(PERMISSIVE.contains(&m.license.as_str()));
        }
        let mut ids = models.iter().map(|m| &m.id).collect::<Vec<_>>();
        ids.dedup();
        assert_eq!(ids.len(), models.len(), "ids must be unique");
        for kind in ADDON_KINDS {
            assert_eq!(models.iter().filter(|m| m.kind == *kind).count(), 1, "exactly one {kind} model");
        }
    }

    #[test]
    fn recommends_by_ram_tier() {
        let gb = |n: u64| n * 1024 * 1024 * 1024;
        assert_eq!(recommend_speech(gb(4)).as_deref(), Some("whisper-base"));
        assert_eq!(recommend_speech(gb(8)).as_deref(), Some("whisper-base"));
        assert_eq!(recommend_speech(gb(16)).as_deref(), Some("whisper-small"));
        assert_eq!(recommend_speech(gb(64)).as_deref(), Some("whisper-large-v3-turbo-q5"));
        assert_eq!(recommend_llm(gb(8)).as_deref(), Some("qwen3-1.7b-q8"));
        assert_eq!(recommend_llm(gb(16)).as_deref(), Some("qwen3-4b-q4"));
        assert_eq!(recommend_llm(gb(36)).as_deref(), Some("qwen3-8b-q4"));
        assert_eq!(recommend_llm(gb(64)).as_deref(), Some("qwen3-14b-q4"));
    }

    #[test]
    fn state_reflects_files_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let mut spec = find("whisper-base").unwrap();
        spec.size_bytes = 4;
        assert_eq!(store.state(&spec), ModelState::Missing);
        fs::write(dir.path().join("ggml-base.bin.part"), b"ab").unwrap();
        assert_eq!(store.state(&spec), ModelState::Partial { downloaded_bytes: 2 });
        fs::write(dir.path().join("ggml-base.bin"), b"abcd").unwrap();
        assert_eq!(store.state(&spec), ModelState::Installed);
        store.delete(&spec).unwrap();
        assert_eq!(store.state(&spec), ModelState::Missing);
    }

    #[test]
    fn complete_part_file_is_verified_without_network() {
        // A fully downloaded .part with the right hash is accepted offline.
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let mut spec = find("whisper-base").unwrap();
        let body = b"hello model";
        spec.size_bytes = body.len() as u64;
        spec.sha256 = hex::encode(Sha256::digest(body));
        spec.url = "https://invalid.invalid/never-called".into();
        fs::write(dir.path().join("ggml-base.bin.part"), body).unwrap();
        let path = store.download(&spec, &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(fs::read(path).unwrap(), body);
        assert_eq!(store.state(&spec), ModelState::Installed);
    }

    #[test]
    fn corrupt_part_file_is_rejected_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::new(dir.path());
        let mut spec = find("whisper-base").unwrap();
        spec.size_bytes = 5;
        spec.sha256 = hex::encode(Sha256::digest(b"right"));
        fs::write(dir.path().join("ggml-base.bin.part"), b"wrong").unwrap();
        let err = store.download(&spec, &AtomicBool::new(false), |_, _| {}).unwrap_err();
        assert!(matches!(err, ModelError::ChecksumMismatch));
        assert_eq!(store.state(&spec), ModelState::Missing);
    }
}

#[cfg(test)]
mod serde_tests {
    use super::*;

    #[test]
    fn state_serializes_for_the_ui() {
        let v = serde_json::to_value(ModelState::Partial { downloaded_bytes: 5 }).unwrap();
        assert_eq!(v, serde_json::json!({"state": "partial", "downloadedBytes": 5}));
        let v = serde_json::to_value(ModelState::Installed).unwrap();
        assert_eq!(v, serde_json::json!({"state": "installed"}));
    }

    #[test]
    fn bundled_model_installs_only_when_its_checksum_matches() {
        let dir = tempfile::tempdir().unwrap();
        let bundled = dir.path().join("bundled.bin");
        std::fs::write(&bundled, b"right").unwrap();
        let mut spec = find("whisper-base").unwrap();
        spec.size_bytes = 5;
        spec.sha256 = hex::encode(Sha256::digest(b"right"));
        let store = ModelStore::new(dir.path().join("models"));
        assert!(store.install_bundled(&spec, &bundled).unwrap());
        assert_eq!(store.state(&spec), ModelState::Installed);
        assert!(!store.install_bundled(&spec, &bundled).unwrap(), "already installed");

        let other = ModelStore::new(dir.path().join("other"));
        spec.sha256 = hex::encode(Sha256::digest(b"wrong"));
        assert!(matches!(other.install_bundled(&spec, &bundled), Err(ModelError::ChecksumMismatch)));
        assert_eq!(other.state(&spec), ModelState::Missing);
    }
}
