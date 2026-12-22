import { CloudUpload, Loader2, ShieldCheck } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "../../components/ui";
import { errorMessage, ipc, setApprovalAsker } from "../../services/ipc";
import type { ApprovalRequest, CloudPreview } from "../../types";

const TASK: Record<ApprovalRequest["task"], string> = {
  summary: "summarize",
  translate: "translate",
  ask: "answer your question about",
  memory: "suggest what Wisp should know from",
};

const money = (n: number) => (n < 0.01 ? "under $0.01" : `about $${n.toFixed(2)}`);

/**
 * Before the first time a meeting's text goes to a provider, show what is sent
 * and where, and ask (PRD §27). Mounted once; IPC calls that need it wait here.
 */
export function ApprovalDialog() {
  const [req, setReq] = useState<ApprovalRequest | null>(null);
  const [preview, setPreview] = useState<CloudPreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const resolver = useRef<((ok: boolean) => void) | null>(null);

  useEffect(() => {
    setApprovalAsker(
      (r) =>
        new Promise<boolean>((resolve) => {
          resolver.current?.(false);
          resolver.current = resolve;
          setPreview(null);
          setError(null);
          setReq(r);
          ipc.cloudPreview(r.task, r.provider, r.meetingIds).then(setPreview).catch((e) => setError(errorMessage(e)));
        }),
    );
    return () => setApprovalAsker(null);
  }, []);

  if (!req) return null;
  const answer = (ok: boolean) => {
    resolver.current?.(ok);
    resolver.current = null;
    setReq(null);
  };
  const many = req.meetingIds.length > 1;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/30 p-6" onClick={() => answer(false)}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="approve-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && answer(false)}
        className="flex max-h-[85vh] w-full max-w-md flex-col rounded-2xl border border-line bg-canvas p-6 shadow-xl"
      >
        <div className="flex items-center gap-2">
          <CloudUpload size={18} className="text-accent" />
          <h1 id="approve-title" className="text-[17px] font-semibold">
            Send to {preview?.providerLabel ?? "a cloud AI"}?
          </h1>
        </div>
        {!preview && !error && (
          <div className="mt-6 flex items-center gap-2 text-[13px] text-ink-3">
            <Loader2 size={14} className="animate-spin" /> Getting the details…
          </div>
        )}
        {error && <p className="mt-4 text-[13px] text-rec">{error}</p>}
        {preview && (
          <div className="mt-3 min-h-0 overflow-y-auto text-[13px] leading-relaxed">
            <p className="text-ink-2">
              To {TASK[req.task]} {many ? `${preview.meetings.length} meetings` : "this meeting"}, Wisp will send text to{" "}
              <b>{preview.providerLabel}</b> ({preview.model}) using {preview.provider === "chatgpt" ? "your ChatGPT plan" : "your API key"}. Its own terms and privacy policy apply.
            </p>
            {many && (
              <ul className="mt-2 list-disc pl-5 text-ink-2">
                {preview.meetings.map((m) => (
                  <li key={m.id}>{m.title}</li>
                ))}
              </ul>
            )}
            <div className="mt-4 font-medium">What is sent</div>
            <ul className="mt-1 list-disc pl-5 text-ink-2">
              {preview.sends.map((s) => (
                <li key={s}>{s}</li>
              ))}
              <li>Never audio</li>
            </ul>
            <div className="mt-3 text-ink-3">
              About {preview.tokens.toLocaleString()} tokens
              {preview.costIn != null && (
                <>
                  {" "}
                  · {money(preview.costIn)} for the text sent, up to {money(preview.costOutMax ?? 0)} for the answer
                </>
              )}
              .
            </div>
            <div className="mt-3 flex items-start gap-2 rounded-lg bg-panel px-3 py-2 text-[12.5px] text-ink-2">
              <ShieldCheck size={14} className="mt-0.5 shrink-0 text-ink-3" />
              {preview.redaction.emails || preview.redaction.phones || preview.redaction.names
                ? `Hidden before sending: ${[
                    preview.redaction.emails && "email addresses",
                    preview.redaction.phones && "phone numbers",
                    preview.redaction.names && "speaker names",
                  ]
                    .filter(Boolean)
                    .join(", ")}.`
                : "Nothing is hidden before sending. You can hide emails, phone numbers and names in Settings → AI Models."}
            </div>
            {!preview.hasKey && (
              <p className="mt-3 text-rec">
                {preview.provider === "chatgpt" ? "Continue with ChatGPT in Settings → AI Models first." : `Add your ${preview.providerLabel} API key in Settings → AI Models first.`}
              </p>
            )}
            <p className="mt-3 text-[12px] text-ink-3">
              Wisp remembers this approval for {many ? "these meetings" : "this meeting"} and this provider. Every send is
              listed in Settings → Privacy.
            </p>
          </div>
        )}
        <div className="mt-5 flex justify-end gap-2">
          <Button onClick={() => answer(false)}>Don’t send</Button>
          <Button variant="primary" disabled={!preview || !preview.hasKey} onClick={() => answer(true)} autoFocus>
            Send
          </Button>
        </div>
      </div>
    </div>
  );
}
