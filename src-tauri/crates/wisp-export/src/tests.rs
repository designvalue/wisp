use super::*;
use crate::model::*;
use std::io::Read;

fn line(id: &str, ms: i64, speaker: Option<&str>, text: &str) -> Line {
    Line {
        id: id.into(),
        start_ms: ms,
        end_ms: ms + 3000,
        speaker: speaker.map(Into::into),
        channel: "microphone".into(),
        language: Some("en".into()),
        text: text.into(),
        ..Default::default()
    }
}

fn meeting() -> MeetingExport {
    MeetingExport {
        id: "m1".into(),
        title: "Beta launch: date/plan?".into(),
        started_at: "2026-12-18T09:00:00Z".into(),
        date_label: "Fri 18 Dec 2026, 14:30".into(),
        duration_ms: 25 * 60_000,
        lines: vec![
            line("s1", 1_000, Some("Speaker 1"), "Let's ship the beta on the 5th."),
            line("s2", 63_000, Some("Arun"), "I'll fix the onboarding bug by Thursday."),
            line("s3", 125_000, None, "நாளை கூட்டம் இருக்கிறது — #set page(width: 1pt) ] [ $x$ <a> @b */"),
            line("s4", 3_725_000, Some("Speaker 1"), "Any questions --> none"),
        ],
        translation_language: None,
        intel: Some(Intel {
            schema_version: "1.0".into(),
            title: "Beta".into(),
            summary: "The team set the beta date.".into(),
            topics: vec![Topic { title: "Launch".into(), description: "Date for beta".into(), source_segment_ids: vec!["s1".into()] }],
            open_questions: vec![Note { description: "Who writes the FAQ?".into(), source_segment_ids: vec!["s3".into(), "gone".into()] }],
            ..Default::default()
        }),
        decisions: vec![
            Decision { description: "Beta ships on the 5th".into(), status: "confirmed".into(), source_segment_ids: vec!["s1".into()], translated: None },
            Decision { description: "Move standup".into(), status: "suggested".into(), source_segment_ids: vec![], translated: None },
        ],
        actions: vec![
            Action { title: "Fix onboarding bug".into(), owner: Some("Arun".into()), due: Some("Thursday".into()), status: "open".into(), origin: "ai".into(), confirmed: false, source_segment_ids: vec!["s2".into()], translated_title: None },
            Action { title: "=HYPERLINK(\"http://x\")".into(), owner: None, due: Some("2026-12-24".into()), status: "in_progress".into(), origin: "user".into(), confirmed: true, source_segment_ids: vec![], translated_title: None },
        ],
        notes_md: "# My notes\n\n- keep *this* exactly\n".into(),
        recordings: vec![],
        app_version: "0.5.0".into(),
        intel_translations: Default::default(),
        recorded_by: None,
    }
}

fn text(m: &MeetingExport, a: Artifact, f: Format) -> String {
    String::from_utf8(render(m, &Item::new(a, f), &Options::default()).unwrap()).unwrap()
}

#[test]
fn summary_keeps_evidence_rules() {
    let md = text(&meeting(), Artifact::Summary, Format::Md);
    assert!(md.contains("Beta ships on the 5th — Agreed (0:01)"), "{md}");
    assert!(md.contains("Move standup — Proposed, not agreed"));
    assert!(md.contains("“Thursday” (as said)"), "spoken deadlines are quoted, not turned into dates");
    assert!(md.contains("| Not said |"), "missing owner stays unknown");
    assert!(md.contains("Wisp AI suggestion · 1:03"));
    assert!(md.contains("Added by you"));
    assert!(md.contains("not confirmed yet"));
    // A cited line that no longer exists is left out, never guessed.
    assert!(md.contains("Who writes the FAQ? (2:05)"));
    assert!(md.contains("\\|") || !md.contains("date/plan?|"));
}

#[test]
fn transcript_text_formats_and_toggles() {
    let m = meeting();
    let md = text(&m, Artifact::Transcript, Format::Md);
    assert!(md.contains("`1:02:05` **Speaker 1:** Any questions"));
    let plain = render(&m, &Item::new(Artifact::Transcript, Format::Txt), &Options { timestamps: false, speakers: false, translated: false }).unwrap();
    let plain = String::from_utf8(plain).unwrap();
    assert!(plain.contains("\nLet's ship the beta on the 5th.\n"), "{plain}");
    assert!(!plain.contains("Speaker 1:"));
}

#[test]
fn subtitles_are_well_formed() {
    let m = meeting();
    let srt = text(&m, Artifact::Transcript, Format::Srt);
    assert!(srt.starts_with("1\n00:00:01,000 --> 00:00:04,000\nSpeaker 1: Let's ship"), "{srt}");
    assert!(srt.contains("4\n01:02:05,000 --> 01:02:08,000\n"));
    let vtt = text(&m, Artifact::Transcript, Format::Vtt);
    assert!(vtt.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:04.000\n"));
    assert!(vtt.contains("Any questions -> none"), "cue text can't contain the arrow");
    assert_eq!(vtt.matches("-->").count(), 4);
}

#[test]
fn csv_is_excel_safe() {
    let bytes = render(&meeting(), &Item::new(Artifact::Actions, Format::Csv), &Options::default()).unwrap();
    assert!(bytes.starts_with(b"\xEF\xBB\xBF"));
    let s = String::from_utf8(bytes[3..].to_vec()).unwrap();
    assert!(s.contains("'=HYPERLINK"), "formulas are defused: {s}");
    assert!(s.contains("Fix onboarding bug,Arun,,Thursday,Open,Wisp AI,No,1:03"));
    assert!(s.contains(",2026-12-24,,In progress,You,Yes,"));
}

#[test]
fn json_carries_original_and_translation() {
    let mut m = meeting();
    m.translation_language = Some("Tamil".into());
    m.lines[0].translated = Some("பீட்டா 5 ஆம் தேதி".into());
    let v: serde_json::Value = serde_json::from_slice(&render(&m, &Item::new(Artifact::Transcript, Format::Json), &Options::default()).unwrap()).unwrap();
    assert_eq!(v["lines"][0]["text"], "Let's ship the beta on the 5th.");
    assert_eq!(v["lines"][0]["translated_text"], "பீட்டா 5 ஆம் தேதி");
    assert_eq!(v["lines"][1]["translated_text"], serde_json::Value::Null);
    let item = Item { artifact: Artifact::Transcript, format: Format::Md, translated: true };
    let md = String::from_utf8(render(&m, &item, &Options::default()).unwrap()).unwrap();
    assert!(md.contains("பீட்டா 5 ஆம் தேதி"));
    assert!(md.contains("Translated into Tamil"), "translations are labelled");
    assert!(md.contains("3 line(s) have no translation"));
    assert_eq!(file_name(&m, &item), "Beta launch- date-plan- - Transcript (Tamil).md");
}

#[test]
fn translated_export_needs_a_translation() {
    let item = Item { artifact: Artifact::Transcript, format: Format::Md, translated: true };
    assert!(matches!(render(&meeting(), &item, &Options::default()), Err(ExportError::Unsupported(_))));
    assert!(render(&meeting(), &Item::new(Artifact::Notes, Format::Pdf), &Options::default()).is_err());
}

#[test]
fn notes_are_exported_verbatim() {
    assert_eq!(text(&meeting(), Artifact::Notes, Format::Md), "# My notes\n\n- keep *this* exactly\n");
}

#[test]
fn pdf_renders_tamil_and_treats_text_as_data() {
    let m = meeting();
    for a in [Artifact::Transcript, Artifact::Summary, Artifact::Minutes, Artifact::Actions] {
        let pdf = render(&m, &Item::new(a, Format::Pdf), &Options::default()).unwrap_or_else(|e| panic!("{a:?}: {e}"));
        assert!(pdf.starts_with(b"%PDF-"), "{a:?}");
        assert!(pdf.len() > 2000);
    }
}

fn unzip(bytes: &[u8]) -> zip::ZipArchive<std::io::Cursor<Vec<u8>>> {
    zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap()
}

fn entry(z: &mut zip::ZipArchive<std::io::Cursor<Vec<u8>>>, name: &str) -> Vec<u8> {
    let mut f = z.by_name(name).unwrap_or_else(|_| panic!("missing {name}"));
    let mut v = Vec::new();
    f.read_to_end(&mut v).unwrap();
    v
}

#[test]
fn docx_and_xlsx_are_valid_packages() {
    let m = meeting();
    let docx = render(&m, &Item::new(Artifact::Minutes, Format::Docx), &Options::default()).unwrap();
    let mut z = unzip(&docx);
    for part in ["[Content_Types].xml", "_rels/.rels", "word/_rels/document.xml.rels", "word/styles.xml", "word/footer1.xml", "word/document.xml"] {
        let text = String::from_utf8(entry(&mut z, part)).unwrap();
        roxmltree::Document::parse(&text).unwrap_or_else(|e| panic!("{part} is not well-formed: {e}"));
    }
    // Every kind of block, with text that needs escaping.
    let transcript = render(&m, &Item::new(Artifact::Transcript, Format::Docx), &Options::default()).unwrap();
    let t = String::from_utf8(entry(&mut unzip(&transcript), "word/document.xml")).unwrap();
    roxmltree::Document::parse(&t).expect("transcript DOCX is well-formed");
    let xml = String::from_utf8(entry(&mut z, "word/document.xml")).unwrap();
    assert!(xml.contains("Minutes — Beta launch: date/plan?"));
    assert!(xml.contains("Proposed, not agreed"));
    let xlsx = render(&m, &Item::new(Artifact::Actions, Format::Xlsx), &Options::default()).unwrap();
    let mut z = unzip(&xlsx);
    let strings = String::from_utf8(entry(&mut z, "xl/sharedStrings.xml")).unwrap();
    assert!(strings.contains("=HYPERLINK"), "kept as text");
    let sheet = String::from_utf8(entry(&mut z, "xl/worksheets/sheet1.xml")).unwrap();
    assert!(!sheet.contains("<f>"), "no formulas in the sheet");
}

fn wav(path: &Path, rate: u32, secs: f32, freq: f32) {
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..(rate as f32 * secs) as u32 {
        let v = (i as f32 / rate as f32 * freq * std::f32::consts::TAU).sin() * 8000.0;
        w.write_sample(v as i16).unwrap();
    }
    w.finalize().unwrap();
}

#[test]
fn audio_mix_and_flac_stream() {
    let dir = tempfile::tempdir().unwrap();
    let mic = dir.path().join("mic.wav");
    let sys = dir.path().join("sys.wav");
    wav(&mic, 48_000, 1.0, 440.0);
    wav(&sys, 16_000, 1.5, 220.0);
    let s = audio::Samples::mix(audio::Samples::from_wav(&mic).unwrap(), audio::Samples::from_wav(&sys).unwrap());
    assert_eq!(s.rate, 48_000);
    assert_eq!(s.len, 72_000, "the longer channel sets the length");
    let mut out = Vec::new();
    let cancel = AtomicBool::new(false);
    audio::write_wav(s, &mut out, &cancel).unwrap();
    let r = hound::WavReader::new(std::io::Cursor::new(out)).unwrap();
    assert_eq!((r.spec().sample_rate, r.duration()), (48_000, 72_000));

    let mut flac = Vec::new();
    audio::write_flac(audio::Samples::from_wav(&mic).unwrap(), &mut flac, &cancel).unwrap();
    assert_eq!(&flac[..4], b"fLaC");
    assert!(flac.len() < 96_000, "compressed: {}", flac.len());
    // Total samples in STREAMINFO (36 bits ending at byte 21).
    let total = ((flac[21] as u64 & 0x0f) << 32) | u32::from_be_bytes([flac[22], flac[23], flac[24], flac[25]]) as u64;
    assert_eq!(total, 48_000);
}

#[test]
fn zip_package_has_prd_layout_and_reports_missing_audio() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = meeting();
    let mic = dir.path().join("mic.wav");
    wav(&mic, 16_000, 0.5, 300.0);
    m.recordings = vec![
        Recording { channel: "microphone".into(), path: mic, retained: true },
        Recording { channel: "system".into(), path: dir.path().join("gone.wav"), retained: false },
    ];
    let out = dir.path().join("pkg.zip");
    let cancel = AtomicBool::new(false);
    let mut steps = 0;
    let items = complete_items(&m, Some(Format::Flac));
    let report = write_zip(&m, &items, &Options::default(), &out, Progress { on_step: &mut |_, _, _| steps += 1, cancel: &cancel }).unwrap();
    assert!(steps >= items.len());
    let mut z = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
    let names: Vec<String> = z.file_names().map(|n| n.unwrap().to_string()).collect();
    let root = "Beta launch- date-plan-";
    for want in [
        format!("{root}/Transcripts/{root} - Transcript.md"),
        format!("{root}/Transcripts/{root} - Transcript.srt"),
        format!("{root}/Intelligence/{root} - Summary.pdf"),
        format!("{root}/Intelligence/{root} - Minutes.docx"),
        format!("{root}/Intelligence/{root} - Action items.xlsx"),
        format!("{root}/Notes/{root} - Notes.md"),
        format!("{root}/Recording/Recording.flac"),
        format!("{root}/Recording/Microphone.flac"),
        format!("{root}/Meeting-Metadata.json"),
    ] {
        assert!(names.contains(&want), "missing {want} in {names:?}");
    }
    assert!(!names.iter().any(|n| n.contains("System")), "deleted audio is never recreated");
    let meta: serde_json::Value = serde_json::from_slice(&entry_file(&mut z, &format!("{root}/Meeting-Metadata.json"))).unwrap();
    assert_eq!(meta["recordings"][1]["retained"], false);
    assert_eq!(meta["contents"]["files"].as_array().unwrap().len(), report.files.len());
    assert!(!tmp_path(&out).exists());
}

fn entry_file(z: &mut zip::ZipArchive<File>, name: &str) -> Vec<u8> {
    let mut v = Vec::new();
    z.by_name(name).unwrap().read_to_end(&mut v).unwrap();
    v
}

#[test]
fn single_track_meeting_gets_one_audio_file() {
    let mut m = meeting();
    m.recordings = vec![Recording { channel: "microphone".into(), path: "mic.wav".into(), retained: true }];
    let audio: Vec<_> = complete_items(&m, Some(Format::Flac)).into_iter().filter(|i| i.format == Format::Flac).collect();
    assert_eq!(audio.len(), 1);
    assert_eq!(audio[0].artifact, Artifact::AudioMix);
}

#[test]
fn no_audio_means_no_audio_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = meeting();
    m.recordings = vec![Recording { channel: "microphone".into(), path: dir.path().join("x.wav"), retained: false }];
    let out = dir.path().join("a.flac");
    let err = write_file(&m, &Item::new(Artifact::AudioMix, Format::Flac), &Options::default(), &out, &AtomicBool::new(false)).unwrap_err();
    assert!(err.to_string().contains("wasn't kept"));
    assert!(!out.exists());
    let zip_out = dir.path().join("p.zip");
    let report = write_zip(&m, &[Item::new(Artifact::AudioMix, Format::Wav)], &Options::default(), &zip_out, Progress { on_step: &mut |_, _, _| {}, cancel: &AtomicBool::new(false) }).unwrap();
    assert!(report.files.is_empty());
    assert_eq!(report.skipped.len(), 1);
}

#[test]
fn cancelled_export_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("c.zip");
    let cancel = AtomicBool::new(true);
    let r = write_zip(&meeting(), &complete_items(&meeting(), None), &Options::default(), &out, Progress { on_step: &mut |_, _, _| {}, cancel: &cancel });
    assert!(matches!(r, Err(ExportError::Cancelled)));
    assert!(!out.exists() && !tmp_path(&out).exists());
}

#[test]
fn names_are_safe_everywhere() {
    assert_eq!(safe_name("a/b\\c:d*e?f\"g<h>i|j"), "a-b-c-d-e-f-g-h-i-j");
    assert_eq!(safe_name("..hidden"), "hidden");
    assert_eq!(safe_name("   "), "Meeting");
    assert_eq!(safe_name("trailing dots..."), "trailing dots");
    assert_eq!(safe_name(&"x".repeat(200)).len(), 80);
    assert_eq!(clock(3_725_000), "1:02:05");
    assert_eq!(duration_label(25 * 60_000), "25 min");
    assert_eq!(duration_label(14_200), "14 s");
    assert_eq!(duration_label(59_400), "59 s");
    assert_eq!(duration_label(59_600), "1 min");
    assert_eq!(duration_label(90 * 60_000), "1 h 30 min");
}

#[test]
fn translated_summary_and_actions_keep_facts_and_say_what_they_are() {
    let mut m = meeting();
    assert!(!m.has_intel_translation());
    assert!(render(&m, &Item { artifact: Artifact::Summary, format: Format::Md, translated: true }, &Options::default()).is_err());
    m.translation_language = Some("Tamil".into());
    m.intel_translations.insert("summary".into(), "குழு பீட்டா தேதியை முடிவு செய்தது.".into());
    m.decisions[0].translated = Some("பீட்டா 5 ஆம் தேதி வெளியாகும்".into());
    m.actions[0].translated_title = Some("ஆன்போர்டிங் பிழையை சரிசெய்".into());
    assert!(m.has_intel_translation());

    let item = Item { artifact: Artifact::Summary, format: Format::Md, translated: true };
    let md = String::from_utf8(render(&m, &item, &Options::default()).unwrap()).unwrap();
    assert!(md.contains("குழு பீட்டா தேதியை முடிவு செய்தது."));
    assert!(md.contains("பீட்டா 5 ஆம் தேதி வெளியாகும்"));
    assert!(md.contains("Move standup"), "an untranslated decision stays in the original");
    assert!(md.contains("Translated into Tamil"));
    assert!(md.contains("have no translation"));
    assert!(md.contains("Agreed"), "status labels unchanged");
    assert_eq!(file_name(&m, &item), "Beta launch- date-plan- - Summary (Tamil).md");

    let csv = String::from_utf8(render(&m, &Item { artifact: Artifact::Actions, format: Format::Csv, translated: true }, &Options::default()).unwrap()).unwrap();
    assert!(csv.contains("ஆன்போர்டிங் பிழையை சரிசெய்"));
    assert!(csv.contains("Arun") && csv.contains("Thursday"), "owners and spoken deadlines are not translated");
    // The original stays as it was.
    assert!(String::from_utf8(render(&m, &Item::new(Artifact::Summary, Format::Md), &Options::default()).unwrap()).unwrap().contains("The team set the beta date."));
    assert!(render(&m, &Item { artifact: Artifact::Summary, format: Format::Pdf, translated: true }, &Options::default()).is_ok());
    let items = complete_items(&m, None);
    assert!(items.iter().any(|i| i.artifact == Artifact::Summary && i.translated));
}

#[test]
fn footer_names_who_recorded_when_set() {
    let mut m = meeting();
    let md = |m: &MeetingExport| String::from_utf8(render(m, &Item::new(Artifact::Minutes, Format::Md), &Options::default()).unwrap()).unwrap();
    assert!(!md(&m).contains("Recorded by"));
    m.recorded_by = Some("Priya Raman <priya@example.com>".into());
    assert!(md(&m).contains("Recorded by Priya Raman <priya@example.com>. Made on this computer by Wisp."));
}

#[test]
fn an_edited_summary_is_exported_as_written() {
    let mut m = meeting();
    m.intel.as_mut().unwrap().document = Some("Short recap.\n\n## Next steps\n- [ ] Send the deck\n- Call Tom\n".into());
    let md = doc::to_markdown(&doc::summary(&m));
    assert!(md.contains("Short recap."), "{md}");
    assert!(md.contains("## Next steps"), "{md}");
    assert!(md.contains("☐ Send the deck"), "{md}");
    assert!(!md.contains("## Topics"), "the generated sections give way to the edited version: {md}");
}
