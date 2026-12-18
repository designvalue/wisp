import { useEffect, useState } from "react";
import { ipc } from "../../services/ipc";
import type { CloudTask, CloudView } from "../../types";

export const PROVIDER_NAMES: Record<string, string> = {
  anthropic: "Claude",
  openai: "OpenAI",
  gemini: "Gemini",
  compatible: "Compatible server",
  chatgpt: "ChatGPT plan",
  manual: "another AI tool (pasted)",
  mcp: "an AI app (MCP)",
};

/** Cloud settings for the "Run with" choices; null until loaded or when off. */
export function useCloud() {
  const [view, setView] = useState<CloudView | null>(null);
  useEffect(() => {
    ipc.cloudSettings().then(setView).catch(() => setView(null));
  }, []);
  const s = view?.settings;
  const usable =
    s?.enabled ?
      s.providers.filter((p) => view!.keys.includes(p.id) || (p.kind === "compatible" && p.baseUrl.trim()))
    : [];
  /** The provider id a task goes to by default, or "local". */
  const route = (task: CloudTask) => (s?.enabled ? s.routes[task] : "local");
  return { enabled: !!s?.enabled, usable, route };
}
