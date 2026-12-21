import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { LockedScreen } from "./features/vault/LockedScreen";
import { SignInScreen } from "./features/signin/SignInScreen";
import { ipc } from "./services/ipc";
import { DetectPrompt } from "./features/detection/DetectPrompt";
import { RecordingWidget } from "./features/recording/RecordingWidget";
import type { AppLockStatus, LockStatus } from "./types";
import { SIGNED_OUT_EVENT } from "./lib/signout";
import "./styles.css";

/** Small windows load the same bundle: "detect" shows only the "Record this call?" prompt, "widget" the floating recording widget. */
function windowLabel() {
  try {
    return getCurrentWindow().label;
  } catch {
    return "main"; // browser preview without Tauri
  }
}

/**
 * The main window: the app; the locked screen when the data can't be opened;
 * or the sign-in screen when Wisp asks for the system password.
 */
function Main() {
  const [lock, setLock] = useState<LockStatus | null | undefined>(undefined);
  const [signIn, setSignIn] = useState<AppLockStatus | null | undefined>(undefined);
  const [signedOut, setSignedOut] = useState(false);
  useEffect(() => {
    const on = (e: Event) => {
      setSignedOut(true);
      setSignIn((e as CustomEvent<AppLockStatus>).detail);
    };
    window.addEventListener(SIGNED_OUT_EVENT, on);
    return () => window.removeEventListener(SIGNED_OUT_EVENT, on);
  }, []);
  useEffect(() => {
    ipc
      .lockStatus()
      .then(async (l) => {
        setLock(l);
        if (!l) setSignIn(await ipc.appLockStatus().catch(() => null));
      })
      .catch(() => setLock(null));
  }, []);
  // Startup may be waiting for the keychain prompt.
  if (lock === undefined || (lock === null && signIn === undefined))
    return <div className="flex h-screen items-center justify-center bg-canvas text-[13px] text-ink-3">Opening your meetings…</div>;
  if (lock) return <LockedScreen status={lock} />;
  if (signIn?.locked)
    return (
      <SignInScreen
        key={signedOut ? "out" : "start"}
        status={signIn}
        askNow={!signedOut}
        onUnlocked={() => (setSignedOut(false), setSignIn({ ...signIn, locked: false }))}
      />
    );
  return <App />;
}

/** A startup failure shows its message instead of an empty window. */
function showFatal(message: string) {
  const root = document.getElementById("root");
  if (!root || root.childElementCount > 0) return;
  root.innerText = `Wisp couldn’t start its window: ${message}`;
  root.setAttribute("style", "padding:24px;font:13px system-ui;color:#c44");
}
window.addEventListener("error", (e) => showFatal(String(e.message)));
window.addEventListener("unhandledrejection", (e) => showFatal(String(e.reason)));

createRoot(document.getElementById("root")!).render(<StrictMode>{windowLabel() === "detect" ? <DetectPrompt /> : windowLabel() === "widget" ? <RecordingWidget /> : <Main />}</StrictMode>);
