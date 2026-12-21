import { getVersion } from "@tauri-apps/api/app";
import { FilePen, FileUp, X } from "lucide-react";
import { useEffect, useState } from "react";
import { Sidebar, WindowTools } from "../components/Sidebar";
import { ActionsPage } from "../features/actions/ActionsPage";
import { HomePage } from "../features/home/HomePage";
import { MeetingsPage } from "../features/meetings/MeetingsPage";
import { ImportDialog } from "../features/meetings/ImportDialog";
import { Onboarding, ONBOARDED_KEY } from "../features/onboarding/Onboarding";
import { UpdateBar } from "../features/updates/UpdateBar";
import { RecordingBar } from "../features/recording/RecordingBar";
import { RELEASES, ReleaseNotesPage, WhatsNewDialog } from "../features/releases/ReleaseNotes";
import { LicensesPage } from "../features/settings/LicensesPage";
import { AskPage } from "../features/ask/AskPage";
import { ApprovalDialog } from "../features/cloud/ApprovalDialog";
import { MemoryPage } from "../features/memory/MemoryPage";
import { PreparePage } from "../features/prepare/PreparePage";
import { SearchPage } from "../features/search/SearchPage";
import { SettingsPage } from "../features/settings/SettingsPage";
import { SettingsSidebar, SettingsTopBar } from "../features/settings/SettingsLayout";
import { releasesSince, type Release } from "../lib/changelog";
import { errorMessage, events, ipc } from "../services/ipc";
import { inSettings, useApp } from "../stores/app";
import { useThemeClass } from "./theme";

function useBackendEvents() {
  const { refreshMeetings, loadShortcut, loadProfile, setRecording, setLevels, navigate, toast, bumpLive, setOnboarded } =
    useApp.getState();
  useEffect(() => {
    refreshMeetings();
    loadShortcut();
    loadProfile();
    ipc.recordingStatus().then(setRecording).catch((e) => toast(errorMessage(e)));
    // Right after a restart that restored a backup (Settings → Storage).
    ipc
      .dataLocation()
      .then((l) => {
        if (l.justImported) toast("Your backup was imported. Welcome to your meetings on this computer.", "info");
        if (l.importError) toast(`The backup wasn’t imported: ${l.importError}`);
      })
      .catch(() => {});
    ipc
      .getSettings()
      .then((s) => setOnboarded(s[ONBOARDED_KEY] === true))
      .catch(() => setOnboarded(true));
    const subs = [
      events.onMeetingsChanged(refreshMeetings),
      events.onRecordingState(setRecording),
      events.onRecordingLevel(setLevels),
      events.onLiveTranscript(bumpLive),
      events.onStorage((e) => toast(e.message, e.level === "critical" ? "error" : "info")),
      events.onNavigate((r) => (r === "settings" ? navigate({ name: "settings" }) : undefined)),
      events.onError((m) => toast(m)),
      events.onTranscriptionDone((d) => {
        const title = useApp.getState().meetings.find((m) => m.id === d.meetingId)?.title ?? "your meeting";
        const [done, verb] =
          d.job.kind === "summarize" ? ["Summary ready", "summarize"] : d.job.kind === "translate" ? ["Translation ready", "translate"] : ["Transcript ready", "transcribe"];
        if (d.job.status === "succeeded") toast(`${done} for “${title}”`, "info");
        else if (d.job.status === "failed") toast(`Couldn’t ${verb} “${title}”: ${d.job.error ?? "unknown error"}`);
      }),
    ];
    return () => subs.forEach((p) => p.then((un) => un()));
  }, [refreshMeetings, loadShortcut, loadProfile, setRecording, setLevels, navigate, toast, bumpLive, setOnboarded]);
}

const LAST_SEEN_VERSION = "app.lastSeenVersion";

/**
 * After an update, show the release notes the user has not seen yet. On a
 * fresh install there is nothing to compare against, so we only remember the
 * version (release notes stay available in Settings).
 */
function useWhatsNew(): [Release[], () => void] {
  const setAppVersion = useApp((s) => s.setAppVersion);
  const [pending, setPending] = useState<Release[]>([]);
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => {
    (async () => {
      try {
        const current = await getVersion();
        setAppVersion(current);
        setVersion(current);
        const lastSeen = (await ipc.getSettings())[LAST_SEEN_VERSION];
        if (typeof lastSeen !== "string") {
          await ipc.setSetting(LAST_SEEN_VERSION, current);
        } else if (lastSeen !== current) {
          const fresh = releasesSince(RELEASES, lastSeen, current);
          if (fresh.length) setPending(fresh);
          else await ipc.setSetting(LAST_SEEN_VERSION, current);
        }
      } catch {
        // Release notes are a nicety; never block the app on them.
      }
    })();
  }, [setAppVersion]);

  const dismiss = () => {
    setPending([]);
    if (version) ipc.setSetting(LAST_SEEN_VERSION, version).catch(() => {});
  };
  return [pending, dismiss];
}

/**
 * The bar above every page: the record button on the right (the recording
 * bar replaces it while recording; only on Home and the Meetings list); the sidebar and Search buttons when the
 * sidebar is hidden. Also a window drag handle.
 */
function TopBar() {
  const { recording, startRecording, sidebarOpen, shortcut, route, navigate, toast } = useApp();
  const [importing, setImporting] = useState(false);
  const start = () => startRecording();
  // A meeting with only your notes: no recording, nothing listening.
  const takeNotes = async () => {
    try {
      const id = await ipc.createNotesMeeting();
      navigate({ name: "meetings", meetingId: id, tab: "notes" });
    } catch (e) {
      toast(errorMessage(e));
    }
  };
  const quiet =
    "inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-[13px] text-ink-2 transition-colors hover:bg-sunken hover:text-ink";
  // Only where meetings live; the shortcut and the menu bar work everywhere.
  const showRecord = route.name === "home" || (route.name === "meetings" && !route.meetingId);
  return (
    <div data-tauri-drag-region className={`flex h-12 shrink-0 items-center gap-2 pr-4 ${sidebarOpen ? "pl-4" : "pl-[78px]"}`}>
      {!sidebarOpen && <WindowTools />}
      {/* A page can put its own controls here (a meeting: back, Export). */}
      <div id="topbar-start" className="flex items-center" />
      <div data-tauri-drag-region className="flex-1 self-stretch" />
      <div id="topbar-end" className="flex items-center gap-1" />
      {showRecord && (
        <>
          <button onClick={takeNotes} title="Write notes for a meeting without recording it" className={quiet}>
            <FilePen size={14} /> Notes
          </button>
          <button onClick={() => setImporting(true)} title="Bring in a transcript from Zoom, Teams, Meet or another app" className={quiet}>
            <FileUp size={14} /> Upload
          </button>
        </>
      )}
      {importing && <ImportDialog onClose={() => setImporting(false)} />}
      {showRecord && !recording.active && (
        <button
          onClick={start}
          title={shortcut?.label ? `Start recording (${shortcut.label})` : "Start recording"}
          className="inline-flex h-8 items-center gap-2 rounded-full border border-line bg-canvas pl-3 pr-3.5 text-[13px] font-medium text-ink shadow-[0_1px_0_rgb(0_0_0/0.03)] transition-colors hover:bg-panel"
        >
          <span className="relative inline-flex h-2.5 w-2.5 items-center justify-center rounded-full bg-rec-solid" aria-hidden />
          Record
        </button>
      )}
    </div>
  );
}

function Toasts() {
  const { toasts, dismissToast } = useApp();
  return (
    <div className="pointer-events-none fixed bottom-5 left-1/2 z-50 flex -translate-x-1/2 flex-col items-center gap-2">
      {toasts.map((t) => (
        <div
          key={t.id}
          role={t.kind === "error" ? "alert" : "status"}
          className="pointer-events-auto flex max-w-md items-center gap-3 rounded-xl bg-ink px-4 py-2.5 text-[13px] text-canvas shadow-lg"
        >
          {t.kind === "error" && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-rec" />}
          <span>{t.message}</span>
          <button aria-label="Dismiss" onClick={() => dismissToast(t.id)} className="opacity-60 hover:opacity-100">
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}

export function App() {
  useThemeClass();
  useBackendEvents();
  const route = useApp((s) => s.route);
  const onboarded = useApp((s) => s.onboarded);
  const [whatsNew, dismissWhatsNew] = useWhatsNew();
  const navigate = useApp((s) => s.navigate);
  const sidebarOpen = useApp((s) => s.sidebarOpen);
  const settingsOpen = inSettings(route);

  // ⌘K / Ctrl+K opens Search from anywhere.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        navigate({ name: "search" });
      }
      // ⌘, / Ctrl+, opens Settings, as in other Mac apps.
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key === ",") {
        e.preventDefault();
        navigate({ name: "settings" });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [navigate]);

  if (onboarded === false) {
    return (
      <>
        <Onboarding />
        <Toasts />
      </>
    );
  }

  return (
    <div className="flex h-full">
      {settingsOpen ? <SettingsSidebar /> : sidebarOpen && <Sidebar />}
      <main className="flex min-w-0 flex-1 flex-col">
        {settingsOpen ? <SettingsTopBar /> : <TopBar />}
        <RecordingBar />
        <UpdateBar />
        <div id={settingsOpen ? "settings-scroll" : undefined} className="min-h-0 flex-1 overflow-y-auto">
          {route.name === "home" && <HomePage />}
          {route.name === "meetings" && <MeetingsPage meetingId={route.meetingId} tab={route.tab} lineId={route.lineId} />}
          {route.name === "search" && <SearchPage initial={route.q} />}
          {route.name === "ask" && <AskPage key={route.q ?? ""} initial={route.q} />}
          {route.name === "prepare" && <PreparePage key={`${route.meetingId ?? ""}:${route.subject ?? ""}`} subject={route.subject} meetingId={route.meetingId} />}
          {route.name === "memory" && <MemoryPage />}
          {route.name === "actions" && <ActionsPage />}
          {route.name === "settings" && <SettingsPage />}
          {route.name === "releases" && <ReleaseNotesPage />}
          {route.name === "licenses" && <LicensesPage />}
        </div>
      </main>
      {whatsNew.length > 0 && <WhatsNewDialog releases={whatsNew} onClose={dismissWhatsNew} />}
      <ApprovalDialog />
      <Toasts />
    </div>
  );
}
