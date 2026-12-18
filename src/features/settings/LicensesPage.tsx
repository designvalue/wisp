import { ArrowLeft } from "lucide-react";
import { useEffect, useState } from "react";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";

/** Settings → About → Open-source licenses: the bundled THIRD_PARTY_NOTICES.md, as plain text. */
export function LicensesPage() {
  const navigate = useApp((s) => s.navigate);
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    ipc.thirdPartyNotices().then(setText).catch((e) => setError(errorMessage(e)));
  }, []);

  return (
    <div className="mx-auto max-w-3xl px-8 py-10">
      <button
        onClick={() => navigate({ name: "settings", section: "about" })}
        className="-ml-2 inline-flex h-8 items-center gap-1 rounded-lg px-2 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
      >
        <ArrowLeft size={15} /> About Wisp
      </button>
      <h1 className="mt-3 font-display text-[30px] leading-tight tracking-tight">Open-source licenses</h1>
      <p className="mt-1 text-[13px] text-ink-2">
        Wisp is open source under the Apache-2.0 license and is built with the software below, each under its own license.
      </p>
      {error && <p className="mt-6 text-[13px] text-rec">{error}</p>}
      {text === null && !error && <p className="mt-6 text-[13px] text-ink-3">Loading…</p>}
      {text !== null && (
        <pre className="mt-6 whitespace-pre-wrap break-words rounded-xl border border-line bg-sunken p-4 font-mono text-[11.5px] leading-relaxed text-ink-2">
          {text}
        </pre>
      )}
    </div>
  );
}
