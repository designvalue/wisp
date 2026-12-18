import { ArrowLeft, X } from "lucide-react";
import { Fragment, type ReactNode } from "react";
import changelogMd from "../../../CHANGELOG.md?raw";
import { parseChangelog, publishedReleases, type Release } from "../../lib/changelog";
import { useApp } from "../../stores/app";

/** All published releases, parsed once from the bundled CHANGELOG.md. */
export const RELEASES: Release[] = publishedReleases(parseChangelog(changelogMd));

/** Renders **bold** and `code` inside a changelog line. */
function Inline({ text }: { text: string }) {
  const parts = text.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).filter(Boolean);
  return (
    <>
      {parts.map((p, i) =>
        p.startsWith("**") ? (
          <strong key={i} className="font-semibold text-ink">
            {p.slice(2, -2)}
          </strong>
        ) : p.startsWith("`") ? (
          <code key={i} className="rounded bg-sunken px-1 font-mono text-[0.9em]">
            {p.slice(1, -1)}
          </code>
        ) : (
          <Fragment key={i}>{p}</Fragment>
        ),
      )}
    </>
  );
}

function formatDate(iso: string | null) {
  if (!iso) return null;
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
}

export function ReleaseEntry({ release, current }: { release: Release; current?: boolean }) {
  return (
    <article className="border-b border-line py-7 last:border-0">
      <header className="flex items-baseline gap-3">
        <h2 className="text-[18px] font-semibold tracking-tight">Wisp {release.version}</h2>
        {current && (
          <span className="rounded-md bg-ok/10 px-1.5 py-0.5 text-[11px] font-medium text-ok">Installed</span>
        )}
        <span className="text-[13px] text-ink-3">{formatDate(release.date)}</span>
      </header>
      {release.summary && <p className="mt-2 text-[14px] leading-relaxed text-ink-2">{release.summary}</p>}
      {release.sections.map((s) => (
        <section key={s.title} className="mt-4">
          <h3 className="text-[12px] font-medium uppercase tracking-wider text-ink-3">{s.title}</h3>
          <ul className="mt-2 space-y-1.5 text-[14px] leading-relaxed text-ink-2">
            {s.items.map((item, i) => (
              <li key={i} className="flex gap-2">
                <span className="mt-[9px] h-1 w-1 shrink-0 rounded-full bg-ink-3" />
                <span>
                  <Inline text={item} />
                </span>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </article>
  );
}

/** Full release history (Settings → About Wisp → Release notes). */
export function ReleaseNotesPage() {
  const { navigate, appVersion } = useApp();
  return (
    <div className="mx-auto max-w-2xl px-8 py-10">
      <button
        onClick={() => navigate({ name: "settings", section: "about" })}
        className="-ml-2 inline-flex h-8 items-center gap-1 rounded-lg px-2 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
      >
        <ArrowLeft size={15} /> About Wisp
      </button>
      <h1 className="mt-3 font-display text-[30px] leading-tight tracking-tight">Release notes</h1>
      <p className="mt-1 text-[13px] text-ink-2">What changed in each version of Wisp.</p>
      <div className="mt-2">
        {RELEASES.map((r) => (
          <ReleaseEntry key={r.version} release={r} current={r.version === appVersion} />
        ))}
      </div>
    </div>
  );
}

/** Shown once after Wisp is updated to a version with new release notes. */
export function WhatsNewDialog({ releases, onClose }: { releases: Release[]; onClose: () => void }): ReactNode {
  const navigate = useApp((s) => s.navigate);
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-6" onClick={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="whats-new-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && onClose()}
        className="flex max-h-[80vh] w-full max-w-lg flex-col rounded-2xl border border-line bg-canvas shadow-xl"
      >
        <div className="flex items-center justify-between px-6 pt-5">
          <h1 id="whats-new-title" className="text-[17px] font-semibold">
            What’s new in Wisp
          </h1>
          <button aria-label="Close" onClick={onClose} className="rounded-lg p-1 text-ink-3 hover:bg-sunken hover:text-ink">
            <X size={16} />
          </button>
        </div>
        <div className="min-h-0 overflow-y-auto px-6">
          {releases.map((r) => (
            <ReleaseEntry key={r.version} release={r} />
          ))}
        </div>
        <div className="flex justify-end gap-2 border-t border-line px-6 py-3">
          <button
            className="h-8 rounded-lg px-3 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
            onClick={() => {
              onClose();
              navigate({ name: "releases" });
            }}
          >
            All release notes
          </button>
          <button autoFocus className="h-8 rounded-lg bg-ink px-3.5 text-[13px] font-medium text-canvas hover:opacity-90" onClick={onClose}>
            Got it
          </button>
        </div>
      </div>
    </div>
  );
}
