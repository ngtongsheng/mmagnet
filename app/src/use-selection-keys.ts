import { useEffect } from "react";

/** Ctrl+A and Esc for the list, unless a dialog is open or a text field has the focus. */
export function useSelectionKeys(onAll: () => void, onOne: () => void) {
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const { target, key } = event;
      if (target instanceof Element && target.closest("input, textarea, [contenteditable]")) return;
      if (document.querySelector("dialog[open]")) return;
      if (key === "Escape") onOne();
      else if (event.ctrlKey && !event.altKey && !event.shiftKey && key.toLowerCase() === "a") {
        // Else the whole page is marked.
        event.preventDefault();
        onAll();
      }
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  });
}
