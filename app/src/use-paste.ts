import { useEffect } from "react";
import { type Click, pasteFile, pasteText, problemText } from "./api.ts";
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
      // A copied file wins over text.
      const file = clipboardData?.files[0];
      const text = clipboardData?.getData("text/plain") ?? "";
      if (file ? file.type.startsWith("image/") : !text.trim()) return;
      event.preventDefault();
      (file ? pasteFile(file) : pasteText(text)).then(
        (click) => click && onPasted(click, file ? undefined : webLink(text)),
        // Such as a copied folder, which cannot be read.
        (reason) => onPasted({ number: 0, magnet: false, refused: problemText(reason), deliberate: true }),
      );
    };
    window.addEventListener("paste", paste);
    return () => window.removeEventListener("paste", paste);
  });
}
