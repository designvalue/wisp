import { FileUp, Loader2, X } from "lucide-react";
import { useRef, useState } from "react";
import { Button, IconButton } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";

const MAX_BYTES = 4 * 1024 * 1024;

/**
 * Bring in a transcript from Zoom, Teams, Meet, Otter or anywhere else:
 * paste it or choose a .txt, .vtt or .srt file. Wisp makes a meeting from
 * it and writes the summary and to-do list like for a recording.
 */
export function ImportDialog({ onClose }: { onClose: () => void }) {
  const { navigate, toast } = useApp();
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  const [file, setFile] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const picker = useRef<HTMLInputElement>(null);

  const choose = async (f: File | undefined) => {
    if (!f) return;
    if (f.size > MAX_BYTES) {
      toast("That file is too large to import (over 4 MB).");
      return;
    }
    try {
      setText(await f.text());
      setFile(f.name);
      if (!title.trim()) setTitle(f.name.replace(/\.[^.]+$/, "").replace(/[_-]+/g, " ").trim());
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const submit = async () => {
    if (!text.trim() || busy) return;
    setBusy(true);
    try {
      const id = await ipc.importTranscript(title, text);
      onClose();
      navigate({ name: "meetings", meetingId: id });
    } catch (e) {
      toast(errorMessage(e));
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-6" onClick={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="import-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && onClose()}
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          choose(e.dataTransfer.files[0]);
        }}
        className="flex max-h-[85vh] w-full max-w-xl flex-col rounded-2xl border border-line bg-canvas shadow-xl"
      >
        <div className="flex items-center justify-between px-6 pt-5">
          <h1 id="import-title" className="text-[17px] font-semibold">
            Import a transcript
          </h1>
          <IconButton label="Close" onClick={onClose}>
            <X size={16} />
          </IconButton>
        </div>
        <p className="px-6 pt-1 text-[13px] text-ink-3">
          From Zoom, Teams, Google Meet or any app. Wisp writes the summary and to-do list on this computer.
        </p>

        <div className="space-y-3 overflow-y-auto px-6 py-4">
          <input
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="Meeting name"
            aria-label="Meeting name"
            className="h-10 w-full rounded-xl border border-line bg-canvas px-3 text-[14px] placeholder:text-ink-3 focus:border-accent focus:outline-none"
          />
          <textarea
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              setFile(null);
            }}
            autoFocus
            placeholder={"Paste the transcript here…\n\nPriya: Let's start with the budget.\nTom: Sounds good."}
            aria-label="Transcript"
            className="h-64 w-full resize-none rounded-xl border border-line bg-canvas px-3 py-2.5 text-[13.5px] leading-relaxed placeholder:text-ink-3 focus:border-accent focus:outline-none"
          />
          <div className="flex items-center gap-3 text-[13px]">
            <button
              onClick={() => picker.current?.click()}
              className="inline-flex h-8 items-center gap-1.5 rounded-full border border-line px-3 text-ink-2 hover:bg-sunken hover:text-ink"
            >
              <FileUp size={14} /> Choose a file
            </button>
            <span className="min-w-0 truncate text-ink-3">{file ?? "or drop one here · .txt, .vtt, .srt"}</span>
            <input
              ref={picker}
              type="file"
              accept=".txt,.vtt,.srt,.md,text/plain,text/vtt"
              className="hidden"
              onChange={(e) => {
                choose(e.target.files?.[0]);
                e.target.value = "";
              }}
            />
          </div>
          <p className="text-[12px] text-ink-3">
            Names written in the transcript, like “Priya:”, become the speakers. No audio is imported.
          </p>
        </div>

        <div className="flex justify-end gap-2 border-t border-line px-6 py-3.5">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" onClick={submit} disabled={!text.trim() || busy}>
            {busy && <Loader2 size={14} className="animate-spin" />}
            Import and summarize
          </Button>
        </div>
      </div>
    </div>
  );
}
