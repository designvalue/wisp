import { useMemo } from "react";
import { create } from "zustand";
import { errorMessage, ipc } from "../services/ipc";
import type { Theme } from "../lib/theme";
import type { LevelEvent, Meeting, RecordingStatus, ShortcutInfo, Space, UserProfile } from "../types";
import { clampSidebar, SIDEBAR_DEFAULT } from "../lib/sidebar";
import { ALL_SPACES, CURRENT_SPACE_KEY, inSpace, validCurrent } from "../lib/spaces";

export type Route =
  | { name: "home" }
  | { name: "meetings"; meetingId?: string; tab?: "summary" | "notes" | "transcript" | "actions"; lineId?: string }
  | { name: "search"; q?: string }
  | { name: "ask"; q?: string }
  | { name: "memory" }
  | { name: "prepare"; subject?: string; meetingId?: string }
  | { name: "actions" }
  | { name: "settings"; section?: SettingsSection }
  | { name: "releases" }
  | { name: "licenses" };

export type { Theme };

/** The pages of Settings (each has its own entry in the settings sidebar). */
export type SettingsSection =
  | "general"
  | "profile"
  | "calendars"
  | "recording"
  | "transcription"
  | "ai"
  | "models"
  | "tools"
  // Older names, kept so existing links still land on the right page.
  | "cloud"
  | "mcp"
  | "privacy"
  | "storage"
  | "updates"
  | "about";

/** Routes shown inside the Settings layout. */
export function inSettings(r: Route): boolean {
  return r.name === "settings" || r.name === "releases" || r.name === "licenses";
}


interface Toast {
  id: number;
  kind: "error" | "info";
  message: string;
}

interface AppStore {
  route: Route;
  navigate: (route: Route) => void;
  /** Where Settings' back button goes: the page open before Settings. */
  returnTo: Route;

  meetings: Meeting[];
  refreshMeetings: () => Promise<void>;

  /** Spaces (groups of meetings) and the one picked in the sidebar ("all" shows every one). */
  spaces: Space[];
  currentSpace: string;
  setCurrentSpace: (id: string) => void;

  recording: RecordingStatus;
  /** Microphone level, 0–1 RMS. */
  level: number;
  /** Call (system) audio level, or null when it is not captured. */
  systemLevel: number | null;
  /** The microphone stream dropped and Wisp is reopening it. */
  reconnecting: boolean;
  setRecording: (s: RecordingStatus) => void;
  setLevels: (e: LevelEvent) => void;

  /** Bumped when live transcript lines arrive for the recording meeting. */
  liveTick: number;
  bumpLive: () => void;

  /** First-run setup state: null while loading. */
  onboarded: boolean | null;
  setOnboarded: (v: boolean) => void;
  startRecording: (title?: string) => Promise<void>;
  stopRecording: () => Promise<void>;
  togglePause: () => Promise<void>;
  toggleMicMuted: () => Promise<void>;
  cancelRecording: () => Promise<void>;

  appVersion: string | null;
  setAppVersion: (v: string) => void;

  shortcut: ShortcutInfo | null;
  loadShortcut: () => Promise<void>;

  theme: Theme;
  setTheme: (t: Theme) => void;

  /** The sidebar is shown (hide it with the button beside the window controls). */
  sidebarOpen: boolean;
  toggleSidebar: () => void;
  /** Sidebar width in px, set by dragging its edge; kept between launches. */
  sidebarWidth: number;
  setSidebarWidth: (px: number, save?: boolean) => void;

  /** Your profile; null while loading. */
  profile: UserProfile | null;
  loadProfile: () => Promise<void>;
  saveProfile: (p: UserProfile) => Promise<boolean>;

  toasts: Toast[];
  toast: (message: string, kind?: Toast["kind"]) => void;
  dismissToast: (id: number) => void;
}

const IDLE: RecordingStatus = {
  active: false,
  meetingId: null,
  paused: false,
  micMuted: false,
  mutedInApp: null,
  muteNote: null,
  recordedMs: 0,
  deviceName: null,
  deviceError: null,
  systemDeviceName: null,
  systemNote: null,
};

let toastSeq = 0;

export const useApp = create<AppStore>((set, get) => ({
  route: { name: "home" },
  navigate: (route) =>
    set((s) => (inSettings(route) && !inSettings(s.route) ? { route, returnTo: s.route } : { route })),
  returnTo: { name: "home" },

  meetings: [],
  refreshMeetings: async () => {
    try {
      const first = get().spaces.length === 0;
      const [meetings, spaces, settings] = await Promise.all([ipc.listMeetings(), ipc.listSpaces(), first ? ipc.getSettings() : null]);
      const wanted = settings ? (settings[CURRENT_SPACE_KEY] as string | undefined) : get().currentSpace;
      set({ meetings, spaces, currentSpace: validCurrent(wanted, spaces) });
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },

  spaces: [],
  currentSpace: ALL_SPACES,
  setCurrentSpace: (id) => {
    set({ currentSpace: id });
    ipc.setSetting(CURRENT_SPACE_KEY, id).catch((e) => get().toast(errorMessage(e)));
  },

  recording: IDLE,
  level: 0,
  systemLevel: null,
  reconnecting: false,
  setRecording: (recording) =>
    set(
      recording.active
        ? { recording }
        : { recording, level: 0, systemLevel: null, reconnecting: false },
    ),
  setLevels: (e) =>
    set((s) => ({
      level: e.rms,
      systemLevel: e.system ? e.system.rms : null,
      reconnecting: e.reconnecting,
      recording: { ...s.recording, recordedMs: e.recordedMs },
    })),

  liveTick: 0,
  bumpLive: () => set((s) => ({ liveTick: s.liveTick + 1 })),

  onboarded: null,
  setOnboarded: (onboarded) => set({ onboarded }),

  startRecording: async (title) => {
    try {
      const meeting = await ipc.startRecording(title);
      set({ route: { name: "meetings", meetingId: meeting.id } });
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },
  stopRecording: async () => {
    try {
      const meeting = await ipc.stopRecording();
      get().toast(`Saved “${meeting.title}”`, "info");
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },
  toggleMicMuted: async () => {
    try {
      set({ recording: await ipc.setMicMuted(!get().recording.micMuted) });
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },
  togglePause: async () => {
    try {
      const s = get().recording.paused ? await ipc.resumeRecording() : await ipc.pauseRecording();
      set({ recording: s });
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },
  cancelRecording: async () => {
    try {
      await ipc.cancelRecording();
      set({ route: { name: "home" } });
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },

  appVersion: null,
  setAppVersion: (appVersion) => set({ appVersion }),

  profile: null,
  loadProfile: async () => {
    try {
      set({ profile: await ipc.getProfile() });
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },
  saveProfile: async (p) => {
    try {
      set({ profile: await ipc.saveProfile(p) });
      return true;
    } catch (e) {
      get().toast(errorMessage(e));
      return false;
    }
  },

  shortcut: null,
  loadShortcut: async () => {
    try {
      set({ shortcut: await ipc.shortcutInfo() });
    } catch (e) {
      get().toast(errorMessage(e));
    }
  },

  sidebarOpen: localStorage.getItem("wisp.sidebar") !== "hidden",
  toggleSidebar: () => {
    const open = !get().sidebarOpen;
    localStorage.setItem("wisp.sidebar", open ? "shown" : "hidden");
    set({ sidebarOpen: open });
  },
  sidebarWidth: clampSidebar(Number(localStorage.getItem("wisp.sidebarWidth")) || SIDEBAR_DEFAULT),
  setSidebarWidth: (px, save = false) => {
    const w = clampSidebar(px);
    if (save) localStorage.setItem("wisp.sidebarWidth", String(w));
    set({ sidebarWidth: w });
  },
  theme: (localStorage.getItem("wisp.theme") as Theme | null) ?? "system",
  setTheme: (theme) => {
    localStorage.setItem("wisp.theme", theme);
    set({ theme });
  },

  toasts: [],
  toast: (message, kind = "error") => {
    const id = ++toastSeq;
    set((s) => ({ toasts: [...s.toasts, { id, kind, message }] }));
    setTimeout(() => get().dismissToast(id), kind === "error" ? 7000 : 3500);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));

/** Meetings in the space picked in the sidebar. */
export function useSpaceMeetings(): Meeting[] {
  const meetings = useApp((s) => s.meetings);
  const current = useApp((s) => s.currentSpace);
  return useMemo(() => (current === ALL_SPACES ? meetings : meetings.filter((m) => inSpace(m, current))), [meetings, current]);
}
