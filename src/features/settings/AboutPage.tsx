import { ArrowUpRight, ChevronRight, Code, FileText, Globe, Scale } from "lucide-react";
import { useEffect, useState } from "react";
import wispIcon from "../../assets/wisp-icon.png";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import { RELEASES } from "../releases/ReleaseNotes";

/** What Wisp is built on. Upstream names are allowed here (credits only). */
const CREDITS: { part: string; what: string; by: string; license: string }[] = [
  { part: "Wisp Speech", what: "Whisper model weights and whisper.cpp", by: "OpenAI; the ggml authors", license: "MIT" },
  { part: "Voice detection", what: "Silero VAD", by: "Silero", license: "MIT" },
  { part: "Speaker labels", what: "sherpa-onnx, pyannote segmentation 3.0, 3D-Speaker CAM++", by: "k2-fsa; CNRS; the 3D-Speaker team", license: "Apache-2.0 · MIT" },
  { part: "Wisp AI", what: "Qwen3 models with llama.cpp", by: "Qwen team, Alibaba Cloud; the ggml authors", license: "Apache-2.0 · MIT" },
  { part: "Wisp Search", what: "Qwen3-Embedding-0.6B and sqlite-vec", by: "Qwen team, Alibaba Cloud; Alex Garcia", license: "Apache-2.0 · MIT" },
  { part: "Storage", what: "SQLite and SQLCipher", by: "the SQLite authors; Zetetic LLC", license: "Public domain · BSD-3" },
  { part: "Logos", what: "Lobe Icons and Simple Icons (logos belong to their owners)", by: "LobeHub; the Simple Icons contributors", license: "MIT · CC0-1.0" },
];

/** Settings → About Wisp: what it is, who made it, and what it's built on. */
export function AboutPage() {
  const { navigate, toast } = useApp();
  const open = (site: "designvalue" | "github") => ipc.openWebsite(site).catch((e) => toast(errorMessage(e)));
  const [version, setVersion] = useState<string | null>(null);
  useEffect(() => {
    ipc.systemInfo().then((s) => setVersion(s.appVersion)).catch(() => {});
  }, []);

  return (
    <>
      <section className="flex flex-col items-center pt-4 text-center">
        <img src={wispIcon} alt="" className="h-24 w-24 drop-shadow-[0_10px_24px_rgb(0_0_0/0.18)]" />
        <h1 className="mt-5 font-display text-[40px] leading-none tracking-tight">Wisp</h1>
        <p className="mt-2 text-[13.5px] text-ink-3">Version {version ?? "…"}</p>
        <p className="mt-4 max-w-[420px] text-[15px] leading-relaxed text-ink-2">
          A meeting companion that listens, writes and remembers, all on this computer. No bots in your calls, no account,
          nothing sent anywhere unless you choose.
        </p>
        <div className="mt-6 flex gap-2">
          <button
            onClick={() => navigate({ name: "releases" })}
            className="inline-flex h-9 items-center gap-1.5 rounded-full border border-line bg-panel px-4 text-[13px] hover:bg-sunken"
          >
            <FileText size={14} className="text-ink-3" />
            Release notes{RELEASES[0] ? ` · ${RELEASES[0].version}` : ""}
          </button>
          <button
            onClick={() => navigate({ name: "licenses" })}
            className="inline-flex h-9 items-center gap-1.5 rounded-full border border-line bg-panel px-4 text-[13px] hover:bg-sunken"
          >
            <Scale size={14} className="text-ink-3" /> Licenses
          </button>
        </div>
      </section>

      <section className="rounded-3xl border border-line bg-panel p-6">
        <div className="flex items-center gap-5">
          <span className="inline-flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl bg-ink font-display text-[20px] text-canvas">dv</span>
          <span className="min-w-0 flex-1">
            <span className="block text-[12.5px] text-ink-3">Designed and built by</span>
            <span className="block font-display text-[22px] leading-tight tracking-tight">Design Value</span>
          </span>
        </div>
        <div className="mt-5 grid grid-cols-2 gap-3 border-t border-line pt-4">
          <LinkTile icon={<Globe size={16} />} title="Website" sub="designvalue.co" onClick={() => open("designvalue")} />
          <LinkTile icon={<Code size={16} />} title="Source code" sub="github.com/designvalue/wisp" onClick={() => open("github")} />
        </div>
      </section>

      <section>
        <h2 className="text-[14px] font-medium text-ink-2">Built on open source</h2>
        <p className="mt-1 text-[13px] leading-relaxed text-ink-3">
          Wisp is open source under the Apache-2.0 license, and stands on these projects.
        </p>
        <ul className="mt-3 divide-y divide-line rounded-2xl border border-line bg-panel">
          {CREDITS.map((c) => (
            <li key={c.part} className="flex items-start gap-4 px-5 py-3.5">
              <span className="w-[120px] shrink-0 text-[13.5px] font-medium">{c.part}</span>
              <span className="min-w-0 flex-1 text-[13px]">
                <span className="block text-ink-2">{c.what}</span>
                <span className="block text-[12px] text-ink-3">{c.by}</span>
              </span>
              <span className="shrink-0 rounded-full bg-sunken px-2 py-0.5 text-[11px] text-ink-2">{c.license}</span>
            </li>
          ))}
        </ul>
        <button
          onClick={() => navigate({ name: "licenses" })}
          className="mt-3 inline-flex items-center gap-1 text-[13px] text-ink-2 hover:text-ink"
        >
          Every open-source license <ChevronRight size={14} />
        </button>
      </section>
    </>
  );
}

function LinkTile({ icon, title, sub, onClick }: { icon: React.ReactNode; title: string; sub: string; onClick: () => void }) {
  return (
    <button onClick={onClick} className="group flex items-center gap-3 rounded-2xl border border-line bg-canvas px-4 py-3 text-left hover:bg-sunken/60">
      <span className="text-ink-2">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="block text-[13.5px]">{title}</span>
        <span className="block truncate text-[12px] text-ink-3">{sub}</span>
      </span>
      <ArrowUpRight size={15} className="text-ink-3 transition-transform group-hover:-translate-y-0.5 group-hover:translate-x-0.5" />
    </button>
  );
}
