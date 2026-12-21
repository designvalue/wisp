/**
 * Markdown ↔ Editor.js blocks. Notes (and an edited summary) are stored as
 * Markdown, so search, exports and other apps keep working; the editor shows
 * them as blocks: headings, paragraphs, lists, checklists, quotes, dividers.
 */
import type { OutputBlockData, OutputData } from "@editorjs/editorjs";

interface ListItem {
  content: string;
  meta: { checked?: boolean };
  items: ListItem[];
}

// ---- inline: Markdown ↔ the HTML Editor.js keeps inside a block ------------

const escapeHtml = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

export function inlineToHtml(md: string): string {
  let s = escapeHtml(md);
  const code: string[] = [];
  s = s.replace(/`([^`]+)`/g, (_, c) => `\u0000${code.push(c) - 1}\u0000`);
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, t, u) => `<a href="${u.replace(/"/g, "&quot;")}">${t}</a>`);
  s = s.replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>");
  s = s.replace(/(^|[^*\w])\*([^*\s][^*]*)\*(?![*\w])/g, "$1<i>$2</i>");
  s = s.replace(/(^|[^_\w])_([^_\s][^_]*)_(?![_\w])/g, "$1<i>$2</i>");
  s = s.replace(/==([^=]+)==/g, '<mark class="cdx-marker">$1</mark>');
  s = s.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code class="inline-code">${code[Number(i)]}</code>`);
  return s;
}

export function htmlToInline(html: string): string {
  let s = html
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<(b|strong)>([\s\S]*?)<\/\1>/gi, "**$2**")
    .replace(/<(i|em)>([\s\S]*?)<\/\1>/gi, "*$2*")
    .replace(/<code[^>]*>([\s\S]*?)<\/code>/gi, "`$1`")
    .replace(/<mark[^>]*>([\s\S]*?)<\/mark>/gi, "==$1==")
    .replace(/<a [^>]*href="([^"]*)"[^>]*>([\s\S]*?)<\/a>/gi, "[$2]($1)")
    .replace(/<[^>]+>/g, "");
  s = s
    .replace(/&nbsp;/g, " ")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&");
  return s.replace(/[ \t]+\n/g, "\n").trim();
}

// ---- Markdown → blocks ------------------------------------------------------

const LIST = /^(\s*)([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?(.*)$/;

export function markdownToBlocks(md: string): OutputData {
  const lines = md.replace(/\r\n?/g, "\n").split("\n");
  const blocks: OutputBlockData[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const h = /^(#{1,6})\s+(.*)$/.exec(line);
    if (h) {
      blocks.push({ type: "header", data: { text: inlineToHtml(h[2].trim()), level: Math.min(h[1].length, 3) } });
      i++;
      continue;
    }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      blocks.push({ type: "delimiter", data: {} });
      i++;
      continue;
    }
    if (/^\s*>/.test(line)) {
      const quote: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) quote.push(lines[i++].replace(/^\s*>\s?/, ""));
      blocks.push({ type: "quote", data: { text: inlineToHtml(quote.join("\n")).replace(/\n/g, "<br>"), caption: "", alignment: "left" } });
      continue;
    }
    if (LIST.test(line)) {
      const first = LIST.exec(line)!;
      const style = first[3] ? "checklist" : /\d/.test(first[2]) ? "ordered" : "unordered";
      const root: ListItem[] = [];
      const stack: { indent: number; items: ListItem[] }[] = [{ indent: -1, items: root }];
      while (i < lines.length && LIST.test(lines[i])) {
        const m = LIST.exec(lines[i])!;
        const indent = m[1].replace(/\t/g, "  ").length;
        // A different kind of list at the top level starts a new block.
        const kind = m[3] ? "checklist" : /\d/.test(m[2]) ? "ordered" : "unordered";
        if (indent === 0 && kind !== style) break;
        while (stack.length > 1 && indent <= stack[stack.length - 1].indent) stack.pop();
        const item: ListItem = {
          content: inlineToHtml(m[4]),
          meta: style === "checklist" ? { checked: /x/i.test(m[3] ?? "") } : {},
          items: [],
        };
        stack[stack.length - 1].items.push(item);
        stack.push({ indent, items: item.items });
        i++;
      }
      blocks.push({ type: "list", data: { style, meta: {}, items: root } });
      continue;
    }
    const para: string[] = [];
    while (i < lines.length && lines[i].trim() && !/^(#{1,6})\s/.test(lines[i]) && !LIST.test(lines[i]) && !/^\s*>/.test(lines[i])) {
      para.push(lines[i++].trim());
    }
    blocks.push({ type: "paragraph", data: { text: para.map(inlineToHtml).join("<br>") } });
  }
  return { time: 0, blocks, version: "2.31.0" };
}

// ---- blocks → Markdown ------------------------------------------------------

function listToMarkdown(items: ListItem[], style: string, depth: number): string[] {
  const out: string[] = [];
  items.forEach((it, n) => {
    const pad = "  ".repeat(depth);
    const mark = style === "ordered" ? `${n + 1}.` : style === "checklist" ? `- [${it.meta?.checked ? "x" : " "}]` : "-";
    out.push(`${pad}${mark} ${htmlToInline(it.content ?? "").replace(/\n/g, " ")}`);
    if (it.items?.length) out.push(...listToMarkdown(it.items, style, depth + 1));
  });
  return out;
}

export function blocksToMarkdown(data: OutputData): string {
  const parts: string[] = [];
  for (const b of data.blocks) {
    const d = b.data as Record<string, unknown>;
    switch (b.type) {
      case "header":
        parts.push(`${"#".repeat(Number(d.level) || 2)} ${htmlToInline(String(d.text ?? ""))}`);
        break;
      case "list": {
        // List 1.x stored plain strings; 2.x stores items with content.
        const items = ((d.items as unknown[]) ?? []).map((x) =>
          typeof x === "string" ? { content: x, meta: {}, items: [] } : (x as ListItem),
        );
        parts.push(listToMarkdown(items, String(d.style ?? "unordered"), 0).join("\n"));
        break;
      }
      case "quote":
        parts.push(
          htmlToInline(String(d.text ?? ""))
            .split("\n")
            .map((l) => `> ${l}`)
            .join("\n"),
        );
        break;
      case "delimiter":
        parts.push("---");
        break;
      default: {
        const text = htmlToInline(String(d.text ?? ""));
        if (text) parts.push(text);
      }
    }
  }
  return parts.filter((p) => p.trim()).join("\n\n") + (parts.length ? "\n" : "");
}
