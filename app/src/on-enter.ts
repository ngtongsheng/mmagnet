import type { KeyboardEvent } from "react";

/** A field's `onKeyDown` for the Enter key. While text is still composed, Enter belongs to that. */
export const onEnter = (act: () => void) => (event: KeyboardEvent) => {
  if (event.key === "Enter" && !event.nativeEvent.isComposing) act();
};
