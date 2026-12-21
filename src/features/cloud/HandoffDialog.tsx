import { Check, Copy, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";

/**
 * Manual handoff (PRD §27): copy the summary prompt to any AI tool, then paste
 * its JSON answer back. Wisp sends nothing; the answer is checked against the
 * transcript like Wisp AI's own and saved as suggestions.
 */
export function HandoffDialog({
  meetingId,
  template,
  onClose,
  onSaved,
}: {
  meetingId: string;
  template: string | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const [prompt, setPrompt] = useState<{ text: string; tokens: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [answer, setAnswer] = useState("");
  const [copied, setCopied] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    ipc.handoffPrompt(meetingId, template, null).then(setPrompt).catch((e) => setError(errorMessage(e)));
  }, [meetingId, template]);

  const copy = () =>
    prompt &&
    navigator.clipboard
      .writeText(prompt.text)
      .then(() => {
        setCopied(true);
        setTimeout(() => setCopied(false), 1500);
      })
      .catch((e) => toast(errorMessage(e)));

  const save = async () => {
    setSaving(true);
    try {
      const n = await ipc.handoffImport(meetingId, template, null, answer);
      toast(`Summary saved; ${n} action item${n === 1 ? "" : "s"} added to your to-dos`, "info");
      onSaved();
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-6" onClick={() => !saving && onClose()}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="handoff-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && !saving && onClose()}
        className="flex max-h-[85vh] w-full max-w-lg flex-col rounded-2xl border border-line bg-canvas p-6 shadow-xl"
      >
        <h1 id="handoff-title" className="text-[17px] font-semibold">
          Summarize with another AI tool
        </h1>
        <ol className="mt-3 list-decimal space-y-3 pl-5 text-[13px] leading-relaxed text-ink-2">
          <li>
            Copy the prompt. It contains the transcript text and speaker names
            {prompt && <> (about {prompt.tokens.toLocaleString()} tokens)</>}.
            <div className="mt-1.5">
              <Button size="sm" onClick={copy} disabled={!prompt}>
                {!prompt && !error ? <Loader2 size={13} className="animate-spin" /> : copied ? <Check size={13} /> : <Copy size={13} />}
                Copy prompt
              </Button>
            </div>
          </li>
          <li>Paste it into the AI tool you trust, and copy its whole answer.</li>
          <li>
            Paste the answer here. Wisp checks every item against the transcript and keeps them as suggestions.
            <textarea
              value={answer}
              onChange={(e) => setAnswer(e.target.value)}
              rows={6}
              placeholder='{"title": …, "summary": …}'
              aria-label="The AI tool's answer"
              className="mt-1.5 w-full rounded-lg border border-line bg-canvas px-2 py-1.5 font-mono text-[12px]"
            />
          </li>
        </ol>
        {error && <p className="mt-2 text-[13px] text-rec">{error}</p>}
        <div className="mt-4 flex justify-end gap-2">
          <Button onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button variant="primary" onClick={save} disabled={!answer.trim() || saving}>
            {saving && <Loader2 size={13} className="animate-spin" />} Check and save
          </Button>
        </div>
      </div>
    </div>
  );
}
