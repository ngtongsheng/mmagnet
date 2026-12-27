import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";

/**
 * Whether the window is on screen: neither closed to the tray nor minimised. The web view calls itself visible in both,
 * and no event says otherwise, so the window is asked again each time `answer` changes.
 */
export function useWindowShown(answer: unknown): boolean {
  const [shown, setShown] = useState(true);
  useEffect(() => {
    if (answer === undefined) return;
    const window = getCurrentWindow();
    Promise.all([window.isVisible(), window.isMinimized()]).then(([visible, minimised]) =>
      setShown(visible && !minimised),
    );
  }, [answer]);
  return shown;
}
