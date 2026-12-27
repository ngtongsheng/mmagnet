import { useEffect } from "react";
import { type Click, pasteFile, pasteFiles, pasteText, problemText } from "./api.ts";
import { copiedFiles } from "./copied-files.ts";
import { webLink } from "./web-link.ts";

/**
 * While `enabled`, Ctrl+V outside a text field hands the clipboard over. An empty one or a picture does nothing.
 * A pasted web link comes back with the click, for the dialog to show.
 */
export function usePaste(enabled: boolean, onPasted: (click: Click, link?: string) => void) {
  useEffect(() => {
    if (!enabled) return;
    const paste = (event: ClipboardEvent) => {
      const { target, clipboardData } = event;
      if (target instanceof Element && target.closest("input, textarea, [contenteditable]")) return;
      // Copied files win over text.
      const files = [...(clipboardData?.files ?? [])];
      const [file] = files;
      const text = clipboardData?.getData("text/plain") ?? "";
      if (file ? files.every(({ type }) => type.startsWith("image/")) : !text.trim()) return;
      event.preventDefault();
      const handOver = async () => {
        if (!file) return pasteText(text);
        return files.length > 1 ? pasteFiles(await copiedFiles(files)) : pasteFile(file);
      };
      handOver().then(
        (click) => click && onPasted(click, file ? undefined : webLink(text)),
        // Such as a copied folder, which cannot be read.
        (reason) => onPasted({ number: 0, magnet: false, refused: problemText(reason), deliberate: true }),
      );
    };
    window.addEventListener("paste", paste);
    return () => window.removeEventListener("paste", paste);
  });
}
