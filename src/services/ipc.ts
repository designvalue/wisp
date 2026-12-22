// Typed wrappers around Tauri IPC. Command names match src-tauri/src/commands.rs.
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  BackupExportResult,
  BackupFile,
  BackupOverview,
  BackupProgress,
  BackupUnlocked,
  CallMuteAccess,
  LiveNotes,
  IntelPayload,
  Summary,
  SummaryVersion,
  ActionItem,
  ActionPatch,
  AiInfo,
  AppLockStatus,
  ApprovalRequest,
  AskRequest,
  AskResult,
  AudioSource,
  CalendarStatus,
  CallApp,
  ChatGptStatus,
  CloudPreview,
  CloudSettings,
  CloudTask,
  CloudView,
  DataLocation,
  DetectionAnswer,
  DetectionStatus,
  EncryptionStatus,
  ExportInfo,
  ExportProgress,
  ExportRequest,
  ExportResult,
  HandoffPrompt,
  InputDevice,
  IntelligenceProgress,
  IntelligenceView,
  Job,
  LevelEvent,
  LiveTranscriptEvent,
  LockStatus,
  McpInfo,
  McpSettings,
  Meeting,
  MeetingDetail,
  MeetingPatch,
  MeetingQuery,
  MemoryEntry,
  MemoryOverview,
  MemoryPatch,
  ModelDone,
  ModelInfo,
  ModelProgress,
  MovePlan,
  NewAction,
  NewMemory,
  Notes,
  PrepBrief,
  PrepRequest,
  RecordingStatus,
  RememberedVoice,
  SearchQuery,
  SearchResults,
  SearchStatus,
  Settings,
  ShortcutInfo,
  Space,
  StorageEvent,
  StreamInfo,
  SummaryOptions,
  SystemAudioSupport,
  SystemInfo,
  TestLevelEvent,
  TranscriptSegment,
  TranscriptionDone,
  TranscriptionProgress,
  TranslationProgress,
  UpcomingEvent,
  MeetingPeople,
  UpdateStatus,
  UserProfile,
} from "../types";

export const ipc = {
  encryptionStatus: () => invoke<EncryptionStatus>("encryption_status"),
  thirdPartyNotices: () => invoke<string>("third_party_notices"),
  lockStatus: () => invoke<LockStatus | null>("lock_status"),
  appLockStatus: () => invoke<AppLockStatus>("app_lock_status"),
  /** Asks for Touch ID or the Mac password, then opens Wisp. */
  appUnlock: () => invoke<AppLockStatus>("app_unlock"),
  /** Turns sign-in on or off; asks for the password either way. */
  appLockSet: (enabled: boolean) => invoke<AppLockStatus>("app_lock_set", { enabled }),
  /** Locks Wisp until the user signs in again (only when sign-in is on). */
  appSignOut: () => invoke<AppLockStatus>("app_sign_out"),

  dataLocation: () => invoke<DataLocation>("data_location"),
  /** Opens a folder picker (or takes the default folder) and checks it; null when cancelled. */
  dataLocationChoose: (useDefault: boolean) => invoke<MovePlan | null>("data_location_choose", { useDefault }),
  /** Moves the data to the chosen folder (or switches to it) and restarts Wisp. */
  dataLocationApply: () => invoke<void>("data_location_apply"),
  /** Locked screen: the chosen folder is missing; go back to the default folder. */
  dataLocationReset: () => invoke<void>("data_location_reset"),

  listSpaces: () => invoke<Space[]>("list_spaces"),
  createSpace: (name: string) => invoke<Space>("create_space", { name }),
  renameSpace: (id: string, name: string) => invoke<void>("rename_space", { id, name }),
  /** Its meetings move to My Space. */
  deleteSpace: (id: string) => invoke<void>("delete_space", { id }),
  moveToSpace: (meetingIds: string[], spaceId: string) => invoke<void>("move_to_space", { meetingIds, spaceId }),
  unlockWithRecoveryKey: (key: string) => invoke<void>("unlock_with_recovery_key", { key }),
  recoveryKey: () => invoke<string>("recovery_key"),
  listMeetings: (query?: MeetingQuery) => invoke<Meeting[]>("list_meetings", { query }),
  getMeeting: (id: string) => invoke<MeetingDetail>("get_meeting", { id }),
  updateMeeting: (id: string, patch: MeetingPatch) => invoke<Meeting>("update_meeting", { id, patch }),
  deleteMeeting: (id: string) => invoke<void>("delete_meeting", { id }),
  saveNotes: (meetingId: string, bodyMd: string) => invoke<Notes>("save_notes", { meetingId, bodyMd }),

  startRecording: (title?: string) => invoke<Meeting>("start_recording", { title }),
  stopRecording: () => invoke<Meeting>("stop_recording"),
  pauseRecording: () => invoke<RecordingStatus>("pause_recording"),
  resumeRecording: () => invoke<RecordingStatus>("resume_recording"),
  setMicMuted: (muted: boolean) => invoke<RecordingStatus>("set_mic_muted", { muted }),
  cancelRecording: () => invoke<void>("cancel_recording"),
  recordingStatus: () => invoke<RecordingStatus>("recording_status"),
  listInputDevices: () => invoke<InputDevice[]>("list_input_devices"),
  /** Meters one source without recording anything. */
  startAudioTest: (source: AudioSource, deviceId?: string | null) =>
    invoke<StreamInfo>("start_audio_test", { source, deviceId }),
  stopAudioTest: () => invoke<void>("stop_audio_test"),
  systemAudioSupport: () => invoke<SystemAudioSupport>("system_audio_support"),
  openPrivacySettings: (pane: "microphone" | "systemAudio" | "accessibility") =>
    invoke<void>("open_privacy_settings", { pane }),
  callMuteAccess: () => invoke<CallMuteAccess>("call_mute_access"),
  allowCallMute: () => invoke<CallMuteAccess>("allow_call_mute"),
  getLaunchAtLogin: () => invoke<boolean>("get_launch_at_login"),
  setLaunchAtLogin: (enabled: boolean) => invoke<boolean>("set_launch_at_login", { enabled }),

  listActions: (meetingId?: string) => invoke<ActionItem[]>("list_actions", { meetingId }),
  createAction: (action: NewAction) => invoke<ActionItem>("create_action", { action }),
  updateAction: (id: string, patch: ActionPatch) => invoke<ActionItem>("update_action", { id, patch }),
  deleteAction: (id: string) => invoke<void>("delete_action", { id }),

  getSettings: () => invoke<Settings>("get_settings"),
  setSetting: (key: string, value: unknown) => invoke<void>("set_setting", { key, value }),
  systemInfo: () => invoke<SystemInfo>("system_info"),
  shortcutInfo: () => invoke<ShortcutInfo>("shortcut_info"),

  listModels: () => invoke<ModelInfo[]>("list_models"),
  downloadModel: (id: string) => invoke<void>("download_model", { id }),
  cancelModelDownload: (id: string) => invoke<void>("cancel_model_download", { id }),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  selectModel: (id: string) => invoke<void>("select_model", { id }),

  /** `replaceEdits` must be true to discard the user's corrections and speaker names. */
  transcribeMeeting: (meetingId: string, replaceEdits = false) =>
    invoke<Job>("transcribe_meeting", { meetingId, replaceEdits }),
  getIntelligence: (meetingId: string) => invoke<IntelligenceView>("get_intelligence", { meetingId }),
  summarizeMeeting: (meetingId: string, options: SummaryOptions = {}) =>
    approving(() => invoke<Job>("summarize_meeting", { meetingId, options })),
  cancelSummary: (meetingId: string) => invoke<void>("cancel_summary", { meetingId }),
  setDecisionStatus: (id: string, status: "confirmed" | "suggested") => invoke<void>("set_decision_status", { id, status }),
  deleteDecision: (id: string) => invoke<void>("delete_decision", { id }),
  liveNotes: (meetingId: string) => invoke<LiveNotes | null>("live_notes", { meetingId }),
  /** Saves the user's edits to a summary; it is then marked as edited. */
  editSummary: (id: string, payload: IntelPayload) => invoke<void>("edit_summary", { id, payload }),
  summaryVersions: (meetingId: string) => invoke<SummaryVersion[]>("summary_versions", { meetingId }),
  summaryVersion: (id: string) => invoke<Summary>("summary_version", { id }),
  restoreSummary: (id: string) => invoke<void>("restore_summary", { id }),
  aiInfo: () => invoke<AiInfo>("ai_info"),
  exportInfo: (meetingId: string) => invoke<ExportInfo>("export_info", { meetingId }),
  exportMeeting: (meetingId: string, request: ExportRequest) =>
    invoke<ExportResult>("export_meeting", { meetingId, request }),
  cancelExport: () => invoke<void>("cancel_export"),
  revealInFolder: (path: string) => invoke<void>("reveal_in_folder", { path }),
  /** Moving to another computer: one password-protected backup file. */
  backupOverview: () => invoke<BackupOverview>("backup_overview"),
  /** Opens a save dialog; `path` is null when cancelled. */
  backupExport: (password: string, includeModels: boolean) => invoke<BackupExportResult>("backup_export", { password, includeModels }),
  backupCancel: () => invoke<void>("backup_cancel"),
  /** Opens a file picker; null when cancelled. */
  backupChoose: () => invoke<BackupFile | null>("backup_choose"),
  backupUnlock: (password: string) => invoke<BackupUnlocked>("backup_unlock", { password }),
  /** Restores the backup, then Wisp restarts. */
  backupImport: () => invoke<void>("backup_import"),
  backupDiscard: () => invoke<void>("backup_discard"),
  search: (query: SearchQuery) => invoke<SearchResults>("search", { query }),
  searchStatus: () => invoke<SearchStatus>("search_status"),
  ask: (request: AskRequest) => approving(() => invoke<AskResult>("ask", { request })),
  memoryOverview: () => invoke<MemoryOverview>("memory_overview"),
  createMemory: (entry: NewMemory) => invoke<MemoryEntry>("create_memory", { entry }),
  updateMemory: (id: string, patch: MemoryPatch) => invoke<MemoryEntry>("update_memory", { id, patch }),
  deleteMemory: (id: string) => invoke<void>("delete_memory", { id }),
  clearMemory: () => invoke<number>("clear_memory"),
  knownPeople: () => invoke<string[]>("known_people"),
  prepareBrief: (request: PrepRequest) => invoke<PrepBrief>("prepare_brief", { request }),
  translateMeeting: (meetingId: string, language: string, runNow = false, engine: string | null = null) =>
    approving(() => invoke<Job>("translate_meeting", { meetingId, language, runNow, engine })),
  cancelTranslation: (meetingId: string) => invoke<void>("cancel_translation", { meetingId }),
  clearTranslation: (meetingId: string) => invoke<void>("clear_translation", { meetingId }),
  detectionStatus: () => invoke<DetectionStatus>("detection_status"),
  answerDetection: (answer: DetectionAnswer) => invoke<void>("answer_detection", { answer }),
  /** Shows the call prompt with a sample call. */
  detectionPreview: () => invoke<void>("detection_preview"),
  detectionApps: () => invoke<CallApp[]>("detection_apps"),
  /** PNG bytes of the call apps installed on this computer, by app key. */
  callAppIcons: () => invoke<Record<string, number[]>>("call_app_icons"),
  updateTranscriptSegment: (segmentId: string, text: string) =>
    invoke<TranscriptSegment>("update_transcript_segment", { segmentId, text }),
  setSegmentSpeaker: (segmentId: string, speakerId: string | null) =>
    invoke<void>("set_segment_speaker", { segmentId, speakerId }),
  renameSpeaker: (speakerId: string, name: string) => invoke<void>("rename_speaker", { speakerId, name }),
  mergeSpeakers: (from: string, into: string) => invoke<void>("merge_speakers", { from, into }),
  /** Keep a meeting's recording, or delete the audio now (the transcript stays). */
  setAudioChoice: (meetingId: string, keep: boolean) => invoke<void>("set_audio_choice", { meetingId, keep }),
  /** A transcript from another app becomes a meeting; returns its id. */
  importTranscript: (title: string, text: string) => invoke<string>("import_transcript", { title, text }),
  createNotesMeeting: () => invoke<string>("create_notes_meeting"),
  rememberedVoices: () => invoke<RememberedVoice[]>("remembered_voices"),
  /** Forgets one remembered voice, or all with an empty id. */
  forgetVoice: (id: string) => invoke<void>("forget_voice", { id }),
  cancelTranscription: (meetingId: string) => invoke<void>("cancel_transcription", { meetingId }),

  // Cloud AI (off by default), manual handoff and the MCP server.
  cloudSettings: () => invoke<CloudView>("cloud_settings"),
  saveCloudSettings: (settings: CloudSettings) => invoke<CloudView>("save_cloud_settings", { settings }),
  setProviderKey: (provider: string, key: string) => invoke<CloudView>("set_provider_key", { provider, key }),
  testProvider: (provider: string) => invoke<string[]>("test_provider", { provider }),
  cloudPreview: (task: CloudTask, provider: string, meetingIds: string[]) =>
    invoke<CloudPreview>("cloud_preview", { task, provider, meetingIds }),
  cloudForgetApprovals: () => invoke<number>("cloud_forget_approvals"),
  handoffPrompt: (meetingId: string, template: string | null, language: string | null) =>
    invoke<HandoffPrompt>("handoff_prompt", { meetingId, template, language }),
  handoffImport: (meetingId: string, template: string | null, language: string | null, answer: string) =>
    invoke<number>("handoff_import", { meetingId, template, language, answer }),
  mcpInfo: () => invoke<McpInfo>("mcp_info"),
  saveMcpSettings: (settings: McpSettings) => invoke<McpInfo>("save_mcp_settings", { settings }),
  setMeetingShared: (meetingId: string, shared: boolean) => invoke<McpInfo>("set_meeting_shared", { meetingId, shared }),
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  updateCheck: () => invoke<UpdateStatus>("update_check"),
  updateInstall: () => invoke<void>("update_install"),
  updateSetOptions: (opts: { checkDaily?: boolean; autoInstall?: boolean }) => invoke<UpdateStatus>("update_set_options", opts),
  calendarStatus: () => invoke<CalendarStatus>("calendar_status"),
  /** `system` (macOS Calendar), `google` or `microsoft`; waits for the prompt or browser sign-in. */
  calendarConnect: (kind: "system" | "google" | "microsoft") => invoke<CalendarStatus>("calendar_connect", { kind }),
  calendarAddLink: (name: string, url: string) => invoke<CalendarStatus>("calendar_add_link", { name, url }),
  calendarRemove: (id: string) => invoke<CalendarStatus>("calendar_remove", { id }),
  calendarSetEnabled: (id: string, enabled: boolean) => invoke<CalendarStatus>("calendar_set_enabled", { id, enabled }),
  calendarSync: () => invoke<CalendarStatus>("calendar_sync"),
  calendarUpcoming: (days?: number) => invoke<UpcomingEvent[]>("calendar_upcoming", { days }),
  calendarJoin: (id: string) => invoke<void>("calendar_join", { id }),
  /** Your own Google/Microsoft app registration (kept in the keychain). */
  calendarSetApp: (kind: "google" | "microsoft", clientId: string, clientSecret?: string) =>
    invoke<CalendarStatus>("calendar_set_app", { kind, clientId, clientSecret }),
  calendarClearApp: (kind: "google" | "microsoft") => invoke<CalendarStatus>("calendar_clear_app", { kind }),
  /** Opens a fixed page in the browser: the full guide, or Google's or Microsoft's console. */
  calendarOpenGuide: (page: "guide" | "google" | "microsoft") => invoke<void>("calendar_open_guide", { page }),
  /** One of Wisp's fixed web pages, in the browser. */
  openWebsite: (site: "designvalue" | "github") => invoke<void>("open_website", { site }),
  /** Wisp's data folder in Finder / Explorer. */
  revealDataFolder: () => invoke<void>("reveal_data_folder"),
  calendarAttendeeHints: (meetingId: string) => invoke<string[]>("calendar_attendee_hints", { meetingId }),
  meetingPeople: (meetingId: string) => invoke<MeetingPeople>("meeting_people", { meetingId }),
  getProfile: () => invoke<UserProfile>("get_profile"),
  saveProfile: (profile: UserProfile) => invoke<UserProfile>("save_profile", { profile }),
  chatgptStatus: () => invoke<ChatGptStatus>("chatgpt_status"),
  chatgptSignIn: () => invoke<ChatGptStatus>("chatgpt_sign_in"),
  chatgptSignOut: () => invoke<boolean>("chatgpt_sign_out"),
  chatgptWelcomed: () => invoke<void>("chatgpt_welcomed"),
  chatgptManageUsage: () => invoke<void>("chatgpt_manage_usage"),
};

// ---- approval before text leaves the device -----------------------------------------

const NEEDS_APPROVAL = "needs-approval:";

/** The approval a cloud task is waiting for, if this error is one. */
export function approvalNeeded(e: unknown): ApprovalRequest | null {
  const m = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
  if (!m.startsWith(NEEDS_APPROVAL)) return null;
  try {
    return JSON.parse(m.slice(NEEDS_APPROVAL.length)) as ApprovalRequest;
  } catch {
    return null;
  }
}

type Asker = (req: ApprovalRequest) => Promise<boolean>;
let asker: Asker | null = null;
/** The approval dialog registers itself here. */
export function setApprovalAsker(a: Asker | null) {
  asker = a;
}

/** Runs `call`; if a meeting must be approved for a provider first, asks, records it and tries once more. */
async function approving<T>(call: () => Promise<T>): Promise<T> {
  try {
    return await call();
  } catch (e) {
    const req = approvalNeeded(e);
    if (!req || !asker) throw e;
    if (!(await asker(req))) throw "Nothing was sent.";
    await invoke<void>("cloud_approve", { task: req.task, provider: req.provider, meetingIds: req.meetingIds });
    return await call();
  }
}

export const events = {
  onRecordingState: (cb: (s: RecordingStatus) => void) =>
    listen<RecordingStatus>("recording://state", (e) => cb(e.payload)),
  onRecordingLevel: (cb: (l: LevelEvent) => void) => listen<LevelEvent>("recording://level", (e) => cb(e.payload)),
  onAudioTestLevel: (cb: (l: TestLevelEvent) => void) =>
    listen<TestLevelEvent>("mic-test://level", (e) => cb(e.payload)),
  onMeetingsChanged: (cb: () => void) => listen("meetings://changed", () => cb()),
  onUpdateStatus: (cb: (s: UpdateStatus) => void) => listen<UpdateStatus>("updates://status", (e) => cb(e.payload)),
  onCalendarChanged: (cb: (s: CalendarStatus) => void) => listen<CalendarStatus>("calendar://changed", (e) => cb(e.payload)),
  onNavigate: (cb: (route: string) => void) => listen<string>("app://navigate", (e) => cb(e.payload)),
  onError: (cb: (message: string) => void) => listen<string>("app://error", (e) => cb(e.payload)),
  onModelProgress: (cb: (p: ModelProgress) => void) => listen<ModelProgress>("models://progress", (e) => cb(e.payload)),
  onModelDone: (cb: (d: ModelDone) => void) => listen<ModelDone>("models://done", (e) => cb(e.payload)),
  onTranscriptionProgress: (cb: (p: TranscriptionProgress) => void) =>
    listen<TranscriptionProgress>("transcription://progress", (e) => cb(e.payload)),
  onTranscriptionDone: (cb: (d: TranscriptionDone) => void) =>
    listen<TranscriptionDone>("transcription://done", (e) => cb(e.payload)),
  /** New live notes for a meeting (its id). */
  onLiveNotes: (cb: (meetingId: string) => void) => listen<string>("live-notes://updated", (e) => cb(e.payload)),
  onIntelligenceProgress: (cb: (p: IntelligenceProgress) => void) =>
    listen<IntelligenceProgress>("intelligence://progress", (e) => cb(e.payload)),
  onTranslationProgress: (cb: (p: TranslationProgress) => void) =>
    listen<TranslationProgress>("translation://progress", (e) => cb(e.payload)),
  /** A meeting was (re)indexed for search by meaning. */
  onMemoryChanged: (cb: () => void) => listen<null>("memory://changed", () => cb()),
  onSearchIndexed: (cb: (meetingId: string) => void) => listen<string>("search://indexed", (e) => cb(e.payload)),
  onDetection: (cb: (s: DetectionStatus) => void) =>
    listen<DetectionStatus>("detection://state", (e) => cb(e.payload)),
  onBackupProgress: (cb: (p: BackupProgress) => void) => listen<BackupProgress>("backup://progress", (e) => cb(e.payload)),
  onExportProgress: (cb: (p: ExportProgress) => void) =>
    listen<ExportProgress>("export://progress", (e) => cb(e.payload)),
  onLiveTranscript: (cb: (e: LiveTranscriptEvent) => void) =>
    listen<LiveTranscriptEvent>("transcription://live", (e) => cb(e.payload)),
  onStorage: (cb: (e: StorageEvent) => void) => listen<StorageEvent>("storage://low", (e) => cb(e.payload)),
};

export type { UnlistenFn };

/** URL the webview can load a local recording from (asset protocol, scoped to recordings/). */
/** Recordings are encrypted on disk; Wisp decrypts them for playback. */
export const audioSrc = (recordingId: string) => convertFileSrc(recordingId, "wisp-audio");

export const errorMessage = (e: unknown) => {
  const m = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
  // A job that stopped for approval reads as a plain sentence.
  return m.startsWith("needs-approval:") ? "Waiting for your approval to send this meeting to the cloud AI you chose. Run it again to review." : m;
};
