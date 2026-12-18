import { AskView } from "./AskView";

/** Ask Wisp AI about all meetings (FR-16). */
export function AskPage() {
  return (
    <div className="mx-auto max-w-3xl px-10 pb-8 pt-12">
      <h1 className="mb-4 text-[26px] font-semibold tracking-tight">Ask Wisp AI</h1>
      <AskView />
    </div>
  );
}
