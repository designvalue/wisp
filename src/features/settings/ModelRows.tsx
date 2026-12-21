import { Check, Download, Loader2, Trash2, Users, X } from "lucide-react";
import { Button } from "../../components/ui";
import { formatBytes } from "../../lib/format";
import type { ModelInfo } from "../../types";
import { groupProgress, type useModels } from "./useModels";

type Models = ReturnType<typeof useModels>;

export function ModelRow({ m, ctl, emphasize, selectable = true }: { m: ModelInfo; ctl: Models; emphasize: boolean; selectable?: boolean }) {
  const pct = groupProgress([m], ctl.progress);
  const isInstalled = m.state.state === "installed";
  return (
    <li className="px-4 py-3">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[14px] font-medium">{m.name}</span>
            {m.recommended && (
              <span className="rounded-full bg-accent/10 px-2 py-0.5 text-[11px] font-medium text-accent">
                Recommended for this computer
              </span>
            )}
            {m.selected && isInstalled && (
              <span className="inline-flex items-center gap-1 rounded-full bg-ok/10 px-2 py-0.5 text-[11px] font-medium text-ok">
                <Check size={11} /> In use
              </span>
            )}
          </div>
          <div className="mt-0.5 text-[12.5px] text-ink-2">{m.description}</div>
          <Meta size={m.sizeBytes} license={m.license} extra={m.multilingual ? "Multilingual" : "English only"} verified={isInstalled} />
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {isInstalled ? (
            <>
              {selectable && !m.selected && (
                <Button size="sm" onClick={() => ctl.select(m)}>
                  Use
                </Button>
              )}
              <Button size="sm" variant="ghost" onClick={() => ctl.remove([m], m.name)} aria-label={`Delete ${m.name}`}>
                <Trash2 size={14} />
              </Button>
            </>
          ) : pct !== null ? (
            <Button size="sm" variant="ghost" onClick={() => ctl.cancel([m])}>
              <X size={14} /> Cancel
            </Button>
          ) : (
            <Button size="sm" variant={emphasize ? "primary" : "secondary"} onClick={() => ctl.download([m])}>
              <Download size={14} />
              {m.state.state === "partial" ? "Resume" : "Download"}
            </Button>
          )}
        </div>
      </div>
      {pct !== null && <Progress pct={pct} size={m.sizeBytes} />}
    </li>
  );
}

/**
 * Voice detection and speaker labelling are small companion models that
 * download and install together.
 */
export function AddonRow({ ctl }: { ctl: Models }) {
  const list = ctl.addons;
  if (!list.length) return null;
  const size = list.reduce((n, m) => n + m.sizeBytes, 0);
  const installed = list.every((m) => m.state.state === "installed");
  const partial = list.some((m) => m.state.state !== "missing");
  const pct = groupProgress(list, ctl.progress);
  const licenses = [...new Set(list.map((m) => m.license))].join(" and ");
  const name = "Voice detection & speaker labels";
  return (
    <li className="px-4 py-3">
      <div className="flex items-start gap-3">
        <Users size={16} className="mt-0.5 shrink-0 text-ink-2" />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[14px] font-medium">{name}</span>
            {installed && (
              <span className="inline-flex items-center gap-1 rounded-full bg-ok/10 px-2 py-0.5 text-[11px] font-medium text-ok">
                <Check size={11} /> On
              </span>
            )}
          </div>
          <div className="mt-0.5 text-[12.5px] text-ink-2">
            Skips silence and music so transcripts are faster and cleaner, and tells voices apart as Speaker 1, Speaker
            2… You can name them in any transcript.
          </div>
          <Meta size={size} license={licenses} extra="Works with every language" verified={installed} />
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {installed ? (
            <Button size="sm" variant="ghost" onClick={() => ctl.remove(list, name)} aria-label={`Delete ${name}`}>
              <Trash2 size={14} />
            </Button>
          ) : pct !== null ? (
            <Button size="sm" variant="ghost" onClick={() => ctl.cancel(list)}>
              <X size={14} /> Cancel
            </Button>
          ) : (
            <Button size="sm" onClick={() => ctl.download(list)}>
              <Download size={14} />
              {partial ? "Resume" : "Download"}
            </Button>
          )}
        </div>
      </div>
      {pct !== null && <Progress pct={pct} size={size} />}
    </li>
  );
}

/** Size and languages; licenses are listed under About Wisp. Files are checked before use. */
function Meta({ size, license, extra }: { size: number; license: string; extra: string; verified: boolean }) {
  return (
    <div className="mt-1 text-[11.5px] text-ink-3" title={`${license} license. Checked against a known fingerprint before use.`}>
      {formatBytes(size)} · {extra === "Multilingual" || extra === "Works with every language" ? "All languages" : extra}
    </div>
  );
}

function Progress({ pct, size }: { pct: number; size: number }) {
  return (
    <div className="mt-2.5 flex items-center gap-3" aria-live="polite">
      <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-sunken">
        <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${Math.round(pct * 100)}%` }} />
      </div>
      <span className="inline-flex w-28 items-center justify-end gap-1.5 text-[11.5px] tabular-nums text-ink-2">
        {pct >= 1 ? (
          <>
            <Loader2 size={11} className="animate-spin" /> Verifying
          </>
        ) : (
          `${formatBytes(pct * size)} of ${formatBytes(size)}`
        )}
      </span>
    </div>
  );
}
