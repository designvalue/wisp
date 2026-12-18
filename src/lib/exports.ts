import type { ExportArtifact, ExportFormat, ExportInfo, ExportItem } from "../types";

/** One row of the Export dialog. The first format is the default. */
export interface ExportRow {
  id: "transcript" | "summary" | "minutes" | "decisions" | "actions" | "notes" | "audio";
  label: string;
  hint: string;
  formats: ExportFormat[];
  available: (info: ExportInfo) => boolean;
  missing: string;
}

export const EXPORT_ROWS: ExportRow[] = [
  {
    id: "transcript",
    label: "Transcript",
    hint: "Every line, with times and speakers",
    formats: ["pdf", "docx", "md", "txt", "json", "srt", "vtt"],
    available: (i) => i.hasTranscript,
    missing: "No transcript yet",
  },
  {
    id: "summary",
    label: "Summary",
    hint: "Summary, topics, decisions, actions and open questions",
    formats: ["pdf", "docx", "md", "txt"],
    available: (i) => i.hasSummary,
    missing: "Not summarized yet",
  },
  {
    id: "minutes",
    label: "Meeting minutes",
    hint: "Formal minutes: details, decisions, who does what",
    formats: ["docx", "pdf", "md", "txt"],
    available: (i) => i.hasSummary,
    missing: "Not summarized yet",
  },
  {
    id: "decisions",
    label: "Decisions",
    hint: "Agreed and proposed decisions",
    formats: ["md", "pdf", "docx", "txt"],
    available: (i) => i.hasSummary,
    missing: "Not summarized yet",
  },
  {
    id: "actions",
    label: "Action items",
    hint: "Owner, due date, status and where it was said",
    formats: ["xlsx", "csv", "json", "pdf", "docx", "md", "txt"],
    available: (i) => i.hasActions,
    missing: "No action items",
  },
  {
    id: "notes",
    label: "Your notes",
    hint: "Exactly as you wrote them",
    formats: ["md", "txt"],
    available: (i) => i.hasNotes,
    missing: "No notes",
  },
  {
    id: "audio",
    label: "Recording",
    hint: "FLAC is lossless and about half the size of WAV",
    formats: ["flac", "wav"],
    available: (i) => i.hasAudio,
    missing: "Audio wasn’t kept",
  },
];

export const FORMAT_LABEL: Record<ExportFormat, string> = {
  pdf: "PDF",
  docx: "Word",
  md: "Markdown",
  txt: "Text",
  json: "JSON",
  csv: "CSV",
  xlsx: "Excel",
  srt: "SRT subtitles",
  vtt: "WebVTT subtitles",
  wav: "WAV",
  flac: "FLAC",
};

export type TranscriptLanguage = "original" | "translated" | "both";

export interface ExportChoice {
  /** Selected rows and the format chosen for each. */
  rows: Partial<Record<ExportRow["id"], ExportFormat>>;
  language: TranscriptLanguage;
  separateTracks: boolean;
}

/** Rows the language choice applies to. */
export const TRANSLATABLE: string[] = ["transcript", "summary", "minutes", "decisions", "actions"];

/** The items to send for a custom export. */
export function choiceToItems(choice: ExportChoice, info: ExportInfo): ExportItem[] {
  const items: ExportItem[] = [];
  for (const row of EXPORT_ROWS) {
    const format = choice.rows[row.id];
    if (!format || !row.available(info)) continue;
    if (row.id === "audio") {
      items.push({ artifact: choice.separateTracks ? "audioChannels" : "audioMix", format });
    } else if (TRANSLATABLE.includes(row.id)) {
      // The language choice covers the transcript and, when they were
      // translated too, the summary, minutes, decisions and actions (FR-20.10).
      const has = row.id === "transcript" ? !!info.translationLanguage : !!info.translationLanguage && info.hasIntelTranslation;
      const lang = has ? choice.language : "original";
      const artifact = row.id as ExportArtifact;
      if (lang !== "translated") items.push({ artifact, format });
      if (lang !== "original") items.push({ artifact, format, translated: true });
    } else {
      items.push({ artifact: row.id as ExportArtifact, format });
    }
  }
  return items;
}

/** How many files the items produce (a ZIP is used for more than one). */
export function fileCount(items: ExportItem[], info: ExportInfo): number {
  return items.reduce((n, i) => n + (i.artifact === "audioChannels" ? Math.max(1, info.audioTracks) : 1), 0);
}

const ARTIFACT_NAME: Record<ExportArtifact, string> = {
  transcript: "Transcript",
  summary: "Summary",
  minutes: "Minutes",
  decisions: "Decisions",
  actions: "Action items",
  openQuestions: "Open questions",
  notes: "Notes",
  audioMix: "Recording",
  audioChannels: "Recording",
  metadata: "Meeting-Metadata",
};

/** Suggested file name, matching what Wisp writes inside a ZIP. */
export function suggestedName(item: ExportItem, info: ExportInfo): string {
  const lang = item.translated && info.translationLanguage ? ` (${info.translationLanguage})` : "";
  return `${info.baseName} - ${ARTIFACT_NAME[item.artifact]}${lang}.${item.format}`;
}
