import { AskView } from "./AskView";

/** Ask Wisp AI about all meetings (FR-16), as a chat. */
export function AskPage({ initial }: { initial?: string }) {
  return <AskView initial={initial} />;
}
