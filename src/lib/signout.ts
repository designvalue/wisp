import { ipc } from "../services/ipc";

/** Sent after `app_sign_out`; the main window then shows the sign-in screen. */
export const SIGNED_OUT_EVENT = "wisp:signed-out";

/** Signs out of Wisp (sign-in must be on). Recording keeps working from the menu bar. */
export async function signOut(): Promise<void> {
  const status = await ipc.appSignOut();
  window.dispatchEvent(new CustomEvent(SIGNED_OUT_EVENT, { detail: status }));
}
