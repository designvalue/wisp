import { describe, expect, it } from "vitest";
import { blocksToMarkdown, htmlToInline, inlineToHtml, markdownToBlocks } from "./blocks";

const roundTrip = (md: string) => blocksToMarkdown(markdownToBlocks(md));

describe("notes as blocks", () => {
  it("keeps headings, paragraphs, lists, checklists, quotes and dividers", () => {
    const md = [
      "# Agenda",
      "",
      "Kick-off with **Priya** and *Tom*.",
      "",
      "- Budget",
      "  - Q3 numbers",
      "- Hiring",
      "",
      "1. Draft",
      "2. Review",
      "",
      "- [ ] Send the deck",
      "- [x] Book the room",
      "",
      "> Ship it on Friday",
      "",
      "---",
      "",
      "See [the plan](https://example.com) and `npm test`.",
      "",
    ].join("\n");
    expect(roundTrip(md)).toBe(md);
  });

  it("reads list kinds into the right blocks", () => {
    const { blocks } = markdownToBlocks("- [ ] a\n- [x] b\n\n1. one");
    expect(blocks.map((b) => [b.type, b.data.style])).toEqual([
      ["list", "checklist"],
      ["list", "ordered"],
    ]);
    expect(blocks[0].data.items[1].meta.checked).toBe(true);
  });

  it("escapes HTML typed as text and turns it back", () => {
    expect(inlineToHtml("a < b & <script>")).toBe("a &lt; b &amp; &lt;script&gt;");
    expect(htmlToInline(inlineToHtml("a < b & <script>"))).toBe("a < b & <script>");
  });

  it("empty notes stay empty", () => {
    expect(markdownToBlocks("").blocks).toEqual([]);
    expect(blocksToMarkdown({ blocks: [] })).toBe("");
  });
});
