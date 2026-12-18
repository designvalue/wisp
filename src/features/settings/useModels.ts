import { ask } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { formatBytes } from "../../lib/format";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { ModelInfo } from "../../types";

export const ADDON_KINDS = ["vad", "segmentation", "embedding"];

/** Model list with live download progress (0–1 per model id). */
export function useModels(freeDisk: number | null) {
  const toast = useApp((s) => s.toast);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [progress, setProgress] = useState<Record<string, number>>({});

  const refresh = useCallback(() => {
    ipc.listModels().then(setModels).catch((e) => toast(errorMessage(e)));
  }, [toast]);

  useEffect(() => {
    refresh();
    const p = events.onModelProgress((e) =>
      setProgress((cur) => ({ ...cur, [e.id]: e.downloaded / Math.max(1, e.total) })),
    );
    const d = events.onModelDone((e) => {
      setProgress(({ [e.id]: _, ...rest }) => rest);
      if (e.error) toast(e.error);
      refresh();
    });
    return () => {
      p.then((f) => f());
      d.then((f) => f());
    };
  }, [refresh, toast]);

  const act = async (fn: () => Promise<void>) => {
    try {
      await fn();
    } catch (e) {
      toast(errorMessage(e));
    }
    refresh();
  };

  const download = (list: ModelInfo[]) =>
    act(async () => {
      const todo = list.filter((m) => m.state.state !== "installed" && !m.downloading);
      const need = todo.reduce((n, m) => n + m.sizeBytes, 0);
      if (freeDisk != null && freeDisk < need * 1.1) {
        throw new Error(`Not enough free disk space: this needs ${formatBytes(need)}.`);
      }
      for (const m of todo) {
        setProgress((cur) => ({ ...cur, [m.id]: m.state.state === "partial" ? m.state.downloadedBytes / m.sizeBytes : 0 }));
        await ipc.downloadModel(m.id);
      }
    });

  const cancel = (list: ModelInfo[]) => act(async () => void (await Promise.all(list.map((m) => ipc.cancelModelDownload(m.id)))));

  const remove = async (list: ModelInfo[], name: string) => {
    const size = list.reduce((n, m) => n + m.sizeBytes, 0);
    const ok = await ask(`Delete ${name} (${formatBytes(size)}) from this computer? You can download it again later.`, {
      title: "Delete model",
      kind: "warning",
      okLabel: "Delete",
    });
    if (ok) await act(async () => void (await Promise.all(list.map((m) => ipc.deleteModel(m.id)))));
  };

  const select = (m: ModelInfo) => act(() => ipc.selectModel(m.id));

  return {
    models,
    speech: models.filter((m) => m.kind === "speech"),
    llm: models.filter((m) => m.kind === "llm"),
    search: models.filter((m) => m.kind === "text-embedding"),
    addons: models.filter((m) => ADDON_KINDS.includes(m.kind)),
    progress,
    download,
    cancel,
    remove,
    select,
  };
}

/** Combined progress of a group of models, weighted by size; null when idle. */
export function groupProgress(list: ModelInfo[], progress: Record<string, number>): number | null {
  const active = list.some((m) => m.downloading || progress[m.id] !== undefined);
  if (!active) return null;
  const total = list.reduce((n, m) => n + m.sizeBytes, 0);
  const done = list.reduce((n, m) => {
    if (m.state.state === "installed" && progress[m.id] === undefined) return n + m.sizeBytes;
    return n + (progress[m.id] ?? 0) * m.sizeBytes;
  }, 0);
  return total ? done / total : 0;
}
