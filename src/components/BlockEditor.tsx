import EditorJS, { type OutputData, type ToolConstructable } from "@editorjs/editorjs";
import Delimiter from "@editorjs/delimiter";
import Header from "@editorjs/header";
import InlineCode from "@editorjs/inline-code";
import List from "@editorjs/list";
import Marker from "@editorjs/marker";
import Quote from "@editorjs/quote";
import { useEffect, useRef } from "react";

/**
 * A block editor (Editor.js): headings, lists, checklists, quotes and
 * dividers, with "+" and "/" to add blocks and a toolbar for bold, italic,
 * links, highlight and code. The caller owns the data; `onChange` gets the
 * blocks after each edit. Remount (change `key`) to load other content.
 */
export function BlockEditor({
  initial,
  onChange,
  placeholder,
  label,
  autofocus,
}: {
  initial: OutputData;
  onChange: (data: OutputData) => void;
  placeholder?: string;
  label: string;
  autofocus?: boolean;
}) {
  const holder = useRef<HTMLDivElement>(null);
  const changed = useRef(onChange);
  changed.current = onChange;

  useEffect(() => {
    if (!holder.current) return;
    const editor = new EditorJS({
      holder: holder.current,
      data: initial,
      placeholder,
      autofocus,
      minHeight: 120,
      inlineToolbar: ["bold", "italic", "link", "marker", "inlineCode"],
      tools: {
        header: { class: Header as unknown as ToolConstructable, inlineToolbar: true, config: { levels: [1, 2, 3], defaultLevel: 2 } },
        list: { class: List as unknown as ToolConstructable, inlineToolbar: true, config: { defaultStyle: "unordered" } },
        quote: { class: Quote as unknown as ToolConstructable, inlineToolbar: true },
        delimiter: Delimiter as unknown as ToolConstructable,
        marker: Marker as unknown as ToolConstructable,
        inlineCode: InlineCode as unknown as ToolConstructable,
      },
      onChange: async (api) => {
        try {
          changed.current(await api.saver.save());
        } catch {
          // A save during teardown; the next change saves again.
        }
      },
    });
    return () => {
      editor.isReady.then(() => editor.destroy()).catch(() => {});
    };
    // Loaded once per mount: the editor keeps its own state after that.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return <div ref={holder} role="textbox" aria-multiline="true" aria-label={label} className="wisp-editor" />;
}
