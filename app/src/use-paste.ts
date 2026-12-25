import { useEffect } from "react";
import { type Click, pasteFile, pasteText, problemText } from "./api.ts";

/** While `enabled`, Ctrl+V outside a text field hands the clipboard over. An empty one or a picture does nothing. */
export function usePaste(enabled: boolean, onPasted: (click: Click) => void) {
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
        (click) => click && onPasted(click),
        // Such as a copied folder, which cannot be read.
        (reason) => onPasted({ number: 0, magnet: false, refused: problemText(reason), deliberate: true }),
      );
    };
    window.addEventListener("paste", paste);
    return () => window.removeEventListener("paste", paste);
  });
}
