// Website screenshots: the real Wisp UI with the Tauri backend replaced by
// sample data. Dev-only; nothing here ships. See README.md.
//
// Loaded by index.html BEFORE /src/main.tsx. `?shot=<name>` picks the screen.
// Everything below is fiction: invented first names, no data from any computer.
import { mockIPC, mockWindows } from "../../node_modules/@tauri-apps/api/mocks.js";
import type {
  ActionItem,
  AskResult,
  AskSource,
  DecisionRef,
  Meeting,
  MeetingDetail,
  MemoryEntry,
  ModelInfo,
  PrepBrief,
  Speaker,
  TranscriptSegment,
  UpcomingEvent,
} from "../../src/types";

const params = new URLSearchParams(window.location.search);
const SHOT = params.get("shot") ?? "home";

// ---- a steady clock --------------------------------------------------------------
// The shots must not depend on when they are taken, so "now" is 14:50 on the
// most recent Wednesday (today, if it is one). "Yesterday" and "tomorrow" are
// then weekdays too, and "Today" groups always have this morning's meetings.
const RealDate = Date;
const real = new RealDate();
const sinceWednesday = (real.getDay() - 3 + 7) % 7;
const pretendNow = new RealDate(real.getFullYear(), real.getMonth(), real.getDate() - sinceWednesday, 14, 50, 0).getTime();
const clockOffset = pretendNow - real.getTime();
class ShotDate extends RealDate {
  constructor(...args: unknown[]) {
    if (args.length === 0) super(RealDate.now() + clockOffset);
    else super(...(args as [number]));
  }
  static now() {
    return RealDate.now() + clockOffset;
  }
}
(globalThis as { Date: DateConstructor }).Date = ShotDate as unknown as DateConstructor;

/** A moment `days` from today at h:m, local time, as ISO. */
const at = (days: number, h: number, m = 0) => {
  const n = new Date();
  return new Date(n.getFullYear(), n.getMonth(), n.getDate() + days, h, m, 0).toISOString();
};
/** A local calendar day `days` from today as YYYY-MM-DD. */
const dayOf = (days: number) => {
  const n = new Date();
  const d = new Date(n.getFullYear(), n.getMonth(), n.getDate() + days);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};
const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

// ---- two differences between this browser and the app's own window -------------------
// 1. Chrome's scrollIntoView returns a promise; in the app's WebKit window it
//    returns nothing. Ask Wisp AI returns it from an effect, and React then
//    fails with "destroy is not a function" when the page is left.
const scrollIntoView = Element.prototype.scrollIntoView;
Element.prototype.scrollIntoView = function (this: Element, ...args: [ScrollIntoViewOptions?]) {
  void scrollIntoView.apply(this, args);
};
// 2. The dev server runs React in StrictMode, which mounts every effect twice.
//    The summary editor (Editor.js) then exists twice in one holder for a moment,
//    and the first one's clean-up empties the holder, taking the second with it.
//    Built apps mount once. Here the first editor removes only itself.
const innerHTML = Object.getOwnPropertyDescriptor(Element.prototype, "innerHTML")!;
Object.defineProperty(Element.prototype, "innerHTML", {
  ...innerHTML,
  set(this: Element, value: string) {
    if (value === "" && this.classList.contains("wisp-editor")) {
      const editors = this.querySelectorAll(":scope > .codex-editor");
      if (editors.length > 1) return void editors[0].remove();
    }
    innerHTML.set!.call(this, value);
  },
});

// ---- what the app remembers between launches ---------------------------------------
localStorage.setItem("wisp.theme", params.get("theme") ?? "light");
localStorage.setItem("wisp.sidebar", "shown");
localStorage.removeItem("wisp.sidebarWidth");
localStorage.removeItem("wisp.actions.sort");
localStorage.removeItem("wisp.update.later");

// ---- sample data -----------------------------------------------------------------
const APP_VERSION = "0.8.0";
const ME = "Maya Rao";

const SPACE_LAUNCH = "space-launch";
const SPACE_CUSTOMERS = "space-customers";

function meeting(id: string, title: string, days: number, h: number, m: number, minutes: number, extra: Partial<Meeting> = {}): Meeting {
  const startedAt = at(days, h, m);
  const durationMs = minutes * 60_000 + 12_000;
  const endedAt = new Date(new Date(startedAt).getTime() + durationMs).toISOString();
  return {
    id,
    title,
    status: "completed",
    source: "auto",
    startedAt,
    endedAt,
    durationMs,
    favorite: false,
    archived: false,
    folder: null,
    spaceId: null,
    createdAt: startedAt,
    updatedAt: endedAt,
    openActions: 0,
    working: null,
    audioChoice: "keep",
    ...extra,
  };
}

const LAUNCH = meeting("m-launch", "Launch plan sync", 0, 11, 0, 31, { favorite: true, spaceId: SPACE_LAUNCH, openActions: 4 });
const WEEKLY = meeting("m-weekly", "Weekly team catch-up", 0, 9, 30, 24, { openActions: 1 });
const PRICING = meeting("m-pricing", "Pricing review with Priya", -1, 15, 0, 42, { spaceId: SPACE_LAUNCH, openActions: 1 });
const LAKESIDE = meeting("m-lakeside", "Customer call: Lakeside Clinics", -2, 16, 0, 38, { spaceId: SPACE_CUSTOMERS });
const DESIGN = meeting("m-design", "Design review: onboarding", -5, 11, 30, 47, { spaceId: SPACE_LAUNCH, openActions: 1 });
const ONE_ON_ONE = meeting("m-1on1", "1:1 with Arjun", -6, 10, 0, 28);
const MEETINGS: Meeting[] = [LAUNCH, WEEKLY, PRICING, LAKESIDE, DESIGN, ONE_ON_ONE];

const SPACES = [
  { id: "my-space", name: "My Space", position: 0, meetings: MEETINGS.filter((m) => !m.spaceId).length },
  { id: SPACE_LAUNCH, name: "Launch", position: 1, meetings: MEETINGS.filter((m) => m.spaceId === SPACE_LAUNCH).length },
  { id: SPACE_CUSTOMERS, name: "Customers", position: 2, meetings: MEETINGS.filter((m) => m.spaceId === SPACE_CUSTOMERS).length },
];

const SPEECH_MODEL = "wisp-speech-balanced";
const AI_MODEL = "wisp-ai-balanced";
const SEARCH_MODEL = "wisp-search-multilingual";

function model(id: string, kind: string, name: string, description: string, sizeBytes: number, minRamGb: number, license = "MIT"): ModelInfo {
  return {
    id,
    kind,
    name,
    description,
    file: `${id}.bin`,
    url: "",
    source: "",
    revision: "sample",
    sha256: "",
    sizeBytes,
    license,
    licenseUrl: "",
    attribution: "",
    multilingual: true,
    minRamGb,
    state: { state: "installed" },
    downloading: false,
    recommended: true,
    selected: true,
  };
}
const MODELS: ModelInfo[] = [
  model(SPEECH_MODEL, "speech", "Wisp Speech · Balanced", "Balanced accuracy and speed. Recommended for 16 GB computers.", 487_601_967, 16),
  model("voice-detection", "vad", "Voice detection", "Finds where people are speaking so silence and music are skipped.", 885_098, 0),
  model("speaker-turns", "segmentation", "Speaker turns", "Finds where one speaker stops and another starts.", 5_992_913, 0),
  model("voice-fingerprints", "embedding", "Voice fingerprints", "Tells voices apart so each speaker gets a consistent label.", 29_596_979, 0, "Apache-2.0"),
  model(AI_MODEL, "llm", "Wisp AI · Balanced", "Clear summaries and action items. Recommended for 16 GB computers.", 2_497_280_256, 16, "Apache-2.0"),
  model(SEARCH_MODEL, "text-embedding", "Wisp Search · Multilingual", "Finds meetings by meaning, in 100+ languages, and lets Wisp AI answer questions about your meetings.", 639_150_592, 8, "Apache-2.0"),
];

// "Launch plan sync": Maya on the microphone, Priya and Arjun on the call.
const SP_PRIYA = "sp-priya";
const SP_ARJUN = "sp-arjun";
const SPEAKERS: Speaker[] = [
  { id: SP_PRIYA, meetingId: LAUNCH.id, label: "Speaker 2", displayName: "Priya", channel: "system", position: 1, recognized: true, nameSource: "call", hasVoice: true },
  { id: SP_ARJUN, meetingId: LAUNCH.id, label: "Speaker 3", displayName: "Arjun", channel: "system", position: 2, recognized: true, nameSource: "call", hasVoice: true },
];

// Maya's own notes on "Launch plan sync".
const NOTES_MD = [
  "## Before the call",
  "- Ask Priya how the onboarding screens are going",
  "- Check the press dates",
  "",
  "## During",
  "- Design wants one more week",
  "- Keep the press briefing where it is",
  "- Nobody has booked the launch room yet",
].join("\n");

type Line = [id: string, startSec: number, who: "maya" | "priya" | "arjun", text: string, translated?: string, language?: string];
const LINES: Line[] = [
  ["s1", 4, "maya", "Thanks for joining. Let's lock the launch plan today."],
  ["s2", 11, "priya", "Can we move the launch to the 14th? இன்னும் ஒரு வாரம் வேணும்.", "Can we move the launch to the 14th? We need one more week.", "ta"],
  ["s3", 19, "priya", "The onboarding screens still need one more pass from design."],
  ["s4", 27, "maya", "That works for me. The launch moves to the 14th."],
  ["s5", 34, "maya", "I'll tell the press team today. The press briefing stays this week."],
  ["s6", 43, "arjun", "The pricing page will be ready by Friday."],
  ["s7", 49, "arjun", "After that we only need the final copy."],
  ["s8", 56, "priya", "I'll share the launch checklist once the screens are done."],
  ["s9", 64, "maya", "Good. Has anyone booked the launch room yet?"],
  ["s10", 70, "arjun", "Not yet. Nobody has picked that up."],
  ["s11", 75, "maya", "Okay, someone needs to book it this week."],
  ["s12", 82, "priya", "Sounds good. Thanks, both."],
];
const TRANSCRIPT: TranscriptSegment[] = LINES.map(([id, start, who, text, translated, language], i) => ({
  id,
  meetingId: LAUNCH.id,
  // Maya's own lines carry no detected speaker: they show her profile name.
  speakerId: who === "priya" ? SP_PRIYA : who === "arjun" ? SP_ARJUN : null,
  channel: who === "maya" ? "microphone" : "system",
  startMs: start * 1000,
  endMs: (LINES[i + 1]?.[1] ?? start + 5) * 1000 - 400,
  language: language ?? "en",
  text,
  translatedText: translated ?? null,
  confidence: 0.93,
  overlap: false,
  modelRevision: `${SPEECH_MODEL}@sample`,
  edited: false,
}));

function action(id: string, m: Meeting, title: string, owner: string | null, dueDate: string | null, sourceSegmentIds: string[], extra: Partial<ActionItem> = {}): ActionItem {
  return {
    id,
    meetingId: m.id,
    meetingTitle: m.title,
    title,
    owner,
    dueDate,
    status: "open",
    origin: "ai",
    confirmed: true,
    sourceSegmentIds,
    createdAt: m.endedAt!,
    updatedAt: m.endedAt!,
    ...extra,
  };
}
const ACTIONS: ActionItem[] = [
  action("a-press", LAUNCH, "Tell the press team", ME, dayOf(0), ["s5"]),
  action("a-pricing-page", LAUNCH, "Pricing page ready", "Arjun", dayOf(2), ["s6"]),
  action("a-checklist", LAUNCH, "Share the launch checklist", "Priya", null, ["s8"]),
  // Nobody took it and no date was said, so both stay empty.
  action("a-room", LAUNCH, "Book the launch room", null, null, ["s9", "s10"]),
  action("a-price-list", PRICING, "Send Priya the price list", ME, dayOf(1), []),
  action("a-roadmap", WEEKLY, "Update the roadmap slide", "Arjun", dayOf(5), []),
  action("a-copy", DESIGN, "Review the onboarding copy", "Priya", null, [], { status: "in_progress" }),
  action("a-pilot", LAKESIDE, "Send the pilot summary", ME, dayOf(-1), [], { status: "completed", updatedAt: at(-1, 17, 20) }),
];

const SUMMARY_TEXT =
  "The launch moves to the 14th so design has one more week. The press briefing stays this week, and the pricing page will be ready by Friday.";
const DECISIONS = [
  { id: "d-launch", meetingId: LAUNCH.id, description: "Launch moves to the 14th", status: "confirmed" as const, origin: "ai" as const, sourceSegmentIds: ["s4"], createdAt: LAUNCH.endedAt! },
  { id: "d-press", meetingId: LAUNCH.id, description: "Press briefing stays this week", status: "confirmed" as const, origin: "ai" as const, sourceSegmentIds: ["s5"], createdAt: LAUNCH.endedAt! },
];
const INTELLIGENCE = {
  summary: {
    id: "sum-launch",
    meetingId: LAUNCH.id,
    schemaVersion: "1.0",
    provider: "local",
    modelId: AI_MODEL,
    promptVersion: "1.0",
    createdAt: new Date(new Date(LAUNCH.endedAt!).getTime() + 4 * 60_000).toISOString(),
    payload: {
      schema_version: "1.0",
      meeting_id: LAUNCH.id,
      title: LAUNCH.title,
      summary: SUMMARY_TEXT,
      topics: [
        { title: "Launch date", description: "Priya asked for one more week to finish the onboarding screens.", source_segment_ids: ["s2", "s3"] },
        { title: "Press", description: "Maya tells the press team today; the briefing itself does not move.", source_segment_ids: ["s5"] },
        { title: "Pricing page", description: "Arjun expects it ready by Friday. Only the final copy is left after that.", source_segment_ids: ["s6", "s7"] },
      ],
      decisions: DECISIONS.map((d) => ({ description: d.description, status: d.status, source_segment_ids: d.sourceSegmentIds })),
      action_items: ACTIONS.filter((a) => a.meetingId === LAUNCH.id).map((a) => ({ title: a.title, owner: a.owner, due_date: a.dueDate, status: a.status, source_segment_ids: a.sourceSegmentIds })),
      blockers: [],
      open_questions: [{ description: "Who will book the launch room?", source_segment_ids: ["s9", "s10"] }],
      follow_ups: [],
      model_metadata: { provider: "local", model_id: AI_MODEL, prompt_version: "1.0", template: "general", language: "auto", chunks: 1, millis: 41_000 },
    },
  },
  decisions: DECISIONS,
  job: null,
  waiting: null,
  translation: null,
};

const SHORT_SUMMARY: Record<string, string> = {
  [LAUNCH.id]: "The launch moves to the 14th so design has one more week. Arjun will have the pricing page ready by Friday.",
  [WEEKLY.id]: "Quick round of updates. The roadmap slide needs the new launch date.",
  [PRICING.id]: "Went through the three pricing tiers. Priya asked for a simpler comparison table before the launch.",
  [LAKESIDE.id]: "Lakeside Clinics are happy with the pilot and asked for a written summary.",
  [DESIGN.id]: "Walked through the onboarding screens. The copy on the second screen needs another look.",
  [ONE_ON_ONE.id]: "Talked about workload before the launch and who covers the pricing page.",
};

function detail(m: Meeting): MeetingDetail {
  const star = m.id === LAUNCH.id;
  const rec = (channel: "microphone" | "system", deviceName: string) => ({
    id: `rec-${m.id}-${channel}`,
    meetingId: m.id,
    channel,
    path: "",
    format: "wav",
    sampleRate: 48_000,
    channels: 1,
    durationMs: m.durationMs,
    bytes: Math.round((m.durationMs / 1000) * 96_000),
    deviceName,
    retained: true,
    createdAt: m.startedAt,
  });
  return {
    meeting: m,
    recordings: [rec("microphone", "Built-in microphone"), rec("system", "Call audio")],
    notes: { meetingId: m.id, bodyMd: star ? NOTES_MD : "", updatedAt: m.endedAt! },
    actions: ACTIONS.filter((a) => a.meetingId === m.id),
    transcript: star ? TRANSCRIPT : [],
    speakers: star ? SPEAKERS : [],
    transcriptEdited: false,
    transcriptionJob: null,
    translationLanguage: star ? "English" : null,
    translationJob: null,
  };
}

const source = (m: Meeting, segmentIds: string[] = []) => ({ meetingId: m.id, meetingTitle: m.title, startedAt: m.startedAt, segmentIds });
function memory(id: string, kind: MemoryEntry["kind"], subject: string, text: string, from: Meeting[], extra: Partial<MemoryEntry> = {}): MemoryEntry {
  return {
    id,
    kind,
    subject,
    detail: text,
    status: "active",
    origin: "ai",
    invalidated: false,
    sources: from.map((m) => source(m)),
    createdAt: from[0]?.endedAt ?? minutesAgo(60),
    updatedAt: from[0]?.endedAt ?? minutesAgo(60),
    ...extra,
  };
}
const MEMORY: MemoryEntry[] = [
  memory("mem-press", "topic", "Press briefing", "Stays this week even though the launch moved.", [LAUNCH], { status: "suggested", sources: [source(LAUNCH, ["s5"])] }),
  memory("mem-priya", "person", "Priya", "Leads design.", [DESIGN, LAUNCH]),
  memory("mem-arjun", "person", "Arjun", "Engineering. Owns the pricing page.", [LAUNCH, ONE_ON_ONE]),
  memory("mem-lakeside", "organization", "Lakeside Clinics", "A customer. Their pilot is going well.", [LAKESIDE]),
  memory("mem-launch", "project", "Launch", "Now on the 14th, one week later than planned.", [LAUNCH], { sources: [source(LAUNCH, ["s4"])] }),
  memory("mem-briefs", "preference", "Summaries", "Keep them short, with owners first.", [], { origin: "user" }),
];

const decisionRef = (id: string, m: Meeting, description: string): DecisionRef => ({ id, meetingId: m.id, meetingTitle: m.title, startedAt: m.startedAt, description, status: "confirmed" });
const DECISION_REFS: DecisionRef[] = [
  decisionRef("d-launch", LAUNCH, "Launch moves to the 14th"),
  decisionRef("d-press", LAUNCH, "Press briefing stays this week"),
  decisionRef("d-tiers", PRICING, "Keep three pricing tiers"),
  decisionRef("d-pilot", LAKESIDE, "Extend the pilot to a second clinic"),
];

const line = (n: number, id: string): AskSource => {
  const seg = TRANSCRIPT.find((s) => s.id === id)!;
  return { n, meetingId: LAUNCH.id, meetingTitle: LAUNCH.title, startedAt: LAUNCH.startedAt, kind: "line", refId: id, startMs: seg.startMs, text: seg.text };
};
const ASK_RESULT: AskResult = {
  found: true,
  answer: "The launch moved to the 14th, so design has one more week. [1, 2]",
  sources: [line(1, "s4"), line(2, "s2")],
  considered: 14,
  millis: 2300,
};

const PREP: PrepBrief = {
  subject: PRICING.title,
  meetings: [PRICING, LAUNCH].map((m) => ({ id: m.id, title: m.title, startedAt: m.startedAt, summary: SHORT_SUMMARY[m.id] })),
  actions: ACTIONS.filter((a) => a.id === "a-price-list" || a.id === "a-pricing-page"),
  notes: [{ meetingId: PRICING.id, meetingTitle: PRICING.title, startedAt: PRICING.startedAt, kind: "question", text: "Should the yearly plan show a monthly price?" }],
  decisions: [DECISION_REFS[2], DECISION_REFS[0]],
  memory: MEMORY.filter((e) => e.id === "mem-priya" || e.id === "mem-arjun"),
  overview: {
    found: true,
    text: "Last time you and Priya kept three pricing tiers, and she asked for a simpler comparison table before the launch. [1] Since then the launch moved to the 14th, and Arjun expects the pricing page to be ready by Friday. [2] The price list for Priya is still open. [3]",
    sources: [
      { n: 1, meetingId: PRICING.id, meetingTitle: PRICING.title, startedAt: PRICING.startedAt, kind: "summary", refId: "sum-pricing", startMs: null, text: SHORT_SUMMARY[PRICING.id] },
      { n: 2, meetingId: LAUNCH.id, meetingTitle: LAUNCH.title, startedAt: LAUNCH.startedAt, kind: "summary", refId: "sum-launch", startMs: null, text: SHORT_SUMMARY[LAUNCH.id] },
      { n: 3, meetingId: PRICING.id, meetingTitle: PRICING.title, startedAt: PRICING.startedAt, kind: "action", refId: "a-price-list", startMs: null, text: "Send Priya the price list" },
    ],
  },
  overviewNote: null,
  millis: 3100,
};

const event = (id: string, title: string, days: number, h: number, m: number, minutes: number, people: string[]): UpcomingEvent => ({
  id,
  title,
  startsAt: at(days, h, m),
  endsAt: new Date(new Date(at(days, h, m)).getTime() + minutes * 60_000).toISOString(),
  allDay: false,
  location: null,
  joinUrl: "https://meet.example/sample",
  attendees: [{ name: ME, email: null, organizer: true }, ...people.map((name) => ({ name, email: `${name.toLowerCase()}@example.com` }))],
  calendar: "Work",
  source: "cal-work",
  agenda: "1. Walk through the new onboarding screens\n2. Open questions on the pricing page\n3. Who signs off before launch",
});
const UPCOMING: UpcomingEvent[] = [
  event("ev-design", "Design review", 0, 15, 30, 45, ["Priya", "Arjun"]),
  event("ev-pricing", "Pricing review with Priya", 1, 11, 0, 45, ["Priya"]),
];
const CALENDAR = {
  sources: [{ id: "cal-work", kind: "macos", name: "Mac Calendar", enabled: true, lastSync: minutesAgo(4), error: null, events: 12 }],
  systemAvailable: true,
  systemAccess: "granted",
  googleAvailable: true,
  microsoftAvailable: true,
  googleSetup: "builtIn",
  microsoftSetup: "builtIn",
};

const TEMPLATES = [
  ["general", "General", "Cover the main points, outcomes and next steps."],
  ["standup", "Stand-up", "For each person: what they did, what they will do next, and anything blocking them."],
  ["product", "Product", "Focus on user problems, requirements, scope, priorities and trade-offs."],
  ["design", "Design review", "Focus on design feedback, open design questions and agreed changes."],
  ["engineering", "Engineering", "Focus on technical approach, architecture, risks, bugs and owners of technical tasks."],
  ["customer", "Customer call", "Focus on the customer's needs, pain points, feedback, requests and commitments made to them."],
  ["sales", "Sales", "Focus on the prospect's needs, budget, timeline, objections, decision makers and next steps."],
  ["leadership", "Leadership", "Focus on strategy, priorities, risks, resourcing and decisions."],
  ["interview", "Interview", "Focus on the questions asked and the candidate's answers and evidence; do not rate the person."],
  ["research", "User research", "Focus on what participants said and did: needs, pain points, quotes and insights."],
  ["one_to_one", "One-to-one", "Focus on feedback, goals, concerns, support asked for and agreed next steps."],
  ["custom", "Custom", ""],
].map(([id, name, focus]) => ({ id, name, focus }));

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const MODELS_BYTES = MODELS.reduce((n, m) => n + m.sizeBytes, 0);
const RECORDINGS_BYTES = 684 * MB;
const DATABASE_BYTES = 23 * MB;
const DATA_DIR = "/Users/maya/Library/Application Support/org.wisp.desktop";

const SETTINGS: Record<string, unknown> = {
  "app.onboarded": true,
  "app.lastSeenVersion": APP_VERSION,
  "spaces.current": "all",
  "memory.suggest": true,
  "ai.template": "general",
  "audio.keepAfterTranscript": true,
  "audio.reduceNoise": true,
  "audio.followCallMute": true,
  "audio.floatingWidget": true,
};

const IDLE = { active: false, meetingId: null, paused: false, micMuted: false, mutedInApp: null, muteNote: null, recordedMs: 0, deviceName: null, deviceError: null, systemDeviceName: null, systemNote: null };
/** For the floating widget, which only shows while a recording runs. */
const RECORDING = { ...IDLE, active: true, meetingId: "m-live", recordedMs: 754_000, deviceName: "Built-in microphone", systemDeviceName: "Call audio" };
const UPDATES = { current: APP_VERSION, stage: "upToDate", version: null, notes: null, progress: null, error: null, lastCheck: minutesAgo(95), checkDaily: true, autoInstall: false, supported: true };
const CLOUD = {
  settings: { enabled: false, providers: [], routes: { summary: "local", translate: "local", ask: "local", memory: "local" }, redact: { emails: true, phones: true, names: false } },
  keys: [],
};
const MCP = { settings: { enabled: false, scope: "shared", write: false }, command: "wisp", args: ["--mcp"], shared: [] };
const APP_LOCK = { enabled: false, locked: false, available: true, method: "Touch ID or your Mac password" };
const DETECTION_IDLE = { policy: "ask", state: "watching", app: null, note: null, event: null };
/** The "Record this call?" prompt: a call that just started, named after the calendar event. */
const DETECTION_ASKING = { policy: "ask", state: "asking", app: { key: "call", name: "Video", browser: false }, note: null, event: "Design review" };

type Args = Record<string, unknown>;
/** Search results for one word: where it is written, and one line found by meaning alone. */
function searchFor(text: string) {
  const word = text.trim().toLowerCase();
  if (!word) return { hits: [], semantic: true, pending: 0 };
  const hit = (kind: string, m: Meeting, refId: string, startMs: number | null, snippet: string, meaning = false) => {
    const highlights: [number, number][] = [];
    for (let at = snippet.toLowerCase().indexOf(word); at !== -1; at = snippet.toLowerCase().indexOf(word, at + word.length)) highlights.push([at, at + word.length]);
    return { kind, meetingId: m.id, meetingTitle: m.title, startedAt: m.startedAt, refId, startMs, snippet, highlights, matched: highlights.length ? (meaning ? "both" : "words") : "meaning" };
  };
  const all = [
    hit("title", LAUNCH, LAUNCH.id, null, LAUNCH.title),
    hit("decision", LAUNCH, "d-1", 27_000, "Launch moves to the 14th", true),
    ...LINES.filter(([, , , said]) => said.toLowerCase().includes(word)).slice(1, 3).map(([id, second, , said]) => hit("line", LAUNCH, id, second * 1000, said)),
    hit("action", LAUNCH, "a-checklist", 56_000, "Share the launch checklist"),
    hit("line", PRICING, "p-14", 754_000, "Let's keep three tiers until we go live."),
    hit("summary", WEEKLY, WEEKLY.id, null, "The roadmap slide needs the new launch date before Monday's review."),
  ];
  return { hits: all.filter((h) => h.matched !== "words" || h.highlights.length), semantic: true, pending: 0 };
}

const COMMANDS: Record<string, (args: Args) => unknown> = {
  // startup
  lock_status: () => null,
  app_lock_status: () => APP_LOCK,
  get_settings: () => SETTINGS,
  set_setting: ({ key, value }) => void (SETTINGS[key as string] = value),
  get_profile: () => ({ name: ME, role: "Product lead", team: "Product", email: "", avatar: null, asked: true }),
  shortcut_info: () => ({ label: "⌘ ⇧ R", registered: true }),
  recording_status: () => (SHOT === "widget" ? RECORDING : IDLE),
  update_status: () => UPDATES,
  update_check: () => UPDATES,
  system_info: () => ({
    os: "macOS",
    osVersion: "15.5",
    arch: "aarch64",
    cpu: "10-core processor",
    cpuCores: 10,
    totalMemoryBytes: 16 * GB,
    dataDir: DATA_DIR,
    freeDiskBytes: 212 * GB,
    appVersion: APP_VERSION,
  }),
  encryption_status: () => ({ database: true, recordingsSealed: MEETINGS.length * 2, recordingsPlain: 0, keyStore: "keychain" }),
  third_party_notices: () => "",
  get_launch_at_login: () => true,

  // meetings
  list_meetings: ({ query }) => {
    const q = (query ?? {}) as { search?: string; favoritesOnly?: boolean; includeArchived?: boolean };
    const words = (q.search ?? "").trim().toLowerCase();
    return MEETINGS.filter((m) => (!words || m.title.toLowerCase().includes(words)) && (!q.favoritesOnly || m.favorite) && (q.includeArchived || !m.archived));
  },
  list_spaces: () => SPACES,
  get_meeting: ({ id }) => {
    const m = MEETINGS.find((x) => x.id === id);
    if (!m) throw "not found";
    return detail(m);
  },
  get_intelligence: ({ meetingId }) => (meetingId === LAUNCH.id ? INTELLIGENCE : { summary: null, decisions: [], job: null, waiting: null, translation: null }),
  live_notes: () => null,
  ai_info: () => ({ engineAvailable: true, gpu: "Metal", onBattery: false, cpuThreads: 8, templates: TEMPLATES, contextTokens: 8192, planError: null, liveNotesDefault: false }),
  list_models: () => MODELS,
  export_info: ({ meetingId }) => ({
    hasTranscript: meetingId === LAUNCH.id,
    hasSummary: meetingId === LAUNCH.id,
    hasActions: ACTIONS.some((a) => a.meetingId === meetingId),
    hasNotes: false,
    hasAudio: true,
    audioTracks: 2,
    translationLanguage: meetingId === LAUNCH.id ? "English" : null,
    hasIntelTranslation: false,
    baseName: "Launch plan sync",
  }),
  calendar_attendee_hints: () => [],
  summary_versions: ({ meetingId }) =>
    meetingId === LAUNCH.id
      ? [
          { id: INTELLIGENCE.summary.id, createdAt: INTELLIGENCE.summary.createdAt, provider: "local", modelId: "qwen3-4b-q4", template: "general", edited: false, restoredFrom: null, current: true },
          { id: "sum-old", createdAt: "2026-12-16T10:50:00.000Z", provider: "local", modelId: "qwen3-4b-q4", template: "standup", edited: true, restoredFrom: null, current: false },
        ]
      : [],
  summary_version: ({ id }) =>
    id === "sum-old"
      ? { ...INTELLIGENCE.summary, id: "sum-old", payload: { ...INTELLIGENCE.summary.payload, edited: true, document: "## What each person said\n- Maya: wants the launch locked today\n- Priya: needs one more week for onboarding\n## Next\n- Arjun finishes the pricing page by Friday" } }
      : INTELLIGENCE.summary,
  restore_summary: () => null,
  meeting_people: ({ meetingId }) =>
    meetingId === LAUNCH.id
      ? {
          eventTitle: "Launch plan sync",
          agenda: "1. Lock the launch date\n2. Press briefing\n3. Pricing page status",
          people: [
            { name: ME, email: null, speakerId: "sp-1", lines: 6, inCall: false, invited: true, organizer: true, isYou: true },
            { name: "Priya", email: "priya@example.com", speakerId: "sp-2", lines: 4, inCall: true, invited: true, organizer: false, isYou: false },
            { name: "Arjun", email: "arjun@example.com", speakerId: "sp-3", lines: 2, inCall: true, invited: true, organizer: false, isYou: false },
            { name: "Lena Brooks", email: "lena@example.com", speakerId: null, lines: 0, inCall: false, invited: true, organizer: false, isYou: false },
          ],
        }
      : { eventTitle: null, agenda: null, people: [] },
  remembered_voices: () => [],

  // to-dos
  list_actions: ({ meetingId }) => (meetingId ? ACTIONS.filter((a) => a.meetingId === meetingId) : ACTIONS),

  // search, Ask Wisp AI, memory, preparation
  search_status: () => ({ model: SEARCH_MODEL, indexedMeetings: MEETINGS.length, passages: 214, pending: 0 }),
  search: ({ query }) => searchFor(String((query as { text?: string } | undefined)?.text ?? "")),
  ask: () => ASK_RESULT,
  memory_overview: () => ({ entries: MEMORY, decisions: DECISION_REFS, commitments: ACTIONS.filter((a) => a.status !== "completed" && a.status !== "cancelled"), suggest: true }),
  known_people: () => ["Priya", "Arjun"],
  prepare_brief: () => PREP,

  // calendars
  calendar_status: () => CALENDAR,
  calendar_upcoming: () => UPCOMING,
  calendar_sync: () => CALENDAR,

  // cloud AI (off), MCP (off)
  cloud_settings: () => CLOUD,
  mcp_info: () => MCP,
  chatgpt_status: () => ({ signedIn: false, email: null, welcomed: true, usageUrl: "" }),

  // storage
  data_location: () => ({
    path: DATA_DIR,
    defaultPath: DATA_DIR,
    isDefault: true,
    usedBytes: MODELS_BYTES + RECORDINGS_BYTES + DATABASE_BYTES,
    recordingsBytes: RECORDINGS_BYTES,
    modelsBytes: MODELS_BYTES,
    databaseBytes: DATABASE_BYTES,
    freeBytes: 212 * GB,
    lastError: null,
    justMoved: false,
    justImported: false,
    importError: null,
  }),
  backup_overview: () => ({ meetings: MEETINGS.length, dataBytes: RECORDINGS_BYTES + DATABASE_BYTES, modelBytes: MODELS_BYTES }),

  // recording and call detection
  list_input_devices: () => [{ id: "built-in", name: "Built-in microphone", isDefault: true, isVirtual: false }],
  system_audio_support: () => ({ supported: true, deviceName: "Call audio", reason: null }),
  call_mute_access: () => ({ supported: true, allowed: true }),
  detection_status: () => (SHOT === "detect" ? DETECTION_ASKING : DETECTION_IDLE),
  detection_apps: () => [],
  call_app_icons: () => ({}),

  // Tauri's own
  "plugin:app|version": () => APP_VERSION,
  "plugin:app|name": () => "Wisp",
};

/** Commands a screen asked for that have no sample answer; see them with `?shot=…&debug`. */
const unknown = new Set<string>();
mockWindows(SHOT === "widget" ? "widget" : SHOT === "detect" ? "detect" : "main");
mockIPC(
  (cmd, args) => {
    const answer = COMMANDS[cmd];
    if (answer) return answer((args ?? {}) as Args);
    if (!unknown.has(cmd)) {
      unknown.add(cmd);
      console.warn(`[site-shots] no sample answer for "${cmd}"`, JSON.stringify(args ?? {}));
    }
    return null;
  },
  { shouldMockEvents: true },
);

// Recordings are encrypted files the backend decrypts; here every recording is silence of the right length.
let silence: string | null = null;
function silentWav(seconds: number): string {
  const rate = 4000;
  const n = Math.round(seconds * rate);
  const buf = new ArrayBuffer(44 + n);
  const v = new DataView(buf);
  const text = (o: number, s: string) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)));
  text(0, "RIFF");
  v.setUint32(4, 36 + n, true);
  text(8, "WAVE");
  text(12, "fmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true); // PCM
  v.setUint16(22, 1, true); // mono
  v.setUint32(24, rate, true);
  v.setUint32(28, rate, true);
  v.setUint16(32, 1, true);
  v.setUint16(34, 8, true);
  text(36, "data");
  v.setUint32(40, n, true);
  new Uint8Array(buf, 44).fill(128);
  return URL.createObjectURL(new Blob([buf], { type: "audio/wav" }));
}
const internals = (window as unknown as { __TAURI_INTERNALS__: Record<string, unknown> }).__TAURI_INTERNALS__;
internals.convertFileSrc = () => (silence ??= silentWav(LAUNCH.durationMs / 1000));

const emit = (name: string, payload: unknown) => (internals.invoke as (cmd: string, args: unknown) => Promise<unknown>)("plugin:event|emit", { event: name, payload });

// ---- put the app on the wanted screen ----------------------------------------------
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function until<T>(find: () => T | null | undefined | false, what: string, ms = 6000): Promise<T> {
  const end = RealDate.now() + ms;
  for (let i = 0; i < 400; i++) {
    const found = find();
    if (found) return found;
    if (RealDate.now() > end) break;
    await sleep(25);
  }
  throw new Error(`never saw ${what}`);
}
const byText = (text: string, selector = "button") =>
  [...document.querySelectorAll<HTMLElement>(selector)].find((el) => (el.textContent ?? "").replace(/\s+/g, " ").trim() === text);
const withText = (text: string, selector = "*") => [...document.querySelectorAll<HTMLElement>(selector)].some((el) => el.childElementCount === 0 && (el.textContent ?? "").includes(text));
/** Sets a controlled input or select the way typing or picking would. */
function setValue(el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement, value: string) {
  const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value);
  el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
}

async function drive() {
  if (SHOT === "widget") {
    // The bars follow the sound level.
    await until(() => document.querySelector('[role="button"]'), "the widget");
    await emit("recording://level", { meetingId: "m-live", rms: 0.12, peak: 0.3, recordedMs: RECORDING.recordedMs, paused: false, droppedChunks: 0, xruns: 0, reconnects: 0, reconnecting: false, system: null });
    return;
  }
  if (SHOT === "detect") {
    await until(() => byText("Record"), "the prompt");
    return;
  }

  const { useApp } = await import("../../src/stores/app.ts");
  await until(() => document.querySelector('nav[aria-label="Main"]'), "the main window");
  await until(() => useApp.getState().meetings.length > 0, "the meetings");
  const go = useApp.getState().navigate;

  switch (SHOT) {
    case "home":
      await until(() => withText("Design review"), "the calendar");
      break;
    case "meetings":
      go({ name: "meetings" });
      await until(() => withText("1:1 with Arjun"), "the list");
      break;
    case "summary":
      go({ name: "meetings", meetingId: LAUNCH.id, tab: "summary" });
      await until(() => document.querySelector(".wisp-editor .ce-block"), "the summary");
      break;
    case "summary-sources":
      // The same summary with the links to what was said.
      go({ name: "meetings", meetingId: LAUNCH.id, tab: "summary" });
      (await until(() => byText("Show the original with links to what was said"), "the summary")).click();
      await until(() => withText("Topics", "h3"), "the linked summary");
      break;
    case "transcript":
      go({ name: "meetings", meetingId: LAUNCH.id, tab: "transcript" });
      // Original and translation together.
      (await until(() => byText("Both", '[role="radio"]'), "the transcript")).click();
      await until(() => withText("We need one more week"), "the translation");
      break;
    case "redo":
      // The meeting types a summary can be written as.
      go({ name: "meetings", meetingId: LAUNCH.id, tab: "summary" });
      await until(() => document.querySelector(".wisp-editor .ce-block"), "the summary");
      (await until(() => document.querySelector<HTMLElement>('button[aria-label="More"]'), "the menu button")).click();
      (await until(() => byText("Redo summary…", '[role="menuitem"]'), "the menu")).click();
      await until(() => document.querySelector('[aria-labelledby="redo-title"]'), "the dialog");
      break;
    case "notes":
      go({ name: "meetings", meetingId: LAUNCH.id, tab: "notes" });
      await until(() => withText("Design wants one more week"), "the notes");
      break;
    case "meeting-actions":
      go({ name: "meetings", meetingId: LAUNCH.id, tab: "actions" });
      await until(() => withText("4 to-dos"), "the to-dos");
      break;
    case "actions":
      go({ name: "actions" });
      // Finished to-dos too.
      setValue(await until(() => document.querySelector<HTMLSelectElement>('select[aria-label="Status"]'), "the filters"), "all");
      await until(() => document.querySelectorAll('input[aria-label="To-do"]').length === ACTIONS.length, "every to-do");
      break;
    case "ask":
      go({ name: "ask", q: "When is the launch now?" });
      (await until(() => byText("2 sources"), "the answer")).click();
      await until(() => withText("That works for me"), "the sources");
      break;
    case "prepare":
      go({ name: "prepare", subject: PREP.subject });
      await until(() => withText("Overview by Wisp AI"), "the brief");
      break;
    case "memory":
      go({ name: "memory" });
      await until(() => withText("Lakeside Clinics"), "the memory");
      break;
    case "storage": {
      go({ name: "settings", section: "storage" });
      const heading = await until(() => byText("Move to a new computer", "h2"), "Storage");
      await sleep(50);
      const scroller = document.getElementById("settings-scroll")!;
      scroller.scrollTop = heading.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop - Number(params.get("above") ?? 250);
      break;
    }
    // ---- extras: not on the required list, handy for the feature tour ----
    case "export":
      go({ name: "meetings", meetingId: LAUNCH.id, tab: "summary" });
      await until(() => document.querySelector(".wisp-editor .ce-block"), "the summary");
      (await until(() => byText("Export", "button"), "the Export button")).click();
      await until(() => document.querySelector('[aria-labelledby="export-title"]'), "the export dialog");
      break;
    case "import":
      (await until(() => byText("Upload", "button"), "the Upload button")).click();
      await until(() => withText("Import a transcript"), "the import dialog");
      break;
    case "search":
      go({ name: "search", q: params.get("q") ?? "launch" });
      await until(() => withText("Launch plan sync"), "the results");
      break;
    case "calendars":
    case "privacy":
    case "models": {
      const section = SHOT === "calendars" ? "tools" : SHOT;
      go({ name: "settings", section });
      await until(() => document.querySelector("#settings-scroll h1, #settings-scroll h2"), "the settings page");
      await sleep(300);
      break;
    }
    default: {
      // Any other page by name, e.g. ?shot=settings&section=privacy
      const section = params.get("section");
      go(section ? { name: "settings", section } : { name: SHOT });
    }
  }
  // Nothing should look half-clicked.
  if (!params.has("focus")) (document.activeElement as HTMLElement | null)?.blur?.();
}

// shoot.mjs waits for data-shot on <html>, and reports anything but "ready".
drive()
  .then(
    () => sleep(150).then(() => (unknown.size ? `unanswered: ${[...unknown].join(", ")}` : "ready")),
    (e) => `failed: ${e instanceof Error ? e.message : String(e)}`,
  )
  .then((state) => {
    document.documentElement.dataset.shot = state;
    console.info(`[site-shots] ${SHOT} ${state}`);
  });
