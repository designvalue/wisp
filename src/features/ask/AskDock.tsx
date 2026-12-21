import clsx from "clsx";
import { ArrowUp, ChevronDown, Loader2, SquarePen } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { IconButton } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import type { AskResult } from "../../types";
import { PROVIDER_NAMES, useCloud } from "../cloud/useCloud";
import { AnswerCard } from "./AskView";

interface Turn {
  question: string;
  result?: AskResult;
  error?: string;
}

const PROMPTS = ["What was decided?", "Who agreed to do what?", "What is still open?", "Give me a short recap"];

/**
 * "Ask anything" floating at the foot of a meeting. The conversation opens
 * in a panel above the bar, over the notes, and folds away again; answers
 * come only from this meeting, with links to what was said (FR-16).
 */
export function AskDock({ meetingId }: { meetingId: string }) {
  const where = useCloud().route("ask");
  const [question, setQuestion] = useState("");
  const [turns, setTurns] = useState<Turn[]>([]);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => end.current?.scrollIntoView({ block: "end", behavior: "smooth" }), [turns.length, busy, open]);

  // Click outside or Escape folds the panel away; the conversation is kept.
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", away);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", away);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);

  const ask = async (q: string) => {
    const text = q.trim();
    if (!text || busy) return;
    setOpen(true);
    setQuestion("");
    setBusy(true);
    setTurns((t) => [...t, { question: text }]);
    try {
      const result = await ipc.ask({ question: text, meetingId, from: null });
      setTurns((t) => t.map((x, i) => (i === t.length - 1 ? { ...x, result } : x)));
    } catch (e) {
      setTurns((t) => t.map((x, i) => (i === t.length - 1 ? { ...x, error: errorMessage(e) } : x)));
    } finally {
      setBusy(false);
      input.current?.focus();
    }
  };

  const whereText = where === "local" ? "on this computer" : `by ${PROVIDER_NAMES[where] ?? where}`;

  return (
    <div
      className={clsx(
        "pointer-events-none absolute inset-x-0 bottom-0 z-20 px-10 pb-3",
        open ? "bg-gradient-to-t from-canvas via-canvas/90 to-transparent pt-10" : "pt-4",
      )}
    >
      <div
        ref={box}
        className={clsx(
          // A short pill until clicked; then the full width, with the chat above.
          "pointer-events-auto mx-auto flex flex-col overflow-hidden border bg-panel transition-[max-width,box-shadow,border-radius] duration-200 ease-out",
          open ? "max-w-[880px] rounded-[22px]" : "max-w-[340px] rounded-full",
          open ? "border-line shadow-[0_18px_50px_-18px_rgb(0_0_0/0.45)]" : "border-line shadow-[0_8px_24px_-12px_rgb(0_0_0/0.25)]",
        )}
      >
        {open && (
          <>
            {turns.length > 0 && (
              <div className="flex items-center justify-between border-b border-line px-3 py-1.5">
                <span className="pl-1.5 text-[12px] text-ink-3">This meeting</span>
                <div className="flex items-center">
                  <IconButton label="New chat" onClick={() => setTurns([])} disabled={busy}>
                    <SquarePen size={15} />
                  </IconButton>
                  <IconButton label="Hide" onClick={() => setOpen(false)}>
                    <ChevronDown size={16} />
                  </IconButton>
                </div>
              </div>
            )}
            {turns.length > 0 && (
              <div className="max-h-[52vh] space-y-6 overflow-y-auto px-5 py-4">
                {turns.map((t, i) => (
                  <div key={i} className="space-y-3">
                    <div className="ml-auto w-fit max-w-[80%] rounded-2xl bg-sunken px-3.5 py-1.5 text-[14px]">{t.question}</div>
                    {t.result ? (
                      <AnswerCard result={t.result} where={whereText} />
                    ) : t.error ? (
                      <p className="text-[13px] text-rec" role="alert">
                        {t.error}
                      </p>
                    ) : (
                      <p className="flex items-center gap-2 text-[13px] text-ink-3" role="status">
                        <Loader2 size={14} className="animate-spin" /> Reading the meeting…
                      </p>
                    )}
                  </div>
                ))}
                <div ref={end} />
              </div>
            )}
            <div className="flex flex-wrap items-center gap-x-4 gap-y-1 px-5 pb-1 pt-3">
              {PROMPTS.map((p) => (
                <button
                  key={p}
                  onClick={() => ask(p)}
                  disabled={busy}
                  className="inline-flex items-center gap-1.5 text-[12.5px] text-ink-2 hover:text-ink disabled:opacity-40"
                >
                  <SquarePen size={12} className="text-ink-3" />
                  {p}
                </button>
              ))}
            </div>
          </>
        )}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            ask(question);
          }}
          className={clsx("flex items-center gap-2 pr-2", open ? "py-2 pl-5" : "py-1 pl-4")}
        >
          <input
            ref={input}
            value={question}
            maxLength={1000}
            onChange={(e) => setQuestion(e.target.value)}
            onFocus={() => setOpen(true)}
            placeholder={open ? "Ask anything" : "Ask anything about this meeting"}
            aria-label="Ask Wisp AI about this meeting"
            className={clsx(
              "min-w-0 flex-1 bg-transparent placeholder:text-ink-3 focus:outline-none",
              open ? "h-10 text-[15px]" : "h-8 text-[14px]",
            )}
          />
          <button
            type="submit"
            aria-label="Ask"
            disabled={busy || !question.trim()}
            className={clsx(
              "inline-flex shrink-0 items-center justify-center rounded-full bg-ink text-canvas hover:opacity-90 disabled:opacity-25",
              open ? "h-9 w-9" : "h-7 w-7",
            )}
          >
            {busy ? <Loader2 size={15} className="animate-spin" /> : <ArrowUp size={16} />}
          </button>
        </form>
      </div>
      {open && (
        <p className="mt-1.5 text-center text-[11px] text-ink-3">
          Answers come only from this meeting, written {whereText}. Wisp AI can make mistakes.
        </p>
      )}
    </div>
  );
}
