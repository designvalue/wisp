// Mirrors the serde (camelCase) types in src-tauri. Keep in sync with
// crates/wisp-storage/src/lib.rs, crates/wisp-audio/src/lib.rs and src/commands.rs.

export type MeetingStatus =
  | "recording"
  | "paused"
  | "processing"
  | "completed"
  | "failed"
  | "cancelled"
  | "recovered";

/** Why Wisp started without opening its data. */
export interface LockStatus {
  reason: string;
  recoverable: boolean;
  /** The chosen data folder isn't there (e.g. a drive not connected). */
  locationMissing: boolean;
}

/** Settings → Privacy: encryption at rest. */
export interface EncryptionStatus {
  database: boolean;
  recordingsSealed: number;
  recordingsPlain: number;
  keyStore: "keychain" | "file";
}

export interface Meeting {
  id: string;
  title: string;
  status: MeetingStatus;
  source: "manual" | "auto" | "import";
  startedAt: string;
  endedAt: string | null;
  durationMs: number;
  favorite: boolean;
  archived: boolean;
  folder: string | null;
  /** The space it's in; null is My Space. */
  spaceId: string | null;
  createdAt: string;
  updatedAt: string;
  /** Open to-dos from this meeting (yours and Wisp AI's); matches the Actions page. */
  openActions: number;
  /** Work Wisp is doing on it now or has queued (indexing doesn't count). */
  working: "transcribe" | "summarize" | "translate" | null;
  /** The user's choice for the recording once the transcript was ready; null until asked. */
  audioChoice: "keep" | "delete" | null;
}

export interface Recording {
  id: string;
  meetingId: string;
  channel: "microphone" | "system" | "combined";
  path: string;
  format: string;
  sampleRate: number;
  channels: number;
  durationMs: number;
  bytes: number;
  deviceName: string | null;
  retained: boolean;
  createdAt: string;
}

export interface Notes {
  meetingId: string;
  bodyMd: string;
  updatedAt: string;
}

export const ACTION_STATUSES = ["open", "in_progress", "completed", "blocked", "cancelled"] as const;
export type ActionStatus = (typeof ACTION_STATUSES)[number];

export interface ActionItem {
  id: string;
  meetingId: string | null;
  meetingTitle: string | null;
  title: string;
  owner: string | null;
  dueDate: string | null;
  status: ActionStatus;
  origin: "ai" | "user";
  confirmed: boolean;
  sourceSegmentIds: string[];
  createdAt: string;
  updatedAt: string;
}

export interface MeetingDetail {
  meeting: Meeting;
  recordings: Recording[];
  notes: Notes;
  actions: ActionItem[];
  transcript: TranscriptSegment[];
  speakers: Speaker[];
  /** The user corrected lines or named speakers; a re-run would replace them. */
  transcriptEdited: boolean;
  transcriptionJob: Job | null;
  /** Language of the saved translation (ML-05), if any. */
  translationLanguage: string | null;
  translationJob: Job | null;
}

export interface MeetingQuery {
  includeArchived?: boolean;
  favoritesOnly?: boolean;
  search?: string;
}

export interface MeetingPatch {
  title?: string;
  favorite?: boolean;
  archived?: boolean;
}

export interface NewAction {
  meetingId?: string | null;
  title: string;
  owner?: string | null;
  dueDate?: string | null;
}

/** Absent field = unchanged; `null` = clear. */
export interface ActionPatch {
  title?: string;
  owner?: string | null;
  dueDate?: string | null;
  status?: ActionStatus;
  confirmed?: boolean;
}

export interface RecordingStatus {
  active: boolean;
  meetingId: string | null;
  paused: boolean;
  /** Your microphone is muted: your side is recorded as silence. */
  micMuted: boolean;
  /** The call app you're muted in, when Wisp follows its mute. */
  mutedInApp: string | null;
  /** Why Wisp can't follow the call app's mute (no Accessibility access). */
  muteNote: string | null;
  recordedMs: number;
  deviceName: string | null;
  /** Unrecovered microphone problem; Wisp keeps retrying. */
  deviceError: string | null;
  /** The output captured as call audio, when it is. */
  systemDeviceName: string | null;
  /** Why call audio is not captured (or was lost), when it was wanted. */
  systemNote: string | null;
}

export interface Levels {
  rms: number;
  peak: number;
  recordedMs: number;
  paused: boolean;
  droppedChunks: number;
  xruns: number;
  reconnects: number;
  reconnecting: boolean;
}

/** Microphone levels at the top level; call audio in `system`. */
export interface LevelEvent extends Levels {
  meetingId: string;
  system: Levels | null;
}

export type AudioSource = "microphone" | "system";

export interface TestLevelEvent extends Levels {
  source: AudioSource;
}

export interface SystemAudioSupport {
  supported: boolean;
  deviceName: string | null;
  reason: string | null;
}

export interface StorageEvent {
  level: "ok" | "low" | "critical";
  freeBytes: number;
  message: string;
}

export interface InputDevice {
  id: string;
  name: string;
  isDefault: boolean;
  /** Made by an app rather than hardware (e.g. Krisp); may not carry your voice. */
  isVirtual: boolean;
}

export interface StreamInfo {
  deviceName: string;
  sampleRate: number;
  deviceChannels: number;
}

export interface SystemInfo {
  os: string;
  osVersion: string;
  arch: string;
  cpu: string;
  cpuCores: number;
  totalMemoryBytes: number;
  dataDir: string;
  freeDiskBytes: number | null;
  appVersion: string;
}

export type Settings = Record<string, unknown>;

export interface ShortcutInfo {
  label: string;
  registered: boolean;
}

// ---- transcription (M2) ------------------------------------------------------

export interface TranscriptSegment {
  id: string;
  meetingId: string;
  speakerId: string | null;
  channel: string;
  startMs: number;
  endMs: number;
  language: string | null;
  text: string;
  translatedText: string | null;
  confidence: number | null;
  overlap: boolean;
  modelRevision: string | null;
  /** Corrected by the user (FR-06.08). */
  edited: boolean;
}

export interface Speaker {
  id: string;
  meetingId: string;
  /** "Speaker 1", "Speaker 2"… */
  label: string;
  /** The name the user gave, if any. */
  displayName: string | null;
  channel: "microphone" | "system" | "combined";
  position: number;
  /** The name came from a voice the user named before (ADR 0014), not typed. */
  recognized: boolean;
  /** Where a name Wisp set came from: a remembered voice or the call app. */
  nameSource: "voice" | "call" | null;
  /** Speaker detection made a voiceprint, so naming them remembers the voice. */
  hasVoice: boolean;
}

/** A voice Wisp remembers to name people in later meetings (Settings → Privacy). */
export interface RememberedVoice {
  id: string;
  name: string;
  /** How many times it was named. */
  samples: number;
  updatedAt: string;
}

export type JobStatus = "queued" | "running" | "succeeded" | "failed" | "cancelled";

export interface Job {
  id: string;
  meetingId: string;
  kind: string;
  status: JobStatus;
  attempts: number;
  error: string | null;
  createdAt: string;
  updatedAt: string;
  replaceEdits?: boolean;
  /** Kind-specific options as JSON. */
  options?: string;
}

// ---- meeting intelligence (schema 1.0, PRD §10.1) ------------------------------

export interface IntelNote {
  description: string;
  source_segment_ids: string[];
}

export interface IntelPayload {
  schema_version: string;
  meeting_id: string;
  title: string;
  summary: string;
  topics: { title: string; description: string; source_segment_ids: string[] }[];
  decisions: { description: string; status: "confirmed" | "suggested"; source_segment_ids: string[] }[];
  action_items: { title: string; owner: string | null; due_date: string | null; status: string; source_segment_ids: string[] }[];
  blockers: IntelNote[];
  open_questions: IntelNote[];
  follow_ups: IntelNote[];
  /** True once the user has edited this summary. */
  edited?: boolean;
  /** Your edited version of the summary, as Markdown (Editor.js). */
  document?: string;
  model_metadata: {
    provider: string;
    model_id: string;
    prompt_version: string;
    template: string;
    language: string;
    chunks: number;
    millis: number;
  };
}

/** One entry in a meeting's summary history (newest first). */
export interface SummaryVersion {
  id: string;
  createdAt: string;
  provider: string;
  modelId: string;
  /** The meeting type it was written for. */
  template: string | null;
  edited: boolean;
  /** When the version it was brought back from was made. */
  restoredFrom: string | null;
  current: boolean;
}

export interface Summary {
  id: string;
  meetingId: string;
  schemaVersion: string;
  payload: IntelPayload;
  provider: string;
  modelId: string;
  promptVersion: string;
  createdAt: string;
}

export interface Decision {
  id: string;
  meetingId: string;
  description: string;
  /** "confirmed" = agreed in the meeting; "suggested" = proposed only. */
  status: "confirmed" | "suggested";
  origin: "ai" | "user";
  sourceSegmentIds: string[];
  createdAt: string;
}

export interface IntelligenceView {
  summary: Summary | null;
  decisions: Decision[];
  job: Job | null;
  waiting: "recording" | "battery" | null;
  /** Translated summary/decision/action texts by key, current ones only. */
  translation: { language: string; items: Record<string, string> } | null;
}

export interface SummaryOptions {
  template?: string | null;
  customFocus?: string | null;
  language?: string | null;
  runNow?: boolean;
  /** "local", a provider id, or unset for the default route (Settings → AI Models). */
  engine?: string | null;
}

export interface TemplateInfo {
  id: string;
  name: string;
  focus: string;
}

export interface AiInfo {
  engineAvailable: boolean;
  gpu: string | null;
  onBattery: boolean | null;
  cpuThreads: number;
  templates: TemplateInfo[];
  contextTokens: number | null;
  planError: string | null;
  liveNotesDefault: boolean;
}

/** Notes Wisp AI keeps from the live transcript while a meeting is recorded. */
export interface LiveNotes {
  meetingId: string;
  updatedAt: string;
  lines: number;
  payload: IntelPayload;
}

export interface IntelligenceProgress {
  meetingId: string;
  jobId: string;
  stage: "loading" | "preparing" | "part" | "combining" | "checking";
  percent: number;
  part: number | null;
  parts: number | null;
}

export interface TranscriptionProgress {
  meetingId: string;
  jobId: string;
  stage: "loading" | "transcribing" | "speakers" | "saving";
  percent: number;
  channel: string | null;
}

export interface LiveTranscriptEvent {
  meetingId: string;
  segments: number;
}

export interface TranscriptionDone {
  meetingId: string;
  job: Job;
  segments: number;
}

export type ModelState =
  | { state: "missing" }
  | { state: "partial"; downloadedBytes: number }
  | { state: "installed" };

export interface ModelInfo {
  id: string;
  kind: string;
  name: string;
  description: string;
  file: string;
  url: string;
  source: string;
  revision: string;
  sha256: string;
  sizeBytes: number;
  license: string;
  licenseUrl: string;
  attribution: string;
  multilingual: boolean;
  minRamGb: number;
  state: ModelState;
  downloading: boolean;
  recommended: boolean;
  selected: boolean;
}

export interface ModelProgress {
  id: string;
  downloaded: number;
  total: number;
}

export interface ModelDone {
  id: string;
  ok: boolean;
  cancelled: boolean;
  error: string | null;
}

// ---- exports (FR-20) ----------------------------------------------------------

export type ExportArtifact =
  | "transcript"
  | "summary"
  | "minutes"
  | "decisions"
  | "actions"
  | "openQuestions"
  | "notes"
  | "audioMix"
  | "audioChannels"
  | "metadata";

export type ExportFormat = "md" | "txt" | "pdf" | "docx" | "json" | "csv" | "xlsx" | "srt" | "vtt" | "wav" | "flac";

export interface ExportItem {
  artifact: ExportArtifact;
  format: ExportFormat;
  /** Transcripts only: the translation instead of the original. */
  translated?: boolean;
}

export interface ExportOptions {
  timestamps: boolean;
  speakers: boolean;
}

export interface ExportRequest {
  items: ExportItem[];
  options: ExportOptions;
  /** Wisp opens the save dialog itself; this only suggests the file name. */
  suggestedName: string;
  filterName?: string;
  zip: boolean;
  complete?: boolean;
  audio?: "wav" | "flac" | null;
}

export interface ExportResult {
  files: string[];
  skipped: string[];
  cancelled: boolean;
}

export interface ExportProgress {
  meetingId: string;
  done: number;
  total: number;
  label: string;
}

export interface ExportInfo {
  hasTranscript: boolean;
  hasSummary: boolean;
  hasActions: boolean;
  hasNotes: boolean;
  hasAudio: boolean;
  audioTracks: number;
  translationLanguage: string | null;
  /** The summary, decisions or actions are translated too. */
  hasIntelTranslation: boolean;
  baseName: string;
}

// ---- meeting detection (FR-04 / FR-05.01–04) ----------------------------------

export type DetectionPolicy = "ask" | "approved" | "all" | "manual";

export interface CallApp {
  key: string;
  name: string;
  browser: boolean;
}

export interface DetectionStatus {
  policy: DetectionPolicy;
  state: "off" | "watching" | "potential" | "asking" | "recording" | "unsupported";
  app: CallApp | null;
  note: string | null;
  /** The calendar event on now, when a call is found. */
  event: string | null;
}

export type DetectionAnswer = "record" | "alwaysRecord" | "notNow" | "never";

export interface TranslationProgress {
  meetingId: string;
  jobId: string;
  stage: "loading" | "translating";
  percent: number;
  language: string;
}

/** One keyword-search result (FR-15.01). */
export interface SearchHit {
  kind: "line" | "title" | "notes" | "summary" | "action" | "decision" | "translation";
  meetingId: string;
  meetingTitle: string;
  startedAt: string;
  refId: string;
  startMs: number | null;
  snippet: string;
  /** [start, end) ranges in `snippet` that matched. */
  highlights: [number, number][];
  /** Found by its words, by meaning (Wisp Search), or both. */
  matched: "words" | "meaning" | "both";
}

export interface SearchResults {
  hits: SearchHit[];
  /** Meaning was searched too (Wisp Search is installed). */
  semantic: boolean;
  /** Meetings not indexed for meaning yet. */
  pending: number;
}

export interface SearchStatus {
  model: string | null;
  indexedMeetings: number;
  passages: number;
  pending: number;
}

export interface AskRequest {
  question: string;
  meetingId?: string | null;
  from?: string | null;
  to?: string | null;
  includeArchived?: boolean;
  engine?: string | null;
}

export interface AskSource {
  /** The number the answer cites, as in "[2]". */
  n: number;
  meetingId: string;
  meetingTitle: string;
  startedAt: string;
  /** question/blocker/followup/memory come from preparation briefs. */
  kind: "line" | "summary" | "decision" | "action" | "notes" | "question" | "blocker" | "followup" | "memory";
  refId: string;
  startMs: number | null;
  text: string;
}

export interface AskResult {
  /** False: the meetings searched don't answer the question. */
  found: boolean;
  answer: string;
  /** Cited passages, or the closest ones when nothing was found. */
  sources: AskSource[];
  considered: number;
  millis: number;
}

export interface SearchQuery {
  text: string;
  meetingId?: string | null;
  from?: string | null;
  to?: string | null;
  includeArchived?: boolean;
  limit?: number;
}

// ---- memory (FR-17) and preparation (FR-18) -----------------------------------

export type MemoryKind = "person" | "organization" | "project" | "topic" | "term" | "preference";
export type MemoryStatus = "suggested" | "active" | "disabled" | "dismissed";

export interface MemorySource {
  meetingId: string;
  meetingTitle: string;
  startedAt: string;
  segmentIds: string[];
}

export interface MemoryEntry {
  id: string;
  kind: MemoryKind;
  subject: string;
  detail: string;
  status: MemoryStatus;
  origin: "ai" | "user";
  /** A source meeting was deleted; the user should check the entry. */
  invalidated: boolean;
  sources: MemorySource[];
  createdAt: string;
  updatedAt: string;
}

export interface NewMemory {
  kind: MemoryKind;
  subject: string;
  detail: string;
}

export interface MemoryPatch {
  kind?: MemoryKind;
  subject?: string;
  detail?: string;
  status?: MemoryStatus;
}

export interface DecisionRef {
  id: string;
  meetingId: string;
  meetingTitle: string;
  startedAt: string;
  description: string;
  status: "confirmed" | "suggested";
}

export interface MemoryOverview {
  entries: MemoryEntry[];
  decisions: DecisionRef[];
  /** Open, confirmed action items. */
  commitments: ActionItem[];
  /** Whether Wisp AI suggests memories after summaries. */
  suggest: boolean;
}

export interface PrepRequest {
  subject: string;
  meetingId?: string | null;
}

export interface PrepMeeting {
  id: string;
  title: string;
  startedAt: string;
  summary: string | null;
}

export interface PrepNote {
  meetingId: string;
  meetingTitle: string;
  startedAt: string;
  kind: "question" | "blocker" | "followup";
  text: string;
}

export interface PrepBrief {
  subject: string;
  meetings: PrepMeeting[];
  actions: ActionItem[];
  notes: PrepNote[];
  decisions: DecisionRef[];
  memory: MemoryEntry[];
  overview: { found: boolean; text: string; sources: AskSource[] } | null;
  overviewNote: string | null;
  millis: number;
}

// ---- cloud AI, handoff and MCP (PRD §27) ----------------------------------------

export type CloudTask = "summary" | "translate" | "ask" | "memory";
export type ProviderKind = "anthropic" | "openAi" | "gemini" | "compatible" | "chatGpt";

/** "Continue with ChatGPT" (the person's ChatGPT plan). */
export interface ChatGptStatus {
  signedIn: boolean;
  email: string | null;
  /** Whether the one-time "You're using your ChatGPT plan" note was shown. */
  welcomed: boolean;
  usageUrl: string;
}

export interface ProviderConfig {
  id: string;
  kind: ProviderKind;
  model: string;
  baseUrl: string;
  priceIn?: number | null;
  priceOut?: number | null;
}

export interface CloudSettings {
  enabled: boolean;
  providers: ProviderConfig[];
  routes: Record<CloudTask, string>;
  redact: { emails: boolean; phones: boolean; names: boolean };
}

export interface CloudView {
  settings: CloudSettings;
  /** Provider ids with a key in the keychain. */
  keys: string[];
}

export interface ApprovalRequest {
  task: CloudTask;
  provider: string;
  meetingIds: string[];
}

export interface CloudPreview {
  task: CloudTask;
  provider: string;
  providerLabel: string;
  model: string;
  meetings: { id: string; title: string }[];
  sends: string[];
  redaction: CloudSettings["redact"];
  tokens: number;
  costIn: number | null;
  costOutMax: number | null;
  hasKey: boolean;
}

export interface HandoffPrompt {
  text: string;
  tokens: number;
}

export interface McpSettings {
  enabled: boolean;
  scope: "shared" | "all";
  write: boolean;
}

export interface McpInfo {
  settings: McpSettings;
  command: string;
  args: string[];
  shared: string[];
}

/** The person using Wisp; kept only in the encrypted database on this computer. */
export interface UserProfile {
  name: string;
  role: string;
  team: string;
  email: string;
  /** A resized picture as a data URL, or null. */
  avatar: string | null;
  /** The profile step was shown once (filled in or skipped). */
  asked: boolean;
}

export type UpdateStage = "idle" | "checking" | "upToDate" | "available" | "downloading" | "ready" | "installing" | "error";

/** App updates: the daily check, what was found, and the user's choices. */
export interface UpdateStatus {
  current: string;
  stage: UpdateStage;
  version: string | null;
  notes: string | null;
  progress: number | null;
  error: string | null;
  lastCheck: string | null;
  checkDaily: boolean;
  autoInstall: boolean;
  /** False in development builds. */
  supported: boolean;
}

/** A connected calendar (read only). */
export interface CalendarSource {
  id: string;
  kind: "macos" | "ics" | "google" | "microsoft";
  /** "Mac Calendar", the link's name, or the signed-in account. */
  name: string;
  enabled: boolean;
  lastSync: string | null;
  error: string | null;
  events: number;
}

export interface CalendarStatus {
  sources: CalendarSource[];
  /** This computer has a system calendar Wisp can read (macOS). */
  systemAvailable: boolean;
  systemAccess: "granted" | "notAsked" | "denied" | null;
  /** Google / Microsoft sign-in can run (an app registration is built in or added). */
  googleAvailable: boolean;
  microsoftAvailable: boolean;
  googleSetup: SignInSetup;
  microsoftSetup: SignInSetup;
}

/** Where a sign-in app registration comes from: this build, the user's own, or none yet. */
export type SignInSetup = "builtIn" | "own" | "none";

export interface CalendarAttendee {
  name: string | null;
  email: string | null;
  /** The person who sent the invite. */
  organizer?: boolean;
}

/** Everyone in a meeting: speakers, people the call app showed, the invite. */
export interface MeetingPeople {
  /** The calendar event it was recorded during, if any. */
  eventTitle: string | null;
  /** The invite's description as plain text (without the joining block). */
  agenda: string | null;
  people: MeetingPerson[];
}

export interface MeetingPerson {
  name: string;
  email: string | null;
  speakerId: string | null;
  lines: number;
  inCall: boolean;
  invited: boolean;
  organizer: boolean;
  isYou: boolean;
}

export interface UpcomingEvent {
  id: string;
  title: string;
  startsAt: string;
  endsAt: string;
  allDay: boolean;
  location: string | null;
  joinUrl: string | null;
  attendees: CalendarAttendee[];
  calendar: string;
  source: string;
  /** The invite's description as plain text (without the joining block). */
  agenda: string | null;
}

/** Sign in with the computer's own password (Touch ID or the Mac password). */
export interface AppLockStatus {
  enabled: boolean;
  /** The window must sign in first. */
  locked: boolean;
  /** This computer can check its password for Wisp (macOS). */
  available: boolean;
  /** "Touch ID or your Mac password" */
  method: string;
}

/** A group of meetings ("My Space" is built in and can't be deleted). */
export interface Space {
  id: string;
  name: string;
  position: number;
  /** Meetings in it, not counting archived ones. */
  meetings: number;
}

/** Where Wisp keeps its data (Settings → Storage). */
export interface DataLocation {
  path: string;
  defaultPath: string;
  isDefault: boolean;
  usedBytes: number;
  /** Of usedBytes: recordings, downloaded models, the meetings database. */
  recordingsBytes: number;
  modelsBytes: number;
  databaseBytes: number;
  freeBytes: number | null;
  /** Why the last move didn't happen. */
  lastError: string | null;
  /** The last restart moved the data. */
  justMoved: boolean;
  /** The last restart restored a backup. */
  justImported: boolean;
  /** Why the last restore didn't happen. */
  importError: string | null;
}

/** Settings → Storage → Move to a new computer. */
export interface BackupOverview {
  meetings: number;
  /** Database and recordings. */
  dataBytes: number;
  modelBytes: number;
}

export interface BackupExportResult {
  path: string | null;
  cancelled: boolean;
}

export interface BackupProgress {
  step: "export" | "import";
  done: number;
  total: number;
}

/** A backup file picked to import. */
export interface BackupFile {
  fileName: string;
  createdAt: string;
  appVersion: string;
  /** "macos", "windows" or "linux". */
  platform: string;
  recordings: number;
  includesModels: boolean;
  sizeBytes: number;
}

/** The password opened the backup. */
export interface BackupUnlocked {
  meetings: number;
  /** Meetings on this computer now, which the backup replaces. */
  currentMeetings: number;
}

/** A folder picked for the data, checked and waiting for confirmation. */
export interface MovePlan {
  target: string;
  /** "move": copy the data there. "use": that folder already has Wisp data. */
  action: "move" | "use";
  neededBytes: number;
  freeBytes: number | null;
  sameDisk: boolean;
}

/** Following call apps' mute buttons (macOS Accessibility). */
export interface CallMuteAccess {
  supported: boolean;
  allowed: boolean;
}
