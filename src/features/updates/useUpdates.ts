import { create } from "zustand";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { UpdateStatus } from "../../types";

interface UpdatesStore {
  status: UpdateStatus | null;
  /** The version the user said "Later" to; its bar stays hidden until the next one. */
  later: string | null;
  start: () => void;
  check: () => Promise<void>;
  install: () => Promise<void>;
  setOptions: (o: { checkDaily?: boolean; autoInstall?: boolean }) => Promise<void>;
  dismiss: () => void;
}

const LATER_KEY = "wisp.update.later";
let started = false;

export const useUpdates = create<UpdatesStore>((set, get) => ({
  status: null,
  later: typeof localStorage === "undefined" ? null : localStorage.getItem(LATER_KEY),
  start: () => {
    if (started) return;
    started = true;
    ipc.updateStatus().then((status) => set({ status })).catch(() => {});
    events.onUpdateStatus((status) => set({ status }));
  },
  check: async () => {
    try {
      set({ status: await ipc.updateCheck() });
    } catch (e) {
      useApp.getState().toast(errorMessage(e));
    }
  },
  install: async () => {
    try {
      await ipc.updateInstall();
    } catch (e) {
      useApp.getState().toast(errorMessage(e));
    }
  },
  setOptions: async (o) => {
    try {
      set({ status: await ipc.updateSetOptions(o) });
    } catch (e) {
      useApp.getState().toast(errorMessage(e));
    }
  },
  dismiss: () => {
    const v = get().status?.version ?? null;
    if (v) localStorage.setItem(LATER_KEY, v);
    set({ later: v });
  },
}));
