// Over the whole window while a file is dragged onto it. It is in the top layer, so it also covers an open dialog.

import { Icon, Stack } from "@ngtongsheng/design-system";
import { useLayoutEffect, useRef } from "react";
import "./base.css";
import "./drop-area.css";

interface DropAreaProps {
  /** What a drop will do. */
  title: string;
  /** Of the file, from a stranger. */
  name?: string | null;
  /** Fills its container and does not cover the window, as in the gallery. */
  inPlace?: boolean;
}

export function DropArea({ title, name, inPlace }: DropAreaProps) {
  const area = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!inPlace) area.current?.showPopover();
  }, [inPlace]);

  return (
    <div ref={area} className="ui-drop-area" popover={inPlace ? undefined : "manual"} role="status">
      <Stack gap={16} align="center">
        <Icon name="download" size={64} />
        <span className="ui-drop-area-title">{title}</span>
        {name && <span className="ui-drop-area-name">{name}</span>}
      </Stack>
    </div>
  );
}
