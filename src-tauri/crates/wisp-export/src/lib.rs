//! Offline exports for a meeting (PRD §26). Everything is generated on this
//! computer from data the app passes in; nothing here touches the network.
//!
//! Rules carried from the PRD: unconfirmed AI items are labelled as
//! suggestions, missing owners/deadlines stay "Not said", translations are
//! marked as translations, and audio that was not kept is reported as missing
//! rather than recreated.

pub mod audio;
pub mod data;
pub mod doc;
pub mod docx;
pub mod model;
pub mod pdf;

use model::{safe_name, MeetingExport, Options};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Csv(#[from] csv::Error),
    #[error("{0}")]
    Xlsx(#[from] rust_xlsxwriter::XlsxError),
    #[error("{0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Export cancelled")]
    Cancelled,
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, ExportError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Artifact {
    Transcript,
    Summary,
    Minutes,
    Decisions,
    Actions,
    OpenQuestions,
    Notes,
    /// Microphone and system mixed into one track.
    AudioMix,
    /// Each channel as recorded.
    AudioChannels,
    Metadata,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Md,
    Txt,
    Pdf,
    Docx,
    Json,
    Csv,
    Xlsx,
    Srt,
    Vtt,
    Wav,
    Flac,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Format::Md => "md",
            Format::Txt => "txt",
            Format::Pdf => "pdf",
            Format::Docx => "docx",
            Format::Json => "json",
            Format::Csv => "csv",
            Format::Xlsx => "xlsx",
            Format::Srt => "srt",
            Format::Vtt => "vtt",
            Format::Wav => "wav",
            Format::Flac => "flac",
        }
    }
}

impl Artifact {
    pub fn formats(self) -> &'static [Format] {
        use Format::*;
        match self {
            Artifact::Transcript => &[Md, Txt, Pdf, Docx, Json, Srt, Vtt],
            Artifact::Summary | Artifact::Minutes | Artifact::Decisions => &[Md, Pdf, Docx, Txt],
            Artifact::Actions => &[Csv, Xlsx, Json, Md, Pdf, Docx, Txt],
            Artifact::OpenQuestions => &[Md, Txt],
            Artifact::Notes => &[Md, Txt],
            Artifact::AudioMix | Artifact::AudioChannels => &[Wav, Flac],
            Artifact::Metadata => &[Json],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Artifact::Transcript => "Transcript",
            Artifact::Summary => "Summary",
            Artifact::Minutes => "Minutes",
            Artifact::Decisions => "Decisions",
            Artifact::Actions => "Action items",
            Artifact::OpenQuestions => "Open questions",
            Artifact::Notes => "Notes",
            Artifact::AudioMix => "Recording",
            Artifact::AudioChannels => "Recording",
            Artifact::Metadata => "Meeting-Metadata",
        }
    }

    /// Folder inside a meeting ZIP (PRD §26 package structure).
    fn folder(self) -> &'static str {
        match self {
            Artifact::Transcript => "Transcripts",
            Artifact::Summary | Artifact::Minutes | Artifact::Decisions | Artifact::Actions | Artifact::OpenQuestions => "Intelligence",
            Artifact::Notes => "Notes",
            Artifact::AudioMix | Artifact::AudioChannels => "Recording",
            Artifact::Metadata => "",
        }
    }

    fn is_audio(self) -> bool {
        matches!(self, Artifact::AudioMix | Artifact::AudioChannels)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub artifact: Artifact,
    pub format: Format,
    /// Transcripts only: the translation instead of the original.
    #[serde(default)]
    pub translated: bool,
}

impl Item {
    pub fn new(artifact: Artifact, format: Format) -> Self {
        Self { artifact, format, translated: false }
    }
}

fn check(m: &MeetingExport, item: &Item) -> Result<()> {
    if !item.artifact.formats().contains(&item.format) {
        return Err(ExportError::Unsupported(format!("{} can't be exported as {}", item.artifact.label(), item.format.ext().to_uppercase())));
    }
    if item.translated {
        let ok = match item.artifact {
            Artifact::Transcript => m.has_translation(),
            Artifact::Summary | Artifact::Minutes | Artifact::Decisions | Artifact::Actions | Artifact::OpenQuestions => {
                m.has_intel_translation()
            }
            _ => false,
        };
        if !ok {
            return Err(ExportError::Unsupported("This meeting has no translation to export.".into()));
        }
    }
    Ok(())
}

/// File name for one item (no folder), e.g. "Weekly sync - Transcript (Tamil).pdf".
pub fn file_name(m: &MeetingExport, item: &Item) -> String {
    let base = safe_name(&m.title);
    let mut label = item.artifact.label().to_string();
    if item.translated {
        if let Some(lang) = &m.translation_language {
            label = format!("{label} ({})", safe_name(lang));
        }
    }
    if item.artifact == Artifact::AudioMix {
        label = "Recording".into();
    }
    if item.artifact == Artifact::Metadata {
        return "Meeting-Metadata.json".into();
    }
    format!("{base} - {label}.{}", item.format.ext())
}

/// Audio that exists for this meeting: (channel, path). Retention may have
/// deleted it; then it is simply absent.
fn kept_audio(m: &MeetingExport) -> Vec<(&str, &Path)> {
    m.recordings
        .iter()
        .filter(|r| r.retained && r.path.is_file())
        .map(|r| (r.channel.as_str(), r.path.as_path()))
        .collect()
}

pub fn has_audio(m: &MeetingExport) -> bool {
    !kept_audio(m).is_empty()
}

fn channel_label(c: &str) -> &str {
    match c {
        "microphone" => "Microphone",
        "system" => "System audio",
        other => other,
    }
}

/// Renders a non-audio item to bytes.
pub fn render(m: &MeetingExport, item: &Item, opts: &Options) -> Result<Vec<u8>> {
    check(m, item)?;
    let mut o = opts.clone();
    o.translated = item.translated;
    let text = |d: doc::Doc| -> Result<Vec<u8>> {
        Ok(match item.format {
            Format::Md => doc::to_markdown(&d).into_bytes(),
            Format::Txt => doc::to_text(&d).into_bytes(),
            Format::Pdf => pdf::render(&d)?,
            Format::Docx => docx::render(&d)?,
            f => return Err(ExportError::Unsupported(format!("{} as {}", d.title, f.ext()))),
        })
    };
    // Summary, minutes, decisions and actions in translation: the same
    // builders on a translated copy, with a note saying what it is.
    let translated_copy;
    let m = if item.translated && item.artifact != Artifact::Transcript {
        let (tm, missing) = m.in_translation();
        translated_copy = tm;
        let lang = m.translation_language.clone().unwrap_or_default();
        let mut note = format!(
            "Translated into {lang} on this computer by Wisp AI. The original is the record; owners, deadlines and statuses are unchanged."
        );
        if missing > 0 {
            note.push_str(&format!(" {missing} item(s) have no translation and are shown in the original."));
        }
        if !matches!(item.format, Format::Csv | Format::Xlsx | Format::Json) {
            let with_note = |mut d: doc::Doc| {
                d.sections.insert(0, doc::Section { heading: None, blocks: vec![doc::Block::Note { text: note.clone() }] });
                d
            };
            return match item.artifact {
                Artifact::Summary => text(with_note(doc::summary(&translated_copy))),
                Artifact::Minutes => text(with_note(doc::minutes(&translated_copy))),
                Artifact::Decisions => text(with_note(doc::decisions(&translated_copy))),
                Artifact::Actions => text(with_note(doc::actions(&translated_copy))),
                _ => text(with_note(doc::open_questions(&translated_copy))),
            };
        }
        &translated_copy
    } else {
        m
    };
    match (item.artifact, item.format) {
        (Artifact::Transcript, Format::Json) => data::transcript_json(m, &o),
        (Artifact::Transcript, Format::Srt) => Ok(data::srt(m, &o).into_bytes()),
        (Artifact::Transcript, Format::Vtt) => Ok(data::vtt(m, &o).into_bytes()),
        (Artifact::Transcript, _) => text(doc::transcript(m, &o)),
        (Artifact::Summary, _) => text(doc::summary(m)),
        (Artifact::Minutes, _) => text(doc::minutes(m)),
        (Artifact::Decisions, _) => text(doc::decisions(m)),
        (Artifact::Actions, Format::Csv) => data::actions_csv(m),
        (Artifact::Actions, Format::Xlsx) => data::actions_xlsx(m),
        (Artifact::Actions, Format::Json) => data::actions_json(m),
        (Artifact::Actions, _) => text(doc::actions(m)),
        (Artifact::OpenQuestions, _) => text(doc::open_questions(m)),
        // The user's own notes, exactly as written.
        (Artifact::Notes, _) => Ok(m.notes_md.clone().into_bytes()),
        (Artifact::Metadata, _) => data::metadata_json(m, &serde_json::Value::Null),
        (a, _) if a.is_audio() => Err(ExportError::Unsupported("Audio is written with write_file or write_zip".into())),
        _ => unreachable!(),
    }
}

/// The "complete meeting" package (FR-20): everything Wisp holds, in
/// portable formats, original and translated transcripts both included.
pub fn complete_items(m: &MeetingExport, audio: Option<Format>) -> Vec<Item> {
    use Artifact::*;
    use Format::*;
    let mut v = vec![
        Item::new(Transcript, Md),
        Item::new(Transcript, Pdf),
        Item::new(Transcript, Json),
        Item::new(Transcript, Srt),
        Item::new(Transcript, Vtt),
    ];
    if m.has_translation() {
        v.push(Item { artifact: Transcript, format: Md, translated: true });
        v.push(Item { artifact: Transcript, format: Pdf, translated: true });
    }
    let intel_tr = m.has_intel_translation();
    if m.intel.is_some() || !m.decisions.is_empty() {
        v.push(Item::new(Summary, Md));
        v.push(Item::new(Summary, Pdf));
        v.push(Item::new(Minutes, Docx));
        v.push(Item::new(Decisions, Md));
        if intel_tr {
            v.push(Item { artifact: Summary, format: Md, translated: true });
            v.push(Item { artifact: Summary, format: Pdf, translated: true });
        }
    }
    if !m.actions.is_empty() {
        v.push(Item::new(Actions, Csv));
        v.push(Item::new(Actions, Xlsx));
        if intel_tr {
            v.push(Item { artifact: Actions, format: Csv, translated: true });
        }
    }
    if !m.notes_md.trim().is_empty() {
        v.push(Item::new(Notes, Md));
    }
    if let Some(f) = audio {
        v.push(Item::new(AudioMix, f));
        // A meeting with a single track: the mix is that track, so don't ship
        // it twice. With two tracks, keep the item so a deleted one is reported.
        if m.recordings.len() > 1 {
            v.push(Item::new(AudioChannels, f));
        }
    }
    v
}

pub struct Progress<'a> {
    pub on_step: &'a mut dyn FnMut(usize, usize, &str),
    pub cancel: &'a AtomicBool,
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".wisp-part");
    PathBuf::from(s)
}

/// Writes to a temporary file next to `path` and renames it into place, so
/// a failed or cancelled export never leaves a half-written file.
fn atomic<F: FnOnce(&mut BufWriter<File>) -> Result<()>>(path: &Path, f: F) -> Result<()> {
    let tmp = tmp_path(path);
    let res = (|| {
        let mut w = BufWriter::new(File::create(&tmp)?);
        f(&mut w)?;
        w.into_inner().map_err(|e| ExportError::Io(e.into_error()))?.sync_all()?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn audio_sources(m: &MeetingExport, artifact: Artifact) -> Result<Vec<(String, audio::Samples)>> {
    let kept = kept_audio(m);
    if kept.is_empty() {
        return Err(ExportError::Unsupported("The audio for this meeting wasn't kept, so there is no recording to export.".into()));
    }
    let mut srcs = Vec::new();
    for (ch, p) in &kept {
        srcs.push((channel_label(ch).to_string(), audio::Samples::from_wav(p)?));
    }
    if artifact == Artifact::AudioMix && srcs.len() > 1 {
        let (_, b) = srcs.pop().unwrap();
        let (_, a) = srcs.pop().unwrap();
        return Ok(vec![("Recording".into(), audio::Samples::mix(a, b))]);
    }
    if artifact == Artifact::AudioMix {
        srcs[0].0 = "Recording".into();
    }
    Ok(srcs)
}

fn write_samples<W: Write>(s: audio::Samples, fmt: Format, w: &mut W, cancel: &AtomicBool) -> Result<()> {
    match fmt {
        Format::Wav => audio::write_wav(s, w, cancel).map(|_| ()),
        Format::Flac => audio::write_flac(s, w, cancel),
        f => Err(ExportError::Unsupported(format!("audio as {}", f.ext()))),
    }
}

/// Exports one item to `path`. Per-channel audio becomes one file per
/// channel next to `path` ("… - Microphone.flac"); returns every file written.
pub fn write_file(m: &MeetingExport, item: &Item, opts: &Options, path: &Path, cancel: &AtomicBool) -> Result<Vec<PathBuf>> {
    check(m, item)?;
    if !item.artifact.is_audio() {
        let bytes = render(m, item, opts)?;
        atomic(path, |w| Ok(w.write_all(&bytes)?))?;
        return Ok(vec![path.to_path_buf()]);
    }
    let srcs = audio_sources(m, item.artifact)?;
    let single = srcs.len() == 1;
    let mut out = Vec::new();
    for (label, s) in srcs {
        let target = if single {
            path.to_path_buf()
        } else {
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            path.with_file_name(format!("{stem} - {label}.{}", item.format.ext()))
        };
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        atomic(&target, |w| write_samples(s, item.format, w, cancel))?;
        out.push(target);
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub path: String,
    pub artifact: Artifact,
    pub format: Format,
    pub translated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZipReport {
    pub files: Vec<ManifestEntry>,
    /// Items that could not be included, with the reason (e.g. audio not kept).
    pub skipped: Vec<String>,
}

/// Writes a meeting package: `<Title>/Transcripts/…`, `Intelligence/…`,
/// `Notes/…`, `Recording/…` and `Meeting-Metadata.json` (with a manifest).
pub fn write_zip(m: &MeetingExport, items: &[Item], opts: &Options, path: &Path, progress: Progress) -> Result<ZipReport> {
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;
    let root = safe_name(&m.title);
    let mut report = ZipReport { files: Vec::new(), skipped: Vec::new() };
    let total = items.len() + 1;
    atomic(path, |w| {
        let mut zw = zip::ZipWriter::new_stream(w);
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true);
        let mut seen = std::collections::HashSet::new();
        for (i, item) in items.iter().enumerate() {
            if progress.cancel.load(Ordering::Relaxed) {
                return Err(ExportError::Cancelled);
            }
            if !seen.insert(*item) || item.artifact == Artifact::Metadata {
                continue;
            }
            (progress.on_step)(i, total, &file_name(m, item));
            if let Err(e) = check(m, item) {
                report.skipped.push(format!("{}: {e}", file_name(m, item)));
                continue;
            }
            let folder = item.artifact.folder();
            let entry = |name: &str| format!("{root}/{folder}/{name}");
            if item.artifact.is_audio() {
                let srcs = match audio_sources(m, item.artifact) {
                    Ok(s) => s,
                    Err(ExportError::Unsupported(msg)) => {
                        report.skipped.push(msg);
                        continue;
                    }
                    Err(e) => return Err(e),
                };
                let single = srcs.len() == 1 && item.artifact == Artifact::AudioMix;
                for (label, s) in srcs {
                    let name = if single {
                        format!("Recording.{}", item.format.ext())
                    } else {
                        format!("{label}.{}", item.format.ext())
                    };
                    let p = entry(&name);
                    if report.files.iter().any(|f| f.path == p) {
                        continue;
                    }
                    zw.start_file(&p, stored)?;
                    write_samples(s, item.format, &mut zw, progress.cancel)?;
                    report.files.push(ManifestEntry { path: p, artifact: item.artifact, format: item.format, translated: false });
                }
            } else {
                let bytes = render(m, item, opts)?;
                let p = entry(&file_name(m, item));
                zw.start_file(&p, deflate)?;
                zw.write_all(&bytes)?;
                report.files.push(ManifestEntry { path: p, artifact: item.artifact, format: item.format, translated: item.translated });
            }
        }
        (progress.on_step)(total - 1, total, "Meeting-Metadata.json");
        let manifest = serde_json::json!({ "files": report.files, "skipped": report.skipped, "options": opts });
        let meta = data::metadata_json(m, &manifest)?;
        zw.start_file(format!("{root}/Meeting-Metadata.json"), deflate)?;
        zw.write_all(&meta)?;
        zw.finish()?;
        Ok(())
    })?;
    Ok(report)
}

#[cfg(test)]
mod tests;
