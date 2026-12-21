# ADR 0014: Fewer stray speakers, and recognising voices the user named

Status: accepted (December 2026)

## Context

Speaker detection (pyannote segmentation + CAM++ embeddings in sherpa-onnx)
clusters turn by turn. On long, noisy calls this leaves many stray speakers:
a one-hour call showed 53. Short replies, crosstalk and noise get
embeddings too far from anyone's to join their cluster.

People also asked Wisp to name speakers automatically. The PRD forbids
inventing names (§ ML, "never invent a speaker name"): a wrong name can put
an action or a quote on the wrong person. Calendar attendees are only
suggestions for this reason (ADR 0010).

## Decision

- **Consolidate after clustering** (`wisp-transcription/src/diarize.rs`).
  Each speaker gets a voiceprint: the mean CAM++ embedding of its longest
  turns (up to 12, at most 8 s each). Speakers with at least 5 s of speech
  merge when their voiceprints are at least 0.6 similar (cosine), the most
  similar pair first. Fragments (less speech) join the closest speaker when
  at least 0.3 similar, or stay a speaker of their own. Speech too short for
  any voiceprint (under 1 s) loses its label; its lines take a neighbouring
  turn's speaker within a second, or none.
  On synthetic test meetings (4 and 6 voices, varied pace and pitch,
  crosstalk, phone-band noise) clustering alone found 10 speakers where
  there were 4 and 6; consolidation found exactly 4 and 6 with the same
  accuracy (93 %). One person split in two scored 0.64–0.77; two different
  people at most 0.56. `examples/diarize.rs` reproduces this;
  `WISP_DIARIZE_RAW=1` turns consolidation off for comparison.
- **Fold speakers with only a few lines.** On a real one-hour call this cut
  53 speakers to 19, eight of them with 1–3 lines. After lines are given
  speakers, a speaker with 3 lines or fewer joins the main voice (more than
  3 lines) on the same channel whose voiceprint is most similar, or else the
  speaker of the nearest line (`fold_small_speakers` in
  `src-tauri/src/transcription.rs`). A channel's only speakers are never
  folded away. A short line may land on the wrong person; Merge and rename
  fix that, and the alternative was a list of speakers nobody could name.
- **Keep voiceprints, remember the ones the user names.** Each meeting
  speaker stores its voiceprint (`speakers.voice`). When the user names a
  speaker, the voiceprint is kept under that name in `voices` (blended with
  earlier ones of the same name; older ones weigh at most 20 meetings).
- **Recognise only clear matches.** After transcription, an unnamed speaker
  is named after a remembered voice when the match is at least 0.65 similar
  and at least 0.1 more similar than the next remembered voice; each voice
  names at most one speaker per meeting, and names the user typed are never
  changed. Across test meetings the same voice scored 0.92–0.98 and different
  voices at most 0.47; real people vary more, so the bar is set well above
  the different-people range. A recognised name is marked (`recognized`) and
  shown as "Recognised" in Speakers; typing a name makes it the user's.
- **Local, encrypted, switchable.** Voiceprints are biometric data about
  other people. They stay in the SQLCipher database, are never sent anywhere
  (not even to cloud AI: only names reach summaries), and Settings → Privacy
  → Voices lists them by name with Forget and Forget all, and turns
  recognition off (`speakers.recognizeVoices`). Forgetting is logged in the
  privacy log.

## Consequences

Older meetings have no voiceprints: Redo on the transcript creates them.
Thresholds come from synthetic voices; they may need adjusting from real
use, which is why they are named constants with the evidence beside them.
